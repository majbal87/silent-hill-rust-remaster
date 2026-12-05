// The game's motion blur (`Frame::blur`): the whole picture last shown, drawn again behind everything this step
// draws, as Version 1 draws it in Full Color. The game draws it as a picture in its own colour, `level` of 128, never
// dithered: so, as every such write (scene.wgsl `laid`), each colour keeps the console's own value, its 5 bits, of the
// held colour times the level. At 128 the held picture stays as it is once it stands on its 5 bits; at the game's 127
// every colour not yet black goes one of its 31 steps down. A texel the held picture left black is not drawn: what
// is behind it (the sky, or nothing) stays.
//
// With the base carried smooth (gpu::picture `SMOOTH`: the Smooth row on, never the original's dither) the held
// picture keeps the look it was shown with (`kept_smooth`): its colours as they are, never cut to the 5 bits, and the
// game's level takes off what the console's cut takes off the step each colour stands on (at 127 one step, at 128
// nothing). So a door's or a menu's fade goes down from the picture you see, free of the 5-bit bands, at the game's
// own pace (the owner, Nov 22: "it should fade with the current look"; docs/notes/fade-smooth.md).

struct Numbers {
    // x: the game's colour for the picture, of 128; y, z: the held picture's size over the picture's (1 but on a
    // frame whose window was resized since it was held); w: 1 when the base is carried smooth.
    level: vec4<f32>,
};

@group(0) @binding(0) var held: texture_2d<f32>;
@group(0) @binding(1) var<uniform> numbers: Numbers;

// The game's white on the screen's scale (scene.wgsl `WHITE`): eight to a step of the console's 5 bits.
const WHITE: f32 = 248.0;
const STEP: f32 = 8.0;
// The mark the grade adds to the graded picture's fourth value where it carried the base smooth (output.wgsl
// `SMOOTH_MARK`).
const SMOOTH_MARK: f32 = 4.0;

// The scene pass's pictures (scene.wgsl `Targets`): only the scene's is written.
struct Targets {
    @location(0) scene: vec4<f32>,
};

@vertex
fn vs_blur(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

// The held colour `v` (0 .. 248, as the graded picture holds it) drawn again with the base smooth: as it is, less what
// the console's cut of its step times the level takes off that step. The step a colour stands on is the one whose top
// it reaches (the console's picture of a value between two steps holds both, and a darkening takes each of them one
// down, so the value itself one down); on the console's own steps (v = 8 k) this is the console's write exactly,
// 8 floor(k level / 128). Black (step 0) is not drawn (`fs_blur`).
fn kept_smooth(v: vec3<f32>, level: f32) -> vec3<f32> {
    let k = ceil(v / STEP);
    let taken = (k - floor(k * level / 128.0)) * STEP;
    return clamp(v - taken, vec3<f32>(0.0), vec3<f32>(WHITE));
}

@fragment
fn fs_blur(@builtin(position) at: vec4<f32>) -> Targets {
    // The held colour as the graded picture holds it: the whole values themselves (output.wgsl `fs_grade`; with the base
    // smooth, its 3D as it is), held between black and white as the screen shows them (a 2D add may have summed past
    // white).
    let last = vec2<i32>(textureDimensions(held)) - vec2<i32>(1);
    let texel = min(vec2<i32>(at.xy * numbers.level.yz), last);
    let held_pixel = textureLoad(held, texel, 0);
    let colour = held_pixel.rgb;
    // The fog in it is the held picture's (its fourth value: the share of the fog's colour laid there, the smooth mark
    // taken off), darkened by the game's level as the picture is: the fade shows the same picture, its fog where it was
    // (Black Level leaves it as drawn in the town's streets). Written as all fog, a street's fade lost Black Level from
    // its first frame.
    let fog = clamp(held_pixel.a - select(0.0, SMOOTH_MARK, held_pixel.a > SMOOTH_MARK / 2.0), 0.0, 1.0) * numbers.level.x / 128.0;
    var out: Targets;
    if numbers.level.w > 0.5 {
        let v = clamp(colour, vec3<f32>(0.0), vec3<f32>(WHITE));
        if all(v <= vec3<f32>(0.0)) {
            discard;
        }
        out.scene = vec4<f32>(kept_smooth(v, numbers.level.x) / WHITE, fog);
        return out;
    }
    let own = clamp(floor(colour + 0.5), vec3<f32>(0.0), vec3<f32>(WHITE));
    if all(floor(own / STEP) == vec3<f32>(0.0)) {
        discard;
    }
    let tinted = floor(own * numbers.level.x / 128.0);
    out.scene = vec4<f32>(floor(tinted / STEP) * STEP / WHITE, fog);
    return out;
}
