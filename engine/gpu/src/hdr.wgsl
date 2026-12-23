// HDR (hdr.rs): the picture shown with light brighter than white, on a screen with room above white. Built after
// output.wgsl (one module): the 2D drawn over the graded picture also tells what of the 3D's light it left (`left`),
// and the final pass lays the lights over today's picture.
//
// Today's picture is `today_of` (output.wgsl), the screen's bytes with Black Level, in light. Over it, in this order
// (each in light, 1 = white; every channel then fitted into the room above white, `fit`):
// 1. A 2D screen's lift (a menu, a close-up, the item screen, the paper map, a movie, a logo), its text and its picture
//    each with their own Lift and Start; in play the text's alone (Text in play). Never on a pixel showing the 3D.
// 2. Bright surfaces (with the game's Brightness Level grey laid: the dark places): a world surface's own light above
//    the knee scaled up, white to 1 + Boost, the light layers' share left out of it and added back unscaled.
// 3. Each light the game draws as its own layer: its share of the pixel (today's light less today's light without it)
//    1 + Glow times.
// 4. The lit area (the dark places): the share of the frame's light source in a lit surface, 1 + Strength times where
//    the source reaches.
// 5. The game's own light past white (the dark places): where today's byte is 255, the light the drawing put past
//    white (the over picture less the scene) on the sRGB curve continued above 1.
// Dust in the air (scene.wgsl `over_add`: the Twinfeeler's) is no part of what these judge or lift: where the game lays
// its grey they work on the pixel without the dust (`under_dust`), and the dust's own light is laid over at the end as
// today's picture has it.

// Beside the graded picture: r, what is left of the 3D's light (1 all, 0 covered by an opaque 2D draw, halved by an
// averaged one); g, the pixel is the game's text; b, the item view's 3D shows there; a, a 2D draw lies over the 3D
// (Version 1's world bit, which every 2D write takes as its own: an added or subtracted one too, which leaves the 3D's
// light).
struct Painted2 {
    @location(0) graded: vec4<f32>,
    @location(1) left: vec4<f32>,
};

const TEXT: u32 = 32u;
// The draw is a light the game draws as its own layer, added (canvas.rs `LIGHT`).
const LIGHT_2D: u32 = 64u;
// The draw is the Brightness Level's grey (canvas.rs `GREY`).
const GREY_2D: u32 = 128u;

// A 2D draw (`fs_canvas`), and what it leaves: an opaque one leaves none of the 3D's light, and says whether it is text.
// (Its blended pipelines keep `left`, or halve it for an averaged one.) A light's added write and the Brightness
// Level's grey leave all of `left` as it is (their alpha 0: the added and subtracted pipelines lay `left` by it), as
// Version 1's keep the pixel's world and text bits (its light.rs: a light layer's added write, the Brightness quad).
@fragment
fn fs_canvas_hdr(painted: Painted) -> Painted2 {
    var out: Painted2;
    out.graded = canvas_pixel(painted);
    out.left = vec4<f32>(0.0, select(0.0, 1.0, (painted.info.x & TEXT) != 0u), 0.0, 1.0);
    if (painted.info.x & (LIGHT_2D | GREY_2D)) != 0u {
        out.left = vec4<f32>(0.0);
    }
    return out;
}

// The 2D lights' layer (renderer.rs `canvas_lights_pass`): each added 2D draw that is a light, drawn once more into
// the light layers' picture beside the scene (scene.wgsl "HDR", `layer`): what it adds to the picture, in the scene's
// values (1 = white), added there, and its kind's Glow written over the one there: the pixel's whole share shows by
// the newest light layer that put something into it (Version 1's light.rs `pixel_full`), and a 2D light is drawn
// after all the 3D, in the canvas's order. Where it adds nothing it writes nothing. The Glow comes as the draw's
// instance number, in thousandths.
struct PaintedLight {
    @builtin(position) clip: vec4<f32>,
    @location(0) place: vec2<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) @interpolate(flat) info: vec2<u32>,
    @location(3) @interpolate(flat) glow: f32,
};

@vertex
fn vs_canvas_light(shape: Shape, @builtin(instance_index) glow: u32) -> PaintedLight {
    var out: PaintedLight;
    out.clip = vec4<f32>(shape.position.xy, 0.0, shape.position.z);
    out.place = shape.place;
    out.colour = shape.colour;
    out.info = shape.info;
    out.glow = f32(glow) / 1000.0;
    return out;
}

@fragment
fn fs_canvas_light(light: PaintedLight) -> @location(0) vec4<f32> {
    var painted: Painted;
    painted.clip = light.clip;
    painted.place = light.place;
    painted.colour = light.colour;
    painted.info = light.info;
    let added = canvas_pixel(painted).rgb / WHITE;
    if all(added <= vec3<f32>(0.0)) {
        discard;
    }
    return vec4<f32>(added, light.glow);
}

// The item view (`fs_view`), marking where its 3D shows (laid over by its cover, as its picture).
@fragment
fn fs_view_hdr(painted: Painted) -> Painted2 {
    let size = vec2<i32>(textureDimensions(picture));
    let at = clamp(vec2<i32>(floor(painted.place)), vec2<i32>(0), size - vec2<i32>(1));
    let c = textureLoad(picture, at, 0, 0);
    var out: Painted2;
    out.graded = vec4<f32>(c.rgb * WHITE, c.a);
    out.left = vec4<f32>(0.0, 0.0, c.a, c.a);
    return out;
}

// The scene's pictures beside it (scene.wgsl, "HDR") and this picture's numbers (hdr.rs `Numbers`), the final pass's
// third group (its second the effects' area's, which the grade and the final pass as one read: output.wgsl `fs_shown`).
struct HdrNumbers {
    // x: the room above white (1: none); y: Bright surfaces' knee (light); z: its Boost (0 off); w: the grey the game lays
    // (its Brightness Level's, 1 = white).
    a: vec4<f32>,
    // The lift of the picture's part and of its text: Lift, Start (light) each.
    lift: vec4<f32>,
    // x: GAME_LIGHT, QUAD, LIFTED.
    flags: vec4<u32>,
};
@group(2) @binding(4) var over_plane: texture_2d<f32>;
@group(2) @binding(5) var layer_plane: texture_2d<f32>;
@group(2) @binding(6) var lit_plane: texture_2d<f32>;
@group(2) @binding(7) var left_plane: texture_2d<f32>;
@group(2) @binding(8) var scene_plane: texture_2d<f32>;
@group(2) @binding(9) var<uniform> hdr: HdrNumbers;

const GAME_LIGHT: u32 = 1u;
const QUAD: u32 = 2u;
const LIFTED: u32 = 4u;

// The steps a picture's own final pass takes (gpu::picture `OutputPaths::with_steps`, from what the picture draws: gpu::hdr
// `steps`), as output.wgsl's paths: never taken (`PATH_NEVER`), always (`PATH_ALWAYS`), or by the numbers
// (`PATH_BY_VIEW`, the default: every picture). A step a picture cannot take is left out of its program.
// - `HDR_LIFT`: step 1, the 2D's lift (`LIFTED`); never where no lift changes a pixel: no lift of the picture's part,
//   and no text drawn (in play the text's lift alone).
// - `HDR_GREY`: the steps the grey laid takes (`QUAD`: 2, 4 and 5).
// - `HDR_PAST_WHITE`: step 5's game light (`GAME_LIGHT`).
// - `HDR_LAYERS`: step 3, a light layer drawn (the 3D's or the 2D's); never: the layers' picture holds none.
// - `HDR_LIT_AREA`: step 4, the frame's light source has a lit area; never: the lit picture holds none.
//   (The last two test each pixel's own values where taken, so always is by the values too.)
override HDR_LIFT: u32 = PATH_BY_VIEW;
override HDR_GREY: u32 = PATH_BY_VIEW;
override HDR_PAST_WHITE: u32 = PATH_BY_VIEW;
override HDR_LAYERS: u32 = PATH_BY_VIEW;
override HDR_LIT_AREA: u32 = PATH_BY_VIEW;

// Above white: x = L - 1 fitted as 1 + x (H - 1) / (x + H - 1), never above H; brighter stays brighter.
fn fit(l: vec3<f32>) -> vec3<f32> {
    let h = hdr.a.x - 1.0;
    let x = max(l - vec3<f32>(1.0), vec3<f32>(0.0));
    return select(l, vec3<f32>(1.0) + x * h / (x + vec3<f32>(h)), l > vec3<f32>(1.0));
}

// The lift of the bright part of `l` (light): whose brightest channel m is above `start`, scaled by
// (m + lift t^2) / m, t = (m - start) / (1 - start): from nothing at the start, with no step, to white at 1 + lift.
fn lift_2d(l: vec3<f32>, lift: f32, start: f32) -> vec3<f32> {
    let m = max(l.r, max(l.g, l.b));
    if lift <= 0.0 || m <= start || start >= 1.0 {
        return l;
    }
    let t = (m - start) / (1.0 - start);
    return l * ((m + lift * t * t) / m);
}

// Today's light of the graded pixel `pixel` with `share` (the scene's values, 1 = white) taken out, shown the way the
// pixel itself is (smooth or not: output.wgsl `shown_as`).
fn without(pixel: vec4<f32>, share: vec3<f32>) -> vec3<f32> {
    return linear_of(shown_as(vec4<f32>(max(pixel.rgb - share * WHITE, vec3<f32>(0.0)), pixel.a), carried_smooth(pixel)));
}

// The drawn picture's pixel under the output's pixel `at` (`drawn_at`'s, nearest: the planes' light is taken from the
// drawn pixel the output's pixel lies on); none (-1) around the picture.
fn drawn_xy(at: vec2<f32>) -> vec2<i32> {
    if !path_on(SCALED, look.laid.z > 0.0) {
        return vec2<i32>(at);
    }
    let p = floor(at) - look.laid.xy;
    if any(p < vec2<f32>(0.0)) || any(p >= look.laid.zw) {
        return vec2<i32>(-1);
    }
    let k = look.laid.zw / look.drawn.zw;
    return vec2<i32>(look.drawn.xy) + min(vec2<i32>(floor((p + vec2<f32>(0.5)) / k)), vec2<i32>(look.drawn.zw) - vec2<i32>(1));
}

// The graded pixel `pixel` without the dust over it: less the light the dust added (the over picture's mark, 2 to the
// power of it: scene.wgsl `over_add`), but no darker than the scene is without the dust (the over picture, which the
// dust leaves alone) under the game's grey: what the white took of the dust was never the pixel's, and in a channel
// the dust has less of than of its brightest, less was added.
fn under_dust(pixel: vec4<f32>, over: vec4<f32>) -> vec4<f32> {
    let least = min((over.rgb + vec3<f32>(hdr.a.w)) * WHITE, pixel.rgb);
    return vec4<f32>(max(pixel.rgb - vec3<f32>(log2(over.a) * WHITE), least), pixel.a);
}

@fragment
fn fs_final_hdr(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return final_hdr_of(at.xy, drawn_at(at.xy), false);
}

// The grade and the final pass as one (output.wgsl `fs_shown`), with HDR: nothing of the 2D drawn, so the left light is
// as the grade clears it, all of the 3D's at every pixel.
@fragment
fn fs_shown_hdr(@builtin(position) at: vec4<f32>) -> Shown {
    let g = graded_at(at.xy);
    var out: Shown;
    out.shown = final_hdr_of(at.xy, kept_graded(g), true);
    out.graded = g;
    return out;
}

// The output's pixel `at` with HDR's steps (`fs_final_hdr`), of the drawn picture's pixel `drawn` under it; the left
// light read beside it, or as the grade clears it (`cleared`).
fn final_hdr_of(at: vec2<f32>, drawn: vec4<f32>, cleared: bool) -> vec4<f32> {
    let xy = drawn_xy(at);
    var pixel = drawn;
    var base = today_of(pixel);
    var today = linear_of(base);
    if hdr.a.x <= 1.0 || xy.x < 0 {
        return vec4<f32>(today, 1.0);
    }
    let flags = hdr.flags.x;
    let quad = path_on(HDR_GREY, (flags & QUAD) != 0u);
    var left = vec4<f32>(1.0, 0.0, 0.0, 0.0);
    if !cleared {
        left = textureLoad(left_plane, xy, 0);
    }
    let over = textureLoad(over_plane, xy, 0);
    let layer = textureLoad(layer_plane, xy, 0);
    let three_d = clamp(left.r, 0.0, 1.0);
    let world = over.a > 0.5 && three_d > 0.5 && left.a < 0.5;
    var dust = vec3<f32>(0.0);
    // (Only with the game's light: without it the drawing keeps nothing past white in the over picture, so how bright the
    // scene is without the dust is not known, and taking the dust off a pixel cut at white left a dark patch.)
    if quad && world && over.a > 1.0 && (flags & GAME_LIGHT) != 0u {
        pixel = under_dust(drawn, over);
        base = today_of(pixel);
        let own = linear_of(base);
        dust = today - own;
        today = own;
    }
    var l = today;

    // 1. The 2D lift: the text's or the picture's, never where the 3D shows.
    if path_on(HDR_LIFT, (flags & LIFTED) != 0u) && !world && left.b < 0.5 {
        let text = left.g > 0.5;
        l = lift_2d(l, select(hdr.lift.x, hdr.lift.z, text), select(hdr.lift.y, hdr.lift.w, text));
    }

    // The light layers' share, and today's light without it. Only a light layer writes a share, so it is known by its
    // share alone, whatever its kind's Glow (0 too): Bright surfaces never scales a layer's light (Version 1's rule).
    let share = max(min(layer.rgb * three_d, pixel.rgb / WHITE), vec3<f32>(0.0));
    let layered = HDR_LAYERS != PATH_NEVER && any(share > vec3<f32>(0.0));
    var unlayered = l;
    if layered {
        unlayered = without(pixel, share);
    }

    // 2. Bright surfaces: the surface's own light (without the layers') decides and is scaled.
    let unboosted = l;
    if quad && hdr.a.z > 0.0 && world {
        let s = select(l, unlayered, layered);
        let m = max(s.r, max(s.g, s.b));
        let knee = hdr.a.y;
        if m > knee {
            let t = (m - knee) / (1.0 - knee);
            let f = (m + hdr.a.z * t * t) / m;
            l = s * f + (l - s);
        }
    }

    // 3. Each light layer's share, 1 + Glow times.
    if layered {
        l = l + select(vec3<f32>(0.0), layer.a * (unboosted - unlayered), share > vec3<f32>(0.0));
    }

    // 4. The lit area. (Its picture read only where it can count.)
    var lit = vec4<f32>(0.0);
    if quad && HDR_LIT_AREA != PATH_NEVER && three_d > 0.5 {
        lit = textureLoad(lit_plane, xy, 0);
    }
    if quad && lit.a > 0.0 && three_d > 0.5 {
        let lit_share = max(min(lit.rgb * three_d, pixel.rgb / WHITE), vec3<f32>(0.0));
        if any(lit_share > vec3<f32>(0.0)) {
            l = l + select(vec3<f32>(0.0), lit.a * (today - without(pixel, lit_share)), lit_share > vec3<f32>(0.0));
        }
    }

    // 5. The game's own light past white, where today's byte is 255 (worked out, and the scene's picture read, only
    // there: elsewhere it adds nothing). The scene read held at white, as the hold after a run of adds holds it (that
    // hold is left out after the frame's last run: renderer.rs `last_hold_left_out`).
    let at_white = round(base * 255.0) >= vec3<f32>(255.0);
    if path_on(HDR_PAST_WHITE, (flags & GAME_LIGHT) != 0u) && quad && any(at_white) {
        let e = max(over.rgb - min(textureLoad(scene_plane, xy, 0).rgb, vec3<f32>(1.0)), vec3<f32>(0.0)) * three_d;
        l = l + select(vec3<f32>(0.0), linear_of(vec3<f32>(1.0) + e) - vec3<f32>(1.0), vec3<bool>(at_white.x && e.x > 0.0, at_white.y && e.y > 0.0, at_white.z && e.z > 0.0));
    }
    return vec4<f32>(fit(l + dust), 1.0);
}
