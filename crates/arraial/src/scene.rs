//! Registro de cenas e a cena de teste "empty".

use std::collections::BTreeMap;

use arraial_map::{Action, HouseKnobs, LotKnobs, Map, MapKnobs, Stroke, WorksKnobs};
use arraial_voxel::{
    GiKnobs, GiStats, GiSwitch, LodFocus, MotionKnobs, MotionStats, MotionSwitch, VoxelKnobs,
    VoxelPlugin, VoxelStats, VoxelWorld, Weather, WindLevel, setup_test_scene,
};
use bevy::prelude::*;

use crate::builder::{Builder, Drawing, PreviewPlugin};
use crate::camera::{Effects, MAP_HALF};
use crate::knobs::KnobsPlugin;

/// Uma cena: nome na linha de comando e como montá-la. A câmera e o sol já existem.
pub struct Scene {
    pub name: &'static str,
    pub setup: fn(&mut App),
}

/// O aquecimento da medição espera isto ser `true`. Cenas que carregam aos poucos
/// começam em `false`.
#[derive(Resource)]
pub struct SceneReady(pub bool);

/// Linhas extras `chave: valor` no relatório de medição.
#[derive(Resource, Default)]
pub struct ReportLines(pub BTreeMap<String, String>);

/// Cena da core-02 e da core-03: cerca de 50 casas em voxels, com luz indireta.
pub fn voxels(app: &mut App) {
    voxel_base(app);
    app.add_systems(Startup, setup_test_scene);
}

/// Mapa da core-04 à core-06, sem nada construído.
pub fn map(app: &mut App) {
    voxel_base(app);
    app.add_plugins((
        KnobsPlugin::<MapKnobs>::new("assets/config/map.ron").validated(MapKnobs::validate),
        KnobsPlugin::<LotKnobs>::new("assets/config/lot.ron").validated(LotKnobs::validate),
        KnobsPlugin::<HouseKnobs>::new("assets/config/house.ron").validated(HouseKnobs::validate),
        KnobsPlugin::<WorksKnobs>::new("assets/config/works.ron").validated(WorksKnobs::validate),
    ))
    .add_plugins(crate::builder::map_plugin);
    let map = Map::new(app.world().resource::<MapKnobs>().clone());
    app.insert_resource(map);
    // O mundo nasce com o tamanho de pedaço zero: o primeiro quadro o gera (`builder::rebuild`).
}

/// O mesmo mapa com algumas Ruas prontas, para medir e comparar.
pub fn streets(app: &mut App) {
    map(app);
    draw_streets(&mut app.world_mut().resource_mut::<Map>());
}

fn draw_streets(map: &mut Map) {
    for points in [
        // Uma em S de ponta a ponta, duas que a cruzam ou encontram e um beco sem saída.
        &[
            (-64.0, -30.0),
            (-30.0, -22.0),
            (-8.0, 2.0),
            (18.0, 10.0),
            (40.0, -4.0),
            (64.0, -2.0),
        ][..],
        &[
            (-26.0, 64.0),
            (-20.0, 30.0),
            (-8.0, 2.0),
            (-4.0, -30.0),
            (14.0, -64.0),
        ],
        &[(18.0, 10.0), (24.0, 34.0), (6.0, 44.0), (-20.0, 30.0)],
        &[(40.0, -4.0), (44.0, -34.0)],
    ] {
        let mut stroke = Stroke::default();
        for &(x, z) in points {
            stroke.extend(map.grid(), Vec2::new(x, z));
        }
        map.apply(Action::Draw(stroke.cells));
    }
}

/// As Ruas com alguns Lotes pintados: em esquina, em diagonal, em anel, em L e longe das Ruas.
pub fn lots(app: &mut App) {
    streets(app);
    let mut map = app.world_mut().resource_mut::<Map>();
    for points in [
        &[(-24.0, -10.0), (-16.0, -4.0)][..],
        &[(0.0, -4.0), (12.0, 2.0), (12.0, -3.0), (2.0, -9.0)],
        &[
            (-16.0, 14.0),
            (-6.0, 14.0),
            (-6.0, 24.0),
            (-16.0, 24.0),
            (-16.0, 14.0),
        ],
        &[(24.0, 14.0), (32.0, 14.0), (32.0, 24.0)],
        &[(46.0, 40.0), (54.0, 40.0)],
        &[(26.0, 1.0), (34.0, -6.0)],
    ] {
        let mut stroke = Stroke::brush();
        for &(x, z) in points {
            stroke.extend(map.grid(), Vec2::new(x, z));
        }
        if let Some((lot, cells)) = map.painted(&stroke.cells) {
            map.apply(Action::Build { lot, cells });
        }
    }
}

/// As mesmas Ruas com cerca de 20 casas em Lotes de tamanhos e formas variados (core-06).
pub fn village(app: &mut App) {
    map(app);
    let knobs = app.world().resource::<LotKnobs>().clone();
    build_village(&mut app.world_mut().resource_mut::<Map>(), &knobs);
}

pub(crate) fn build_village(map: &mut Map, knobs: &LotKnobs) {
    draw_streets(map);
    fill_lots(map, knobs, 22, &[]);
}

/// A vila com grama, árvores e um trecho de rio que se movem: a medição da core-12.
pub fn nature(app: &mut App) {
    village(app);
    app.add_plugins(
        KnobsPlugin::<MotionKnobs>::new("assets/config/motion.ron")
            .validated(MotionKnobs::validate),
    );
    let effects = *app.world().resource::<Effects>();
    let weather = *app.world().resource::<Weather>();
    app.insert_resource(MotionSwitch {
        grass: effects.grass,
        trees: effects.trees,
        water: effects.water,
    });
    let (nature, voxels) = crate::nature::village(app.world().resource::<Map>());
    app.world_mut()
        .resource_mut::<VoxelWorld>()
        .set_overlay(voxels);
    app.insert_resource(nature)
        .add_systems(PostUpdate, report_motion);
    info!("vento: {:?}", weather.level);
}

/// Teclas do playtest da core-12: 5 a 8 escolhem o vento, da calmaria à tempestade; vírgula e ponto
/// deixam tudo mais lento ou mais rápido.
/// ponytail: provisório; quem muda o tempo no jogo é a design-01.
pub fn weather_keys(keys: Res<ButtonInput<KeyCode>>, mut weather: ResMut<Weather>) {
    for (key, level) in [
        (KeyCode::Digit5, WindLevel::Calm),
        (KeyCode::Digit6, WindLevel::Breeze),
        (KeyCode::Digit7, WindLevel::Strong),
        (KeyCode::Digit8, WindLevel::Storm),
    ] {
        if keys.just_pressed(key) {
            weather.level = level;
            info!("vento: {level:?}");
        }
    }
    let step = i32::from(keys.just_pressed(KeyCode::Period))
        - i32::from(keys.just_pressed(KeyCode::Comma));
    if step != 0 {
        weather.speed = (weather.speed + step as f32 * 0.25).clamp(0.25, 2.0);
        info!("velocidade do movimento: {:.0}%", weather.speed * 100.0);
    }
}

fn report_motion(stats: Res<MotionStats>, weather: Res<Weather>, mut lines: ResMut<ReportLines>) {
    if stats.tick_ms.is_empty() || !stats.is_changed() {
        return;
    }
    let mut ms = stats.tick_ms.clone();
    ms.sort_by(f32::total_cmp);
    let at = |part: usize| ms[(ms.len() * part / 100).min(ms.len() - 1)];
    lines.0.insert(
        "movimento_tick (mediana/p95, fora do quadro)".into(),
        format!("{:.2} / {:.2} ms, {} ticks", at(50), at(95), ms.len()),
    );
    let mib = stats.bytes as f64 / (1024.0 * 1024.0);
    lines.0.insert(
        "movimento".into(),
        format!(
            "vento {:?}, {} voxels de grama, {} folhas, {} casas de água, {mib:.1} MiB",
            weather.level, stats.grass, stats.leaves, stats.water
        ),
    );
}

/// Pinta Lotes na beira das Ruas até haver `count`, do meio do mapa para fora. Com um caminho livre
/// em `lane`, na beira dele e do meio dele para fora.
fn fill_lots(map: &mut Map, knobs: &LotKnobs, count: usize, lane: &[u32]) {
    let grid = map.grid().clone();
    let middle = lane.get(lane.len() / 2).map(|&c| grid.center(c));
    let near = |c: u32| grid.center(c).distance(middle.unwrap_or_default());
    let beside = |c: u32| {
        if lane.is_empty() {
            map.is_street(c)
        } else {
            lane.contains(&c)
        }
    };
    let mut starts: Vec<u32> = (0..grid.cells.len() as u32)
        .filter(|&c| !map.is_street(c) && !lane.contains(&c))
        .filter(|&c| {
            let mut around = grid.neighbors[c as usize].into_iter().flatten();
            around.any(beside)
        })
        .collect();
    starts.sort_by(|&a, &b| near(a).total_cmp(&near(b)));
    for start in starts {
        let built = map.lots().len();
        if built == count {
            break;
        }
        let size = [6, 4, 9, 5, 3, 12, 7, 2, 8, 5, 16][built % 11];
        // Cresce em volta da primeira Célula, sempre pela mais próxima dela.
        let mut cells = vec![start];
        while cells.len() < size {
            let next = cells
                .iter()
                .flat_map(|&c| grid.neighbors[c as usize])
                .flatten()
                .filter(|c| !map.is_street(*c) && map.lot_at(*c).is_none() && !cells.contains(c))
                .filter(|c| !lane.contains(c))
                .min_by(|&a, &b| {
                    let far = |c| grid.center(c).distance(grid.center(start));
                    far(a).total_cmp(&far(b))
                });
            let Some(next) = next else { break };
            cells.push(next);
        }
        cells.sort_unstable();
        if map.lot_at(start).is_none()
            && cells.len() == size
            && map.lot_problem(knobs, &cells).is_none()
        {
            let lot = built as u32;
            map.apply(Action::Build { lot, cells });
        }
    }
}

/// Um traçado que se repete sozinho, no lugar do jogador.
#[derive(Resource)]
pub struct Script {
    cells: Vec<u32>,
    /// Segundos desde que a cena ficou pronta.
    clock: Option<f32>,
}

/// Arrastar, segurar e desistir, em segundos.
const SCRIPT: [f32; 3] = [3.0, 1.0, 1.5];

/// As mesmas Ruas e uma nova que se traça e se desfaz sozinha entre duas fileiras de casas: a
/// medição da core-07.
pub fn drag(app: &mut App) {
    streets(app);
    let knobs = app.world().resource::<LotKnobs>().clone();
    let cells = lane(&mut app.world_mut().resource_mut::<Map>(), &knobs);
    app.add_plugins(PreviewPlugin)
        .insert_resource(Script { cells, clock: None })
        .add_systems(Update, play.in_set(Drawing));
}

/// Pinta Lotes dos dois lados de um caminho livre, depois nas Ruas, e devolve as Células do caminho.
fn lane(map: &mut Map, knobs: &LotKnobs) -> Vec<u32> {
    let mut stroke = Stroke::default();
    for point in [Vec2::new(-54.0, -50.0), Vec2::new(-6.0, -48.0)] {
        stroke.extend(map.grid(), point);
    }
    fill_lots(map, knobs, 12, &stroke.cells);
    fill_lots(map, knobs, 30, &[]);
    stroke.cells
}

fn play(
    time: Res<Time>,
    ready: Res<SceneReady>,
    mut script: ResMut<Script>,
    mut builder: ResMut<Builder>,
) {
    let clock = match &mut script.clock {
        Some(clock) => {
            *clock += time.delta_secs();
            *clock
        }
        clock => {
            *clock = ready.0.then_some(0.0);
            return;
        }
    };
    let at = clock % SCRIPT.iter().sum::<f32>();
    let cells = if at < SCRIPT[0] + SCRIPT[1] {
        let count = (at / SCRIPT[0] * script.cells.len() as f32) as usize + 1;
        script.cells[..count.min(script.cells.len())].to_vec()
    } else {
        vec![]
    };
    builder.set_if_neq(Builder::tracing(cells));
}

fn voxel_base(app: &mut App) {
    let effects = *app.world().resource::<Effects>();
    app.add_plugins((
        KnobsPlugin::<VoxelKnobs>::new("assets/config/voxel.ron"),
        KnobsPlugin::<GiKnobs>::new("assets/config/gi.ron"),
        VoxelPlugin,
    ))
    .insert_resource(GiSwitch {
        gi: effects.gi,
        ao: effects.ao,
    })
    // A luz do céu vem dos pontos de luz; somar a do Bevy contaria duas vezes.
    .insert_resource(GlobalAmbientLight::NONE)
    .insert_resource(SceneReady(false))
    .add_systems(PostUpdate, sync_voxels);
}

/// Teclas do playtest da core-03: G liga e desliga a luz indireta, O a oclusão, J e L giram o sol,
/// I e K mudam a altura dele e 1 a 4 escolhem o nível de qualidade de `gi.ron`.
/// ponytail: provisório; a hora do dia é da core-09.
pub fn light_keys(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    switch: Option<ResMut<GiSwitch>>,
    knobs: Option<ResMut<GiKnobs>>,
    mut sun: Single<&mut Transform, With<DirectionalLight>>,
) {
    if let Some(mut switch) = switch {
        if keys.just_pressed(KeyCode::KeyG) {
            switch.gi = !switch.gi;
        }
        if keys.just_pressed(KeyCode::KeyO) {
            switch.ao = !switch.ao;
        }
    }
    let digits = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
    ];
    if let (Some(mut knobs), Some(level)) =
        (knobs, digits.iter().position(|&key| keys.just_pressed(key)))
    {
        knobs.quality = level;
        info!("luz indireta: nível {level}");
    }
    let axis =
        |negative, positive| f32::from(keys.pressed(positive)) - f32::from(keys.pressed(negative));
    let turn = axis(KeyCode::KeyJ, KeyCode::KeyL);
    let lift = axis(KeyCode::KeyK, KeyCode::KeyI);
    if turn != 0.0 || lift != 0.0 {
        let step = 40.0_f32.to_radians() * time.delta_secs();
        let (yaw, pitch, _) = sun.rotation.to_euler(EulerRot::YXZ);
        let pitch = (pitch - lift * step).clamp(-1.5, -0.1);
        sun.rotation = Quat::from_euler(EulerRot::YXZ, yaw + turn * step, pitch, 0.0);
    }
}

/// Passa a câmera ao LOD e os números dos voxels ao relatório (o maior valor do trajeto).
#[allow(clippy::too_many_arguments)]
fn sync_voxels(
    camera: Single<&Transform, With<Camera3d>>,
    stats: Res<VoxelStats>,
    gi: Res<GiStats>,
    mut focus: ResMut<LodFocus>,
    script: Option<Res<Script>>,
    mut ready: ResMut<SceneReady>,
    mut lines: ResMut<ReportLines>,
    mut peak: Local<VoxelStats>,
) {
    focus.0 = camera.translation;
    // O roteiro nunca deixa a fila parada: uma vez pronta, a cena continua pronta.
    ready.0 = stats.pending_chunks == 0 || script.is_some() && ready.0;
    if gi.is_changed() {
        let mib = gi.bytes as f64 / (1024.0 * 1024.0);
        lines.0.insert(
            "luz_indireta".into(),
            format!(
                "{} pontos, {} raios por quadro, {mib:.1} MiB",
                gi.probes, gi.rays_per_frame
            ),
        );
    }
    if stats.faces > peak.faces || stats.mesh_bytes > peak.mesh_bytes {
        peak.faces = peak.faces.max(stats.faces);
        peak.mesh_bytes = peak.mesh_bytes.max(stats.mesh_bytes);
        let mib = peak.mesh_bytes as f64 / (1024.0 * 1024.0);
        lines
            .0
            .insert("voxel_faces (máximo)".into(), peak.faces.to_string());
        lines
            .0
            .insert("voxel_malhas (máximo)".into(), format!("{mib:.1} MiB"));
    }
}

pub fn empty(app: &mut App) {
    app.add_systems(Startup, spawn_empty);
}

fn spawn_empty(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Mesh3d(
            meshes.add(
                Plane3d::default()
                    .mesh()
                    .size(MAP_HALF * 2.0, MAP_HALF * 2.0),
            ),
        ),
        MeshMaterial3d(materials.add(Color::srgb(0.45, 0.55, 0.3))),
    ));

    let cubes = [1.0_f32, 4.0, 10.0].map(|size| {
        (
            size,
            meshes.add(Cuboid::from_length(size)),
            materials.add(Color::srgb(0.85, 0.7 - size * 0.04, 0.55)),
        )
    });
    // Um grupo no centro e cópias espalhadas, para ver escala e desfoque.
    let spots = [
        (0, 0.0, 0.0),
        (1, -6.0, 0.0),
        (2, 12.0, -4.0),
        (0, 3.0, 8.0),
        (1, 8.0, 22.0),
        (2, -24.0, -20.0),
        (1, -18.0, 16.0),
        (0, -3.0, -12.0),
        (2, 36.0, 30.0),
        (1, 30.0, -36.0),
    ];
    for (cube, x, z) in spots {
        let (size, mesh, material) = &cubes[cube];
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(x, size / 2.0, z),
        ));
    }
}

#[cfg(test)]
mod tests {
    use arraial_map::Works;

    use super::*;

    #[test]
    fn a_rua_do_roteiro_passa_por_dez_casas_sem_ser_recusada() {
        let mut map = Map::new(MapKnobs::default());
        draw_streets(&mut map);
        let knobs = LotKnobs::default();
        let cells = lane(&mut map, &knobs);
        for end in 1..=cells.len() {
            let outcome = map.preview(&knobs, Action::Draw(cells[..end].to_vec()));
            assert_eq!(outcome.problem, None, "{end} Células");
        }
        let around = cells.iter().flat_map(|&c| map.grid().neighbors[c as usize]);
        let mut lots: Vec<u32> = around.flatten().filter_map(|c| map.lot_at(c)).collect();
        lots.sort_unstable();
        lots.dedup();
        assert!(lots.len() >= 10, "{} casas", lots.len());
    }
    /// O roteiro inteiro, com os sistemas do jogo menos a tela: a Rua e as casas mudam durante o
    /// arraste, e desistir devolve a cidade de antes.
    #[test]
    fn a_cidade_muda_durante_o_arraste_e_volta_ao_desistir() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(16),
            ))
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<GizmoAsset>>()
            .init_resource::<MapKnobs>()
            .init_resource::<LotKnobs>()
            .init_resource::<HouseKnobs>()
            .init_resource::<WorksKnobs>()
            .init_resource::<VoxelKnobs>()
            .init_resource::<VoxelWorld>()
            .init_resource::<LodFocus>()
            .init_resource::<crate::camera::CameraState>()
            .insert_resource(SceneReady(false))
            .add_plugins((crate::builder::map_plugin, PreviewPlugin))
            .add_systems(Update, play.in_set(Drawing));
        let mut map = Map::new(MapKnobs::default());
        draw_streets(&mut map);
        let cells = lane(&mut map, &LotKnobs::default());
        app.insert_resource(map.clone())
            .insert_resource(Script { cells, clock: None });
        let print = |app: &App| app.world().resource::<VoxelWorld>().fingerprint();
        app.update();
        let before = print(&app);

        app.world_mut().resource_mut::<SceneReady>().0 = true;
        let clock = |app: &App| app.world().resource::<Script>().clock.unwrap_or(0.0);
        while clock(&app) < SCRIPT[0] + SCRIPT[1] - 0.1 {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_ne!(print(&app), before);
        assert_eq!(*app.world().resource::<Map>(), map, "nada foi confirmado");
        // Para o roteiro logo depois de ele desistir e espera a cidade voltar.
        while clock(&app) < SCRIPT[0] + SCRIPT[1] + 0.1 {
            app.update();
        }
        app.world_mut().resource_mut::<Script>().cells.clear();
        for _ in 0..3000 {
            app.update();
            if app.world().resource::<Works>().idle() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(print(&app), before);
    }
}
