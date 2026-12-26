use std::collections::HashSet;
use std::time::Duration;

use bevy::time::TimeUpdateStrategy;

use super::wind::{DEGREE, EAGER, SIDES};
use super::*;

const DT: f32 = 1.0 / 15.0;

/// Um canal reto de 80 × 12 casas com uma pedra no meio e uma folga seca em volta.
fn channel() -> Bed {
    let size = IVec2::new(82, 14);
    let mut bed = Bed {
        min: IVec2::new(-40, 20),
        size,
        level: 10,
        depth: vec![0; (size.x * size.y) as usize],
        along: vec![0.0; (size.x * size.y) as usize],
        length: 80.0,
    };
    for z in 1..13 {
        for x in 1..81 {
            let i = (x + size.x * z) as usize;
            bed.along[i] = x as f32 - 0.5;
            let rock = (x - 40).pow(2) + (z - 6).pow(2) < 6;
            bed.depth[i] = if rock { 0 } else { (z.min(13 - z) + 1) as u8 };
        }
    }
    bed
}

fn nature() -> Nature {
    let trees = (0..6).map(|i| (IVec3::new(i * 150 - 400, 3, 90 - i * 70), i as usize % 3));
    Nature::new(trees.collect(), Some(channel()))
}

/// Os quatro ventos, e um que sopra para outro lado, um depois do outro.
fn weather(tick: u32) -> Orders {
    let knobs = MotionKnobs {
        passage_seconds: 3.0,
        ..default()
    };
    let level = [
        WindLevel::Calm,
        WindLevel::Storm,
        WindLevel::Calm,
        WindLevel::Strong,
        WindLevel::Storm,
        WindLevel::Breeze,
    ][(tick / 100 % 6) as usize];
    let mut orders = Orders::new(&knobs, &Weather { level, speed: 1.0 });
    orders.wind.side = (tick / 250 % 4) as u8;
    orders
}

/// Onde fica, em relação ao pé, o voxel de altura `up` de um tufo; a mesma conta do shader.
fn tip(wind: &WindField, column: IVec2, eager: i32, up: i32) -> IVec2 {
    let blow = wind.at(column);
    SIDES[blow.side as usize] * blow.degree(eager).min(up)
}

fn one_cell(from: IVec3, to: IVec3) -> bool {
    (to - from).abs().element_sum() <= 1
}

#[test]
fn com_o_vento_mudando_nenhum_voxel_anda_mais_de_uma_casa_por_tick() {
    let nature = nature();
    let current = Current::new(nature.bed.clone().unwrap());
    let shares = [5, 9, 14];
    let mut state = State::new(&nature, Some(&current), weather(0).wind);
    let columns: Vec<IVec2> = (0..400)
        .map(|i| IVec2::new(i * 97 % 1280 - 640, i * 211 % 1280 - 640))
        .collect();
    let mut bent = [0; 3];
    let mut forces = [0; 4];
    for tick in 0..1500 {
        let old = state.clone();
        state.step(&nature, Some(&current), weather(tick));
        for &c in &columns {
            for eager in [0, 13, EAGER] {
                for up in 0..3 {
                    let (a, b) = (tip(&old.wind, c, eager, up), tip(&state.wind, c, eager, up));
                    assert!(
                        (a - b).abs().element_sum() <= 1,
                        "grama em {c}, tick {tick}"
                    );
                }
            }
            bent[state.wind.at(c).degree(13) as usize] += 1;
        }
        for ((a, b), (_, kind)) in old.trees.iter().zip(&state.trees).zip(&nature.trees) {
            assert!(a.force.abs_diff(b.force) <= 1);
            forces[b.force as usize] += 1;
            for leaf in &nature.models[*kind].leaves {
                let (a, b) = (leaf.position(a, &shares, 7), leaf.position(b, &shares, 7));
                assert!(one_cell(a, b), "folha de {a} a {b}, tick {tick}");
            }
        }
    }
    // O teste só vale se houve de tudo.
    assert!(bent.iter().all(|&n| n > 1000), "{bent:?}");
    assert!(forces.iter().all(|&n| n > 100), "{forces:?}");
}

#[test]
fn duas_folhas_nunca_dividem_a_casa() {
    for model in nature().models.iter() {
        let hops = model.leaves.iter().flat_map(|l| l.hops).flatten().count();
        println!(
            "{} folhas, {} saltos, {} parados",
            model.leaves.len(),
            hops,
            model.still.len()
        );
        // Quase toda folha solta se move com qualquer vento.
        assert!(model.leaves.len() > 3000 && hops * 10 > model.leaves.len() * 4 * 7);
        // Se todos os destinos de um lado são distintos e livres, qualquer mistura de folhas dentro
        // e fora do lugar também é.
        for side in 0..4 {
            let mut taken: HashSet<IVec3> = model.still.keys().copied().collect();
            for leaf in &model.leaves {
                assert!(taken.insert(leaf.home));
                if let Some(hop) = leaf.hops[side] {
                    assert!(one_cell(IVec3::ZERO, hop));
                    assert!(taken.insert(leaf.home + hop));
                }
            }
        }
        // Os blocos de longe seguem a mesma regra e são muito menos.
        println!("{} blocos", model.far_leaves.len());
        assert!(model.far_leaves.len() * 3 < model.leaves.len());
        for side in 0..4 {
            let mut taken = HashSet::new();
            for block in &model.far_leaves {
                assert!(taken.insert(block.home));
                assert!(block.hops[side].is_none_or(|hop| taken.insert(block.home + hop)));
            }
        }
        for p in model
            .still
            .keys()
            .chain(model.leaves.iter().map(|l| &l.home))
        {
            assert!(p.xz().abs().max_element() < REACH && (0..tree::HEIGHT).contains(&p.y));
        }
    }
}

#[test]
fn a_agua_anda_uma_casa_por_vez_e_nao_sai_do_leito() {
    let current = Current::new(channel());
    let mut river = River::new(&current);
    let width = current.bed.size.x as usize;
    let mut total = 0;
    for tick in 0..600 {
        let mut left = HashSet::new();
        river.advance(&current, tick, 0.5, |a, b| {
            let far = |a: usize, b: usize| a.abs_diff(b) <= 1;
            assert!(far(a % width, b % width) && far(a / width, b / width));
            assert!(current.bed.depth[b] > 0);
            assert!(!left.contains(&a), "o mesmo grão andou duas vezes");
            left.insert(b);
            total += 1;
        });
        let dry = |i: usize| current.bed.depth[i] == 0;
        assert!((0..river.grains.len()).all(|i| !dry(i) || river.grains[i] == 0));
    }
    assert!(total > 20_000, "{total}");
    // A água chega à foz e não entope.
    let grains = river.grains.iter().filter(|&&g| g != 0).count();
    assert!(grains * 10 < current.wet.len() * 9, "{grains}");
    let end = (width - 6..width - 2).any(|x| (1..13).any(|z| river.grains[x + width * z] != 0));
    assert!(end);
}

#[test]
fn o_mesmo_numero_de_ticks_da_o_mesmo_estado_em_qualquer_fps() {
    let nature = nature();
    let current = Current::new(nature.bed.clone().unwrap());
    let run = |fps: f32| {
        let mut state = State::new(&nature, Some(&current), weather(0).wind);
        let mut clock = Clock::default();
        while state.tick < 200 {
            clock.add(1.0 / fps, 15.0);
            while state.tick < 200 && clock.take() {
                let tick = state.tick;
                state.step(&nature, Some(&current), weather(tick));
            }
        }
        let leaves = MotionKnobs::default().leaves;
        let p = Picture::new(&state, &nature, Some(&current), &leaves, Vec3::ZERO);
        (p.wind, p.trees, p.grains, p.raised)
    };
    let slow = run(30.0);
    assert!(slow == run(240.0));
    assert!(slow.0.iter().any(|&v| v as i32 > DEGREE));
}

#[test]
fn um_quadro_lento_anda_no_maximo_dois_ticks_e_descarta_o_resto() {
    let ticks = |clock: &mut Clock| (0..100).take_while(|_| clock.take()).count();
    let mut clock = Clock::default();
    clock.add(5.0, 15.0);
    assert_eq!(ticks(&mut clock), 2);
    clock.add(0.01, 15.0);
    assert_eq!(ticks(&mut clock), 0);
    // Em ritmo normal, nada se perde.
    let total: usize = (0..600)
        .map(|_| {
            clock.add(1.0 / 60.0, 15.0);
            ticks(&mut clock)
        })
        .sum();
    assert!((149..=151).contains(&total), "{total}");
}

#[test]
fn as_folhas_chegam_a_placa_como_sao() {
    for model in nature().models.iter() {
        for leaf in &model.leaves {
            let [a, b] = leaf.pack();
            let home = IVec3::new(a as i32 & 127, a as i32 >> 14 & 63, a as i32 >> 7 & 127);
            assert_eq!(home - IVec3::new(64, 0, 64), leaf.home);
            assert_eq!(
                (b >> 16 & 15, b >> 20),
                (leaf.shy as u32, leaf.material as u32)
            );
            for side in 0..4 {
                let to = |s: usize| Some(IVec3::new(SIDES[s % 4].x, 0, SIDES[s % 4].y));
                let hop = match a >> (20 + side * 3) & 7 {
                    1 => to(side),
                    2 => Some(IVec3::NEG_Y),
                    3 => to(side + 1),
                    4 => to(side + 3),
                    _ => None,
                };
                assert_eq!(hop, leaf.hops[side]);
                assert_eq!(b >> (side * 4) & 15, leaf.waves[side] as u32);
            }
        }
    }
}

#[test]
fn o_shader_tem_as_mesmas_constantes() {
    let shader = include_str!("motion.wesl");
    for line in [
        format!("const VOXEL: f32 = {VOXEL:?};"),
        format!("const PATCH_WORDS: u32 = {PATCH_WORDS}u;"),
        format!("const MAP: i32 = {MAP};"),
        format!("const WIND_CELL: i32 = {};", wind::WIND_CELL),
        format!("const DEGREE: u32 = {DEGREE}u;"),
        format!("const KINDS: u32 = {KINDS}u;"),
        format!("const PHASES: u32 = {PHASES}u;"),
    ] {
        assert!(shader.contains(&line), "{line}");
    }
}

/// Um chão plano de grama com um muro, em pedaços de 32.
fn lawn() -> VoxelWorld {
    let mut world = VoxelWorld::new(32);
    for tz in -20..20 {
        for tx in -20..20 {
            let mut voxels = vec![0; 32 * 32 * 32];
            for i in 0..32 * 32 {
                let (x, z) = (i % 32, i / 32);
                voxels[x + 32 * 32 * z] = 1;
                if x == 9 {
                    (1..9).for_each(|y| voxels[x + 32 * (y + 32 * z)] = 6);
                }
            }
            world.set_chunk(IVec3::new(tx, 0, tz), voxels);
        }
    }
    world
}

#[test]
fn arquivo_de_knobs_igual_aos_padroes_e_valores_ruins_sao_recusados() {
    let text = include_str!("../../../../assets/config/motion.ron");
    let knobs: MotionKnobs = ron::from_str(text).unwrap();
    assert_eq!(knobs, MotionKnobs::default());
    assert_eq!(knobs.validate(), Ok(()));
    let bad = |change: fn(&mut MotionKnobs)| {
        let mut knobs = MotionKnobs::default();
        change(&mut knobs);
        assert!(knobs.validate().is_err(), "{knobs:?}");
    };
    bad(|k| k.water_speed = 1.5);
    bad(|k| k.ticks_per_second = f32::NAN);
    bad(|k| k.winds.storm.side = 4);
    bad(|k| k.winds.calm.size = 0.0);
    bad(|k| k.grass.height = 4);
    bad(|k| k.leaves.shares = [0.5, 0.4, 0.9]);
}

#[test]
fn a_grama_nasce_na_grama_e_nunca_entra_em_uma_parede() {
    let world = lawn();
    let patch = Patch::plant(&world, IVec2::new(10, 10), &GrassKnobs::default());
    assert!(patch.items.len() > 100);
    assert_eq!((patch.base, patch.top), (1, 1));
    assert_eq!(patch.below[RANKS] as usize, patch.items.len());
    assert!(patch.below.is_sorted());
    for word in &patch.items {
        let x = (word & 63) as i32;
        let wall = [9, 41].into_iter().map(|w: i32| (w - x).abs()).min();
        assert!(wall.unwrap() > BEND, "tufo em {x}");
    }
    // De longe sobra um voxel por tufo, o da ponta, na mesma ordem de sorteio.
    let tufts = patch.tufts();
    assert_eq!(tufts.below[RANKS] as usize, tufts.items.len());
    let feet = |p: &Patch| -> HashSet<u32> { p.items.iter().map(|w| w & 0xfff).collect() };
    assert_eq!(tufts.items.len(), feet(&patch).len());
    assert_eq!(feet(&tufts), feet(&patch));

    let same = Patch::plant(&world, IVec2::new(10, 10), &GrassKnobs::default());
    assert_eq!(patch, same);
}

/// Os sistemas do jogo, sem a placa: o vento e a água andam, e o mundo não sabe.
#[test]
fn o_movimento_nao_refaz_malhas_nem_luz() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            DT,
        )))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<ShaderBuffer>>()
        .init_resource::<Assets<VoxelMaterial>>()
        .init_resource::<Assets<MotionMaterial>>()
        .init_resource::<MotionKnobs>()
        .init_resource::<Weather>()
        .init_resource::<MotionSwitch>()
        .init_resource::<MotionStats>()
        .init_resource::<LodFocus>()
        .init_resource::<Uploads>()
        .insert_resource(nature());
    let voxel = VoxelMaterial {
        base: default(),
        extension: crate::VoxelExtension::new(&default()),
    };
    let voxel = app
        .world_mut()
        .resource_mut::<Assets<VoxelMaterial>>()
        .add(voxel);
    let mut world = lawn();
    world.dirty.clear();
    world.changed.clear();
    let before = world.fingerprint();
    app.insert_resource(VoxelMaterialHandle(voxel))
        .insert_resource(world)
        .add_systems(
            Update,
            (
                open.run_if(resource_exists_and_changed::<Nature>),
                (tick, plant, thin, show, follow_voxels)
                    .chain()
                    .run_if(resource_exists::<Motion>),
            )
                .chain(),
        );
    let ticks = |app: &App| app.world().resource::<MotionStats>().tick_ms.len();
    for _ in 0..5000 {
        app.update();
        if ticks(&app) >= 30 {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(ticks(&app) >= 30);
    let world = app.world().resource::<VoxelWorld>();
    assert!(world.dirty.is_empty() && world.changed.is_empty() && world.meshing.is_empty());
    assert_eq!(world.fingerprint(), before);
    let stats = app.world().resource::<MotionStats>();
    assert!(stats.grass > 10_000 && stats.leaves > 20_000 && stats.water > 900);
    assert!(app.world().resource::<Motion>().stale.is_empty());

    // Uma obra replanta só os canteiros que ela toca.
    let mut world = app.world_mut().resource_mut::<VoxelWorld>();
    world.set_chunk(IVec3::ZERO, vec![6; 32 * 32 * 32]);
    app.update();
    let tiles = 1 + app.world().resource::<Motion>().stale.len();
    assert_eq!(tiles, 4);
    for _ in 0..4 {
        app.update();
    }
    assert!(app.world().resource::<Motion>().stale.is_empty());
}
