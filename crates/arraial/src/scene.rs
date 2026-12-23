//! Registro de cenas e a cena de teste "empty".

use std::collections::BTreeMap;

use arraial_voxel::{LodFocus, VoxelKnobs, VoxelPlugin, VoxelStats, setup_test_scene};
use bevy::prelude::*;

use crate::camera::MAP_HALF;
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

/// Cena da core-02: cerca de 50 casas em voxels.
pub fn voxels(app: &mut App) {
    app.add_plugins((
        KnobsPlugin::<VoxelKnobs>::new("assets/config/voxel.ron"),
        VoxelPlugin,
    ))
    .insert_resource(SceneReady(false))
    .add_systems(Startup, setup_test_scene)
    .add_systems(PostUpdate, sync_voxels);
}

/// Passa a câmera ao LOD e os números dos voxels ao relatório (o maior valor do trajeto).
fn sync_voxels(
    camera: Single<&Transform, With<Camera3d>>,
    stats: Res<VoxelStats>,
    mut focus: ResMut<LodFocus>,
    mut ready: ResMut<SceneReady>,
    mut lines: ResMut<ReportLines>,
    mut peak: Local<VoxelStats>,
) {
    focus.0 = camera.translation;
    ready.0 = stats.pending_chunks == 0;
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
