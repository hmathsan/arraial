use std::collections::BTreeSet;

use super::*;
use crate::noise::Rng;
use crate::tests::{SEEDS, random_lot, random_stroke};

/// Um mapa com Ruas e Lotes aleatórios, muitos deles vizinhos na mesma Rua.
fn town(seed: u32, knobs: &HouseKnobs) -> (Map, Town) {
    let mut map = Map::new(MapKnobs { seed, ..default() });
    let mut rng = Rng::new(seed, 81);
    for _ in 0..3 {
        let cells = random_stroke(&map, &mut rng);
        map.apply(Action::Draw(cells));
    }
    let limits = LotKnobs::default();
    let sizes = [2, 2, 3, 4, 5, 6, 8, 12, 20, 40];
    let mut lot = 0;
    for i in 0..60 {
        let cells = if i % 3 == 0 {
            random_lot(&map, &mut rng, sizes[i / 3 % sizes.len()])
        } else {
            // Uma Célula na beira da Rua e as vizinhas dela.
            let free = |c: u32| !map.is_street(c) && map.lot_at(c).is_none();
            let edge: Vec<u32> = (0..map.grid.cells.len() as u32)
                .filter(|&c| free(c))
                .filter(|&c| {
                    let mut around = map.grid.neighbors[c as usize].into_iter().flatten();
                    around.any(|n| map.is_street(n))
                })
                .collect();
            let start = edge[(rng.unit() * edge.len() as f32) as usize];
            let around = map.grid.neighbors[start as usize].into_iter().flatten();
            let mut cells: Vec<u32> = around.filter(|&c| free(c)).chain([start]).collect();
            cells.sort_unstable();
            cells
        };
        if map.lot_problem(&limits, &cells).is_none() {
            map.apply(Action::Build { lot, cells });
            lot += 1;
        }
    }
    let mut town = Town::default();
    town.update(&map, knobs);
    (map, town)
}

fn world(map: &Map, town: &Town) -> VoxelWorld {
    let mut world = VoxelWorld::new(32);
    map.voxelize_all(town, &mut world);
    world
}

/// Confere uma casa pelos voxels que chegaram ao mundo.
fn check(map: &Map, town: &Town, world: &VoxelWorld, id: u32, context: &str) {
    let house = town.house(id).unwrap();
    let plan = town.plan(id);
    let at = |p: IVec2, y: i32| world.get(IVec3::new(p.x, y, p.y));
    let (lo, hi) = house.area();
    let raster = Raster::new(lo, hi);
    let owner: Vec<Option<u32>> = map
        .cells_in(raster)
        .into_iter()
        .map(|c| c.and_then(|c| map.lot_at(c)))
        .collect();
    let ground: Vec<i32> = map.columns(raster).into_iter().map(|c| c.0).collect();
    let is_house = |p: IVec2| plan.is_house(p);
    let elsewhere = |p: IVec2| {
        town.houses()
            .any(|(l, _)| l != id && town.plan(l).is_house(p))
    };
    let on_map = |p: IVec2| p.cmpge(IVec2::splat(-MAP)).all() && p.cmplt(IVec2::splat(MAP)).all();

    // Nada sai do Lote além do beiral, e o beiral não passa da medida dele.
    let overhang = HouseKnobs::default().overhang / VOXEL;
    let covered: Vec<bool> = raster.points().map(is_house).collect();
    let reach = raster.distance(|i| covered[i]);
    for (i, p) in raster.points().enumerate() {
        for run in house.column(p) {
            let own = owner[i] == Some(id);
            assert!(
                own || run.soft && reach[i] <= overhang + 0.01,
                "{context}: fora em {p}"
            );
            assert!(run.top <= house::CEILING, "{context}: alto demais");
        }
    }

    // O telhado cobre toda a planta: olhando de cima, só telha.
    for p in raster.points().filter(|&p| is_house(p) && on_map(p)) {
        let top = (0..house.top).rev().find(|&y| at(p, y) != 0).unwrap();
        assert!(
            [TILE, TILE_DARK].contains(&at(p, top)),
            "{context}: sem telha em {p}"
        );
        assert!(top >= house.floor + 20, "{context}: telhado baixo em {p}");
    }

    // Todo vão está inteiro: moldura em volta, reta, e espaço livre em frente.
    assert_eq!(house.openings[0].kind, OpeningKind::Door, "{context}");
    let mut used = BTreeSet::new();
    for o in &house.openings {
        let window = o.kind == OpeningKind::Window;
        let trim = at(o.column(0, 0), o.top);
        assert!((10..14).contains(&trim), "{context}: moldura {trim}");
        for k in 0..o.width {
            let column = o.column(0, k);
            assert!(
                used.insert(column.to_array()),
                "{context}: vãos sobrepostos"
            );
            assert!(is_house(column) && !elsewhere(column), "{context}");
            assert_eq!(at(column, o.top), trim, "{context}: verga");
            if window {
                assert_eq!(at(column, o.bottom - 1), trim, "{context}: peitoril");
            }
            for y in o.bottom + 1..o.top - 1 {
                let voxel = at(column, y);
                if k == 0 || k == o.width - 1 {
                    assert_eq!(voxel, trim, "{context}: ombreira");
                } else if window {
                    assert_eq!(voxel, 0, "{context}: vão");
                    assert_ne!(at(o.column(1, k), y), 0, "{context}: folha");
                }
                for ahead in 1..=6 {
                    let p = o.column(-ahead, k);
                    // Em frente à porta o chão pode subir um pouco, como na Rua.
                    if on_map(p) && (window || y > o.bottom + 1 + ahead / 2) {
                        assert_eq!(at(p, y), 0, "{context}: {:?} tapado em {p}, {y}", o.kind);
                    }
                }
            }
            // Nenhuma janela na parede dividida.
            for ahead in 1..=6 {
                assert!(
                    !elsewhere(o.column(-ahead, k)),
                    "{context}: vão para o vizinho"
                );
            }
        }
        if window {
            continue;
        }
        // Da frente até a folha: degraus de um voxel e altura para passar.
        let middle = o.width / 2 - 1;
        let front = raster
            .index(o.column(-1, middle))
            .map(|i| ground[i])
            .unwrap();
        let mut foot = front;
        for depth in 0..=2 * (house.floor - o.bottom).abs() {
            let p = o.column(depth, middle);
            let y = (foot - 5..=foot + 5)
                .rev()
                .find(|&y| at(p, y) != 0)
                .unwrap()
                + 1;
            assert!(
                (y - foot).abs() <= if depth == 0 { 4 } else { 1 },
                "{context}: degrau"
            );
            assert!((y..y + 15).all(|y| at(p, y) == 0), "{context}: porta baixa");
            foot = y;
        }
        assert_eq!(foot, house.floor, "{context}: a porta não chega ao piso");
    }

    // Todo Quintal tem por onde entrar, e nenhum prop atravessa parede.
    let walled = house.walled;
    let doors = house
        .openings
        .iter()
        .filter(|o| o.kind == OpeningKind::Door)
        .count();
    let access = house.gate.is_some() || doors > 1;
    assert!(access || !walled, "{context}: Quintal fechado");
    for placed in &house.props {
        let size = placed.prop.size;
        for z in 0..size.z {
            for y in 0..size.y {
                for x in 0..size.x {
                    let local = IVec3::new(x, y, z);
                    let m = placed.prop.get(local);
                    if m != 0 {
                        let p = placed.min + local;
                        assert!(plan.is_yard(p.xz()), "{context}: prop fora do Quintal");
                        assert_eq!(
                            at(p.xz(), p.y),
                            m,
                            "{context}: {} cortado",
                            placed.prop.name
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn casas_em_lotes_aleatorios_saem_inteiras() {
    check_maps(0..16);
}

/// Cerca de 5.700 casas, em alguns minutos: vale rodar ao mexer no gerador.
#[test]
#[ignore = "demorado"]
fn casas_em_cem_mapas_saem_inteiras() {
    check_maps(SEEDS);
}

fn check_maps(seeds: std::ops::Range<u32>) {
    let knobs = HouseKnobs::default();
    let (mut houses, mut windows, mut twins, mut bare, mut yards) = (0, 0, 0, 0, 0);
    std::thread::scope(|scope| {
        let parts: Vec<_> = (0..4)
            .map(|part| {
                let (knobs, seeds) = (&knobs, seeds.clone());
                scope.spawn(move || {
                    let mut sum = [0usize; 5];
                    for seed in seeds.filter(|s| s % 4 == part) {
                        let (map, town) = town(seed, knobs);
                        let world = world(&map, &town);
                        for (id, house) in town.houses() {
                            check(&map, &town, &world, id, &format!("seed {seed}, Lote {id}"));
                            sum[0] += 1;
                            sum[1] += house.openings.len() - 1;
                            sum[2] += usize::from(!house.twins.is_empty());
                            sum[3] += usize::from(house.openings.len() == 1);
                            sum[4] += usize::from(town.plan(id).has_yard());
                            for &twin in &house.twins {
                                assert!(town.house(twin).unwrap().twins.contains(&id));
                            }
                        }
                    }
                    sum
                })
            })
            .collect();
        for part in parts {
            let sum = part.join().unwrap();
            houses += sum[0];
            windows += sum[1];
            twins += sum[2];
            bare += sum[3];
            yards += sum[4];
        }
    });
    println!(
        "{houses} casas, {windows} outros vãos, {twins} geminadas, {bare} só com a porta, \
         {yards} com Quintal"
    );
    let maps = seeds.len();
    assert!(houses > 20 * maps && windows > houses * 4 && twins > maps && yards > maps);
    assert!(bare * 50 < houses);
}

#[test]
fn mesma_descricao_gera_os_mesmos_voxels() {
    let knobs = HouseKnobs::default();
    for seed in 0..2 {
        let (map, built) = town(seed, &knobs);
        let print = world(&map, &built).fingerprint();
        let again = Map::replay(map.knobs().clone(), map.actions());
        assert_eq!(again, map);
        // Ação por ação, só com as áreas que cada uma muda.
        let mut growing = Map::new(map.knobs().clone());
        let mut town = Town::default();
        let mut world = world(&growing, &town);
        let empty = world.fingerprint();
        for action in map.actions() {
            let mut areas = growing.apply(action.clone());
            areas.extend(town.update(&growing, &knobs));
            growing.voxelize(&town, &mut world, &areas);
        }
        assert_eq!(world.fingerprint(), print, "seed {seed}");

        // Outra versão muda a casa; remover tudo devolve o terreno.
        let lot = *map.lots().keys().next().unwrap();
        let mut apply = |action| {
            let mut areas = growing.apply(action);
            areas.extend(town.update(&growing, &knobs));
            growing.voxelize(&town, &mut world, &areas);
            world.fingerprint()
        };
        assert_ne!(apply(Action::Vary(lot)), print);
        for &lot in map.lots().keys() {
            apply(Action::Build { lot, cells: vec![] });
        }
        let streets: Vec<u32> = (0..map.grid.cells.len() as u32)
            .filter(|&c| map.is_street(c))
            .collect();
        // Sem relevo erguido por Ruas, sobra só o chão de antes.
        assert_eq!(apply(Action::Erase(streets)), empty, "seed {seed}");
    }
}

#[test]
fn knobs_do_arquivo_sao_os_padroes_e_os_invalidos_sao_recusados() {
    let text = include_str!("../../../assets/config/house.ron");
    let knobs: HouseKnobs = ron::from_str(text).unwrap();
    assert_eq!(knobs, HouseKnobs::default());
    knobs.validate().unwrap();
    for bad in [
        "(wall_height: 1.0)",
        "(door: (1.3, 2.9))",
        "(area: (90.0, 40.0))",
        "(trims: [])",
        "(trims: [(10, 0.0)])",
    ] {
        let knobs: HouseKnobs = ron::from_str(bad).unwrap();
        assert!(knobs.validate().is_err(), "{bad}");
    }
}

/// Tempo de geração, para o Result da spec: `cargo test --release -p arraial_map tempo -- --ignored --nocapture`.
#[test]
#[ignore = "medição"]
fn tempo_de_geracao() {
    let knobs = HouseKnobs::default();
    let mut times = Vec::new();
    for seed in 0..10 {
        let (map, town) = town(seed, &knobs);
        for (id, _) in town.houses() {
            let mut one = Town::default();
            // Só este Lote, em um mapa com as mesmas Ruas.
            let mut alone = map.clone();
            for &other in map.lots().keys().filter(|&&l| l != id) {
                alone.apply(Action::Build {
                    lot: other,
                    cells: vec![],
                });
            }
            let start = std::time::Instant::now();
            one.update(&alone, &knobs);
            times.push(start.elapsed().as_secs_f32() * 1000.0);
        }
    }
    times.sort_by(f32::total_cmp);
    let at = |q: f32| times[((times.len() - 1) as f32 * q) as usize];
    println!(
        "{} casas: mediana {:.1} ms, p95 {:.1} ms, máximo {:.1} ms",
        times.len(),
        at(0.5),
        at(0.95),
        at(1.0)
    );
}
