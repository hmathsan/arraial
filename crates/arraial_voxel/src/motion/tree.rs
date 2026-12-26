//! Árvore de copa larga: o que fica parado e as folhas, que saltam uma a uma.

use std::collections::{BTreeMap, HashMap, HashSet};

use bevy::prelude::*;

use super::noise::hash;
use super::wind::{DEGREE, SIDES, WindField};

const WOOD: u8 = 14;
const LEAF: u8 = 15;
const LEAF_LIGHT: u8 = 16;
const LEAF_PALE: u8 = 18;
/// Modelos de árvore.
pub const KINDS: usize = 3;
/// Passos da onda do vento pela copa.
pub(super) const PHASES: i32 = 16;
/// Forças de vento que uma copa distingue, além de parada.
pub(super) const FORCES: usize = 3;
/// Ticks entre dois degraus de força em uma copa.
const PATIENCE: u32 = 4;
/// Meia largura da caixa de um modelo e altura dela, em voxels.
pub(super) const REACH: i32 = 38;
pub(super) const HEIGHT: i32 = 62;

/// Uma folha solta: a casa dela e para onde salta com o vento em cada um dos quatro lados.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Leaf {
    pub home: IVec3,
    pub material: u8,
    pub hops: [Option<IVec3>; 4],
    /// Onde a onda do vento a encontra, em cada lado: 0 a [`PHASES`] - 1.
    pub waves: [u8; 4],
    /// 0 a 15: as de número baixo se movem já no vento fraco.
    pub shy: u8,
}

impl Leaf {
    /// Duas palavras: casa (7, 7 e 6 bits) e saltos (3 bits por lado); ondas (4 por lado), `shy` (4)
    /// e material (5).
    pub fn pack(&self) -> [u32; 2] {
        let [x, y, z] = (self.home + IVec3::new(64, 0, 64)).to_array();
        let mut a = (x | z << 7 | y << 14) as u32;
        let mut b = (self.shy as u32) << 16 | (self.material as u32) << 20;
        for (side, along) in SIDES.into_iter().enumerate() {
            let code = match self.hops[side] {
                None => 0,
                Some(IVec3::NEG_Y) => 2,
                Some(hop) if hop.xz() == along => 1,
                Some(hop) if hop.xz() == SIDES[(side + 1) % 4] => 3,
                Some(_) => 4,
            };
            a |= code << (20 + side * 3);
            b |= (self.waves[side] as u32) << (side * 4);
        }
        [a, b]
    }

    /// Onde ela está, com a árvore no estado `tree`.
    #[cfg(test)]
    pub fn position(&self, tree: &TreeState, shares: &[u8; FORCES], out: i32) -> IVec3 {
        let side = tree.side as usize;
        let share = tree.force.checked_sub(1).map_or(0, |f| shares[f as usize]);
        let away = self.shy < share && (tree.phase() + self.waves[side] as i32) % PHASES < out;
        self.home
            + if away {
                self.hops[side].unwrap_or_default()
            } else {
                IVec3::ZERO
            }
    }
}

/// Um modelo: `still` é tronco, galhos e o miolo da copa. A origem é o pé do tronco.
#[derive(Clone, Debug)]
pub struct TreeModel {
    pub still: HashMap<IVec3, u8>,
    pub(super) leaves: Vec<Leaf>,
    /// As mesmas folhas em blocos de 20 cm, para ver de longe. A casa delas conta em blocos.
    pub(super) far_leaves: Vec<Leaf>,
}

impl TreeModel {
    pub fn new(kind: usize) -> Self {
        let kind = kind as i32 + 1;
        let kindf = kind as f32;
        let mut still: HashMap<IVec3, u8> = HashMap::new();
        let mut line = |a: Vec3, b: Vec3, r: f32| {
            let n = (a.distance(b) * 2.0).ceil() as i32;
            for k in 0..=n {
                let t = k as f32 / n as f32;
                let (c, q) = (a.lerp(b, t).round().as_ivec3(), r * (1.0 - 0.45 * t));
                for z in -3..=3 {
                    for y in -1..=1 {
                        for x in -3..=3 {
                            let o = IVec3::new(x, y, z);
                            if o.as_vec3().length() < q && c.y + y >= 0 {
                                still.insert(c + o, WOOD);
                            }
                        }
                    }
                }
            }
        };
        let r = |i: i32, n: i32| hash(i, kind, n);
        let fork = Vec3::new(
            r(1, 50) * 4.0 - 2.0,
            19.0 + r(2, 50) * 4.0,
            r(3, 50) * 4.0 - 2.0,
        );
        line(Vec3::ZERO, fork, 2.6);
        let mut clumps = vec![(Vec3::new(0.0, 43.0, 0.0), 7.0)];
        for i in 0..17 {
            let a = i as f32 * 2.4 + kindf;
            let reach = 6.0 + 15.0 * ((i as f32 + r(i, 51)) / 17.0);
            let y = 45.0 - reach * 0.8 + 9.0 * (r(i, 52) - 0.5);
            let c = Vec3::new(a.cos() * reach, y, a.sin() * reach);
            clumps.push((c, 3.6 + 2.8 * r(i, 53)));
            if i % 2 == 0 {
                line(fork, c, 1.7);
            }
        }
        line(fork, Vec3::new(0.0, 40.0, 0.0), 1.8);

        let paint = |p: IVec3| match hash(p.x, p.y, p.z * 3 + kind) {
            n if n < 0.34 => LEAF,
            n if n < 0.86 => LEAF_LIGHT,
            _ => LEAF_PALE,
        };
        let mut rim = Vec::new();
        for z in -32..=32 {
            for y in 14..=56 {
                for x in -32..=32 {
                    let p = IVec3::new(x, y, z);
                    let away = |&(c, r): &(Vec3, f32)| {
                        ((p.as_vec3() - c) * Vec3::new(1.0, 1.25, 1.0)).length() - r
                    };
                    let d = clumps.iter().map(away).fold(9.0, f32::min);
                    if d < -1.2 {
                        still.entry(p).or_insert_with(|| paint(p));
                    } else if d < 2.1 && hash(x, y, z * 7 + kind) < 0.62 - 0.2 * d {
                        rim.push(p);
                    }
                }
            }
        }
        rim.retain(|p| !still.contains_key(p));

        let blocked = |p: IVec3| still.contains_key(&p);
        let mut leaves = loosen(&rim, paint, blocked, 34.0);
        // Uma folha cercada não tem para onde ir: faz parte do miolo.
        leaves.retain(|leaf| {
            let loose = leaf.hops.iter().any(Option::is_some);
            if !loose {
                still.insert(leaf.home, leaf.material);
            }
            loose
        });

        // De longe, um bloco de 2 × 2 × 2 casas vale pelas folhas que há nele.
        let count = |cells: &mut dyn Iterator<Item = IVec3>| {
            let mut blocks: BTreeMap<[i32; 3], u32> = BTreeMap::new();
            for p in cells {
                *blocks
                    .entry(p.div_euclid(IVec3::splat(2)).to_array())
                    .or_default() += 1;
            }
            blocks
        };
        let solid = count(&mut still.keys().copied());
        let solid = |p: IVec3| solid.get(&p.to_array()).copied().unwrap_or(0);
        let blocks: Vec<IVec3> = count(&mut leaves.iter().map(|l| l.home))
            .into_iter()
            .map(|(p, leaves)| (IVec3::from_array(p), leaves))
            .filter(|&(p, leaves)| leaves >= 2 && leaves + solid(p) >= 3)
            .map(|(p, _)| p)
            .collect();
        let far_leaves = loosen(&blocks, paint, |p| solid(p) >= 4, 17.0);
        Self {
            still,
            leaves,
            far_leaves,
        }
    }
}

/// Solta as folhas das casas `rim`. Uma folha só salta para uma casa que ninguém ocupa nem vai
/// ocupar com o vento daquele lado: por isso duas nunca se encontram. `wave` é o comprimento da onda
/// do vento pela copa, em casas.
fn loosen(
    rim: &[IVec3],
    paint: impl Fn(IVec3) -> u8,
    blocked: impl Fn(IVec3) -> bool,
    wave: f32,
) -> Vec<Leaf> {
    let homes: HashSet<IVec3> = rim.iter().copied().collect();
    let new = |&p: &IVec3| Leaf {
        home: p,
        material: paint(p),
        hops: [None; 4],
        waves: [0; 4],
        shy: (hash(p.x, p.y, p.z + 90) * 16.0) as u8,
    };
    let mut leaves: Vec<Leaf> = rim.iter().map(new).collect();
    for (side, along) in SIDES.into_iter().enumerate() {
        let along = IVec3::new(along.x, 0, along.y);
        let across = IVec3::new(-along.z, 0, along.x);
        let mut taken = HashSet::new();
        for leaf in &mut leaves {
            let p = leaf.home;
            let h = hash(p.x, p.z, p.y + 60);
            let beside = if h < 0.5 { across } else { -across };
            let down = IVec3::NEG_Y;
            let ways = match h {
                h if h < 0.55 => [along, down, beside],
                h if h < 0.8 => [down, along, beside],
                _ => [beside, along, down],
            };
            leaf.hops[side] = ways.into_iter().find(|&way| {
                let to = p + way;
                !blocked(to) && !homes.contains(&to) && taken.insert(to)
            });
            let p = p.as_vec3();
            let far = p.dot(along.as_vec3()) * 0.9 + p.dot(across.as_vec3()) * 0.45 - p.y * 0.3;
            let own = 0.3 * hash(leaf.home.z, leaf.home.y, leaf.home.x + 91);
            let phase = (far / wave + own).rem_euclid(1.0) * PHASES as f32;
            leaf.waves[side] = (PHASES - 1 - (phase as i32).min(PHASES - 1)) as u8;
        }
    }
    leaves
}

/// O que muda em uma árvore a cada tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct TreeState {
    /// 0 é parada; até [`FORCES`].
    pub force: u8,
    pub side: u8,
    /// Passo da onda, com fração.
    wave: f32,
    rest: u32,
}

impl TreeState {
    pub fn new(column: IVec2) -> Self {
        Self {
            // Duas árvores vizinhas não balançam juntas.
            wave: (hash(column.x, column.y, 41) * PHASES as f32).floor(),
            ..default()
        }
    }

    pub fn phase(&self) -> i32 {
        self.wave as i32 % PHASES
    }

    pub fn step(&mut self, column: IVec2, wind: &WindField) {
        let blow = wind.at(column);
        // Só com todas as folhas em casa o lado pode mudar.
        if self.force == 0 {
            self.side = blow.side;
        }
        let want = if self.side == blow.side {
            let force = blow.force as f32 / DEGREE as f32 * 1.5 - 0.25;
            (force.ceil().max(0.0) as u8).min(FORCES as u8)
        } else {
            0
        };
        self.rest = self.rest.saturating_sub(1);
        if want != self.force && self.rest == 0 {
            self.force = if want > self.force {
                self.force + 1
            } else {
                self.force - 1
            };
            self.rest = PATIENCE;
        }
        self.wave = (self.wave + wind.now.leaves).rem_euclid(PHASES as f32);
    }
}
