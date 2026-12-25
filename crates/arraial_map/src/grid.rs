//! A Malha: quadriláteros irregulares que cobrem o mapa quadrado e se tocam pelas arestas.
//!
//! Nasce de triângulos fundidos dois a dois e divididos em quatro (ou três) partes, depois
//! relaxados. As Células guardam índices de cantos partilhados: vizinhas têm a mesma aresta por
//! construção. Todo movimento de canto passa por [`Grid::try_move`], que nunca deixa uma Célula
//! inválida.

use std::collections::BTreeMap;

use bevy::math::Vec2;

use crate::noise::Rng;

/// Metade do lado do mapa, em metros.
pub const HALF: f32 = arraial_voxel::MAP as f32 * arraial_voxel::VOXEL;
/// Menor largura de uma Célula, como fração do tamanho médio. Implica que ela é convexa.
pub const MIN_WIDTH: f32 = 0.4;
/// Limites da área de uma Célula, como fração do quadrado do tamanho médio.
pub const AREA: (f32, f32) = (0.35, 2.2);
/// Fração do caminho até o alvo andada por iteração.
const STEP: f32 = 0.35;

#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub vertices: Vec<Vec2>,
    /// Cantos em ordem, com área positiva (x para z). A aresta `k` vai do canto `k` ao `k + 1`.
    pub cells: Vec<[u32; 4]>,
    /// Vizinha por aresta; `None` na borda do mapa.
    pub neighbors: Vec<[Option<u32>; 4]>,
    /// Células de cada canto.
    around: Vec<Vec<u32>>,
    /// Tamanho médio pedido, em metros.
    size: f32,
}

fn key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// Distância com sinal de `p` à reta `ab`: positiva do lado de dentro de uma Célula.
fn side(a: Vec2, b: Vec2, p: Vec2) -> f32 {
    (b - a).perp_dot(p - a) / a.distance(b)
}

pub(crate) fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

impl Grid {
    pub fn new(seed: u32, size: f32, irregularity: f32) -> Self {
        let mut rng = Rng::new(seed, 1);
        // Rede de triângulos quase equiláteros. Metade dos lados deles vira o lado da Célula.
        let columns = (2.0 * HALF / (2.2 * size)).round().max(2.0) as usize;
        let side_len = 2.0 * HALF / columns as f32;
        let strips = (2.0 * HALF / (side_len * 0.866)).round().max(2.0) as usize;
        let mut vertices = Vec::new();
        let rows: Vec<Vec<u32>> = (0..=strips)
            .map(|r| {
                let z = r as f32 / strips as f32 * 2.0 * HALF - HALF;
                let odd = r % 2 == 1;
                (0..=columns + usize::from(odd))
                    .map(|i| {
                        let x = i as f32 - if odd { 0.5 } else { 0.0 };
                        let x = (x * side_len).clamp(0.0, 2.0 * HALF) - HALF;
                        // Exato na borda: é assim que se sabe que um canto pertence a ela.
                        let x = if i == columns + usize::from(odd) {
                            HALF
                        } else {
                            x
                        };
                        vertices.push(Vec2::new(x, z));
                        vertices.len() as u32 - 1
                    })
                    .collect()
            })
            .collect();

        let mut triangles: Vec<[u32; 3]> = Vec::new();
        // Ordem em que as arestas entre triângulos são fundidas.
        let mut order: Vec<(f32, (u32, u32))> = Vec::new();
        for r in 0..strips {
            let (even, odd) = if r % 2 == 0 {
                (&rows[r], &rows[r + 1])
            } else {
                (&rows[r + 1], &rows[r])
            };
            for k in 0..=columns {
                triangles.push([odd[k], odd[k + 1], even[k]]);
                for (class, o) in [(1.0, odd[k]), (0.0, odd[k + 1])] {
                    // Os meios triângulos da borda são fundidos primeiro: sozinhos ficariam finos.
                    let border = (k == 0 && class == 0.0) || (k == columns && class == 1.0);
                    let random = rng.unit() * irregularity + class * (1.0 - irregularity);
                    order.push((if border { -1.0 } else { random }, key(o, even[k])));
                }
            }
            for k in 0..columns {
                triangles.push([even[k], even[k + 1], odd[k + 1]]);
                // Só a borda reta do mapa fica sem par; os meios triângulos já foram fundidos.
                let random = rng.unit() * irregularity + (1.0 - irregularity);
                order.push((random, key(even[k], even[k + 1])));
            }
        }
        let mut owners: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
        for (i, t) in triangles.iter().enumerate() {
            for k in 0..3 {
                owners.entry(key(t[k], t[(k + 1) % 3])).or_default().push(i);
            }
        }
        order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut merged = vec![false; triangles.len()];
        let mut polygons: Vec<Vec<u32>> = Vec::new();
        for (_, (a, b)) in order {
            let &[s, t] = owners[&(a, b)].as_slice() else {
                continue;
            };
            if merged[s] || merged[t] {
                continue;
            }
            (merged[s], merged[t]) = (true, true);
            let apex = |i: usize| *triangles[i].iter().find(|&&v| v != a && v != b).unwrap();
            polygons.push(vec![apex(s), a, apex(t), b]);
        }
        polygons.extend(
            triangles
                .iter()
                .zip(&merged)
                .filter(|(_, merged)| !**merged)
                .map(|(t, _)| t.to_vec()),
        );

        let mut middles: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        let mut cells = Vec::new();
        for mut polygon in polygons {
            let n = polygon.len();
            let area: f32 = (0..n)
                .map(|i| {
                    vertices[polygon[i] as usize].perp_dot(vertices[polygon[(i + 1) % n] as usize])
                })
                .sum();
            if area < 0.0 {
                polygon.reverse();
            }
            let center = polygon.iter().map(|&v| vertices[v as usize]).sum::<Vec2>() / n as f32;
            vertices.push(center);
            let center = vertices.len() as u32 - 1;
            let mut middle = |a: u32, b: u32| {
                *middles.entry(key(a, b)).or_insert_with(|| {
                    vertices.push((vertices[a as usize] + vertices[b as usize]) / 2.0);
                    vertices.len() as u32 - 1
                })
            };
            for i in 0..n {
                let (previous, v, next) =
                    (polygon[(i + n - 1) % n], polygon[i], polygon[(i + 1) % n]);
                cells.push([v, middle(v, next), center, middle(previous, v)]);
            }
        }

        let mut around = vec![Vec::new(); vertices.len()];
        let mut edges: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
        for (c, cell) in cells.iter().enumerate() {
            for k in 0..4 {
                around[cell[k] as usize].push(c as u32);
                edges
                    .entry(key(cell[k], cell[(k + 1) % 4]))
                    .or_default()
                    .push(c as u32);
            }
        }
        let neighbors = cells
            .iter()
            .enumerate()
            .map(|(c, cell)| {
                std::array::from_fn(|k| {
                    let pair = &edges[&key(cell[k], cell[(k + 1) % 4])];
                    pair.iter().copied().find(|&n| n != c as u32)
                })
            })
            .collect();
        let mut grid = Self {
            vertices,
            cells,
            neighbors,
            around,
            size,
        };
        let origin = grid.vertices.clone();
        let free = vec![1.0; origin.len()];
        grid.settle(80, &origin, &free, &vec![None; origin.len()]);
        grid
    }

    /// Células que se encontram em um canto.
    pub fn around(&self, vertex: u32) -> &[u32] {
        &self.around[vertex as usize]
    }

    pub fn corners(&self, cell: u32) -> [Vec2; 4] {
        self.cells[cell as usize].map(|v| self.vertices[v as usize])
    }

    pub fn center(&self, cell: u32) -> Vec2 {
        self.corners(cell).into_iter().sum::<Vec2>() / 4.0
    }

    pub fn area(&self, cell: u32) -> f32 {
        let [a, b, c, d] = self.corners(cell);
        (c - a).perp_dot(d - b) / 2.0
    }

    /// Largura no ponto mais estreito; negativa ou zero se a Célula não for convexa.
    pub fn width(&self, cell: u32) -> f32 {
        let p = self.corners(cell);
        (0..4)
            .flat_map(|k| [2, 3].map(|o| side(p[k], p[(k + 1) % 4], p[(k + o) % 4])))
            .fold(f32::MAX, f32::min)
    }

    pub fn is_valid(&self, cell: u32) -> bool {
        let area = self.area(cell) / (self.size * self.size);
        self.width(cell) >= MIN_WIDTH * self.size && (AREA.0..=AREA.1).contains(&area)
    }

    /// Dentro da Célula ou na borda dela. A conta de uma aresta é a mesma vista dos dois lados, então
    /// um ponto entre duas Células pertence sempre a pelo menos uma.
    pub fn contains(&self, cell: u32, p: Vec2) -> bool {
        let v = self.cells[cell as usize];
        (0..4).all(|k| {
            let (a, b) = (v[k], v[(k + 1) % 4]);
            let (lo, hi) = key(a, b);
            let lo = self.vertices[lo as usize];
            let e = (self.vertices[hi as usize] - lo).perp_dot(p - lo);
            if a < b { e >= 0.0 } else { e <= 0.0 }
        })
    }

    /// Célula em `p`; na aresta, a de menor índice.
    pub fn cell_at(&self, p: Vec2) -> Option<u32> {
        (0..self.cells.len() as u32).find(|&c| self.contains(c, p))
    }

    /// Coordenadas de `p` na Célula, em 0..=1: `u` do canto 0 ao 1, `v` do canto 0 ao 3.
    pub fn uv(&self, cell: u32, p: Vec2) -> Vec2 {
        let [a, b, c, d] = self.corners(cell);
        let mut uv = Vec2::splat(0.5);
        for _ in 0..6 {
            let at = a.lerp(b, uv.x).lerp(d.lerp(c, uv.x), uv.y);
            let du = (b - a).lerp(c - d, uv.y);
            let dv = (d - a).lerp(c - b, uv.x);
            let det = du.perp_dot(dv);
            let r = p - at;
            uv += Vec2::new(r.perp_dot(dv), du.perp_dot(r)) / det;
            uv = uv.clamp(Vec2::splat(-0.2), Vec2::splat(1.2));
        }
        uv.clamp(Vec2::ZERO, Vec2::ONE)
    }

    /// Aresta de `a` que encosta em `b`.
    pub fn shared_edge(&self, a: u32, b: u32) -> Option<usize> {
        self.neighbors[a as usize]
            .iter()
            .position(|&n| n == Some(b))
    }

    /// Células de `from` ligadas a `start` por arestas, passando só por `from`. As duas listas em
    /// ordem crescente.
    pub fn connected(&self, start: u32, from: &[u32]) -> Vec<u32> {
        let mut found = std::collections::BTreeSet::new();
        let mut stack = vec![start];
        while let Some(c) = stack.pop() {
            if from.binary_search(&c).is_ok() && found.insert(c) {
                stack.extend(self.neighbors[c as usize].into_iter().flatten());
            }
        }
        found.into_iter().collect()
    }

    /// Contorno de `cells` (em ordem crescente e ligadas por arestas): laços de arestas
    /// `(Célula, k)`, o de fora com área positiva e os buracos com área negativa.
    pub fn outline(&self, cells: &[u32]) -> Vec<Vec<(u32, usize)>> {
        let mut open: Vec<(u32, usize)> = cells
            .iter()
            .flat_map(|&c| (0..4).map(move |k| (c, k)))
            .filter(|&(c, k)| {
                self.neighbors[c as usize][k].is_none_or(|n| cells.binary_search(&n).is_err())
            })
            .collect();
        let ends = |(c, k): (u32, usize)| {
            let cell = self.cells[c as usize];
            (cell[k], cell[(k + 1) % 4])
        };
        let at = |v: u32| self.vertices[v as usize];
        let mut loops = Vec::new();
        while let Some(first) = (!open.is_empty()).then(|| open.remove(0)) {
            let mut edges = vec![first];
            let (start, mut tip) = ends(first);
            let mut from = start;
            while tip != start {
                // Onde duas Células só se tocam pela quina há duas saídas. A primeira a girar pelo
                // lado de fora separa o buraco do contorno, e nenhum laço repete um canto.
                let back = at(from) - at(tip);
                let turn = |i: &usize| {
                    back.angle_to(at(ends(open[*i]).1) - at(tip))
                        .rem_euclid(std::f32::consts::TAU)
                };
                let next = (0..open.len())
                    .filter(|&i| ends(open[i]).0 == tip)
                    .min_by(|a, b| turn(a).total_cmp(&turn(b)))
                    .expect("todo contorno fecha");
                let next = open.remove(next);
                (from, tip) = ends(next);
                edges.push(next);
            }
            loops.push(edges);
        }
        loops
    }

    /// Move um canto até onde as Células em volta continuam válidas.
    fn try_move(&mut self, v: usize, mut delta: Vec2) {
        let old = self.vertices[v];
        // Cantos da borda só deslizam por ela.
        if old.x.abs() == HALF {
            delta.x = 0.0;
        }
        if old.y.abs() == HALF {
            delta.y = 0.0;
        }
        for _ in 0..4 {
            self.vertices[v] = old + delta;
            if self.around[v].iter().all(|&c| self.is_valid(c)) {
                return;
            }
            delta /= 2.0;
        }
        self.vertices[v] = old;
    }

    /// Relaxa os cantos com `weight` acima de zero. Cada um busca `targets`, se tiver, ou a posição
    /// que deixa as Células dele mais quadradas; `weight` diz quanto disso vale contra `origin`.
    fn settle(&mut self, steps: u32, origin: &[Vec2], weight: &[f32], targets: &[Option<Vec2>]) {
        // Meia diagonal da Célula média.
        let radius = 2.0 * HALF / (self.cells.len() as f32 * 2.0).sqrt();
        for _ in 0..steps {
            let mut pull = vec![Vec2::ZERO; self.vertices.len()];
            for (c, cell) in self.cells.iter().enumerate() {
                if cell.iter().all(|&v| weight[v as usize] <= 0.0) {
                    continue;
                }
                let p = self.corners(c as u32);
                let center = p.into_iter().sum::<Vec2>() / 4.0;
                // Braço médio do quadrado que melhor se ajusta aos quatro cantos.
                let turn = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y];
                let arm = (0..4)
                    .map(|k| {
                        let d = p[k] - center;
                        Vec2::new(d.dot(turn[k]), turn[k].perp_dot(d))
                    })
                    .sum::<Vec2>()
                    / 4.0;
                let arm = arm.normalize_or(Vec2::X) * (arm.length() + radius) / 2.0;
                for k in 0..4 {
                    pull[cell[k] as usize] += center + turn[k].rotate(arm) - p[k];
                }
            }
            for v in 0..self.vertices.len() {
                if weight[v] <= 0.0 {
                    continue;
                }
                let p = self.vertices[v];
                let goal = targets[v].unwrap_or(p + pull[v] / self.around[v].len() as f32);
                self.try_move(v, (origin[v].lerp(goal, weight[v]) - p) * STEP);
            }
        }
    }

    /// Relaxa de leve a Malha em direção à curva suave que passa por `path`. Cantos de Células
    /// `fixed` não se movem.
    pub fn relax_to(&mut self, path: &[u32], fixed: &[bool], strength: f32, reach: f32) {
        let mut curve: Vec<Vec2> = path.iter().map(|&c| self.center(c)).collect();
        if curve.len() < 2 || strength <= 0.0 {
            return;
        }
        for _ in 0..4 {
            let old = curve.clone();
            for i in 1..old.len() - 1 {
                curve[i] = (old[i - 1] + old[i] * 2.0 + old[i + 1]) / 4.0;
            }
        }
        // Cada aresta que a Rua atravessa fica de través na curva, centrada nela.
        let mut goals = vec![(Vec2::ZERO, 0.0f32); self.vertices.len()];
        for (i, pair) in path.windows(2).enumerate() {
            let Some(k) = self.shared_edge(pair[0], pair[1]) else {
                continue;
            };
            let cell = self.cells[pair[0] as usize];
            let (a, b) = (cell[k] as usize, cell[(k + 1) % 4] as usize);
            let middle = (curve[i] + curve[i + 1]) / 2.0;
            let across = (curve[i + 1] - curve[i]).normalize_or(Vec2::X).perp();
            let edge = self.vertices[a] - self.vertices[b];
            let half = (edge.length() + self.size) / 4.0 * edge.dot(across).signum();
            for (v, goal) in [(a, middle + across * half), (b, middle - across * half)] {
                goals[v].0 += goal;
                goals[v].1 += 1.0;
            }
        }
        let targets: Vec<Option<Vec2>> = goals
            .iter()
            .map(|&(sum, n)| (n > 0.0).then(|| sum / n))
            .collect();
        let origin = self.vertices.clone();
        let weight: Vec<f32> = origin
            .iter()
            .zip(&self.around)
            .map(|(&p, around)| {
                if around.iter().any(|&c| fixed[c as usize]) {
                    return 0.0;
                }
                let distance = curve
                    .windows(2)
                    .map(|s| segment_distance(p, s[0], s[1]))
                    .fold(f32::MAX, f32::min);
                let half = self.size / 2.0;
                strength * (1.0 - (distance - half).max(0.0) / reach.max(1e-3)).max(0.0)
            })
            .collect();
        self.settle(40, &origin, &weight, &targets);
    }

    /// Passo por aresta de `from` na direção de `to`, pelo caminho mais curto.
    fn step_towards(&self, from: u32, to: u32) -> Option<u32> {
        let mut distance = vec![u32::MAX; self.cells.len()];
        distance[to as usize] = 0;
        let mut queue = std::collections::VecDeque::from([to]);
        while let Some(c) = queue.pop_front() {
            if c == from {
                break;
            }
            for n in self.neighbors[c as usize].into_iter().flatten() {
                if distance[n as usize] == u32::MAX {
                    distance[n as usize] = distance[c as usize] + 1;
                    queue.push_back(n);
                }
            }
        }
        let goal = self.center(to);
        self.neighbors[from as usize]
            .into_iter()
            .flatten()
            .min_by(|&a, &b| {
                let far = |c: u32| self.center(c).distance(goal);
                distance[a as usize]
                    .cmp(&distance[b as usize])
                    .then(far(a).total_cmp(&far(b)))
            })
    }
}

/// Traçado em andamento: as Células por onde o cursor passou, sempre vizinhas por aresta.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stroke {
    pub cells: Vec<u32>,
    last: Option<Vec2>,
    /// Guarda tudo por onde passou, com repetições, em vez de manter a Rua fina.
    brush: bool,
}

impl From<Vec<u32>> for Stroke {
    fn from(cells: Vec<u32>) -> Self {
        Self {
            cells,
            ..Self::default()
        }
    }
}

impl Stroke {
    /// Traçado de apagar e de pintar Lotes: vale cada Célula por onde o cursor passou.
    pub fn brush() -> Self {
        Self {
            brush: true,
            ..Self::default()
        }
    }

    /// Leva o traçado até `p` em linha reta. Se ela sai do mapa, para na borda.
    pub fn extend(&mut self, grid: &Grid, p: Vec2) {
        let start = self.last.unwrap_or(p);
        let steps = (start.distance(p) / 0.25).ceil().max(1.0);
        for i in 0..=steps as u32 {
            let at = start.lerp(p, i as f32 / steps);
            if at.abs().max_element() > HALF {
                return;
            }
            // O último ponto costuma cair na mesma Célula: evita procurar em todas.
            let same = self.cells.last().filter(|&&c| grid.contains(c, at));
            let Some(cell) = same.copied().or_else(|| grid.cell_at(at)) else {
                continue;
            };
            self.last = Some(at);
            while let Some(&tip) = self.cells.last()
                && tip != cell
            {
                match grid.step_towards(tip, cell) {
                    Some(next) => self.push(grid, next),
                    None => return,
                }
                if self.cells.last() == Some(&tip) {
                    return;
                }
            }
            if self.cells.is_empty() {
                self.cells.push(cell);
            }
        }
    }

    /// Voltar sobre os próprios passos os desfaz, e um desvio de uma ou duas Células é cortado:
    /// a Rua fica com uma Célula de largura mesmo com a mão tremida.
    fn push(&mut self, grid: &Grid, cell: u32) {
        if self.brush {
            self.cells.push(cell);
            return;
        }
        let recent = self.cells.len().saturating_sub(4);
        if let Some(i) = (recent..self.cells.len()).find(|&i| self.cells[i] == cell) {
            self.cells.truncate(i + 1);
            return;
        }
        if let Some(i) =
            (recent..self.cells.len()).find(|&i| grid.shared_edge(self.cells[i], cell).is_some())
        {
            self.cells.truncate(i + 1);
        }
        self.cells.push(cell);
    }
}
