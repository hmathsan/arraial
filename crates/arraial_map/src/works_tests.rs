use std::time::{Duration, Instant};

use super::*;
use crate::house_tests::town;
use crate::tests::stroke;

/// Uma Rua reta com casas dos dois lados, o mundo pronto e as obras paradas.
fn village(seed: u32) -> (Map, Works, VoxelWorld) {
    let mut map = Map::new(MapKnobs { seed, ..default() });
    let street = stroke(&map, &[Vec2::new(-30.0, 0.0), Vec2::new(30.0, 0.0)]);
    map.apply(Action::Draw(street.clone()));
    let mut lot = 0;
    for &cell in &street {
        for side in map.grid.neighbors[cell as usize].into_iter().flatten() {
            let free = |c: &u32| !map.is_street(*c) && map.lot_at(*c).is_none();
            let mut cells: Vec<u32> = map.grid.neighbors[side as usize]
                .into_iter()
                .flatten()
                .chain([side])
                .filter(free)
                .collect();
            cells.sort_unstable();
            if free(&side) && map.lot_problem(&LotKnobs::default(), &cells).is_none() {
                map.apply(Action::Build { lot, cells });
                lot += 1;
            }
        }
    }
    assert!(map.lots().len() >= 10, "{} Lotes", map.lots().len());
    let mut world = VoxelWorld::new(32);
    let mut works = Works::default();
    works.finish(&map, &HouseKnobs::default(), &mut world);
    assert!(works.idle());
    (map, works, world)
}

/// O mundo de um mapa, feito de uma vez.
fn whole(map: &Map) -> u64 {
    let mut world = VoxelWorld::new(32);
    Works::default().finish(map, &HouseKnobs::default(), &mut world);
    world.fingerprint()
}

/// Quadros de 1/60 s até as obras pararem; devolve quantos foram.
fn settle(works: &mut Works, world: &mut VoxelWorld) -> usize {
    let start = Instant::now();
    let mut frames = 0;
    while !works.idle() {
        works.step(&WorksKnobs::default(), Vec2::ZERO, 1.0 / 60.0, world);
        std::thread::sleep(Duration::from_millis(1));
        frames += 1;
        assert!(start.elapsed().as_secs() < 60, "as obras não terminam");
    }
    frames
}

/// Uma Rua que sai da principal, ao lado de alguns dos Lotes, sem tocar em nenhum.
fn branch(map: &Map) -> Vec<u32> {
    let free = |c: u32| map.lot_at(c).is_none() && !map.is_street(c);
    let beside = |c: u32| {
        let mut around = map.grid.neighbors[c as usize].into_iter().flatten();
        free(c) && around.any(|n| map.lot_at(n).is_some())
    };
    let start = (0..map.grid.cells.len() as u32)
        .filter(|&c| beside(c))
        .min_by(|&a, &b| {
            let far = |c| map.grid.center(c).length();
            far(a).total_cmp(&far(b))
        })
        .unwrap();
    let mut path = vec![start];
    while path.len() < 6 {
        let last = *path.last().unwrap() as usize;
        let mut around = map.grid.neighbors[last].into_iter().flatten();
        match around.find(|&n| beside(n) && !path.contains(&n)) {
            Some(next) => path.push(next),
            None => break,
        }
    }
    path
}

#[test]
fn aos_poucos_chega_ao_mesmo_mundo_e_desfazer_devolve_o_de_antes() {
    for seed in 0..3 {
        let (map, mut works, mut world) = village(seed);
        let before = world.fingerprint();
        let path = branch(&map);
        // O player arrasta: cada Célula nova chega antes de as obras da anterior terminarem.
        let mut goal = map.clone();
        for end in 1..=path.len() {
            let action = Action::Draw(path[..end].to_vec());
            goal = map.preview(&LotKnobs::default(), action).map;
            works.aim(&goal, &world);
            for _ in 0..end * 4 {
                works.step(&WorksKnobs::default(), Vec2::ZERO, 1.0 / 60.0, &mut world);
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        settle(&mut works, &mut world);
        let after = world.fingerprint();
        assert_ne!(after, before);
        assert_eq!(after, whole(&goal), "seed {seed}: aos poucos não é igual");

        // Esc: tudo volta. No meio da volta, muda de ideia duas vezes.
        for map in [&map, &goal, &map] {
            works.aim(map, &world);
            for _ in 0..12 {
                works.step(&WorksKnobs::default(), Vec2::ZERO, 1.0 / 60.0, &mut world);
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        settle(&mut works, &mut world);
        assert_eq!(world.fingerprint(), before, "seed {seed}: não voltou");
    }
}

/// Cor da moldura da porta.
fn trim(house: &House) -> u8 {
    let door = &house.openings[0];
    let mut column = house.column(door.column(0, 0)).iter();
    let at = |run: &&house::Run| (run.bottom..run.top).contains(&door.top);
    column.rfind(at).unwrap().material
}

#[test]
fn so_os_lotes_perto_da_mudanca_se_refazem_e_a_identidade_fica() {
    let knobs = HouseKnobs::default();
    let (mut kept, mut redone) = (0, 0);
    for seed in 0..4 {
        let (map, old) = town(seed, &knobs);
        let path = branch(&map);
        let new_map = map.preview(&LotKnobs::default(), Action::Draw(path.clone()));
        let new_map = new_map.map;
        let mut new = old.clone();
        new.update(&new_map, &knobs);
        // Onde o chão, a Rua ou a Malha mudaram.
        let ground = changed(&map.looks(), &new_map.looks());
        for (lot, house) in old.houses() {
            let now = new.house(lot).unwrap();
            // A cor da moldura e o estilo saem da seed do Lote, que a mudança não toca.
            assert_eq!(map.lots()[&lot].seed, new_map.lots()[&lot].seed);
            assert_eq!(trim(house), trim(now), "seed {seed}, Lote {lot}");
            // 12 m: o Lote, a casa vizinha com que ele pode geminar e a Rua entre eles.
            let (lo, hi) = house.area();
            let near = ground
                .iter()
                .any(|(a, b)| a.cmplt(hi + 120).all() && b.cmpgt(lo - 120).all());
            if near {
                redone += usize::from(house != now);
            } else {
                kept += 1;
                assert!(house == now, "seed {seed}, Lote {lot} mudou de longe");
            }
        }
    }
    println!("{kept} longe e iguais, {redone} refeitas");
    assert!(kept > 40 && redone > 4);
}

#[test]
fn durante_o_arraste_nenhuma_casa_se_refaz_antes_de_a_rua_parar() {
    let (map, mut works, mut world) = village(1);
    let path = branch(&map);
    let before: Vec<(u32, House)> = works
        .town()
        .houses()
        .map(|(lot, house)| (lot, house.clone()))
        .collect();
    let same = |works: &Works| {
        let kept = |(lot, house): &&(u32, House)| works.town().house(*lot) == Some(house);
        before.iter().filter(kept).count()
    };
    let mut goal = map.clone();
    for end in 1..=path.len() {
        let action = Action::Draw(path[..end].to_vec());
        goal = map.preview(&LotKnobs::default(), action).map;
        works.aim(&goal, &world);
        // 0,2 s por Célula. Espera o levantamento, que corre no relógio de verdade.
        while works.survey.is_some() {
            works.step(&WorksKnobs::default(), Vec2::ZERO, 0.0, &mut world);
            std::thread::sleep(Duration::from_millis(1));
        }
        for _ in 0..12 {
            works.step(&WorksKnobs::default(), Vec2::ZERO, 1.0 / 60.0, &mut world);
        }
        if end == 1 {
            assert!(!works.waiting.is_empty(), "nenhum Lote sente a Rua");
        }
    }
    // Quem não mudou desde a primeira Célula pode se refazer; quem mudou a cada uma, não.
    let during = before.len() - same(&works);
    settle(&mut works, &mut world);
    let after = before.len() - same(&works);
    println!("{during} refeitas no arraste, {after} depois");
    assert!(during < after);
    assert_eq!(world.fingerprint(), whole(&goal));
}

#[test]
fn casa_nova_sobe_de_baixo_para_cima_em_menos_de_um_segundo() {
    let (mut map, mut works, mut world) = village(1);
    // Sem casa colada, nada de um vizinho entra na conta.
    let alone = |h: &(u32, &House)| h.1.twins.is_empty();
    let lot = works.town().houses().find(alone).unwrap().0;
    let cells = map.lots()[&lot].cells.clone();
    map.apply(Action::Build { lot, cells: vec![] });
    works.aim(&map, &world);
    settle(&mut works, &mut world);
    map.apply(Action::Build { lot, cells });
    works.aim(&map, &world);
    // Até a casa ficar pronta em segundo plano, nada aparece.
    while works.town().house(lot).is_none() {
        works.step(&WorksKnobs::default(), Vec2::ZERO, 0.0, &mut world);
        std::thread::sleep(Duration::from_millis(1));
    }
    let house = works.town().house(lot).unwrap().clone();
    let plan = works.town().plan(lot).clone();
    let height = |world: &VoxelWorld| {
        let (lo, hi) = house.area();
        Raster::new(lo, hi)
            .points()
            .filter(|&p| plan.is_house(p))
            .flat_map(|p| house.column(p).iter().map(move |run| (p, run)))
            .filter(|(_, run)| run.material != 0 && !run.soft)
            .flat_map(|(p, run)| (run.bottom..run.top).map(move |y| (p, y)))
            .filter(|&(p, y)| y > house.floor + 2 && world.get(IVec3::new(p.x, y, p.y)) != 0)
            .map(|(_, y)| y)
            .max()
            .unwrap_or(house.floor)
    };
    let knobs = WorksKnobs {
        budget_ms: 1000.0,
        ..default()
    };
    let (mut last, mut heights, mut frames, mut risen) = (height(&world), 1, 0, 0);
    assert!(last < house.floor + 10);
    while !works.idle() {
        works.step(&knobs, Vec2::ZERO, 1.0 / 60.0, &mut world);
        // As pilhas são refeitas em segundo plano, no relógio de verdade.
        std::thread::sleep(Duration::from_millis(16));
        frames += 1;
        let now = height(&world);
        assert!(now >= last && now - last <= 10, "{last} para {now}");
        if now > last {
            (heights, risen) = (heights + 1, frames);
        }
        last = now;
    }
    // As vizinhas podem se ajustar depois; aqui conta só a casa nova.
    println!("{heights} alturas em {risen} quadros");
    assert!(heights > 8 && risen < 60);
    assert_eq!(world.fingerprint(), whole(&map));
}

#[test]
fn rua_sobre_lote_e_recusada_ate_ele_sair() {
    let (mut map, ..) = village(2);
    let knobs = LotKnobs::default();
    let (&lot, cells) = map
        .lots()
        .iter()
        .map(|(l, lot)| (l, lot.cells.clone()))
        .next()
        .unwrap();
    let old = map.clone();
    let crossing = Action::Draw(cells.clone());
    let refused = map.preview(&knobs, crossing.clone());
    assert_eq!(refused.problem, Some((Problem::Occupied, vec![lot])));
    assert_eq!(refused.map, old);
    assert!(map.apply(crossing.clone()).is_empty());
    assert_eq!(map, old);

    map.apply(Action::Build { lot, cells: vec![] });
    let allowed = map.preview(&knobs, crossing);
    assert!(!matches!(allowed.problem, Some((Problem::Occupied, _))));
    assert!(allowed.map.is_street(cells[0]));
}

#[test]
fn rua_que_deixaria_um_lote_inclinado_demais_e_recusada() {
    let mut found = 0;
    for seed in 0..40 {
        let map = Map::new(MapKnobs {
            seed,
            hill_height: 6.0,
            hill_size: 12.0,
            ..default()
        });
        let path = stroke(&map, &[Vec2::new(-20.0, 3.0), Vec2::new(20.0, 3.0)]);
        // Um Lote junto da Rua, no limite do desnível que ele tem hoje.
        let beside = path
            .iter()
            .flat_map(|&c| map.grid.neighbors[c as usize])
            .flatten()
            .find(|c| !path.contains(c))
            .unwrap();
        let mut map = map;
        map.apply(Action::Build {
            lot: 0,
            cells: vec![beside],
        });
        let strict = LotKnobs {
            min_cells: 1,
            max_rise: 0.0,
            ..default()
        };
        let Some(Problem::Steep { rise, .. }) = map.lot_problem(&strict, &[beside]) else {
            continue;
        };
        let knobs = LotKnobs {
            min_cells: 1,
            max_rise: rise + 0.01,
            ..default()
        };
        let outcome = map.preview(&knobs, Action::Draw(path));
        let after = outcome.map.lot_problem(&knobs, &[beside]);
        assert_eq!(outcome.problem.is_some(), after.is_some(), "seed {seed}");
        if let Some((problem, lots)) = outcome.problem {
            assert!(matches!(problem, Problem::Tilted { .. }) && lots == [0]);
            found += 1;
        }
    }
    println!("{found} recusas em 40 mapas");
    assert!(found > 5);
}

#[test]
fn knobs_do_arquivo_sao_os_padroes_e_os_invalidos_sao_recusados() {
    let text = include_str!("../../../assets/config/works.ron");
    let knobs: WorksKnobs = ron::from_str(text).unwrap();
    assert_eq!(knobs, WorksKnobs::default());
    knobs.validate().unwrap();
    for bad in [
        "(rise_seconds: 0.0)",
        "(steps_per_second: NaN)",
        "(settle_seconds: -1.0)",
        "(houses_per_frame: 0)",
        "(houses_at_once: 0)",
        "(budget_ms: 0.0)",
    ] {
        let knobs: WorksKnobs = ron::from_str(bad).unwrap();
        assert!(knobs.validate().is_err(), "{bad}");
    }
}

/// Custo de cada parte, para o Result da spec: rodar em release, com `--ignored --nocapture`.
#[test]
#[ignore = "medição"]
fn tempo_das_obras() {
    let (map, mut works, mut world) = village(1);
    let ms = |start: Instant| start.elapsed().as_secs_f32() * 1000.0;
    let long = stroke(
        &Map::new(map.knobs.clone()),
        &[Vec2::new(-60.0, 40.0), Vec2::new(60.0, 40.0)],
    );
    for (name, path) in [("Rua ao lado", branch(&map)), ("Rua longa", long)] {
        let start = Instant::now();
        let goal = map.preview(&LotKnobs::default(), Action::Draw(path)).map;
        println!("{name}: prévia {:.2} ms", ms(start));
        let start = Instant::now();
        works.aim(&goal, &world);
        println!("  pedir {:.2} ms, {} pilhas", ms(start), works.stale.len());
        let mut times = Vec::new();
        while !works.idle() {
            let start = Instant::now();
            works.step(&WorksKnobs::default(), Vec2::ZERO, 1.0 / 60.0, &mut world);
            times.push(ms(start));
            std::thread::sleep(Duration::from_millis(12));
        }
        times.sort_by(f32::total_cmp);
        println!(
            "  {} quadros: mediana {:.2} ms, máximo {:.2} ms",
            times.len(),
            times[times.len() / 2],
            times.last().unwrap()
        );
    }
}
