//! O mapa: relevo, Malha e Ruas (core-04), Lotes (core-05) e as casas deles (core-06).
//!
//! A verdade é a descrição: os knobs (com a seed) e a lista ordenada de ações (ADR 0001). Os voxels
//! saem dela por [`Map::voxelize`]. Este crate não conhece câmera, entrada nem render.

mod grid;
mod house;
#[cfg(test)]
mod house_tests;
mod lot;
mod noise;
mod prop;
mod raster;
#[cfg(test)]
mod tests;
mod works;
#[cfg(test)]
mod works_tests;

use std::collections::BTreeMap;

use arraial_voxel::{GROUND_BOTTOM, MAP, VOXEL, VoxelWorld};
use bevy::prelude::*;
use bevy::tasks::ComputeTaskPool;
use serde::{Deserialize, Serialize};

pub use grid::{AREA, Grid, HALF, MIN_WIDTH, Stroke};
use house::Part;
pub use house::{House, HouseKnobs, Opening, OpeningKind, Placed, Town};
pub use lot::{Building, Era, Facade, Lot, LotKnobs, Outcome, Problem};
pub use prop::{PROPS, Prop};
use raster::Raster;
pub use works::{Works, WorksKnobs};

const GRASS: u8 = 1;
const STREET: u8 = 3;
const GRAVEL: u8 = 4;
const EARTH: u8 = 5;
const LIMEWASH: u8 = 6;
const TILE: u8 = 7;
const TILE_DARK: u8 = 8;
const GLASS: u8 = 9;
const WOOD: u8 = 14;
const LEAF: u8 = 15;
const STONE: u8 = 17;
/// Teto do relevo, em voxels: os pedaços até aqui são sempre refeitos juntos.
const TOP: i32 = (MAX_HILL / VOXEL) as i32;
/// A cópia da luz indireta cobre 12,4 m: sobra espaço para uma casa térrea no topo.
const MAX_HILL: f32 = 6.0;
/// Entre os dois lados de uma Rua, a inclinação aceita é esta fração da máxima.
const CROSS_SLOPE: f32 = 0.25;
/// Quanto a beira da Rua oscila, em metros.
const RAGGED: f32 = 0.3;

/// Knobs da core-04. O app os recarrega de `assets/config/map.ron`.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MapKnobs {
    pub seed: u32,
    /// Lado médio da Célula, em metros.
    pub cell_size: f32,
    /// 0 a 1: quanto a fusão dos triângulos foge de um padrão regular.
    pub irregularity: f32,
    /// Altura das colinas, em metros, e distância típica entre elas.
    pub hill_height: f32,
    pub hill_size: f32,
    /// 0 a 1: quanto a Malha cede à curva da Rua, e até que distância, em metros.
    pub relax_strength: f32,
    pub relax_reach: f32,
    /// Subida máxima de uma Rua, em metros por metro.
    pub max_slope: f32,
    /// Largura da terra batida, em metros. O que sobra das Células da Rua vira beira de grama.
    pub street_width: f32,
}

impl Default for MapKnobs {
    fn default() -> Self {
        Self {
            seed: 1,
            cell_size: 4.0,
            irregularity: 1.0,
            hill_height: 5.0,
            hill_size: 45.0,
            relax_strength: 0.8,
            relax_reach: 12.0,
            max_slope: 0.12,
            street_width: 3.2,
        }
    }
}

impl MapKnobs {
    pub fn validate(&self) -> Result<(), String> {
        for (name, value, min, max) in [
            ("cell_size", self.cell_size, 2.5, 10.0),
            ("irregularity", self.irregularity, 0.0, 1.0),
            ("hill_height", self.hill_height, 0.0, MAX_HILL),
            ("hill_size", self.hill_size, 10.0, 1000.0),
            ("relax_strength", self.relax_strength, 0.0, 1.0),
            ("relax_reach", self.relax_reach, 0.0, 100.0),
            ("max_slope", self.max_slope, 0.01, 1.0),
            ("street_width", self.street_width, 1.0, 10.0),
        ] {
            // `contains` é falso para NaN.
            if !(min..=max).contains(&value) {
                return Err(format!("{name} = {value} fora de {min}..={max}"));
            }
        }
        Ok(())
    }

    /// Verdadeiro se as Células de `other` têm os mesmos índices e, a princípio, as mesmas posições.
    pub fn same_grid(&self, other: &Self) -> bool {
        (self.seed, self.cell_size, self.irregularity)
            == (other.seed, other.cell_size, other.irregularity)
    }
}

/// O que o player faz no mapa. A ordem importa: a Malha só relaxa onde nada foi construído.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Células na ordem do traçado.
    Draw(Vec<u32>),
    Erase(Vec<u32>),
    /// As Células do Lote passam a ser estas: cria, aumenta ou reduz. Nenhuma, remove.
    Build {
        lot: u32,
        cells: Vec<u32>,
    },
    /// Sorteia outra versão da Construção de um Lote.
    Vary(u32),
}

impl Action {
    pub fn cells(&self) -> &[u32] {
        match self {
            Self::Draw(cells) | Self::Erase(cells) | Self::Build { cells, .. } => cells,
            Self::Vary(_) => &[],
        }
    }
}

/// Retângulo de colunas de voxels `[min, max)`, em (x, z).
pub type Area = (IVec2, IVec2);

#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Map {
    knobs: MapKnobs,
    grid: Grid,
    actions: Vec<Action>,
    street: Vec<bool>,
    lots: BTreeMap<u32, Lot>,
    /// O Lote de cada Célula: os cantos dela não se movem mais e nenhuma Rua a ocupa.
    lot_of: Vec<Option<u32>>,
    /// Quanto as Ruas erguem ou cortam o relevo em cada canto da Malha, em metros.
    lift: Vec<f32>,
}

/// Onde a terra é batida em uma Célula de Rua.
#[derive(Clone, Debug, PartialEq)]
struct Shape {
    /// Os caminhos dela e das Ruas vizinhas.
    tracks: Vec<[Vec2; 2]>,
    /// Cantos cercados só por Ruas: em um largo não sobra grama no meio.
    full: [bool; 4],
}

/// O que sobra de uma Célula de Rua para os Lotes encostados nela.
struct Verge {
    shape: Shape,
    /// Arestas que dão para um Lote.
    edges: Vec<(Vec2, Vec2, u32)>,
}

/// Tudo de que depende a aparência de uma Célula além do relevo natural.
type Look = Option<(Option<Shape>, [Vec2; 4], [f32; 4])>;

/// As áreas em que o chão de dois mapas de mesmo relevo é diferente.
fn changed(old: &[Look], new: &[Look]) -> Vec<Area> {
    old.iter()
        .zip(new)
        .filter(|(old, new)| old != new)
        .flat_map(|(old, new)| [old, new].into_iter().flatten())
        .map(|(_, corners, _)| columns(corners))
        .collect()
}

/// As colunas de uma pilha de pedaços de lado `n`.
fn tile_raster([x, z]: [i32; 2], n: i32) -> Raster {
    let min = IVec2::new(x, z) * n;
    Raster::new(min, min + n)
}

/// As pilhas de pedaços de lado `n` que uma área toca, dentro do mapa.
fn tiles_in((lo, hi): Area, n: i32) -> impl Iterator<Item = [i32; 2]> {
    let map = IVec2::splat(MAP);
    let lo = lo.max(-map).div_euclid(IVec2::splat(n));
    let hi = (hi.min(map) - 1).div_euclid(IVec2::splat(n));
    (lo.y..=hi.y).flat_map(move |z| (lo.x..=hi.x).map(move |x| [x, z]))
}

impl Map {
    pub fn new(knobs: MapKnobs) -> Self {
        let grid = Grid::new(knobs.seed, knobs.cell_size, knobs.irregularity);
        Self {
            actions: Vec::new(),
            street: vec![false; grid.cells.len()],
            lots: BTreeMap::new(),
            lot_of: vec![None; grid.cells.len()],
            lift: vec![0.0; grid.vertices.len()],
            grid,
            knobs,
        }
    }

    /// Refaz o mapa a partir da descrição.
    pub fn replay(knobs: MapKnobs, actions: &[Action]) -> Self {
        let mut map = Self::new(knobs);
        for action in actions {
            map.apply(action.clone());
        }
        map
    }

    pub fn knobs(&self) -> &MapKnobs {
        &self.knobs
    }

    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    pub fn actions(&self) -> &[Action] {
        &self.actions
    }

    pub fn is_street(&self, cell: u32) -> bool {
        self.street[cell as usize]
    }

    /// Aplica uma ação e devolve as áreas em que o chão mudou. As das casas vêm de [`Town::update`].
    pub fn apply(&mut self, mut action: Action) -> Vec<Area> {
        let draw = matches!(action, Action::Draw(_));
        match &mut action {
            Action::Build { lot, cells } => {
                if self.set_lot(*lot, cells) {
                    self.actions.push(action);
                }
                return Vec::new();
            }
            Action::Vary(lot) => {
                if let Some(lot) = self.lots.get_mut(lot) {
                    lot.seed = noise::scramble(lot.seed, 1);
                    self.actions.push(action);
                }
                return Vec::new();
            }
            // A Rua não toma Células de um Lote: ele precisa sair antes.
            Action::Draw(cells) if cells.iter().any(|&c| self.lot_at(c).is_some()) => {
                return Vec::new();
            }
            Action::Draw(cells) | Action::Erase(cells) => {
                cells.retain(|&c| self.lot_of.get(c as usize) == Some(&None));
            }
        }
        let cells = action.cells();
        if cells.iter().all(|&c| self.is_street(c) == draw) {
            return Vec::new();
        }
        let before = self.looks();
        if draw {
            // Uma Rua pronta também é algo construído.
            let fixed: Vec<bool> = self
                .street
                .iter()
                .zip(&self.lot_of)
                .map(|(&street, lot)| street || lot.is_some())
                .collect();
            let MapKnobs {
                relax_strength,
                relax_reach,
                ..
            } = self.knobs;
            self.grid
                .relax_to(cells, &fixed, relax_strength, relax_reach);
        }
        for &c in cells {
            self.street[c as usize] = draw;
        }
        self.level_streets();
        self.actions.push(action);

        changed(&before, &self.looks())
    }

    fn looks(&self) -> Vec<Look> {
        (0..self.grid.cells.len() as u32)
            .map(|c| {
                let lift = self.grid.cells[c as usize].map(|v| self.lift[v as usize]);
                let street = self.is_street(c);
                (street || lift != [0.0; 4]).then(|| (self.shape(c), self.grid.corners(c), lift))
            })
            .collect()
    }

    /// Relevo sem as Ruas, em metros.
    pub fn natural(&self, p: Vec2) -> f32 {
        noise::hills(self.knobs.seed, p / self.knobs.hill_size) * self.knobs.hill_height
    }

    /// Nivela as Ruas: em cada aresta delas a subida fica dentro do limite. É a média entre só
    /// cortar e só aterrar o relevo, e as duas respeitam o limite por construção. Só depende das
    /// Ruas que existem, não da ordem em que foram traçadas.
    fn level_streets(&mut self) {
        self.lift.fill(0.0);
        let mut limits: Vec<(usize, usize, f32)> = Vec::new();
        for c in (0..self.grid.cells.len() as u32).filter(|&c| self.is_street(c)) {
            let cell = self.grid.cells[c as usize].map(|v| v as usize);
            for k in 0..4 {
                let (a, b) = (cell[k], cell[(k + 1) % 4]);
                let across = self.grid.neighbors[c as usize][k].is_some_and(|n| self.is_street(n));
                let slope = self.knobs.max_slope * if across { CROSS_SLOPE } else { 1.0 };
                let length = self.grid.vertices[a].distance(self.grid.vertices[b]);
                limits.push((a, b, slope * length));
            }
        }
        let natural: Vec<f32> = self
            .grid
            .vertices
            .iter()
            .map(|&p| self.natural(p))
            .collect();
        let (mut cut, mut fill) = (natural.clone(), natural.clone());
        loop {
            let mut changed = false;
            for &(a, b, limit) in &limits {
                for (a, b) in [(a, b), (b, a)] {
                    if cut[a] > cut[b] + limit {
                        cut[a] = cut[b] + limit;
                        changed = true;
                    }
                    if fill[a] < fill[b] - limit {
                        fill[a] = fill[b] - limit;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        for &(a, b, _) in &limits {
            for v in [a, b] {
                self.lift[v] = (cut[v] + fill[v]) / 2.0 - natural[v];
            }
        }
    }

    /// Caminho batido dentro da Célula: segmentos entre os meios das arestas por onde a Rua passa.
    /// Em uma diagonal, os meios ficam quase em linha reta, e a escada de Células não aparece.
    fn track(&self, cell: u32) -> Vec<[Vec2; 2]> {
        let corners = self.grid.corners(cell);
        let middle = |k: usize| (corners[k] + corners[(k + 1) % 4]) / 2.0;
        let around = self.grid.neighbors[cell as usize];
        let mut ends: Vec<Vec2> = (0..4)
            .filter(|&k| around[k].is_some_and(|n| self.is_street(n)))
            .map(middle)
            .collect();
        if ends.len() < 2 {
            // Uma ponta na borda do mapa segue até ela.
            ends.extend((0..4).find(|&k| around[k].is_none()).map(middle));
        }
        match ends[..] {
            [a, b] => vec![[a, b]],
            _ => {
                let center = self.grid.center(cell);
                ends.push(center);
                ends.iter().map(|&end| [end, center]).collect()
            }
        }
    }

    fn shape(&self, cell: u32) -> Option<Shape> {
        self.is_street(cell).then(|| {
            let around = self.grid.neighbors[cell as usize].into_iter().flatten();
            Shape {
                tracks: std::iter::once(cell)
                    .chain(around.filter(|&n| self.is_street(n)))
                    .flat_map(|c| self.track(c))
                    .collect(),
                full: self.grid.cells[cell as usize]
                    .map(|v| self.grid.around(v).iter().all(|&c| self.is_street(c))),
            }
        })
    }

    /// Verdadeiro onde a terra é batida; o resto da Célula é a beira de grama da Rua.
    fn is_track(&self, shape: &Shape, uv: Vec2, p: Vec2) -> bool {
        let k = match (uv.x < 0.5, uv.y < 0.5) {
            (true, true) => 0,
            (false, true) => 1,
            (false, false) => 2,
            (true, false) => 3,
        };
        let half = self.knobs.street_width / 2.0 + noise::ragged(self.knobs.seed, p) * RAGGED;
        shape.full[k]
            || shape
                .tracks
                .iter()
                .any(|&[a, b]| grid::segment_distance(p, a, b) < half)
    }

    /// Distância do meio da Rua até onde um Lote pode chegar: a terra batida e uma beira de grama.
    fn curb(&self) -> f32 {
        self.knobs.street_width / 2.0 + RAGGED * 0.8
    }

    fn verge(&self, cell: u32) -> Option<Verge> {
        let corners = self.grid.corners(cell);
        let edges: Vec<_> = (0..4)
            .filter_map(|k| {
                let lot = self.lot_at(self.grid.neighbors[cell as usize][k]?)?;
                Some((corners[k], corners[(k + 1) % 4], lot))
            })
            .collect();
        let shape = self.shape(cell).filter(|_| !edges.is_empty())?;
        Some(Verge { shape, edges })
    }

    /// O Lote que ocupa um ponto da beira de uma Célula de Rua: o mais próximo do mesmo lado dela.
    /// Sem isso, um canto da Célula que a Rua não usa ficaria vazio e sem dono.
    fn verge_owner(&self, verge: &Verge, cell: u32, p: Vec2) -> Option<u32> {
        let tracks = &verge.shape.tracks;
        let to_track = |p: Vec2| {
            let far = tracks.iter().map(|&[a, b]| grid::segment_distance(p, a, b));
            far.fold(f32::MAX, f32::min)
        };
        // Além do meio-fio só há terra batida nos cantos cheios de um largo.
        let square = || {
            verge.shape.full.contains(&true)
                && self.is_track(&verge.shape, self.grid.uv(cell, p), p)
        };
        if to_track(p) <= self.curb() || square() {
            return None;
        }
        let nearest = |&(a, b, lot): &(Vec2, Vec2, u32)| {
            let t = (p - a).dot(b - a) / a.distance_squared(b);
            (a.lerp(b, t.clamp(0.0, 1.0)), lot)
        };
        verge
            .edges
            .iter()
            .map(nearest)
            // Do outro lado da Rua não vale.
            .filter(|&(q, _)| (1..8).all(|i| to_track(p.lerp(q, i as f32 / 8.0)) > 0.4))
            .min_by(|a, b| a.0.distance(p).total_cmp(&b.0.distance(p)))
            .map(|(_, lot)| lot)
    }

    /// Cantos de Célula de Rua cercados pelo mesmo Lote, que os ocupa: `(Rua, canto, ponto)`, onde
    /// `ponto` é a posição na Célula da Rua até onde o Lote chega.
    pub fn filled_corners(&self, lot: u32) -> Vec<(u32, usize, Vec2)> {
        let Some(cells) = self.lots.get(&lot).map(|l| &l.cells) else {
            return vec![];
        };
        let mut streets: Vec<u32> = cells
            .iter()
            .flat_map(|&c| self.grid.neighbors[c as usize])
            .flatten()
            .filter(|&c| self.is_street(c))
            .collect();
        streets.sort_unstable();
        streets.dedup();
        let units = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
        let mut filled = Vec::new();
        for street in streets {
            let around = self.grid.neighbors[street as usize];
            let mine = |k: usize| around[k % 4].is_some_and(|n| self.lot_at(n) == Some(lot));
            let Some(verge) = self.verge(street) else {
                continue;
            };
            for k in (0..4).filter(|&k| mine(k) && mine(k + 3)) {
                let at = |t: f32| units[k].lerp(units[(k + 2) % 4], t);
                let corners = self.grid.corners(street);
                // Do canto para o meio, enquanto o chão for do Lote.
                let reach = (1..=40)
                    .map(|i| i as f32 / 40.0)
                    .take_while(|&t| {
                        let uv = at(t);
                        let [a, b, c, d] = corners;
                        let p = a.lerp(b, uv.x).lerp(d.lerp(c, uv.x), uv.y);
                        self.verge_owner(&verge, street, p) == Some(lot)
                    })
                    .last();
                filled.extend(reach.map(|t| (street, k, at(t))));
            }
        }
        filled
    }

    /// O Lote de cada coluna, dadas as Células delas.
    fn owners(&self, raster: Raster, cells: &[Option<u32>]) -> Vec<Option<u32>> {
        let mut near = vec![false; self.street.len()];
        for &cell in cells.iter().flatten() {
            near[cell as usize] = self.is_street(cell);
        }
        let verges: Vec<Option<Verge>> = (0..)
            .zip(near)
            .map(|(cell, near)| near.then(|| self.verge(cell)).flatten())
            .collect();
        let owner = |(i, cell): (usize, &Option<u32>)| {
            let cell = (*cell)?;
            if !self.is_street(cell) {
                return self.lot_at(cell);
            }
            let p = (raster.point(i).as_vec2() + 0.5) * VOXEL;
            self.verge_owner(verges[cell as usize].as_ref()?, cell, p)
        };
        cells.iter().enumerate().map(owner).collect()
    }

    /// Altura do chão em um ponto da Célula, em metros. `uv` como em [`Grid::uv`].
    pub fn height_in(&self, cell: u32, uv: Vec2, p: Vec2) -> f32 {
        let corners = self.grid.cells[cell as usize].map(|v| v as usize);
        let street = self.is_street(cell);
        let [a, b, c, d] = corners.map(|v| {
            self.lift[v]
                + if street {
                    self.natural(self.grid.vertices[v])
                } else {
                    0.0
                }
        });
        let value = a.lerp(b, uv.x).lerp(d.lerp(c, uv.x), uv.y);
        if street {
            value
        } else {
            self.natural(p) + value
        }
    }

    /// Ponto do chão na posição `uv` da Célula.
    pub fn point(&self, cell: u32, uv: Vec2) -> Vec3 {
        let [a, b, c, d] = self.grid.corners(cell);
        let p = a.lerp(b, uv.x).lerp(d.lerp(c, uv.x), uv.y);
        Vec3::new(p.x, self.height_in(cell, uv, p), p.y)
    }

    /// Altura do chão em `p`, em metros; fora do mapa, a da borda mais próxima.
    pub fn surface(&self, p: Vec2) -> f32 {
        self.surface_near(0, p)
    }

    /// O mesmo, mais rápido se `p` estiver em `hint` ou encostado nela.
    pub fn surface_near(&self, hint: u32, p: Vec2) -> f32 {
        let p = p.clamp(Vec2::splat(-HALF), Vec2::splat(HALF));
        let near = self.grid.neighbors[hint as usize].into_iter().flatten();
        let cell = std::iter::once(hint)
            .chain(near)
            .find(|&c| self.grid.contains(c, p))
            .or_else(|| self.grid.cell_at(p));
        match cell {
            Some(cell) => self.height_in(cell, self.grid.uv(cell, p), p),
            None => self.natural(p),
        }
    }

    /// Onde um raio toca o chão, em (x, z). O chão continua para fora do mapa na altura da borda.
    pub fn raycast(&self, origin: Vec3, direction: Vec3) -> Option<Vec2> {
        if direction.y > -1e-3 {
            return None;
        }
        let at = |t: f32| origin + direction * t;
        let above = |t: f32| at(t).y > self.surface(at(t).xz());
        // Só a faixa de altura do relevo interessa.
        let mut near = ((MAX_HILL + 0.1 - origin.y) / direction.y).max(0.0);
        let end = (-0.1 - origin.y) / direction.y;
        while near < end {
            let far = (near + 0.25).min(end);
            if !above(far) {
                let (mut lo, mut hi) = (near, far);
                for _ in 0..8 {
                    let middle = (lo + hi) / 2.0;
                    if above(middle) {
                        lo = middle;
                    } else {
                        hi = middle;
                    }
                }
                return Some(at(hi).xz());
            }
            near = far;
        }
        None
    }

    /// A Célula de cada coluna; `None` fora da Malha.
    fn cells_in(&self, raster: Raster) -> Vec<Option<u32>> {
        let mut out = vec![None; raster.len()];
        for c in 0..self.grid.cells.len() as u32 {
            let (lo, hi) = columns(&self.grid.corners(c));
            let (lo, hi) = (lo.max(raster.min), hi.min(raster.min + raster.size));
            for z in lo.y..hi.y {
                for x in lo.x..hi.x {
                    let i = raster.index(IVec2::new(x, z)).unwrap();
                    let p = (Vec2::new(x as f32, z as f32) + 0.5) * VOXEL;
                    if out[i].is_none() && self.grid.contains(c, p) {
                        out[i] = Some(c);
                    }
                }
            }
        }
        out
    }

    /// Topo (exclusivo) e material de cada coluna do chão.
    fn columns(&self, raster: Raster) -> Vec<(i32, u8)> {
        let mut out = vec![None; raster.len()];
        for c in 0..self.grid.cells.len() as u32 {
            let corners = self.grid.corners(c);
            let (lo, hi) = columns(&corners);
            let (lo, hi) = (lo.max(raster.min), hi.min(raster.min + raster.size));
            if lo.cmpge(hi).any() {
                continue;
            }
            let street = self.is_street(c);
            let shape = self.shape(c);
            let flat = !street
                && self.grid.cells[c as usize]
                    .iter()
                    .all(|&v| self.lift[v as usize] == 0.0);
            for z in lo.y..hi.y {
                for x in lo.x..hi.x {
                    let slot = &mut out[raster.index(IVec2::new(x, z)).unwrap()];
                    let p = (Vec2::new(x as f32, z as f32) + 0.5) * VOXEL;
                    if slot.is_some() || !self.grid.contains(c, p) {
                        continue;
                    }
                    let uv = if flat { Vec2::ZERO } else { self.grid.uv(c, p) };
                    let top = (self.height_in(c, uv, p) / VOXEL).round() as i32;
                    // A Rua fica um voxel abaixo da grama.
                    *slot = Some(if shape.as_ref().is_some_and(|s| self.is_track(s, uv, p)) {
                        (top - 1, STREET)
                    } else {
                        (top, GRASS)
                    });
                }
            }
        }
        out.into_iter()
            .enumerate()
            .map(|(i, column)| {
                column.unwrap_or_else(|| {
                    // Arredondamento bem em cima de um canto da Malha.
                    let p = raster.point(i).as_vec2() + 0.5;
                    ((self.natural(p * VOXEL) / VOXEL).round() as i32, GRASS)
                })
            })
            .collect()
    }

    /// Escreve no mundo as colunas de `areas`, com o chão e as casas de `town`; só os pedaços que
    /// mudam são refeitos.
    pub fn voxelize(&self, town: &Town, world: &mut VoxelWorld, areas: &[Area]) {
        let n = world.chunk_size();
        let mut tiles: Vec<[i32; 2]> = areas.iter().flat_map(|&a| tiles_in(a, n)).collect();
        tiles.sort_unstable();
        tiles.dedup();
        let old: &VoxelWorld = world;
        let built = ComputeTaskPool::get_or_init(default).scope(|scope| {
            for &tile in &tiles {
                scope.spawn(async move {
                    let raster = tile_raster(tile, n);
                    let houses = town.within((raster.min, raster.min + n));
                    let span = (i32::MIN, i32::MAX);
                    let layers = layers(old, tile, &houses, span);
                    let mut chunks = tile_chunks(tile, n, &self.columns(raster), &houses, &layers);
                    // Descartar aqui o que não mudou poupa a thread principal.
                    chunks.retain(|(coord, voxels)| !old.matches(*coord, voxels));
                    chunks
                });
            }
        });
        for (coord, voxels) in built.into_iter().flatten() {
            world.set_chunk(coord, voxels);
        }
    }

    /// Escreve o mapa inteiro no mundo.
    pub fn voxelize_all(&self, town: &Town, world: &mut VoxelWorld) {
        self.voxelize(town, world, &[(IVec2::splat(-MAP), IVec2::splat(MAP))]);
    }
}

/// As camadas de uma pilha a escrever entre as alturas `span`: as do relevo, e as de cima só onde
/// há, ou havia, uma casa.
fn layers(old: &VoxelWorld, [tx, tz]: [i32; 2], houses: &[Part], span: (i32, i32)) -> Vec<i32> {
    let n = old.chunk_size();
    let terrain = (TOP - 1).div_euclid(n);
    let top = houses.iter().map(|h| h.0.top).max().unwrap_or(0);
    (GROUND_BOTTOM.div_euclid(n)..=(house::CEILING - 1).div_euclid(n))
        .filter(|&ty| {
            ty <= terrain || ty <= (top - 1).div_euclid(n) || old.contains(IVec3::new(tx, ty, tz))
        })
        .filter(|ty| ty * n < span.1 && (ty + 1) * n > span.0)
        .collect()
}

/// Os pedaços de lado `n` das camadas `layers` de uma pilha. `ground` é o chão dela, de
/// [`Map::columns`]. Não lê o mundo: pode rodar em segundo plano.
fn tile_chunks(
    [tx, tz]: [i32; 2],
    n: i32,
    ground: &[(i32, u8)],
    houses: &[Part],
    layers: &[i32],
) -> Vec<(IVec3, Vec<u8>)> {
    let raster = tile_raster([tx, tz], n);
    let inside = |p: IVec2| p.cmpge(IVec2::splat(-MAP)).all() && p.cmplt(IVec2::splat(MAP)).all();
    let build = |&ty: &i32| {
        let base = ty * n;
        let mut voxels = vec![0; (n * n * n) as usize];
        for (i, &(top, material)) in ground.iter().enumerate() {
            let p = raster.point(i);
            if !inside(p) {
                continue;
            }
            let l = p - raster.min;
            let slot = |y: i32| (l.x + n * (y - base + n * l.y)) as usize;
            for y in GROUND_BOTTOM.max(base)..top.min(base + n) {
                voxels[slot(y)] = if y == top - 1 { material } else { EARTH };
            }
            // Primeiro o que é sólido em todas as casas, depois os beirais no que sobrou.
            for soft in [false, true] {
                let runs = houses.iter().flat_map(|(house, from, to)| {
                    house.column(p).iter().map(move |run| (run, *from, *to))
                });
                for (run, from, to) in runs.filter(|part| part.0.soft == soft) {
                    for y in run.bottom.max(base).max(from)..run.top.min(base + n).min(to) {
                        let voxel = &mut voxels[slot(y)];
                        if !soft || *voxel == 0 {
                            *voxel = run.material;
                        }
                    }
                }
            }
        }
        (IVec3::new(tx, ty, tz), voxels)
    };
    layers.iter().map(build).collect()
}

/// Colunas de voxels que cobrem uma Célula.
fn columns(corners: &[Vec2; 4]) -> Area {
    let lo = corners.iter().copied().reduce(Vec2::min).unwrap() / VOXEL;
    let hi = corners.iter().copied().reduce(Vec2::max).unwrap() / VOXEL;
    (lo.floor().as_ivec2(), hi.ceil().as_ivec2())
}
