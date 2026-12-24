use std::collections::BTreeMap;

use super::*;
use crate::noise::Rng;

pub(crate) const SEEDS: std::ops::Range<u32> = 0..100;

fn map(seed: u32) -> Map {
    Map::new(MapKnobs { seed, ..default() })
}

/// Traçado que passa pelos pontos dados.
pub(crate) fn stroke(map: &Map, points: &[Vec2]) -> Vec<u32> {
    let mut stroke = Stroke::default();
    for &p in points {
        stroke.extend(map.grid(), p);
    }
    stroke.cells
}

pub(crate) fn random_stroke(map: &Map, rng: &mut Rng) -> Vec<u32> {
    let mut point = || Vec2::new(rng.unit(), rng.unit()) * 2.4 * HALF - 1.2 * HALF;
    let points = [point() / 1.2, point(), point()];
    stroke(map, &points)
}

/// Até `size` Células livres ligadas por arestas, em ordem crescente.
pub(crate) fn random_lot(map: &Map, rng: &mut Rng, size: usize) -> Vec<u32> {
    let grid = map.grid();
    let free = |c: u32| !map.is_street(c) && map.lot_at(c).is_none();
    let mut pick = |n: usize| (rng.unit() * n as f32) as usize;
    let start = loop {
        let c = pick(grid.cells.len()) as u32;
        if free(c) {
            break c;
        }
    };
    let mut cells = vec![start];
    while cells.len() < size {
        let around: Vec<u32> = cells
            .iter()
            .flat_map(|&c| grid.neighbors[c as usize])
            .flatten()
            .filter(|&c| free(c) && !cells.contains(&c))
            .collect();
        if around.is_empty() {
            break;
        }
        cells.push(around[pick(around.len())]);
    }
    cells.sort_unstable();
    cells
}

/// Pinta uma linha de Células, como o player.
fn brush(map: &Map, points: &[Vec2]) -> Vec<u32> {
    let mut stroke = Stroke::brush();
    for &p in points {
        stroke.extend(map.grid(), p);
    }
    stroke.cells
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
        let mut built: Vec<u32> = second
            .iter()
            .flat_map(|&c| map.grid().neighbors[c as usize])
            .flatten()
            .filter(|c| !second.contains(c) && !map.is_street(*c))
            .step_by(3)
            .collect();
        built.sort_unstable();
        built.dedup();
        for (lot, &c) in (0..).zip(&built) {
            map.apply(Action::Build {
                lot,
                cells: vec![c],
            });
            assert_eq!(map.lot_at(c), Some(lot));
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
        // Lotes entre as Ruas: a ordem muda como a Malha relaxa depois.
        for _ in 0..3 {
            let cells = random_lot(&original, &mut rng, 8);
            let lot = original.lots().len() as u32;
            original.apply(Action::Build { lot, cells });
        }
    }
    assert!(original.lots().len() > 10);
    let first = original.lots()[&0].cells[..1].to_vec();
    original.apply(Action::Build {
        lot: 0,
        cells: first,
    });
    let again = Map::replay(original.knobs().clone(), original.actions());
    assert_eq!(original, again);

    // Os voxels também, e refazer só as áreas mudadas dá o mesmo que refazer tudo.
    let hash = |world: &VoxelWorld| world.fingerprint();
    let mut whole = VoxelWorld::new(32);
    again.voxelize_all(&Town::default(), &mut whole);
    let mut step_by_step = VoxelWorld::new(32);
    let mut growing = Map::new(original.knobs().clone());
    growing.voxelize_all(&Town::default(), &mut step_by_step);
    assert_ne!(hash(&whole), hash(&step_by_step));
    for action in original.actions() {
        let areas = growing.apply(action.clone());
        // Um Lote ainda não muda nenhum voxel.
        assert_eq!(areas.is_empty(), matches!(action, Action::Build { .. }));
        growing.voxelize(&Town::default(), &mut step_by_step, &areas);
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

        let columns = map.columns(Raster::new(IVec2::splat(-MAP), IVec2::splat(MAP)));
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
        let mut erase = Stroke::brush();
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
    map.voxelize_all(&Town::default(), &mut world);
    println!("voxels do mapa: {:?}", start.elapsed());
    let cells = stroke(
        &map,
        &[Vec2::new(-60.0, -20.0), Vec2::ZERO, Vec2::new(50.0, 40.0)],
    );
    let start = Instant::now();
    let areas = map.apply(Action::Draw(cells));
    println!("traçar: {:?}", start.elapsed());
    let start = Instant::now();
    map.voxelize(&Town::default(), &mut world, &areas);
    println!("voxels da rua: {:?}", start.elapsed());

    let mut rng = Rng::new(1, 61);
    for size in [3, 6, 12, 24, 40] {
        let mut rises: Vec<f32> = (0..500)
            .map(|_| {
                let cells = random_lot(&map, &mut rng, size);
                let strict = LotKnobs {
                    max_rise: 0.0,
                    min_cells: 1,
                    ..default()
                };
                match map.lot_problem(&strict, &cells) {
                    Some(Problem::Steep { rise, .. }) => rise,
                    _ => 0.0,
                }
            })
            .collect();
        rises.sort_by(f32::total_cmp);
        let ok = rises.partition_point(|&r| r <= LotKnobs::default().max_rise);
        println!(
            "desnível com {size} Células: mediana {:.2} m, 90% {:.2} m, aceitos {}%",
            rises[250],
            rises[450],
            ok / 5
        );
    }
}

#[test]
fn lote_so_aceita_celulas_livres_e_vizinhas_por_aresta() {
    for seed in 0..30 {
        let mut map = map(seed);
        let street = stroke(&map, &[Vec2::new(-60.0, 2.0), Vec2::new(60.0, -2.0)]);
        map.apply(Action::Draw(street.clone()));
        let mut rng = Rng::new(seed, 31);
        let first = random_lot(&map, &mut rng, 6);
        let build = |lot, cells: &[u32]| Action::Build {
            lot,
            cells: cells.to_vec(),
        };
        map.apply(build(0, &first));
        assert_eq!(map.lots()[&0].cells, first);
        assert!(first.iter().all(|&c| map.lot_at(c) == Some(0)));

        // Rua, outro Lote, Células separadas, só pela quina, ou fora da Malha: nada muda.
        let v = map.grid().cells[first[0] as usize][0];
        let corner = map.grid().around(v).to_vec();
        let diagonal = corner
            .iter()
            .flat_map(|&a| corner.iter().map(move |&b| [a, b]))
            .find(|&[a, b]| a != b && map.grid().shared_edge(a, b).is_none());
        let other = random_lot(&map, &mut rng, 3);
        let old = map.clone();
        let mut bad = vec![
            vec![street[0]],
            vec![first[0]],
            vec![first[0], other[0]],
            vec![u32::MAX],
        ];
        bad.extend(diagonal.map(Vec::from));
        for cells in bad {
            map.apply(build(1, &cells));
            assert_eq!(map, old, "seed {seed}: {cells:?}");
        }
        // Uma Rua também não entra no Lote.
        map.apply(Action::Draw(first.clone()));
        assert_eq!(map, old);

        // Reduzir e aumentar mantém o Lote; esvaziar o remove e libera as Células.
        map.apply(build(1, &other));
        map.apply(build(0, &first[..1]));
        assert_eq!(map.lots()[&0].cells, first[..1]);
        assert_eq!(map.lot_at(first[1]), None);
        map.apply(build(0, &first));
        assert_eq!(map.lots().keys().copied().collect::<Vec<_>>(), [0, 1]);
        map.apply(build(0, &[]));
        assert!(first.iter().all(|&c| map.lot_at(c).is_none()));
        assert_eq!(map.lots().len(), 1);
        // Remover o que não existe não vira uma ação.
        let actions = map.actions().len();
        map.apply(build(7, &[]));
        assert_eq!(map.actions().len(), actions);
    }
}

#[test]
fn pintar_pula_o_ocupado_aumenta_o_lote_do_comeco_e_retirar_so_mexe_em_um() {
    for seed in 0..30 {
        let mut map = map(seed);
        let street = stroke(&map, &[Vec2::new(-60.0, 0.0), Vec2::new(60.0, 0.0)]);
        map.apply(Action::Draw(street));
        // Atravessa a Rua: só o lado do começo entra.
        let (lot, cells) = map
            .painted(&brush(&map, &[Vec2::new(0.0, 25.0), Vec2::new(0.0, -25.0)]))
            .unwrap();
        assert!(cells.len() >= 3);
        assert!(cells.iter().all(|&c| map.grid().center(c).y > 0.0));
        assert_eq!(map.grid().connected(cells[0], &cells), cells);
        map.apply(Action::Build { lot, cells });

        // Começar em chão livre e entrar no Lote cria outro, sem tomar nada dele.
        let across = brush(&map, &[Vec2::new(-20.0, 15.0), Vec2::new(20.0, 15.0)]);
        let (second, left) = map.painted(&across).unwrap();
        assert_ne!(second, lot);
        assert!(left.iter().all(|&c| map.lot_at(c).is_none()));
        assert!(left.iter().all(|&c| map.grid().center(c).x < 5.0));
        map.apply(Action::Build {
            lot: second,
            cells: left,
        });
        // Começar dentro dele o aumenta.
        let inside = map.lots()[&lot]
            .cells
            .iter()
            .copied()
            .min_by(|&a, &b| {
                let far = |c| map.grid().center(c).distance(Vec2::new(0.0, 15.0));
                far(a).total_cmp(&far(b))
            })
            .unwrap();
        let out = brush(&map, &[map.grid().center(inside), Vec2::new(20.0, 15.0)]);
        let (same, more) = map.painted(&out).unwrap();
        assert_eq!(same, lot);
        assert!(more.len() > map.lots()[&lot].cells.len());

        // Retirar passando pelos dois só mexe no primeiro.
        let (hit, rest) = map.trimmed(&across).unwrap();
        assert_eq!(hit, second);
        assert!(rest.len() < map.lots()[&second].cells.len());
        assert_eq!(map.trimmed(&[]), None);
    }
}

/// Confere que o contorno é formado por polígonos fechados e simples que cercam só `cells`, e
/// devolve quantos buracos ele tem.
fn assert_outline(grid: &Grid, cells: &[u32], context: &str) -> usize {
    let (mut area, mut outer, mut holes) = (0.0, 0, 0);
    for edges in grid.outline(cells) {
        let corner = |(c, k): (u32, usize)| grid.cells[c as usize][k % 4];
        let n = edges.len();
        for i in 0..n {
            let ((c, k), next) = (edges[i], edges[(i + 1) % n]);
            assert_eq!(corner((c, k + 1)), corner(next), "{context}: aberto");
        }
        let mut ids: Vec<u32> = edges.iter().map(|&e| corner(e)).collect();
        let points: Vec<Vec2> = ids.iter().map(|&v| grid.vertices[v as usize]).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "{context}: canto repetido");
        for i in 0..n {
            for j in i + 2..n {
                if (j + 1) % n == i {
                    continue;
                }
                let (a, b) = (points[i], points[i + 1]);
                let (c, d) = (points[j], points[(j + 1) % n]);
                let apart = |a: Vec2, b: Vec2, c: Vec2, d: Vec2| {
                    // Na borda do mapa há arestas distantes na mesma reta.
                    (b - a).perp_dot(c - a) * (b - a).perp_dot(d - a) > 0.0
                        || a.max(b).cmplt(c.min(d)).any()
                };
                assert!(
                    apart(a, b, c, d) || apart(c, d, a, b),
                    "{context}: contorno cruzado"
                );
            }
        }
        let signed = (0..n)
            .map(|i| points[i].perp_dot(points[(i + 1) % n]))
            .sum::<f32>()
            / 2.0;
        area += signed;
        *(if signed > 0.0 { &mut outer } else { &mut holes }) += 1;
    }
    assert_eq!(outer, 1, "{context}");
    let expected: f32 = cells.iter().map(|&c| grid.area(c)).sum();
    assert!(
        (area - expected).abs() < 0.05,
        "{context}: {area} {expected}"
    );
    holes
}

#[test]
fn contorno_e_fechado_e_simples_inclusive_com_buraco() {
    let (mut holes, mut pinches) = (0, 0);
    for seed in SEEDS {
        let mut map = map(seed);
        let mut rng = Rng::new(seed, 41);
        for _ in 0..2 {
            let cells = random_stroke(&map, &mut rng);
            map.apply(Action::Draw(cells));
        }
        for size in [1, 2, 5, 12, 40, 150] {
            let cells = random_lot(&map, &mut rng, size);
            holes += assert_outline(map.grid(), &cells, &format!("seed {seed}, {size} Células"));
        }
        // Um anel em volta de uma Célula; sem uma das quinas, duas Células dele só se tocam no
        // canto do buraco.
        let grid = map.grid();
        let middle = grid.cell_at(Vec2::ZERO).unwrap();
        let corners = grid.cells[middle as usize];
        let ring = |skip: Option<u32>| {
            let mut cells: Vec<u32> = corners
                .iter()
                .flat_map(|&v| grid.around(v))
                .copied()
                .collect();
            cells.retain(|&c| c != middle && Some(c) != skip);
            cells.sort_unstable();
            cells.dedup();
            cells
        };
        assert_eq!(assert_outline(grid, &ring(None), "anel"), 1);
        for v in corners {
            let mut opposite = grid
                .around(v)
                .iter()
                .copied()
                .filter(|&c| c != middle && grid.shared_edge(c, middle).is_none());
            if let (Some(c), None) = (opposite.next(), opposite.next()) {
                assert_eq!(assert_outline(grid, &ring(Some(c)), "anel com quina"), 1);
                pinches += 1;
            }
        }
    }
    assert!(holes > 50 && pinches > 100, "{holes} {pinches}");
}

#[test]
fn fachada_olha_para_a_rua_de_maior_contato() {
    // Uma Rua reta em qualquer ângulo: a Fachada olha para ela e pega quase todo o contato.
    let (mut worst, mut least, mut sum) = (1.0f32, 1.0f32, 0.0);
    for seed in SEEDS {
        let mut map = map(seed);
        let along = Vec2::from_angle(seed as f32 * 0.37);
        let away = along.perp();
        let cells = stroke(&map, &[along * -40.0, along * 40.0]);
        let lonely = brush(&map, &[away * 30.0, away * 30.0 + along * 10.0]);
        assert_eq!(map.facade(&map.painted(&lonely).unwrap().1), None);
        map.apply(Action::Draw(cells.clone()));
        let beside: Vec<u32> = cells
            .iter()
            .filter(|&&c| map.grid().center(c).dot(along).abs() < 10.0)
            .flat_map(|&c| map.grid().neighbors[c as usize])
            .flatten()
            .filter(|&c| !map.is_street(c) && map.grid().center(c).dot(away) > 0.0)
            .collect();
        let facade = map.facade(&beside).unwrap();
        worst = worst.min(facade.direction.dot(-away));
        let touching = beside
            .iter()
            .flat_map(|&c| map.grid().neighbors[c as usize])
            .flatten()
            .filter(|&c| map.is_street(c))
            .count();
        let part = facade.edges.len() as f32 / touching as f32;
        least = least.min(part);
        sum += part;
    }
    let mean = sum / SEEDS.len() as f32;
    println!("fachada: pior direção {worst}, contato mínimo {least}, médio {mean}");
    assert!(worst > 0.8 && least > 0.6 && mean > 0.9);

    // Uma esquina: vale a Rua com mais metros, qualquer que seja.
    for seed in SEEDS {
        let mut map = map(seed);
        for end in [Vec2::X * 60.0, Vec2::Y * 60.0] {
            let cells = stroke(&map, &[-end, end]);
            map.apply(Action::Draw(cells));
        }
        for (path, facing) in [
            ([(24.0, 3.5), (24.0, 6.0), (5.0, 6.0)], Vec2::NEG_Y),
            ([(3.5, 24.0), (6.0, 24.0), (6.0, 5.0)], Vec2::NEG_X),
        ] {
            let path = [&[(4.0, 4.0)][..], &path].concat();
            let path: Vec<Vec2> = path.into_iter().map(Vec2::from).collect();
            let cells = map.painted(&brush(&map, &path)).unwrap().1;
            let facade = map.facade(&cells).unwrap();
            assert!(
                facade.direction.dot(facing) > 0.8,
                "seed {seed}: {} em vez de {facing}",
                facade.direction
            );
        }
    }
}

#[test]
fn lote_fora_dos_limites_diz_o_motivo() {
    let map = Map::new(MapKnobs {
        hill_height: MAX_HILL,
        hill_size: 20.0,
        ..default()
    });
    let mut rng = Rng::new(1, 51);
    let knobs = LotKnobs {
        max_rise: 10.0,
        ..default()
    };
    let small = random_lot(&map, &mut rng, 1);
    let good = random_lot(&map, &mut rng, 6);
    let large = random_lot(&map, &mut rng, 41);
    assert_eq!(map.lot_problem(&knobs, &[]), None);
    assert_eq!(map.lot_problem(&knobs, &good), None);
    let problem = |cells: &[u32]| map.lot_problem(&knobs, cells).unwrap();
    assert_eq!(problem(&small), Problem::Small { cells: 1, min: 2 });
    assert_eq!(problem(&large), Problem::Large { cells: 41, max: 40 });
    let apart = [0, map.grid().cells.len() as u32 - 1];
    assert_eq!(problem(&apart), Problem::Split);
    let strict = LotKnobs {
        max_rise: 0.1,
        ..default()
    };
    let steep = map.lot_problem(&strict, &good).unwrap();
    assert!(matches!(steep, Problem::Steep { rise, .. } if rise > 0.1));
    // A fonte do jogo só tem ASCII.
    for problem in [steep, problem(&small), problem(&large), problem(&apart)] {
        assert!(problem.to_string().is_ascii());
    }

    let text = include_str!("../../../assets/config/lot.ron");
    assert_eq!(
        ron::from_str::<LotKnobs>(text).unwrap(),
        LotKnobs::default()
    );
    LotKnobs::default().validate().unwrap();
    for bad in [
        "(min_cells: 0)",
        "(max_cells: 1)",
        "(color: (2.0, 0.0, 0.0))",
    ] {
        let knobs: LotKnobs = ron::from_str(bad).unwrap();
        assert!(knobs.validate().is_err(), "{bad}");
    }
}
