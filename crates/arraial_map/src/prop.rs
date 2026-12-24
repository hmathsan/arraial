//! Props: modelos prontos no formato `.vox` do MagicaVoxel, com voxels de 10 cm (core-06).
//!
//! O índice de cor de cada voxel é o id do material em `assets/config/voxel.ron`. No MagicaVoxel o
//! eixo Z aponta para cima; aqui é o Y.

use std::f32::consts::TAU;
use std::sync::LazyLock;

use bevy::prelude::*;

use crate::noise::Rng;
use crate::{LEAF, WOOD};

/// Um volume pequeno de voxels, apoiado em `y = 0`.
#[derive(Clone, Debug, PartialEq)]
pub struct Prop {
    pub name: &'static str,
    pub size: IVec3,
    voxels: Vec<u8>,
}

/// Os modelos de `assets/props`, na ordem em que o Quintal os sorteia.
pub static PROPS: LazyLock<Vec<Prop>> = LazyLock::new(|| {
    [
        (
            "barril",
            &include_bytes!("../../../assets/props/barril.vox")[..],
        ),
        ("banco", include_bytes!("../../../assets/props/banco.vox")),
        ("vaso", include_bytes!("../../../assets/props/vaso.vox")),
        ("lenha", include_bytes!("../../../assets/props/lenha.vox")),
        ("poco", include_bytes!("../../../assets/props/poco.vox")),
    ]
    .into_iter()
    .map(|(name, bytes)| Prop::parse(name, bytes).unwrap_or_else(|e| panic!("{name}.vox: {e}")))
    .collect()
});

impl Prop {
    fn empty(name: &'static str, size: IVec3) -> Self {
        let voxels = vec![0; size.element_product() as usize];
        Self { name, size, voxels }
    }

    /// Material em `p`; 0 fora do volume.
    pub fn get(&self, p: IVec3) -> u8 {
        if p.cmplt(IVec3::ZERO).any() || p.cmpge(self.size).any() {
            return 0;
        }
        self.voxels[self.index(p)]
    }

    fn index(&self, p: IVec3) -> usize {
        (p.x + self.size.x * (p.y + self.size.y * p.z)) as usize
    }

    /// Lê o primeiro modelo de um arquivo `.vox`.
    fn parse(name: &'static str, bytes: &[u8]) -> Result<Self, String> {
        let int = |at: usize| -> Result<usize, String> {
            let bytes = bytes.get(at..at + 4).ok_or("arquivo cortado")?;
            Ok(u32::from_le_bytes(bytes.try_into().unwrap()) as usize)
        };
        if bytes.get(..4) != Some(b"VOX ") {
            return Err("não é um arquivo .vox".into());
        }
        // Cabeçalho do arquivo e do bloco MAIN; os outros blocos vêm dentro dele.
        let mut at = 8 + 12;
        let mut prop: Option<Self> = None;
        while at + 12 <= bytes.len() {
            let (id, content) = (&bytes[at..at + 4], int(at + 4)?);
            let start = at + 12;
            match id {
                b"SIZE" if prop.is_none() => {
                    let size = [int(start)?, int(start + 8)?, int(start + 4)?];
                    if size.iter().any(|&s| s == 0 || s > 256) {
                        return Err("tamanho inválido".into());
                    }
                    prop = Some(Self::empty(name, IVec3::from_array(size.map(|s| s as i32))));
                }
                b"XYZI" => {
                    let mut prop = prop.ok_or("XYZI antes de SIZE")?;
                    let count = int(start)?;
                    let voxels = bytes
                        .get(start + 4..start + 4 + count * 4)
                        .ok_or("arquivo cortado")?;
                    for v in voxels.chunks_exact(4) {
                        let p = IVec3::new(v[0].into(), v[2].into(), v[1].into());
                        if p.cmpge(prop.size).any() {
                            return Err("voxel fora do modelo".into());
                        }
                        let i = prop.index(p);
                        prop.voxels[i] = v[3];
                    }
                    return Ok(prop);
                }
                _ => {}
            }
            at = start + content + int(at + 8)?;
        }
        Err("sem voxels".into())
    }

    /// Girado `quarters` vezes 90 graus.
    pub fn turned(&self, quarters: u32) -> Self {
        let mut prop = self.clone();
        for _ in 0..quarters % 4 {
            let old = prop.clone();
            prop = Self::empty(self.name, old.size.zyx());
            for z in 0..old.size.z {
                for y in 0..old.size.y {
                    for x in 0..old.size.x {
                        let i = prop.index(IVec3::new(old.size.z - 1 - z, y, x));
                        prop.voxels[i] = old.get(IVec3::new(x, y, z));
                    }
                }
            }
        }
        prop
    }

    /// Uma árvore de quintal, diferente a cada seed.
    pub(crate) fn tree(seed: u32) -> Self {
        let mut rng = Rng::new(seed, 71);
        let reach = 13 + (rng.unit() * 5.0) as i32;
        let trunk = 15 + (rng.unit() * 6.0) as i32;
        let size = IVec3::new(reach * 2, trunk + reach * 2 - 2, reach * 2);
        let mut prop = Self::empty("arvore", size);
        let r = reach as f32;
        let tufts: Vec<(Vec3, f32)> = (0..7)
            .map(|i| {
                let angle = i as f32 * TAU / 6.0 + rng.unit();
                let ring = if i == 0 { 0.0 } else { r * 0.42 };
                let height = trunk as f32
                    + r * if i == 0 {
                        1.05
                    } else {
                        0.6 + 0.45 * rng.unit()
                    };
                let center = Vec3::new(r + angle.cos() * ring, height, r + angle.sin() * ring);
                (center, r * (0.46 + 0.1 * rng.unit()))
            })
            .collect();
        for z in 0..size.z {
            for y in 0..size.y {
                for x in 0..size.x {
                    let voxel = IVec3::new(x, y, z);
                    let p = voxel.as_vec3() + 0.5;
                    // Ruído em cubos de 20 cm: a 10 cm a copa teria faces demais.
                    let c = voxel / 2;
                    let noise =
                        Rng::new(seed ^ (c.x + 64 * (c.y + 64 * c.z)) as u32, 72).unit() * 0.28;
                    let leaf = tufts
                        .iter()
                        .position(|&(center, radius)| p.distance(center) < radius * (0.84 + noise));
                    let i = prop.index(voxel);
                    if let Some(tuft) = leaf {
                        prop.voxels[i] = LEAF + (tuft % 2) as u8;
                    } else if (p.xz() - r).length() < 1.6 && y < trunk + reach / 2 {
                        prop.voxels[i] = WOOD;
                    }
                }
            }
        }
        prop
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modelos_sao_lidos_e_giram_sem_perder_voxels() {
        let materials = arraial_voxel::VoxelKnobs::default().materials.len() as u8;
        for prop in PROPS.iter() {
            assert!(prop.voxels.iter().all(|&v| v <= materials), "{}", prop.name);
            let count = |p: &Prop| p.voxels.iter().filter(|&&v| v != 0).count();
            assert!(count(prop) > 20, "{}", prop.name);
            assert_eq!(count(&prop.turned(1)), count(prop));
            assert_eq!(&prop.turned(4), prop);
            assert_eq!(&prop.turned(1).turned(3), prop);
        }
        assert_ne!(Prop::tree(1), Prop::tree(2));
        assert!(Prop::parse("x", b"VOX ").is_err());
        assert!(Prop::parse("x", b"nada").is_err());
    }
}
