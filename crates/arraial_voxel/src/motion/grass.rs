//! Grama: tufos de 1 a 3 voxels plantados onde o topo do mundo é grama.

use bevy::prelude::*;

use super::GrassKnobs;
use super::noise::{hash, noise, smooth};
use super::wind::EAGER;
use crate::VoxelWorld;
use crate::scene::MAP;

/// Lado de um canteiro, em voxels.
pub(super) const TILE: i32 = 64;
/// Canteiros de um lado do mapa.
pub(super) const TILES: i32 = 2 * MAP / TILE;
/// Voxels de grama que cabem em um canteiro.
pub(super) const TILE_ITEMS: usize = 3072;
/// Sorteios de um tufo: ao longe, os de número alto somem primeiro.
pub(super) const RANKS: usize = 64;
/// Materiais em que a grama nasce.
const GROUND: [u8; 2] = [1, 2];
/// Até onde uma ponta se dobra, em casas.
pub(super) const BEND: i32 = 2;

/// A grama de um canteiro, pronta para a placa.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Patch {
    /// Altura do voxel mais baixo, em voxels do mundo.
    pub base: i32,
    /// E a do mais alto.
    pub top: i32,
    /// Um voxel por palavra, em ordem de sorteio. Ver [`pack`].
    pub items: Vec<u32>,
    /// Quantos voxels têm sorteio menor que cada número.
    pub below: [u16; RANKS + 1],
}

/// `x`, `z` e `y` dentro do canteiro (6 bits cada), altura no tufo (2), se é a ponta (1), sorteio
/// (6) e quanto se adianta ao vento (5).
fn pack(p: IVec3, up: i32, tip: bool, rank: i32, eager: i32) -> u32 {
    let word = p.x | p.z << 6 | p.y << 12 | up << 18 | i32::from(tip) << 20 | rank << 21;
    word as u32 | (eager as u32) << 27
}

impl Patch {
    /// De longe, um tufo é uma peça só: fica o voxel da ponta, que o shader estica até o chão.
    pub fn tufts(&self) -> Self {
        let mut below = [0; RANKS + 1];
        let mut items = Vec::new();
        for rank in 0..RANKS {
            let voxels = &self.items[self.below[rank] as usize..self.below[rank + 1] as usize];
            items.extend(voxels.iter().copied().filter(|word| word >> 20 & 1 == 1));
            below[rank + 1] = items.len() as u16;
        }
        Self {
            items,
            below,
            ..*self
        }
    }

    /// Planta o canteiro `tile`, contado do canto do mapa.
    pub fn plant(world: &VoxelWorld, tile: IVec2, knobs: &GrassKnobs) -> Self {
        const SIDE: i32 = TILE + 2 * BEND;
        let corner = tile * TILE - MAP;
        let tops: Vec<Option<(i32, u8)>> = (0..SIDE * SIDE)
            .map(|i| world.top(corner + IVec2::new(i % SIDE, i / SIDE) - BEND))
            .collect();
        let top = |c: IVec2| tops[(c.x + BEND + SIDE * (c.y + BEND)) as usize];

        let mut tufts = Vec::new();
        for z in 0..TILE {
            for x in 0..TILE {
                let c = IVec2::new(x, z);
                let Some((y, material)) = top(c) else {
                    continue;
                };
                let p = corner + c;
                let patches = smooth(0.45, 0.8, noise(p.x as f32 / 22.0, p.y as f32 / 22.0, 33));
                if !GROUND.contains(&material)
                    || hash(p.x, p.y, 31) >= (0.03 + 0.24 * patches) * knobs.density
                {
                    continue;
                }
                // A ponta dobrada nunca entra em uma parede ou em um barranco.
                let open = |o: IVec2| top(c + o).is_none_or(|(top, _)| top <= y + 1);
                let ways = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];
                if !ways.iter().all(|&w| (1..=BEND).all(|far| open(w * far))) {
                    continue;
                }
                let height = 1 + (hash(p.x, p.y, 32) * knobs.height as f32) as i32;
                let rank = (hash(p.x, p.y, 34) * RANKS as f32) as i32;
                let eager = (hash(p.x, p.y, 35) * (EAGER + 1) as f32) as i32;
                tufts.push((rank, IVec3::new(x, y, z), height, eager));
            }
        }
        tufts.sort_by_key(|t| (t.0, t.1.to_array()));
        let base = tufts.iter().map(|t| t.1.y).min().unwrap_or(0);
        let mut patch = Self {
            base,
            top: tufts.iter().map(|t| t.1.y).max().unwrap_or(0),
            items: Vec::new(),
            below: [0; RANKS + 1],
        };
        for (rank, p, height, eager) in tufts {
            let y = p.y - base;
            if y >= TILE || patch.items.len() + height as usize > TILE_ITEMS {
                continue;
            }
            for up in 0..height {
                let p = IVec3::new(p.x, y, p.z);
                patch.items.push(pack(p, up, up == height - 1, rank, eager));
            }
            patch.below[rank as usize + 1] = patch.items.len() as u16;
        }
        for i in 0..RANKS {
            patch.below[i + 1] = patch.below[i + 1].max(patch.below[i]);
        }
        patch
    }
}
