// The effects' area (gpu::area): Version 1's "+ Effects" area, the game's own pixels where a light layer changed the
// picture, grown 3 of them each way, laid from the area's own picture over the Color Look's.

struct Numbers {
    // Where the game's pixels start on the picture (the 4:3's top left), and how many of them to a picture's pixel.
    start: vec2<f32>,
    per: f32,
    // How many of the game's pixels the area grows each way.
    reach: f32,
    // How many times more of the game's pixels go to a picture's pixel across than down (its grid, as the dots':
    // scene.wgsl `console_dithered`).
    wide: f32,
    // The game's screen's size on the picture (the grade's: output.wgsl `DotsArea`).
    size: vec2<f32>,
};

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var<uniform> n: Numbers;
@group(0) @binding(2) var area_picture: texture_2d<f32>;
// The scene's stencil, where the light layers' marks are made in the scene's own pass (`fs_grid_stencil`): the marks
// are its `AREA_MARK` bit (renderer `AREA_MARK`).
@group(0) @binding(3) var stencil: texture_2d<u32>;
const AREA_MARK: u32 = 0x80u;

@vertex
fn vs_whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

// The game's pixel a picture's pixel (its middle) lies in, as the dither's cells (scene.wgsl `console_dithered`).
fn game_pixel(middle: vec2<f32>) -> vec2<i32> {
    return vec2<i32>(floor((middle - n.start) * n.per * vec2<f32>(n.wide, 1.0)));
}

// The picture's pixels lying in one of the game's pixels: the first and the last, across and down.
struct Run {
    first: vec2<i32>,
    last: vec2<i32>,
};

// The pixels of a picture of `size` lying in the game's pixel `g`.
fn pixels_in(g: vec2<i32>, size: vec2<i32>) -> Run {
    let per = n.per * vec2<f32>(n.wide, 1.0);
    let lo = max(vec2<i32>(floor(n.start + vec2<f32>(g) / per)) - vec2<i32>(1), vec2<i32>(0));
    let hi = min(vec2<i32>(ceil(n.start + vec2<f32>(g + vec2<i32>(1)) / per)) + vec2<i32>(1), size - vec2<i32>(1));
    // The game's pixel across is the column's alone and down the row's alone, each rising with it: the picture's pixels
    // lying in `g` are the run of columns and the run of rows lying in it, found once each, and only they are read.
    var first = hi + vec2<i32>(1);
    var last = lo - vec2<i32>(1);
    for (var x = lo.x; x <= hi.x; x++) {
        if game_pixel(vec2<f32>(f32(x), f32(lo.y)) + vec2<f32>(0.5)).x == g.x {
            first.x = min(first.x, x);
            last.x = x;
        }
    }
    for (var y = lo.y; y <= hi.y; y++) {
        if game_pixel(vec2<f32>(f32(lo.x), f32(y)) + vec2<f32>(0.5)).y == g.y {
            first.y = min(first.y, y);
            last.y = y;
        }
    }
    return Run(first, last);
}

// One of the game's pixels: marked where any of the picture's pixels in it is (`source`: the marks).
@fragment
fn fs_grid(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let run = pixels_in(vec2<i32>(floor(at.xy)), vec2<i32>(textureDimensions(source)));
    if marked(run.first, run.last) {
        return vec4<f32>(1.0);
    }
    return vec4<f32>(0.0);
}

// The same from the marks made in the scene's own pass (`stencil`).
@fragment
fn fs_grid_stencil(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let run = pixels_in(vec2<i32>(floor(at.xy)), vec2<i32>(textureDimensions(stencil)));
    if marked_in_stencil(run.first, run.last) {
        return vec4<f32>(1.0);
    }
    return vec4<f32>(0.0);
}

// The area grown `reach` of the game's pixels each way (the edges repeated; `source`: the game's pixels marked): the
// neighbours read are the box round `g` cut to the picture, as each neighbour's place held to the edges reads them.
@fragment
fn fs_grow(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let g = vec2<i32>(floor(at.xy));
    let size = vec2<i32>(textureDimensions(source));
    let r = vec2<i32>(i32(n.reach));
    if marked(max(g - r, vec2<i32>(0)), min(g + r, size - vec2<i32>(1))) {
        return vec4<f32>(1.0);
    }
    return vec4<f32>(0.0);
}

// Whether any of `source`'s pixels from `low` to `high` (both included) is marked: each row read eight pixels at a
// time, the eight reads made together and tested once (`eight`), returning at the first mark. (Read one by one, each
// test waiting on its read, a game pixel with nothing marked, most of them, waited on its 49 to 64 reads one after
// another: docs/notes/area-rows.md.)
fn marked(low: vec2<i32>, high: vec2<i32>) -> bool {
    for (var y = low.y; y <= high.y; y++) {
        for (var x = low.x; x <= high.x; x += 8) {
            if eight(x, y, high.x) > 0.5 {
                return true;
            }
        }
    }
    return false;
}

// The greatest of `source`'s eight pixels on row `y` from column `x`, a column past `last` read at `last` (in the run,
// so the greatest is the run's). Written out, not a loop: the card's compiler keeps a loop's reads one after another.
fn eight(x: i32, y: i32, last: i32) -> f32 {
    let a = textureLoad(source, vec2<i32>(x, y), 0).r;
    let b = textureLoad(source, vec2<i32>(min(x + 1, last), y), 0).r;
    let c = textureLoad(source, vec2<i32>(min(x + 2, last), y), 0).r;
    let d = textureLoad(source, vec2<i32>(min(x + 3, last), y), 0).r;
    let e = textureLoad(source, vec2<i32>(min(x + 4, last), y), 0).r;
    let f = textureLoad(source, vec2<i32>(min(x + 5, last), y), 0).r;
    let g = textureLoad(source, vec2<i32>(min(x + 6, last), y), 0).r;
    let h = textureLoad(source, vec2<i32>(min(x + 7, last), y), 0).r;
    return max(max(max(a, b), max(c, d)), max(max(e, f), max(g, h)));
}

// The area's own picture on its pixels (`source`: the grown area); elsewhere the Color Look's left as it is. Its
// fourth value (the fog's share, 0 .. 1) 2 more: the grade keeps the area's own values where it cuts the rest to the
// original's 5-bit steps (Color Look Original Dither, output.wgsl `fs_grade`), and takes the 2 away.
@fragment
fn fs_lay(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(source));
    let g = clamp(game_pixel(at.xy), vec2<i32>(0), size - vec2<i32>(1));
    if textureLoad(source, g, 0).r < 0.5 {
        discard;
    }
    return textureLoad(area_picture, vec2<i32>(floor(at.xy)), 0) + vec4<f32>(0.0, 0.0, 0.0, 2.0);
}

// Before the scene is drawn again (`source`: the grown area): every pixel of the game's screen `fs_lay` leaves as it
// is gets the nearest depth, so none of the scene's draws (each kept where it is nearer) is drawn there; the area's own
// pixels keep the depth as cleared, and are drawn as before.
@fragment
fn fs_keep_out(@builtin(position) at: vec4<f32>) -> @builtin(frag_depth) f32 {
    let size = vec2<i32>(textureDimensions(source));
    let g = clamp(game_pixel(at.xy), vec2<i32>(0), size - vec2<i32>(1));
    if textureLoad(source, g, 0).r >= 0.5 {
        discard;
    }
    return 1.0;
}

// `marked` of the scene's stencil: whether any of its pixels from `low` to `high` has the light layers' mark.
fn marked_in_stencil(low: vec2<i32>, high: vec2<i32>) -> bool {
    for (var y = low.y; y <= high.y; y++) {
        for (var x = low.x; x <= high.x; x += 8) {
            if (eight_of_stencil(x, y, high.x) & AREA_MARK) != 0u {
                return true;
            }
        }
    }
    return false;
}

// `eight` of the scene's stencil: every bit set in any of the eight pixels.
fn eight_of_stencil(x: i32, y: i32, last: i32) -> u32 {
    let a = textureLoad(stencil, vec2<i32>(x, y), 0).r;
    let b = textureLoad(stencil, vec2<i32>(min(x + 1, last), y), 0).r;
    let c = textureLoad(stencil, vec2<i32>(min(x + 2, last), y), 0).r;
    let d = textureLoad(stencil, vec2<i32>(min(x + 3, last), y), 0).r;
    let e = textureLoad(stencil, vec2<i32>(min(x + 4, last), y), 0).r;
    let f = textureLoad(stencil, vec2<i32>(min(x + 5, last), y), 0).r;
    let g = textureLoad(stencil, vec2<i32>(min(x + 6, last), y), 0).r;
    let h = textureLoad(stencil, vec2<i32>(min(x + 7, last), y), 0).r;
    return ((a | b) | (c | d)) | ((e | f) | (g | h));
}
