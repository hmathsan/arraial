//! Rio: grãos que descem a correnteza uma casa por vez, como areia caindo "deitada" (ADR 0004).

use bevy::prelude::*;

use super::noise::{hash, noise};

pub(super) const DEEP: u8 = 21;
const MIDDLE: u8 = 22;
const SHALLOW: u8 = 23;
const CREST: u8 = 24;
const LIGHT: u8 = 25;
const FOAM: u8 = 26;

/// O leito de um rio de nível constante. As colunas ficam em um retângulo com uma folga seca de uma
/// casa em volta: nenhum vizinho de uma casa molhada sai dele.
#[derive(Clone, Debug)]
pub struct Bed {
    /// Coluna do canto, em voxels do mundo.
    pub min: IVec2,
    pub size: IVec2,
    /// Topo (exclusivo) da água, em voxels.
    pub level: i32,
    /// Profundidade de cada coluna, em voxels; 0 é margem.
    pub depth: Vec<u8>,
    /// Quanto do caminho já ficou para trás em cada coluna, em voxels.
    pub along: Vec<f32>,
    /// Comprimento do rio, em voxels.
    pub length: f32,
}

impl Bed {
    fn index(&self, c: IVec2) -> usize {
        (c.x + self.size.x * c.y) as usize
    }

    fn column(&self, i: usize) -> IVec2 {
        let i = i as i32;
        IVec2::new(i % self.size.x, i / self.size.x)
    }
}

/// O que não muda: por onde a água corre.
#[derive(Debug)]
pub(super) struct Current {
    pub bed: Bed,
    /// Casas molhadas, da foz para a nascente: a da frente anda antes e abre lugar.
    pub wet: Vec<u32>,
    /// Altura do "declive" que os grãos descem.
    potential: Vec<f32>,
    /// Para onde a água corre em cada casa.
    flow: Vec<Vec2>,
    /// Fração da velocidade: a beira rasa é mais lenta.
    pace: Vec<f32>,
    /// Onde os grãos nascem e onde saem.
    source: Vec<u32>,
    mouth: Vec<bool>,
    /// Casas logo antes de uma pedra, onde a água espuma.
    foam: Vec<u32>,
}

impl Current {
    pub fn new(bed: Bed) -> Self {
        let n = bed.depth.len();
        let w = bed.size.x as isize;
        let near = [1, -1, w, -w];
        let wet_at = |i: usize| bed.depth[i] > 0;
        let step = |i: usize, o: isize| (i as isize + o) as usize;
        let mut wet: Vec<u32> = (0..n as u32).filter(|&i| wet_at(i as usize)).collect();
        let source: Vec<u32> = wet
            .iter()
            .copied()
            .filter(|&i| bed.along[i as usize] < 1.5)
            .collect();
        let mouth: Vec<bool> = (0..n)
            .map(|i| wet_at(i) && bed.along[i] > bed.length - 1.5)
            .collect();
        // Potencial de Laplace: as linhas de corrente contornam as pedras e nunca têm um fundo
        // onde os grãos se acumulem.
        let mut potential: Vec<f32> = (0..n)
            .map(|i| {
                if wet_at(i) {
                    bed.length - bed.along[i]
                } else {
                    0.0
                }
            })
            .collect();
        let inner: Vec<usize> = wet
            .iter()
            .map(|&i| i as usize)
            .filter(|&i| bed.along[i] >= 1.5 && !mouth[i])
            .collect();
        for _ in 0..400 {
            for &i in &inner {
                let (mut sum, mut count) = (0.0, 0.0);
                for o in near {
                    let j = step(i, o);
                    if wet_at(j) {
                        (sum, count) = (sum + potential[j], count + 1.0);
                    }
                }
                if count > 0.0 {
                    potential[i] += 1.85 * (sum / count - potential[i]);
                }
            }
        }
        wet.sort_by(|&a, &b| {
            let of = |i: u32| potential[i as usize];
            of(a).total_cmp(&of(b)).then(a.cmp(&b))
        });
        let mut flow = vec![Vec2::ZERO; n];
        let mut pace = vec![0.0; n];
        let mut foam = Vec::new();
        for &i in &wet {
            let i = i as usize;
            let of = |o: isize| {
                let j = step(i, o);
                potential[if wet_at(j) { j } else { i }]
            };
            let down = Vec2::new(of(-1) - of(1), of(-w) - of(w));
            flow[i] = down.normalize_or(Vec2::X);
            pace[i] = match bed.depth[i] {
                0..3 => 0.5,
                3..6 => 0.75,
                _ => 1.0,
            };
            // Seco logo à frente, e longe da margem: é uma pedra.
            let ahead = |far: f32| bed.index(bed.column(i) + (flow[i] * far).round().as_ivec2());
            let rock = |far: f32| {
                let j = ahead(far);
                !wet_at(j) && bed.along[j] > 0.0
            };
            if bed.along[i] > 4.0 && bed.along[i] < bed.length - 8.0 && (rock(1.0) || rock(2.0)) {
                foam.push(i as u32);
            }
        }
        Self {
            bed,
            wet,
            potential,
            flow,
            pace,
            source,
            mouth,
            foam,
        }
    }

    /// Cor de uma casa sem grão.
    fn still(&self, i: usize) -> u8 {
        match self.bed.depth[i] {
            0..3 => CREST,
            3..6 => SHALLOW,
            _ => MIDDLE,
        }
    }
}

/// A água em um tick.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct River {
    /// Material do grão de cada casa; 0 é água lisa.
    pub grains: Vec<u8>,
    /// A vez de cada grão andar: nem todos saltam no mesmo tick.
    pub turns: Vec<u8>,
    /// Quanto a água já andou.
    run: f32,
}

impl River {
    pub fn new(current: &Current) -> Self {
        let n = current.bed.depth.len();
        Self {
            grains: vec![0; n],
            turns: vec![0; n],
            run: 0.0,
        }
    }

    /// Um tick. `speed` é a fração dos ticks em que a água do meio do rio anda.
    pub fn step(&mut self, current: &Current, tick: u32, speed: f32) {
        self.advance(current, tick, speed, |_, _| {});
    }

    /// O mesmo, avisando cada salto `(de, para)`.
    pub fn advance(
        &mut self,
        current: &Current,
        tick: u32,
        speed: f32,
        mut moved: impl FnMut(usize, usize),
    ) {
        let w = current.bed.size.x as isize;
        let (t, wet) = (tick as i32, &current.bed.depth);
        let around = [1, w + 1, 1 - w, w, -w, -1, w - 1, -w - 1];
        self.run += speed;
        for &i in &current.wet {
            let i = i as usize;
            let grain = self.grains[i];
            if grain == 0 {
                continue;
            }
            if current.mouth[i] || grain == FOAM && hash(i as i32, t, 1) < 0.03 * speed {
                self.grains[i] = 0;
                continue;
            }
            let pace = current.pace[i] * speed;
            // `tick` cresce sem parar: em f64 a fração continua exata.
            let turn = (tick as f64 * pace as f64 + self.turns[i] as f64 / 8.0).fract();
            if turn >= pace as f64 {
                continue;
            }
            // Uma reta em degraus na direção da correnteza.
            let flow = current.flow[i];
            let (ax, az) = (flow.x.abs(), flow.y.abs());
            let slope = (8.0 * ax.min(az) / ax.max(az)).round() / 8.0;
            let c = current.bed.column(i);
            let lane = if ax >= az { c.x } else { c.y } as f32;
            let aside = (lane * slope).fract() + slope >= 1.0;
            let (sx, sz) = (flow.x.signum() as isize, flow.y.signum() as isize * w);
            let ahead = match (ax >= az, aside) {
                (true, false) => sx,
                (false, false) => sz,
                (_, true) => sx + sz,
            };
            let mut to = (i as isize + ahead) as usize;
            if self.grains[to] != 0 && hash(i as i32, t, 6) < 0.6 {
                continue;
            }
            if wet[to] == 0 || self.grains[to] != 0 {
                let mut best = current.potential[i];
                let mut found = None;
                for o in around {
                    let j = (i as isize + o) as usize;
                    if wet[j] > 0 && self.grains[j] == 0 && current.potential[j] < best {
                        (best, found) = (current.potential[j], Some(j));
                    }
                }
                let Some(j) = found else { continue };
                to = j;
            }
            (self.grains[to], self.turns[to]) = (grain, self.turns[i]);
            self.grains[i] = 0;
            moved(i, to);
        }
        for &i in &current.source {
            let i = i as usize;
            if self.grains[i] != 0 {
                continue;
            }
            let c = current.bed.column(i);
            let lane = (c.x - c.y) as f32;
            let a = noise(lane * 0.22, self.run * 0.055, 11);
            let b = noise(lane * 0.3 + 50.0, self.run * 0.09, 12);
            self.grains[i] = match (a, b) {
                (a, _) if a > 0.72 => LIGHT,
                (a, _) if a < 0.24 => DEEP,
                (_, b) if b > 0.78 => CREST,
                _ => 0,
            };
            self.turns[i] = (hash(i as i32, t, 13) * 8.0) as u8;
        }
        for &i in &current.foam {
            if hash(i as i32, t, 2) < 0.05 * speed {
                self.grains[i as usize] = FOAM;
                self.turns[i as usize] = (hash(i as i32, t, 14) * 8.0) as u8;
            }
        }
    }

    /// Verdadeiro se a casa fica um voxel acima da água lisa: cristas e parte da espuma.
    fn raised(&self, i: usize, tick: u32) -> bool {
        match self.grains[i] {
            CREST => true,
            FOAM => hash(i as i32, (tick >> 2) as i32, 5) < 0.25,
            _ => false,
        }
    }

    /// Material de cada casa e as casas erguidas, em (x | z << 11 | material << 22).
    pub fn picture(&self, current: &Current, tick: u32) -> (Vec<u8>, Vec<u32>) {
        let mut colors = vec![0; self.grains.len()];
        let mut raised = Vec::new();
        for &i in &current.wet {
            let i = i as usize;
            let grain = self.grains[i];
            let color = if grain == 0 { current.still(i) } else { grain };
            colors[i] = color;
            if self.raised(i, tick) {
                let c = current.bed.column(i);
                raised.push(c.x as u32 | (c.y as u32) << 11 | (color as u32) << 22);
            }
        }
        (colors, raised)
    }
}
