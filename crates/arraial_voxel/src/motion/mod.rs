//! Vegetação e água que andam no grid, em ticks (core-12, ADR 0004).
//!
//! Só imagem: nada daqui entra em [`VoxelWorld`]. O estado de cada tick é calculado em segundo
//! plano, um tick à frente, e só o que mudou nele vai para a placa. Quem põe cada voxel no lugar é
//! o vertex shader (`motion.wesl`): as malhas só dizem quantos voxels há.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Instant;

use bevy::asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoAutoAabb;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, MeshTag, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{
    ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    TextureDimension, TextureFormat, TextureUsages,
};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{AsyncComputeTaskPool, ComputeTaskPool, Task};
use serde::{Deserialize, Serialize};

mod grass;
mod noise;
mod river;
#[cfg(test)]
mod tests;
mod tree;
mod wind;

use grass::{BEND, Patch, RANKS, TILE, TILE_ITEMS, TILES};
use river::{Current, River};
use tree::{FORCES, KINDS, PHASES, REACH, TreeModel, TreeState};
use wind::{WIND_SIZE, WindField};

pub use noise::{hash, noise};
pub use river::Bed;
pub use tree::KINDS as TREE_KINDS;
pub use wind::Wind;

use crate::gi::{Upload, Uploads, update_gi};
use crate::scene::MAP;
use crate::{LodFocus, VOXEL, VoxelMaterial, VoxelMaterialHandle, VoxelWorld};

/// Os quatro estados do vento.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Winds {
    pub calm: Wind,
    pub breeze: Wind,
    pub strong: Wind,
    pub storm: Wind,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GrassKnobs {
    /// Multiplica a quantidade de tufos.
    pub density: f32,
    /// Altura máxima de um tufo, em voxels.
    pub height: u32,
    /// Até onde a grama é desenhada e desde onde ela rareia, em metros.
    pub distance: f32,
    pub thin_from: f32,
    /// Fração dos tufos que sobra em `distance`.
    pub far_density: f32,
    /// Até onde a grama faz sombra, em metros.
    pub shadow_distance: f32,
}

impl Default for GrassKnobs {
    fn default() -> Self {
        Self {
            density: 1.0,
            height: 3,
            distance: 170.0,
            thin_from: 50.0,
            far_density: 0.35,
            shadow_distance: 50.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LeafKnobs {
    /// Fração das folhas que se move em cada força de vento.
    pub shares: [f32; FORCES],
    /// Fração do tempo que uma folha solta passa fora do lugar.
    pub away: f32,
    /// Além desta distância, em metros, as folhas ficam paradas.
    pub distance: f32,
}

impl Default for LeafKnobs {
    fn default() -> Self {
        Self {
            shares: [0.3, 0.55, 0.85],
            away: 0.42,
            distance: 170.0,
        }
    }
}

/// Knobs da core-12. O app os recarrega de `assets/config/motion.ron`.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MotionKnobs {
    pub ticks_per_second: f32,
    /// Fração dos ticks em que a água do meio do rio anda. A 15 ticks, 0,5 são 0,75 m/s.
    pub water_speed: f32,
    /// Além desta distância, em metros, a grama e as folhas são desenhadas com menos peças, maiores.
    pub detail_distance: f32,
    /// Quanto dura a passagem de um estado do vento a outro, em segundos.
    pub passage_seconds: f32,
    pub winds: Winds,
    pub grass: GrassKnobs,
    pub leaves: LeafKnobs,
}

impl Default for MotionKnobs {
    fn default() -> Self {
        let wind = |strength, size, speed, leaves| Wind {
            strength,
            size,
            speed,
            side: 0,
            leaves,
        };
        Self {
            ticks_per_second: 15.0,
            water_speed: 0.5,
            detail_distance: 70.0,
            passage_seconds: 6.0,
            winds: Winds {
                calm: wind(0.3, 7.0, 1.5, 0.2),
                breeze: wind(1.0, 7.0, 3.0, 0.5),
                strong: wind(1.6, 8.0, 5.0, 0.75),
                storm: wind(2.3, 6.0, 8.0, 1.0),
            },
            grass: default(),
            leaves: default(),
        }
    }
}

impl MotionKnobs {
    pub fn validate(&self) -> Result<(), String> {
        let (g, l) = (&self.grass, &self.leaves);
        for (name, value, min, max) in [
            ("ticks_per_second", self.ticks_per_second, 1.0, 60.0),
            ("water_speed", self.water_speed, 0.0, 1.0),
            ("detail_distance", self.detail_distance, 0.0, 1000.0),
            ("passage_seconds", self.passage_seconds, 0.0, 600.0),
            ("grass.density", g.density, 0.0, 1.4),
            ("grass.height", g.height as f32, 1.0, 3.0),
            ("grass.distance", g.distance, 1.0, 1000.0),
            ("grass.thin_from", g.thin_from, 0.0, g.distance),
            ("grass.far_density", g.far_density, 0.0, 1.0),
            ("grass.shadow_distance", g.shadow_distance, 0.0, 1000.0),
            ("leaves.shares[0]", l.shares[0], 0.0, 1.0),
            ("leaves.shares[1]", l.shares[1], l.shares[0], 1.0),
            ("leaves.shares[2]", l.shares[2], l.shares[1], 1.0),
            ("leaves.away", l.away, 0.0, 1.0),
            ("leaves.distance", l.distance, 0.0, 1000.0),
        ] {
            // `contains` é falso para NaN.
            if !(min..=max).contains(&value) {
                return Err(format!("{name} = {value} fora de {min}..={max}"));
            }
        }
        let w = &self.winds;
        [w.calm, w.breeze, w.strong, w.storm]
            .iter()
            .try_for_each(Wind::validate)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindLevel {
    Calm,
    #[default]
    Breeze,
    Strong,
    Storm,
}

/// O tempo que faz agora. No core, quem muda são teclas de teste.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    pub level: WindLevel,
    /// Multiplica a velocidade da água, das rajadas e das folhas.
    pub speed: f32,
}

impl Default for Weather {
    fn default() -> Self {
        Self {
            level: default(),
            speed: 1.0,
        }
    }
}

/// O que é desenhado; para medir cada parte em separado.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct MotionSwitch {
    pub grass: bool,
    pub trees: bool,
    pub water: bool,
}

impl Default for MotionSwitch {
    fn default() -> Self {
        Self {
            grass: true,
            trees: true,
            water: true,
        }
    }
}

/// Números para o relatório de medição.
#[derive(Resource, Clone, Debug, Default)]
pub struct MotionStats {
    /// Tempo de cada tick até agora, em milissegundos, em uma thread de segundo plano.
    pub tick_ms: Vec<f32>,
    /// Voxels de grama plantados, folhas soltas e casas de água.
    pub grass: usize,
    pub leaves: usize,
    pub water: usize,
    /// Memória de vídeo, em bytes.
    pub bytes: usize,
}

/// As plantas e o rio de uma cena. As árvores são `(pé do tronco, modelo)`, em voxels.
/// ponytail: posto à mão; os geradores de verdade são a core-08 e a core-13.
#[derive(Resource, Clone, Debug, Default)]
pub struct Nature {
    pub trees: Vec<(IVec3, usize)>,
    pub bed: Option<Bed>,
    pub models: Arc<Vec<TreeModel>>,
}

impl Nature {
    pub fn new(trees: Vec<(IVec3, usize)>, bed: Option<Bed>) -> Self {
        Self {
            trees,
            bed,
            models: Arc::new((0..KINDS).map(TreeModel::new).collect()),
        }
    }

    /// Tronco, galhos e miolo das copas, que não se movem e ficam no mundo.
    pub fn still_voxels(&self) -> impl Iterator<Item = (IVec3, u8)> + '_ {
        self.trees.iter().flat_map(|&(foot, kind)| {
            let still = self.models[kind].still.iter();
            still.map(move |(&p, &material)| (foot + p, material))
        })
    }
}

/// O relógio do mundo: ticks fixos, no máximo dois por quadro; o atraso que sobra é descartado.
#[derive(Default)]
struct Clock {
    due: f32,
}

impl Clock {
    const MOST: u32 = 2;

    fn add(&mut self, dt: f32, rate: f32) {
        self.due += dt * rate;
        if self.due >= (Self::MOST + 1) as f32 {
            self.due = Self::MOST as f32;
        }
    }

    fn take(&mut self) -> bool {
        let due = self.due >= 1.0;
        self.due -= f32::from(due);
        due
    }
}

/// O que um tick lê de fora do estado.
#[derive(Clone, Copy)]
struct Orders {
    wind: Wind,
    passage: f32,
    dt: f32,
    water: f32,
}

impl Orders {
    fn new(knobs: &MotionKnobs, weather: &Weather) -> Self {
        let w = &knobs.winds;
        let mut wind = match weather.level {
            WindLevel::Calm => w.calm,
            WindLevel::Breeze => w.breeze,
            WindLevel::Strong => w.strong,
            WindLevel::Storm => w.storm,
        };
        wind.speed *= weather.speed;
        wind.leaves = (wind.leaves * weather.speed).min(1.0);
        Self {
            wind,
            passage: knobs.passage_seconds,
            dt: 1.0 / knobs.ticks_per_second,
            // Uma casa por tick é o limite.
            water: (knobs.water_speed * weather.speed).min(1.0),
        }
    }
}

/// Tudo o que se move, em um tick. Só depende dos ticks e das ordens de cada um.
#[derive(Clone)]
struct State {
    tick: u32,
    wind: WindField,
    trees: Vec<TreeState>,
    river: Option<River>,
}

impl State {
    fn new(nature: &Nature, current: Option<&Current>, wind: Wind) -> Self {
        let trees = nature.trees.iter();
        Self {
            tick: 0,
            wind: WindField::new(wind),
            trees: trees.map(|(foot, _)| TreeState::new(foot.xz())).collect(),
            river: current.map(River::new),
        }
    }

    fn step(&mut self, nature: &Nature, current: Option<&Current>, orders: Orders) {
        self.tick += 1;
        self.wind.step(orders.wind, orders.passage, orders.dt);
        for (tree, (foot, _)) in self.trees.iter_mut().zip(&nature.trees) {
            tree.step(foot.xz(), &self.wind);
        }
        if let (Some(river), Some(current)) = (&mut self.river, current) {
            river.step(current, self.tick, orders.water);
        }
    }
}

/// O estado como a placa o lê.
struct Picture {
    wind: Vec<u8>,
    trees: Vec<u32>,
    grains: Vec<u8>,
    /// Quantas casas erguidas, e elas.
    raised: Vec<u32>,
}

impl Picture {
    fn new(
        state: &State,
        nature: &Nature,
        current: Option<&Current>,
        leaves: &LeafKnobs,
        focus: Vec3,
    ) -> Self {
        let share = |force: u8| match force {
            0 => 0,
            f => (leaves.shares[f as usize - 1] * 16.0).round() as u32,
        };
        let away = (leaves.away * PHASES as f32).round() as u32;
        let trees = state.trees.iter().zip(&nature.trees);
        let trees = trees
            .map(|(tree, &(foot, kind))| {
                let near = (foot.as_vec3() * VOXEL).distance(focus) < leaves.distance;
                let share = if near { share(tree.force) } else { 0 };
                let (side, phase) = (tree.side as u32, tree.phase() as u32);
                share | side << 5 | phase << 7 | away << 11 | (kind as u32) << 16
            })
            .collect();
        let (grains, cells) = match (&state.river, current) {
            (Some(river), Some(current)) => river.picture(current, state.tick),
            _ => default(),
        };
        let count = cells.len().min(RAISED);
        let mut raised = vec![count as u32];
        raised.extend(&cells[..count]);
        Self {
            wind: state
                .wind
                .cells
                .iter()
                .flat_map(|c| [c.force, c.side])
                .collect(),
            trees,
            grains,
            raised,
        }
    }
}

/// Casas de água erguidas que cabem na placa.
const RAISED: usize = 8192;

// O tipo de coisa que uma malha desenha, nos dois bits altos da etiqueta dela.
const KIND_GRASS: u32 = 0;
const KIND_LEAF: u32 = 1 << 30;
/// A copa em blocos de 20 cm.
const FAR_LEAF: u32 = 1 << 29;
const KIND_SURFACE: u32 = 2 << 30;
const KIND_RAISED: u32 = 3 << 30;

/// O material dos voxels que se movem: o mesmo dos parados, com outro vertex shader.
type MotionMaterial = ExtendedMaterial<VoxelMaterial, MotionExtension>;

#[derive(ShaderType, Clone, Copy, Debug, Default)]
struct MotionParams {
    /// Coluna do canto do rio, em voxels.
    river: IVec2,
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
struct MotionExtension {
    #[storage(110, read_only)]
    grass: Handle<ShaderBuffer>,
    #[storage(111, read_only)]
    leaves: Handle<ShaderBuffer>,
    #[storage(112, read_only)]
    trees: Handle<ShaderBuffer>,
    #[storage(113, read_only)]
    raised: Handle<ShaderBuffer>,
    #[texture(114, sample_type = "u_int")]
    wind: Handle<Image>,
    #[texture(115, sample_type = "u_int")]
    grains: Handle<Image>,
    #[uniform(116)]
    params: MotionParams,
}

fn motion_shader() -> ShaderRef {
    ShaderRef::Path(AssetPath::from_path_buf(embedded_path!("motion.wesl")).with_source("embedded"))
}

impl MaterialExtension for MotionExtension {
    fn vertex_shader() -> ShaderRef {
        motion_shader()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        motion_shader()
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // A malha não tem uv: quem as escreve é o vertex shader.
        let prepass = "PREPASS_PIPELINE".into();
        if !descriptor.vertex.shader_defs.contains(&prepass) {
            let defs = ["VERTEX_UVS_A", "VERTEX_UVS_B", "MOTION"];
            descriptor.vertex.shader_defs.extend(defs.map(Into::into));
            if let Some(fragment) = &mut descriptor.fragment {
                fragment.shader_defs.extend(defs.map(Into::into));
            }
        }
        Ok(())
    }
}

/// Palavras de um canteiro na placa: uma de cabeçalho e os voxels.
const PATCH_WORDS: usize = TILE_ITEMS + 1;
/// Tamanhos de malha da grama, em voxels.
const CLASSES: [usize; 8] = [128, 256, 512, 768, 1024, 1536, 2048, TILE_ITEMS];

/// Uma malha de `count` voxels: cada um tem três faces, que o shader vira para quem olha. A posição
/// guarda o número do voxel e o do canto.
fn cubes(count: usize) -> Mesh {
    let corner = |i: usize| [(i / 12) as f32, (i % 12) as f32, 0.0];
    let positions: Vec<[f32; 3]> = (0..count * 12).map(corner).collect();
    quads(positions)
}

fn quads(positions: Vec<[f32; 3]>) -> Mesh {
    let faces = 0..positions.len() as u32 / 4;
    let indices = faces.flat_map(|f| [0, 1, 2, 0, 2, 3].map(|i| f * 4 + i));
    let indices: Vec<u32> = indices.collect();
    let indices = if positions.len() <= 1 << 16 {
        Indices::U16(indices.into_iter().map(|i| i as u16).collect())
    } else {
        Indices::U32(indices)
    };
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(indices)
}

/// A superfície do rio: um retângulo por trecho molhado de cada fileira.
fn surface(bed: &Bed) -> Mesh {
    let mut positions = Vec::new();
    // A borda do mapa fica com a água parada do mundo.
    let wet = |x: i32, z: i32| {
        let p = bed.min + IVec2::new(x, z);
        x < bed.size.x
            && p.abs().max((p + 1).abs()).max_element() < MAP
            && bed.depth[(x + bed.size.x * z) as usize] > 0
    };
    for z in 0..bed.size.y {
        let mut x = 0;
        while x < bed.size.x {
            let from = x;
            while wet(x, z) {
                x += 1;
            }
            if x > from {
                let (a, b, c, d) = (from as f32, x as f32, z as f32, (z + 1) as f32);
                positions.extend([[a, 0.0, c], [a, 0.0, d], [b, 0.0, d], [b, 0.0, c]]);
            }
            x += 1;
        }
    }
    quads(positions)
}

/// O que uma malha que se move desenha.
#[derive(Component, Clone, Copy, PartialEq)]
enum Part {
    Grass,
    Crown,
    Water,
}

struct Tile {
    entity: Entity,
    patch: Patch,
    /// Voxels desenhados agora, malha em uso e se faz sombra.
    shown: usize,
    class: usize,
    shadow: bool,
    /// O canteiro com um tufo por peça, e se é ele que está na placa.
    tufts: Patch,
    far: bool,
}

/// O que a cena que se move tem na placa e o próximo tick, em curso em segundo plano.
#[derive(Resource)]
struct Motion {
    nature: Arc<Nature>,
    current: Option<Arc<Current>>,
    clock: Clock,
    next: Option<Task<(State, Picture, f32)>>,
    material: Handle<MotionMaterial>,
    extension: MotionExtension,
    classes: Vec<Handle<Mesh>>,
    /// Malha de uma copa de perto e de longe.
    crowns: [Handle<Mesh>; 2],
    tiles: HashMap<IVec2, Tile>,
    /// Canteiros a replantar.
    stale: BTreeSet<[i32; 2]>,
}

impl Motion {
    /// Pede o próximo tick em segundo plano, depois de `warm` ticks só do rio.
    fn spawn_tick(
        &mut self,
        mut state: State,
        warm: u32,
        orders: Orders,
        leaves: LeafKnobs,
        focus: Vec3,
    ) {
        let (nature, current) = (self.nature.clone(), self.current.clone());
        let task = async move {
            let current = current.as_deref();
            if let (Some(river), Some(current)) = (&mut state.river, current) {
                for tick in 0..warm {
                    river.step(current, tick, 1.0);
                }
            }
            let start = Instant::now();
            state.step(&nature, current, orders);
            let picture = Picture::new(&state, &nature, current, &leaves, focus);
            (state, picture, start.elapsed().as_secs_f32() * 1000.0)
        };
        self.next = Some(AsyncComputeTaskPool::get_or_init(default).spawn(task));
    }
}

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_ne_bytes()).collect()
}

fn image(size: IVec2, format: TextureFormat) -> Image {
    let size = size.max(IVec2::ONE).as_uvec2();
    let texel = if format == TextureFormat::Rg8Uint {
        2
    } else {
        1
    };
    let mut image = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0; (size.x * size.y * texel) as usize],
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    image
}

fn bounds(min: Vec3, max: Vec3) -> (Aabb, NoAutoAabb) {
    (Aabb::from_min_max(min * VOXEL, max * VOXEL), NoAutoAabb)
}

/// Monta na placa as folhas e o rio de uma [`Nature`] nova. A grama vem depois, do mundo.
#[allow(clippy::too_many_arguments)]
fn open(
    mut commands: Commands,
    nature: Res<Nature>,
    knobs: Res<MotionKnobs>,
    weather: Res<Weather>,
    focus: Res<LodFocus>,
    voxel: Res<VoxelMaterialHandle>,
    voxels: Res<Assets<VoxelMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<MotionMaterial>>,
    mut stats: ResMut<MotionStats>,
    old: Query<Entity, With<Part>>,
) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let nature = Arc::new(nature.clone());
    let current = nature.bed.clone().map(|bed| Arc::new(Current::new(bed)));

    // As folhas de todos os modelos, um depois do outro, todos com o mesmo espaço.
    let longest = |of: fn(&TreeModel) -> &Vec<tree::Leaf>| {
        nature.models.iter().map(|m| of(m).len()).max().unwrap_or(0)
    };
    let (most, most_far) = (longest(|m| &m.leaves), longest(|m| &m.far_leaves));
    let mut leaves = vec![most as u32];
    let near = nature.models.iter().map(|m| &m.leaves);
    for list in near.chain(nature.models.iter().map(|m| &m.far_leaves)) {
        let mut words: Vec<u32> = list.iter().flat_map(tree::Leaf::pack).collect();
        words.resize(most * 2, u32::MAX);
        leaves.extend(words);
    }
    let sizes = [
        (TILES * TILES) as usize * PATCH_WORDS * 4,
        leaves.len() * 4,
        nature.trees.len().max(1) * 4,
        (RAISED + 1) * 4,
    ];
    let mut buffer =
        |data: Vec<u8>| buffers.add(ShaderBuffer::new(data, RenderAssetUsages::RENDER_WORLD));
    let river = current.as_ref().map(|c| (c.bed.min, c.bed.size));
    let (corner, size) = river.unwrap_or_default();
    let extension = MotionExtension {
        grass: buffer(vec![0; sizes[0]]),
        leaves: buffer(bytes(&leaves)),
        trees: buffer(vec![0; sizes[2]]),
        raised: buffer(vec![0; sizes[3]]),
        wind: images.add(image(IVec2::splat(WIND_SIZE), TextureFormat::Rg8Uint)),
        grains: images.add(image(size, TextureFormat::R8Uint)),
        params: MotionParams { river: corner },
    };
    let base = voxels.get(&voxel.0).cloned();
    let material = materials.add(MotionMaterial {
        base: base.expect("o material dos voxels nasce com o plugin"),
        extension: extension.clone(),
    });

    let drawn = |mesh: &Handle<Mesh>, tag: u32, at: IVec3| {
        (
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            MeshTag::new(tag),
            Transform::from_translation(at.as_vec3() * VOXEL),
        )
    };
    let crowns = [meshes.add(cubes(most)), meshes.add(cubes(most_far))];
    let crown = &crowns[0];
    for (i, &(foot, _)) in nature.trees.iter().enumerate() {
        let r = REACH as f32;
        commands.spawn((
            Part::Crown,
            drawn(crown, KIND_LEAF | i as u32, foot),
            bounds(Vec3::new(-r, 0.0, -r), Vec3::new(r, tree::HEIGHT as f32, r)),
        ));
    }
    if let Some(current) = &current {
        let bed = &current.bed;
        let at = IVec3::new(bed.min.x, bed.level, bed.min.y);
        let max = Vec3::new(bed.size.x as f32, 1.0, bed.size.y as f32);
        let area = bounds(Vec3::ZERO, max);
        let mesh = meshes.add(surface(bed));
        let top = drawn(&mesh, KIND_SURFACE, at);
        commands.spawn((Part::Water, NotShadowCaster, top, area.clone()));
        let mesh = meshes.add(cubes(RAISED));
        let raised = drawn(&mesh, KIND_RAISED, at);
        commands.spawn((Part::Water, NotShadowCaster, raised, area));
    }

    let classes = CLASSES.map(|n| meshes.add(cubes(n)));
    // Um canto de malha tem 12 bytes de posição, e cada voxel, 12 cantos e 18 índices.
    let mesh_bytes = |n: usize| n * (12 * 12 + 18 * if n * 12 <= 1 << 16 { 2 } else { 4 });
    let sizes_in_voxels = CLASSES.iter().chain([&most, &most_far, &RAISED]).copied();
    *stats = MotionStats {
        leaves: nature
            .trees
            .iter()
            .map(|t| nature.models[t.1].leaves.len())
            .sum(),
        water: current.as_ref().map_or(0, |c| c.wet.len()),
        bytes: sizes.iter().sum::<usize>()
            + sizes_in_voxels.map(mesh_bytes).sum::<usize>()
            + (WIND_SIZE * WIND_SIZE * 2) as usize
            + (size.x * size.y) as usize,
        ..default()
    };
    let orders = Orders::new(&knobs, &weather);
    let state = State::new(&nature, current.as_deref(), orders.wind);
    // O rio já aparece cheio: a água da nascente chega à foz antes do primeiro tick.
    let warm = current.as_ref().map_or(0, |c| (c.bed.length * 2.5) as u32);
    let all = (0..TILES * TILES).map(|i| [i % TILES, i / TILES]);
    let mut motion = Motion {
        nature,
        current,
        clock: default(),
        next: None,
        material,
        extension,
        classes: classes.to_vec(),
        crowns,
        tiles: default(),
        stale: all.collect(),
    };
    motion.spawn_tick(state, warm, orders, knobs.leaves, focus.0);
    commands.insert_resource(motion);
}

/// Anda o relógio e manda à placa o tick que venceu.
fn tick(
    time: Res<Time>,
    knobs: Res<MotionKnobs>,
    weather: Res<Weather>,
    focus: Res<LodFocus>,
    uploads: Res<Uploads>,
    mut motion: ResMut<Motion>,
    mut stats: ResMut<MotionStats>,
) {
    motion.clock.add(time.delta_secs(), knobs.ticks_per_second);
    for _ in 0..Clock::MOST {
        // Um tick que ainda não ficou pronto atrasa o relógio, nunca o quadro.
        if motion.clock.due < 1.0 {
            return;
        }
        let Some((state, picture, ms)) = motion.next.as_mut().and_then(check_ready) else {
            return;
        };
        motion.clock.take();
        stats.tick_ms.push(ms);
        let texture = |image: &Handle<Image>, size: IVec2, texel, data| Upload::Texture {
            image: image.id(),
            origin: IVec3::ZERO,
            size: size.extend(1),
            texel,
            data,
        };
        let buffer = |buffer: &Handle<ShaderBuffer>, words: &[u32]| Upload::Buffer {
            buffer: buffer.id(),
            offset: 0,
            data: bytes(words),
        };
        let to = &motion.extension;
        let mut news = vec![texture(&to.wind, IVec2::splat(WIND_SIZE), 2, picture.wind)];
        if !picture.trees.is_empty() {
            news.push(buffer(&to.trees, &picture.trees));
        }
        if let Some(current) = &motion.current {
            news.push(texture(&to.grains, current.bed.size, 1, picture.grains));
            news.push(buffer(&to.raised, &picture.raised));
        }
        uploads.0.lock().unwrap().extend(news);
        let orders = Orders::new(&knobs, &weather);
        motion.spawn_tick(state, 0, orders, knobs.leaves, focus.0);
    }
}

/// Planta a grama onde o mundo mudou: tudo de uma vez ao abrir, depois um canteiro por quadro.
fn plant(
    mut commands: Commands,
    knobs: Res<MotionKnobs>,
    focus: Res<LodFocus>,
    mut world: ResMut<VoxelWorld>,
    mut motion: ResMut<Motion>,
    mut stats: ResMut<MotionStats>,
    mut last: Local<Option<(f32, u32)>>,
) {
    let motion = &mut *motion;
    let look = (knobs.grass.density, knobs.grass.height);
    if last.replace(look).is_some_and(|old| old != look) {
        let all = (0..TILES * TILES).map(|i| [i % TILES, i / TILES]);
        motion.stale.extend(all);
    }
    let n = world.chunk_size();
    // Sem alterar o mundo quando não há nada novo.
    if !world.edited.is_empty() {
        for coord in std::mem::take(&mut world.edited) {
            let min = coord.xz() * n + MAP;
            let last = IVec2::splat(TILES - 1);
            let from = ((min - BEND).div_euclid(IVec2::splat(TILE))).clamp(IVec2::ZERO, last);
            let to = ((min + n + BEND - 1).div_euclid(IVec2::splat(TILE))).clamp(IVec2::ZERO, last);
            for z in from.y..=to.y {
                for x in from.x..=to.x {
                    motion.stale.insert([x, z]);
                }
            }
        }
    }
    if n == 0 || motion.stale.is_empty() {
        return;
    }
    let queue: Vec<IVec2> = if motion.stale.len() > (TILES * TILES / 2) as usize {
        std::mem::take(&mut motion.stale)
            .into_iter()
            .map(IVec2::from_array)
            .collect()
    } else {
        let far = |t: &[i32; 2]| tile_center(IVec2::from_array(*t)).distance_squared(focus.0.xz());
        let near = motion.stale.iter().copied();
        let next = near.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap();
        motion.stale.remove(&next);
        vec![IVec2::from_array(next)]
    };
    let (world, grass) = (&*world, &knobs.grass);
    let patches = ComputeTaskPool::get_or_init(default).scope(|scope| {
        for &tile in &queue {
            scope.spawn(async move { (tile, Patch::plant(world, tile, grass)) });
        }
    });
    for (at, patch) in patches {
        let corner = at * TILE - MAP;
        let high = patch.top as f32 + 3.0;
        let bend = Vec3::new(BEND as f32, 0.0, BEND as f32);
        let area = bounds(
            Vec3::Y * patch.base as f32 - bend,
            Vec3::new(TILE as f32, high, TILE as f32) + bend,
        );
        match motion.tiles.get_mut(&at) {
            Some(tile) => {
                commands.entity(tile.entity).insert(area);
                stats.grass = stats.grass + patch.items.len() - tile.patch.items.len();
                // `thin` leva o canteiro novo à placa.
                (tile.tufts, tile.patch, tile.shown) = (patch.tufts(), patch, usize::MAX);
            }
            None => {
                stats.grass += patch.items.len();
                let entity = commands
                    .spawn((
                        Part::Grass,
                        Mesh3d(motion.classes[0].clone()),
                        MeshMaterial3d(motion.material.clone()),
                        MeshTag::new(KIND_GRASS | (at.x + TILES * at.y) as u32),
                        Transform::from_xyz(corner.x as f32 * VOXEL, 0.0, corner.y as f32 * VOXEL),
                        Visibility::Hidden,
                        area,
                    ))
                    .id();
                let tile = Tile {
                    entity,
                    tufts: patch.tufts(),
                    far: false,
                    patch,
                    shown: usize::MAX,
                    class: 0,
                    shadow: true,
                };
                motion.tiles.insert(at, tile);
            }
        }
    }
}

fn patch_word(tile: IVec2) -> usize {
    (tile.x + TILES * tile.y) as usize * PATCH_WORDS
}

/// Centro de um canteiro em (x, z), em metros.
fn tile_center(tile: IVec2) -> Vec2 {
    (tile * TILE - MAP + TILE / 2).as_vec2() * VOXEL
}

/// Se algo a `distance` metros é visto de longe; a folga evita que a troca oscile.
fn is_far(was: bool, distance: f32, limit: f32) -> bool {
    distance > if was { limit - 3.0 } else { limit }
}

/// Troca as copas pelas de longe e vice-versa.
fn simplify_crowns(
    knobs: Res<MotionKnobs>,
    focus: Res<LodFocus>,
    motion: Res<Motion>,
    mut crowns: Query<(&Part, &Transform, &mut MeshTag, &mut Mesh3d)>,
) {
    for (part, transform, mut tag, mut mesh) in &mut crowns {
        if *part != Part::Crown {
            continue;
        }
        let was = tag.value & FAR_LEAF != 0;
        let distance = transform.translation.distance(focus.0);
        let far = is_far(was, distance, knobs.detail_distance);
        if far != was {
            tag.value ^= FAR_LEAF;
            mesh.0 = motion.crowns[usize::from(far)].clone();
        }
    }
}

/// Escolhe quanto de cada canteiro se desenha: menos tufos ao longe.
fn thin(
    mut commands: Commands,
    knobs: Res<MotionKnobs>,
    focus: Res<LodFocus>,
    switch: Res<MotionSwitch>,
    uploads: Res<Uploads>,
    mut motion: ResMut<Motion>,
) {
    let g = &knobs.grass;
    let motion = &mut *motion;
    let mut news = Vec::new();
    for (&at, tile) in &mut motion.tiles {
        let center = tile_center(at);
        let center = Vec3::new(center.x, tile.patch.base as f32 * VOXEL, center.y);
        let far = center.distance(focus.0);
        let rest = ((far - g.thin_from) / (g.distance - g.thin_from).max(0.01)).clamp(0.0, 1.0);
        let keep = 1.0 + (g.far_density - 1.0) * rest;
        let cut = if far > g.distance || !switch.grass {
            0
        } else {
            (keep * RANKS as f32).round() as usize
        };
        let distant = is_far(tile.far, far, knobs.detail_distance);
        let patch = if distant { &tile.tufts } else { &tile.patch };
        let shown = patch.below[cut] as usize;
        let mut entity = commands.entity(tile.entity);
        let fresh = tile.shown == usize::MAX || distant != tile.far;
        if shown != tile.shown || fresh {
            let flag = u32::from(distant) << 15;
            let mut data = vec![shown as u32 | flag | ((patch.base + 64) as u32) << 16];
            if fresh {
                data.extend(&patch.items);
            }
            news.push(Upload::Buffer {
                buffer: motion.extension.grass.id(),
                offset: patch_word(at) as u64 * 4,
                data: bytes(&data),
            });
            entity.insert(if shown == 0 {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            });
            let class = CLASSES.iter().position(|&n| n >= shown).unwrap();
            if class != tile.class {
                entity.insert(Mesh3d(motion.classes[class].clone()));
            }
            (tile.shown, tile.class, tile.far) = (shown, class, distant);
        }
        let shadow = far < g.shadow_distance;
        if shadow != tile.shadow {
            tile.shadow = shadow;
            if shadow {
                entity.remove::<NotShadowCaster>();
            } else {
                entity.insert(NotShadowCaster);
            }
        }
    }
    if !news.is_empty() {
        uploads.0.lock().unwrap().extend(news);
    }
}

/// A grama se esconde canteiro a canteiro, em [`thin`].
fn show(switch: Res<MotionSwitch>, mut parts: Query<(&Part, &mut Visibility)>) {
    for (part, mut visibility) in &mut parts {
        let on = match part {
            Part::Grass => continue,
            Part::Crown => switch.trees,
            Part::Water => switch.water,
        };
        visibility.set_if_neq(if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// A tabela de cores e a luz indireta são as dos voxels parados.
fn follow_voxels(
    handle: Res<VoxelMaterialHandle>,
    voxels: Res<Assets<VoxelMaterial>>,
    motion: Res<Motion>,
    mut materials: ResMut<Assets<MotionMaterial>>,
) {
    if (voxels.is_changed() || motion.is_added())
        && let Some(voxel) = voxels.get(&handle.0)
        && let Some(mut material) = materials.get_mut(&motion.material)
    {
        material.base = voxel.clone();
    }
}

/// O movimento só existe nas cenas com uma [`Nature`].
pub(crate) struct MotionPlugin;

impl Plugin for MotionPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "motion.wesl");
        app.add_plugins(MaterialPlugin::<MotionMaterial>::default())
            .init_resource::<MotionKnobs>()
            .init_resource::<Weather>()
            .init_resource::<MotionSwitch>()
            .init_resource::<MotionStats>()
            // Depois da luz indireta: ao se refazer, ela esvazia a fila de escritas da placa.
            .add_systems(
                PostUpdate,
                (
                    open.run_if(resource_exists_and_changed::<Nature>),
                    (tick, plant, thin, simplify_crowns, show, follow_voxels)
                        .chain()
                        .run_if(resource_exists::<Motion>),
                )
                    .chain()
                    .after(update_gi),
            );
    }
}
