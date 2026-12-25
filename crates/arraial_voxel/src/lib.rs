//! Voxels de 10 cm, malhas e LOD (core-02) e luz indireta (core-03).
//!
//! Fronteira com o app (`arraial`): este crate não conhece a câmera nem arquivos. O app escreve
//! [`LodFocus`] a cada quadro, troca [`VoxelKnobs`] quando o arquivo muda e lê [`VoxelStats`].

use std::sync::Arc;
use std::time::Instant;

use bevy::asset::{AssetPath, embedded_asset, embedded_path};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{AsyncComputeTaskPool, ComputeTaskPool, Task};
use serde::{Deserialize, Serialize};

mod gi;
mod mesher;
mod motion;
mod scene;
#[cfg(test)]
mod tests;

pub use gi::{GiKnobs, GiLevel, GiStats, GiSwitch};
pub use mesher::{DIRS, MATERIAL_SLOTS, Quad, VOXEL, Volume, build_mesh, mesh_bytes, mesh_volume};
pub use motion::{
    Bed, GrassKnobs, LeafKnobs, MotionKnobs, MotionStats, MotionSwitch, Nature, TREE_KINDS,
    Weather, Wind, WindLevel, Winds, hash, noise,
};
pub use scene::{GROUND_BOTTOM, House, MAP, TestScene};

/// Aparência de um material. Cores em sRGB, `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MaterialKnobs {
    pub color: u32,
    /// Segunda cor, usada em parte dos voxels (`mix`).
    pub color2: u32,
    /// Fração dos voxels com `color2`.
    pub mix: f32,
    pub roughness: f32,
    /// Variação de brilho por voxel: ±`variation`.
    pub variation: f32,
}

impl Default for MaterialKnobs {
    fn default() -> Self {
        Self {
            color: 0x808080,
            color2: 0x808080,
            mix: 0.0,
            roughness: 0.92,
            variation: 0.12,
        }
    }
}

/// Knobs da core-02. O app recarrega este recurso de `assets/config/voxel.ron`.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VoxelKnobs {
    /// Aresta do pedaço em voxels; vira múltiplo de 4 entre 8 e 64.
    pub chunk_size: u32,
    /// Distâncias em metros para passar a 20 cm e a 40 cm.
    pub lod_distances: [f32; 2],
    /// Margem em metros contra oscilação.
    pub hysteresis: f32,
    /// Pedaços refeitos que entram em cada quadro, com a malha e a luz feitas em segundo plano.
    pub remesh_per_frame: u32,
    /// Ao abrir, tempo por quadro para fazer as malhas da cidade inteira, em milissegundos.
    pub remesh_ms: f32,
    /// O id do material é a posição na lista, a partir de 1.
    pub materials: Vec<MaterialKnobs>,
}

impl Default for VoxelKnobs {
    fn default() -> Self {
        let m = |color| MaterialKnobs {
            color,
            color2: color,
            ..default()
        };
        let two = |color, color2, mix| MaterialKnobs {
            color,
            color2,
            mix,
            ..default()
        };
        // Na água, a cor é a do grão: um voxel que anda não muda de tom em cada casa.
        let water = |color| MaterialKnobs {
            roughness: 0.6,
            variation: 0.0,
            ..m(color)
        };
        Self {
            chunk_size: 32,
            lod_distances: [170.0, 340.0],
            hysteresis: 3.0,
            remesh_per_frame: 6,
            remesh_ms: 16.0,
            materials: vec![
                two(0x6f9440, 0x5f8636, 0.5), // 1 grama
                m(0x5f8636),                  // 2 grama escura
                two(0xb98a5a, 0x8d8272, 0.2), // 3 rua de terra
                m(0x8d8272),                  // 4 cascalho
                m(0x6b4a30),                  // 5 terra
                m(0xf1e8d6),                  // 6 cal
                m(0xb5552f),                  // 7 telha
                m(0xa04526),                  // 8 telha escura
                MaterialKnobs {
                    roughness: 0.35,
                    ..m(0x2b2622)
                }, // 9 vidro
                m(0x2f5f9e),                  // 10 azul
                m(0xc08a1e),                  // 11 ocre
                m(0x2f7a58),                  // 12 verde
                m(0x9c3b34),                  // 13 vermelho
                m(0x5b3d26),                  // 14 madeira
                m(0x4d7a2c),                  // 15 folha
                m(0x67953a),                  // 16 folha clara
                m(0x77706a),                  // 17 pedra
                m(0x86ab4e),                  // 18 folha pálida
                m(0x7da045),                  // 19 ponta de grama
                m(0xa6c45c),                  // 20 ponta dobrada
                water(0x104b5c),              // 21 água funda
                water(0x1a6673),              // 22 água
                water(0x35878a),              // 23 água rasa
                water(0x5ba59f),              // 24 crista
                water(0x86cbc2),              // 25 reflexo
                water(0xeef6f0),              // 26 espuma
                m(0xd9c08a),                  // 27 areia
            ],
        }
    }
}

impl VoxelKnobs {
    /// Cópia com valores utilizáveis. Nunca escreve de volta no recurso.
    fn sanitized(&self) -> Self {
        let finite = |v: f32, or: f32| if v.is_finite() { v } else { or };
        let unit = |v: f32| finite(v, 0.0).clamp(0.0, 1.0);
        let near = finite(self.lod_distances[0], 170.0).max(0.0);
        let mut materials: Vec<_> = self
            .materials
            .iter()
            .take(MATERIAL_SLOTS - 1)
            .map(|m| MaterialKnobs {
                mix: unit(m.mix),
                roughness: finite(m.roughness, 1.0).clamp(0.05, 1.0),
                variation: unit(m.variation),
                ..*m
            })
            .collect();
        if materials.is_empty() {
            materials.push(MaterialKnobs::default());
        }
        Self {
            chunk_size: (self.chunk_size.clamp(8, 64) / 4) * 4,
            lod_distances: [near, finite(self.lod_distances[1], 340.0).max(near)],
            hysteresis: finite(self.hysteresis, 0.0).max(0.0),
            remesh_per_frame: self.remesh_per_frame.clamp(1, 4096),
            remesh_ms: finite(self.remesh_ms, 16.0).max(0.0),
            materials,
        }
    }

    /// `chunk_size` já corrigido, como o mundo o usa.
    pub fn applied_chunk_size(&self) -> u32 {
        self.sanitized().chunk_size
    }

    /// Nível (0 = 10 cm, 1 = 20 cm, 2 = 40 cm) a `distance` metros, dado o nível atual.
    fn level(&self, current: Option<u8>, distance: f32) -> u8 {
        let Some(mut level) = current else {
            return self.lod_distances.iter().filter(|&&d| distance > d).count() as u8;
        };
        while level < 2 && distance > self.lod_distances[level as usize] + self.hysteresis {
            level += 1;
        }
        while level > 0 && distance < self.lod_distances[level as usize - 1] - self.hysteresis {
            level -= 1;
        }
        level
    }
}

/// Posição da câmera no mundo, em metros. Decide o nível de detalhe de cada pedaço.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct LodFocus(pub Vec3);

/// Números para o relatório de medição.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct VoxelStats {
    /// Faces (quads) desenháveis no nível de detalhe atual.
    pub faces: usize,
    /// Memória de vídeo das malhas de voxel carregadas, em bytes.
    pub mesh_bytes: usize,
    /// Pedaços ainda na fila; a medição só começa quando chega a zero.
    pub pending_chunks: usize,
}

#[derive(Default)]
struct Chunk {
    voxels: Vec<u8>,
    level: Option<u8>,
    entity: Option<Entity>,
}

/// O grid de voxels do mundo, em pedaços. Só o gerador escreve nele (ADR 0001).
#[derive(Resource, Default)]
pub struct VoxelWorld {
    chunk_size: i32,
    chunks: HashMap<IVec3, Chunk>,
    dirty: HashSet<IVec3>,
    /// Pedaços cuja cópia grosseira está velha.
    changed: HashSet<IVec3>,
    /// Pedaços escritos desde que alguém perguntou: é por eles que a grama se replanta.
    edited: HashSet<IVec3>,
    /// Malhas em curso em segundo plano.
    meshing: HashMap<IVec3, Task<Built>>,
    /// Voxels de uma cena que valem por cima do que o gerador escreve, e os de cada pedaço.
    overlay: Arc<Vec<(IVec3, u8)>>,
    overlaid: HashMap<IVec3, Vec<(u32, u8)>>,
}

impl VoxelWorld {
    pub fn new(chunk_size: u32) -> Self {
        Self {
            chunk_size: chunk_size as i32,
            ..default()
        }
    }

    pub fn chunk_size(&self) -> i32 {
        self.chunk_size
    }

    /// Resumo de todos os voxels: igual para conteúdos iguais.
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{BuildHasher, Hash, Hasher};
        let mut coords: Vec<_> = self.chunks.keys().map(|c| c.to_array()).collect();
        coords.sort_unstable();
        let mut hasher = bevy::platform::hash::FixedHasher.build_hasher();
        for c in coords {
            let voxels = &self.chunks[&IVec3::from_array(c)].voxels;
            if voxels.iter().any(|&v| v != 0) {
                (c, voxels).hash(&mut hasher);
            }
        }
        hasher.finish()
    }

    /// Esvazia o mundo e apaga as malhas dele, para refazer tudo com outro tamanho de pedaço.
    pub fn reset(&mut self, commands: &mut Commands, chunk_size: u32) {
        for entity in self.chunks.values().filter_map(|c| c.entity) {
            commands.entity(entity).despawn();
        }
        *self = Self {
            overlay: std::mem::take(&mut self.overlay),
            ..Self::new(chunk_size)
        };
        let n = self.chunk_size;
        for &(p, material) in self.overlay.iter() {
            let l = p.rem_euclid(IVec3::splat(n));
            let coord = p.div_euclid(IVec3::splat(n));
            let index = (l.x + n * (l.y + n * l.z)) as u32;
            self.overlaid
                .entry(coord)
                .or_default()
                .push((index, material));
        }
        let coords: Vec<IVec3> = self.overlaid.keys().copied().collect();
        for coord in coords {
            self.set_chunk(coord, vec![0; (n * n * n) as usize]);
        }
    }

    /// Voxels postos à mão em uma cena (rio e árvores), por cima do mapa; 0 esvazia. Valem a partir
    /// do próximo [`Self::reset`].
    /// ponytail: a core-08 e a core-13 os levam para o gerador do mapa.
    pub fn set_overlay(&mut self, voxels: Vec<(IVec3, u8)>) {
        self.overlay = Arc::new(voxels);
    }

    /// Verdadeiro se o pedaço existe; fora deles tudo é vazio.
    pub fn contains(&self, coord: IVec3) -> bool {
        self.chunks.contains_key(&coord)
    }

    /// Material de um voxel; 0 se vazio.
    pub fn get(&self, p: IVec3) -> u8 {
        let n = self.chunk_size;
        let l = p.rem_euclid(IVec3::splat(n));
        self.chunks
            .get(&p.div_euclid(IVec3::splat(n)))
            .map_or(0, |c| c.voxels[(l.x + n * (l.y + n * l.z)) as usize])
    }

    /// Verdadeiro se o pedaço já tem exatamente estes voxels.
    pub fn matches(&self, coord: IVec3, voxels: &[u8]) -> bool {
        match self.chunks.get(&coord) {
            Some(chunk) => chunk.voxels == voxels,
            None => voxels.iter().all(|&v| v == 0),
        }
    }

    /// Substitui o conteúdo de um pedaço. Entram na fila ele, se mudou, e os vizinhos cuja face
    /// encostada mudou: só esses podem ter faces diferentes.
    pub fn set_chunk(&mut self, coord: IVec3, mut voxels: Vec<u8>) {
        let n = self.chunk_size;
        assert_eq!(voxels.len(), (n * n * n) as usize);
        for &(i, material) in self.overlaid.get(&coord).into_iter().flatten() {
            voxels[i as usize] = material;
        }
        let old = self.chunks.get(&coord).map(|c| c.voxels.as_slice());
        let empty = voxels.iter().all(|&v| v == 0);
        match old {
            Some(old) if old == voxels.as_slice() => return,
            None if empty => return,
            _ => {}
        }
        let mut touched = [false; 6];
        for (i, &v) in voxels.iter().enumerate() {
            if v == old.map_or(0, |o| o[i]) {
                continue;
            }
            let i = i as i32;
            let p = [i % n, i / n % n, i / n / n];
            for a in 0..3 {
                touched[a * 2] |= p[a] == n - 1;
                touched[a * 2 + 1] |= p[a] == 0;
            }
        }
        for (d, dir) in DIRS.iter().enumerate() {
            if touched[d] && self.chunks.contains_key(&(coord + *dir)) {
                self.dirty.insert(coord + *dir);
                self.changed.insert(coord + *dir);
            }
        }
        self.chunks.entry(coord).or_default().voxels = voxels;
        self.dirty.insert(coord);
        self.changed.insert(coord);
        self.edited.insert(coord);
    }

    /// Os voxels de um pedaço, em x, depois y, depois z.
    pub fn chunk(&self, coord: IVec3) -> Option<&[u8]> {
        self.chunks.get(&coord).map(|c| c.voxels.as_slice())
    }

    /// Topo (exclusivo) e material da coluna (x, z), em voxels; `None` se ela é vazia. As copas não
    /// contam: há chão debaixo delas.
    fn top(&self, column: IVec2) -> Option<(i32, u8)> {
        let n = self.chunk_size;
        let (tile, l) = (
            column.div_euclid(IVec2::splat(n)),
            column.rem_euclid(IVec2::splat(n)),
        );
        let layers = (scene::GROUND_BOTTOM.div_euclid(n)..=scene::CEILING.div_euclid(n)).rev();
        layers
            .filter_map(|ty| Some((ty, self.chunk(IVec3::new(tile.x, ty, tile.y))?)))
            .find_map(|(ty, voxels)| {
                (0..n).rev().find_map(|y| {
                    let material = voxels[(l.x + n * (y + n * l.y)) as usize];
                    (!matches!(material, 0 | 15 | 16 | 18)).then_some((ty * n + y + 1, material))
                })
            })
    }

    /// Os `count` pedaços de uma fila mais próximos de `focus`.
    fn nearest(&self, queue: impl Iterator<Item = IVec3>, focus: Vec3, count: usize) -> Vec<IVec3> {
        let size = self.chunk_size as f32 * VOXEL;
        let far = |c: IVec3| ((c.as_vec3() + 0.5) * size).distance_squared(focus);
        let mut queue: Vec<IVec3> = queue.collect();
        queue.sort_unstable_by_key(|&c| (far(c).to_bits(), c.to_array()));
        queue.truncate(count);
        queue
    }

    /// Pedaço com uma camada de vizinhos em volta, para o malhador.
    fn padded(&self, coord: IVec3) -> Volume {
        let n = self.chunk_size;
        let mut vol = Volume::new(UVec3::splat(n as u32 + 2));
        for offset in std::iter::once(IVec3::ZERO).chain(DIRS) {
            let Some(chunk) = self.chunks.get(&(coord + offset)) else {
                continue;
            };
            // O miolo inteiro, ou a fatia do vizinho que encosta nele.
            let range = |a: usize| match offset[a] {
                0 => 0..n,
                1 => 0..1,
                _ => n - 1..n,
            };
            let (x, len) = (range(0).start, range(0).len());
            for z in range(2) {
                for y in range(1) {
                    let from = (x + n * (y + n * z)) as usize;
                    vol.row_mut(IVec3::new(x, y, z) + offset * n + 1, len)
                        .copy_from_slice(&chunk.voxels[from..from + len]);
                }
            }
        }
        vol
    }

    /// Quads de um pedaço no nível `level`.
    #[cfg(test)]
    fn quads(&self, coord: IVec3, level: u8) -> Vec<Quad> {
        chunk_quads(&self.padded(coord), coord.y * self.chunk_size, level)
    }

    fn level(&self, coord: IVec3) -> u8 {
        self.chunks.get(&coord).and_then(|c| c.level).unwrap_or(0)
    }
}

/// Faces de um pedaço cuja base fica na altura `y`, em voxels.
fn chunk_quads(vol: &Volume, y: i32, level: u8) -> Vec<Quad> {
    let mut quads = mesh_volume(vol, 1, level);
    // O fundo do chão nunca é visto.
    quads.retain(|q| q.dir != 3 || y + q.min.y > scene::GROUND_BOTTOM);
    quads
}

/// Material dos voxels: o `StandardMaterial` com a tabela de materiais lida no shader.
pub type VoxelMaterial = ExtendedMaterial<StandardMaterial, VoxelExtension>;

#[derive(ShaderType, Clone, Copy, Debug, Default)]
struct GpuMaterial {
    color: Vec4,
    /// `w` = fração de `color2`.
    color2: Vec4,
    /// x = rugosidade, y = variação.
    params: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct VoxelExtension {
    #[uniform(100)]
    table: [GpuMaterial; MATERIAL_SLOTS],
    // Preenchidos pelo módulo `gi`.
    #[uniform(101)]
    gi: gi::GiParams,
    #[texture(102, dimension = "3d", sample_type = "u_int")]
    gi_cells: Handle<Image>,
    #[storage(103, read_only)]
    probes: Handle<ShaderBuffer>,
    #[texture(104, dimension = "3d")]
    #[sampler(105)]
    coverage: Handle<Image>,
}

impl MaterialExtension for VoxelExtension {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("voxel.wesl")).with_source("embedded"),
        )
    }
}

impl VoxelExtension {
    fn new(knobs: &VoxelKnobs) -> Self {
        Self {
            table: Self::table(knobs),
            gi: default(),
            gi_cells: default(),
            probes: default(),
            coverage: default(),
        }
    }

    fn table(knobs: &VoxelKnobs) -> [GpuMaterial; MATERIAL_SLOTS] {
        let linear = |hex: u32| {
            let [_, r, g, b] = hex.to_be_bytes();
            LinearRgba::from(Srgba::rgb_u8(r, g, b)).to_vec4()
        };
        let mut table = [GpuMaterial::default(); MATERIAL_SLOTS];
        for (id, slot) in table.iter_mut().enumerate() {
            // Ids sem entrada repetem a última.
            let m = knobs.materials[id.saturating_sub(1).min(knobs.materials.len() - 1)];
            *slot = GpuMaterial {
                color: linear(m.color),
                color2: linear(m.color2).with_w(m.mix),
                params: Vec4::new(m.roughness, m.variation, 0.0, 0.0),
            };
        }
        table
    }
}

/// O material único de todas as malhas de voxel, inclusive das que se movem.
#[derive(Resource, Default)]
pub struct VoxelMaterialHandle(pub Handle<VoxelMaterial>);

/// Faces e bytes de uma entidade com malha de voxels; [`VoxelStats`] é a soma.
#[derive(Component, Clone, Copy)]
pub struct VoxelMeshInfo {
    pub faces: usize,
    pub bytes: usize,
}

/// Malha e material de um volume solto, para coisas que se movem: mesmo voxel, giro livre. A
/// origem da malha é o centro do volume.
pub fn voxel_object(
    volume: &Volume,
    meshes: &mut Assets<Mesh>,
    material: &VoxelMaterialHandle,
) -> impl Bundle {
    let quads = mesh_volume(volume, 0, 0);
    let mesh = build_mesh(
        &quads,
        IVec3::ZERO,
        1,
        -volume.size().as_vec3() * VOXEL / 2.0,
    );
    (
        VoxelMeshInfo {
            faces: quads.len(),
            bytes: mesh_bytes(&mesh),
        },
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(material.0.clone()),
    )
}

/// Refaz o que os knobs exigem e escolhe o nível de cada pedaço.
fn update_lod(
    mut commands: Commands,
    knobs: Res<VoxelKnobs>,
    focus: Res<LodFocus>,
    scene: Option<Res<TestScene>>,
    mut world: ResMut<VoxelWorld>,
    materials: Option<ResMut<Assets<VoxelMaterial>>>,
    handle: Res<VoxelMaterialHandle>,
) {
    let applied = knobs.sanitized();
    if knobs.is_changed()
        && let Some(mut materials) = materials
        && let Some(mut material) = materials.get_mut(&handle.0)
    {
        material.extension.table = VoxelExtension::table(&applied);
    }
    if let Some(scene) = scene
        && world.chunk_size != applied.chunk_size as i32
    {
        world.reset(&mut commands, applied.chunk_size);
        scene.generate(&mut world);
    }
    let size = world.chunk_size as f32 * VOXEL;
    let VoxelWorld { chunks, dirty, .. } = &mut *world;
    for (&coord, chunk) in chunks.iter_mut() {
        let min = coord.as_vec3() * size;
        let distance = focus.0.distance(focus.0.clamp(min, min + size));
        let level = applied.level(chunk.level, distance);
        if chunk.level != Some(level) {
            chunk.level = Some(level);
            dirty.insert(coord);
        }
    }
}

/// Uma malha pronta e quantas faces ela tem; `None` se o pedaço não tem nenhuma.
type Built = (usize, Option<Mesh>);

/// Malha de um pedaço. Não lê o mundo: pode rodar em segundo plano.
fn build_chunk(vol: &Volume, coord: IVec3, n: i32, level: u8) -> Built {
    let quads = chunk_quads(vol, coord.y * n, level);
    let mesh = (!quads.is_empty()).then(|| build_mesh(&quads, coord * n, 1 << level, Vec3::ZERO));
    (quads.len(), mesh)
}

/// Refaz as malhas velhas, as mais próximas primeiro. Ao abrir, ocupa o quadro até `remesh_ms`.
/// Depois elas são feitas em segundo plano, e até `remesh_per_frame` entram em cada quadro.
fn remesh(
    mut commands: Commands,
    knobs: Res<VoxelKnobs>,
    focus: Res<LodFocus>,
    mut world: ResMut<VoxelWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Res<VoxelMaterialHandle>,
    mut opened: Local<bool>,
) {
    if world.dirty.is_empty() && world.meshing.is_empty() {
        *opened |= !world.chunks.is_empty();
        return;
    }
    let start = Instant::now();
    let knobs = knobs.sanitized();
    let count = knobs.remesh_per_frame as usize;
    let n = world.chunk_size;
    let mut built = Vec::new();
    if *opened {
        world.meshing.retain(|&coord, task| {
            let ready = (built.len() < count).then(|| check_ready(task)).flatten();
            let waiting = ready.is_none();
            built.extend(ready.map(|mesh| (coord, mesh)));
            waiting
        });
        // Um pedaço que muda de novo espera a malha em curso: a última a entrar é a mais nova.
        let free = |c: &IVec3| !world.meshing.contains_key(c);
        let room = (2 * count).saturating_sub(world.meshing.len());
        let queue = world.dirty.iter().copied().filter(free);
        for coord in world.nearest(queue, focus.0, room.min(count)) {
            let level = world.level(coord);
            let vol = world.padded(coord);
            let task = async move { build_chunk(&vol, coord, n, level) };
            let task = AsyncComputeTaskPool::get_or_init(default).spawn(task);
            world.meshing.insert(coord, task);
            world.dirty.remove(&coord);
        }
    } else {
        let queue = world.nearest(world.dirty.iter().copied(), focus.0, usize::MAX);
        let shared = &*world;
        let pool = ComputeTaskPool::get_or_init(default);
        for wave in queue.chunks(pool.thread_num().max(1)) {
            built.extend(pool.scope(|scope| {
                for &coord in wave {
                    scope.spawn(async move {
                        let vol = shared.padded(coord);
                        (coord, build_chunk(&vol, coord, n, shared.level(coord)))
                    });
                }
            }));
            if start.elapsed().as_secs_f32() * 1000.0 >= knobs.remesh_ms {
                break;
            }
        }
        for (coord, _) in &built {
            world.dirty.remove(coord);
        }
    }

    for (coord, (faces, mesh)) in built {
        let Some(chunk) = world.chunks.get_mut(&coord) else {
            continue;
        };
        if let Some(old) = chunk.entity.take() {
            commands.entity(old).despawn();
        }
        if let Some(mesh) = mesh {
            let info = VoxelMeshInfo {
                faces,
                bytes: mesh_bytes(&mesh),
            };
            chunk.entity = Some(
                commands
                    .spawn((
                        info,
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(material.0.clone()),
                    ))
                    .id(),
            );
        } else if chunk.voxels.iter().all(|&v| v == 0) {
            world.chunks.remove(&coord);
        }
    }
}

fn update_stats(
    world: Res<VoxelWorld>,
    meshes: Query<&VoxelMeshInfo>,
    mut stats: ResMut<VoxelStats>,
) {
    let (faces, mesh_bytes) = meshes
        .iter()
        .fold((0, 0), |(f, b), m| (f + m.faces, b + m.bytes));
    *stats = VoxelStats {
        faces,
        mesh_bytes,
        pending_chunks: world.dirty.len() + world.meshing.len(),
    };
}

/// Tudo menos o que precisa de render; é o que os testes usam.
fn add_core(app: &mut App) {
    app.init_resource::<VoxelKnobs>()
        .init_resource::<LodFocus>()
        .init_resource::<VoxelStats>()
        .init_resource::<VoxelWorld>()
        .add_systems(Update, (update_lod, remesh, update_stats).chain());
}

pub struct VoxelPlugin;

impl Plugin for VoxelPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "voxel.wesl");
        app.add_plugins(MaterialPlugin::<VoxelMaterial>::default());
        add_core(app);
        let extension = VoxelExtension::new(&VoxelKnobs::default().sanitized());
        let material = app
            .world_mut()
            .resource_mut::<Assets<VoxelMaterial>>()
            .add(VoxelMaterial {
                base: StandardMaterial::default(),
                extension,
            });
        app.insert_resource(VoxelMaterialHandle(material))
            .add_plugins((gi::GiPlugin, motion::MotionPlugin))
            .add_systems(Update, spin);
    }
}

#[derive(Component)]
struct Spin;

fn spin(time: Res<Time>, mut query: Query<&mut Transform, With<Spin>>) {
    for mut transform in &mut query {
        transform.rotate_y(time.delta_secs() * 0.6);
    }
}

/// Sistema de `Startup` que monta a cena de teste com cerca de 50 casas.
pub fn setup_test_scene(
    mut commands: Commands,
    knobs: Res<VoxelKnobs>,
    mut world: ResMut<VoxelWorld>,
    mut stats: ResMut<VoxelStats>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Res<VoxelMaterialHandle>,
) {
    let scene = TestScene::default();
    *world = VoxelWorld::new(knobs.sanitized().chunk_size);
    scene.generate(&mut world);
    stats.pending_chunks = world.dirty.len();
    commands.insert_resource(scene);

    // Exemplo de coisa que se move: um caixote girando sobre o cruzamento.
    let mut crate_volume = Volume::new(UVec3::splat(8));
    for i in 0..512 {
        let p = IVec3::new(i % 8, i / 8 % 8, i / 64);
        let edges = p.to_array().iter().filter(|&&c| c == 0 || c == 7).count();
        crate_volume.set(p, if edges >= 2 { 5 } else { 11 });
    }
    commands.spawn((
        voxel_object(&crate_volume, &mut meshes, &material),
        Transform::from_xyz(-4.0, 1.6, 0.0).with_rotation(Quat::from_rotation_z(0.3)),
        Spin,
    ));
}
