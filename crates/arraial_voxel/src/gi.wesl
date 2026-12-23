// Atualização dos pontos de luz. Dois passes: `trace_rays` traça e guarda a luz de cada raio;
// `update_probes` soma os raios de cada ponto e mistura com o valor anterior.
import arraial_voxel::gi_common::{GiParams, Probe, SOLID, face_normal, sky, trace};
import bevy_pbr::render::rgb9e5::{vec3_to_rgb9e5_, rgb9e5_to_vec3_};

struct GiFrame {
    params: GiParams,
    // Para onde fica o sol.
    sun_direction: vec3<f32>,
    probe_count: u32,
    // Luz do sol refletida por uma superfície branca de frente para ele.
    sun_radiance: vec3<f32>,
    // Raios por ponto, sem contar o que vai para o sol.
    rays: u32,
    refresh: u32,
    phase: u32,
    // Em células.
    range: f32,
    blend: f32,
    sun_blend: f32,
    bounce: f32,
    // Gira o conjunto de direções a cada quadro.
    rotation: mat3x3<f32>,
    albedo: array<vec4<f32>, 32>,
}

@group(0) @binding(0) var<uniform> frame: GiFrame;
@group(0) @binding(1) var cells: texture_3d<u32>;
@group(0) @binding(2) var bricks: texture_3d<u32>;
// Célula de cada ponto (índice + 1), 0 se o ponto está livre.
@group(0) @binding(3) var<storage, read> probe_cells: array<u32>;
@group(0) @binding(4) var<storage, read_write> probes: array<Probe>;
@group(0) @binding(5) var<storage, read_write> rays: array<u32>;

fn cell_position(packed: u32) -> vec3<i32> {
    let i = i32(packed - 1u);
    let dims = frame.params.dims;
    return vec3(i % dims.x, i / dims.x % dims.y, i / dims.x / dims.y);
}

// Direções bem espalhadas. O conjunto gira a cada quadro: a média no tempo vale por muitos raios.
fn ray_direction(i: u32) -> vec3<f32> {
    let y = 1.0 - (2.0 * f32(i) + 1.0) / f32(frame.rays);
    let angle = f32(i) * 2.39996323 + 0.5;
    let r = sqrt(max(1.0 - y * y, 0.0));
    return frame.rotation * vec3(cos(angle) * r, y, sin(angle) * r);
}

fn hit_light(cell: vec3<i32>, face: u32, value: u32) -> vec3<f32> {
    let normal = face_normal(face);
    let air = textureLoad(cells, cell + normal, 0).r;
    if air == 0u || (air & SOLID) != 0u {
        return vec3(0.0);
    }
    let sun = frame.sun_radiance * probes[air - 1u].sun
        * max(dot(vec3<f32>(normal), frame.sun_direction), 0.0);
    let indirect = rgb9e5_to_vec3_(probes[air - 1u].faces[face]);
    // Abaixo de 1, senão a luz cresceria a cada rebatimento.
    let albedo = min(frame.albedo[(value >> (face * 5u)) & 31u].rgb * frame.bounce, vec3(0.95));
    return albedo * (sun + indirect);
}

@compute @workgroup_size(64)
fn trace_rays(@builtin(global_invocation_id) id: vec3<u32>) {
    let slots = frame.rays + 1u;
    let probe = id.x / slots * frame.refresh + frame.phase;
    if probe >= frame.probe_count || probe_cells[probe] == 0u {
        return;
    }
    let ray = id.x % slots;
    let origin = vec3<f32>(cell_position(probe_cells[probe])) + 0.5;
    if ray == frame.rays {
        let hit = trace(cells, bricks, frame.params.dims, origin, frame.sun_direction, 1e4);
        rays[id.x] = select(0u, 1u, hit.value == 0u);
        return;
    }
    let dir = ray_direction(ray);
    let hit = trace(cells, bricks, frame.params.dims, origin, dir, frame.range);
    var light: vec3<f32>;
    if hit.value == 0u {
        light = sky(frame.params, dir);
    } else {
        light = hit_light(hit.cell, hit.face, hit.value);
    }
    rays[id.x] = vec3_to_rgb9e5_(light);
}

@compute @workgroup_size(64)
fn update_probes(@builtin(global_invocation_id) id: vec3<u32>) {
    let probe = id.x * frame.refresh + frame.phase;
    if probe >= frame.probe_count || probe_cells[probe] == 0u {
        return;
    }
    let first = id.x * (frame.rays + 1u);
    var sum: array<vec3<f32>, 6>;
    var weight: array<f32, 6>;
    for (var ray = 0u; ray < frame.rays; ray++) {
        let light = rgb9e5_to_vec3_(rays[first + ray]);
        let dir = ray_direction(ray);
        for (var axis = 0u; axis < 3u; axis++) {
            let face = axis * 2u + select(0u, 1u, dir[axis] < 0.0);
            sum[face] += light * abs(dir[axis]);
            weight[face] += abs(dir[axis]);
        }
    }
    // Um ponto novo começa direto no valor certo.
    let known = probes[probe].cell == probe_cells[probe];
    let blend = select(1.0, frame.blend, known);
    for (var face = 0u; face < 6u; face++) {
        let old = rgb9e5_to_vec3_(probes[probe].faces[face]);
        let fresh = sum[face] / max(weight[face], 1e-4);
        probes[probe].faces[face] = vec3_to_rgb9e5_(mix(old, fresh, blend));
    }
    let sun = f32(rays[first + frame.rays]);
    probes[probe].sun = mix(probes[probe].sun, sun, select(1.0, frame.sun_blend, known));
    probes[probe].cell = probe_cells[probe];
}
