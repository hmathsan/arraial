//! Casa térrea caiada com Quintal (core-06): do contorno do Lote aos voxels.
//!
//! São duas etapas. A **planta** ([`Plan`]) divide o Lote entre casa e Quintal e só olha para as
//! Células vizinhas. A **casa** ([`House`]) sobe paredes, telhado, vãos, muro e props, e olha também
//! para as plantas dos Lotes ao redor. [`Town`] guarda as duas e refaz só o que mudou.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use arraial_voxel::{GROUND_BOTTOM, VOXEL};
use bevy::prelude::*;
use bevy::tasks::ComputeTaskPool;
use serde::{Deserialize, Serialize};

use crate::lot::{Facade, Lot};
use crate::noise::{self, Rng};
use crate::prop::{PROPS, Prop};
use crate::raster::{Raster, SIDES};
use crate::{Area, EARTH, GLASS, GRAVEL, LIMEWASH, Map, STONE, STREET, TILE, TILE_DARK, WOOD};

/// Teto de qualquer Construção, em voxels: o alcance da cópia da luz indireta.
pub(crate) const CEILING: i32 = 124;
/// Folga em volta do Lote, em voxels: beirais, chão em frente e telhado do vizinho geminado.
const MARGIN: i32 = 48;
/// Até onde o chão em volta do Lote interessa: o espaço livre em frente aos vãos e a calçada.
const NEAR: i32 = 14;
/// Abertura das Fachadas de duas casas geminadas: até 45 graus.
const SAME_FRONT: f32 = std::f32::consts::FRAC_1_SQRT_2;
/// Espaço livre em frente a portas e janelas, em voxels.
const CLEAR: i32 = 8;
/// Degraus de uma porta, no máximo. Cada um tem 10 cm de altura e 20 cm de piso, dentro da casa.
const MAX_STEPS: i32 = 5;
/// O menor Quintal que ganha muro e props, em metros quadrados.
const MIN_YARD: f32 = 6.0;

/// Knobs da core-06, em metros. O app os recarrega de `assets/config/house.ron`.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HouseKnobs {
    /// Do piso ao beiral.
    pub wall_height: f32,
    /// Subida do telhado, em metros por metro.
    pub roof_slope: f32,
    pub overhang: f32,
    /// Área construída, em metros quadrados: cada casa sorteia a dela neste intervalo.
    pub area: (f32, f32),
    pub depth: (f32, f32),
    pub door: (f32, f32),
    pub window: (f32, f32),
    /// Do piso ao vão da janela.
    pub sill: f32,
    /// Entre os centros de dois vãos.
    pub spacing: f32,
    /// Quanto a parede pode ser endireitada para caber um vão.
    pub max_jog: f32,
    /// Material das molduras e peso no sorteio.
    pub trims: Vec<(u8, f32)>,
    /// Chance de geminar com cada vizinho da mesma Rua, e o recuo da divisa quando não gemina.
    pub twin_chance: f32,
    pub side_gap: f32,
    /// Altura do muro e da cerca, e a chance de ser cerca.
    pub yard_wall: f32,
    pub fence: f32,
    pub fence_chance: f32,
    /// Props e árvores a cada 10 metros quadrados de Quintal.
    pub props: f32,
    pub trees: f32,
}

impl Default for HouseKnobs {
    fn default() -> Self {
        Self {
            wall_height: 3.0,
            roof_slope: 0.5,
            overhang: 0.5,
            area: (45.0, 110.0),
            depth: (4.5, 11.0),
            door: (1.3, 2.3),
            window: (1.1, 1.3),
            sill: 0.9,
            spacing: 2.3,
            max_jog: 0.9,
            trims: vec![(10, 4.0), (11, 2.0), (12, 2.0), (13, 2.0)],
            twin_chance: 0.6,
            side_gap: 1.0,
            yard_wall: 1.8,
            fence: 1.1,
            fence_chance: 0.35,
            props: 0.8,
            trees: 0.2,
        }
    }
}

impl HouseKnobs {
    pub fn validate(&self) -> Result<(), String> {
        for (name, value, min, max) in [
            ("wall_height", self.wall_height, 2.8, 4.0),
            ("roof_slope", self.roof_slope, 0.2, 1.0),
            ("overhang", self.overhang, 0.0, 1.0),
            ("area.0", self.area.0, 10.0, 400.0),
            ("area.1", self.area.1, self.area.0, 400.0),
            ("depth.0", self.depth.0, 3.0, 20.0),
            ("depth.1", self.depth.1, self.depth.0, 20.0),
            ("door.0", self.door.0, 0.7, 1.7),
            ("door.1", self.door.1, 1.9, self.wall_height - 0.6),
            ("window.0", self.window.0, 0.5, 1.7),
            (
                "window.1",
                self.window.1,
                0.5,
                self.wall_height - self.sill - 0.6,
            ),
            ("sill", self.sill, 0.3, 1.5),
            ("spacing", self.spacing, 1.5, 10.0),
            ("max_jog", self.max_jog, 0.0, 2.0),
            ("twin_chance", self.twin_chance, 0.0, 1.0),
            ("side_gap", self.side_gap, 1.0, 3.0),
            ("yard_wall", self.yard_wall, 1.0, 2.5),
            ("fence", self.fence, 0.5, 2.0),
            ("fence_chance", self.fence_chance, 0.0, 1.0),
            ("props", self.props, 0.0, 10.0),
            ("trees", self.trees, 0.0, 5.0),
        ] {
            // `contains` é falso para NaN.
            if !(min..=max).contains(&value) {
                return Err(format!("{name} = {value} fora de {min}..={max}"));
            }
        }
        let good = |&(id, weight): &(u8, f32)| id > 0 && weight.is_finite() && weight > 0.0;
        if self.trims.is_empty() || !self.trims.iter().all(good) {
            return Err("trims pede pares (material, peso) com peso maior que zero".into());
        }
        Ok(())
    }
}

fn voxels(meters: f32) -> i32 {
    (meters / VOXEL).round() as i32
}

/// Largura em voxels com um do meio.
fn odd(meters: f32) -> i32 {
    voxels(meters) / 2 * 2 + 1
}

/// Como o Lote se divide entre casa e Quintal.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
    raster: Raster,
    house: Vec<bool>,
    yard: Vec<bool>,
    front: Facade,
    /// Verdadeiro se a frente é uma Rua.
    street: bool,
    twins: BTreeSet<u32>,
}

#[cfg(test)]
impl Plan {
    pub fn is_house(&self, p: IVec2) -> bool {
        self.raster.get(&self.house, p)
    }

    pub fn is_yard(&self, p: IVec2) -> bool {
        self.raster.get(&self.yard, p)
    }

    pub fn has_yard(&self) -> bool {
        self.yard.contains(&true)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpeningKind {
    Door,
    Window,
}

/// Uma porta ou janela, sempre em um trecho reto de parede. A coluna `(depth, along)` do vão é
/// `normal * (plane - depth) + tangent * (start + along)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    pub kind: OpeningKind,
    /// Para fora da casa, em (x, z).
    pub normal: IVec2,
    pub tangent: IVec2,
    /// Colunas da face da parede.
    pub plane: i32,
    pub start: i32,
    /// Largura com a moldura, em voxels.
    pub width: i32,
    /// Vão livre, `[bottom, top)`, em voxels. O de uma porta começa no chão da frente.
    pub bottom: i32,
    pub top: i32,
}

impl Opening {
    pub fn column(&self, depth: i32, along: i32) -> IVec2 {
        self.normal * (self.plane - depth) + self.tangent * (self.start + along)
    }
}

/// Voxels `[bottom, top)` de uma coluna. O material 0 abre espaço no terreno.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Run {
    pub bottom: i32,
    pub top: i32,
    pub material: u8,
    /// Só ocupa o que estiver vazio: beirais.
    pub soft: bool,
}

/// Um prop já posicionado: `min` é o canto dele no mundo, em voxels.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub prop: Prop,
    pub min: IVec3,
}

/// Uma Construção pronta: tudo que um Lote escreve no mundo.
#[derive(Clone, Debug, PartialEq)]
pub struct House {
    raster: Raster,
    /// Início dos trechos de cada coluna em `runs`.
    starts: Vec<u32>,
    runs: Vec<Run>,
    /// Teto, em voxels.
    pub(crate) top: i32,
    /// Altura do piso, em voxels.
    pub floor: i32,
    pub openings: Vec<Opening>,
    /// Centro do portão do Quintal.
    pub gate: Option<IVec2>,
    pub props: Vec<Placed>,
    pub twins: BTreeSet<u32>,
    /// Verdadeiro se há muro ou cerca em volta do Quintal.
    pub walled: bool,
}

impl House {
    pub(crate) fn area(&self) -> Area {
        (self.raster.min, self.raster.min + self.raster.size)
    }

    pub(crate) fn column(&self, p: IVec2) -> &[Run] {
        let Some(i) = self.raster.index(p) else {
            return &[];
        };
        &self.runs[self.starts[i] as usize..self.starts[i + 1] as usize]
    }
}

/// Uma casa e entre que alturas ela aparece, em voxels.
pub(crate) type Part = (Arc<House>, i32, i32);

/// As plantas de cada Lote e o resumo do que gerou cada uma.
type Plans = BTreeMap<u32, (u64, Arc<Plan>)>;

/// As Construções de todos os Lotes. É só um resultado guardado: sai inteiro do [`Map`].
#[derive(Resource, Clone, Debug, Default)]
pub struct Town {
    knobs: Option<HouseKnobs>,
    plans: Plans,
    houses: BTreeMap<u32, Standing>,
}

/// Uma Construção no mundo, pronta ou subindo.
#[derive(Clone, Debug)]
struct Standing {
    /// Resumo da descrição que a gerou.
    key: u64,
    house: Arc<House>,
    rising: Option<Rising>,
}

/// Uma Construção que sobe no lugar da anterior, ou do Lote vazio.
#[derive(Clone, Debug)]
struct Rising {
    /// 0 a 1. Hoje quem o avança é o tempo; os construtores da design-01 poderão avançá-lo.
    progress: f32,
    /// Continua no lugar acima da altura já montada.
    old: Option<(u64, Arc<House>)>,
}

impl Standing {
    /// Até que altura a casa nova já aparece, em voxels.
    fn cut(&self) -> i32 {
        let Some(rising) = &self.rising else {
            return i32::MAX;
        };
        let old = rising.old.as_ref().map_or(&self.house, |(_, old)| old);
        let from = self.house.floor.min(old.floor) - BURIED;
        let to = self.house.top.max(old.top);
        from + ((to - from) as f32 * rising.progress).ceil() as i32
    }

    /// Tudo que ela pode ocupar, contando a casa que ainda sai.
    fn area(&self) -> Area {
        let (lo, hi) = self.house.area();
        match &self.rising {
            Some(Rising {
                old: Some((_, old)),
                ..
            }) => (lo.min(old.area().0), hi.max(old.area().1)),
            _ => (lo, hi),
        }
    }
}

/// Altura abaixo do piso de onde uma casa começa a subir: a parte enterrada não se vê.
const BURIED: i32 = 10;

/// O que uma [`Town`] precisa ter para um [`Map`]: as plantas prontas e o resumo de cada casa.
#[derive(Debug)]
pub(crate) struct Survey {
    plans: Plans,
    keys: BTreeMap<u32, u64>,
    around: BTreeMap<u32, Vec<u32>>,
}

impl Survey {
    /// Aproveita de `plans` as plantas que não mudaram. `each` faz as que faltam.
    fn new(
        map: &Map,
        knobs: &HouseKnobs,
        mut plans: Plans,
        each: impl FnOnce(&[u32], &(dyn Fn(u32) -> Plan + Sync)) -> Vec<(u32, Plan)>,
    ) -> Self {
        let keys: BTreeMap<u32, u64> = map.lots().keys().map(|&l| (l, map.lot_key(l))).collect();
        plans.retain(|lot, (key, _)| keys.get(lot) == Some(key));
        let missing: Vec<u32> = keys
            .keys()
            .copied()
            .filter(|lot| !plans.contains_key(lot))
            .collect();
        for (lot, plan) in each(&missing, &|lot| map.plan(knobs, lot)) {
            plans.insert(lot, (keys[&lot], Arc::new(plan)));
        }
        let around: BTreeMap<u32, Vec<u32>> = plans
            .iter()
            .map(|(&lot, (_, plan))| {
                let site = lot_site(plan.raster);
                let near = plans.iter().filter(|(_, (_, other))| {
                    let r = other.raster;
                    site.min.cmplt(r.min + r.size).all() && r.min.cmplt(site.min + site.size).all()
                });
                (lot, near.map(|(&l, _)| l).collect())
            })
            .collect();
        let keys = around
            .iter()
            .map(|(&lot, near)| {
                let mut hasher = DefaultHasher::new();
                (lot, keys[&lot]).hash(&mut hasher);
                for other in near {
                    (other, keys[other]).hash(&mut hasher);
                }
                (lot, hasher.finish().max(1))
            })
            .collect();
        Self {
            plans,
            keys,
            around,
        }
    }

    /// O mesmo, em uma thread só, para não disputar com o quadro.
    pub fn in_background(map: &Map, knobs: &HouseKnobs, plans: Plans) -> Self {
        Self::new(map, knobs, plans, |lots, make| {
            lots.iter().map(|&lot| (lot, make(lot))).collect()
        })
    }

    pub fn key(&self, lot: u32) -> Option<u64> {
        self.keys.get(&lot).copied()
    }

    /// Meio da planta, em voxels.
    pub fn center(&self, lot: u32) -> IVec2 {
        let raster = self.plans[&lot].1.raster;
        raster.min + raster.size / 2
    }

    pub fn house(&self, map: &Map, knobs: &HouseKnobs, lot: u32) -> House {
        let near = self.around[&lot].iter();
        let plans = near.map(|&l| (l, &*self.plans[&l].1)).collect();
        map.house(knobs, lot, &plans)
    }
}

impl Town {
    pub fn houses(&self) -> impl Iterator<Item = (u32, &House)> {
        self.houses.iter().map(|(&id, s)| (id, &*s.house))
    }

    pub fn house(&self, lot: u32) -> Option<&House> {
        self.houses.get(&lot).map(|s| &*s.house)
    }

    #[cfg(test)]
    pub(crate) fn plan(&self, lot: u32) -> &Plan {
        &self.plans[&lot].1
    }

    pub(crate) fn plans(&self) -> Plans {
        self.plans.clone()
    }

    /// As casas que passam por uma área, cada uma com a altura em que começa e a em que para de
    /// aparecer: onde uma sobe no lugar de outra, as duas dividem a coluna.
    pub(crate) fn within(&self, (min, max): Area) -> Vec<Part> {
        let mut parts = Vec::new();
        for standing in self.houses.values() {
            let cut = standing.cut();
            let old = standing.rising.as_ref().and_then(|r| r.old.as_ref());
            parts.push((standing.house.clone(), i32::MIN, cut));
            parts.extend(old.map(|(_, old)| (old.clone(), cut, i32::MAX)));
        }
        parts.retain(|(house, ..)| {
            let (lo, hi) = house.area();
            lo.cmplt(max).all() && hi.cmpgt(min).all()
        });
        parts
    }

    /// Refaz de uma vez as Construções cuja descrição mudou e devolve as áreas afetadas.
    pub fn update(&mut self, map: &Map, knobs: &HouseKnobs) -> Vec<Area> {
        if self.knobs.as_ref() != Some(knobs) {
            self.knobs = Some(knobs.clone());
            self.plans.clear();
            for standing in self.houses.values_mut() {
                standing.key = 0;
            }
        }
        let survey = Survey::new(map, knobs, std::mem::take(&mut self.plans), |lots, make| {
            parallel(lots, make)
        });
        let mut areas = self.clear_removed(map);
        for standing in self.houses.values_mut() {
            areas.extend(standing.rising.is_some().then(|| standing.area()));
            standing.rising = None;
        }
        let stale = self.stale(&survey);
        for (lot, house) in parallel(&stale, |lot| survey.house(map, knobs, lot)) {
            areas.push(house.area());
            let standing = Standing {
                key: survey.keys[&lot],
                house: Arc::new(house),
                rising: None,
            };
            areas.extend(self.houses.insert(lot, standing).map(|old| old.area()));
        }
        self.plans = survey.plans;
        areas
    }

    /// Tira as casas dos Lotes que não existem mais.
    pub(crate) fn clear_removed(&mut self, map: &Map) -> Vec<Area> {
        let gone = |lot: &u32| !map.lots().contains_key(lot);
        self.houses
            .extract_if(.., |lot, _| gone(lot))
            .map(|(_, standing)| standing.area())
            .collect()
    }

    /// Passa a valer um levantamento novo.
    pub(crate) fn adopt(&mut self, survey: &Survey) {
        self.plans = survey.plans.clone();
    }

    /// Os Lotes cuja casa falta ou ficou velha.
    pub(crate) fn stale(&self, survey: &Survey) -> Vec<u32> {
        let keys = survey.keys.iter();
        keys.filter(|(lot, key)| self.houses.get(lot).is_none_or(|s| s.key != **key))
            .map(|(&lot, _)| lot)
            .collect()
    }

    /// Se a casa que está saindo é justo a pedida, volta a ela sem gerar nada.
    pub(crate) fn restore(&mut self, lot: u32, key: u64) -> Option<Area> {
        let standing = self.houses.get_mut(&lot)?;
        let old = standing.rising.as_ref()?.old.as_ref()?;
        if old.0 != key {
            return None;
        }
        let area = standing.area();
        (standing.key, standing.house) = old.clone();
        standing.rising = None;
        Some(area)
    }

    /// Começa a montar uma casa. Uma que já subia continua da altura em que estava, com o desenho
    /// novo: mudanças seguidas não a fazem recomeçar.
    pub(crate) fn raise(&mut self, lot: u32, key: u64, house: House) -> Vec<(Area, i32, i32)> {
        let Some(standing) = self.houses.get_mut(&lot) else {
            let standing = Standing {
                key,
                house: Arc::new(house),
                rising: Some(Rising {
                    progress: 0.0,
                    old: None,
                }),
            };
            let part = (standing.area(), i32::MIN, standing.cut());
            self.houses.insert(lot, standing);
            return vec![part];
        };
        let old_key = std::mem::replace(&mut standing.key, key);
        if *standing.house == house {
            return vec![];
        }
        let before = (standing.area(), i32::MIN, i32::MAX);
        let old = std::mem::replace(&mut standing.house, Arc::new(house));
        if standing.rising.is_some() {
            return vec![before, (standing.area(), i32::MIN, i32::MAX)];
        }
        standing.rising = Some(Rising {
            progress: 0.0,
            old: Some((old_key, old)),
        });
        vec![(standing.area(), i32::MIN, standing.cut())]
    }

    /// Avança as casas que sobem e devolve o que mudou: a área e as alturas, em voxels.
    pub(crate) fn rise(&mut self, step: f32) -> Vec<(Area, i32, i32)> {
        let mut changed = Vec::new();
        for standing in self.houses.values_mut() {
            let (from, area) = (standing.cut(), standing.area());
            let Some(rising) = &mut standing.rising else {
                continue;
            };
            rising.progress += step;
            if rising.progress >= 1.0 {
                standing.rising = None;
            }
            changed.push((area, from, standing.cut()));
        }
        changed
    }

    /// Quantas casas ainda sobem.
    pub(crate) fn rising(&self) -> usize {
        self.houses.values().filter(|s| s.rising.is_some()).count()
    }
}

fn parallel<T: Send + 'static>(lots: &[u32], make: impl Fn(u32) -> T + Sync) -> Vec<(u32, T)> {
    let make = &make;
    ComputeTaskPool::get_or_init(default).scope(|scope| {
        for &lot in lots {
            scope.spawn(async move { (lot, make(lot)) });
        }
    })
}

fn lot_site(plan: Raster) -> Raster {
    Raster::new(plan.min - MARGIN, plan.min + plan.size + MARGIN)
}

/// Sorteios de uma casa, cada um com o próprio fluxo: mudar um não embaralha os outros.
mod stream {
    pub const AREA: u32 = 61;
    pub const STYLE: u32 = 62;
    pub const DOOR: u32 = 63;
    pub const PROPS: u32 = 64;
    pub const TWIN: u32 = 65;
    pub const FENCE: u32 = 66;
}

impl Map {
    /// Resumo de tudo de que a planta de um Lote depende: ele, as Células em volta e as Fachadas.
    fn lot_key(&self, id: u32) -> u64 {
        let mut hasher = DefaultHasher::new();
        format!("{:?}", self.knobs).hash(&mut hasher);
        let lot = &self.lots[&id];
        let ring = |cells: &BTreeSet<u32>| -> BTreeSet<u32> {
            let corners = cells.iter().flat_map(|&c| self.grid.cells[c as usize]);
            corners.flat_map(|v| self.grid.around(v)).copied().collect()
        };
        // Duas voltas: o Lote avança sobre a beira das Ruas, e a casa olha uns metros além dela.
        let near = ring(&ring(&lot.cells.iter().copied().collect()));
        for &c in &near {
            let bits = self.grid.corners(c).map(|p| p.to_array().map(f32::to_bits));
            let lift = self.grid.cells[c as usize].map(|v| self.lift[v as usize].to_bits());
            (c, bits, lift, self.is_street(c), self.lot_at(c)).hash(&mut hasher);
            // Onde a Rua passa decide o que o Lote ocupa da beira dela.
            for track in self.shape(c).into_iter().flat_map(|s| s.tracks) {
                track
                    .map(|p| p.to_array().map(f32::to_bits))
                    .hash(&mut hasher);
            }
        }
        let lots: BTreeSet<u32> = near.iter().filter_map(|&c| self.lot_at(c)).collect();
        for l in lots {
            let lot = &self.lots[&l];
            (l, lot.seed, lot.building, lot.era).hash(&mut hasher);
            if let Some(f) = self.facade(&lot.cells) {
                (f.edges, f.direction.to_array().map(f32::to_bits)).hash(&mut hasher);
            }
        }
        hasher.finish()
    }

    /// Verdadeiro se duas casas vizinhas dividem a parede: Fachadas lado a lado na mesma Rua.
    fn are_twins(&self, knobs: &HouseKnobs, (a, fa): (&Lot, &Facade), b: &Lot) -> bool {
        let Some(fb) = self.facade(&b.cells) else {
            return false;
        };
        let ends = |f: &Facade| -> BTreeSet<u32> {
            f.edges
                .iter()
                .flat_map(|&(c, k)| {
                    let cell = self.grid.cells[c as usize];
                    [cell[k], cell[(k + 1) % 4]]
                })
                .collect()
        };
        // A mesma conta vista dos dois lados.
        let chance = Rng::new(a.seed ^ b.seed, stream::TWIN).unit();
        chance < knobs.twin_chance
            && fa.direction.dot(fb.direction) >= SAME_FRONT
            && !ends(fa).is_disjoint(&ends(&fb))
    }

    /// Sem Rua, a frente é o lado mais plano e aberto do Lote.
    fn open_side(&self, cells: &[u32]) -> Facade {
        let mut edges: Vec<((u32, usize), Vec2, f32)> = Vec::new();
        // O contorno de fora é o mais longo dos laços.
        let loops = self.grid.outline(cells);
        for &(c, k) in loops.iter().max_by_key(|l| l.len()).unwrap() {
            let corners = self.grid.corners(c);
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            let outward = -(b - a).normalize().perp();
            let middle = (a + b) / 2.0;
            let open = self.grid.neighbors[c as usize][k].is_some_and(|n| self.lot_at(n).is_none());
            let rise =
                (self.surface_near(c, middle + outward * 3.0) - self.surface_near(c, middle)).abs();
            let weight = if open {
                a.distance(b) / (1.0 + 2.0 * rise)
            } else {
                1e-3
            };
            edges.push(((c, k), outward, weight));
        }
        let side = |d: Vec2| edges.iter().filter(move |e| e.1.dot(d) >= SAME_FRONT);
        let score = |d: Vec2| side(d).map(|e| e.2).sum::<f32>();
        let mut best = (0.0, Vec2::X);
        for e in &edges {
            let s = score(e.1);
            if s > best.0 + 1e-3 {
                best = (s, e.1);
            }
        }
        // Só as arestas abertas, se houver alguma.
        let most = side(best.1).map(|e| e.2).fold(0.0, f32::max);
        let chosen = || side(best.1).filter(|e| most < 0.01 || e.2 > 0.01);
        Facade {
            edges: chosen().map(|e| e.0).collect(),
            direction: chosen()
                .map(|e| e.1 * e.2)
                .sum::<Vec2>()
                .normalize_or(best.1),
        }
    }

    /// Etapa 1: a casa ocupa a faixa do Lote junto à frente, e o Quintal o que sobra.
    fn plan(&self, knobs: &HouseKnobs, id: u32) -> Plan {
        let lot = &self.lots[&id];
        // As Células de Rua ao lado contam: a sobra delas é do Lote.
        let beside = lot
            .cells
            .iter()
            .flat_map(|&c| self.grid.neighbors[c as usize])
            .flatten()
            .filter(|&c| self.is_street(c));
        let (min, max) = lot
            .cells
            .iter()
            .copied()
            .chain(beside)
            .map(|c| crate::columns(&self.grid.corners(c)))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .unwrap();
        let raster = Raster::new(min - 2, max + 2);
        let owner = self.owners(raster, &self.cells_in(raster));
        let facade = self.facade(&lot.cells);
        let street = facade.is_some();
        let front = facade.unwrap_or_else(|| self.open_side(&lot.cells));

        let near: BTreeSet<u32> = lot
            .cells
            .iter()
            .flat_map(|&c| self.grid.cells[c as usize])
            .flat_map(|v| self.grid.around(v))
            .filter_map(|&c| self.lot_at(c))
            .filter(|&l| l != id)
            .collect();
        let twins: BTreeSet<u32> = near
            .into_iter()
            .filter(|l| street && self.are_twins(knobs, (lot, &front), &self.lots[l]))
            .collect();

        // Referencial da frente: `u` ao longo dela, `v` para o fundo, em voxels.
        let (along, back) = (front.direction.perp(), -front.direction);
        let mut profile: BTreeMap<i32, f32> = BTreeMap::new();
        for &(c, k) in &front.edges {
            let corners = self.grid.corners(c);
            let (a, b) = (corners[k] / VOXEL, corners[(k + 1) % 4] / VOXEL);
            let steps = (a.distance(b) * 2.0) as i32;
            for i in 0..=steps {
                let p = a.lerp(b, i as f32 / steps as f32);
                let v = profile
                    .entry(p.dot(along).floor() as i32)
                    .or_insert(p.dot(back));
                *v = v.min(p.dot(back));
            }
        }
        let (first, last) = (
            *profile.keys().next().unwrap(),
            *profile.keys().last().unwrap(),
        );
        let mut line: Vec<f32> = Vec::new();
        for u in first..=last {
            line.push(*profile.get(&u).unwrap_or(line.last().unwrap_or(&0.0)));
        }
        // Os dentes da Malha não passam para a parede do fundo.
        let smooth: Vec<f32> = (0..line.len())
            .map(|i| {
                let part = &line[i.saturating_sub(25)..(i + 26).min(line.len())];
                part.iter().sum::<f32>() / part.len() as f32
            })
            .collect();
        let middle = (first + last) as f32 / 2.0;
        let place = |i: usize| {
            let p = raster.point(i).as_vec2() + 0.5;
            let u = p.dot(along);
            let k = ((u.floor() as i32).clamp(first, last) - first) as usize;
            (p.dot(back) - smooth[k], (u - middle).abs())
        };

        let mine: Vec<bool> = owner.iter().map(|&o| o == Some(id)).collect();
        let wanted = {
            let t = Rng::new(lot.seed, stream::AREA).unit();
            knobs.area.0 + (knobs.area.1 - knobs.area.0) * t
        };
        let carve = |allowed: &[bool]| -> Vec<bool> {
            let columns: Vec<(usize, f32, f32)> = (0..raster.len())
                .filter(|&i| allowed[i])
                .map(|i| (i, place(i).0, place(i).1))
                .filter(|&(_, depth, _)| depth > -40.0)
                .collect();
            let count = |depth: f32, half: f32| {
                let inside = columns.iter().filter(|c| c.1 <= depth && c.2 <= half);
                inside.count() as f32 * VOXEL * VOXEL
            };
            // A maior medida com área até `limit`.
            let largest = |low: f32, high: f32, limit: f32, area: &dyn Fn(f32) -> f32| {
                let (mut low, mut high) = (low, high);
                if area(high) <= limit {
                    return high;
                }
                for _ in 0..10 {
                    let mid = (low + high) / 2.0;
                    if area(mid) <= limit {
                        low = mid;
                    } else {
                        high = mid;
                    }
                }
                low
            };
            let (least, most) = (knobs.depth.0 / VOXEL, knobs.depth.1 / VOXEL);
            let depth = largest(least, most, wanted, &|d| count(d, f32::MAX));
            let half = largest(20.0, 1e4, knobs.area.1, &|h| count(depth, h));
            let mut mask = vec![false; raster.len()];
            for &(i, d, side) in &columns {
                mask[i] = d <= depth && side <= half;
            }
            // Pontas finas demais para um cômodo ficam de fora.
            for radius in [10.0, 8.0, 6.0, 3.0, 0.0] {
                let clean = if radius > 0.0 {
                    raster.open(&mask, radius)
                } else {
                    mask.clone()
                };
                if let Some(part) = raster.parts(&clean).first()
                    && (part.len() >= 600 || radius == 0.0)
                {
                    return raster.mask(part);
                }
            }
            vec![false; raster.len()]
        };
        let size = |mask: &[bool]| mask.iter().filter(|&&m| m).count();
        // Recuo da divisa com quem não é geminado, se a casa continuar habitável.
        let strangers =
            raster.distance(|i| owner[i].is_some_and(|l| l != id && !twins.contains(&l)));
        let gap = knobs.side_gap / VOXEL;
        let set_back: Vec<bool> = (0..raster.len())
            .map(|i| mine[i] && strangers[i] > gap)
            .collect();
        let mut house = carve(&set_back);
        if size(&house) < 1500 {
            let full = carve(&mine);
            if size(&full) > size(&house) * 2 || size(&house) < 600 {
                house = full;
            }
        }

        let rest: Vec<bool> = (0..raster.len()).map(|i| mine[i] && !house[i]).collect();
        let columns: Vec<usize> = raster
            .parts(&raster.open(&rest, 4.0))
            .into_iter()
            .filter(|part| part.len() as f32 * VOXEL * VOXEL >= MIN_YARD)
            .flatten()
            .collect();
        Plan {
            raster,
            house,
            yard: raster.mask(&columns),
            front,
            street,
            twins,
        }
    }

    /// Etapa 2: paredes, telhado, vãos, muro e props.
    fn house(&self, knobs: &HouseKnobs, id: u32, plans: &BTreeMap<u32, &Plan>) -> House {
        let builder = Site::new(self, knobs, id, plans);
        builder.build()
    }
}

/// Tudo que a etapa 2 consulta sobre o Lote e o que está em volta.
struct Site<'a> {
    map: &'a Map,
    knobs: &'a HouseKnobs,
    lot: &'a Lot,
    plan: &'a Plan,
    raster: Raster,
    cells: Vec<Option<u32>>,
    owner: Vec<Option<u32>>,
    id: u32,
    /// Primeiro voxel vazio acima do chão.
    ground: Vec<i32>,
    house: Vec<bool>,
    yard: Vec<bool>,
    /// Casas dos outros Lotes e, entre elas, as geminadas.
    others: Vec<bool>,
    twins: Vec<bool>,
    /// Embaixo do beiral dessas casas: nenhum vão olha para lá.
    shaded: Vec<bool>,
    /// Quintais de Lotes com número menor: o muro da divisa já é deles.
    walled: Vec<bool>,
    /// Onde passa o muro ou a cerca do Quintal, e se é cerca.
    wall: Vec<bool>,
    fenced: bool,
}

/// Um lugar possível para um vão e as colunas que a parede perde para ficar reta.
struct Fit {
    side: usize,
    plane: i32,
    start: i32,
    width: i32,
    removed: Vec<IVec2>,
    /// Chão logo em frente, `(mínimo, máximo)`, e o mais alto em todo o espaço livre.
    ground: (i32, i32),
    ahead: i32,
    /// Retângulo ocupado, com folga.
    taken: (IVec2, IVec2),
}

impl Fit {
    /// Verdadeiro se o chão em frente varia pouco: dá para chegar a uma porta aqui.
    fn walkable(&self, limit: i32) -> bool {
        self.ground.1 - self.ground.0 <= limit && self.ahead - self.ground.1 <= 2
    }
}

/// O que um lugar precisa ter.
#[derive(Clone, Copy)]
struct Need {
    width: i32,
    margin: i32,
    jog: i32,
    depth: i32,
    /// Aceita olhar para outro Lote; só como último recurso.
    any_view: bool,
}

/// Um lado da casa entre dois cantos: pontos do contorno alisado.
struct Wall {
    /// Índices no contorno.
    from: usize,
    count: usize,
}

impl<'a> Site<'a> {
    fn new(map: &'a Map, knobs: &'a HouseKnobs, id: u32, plans: &BTreeMap<u32, &'a Plan>) -> Self {
        let plan = plans[&id];
        let raster = lot_site(plan.raster);
        // O chão é o mais caro de calcular; longe do Lote ninguém o consulta.
        let near = Raster::new(
            plan.raster.min - NEAR,
            plan.raster.min + plan.raster.size + NEAR,
        );
        let (mut cells, mut ground) = (vec![None; raster.len()], vec![0; raster.len()]);
        let columns = map.cells_in(near).into_iter().zip(map.columns(near));
        for (from, (cell, (top, _))) in columns.enumerate() {
            let i = raster.index(near.point(from)).unwrap();
            (cells[i], ground[i]) = (cell, top);
        }
        let owner = map.owners(raster, &cells);
        let mut site = Self {
            map,
            knobs,
            lot: &map.lots[&id],
            plan,
            raster,
            cells,
            owner,
            id,
            ground,
            house: vec![false; raster.len()],
            yard: vec![false; raster.len()],
            others: vec![false; raster.len()],
            twins: vec![false; raster.len()],
            shaded: vec![],
            walled: vec![false; raster.len()],
            wall: vec![],
            fenced: Rng::new(map.lots[&id].seed, stream::FENCE).unit() < knobs.fence_chance,
        };
        for (&other, plan) in plans {
            let twin = site.plan.twins.contains(&other);
            for (from, p) in plan.raster.points().enumerate() {
                let Some(i) = raster.index(p) else { continue };
                if other == id {
                    site.house[i] = plan.house[from];
                    site.yard[i] = plan.yard[from];
                } else {
                    site.others[i] |= plan.house[from];
                    site.twins[i] |= twin && plan.house[from];
                    site.walled[i] |= other < id && plan.yard[from];
                }
            }
        }
        let eaves = raster.distance(|i| site.others[i]);
        let reach = knobs.overhang / VOXEL;
        site.shaded = eaves.into_iter().map(|d| d <= reach).collect();
        site.wall = site.wall();
        site
    }

    /// O muro corre por dentro da divisa, menos onde o vizinho já construiu.
    fn wall(&self) -> Vec<bool> {
        let mine = |i: usize| self.owner[i] == Some(self.id);
        let border = self.raster.distance(|i| !mine(i));
        let reach = self.thickness() + 1;
        let needed = |i: usize| {
            (-reach..=reach).any(|z| {
                (-reach..=reach).any(|x| {
                    let j = self.raster.index(self.raster.point(i) + IVec2::new(x, z));
                    j.is_some_and(|j| !mine(j) && !self.others[j] && !self.walled[j])
                })
            })
        };
        (0..self.raster.len())
            .map(|i| self.yard[i] && border[i] < self.thickness() as f32 + 0.5 && needed(i))
            .collect()
    }

    fn thickness(&self) -> i32 {
        if self.fenced { 1 } else { 2 }
    }

    fn ground(&self, p: IVec2) -> i32 {
        self.raster.index(p).map_or(0, |i| self.ground[i])
    }

    /// Tenta pôr um vão na parede em volta de `at`, que olha para o lado `side`.
    fn fit(&self, at: IVec2, side: usize, need: Need) -> Option<Fit> {
        let (n, t) = (SIDES[side], SIDES[(side + 1) % 4]);
        let inside = |s: i32, k: i32| self.raster.get(&self.house, n * s + t * k);
        let (s0, k0) = (at.dot(n), at.dot(t));
        let start = k0 - need.width / 2;
        // A face da parede em cada coluna, a mais próxima do ponto de partida.
        let face = |k: i32| {
            (0..=need.jog + 1)
                .flat_map(|d| [s0 + d, s0 - d])
                .find(|&s| inside(s, k) && !inside(s + 1, k))
        };
        let faces: Vec<i32> = (start - need.margin..start + need.width + need.margin)
            .map(face)
            .collect::<Option<_>>()?;
        let own = &faces[need.margin as usize..(need.margin + need.width) as usize];
        let (plane, outer) = (*own.iter().min()?, *own.iter().max()?);
        if outer - plane > need.jog {
            return None;
        }
        let mut ground = (i32::MAX, i32::MIN);
        let mut highest = i32::MIN;
        let mut removed = Vec::new();
        for (k, &s) in (start..).zip(own) {
            if !(plane - need.depth..=plane).all(|s| inside(s, k)) {
                return None;
            }
            // O chão que aparece quando a parede recua também conta.
            for p in (plane + 1..=s).map(|s| n * s + t * k) {
                let g = self.ground(p);
                ground = (ground.0.min(g), ground.1.max(g));
                removed.push(p);
            }
            for ahead in s + 1..=outer + CLEAR {
                let i = self.raster.index(n * ahead + t * k)?;
                let open = self.owner[i].is_none_or(|l| l == self.id || need.any_view);
                if self.house[i] || self.shaded[i] || self.others[i] || self.wall[i] || !open {
                    return None;
                }
                highest = highest.max(self.ground[i]);
                if ahead <= outer + 3 {
                    ground = (ground.0.min(self.ground[i]), ground.1.max(self.ground[i]));
                }
            }
        }
        // Atrás da moldura também há parede, para a janela não furar uma quina.
        if [start - 1, start + need.width]
            .iter()
            .any(|&k| !(1..=2).all(|d| inside(plane - d, k)))
        {
            return None;
        }
        let a = n * (plane - need.depth) + t * (start - 2);
        let b = n * (outer + 1) + t * (start + need.width + 1);
        Some(Fit {
            side,
            plane,
            start,
            width: need.width,
            removed,
            ground,
            ahead: highest,
            taken: (a.min(b), a.max(b)),
        })
    }

    fn build(self) -> House {
        let knobs = self.knobs;
        let raster = self.raster;
        let seed = self.lot.seed;
        // Uma Época nova entra aqui, com os próprios materiais e formas.
        let crate::Era::Colonial = self.lot.era;
        let mut style = Rng::new(seed, stream::STYLE);
        let trim = {
            let total: f32 = knobs.trims.iter().map(|t| t.1).sum();
            let mut left = style.unit() * total;
            let pick = knobs.trims.iter().find(|t| {
                left -= t.1;
                left < 0.0
            });
            pick.unwrap_or(&knobs.trims[0]).0
        };
        let leaf = if style.unit() < 0.5 { WOOD } else { trim };
        let shutters = style.unit() < 0.35;
        let arched = style.unit() < 0.5;
        let band = if style.unit() < 0.7 { voxels(0.5) } else { 0 };

        // Contorno alisado, com a direção para fora em cada ponto.
        let outline = raster.outline(&self.house);
        let count = outline.len();
        let around = |i: usize, d: i32| (i as i32 + d).rem_euclid(count as i32) as usize;
        let points: Vec<Vec2> = (0..count)
            .map(|i| {
                let sum: Vec2 = (-6..=6).map(|d| outline[around(i, d)].middle()).sum();
                sum / 13.0
            })
            .collect();
        let outward: Vec<Vec2> = (0..count)
            .map(|i| {
                let t = points[around(i, 8)] - points[around(i, -8)];
                Vec2::new(t.y, -t.x).normalize_or(SIDES[outline[i].side].as_vec2())
            })
            .collect();
        let turn: Vec<f32> = (0..count)
            .map(|i| {
                let (a, b, c) = (points[around(i, -12)], points[i], points[around(i, 12)]);
                (b - a).angle_to(c - b)
            })
            .collect();
        let corners: Vec<usize> = (0..count)
            .filter(|&i| {
                let sharp = |j: usize| (turn[j].abs(), std::cmp::Reverse(j));
                turn[i].abs() > 0.7 && (-12..=12).all(|d| sharp(around(i, d)) <= sharp(i))
            })
            .collect();
        let walls: Vec<Wall> = if corners.is_empty() {
            vec![Wall { from: 0, count }]
        } else {
            (0..corners.len())
                .map(|i| {
                    let (from, to) = (corners[i], corners[(i + 1) % corners.len()]);
                    let count = (to + count - from - 1) % count + 1;
                    Wall { from, count }
                })
                .collect()
        };
        // Lado dominante de uma parede em um ponto dela.
        let side_at = |i: usize| {
            let n = outward[i];
            (0..4)
                .max_by(|&a, &b| {
                    let dot = |s: usize| SIDES[s].as_vec2().dot(n);
                    dot(a).total_cmp(&dot(b))
                })
                .unwrap()
        };
        // Os vãos se repartem por igual em cada parede.
        let mut bays: Vec<usize> = Vec::new();
        for wall in &walls {
            let index = |k: usize| (wall.from + k) % count;
            let mut length = vec![0.0f32];
            for k in 1..=wall.count {
                let step = points[index(k)].distance(points[index(k - 1)]);
                length.push(length[k - 1] + step);
            }
            let total = length[wall.count];
            let n = ((total / (knobs.spacing / VOXEL)).floor() as usize).max(1);
            for b in 0..n {
                let target = total * (b as f32 + 0.5) / n as f32;
                bays.push(index(
                    length.partition_point(|&l| l < target).min(wall.count),
                ));
            }
        }
        const SHIFTS: [i32; 9] = [0, 2, -2, 4, -4, 6, -6, 8, -8];
        let try_at = |i: usize, need: Need| self.fit(outline[i].column, side_at(i), need);

        // A porta principal: de frente para a Rua, perto do meio e onde o chão é mais alto.
        let front = self.plan.front.direction;
        let on_street = |i: usize| {
            (1..=12).any(|d| {
                let p = outline[i].middle() + outward[i] * d as f32;
                let cell = raster
                    .index(p.floor().as_ivec2())
                    .and_then(|i| self.cells[i]);
                cell.is_some_and(|c| self.map.is_street(c))
            })
        };
        let door = Need {
            width: odd(knobs.door.0),
            margin: 2,
            jog: voxels(knobs.max_jog),
            depth: 2 * MAX_STEPS + 2,
            any_view: false,
        };
        let facing: Vec<usize> = (0..count)
            .filter(|&i| outward[i].dot(front) > 0.5)
            .collect();
        let middle = facing.iter().map(|&i| points[i]).sum::<Vec2>() / facing.len().max(1) as f32;
        let mut dice = Rng::new(seed, stream::DOOR);
        let mut wanted: Vec<(f32, usize)> = Vec::new();
        for &bay in &bays {
            let luck = dice.unit() * 12.0;
            if outward[bay].dot(front) > 0.5 && (!self.plan.street || on_street(bay)) {
                for shift in SHIFTS {
                    let i = around(bay, shift);
                    let low = -self.ground(outline[i].column) as f32 * 3.0;
                    let off = points[i].distance(middle) * 0.3;
                    wanted.push((low + off + luck + shift.abs() as f32 * 0.5, i));
                }
            }
        }
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
        let main = wanted
            .iter()
            .find_map(|&(_, i)| try_at(i, door).filter(|f| f.walkable(3)))
            .or_else(|| {
                // Nenhum lugar bom: endireita mais a parede e depois aceita outros lados.
                let mut order: Vec<usize> = (0..count).collect();
                order.sort_by(|&a, &b| {
                    let far = |i: usize| {
                        let street = if self.plan.street && !on_street(i) {
                            100.0
                        } else {
                            0.0
                        };
                        points[i].distance(middle) - 40.0 * outward[i].dot(front) + street
                    };
                    far(a).total_cmp(&far(b))
                });
                let narrow = Need {
                    margin: 0,
                    jog: 20,
                    ..door
                };
                let thin = Need {
                    width: 9,
                    depth: 6,
                    ..narrow
                };
                let blind = Need {
                    any_view: true,
                    ..thin
                };
                [narrow, thin, blind].into_iter().find_map(|need| {
                    let mut fits = order.iter().filter_map(|&i| try_at(i, need));
                    fits.find(|f| f.walkable(4))
                })
            });

        // O piso acompanha o ponto mais alto sob a casa, até onde os degraus da porta alcançam.
        let highest = (0..raster.len())
            .filter(|&i| self.house[i])
            .map(|i| self.ground[i])
            .max()
            .unwrap_or(0);
        let floor = main.as_ref().map_or(highest, |f| {
            let reach = MAX_STEPS.min((self.depth_at(f) - 2) / 2);
            highest.clamp(f.ground.1, f.ground.1 + reach)
        });

        let mut taken: Vec<(IVec2, IVec2)> = Vec::new();
        let mut carved = vec![false; raster.len()];
        let mut openings: Vec<Opening> = Vec::new();
        let mut add = |fit: Fit, kind: OpeningKind| {
            let free = taken
                .iter()
                .all(|t| t.0.cmpgt(fit.taken.1).any() || fit.taken.0.cmpgt(t.1).any());
            if !free {
                return false;
            }
            taken.push(fit.taken);
            for p in &fit.removed {
                carved[raster.index(*p).unwrap()] = true;
            }
            let (bottom, top) = match kind {
                OpeningKind::Door => (
                    fit.ground.1,
                    floor.max(fit.ground.1) + voxels(knobs.door.1) - 1,
                ),
                OpeningKind::Window => {
                    let bottom = floor + voxels(knobs.sill);
                    (bottom, bottom + voxels(knobs.window.1))
                }
            };
            openings.push(Opening {
                kind,
                normal: SIDES[fit.side],
                tangent: SIDES[(fit.side + 1) % 4],
                plane: fit.plane,
                start: fit.start,
                width: fit.width,
                bottom,
                top,
            });
            true
        };
        if let Some(fit) = main {
            add(fit, OpeningKind::Door);
        }
        // Uma porta de serviço para o Quintal, no lado mais longe da frente.
        let mut back: Vec<usize> = bays
            .iter()
            .flat_map(|&bay| SHIFTS.map(|s| around(bay, s)))
            .filter(|&i| {
                (2..=CLEAR).all(|d| {
                    let p = outline[i].middle() + outward[i] * d as f32;
                    raster.get(&self.yard, p.floor().as_ivec2())
                })
            })
            .collect();
        back.sort_by(|&a, &b| {
            let depth = |i: usize| points[i].dot(front) + 0.3 * points[i].distance(middle);
            depth(a).total_cmp(&depth(b))
        });
        let service = Need {
            width: odd(knobs.door.0) - 2,
            ..door
        };
        let small = Need {
            width: 9,
            margin: 1,
            jog: 14,
            ..door
        };
        'search: for need in [service, small] {
            for &i in &back {
                if let Some(fit) = try_at(i, need)
                    && (floor - fit.ground.1).abs() <= MAX_STEPS
                    && fit.walkable(3)
                    && add(fit, OpeningKind::Door)
                {
                    break 'search;
                }
            }
        }
        let window = Need {
            width: odd(knobs.window.0),
            margin: 3,
            jog: voxels(knobs.max_jog),
            depth: 3,
            any_view: false,
        };
        for &bay in &bays {
            for shift in SHIFTS {
                if let Some(fit) = try_at(around(bay, shift), window)
                    && fit.ground.1 + 2 <= floor + voxels(knobs.sill)
                    && add(fit, OpeningKind::Window)
                {
                    break;
                }
            }
        }

        // Telhado de várias águas: sobe com a distância até a borda, e o de casas geminadas é um só.
        let united = |i: usize| self.house[i] || self.twins[i];
        let inside = raster.distance(|i| !united(i));
        let outside = raster.distance(united);
        let signed: Vec<f32> = (0..raster.len())
            .map(|i| {
                if united(i) {
                    inside[i] - 0.5
                } else {
                    0.5 - outside[i]
                }
            })
            .collect();
        // Alisar tira o serrilhado das paredes fora de eixo.
        let smooth = raster.blur(&signed);
        let level = |p: IVec2| raster.index(p).map_or(0.0, |i| smooth[i]);
        let eave = floor + voxels(knobs.wall_height);
        let thickness = 1 + (knobs.roof_slope * 1.42).ceil() as i32;
        let along = front.perp();
        let roof = |p: IVec2| {
            let height = eave + (level(p) * knobs.roof_slope).round() as i32;
            // As fiadas de telha descem a água: o lado para onde o telhado cai decide o eixo.
            let slope = |d: IVec2| level(p + d * 2) - level(p - d * 2);
            let fall = Vec2::new(slope(IVec2::X), slope(IVec2::Y));
            let across = if fall.dot(front).abs() >= fall.dot(along).abs() {
                along
            } else {
                front
            };
            let u = (p.as_vec2() + 0.5).dot(across);
            (height.min(CEILING - 2), u.rem_euclid(4.0) < 2.0)
        };

        // Cunhais: as quinas para fora.
        let mut quoin = vec![false; raster.len()];
        for &i in corners.iter().filter(|&&i| turn[i] > 0.0) {
            let at = outline[i].column;
            for z in -3..=3 {
                for x in -3..=3 {
                    if let Some(j) = raster.index(at + IVec2::new(x, z)) {
                        quoin[j] = true;
                    }
                }
            }
        }

        let mut paint = Paint {
            columns: vec![Vec::new(); raster.len()],
        };
        let mut holes: HashMap<IVec2, (usize, i32, i32)> = HashMap::new();
        for (o, opening) in openings.iter().enumerate() {
            let depth = match opening.kind {
                OpeningKind::Window => 1,
                OpeningKind::Door => 2 * (floor - opening.bottom).abs() + 1,
            };
            for j in 0..=depth {
                for k in 0..opening.width {
                    holes.insert(opening.column(j, k), (o, j, k));
                }
            }
        }
        for i in 0..raster.len() {
            let p = raster.point(i);
            if self.house[i] {
                let (height, cap) = roof(p);
                let tile = if cap { TILE } else { TILE_DARK };
                paint.fill(i, height + 1 - thickness, height + 1 + i32::from(cap), tile);
                if carved[i] {
                    continue;
                }
                let bottom = (self.ground[i].min(floor) - 6).max(GROUND_BOTTOM);
                let under = height + 1 - thickness;
                let mut column: Vec<u8> = (bottom..under)
                    .map(|y| {
                        let h = y - floor;
                        let frieze = (eave - 2..eave).contains(&y);
                        if h < 0 {
                            STONE
                        } else if quoin[i] && y < eave || h < band || frieze {
                            trim
                        } else {
                            LIMEWASH
                        }
                    })
                    .collect();
                if let Some(&(o, depth, along)) = holes.get(&p) {
                    let look = Look {
                        trim,
                        leaf,
                        shutters,
                        arched,
                        floor,
                    };
                    for (y, voxel) in (bottom..).zip(&mut column) {
                        if let Some(m) = look.sample(&openings[o], depth, along, y) {
                            *voxel = m;
                        }
                    }
                }
                paint.stack(i, bottom, &column);
            } else if !self.others[i]
                && outside[i] <= knobs.overhang / VOXEL
                && raster.distance_to(&self.house, p, knobs.overhang / VOXEL)
            {
                let (height, cap) = roof(p);
                let tile = if cap { TILE } else { TILE_DARK };
                let top = height + 1 + i32::from(cap);
                paint.columns[i].push(Run {
                    bottom: height + 1 - thickness,
                    top,
                    material: tile,
                    soft: true,
                });
            }
        }

        let (gate, props) = self.furnish(&mut paint, &openings, (trim, leaf));
        let mut starts = Vec::with_capacity(raster.len() + 1);
        let mut runs = Vec::new();
        for column in paint.columns {
            starts.push(runs.len() as u32);
            runs.extend(column);
        }
        starts.push(runs.len() as u32);
        House {
            raster,
            starts,
            top: runs.iter().map(|r| r.top).max().unwrap_or(0),
            runs,
            floor,
            openings,
            gate,
            props,
            twins: self.plan.twins.clone(),
            walled: self.wall.contains(&true),
        }
    }

    /// Voxels de parede atrás de um vão, até o limite dos degraus.
    fn depth_at(&self, fit: &Fit) -> i32 {
        let (n, t) = (SIDES[fit.side], SIDES[(fit.side + 1) % 4]);
        (0..=2 * MAX_STEPS + 2)
            .take_while(|d| {
                (fit.start..fit.start + fit.width)
                    .all(|k| self.raster.get(&self.house, n * (fit.plane - d) + t * k))
            })
            .count() as i32
    }

    /// Muro ou cerca, portão, terreiro e props do Quintal.
    fn furnish(
        &self,
        paint: &mut Paint,
        openings: &[Opening],
        (trim, leaf): (u8, u8),
    ) -> (Option<IVec2>, Vec<Placed>) {
        let raster = self.raster;
        let knobs = self.knobs;
        let mine = |i: usize| self.owner[i] == Some(self.id);
        let from_house = raster.distance(|i| self.house[i] || self.others[i]);
        for (i, &gap) in from_house.iter().enumerate() {
            if !mine(i) || self.house[i] {
                continue;
            }
            let p = (raster.point(i).as_vec2() + 0.5) * VOXEL;
            let worn = 13.0 + noise::ragged(self.lot.seed, p) * 9.0;
            // Terreiro batido junto à casa e calçada onde não sobrou Quintal.
            let floor = if self.yard[i] { STREET } else { GRAVEL };
            if gap < worn {
                paint.fill(i, self.ground[i] - 1, self.ground[i], floor);
            }
        }
        if !self.yard.contains(&true) {
            return (None, vec![]);
        }

        let fenced = self.fenced;
        let border = raster.distance(|i| !mine(i));
        let wall: Vec<usize> = (0..raster.len()).filter(|&i| self.wall[i]).collect();

        // O portão fica onde dá para chegar a pé: de preferência na Rua, perto da porta.
        let door = openings.first().map_or(IVec2::ZERO, |o| o.column(0, 0));
        let find_gate = |half: i32, anywhere: bool| -> Option<IVec2> {
            let cost = |p: IVec2| -> Option<f32> {
                let (mut low, mut high, mut street, mut out) = (i32::MAX, i32::MIN, 0.0, false);
                for z in -half..=half {
                    for x in -half..=half {
                        let j = raster.index(p + IVec2::new(x, z))?;
                        if self.house[j] || self.others[j] {
                            return None;
                        }
                        if !mine(j) {
                            // Fora do mapa ou em outro Lote não é passagem.
                            let blocked = self.cells[j].is_none() || self.owner[j].is_some();
                            if blocked && !anywhere {
                                return None;
                            }
                            out = true;
                            if self.cells[j].is_some_and(|c| self.map.is_street(c)) {
                                street = -400.0;
                            }
                        }
                        low = low.min(self.ground[j]);
                        high = high.max(self.ground[j]);
                    }
                }
                let far = (p - door).as_vec2().length() + (high - low) as f32 * 20.0;
                (out && (anywhere || high - low <= 7)).then_some(street + far)
            };
            let costs = wall.iter().map(|&i| raster.point(i));
            let mut costs: Vec<_> = costs.filter_map(|p| Some((cost(p)?, p))).collect();
            costs.sort_by(|a, b| a.0.total_cmp(&b.0));
            costs.first().map(|g| g.1)
        };
        // Em uma passagem estreita ao lado da casa o portão é menor.
        let doors = openings.iter().filter(|o| o.kind == OpeningKind::Door);
        let shut_in = doors.count() < 2;
        let gates = [
            (9, 6.0, false),
            (4, 4.5, false),
            (4, 4.5, true),
            (2, 3.5, true),
        ];
        // Cercado por vizinhos e sem porta para o Quintal: o portão dá para um deles.
        let found = gates
            .iter()
            .filter(|g| !g.2 || shut_in)
            .find_map(|&(half, leaf, anywhere)| Some((find_gate(half, anywhere)?, leaf)));
        let gate = found.map(|g| g.0);
        let opening = found.map_or(0.0, |g| g.1);

        let mut busy = vec![false; raster.len()];
        for i in 0..raster.len() {
            // O beiral conta como casa: nenhuma copa atravessa o telhado.
            busy[i] =
                !self.yard[i] || border[i] < self.thickness() as f32 + 1.5 || from_house[i] < 1.5;
            busy[i] |= gate.is_some_and(|g| (raster.point(i) - g).as_vec2().length() < 14.0);
        }
        for o in openings {
            let clear = match o.kind {
                OpeningKind::Door => 14,
                OpeningKind::Window => CLEAR,
            };
            for ahead in 0..=clear {
                for k in 0..o.width {
                    if let Some(i) = raster.index(o.column(-ahead, k)) {
                        busy[i] = true;
                    }
                }
            }
        }

        let mut posts: Vec<IVec2> = Vec::new();
        for i in wall {
            let p = raster.point(i);
            let ground = self.ground[i];
            // O muro desce até o chão mais baixo ao lado, para não ficar no ar em um degrau.
            let bottom = (ground - 3).max(GROUND_BOTTOM);
            let to_gate = gate.map_or(f32::MAX, |g| (p - g).as_vec2().length());
            if to_gate < opening {
                paint.fill(i, ground, ground + 15, leaf);
            } else if to_gate < opening + 2.5 {
                paint.fill(i, bottom, ground + 20, if fenced { WOOD } else { trim });
            } else if fenced {
                let top = ground + voxels(knobs.fence);
                let post = posts.iter().all(|q| (p - *q).as_vec2().length() >= 12.0);
                if post {
                    posts.push(p);
                    paint.fill(i, bottom, top + 2, WOOD);
                } else {
                    paint.fill(i, top - 2, top - 1, WOOD);
                    paint.fill(i, ground + 4, ground + 5, WOOD);
                }
            } else {
                let top = ground + voxels(knobs.yard_wall);
                paint.fill(i, bottom, ground + 2, STONE);
                paint.fill(i, ground + 2, top, LIMEWASH);
                let cap = (p.x + p.y).rem_euclid(4) < 2;
                paint.fill(i, top, top + 1, if cap { TILE } else { TILE_DARK });
            }
        }

        let mut dice = Rng::new(self.lot.seed, stream::PROPS);
        let free = (0..raster.len()).filter(|&i| !busy[i]).collect::<Vec<_>>();
        let area = free.len() as f32 * VOXEL * VOXEL / 10.0;
        // A parte quebrada vira chance de mais um.
        let mut amount = |density: f32| (area * density + dice.unit()) as usize;
        let (trees, small) = (amount(knobs.trees), amount(knobs.props));
        let mut props: Vec<Placed> = Vec::new();
        let mut well = false;
        for n in 0..trees + small {
            let tree = n < trees;
            let prop = if tree {
                Prop::tree(self.lot.seed.wrapping_add(n as u32))
            } else {
                // Só um poço, e em Quintal grande.
                let kinds = PROPS.len() - usize::from(well || area < 5.0);
                let kind = ((dice.unit() * kinds as f32) as usize).min(kinds - 1);
                well |= kind == PROPS.len() - 1;
                PROPS[kind].turned((dice.unit() * 4.0) as u32)
            };
            let mut best: Option<(f32, IVec3)> = None;
            for _ in 0..30 {
                if free.is_empty() {
                    break;
                }
                let at = free[((dice.unit() * free.len() as f32) as usize).min(free.len() - 1)];
                let min = raster.point(at) - prop.size.xz() / 2;
                let eaves = if tree {
                    knobs.overhang / VOXEL + 1.0
                } else {
                    0.0
                };
                let Some(y) = self.stand(&prop, min, &busy, &from_house, eaves) else {
                    continue;
                };
                // Coisas pequenas encostam nas paredes; árvores e poço ficam no meio.
                let edge = border[at].min(from_house[at]);
                let small = !tree && prop.size.x.max(prop.size.z) < 15;
                let cost = if small { edge } else { -edge };
                if best.is_none_or(|(least, _)| cost < least) {
                    best = Some((cost, IVec3::new(min.x, y, min.y)));
                }
            }
            let Some((_, min)) = best else { continue };
            for z in -1..=prop.size.z {
                for x in -1..=prop.size.x {
                    let Some(i) = raster.index(min.xz() + IVec2::new(x, z)) else {
                        continue;
                    };
                    busy[i] = true;
                    for y in 0..prop.size.y {
                        let m = prop.get(IVec3::new(x, y, z));
                        if m != 0 {
                            paint.fill(i, min.y + y, min.y + y + 1, m);
                        }
                    }
                }
            }
            props.push(Placed { prop, min });
        }
        (gate, props)
    }

    /// Altura em que um prop fica de pé com o canto em `min`, se couber.
    fn stand(
        &self,
        prop: &Prop,
        min: IVec2,
        busy: &[bool],
        from_house: &[f32],
        eaves: f32,
    ) -> Option<i32> {
        let (mut low, mut high) = (i32::MAX, i32::MIN);
        for z in 0..prop.size.z {
            for x in 0..prop.size.x {
                let i = self.raster.index(min + IVec2::new(x, z))?;
                if busy[i] || from_house[i] < eaves {
                    return None;
                }
                if prop.get(IVec3::new(x, 0, z)) != 0 {
                    low = low.min(self.ground[i]);
                    high = high.max(self.ground[i]);
                }
            }
        }
        (high - low <= 1 && high < CEILING - prop.size.y).then_some(low)
    }
}

/// O desenho de um vão.
struct Look {
    trim: u8,
    leaf: u8,
    shutters: bool,
    arched: bool,
    floor: i32,
}

impl Look {
    /// Material do vão a `depth` colunas da face; `None` deixa a parede como está.
    fn sample(&self, o: &Opening, depth: i32, along: i32, y: i32) -> Option<u8> {
        let side = along.min(o.width - 1 - along);
        // Verga em arco abatido: as pontas de cima descem um voxel.
        let top = o.top - i32::from(self.arched && side == 1);
        let sill = i32::from(o.kind == OpeningKind::Window);
        if depth == 0 && (o.bottom - sill..=o.top).contains(&y) {
            let hole = side > 0 && (o.bottom..top).contains(&y);
            if !hole {
                return Some(self.trim);
            }
        }
        if side == 0 {
            return None;
        }
        let middle = along == o.width / 2;
        if o.kind == OpeningKind::Window {
            return (o.bottom..top).contains(&y).then(|| {
                let rail = y == o.bottom + (o.top - o.bottom) * 3 / 5;
                match (depth, self.shutters) {
                    (0, _) => 0,
                    (_, true) if middle => GLASS,
                    (_, true) => self.leaf,
                    _ if middle || rail => LIMEWASH,
                    _ => GLASS,
                }
            });
        }
        // Degraus dentro do vão, de `bottom` até o piso, e a folha no fim deles.
        let climb = self.floor - o.bottom;
        let step = (depth / 2 + 1).min(climb.abs()) * climb.signum();
        if y >= top {
            return None;
        }
        Some(if y < o.bottom + step {
            STONE
        } else if depth <= 2 * climb.abs() {
            0
        } else if middle {
            EARTH
        } else {
            self.leaf
        })
    }
}

struct Paint {
    columns: Vec<Vec<Run>>,
}

impl Paint {
    fn fill(&mut self, column: usize, bottom: i32, top: i32, material: u8) {
        if bottom < top {
            self.columns[column].push(Run {
                bottom,
                top,
                material,
                soft: false,
            });
        }
    }

    /// Uma coluna inteira a partir de `bottom`, juntando materiais iguais.
    fn stack(&mut self, column: usize, bottom: i32, voxels: &[u8]) {
        let mut y = bottom;
        for part in voxels.chunk_by(|a, b| a == b) {
            self.fill(column, y, y + part.len() as i32, part[0]);
            y += part.len() as i32;
        }
    }
}

impl Raster {
    /// Verdadeiro se há uma coluna de `mask` a até `reach` voxels de `p`.
    fn distance_to(self, mask: &[bool], p: IVec2, reach: f32) -> bool {
        let r = reach.ceil() as i32;
        (-r..=r).any(|z| {
            (-r..=r).any(|x| {
                let d = IVec2::new(x, z);
                d.as_vec2().length() <= reach && self.get(mask, p + d)
            })
        })
    }
}
