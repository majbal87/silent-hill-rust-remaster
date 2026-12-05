// The picture of the game step before, laid at half over this step's 3D picture (`Frame::relit`, `Frame::feedback`).
//
// The game's picture lit over itself (`Frame::relit`: `fs_lit`), as Version 1 draws it (gfx/fx/shine.rs
// `light_picture`, maps/mod.rs `draw_last_frame_over`): the picture last shown laid at half in front of the step's
// 3D, a picture the game never dithers, so each colour the console's own value, its 5 bits (scene.wgsl `laid`; with
// the base carried smooth, as it was shown, as the motion blur holds it), less the 4 an averaged layer loses
// (scene.wgsl `halved`; none with the original's own colours, whose grade drops it). While it asks, the game marks
// every pixel it draws from the 3D on (the console's mask bit), the laid picture's too, and the console leaves out only
// a pixel of the held picture that holds neither a colour nor a mark. So the held picture is laid wherever anything was
// drawn since the game began asking, black too (a surface in the dark, a ghost gone to black), and this step's picture
// stays as it is only where nothing has been drawn (the empty screen beyond the town): the marks (`fs_mark`, once a
// step) keep that record. A pixel drawn on is one whose colour is not black or whose fog's share is not the clear's: a
// surface drawn wholly in a black fog's colour is taken for the empty screen (the picture keeps nothing else of it).
//
// The trail (`Frame::feedback`: `fs_relit`): a pixel the step before left black is not laid, this step's picture
// stays there. The trail's darkening of the held picture and its floor are the game's colour values, on the picture's
// scale (gpu::relit).

struct Numbers {
    // What the last step's fade took off the picture it left.
    darkened: f32,
    // The floor the picture is held at.
    floor: f32,
    // The game's colour the held picture is laid in (1: as it is).
    level: f32,
    // The picture lit over itself: its held colours on the console's 5 bits (0), as shown with the base smooth (1), on
    // the 5 bits with no averaged layer's 4 (2: the original's own colours).
    look: f32,
};

@group(0) @binding(0) var held: texture_2d<f32>;
@group(0) @binding(1) var<uniform> numbers: Numbers;
// Where anything was drawn since the game began asking (1), else 0.
@group(0) @binding(2) var marks: texture_2d<f32>;

// The game's white on the picture's scale (scene.wgsl `WHITE`): eight to a step of the console's 5 bits.
const WHITE: f32 = 248.0;
const STEP: f32 = 8.0;

@vertex
fn vs_relit(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

// The last step's picture as its fade left it.
fn darkened(c: vec3<f32>) -> vec3<f32> {
    return max(c - vec3<f32>(numbers.darkened), vec3<f32>(0.0));
}

// (The held picture read at the game's white, as the hold after a run of adds holds it: a frame that lays nothing over
// its scene leaves that hold out after its last run, renderer.rs `last_hold_left_out`, and the step after holds it.)
@fragment
fn fs_relit(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let c = min(textureLoad(held, vec2<i32>(at.xy), 0).rgb, vec3<f32>(1.0));
    if c.r == 0.0 && c.g == 0.0 && c.b == 0.0 {
        discard;
    }
    return vec4<f32>(darkened(c) * numbers.level, 1.0);
}

// The floor (blended by "greater of the two").
@fragment
fn fs_floor(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(numbers.floor, numbers.floor, numbers.floor, 1.0);
}

// The marks, once a step: the held picture's pixels drawn on (its colour not black, or its fog's share not the clear's
// all fog) marked, the marks before kept.
@fragment
fn fs_mark(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let p = textureLoad(held, vec2<i32>(at.xy), 0);
    if all(p.rgb <= vec3<f32>(0.0)) && p.a == 1.0 {
        discard;
    }
    return vec4<f32>(1.0);
}

// The picture lit over itself: where anything was drawn since the game began asking, the held colour (at white, as
// `fs_relit` reads it) on the console's 5 bits or as shown, less the averaged layer's 4, never under black; the blend
// halves it over half of what is there.
@fragment
fn fs_lit(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(at.xy);
    if textureLoad(marks, p, 0).r < 0.5 {
        discard;
    }
    let c = clamp(textureLoad(held, p, 0).rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * WHITE;
    var v = c;
    if numbers.look != 1.0 {
        v = floor(floor(c + 0.5) / STEP) * STEP;
    }
    if numbers.look != 2.0 {
        v = max(v - vec3<f32>(4.0), vec3<f32>(0.0));
    }
    return vec4<f32>(v / WHITE, 1.0);
}
