//! Máscaras de colunas de voxels: distância, limpeza de contornos e contorno em ordem (core-06).

use bevy::prelude::*;

/// Retângulo de colunas; as máscaras são vetores na ordem de [`Raster::points`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Raster {
    pub min: IVec2,
    pub size: IVec2,
}

/// Normais dos lados de uma coluna. A tangente do lado `n` é a normal `n + 1`.
pub(crate) const SIDES: [IVec2; 4] = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];

/// Um trecho de 10 cm do contorno: a coluna de dentro e o lado (índice em [`SIDES`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Edge {
    pub column: IVec2,
    pub side: usize,
}

impl Edge {
    pub fn middle(self) -> Vec2 {
        self.column.as_vec2() + 0.5 + SIDES[self.side].as_vec2() * 0.5
    }
}

impl Raster {
    pub fn new(min: IVec2, max: IVec2) -> Self {
        Self {
            min,
            size: max - min,
        }
    }

    pub fn len(self) -> usize {
        self.size.element_product() as usize
    }

    pub fn index(self, p: IVec2) -> Option<usize> {
        let p = p - self.min;
        (p.cmpge(IVec2::ZERO).all() && p.cmplt(self.size).all())
            .then(|| (p.x + self.size.x * p.y) as usize)
    }

    pub fn point(self, i: usize) -> IVec2 {
        self.min + IVec2::new(i as i32 % self.size.x, i as i32 / self.size.x)
    }

    pub fn points(self) -> impl Iterator<Item = IVec2> {
        (0..self.len()).map(move |i| self.point(i))
    }

    pub fn get(self, mask: &[bool], p: IVec2) -> bool {
        self.index(p).is_some_and(|i| mask[i])
    }

    /// Distância exata, em voxels, de cada coluna à mais próxima com `source` (Felzenszwalb).
    /// O que fica fora do retângulo não conta; sem nenhuma fonte, é enorme.
    pub fn distance(self, source: impl Fn(usize) -> bool) -> Vec<f32> {
        const FAR: f32 = 1e8;
        let (w, h) = (self.size.x as usize, self.size.y as usize);
        let mut d: Vec<f32> = (0..self.len())
            .map(|i| if source(i) { 0.0 } else { FAR })
            .collect();
        let n = w.max(h);
        let (mut line, mut hull, mut bounds) = (vec![0.0; n], vec![0usize; n], vec![0.0; n + 1]);
        let mut pass = |d: &mut [f32], start: usize, step: usize, len: usize| {
            for i in 0..len {
                line[i] = d[start + i * step];
            }
            let mut k = 0;
            hull[0] = 0;
            (bounds[0], bounds[1]) = (f32::MIN, f32::MAX);
            for q in 1..len {
                let cross = |v: usize| {
                    let (q, v) = (q as f64, v as f64);
                    let (fq, fv) = (f64::from(line[q as usize]), f64::from(line[v as usize]));
                    (((fq + q * q) - (fv + v * v)) / (2.0 * (q - v))) as f32
                };
                let mut s = cross(hull[k]);
                while s <= bounds[k] {
                    k -= 1;
                    s = cross(hull[k]);
                }
                k += 1;
                hull[k] = q;
                (bounds[k], bounds[k + 1]) = (s, f32::MAX);
            }
            k = 0;
            for q in 0..len {
                while bounds[k + 1] < q as f32 {
                    k += 1;
                }
                let gap = q as f32 - hull[k] as f32;
                d[start + q * step] = gap * gap + line[hull[k]];
            }
        };
        for x in 0..w {
            pass(&mut d, x, w, h);
        }
        for z in 0..h {
            pass(&mut d, z * w, 1, w);
        }
        for v in &mut d {
            *v = v.sqrt();
        }
        d
    }

    /// Média de cada coluna com as que estão a até dois voxels dela.
    pub fn blur(self, values: &[f32]) -> Vec<f32> {
        let pass = |values: &[f32], step: IVec2| -> Vec<f32> {
            self.points()
                .map(|p| {
                    let near = (-2..=2).filter_map(|d| self.index(p + step * d));
                    let (sum, n) = near.fold((0.0, 0.0), |(s, n), i| (s + values[i], n + 1.0));
                    sum / n
                })
                .collect()
        };
        pass(&pass(values, IVec2::X), IVec2::Y)
    }

    /// Tira de `mask` o que é mais estreito que `2 * radius`, sem arredondar os cantos.
    pub fn open(self, mask: &[bool], radius: f32) -> Vec<bool> {
        let inside = self.distance(|i| !mask[i]);
        let near = self.distance(|i| inside[i] > radius);
        (0..self.len())
            .map(|i| mask[i] && near[i] <= radius * 1.45)
            .collect()
    }

    /// Partes de `mask` ligadas pelos lados, da maior para a menor.
    pub fn parts(self, mask: &[bool]) -> Vec<Vec<usize>> {
        let mut left = mask.to_vec();
        let mut parts = Vec::new();
        for start in 0..left.len() {
            if !std::mem::take(&mut left[start]) {
                continue;
            }
            let mut part = vec![start];
            let mut next = 0;
            while next < part.len() {
                for side in SIDES {
                    if let Some(i) = self.index(self.point(part[next]) + side)
                        && std::mem::take(&mut left[i])
                    {
                        part.push(i);
                    }
                }
                next += 1;
            }
            parts.push(part);
        }
        parts.sort_by_key(|part| std::cmp::Reverse(part.len()));
        parts
    }

    pub fn mask(self, columns: &[usize]) -> Vec<bool> {
        let mut mask = vec![false; self.len()];
        for &i in columns {
            mask[i] = true;
        }
        mask
    }

    /// Contorno de fora de uma máscara ligada pelos lados, em ordem.
    pub fn outline(self, mask: &[bool]) -> Vec<Edge> {
        let Some(first) = mask.iter().position(|&m| m) else {
            return vec![];
        };
        // A primeira coluna em ordem de leitura não tem ninguém acima dela.
        let start = Edge {
            column: self.point(first),
            side: 3,
        };
        let mut edges = vec![];
        let mut at = start;
        loop {
            edges.push(at);
            let along = SIDES[(at.side + 1) % 4];
            let ahead = at.column + along;
            let beyond = ahead + SIDES[at.side];
            at = if !self.get(mask, ahead) {
                Edge {
                    side: (at.side + 1) % 4,
                    ..at
                }
            } else if self.get(mask, beyond) {
                Edge {
                    column: beyond,
                    side: (at.side + 3) % 4,
                }
            } else {
                Edge {
                    column: ahead,
                    ..at
                }
            };
            if at == start {
                return edges;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distancia_e_contorno_de_formas_conhecidas() {
        let r = Raster::new(IVec2::new(-5, -7), IVec2::new(25, 23));
        let sources = [IVec2::new(0, 0), IVec2::new(12, 9), IVec2::new(-5, 20)];
        let d = r.distance(|i| sources.contains(&r.point(i)));
        for (i, p) in r.points().enumerate() {
            let expected = sources
                .iter()
                .map(|s| (p - *s).as_vec2().length())
                .fold(f32::MAX, f32::min);
            assert!((d[i] - expected).abs() < 1e-3, "{p}");
        }

        // Um L: o contorno passa por todos os lados expostos, uma vez cada.
        let mask: Vec<bool> = r
            .points()
            .map(|p| p.cmpge(IVec2::ZERO).all() && (p.x < 20 && p.y < 6 || p.x < 6 && p.y < 15))
            .collect();
        let edges = r.outline(&mask);
        let exposed = r
            .points()
            .filter(|&p| r.get(&mask, p))
            .flat_map(|p| SIDES.map(|s| p + s))
            .filter(|&p| !r.get(&mask, p))
            .count();
        assert_eq!(edges.len(), exposed);
        assert_eq!(r.parts(&mask).len(), 1);
        assert_eq!(r.open(&mask, 2.0), mask);
        assert!(r.open(&mask, 4.0).iter().all(|&m| !m));
    }
}
