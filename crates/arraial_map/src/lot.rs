//! Lotes (core-05): conjuntos de Células vizinhas que recebem uma Construção cada.

use std::collections::BTreeMap;
use std::fmt;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{Action, Map};

/// Arestas viradas a até 45 graus de uma direção contam como o mesmo lado do Lote.
const SAME_SIDE: f32 = std::f32::consts::FRAC_1_SQRT_2;
/// Abaixo disto a aresta não acompanha a Rua: é a ponta de um beco, que chega de frente.
const HEAD_ON: f32 = 0.3;

/// Knobs da core-05. O app os recarrega de `assets/config/lot.ron`. Só limitam o que o player pode
/// confirmar: mudar um deles nunca apaga um Lote pronto.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LotKnobs {
    pub min_cells: usize,
    pub max_cells: usize,
    /// Diferença máxima entre o canto mais alto e o mais baixo, em metros.
    pub max_rise: f32,
    /// Espessura do contorno e do lado da Fachada, em pixels.
    pub line_width: f32,
    pub facade_width: f32,
    /// Cores em sRGB, de 0 a 1.
    pub color: [f32; 3],
    pub facade_color: [f32; 3],
    pub invalid_color: [f32; 3],
}

impl Default for LotKnobs {
    fn default() -> Self {
        Self {
            min_cells: 2,
            max_cells: 40,
            max_rise: 3.0,
            line_width: 4.0,
            facade_width: 9.0,
            color: [1.0, 0.95, 0.75],
            facade_color: [0.2, 0.75, 1.0],
            invalid_color: [1.0, 0.2, 0.12],
        }
    }
}

impl LotKnobs {
    pub fn validate(&self) -> Result<(), String> {
        if self.min_cells < 1 || self.max_cells < self.min_cells {
            return Err("min_cells e max_cells pedem 1 <= mínimo <= máximo".into());
        }
        let colors = [self.color, self.facade_color, self.invalid_color];
        for (name, value, min, max) in [
            ("max_rise", self.max_rise, 0.1, 10.0),
            ("line_width", self.line_width, 0.5, 30.0),
            ("facade_width", self.facade_width, 0.5, 30.0),
        ]
        .into_iter()
        .chain(colors.as_flattened().iter().map(|&c| ("cor", c, 0.0, 1.0)))
        {
            // `contains` é falso para NaN.
            if !(min..=max).contains(&value) {
                return Err(format!("{name} = {value} fora de {min}..={max}"));
            }
        }
        Ok(())
    }
}

/// O tipo da Construção de um Lote. No core só existe a casa térrea, feita na core-06.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Building {
    #[default]
    House,
}

/// O período que decide materiais e formas de uma Construção. No core só existe um.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Era {
    #[default]
    Colonial,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lot {
    /// Em ordem crescente, ligadas por arestas.
    pub cells: Vec<u32>,
    pub building: Building,
    pub era: Era,
    /// Decide tudo que é sorteado na Construção. Acompanha o Lote quando ele é editado.
    pub seed: u32,
}

/// O lado de um Lote voltado para a Rua. Sai do mapa a cada vez: nunca é guardado.
#[derive(Clone, Debug, PartialEq)]
pub struct Facade {
    /// Arestas `(Célula, k)` do Lote que tocam a Rua deste lado.
    pub edges: Vec<(u32, usize)>,
    /// Para onde a Construção olha, em (x, z).
    pub direction: Vec2,
}

/// Por que uma mudança não pode ser confirmada.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Problem {
    Split,
    Small {
        cells: usize,
        min: usize,
    },
    Large {
        cells: usize,
        max: usize,
    },
    Steep {
        rise: f32,
        max: f32,
    },
    /// A Rua passaria por cima de um Lote.
    Occupied,
    /// Uma Rua ao lado mudaria tanto o chão que um Lote pronto ficaria inclinado demais.
    Tilted {
        rise: f32,
        max: f32,
    },
}

/// O que uma ação faria: o mapa com ela e, se não puder ser confirmada, o motivo e os Lotes em que
/// ele está. O mapa continua o de antes se nem a prévia for possível.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub map: Map,
    pub problem: Option<(Problem, Vec<u32>)>,
}

/// Sem acentos: a fonte padrão do Bevy não os tem.
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Split => write!(f, "Partiria o Lote em dois"),
            Self::Small { cells, min } => {
                write!(f, "Pequeno demais: tem {cells}, precisa de {min}")
            }
            Self::Large { cells, max } => {
                write!(f, "Grande demais: tem {cells}, o limite vai a {max}")
            }
            Self::Steep { rise, max } => {
                write!(
                    f,
                    "Inclinado demais: {rise:.1} m, o limite vai a {max:.1} m"
                )
            }
            Self::Occupied => write!(f, "Ha um Lote no caminho: remova ou reduza ele antes"),
            Self::Tilted { rise, max } => {
                write!(
                    f,
                    "Inclinaria demais um Lote: {rise:.1} m, o limite vai a {max:.1} m"
                )
            }
        }
    }
}

impl Map {
    pub fn lots(&self) -> &BTreeMap<u32, Lot> {
        &self.lots
    }

    pub fn lot_at(&self, cell: u32) -> Option<u32> {
        self.lot_of[cell as usize]
    }

    /// Troca as Células de um Lote. Recusa o que é impossível no mapa: Rua, outro Lote ou Células
    /// separadas. Os limites de tamanho e desnível são de [`Map::lot_problem`].
    pub(crate) fn set_lot(&mut self, lot: u32, cells: &mut Vec<u32>) -> bool {
        cells.sort_unstable();
        cells.dedup();
        let free = |&c: &u32| {
            (c as usize) < self.street.len()
                && !self.is_street(c)
                && self.lot_at(c).is_none_or(|l| l == lot)
        };
        let old = self.lots.get(&lot).map_or(&[][..], |l| &l.cells);
        if old == &cells[..] || !cells.iter().all(free) || !self.is_connected(cells) {
            return false;
        }
        for &c in old {
            self.lot_of[c as usize] = None;
        }
        for &c in cells.iter() {
            self.lot_of[c as usize] = Some(lot);
        }
        if cells.is_empty() {
            self.lots.remove(&lot);
        } else {
            // O número de um Lote removido volta a ser usado; o da ação, nunca.
            let created = self.actions.len() as u32;
            let seed = crate::noise::scramble(self.knobs.seed, created);
            let entry = self.lots.entry(lot).or_insert(Lot {
                cells: vec![],
                building: Building::default(),
                era: Era::default(),
                seed,
            });
            entry.cells = cells.clone();
        }
        true
    }

    fn is_connected(&self, cells: &[u32]) -> bool {
        cells
            .first()
            .is_none_or(|&c| self.grid.connected(c, cells).len() == cells.len())
    }

    /// O Lote que um traçado pinta e as Células com que ele fica. Aumenta o Lote onde o traçado
    /// começa ou cria outro. Rua e outros Lotes são pulados, e o que fica do outro lado deles não
    /// entra.
    pub fn painted(&self, stroke: &[u32]) -> Option<(u32, Vec<u32>)> {
        let &start = stroke.iter().find(|&&c| !self.is_street(c))?;
        let lot = self
            .lot_at(start)
            .unwrap_or_else(|| self.lots.last_key_value().map_or(0, |(&last, _)| last + 1));
        let mut cells = self.lots.get(&lot).map_or(vec![], |l| l.cells.clone());
        let free = |&c: &u32| !self.is_street(c) && self.lot_at(c).is_none();
        cells.extend(stroke.iter().copied().filter(free));
        cells.sort_unstable();
        cells.dedup();
        Some((lot, self.grid.connected(start, &cells)))
    }

    /// O primeiro Lote que um traçado toca e as Células que sobram nele.
    pub fn trimmed(&self, stroke: &[u32]) -> Option<(u32, Vec<u32>)> {
        let lot = stroke.iter().find_map(|&c| self.lot_at(c))?;
        let mut cells = self.lots[&lot].cells.clone();
        cells.retain(|c| !stroke.contains(c));
        Some((lot, cells))
    }

    /// Por que um Lote com estas Células (em ordem crescente) não pode ser confirmado. Nenhuma
    /// Célula é remover o Lote: sempre pode.
    pub fn lot_problem(&self, knobs: &LotKnobs, cells: &[u32]) -> Option<Problem> {
        let (min, max) = (knobs.min_cells, knobs.max_cells);
        let heights = || {
            let corners = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
            cells
                .iter()
                .flat_map(move |&c| corners.map(|uv| self.point(c, uv).y))
        };
        let rise = heights().fold(f32::MIN, f32::max) - heights().fold(f32::MAX, f32::min);
        let count = cells.len();
        if count == 0 {
            None
        } else if !self.is_connected(cells) {
            Some(Problem::Split)
        } else if count < min {
            Some(Problem::Small { cells: count, min })
        } else if count > max {
            Some(Problem::Large { cells: count, max })
        } else if rise > knobs.max_rise {
            let max = knobs.max_rise;
            Some(Problem::Steep { rise, max })
        } else {
            None
        }
    }

    /// Experimenta uma ação sem mudar este mapa. A prévia e a confirmação usam a mesma conta.
    pub fn preview(&self, knobs: &LotKnobs, action: Action) -> Outcome {
        let problem = match &action {
            Action::Build { lot, cells } => self.lot_problem(knobs, cells).map(|p| (p, vec![*lot])),
            Action::Draw(cells) => {
                let mut lots: Vec<u32> = cells.iter().filter_map(|&c| self.lot_at(c)).collect();
                lots.sort_unstable();
                lots.dedup();
                (!lots.is_empty()).then_some((Problem::Occupied, lots))
            }
            Action::Erase(_) | Action::Vary(_) => None,
        };
        let street = matches!(action, Action::Draw(_) | Action::Erase(_));
        let mut map = self.clone();
        map.apply(action);
        let problem = problem.or_else(|| {
            // Um Lote que já não cabia nos limites, porque os knobs mudaram, não trava as Ruas.
            let tilted = |lot: &Lot| match map.lot_problem(knobs, &lot.cells)? {
                Problem::Steep { rise, max } => {
                    let before = self.lot_problem(knobs, &lot.cells);
                    before.is_none().then_some(Problem::Tilted { rise, max })
                }
                _ => None,
            };
            let lots = self.lots.iter().filter(|_| street);
            let bad: Vec<(Problem, u32)> = lots
                .filter_map(|(&id, lot)| Some((tilted(lot)?, id)))
                .collect();
            let first = bad.first()?.0;
            Some((first, bad.into_iter().map(|b| b.1).collect()))
        });
        Outcome { map, problem }
    }

    /// O lado de `cells` com mais metros encostados em Ruas, se tocar alguma. Cada aresta olha na
    /// direção que atravessa o caminho da Rua, e não na dela própria: em uma diagonal, a escadinha
    /// de Células é um lado só; em uma esquina, cada Rua é um lado.
    pub fn facade(&self, cells: &[u32]) -> Option<Facade> {
        let touching: Vec<((u32, usize), Vec2, f32)> = cells
            .iter()
            .flat_map(|&c| (0..4).map(move |k| (c, k)))
            .filter_map(|(c, k)| {
                let street = self.grid.neighbors[c as usize][k].filter(|&n| self.is_street(n))?;
                let corners = self.grid.corners(c);
                let (a, b) = (corners[k], corners[(k + 1) % 4]);
                let outward = -(b - a).normalize().perp();
                let near = |s: &[Vec2; 2]| crate::grid::segment_distance((a + b) / 2.0, s[0], s[1]);
                let across = self
                    .track(street)
                    .into_iter()
                    .filter(|s| s[0] != s[1])
                    .min_by(|s, t| near(s).total_cmp(&near(t)))
                    .map_or(outward, |[a, b]| (b - a).normalize().perp());
                let facing = across.dot(outward);
                let direction = if facing.abs() < HEAD_ON {
                    outward
                } else {
                    across * facing.signum()
                };
                Some(((c, k), direction, a.distance(b)))
            })
            .collect();
        let side = |d: Vec2| touching.iter().filter(move |t| t.1.dot(d) >= SAME_SIDE);
        // Empate: a primeira aresta, na ordem das Células.
        let mut best: Option<(f32, Vec2)> = None;
        for &(_, d, _) in &touching {
            let contact = side(d).map(|t| t.2).sum::<f32>();
            if best.is_none_or(|(most, _)| contact > most + 1e-3) {
                best = Some((contact, d));
            }
        }
        let (_, d) = best?;
        Some(Facade {
            edges: side(d).map(|t| t.0).collect(),
            direction: side(d).map(|t| t.1 * t.2).sum::<Vec2>().normalize_or(d),
        })
    }
}
