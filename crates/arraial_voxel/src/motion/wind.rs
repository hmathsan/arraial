//! Vento: rajadas que atravessam o mapa, lidas em degraus inteiros por quem se move.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::noise::{noise, smooth};
use crate::scene::MAP;

/// Lado de uma casa do campo de vento, em voxels.
pub(super) const WIND_CELL: i32 = 8;
/// Casas de um lado do campo.
pub(super) const WIND_SIZE: i32 = 2 * MAP / WIND_CELL;
/// Quanto vale um degrau de força no campo.
pub(super) const DEGREE: i32 = 85;
/// Quanto uma planta pode se adiantar às vizinhas: cada uma soma um número de 0 a isto à força.
/// Assim a rajada não dobra a grama em blocos.
pub(super) const EAGER: i32 = 30;

/// Os quatro lados para onde o vento pode soprar, em (x, z).
pub const SIDES: [IVec2; 4] = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];

/// Um estado do vento.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wind {
    /// 0 é parado; perto de 2, a grama passa quase o tempo todo dobrada.
    pub strength: f32,
    /// Tamanho das rajadas, em metros.
    pub size: f32,
    /// Velocidade das rajadas, em metros por segundo.
    pub speed: f32,
    /// Para onde sopra: 0 = +x, 1 = +z, 2 = -x, 3 = -z.
    pub side: u8,
    /// Ritmo das folhas: fração dos ticks em que a onda do vento avança pela copa.
    pub leaves: f32,
}

impl Wind {
    pub fn validate(&self) -> Result<(), String> {
        for (name, value, min, max) in [
            ("strength", self.strength, 0.0, 3.0),
            ("size", self.size, 1.0, 100.0),
            ("speed", self.speed, 0.0, 30.0),
            ("side", self.side as f32, 0.0, 3.0),
            ("leaves", self.leaves, 0.0, 1.0),
        ] {
            // `contains` é falso para NaN.
            if !(min..=max).contains(&value) {
                return Err(format!("vento: {name} = {value} fora de {min}..={max}"));
            }
        }
        Ok(())
    }

    fn toward(self, goal: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            strength: mix(self.strength, goal.strength),
            size: mix(self.size, goal.size),
            speed: mix(self.speed, goal.speed),
            side: goal.side,
            leaves: mix(self.leaves, goal.leaves),
        }
    }
}

/// Uma casa do campo: a força, em [`DEGREE`] avos, e o lado (índice em [`SIDES`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Blow {
    pub force: u8,
    pub side: u8,
}

impl Blow {
    /// Degrau de 0 a 2 para uma planta que se adianta `eager` (de 0 a [`EAGER`]).
    pub fn degree(self, eager: i32) -> i32 {
        ((self.force as i32 + eager) / DEGREE).min(2)
    }

    /// Verdadeiro se nenhuma planta está dobrada aqui.
    fn calm(self) -> bool {
        self.degree(EAGER) == 0
    }
}

/// O vento em um tick.
#[derive(Clone, Debug)]
pub(super) struct WindField {
    /// O estado de agora, a caminho do pedido.
    pub now: Wind,
    /// De onde partiu a passagem em curso, para onde vai e quanto dela já andou.
    from: Wind,
    goal: Wind,
    progress: f32,
    /// Quanto as rajadas já andaram, em rajadas.
    air: f32,
    pub cells: Vec<Blow>,
}

impl WindField {
    pub fn new(wind: Wind) -> Self {
        let still = Blow {
            force: 0,
            side: wind.side,
        };
        Self {
            now: wind,
            from: wind,
            goal: wind,
            progress: 1.0,
            air: 0.0,
            cells: vec![still; (WIND_SIZE * WIND_SIZE) as usize],
        }
    }

    /// Força em um ponto, em degraus. `p` em voxels.
    fn gust(&self, p: Vec2) -> f32 {
        let along = SIDES[self.now.side as usize].as_vec2();
        let (f, s) = (p.dot(along), p.dot(along.perp()));
        let size = self.now.size * 10.0;
        // Um pouco de viés: as frentes das rajadas não ficam alinhadas ao grid.
        let front = (f * 0.9 + s * 0.45) / size - self.air;
        let wide = noise(front, (s - f * 0.5) / (size * 1.3), 21);
        let fine = noise(front * 5.4, s / (size * 0.24), 22);
        self.now.strength * (0.25 + 1.5 * smooth(0.42, 0.8, wide)) * (0.8 + 0.4 * fine)
    }

    /// Avança um tick de `dt` segundos rumo a `goal`, em `seconds` segundos.
    pub fn step(&mut self, goal: Wind, seconds: f32, dt: f32) {
        if goal != self.goal {
            (self.from, self.goal, self.progress) = (self.now, goal, 0.0);
        }
        self.progress = (self.progress + dt / seconds.max(dt)).min(1.0);
        self.now = self.from.toward(self.goal, smooth(0.0, 1.0, self.progress));
        self.air += self.now.speed * dt / self.now.size;

        for i in 0..self.cells.len() {
            let c = IVec2::new(i as i32 % WIND_SIZE, i as i32 / WIND_SIZE);
            let old = self.cells[i];
            let mut side = old.side;
            if side != self.now.side && old.calm() {
                side = self.now.side;
            }
            // Para mudar de lado, a planta primeiro se endireita.
            let want = if side == self.now.side {
                let p = (c * WIND_CELL + WIND_CELL / 2 - MAP).as_vec2();
                (self.gust(p) * DEGREE as f32).clamp(0.0, 255.0) as i32
            } else {
                0
            };
            // Um degrau por vez.
            let force = old.force as i32;
            let force = want.clamp(force - DEGREE, force + DEGREE);
            self.cells[i] = Blow {
                force: force as u8,
                side,
            };
        }
    }

    /// O vento em uma coluna, em voxels.
    pub fn at(&self, column: IVec2) -> Blow {
        let c = ((column + MAP) / WIND_CELL).clamp(IVec2::ZERO, IVec2::splat(WIND_SIZE - 1));
        self.cells[(c.x + WIND_SIZE * c.y) as usize]
    }
}
