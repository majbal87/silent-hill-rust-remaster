// A kept 3D picture laid over this step's (`Frame::kept`): its share is the blend's own constant (gpu::kept).

@group(0) @binding(0) var held: texture_2d<f32>;
// Where a pixel reads the kept picture: its place times `scale`, plus `offset` (the game's screen where it stood when
// kept; at the same place 1 and 0: the pixel's own).
struct Placing {
    scale: vec2<f32>,
    offset: vec2<f32>,
};
@group(0) @binding(1) var<uniform> placing: Placing;

@vertex
fn vs_kept(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@fragment
fn fs_kept(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let last = vec2<i32>(textureDimensions(held)) - vec2<i32>(1);
    let texel = clamp(vec2<i32>(floor(at.xy * placing.scale + placing.offset)), vec2<i32>(0), last);
    return vec4<f32>(textureLoad(held, texel, 0).rgb, 1.0);
}
