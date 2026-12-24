//! Registro de cenas e a cena de teste "empty".

use std::collections::BTreeMap;

use arraial_map::{Action, LotKnobs, Map, MapKnobs, Stroke};
use arraial_voxel::{
    GiKnobs, GiStats, GiSwitch, LodFocus, VoxelKnobs, VoxelPlugin, VoxelStats, setup_test_scene,
};
use bevy::prelude::*;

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

/// Mapa da core-04 e da core-05, sem nada construído.
pub fn map(app: &mut App) {
    voxel_base(app);
    app.add_plugins((
        KnobsPlugin::<MapKnobs>::new("assets/config/map.ron").validated(MapKnobs::validate),
        KnobsPlugin::<LotKnobs>::new("assets/config/lot.ron").validated(LotKnobs::validate),
    ))
    .add_plugins(crate::builder::map_plugin);
    let map = Map::new(app.world().resource::<MapKnobs>().clone());
    app.insert_resource(map);
    // O mundo nasce com o tamanho de pedaço zero: o primeiro quadro o gera (`builder::rebuild`).
}

/// O mesmo mapa com algumas Ruas prontas, para medir e comparar.
pub fn streets(app: &mut App) {
    map(app);
    let mut map = app.world_mut().resource_mut::<Map>();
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
fn sync_voxels(
    camera: Single<&Transform, With<Camera3d>>,
    stats: Res<VoxelStats>,
    gi: Res<GiStats>,
    mut focus: ResMut<LodFocus>,
    mut ready: ResMut<SceneReady>,
    mut lines: ResMut<ReportLines>,
    mut peak: Local<VoxelStats>,
) {
    focus.0 = camera.translation;
    ready.0 = stats.pending_chunks == 0;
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
