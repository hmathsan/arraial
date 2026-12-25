//! Cena de teste da core-02: chão, ruas, cerca de 50 casas e árvores, portados à mão do protótipo
//! `prototypes/alinhamento-voxels.html`. Não é o gerador de verdade (core-06) nem a Malha (core-04).

use bevy::prelude::*;
use bevy::tasks::ComputeTaskPool;

use crate::VoxelWorld;
use crate::mesher::VOXEL;

/// Metade do lado do mapa, em voxels (128 m).
pub const MAP: i32 = 640;
/// O chão ocupa `[GROUND_BOTTOM, 0)` em voxels.
pub const GROUND_BOTTOM: i32 = -3;
/// Acima desta camada não há nada, em voxels: é o topo da cópia da luz indireta.
pub(crate) const CEILING: i32 = 123;
/// Teto da cena, em voxels.
const TOP: i32 = 96;

const GRASS: u8 = 1;
const STREET: u8 = 3;
const EARTH: u8 = 5;
const LIMEWASH: u8 = 6;
const TILE: u8 = 7;
const TILE_DARK: u8 = 8;
const GLASS: u8 = 9;
const WOOD: u8 = 14;
const LEAF: u8 = 15;
const STONE: u8 = 17;

/// Descrição de uma casa da cena de teste.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct House {
    /// Centro no chão, em metros (x, z).
    pub center: Vec2,
    /// Giro em radianos; em zero a fachada olha para -Z.
    pub yaw: f32,
    pub width: f32,
    pub depth: f32,
    pub height: f32,
    pub floors: u8,
    /// Material das molduras.
    pub trim: u8,
}

const OVERHANG: f32 = 0.45;
const SLOPE: f32 = 0.55;

impl House {
    fn axes(&self) -> (Vec2, Vec2) {
        let (s, c) = self.yaw.sin_cos();
        (Vec2::new(c, s), Vec2::new(-s, c))
    }

    /// Caixa envolvente em voxels, `[min, max)`.
    pub(crate) fn bounds(&self) -> (IVec3, IVec3) {
        let (x, z) = self.axes();
        let half = Vec2::new(self.width / 2.0 + 0.2, self.depth / 2.0 + OVERHANG);
        let ext = x.abs() * half.x + z.abs() * half.y;
        let top = self.height + SLOPE * self.depth / 2.0 + 0.4;
        let lo = ((self.center - ext) / VOXEL).floor().as_ivec2();
        let hi = ((self.center + ext) / VOXEL).ceil().as_ivec2();
        (
            IVec3::new(lo.x, 0, lo.y),
            IVec3::new(hi.x, (top / VOXEL).ceil() as i32, hi.y),
        )
    }

    /// Material no ponto `p` do mundo (metros), 0 se vazio. Porte de `house()` do protótipo.
    fn sample(&self, p: Vec3) -> u8 {
        let (x, z) = self.axes();
        let rel = p.xz() - self.center;
        let (w, d, height) = (self.width, self.depth, self.height);
        let u = rel.dot(x) + w / 2.0;
        let v = rel.dot(z) + d / 2.0;
        let h = p.y;
        let roof = height + SLOPE * v.min(d - v);
        if u > -0.15 && u < w + 0.15 && v > -OVERHANG && v < d + OVERHANG {
            let cap = (u / 0.4).rem_euclid(1.0) < 0.5;
            if h > roof && h < roof + 0.22 + if cap { 0.1 } else { 0.0 } {
                return if cap { TILE } else { TILE_DARK };
            }
        }
        if u < 0.0 || v < 0.0 || u > w || v > d || h > roof {
            return 0;
        }
        if h < 0.35 {
            return STONE;
        }
        let front = v < d / 2.0;
        let depth = if front { v } else { d - v };
        let side = u.min(w - u);
        // Cunhais e frechal. O protótipo usava 12 cm no frechal; a 10 cm, 15 cm sobrevive torto.
        if side < 0.3 && depth < 0.35 && h < height {
            return self.trim;
        }
        if h > height - 0.25 && depth < 0.15 && h < height {
            return self.trim;
        }
        if depth < 0.4 && h < height {
            let n = (w / 2.0).round().max(2.0);
            let bay = w / n;
            let i = (u / bay).floor();
            let x = (u - (i + 0.5) * bay).abs();
            for floor in 0..self.floors {
                let y = h - 0.35 - floor as f32 * 2.8;
                let door =
                    (floor == 0 && front && i as i32 == n as i32 >> 1) || (floor == 1 && front);
                let low = if door { 0.0 } else { 0.9 };
                if y > low - 0.15 && y < 2.25 && x < 0.6 {
                    let inner = x < 0.45 && y > low && y < 2.1;
                    if !inner {
                        return self.trim;
                    } else if depth < 0.16 {
                        return 0;
                    } else if door {
                        return WOOD;
                    }
                    // Pinázios: no mínimo um voxel de largura.
                    let muntin = x < VOXEL || (y - 1.5).abs() < VOXEL / 2.0;
                    return if muntin { LIMEWASH } else { GLASS };
                }
            }
        }
        LIMEWASH
    }
}

fn hash(a: i32, b: i32, c: i32) -> f32 {
    let mut h = (a.wrapping_mul(374_761_393))
        .wrapping_add(b.wrapping_mul(668_265_263))
        .wrapping_add(c.wrapping_mul(2_147_483_647)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

const TREE_REACH: f32 = 2.6;

/// Porte de `tree()`: tronco e sete tufos de folha, em coordenadas relativas ao pé.
fn tree(p: Vec3, voxel: IVec3, seed: i32) -> u8 {
    if p.xz().length() < 0.16 && p.y < 2.4 {
        return WOOD;
    }
    // Ruído em cubos de 20 cm: a 10 cm a copa triplicaria as faces.
    let noise = hash(voxel.x >> 1, voxel.y >> 1, voxel.z >> 1);
    for i in 0..6 {
        let angle = i as f32 * 1.05 + seed as f32;
        let ring = if i == 0 { 0.0 } else { 0.9 };
        let cy = if i == 0 {
            3.7
        } else {
            2.6 + hash(i, seed, 3) * 1.2
        };
        let radius = 1.05 + hash(i, seed, 4) * 0.35;
        let center = Vec3::new(angle.cos() * ring, cy, angle.sin() * ring);
        if p.distance(center) < radius * (0.82 + 0.3 * noise) {
            return LEAF + (i % 2) as u8;
        }
    }
    0
}

/// Descrição da cena de teste. Os voxels são derivados dela (ADR 0001).
#[derive(Resource, Clone, Debug)]
pub struct TestScene {
    pub houses: Vec<House>,
    trees: Vec<Vec2>,
    streets: Vec<[Vec2; 2]>,
    /// Cômodos ocos para conferir a luz indireta (core-03).
    rooms: Vec<Room>,
}

/// Cômodo oco de 4 x 4 m por 3 m de altura, com paredes e teto de 20 cm.
#[derive(Clone, Copy, Debug)]
struct Room {
    /// Canto mínimo, em voxels.
    min: IVec3,
    /// Sem a parede +Z.
    open: bool,
}

impl Room {
    const SIZE: IVec3 = IVec3::new(40, 30, 40);

    fn sample(&self, voxel: IVec3) -> u8 {
        let p = voxel - self.min;
        let wall = p.x < 2 || p.x >= 38 || p.z < 2 || (p.z >= 38 && !self.open);
        if wall || p.y >= 28 { LIMEWASH } else { 0 }
    }
}

fn segment_distance(p: Vec2, [a, b]: [Vec2; 2]) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

impl Default for TestScene {
    fn default() -> Self {
        let s = |ax, az, bx, bz| [Vec2::new(ax, az), Vec2::new(bx, bz)];
        // Duas ruas retas e três fora de eixo, para a escadinha aparecer.
        let streets = vec![
            s(-56.0, 0.0, 56.0, 0.0),
            s(-4.0, -52.0, -4.0, 52.0),
            s(-52.0, -38.0, 48.0, -14.0),
            s(-50.0, 16.0, 6.0, 44.0),
            s(10.0, 46.0, 50.0, 8.0),
        ];
        // Casas dos dois lados de cada rua, viradas para ela, em passos fixos.
        let mut houses: Vec<House> = Vec::new();
        for slot in 0..24 {
            for (n, &[a, b]) in streets.iter().enumerate() {
                for side in [1.0f32, -1.0] {
                    let dir = (b - a).normalize();
                    // Ordem de dentro para fora: a vila fica densa no centro.
                    let step = ((slot + 1) / 2) as f32 * if slot % 2 == 0 { 1.0 } else { -1.0 };
                    let t = (a.distance(b) / 2.0) + step * 9.5 + n as f32 * 1.3;
                    if houses.len() >= 50 || t < 4.0 || t > a.distance(b) - 4.0 {
                        continue;
                    }
                    let k = houses.len() as i32;
                    let width = 6.0 + (hash(k, 1, 0) * 3.0).floor();
                    let depth = 5.0 + (hash(k, 2, 0) * 3.0).floor();
                    let floors = if hash(k, 3, 0) < 0.3 { 2 } else { 1 };
                    // +Z local aponta para longe da rua.
                    let away = Vec2::new(-dir.y, dir.x) * side;
                    let center = a + dir * t + away * (2.6 + depth / 2.0);
                    let radius = width.max(depth) / 2.0;
                    let free = center.abs().max_element() < 58.0
                        // A própria rua já está respeitada pelo recuo; as outras, pelo raio.
                        && streets
                            .iter()
                            .enumerate()
                            .all(|(i, &st)| i == n || segment_distance(center, st) > radius + 2.0)
                        && houses
                            .iter()
                            .all(|h| h.center.distance(center) > radius + h.width.max(h.depth) / 2.0 + 0.8);
                    if free {
                        houses.push(House {
                            center,
                            yaw: (-away.x).atan2(away.y),
                            width,
                            depth,
                            height: if floors == 2 { 6.2 } else { 3.4 },
                            floors,
                            trim: 10 + (k % 4) as u8,
                        });
                    }
                }
            }
        }
        let trees = (0..400)
            .map(|i| Vec2::new(hash(i, 7, 1), hash(i, 9, 2)) * 100.0 - 50.0)
            .filter(|&p| {
                streets.iter().all(|&s| segment_distance(p, s) > 4.0)
                    && houses
                        .iter()
                        .all(|h| h.center.distance(p) > h.width.max(h.depth) / 2.0 + 3.0)
            })
            .take(24)
            .collect();
        let rooms = vec![
            Room {
                min: IVec3::new(180, 0, 140),
                open: false,
            },
            Room {
                min: IVec3::new(122, 0, 122),
                open: true,
            },
        ];
        Self {
            houses,
            trees,
            streets,
            rooms,
        }
    }
}

impl TestScene {
    /// Voxels do pedaço `coord` (aresta `n`), gerados do zero a partir da descrição.
    pub(crate) fn chunk(&self, coord: IVec3, n: i32) -> Vec<u8> {
        let lo = coord * n;
        let hi = lo + IVec3::splat(n);
        let mut voxels = vec![0u8; (n * n * n) as usize];
        let mut fill = |min: IVec3, max: IVec3, sample: &dyn Fn(Vec3, IVec3) -> u8| {
            let (min, max) = (min.max(lo), max.min(hi));
            for z in min.z..max.z {
                for y in min.y..max.y {
                    for x in min.x..max.x {
                        let p = IVec3::new(x, y, z);
                        let m = sample((p.as_vec3() + 0.5) * VOXEL, p);
                        if m != 0 {
                            let l = p - lo;
                            voxels[(l.x + n * (l.y + n * l.z)) as usize] = m;
                        }
                    }
                }
            }
        };
        // Chão: a rua fica um voxel abaixo do resto, então nos níveis grossos tudo vira plano.
        fill(
            IVec3::new(-MAP, GROUND_BOTTOM, -MAP),
            IVec3::new(MAP, 0, MAP),
            &|p, v| {
                let d = self
                    .streets
                    .iter()
                    .map(|&s| segment_distance(p.xz(), s))
                    .fold(f32::MAX, f32::min);
                match v.y {
                    -1 if d < 1.7 => 0,
                    -1 if d < 2.0 => STONE,
                    -1 => GRASS,
                    -2 if d < 1.7 => STREET,
                    _ => EARTH,
                }
            },
        );
        for house in &self.houses {
            let (min, max) = house.bounds();
            fill(min, max, &|p, _| house.sample(p));
        }
        for room in &self.rooms {
            fill(room.min, room.min + Room::SIZE, &|_, v| room.sample(v));
        }
        for (seed, &foot) in self.trees.iter().enumerate() {
            let r = IVec3::new((TREE_REACH / VOXEL) as i32, 0, (TREE_REACH / VOXEL) as i32);
            let base = (foot / VOXEL).round().as_ivec2();
            let base = IVec3::new(base.x, 0, base.y);
            let origin = base.as_vec3() * VOXEL;
            fill(base - r, base + r + IVec3::Y * 58, &|p, v| {
                tree(p - origin, v - base, seed as i32)
            });
        }
        voxels
    }

    /// Regenera os pedaços da caixa de voxels `[min, max)`; só os que mudam entram na fila.
    fn regenerate(&self, world: &mut VoxelWorld, min: IVec3, max: IVec3) {
        let n = world.chunk_size();
        let lo = min.div_euclid(IVec3::splat(n));
        let hi = (max - 1).div_euclid(IVec3::splat(n));
        let coords: Vec<IVec3> = (lo.z..=hi.z)
            .flat_map(|z| {
                (lo.y..=hi.y).flat_map(move |y| (lo.x..=hi.x).map(move |x| IVec3::new(x, y, z)))
            })
            .collect();
        let chunks = ComputeTaskPool::get_or_init(default).scope(|scope| {
            for part in coords.chunks(64) {
                scope.spawn(async move {
                    part.iter()
                        .map(|&c| (c, self.chunk(c, n)))
                        .collect::<Vec<_>>()
                });
            }
        });
        for (coord, voxels) in chunks.into_iter().flatten() {
            world.set_chunk(coord, voxels);
        }
    }

    /// Gera a cena inteira no mundo.
    pub fn generate(&self, world: &mut VoxelWorld) {
        self.regenerate(
            world,
            IVec3::new(-MAP, GROUND_BOTTOM, -MAP),
            IVec3::new(MAP, TOP, MAP),
        );
    }

    /// Troca a descrição de uma casa e refaz só a união das caixas antiga e nova.
    pub fn set_house(&mut self, index: usize, house: House, world: &mut VoxelWorld) {
        let Some(slot) = self.houses.get_mut(index) else {
            return;
        };
        let (a0, a1) = slot.bounds();
        *slot = house;
        let (b0, b1) = house.bounds();
        self.regenerate(world, a0.min(b0), a1.max(b1));
    }
}
