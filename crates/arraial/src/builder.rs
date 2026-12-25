//! Construir no mapa: mostrar a Malha, traçar e apagar Ruas (core-04), pintar Lotes (core-05) e ver
//! a cidade se ajustar enquanto o player arrasta (core-07).
//!
//! Controles: B liga e desliga a construção e Tab troca entre Rua e Lote. Arrastar com o botão
//! esquerdo traça ou pinta; com Shift, apaga; Delete remove o Lote sob o cursor e V sorteia outra versão
//! da casa dele; Esc cancela.

use arraial_map::{
    Action, HouseKnobs, LotKnobs, Map, MapKnobs, Outcome, Stroke, Works, WorksKnobs,
};
use arraial_voxel::{LodFocus, VoxelKnobs, VoxelWorld};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::tasks::{ComputeTaskPool, ParallelSlice};
use bevy::window::PrimaryWindow;

use crate::camera::{CameraControl, CameraState};

/// Folga da câmera sobre o chão, em metros.
const CLEARANCE: f32 = 1.0;
/// Altura da Malha e da prévia sobre o chão: acima dos degraus de voxel.
const LIFT: f32 = 0.12;
/// Os contornos ficam por cima das linhas da Malha, que passam no mesmo lugar.
const IN_FRONT: f32 = -0.002;
/// Comprimento da seta da Fachada, em metros.
const ARROW: f32 = 2.2;

/// O que o mapa precisa em qualquer modo, inclusive na medição.
pub fn map_plugin(app: &mut App) {
    app.init_resource::<Works>()
        .init_resource::<Preview>()
        .add_systems(
            Update,
            (
                (rebuild, work).chain(),
                follow_ground
                    .after(CameraControl)
                    .before(crate::camera::apply),
            )
                .run_if(resource_exists::<Map>),
        );
}

/// O traçado em andamento e o que se desenha dele.
pub struct PreviewPlugin;

impl Plugin for PreviewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Builder>()
            .add_systems(Startup, spawn_overlay)
            .add_systems(
                Update,
                (preview, draw)
                    .chain()
                    .after(Drawing)
                    .after(rebuild)
                    .before(work)
                    .run_if(resource_exists::<Map>),
            );
    }
}

/// Quem muda o [`Builder`]: o jogador ou o roteiro da cena `drag`.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Drawing;

/// Entrada do jogador; o modo de medição não a adiciona.
pub fn input_plugin(app: &mut App) {
    if !app.is_plugin_added::<PreviewPlugin>() {
        app.add_plugins(PreviewPlugin);
    }
    app.add_systems(
        Update,
        (control.in_set(Drawing).after(rebuild), follow_cursor)
            .run_if(resource_exists::<Map>.and_then(not(resource_exists::<crate::scene::Script>))),
    );
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Tool {
    #[default]
    Street,
    Lot,
}

#[derive(Resource, Default, PartialEq, Clone)]
pub struct Builder {
    active: bool,
    tool: Tool,
    erase: bool,
    /// Traçado em andamento.
    stroke: Option<Stroke>,
    /// Célula sob o cursor.
    hover: Option<u32>,
}

/// O que o traçado em andamento faria. A prévia e a confirmação usam a mesma conta.
#[derive(Resource, Default)]
pub struct Preview(Option<(Action, Outcome)>);

impl Preview {
    /// O mapa que a cidade já mostra durante o arraste: o de uma Rua que pode ser confirmada.
    /// Um Lote só vira obra ao soltar o botão.
    fn live(&self) -> Option<&Map> {
        let (action, outcome) = self.0.as_ref()?;
        let street = matches!(action, Action::Draw(_) | Action::Erase(_));
        (street && outcome.problem.is_none()).then_some(&outcome.map)
    }

    /// O mapa sobre o qual a Malha e os Lotes são desenhados. Uma Rua recusada não muda o chão que
    /// se vê: ela é desenhada por cima dele.
    fn shown<'a>(&'a self, map: &'a Map, tool: Tool) -> &'a Map {
        match &self.0 {
            Some((_, outcome)) if outcome.problem.is_none() || tool != Tool::Street => &outcome.map,
            _ => map,
        }
    }
}

impl Builder {
    /// Uma Rua sendo traçada pelas Células `cells`.
    pub fn tracing(cells: Vec<u32>) -> Self {
        Self {
            active: true,
            stroke: Some(cells.into()),
            ..default()
        }
    }

    /// O que soltar o botão agora faria.
    fn action(&self, map: &Map) -> Option<Action> {
        let cells = &self.stroke.as_ref()?.cells;
        let (lot, cells) = match (self.tool, self.erase) {
            (Tool::Street, false) => return Some(Action::Draw(cells.clone())),
            (Tool::Street, true) => return Some(Action::Erase(cells.clone())),
            (Tool::Lot, false) => map.painted(cells)?,
            (Tool::Lot, true) => map.trimmed(cells)?,
        };
        Some(Action::Build { lot, cells })
    }

    /// Mover o mouse dentro da mesma Célula não muda nada na tela.
    fn looks_like(&self, other: &Self) -> bool {
        let key = |b: &Self| {
            let cells = b.stroke.as_ref().map(|s| s.cells.clone());
            (b.active, b.tool, b.erase, b.hover, cells)
        };
        key(self) == key(other)
    }

    /// Células a destacar: as do traçado ou, sem ele, o que está sob o cursor.
    fn marked(&self, map: &Map, action: Option<&Action>) -> Vec<u32> {
        let lot = |lot: &u32| map.lots().get(lot).map_or(vec![], |l| l.cells.clone());
        let mut cells = match action {
            Some(Action::Build { lot: id, cells }) if self.erase => {
                let mut removed = lot(id);
                removed.retain(|c| !cells.contains(c));
                removed
            }
            Some(Action::Build { cells, .. }) => cells.clone(),
            Some(Action::Draw(cells)) => cells.clone(),
            Some(Action::Erase(cells)) => {
                let free = cells.iter().copied().filter(|&c| map.lot_at(c).is_none());
                free.collect()
            }
            Some(Action::Vary(_)) => vec![],
            None if self.stroke.is_some() => vec![],
            None => match self.hover {
                Some(c) if self.tool == Tool::Lot => map.lot_at(c).map_or(vec![c], |id| lot(&id)),
                hover => hover.into_iter().collect(),
            },
        };
        // Uma Célula repetida ficaria com a cor dobrada.
        cells.sort_unstable();
        cells.dedup();
        cells
    }
}

/// Refaz o mapa quando os knobs mudam e o mundo quando o tamanho do pedaço muda.
fn rebuild(
    mut commands: Commands,
    knobs: Res<MapKnobs>,
    voxel: Res<VoxelKnobs>,
    houses: Res<HouseKnobs>,
    mut map: ResMut<Map>,
    mut works: ResMut<Works>,
    mut world: ResMut<VoxelWorld>,
) {
    let resized = world.chunk_size() != voxel.applied_chunk_size() as i32;
    let changed = *knobs != *map.knobs();
    if !resized && !changed && !houses.is_changed() {
        return;
    }
    if changed {
        let mut actions = map.actions();
        if !knobs.same_grid(map.knobs()) && !actions.is_empty() {
            warn!("a Malha mudou: as Ruas e os Lotes foram apagados");
            actions = &[];
        }
        *map = Map::replay(knobs.clone(), actions);
    }
    if resized {
        world.reset(&mut commands, voxel.applied_chunk_size());
    }
    works.finish(&map, &houses, &mut world);
    // Um traçado em andamento volta a valer sobre o mundo refeito.
    map.set_changed();
}

/// Leva a cidade, aos poucos, ao mapa confirmado ou ao da prévia de uma Rua.
#[allow(clippy::too_many_arguments)]
fn work(
    map: Res<Map>,
    preview: Res<Preview>,
    knobs: Res<WorksKnobs>,
    focus: Res<LodFocus>,
    time: Res<Time>,
    mut works: ResMut<Works>,
    mut world: ResMut<VoxelWorld>,
) {
    if map.is_changed() || preview.is_changed() {
        works.aim(preview.live().unwrap_or(&map), &world);
    }
    works.step(&knobs, focus.0.xz(), time.delta_secs(), &mut world);
}

/// Refaz a conta da prévia quando o traçado, o mapa ou os limites mudam.
fn preview(
    builder: Res<Builder>,
    map: Res<Map>,
    knobs: Res<LotKnobs>,
    mut preview: ResMut<Preview>,
    mut last: Local<Option<Builder>>,
) {
    let same = last.as_ref().is_some_and(|old| builder.looks_like(old));
    if same && !map.is_changed() && !knobs.is_changed() {
        return;
    }
    *last = Some(builder.clone());
    let next = builder.action(&map).map(|action| {
        let outcome = map.preview(&knobs, action.clone());
        (action, outcome)
    });
    if next.is_some() || preview.0.is_some() {
        preview.0 = next;
    }
}

/// Mantém o foco no chão e a câmera fora das colinas.
fn follow_ground(map: Res<Map>, mut state: ResMut<CameraState>) {
    let mut pose = state.target;
    pose.height = map.surface(pose.focus);
    let camera = pose.transform().translation;
    pose.height += (map.surface(camera.xz()) + CLEARANCE - camera.y).max(0.0);
    state.target.height = pose.height;
}

#[allow(clippy::too_many_arguments)]
fn control(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform)>,
    knobs: Res<LotKnobs>,
    mut builder: ResMut<Builder>,
    mut map: ResMut<Map>,
) {
    let mut next = builder.clone();
    if keys.just_pressed(KeyCode::KeyB) {
        next = Builder {
            active: !builder.active,
            tool: builder.tool,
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
            if keys.just_pressed(KeyCode::Tab) {
                next.tool = match next.tool {
                    Tool::Street => Tool::Lot,
                    Tool::Lot => Tool::Street,
                };
            }
        }
        if buttons.just_pressed(MouseButton::Left) {
            next.stroke = Some(if next.erase || next.tool == Tool::Lot {
                Stroke::brush()
            } else {
                Stroke::default()
            });
        }
        // Os índices das Células não mudam com o relaxamento, só as posições.
        if let (Some(stroke), Some(point)) = (&mut next.stroke, point) {
            stroke.extend(map.grid(), point);
        }
        next.hover = point.and_then(|p| map.grid().cell_at(p));
        if next.stroke.is_none() {
            let lot = next
                .hover
                .filter(|_| next.tool == Tool::Lot)
                .and_then(|c| map.lot_at(c));
            let action = if keys.just_pressed(KeyCode::Delete) {
                lot.map(|lot| Action::Build { lot, cells: vec![] })
            } else if keys.just_pressed(KeyCode::KeyV) {
                lot.map(Action::Vary)
            } else {
                None
            };
            if let Some(action) = action {
                map.apply(action);
            }
        } else if !buttons.pressed(MouseButton::Left) {
            let outcome = next.action(&map).map(|action| map.preview(&knobs, action));
            next.stroke = None;
            if let Some(outcome) = outcome.filter(|o| o.problem.is_none()) {
                map.set_if_neq(outcome.map);
            }
        }
    }
    builder.set_if_neq(next);
}

/// O que se desenha por cima do mapa.
#[derive(Resource)]
struct Overlay {
    /// Linhas da Malha.
    grid: Entity,
    /// Contorno dos Lotes e o lado da Fachada de cada um.
    lots: Entity,
    facades: Entity,
    /// Células em destaque.
    fill: (Entity, Handle<Mesh>, Handle<StandardMaterial>),
    help: Entity,
    /// Junto ao cursor: por que o Lote não pode ser confirmado.
    reason: Entity,
}

fn spawn_overlay(
    mut commands: Commands,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
    meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut lines = |depth_bias: f32| {
        let gizmo = Gizmo {
            handle: gizmos.add(GizmoAsset::default()),
            line_config: GizmoLineConfig {
                width: 1.5,
                ..default()
            },
            depth_bias,
        };
        commands.spawn(gizmo).id()
    };
    let (grid, lots, facades) = (lines(0.0), lines(IN_FRONT), lines(IN_FRONT));
    let mesh = meshes.reserve_handle();
    let material = materials.add(StandardMaterial {
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    let fill = commands
        .spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Visibility::Hidden,
            bevy::camera::visibility::NoFrustumCulling,
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ))
        .id();
    let mut text = |size: f32| {
        let node = Node {
            position_type: PositionType::Absolute,
            left: px(14),
            ..default()
        };
        let shadow = TextShadow {
            offset: Vec2::splat(1.5),
            ..default()
        };
        let font = TextFont::from_font_size(size);
        commands.spawn((Text::default(), font, shadow, node)).id()
    };
    let (help, reason) = (text(15.0), text(18.0));
    commands
        .entity(help)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.bottom = px(12);
        });
    commands.insert_resource(Overlay {
        grid,
        lots,
        facades,
        fill: (fill, mesh, material),
        help,
        reason,
    });
}

fn follow_cursor(
    window: Single<&Window, With<PrimaryWindow>>,
    overlay: Res<Overlay>,
    mut nodes: Query<&mut Node>,
) {
    if let (Some(at), Ok(mut node)) = (window.cursor_position(), nodes.get_mut(overlay.reason)) {
        // Sem sair da janela nem cobrir a ajuda.
        let left = px((at.x + 20.0).min(window.width() - 460.0).max(0.0));
        let top = px((at.y + 16.0).min(window.height() - 60.0).max(0.0));
        if (node.left, node.top) != (left, top) {
            (node.left, node.top) = (left, top);
        }
    }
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

const UNITS: [Vec2; 4] = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];

/// Pontos ao longo do lado `k` de uma Célula, logo acima do chão.
fn edge(map: &Map, (cell, k): (u32, usize)) -> impl Iterator<Item = Vec3> {
    let at = move |i: u32| UNITS[k].lerp(UNITS[(k + 1) % 4], i as f32 / 4.0);
    (0..=4).map(move |i| map.point(cell, at(i)) + Vec3::Y * LIFT)
}

/// Redesenha as linhas da Malha inteira: ela muda a cada Célula do traçado.
fn draw_grid(map: &Map, active: bool, asset: &mut GizmoAsset) {
    asset.clear();
    if !active {
        return;
    }
    let grid = map.grid();
    let cells: Vec<u32> = (0..grid.cells.len() as u32).collect();
    let edges = cells.par_chunk_map(ComputeTaskPool::get_or_init(default), 256, |_, cells| {
        let sides = cells.iter().flat_map(|&c| (0..4).map(move |k| (c, k)));
        sides
            .filter(|&(c, k)| {
                // Cada aresta uma vez só.
                let cell = grid.cells[c as usize];
                cell[k] <= cell[(k + 1) % 4] || grid.neighbors[c as usize][k].is_none()
            })
            .map(|side| edge(map, side).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    });
    for strip in edges.into_iter().flatten() {
        asset.linestrip(strip, Color::srgba(1.0, 0.97, 0.8, 0.35));
    }
}

/// Redesenha a Malha, os Lotes e a prévia quando algo muda.
#[allow(clippy::too_many_arguments)]
fn draw(
    builder: Res<Builder>,
    map: Res<Map>,
    preview: Res<Preview>,
    knobs: Res<LotKnobs>,
    overlay: Res<Overlay>,
    mut lines: Query<&mut Gizmo>,
    mut texts: Query<&mut Text>,
    mut shown: Query<&mut Visibility>,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut drawn: Local<Option<Builder>>,
    mut grid_due: Local<bool>,
) {
    // As linhas da Malha são a parte mais pesada: ficam para o quadro seguinte ao da prévia.
    if std::mem::take(&mut *grid_due)
        && let Ok(gizmo) = lines.get(overlay.grid)
        && let Some(mut asset) = gizmos.get_mut(&gizmo.handle)
    {
        let shown = preview.shown(&map, builder.tool);
        draw_grid(shown, builder.active, &mut asset);
    }
    let same = drawn.as_ref().is_some_and(|old| builder.looks_like(old));
    if same && !map.is_changed() && !knobs.is_changed() {
        return;
    }
    *drawn = Some(builder.clone());
    *grid_due = true;

    let action = preview.0.as_ref().map(|(action, _)| action);
    let outcome = preview.0.as_ref().map(|(_, outcome)| outcome);
    let problem = outcome.and_then(|o| o.problem.as_ref());
    let help = match (builder.active, builder.tool, builder.erase) {
        (false, ..) => "B: construir",
        (_, Tool::Street, false) => {
            "RUA   Arrastar: nova Rua   Shift: apagar   Tab: Lote   Esc: cancelar   B: sair"
        }
        (_, Tool::Street, true) => "RUA   Arrastar: apagar Rua   Esc: cancelar   B: sair",
        (_, Tool::Lot, false) => {
            "LOTE   Arrastar: pintar ou aumentar   Shift: retirar   Delete: remover   V: outra versao   Tab: Rua   Esc: cancelar   B: sair"
        }
        (_, Tool::Lot, true) => "LOTE   Arrastar: retirar do Lote   Esc: cancelar   B: sair",
    };
    for (entity, text) in [
        (overlay.help, help.to_owned()),
        (
            overlay.reason,
            problem.map_or(String::new(), |(p, _)| p.to_string()),
        ),
    ] {
        if let Ok(mut old) = texts.get_mut(entity) {
            old.0 = text;
        }
    }

    let marked = if builder.active {
        builder.marked(&map, action)
    } else {
        vec![]
    };
    let preview = preview.shown(&map, builder.tool);
    let point = |cell: u32, uv: Vec2| preview.point(cell, uv) + Vec3::Y * LIFT;
    let units = UNITS;
    let edge = |side: (u32, usize)| edge(preview, side);
    let grid = preview.grid();
    // Onde a Rua não usa um canto da Célula dela, o contorno do Lote avança até ela.
    let corners: Vec<(u32, u32, usize, Vec2)> = preview
        .lots()
        .keys()
        .filter(|_| builder.active)
        .flat_map(|&lot| {
            let filled = preview.filled_corners(lot).into_iter();
            filled.map(move |(street, k, end)| (lot, street, k, end))
        })
        .collect();
    let border = |(cell, k): (u32, usize)| -> Vec<Vec3> {
        let ends = grid.neighbors[cell as usize][k].and_then(|street| {
            let k = grid.shared_edge(street, cell)?;
            let corner = |c: usize| {
                let mut found = corners.iter().filter(|f| (f.1, f.2) == (street, c));
                found.next().map(|f| f.3)
            };
            let (a, b) = (corner(k), corner((k + 1) % 4));
            (a.is_some() || b.is_some()).then(|| {
                let (a, b) = (a.unwrap_or(units[k]), b.unwrap_or(units[(k + 1) % 4]));
                (street, a, b)
            })
        });
        match ends {
            Some((street, a, b)) => (0..=4)
                .map(|i| point(street, a.lerp(b, i as f32 / 4.0)))
                .collect(),
            None => edge((cell, k)).collect(),
        }
    };

    let mut sheet = |entity: Entity, width: f32, paint: &dyn Fn(&mut GizmoAsset)| {
        if let Ok(mut gizmo) = lines.get_mut(entity)
            && let Some(mut asset) = gizmos.get_mut(&gizmo.handle)
        {
            asset.clear();
            paint(&mut asset);
            if gizmo.line_config.width != width {
                gizmo.line_config.width = width;
            }
        }
    };
    let [normal, front, invalid] =
        [knobs.color, knobs.facade_color, knobs.invalid_color].map(Color::srgb_from_array);
    let bad = |lot: u32| problem.is_some_and(|(_, lots)| lots.contains(&lot));
    let facades: Vec<_> = preview
        .lots()
        .iter()
        .filter(|_| builder.active)
        .map(|(&id, lot)| (id, lot, preview.facade(&lot.cells)))
        .collect();
    sheet(overlay.lots, knobs.line_width, &|asset| {
        for (id, lot, facade) in &facades {
            let color = if bad(*id) { invalid } else { normal };
            for e in grid.outline(&lot.cells).into_iter().flatten() {
                if bad(*id) || facade.as_ref().is_none_or(|f| !f.edges.contains(&e)) {
                    asset.linestrip(border(e), color);
                }
            }
        }
    });
    sheet(overlay.facades, knobs.facade_width, &|asset| {
        for (id, _, facade) in &facades {
            let Some(facade) = facade.as_ref().filter(|_| !bad(*id)) else {
                continue;
            };
            for &e in &facade.edges {
                asset.linestrip(border(e), front);
            }
            // Uma seta no meio do lado mostra para onde a casa vai olhar.
            let middles: Vec<Vec3> = facade
                .edges
                .iter()
                .filter_map(|&e| border(e).get(2).copied())
                .collect();
            let center = middles.iter().sum::<Vec3>() / middles.len() as f32;
            let start = middles
                .into_iter()
                .min_by(|a, b| a.distance(center).total_cmp(&b.distance(center)));
            if let Some(start) = start {
                let end = start.xz() + facade.direction * ARROW;
                let end = Vec3::new(end.x, start.y.max(preview.surface(end) + LIFT), end.y);
                asset.arrow(start, end, front).with_tip_length(ARROW * 0.4);
            }
        }
    });

    let last = (PATCH - 1) as f32;
    let mut patches: Vec<Vec<Vec3>> = marked
        .iter()
        .map(|&c| {
            (0..PATCH * PATCH)
                .map(|i| point(c, Vec2::new((i % PATCH) as f32, (i / PATCH) as f32) / last))
                .collect()
        })
        .collect();
    if builder.tool == Tool::Lot && !builder.erase {
        for &(lot, street, k, end) in &corners {
            if !marked.iter().any(|&c| preview.lot_at(c) == Some(lot)) {
                continue;
            }
            let (next, before) = (units[(k + 1) % 4], units[(k + 3) % 4]);
            let at = |i: u32| {
                let (u, v) = ((i % PATCH) as f32 / last, (i / PATCH) as f32 / last);
                units[k].lerp(next, u).lerp(before.lerp(end, u), v)
            };
            patches.push((0..PATCH * PATCH).map(|i| point(street, at(i))).collect());
        }
    }
    let (fill, mesh, material) = &overlay.fill;
    if let Ok(mut visibility) = shown.get_mut(*fill) {
        *visibility = if patches.is_empty() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    if !patches.is_empty() {
        let _ = meshes.insert(mesh, fill_mesh(&patches));
    }
    let color = match (builder.tool, builder.erase) {
        (_, true) => Color::srgba(0.9, 0.25, 0.15, 0.5),
        _ if problem.is_some() => invalid.with_alpha(0.65),
        _ if builder.stroke.is_none() => Color::srgba(1.0, 0.95, 0.75, 0.25),
        (Tool::Street, _) => Color::srgba(1.0, 0.75, 0.35, 0.5),
        (Tool::Lot, _) => normal.with_alpha(0.4),
    };
    if materials
        .get(material)
        .is_some_and(|m| m.base_color != color)
        && let Some(mut material) = materials.get_mut(material)
    {
        material.base_color = color;
    }
}

#[cfg(test)]
mod tests {
    use arraial_map::Problem;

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
            .init_resource::<HouseKnobs>()
            .init_resource::<Works>()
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
    fn knobs_rebuild_the_map_and_keep_what_was_built_when_the_grid_is_the_same() {
        let mut app = app();
        app.update();
        let cells = vec![
            0,
            app.world().resource::<Map>().grid().neighbors[0][1].unwrap(),
        ];
        let mut map = app.world_mut().resource_mut::<Map>();
        map.apply(Action::Draw(cells.clone()));
        let lot = map.painted(&[500, 501]).unwrap().1;
        map.apply(Action::Build {
            lot: 0,
            cells: lot.clone(),
        });
        let print = |app: &App| app.world().resource::<VoxelWorld>().fingerprint();
        let old = print(&app);

        app.world_mut().resource_mut::<MapKnobs>().hill_height = 2.0;
        app.update();
        assert!(app.world().resource::<Map>().is_street(cells[0]));
        assert_eq!(app.world().resource::<Map>().lots()[&0].cells, lot);
        assert_ne!(print(&app), old);

        app.world_mut().resource_mut::<MapKnobs>().seed = 9;
        app.world_mut().resource_mut::<VoxelKnobs>().chunk_size = 64;
        app.update();
        assert!(app.world().resource::<Map>().actions().is_empty());
        assert_eq!(app.world().resource::<VoxelWorld>().chunk_size(), 64);
    }
    #[test]
    fn plan_and_highlight_agree_with_the_lot_rules() {
        let mut map = Map::new(MapKnobs::default());
        let knobs = LotKnobs {
            max_rise: 10.0,
            ..default()
        };
        let row = |map: &Map, x: f32| {
            let mut stroke = Stroke::brush();
            stroke.extend(map.grid(), Vec2::ZERO);
            stroke.extend(map.grid(), Vec2::X * x);
            stroke
        };
        let mut builder = Builder {
            active: true,
            tool: Tool::Lot,
            stroke: Some(row(&map, 0.0)),
            ..default()
        };
        let plan = |builder: &Builder, map: &Map| {
            let action = builder.action(map).unwrap();
            let problem = map.preview(&knobs, action.clone()).problem;
            (action, problem.map(|p| p.0))
        };
        let (_, problem) = plan(&builder, &map);
        assert!(matches!(problem, Some(Problem::Small { .. })));

        builder.stroke = Some(row(&map, 20.0));
        let (action, problem) = plan(&builder, &map);
        assert_eq!(problem, None);
        assert_eq!(builder.marked(&map, Some(&action)), action.cells());
        map.apply(action.clone());

        // Sem traçado, o Lote sob o cursor aparece inteiro.
        let hover = Builder {
            hover: Some(action.cells()[0]),
            stroke: None,
            ..builder.clone()
        };
        assert_eq!(hover.marked(&map, None), action.cells());

        // Ao retirar, o destaque são as Células que saem; tirar todas remove o Lote.
        builder.erase = true;
        let (all, problem) = plan(&builder, &map);
        assert!(all.cells().is_empty() && problem.is_none());
        assert_eq!(builder.marked(&map, Some(&all)), action.cells());

        // Uma Rua que cruza o Lote é recusada e mostra onde.
        builder.tool = Tool::Street;
        builder.erase = false;
        let (street, problem) = plan(&builder, &map);
        assert_eq!(problem, Some(Problem::Occupied));
        assert!(!builder.marked(&map, Some(&street)).is_empty());
    }
}
