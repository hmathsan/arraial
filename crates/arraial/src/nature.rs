//! Rio, árvores e grama da cena de teste da core-12, postos à mão sobre a vila.
//! ponytail: provisório; o rio de verdade é da core-08 e as plantas, da core-13.

use std::collections::HashMap;

use arraial_map::Map;
use arraial_voxel::{Bed, GROUND_BOTTOM, MAP, Nature, TREE_KINDS, VOXEL, hash, noise};
use bevy::prelude::*;

const GRASS: u8 = 1;
const EARTH: u8 = 5;
const STONE: u8 = 17;
const WATER: u8 = 22;
const SAND: u8 = 27;

/// Pontos por onde o rio passa, em metros: entra por uma borda do mapa e sai por outra.
const PATH: [Vec2; 5] = [
    Vec2::new(-64.0, -46.0),
    Vec2::new(-50.0, -46.0),
    Vec2::new(-34.0, -50.0),
    Vec2::new(-22.0, -53.0),
    Vec2::new(-20.0, -64.0),
];
/// Meia largura do rio, em voxels.
const HALF_WIDTH: f32 = 27.0;
const TREES: usize = 60;

/// O rio e as árvores da vila `map`, e os voxels parados deles.
pub fn village(map: &Map) -> (Nature, Vec<(IVec3, u8)>) {
    let (bed, mut voxels) = river(map);
    let nature = Nature::new(trees(map, &bed), Some(bed));
    // Onde uma copa e a margem se tocam, vale a árvore.
    voxels.extend(nature.still_voxels());
    (nature, voxels.into_iter().collect())
}

/// Pontos da linha do meio do rio, a cada voxel, em voxels.
fn middle() -> Vec<Vec2> {
    let curve = CubicCardinalSpline::new_catmull_rom(PATH.map(|p| p / VOXEL))
        .to_curve()
        .expect("o rio tem pontos suficientes");
    let mut points: Vec<Vec2> = curve.iter_positions(4000).collect();
    let mut last = points[0];
    points.retain(|p| {
        let keep = *p == last || p.distance(last) >= 1.0;
        if keep {
            last = *p;
        }
        keep
    });
    points
}

fn river(map: &Map) -> (Bed, HashMap<IVec3, u8>) {
    let middle = middle();
    let height = |c: IVec2| (map.surface((c.as_vec2() + 0.5) * VOXEL) / VOXEL).round() as i32;
    let inside = |c: IVec2| c.min_element() >= -MAP && c.max_element() < MAP;
    // A água fica pouco abaixo do ponto mais baixo por onde passa.
    let lowest = middle.iter().map(|p| height(p.as_ivec2())).min().unwrap();
    let level = (lowest - 3).max(GROUND_BOTTOM + 4);

    const REACH: i32 = 110;
    let lo = middle.iter().copied().reduce(Vec2::min).unwrap().as_ivec2() - REACH;
    let hi = middle.iter().copied().reduce(Vec2::max).unwrap().as_ivec2() + REACH;
    let (lo, hi) = (
        lo.max(IVec2::splat(-MAP - 1)),
        hi.min(IVec2::splat(MAP + 1)),
    );
    let size = hi - lo;
    let count = (size.x * size.y) as usize;
    let mut bed = Bed {
        min: lo,
        size,
        level,
        depth: vec![0; count],
        along: vec![0.0; count],
        length: middle.len() as f32,
    };
    // Pedras no leito: (centro, raio).
    let stones: Vec<(Vec2, f32)> = (1..middle.len() / 60)
        .map(|i| {
            let i = i as i32;
            let at = middle[(i * 60) as usize];
            let side = Vec2::from_angle(hash(i, 1, 71) * std::f32::consts::TAU) * 15.0;
            (at + side, 2.0 + 3.5 * hash(i, 2, 71))
        })
        .collect();
    let mut voxels = HashMap::new();
    for i in 0..count {
        let c = lo + IVec2::new(i as i32 % size.x, i as i32 / size.x);
        if !inside(c) {
            continue;
        }
        let p = c.as_vec2() + 0.5;
        let (along, far) = middle
            .iter()
            .enumerate()
            .step_by(4)
            .map(|(k, m)| (k, m.distance_squared(p)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let near = along.saturating_sub(4)..(along + 5).min(middle.len());
        let along = near
            .min_by(|&a, &b| {
                let of = |k: usize| middle[k].distance_squared(p);
                of(a).total_cmp(&of(b))
            })
            .unwrap_or(along);
        let far = far.sqrt().min(middle[along].distance(p));
        let wide = HALF_WIDTH + 7.0 * (noise(p.x / 45.0, p.y / 45.0, 72) - 0.5);
        let old = height(c);
        let edge = far - wide;
        if edge >= REACH as f32 - HALF_WIDTH - 8.0 {
            continue;
        }
        let stone = stones
            .iter()
            .map(|&(at, r)| r - at.distance(p) - hash(c.x, c.y, 73))
            .fold(-1.0, f32::max);
        let mut put = |y: i32, material: u8| voxels.insert(IVec3::new(c.x, y, c.y), material);
        let top = if edge < 0.0 {
            bed.along[i] = along as f32;
            if stone > 0.0 {
                let top = level + 1 + stone as i32;
                for y in level - 2..top {
                    put(y, STONE);
                }
                top
            } else {
                bed.depth[i] = (1.0 - edge * 0.45).clamp(1.0, 9.0) as u8;
                // A camada de cima é a que anda; na borda do mapa, onde ela não chega, fica parada.
                let rim = c.min_element() == -MAP || c.max_element() == MAP - 1;
                let top = level - i32::from(!rim);
                for y in level - 2..top {
                    put(y, WATER);
                }
                top
            }
        } else {
            // A margem sobe aos poucos até o terreno.
            let beach = 4.0 + 5.0 * noise(p.x / 12.0, p.y / 12.0, 74);
            let rise = 1 + ((edge - beach * 0.5).max(0.0) * 0.55) as i32;
            // Onde o terreno é mais baixo que a água, um dique que desce até ele.
            let dike = level + 1 - ((edge - 16.0).max(0.0) * 0.4) as i32;
            let top = old.max(dike).min(level + rise);
            if top == old && edge > beach {
                continue;
            }
            for y in old.min(level - 2)..top - 1 {
                put(y, EARTH);
            }
            put(top - 1, if edge < beach { SAND } else { GRASS });
            top
        };
        for y in top..old.max(top) {
            put(y, 0);
        }
    }
    (bed, voxels)
}

/// Árvores em bosques, longe das Ruas, dos Lotes e da água.
fn trees(map: &Map, bed: &Bed) -> Vec<(IVec3, usize)> {
    let free = |p: Vec2| {
        (0..16).chain([99]).all(|i| {
            let r = if i == 99 {
                0.0
            } else if i % 2 == 0 {
                3.4
            } else {
                1.8
            };
            let q = p + Vec2::from_angle(i as f32 / 16.0 * std::f32::consts::TAU) * r;
            let cell = map.grid().cell_at(q);
            cell.is_some_and(|c| !map.is_street(c) && map.lot_at(c).is_none())
        })
    };
    // Longe também da margem, que não tem a altura do mapa.
    let dry = |c: IVec2| {
        let l = c - bed.min;
        (-9..=9).all(|z| {
            (-9..=9).all(|x| {
                let l = l + IVec2::new(x, z) * 9;
                let inside = l.cmpge(IVec2::ZERO).all() && l.cmplt(bed.size).all();
                !inside || bed.depth[(l.x + bed.size.x * l.y) as usize] == 0
            })
        })
    };
    let mut out: Vec<(IVec3, usize)> = Vec::new();
    for i in 0..20_000 {
        if out.len() == TREES {
            break;
        }
        // Mais árvores no meio do mapa, por onde a câmera da medição passa.
        let r = |n| (hash(i, n, 75) * 2.0 - 1.0) * hash(i, n, 77).powf(0.4);
        let p = Vec2::new(r(1), r(2)) * (MAP as f32 * VOXEL - 5.0);
        let c = (p / VOXEL).as_ivec2();
        let wood = noise(p.x / 16.0, p.y / 16.0, 76) > 0.45;
        let apart = |&(foot, _): &(IVec3, usize)| foot.xz().distance_squared(c) > 55 * 55;
        if wood && free(p) && dry(c) && out.iter().all(apart) {
            let y = (map.surface((c.as_vec2() + 0.5) * VOXEL) / VOXEL).round() as i32;
            // O pé entra um voxel no chão: em um barranco, a árvore não flutua.
            out.push((IVec3::new(c.x, y - 1, c.y), i as usize % TREE_KINDS));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use arraial_map::MapKnobs;

    use super::*;

    #[test]
    #[ignore = "mostra a planta da cena"]
    fn plan() {
        let mut map = Map::new(MapKnobs::default());
        crate::scene::build_village(&mut map, &default());
        let (nature, _) = village(&map);
        let bed = nature.bed.as_ref().unwrap();
        println!("nível {} comprimento {}", bed.level, bed.length);
        for z in (-32..32).map(|z| z * 2) {
            let line = (-64..64).map(|x| {
                let p = Vec2::new(x as f32, z as f32) + 0.5;
                let c = (p / VOXEL).as_ivec2();
                let l = c - bed.min;
                let wet = l.cmpge(IVec2::ZERO).all()
                    && l.cmplt(bed.size).all()
                    && bed.depth[(l.x + bed.size.x * l.y) as usize] > 0;
                let cell = map.grid().cell_at(p);
                let tree = nature
                    .trees
                    .iter()
                    .any(|t| t.0.xz().distance_squared(c) < 100);
                match cell {
                    _ if wet => '~',
                    Some(c) if map.is_street(c) => '=',
                    Some(c) if map.lot_at(c).is_some() => '#',
                    _ if tree => 'T',
                    _ => char::from(b'0' + map.surface(p) as u8),
                }
            });
            println!("{}", line.collect::<String>());
        }
        println!("{} árvores", nature.trees.len());
    }
}
