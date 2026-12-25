//! Luz indireta por software (core-03): cópia grosseira dos voxels, pontos de luz e oclusão.
//!
//! Cada célula da cópia é sólida ou ar. Toda célula de ar encostada em uma sólida tem um ponto de
//! luz, que guarda a luz que chega a cada uma das seis direções. A cada quadro, uma fração dos
//! pontos traça raios na cópia (`gi.wesl`); o shader de voxel interpola os pontos.

use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use bevy::asset::{RenderAssetUsages, embedded_asset, load_embedded_asset};
use bevy::core_pipeline::schedule::camera_driver;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{
    storage_buffer_read_only_sized, storage_buffer_sized, texture_3d, uniform_buffer,
};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, RenderGraph, RenderQueue};
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::texture::GpuImage;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::load_shader_library;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{AsyncComputeTaskPool, ComputeTaskPool, Task};
use serde::{Deserialize, Serialize};

use crate::mesher::{MATERIAL_SLOTS, VOXEL, Volume, fuse};
use crate::scene::MAP;
use crate::{LodFocus, VoxelKnobs, VoxelMaterial, VoxelMaterialHandle, VoxelWorld};

/// Região coberta, em voxels: o mapa inteiro, do subsolo a 12,4 m de altura.
/// ponytail: caixa densa e fixa; as colinas da core-04 podem pedir mais altura.
const ORIGIN: IVec3 = IVec3::new(-MAP, -4, -MAP);
const SIZE: IVec3 = IVec3::new(2 * MAP, 128, 2 * MAP);
/// Aresta, em voxels, das células da cópia usada na oclusão.
const COVERAGE_CELL: i32 = 2;
/// Aresta, em células, dos blocos vazios que o raio salta.
const BRICK: i32 = 4;
pub(crate) const SOLID: u32 = 1 << 31;
/// Voltas de média curta depois de uma mudança: tempo de a luz antiga sair e rebater de novo.
const HOLD_CYCLES: f32 = 8.0;
/// Voltas de reforço depois disso (`GiLevel::rays_change`), para a média longa começar limpa.
const BOOST_CYCLES: f32 = 8.0;
/// Giro do sol em um quadro que conta como mudança completa.
const SUN_CHANGE: f32 = 0.005;

/// Um nível de qualidade. Muda a quantidade de raios e a resolução, nunca o algoritmo.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GiLevel {
    /// Aresta da célula da cópia grosseira, em voxels: 2 ou 4. É também a distância entre pontos.
    pub cell: u32,
    /// Raios por ponto; 0 desliga o GI e deixa só a luz do céu e a oclusão.
    pub rays: u32,
    /// Em quantos quadros todos os pontos são atualizados.
    pub refresh: u32,
    /// O mesmo enquanto a luz muda; 0 = sem reforço.
    #[serde(default)]
    pub rays_change: u32,
    #[serde(default)]
    pub refresh_change: u32,
}

impl GiLevel {
    /// O nível com o reforço ligado.
    fn boosted(self) -> Self {
        let or = |change: u32, base: u32| if change > 0 { change } else { base };
        Self {
            rays: or(self.rays_change, self.rays),
            refresh: or(self.refresh_change, self.refresh),
            ..self
        }
    }
}

/// Knobs da core-03. O app recarrega este recurso de `assets/config/gi.ron`.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GiKnobs {
    /// Índice em `levels`.
    pub quality: usize,
    pub levels: Vec<GiLevel>,
    /// Alcance dos raios, em metros.
    pub range: f32,
    /// Menor peso da luz nova em uma atualização, alcançado com a cena parada há tempo.
    pub blend: f32,
    /// O mesmo logo depois de o sol ou uma construção mudar. Maior = reage mais rápido.
    pub blend_change: f32,
    /// Intensidade da luz rebatida.
    pub bounce: f32,
    /// Cores do céu em sRGB, `0xRRGGBB`, e brilho em cd/m².
    pub sky_zenith: u32,
    pub sky_horizon: u32,
    pub sky_brightness: f32,
    /// Raio da oclusão, em metros, e força de 0 a 1.
    pub ao_radius: f32,
    pub ao_strength: f32,
}

impl Default for GiKnobs {
    fn default() -> Self {
        let level = |cell, rays, refresh| GiLevel {
            cell,
            rays,
            refresh,
            rays_change: 0,
            refresh_change: 0,
        };
        Self {
            quality: 3,
            levels: vec![
                level(4, 0, 1),
                level(4, 12, 30),
                level(4, 24, 20),
                GiLevel {
                    rays_change: 48,
                    refresh_change: 10,
                    ..level(4, 24, 20)
                },
            ],
            range: 24.0,
            blend: 0.01,
            blend_change: 0.3,
            bounce: 1.0,
            sky_zenith: 0x7fb2f0,
            sky_horizon: 0xdfe8f0,
            sky_brightness: 1200.0,
            ao_radius: 0.6,
            ao_strength: 0.8,
        }
    }
}

impl GiKnobs {
    /// Cópia com valores utilizáveis e o nível escolhido.
    fn sanitized(&self) -> (Self, GiLevel) {
        let clamp = |v: f32, or: f32, min: f32, max: f32| {
            if v.is_finite() { v } else { or }.clamp(min, max)
        };
        let level = self
            .levels
            .get(self.quality.min(self.levels.len().saturating_sub(1)))
            .copied()
            .unwrap_or(GiLevel {
                cell: 4,
                rays: 0,
                refresh: 1,
                rays_change: 0,
                refresh_change: 0,
            });
        let level = GiLevel {
            cell: if level.cell <= 2 { 2 } else { 4 },
            rays: level.rays.min(256),
            refresh: level.refresh.clamp(1, 1024),
            rays_change: level.rays_change.min(256),
            refresh_change: level.refresh_change.min(1024),
        };
        let knobs = Self {
            range: clamp(self.range, 24.0, 1.0, 1000.0),
            blend: clamp(self.blend, 0.01, 0.001, 1.0),
            blend_change: clamp(self.blend_change, 0.3, 0.01, 1.0),
            bounce: clamp(self.bounce, 1.0, 0.0, 4.0),
            sky_brightness: clamp(self.sky_brightness, 1200.0, 0.0, 50_000.0),
            ao_radius: clamp(self.ao_radius, 0.6, 0.1, 4.0),
            ao_strength: clamp(self.ao_strength, 0.8, 0.0, 1.0),
            ..self.clone()
        };
        (knobs, level)
    }
}

/// Liga e desliga os efeitos sem mexer nos knobs, para comparar e medir.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct GiSwitch {
    pub gi: bool,
    pub ao: bool,
}

impl Default for GiSwitch {
    fn default() -> Self {
        Self { gi: true, ao: true }
    }
}

/// Números para o relatório de medição.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct GiStats {
    pub probes: usize,
    pub rays_per_frame: usize,
    /// Memória de vídeo das texturas e dos buffers, em bytes.
    pub bytes: usize,
}

/// Igual a `GiParams` em `gi_common.wesl`.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub(crate) struct GiParams {
    dims: IVec3,
    cell: f32,
    origin: Vec3,
    flags: u32,
    sky_zenith: Vec4,
    sky_horizon: Vec4,
    size: Vec3,
    ao_radius: f32,
    ao_strength: f32,
}

/// Igual a `GiFrame` em `gi.wesl`.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
struct GiFrame {
    params: GiParams,
    sun_direction: Vec3,
    probe_count: u32,
    sun_radiance: Vec3,
    rays: u32,
    refresh: u32,
    phase: u32,
    range: f32,
    blend: f32,
    sun_blend: f32,
    bounce: f32,
    rotation: Mat3,
    albedo: [Vec4; MATERIAL_SLOTS],
}

/// A cópia grosseira na CPU. Cada célula é `SOLID | material por direção (5 bits)`, 0 (ar) ou o
/// índice do ponto de luz + 1.
#[derive(Resource, Default)]
pub(crate) struct GiGrid {
    cell: i32,
    chunk_size: i32,
    pub(crate) dims: IVec3,
    pub(crate) cells: Vec<u32>,
    bricks: Vec<u32>,
    /// Célula (índice + 1) de cada ponto; 0 se livre.
    probe_cells: Vec<u32>,
    free: Vec<u32>,
    capacity: usize,
    /// Pedaços que se fundem em segundo plano.
    fusing: HashMap<IVec3, Task<Fused>>,
}

/// O que mudou em um `GiGrid::apply`: caixas de células `[min, max)` e faixa de pontos.
#[derive(Default)]
struct GridChanges {
    boxes: Vec<(IVec3, IVec3)>,
    probes: Option<(usize, usize)>,
    coverage: Vec<(IVec3, Vec<u8>)>,
}

fn cells_in(min: IVec3, max: IVec3) -> impl Iterator<Item = IVec3> {
    (min.z..max.z).flat_map(move |z| {
        (min.y..max.y).flat_map(move |y| (min.x..max.x).map(move |x| IVec3::new(x, y, z)))
    })
}

/// As células e a cobertura de um pedaço.
type Fused = (Vec<u32>, Vec<u8>);

/// Funde um pedaço, com uma camada de vizinhos em volta. Não lê o mundo: pode rodar em segundo
/// plano.
fn fuse_chunk(vol: &Volume, cell: i32) -> Fused {
    let n = vol.size().x - 2;
    let solid = cells_in(IVec3::ZERO, IVec3::splat(n / cell)).map(|c| {
        fuse(vol, c * cell + 1, cell).map_or(0, |materials| {
            let materials = materials.iter().enumerate();
            materials.fold(SOLID, |bits, (d, &m)| bits | (m as u32 & 31) << (d * 5))
        })
    });
    let f = COVERAGE_CELL;
    let coverage = cells_in(IVec3::ZERO, IVec3::splat(n / f)).map(|c| {
        let min = c * f + 1;
        let rows = (0..f * f).map(|i| IVec3::new(0, i % f, i / f));
        let full: usize = rows
            .map(|r| vol.row(min + r, f as usize))
            .map(|row| row.iter().filter(|&&m| m != 0).count())
            .sum();
        (full * 255 / (f * f * f) as usize) as u8
    });
    (solid.collect(), coverage.collect())
}

impl GiGrid {
    fn new(cell: i32, chunk_size: i32) -> Self {
        let dims = SIZE / cell;
        let bricks = dims / BRICK;
        Self {
            cell,
            chunk_size,
            dims,
            cells: vec![0; dims.element_product() as usize],
            bricks: vec![0; bricks.element_product() as usize],
            probe_cells: Vec::new(),
            free: Vec::new(),
            // O chão inteiro usa um ponto por coluna; as construções, algumas camadas a mais.
            capacity: (dims.x * dims.z * 5) as usize,
            fusing: HashMap::default(),
        }
    }

    pub(crate) fn index(&self, c: IVec3) -> usize {
        (c.x + self.dims.x * (c.y + self.dims.y * c.z)) as usize
    }

    fn get(&self, c: IVec3) -> u32 {
        let inside = c.cmpge(IVec3::ZERO).all() && c.cmplt(self.dims).all();
        if inside { self.cells[self.index(c)] } else { 0 }
    }

    /// Célula que contém um ponto do mundo, em metros.
    #[cfg(test)]
    pub(crate) fn cell_at(&self, p: Vec3) -> IVec3 {
        ((p / VOXEL).floor().as_ivec3() - ORIGIN).div_euclid(IVec3::splat(self.cell))
    }

    /// Refaz de uma vez a cópia dos pedaços `changed`.
    fn apply(&mut self, world: &VoxelWorld, changed: &[IVec3]) -> GridChanges {
        let cell = self.cell;
        let fused = ComputeTaskPool::get_or_init(default).scope(|scope| {
            for part in changed.chunks(2) {
                scope.spawn(async move {
                    let fuse = |&chunk| (chunk, fuse_chunk(&world.padded(chunk), cell));
                    part.iter().map(fuse).collect::<Vec<_>>()
                });
            }
        });
        self.merge(fused.into_iter().flatten())
    }

    /// Traz para a cópia pedaços já fundidos e acerta os pontos em volta deles.
    fn merge(&mut self, fused: impl IntoIterator<Item = (IVec3, Fused)>) -> GridChanges {
        let n = self.chunk_size;
        let cell = self.cell;
        let mut changes = GridChanges::default();
        // Onde uma célula ficou ou deixou de ser cheia: só aí os pontos de luz mudam.
        let mut moved = Vec::new();
        for (chunk, (solid, coverage)) in fused {
            let min = (chunk * n - ORIGIN).div_euclid(IVec3::splat(cell));
            let max = min + n / cell;
            let (mut repainted, mut reshaped) = (false, false);
            for (c, value) in cells_in(min, max).zip(solid) {
                if c.cmplt(IVec3::ZERO).any() || c.cmpge(self.dims).any() {
                    continue;
                }
                let i = self.index(c);
                let old = self.cells[i];
                if value != 0 && old != 0 && old & SOLID == 0 {
                    self.release(old - 1, &mut changes);
                }
                if value != 0 || old & SOLID != 0 {
                    repainted |= value != old;
                    reshaped |= (value ^ old) & SOLID != 0;
                    self.cells[i] = value;
                }
            }
            let lo = (min - 1).max(IVec3::ZERO);
            let hi = (max + 1).min(self.dims);
            if repainted && lo.cmplt(hi).all() {
                changes.boxes.push((lo, hi));
                moved.extend(reshaped.then_some((lo, hi)));
            }
            changes.coverage.push((chunk, coverage));
        }

        for &(lo, hi) in &moved {
            for c in cells_in(lo, hi) {
                let i = self.index(c);
                let value = self.cells[i];
                if value & SOLID != 0 {
                    continue;
                }
                let near = cells_in(c - 1, c + 2).any(|p| self.get(p) & SOLID != 0);
                if near && value == 0 {
                    self.cells[i] = self.allocate(i as u32 + 1, &mut changes);
                } else if !near && value != 0 {
                    self.release(value - 1, &mut changes);
                    self.cells[i] = 0;
                }
            }
        }
        for &(lo, hi) in &moved {
            for b in cells_in(lo / BRICK, (hi - 1) / BRICK + 1) {
                let min = b * BRICK;
                let full = cells_in(min, min + BRICK).any(|c| self.get(c) & SOLID != 0);
                let d = self.dims / BRICK;
                self.bricks[(b.x + d.x * (b.y + d.y * b.z)) as usize] = u32::from(full);
            }
        }
        changes
    }

    fn write_probe(&mut self, probe: u32, cell: u32, changes: &mut GridChanges) {
        let probe = probe as usize;
        self.probe_cells[probe] = cell;
        let (lo, hi) = changes.probes.unwrap_or((probe, probe + 1));
        changes.probes = Some((lo.min(probe), hi.max(probe + 1)));
    }

    /// Índice + 1 de um ponto novo, ou 0 se a memória reservada acabou.
    fn allocate(&mut self, cell: u32, changes: &mut GridChanges) -> u32 {
        let probe = match self.free.pop() {
            Some(probe) => probe,
            None if self.probe_cells.len() < self.capacity => {
                self.probe_cells.push(0);
                self.probe_cells.len() as u32 - 1
            }
            None => {
                warn_once!("GI: faltam pontos de luz; parte da cidade fica sem luz indireta");
                return 0;
            }
        };
        self.write_probe(probe, cell, changes);
        probe + 1
    }

    fn release(&mut self, probe: u32, changes: &mut GridChanges) {
        self.write_probe(probe, 0, changes);
        self.free.push(probe);
    }

    pub(crate) fn live_probes(&self) -> usize {
        self.probe_cells.len() - self.free.len()
    }
}

/// Escrita parcial em uma textura ou buffer que já existe na placa.
pub(crate) enum Upload {
    Texture {
        image: AssetId<Image>,
        origin: IVec3,
        size: IVec3,
        texel: u32,
        data: Vec<u8>,
    },
    Buffer {
        buffer: AssetId<ShaderBuffer>,
        offset: u64,
        data: Vec<u8>,
    },
}

/// Fila de escritas, partilhada com o mundo de render.
#[derive(Resource, Clone, Default)]
pub(crate) struct Uploads(pub(crate) Arc<Mutex<Vec<Upload>>>);

/// O que o mundo de render precisa a cada quadro.
#[derive(Resource, Clone, Default, ExtractResource)]
#[extract_app(RenderApp)]
pub(crate) struct GiRender {
    frame: GiFrame,
    cells: Handle<Image>,
    bricks: Handle<Image>,
    coverage: Handle<Image>,
    probe_cells: Handle<ShaderBuffer>,
    probes: Handle<ShaderBuffer>,
    rays: Handle<ShaderBuffer>,
    /// Tamanho do buffer de raios, em palavras.
    ray_words: usize,
    /// Voltas completas por todos os pontos.
    cycle: u32,
    /// Voltas desde o fim da última mudança (negativo enquanto ela dura): a média se alonga enquanto nada muda.
    settled: f32,
}

/// Rotação uniforme das direções dos raios. As voltas de um mesmo ponto caem bem espalhadas.
fn ray_rotation(cycle: u32, phase: u32) -> Mat3 {
    let u = |a: f64, b: f64| ((cycle as f64 * a + phase as f64 * b) % 1.0) as f32;
    let (u, v, w) = (
        u(0.819_172_5, 0.569_840_3),
        u(0.671_043_6, 0.754_877_7),
        u(0.549_700_5, 0.618_034_0),
    );
    let (v, w) = (v * std::f32::consts::TAU, w * std::f32::consts::TAU);
    let (a, b) = ((1.0 - u).sqrt(), u.sqrt());
    Mat3::from_quat(Quat::from_xyzw(a * v.sin(), a * v.cos(), b * w.sin(), b * w.cos()).normalize())
}

fn bytes(words: impl IntoIterator<Item = u32>) -> Vec<u8> {
    let words = words.into_iter();
    let mut bytes = Vec::with_capacity(words.size_hint().0 * 4);
    words.for_each(|word| bytes.extend_from_slice(&word.to_le_bytes()));
    bytes
}

fn texture(images: &mut Assets<Image>, size: IVec3, format: TextureFormat) -> Handle<Image> {
    let size = size.as_uvec3();
    let mut image = Image::new_uninit(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: size.z,
        },
        TextureDimension::D3,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    image.sampler = bevy::image::ImageSampler::linear();
    images.add(image)
}

/// Leva as mudanças do mundo para a cópia grosseira e monta os parâmetros do quadro.
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_gi(
    knobs: Res<GiKnobs>,
    voxel_knobs: Res<VoxelKnobs>,
    switch: Res<GiSwitch>,
    focus: Res<LodFocus>,
    sun: Query<(&DirectionalLight, &GlobalTransform)>,
    uploads: Res<Uploads>,
    handle: Res<VoxelMaterialHandle>,
    mut world: ResMut<VoxelWorld>,
    mut grid: ResMut<GiGrid>,
    mut render: ResMut<GiRender>,
    mut stats: ResMut<GiStats>,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<VoxelMaterial>>,
) {
    if world.chunk_size == 0 {
        return;
    }
    let (knobs, mut level) = knobs.sanitized();
    if !switch.gi || level.rays == 0 {
        level.rays = 0;
        level.rays_change = 0;
    }
    let cell = level.cell as i32;
    let reset = grid.cell != cell || grid.chunk_size != world.chunk_size;
    if reset {
        *grid = GiGrid::new(cell, world.chunk_size);
        world.changed = world.chunks.keys().copied().collect();
        uploads.0.lock().unwrap().clear();
        let mut buffer = |size: usize| {
            buffers.add(ShaderBuffer::with_size(
                size as u64,
                RenderAssetUsages::RENDER_WORLD,
            ))
        };
        *render = GiRender {
            cells: texture(&mut images, grid.dims, TextureFormat::R32Uint),
            bricks: texture(&mut images, grid.dims / BRICK, TextureFormat::R32Uint),
            coverage: texture(&mut images, SIZE / COVERAGE_CELL, TextureFormat::R8Unorm),
            probe_cells: buffer(grid.capacity * 4),
            probes: buffer(grid.capacity * 32),
            rays: buffer(4),
            ray_words: 1,
            ..default()
        };
    }

    // Só o começo é de uma vez. Depois os pedaços se fundem em segundo plano, no ritmo das malhas.
    let changes = if reset {
        let all: Vec<IVec3> = world.changed.drain().collect();
        Some(grid.apply(&world, &all))
    } else {
        let count = voxel_knobs.sanitized().remesh_per_frame as usize;
        let mut fused = Vec::new();
        grid.fusing.retain(|&coord, task| {
            let ready = (fused.len() < count).then(|| check_ready(task)).flatten();
            let waiting = ready.is_none();
            fused.extend(ready.map(|cells| (coord, cells)));
            waiting
        });
        // Um pedaço que muda de novo espera a versão em curso: a última a entrar é a mais nova.
        let free = |c: &IVec3| !grid.fusing.contains_key(c);
        let room = (2 * count).saturating_sub(grid.fusing.len());
        let queue = world.changed.iter().copied().filter(free);
        for coord in world.nearest(queue, focus.0, room.min(count)) {
            let vol = world.padded(coord);
            let task = async move { fuse_chunk(&vol, cell) };
            let task = AsyncComputeTaskPool::get_or_init(default).spawn(task);
            grid.fusing.insert(coord, task);
            world.changed.remove(&coord);
        }
        (!fused.is_empty()).then(|| grid.merge(fused))
    };
    if let Some(changes) = changes {
        render.settled = -HOLD_CYCLES;
        // A fila só é trancada para entregar tudo de uma vez, no fim, e nunca enquanto se espera
        // outras threads: uma delas pode estar parada em `upload`, à espera da fila, e o jogo
        // pararia para sempre.
        let mut queue = Vec::new();
        for &(lo, hi) in &changes.boxes {
            queue.push(Upload::Texture {
                image: render.cells.id(),
                origin: lo,
                size: hi - lo,
                texel: 4,
                data: bytes(cells_in(lo, hi).map(|c| grid.get(c))),
            });
        }
        if !changes.boxes.is_empty() {
            queue.push(Upload::Texture {
                image: render.bricks.id(),
                origin: IVec3::ZERO,
                size: grid.dims / BRICK,
                texel: 4,
                data: bytes(grid.bricks.iter().copied()),
            });
        }
        let n = world.chunk_size;
        for (chunk, coverage) in changes.coverage {
            let origin = (chunk * n - ORIGIN).div_euclid(IVec3::splat(COVERAGE_CELL));
            let end = origin + n / COVERAGE_CELL;
            let (lo, hi) = (origin.max(IVec3::ZERO), end.min(SIZE / COVERAGE_CELL));
            if lo.cmpge(hi).any() {
                continue;
            }
            let inside = |c: IVec3| c.cmpge(lo).all() && c.cmplt(hi).all();
            queue.push(Upload::Texture {
                image: render.coverage.id(),
                origin: lo,
                size: hi - lo,
                texel: 1,
                data: cells_in(origin, end)
                    .zip(coverage)
                    .filter_map(|(c, v)| inside(c).then_some(v))
                    .collect(),
            });
        }
        if let Some((lo, hi)) = changes.probes {
            queue.push(Upload::Buffer {
                buffer: render.probe_cells.id(),
                offset: lo as u64 * 4,
                data: bytes(grid.probe_cells[lo..hi].iter().copied()),
            });
        }
        uploads.0.lock().unwrap().append(&mut queue);
    }

    let probes = grid.probe_cells.len();
    let ray_count = |level: GiLevel| match level.rays as usize {
        0 => 0,
        rays => probes.div_ceil(level.refresh as usize) * (rays + 1),
    };
    // Reserva já para o reforço: o buffer não muda no meio de uma mudança de luz.
    let words = ray_count(level).max(ray_count(level.boosted()));
    if render.settled < BOOST_CYCLES {
        level = level.boosted();
    }
    let rays = ray_count(level);
    if words > render.ray_words {
        render.ray_words = words;
        render.rays = buffers.add(ShaderBuffer::with_size(
            words as u64 * 4,
            RenderAssetUsages::RENDER_WORLD,
        ));
    }

    let linear = |hex: u32| {
        let [_, r, g, b] = hex.to_be_bytes();
        LinearRgba::from(Srgba::rgb_u8(r, g, b)).to_vec4()
    };
    let old = render.frame.params;
    let params = GiParams {
        dims: grid.dims,
        cell: cell as f32 * VOXEL,
        origin: ORIGIN.as_vec3() * VOXEL,
        flags: u32::from(level.rays > 0) | u32::from(switch.ao) << 1,
        sky_zenith: linear(knobs.sky_zenith) * knobs.sky_brightness,
        sky_horizon: linear(knobs.sky_horizon) * knobs.sky_brightness,
        size: SIZE.as_vec3() * VOXEL,
        ao_radius: knobs.ao_radius,
        ao_strength: knobs.ao_strength,
    };
    let (sun_direction, sun_radiance) = sun.iter().next().map_or(default(), |(light, at)| {
        let color = LinearRgba::from(light.color).to_vec3() * light.illuminance;
        (Vec3::from(at.back()), color / std::f32::consts::PI)
    });
    let turned = sun_direction.distance(render.frame.sun_direction) / SUN_CHANGE;
    let recolored = render.frame.sun_radiance != sun_radiance
        || old.sky_zenith != params.sky_zenith
        || old.sky_horizon != params.sky_horizon
        || old.flags != params.flags;
    let change = (turned + f32::from(recolored)).min(1.0);
    render.settled += 1.0 / level.refresh as f32;
    if change > 0.0 {
        // Uma mudança pequena (sol lento) encurta a média só na proporção dela.
        let limit = (1.0 / change - 1.0) / knobs.blend_change - HOLD_CYCLES;
        render.settled = render.settled.min(limit);
    }
    let blend = 1.0 / (1.0 / knobs.blend_change + render.settled.max(0.0));
    let phase = (render.frame.phase + 1) % level.refresh;
    if phase == 0 {
        render.cycle = render.cycle.wrapping_add(1);
    }
    let materials_table = voxel_knobs.sanitized().materials;
    render.frame = GiFrame {
        params,
        sun_direction,
        probe_count: probes as u32,
        sun_radiance,
        rays: level.rays,
        refresh: level.refresh,
        phase,
        range: knobs.range / params.cell,
        blend: blend.max(knobs.blend),
        sun_blend: knobs.blend_change,
        rotation: ray_rotation(render.cycle, phase),
        bounce: knobs.bounce,
        albedo: std::array::from_fn(|id| {
            let m = materials_table[id.saturating_sub(1).min(materials_table.len() - 1)];
            linear(m.color).lerp(linear(m.color2), m.mix)
        }),
    };

    // O material só muda quando algo que ele lê muda: cada troca refaz o bind group.
    let key = |p: &GiParams| {
        (
            (p.dims, p.flags),
            (p.sky_zenith, p.sky_horizon),
            (p.ao_radius, p.ao_strength),
        )
    };
    if (reset || key(&old) != key(&params))
        && let Some(mut material) = materials.get_mut(&handle.0)
    {
        let extension = &mut material.extension;
        extension.gi = params;
        extension.gi_cells = render.cells.clone();
        extension.probes = render.probes.clone();
        extension.coverage = render.coverage.clone();
    }

    let volume = |v: IVec3| v.element_product() as usize;
    stats.set_if_neq(GiStats {
        probes: grid.live_probes(),
        rays_per_frame: rays,
        bytes: volume(grid.dims) * 4
            + volume(grid.dims / BRICK) * 4
            + volume(SIZE / COVERAGE_CELL)
            + grid.capacity * 36
            + render.ray_words * 4,
    });
}

pub(crate) struct GiPlugin;

impl Plugin for GiPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "gi_common.wesl");
        embedded_asset!(app, "gi.wesl");
        let uploads = Uploads::default();
        app.init_resource::<GiKnobs>()
            .init_resource::<GiSwitch>()
            .init_resource::<GiStats>()
            .init_resource::<GiGrid>()
            .init_resource::<GiRender>()
            .insert_resource(uploads.clone())
            .add_plugins(ExtractResourcePlugin::<GiRender>::default())
            // Depois das transformações, para ler a direção do sol deste quadro.
            .add_systems(PostUpdate, update_gi.after(TransformSystems::Propagate));
        app.sub_app_mut(RenderApp)
            .insert_resource(uploads)
            .add_systems(RenderStartup, init_pipelines)
            .add_systems(
                Render,
                (
                    upload.in_set(RenderSystems::PrepareResources),
                    prepare_bind_group.in_set(RenderSystems::PrepareBindGroups),
                ),
            )
            .add_systems(RenderGraph, dispatch.before(camera_driver));
    }
}

/// Escreve na placa o que já tem destino pronto; o resto espera o próximo quadro.
fn upload(
    uploads: Res<Uploads>,
    images: Res<RenderAssets<GpuImage>>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    queue: Res<RenderQueue>,
) {
    uploads.0.lock().unwrap().retain(|upload| {
        match upload {
            Upload::Texture {
                image,
                origin,
                size,
                texel,
                data,
            } => {
                let Some(image) = images.get(*image) else {
                    return true;
                };
                let (origin, size) = (origin.as_uvec3(), size.as_uvec3());
                queue.write_texture(
                    TexelCopyTextureInfo {
                        origin: Origin3d {
                            x: origin.x,
                            y: origin.y,
                            z: origin.z,
                        },
                        ..image.texture.as_image_copy()
                    },
                    data,
                    TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(size.x * texel),
                        rows_per_image: Some(size.y),
                    },
                    Extent3d {
                        width: size.x,
                        height: size.y,
                        depth_or_array_layers: size.z,
                    },
                );
            }
            Upload::Buffer {
                buffer,
                offset,
                data,
            } => {
                let Some(buffer) = buffers.get(*buffer) else {
                    return true;
                };
                queue.write_buffer(&buffer.buffer, *offset, data);
            }
        }
        false
    });
}

#[derive(Resource)]
struct GiPipelines {
    layout: BindGroupLayoutDescriptor,
    trace_rays: CachedComputePipelineId,
    update_probes: CachedComputePipelineId,
}

fn init_pipelines(mut commands: Commands, assets: Res<AssetServer>, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new(
        "gi",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<GiFrame>(false),
                texture_3d(TextureSampleType::Uint),
                texture_3d(TextureSampleType::Uint),
                storage_buffer_read_only_sized(false, None),
                storage_buffer_sized(false, None),
                storage_buffer_sized(false, None),
            ),
        ),
    );
    let shader = load_embedded_asset!(assets.as_ref(), "gi.wesl");
    let pipeline = |entry: &'static str| {
        cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some(entry.into()),
            layout: vec![layout.clone()],
            shader: shader.clone(),
            entry_point: Some(Cow::from(entry)),
            ..default()
        })
    };
    let (trace_rays, update_probes) = (pipeline("trace_rays"), pipeline("update_probes"));
    commands.insert_resource(GiPipelines {
        layout,
        trace_rays,
        update_probes,
    });
}

#[derive(Resource)]
struct GiBindGroup(BindGroup);

#[allow(clippy::too_many_arguments)]
fn prepare_bind_group(
    mut commands: Commands,
    render: Res<GiRender>,
    pipelines: Res<GiPipelines>,
    cache: Res<PipelineCache>,
    images: Res<RenderAssets<GpuImage>>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut uniform: Local<UniformBuffer<GiFrame>>,
) {
    let (Some(cells), Some(bricks), Some(probe_cells), Some(probes), Some(rays)) = (
        images.get(&render.cells),
        images.get(&render.bricks),
        buffers.get(&render.probe_cells),
        buffers.get(&render.probes),
        buffers.get(&render.rays),
    ) else {
        commands.remove_resource::<GiBindGroup>();
        return;
    };
    uniform.set(render.frame);
    uniform.write_buffer(&device, &queue);
    commands.insert_resource(GiBindGroup(device.create_bind_group(
        "gi",
        &cache.get_bind_group_layout(&pipelines.layout),
        &BindGroupEntries::sequential((
            &*uniform,
            &cells.texture_view,
            &bricks.texture_view,
            probe_cells.buffer.as_entire_buffer_binding(),
            probes.buffer.as_entire_buffer_binding(),
            rays.buffer.as_entire_buffer_binding(),
        )),
    )));
}

fn dispatch(
    mut context: RenderContext,
    render: Res<GiRender>,
    bind_group: Option<Res<GiBindGroup>>,
    pipelines: Res<GiPipelines>,
    cache: Res<PipelineCache>,
) {
    let frame = &render.frame;
    let (Some(bind_group), Some(trace_rays), Some(update_probes)) = (
        bind_group,
        cache.get_compute_pipeline(pipelines.trace_rays),
        cache.get_compute_pipeline(pipelines.update_probes),
    ) else {
        return;
    };
    if frame.rays == 0 || frame.probe_count == 0 {
        return;
    }
    let slots = frame.probe_count.div_ceil(frame.refresh);
    let diagnostics = context.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    for (name, pipeline, count) in [
        ("gi_rays", trace_rays, slots * (frame.rays + 1)),
        ("gi_probes", update_probes, slots),
    ] {
        let mut pass = context
            .command_encoder()
            .begin_compute_pass(&ComputePassDescriptor {
                label: Some(name),
                ..default()
            });
        let span = diagnostics.pass_span(&mut pass, name);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind_group.0, &[]);
        // ponytail: o limite de 65535 grupos corta os últimos pontos; só um nível absurdo chega lá.
        pass.dispatch_workgroups(count.div_ceil(64).min(65_535), 1, 1);
        span.end(&mut pass);
    }
}

#[cfg(test)]
#[path = "gi_tests.rs"]
mod tests;
