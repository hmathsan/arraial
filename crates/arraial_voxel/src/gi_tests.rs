//! Testes da core-03. Rodam os shaders de verdade em uma placa, sem janela.

use bevy::render::RenderPlugin;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

use super::*;
use crate::{TestScene, VoxelPlugin};

const N: i32 = 32;

/// Mundo de um só `sample`, dos voxels `-64..64` em x e z e `-32..96` em y.
fn world(sample: impl Fn(IVec3) -> u8) -> VoxelWorld {
    let mut world = VoxelWorld::new(N as u32);
    for chunk in cells_in(IVec3::new(-2, -1, -2), IVec3::new(2, 3, 2)) {
        let voxels = cells_in(chunk * N, (chunk + 1) * N).map(&sample).collect();
        world.set_chunk(chunk, voxels);
    }
    world
}

fn app(world: VoxelWorld) -> App {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<PipelinedRenderingPlugin>()
            .disable::<WinitPlugin>(),
    )
    .add_plugins(VoxelPlugin)
    .insert_resource(world);
    app.world_mut().spawn((
        DirectionalLight {
            illuminance: 10_000.0,
            ..default()
        },
        Transform::from_xyz(0.4, 1.0, 0.3).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    app
}

/// Roda `frames` quadros e devolve o conteúdo do buffer escolhido no quadro seguinte.
///
/// Espera a placa a cada quadro da leitura, para o total de quadros ser sempre o mesmo: a direção
/// dos raios depende da contagem de quadros, e um a mais já muda a luz lida depois.
fn run(app: &mut App, frames: usize, buffer: impl Fn(&World) -> Handle<ShaderBuffer>) -> Vec<u8> {
    for _ in 0..frames {
        app.update();
    }
    let handle = buffer(app.world());
    let out = Arc::new(Mutex::new(Vec::new()));
    let sink = out.clone();
    let reader = app
        .world_mut()
        .spawn(Readback::buffer(handle))
        .observe(move |event: On<ReadbackComplete>| {
            *sink.lock().unwrap() = event.data.clone();
        })
        .id();
    // Um quadro copia o buffer; o seguinte entrega a cópia.
    for _ in 0..2 {
        app.update();
        let device = app.world().resource::<RenderDevice>();
        device.poll(PollType::wait_indefinitely()).unwrap();
    }
    app.world_mut().despawn(reader);
    let data = std::mem::take(&mut *out.lock().unwrap());
    assert!(!data.is_empty(), "a placa não devolveu o buffer");
    data
}

fn words(data: &[u8]) -> Vec<u32> {
    data.as_chunks()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b))
        .collect()
}

#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
struct TraceTest {
    input: Handle<ShaderBuffer>,
    output: Handle<ShaderBuffer>,
    count: u32,
}

#[derive(Resource)]
struct TracePipeline(BindGroupLayoutDescriptor, CachedComputePipelineId);

fn init_trace(mut commands: Commands, assets: Res<AssetServer>, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new(
        "trace_test",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                texture_3d(TextureSampleType::Uint),
                texture_3d(TextureSampleType::Uint),
                storage_buffer_read_only_sized(false, None),
                storage_buffer_sized(false, None),
            ),
        ),
    );
    let id = cache.queue_compute_pipeline(ComputePipelineDescriptor {
        layout: vec![layout.clone()],
        shader: load_embedded_asset!(assets.as_ref(), "trace_test.wesl"),
        ..default()
    });
    commands.insert_resource(TracePipeline(layout, id));
}

#[allow(clippy::too_many_arguments)]
fn run_trace(
    mut context: RenderContext,
    test: Res<TraceTest>,
    render: Res<GiRender>,
    pipeline: Res<TracePipeline>,
    cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    device: Res<RenderDevice>,
) {
    let (Some(cells), Some(bricks), Some(input), Some(output), Some(compute)) = (
        images.get(&render.cells),
        images.get(&render.bricks),
        buffers.get(&test.input),
        buffers.get(&test.output),
        cache.get_compute_pipeline(pipeline.1),
    ) else {
        return;
    };
    let group = device.create_bind_group(
        None,
        &cache.get_bind_group_layout(&pipeline.0),
        &BindGroupEntries::sequential((
            &cells.texture_view,
            &bricks.texture_view,
            input.buffer.as_entire_buffer_binding(),
            output.buffer.as_entire_buffer_binding(),
        )),
    );
    let mut pass = context
        .command_encoder()
        .begin_compute_pass(&ComputePassDescriptor::default());
    pass.set_pipeline(compute);
    pass.set_bind_group(0, &group, &[]);
    pass.dispatch_workgroups(test.count, 1, 1);
}

/// Referência independente: anda célula a célula em f64, sem saltar blocos vazios.
fn reference(grid: &GiGrid, origin: Vec3, dir: Vec3, range: f32) -> [i32; 4] {
    let (o, d) = (origin.as_dvec3(), dir.as_dvec3());
    let mut cell = origin.floor().as_ivec3();
    loop {
        let (mut axis, mut t) = (0, f64::MAX);
        for a in 0..3 {
            if d[a] != 0.0 {
                let plane = cell[a] + i32::from(d[a] > 0.0);
                let exit = (plane as f64 - o[a]) / d[a];
                if exit < t {
                    (axis, t) = (a, exit);
                }
            }
        }
        cell[axis] += if d[axis] > 0.0 { 1 } else { -1 };
        let outside = cell.cmplt(IVec3::ZERO).any() || cell.cmpge(grid.dims).any();
        if outside || t > range as f64 {
            return [0, 0, 0, -1];
        }
        if grid.get(cell) & SOLID != 0 {
            let face = axis as i32 * 2 + i32::from(d[axis] > 0.0);
            return [cell.x, cell.y, cell.z, face];
        }
    }
}

#[test]
fn raios_acertam_e_erram_os_voxels_esperados() {
    // Um cubo de 80 cm no ar e um chão irregular longe dele.
    let mut app = app(world(|p| {
        let cube = p.cmpge(IVec3::new(8, 16, 8)).all() && p.cmplt(IVec3::new(16, 24, 16)).all();
        let ground = p.y < (p.x * 7 + p.z * 13).rem_euclid(9) - 4;
        u8::from(cube || ground)
    }));
    embedded_asset!(app, "trace_test.wesl");

    let mut grid = GiGrid::new(4, N);
    {
        let world = app.world().resource::<VoxelWorld>();
        let all: Vec<IVec3> = world.chunks.keys().copied().collect();
        grid.apply(world, &all);
    }
    // Centro da célula mínima do cubo, em células.
    let cube = grid.cell_at(Vec3::new(0.8, 1.6, 0.8));
    let center = cube.as_vec3() + 0.5;
    let miss = [0, 0, 0, -1];
    let hit = |c: IVec3, face| [c.x, c.y, c.z, face];
    let mut rays = vec![
        // De cada lado, de frente.
        (center + Vec3::X * 9.0, Vec3::NEG_X, 100.0),
        (center - Vec3::X * 9.0, Vec3::X, 100.0),
        (center + Vec3::Y * 9.0, Vec3::NEG_Y, 100.0),
        (center - Vec3::Z * 9.0, Vec3::Z, 100.0),
        // Alcance curto demais; de costas; passando ao lado.
        (center - Vec3::X * 9.0, Vec3::X, 5.0),
        (center + Vec3::Y * 9.0, Vec3::Y, 100.0),
        (center - Vec3::X * 9.0 - Vec3::Z, Vec3::X, 20.0),
        // Longe, atravessando muitos blocos vazios.
        (center - Vec3::X * 120.0, Vec3::X, 1000.0),
    ];
    let expected = [
        hit(cube + IVec3::X, 0),
        hit(cube, 1),
        hit(cube + IVec3::Y, 2),
        hit(cube, 5),
        miss,
        miss,
        miss,
        hit(cube, 1),
    ];
    // E muitos raios quaisquer, conferidos com a referência.
    let random = |i: u32, k: u32| {
        let mut h = (i * 7919 + k * 104_729).wrapping_mul(2_654_435_761);
        h = (h ^ (h >> 15)).wrapping_mul(2_246_822_519);
        (h ^ (h >> 13)) as f32 / u32::MAX as f32
    };
    for i in 0..4000 {
        let at = |k| random(i, k) * 2.0 - 1.0;
        let origin = center + Vec3::new(at(0) * 14.0, at(1) * 5.0 + 6.0, at(2) * 14.0);
        let dir = Vec3::new(at(3), at(4), at(5)).normalize();
        if grid.get(origin.floor().as_ivec3()) & SOLID == 0 {
            rays.push((origin, dir, 60.0));
        }
    }

    let data: Vec<Vec4> = rays
        .iter()
        .flat_map(|&(o, d, range)| [o.extend(range), d.extend(0.0)])
        .collect();
    let count = rays.len() as u32;
    let mut buffers = app.world_mut().resource_mut::<Assets<ShaderBuffer>>();
    let input = buffers.add(ShaderBuffer::from(data));
    let output = buffers.add(ShaderBuffer::with_size(
        count as u64 * 16,
        RenderAssetUsages::RENDER_WORLD,
    ));
    app.insert_resource(TraceTest {
        input,
        output: output.clone(),
        count,
    })
    .add_plugins(ExtractResourcePlugin::<TraceTest>::default());
    app.sub_app_mut(RenderApp)
        .add_systems(RenderStartup, init_trace)
        .add_systems(RenderGraph, run_trace);
    app.finish();
    app.cleanup();

    let out = words(&run(&mut app, 8, |_| output.clone()));
    let result = |i: usize| -> [i32; 4] { std::array::from_fn(|k| out[i * 4 + k] as i32) };
    for (i, want) in expected.iter().enumerate() {
        assert_eq!(result(i), *want, "raio {i}");
    }
    let (mut wrong, mut hits) = (0, 0);
    for (i, &(o, d, range)) in rays.iter().enumerate().skip(expected.len()) {
        let want = reference(&grid, o, d, range);
        hits += usize::from(want[3] >= 0);
        wrong += usize::from(result(i) != want);
    }
    let total = rays.len() - expected.len();
    println!("{total} raios, {hits} acertos, {wrong} diferentes da referência");
    assert!(hits > total / 5 && hits < total);
    // f32 contra f64: só raios que raspam em uma quina podem divergir.
    assert!(wrong * 200 <= total, "{wrong} de {total}");
}

/// Média da luz nas seis direções de um ponto.
fn probe_mean(probes: &[u32], grid: &GiGrid, p: Vec3) -> f32 {
    let cell = grid.cell_at(p);
    let value = grid.get(cell);
    assert!(value != 0 && value & SOLID == 0, "sem ponto de luz em {p}");
    let probe = &probes[(value as usize - 1) * 8..][..8];
    let mean = |v: u32| {
        let scale = f32::powi(2.0, (v >> 27) as i32 - 24);
        let channel = |s: u32| (v >> s & 511) as f32 * scale;
        (channel(0) + channel(9) + channel(18)) / 3.0
    };
    probe[..6].iter().map(|&v| mean(v)).sum::<f32>() / 6.0
}

/// Luz perto do piso de um cômodo de 4 m com canto em `min`: média e máximo de uma grade 8x8.
/// A média serve para comparar: um ponto só varia uns 5% conforme a volta, e a grade, menos de 1%.
fn floor_light(probes: &[u32], grid: &GiGrid, min: IVec3) -> (f32, f32) {
    let (mut sum, mut count, mut max) = (0.0, 0, 0.0f32);
    for x in 0..8 {
        for z in 0..8 {
            let offset = Vec3::new(0.6 + x as f32 * 0.38, 0.2, 0.6 + z as f32 * 0.38);
            let p = min.as_vec3() * VOXEL + offset;
            if grid.get(grid.cell_at(p)) & SOLID == 0 {
                let light = probe_mean(probes, grid, p);
                (sum, count, max) = (sum + light, count + 1, max.max(light));
            }
        }
    }
    assert!(count > 0, "nenhum ponto de luz no cômodo em {min}");
    (sum / count as f32, max)
}

#[test]
fn comodo_fica_escuro_ate_abrir_uma_parede() {
    // Paredes e teto de 20 cm, com um canto fora do alinhamento das células; e o mesmo cômodo
    // sem uma parede. Os dois começam iluminados pela cena antes de existirem.
    let room = |p: IVec3, min: IVec3, open: bool| {
        let q = p - min;
        let size = IVec3::new(40, 30, 40);
        let inside = q.cmpge(IVec3::ZERO).all() && q.cmplt(size).all();
        let wall = q.x < 2 || q.x >= 38 || q.z < 2 || (q.z >= 38 && !open) || q.y >= 28;
        inside && wall
    };
    let (closed, open) = (IVec3::new(-51, 0, -30), IVec3::new(9, 0, -30));
    let scene = move |p: IVec3, opened: bool| {
        if p.y < 0 {
            1
        } else if room(p, closed, opened) || room(p, open, true) {
            6
        } else {
            0
        }
    };
    let mut app = app(world(move |p| scene(p, false)));
    app.world_mut().resource_mut::<GiKnobs>().quality = 2;
    app.finish();
    app.cleanup();
    let data = run(&mut app, 32 * 30, |w| {
        w.resource::<GiRender>().probes.clone()
    });
    let probes = words(&data);
    let grid = app.world().resource::<GiGrid>();

    let outside = probe_mean(&probes, grid, Vec3::new(0.2, 0.2, 5.0));
    let (opened, _) = floor_light(&probes, grid, open);
    let (_, darkest) = floor_light(&probes, grid, closed);
    println!("fora: {outside}, cômodo aberto: {opened}, máximo no fechado: {darkest}");
    assert!(outside > 100.0);
    assert!(opened > outside * 0.02 && opened < outside);
    // Tolerância: um milésimo da luz de fora.
    assert!(darkest < outside * 0.001, "{darkest} contra {outside}");

    // Cena parada: a luz assenta e não oscila.
    let shadow = open.as_vec3() * VOXEL + Vec3::new(2.0, 0.2, 2.0);
    run(&mut app, 20 * 100, |w| {
        w.resource::<GiRender>().probes.clone()
    });
    let read = |app: &mut App, frames: usize| {
        words(&run(app, frames, |w| {
            w.resource::<GiRender>().probes.clone()
        }))
    };
    let sample = |app: &mut App, frames: usize| {
        let probes = read(app, frames);
        probe_mean(&probes, app.world().resource::<GiGrid>(), shadow)
    };
    let before = sample(&mut app, 1);
    for _ in 0..8 {
        let now = sample(&mut app, 37);
        assert!((now / before - 1.0).abs() < 0.02, "{before} -> {now}");
    }

    // Derrubar uma parede muda a cópia e a luz entra em 10 voltas (3,3 s a 60 fps).
    let set_wall = |app: &mut App, opened: bool| {
        let mut voxels = app.world_mut().resource_mut::<VoxelWorld>();
        for chunk in cells_in(IVec3::new(-2, 0, -1), IVec3::new(0, 1, 1)) {
            let new = cells_in(chunk * N, (chunk + 1) * N).map(|p| scene(p, opened));
            voxels.set_chunk(chunk, new.collect());
        }
    };
    let inside = |app: &mut App, frames: usize| {
        let probes = read(app, frames);
        floor_light(&probes, app.world().resource::<GiGrid>(), closed).0
    };
    set_wall(&mut app, true);
    let lit = inside(&mut app, 20 * 10);
    println!("sem a parede: {lit}");
    assert!(lit > opened * 0.7, "{lit} contra {opened}");

    // No Ultra a mesma mudança entra na metade do tempo.
    app.world_mut().resource_mut::<GiKnobs>().quality = 3;
    set_wall(&mut app, false);
    let closed_again = inside(&mut app, 20 * 100);
    // Limite conhecido: fechar um cômodo que já estava claro deixa um resto de luz rebatendo.
    println!("fechado de novo: {closed_again}");
    assert!(
        closed_again < opened * 0.2,
        "{closed_again} contra {opened}"
    );
    set_wall(&mut app, true);
    let lit = inside(&mut app, 20 * 5);
    println!("sem a parede, Ultra: {lit}");
    assert!(lit > opened * 0.7, "{lit} contra {opened}");
}

#[test]
fn editar_mantem_a_copia_igual_a_refazer_do_zero() {
    let mut scene = TestScene::default();
    let mut world = VoxelWorld::new(N as u32);
    scene.generate(&mut world);
    let mut grid = GiGrid::new(4, N);
    let all: Vec<IVec3> = std::mem::take(&mut world.changed).into_iter().collect();
    grid.apply(&world, &all);

    let mut house = scene.houses[0];
    house.height += 1.3;
    house.width -= 1.0;
    scene.set_house(0, house, &mut world);
    let changed: Vec<IVec3> = std::mem::take(&mut world.changed).into_iter().collect();
    assert!(!changed.is_empty() && changed.len() < 40);
    let before = grid.cells.clone();
    let changes = grid.apply(&world, &changed);
    // Só vai para a placa o que mudou, e nada que mudou fica de fora.
    assert!(!changes.boxes.is_empty() && changes.boxes.len() <= changed.len());
    for c in cells_in(IVec3::ZERO, grid.dims) {
        let sent = |(lo, hi): &(IVec3, IVec3)| c.cmpge(*lo).all() && c.cmplt(*hi).all();
        let i = grid.index(c);
        assert!(before[i] == grid.cells[i] || changes.boxes.iter().any(sent));
    }

    let mut fresh = GiGrid::new(4, N);
    let all: Vec<IVec3> = world.chunks.keys().copied().collect();
    fresh.apply(&world, &all);
    let kind = |v: u32| if v & SOLID != 0 { v } else { u32::from(v != 0) };
    for (a, b) in grid.cells.iter().zip(&fresh.cells) {
        assert_eq!(kind(*a), kind(*b));
    }
    assert_eq!(grid.bricks, fresh.bricks);
    assert_eq!(grid.live_probes(), fresh.live_probes());
    // Cada ponto vivo aponta para a célula que aponta para ele.
    for (i, &cell) in grid
        .probe_cells
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != 0)
    {
        assert_eq!(grid.cells[cell as usize - 1], i as u32 + 1);
    }
}

#[test]
fn arquivo_de_knobs_igual_aos_padroes_e_valores_ruins_nao_quebram() {
    let text = include_str!("../../../assets/config/gi.ron");
    assert_eq!(ron::from_str::<GiKnobs>(text).unwrap(), GiKnobs::default());
    let bad = GiKnobs {
        quality: 9,
        levels: vec![GiLevel {
            cell: 3,
            rays: 9999,
            refresh: 0,
            rays_change: 9999,
            refresh_change: 0,
        }],
        range: f32::NAN,
        blend: -1.0,
        ..default()
    };
    let (knobs, level) = bad.sanitized();
    assert_eq!((level.cell, level.rays, level.refresh), (4, 256, 1));
    assert!(knobs.range.is_finite() && knobs.blend > 0.0);
    let (_, none) = GiKnobs {
        levels: vec![],
        ..default()
    }
    .sanitized();
    assert_eq!(none.rays, 0);
}
