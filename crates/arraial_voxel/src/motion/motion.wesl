// Põe cada voxel que se move na casa dele neste tick (core-12). A malha só traz o número do voxel e
// o do canto; a exceção é a superfície do rio, que traz a posição.
import bevy_pbr::render::mesh_functions::{get_tag, get_world_from_local};
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_world_to_clip;
@if(PREPASS_PIPELINE) import bevy_pbr::prepass::io::VertexOutput;
@else import bevy_pbr::render::forward_io::VertexOutput;

const VOXEL: f32 = 0.1;
// Iguais às constantes de mesmo nome em Rust.
const PATCH_WORDS: u32 = 3073u;
const MAP: i32 = 640;
const WIND_CELL: i32 = 8;
const DEGREE: u32 = 85u;
const PHASES: u32 = 16u;
const KINDS: u32 = 3u;
// O fragment lê o material de cada casa na textura do rio.
const WATER: u32 = 31u;

const SIDES = array<vec3<i32>, 4>(
    vec3(1, 0, 0), vec3(0, 0, 1), vec3(-1, 0, 0), vec3(0, 0, -1),
);

@group(constants::MATERIAL_BIND_GROUP) @binding(110) var<storage, read> grass: array<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(111) var<storage, read> leaves: array<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(112) var<storage, read> trees: array<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(113) var<storage, read> raised: array<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(114) var wind: texture_2d<u32>;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
}

// Um voxel: a casa onde está e a casa de origem, que dá a cor dele. Material 0 não se desenha.
struct Cell {
    at: vec3<i32>,
    home: vec3<i32>,
    material: u32,
    // Tamanho em casas: 1, menos no que se vê de longe.
    size: vec3<f32>,
}

const NONE = Cell(vec3(0), vec3(0), 0u, vec3(0.0));

fn grass_cell(origin: vec3<i32>, tile: u32, i: u32) -> Cell {
    let slot = tile * PATCH_WORDS;
    let head = grass[slot];
    if i >= (head & 0x7fffu) {
        return NONE;
    }
    let word = grass[slot + 1u + i];
    let up = (word >> 18u) & 3u;
    let foot = vec3<i32>(vec3(word, word >> 12u, word >> 6u) & vec3(63u));
    let base = i32(head >> 16u) - 64;
    let home = origin + foot + vec3(0, base + i32(up), 0);
    let blow = textureLoad(wind, (home.xz + MAP) / WIND_CELL, 0).rg;
    let bend = min(min((blow.r + (word >> 27u)) / DEGREE, 2u), up);
    var material = select(19u, 1u, up == 0u);
    if bend > 0u && ((word >> 20u) & 1u) == 1u {
        material = 20u;
    }
    var at = home + SIDES[blow.g & 3u] * i32(bend);
    var size = vec3(1.0);
    if (head & 0x8000u) != 0u {
        // De longe, o tufo inteiro.
        at.y -= i32(up);
        size.y += f32(up);
    }
    return Cell(at, home, material, size);
}

fn leaf_cell(origin: vec3<i32>, tag: u32, i: u32) -> Cell {
    let tree = trees[tag & 0xffffu];
    // De longe, as folhas em blocos de duas casas, que vêm depois das outras.
    let far = tag >> 29u;
    let slot = 1u + (((tree >> 16u) + far * KINDS) * leaves[0] + i) * 2u;
    let a = leaves[slot];
    let b = leaves[slot + 1u];
    if a == 0xffffffffu {
        return NONE;
    }
    let cell = vec3<i32>(vec3(a & 127u, (a >> 14u) & 63u, (a >> 7u) & 127u)) - vec3(64, 0, 64);
    let home = origin + cell * i32(1u + far);
    let side = (tree >> 5u) & 3u;
    let phase = (tree >> 7u) & 15u;
    let wave = (b >> (side * 4u)) & 15u;
    var hop = 0u;
    if ((b >> 16u) & 15u) < (tree & 31u) && (phase + wave) % PHASES < ((tree >> 11u) & 31u) {
        hop = (a >> (20u + side * 3u)) & 7u;
    }
    var way = vec3(0);
    switch hop {
        case 1u: { way = SIDES[side]; }
        case 2u: { way = vec3(0, -1, 0); }
        case 3u: { way = SIDES[(side + 1u) % 4u]; }
        case 4u: { way = SIDES[(side + 3u) % 4u]; }
        default: {}
    }
    // Mesmo um bloco anda uma casa só.
    return Cell(home + way, home, (b >> 20u) & 31u, vec3(f32(1u + far)));
}

fn raised_cell(origin: vec3<i32>, i: u32) -> Cell {
    if i >= raised[0] {
        return NONE;
    }
    let word = raised[1u + i];
    let at = origin + vec3<i32>(vec3(word & 2047u, 0u, (word >> 11u) & 2047u));
    return Cell(at, at, word >> 22u, vec3(1.0));
}

@vertex
fn vertex(in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let tag = get_tag(in.instance_index);
    let kind = tag >> 30u;
    let index = tag & 0x3fffffffu;
    let origin = vec3<i32>(round(get_world_from_local(in.instance_index)[3].xyz / VOXEL));

    var position: vec3<f32>;
    var normal = vec3(0.0, 1.0, 0.0);
    var uv: vec2<f32>;
    var uv_b: vec2<f32>;
    if kind == 2u {
        position = vec3<f32>(origin) + in.position;
        uv = position.zx;
        uv_b = vec2(position.y - 0.5, f32(WATER * 4u + 1u) + 0.5);
    } else {
        let i = u32(in.position.x + 0.5);
        let corner = u32(in.position.y + 0.5);
        var cell: Cell;
        if kind == 0u {
            cell = grass_cell(origin, index, i);
        } else if kind == 1u {
            cell = leaf_cell(origin, index, i);
        } else {
            cell = raised_cell(origin, i);
        }
        if cell.material == 0u {
            // Todos os cantos no mesmo ponto: o triângulo some.
            out.position = vec4(0.0, 0.0, 0.0, 1.0);
            return out;
        }
        // Das seis faces, só as três viradas para quem olha: a câmera ou, na sombra, o sol.
        let axis = corner / 4u;
        let c = corner % 4u;
        var eye = view.world_from_view[2].xyz;
        if view.clip_from_view[3][3] != 1.0 {
            eye = view.world_position / VOXEL - (vec3<f32>(cell.at) + cell.size * 0.5);
        }
        let front = eye[axis] > 0.0;
        let far = f32(c == 1u || c == 2u);
        let high = f32(c >= 2u);
        var offset = vec3(0.0);
        offset[axis] = f32(front);
        offset[(axis + 1u) % 3u] = select(high, far, front);
        offset[(axis + 2u) % 3u] = select(far, high, front);
        position = vec3<f32>(cell.at) + offset * cell.size;
        normal = vec3(0.0);
        normal[axis] = select(-1.0, 1.0, front);
        // A cor sai da casa de origem: ela viaja com o voxel.
        let home = vec3<f32>(cell.home) + 0.5;
        uv = vec2(home[(axis + 1u) % 3u], home[(axis + 2u) % 3u]);
        uv_b = vec2(home[axis], f32(cell.material * 4u + axis) + 0.5);
    }

    out.world_position = vec4(position * VOXEL, 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(!PREPASS_PIPELINE) {
    out.world_normal = normal;
    out.uv = uv;
    out.uv_b = uv_b;
}
    return out;
}
