//! Sorteio e ruído do movimento, os mesmos do protótipo do navegador.

/// Um número em `[0, 1)` que só depende dos três inteiros.
pub fn hash(a: i32, b: i32, c: i32) -> f32 {
    let mix = |v: i32, k: i32| v.wrapping_mul(k);
    let sum = mix(a, 374_761_393).wrapping_add(mix(b, 668_265_263));
    let mut h = sum.wrapping_add(mix(c, 2_147_483_647)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    // 24 bits: um f32 os guarda sem arredondar para 1.
    ((h ^ (h >> 16)) >> 8) as f32 / 16_777_216.0
}

pub fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let x = ((x - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Ruído suave em `[0, 1)`, com um valor sorteado por ponto inteiro.
pub fn noise(x: f32, z: f32, seed: i32) -> f32 {
    let (i, k) = (x.floor(), z.floor());
    let (u, v) = (smooth(0.0, 1.0, x - i), smooth(0.0, 1.0, z - k));
    let (i, k) = (i as i32, k as i32);
    let row = |k: i32| hash(i, k, seed) * (1.0 - u) + hash(i + 1, k, seed) * u;
    row(k) * (1.0 - v) + row(k + 1) * v
}
