// Cor, rugosidade e variação por voxel, lidas da tabela de materiais, mais a luz indireta (core-03).
import arraial_voxel::gi_common::{GiParams, Probe, SOLID, FLAG_GI, FLAG_AO, sky};
import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing};
import bevy_pbr::render::forward_io::{VertexOutput, FragmentOutput};
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::rgb9e5::rgb9e5_to_vec3_;

struct Material {
    color: vec4<f32>,
    color2: vec4<f32>,
    params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> table: array<Material, 32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> gi: GiParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var gi_cells: texture_3d<u32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<storage, read> probes: array<Probe>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var coverage: texture_3d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var coverage_sampler: sampler;

// O movimento (core-12) traz as cores do rio em uma textura, uma casa por texel.
@if(MOTION)
struct MotionParams {
    river: vec2<i32>,
}
@if(MOTION)
@group(constants::MATERIAL_BIND_GROUP) @binding(115) var grains: texture_2d<u32>;
@if(MOTION)
@group(constants::MATERIAL_BIND_GROUP) @binding(116) var<uniform> motion: MotionParams;

fn hash(cell: vec3<i32>) -> f32 {
    let c = bitcast<vec3<u32>>(cell);
    var h = c.x * 374761393u + c.y * 668265263u + c.z * 2147483647u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32(h ^ (h >> 16u)) / 4294967295.0;
}

// Luz guardada para a face `face`, interpolada entre os pontos vizinhos de `position` (em células).
// Células sólidas não têm ponto: por isso a luz não atravessa paredes.
fn probe_light(position: vec3<f32>, face: u32) -> vec4<f32> {
    let base = floor(position - 0.5);
    let f = position - 0.5 - base;
    var sum = vec4<f32>(0.0);
    for (var i = 0; i < 8; i++) {
        let offset = vec3<i32>(i & 1, (i >> 1u) & 1, i >> 2u);
        let value = textureLoad(gi_cells, vec3<i32>(base) + offset, 0).r;
        if value != 0u && (value & SOLID) == 0u {
            let w = mix(1.0 - f, f, vec3<f32>(offset));
            let weight = w.x * w.y * w.z;
            sum += vec4(rgb9e5_to_vec3_(probes[value - 1u].faces[face]), 1.0) * weight;
        }
    }
    return sum;
}

// Luz indireta sobre uma face alinhada aos eixos.
fn face_light(world: vec3<f32>, face: u32, to_camera: vec3<f32>) -> vec3<f32> {
    var normal = vec3<f32>(0.0);
    normal[face / 2u] = 1.0 - 2.0 * f32(face % 2u);
    if (gi.flags & FLAG_GI) == 0u {
        // Nível mínimo: só a luz do céu, sem saber o que a bloqueia.
        let above = (sky(gi, vec3(0.0, 1.0, 0.0)) + sky(gi, vec3(0.0))) * 0.5;
        return above * (0.65 + 0.35 * normal.y);
    }
    // A superfície fica dentro da célula sólida: anda até o ar em frente.
    var position = (world - gi.origin) / gi.cell + normal * 0.5;
    for (var i = 0; i < 3; i++) {
        let light = probe_light(position, face);
        if light.w > 0.02 {
            return light.rgb / light.w;
        }
        position += normal * 0.5;
    }
    // A normal aponta para dentro da massa (degrau de telha, folha da copa): tenta acima e, por
    // fim, na direção da câmera, onde há ar com certeza, já que o pixel é visível.
    position = (world - gi.origin) / gi.cell;
    var ways = array<vec3<f32>, 3>(vec3(0.0, 1.0, 0.0), to_camera, to_camera * 2.0);
    for (var i = 0; i < 3; i++) {
        let light = probe_light(position + ways[i], face);
        if light.w > 0.02 {
            return light.rgb / light.w;
        }
    }
    // Longe de qualquer superfície (coisas que se movem): vale o primeiro ponto abaixo.
    var cell = vec3<i32>(floor((world - gi.origin) / gi.cell));
    for (var i = 0; i < gi.dims.y; i++) {
        cell.y -= 1;
        let value = textureLoad(gi_cells, cell, 0).r;
        if (value & SOLID) != 0u {
            break;
        }
        if value != 0u {
            return rgb9e5_to_vec3_(probes[value - 1u].faces[face]);
        }
    }
    return vec3(0.0);
}

fn indirect_light(world: vec3<f32>, normal: vec3<f32>, to_camera: vec3<f32>) -> vec3<f32> {
    var light = vec3<f32>(0.0);
    for (var axis = 0u; axis < 3u; axis++) {
        let weight = normal[axis] * normal[axis];
        if weight > 0.01 {
            light += face_light(world, axis * 2u + select(0u, 1u, normal[axis] < 0.0), to_camera) * weight;
        }
    }
    return light;
}

// Oclusão de perto: cinco cones curtos na cópia de 20 cm, que guarda a fração cheia de cada célula.
fn occlusion(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    if (gi.flags & FLAG_AO) == 0u {
        return 1.0;
    }
    let tangent = normalize(cross(normal, select(vec3(0.0, 1.0, 0.0), vec3(1.0, 0.0, 0.0), abs(normal.y) > 0.5)));
    let bitangent = cross(normal, tangent);
    let start = (world - gi.origin + normal * 0.1) / gi.size;
    var open = 0.0;
    for (var i = 0; i < 5; i++) {
        var dir = normal;
        if i > 0 {
            let side = select(tangent, bitangent, i > 2) * select(1.0, -1.0, (i & 1) == 0);
            dir = normal * 0.6 + side * 0.8;
        }
        let step = dir * gi.ao_radius / gi.size;
        let near = textureSampleLevel(coverage, coverage_sampler, start + step * 0.45, 0.0).r;
        let far = textureSampleLevel(coverage, coverage_sampler, start + step, 0.0).r;
        // O cone de cima pesa mais: é o que recebe a luz de frente.
        open += (1.0 - near) * (1.0 - far * 0.6) * select(0.18, 0.28, i == 0);
    }
    return mix(1.0, open, gi.ao_strength);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    // uv_b = (célula no eixo da face, material*4 + eixo); uv = célula no plano da face.
    let code = u32(floor(in.uv_b.y));
    let axis = code % 4u;
    var cell = vec3<i32>(0);
    cell[axis] = i32(floor(in.uv_b.x));
    cell[(axis + 1u) % 3u] = i32(floor(in.uv.x));
    cell[(axis + 2u) % 3u] = i32(floor(in.uv.y));

    var id = min(code / 4u, 31u);
@if(MOTION) {
    if id == 31u {
        id = textureLoad(grains, cell.xz - motion.river, 0).r;
    }
}
    let material = table[id];
    var color = material.color.rgb;
    if hash(cell.yzx + vec3<i32>(17, 31, 47)) < material.color2.w {
        color = material.color2.rgb;
    }
    color *= 1.0 + material.params.y * (2.0 * hash(cell) - 1.0);
    pbr_input.material.base_color = vec4(color, 1.0);
    pbr_input.material.perceptual_roughness = material.params.x;

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    // Com MSAA, um pixel de borda extrapola a posição para fora do triângulo; em uma face vista de
    // quina, para muito longe do mapa.
    let world = clamp(in.world_position.xyz, gi.origin, gi.origin + gi.size);
    let indirect = indirect_light(world, pbr_input.N, pbr_input.V) * occlusion(world, pbr_input.N);
    out.color += vec4(color * indirect * view.exposure, 0.0);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
