//! Construir no mapa (core-04): mostrar a Malha, traçar e apagar Ruas.
//!
//! Controles: B liga e desliga a construção; arrastar com o botão esquerdo traça uma Rua; com Shift,
//! apaga; Esc cancela o traçado.

use arraial_map::{Action, Map, MapKnobs, Stroke};
use arraial_voxel::{VoxelKnobs, VoxelWorld};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::camera::{CameraControl, CameraState};

/// Folga da câmera sobre o chão, em metros.
const CLEARANCE: f32 = 1.0;
/// Altura da Malha e da prévia sobre o chão: acima dos degraus de voxel.
const LIFT: f32 = 0.12;

/// O que o mapa precisa em qualquer modo, inclusive na medição.
pub fn map_plugin(app: &mut App) {
    app.add_systems(
        Update,
        (
            rebuild,
            follow_ground
                .after(CameraControl)
                .before(crate::camera::apply),
        )
            .run_if(resource_exists::<Map>),
    );
}

/// Entrada do jogador; o modo de medição não a adiciona.
pub fn input_plugin(app: &mut App) {
    app.init_resource::<Builder>()
        .add_systems(Startup, spawn_overlay)
        .add_systems(
            Update,
            (control.after(rebuild), draw)
                .chain()
                .run_if(resource_exists::<Map>),
        );
}

#[derive(Resource, Default, PartialEq, Clone)]
pub struct Builder {
    active: bool,
    erase: bool,
    /// Traçado em andamento.
    stroke: Option<Stroke>,
    /// Célula sob o cursor.
    hover: Option<u32>,
}

/// Refaz o mapa quando os knobs mudam e o mundo quando o tamanho do pedaço muda.
fn rebuild(
    mut commands: Commands,
    knobs: Res<MapKnobs>,
    voxel: Res<VoxelKnobs>,
    mut map: ResMut<Map>,
    mut world: ResMut<VoxelWorld>,
) {
    let resized = world.chunk_size() != voxel.applied_chunk_size() as i32;
    let changed = *knobs != *map.knobs();
    if !resized && !changed {
        return;
    }
    if changed {
        let mut actions = map.actions();
        if !knobs.same_grid(map.knobs()) && !actions.is_empty() {
            warn!("a Malha mudou: as Ruas foram apagadas");
            actions = &[];
        }
        *map = Map::replay(knobs.clone(), actions);
    }
    if resized {
        world.reset(&mut commands, voxel.applied_chunk_size());
    }
    map.voxelize_all(&mut world);
}

/// Mantém o foco no chão e a câmera fora das colinas.
fn follow_ground(map: Res<Map>, mut state: ResMut<CameraState>) {
    let mut pose = state.target;
    pose.height = map.surface(pose.focus);
    let camera = pose.transform().translation;
    pose.height += (map.surface(camera.xz()) + CLEARANCE - camera.y).max(0.0);
    state.target.height = pose.height;
}

fn control(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform)>,
    mut builder: ResMut<Builder>,
    mut map: ResMut<Map>,
    mut world: ResMut<VoxelWorld>,
) {
    let mut next = builder.clone();
    if keys.just_pressed(KeyCode::KeyB) {
        next = Builder {
            active: !builder.active,
            ..default()
        };
    }
    if keys.just_pressed(KeyCode::Escape) || !window.focused {
        next.stroke = None;
    }
    if next.active {
        let (camera, at) = *camera;
        let point = window
            .cursor_position()
            .and_then(|cursor| camera.viewport_to_world(at, cursor).ok())
            .and_then(|ray| map.raycast(ray.origin, *ray.direction));
        if next.stroke.is_none() {
            next.erase = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        }
        if buttons.just_pressed(MouseButton::Left) {
            next.stroke = Some(if next.erase {
                Stroke::erasing()
            } else {
                Stroke::default()
            });
        }
        // Os índices das Células não mudam com o relaxamento, só as posições.
        if let (Some(stroke), Some(point)) = (&mut next.stroke, point) {
            stroke.extend(map.grid(), point);
        }
        next.hover = point.and_then(|p| map.grid().cell_at(p));
        if !buttons.pressed(MouseButton::Left)
            && let Some(stroke) = next.stroke.take()
        {
            let action = if next.erase {
                Action::Erase(stroke.cells)
            } else {
                Action::Draw(stroke.cells)
            };
            let areas = map.apply(action);
            map.voxelize(&mut world, &areas);
        }
    }
    builder.set_if_neq(next);
}

/// As linhas da Malha, o preenchimento da prévia e a ajuda.
#[derive(Component)]
struct Lines;
#[derive(Component)]
struct Fill;
#[derive(Component)]
struct Help;

fn spawn_overlay(
    mut commands: Commands,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Lines,
        Gizmo {
            handle: gizmos.add(GizmoAsset::default()),
            line_config: GizmoLineConfig {
                width: 1.5,
                ..default()
            },
            depth_bias: 0.0,
        },
    ));
    commands.spawn((
        Fill,
        Mesh3d(meshes.add(fill_mesh(&[]))),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            cull_mode: None,
            ..default()
        })),
        bevy::camera::visibility::NoFrustumCulling,
        bevy::light::NotShadowCaster,
        bevy::light::NotShadowReceiver,
    ));
    commands.spawn((
        Help,
        Text::default(),
        TextFont::from_font_size(15.0),
        TextShadow {
            offset: Vec2::splat(1.5),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            left: px(14),
            bottom: px(12),
            ..default()
        },
    ));
}

/// Pontos por lado de uma Célula na prévia.
const PATCH: u32 = 6;

fn fill_mesh(patches: &[Vec<Vec3>]) -> Mesh {
    let mut indices = Vec::new();
    for i in 0..patches.len() as u32 {
        for v in 0..PATCH - 1 {
            for u in 0..PATCH - 1 {
                let a = i * PATCH * PATCH + v * PATCH + u;
                indices.extend([a, a + PATCH, a + 1, a + 1, a + PATCH, a + PATCH + 1]);
            }
        }
    }
    let positions: Vec<Vec3> = patches.concat();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 1.0, 0.0]; positions.len()],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices))
}

/// Redesenha a Malha e a prévia quando algo muda.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw(
    builder: Res<Builder>,
    map: Res<Map>,
    lines: Single<&Gizmo, With<Lines>>,
    fill: Single<(&Mesh3d, &MeshMaterial3d<StandardMaterial>), With<Fill>>,
    mut help: Single<&mut Text, With<Help>>,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut drawn: Local<Option<(bool, bool, Vec<u32>, Option<u32>)>>,
) {
    // Mover o mouse dentro da mesma Célula não muda nada na tela.
    let mut cells = builder.stroke.as_ref().map_or(vec![], |s| s.cells.clone());
    if builder.erase {
        // Uma Célula repetida ficaria com a cor dobrada.
        cells.sort_unstable();
        cells.dedup();
    }
    let hover = builder.hover.filter(|_| cells.is_empty());
    let now = Some((builder.active, builder.erase, cells.clone(), hover));
    if *drawn == now && !map.is_changed() {
        return;
    }
    *drawn = now;
    help.0 = match (builder.active, builder.erase) {
        (false, _) => "B: construir".into(),
        (true, false) => "Arrastar: nova Rua   Shift: apagar   Esc: cancelar   B: sair".into(),
        (true, true) => "Arrastar: apagar Rua   Esc: cancelar   B: sair".into(),
    };
    // A prévia é o resultado exato: a mesma ação aplicada a uma cópia.
    let mut preview = std::borrow::Cow::Borrowed(&*map);
    if !cells.is_empty() && !builder.erase {
        preview.to_mut().apply(Action::Draw(cells.clone()));
    }
    let previewing = matches!(preview, std::borrow::Cow::Owned(_));
    // O chão que se vê ainda é o antigo: onde a Rua vai cortar, a prévia fica por cima dele.
    let point = |cell: u32, u: f32, v: f32| {
        let mut p = preview.point(cell, Vec2::new(u, v));
        if previewing {
            p.y = p.y.max(map.surface_near(cell, p.xz()));
        }
        p + Vec3::Y * LIFT
    };

    if let Some(mut asset) = gizmos.get_mut(&lines.handle) {
        asset.clear();
        let grid = preview.grid();
        let shown = if builder.active { grid.cells.len() } else { 0 };
        for (c, cell) in grid.cells.iter().enumerate().take(shown) {
            for k in 0..4 {
                // Cada aresta uma vez só.
                if cell[k] > cell[(k + 1) % 4] && grid.neighbors[c][k].is_some() {
                    continue;
                }
                let at = |t: f32| match k {
                    0 => point(c as u32, t, 0.0),
                    1 => point(c as u32, 1.0, t),
                    2 => point(c as u32, 1.0 - t, 1.0),
                    _ => point(c as u32, 0.0, 1.0 - t),
                };
                asset.linestrip(
                    (0..=4).map(|i| at(i as f32 / 4.0)),
                    Color::srgba(1.0, 0.97, 0.8, 0.35),
                );
            }
        }
    }

    let shown = if cells.is_empty() {
        hover.as_slice()
    } else {
        &cells
    };
    let last = (PATCH - 1) as f32;
    let patches: Vec<Vec<Vec3>> = shown
        .iter()
        .map(|&c| {
            (0..PATCH * PATCH)
                .map(|i| point(c, (i % PATCH) as f32 / last, (i / PATCH) as f32 / last))
                .collect()
        })
        .collect();
    let (mesh, material) = *fill;
    let _ = meshes.insert(&mesh.0, fill_mesh(&patches));
    let color = match (builder.erase, cells.is_empty()) {
        (false, true) => Color::srgba(1.0, 0.95, 0.75, 0.25),
        (false, false) => Color::srgba(1.0, 0.75, 0.35, 0.5),
        (true, _) => Color::srgba(0.9, 0.25, 0.15, 0.5),
    };
    if materials
        .get(&material.0)
        .is_some_and(|m| m.base_color != color)
        && let Some(mut material) = materials.get_mut(&material.0)
    {
        material.base_color = color;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{CameraKnobs, MAP_HALF, Pose};

    fn app() -> App {
        let mut app = App::new();
        let knobs = MapKnobs {
            hill_height: 6.0,
            hill_size: 25.0,
            ..default()
        };
        app.insert_resource(Map::new(knobs.clone()))
            .insert_resource(knobs)
            .init_resource::<VoxelKnobs>()
            .init_resource::<VoxelWorld>()
            .init_resource::<CameraState>()
            .add_systems(Update, (rebuild, follow_ground));
        app
    }

    #[test]
    fn camera_stays_above_the_hills() {
        let mut app = app();
        let k = CameraKnobs::default();
        for i in 0..200 {
            let along = |step: f32| (i as f32 * step).rem_euclid(2.0 * MAP_HALF) - MAP_HALF;
            app.world_mut().resource_mut::<CameraState>().target = Pose {
                focus: Vec2::new(along(17.3), along(29.9)),
                height: 0.0,
                yaw: i as f32,
                pitch: k.min_pitch.to_radians(),
                distance: k.min_distance,
            };
            app.update();
            let pose = app.world().resource::<CameraState>().target;
            let map = app.world().resource::<Map>();
            let camera = pose.transform().translation;
            assert!(camera.y >= map.surface(camera.xz()) + CLEARANCE - 1e-3);
            assert!(pose.height >= map.surface(pose.focus) - 1e-3);
        }
    }

    #[test]
    fn knobs_rebuild_the_map_and_keep_streets_when_the_grid_is_the_same() {
        let mut app = app();
        app.update();
        let cells = vec![
            0,
            app.world().resource::<Map>().grid().neighbors[0][1].unwrap(),
        ];
        let mut map = app.world_mut().resource_mut::<Map>();
        map.apply(Action::Draw(cells.clone()));
        let print = |app: &App| app.world().resource::<VoxelWorld>().fingerprint();
        let old = print(&app);

        app.world_mut().resource_mut::<MapKnobs>().hill_height = 2.0;
        app.update();
        assert!(app.world().resource::<Map>().is_street(cells[0]));
        assert_ne!(print(&app), old);

        app.world_mut().resource_mut::<MapKnobs>().seed = 9;
        app.world_mut().resource_mut::<VoxelKnobs>().chunk_size = 64;
        app.update();
        assert!(app.world().resource::<Map>().actions().is_empty());
        assert_eq!(app.world().resource::<VoxelWorld>().chunk_size(), 64);
    }
}
