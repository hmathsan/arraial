use super::*;

const N: i32 = 32;

fn area(quads: &[Quad]) -> i32 {
    quads.iter().map(|q| q.size.x * q.size.y).sum()
}

fn block(size: u32, f: impl Fn(IVec3) -> u8) -> Volume {
    let mut vol = Volume::new(UVec3::splat(size));
    for i in 0..(size * size * size) as i32 {
        let s = size as i32;
        let p = IVec3::new(i % s, i / s % s, i / s / s);
        vol.set(p, f(p));
    }
    vol
}

fn filled(n: i32, f: impl Fn(IVec3) -> u8) -> Vec<u8> {
    (0..n * n * n)
        .map(|i| f(IVec3::new(i % n, i / n % n, i / n / n)))
        .collect()
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<Assets<Mesh>>()
        .init_resource::<VoxelMaterialHandle>();
    add_core(&mut app);
    app
}

fn drain(app: &mut App) {
    loop {
        app.update();
        if app.world().resource::<VoxelStats>().pending_chunks == 0 {
            return;
        }
    }
}

fn entities(app: &App) -> HashMap<IVec3, Option<Entity>> {
    let world = app.world().resource::<VoxelWorld>();
    world.chunks.iter().map(|(&c, k)| (c, k.entity)).collect()
}

#[test]
fn area_exposta_de_um_volume_conhecido() {
    // Bloco 3x3x3 mais um voxel em cima: 54 faces do bloco - 1 coberta + 5 do voxel.
    let vol = block(5, |p| {
        let cube = p.cmplt(IVec3::splat(3)).all();
        u8::from(cube || p == IVec3::new(1, 3, 1))
    });
    assert_eq!(area(&mesh_volume(&vol, 0, 0)), 58);
}

#[test]
fn nenhuma_face_entre_dois_solidos() {
    let vol = block(4, |p| 1 + (p.x % 2) as u8);
    let quads = mesh_volume(&vol, 0, 0);
    // Materiais diferentes encostados: só a casca de 4x4x4.
    assert_eq!(area(&quads), 6 * 16);
}

#[test]
fn nenhuma_face_entre_dois_solidos_na_borda_de_pedacos() {
    let mut world = VoxelWorld::new(N as u32);
    world.set_chunk(IVec3::ZERO, filled(N, |_| 6));
    world.set_chunk(IVec3::X, filled(N, |_| 6));
    for level in 0..3 {
        let quads = world.quads(IVec3::ZERO, level);
        assert!(quads.iter().all(|q| q.dir != 0), "nível {level}");
        assert_eq!(area(&quads), 5 * N * N);
    }
}

#[test]
fn fusao_de_8_voxels_usa_a_cor_da_superficie_visivel() {
    // Terra em maioria (5), grama (3) só na superfície de cima.
    let vol = block(2, |p| {
        if p.y == 1 && p != IVec3::new(1, 1, 1) {
            1
        } else {
            5
        }
    });
    let quads = mesh_volume(&vol, 0, 1);
    assert_eq!(quads.len(), 6);
    let material = |dir| quads.iter().find(|q| q.dir == dir).unwrap().material;
    assert_eq!(material(2), 1, "de cima se vê grama");
    assert_eq!(material(3), 5, "de baixo se vê terra");
}

#[test]
fn parede_fina_e_telhado_nao_somem_nem_furam_a_40cm() {
    // Parede de 20 cm em diagonal e laje de 1 voxel: a projeção continua inteira.
    let vol = block(16, |p| u8::from((p.x - p.z).abs() <= 1 || p.y == 9));
    let quads = mesh_volume(&vol, 0, 2);
    let top: i32 = area(
        &quads
            .iter()
            .filter(|q| q.dir == 2)
            .copied()
            .collect::<Vec<_>>(),
    );
    assert_eq!(top, 16 * 16, "laje sem buraco");
    let fine = mesh_volume(&vol, 0, 0);
    assert!(fine.len() > quads.len());
    for x in 0..16 {
        let covered = quads.iter().any(|q| {
            // Faces +-Z da parede cobrem cada coluna x.
            q.dir / 2 == 2
                && q.min.y == 0
                && (q.min.y..q.min.y + q.size.y).contains(&0)
                && (q.min.x..q.min.x + q.size.x).contains(&x)
        });
        assert!(covered, "coluna {x}");
    }
}

#[test]
fn mesmo_volume_gera_malha_identica() {
    let bytes = || {
        let vol = block(16, |p| ((p.x * 7 + p.y * 3 + p.z) % 5) as u8);
        let mesh = build_mesh(&mesh_volume(&vol, 0, 1), IVec3::splat(-32), 2, Vec3::ZERO);
        let index: Vec<usize> = mesh.indices().unwrap().iter().collect();
        (mesh.create_packed_vertex_buffer_data(), index)
    };
    assert_eq!(bytes(), bytes());
    let scene = TestScene::default();
    let house = &scene.houses[0];
    let coord = house.bounds().0.div_euclid(IVec3::splat(N));
    assert_eq!(scene.chunk(coord, N), TestScene::default().chunk(coord, N));
}

#[test]
fn alterar_uma_casa_refaz_so_os_pedacos_que_ela_toca() {
    let mut app = app();
    // Só uma faixa pequena do mapa interessa: gera em volta da casa antiga e da nova.
    let mut scene = TestScene::default();
    let mut world = VoxelWorld::new(N as u32);
    scene.generate(&mut world);
    let before: HashMap<IVec3, Vec<u8>> = world
        .chunks
        .iter()
        .map(|(&c, k)| (c, k.voxels.clone()))
        .collect();
    app.insert_resource(world);
    let mut knobs = app.world_mut().resource_mut::<VoxelKnobs>();
    (knobs.remesh_per_frame, knobs.remesh_ms) = (4096, f32::MAX);
    drain(&mut app);
    let meshed = entities(&app);

    let mut house = scene.houses[0];
    house.height += 0.7;
    let mut world = app.world_mut().resource_mut::<VoxelWorld>();
    scene.set_house(0, house, &mut world);

    // Esperado, calculado por fora: pedaços com voxels diferentes e vizinhos cuja face encostada
    // mudou.
    let zeros = vec![0; (N * N * N) as usize];
    let mut expected = HashSet::new();
    for (&c, chunk) in &world.chunks {
        let old = before.get(&c).unwrap_or(&zeros);
        for i in 0..old.len() {
            if old[i] == chunk.voxels[i] {
                continue;
            }
            expected.insert(c);
            let i = i as i32;
            let p = IVec3::new(i % N, i / N % N, i / N / N);
            for dir in DIRS {
                let out = (p + dir).div_euclid(IVec3::splat(N));
                if out != IVec3::ZERO && world.chunks.contains_key(&(c + out)) {
                    expected.insert(c + out);
                }
            }
        }
    }
    assert!(
        !expected.is_empty() && expected.len() < 40,
        "{}",
        expected.len()
    );
    assert_eq!(world.dirty, expected);

    drain(&mut app);
    for (c, entity) in entities(&app) {
        if !expected.contains(&c) {
            assert_eq!(meshed.get(&c), Some(&entity), "{c} foi refeito à toa");
        }
    }
}

#[test]
fn sem_fresta_na_borda_entre_niveis_diferentes() {
    // Terreno irregular atravessando a borda x = N; qualquer par de níveis tem de fechar.
    let height = |x: i32, z: i32| 5 + (x * 5 + z * 3).rem_euclid(11) - x.rem_euclid(3);
    let mut world = VoxelWorld::new(N as u32);
    for c in [IVec3::ZERO, IVec3::X] {
        world.set_chunk(c, filled(N, |p| u8::from(p.y < height(c.x * N + p.x, p.z))));
    }
    // Voxels do nível `level`: o cubo é sólido se qualquer filho for.
    let coarse = |x: i32, y: i32, z: i32, level: u8| {
        let f = 1 << level;
        let base = IVec3::new(x, y, z) / f * f;
        (0..f).any(|i| (0..f).any(|k| base.y < height(base.x + i, base.z + k)))
    };
    for a in 0..3u8 {
        for b in 0..3u8 {
            let qa = world.quads(IVec3::ZERO, a);
            let qb = world.quads(IVec3::X, b);
            for y in 0..N {
                for z in 0..N {
                    let left = coarse(N - 1, y, z, a);
                    let right = coarse(N, y, z, b);
                    let face = |quads: &[Quad], dir: u8| {
                        quads.iter().any(|q| {
                            let f = 1 << if dir == 0 { a } else { b };
                            let x = if dir == 0 { N - f } else { 0 };
                            q.dir == dir
                                && q.min.x == x
                                && (q.min.y..q.min.y + q.size.x).contains(&y)
                                && (q.min.z..q.min.z + q.size.y).contains(&z)
                        })
                    };
                    // Onde só um lado é sólido, o plano precisa estar tampado.
                    if left != right {
                        assert!(
                            face(&qa, 0) || face(&qb, 1),
                            "fresta em y={y} z={z}, níveis {a}/{b}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn sem_oscilacao_com_a_camera_parada_no_limite() {
    let knobs = VoxelKnobs::default();
    let [near, far] = knobs.lod_distances;
    for (threshold, start) in [(near, 0), (near, 1), (far, 1), (far, 2)] {
        for jitter in [-2.9, -0.001, 0.0, 0.001, 2.9] {
            assert_eq!(knobs.level(Some(start), threshold + jitter), start);
        }
    }
    assert_eq!(knobs.level(Some(0), far + 10.0), 2);
    assert_eq!(knobs.level(Some(2), 0.0), 0);

    let mut app = app();
    let mut world = VoxelWorld::new(N as u32);
    world.set_chunk(IVec3::ZERO, filled(N, |_| 1));
    app.insert_resource(world);
    // Exatamente no limite, medido do pedaço (x de 0 a 3,2 m).
    app.insert_resource(LodFocus(Vec3::new(3.2 + near, 1.0, 1.0)));
    drain(&mut app);
    let entity = entities(&app);
    for i in 0..20 {
        let jitter = if i % 2 == 0 { 0.5 } else { -0.5 };
        app.insert_resource(LodFocus(Vec3::new(3.2 + near + jitter, 1.0, 1.0)));
        app.update();
        assert_eq!(app.world().resource::<VoxelStats>().pending_chunks, 0);
    }
    assert_eq!(entities(&app), entity);
}

#[test]
fn orcamento_por_quadro_e_respeitado() {
    let mut app = app();
    let mut world = VoxelWorld::new(N as u32);
    world.set_chunk(IVec3::new(0, 2, 0), filled(N, |_| 1));
    app.insert_resource(world);
    // Só depois de a cidade aparecer pela primeira vez.
    app.update();
    app.update();
    let mut world = app.world_mut().resource_mut::<VoxelWorld>();
    for x in 0..10 {
        world.set_chunk(IVec3::new(x * 2, 0, 0), filled(N, |_| 1));
    }
    let mut knobs = app.world_mut().resource_mut::<VoxelKnobs>();
    knobs.remesh_per_frame = 3;
    let mut pending = 10;
    while pending > 0 {
        app.update();
        let stats = *app.world().resource::<VoxelStats>();
        // As malhas vêm de segundo plano: um quadro pode não receber nenhuma.
        assert!((pending.max(3) - 3..=pending).contains(&stats.pending_chunks));
        pending = stats.pending_chunks;
        assert_eq!(stats.faces, (11 - pending) * 6);
        assert_eq!(stats.mesh_bytes, stats.faces * (4 * 24 + 6 * 2));
    }
}

#[test]
fn knobs_ruins_nao_quebram() {
    let bad = VoxelKnobs {
        chunk_size: 7,
        lod_distances: [f32::NAN, -1.0],
        hysteresis: f32::INFINITY,
        remesh_per_frame: 0,
        remesh_ms: f32::NAN,
        materials: Vec::new(),
    }
    .sanitized();
    assert_eq!(bad.chunk_size, 8);
    assert_eq!(bad.remesh_per_frame, 1);
    assert!(bad.remesh_ms.is_finite());
    assert!(bad.lod_distances[1] >= bad.lod_distances[0]);
    VoxelExtension::new(&bad);
    let big = VoxelKnobs {
        chunk_size: 1000,
        ..default()
    };
    assert_eq!(big.sanitized().chunk_size, 64);
}

#[test]
fn arquivo_de_knobs_igual_aos_padroes() {
    let text = include_str!("../../../assets/config/voxel.ron");
    let knobs: VoxelKnobs = ron::from_str(text).unwrap();
    assert_eq!(knobs, VoxelKnobs::default());
}

#[test]
#[ignore = "relatório: cargo test -p arraial_voxel --release -- --ignored --nocapture"]
fn relatorio_da_cena_de_teste() {
    use std::time::Instant;
    let scene = TestScene::default();
    let start = Instant::now();
    let mut world = VoxelWorld::new(N as u32);
    scene.generate(&mut world);
    println!(
        "casas: {}, pedaços: {}, geração: {:?}",
        scene.houses.len(),
        world.chunks.len(),
        start.elapsed()
    );
    for level in 0..3u8 {
        let start = Instant::now();
        let (mut faces, mut bytes, mut meshes) = (0, 0, 0);
        for &c in world.chunks.keys() {
            let quads = world.quads(c, level);
            if quads.is_empty() {
                continue;
            }
            faces += quads.len();
            meshes += 1;
            bytes += mesh_bytes(&build_mesh(&quads, c * N, 1 << level, Vec3::ZERO));
        }
        println!(
            "LOD {} cm: {faces} faces, {meshes} malhas, {:.1} MiB, {:?} em uma thread",
            10 << level,
            bytes as f64 / 1048576.0,
            start.elapsed()
        );
    }
    // Como o jogo vê: níveis por distância, a partir de três posições de câmera.
    for (name, focus) in [
        ("perto", Vec3::new(8.0, 9.0, 18.0)),
        ("média", Vec3::new(0.0, 35.0, 50.0)),
        ("longe", Vec3::new(0.0, 80.0, 110.0)),
    ] {
        let knobs = VoxelKnobs::default();
        let size = N as f32 * VOXEL;
        let mut faces = 0;
        for &c in world.chunks.keys() {
            let min = c.as_vec3() * size;
            let distance = focus.distance(focus.clamp(min, min + size));
            faces += world.quads(c, knobs.level(None, distance)).len();
        }
        println!(
            "câmera {name}: {faces} faces, {:.1} MiB",
            faces as f64 * 108.0 / 1048576.0
        );
    }
}

#[test]
fn mudar_knobs_com_o_jogo_aberto_tem_efeito() {
    let mut app = app();
    app.insert_resource(Assets::<VoxelMaterial>::default());
    let material = app
        .world_mut()
        .resource_mut::<Assets<VoxelMaterial>>()
        .add(VoxelMaterial {
            base: StandardMaterial::default(),
            extension: VoxelExtension::new(&VoxelKnobs::default()),
        });
    app.insert_resource(VoxelMaterialHandle(material.clone()));
    let scene = TestScene::default();
    let mut world = VoxelWorld::new(N as u32);
    scene.generate(&mut world);
    app.insert_resource(scene).insert_resource(world);
    let mut knobs = app.world_mut().resource_mut::<VoxelKnobs>();
    (knobs.remesh_per_frame, knobs.remesh_ms) = (4096, f32::MAX);
    drain(&mut app);
    let old = entities(&app);

    let mut knobs = app.world_mut().resource_mut::<VoxelKnobs>();
    knobs.chunk_size = 64;
    knobs.materials[0].color = 0xff0000;
    drain(&mut app);
    let materials = app.world().resource::<Assets<VoxelMaterial>>();
    let grass = materials.get(&material).unwrap().extension.table[1].color;
    assert_eq!((grass.x, grass.y), (1.0, 0.0));
    assert_eq!(app.world().resource::<VoxelWorld>().chunk_size(), 64);
    for entity in old.values().flatten() {
        assert!(
            app.world().get_entity(*entity).is_err(),
            "malha antiga ficou"
        );
    }
}

#[test]
fn o_que_e_posto_a_mao_fica_por_cima_do_que_o_gerador_escreve() {
    let mut commands_queue = bevy::ecs::world::CommandQueue::default();
    let ecs = World::new();
    let mut commands = Commands::new(&mut commands_queue, &ecs);
    let mut world = VoxelWorld::default();
    let (tree, hole) = (IVec3::new(-3, 40, 5), IVec3::new(1, 0, 1));
    world.set_overlay(vec![(tree, 14), (hole, 0)]);
    for size in [16, 32] {
        world.reset(&mut commands, size);
        assert_eq!(world.get(tree), 14, "vale mesmo onde o gerador não escreve");
        world.set_chunk(IVec3::ZERO, vec![1; (size * size * size) as usize]);
        assert_eq!((world.get(hole), world.get(hole + IVec3::X)), (0, 1));
    }
}
