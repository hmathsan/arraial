//! Janela mínima para ver a cena de teste: sol com sombras, depth of field e prepass.
//! Tira capturas de perto, média e longe em `target/screenshots/` e fecha.
//! `cargo run -p arraial_voxel --example test_scene`

use std::time::Instant;

use arraial_voxel::{LodFocus, VoxelPlugin, VoxelStats, setup_test_scene};
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::post_process::dof::{DepthOfField, DepthOfFieldMode};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

/// Nome, posição da câmera e ponto observado.
const SHOTS: [(&str, Vec3, Vec3); 3] = [
    (
        "perto",
        Vec3::new(8.0, 11.0, 22.0),
        Vec3::new(2.0, 1.0, 3.0),
    ),
    (
        "media",
        Vec3::new(0.0, 36.0, 52.0),
        Vec3::new(0.0, 0.0, 0.0),
    ),
    (
        "longe",
        Vec3::new(-20.0, 80.0, 115.0),
        Vec3::new(0.0, 0.0, 0.0),
    ),
];

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, VoxelPlugin))
        .insert_resource(ClearColor(Color::srgb_u8(0xa9, 0xc4, 0xd6)))
        .add_systems(Startup, (setup, setup_test_scene))
        .add_systems(Update, shoot)
        .run();
}

fn setup(mut commands: Commands) {
    commands.spawn((
        Camera3d::default(),
        Projection::from(PerspectiveProjection {
            fov: 32f32.to_radians(),
            ..default()
        }),
        Transform::default(),
        Msaa::Off,
        DepthPrepass,
        DepthOfField {
            mode: DepthOfFieldMode::Gaussian,
            aperture_f_stops: 0.2,
            ..default()
        },
        AmbientLight {
            color: Color::srgb_u8(0x9f, 0xc4, 0xee),
            brightness: 600.0,
            ..default()
        },
    ));
    commands.spawn((
        DirectionalLight {
            color: Color::srgb_u8(0xff, 0xc9, 0x8a),
            illuminance: 12_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(-26.0, 22.0, 24.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

#[allow(clippy::too_many_arguments)]
fn shoot(
    mut commands: Commands,
    camera: Single<(&mut Transform, &mut DepthOfField), With<Camera3d>>,
    mut focus: ResMut<LodFocus>,
    stats: Res<VoxelStats>,
    mut shot: Local<usize>,
    mut settled: Local<u32>,
    mut since: Local<Option<Instant>>,
    mut exit: MessageWriter<AppExit>,
) {
    let (mut transform, mut dof) = camera.into_inner();
    let Some(&(name, eye, target)) = SHOTS.get(*shot) else {
        *settled += 1;
        if *settled > 30 {
            exit.write(AppExit::Success);
        }
        return;
    };
    *transform = Transform::from_translation(eye).looking_at(target, Vec3::Y);
    dof.focal_distance = eye.distance(target);
    focus.0 = eye;
    let start = *since.get_or_insert_with(Instant::now);
    // No quadro em que a câmera salta, as estatísticas ainda são as antigas.
    *settled = if stats.pending_chunks == 0 && start.elapsed().as_millis() > 100 {
        *settled + 1
    } else {
        0
    };
    if *settled == 1 {
        info!(
            "{name}: {} faces, {:.1} MiB, fila esvaziada em {:?}",
            stats.faces,
            stats.mesh_bytes as f64 / 1048576.0,
            start.elapsed()
        );
    }
    // Alguns quadros a mais para os pipelines compilarem e as malhas subirem.
    if *settled == 90 {
        std::fs::create_dir_all("target/screenshots").expect("criar target/screenshots");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(format!(
                "target/screenshots/core-02-{name}.png"
            )));
        *shot += 1;
        *settled = 0;
        *since = None;
    }
}
