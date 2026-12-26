//! Modo de medição: trajeto fixo, aquecimento, coleta e relatório em `target/measure/`.
//!
//! GPU do quadro: um span `frame` do `RenderDiagnosticsPlugin` cujo timestamp inicial é
//! submetido antes de todos os command buffers do quadro e o final depois do grafo de
//! render. Cobre sombras, passes principais, depth of field, tonemapping, upscaling e o
//! que mais passar por `PendingCommandBuffers`. Não cobre uploads e cópias submetidos à
//! parte, screenshot/readback nem o present. As medianas por pass são só os passes em que
//! o Bevy abre um span: não somam o quadro, e spans aninhados contam dentro do pai.
//!
//! CPU: trabalho medido com `Instant`, não o intervalo entre quadros. `cpu_main` são os
//! schedules First..Last (sem a extração); `cpu_render` é o schedule de render até o fim
//! do grafo, sem a aquisição da swapchain (`prepare_windows`) e sem o present. O
//! `queue.submit` entra e pode incluir espera do driver. Com renderização em pipeline os
//! dois rodam em paralelo, então `cpu_total` (a soma) é trabalho, não latência.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use bevy::diagnostic::DiagnosticsStore;
use bevy::prelude::*;
use bevy::render::diagnostic::{
    DiagnosticsRecorder, RecordDiagnostics, RenderDiagnosticsPlugin, begin_diagnostics_frame,
    resolve_encoder,
};
use bevy::render::render_resource::{CommandEncoder, CommandEncoderDescriptor};
use bevy::render::renderer::{
    PendingCommandBuffers, RenderAdapterInfo, RenderDevice, RenderGraph, RenderGraphSystems,
};
use bevy::render::view::window::prepare_windows;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::window::{PresentMode, PrimaryWindow, WindowFocused, WindowLevel, WindowResolution};
use bevy::winit::WinitSettings;

use crate::camera::{CameraControl, CameraState, Effects, Pose};
use crate::scene::{ReportLines, SceneReady};

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const WARMUP_SECS: f32 = 5.0;
const WARMUP_FRAMES: u32 = 120;
const COLLECT_SECS: f32 = 20.0;
const READY_TIMEOUT_SECS: f32 = 25.0;
/// Nenhum quadro deve passar disto enquanto a cidade se ajusta (core-07).
const CPU_LIMIT_MS: f64 = 8.0;
const FRAME_GPU: &str = "render/frame/elapsed_gpu";

pub fn configure_window(window: &mut Window) {
    // Sem decoração: uma janela com barra de título não cabe num monitor 1080p.
    window.resolution = WindowResolution::new(WIDTH, HEIGHT).with_scale_factor_override(1.0);
    window.present_mode = PresentMode::AutoNoVsync;
    window.position = WindowPosition::At(IVec2::ZERO);
    window.decorations = false;
    window.resizable = false;
    window.window_level = WindowLevel::AlwaysOnTop;
    window.focused = true;
}

/// Trajeto fixo, função só do progresso em 0..=1: aproxima de longe até perto, gira ao
/// longe e gira de perto deslocando o foco.
fn path(progress: f32) -> Pose {
    use std::f32::consts::TAU;
    const NEAR: f32 = 10.0;
    const FAR: f32 = 120.0;
    let p = progress.clamp(0.0, 1.0) * 3.0;
    let t = p.fract();
    let pitch = 35_f32.to_radians();
    let pose = |focus, yaw, distance| Pose {
        focus,
        height: 0.0,
        yaw,
        pitch,
        distance,
    };
    if p < 1.0 {
        pose(Vec2::ZERO, 0.0, FAR * (NEAR / FAR).powf(t))
    } else if p < 2.0 {
        pose(Vec2::ZERO, t * TAU, FAR)
    } else {
        let t = (p - 2.0).min(1.0);
        pose(
            Vec2::new((t * TAU).sin() * 20.0, t * 30.0 - 15.0),
            t * TAU,
            NEAR * 1.5,
        )
    }
}

/// Mediana e percentil 95 (posto mais próximo).
fn median_p95(samples: &[f64]) -> Option<(f64, f64)> {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    if n == 0 {
        return None;
    }
    let median = (sorted[(n - 1) / 2] + sorted[n / 2]) / 2.0;
    let p95 = sorted[(n * 95).div_ceil(100) - 1];
    Some((median, p95))
}

/// Data e hora UTC a partir dos segundos desde 1970 (algoritmo civil_from_days).
fn utc(secs: u64) -> String {
    let z = (secs / 86400) as i64 + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (h, m, s) = (secs % 86400 / 3600, secs % 3600 / 60, secs % 60);
    format!("{year:04}-{month:02}-{day:02} {h:02}:{m:02}:{s:02} UTC")
}

#[derive(Default)]
struct CpuSamples {
    main: Vec<f64>,
    render: Vec<f64>,
}

#[derive(Resource, Clone, Default)]
struct Cpu(Arc<Mutex<CpuSamples>>);

#[derive(Resource)]
struct MainStart(Instant);

#[derive(Resource)]
struct RenderClock {
    start: Instant,
    acquire_start: Instant,
    acquire: f64,
}

/// Encoder com o timestamp final do span `frame`, à espera do fim do grafo.
#[derive(Resource, Default)]
struct FrameEnd(Option<CommandEncoder>);

#[derive(Resource)]
struct Run {
    scene: &'static str,
    started: Instant,
    /// Desde quando a cena está pronta; o aquecimento conta daqui.
    ready: Option<(Instant, u32)>,
    collecting: Option<Instant>,
    frames: u32,
    invalid: Vec<String>,
    /// Última medição já contada de cada diagnóstico.
    seen: BTreeMap<String, Instant>,
    gpu: BTreeMap<String, Vec<f64>>,
    /// `gpu_frame` em cada terço do trajeto: a mediana do todo esconde o trecho mais caro.
    parts: [Vec<f64>; 3],
    interval: Vec<f64>,
}

pub struct MeasurePlugin {
    pub scene: &'static str,
}

impl Plugin for MeasurePlugin {
    fn build(&self, app: &mut App) {
        if cfg!(debug_assertions) {
            eprintln!("arraial: AVISO: medindo um build de debug; use --release");
        }
        let cpu = Cpu::default();
        app.add_plugins(RenderDiagnosticsPlugin)
            .insert_resource(WinitSettings::continuous())
            .insert_resource(cpu.clone())
            .insert_resource(MainStart(Instant::now()))
            .insert_resource(Run {
                scene: self.scene,
                started: Instant::now(),
                ready: None,
                collecting: None,
                frames: 0,
                invalid: Vec::new(),
                seen: BTreeMap::new(),
                gpu: BTreeMap::new(),
                parts: default(),
                interval: Vec::new(),
            })
            .add_systems(First, |mut start: ResMut<MainStart>| {
                start.0 = Instant::now()
            })
            .add_systems(Update, (drive.in_set(CameraControl), check_window))
            .add_systems(Last, (main_cpu, step).chain());

        let render = app.sub_app_mut(RenderApp);
        render
            .insert_resource(cpu)
            .insert_resource(RenderClock {
                start: Instant::now(),
                acquire_start: Instant::now(),
                acquire: 0.0,
            })
            .init_resource::<FrameEnd>()
            .add_systems(
                Render,
                (
                    (|mut clock: ResMut<RenderClock>| {
                        clock.start = Instant::now();
                        clock.acquire = 0.0;
                    })
                    .before(RenderSystems::ExtractCommands),
                    open_frame_span
                        .after(begin_diagnostics_frame)
                        .before(RenderSystems::PrepareAssets),
                    (|mut clock: ResMut<RenderClock>| clock.acquire_start = Instant::now())
                        .in_set(RenderSystems::PrepareViews)
                        .before(prepare_windows),
                    (|mut clock: ResMut<RenderClock>| {
                        clock.acquire = clock.acquire_start.elapsed().as_secs_f64();
                    })
                    .in_set(RenderSystems::PrepareViews)
                    .after(prepare_windows),
                ),
            )
            .add_systems(
                RenderGraph,
                (
                    close_frame_span
                        .after(RenderGraphSystems::Render)
                        .before(resolve_encoder),
                    render_cpu.in_set(RenderGraphSystems::Finish),
                ),
            );
    }
}

/// Abre e fecha o span na mesma thread (o gravador exige), em dois encoders. Os
/// timestamps seguem a ordem de submissão, não a de gravação.
fn open_frame_span(
    recorder: Res<DiagnosticsRecorder>,
    device: Res<RenderDevice>,
    mut pending: ResMut<PendingCommandBuffers>,
    mut end: ResMut<FrameEnd>,
) {
    let descriptor = CommandEncoderDescriptor::default();
    let mut first = device.create_command_encoder(&descriptor);
    let mut last = device.create_command_encoder(&descriptor);
    recorder.begin_time_span(&mut first, "frame".into());
    recorder.end_time_span(&mut last);
    pending.push_encoder(first, "frame_begin");
    end.0 = Some(last);
}

fn close_frame_span(mut end: ResMut<FrameEnd>, mut pending: ResMut<PendingCommandBuffers>) {
    if let Some(encoder) = end.0.take() {
        pending.push_encoder(encoder, "frame_end");
    }
}

fn render_cpu(clock: Res<RenderClock>, cpu: Res<Cpu>) {
    let ms = (clock.start.elapsed().as_secs_f64() - clock.acquire) * 1000.0;
    cpu.0.lock().unwrap().render.push(ms);
}

fn main_cpu(start: Res<MainStart>, cpu: Res<Cpu>) {
    let ms = start.0.elapsed().as_secs_f64() * 1000.0;
    cpu.0.lock().unwrap().main.push(ms);
}

fn drive(run: Res<Run>, mut state: ResMut<CameraState>) {
    let progress = run
        .collecting
        .map_or(0.0, |since| since.elapsed().as_secs_f32() / COLLECT_SECS);
    // A altura do chão é da cena, não do trajeto.
    state.current = Pose {
        height: state.current.height,
        ..path(progress)
    };
    state.target = state.current;
}

fn check_window(
    mut run: ResMut<Run>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut focus: MessageReader<WindowFocused>,
    mut has_focus: Local<bool>,
    mut ever_focused: Local<bool>,
    mut last_request: Local<Option<Instant>>,
) {
    // Só os eventos dizem a verdade: `Window::focused` nasce `true` e, se o Windows negar
    // o primeiro plano, continua assim sem nenhum aviso.
    let mut lost = false;
    for event in focus.read() {
        *has_focus = event.focused;
        *ever_focused |= event.focused;
        lost |= !event.focused;
    }
    if run.collecting.is_none() {
        // Pede o foco de novo enquanto aquece; o winit só age na passagem para `true`.
        // Com parcimônia: no Windows o pedido simula a tecla Alt para tomar o primeiro plano.
        if !*has_focus && last_request.is_none_or(|at| at.elapsed().as_secs_f32() >= 0.5) {
            window.focused = !window.focused;
            *last_request = Some(Instant::now());
        }
        return;
    }
    let size = window.physical_size();
    let mut fail = |reason: String| {
        if !run.invalid.contains(&reason) {
            warn!("medição inválida: {reason}");
            run.invalid.push(reason);
        }
    };
    if !*ever_focused {
        fail("a janela nunca recebeu o foco".into());
    } else if lost || !*has_focus {
        fail("a janela perdeu o foco durante a coleta".into());
    }
    if size != UVec2::new(WIDTH, HEIGHT) {
        fail(format!("janela com {}x{} durante a coleta", size.x, size.y));
    }
}

/// Valores crus do quadro mais recente. O `DiagnosticsStore` guarda histórico: só entra
/// o lote com instante novo, somando spans de mesmo caminho no mesmo quadro.
fn read_gpu(store: &DiagnosticsStore, run: &mut Run) {
    for diagnostic in store.iter() {
        let path = diagnostic.path().as_str();
        if !path.ends_with("/elapsed_gpu") {
            continue;
        }
        let Some(latest) = diagnostic.measurement() else {
            continue;
        };
        if run.seen.get(path) == Some(&latest.time) {
            continue;
        }
        run.seen.insert(path.to_owned(), latest.time);
        let value = diagnostic
            .measurements()
            .filter(|m| m.time == latest.time)
            .map(|m| m.value)
            .sum();
        run.gpu.entry(path.to_owned()).or_default().push(value);
        if let Some(since) = run.collecting.filter(|_| path == FRAME_GPU) {
            // A medida chega alguns quadros depois; em um terço do trajeto, isso não pesa.
            let part = since.elapsed().as_secs_f32() / COLLECT_SECS * 3.0;
            run.parts[(part as usize).min(2)].push(value);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn step(
    mut run: ResMut<Run>,
    store: Res<DiagnosticsStore>,
    ready: Res<SceneReady>,
    time: Res<Time<Real>>,
    cpu: Res<Cpu>,
    adapter: Option<Res<RenderAdapterInfo>>,
    lines: Res<ReportLines>,
    effects: Res<Effects>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) {
    run.frames += 1;
    read_gpu(&store, &mut run);

    let Some(since) = run.collecting else {
        if !ready.0 {
            run.ready = None;
            if run.started.elapsed().as_secs_f32() > READY_TIMEOUT_SECS {
                error!("a cena não ficou pronta em {READY_TIMEOUT_SECS} s");
                exit.write(AppExit::from_code(3));
            }
            return;
        }
        let frames = run.frames;
        let (ready_at, ready_frame) = *run.ready.get_or_insert((Instant::now(), frames));
        if ready_at.elapsed().as_secs_f32() >= WARMUP_SECS && frames - ready_frame >= WARMUP_FRAMES
        {
            if window.physical_size() != UVec2::new(WIDTH, HEIGHT) {
                let size = window.physical_size();
                run.invalid
                    .push(format!("janela com {}x{} no início", size.x, size.y));
            }
            run.collecting = Some(Instant::now());
            run.frames = 0;
            run.gpu.clear();
            *cpu.0.lock().unwrap() = CpuSamples::default();
        }
        return;
    };

    run.interval.push(time.delta_secs_f64() * 1000.0);
    if since.elapsed().as_secs_f32() < COLLECT_SECS {
        return;
    }

    let report = report(
        &run,
        &cpu.0.lock().unwrap(),
        adapter.as_deref(),
        &lines,
        *effects,
    );
    let mut name = run.scene.to_owned();
    for (on, effect) in [
        (effects.shadows, "shadows"),
        (effects.dof, "dof"),
        (effects.aa, "aa"),
        (effects.gi, "gi"),
        (effects.ao, "ao"),
        (effects.grass, "grass"),
        (effects.trees, "trees"),
        (effects.water, "water"),
    ] {
        if !on {
            name += &format!("-without-{effect}");
        }
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let dir = crate::knobs::resolve("Cargo.toml")
        .with_file_name("target")
        .join("measure");
    let file = dir.join(format!("{name}-{secs}.txt"));
    match std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&file, &report)) {
        Ok(()) => {
            println!("{report}\nrelatório: {}", file.display());
            // Uma medição inválida não pode passar por boa em um script.
            exit.write(if report.starts_with("execução: válida") {
                AppExit::Success
            } else {
                AppExit::from_code(4)
            });
        }
        Err(e) => {
            eprintln!("{report}\narraial: não gravou {}: {e}", file.display());
            exit.write(AppExit::from_code(1));
        }
    }
}

fn report(
    run: &Run,
    cpu: &CpuSamples,
    adapter: Option<&RenderAdapterInfo>,
    lines: &ReportLines,
    effects: Effects,
) -> String {
    let stats = |samples: &[f64]| match median_p95(samples) {
        Some((median, p95)) => {
            format!(
                "median {median:.3} ms, p95 {p95:.3} ms ({} amostras)",
                samples.len()
            )
        }
        None => "sem amostras".into(),
    };
    // Um pico isolado some na mediana e no p95, mas o jogador o vê.
    let peaks = |samples: &[f64]| {
        let most = samples.iter().copied().fold(0.0, f64::max);
        let over = samples.iter().filter(|&&ms| ms > CPU_LIMIT_MS).count();
        format!("máximo {most:.3} ms, {over} quadros acima de {CPU_LIMIT_MS} ms")
    };
    let frame = run.gpu.get(FRAME_GPU).map_or(&[][..], Vec::as_slice);
    let mut invalid = run.invalid.clone();
    if frame.is_empty() {
        invalid.push("sem timestamps de GPU do quadro".into());
    }
    let status = if invalid.is_empty() {
        "válida".into()
    } else {
        format!("INVÁLIDA: {}", invalid.join("; "))
    };
    let total: Vec<f64> = cpu
        .main
        .iter()
        .zip(&cpu.render)
        .map(|(a, b)| a + b)
        .collect();
    // De que lado vem o peso dos quadros acima do limite.
    let heavy = |side: &[f64]| {
        let over = side
            .iter()
            .zip(&total)
            .filter(|(_, ms)| **ms > CPU_LIMIT_MS);
        stats(&over.map(|(ms, _)| *ms).collect::<Vec<_>>())
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let on = |b| if b { "ligado" } else { "desligado" };

    let mut out = format!(
        "execução: {status}\n\
         cena: {}\n\
         data: {}\n\
         build: {}\n\
         gpu: {}\n\
         resolução: {WIDTH}x{HEIGHT}, vsync desligado\n\
         efeitos: sombras {}, depth of field {}, antialiasing (MSAA 4x) {}, \
         luz indireta {}, oclusão {}, grama {}, árvores {}, água {}\n\
         quadros: {} em {COLLECT_SECS} s\n\
         gpu_frame: {}\n\
         cpu_total (main + render): {}\n\
         cpu_picos: {}\n\
         cpu_picos, main: {}\n\
         cpu_picos, render: {}\n\
         cpu_main: {}\n\
         cpu_render: {}\n\
         intervalo_entre_quadros: {}\n",
        run.scene,
        utc(now),
        if cfg!(debug_assertions) {
            "debug (NÃO vale como medida)"
        } else {
            "release"
        },
        adapter.map_or("desconhecida".into(), |a| format!(
            "{} ({:?})",
            a.name, a.backend
        )),
        on(effects.shadows),
        on(effects.dof),
        on(effects.aa),
        on(effects.gi),
        on(effects.ao),
        on(effects.grass),
        on(effects.trees),
        on(effects.water),
        run.interval.len(),
        stats(frame),
        stats(&total),
        peaks(&total),
        heavy(&cpu.main),
        heavy(&cpu.render),
        stats(&cpu.main),
        stats(&cpu.render),
        stats(&run.interval),
    );
    let parts = ["aproximando", "de longe", "de perto"];
    for (name, samples) in parts.iter().zip(&run.parts) {
        out += &format!("gpu_frame, {name}: {}\n", stats(samples));
    }
    for (key, value) in &lines.0 {
        out += &format!("{key}: {value}\n");
    }
    out += "\ngpu por pass (só quando o pass rodou; não somam o quadro):\n";
    for (path, samples) in run.gpu.iter().filter(|(path, _)| *path != FRAME_GPU) {
        out += &format!("  {path}: {}\n", stats(samples));
    }
    out += "\ngpu_frame cobre do início ao fim dos command buffers do quadro (sem uploads \
            submetidos à parte e sem present). cpu_* é trabalho, sem a espera pela \
            swapchain nem o present; queue.submit incluído.\n";
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statistics() {
        assert_eq!(median_p95(&[]), None);
        assert_eq!(median_p95(&[3.0]), Some((3.0, 3.0)));
        assert_eq!(median_p95(&[4.0, 1.0, 3.0, 2.0]), Some((2.5, 4.0)));
        let hundred: Vec<f64> = (1..=100).rev().map(f64::from).collect();
        assert_eq!(median_p95(&hundred), Some((50.5, 95.0)));
    }

    #[test]
    fn dates() {
        assert_eq!(utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(utc(1_709_251_199), "2024-02-29 23:59:59 UTC");
    }

    #[test]
    fn path_covers_near_and_far_inside_the_map() {
        let k = crate::camera::CameraKnobs::default();
        let poses: Vec<Pose> = (0..=300).map(|i| path(i as f32 / 300.0)).collect();
        assert!(poses.iter().all(|p| p.clamped(&k) == *p));
        assert!(poses.iter().any(|p| p.distance < 11.0));
        assert!(poses.iter().any(|p| p.distance >= 119.0));
    }
}
