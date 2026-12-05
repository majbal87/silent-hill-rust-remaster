// The 3D picture softened (`Frame::softened`): laid back over itself a screen pixel each way, four equal parts.

struct Softened {
    pixel: i32,
};

@group(0) @binding(0) var held: texture_2d<f32>;
@group(0) @binding(1) var<uniform> u: Softened;

@vertex
fn vs_softened(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

fn at_offset(at: vec2<i32>, dx: i32, dy: i32, last: vec2<i32>) -> vec3<f32> {
    return textureLoad(held, clamp(at + vec2<i32>(dx, dy), vec2<i32>(0, 0), last), 0).rgb;
}

@fragment
fn fs_softened(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let last = vec2<i32>(textureDimensions(held)) - vec2<i32>(1, 1);
    let p = vec2<i32>(at.xy);
    let n = u.pixel;
    let sum = at_offset(p, -n, 0, last) + at_offset(p, n, 0, last) + at_offset(p, 0, -n, last) + at_offset(p, 0, n, last);
    return vec4<f32>(sum * 0.25, 1.0);
}
