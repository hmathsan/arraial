// O que o compute do GI e o shader de voxel compartilham. O traçado de raios fica só em `trace`.

const SOLID: u32 = 0x80000000u;
const BRICK: i32 = 4;
const FLAG_GI: u32 = 1u;
const FLAG_AO: u32 = 2u;

struct GiParams {
    // Tamanho da cópia grosseira, em células.
    dims: vec3<i32>,
    // Aresta da célula, em metros.
    cell: f32,
    // Canto mínimo da cópia, em metros.
    origin: vec3<f32>,
    flags: u32,
    sky_zenith: vec4<f32>,
    sky_horizon: vec4<f32>,
    // Tamanho da cópia, em metros.
    size: vec3<f32>,
    ao_radius: f32,
    ao_strength: f32,
}

struct Probe {
    // Luz média que chega a uma face virada para cada direção (+X, -X, +Y, -Y, +Z, -Z), em rgb9e5.
    faces: array<u32, 6>,
    // 0 a 1: quanto do sol o ponto vê.
    sun: f32,
    // Célula a que os valores acima se referem; se mudou, o ponto é novo.
    cell: u32,
}

fn face_normal(face: u32) -> vec3<i32> {
    var n = vec3<i32>(0);
    n[face / 2u] = 1 - 2 * i32(face % 2u);
    return n;
}

fn sky(params: GiParams, dir: vec3<f32>) -> vec3<f32> {
    // Abaixo do horizonte só se olha para fora do mapa.
    let up = sqrt(max(dir.y, 0.0));
    return mix(params.sky_horizon.rgb, params.sky_zenith.rgb, up) * select(1.0, 0.5, dir.y < 0.0);
}

struct Hit {
    // Célula sólida atingida; `value` é 0 se o raio não acertou nada.
    cell: vec3<i32>,
    value: u32,
    // Face da célula por onde o raio entrou.
    face: u32,
    distance: f32,
}

// Traça um raio na cópia grosseira. `origin` e `range` em células, com a origem em uma célula de ar.
// Blocos de 4x4x4 células vazias são saltados de uma vez.
fn trace(
    cells: texture_3d<u32>,
    bricks: texture_3d<u32>,
    dims: vec3<i32>,
    origin: vec3<f32>,
    dir: vec3<f32>,
    range: f32,
) -> Hit {
    var hit = Hit(vec3<i32>(0), 0u, 0u, range);
    let inverse = 1.0 / select(dir, vec3<f32>(1e-7), abs(dir) < vec3<f32>(1e-7));
    let positive = inverse > vec3<f32>(0.0);
    var cell = vec3<i32>(floor(origin));
    var t = 0.0;
    var axis = 1u;
    for (var i = 0; i < 256; i++) {
        if any(cell < vec3<i32>(0)) || any(cell >= dims) || t > range {
            return hit;
        }
        var size = BRICK;
        if textureLoad(bricks, cell / BRICK, 0).r != 0u {
            size = 1;
            let value = textureLoad(cells, cell, 0).r;
            if (value & SOLID) != 0u {
                hit.cell = cell;
                hit.value = value;
                hit.face = axis * 2u + select(0u, 1u, positive[axis]);
                hit.distance = t;
                return hit;
            }
        }
        let low = cell / size * size;
        let high = low + size;
        let exits = (vec3<f32>(select(low, high, positive)) - origin) * inverse;
        t = min(exits.x, min(exits.y, exits.z));
        axis = select(select(2u, 1u, exits.y <= t), 0u, exits.x <= t);
        // No eixo de saída o passo é exato; nos outros, o arredondamento não pode sair do bloco.
        cell = clamp(vec3<i32>(floor(origin + dir * t)), low, high - 1);
        cell[axis] = select(low[axis] - 1, high[axis], positive[axis]);
    }
    return hit;
}
