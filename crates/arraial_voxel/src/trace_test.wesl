// Só para testes: chama o `trace` de verdade com raios escolhidos.
import arraial_voxel::gi_common::trace;

@group(0) @binding(0) var cells: texture_3d<u32>;
@group(0) @binding(1) var bricks: texture_3d<u32>;
// Pares: (origem, alcance), (direção, 0).
@group(0) @binding(2) var<storage, read> input: array<vec4<f32>>;
// Célula atingida e face, ou -1 na face se errou.
@group(0) @binding(3) var<storage, read_write> output: array<vec4<i32>>;

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let a = input[id.x * 2u];
    let b = input[id.x * 2u + 1u];
    let dims = vec3<i32>(textureDimensions(cells));
    let hit = trace(cells, bricks, dims, a.xyz, b.xyz, a.w);
    output[id.x] = vec4(hit.cell, select(i32(hit.face), -1, hit.value == 0u));
}
