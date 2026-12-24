use std::collections::BTreeMap;

use super::*;
use crate::noise::Rng;

const SEEDS: std::ops::Range<u32> = 0..100;

fn map(seed: u32) -> Map {
    Map::new(MapKnobs { seed, ..default() })
}

/// Traçado que passa pelos pontos dados.
fn stroke(map: &Map, points: &[Vec2]) -> Vec<u32> {
    let mut stroke = Stroke::default();
    for &p in points {
        stroke.extend(map.grid(), p);
    }
    stroke.cells
}

fn random_stroke(map: &Map, rng: &mut Rng) -> Vec<u32> {
    let mut point = || Vec2::new(rng.unit(), rng.unit()) * 2.4 * HALF - 1.2 * HALF;
    let points = [point() / 1.2, point(), point()];
    stroke(map, &points)
}

fn assert_valid(grid: &Grid, context: &str) {
    for c in 0..grid.cells.len() as u32 {
        assert!(
            grid.is_valid(c),
            "{context}: célula {c} com largura {} e área {}",
            grid.width(c),
            grid.area(c)
        );
    }
}

#[test]
fn toda_celula_e_valida_antes_e_depois_de_tracar_ruas() {
    for seed in SEEDS {
        let mut map = map(seed);
        assert_valid(map.grid(), &format!("seed {seed}, nova"));
        let mut rng = Rng::new(seed, 99);
        for i in 0..8 {
            let cells = random_stroke(&map, &mut rng);
            map.apply(Action::Draw(cells));
            assert_valid(map.grid(), &format!("seed {seed}, rua {i}"));
        }
    }
    // Os extremos dos knobs também.
    for cell_size in [2.5, 10.0] {
        for irregularity in [0.0, 0.5] {
            for seed in 0..5 {
                let mut map = Map::new(MapKnobs {
                    seed,
                    cell_size,
                    irregularity,
                    relax_strength: 1.0,
                    relax_reach: 100.0,
                    ..default()
                });
                let mut rng = Rng::new(seed, 7);
                for _ in 0..3 {
                    let cells = random_stroke(&map, &mut rng);
                    map.apply(Action::Draw(cells));
                }
                assert_valid(map.grid(), &format!("{cell_size} m, {irregularity}"));
            }
        }
    }
}

#[test]
fn vizinhas_partilham_a_aresta_e_a_malha_cobre_o_mapa() {
    for seed in SEEDS {
        let mut map = map(seed);
        let mut rng = Rng::new(seed, 3);
        for _ in 0..3 {
            let cells = random_stroke(&map, &mut rng);
            map.apply(Action::Draw(cells));
        }
        let grid = map.grid();
        // Cada aresta aparece uma vez em cada sentido, ou uma vez só sobre a borda do mapa.
        let mut edges = BTreeMap::new();
        for (c, cell) in grid.cells.iter().enumerate() {
            for k in 0..4 {
                let old = edges.insert((cell[k], cell[(k + 1) % 4]), c as u32);
                assert_eq!(old, None, "seed {seed}: duas células do mesmo lado");
            }
        }
        for (&(a, b), &c) in &edges {
            let k = grid.cells[c as usize].iter().position(|&v| v == a).unwrap();
            assert_eq!(grid.neighbors[c as usize][k], edges.get(&(b, a)).copied());
            if !edges.contains_key(&(b, a)) {
                let (a, b) = (grid.vertices[a as usize], grid.vertices[b as usize]);
                assert!(
                    (a.x == b.x && a.x.abs() == HALF) || (a.y == b.y && a.y.abs() == HALF),
                    "seed {seed}: borda fora do lugar"
                );
            }
        }
        let area: f32 = (0..grid.cells.len() as u32).map(|c| grid.area(c)).sum();
        assert!((area - 4.0 * HALF * HALF).abs() < 0.5, "área {area}");
    }
}

#[test]
fn celula_construida_nao_se_move_ao_tracar_ao_lado() {
    let mut moved = 0;
    for seed in SEEDS {
        let mut map = map(seed);
        let first = stroke(&map, &[Vec2::new(-50.0, 5.0), Vec2::new(50.0, -5.0)]);
        map.apply(Action::Draw(first.clone()));
        // Construções encostadas na próxima Rua.
        let second = stroke(&map, &[Vec2::new(-40.0, -40.0), Vec2::new(-10.0, 40.0)]);
        let built: Vec<u32> = second
            .iter()
            .flat_map(|&c| map.grid().neighbors[c as usize])
            .flatten()
            .filter(|c| !second.contains(c) && !map.is_street(*c))
            .step_by(3)
            .collect();
        for &c in &built {
            map.set_occupied(c, true);
        }
        let old = map.grid().clone();
        map.apply(Action::Draw(second));
        for &c in built.iter().chain(&first) {
            assert_eq!(old.corners(c), map.grid().corners(c), "seed {seed}");
        }
        moved += usize::from(old != *map.grid());
        // E nenhuma Rua entra nelas.
        assert!(map.apply(Action::Draw(built.clone())).is_empty());
        assert!(built.iter().all(|&c| !map.is_street(c)));
    }
    assert!(moved > 90, "a malha livre deveria ceder: {moved}");
}

#[test]
fn mesma_seed_e_mesmas_acoes_geram_o_mesmo_mapa() {
    let mut original = map(5);
    let mut rng = Rng::new(5, 5);
    for i in 0..6 {
        original.apply(if i == 3 {
            Action::Erase(original.actions()[0].cells()[..5].to_vec())
        } else {
            Action::Draw(random_stroke(&original, &mut rng))
        });
    }
    let again = Map::replay(original.knobs().clone(), original.actions());
    assert_eq!(original, again);

    // Os voxels também, e refazer só as áreas mudadas dá o mesmo que refazer tudo.
    let hash = |world: &VoxelWorld| world.fingerprint();
    let mut whole = VoxelWorld::new(32);
    again.voxelize_all(&mut whole);
    let mut step_by_step = VoxelWorld::new(32);
    let mut growing = Map::new(original.knobs().clone());
    growing.voxelize_all(&mut step_by_step);
    assert_ne!(hash(&whole), hash(&step_by_step));
    for action in original.actions() {
        let areas = growing.apply(action.clone());
        assert!(!areas.is_empty());
        growing.voxelize(&mut step_by_step, &areas);
    }
    assert_eq!(hash(&whole), hash(&step_by_step));

    let other = map(6);
    assert_ne!(other.grid(), map(5).grid());
}

#[test]
fn rua_respeita_a_inclinacao_e_apagar_devolve_o_relevo() {
    let mut steeper = 0;
    for seed in 0..30 {
        let mut map = Map::new(MapKnobs {
            seed,
            hill_height: MAX_HILL,
            hill_size: 25.0,
            ..default()
        });
        let mut rng = Rng::new(seed, 11);
        for _ in 0..5 {
            let cells = random_stroke(&map, &mut rng);
            map.apply(Action::Draw(cells));
        }
        let limit = map.knobs().max_slope;
        let streets: Vec<u32> = (0..map.grid().cells.len() as u32)
            .filter(|&c| map.is_street(c))
            .collect();
        for &c in &streets {
            let p = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y].map(|uv| map.point(c, uv));
            for k in 0..4 {
                let (a, b) = (p[k], p[(k + 1) % 4]);
                let slope = |a: f32, b: f32, l: f32| (a - b).abs() / l;
                let length = a.xz().distance(b.xz());
                assert!(slope(a.y, b.y, length) <= limit + 1e-3, "seed {seed}");
                let natural = slope(map.natural(a.xz()), map.natural(b.xz()), length);
                steeper += usize::from(natural > limit);
            }
        }
        map.apply(Action::Erase(streets));
        for i in 0..200 {
            let p = Vec2::new(rng.unit(), rng.unit()) * 2.0 * HALF - HALF;
            assert_eq!(map.surface(p), map.natural(p), "ponto {i}");
        }
    }
    assert!(steeper > 100, "o relevo do teste é plano demais: {steeper}");
}

#[test]
fn encontro_de_ruas_forma_um_largo_sem_buracos() {
    for seed in 0..20 {
        let mut map = map(seed);
        for end in [
            Vec2::new(40.0, 3.0),
            Vec2::new(-30.0, 30.0),
            Vec2::new(-20.0, -45.0),
        ] {
            let cells = stroke(&map, &[Vec2::ZERO, end]);
            map.apply(Action::Draw(cells));
        }
        let grid = map.grid();
        let junctions = (0..grid.cells.len() as u32).filter(|&c| {
            let around = grid.neighbors[c as usize].into_iter().flatten();
            map.is_street(c) && around.filter(|&n| map.is_street(n)).count() >= 3
        });
        assert!(junctions.count() > 0, "seed {seed}");

        let columns = map.columns(IVec2::splat(-MAP), 2 * MAP);
        let n = 2 * MAP as usize;
        // Manchas de mesmo material, por vizinhança de lado.
        let mut seen = vec![false; n * n];
        let mut streets = 0;
        for start in 0..n * n {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let material = columns[start].1;
            let (mut stack, mut size, mut inside) = (vec![start], 0, true);
            while let Some(i) = stack.pop() {
                size += 1;
                let (x, z) = (i % n, i / n);
                // Uma mancha de grama toda dentro de Células de Rua seria um buraco nela.
                if material == GRASS && inside {
                    let p = (IVec2::new(x as i32, z as i32) - MAP).as_vec2() + 0.5;
                    inside = grid.cell_at(p * VOXEL).is_some_and(|c| map.is_street(c));
                }
                let mut visit = |j: usize| {
                    if columns[j].1 == material {
                        let step = (columns[i].0 - columns[j].0).abs();
                        assert!(material == GRASS || step <= 1, "seed {seed}: degrau na Rua");
                        if !seen[j] {
                            seen[j] = true;
                            stack.push(j);
                        }
                    }
                };
                for (ok, j) in [(x > 0, i.wrapping_sub(1)), (z > 0, i.wrapping_sub(n))] {
                    if ok {
                        visit(j);
                    }
                }
                for (ok, j) in [(x + 1 < n, i + 1), (z + 1 < n, i + n)] {
                    if ok {
                        visit(j);
                    }
                }
            }
            if material == STREET {
                streets += 1;
            } else {
                assert!(!inside, "seed {seed}: buraco de {size} colunas na Rua");
            }
        }
        assert_eq!(streets, 1, "seed {seed}: Rua partida");
    }
}

#[test]
fn tracado_liga_vizinhas_para_na_borda_e_desfaz_ao_voltar() {
    for seed in 0..30 {
        let map = map(seed);
        let grid = map.grid();
        let linked = |cells: &[u32]| {
            cells
                .windows(2)
                .all(|p| grid.shared_edge(p[0], p[1]).is_some())
        };
        // Um salto grande do mouse também não deixa falhas.
        let (a, b) = (Vec2::new(-50.0, -40.0), Vec2::new(45.0, 50.0));
        let straight = stroke(&map, &[a, b]);
        assert!(linked(&straight) && straight.len() > 20);
        assert_eq!(straight.first(), grid.cell_at(a).as_ref());
        assert_eq!(straight.last(), grid.cell_at(b).as_ref());

        let out = stroke(
            &map,
            &[Vec2::ZERO, Vec2::new(200.0, 10.0), Vec2::new(200.0, 60.0)],
        );
        assert!(linked(&out));
        let last = *out.last().unwrap() as usize;
        assert!(grid.neighbors[last].contains(&None), "não chegou à borda");
        assert!(out.len() < 40, "correu pela borda: {}", out.len());
        // Começar fora do mapa não traça nada.
        assert!(stroke(&map, &[Vec2::splat(100.0)]).is_empty());

        // Ao apagar, vale tudo por onde o cursor passou.
        let mut erase = Stroke::erasing();
        for p in [a, b, a] {
            erase.extend(grid, p);
        }
        assert!(straight.iter().all(|c| erase.cells.contains(c)));

        let back = stroke(&map, &[a, b, a]);
        assert!(back.len() <= 4, "voltar deveria desfazer: {}", back.len());
        // Mão tremida: nunca três Células em volta do mesmo canto, isto é, sem engordar a Rua.
        let mut rng = Rng::new(seed, 21);
        let shaky: Vec<Vec2> = (0..60)
            .map(|i| a.lerp(b, i as f32 / 59.0) + Vec2::new(rng.unit(), rng.unit()) * 2.0)
            .collect();
        let shaky = stroke(&map, &shaky);
        assert!(linked(&shaky));
        for (i, &c) in shaky.iter().enumerate().skip(2) {
            for &before in &shaky[i.saturating_sub(4)..i - 1] {
                assert_eq!(grid.shared_edge(c, before), None, "seed {seed}");
            }
        }
    }
}

#[test]
fn raio_acerta_o_chao() {
    let map = map(3);
    for i in 0..50 {
        let target = Vec2::new(i as f32 * 2.0 - 50.0, 30.0 - i as f32);
        let hit = Vec3::new(target.x, map.surface(target), target.y);
        let origin = hit + Vec3::new(20.0, 25.0, -15.0);
        let found = map.raycast(origin, (hit - origin).normalize()).unwrap();
        // Uma colina na frente pode esconder o alvo; com este ângulo, não esconde.
        assert!(found.distance(target) < 0.05, "{found} {target}");
    }
    assert_eq!(map.raycast(Vec3::Y * 10.0, Vec3::Y), None);
}

#[test]
fn arquivo_de_knobs_igual_aos_padroes_e_valores_ruins_sao_recusados() {
    let text = include_str!("../../../assets/config/map.ron");
    let knobs: MapKnobs = ron::from_str(text).unwrap();
    assert_eq!(knobs, MapKnobs::default());
    knobs.validate().unwrap();
    for bad in [
        "(cell_size: 0.1)",
        "(hill_height: 50.0)",
        "(max_slope: NaN)",
    ] {
        let knobs: MapKnobs = ron::from_str(bad).unwrap();
        assert!(knobs.validate().is_err(), "{bad}");
    }
}

#[test]
#[ignore = "relatório: cargo test -p arraial_map --release -- --ignored --nocapture"]
fn relatorio() {
    use std::time::Instant;
    let (mut widths, mut areas) = (Vec::new(), Vec::new());
    for seed in SEEDS {
        let map = map(seed);
        for c in 0..map.grid().cells.len() as u32 {
            widths.push(map.grid().width(c));
            areas.push(map.grid().area(c));
        }
    }
    for (name, values) in [("largura", &mut widths), ("área", &mut areas)] {
        values.sort_by(f32::total_cmp);
        let at = |q: f32| values[((values.len() - 1) as f32 * q) as usize];
        println!(
            "{name}: min {:.2}, 5% {:.2}, mediana {:.2}, 95% {:.2}, max {:.2}",
            at(0.0),
            at(0.05),
            at(0.5),
            at(0.95),
            at(1.0)
        );
    }
    let start = Instant::now();
    let mut map = map(1);
    println!(
        "células: {}, criação: {:?}",
        map.grid().cells.len(),
        start.elapsed()
    );
    let mut world = VoxelWorld::new(32);
    let start = Instant::now();
    map.voxelize_all(&mut world);
    println!("voxels do mapa: {:?}", start.elapsed());
    let cells = stroke(
        &map,
        &[Vec2::new(-60.0, -20.0), Vec2::ZERO, Vec2::new(50.0, 40.0)],
    );
    let start = Instant::now();
    let areas = map.apply(Action::Draw(cells));
    println!("traçar: {:?}", start.elapsed());
    let start = Instant::now();
    map.voxelize(&mut world, &areas);
    println!("voxels da rua: {:?}", start.elapsed());
}
