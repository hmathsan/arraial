//! Malhador: funções puras de volume de voxels para quads e de quads para [`Mesh`].

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// Aresta de um voxel, em metros.
pub const VOXEL: f32 = 0.1;
/// Ids de material vão de 1 a `MATERIAL_SLOTS - 1`; 0 é vazio.
pub const MATERIAL_SLOTS: usize = 32;

/// Volume denso de ids de material. Fora dos limites é vazio.
#[derive(Clone, Debug)]
pub struct Volume {
    size: IVec3,
    data: Vec<u8>,
}

impl Volume {
    pub fn new(size: UVec3) -> Self {
        let data = vec![0; (size.x * size.y * size.z) as usize];
        Self {
            size: size.as_ivec3(),
            data,
        }
    }

    pub fn size(&self) -> IVec3 {
        self.size
    }

    fn index(&self, p: IVec3) -> Option<usize> {
        (p.cmpge(IVec3::ZERO).all() && p.cmplt(self.size).all())
            .then(|| (p.x + self.size.x * (p.y + self.size.y * p.z)) as usize)
    }

    /// Quanto o índice muda ao andar um voxel em cada eixo.
    fn strides(&self) -> [usize; 3] {
        let [x, y, _] = self.size.to_array().map(|v| v as usize);
        [1, x, x * y]
    }

    /// Uma linha de voxels em x, a partir de `p`, toda dentro dos limites.
    pub(crate) fn row(&self, p: IVec3, len: usize) -> &[u8] {
        let start = p
            .as_uvec3()
            .dot(UVec3::from(self.strides().map(|s| s as u32))) as usize;
        &self.data[start..start + len]
    }

    pub(crate) fn row_mut(&mut self, p: IVec3, len: usize) -> &mut [u8] {
        let start = p
            .as_uvec3()
            .dot(UVec3::from(self.strides().map(|s| s as u32))) as usize;
        &mut self.data[start..start + len]
    }

    pub fn get(&self, p: IVec3) -> u8 {
        self.index(p).map_or(0, |i| self.data[i])
    }

    pub fn set(&mut self, p: IVec3, material: u8) {
        if let Some(i) = self.index(p) {
            self.data[i] = material;
        }
    }
}

/// Direções das faces, na ordem +X, -X, +Y, -Y, +Z, -Z.
pub const DIRS: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

/// Retângulo de faces de mesmo material. Coordenadas em voxels de 10 cm, relativas ao miolo do
/// volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quad {
    /// Índice em [`DIRS`].
    pub dir: u8,
    pub material: u8,
    /// Canto mínimo da primeira célula (não do plano da face).
    pub min: IVec3,
    /// Extensão nos eixos `(eixo+1)%3` e `(eixo+2)%3`, em voxels.
    pub size: IVec2,
}

fn all_voxels(min: IVec3, size: IVec3) -> impl Iterator<Item = IVec3> {
    (0..size.z).flat_map(move |z| {
        (0..size.y).flat_map(move |y| (0..size.x).map(move |x| min + IVec3::new(x, y, z)))
    })
}

fn majority(count: &[u32; MATERIAL_SLOTS]) -> u8 {
    // Empate: o menor id, para ser determinístico.
    (1..MATERIAL_SLOTS).fold(0, |best, m| {
        if count[m] > if best == 0 { 0 } else { count[best] } {
            m
        } else {
            best
        }
    }) as u8
}

/// Funde o cubo `f³` em `min`: material visível por direção, ou `None` se vazio.
///
/// Sólido se qualquer voxel for sólido: assim paredes finas e telhados nunca somem, e o nível
/// grosso contém o fino (o que garante bordas sem frestas entre níveis).
pub(crate) fn fuse(vol: &Volume, min: IVec3, f: i32) -> Option<[u8; 6]> {
    // A maioria dos cubos é só ar: sai antes de contar.
    let inside = min.cmpge(IVec3::ZERO).all() && (min + f).cmple(vol.size).all();
    let mut rows = (0..f * f).map(|i| min + IVec3::new(0, i % f, i / f));
    if inside && rows.all(|p| vol.row(p, f as usize).iter().all(|&m| m == 0)) {
        return None;
    }
    let mut all = [0u32; MATERIAL_SLOTS];
    let mut visible = [[0u32; MATERIAL_SLOTS]; 6];
    let mut solid = false;
    // Com uma folga em volta, dispensa conferir limites.
    let padded = min.cmpge(IVec3::ONE).all() && (min + f).cmplt(vol.size).all();
    let strides = vol.strides();
    for p in all_voxels(min, IVec3::splat(f)) {
        let i = p.as_uvec3().dot(UVec3::from(strides.map(|s| s as u32))) as usize;
        let m = if padded { vol.data[i] } else { vol.get(p) } as usize % MATERIAL_SLOTS;
        if m == 0 {
            continue;
        }
        solid = true;
        all[m] += 1;
        for (d, dir) in DIRS.iter().enumerate() {
            let next = if !padded {
                vol.get(p + *dir)
            } else if d.is_multiple_of(2) {
                vol.data[i + strides[d / 2]]
            } else {
                vol.data[i - strides[d / 2]]
            };
            if next == 0 {
                visible[d][m] += 1;
            }
        }
    }
    solid.then(|| {
        // Sem face visível nesta direção, vale o visível no cubo todo; enterrado, o mais comum.
        let mut any = [0u32; MATERIAL_SLOTS];
        for v in &visible {
            any.iter_mut().zip(v).for_each(|(a, b)| *a += b);
        }
        let fallback = match majority(&any) {
            0 => majority(&all),
            m => m,
        };
        visible.map(|v| match majority(&v) {
            0 => fallback,
            m => m,
        })
    })
}

/// Malha o miolo de `vol` (o volume menos `pad` voxels em cada lado) no nível `level`
/// (cubos de `1 << level` voxels). Os `pad` voxels de borda só servem para esconder faces.
///
/// Na borda do miolo, uma face só some se os voxels de 10 cm vizinhos cobrirem a face inteira.
/// Assim a malha não depende do nível do vizinho e não abre fresta em nenhuma combinação.
pub fn mesh_volume(vol: &Volume, pad: i32, level: u8) -> Vec<Quad> {
    let f = 1 << level;
    let core = vol.size - IVec3::splat(2 * pad);
    let cells = (core + IVec3::splat(f - 1)) / f;
    let strides = IVec3::new(1, cells.x, cells.x * cells.y);
    let direct = f == 1 && pad == 1;
    let grid: Vec<Option<[u8; 6]>> = all_voxels(IVec3::ZERO, cells)
        .take(if direct { 0 } else { usize::MAX })
        .map(|c| {
            let min = c * f + IVec3::splat(pad);
            if f == 1 {
                let m = vol.get(min);
                (m != 0).then_some([m; 6])
            } else {
                fuse(vol, min, f)
            }
        })
        .collect();
    let cell = |c: IVec3| grid[c.dot(strides) as usize];

    let mut quads = Vec::new();
    let mut mask = Vec::new();
    for (d, dir) in DIRS.iter().enumerate() {
        let a = d / 2;
        let (u, v) = ((a + 1) % 3, (a + 2) % 3);
        let (nu, nv) = (cells[u] as usize, cells[v] as usize);
        for slice in 0..cells[a] {
            let at = |i: usize, j: usize| {
                let mut c = IVec3::ZERO;
                c[a] = slice;
                c[u] = i as i32;
                c[v] = j as i32;
                c
            };
            mask.clear();
            if direct {
                // O caso do jogo, sem conferir limites: todo vizinho está no volume.
                let strides = vol.strides();
                let first = at(0, 0) + 1;
                let first = first.x as usize * strides[0]
                    + first.y as usize * strides[1]
                    + first.z as usize * strides[2];
                for j in 0..nv {
                    let row = first + j * strides[v];
                    mask.extend((0..nu).map(|i| {
                        let here = row + i * strides[u];
                        let next = if d.is_multiple_of(2) {
                            here + strides[a]
                        } else {
                            here - strides[a]
                        };
                        if vol.data[next] == 0 {
                            vol.data[here]
                        } else {
                            0
                        }
                    }));
                }
                if mask.iter().all(|&m| m == 0) {
                    continue;
                }
            } else {
                for j in 0..nv {
                    for i in 0..nu {
                        let c = at(i, j);
                        let Some(materials) = cell(c) else {
                            mask.push(0);
                            continue;
                        };
                        let n = c + *dir;
                        let hidden = if n[a] >= 0 && n[a] < cells[a] {
                            cell(n).is_some()
                        } else {
                            let mut min = c * f + IVec3::splat(pad);
                            min[a] += if d.is_multiple_of(2) { f } else { -1 };
                            let mut size = IVec3::splat(f);
                            size[a] = 1;
                            all_voxels(min, size).all(|p| vol.get(p) != 0)
                        };
                        mask.push(if hidden { 0 } else { materials[d] });
                    }
                }
            }
            // Fusão gulosa: estende em u, depois em v.
            for j in 0..nv {
                let mut i = 0;
                while i < nu {
                    let m = mask[i + nu * j];
                    if m == 0 {
                        i += 1;
                        continue;
                    }
                    let mut w = 1;
                    while i + w < nu && mask[i + w + nu * j] == m {
                        w += 1;
                    }
                    let mut h = 1;
                    while j + h < nv && mask[i + nu * (j + h)..][..w].iter().all(|&x| x == m) {
                        h += 1;
                    }
                    for row in j..j + h {
                        mask[i + nu * row..][..w].fill(0);
                    }
                    quads.push(Quad {
                        dir: d as u8,
                        material: m,
                        min: at(i, j) * f,
                        size: IVec2::new(w as i32, h as i32) * f,
                    });
                    i += w;
                }
            }
        }
    }
    quads
}

/// Converte quads em malha. `origin` é a posição, em voxels, do canto do miolo; `f` é a aresta do
/// cubo do nível. `offset` desloca os vértices, em metros.
///
/// UV0 = coordenadas da célula no plano da face; UV1 = (célula no eixo da face, material*4 + eixo).
/// O shader tira daí a variação de cor fixa de cada voxel.
pub fn build_mesh(quads: &[Quad], origin: IVec3, f: i32, offset: Vec3) -> Mesh {
    let n = quads.len() * 4;
    let mut positions = Vec::with_capacity(n);
    let mut normals = Vec::with_capacity(n);
    let mut uvs = Vec::with_capacity(n);
    let mut uvs_b = Vec::with_capacity(n);
    let mut indices = Vec::with_capacity(quads.len() * 6);
    for q in quads {
        let d = q.dir as usize;
        let a = d / 2;
        let (u, v) = ((a + 1) % 3, (a + 2) % 3);
        let min = origin + q.min;
        let slice = min[a].div_euclid(f);
        let base = positions.len() as u32;
        for (du, dv) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
            let mut p = min;
            p[a] += if d.is_multiple_of(2) { f } else { 0 };
            p[u] += du * q.size.x;
            p[v] += dv * q.size.y;
            positions.push((p.as_vec3() * VOXEL + offset).to_array());
            normals.push(DIRS[d].as_vec3().to_array());
            uvs.push([p[u].div_euclid(f) as f32, p[v].div_euclid(f) as f32]);
            uvs_b.push([
                slice as f32 + 0.5,
                (q.material as usize * 4 + a) as f32 + 0.5,
            ]);
        }
        let order = if d.is_multiple_of(2) {
            [0, 1, 2, 0, 2, 3]
        } else {
            [0, 2, 1, 0, 3, 2]
        };
        indices.extend(order.map(|i| base + i));
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, uvs_b)
    .with_inserted_indices(Indices::U32(indices));
    if !quads.is_empty() {
        // Posições ficam em f32: comprimidas pela AABB de cada malha, vizinhos discordariam.
        mesh.compress_normals().expect("normais f32x3");
        mesh.compress_uv0().expect("uv f32x2");
        mesh.compress_uv1().expect("uv f32x2");
        mesh.compress_indices();
    }
    mesh
}

/// Memória de vídeo de uma malha (vértices + índices), em bytes.
pub fn mesh_bytes(mesh: &Mesh) -> usize {
    let index_size = match mesh.indices() {
        Some(Indices::U16(i)) => i.len() * 2,
        Some(Indices::U32(i)) => i.len() * 4,
        None => 0,
    };
    mesh.count_vertices() * mesh.get_vertex_size() as usize + index_size
}
