// Cor, rugosidade e variação por voxel, lidas da tabela de materiais.
import bevy_pbr::render::pbr_fragment::pbr_input_from_standard_material;
import bevy_pbr::render::pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing};
import bevy_pbr::render::forward_io::{VertexOutput, FragmentOutput};

struct Material {
    color: vec4<f32>,
    color2: vec4<f32>,
    params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> table: array<Material, 32>;

fn hash(cell: vec3<i32>) -> f32 {
    let c = bitcast<vec3<u32>>(cell);
    var h = c.x * 374761393u + c.y * 668265263u + c.z * 2147483647u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32(h ^ (h >> 16u)) / 4294967295.0;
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

    let material = table[min(code / 4u, 31u)];
    var color = material.color.rgb;
    if hash(cell.yzx + vec3<i32>(17, 31, 47)) < material.color2.w {
        color = material.color2.rgb;
    }
    color *= 1.0 + material.params.y * (2.0 * hash(cell) - 1.0);
    pbr_input.material.base_color = vec4(color, 1.0);
    pbr_input.material.perceptual_roughness = material.params.x;

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
