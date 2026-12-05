// The held picture laid on the output texel for texel (gpu::again): a refresh showing the last picture again.

@group(0) @binding(0) var held: texture_2d<f32>;

@vertex
fn vs_again(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@fragment
fn fs_again(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(held, vec2<i32>(at.xy), 0);
}
