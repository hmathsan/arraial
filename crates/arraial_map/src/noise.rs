//! Acaso determinístico: o mesmo resultado em qualquer máquina, sem dependência externa.

use bevy::math::Vec2;

/// Mistura de 64 bits (splitmix64).
fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Uma seed nova a partir de outra.
pub(crate) fn scramble(seed: u32, step: u32) -> u32 {
    (mix(u64::from(seed) << 32 | u64::from(step)) >> 32) as u32
}

pub(crate) struct Rng(u64);

impl Rng {
    pub fn new(seed: u32, stream: u32) -> Self {
        Self(mix(u64::from(seed) << 32 | u64::from(stream)))
    }

    /// Número em 0..1.
    pub fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(1);
        (mix(self.0) >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Ruído de gradiente suave, em cerca de -0,7..0,7, com ondas de uma unidade.
fn gradient(seed: u32, p: Vec2) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let corner = |dx: i32, dz: i32| {
        let h = mix(
            mix(u64::from(seed) << 32 | u64::from((cell.x as i32 + dx) as u32))
                ^ u64::from((cell.y as i32 + dz) as u32),
        );
        let slope = Vec2::new((h & 0xffff) as f32, (h >> 16 & 0xffff) as f32) / 32767.5 - 1.0;
        slope
            .normalize_or(Vec2::X)
            .dot(f - Vec2::new(dx as f32, dz as f32))
    };
    let w = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let near = corner(0, 0) * (1.0 - w.x) + corner(1, 0) * w.x;
    let far = corner(0, 1) * (1.0 - w.x) + corner(1, 1) * w.x;
    near * (1.0 - w.y) + far * w.y
}

/// Relevo em 0..=1: colinas de largura 1 com uma ondulação menor por cima.
pub(crate) fn hills(seed: u32, p: Vec2) -> f32 {
    let n = gradient(seed, p) + 0.2 * gradient(seed ^ 0x5bd1_e995, p * 2.3);
    let t = (0.5 + n * 0.75).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Irregularidade pequena da beira das Ruas, em cerca de -0,7..0,7.
pub(crate) fn ragged(seed: u32, p: Vec2) -> f32 {
    gradient(seed ^ 0x2545_f491, p / 1.7)
}
