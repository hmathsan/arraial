//! Readaptação (core-07): leva o mundo, aos poucos, até a descrição de um [`Map`].
//!
//! As casas são geradas em segundo plano, das mais próximas para as mais distantes, e sobem de baixo
//! para cima. O chão e as casas são reescritos dentro de um tempo por quadro. O resultado final é
//! sempre o de [`Map::voxelize_all`]: o caminho até ele não deixa rastro.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Instant;

use arraial_voxel::{VOXEL, VoxelWorld};
use bevy::prelude::*;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{AsyncComputeTaskPool, ComputeTaskPool, Task};
use serde::{Deserialize, Serialize};

use crate::house::Survey;
use crate::{Area, House, HouseKnobs, Look, Map, Town, changed, tile_raster, tiles_in};

/// Knobs da core-07. O app os recarrega de `assets/config/works.ron`.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WorksKnobs {
    /// Quanto uma casa leva para se montar, em segundos.
    pub rise_seconds: f32,
    /// Degraus da montagem por segundo.
    pub steps_per_second: f32,
    /// Uma casa que já existe só se refaz depois de a descrição dela ficar parada este tempo, em
    /// segundos: enquanto a Rua avança, cada Célula nova mexe um pouco na Malha em volta.
    pub settle_seconds: f32,
    /// Quantas casas prontas começam a subir em cada quadro.
    pub houses_per_frame: usize,
    /// Tempo por quadro para reescrever o chão e as casas, em milissegundos.
    pub budget_ms: f32,
}

impl Default for WorksKnobs {
    fn default() -> Self {
        Self {
            rise_seconds: 0.7,
            steps_per_second: 20.0,
            settle_seconds: 0.4,
            houses_per_frame: 1,
            budget_ms: 1.0,
        }
    }
}

impl WorksKnobs {
    pub fn validate(&self) -> Result<(), String> {
        for (name, value, min, max) in [
            ("rise_seconds", self.rise_seconds, 0.05, 60.0),
            ("steps_per_second", self.steps_per_second, 1.0, 240.0),
            ("settle_seconds", self.settle_seconds, 0.0, 10.0),
            ("houses_per_frame", self.houses_per_frame as f32, 1.0, 1e3),
            ("budget_ms", self.budget_ms, 0.1, 1e3),
        ] {
            // `contains` é falso para NaN.
            if !(min..=max).contains(&value) {
                return Err(format!("{name} = {value} fora de {min}..={max}"));
            }
        }
        Ok(())
    }
}

/// Topo e material de cada coluna do chão de uma pilha de pedaços.
type Ground = Arc<Vec<(i32, u8)>>;

/// A cidade como ela está no mundo e o que falta para ela chegar ao mapa pedido.
#[derive(Resource, Default)]
pub struct Works {
    goal: Option<Goal>,
    town: Town,
    /// Levantamento do que mudou com o último mapa pedido.
    pub(crate) survey: Option<Task<Survey>>,
    /// O último levantamento pronto e as casas dele que ainda não foram pedidas: o resumo de cada
    /// uma e quanto falta para ela contar como parada, em segundos.
    latest: Option<Arc<Survey>>,
    pub(crate) waiting: BTreeMap<u32, (u64, f32)>,
    /// Casas em geração e casas prontas que ainda não subiram, com o resumo de cada uma.
    jobs: BTreeMap<u32, (u64, Task<House>)>,
    ready: Vec<(u32, u64, House)>,
    /// Pilhas de pedaços a reescrever e entre que alturas, em voxels.
    pub(crate) stale: BTreeMap<[i32; 2], (i32, i32)>,
    /// Chão já calculado do mapa pedido: uma casa que sobe reescreve as mesmas pilhas várias vezes.
    ground: HashMap<[i32; 2], Ground>,
    /// Tempo que ainda não virou um degrau da montagem, em segundos.
    late: f32,
}

struct Goal {
    map: Arc<Map>,
    houses: Arc<HouseKnobs>,
    looks: Vec<Look>,
}

impl Goal {
    fn new(map: &Map, houses: &HouseKnobs) -> Self {
        Self {
            map: Arc::new(map.clone()),
            houses: Arc::new(houses.clone()),
            looks: map.looks(),
        }
    }
}

impl Works {
    pub fn town(&self) -> &Town {
        &self.town
    }

    /// Verdadeiro se o mundo já é o do mapa pedido.
    pub fn idle(&self) -> bool {
        self.survey.is_none()
            && self.waiting.is_empty()
            && self.jobs.is_empty()
            && self.ready.is_empty()
            && self.stale.is_empty()
            && self.town.rising() == 0
    }

    /// Faz tudo de uma vez, sem transição: ao abrir o mapa e quando um knob muda.
    pub fn finish(&mut self, map: &Map, houses: &HouseKnobs, world: &mut VoxelWorld) {
        let mut town = std::mem::take(&mut self.town);
        town.update(map, houses);
        map.voxelize_all(&town, world);
        *self = Self {
            goal: Some(Goal::new(map, houses)),
            town,
            ..default()
        };
    }

    /// Passa a levar o mundo até `map`. O que ainda estava em curso para o mapa anterior e não
    /// serve para este é cancelado.
    pub fn aim(&mut self, map: &Map, world: &VoxelWorld) {
        let Some(goal) = &self.goal else {
            return;
        };
        if *goal.map == *map {
            return;
        }
        let next = Goal::new(map, &goal.houses);
        for area in changed(&goal.looks, &next.looks) {
            for tile in tiles_in(area, world.chunk_size()) {
                self.ground.remove(&tile);
            }
            self.mark((area, i32::MIN, i32::MAX), world);
        }
        for area in self.town.clear_removed(map) {
            self.mark((area, i32::MIN, i32::MAX), world);
        }
        let (map, houses, plans) = (next.map.clone(), next.houses.clone(), self.town.plans());
        let survey = async move { Survey::in_background(&map, &houses, plans) };
        self.survey = Some(AsyncComputeTaskPool::get_or_init(default).spawn(survey));
        self.goal = Some(next);
    }

    /// Um quadro de trabalho. `focus` é a posição da câmera em (x, z), em metros.
    pub fn step(&mut self, knobs: &WorksKnobs, focus: Vec2, dt: f32, world: &mut VoxelWorld) {
        let focus = focus / VOXEL;
        if let Some(survey) = self.survey.as_mut().and_then(check_ready) {
            self.survey = None;
            self.want_houses(survey, knobs, world);
        }
        // Sem levantamento em curso, `latest` é o do mapa pedido.
        if self.survey.is_none() {
            self.start_houses(focus, dt.min(0.1));
        }
        self.jobs.retain(|&lot, (key, task)| {
            let house = check_ready(task);
            let done = house.is_some();
            self.ready.extend(house.map(|house| (lot, *key, house)));
            !done
        });
        // Enquanto o levantamento não chega, não se sabe se uma casa pronta ainda serve.
        if self.survey.is_none() && !self.ready.is_empty() {
            let far = |house: &House| {
                let (lo, hi) = house.area();
                ((lo + hi).as_vec2() / 2.0).distance(focus)
            };
            self.ready.sort_by(|a, b| far(&a.2).total_cmp(&far(&b.2)));
            let now = self.ready.len().min(knobs.houses_per_frame);
            let now: Vec<_> = self.ready.drain(..now).collect();
            for (lot, key, house) in now {
                for part in self.town.raise(lot, key, house) {
                    self.mark(part, world);
                }
            }
        }

        // Um quadro lento não faz a casa saltar.
        self.late += dt.min(0.1);
        let steps = (self.late * knobs.steps_per_second).floor();
        self.late -= steps / knobs.steps_per_second;
        if steps > 0.0 {
            let step = steps / (knobs.steps_per_second * knobs.rise_seconds);
            for part in self.town.rise(step) {
                self.mark(part, world);
            }
        }
        self.write(knobs.budget_ms, focus, world);
    }

    /// Com o levantamento pronto, separa as casas que faltam e cancela as que não servem mais.
    fn want_houses(&mut self, survey: Survey, knobs: &WorksKnobs, world: &VoxelWorld) {
        self.town.adopt(&survey);
        let mut wanted = Vec::new();
        for lot in self.town.stale(&survey) {
            let key = survey.key(lot).unwrap();
            match self.town.restore(lot, key) {
                Some(area) => self.mark((area, i32::MIN, i32::MAX), world),
                None => wanted.push((lot, key)),
            }
        }
        self.jobs
            .retain(|&lot, (key, _)| wanted.contains(&(lot, *key)));
        self.ready.retain(|r| wanted.contains(&(r.0, r.1)));
        wanted.retain(|(lot, _)| {
            !self.jobs.contains_key(lot) && !self.ready.iter().any(|r| r.0 == *lot)
        });
        let old = std::mem::take(&mut self.waiting);
        for (lot, key) in wanted {
            // Um Lote ainda vazio não espera.
            let wait = match (old.get(&lot), self.town.house(lot)) {
                (Some(&(last, left)), _) if last == key => left,
                (_, Some(_)) => knobs.settle_seconds,
                (_, None) => 0.0,
            };
            self.waiting.insert(lot, (key, wait));
        }
        self.latest = Some(Arc::new(survey));
    }

    /// Pede as casas que já pararam de mudar, das mais próximas para as distantes.
    fn start_houses(&mut self, focus: Vec2, dt: f32) {
        let (Some(goal), Some(survey)) = (&self.goal, &self.latest) else {
            return;
        };
        let (map, houses) = (&goal.map, &goal.houses);
        let mut still = Vec::new();
        self.waiting.retain(|&lot, (key, left)| {
            *left -= dt;
            if *left <= 0.0 {
                still.push((lot, *key));
            }
            *left > 0.0
        });
        let far = |lot: u32| survey.center(lot).as_vec2().distance(focus);
        still.sort_by(|a, b| far(a.0).total_cmp(&far(b.0)));
        for (lot, key) in still {
            let (map, houses, survey) = (map.clone(), houses.clone(), survey.clone());
            let house = async move { survey.house(&map, &houses, lot) };
            let task = AsyncComputeTaskPool::get_or_init(default).spawn(house);
            self.jobs.insert(lot, (key, task));
        }
    }

    fn mark(&mut self, (area, from, to): (Area, i32, i32), world: &VoxelWorld) {
        for tile in tiles_in(area, world.chunk_size()) {
            let span = self.stale.entry(tile).or_insert((from, to));
            *span = (span.0.min(from), span.1.max(to));
        }
    }

    /// Reescreve as pilhas velhas mais próximas até o tempo acabar.
    fn write(&mut self, budget_ms: f32, focus: Vec2, world: &mut VoxelWorld) {
        let Some(goal) = self.goal.as_ref().filter(|_| !self.stale.is_empty()) else {
            return;
        };
        let start = Instant::now();
        let n = world.chunk_size();
        let far = |&[x, z]: &[i32; 2]| {
            let center = (IVec2::new(x, z) * n + n / 2).as_vec2();
            center.distance_squared(focus)
        };
        let mut queue: Vec<[i32; 2]> = self.stale.keys().copied().collect();
        queue.sort_by(|a, b| far(a).total_cmp(&far(b)));
        let pool = ComputeTaskPool::get_or_init(default);
        for batch in queue.chunks(pool.thread_num().max(1)) {
            let batch_start = Instant::now();
            let (stale, cached, town, old) = (&self.stale, &self.ground, &self.town, &*world);
            let map = &goal.map;
            let built = pool.scope(|scope| {
                for &tile in batch {
                    scope.spawn(async move {
                        let ground = match cached.get(&tile) {
                            Some(ground) => ground.clone(),
                            None => Arc::new(map.columns(tile_raster(tile, n))),
                        };
                        let chunks = map.tile(town, old, tile, &ground, stale[&tile]);
                        (tile, ground, chunks)
                    });
                }
            });
            for (tile, ground, chunks) in built {
                self.stale.remove(&tile);
                self.ground.insert(tile, ground);
                for (coord, voxels) in chunks {
                    world.set_chunk(coord, voxels);
                }
            }
            // Para antes de uma leva que, pelo tempo desta, passaria do limite.
            let next = start.elapsed() + batch_start.elapsed();
            if next.as_secs_f32() * 1000.0 >= budget_ms {
                break;
            }
        }
    }
}
