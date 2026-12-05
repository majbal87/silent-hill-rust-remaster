// The scene's picture into the graded picture (`fs_grade`), the game's 2D canvas drawn over it, then that
// picture laid onto the output (`fs_final`), pixel for pixel.
//
// One rule for how a value the game writes reaches the screen, Version 1's Full Color, for the 3D and the 2D alike
// (docs/notes/one-colour-rule.md):
// - The pictures hold the game's whole values, eight to one of the console's 5-bit steps: 0 .. 248, the game's white.
//   The game adds, takes away and averages its 3D and its 2D on those values, never in light, so they are drawn on them
//   here and taken into light only by the final pass. The scene's picture (scene.wgsl) holds them over its white (1 is
//   248); the graded picture, which the 2D is drawn on and the final pass shows, holds the values themselves, which the
//   card's half floats hold exactly (and a half and a quarter of them), so its sums and halves come out exact.
// - A write (`laid`; scene.wgsl has the same for the 3D): a shape the game dithers keeps its value 4 lower, one it
//   does not keeps the console's own value, its 5 bits.
// - A 2D average is Version 1's, on the whole values: half of what is under it and the new value, less 4, the half
//   dropped (`fs_canvas`, reading `under`).
// - On the screen (`shown`, the final pass, once for everything): Version 1's line. The console's step v (the value
//   8 v) shows as v x 8 + v / 4, its 31 as 255, and a value between two steps as the byte nearest the straight line
//   between them, a half up: 24 is 24, 28 is 29, 32 is 33 (Version 1's `on_screen`, for every whole value).
//
// The Brightness Level's grey is one of the game's 2D draws (an added shape it dithers), in its place among them; where
// nothing of the 2D lies under it, the grade lays it (`fs_grade`), the same write added and held at white.
//
// Black Level (Version 1's, on unless the settings turn it off: docs/notes/black-level.md) is the final pass's last
// step, on the bytes the screen would show (`black_level`). The pictures' fourth value is the share of the fog's colour
// the scene's drawing laid there (scene.wgsl `written`), carried through the 2D: an opaque 2D draw clears it, an added
// or subtracted one keeps it, an averaged one halves it.

@group(0) @binding(0) var picture: texture_2d_array<f32>;
@group(0) @binding(1) var scene: texture_2d<f32>;

// Black Level's numbers for this picture (gpu::black_level): x: on (1) or off (0); y: the grey taken away (a byte as
// the screen shows it, 0: none); z: COLOR (in %); w: how much of the fog is left as drawn (1 all, 0 none). fog: the
// fog's colour, the game's bytes.
struct BlackLevel {
    how: vec4<f32>,
    fog: vec4<f32>,
};
@group(0) @binding(2) var<uniform> black: BlackLevel;
// What is under an averaged 2D draw: the graded picture as it is before the draw (the renderer copies the area it
// covers).
@group(1) @binding(0) var under: texture_2d<f32>;

// The picture's place and its jitter (gpu::picture `look_bytes`): `laid`, where a picture drawn below the screen's
// pixels is laid on the output (x, y, width, height; a width of 0: drawn at the output's own pixels); `drawn`, the drawn
// picture's 4:3; `how`: x 1 for sharp bilinear (else nearest), then the jitter's share of the console's dot, its
// colour and its dots to a pixel down; `dots_from`: xy where the dots start, z how many times more go to a pixel across
// (the game's grid is 320 x 224 on the 4:3), w which picture: above 2.5 the original's own colours and dither (Color
// Look Original Dither, gpu::picture `ORIGINAL`).
struct Look {
    laid: vec4<f32>,
    drawn: vec4<f32>,
    how: vec4<f32>,
    dots_from: vec4<f32>,
    // Where the dots sit (gpu::picture `Dots`; scene.wgsl's `jitter_dots`): x 2 a dot on each of the drawn picture's
    // pixels, y of them to a pixel; else on the game's pixels (the dots whole are the scene's alone: here as on the
    // game's pixels). z: 1 when the base is carried smooth (`smooth_base`). w: Fine Jitter's step (scene.wgsl
    // `fine_jittered`; 0: today's jitter).
    dots: vec4<f32>,
    // x: 1 when the game's 2D pictures are shown without their dither (gpu::picture `look_bytes`, `smoothed_texel`).
    // y: the effects' dots (Effects Fine and Large over a Color Look of full colour; gpu::picture `effects_dots`): the
    // console's own dots to a pixel down, 0: none; z: 1 where each dot is one of the game's pixels (`fs_grade`); w: how
    // many times more go to a pixel across, the 3D's (on its square pixels: engine::picture `square_screen`; in play
    // the same as `dots_from.z`).
    two_d: vec4<f32>,
    // The Brightness Level's grey the grade lays (gpu::canvas `Grey`, `fs_grade`): `grey_area` the pixels whose middles
    // it covers, from left and top up to right and bottom; `grey` its colour (the game's bytes) and w how it is written
    // (1 as it is, 2 dithered; 0: no grey here, it is among the 2D draws or not drawn).
    grey_area: vec4<f32>,
    grey: vec4<f32>,
    // x: how a 2D light the effects' area takes is written (canvas.rs `AREA_LIGHT`, `dithered_write`; gpu::picture
    // `area_write`): 1 Full Color, 2 the console's own; y: the console's own dots to a pixel down on the 2D's screen
    // (one to each of its lines).
    area: vec4<f32>,
};
@group(0) @binding(3) var<uniform> look: Look;
@group(1) @binding(1) var<uniform> look_2d: Look;

// The paths the grade's and the final pass's pictures may take (gpu::picture `OutputPaths`), each standing for the one
// test of the look's or Black Level's numbers it is named for: never taken (`PATH_NEVER`), always (`PATH_ALWAYS`), or by
// the numbers (`PATH_BY_VIEW`, the default: every picture). A pipeline made for a picture's own paths leaves out of its
// program each path the picture does not take and the test of each it does (`path_on`); checked on the card to draw
// the same picture byte for byte.
// - `SCALED`: the picture laid on the output by the Screen Scale (`look.laid.z` above 0), not at its own pixels.
// - `BLACK_LEVEL`: Black Level on (`black.how.x` 0.5 or more).
// - `SMOOTH_BASE`: the base carried smooth (`look.dots.z` above 0.5: `smooth_base`); in the final pass, the pixels the
//   grade marked for it shown smooth (`marked`).
// - `ORIGINAL`: the original's own colours (`look.dots_from.w` above 2.5).
// - `EFFECTS_DOTS`: the effects' dots (`look.two_d.y` above 0); `LARGE` each dot one of the game's pixels (Effects
//   Large, `look.two_d.z` above 0.5).
// - `GREY`: the Brightness Level's grey laid by the grade (`look.grey.w` above 0.5).
// - `JITTER_2D`: the jitter's share in a write the grade dithers (`j.how.y` above 0, `jittered`; the grade's one is the
//   grey written dithered, `look.grey.w` above 1.5, so its pipeline takes it only with that grey), `DOTS_PIXEL_2D` its
//   dot on each drawn pixel (`j.dots.x` above 1.5), `FINE_2D` Fine Jitter's step (`j.dots.w` above 0). (The 2D's own
//   pipelines are never fitted: their `jittered` reads `look_2d`.)
// - `TWO_LEVELS`: Black Level's two levels mixed (`black_levelled`: the share of the fog left as drawn, `black.how.w`,
//   above 0 and below 1, as a street darkens little by little).
override SCALED: u32 = PATH_BY_VIEW;
override BLACK_LEVEL: u32 = PATH_BY_VIEW;
override SMOOTH_BASE: u32 = PATH_BY_VIEW;
override ORIGINAL: u32 = PATH_BY_VIEW;
override EFFECTS_DOTS: u32 = PATH_BY_VIEW;
override GREY: u32 = PATH_BY_VIEW;
override JITTER_2D: u32 = PATH_BY_VIEW;
override DOTS_PIXEL_2D: u32 = PATH_BY_VIEW;
override FINE_2D: u32 = PATH_BY_VIEW;
override LARGE: u32 = PATH_BY_VIEW;
override TWO_LEVELS: u32 = PATH_BY_VIEW;
const PATH_NEVER: u32 = 0u;
const PATH_ALWAYS: u32 = 1u;
const PATH_BY_VIEW: u32 = 2u;

// Whether the picture takes `path`, whose test of the numbers is `test`.
fn path_on(path: u32, test: bool) -> bool {
    return path == PATH_ALWAYS || (path == PATH_BY_VIEW && test);
}

// The game's white (its 5-bit 31, eight to a step).
const WHITE: f32 = 248.0;

// One write of a value of the game's `v` (whole, 0 .. 255) as Version 1 lays it in Full Color, in whole values
// (0 .. 248): a shape the game dithers keeps its value 4 lower (never under black nor over the game's white); one it
// does not keeps the console's own value, its 5 bits.
fn laid(v: vec3<f32>, dithered: bool) -> vec3<f32> {
    let own = min(floor(v / 8.0), vec3<f32>(31.0)) * 8.0;
    let shaded = clamp(v - vec3<f32>(4.0), vec3<f32>(0.0), vec3<f32>(WHITE));
    return select(own, shaded, dithered);
}

// The console's 4x4 dot at the game's pixel `g` (Version 1's raster.rs `DITHER`, row then column; -4 .. 3), worked
// out from the pixel's place: half the 4x4 ordered dither's step there (its bits the column's and the row's,
// crossed), less 4. (Looked up from its 16 values, the card built the table in each pixel's own memory at every
// write.)
// (The same as scene.wgsl's.)
fn console_dot(g: vec2<i32>) -> f32 {
    let x = g.x & 3;
    let y = g.y & 3;
    let a = x ^ y;
    return f32((((a & 1) << 3u) | ((y & 1) << 2u) | (a & 2) | ((y & 2) >> 1u)) >> 1u) - 4.0;
}

// The jitter (gpu::picture): a write the game dithers, `v` (whole, 0 .. 255), at the pixel `at`, its Full Color value
// (`laid`) moved by a share of what the console's own dither makes of it there: v plus the console's 4x4 dot (Version
// 1's raster.rs `DITHER`, row then column, at the game's own pixel) cut to its 5-bit step, its difference from Full
// Color moved toward its grey by the colour; whole values, never under black nor over the game's white. A share of 0
// is Full Color as it is.
fn jittered(v: vec3<f32>, at: vec2<f32>, j: Look) -> vec3<f32> {
    let full = laid(v, true);
    if !path_on(JITTER_2D, j.how.y > 0.0) {
        return full;
    }
    var g = vec2<i32>(floor((at - j.dots_from.xy) * j.how.w * vec2<f32>(j.dots_from.z, 1.0)));
    if path_on(DOTS_PIXEL_2D, j.dots.x > 1.5) {
        g = vec2<i32>(floor((at - j.dots_from.xy) * j.dots.y));
    }
    if path_on(FINE_2D, j.dots.w > 0.0) {
        // Fine Jitter (scene.wgsl `fine_jittered`): Full Color's value cut to the finer step by the same dot. The 2D's
        // values are whole, so it stays whole.
        let s = j.dots.w;
        let cut = clamp(floor((full + vec3<f32>((console_dot(g) + 4.5) * s / 8.0)) / s) * s, vec3<f32>(0.0), vec3<f32>(WHITE));
        let fine = cut - full;
        let fine_grey = dot(fine, vec3<f32>(0.299, 0.587, 0.114));
        return clamp(round(full + j.how.y * (fine + (1.0 - j.how.z) * (vec3<f32>(fine_grey) - fine))), vec3<f32>(0.0), vec3<f32>(WHITE));
    }
    let console = clamp(floor((v + vec3<f32>(console_dot(g))) / 8.0), vec3<f32>(0.0), vec3<f32>(31.0)) * 8.0;
    let dot_of = console - full;
    let grey = dot(dot_of, vec3<f32>(0.299, 0.587, 0.114));
    let moved = dot_of + (1.0 - j.how.z) * (vec3<f32>(grey) - dot_of);
    return clamp(round(full + j.how.y * moved), vec3<f32>(0.0), vec3<f32>(WHITE));
}

// The drawn picture's pixel shown at the output's pixel `at`: the same pixel at native; below it, the pixel the
// Screen Scale lays there (nearest: the one under the pixel's middle; sharp bilinear: the one it lies on, its edge mixed
// with the next by the area each covers), black around the picture.
fn drawn_at(at: vec2<f32>) -> vec4<f32> {
    if !path_on(SCALED, look.laid.z > 0.0) {
        return textureLoad(scene, vec2<i32>(at), 0);
    }
    let p = floor(at) - look.laid.xy;
    if any(p < vec2<f32>(0.0)) || any(p >= look.laid.zw) {
        return vec4<f32>(0.0);
    }
    let k = look.laid.zw / look.drawn.zw;
    let last = vec2<i32>(look.drawn.zw) - vec2<i32>(1);
    let first = vec2<i32>(look.drawn.xy);
    if look.how.x < 0.5 {
        return textureLoad(scene, first + min(vec2<i32>(floor((p + vec2<f32>(0.5)) / k)), last), 0);
    }
    let left = p / k;
    let a = min(vec2<i32>(floor(left)), last);
    let b = min(a + vec2<i32>(1), last);
    let f = clamp(((p + vec2<f32>(1.0)) / k - floor(left) - vec2<f32>(1.0)) * k, vec2<f32>(0.0), vec2<f32>(1.0));
    let top = mix(textureLoad(scene, first + a, 0), textureLoad(scene, first + vec2<i32>(b.x, a.y), 0), f.x);
    let bottom = mix(textureLoad(scene, first + vec2<i32>(a.x, b.y), 0), textureLoad(scene, first + b, 0), f.x);
    return mix(top, bottom, f.y);
}

// A value of the picture's (0 .. 248) on Version 1's line (0 .. 255), not rounded: the console's step v (the value
// 8 v) is at 8 v + v / 4, a value between two steps on the straight line between them, so of every 32 values the
// first 24 rise one for one and the last 8 rise 9.
fn on_line(y: vec3<f32>) -> vec3<f32> {
    let run = floor(y / 32.0);
    return y + run + max(y - run * 32.0 - vec3<f32>(24.0), vec3<f32>(0.0)) / 8.0;
}

// The base carried smooth (gpu::picture `SMOOTH`; scene.wgsl `smooth_base`): the 3D's values taken on as they are by the
// grade (`fs_grade`), which marks them, shown on Version 1's line as they are and Black Level worked on them unrounded
// (`shown_as`); everything drawn over them after the grade (the 2D, the item view) as before.
fn smooth_base() -> bool {
    return path_on(SMOOTH_BASE, look.dots.z > 0.5);
}

// The mark the grade adds to the graded picture's fourth value (the fog's share, 0 .. 1) where it took the scene's value
// as it is: an opaque 2D draw or the item view writes its own fourth value and so clears it, an added or subtracted one
// keeps it (the 3D under it stays smooth), an averaged one's is taken off before it is halved (`canvas_pixel`). A
// marked pixel whose value is whole (the 2D added over the 3D's black: `whole_on_line`) is shown as before.
const SMOOTH_MARK: f32 = 4.0;

fn marked(a: f32) -> bool {
    // (Only the grade marks a pixel, and only with the base smooth: a final pass made for a picture without it never
    // finds one, so it leaves the smooth display out.)
    return SMOOTH_BASE != PATH_NEVER && a > SMOOTH_MARK / 2.0;
}

// The bytes of a picture drawn as it is (whole, 0 .. 255) in the picture's values: `on_line` the other way, so the
// screen shows the byte itself. A byte the console's 5 bits widen to (v x 8 + v / 4) is the whole value 8 v; a
// movie's 24-bit byte lies between two whole values.
fn off_line(s: vec3<u32>) -> vec3<f32> {
    let run = s / 33u;
    let rest = vec3<f32>(s - run * 33u);
    return vec3<f32>(run * 32u) + min(rest, vec3<f32>(24.0)) + max(rest - vec3<f32>(24.0), vec3<f32>(0.0)) * (8.0 / 9.0);
}

// The picture's values as the screen shows them (1 = 255): the byte nearest Version 1's line, a half up. For a whole
// value that is Version 1's `on_screen` exactly (y + y / 32, one more from 28 of each 32 on); for a picture's byte put
// on the line (`off_line`), that byte.
fn shown(y: vec3<f32>) -> vec3<f32> {
    return floor(on_line(clamp(y, vec3<f32>(0.0), vec3<f32>(WHITE))) + vec3<f32>(0.5)) / 255.0;
}

@vertex
fn vs_whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

// The game's colour values into light (the sRGB curve).
fn linear_of(c: vec3<f32>) -> vec3<f32> {
    let a = max(c, vec3<f32>(0.0));
    return select(pow((a + 0.055) / 1.055, vec3<f32>(2.4)), a / 12.92, a <= vec3<f32>(0.04045));
}

// The scene's picture into the graded picture's whole values. The scene holds whole values, and a half where an
// averaged layer lies (half a whole sum), to within the card's half floats: each is taken as the nearest half, and the
// half dropped as the console drops it (nothing under black). In the original's own colours (Color Look Original
// Dither) each is cut to its 5-bit step, the console's 15-bit picture: its writes are whole steps already, and what
// its whole-number blends dropped (a half, a sum's fraction) is dropped here, the same (a floor of a floor is the
// floor of the whole). The effects' area laid from its own picture (area.wgsl `fs_lay`, its fourth value 2 over the
// fog's share) keeps its own values.
//
// The effects' area the grade reads (`dotted`: Effects Fine and Large over a Color Look of full colour, `look.two_d.y`;
// its fourth value taken 2 over the fog's share, as the area laid) takes the original's dots here (`console_of`), by
// engine::picture `Effects`: fine, the pixel's own value becomes the console's own, as the original writes what is
// drawn there; or each dot one of the game's pixels, the pixel's value moved by how far the console's write moves the
// picture's value at its game pixel's middle, so every pixel of a game pixel moves alike and keeps its own detail
// (smooth where the base is).
//
// The Brightness Level's grey with nothing of the 2D under it (gpu::canvas `Grey`): added here as the 2D's added draw
// adds it (its write, `canvas_pixel`) to the value as the graded picture keeps it (`kept_half`), and held at the game's
// white as the added run's hold holds it; the sum is kept as the add's is.
@fragment
fn fs_grade(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return graded_at(at.xy);
}

// The graded pixel at the picture's pixel `at` (its middle): `fs_grade`'s.
fn graded_at(at: vec2<f32>) -> vec4<f32> {
    var c = textureLoad(scene, vec2<i32>(at), 0);
    // (The area is read only by a program that takes the effects' dots: a picture without them has no area marked,
    // and the plain program of a picture with them draws only the pixels the area cannot reach, renderer `shown_pass`.)
    if EFFECTS_DOTS != PATH_NEVER && dotted(at) {
        // (2 over the fog's share, in the scene's half floats.)
        c.a = unpack2x16float(pack2x16float(vec2<f32>(c.a + 2.0, 0.0))).x;
    }
    let halves = round(c.rgb * (WHITE * 2.0));
    let own = c.a > 1.5;
    var whole = floor(halves / 2.0);
    var carried = smooth_base() && !own;
    if path_on(ORIGINAL, look.dots_from.w > 2.5) && !own {
        whole = floor(halves / 16.0) * 8.0;
    } else if path_on(EFFECTS_DOTS, look.two_d.y > 0.0) && own {
        let per = look.two_d.y * vec2<f32>(look.two_d.w, 1.0);
        let g = floor((at - look.dots_from.xy) * per);
        if path_on(LARGE, look.two_d.z > 0.5) {
            let last = vec2<i32>(textureDimensions(scene)) - vec2<i32>(1);
            let middle = clamp(vec2<i32>(floor(look.dots_from.xy + (g + vec2<f32>(0.5)) / per)), vec2<i32>(0), last);
            let there = clamp(textureLoad(scene, middle, 0).rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * WHITE;
            carried = smooth_base();
            whole = select(whole, c.rgb * WHITE, carried) + console_of(there, g) - there;
        } else {
            whole = console_of(c.rgb * WHITE, g);
        }
    } else if carried {
        // The base smooth: the scene's values as they are, marked.
        whole = c.rgb * WHITE;
    }
    var graded = clamp(whole, vec3<f32>(0.0), vec3<f32>(WHITE));
    if path_on(GREY, look.grey.w > 0.5) && all(at >= look.grey_area.xy) && all(at < look.grey_area.zw) {
        let v = select(laid(look.grey.rgb, false), jittered(look.grey.rgb, at, look), look.grey.w > 1.5);
        graded = min(kept_half(graded) + v, vec3<f32>(WHITE));
    }
    return vec4<f32>(graded, c.a - select(0.0, 2.0, own) + select(0.0, SMOOTH_MARK, carried));
}

// The value a half-float picture keeps of `v` (0 or more): the half float at or below it, the bits past it dropped, as
// the card writes a pixel program's value into the picture and leaves an added blend's sum there (its smallest steps
// too; docs/notes/hidden-cost.md, "As built").
fn kept_half(v: vec3<f32>) -> vec3<f32> {
    let cut = bitcast<vec3<f32>>(bitcast<vec3<u32>>(v) & vec3<u32>(0xffffe000u));
    return select(cut, floor(v * 16777216.0) / 16777216.0, v < vec3<f32>(1.0 / 16384.0));
}

// The effects' area as the grade reads it (gpu::area `EffectsArea::grade_group`; Effects Fine and Large): the game's
// pixels a light layer writes something to, grown (area.wgsl `fs_grid`, `fs_grow`; none when the frame has none), and
// its numbers (area.wgsl `Numbers`): where the game's screen starts on the picture and its size, the game's pixels to a
// picture's pixel down, how many times more across.
struct DotsArea {
    start: vec2<f32>,
    per: f32,
    reach: f32,
    wide: f32,
    size: vec2<f32>,
};
@group(1) @binding(2) var dots_grown: texture_2d<f32>;
@group(1) @binding(3) var<uniform> dots_area: DotsArea;

// Whether the picture's pixel `at` (its middle) lies in the effects' area: on the game's screen, and in a game pixel
// of the grown area (area.wgsl `game_pixel`).
fn dotted(at: vec2<f32>) -> bool {
    if any(at < dots_area.start) || any(at >= dots_area.start + dots_area.size) {
        return false;
    }
    let last = vec2<i32>(textureDimensions(dots_grown)) - vec2<i32>(1);
    let g = clamp(vec2<i32>(floor((at - dots_area.start) * dots_area.per * vec2<f32>(dots_area.wide, 1.0))), vec2<i32>(0), last);
    return textureLoad(dots_grown, g, 0).r >= 0.5;
}

// The console's own value of the picture's value `v` (0 .. 248) at the game's pixel `g`. The picture holds Full
// Color's values (a write the game dithers 4 under the game's own: `laid`), so the console's is that value plus 4 and
// the console's 4x4 dot (Version 1's raster.rs `DITHER`, row then column), cut to its 5-bit step; each of the dot's
// eight offsets is taken at its middle, which on a whole value is the console's own cut exactly (scene.wgsl
// `fine_jittered` on the step of 8). A value the console's own already (a texel drawn as it is, a light layer written
// as the original's, black) stays.
fn console_of(v: vec3<f32>, g: vec2<f32>) -> vec3<f32> {
    let cell = vec2<i32>(g);
    return clamp(floor((v + vec3<f32>(console_dot(cell) + 4.5)) / 8.0), vec3<f32>(0.0), vec3<f32>(31.0)) * 8.0;
}

// Whether the output takes light (a floating-point one, or an sRGB one the card encodes) or the screen's values as
// they are (a plain 8-bit one: each value written whole, with no encoding of the card's in between).
override IN_LIGHT: bool = true;

// How much colour a pixel has (0: a grey): (max - min) / max, 0 for black.
fn colourful(c: vec3<f32>) -> f32 {
    let top = max(c.r, max(c.g, c.b));
    return select(0.0, (top - min(c.r, min(c.g, c.b))) / top, top > 0.0);
}

// A byte value held to 0 .. 255 and rounded, a half up.
fn whole_byte(x: vec3<f32>) -> vec3<f32> {
    return floor(clamp(x, vec3<f32>(0.0), vec3<f32>(255.0)) + vec3<f32>(0.5));
}

// A byte value held to 0 .. 255: rounded (`whole`), or as it is (the base smooth).
fn held_byte(x: vec3<f32>, whole: bool) -> vec3<f32> {
    return select(clamp(x, vec3<f32>(0.0), vec3<f32>(255.0)), whole_byte(x), whole);
}

// Version 1's Black Level on a pixel's bytes `c` (0 .. 255; reference/v1 frontend `black_level_pixel`, lit_places
// `fog_kept_pixel`), with `fog` the fog's share in it (none: 0), each step rounded (`whole`; the base smooth: not):
// 1. the grey `b` taken away, only the greys: of what the world drew over the fog, a grey loses all of b, a coloured
//    pixel less by how coloured it is, stretched so b goes to black and white stays white; the fog added back;
// 2. COLOR `v` %: the colours pulled away from the pixel's luma, a grey not at all, by how grey the pixel is.
fn black_level(c: vec3<f32>, fog: vec3<f32>, b: f32, v: f32, whole: bool) -> vec3<f32> {
    let f = min(fog, c);
    var w = c - f;
    if b > 0.0 {
        let taken = b * (1.0 - colourful(w));
        if taken > 0.0 {
            w = held_byte((w - vec3<f32>(taken)) * 255.0 / (255.0 - taken), whole);
        }
    }
    let p = f + w;
    let k = 1.0 + v / 100.0 * (1.0 - colourful(p));
    let luma = dot(p, vec3<f32>(0.299, 0.587, 0.114));
    return held_byte(vec3<f32>(luma) + (p - vec3<f32>(luma)) * k, whole);
}

// `black_level` with this picture's numbers (`black`), the fog's share `fog` left as drawn as much as the place is
// still lit (`black.how.w`: 1 all, 0 none). Between the two, as the game darkens a street one value of its grey at a
// time, the picture with the fog left as drawn and the one without it, mixed by that share: kept by that share inside
// one pass, the small part of a far fog no longer kept lost all of it to the grey at once (the sky 3 lower at the grey's
// first value).
fn black_levelled(c: vec3<f32>, fog: vec3<f32>, whole: bool) -> vec3<f32> {
    let kept = clamp(black.how.w, 0.0, 1.0);
    let lit = black_level(c, fog * f32(kept > 0.0), black.how.y, black.how.z, whole);
    if !path_on(TWO_LEVELS, kept > 0.0 && kept < 1.0) {
        return lit;
    }
    let not_kept = black_level(c, vec3<f32>(0.0), black.how.y, black.how.z, whole);
    return held_byte(mix(not_kept, lit, kept), whole);
}

// The graded picture with the 2D on it, pixel for pixel, as the screen shows it (`shown`), with Black Level when it
// is on.
@fragment
fn fs_final(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return final_of(drawn_at(at.xy));
}

// The output's pixel of the drawn picture's pixel `drawn` (`fs_final`'s).
fn final_of(drawn: vec4<f32>) -> vec4<f32> {
    let c = today_of(drawn);
    if IN_LIGHT {
        return vec4<f32>(linear_of(c), 1.0);
    }
    return vec4<f32>(c, 1.0);
}

// The grade and the final pass as one (renderer `shown_pass`), on a picture drawn at the output's own pixels whose 2D
// draws nothing: each pixel graded as the grade grades it (`graded_at`), written into the graded picture as the grade
// writes it (the motion blur's next step holds it as the picture last shown), and shown as the final pass shows the
// value it would read back there (`kept_graded`).
struct Shown {
    @location(0) shown: vec4<f32>,
    @location(1) graded: vec4<f32>,
};

// The value the graded picture keeps of a graded pixel `g` (`kept_half`; its colour is never below 0, its fourth value
// cut toward zero alike whatever its sign), which the final pass reads back.
fn kept_graded(g: vec4<f32>) -> vec4<f32> {
    let a = kept_half(vec3<f32>(abs(g.a))).x;
    return vec4<f32>(kept_half(g.rgb), select(-a, a, g.a >= 0.0));
}

@fragment
fn fs_shown(@builtin(position) at: vec4<f32>) -> Shown {
    let g = graded_at(at.xy);
    var out: Shown;
    out.shown = final_of(kept_graded(g));
    out.graded = g;
    return out;
}

// A pixel of the drawn picture as the screen shows it (1 = 255), with Black Level when it is on (`fs_final`).
fn today_of(drawn: vec4<f32>) -> vec3<f32> {
    return shown_as(drawn, carried_smooth(drawn));
}

// Whether a pixel of the drawn picture is shown smooth (`shown_as`): the grade carried it smooth (`marked`) and it is
// not a whole value (the 2D added over the 3D's black, shown as before: `whole_on_line`).
fn carried_smooth(drawn: vec4<f32>) -> bool {
    return marked(drawn.a) && !whole_on_line(drawn.rgb);
}

// `today_of` with the way it is shown given (`carried`: smooth): a share of a pixel taken away (hdr.wgsl `without`) is
// shown the way the pixel itself is, so the two differ only by the share.
//
// The two ways are one chain, the rounding chosen at each step (`whole`: not carried smooth):
// - whole: the byte nearest Version 1's line (`shown`), and Black Level on the bytes, each step rounded, the fog's
//   share in it its colour by the share laid (a write the game dithers, a whole value) as the screen shows it;
// - carried smooth (`marked`, the mark taken off): the value on Version 1's line as it is (not the byte nearest it),
//   with Black Level worked on it unrounded, the fog's share in it likewise.
// (As two chains of their own the card worked both through wherever a pixel could be either, a light layer's pixel
// twice over: `without`.)
fn shown_as(drawn: vec4<f32>, carried: bool) -> vec3<f32> {
    var pixel = drawn;
    if marked(pixel.a) {
        pixel.a -= SMOOTH_MARK;
    }
    let whole = !carried;
    let line = on_line(clamp(pixel.rgb, vec3<f32>(0.0), vec3<f32>(WHITE)));
    if !path_on(BLACK_LEVEL, black.how.x > 0.5) {
        return select(line / 255.0, floor(line + vec3<f32>(0.5)) / 255.0, whole);
    }
    // The fog's share as the screen shows it: its colour by the share laid, a write the game dithers.
    var fog = vec3<f32>(0.0);
    if black.how.w > 0.0 {
        let share = black.fog.rgb * clamp(pixel.a, 0.0, 1.0);
        let fog_line = on_line(laid(select(share, floor(share), whole), true));
        fog = select(fog_line, (floor(fog_line + vec3<f32>(0.5)) / 255.0) * 255.0, whole);
    }
    // (The whole way's bytes by the same sums as before: the byte as shown, 1 = 255, back on 0 .. 255.)
    let c = select(line, round((floor(line + vec3<f32>(0.5)) / 255.0) * 255.0), whole);
    return black_levelled(c, fog, whole) / 255.0;
}

// Whether `y` (the picture's values) is whole, or a picture's byte put on the line (`off_line`): what the 2D draws over
// the 3D's black where nothing of the 3D is (an added shape or picture), shown as before.
fn whole_on_line(y: vec3<f32>) -> bool {
    let line = on_line(clamp(y, vec3<f32>(0.0), vec3<f32>(WHITE)));
    return all((y == floor(y)) | (abs(line - floor(line + vec3<f32>(0.5))) < vec3<f32>(1.0 / 64.0)));
}

// ---- The 2D canvas ----

struct Shape {
    @location(0) position: vec3<f32>,
    @location(1) place: vec2<f32>,
    // A shaded shape's corner colour, the game's bytes.
    @location(2) colour: vec4<f32>,
    // x: which texels are drawn (its low two bits: 0 every one not clear, 1 solid, 2 see-through), and the draw's
    // flags (`DITHERED`, `OWN_COLOUR`, `SHADED`); y: the blend (its low byte: 0 opaque, 1 add, 2 subtract, 3 average,
    // 4 add a quarter), then the draw's one colour, or a picture's tint (128 the texel as it is), the game's bytes.
    @location(3) info: vec2<u32>,
};

struct Painted {
    @builtin(position) clip: vec4<f32>,
    @location(0) place: vec2<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) @interpolate(flat) info: vec2<u32>,
};

// The draw's flags (canvas.rs): dithered; a shape of its own colour (no picture); that colour spread from its corners.
const DITHERED: u32 = 4u;
const OWN_COLOUR: u32 = 8u;
const SHADED: u32 = 16u;
const AVERAGE: u32 = 3u;
const ADD_QUARTER: u32 = 4u;
// The game's text (canvas.rs `TEXT`; hdr.wgsl's `TEXT`): kept as it is by the smoothing of the 2D pictures.
const TEXT_DRAW: u32 = 32u;
// A picture of full colour (canvas.rs `FULL_COLOUR`: the Controller Config's controller): each texel its own colour,
// written as a shaded shape's.
const FULL_COLOUR: u32 = 256u;
// A light the effects' area takes (canvas.rs `AREA_LIGHT`): its write is the area's (`dithered_write`).
const AREA_LIGHT: u32 = 512u;

// The value a 2D pixel's write is made of before it is laid (`canvas_pixel` sets it): what the area's marks look at.
var<private> canvas_value: vec3<f32> = vec3<f32>(0.0);

// A write the game dithers of the 2D's value `v` at the pixel `at`, by the draw's `flags`: the jitter's (`jittered`),
// but for a light the effects' area takes (`AREA_LIGHT`), whose every pixel is in the area: there the area's (Version
// 1's "+ Effects", the original's whole pixel): the console's own write (v plus its 4x4 dot on the game's own pixels,
// cut to the 5-bit step), or Full Color (`laid`) with Effects Full Color.
fn dithered_write(v: vec3<f32>, at: vec2<f32>, flags: u32) -> vec3<f32> {
    if (flags & AREA_LIGHT) == 0u || look_2d.area.x < 0.5 {
        return jittered(v, at, look_2d);
    }
    if look_2d.area.x < 1.5 {
        return laid(v, true);
    }
    var own = look_2d;
    own.how = vec4<f32>(look_2d.how.x, 1.0, 1.0, look_2d.area.y);
    own.dots = vec4<f32>(0.0, 0.0, look_2d.dots.z, 0.0);
    return jittered(v, at, own);
}

@vertex
fn vs_canvas(shape: Shape) -> Painted {
    var out: Painted;
    out.clip = vec4<f32>(shape.position.xy, 0.0, shape.position.z);
    out.place = shape.place;
    out.colour = shape.colour;
    out.info = shape.info;
    return out;
}

fn mark_of(a: f32) -> u32 {
    if a < 0.25 {
        return 0u;
    }
    if a < 0.75 {
        return 1u;
    }
    return 2u;
}

// A 2D pixel, one write by the rule (`laid`), in whole values, as Version 1 lays it (its looks_gpu.wgsl `full_front`,
// `full_texel`, `full_blend`):
// - a shape's own colour: the draw's one, or spread across a shaded shape from its corners;
// - a picture's texel drawn as it is (nearest), its byte put on the line (`off_line`), so the screen shows that byte:
//   the console's 5 bits widened, or a movie's 24 bits;
// - a tinted texel: its 5 bits times the tint over 128 (whole), then as a shape;
// - a picture of full colour (`FULL_COLOUR`): its texel as a shaded shape's colour;
// - averaged: half of what is under it and the new value, less 4, the half dropped, held at white; a quarter added:
//   a quarter of the new value less 12, the fraction dropped (the card adds it). In the original's own colours (Color
//   Look Original Dither) the console's own: half of the two 5-bit steps, a quarter of the new one, the fraction
//   dropped.
@fragment
fn fs_canvas(painted: Painted) -> @location(0) vec4<f32> {
    return canvas_pixel(painted);
}

// Whether a texel's bytes are the console's 5-bit colours as the disc reader widens them (c << 3 | c >> 2): a picture of
// the game's, not a movie's 24 bits or a finer picture.
fn five_bit(bytes: vec3<u32>) -> bool {
    let c = bytes >> vec3<u32>(3u);
    return all(((c << vec3<u32>(3u)) | (c >> vec3<u32>(2u))) == bytes);
}

// A texel of a game's picture without its dither (docs/notes/smooth-2d.md), in 5-bit steps: the disc's pictures were
// made by spreading each texel's error into its neighbours (error diffusion to 256 colours of the console's 5 bits), so
// the colour a texel stands for is the mean over it and its eight neighbours; only the neighbours of the same surface
// take part, each channel's within one 5-bit step of the texel's (an edge, a letter, a line of more stays as it is), of
// the same mark and themselves of the console's colours. Per channel; where all are one colour, the texel's own.
fn smoothed_texel(at: vec2<i32>, size: vec2<i32>, own: vec3<u32>, mark: u32) -> vec3<f32> {
    let c = vec3<f32>(own >> vec3<u32>(3u));
    var total = vec3<f32>(0.0);
    var count = vec3<f32>(0.0);
    for (var dy = -1; dy <= 1; dy += 1) {
        for (var dx = -1; dx <= 1; dx += 1) {
            let there = at + vec2<i32>(dx, dy);
            if any(there < vec2<i32>(0)) || any(there >= size) {
                continue;
            }
            let t = textureLoad(picture, there, 0, 0);
            let b = vec3<u32>(round(t.rgb * 255.0));
            if mark_of(t.a) != mark || !five_bit(b) {
                continue;
            }
            let n = vec3<f32>(b >> vec3<u32>(3u));
            let near = abs(n - c) <= vec3<f32>(1.0);
            total += select(vec3<f32>(0.0), n, near);
            count += select(vec3<f32>(0.0), vec3<f32>(1.0), near);
        }
    }
    return total / max(count, vec3<f32>(1.0));
}

// What a picture's texel of the 5-bit colour `c` writes, drawn with the draw's one colour or tint `one` (`canvas_pixel`'s
// rule): as it is, its byte on the line; tinted, its 5 bits times the tint, cut to the 5-bit step; dithered, laid as
// the game lays a write it dithers.
fn texel_write(c: vec3<u32>, one: vec3<u32>, dithered: bool, at: vec2<f32>, flags: u32) -> vec3<f32> {
    if all(one == vec3<u32>(128u)) && !dithered {
        return off_line((c << vec3<u32>(3u)) | (c >> vec3<u32>(2u)));
    }
    let tinted = vec3<f32>((c * one) >> vec3<u32>(4u));
    return select(laid(tinted, false), dithered_write(tinted, at, flags), dithered);
}

fn canvas_pixel(painted: Painted) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(picture));
    let at = clamp(vec2<i32>(floor(painted.place)), vec2<i32>(0), size - vec2<i32>(1));
    let texel = textureLoad(picture, at, 0, 0);
    let mark = mark_of(texel.a);
    let flags = painted.info.x;
    let which = flags & 3u;
    var keep = mark != 0u;
    if which == 1u {
        keep = mark == 2u;
    } else if which == 2u {
        keep = mark == 1u;
    }
    if !keep {
        discard;
    }
    let dithered = (flags & DITHERED) != 0u;
    let blend = painted.info.y & 255u;
    let one = (vec3<u32>(painted.info.y) >> vec3<u32>(8u, 16u, 24u)) & vec3<u32>(255u);
    var v: vec3<f32>;
    if (flags & OWN_COLOUR) != 0u {
        let colour = select(vec3<f32>(one), floor(painted.colour.rgb), (flags & SHADED) != 0u);
        canvas_value = colour;
        v = select(laid(colour, false), dithered_write(colour, painted.clip.xy, flags), dithered);
    } else {
        let bytes = vec3<u32>(round(texel.rgb * 255.0));
        if (flags & FULL_COLOUR) != 0u {
            // A picture of full colour: its texel written as a shaded shape's colour, its 8 bits (the jitter on them
            // where the draw is dithered, as on the game's shaded shapes).
            let colour = vec3<f32>(bytes);
            canvas_value = colour;
            v = select(laid(colour, false), dithered_write(colour, painted.clip.xy, flags), dithered);
        } else if look_2d.two_d.x > 0.5 && (flags & TEXT_DRAW) == 0u && five_bit(bytes) {
            // The game's picture without its dither: the texel's colour as its neighbourhood gives it, written as the
            // game writes each of the two 5-bit colours around it, mixed by where it lies between them (one colour
            // all round: the texel's own write, as before).
            let m = smoothed_texel(at, size, bytes, mark);
            let low = vec3<u32>(floor(m));
            let high = min(low + vec3<u32>(1u), vec3<u32>(31u));
            let at_pixel = painted.clip.xy;
            v = mix(texel_write(low, one, dithered, at_pixel, flags), texel_write(high, one, dithered, at_pixel, flags), m - floor(m));
            canvas_value = v;
        } else if all(one == vec3<u32>(128u)) && !dithered {
            v = off_line(bytes);
            canvas_value = v;
        } else {
            let tinted = vec3<f32>(((bytes >> vec3<u32>(3u)) * one) >> vec3<u32>(4u));
            canvas_value = tinted;
            v = select(laid(tinted, false), dithered_write(tinted, painted.clip.xy, flags), dithered);
        }
    }
    // The fog's share under it (Black Level, `fs_final`): an opaque draw clears it, an averaged one halves it (an added
    // or subtracted one keeps it: its pipeline keeps what is there).
    var fog_share = 0.0;
    let original = look_2d.dots_from.w > 2.5;
    if blend == AVERAGE {
        let below = textureLoad(under, vec2<i32>(painted.clip.xy), 0);
        let back = clamp(below.rgb, vec3<f32>(0.0), vec3<f32>(WHITE));
        if original {
            v = min(floor((back + v) / 16.0) * 8.0, vec3<f32>(WHITE));
        } else {
            v = min(floor(max(back + v - vec3<f32>(4.0), vec3<f32>(0.0)) / 2.0), vec3<f32>(WHITE));
        }
        fog_share = (below.a - select(0.0, SMOOTH_MARK, marked(below.a))) / 2.0;
    } else if blend == ADD_QUARTER {
        v = select(floor(max(v - vec3<f32>(12.0), vec3<f32>(0.0)) / 4.0), floor(v / 32.0) * 8.0, original);
    }
    return vec4<f32>(v, fog_share);
}

// The effects' area's marks of a 2D light it takes (canvas.rs `AREA_LIGHT`; renderer.rs `canvas_marks`): each pixel
// its added write puts something into, as a light layer of the 3D marks it (scene.wgsl `fs_area_mark`).
@fragment
fn fs_canvas_mark(painted: Painted) -> @location(0) vec4<f32> {
    _ = canvas_pixel(painted);
    if all(canvas_value <= vec3<f32>(0.0)) {
        discard;
    }
    return vec4<f32>(1.0);
}

// `fs_canvas_mark` into the stencil's own bit, where the 3D's marks are made in the scene's own pass (renderer.rs
// `layers_marks`, scene.wgsl `fs_area_mark_stencil`): nothing written but the mark.
@fragment
fn fs_canvas_mark_stencil(painted: Painted) {
    _ = canvas_pixel(painted);
    if all(canvas_value <= vec3<f32>(0.0)) {
        discard;
    }
}

// A subtracted run's hold (canvas.rs `HOLD_PIPELINE`): black, kept where it is the greater, so what the run took
// below black comes back to black, as the game's subtract stops there.
@fragment
fn fs_black(painted: Painted) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}

// An added run's hold: drawn as the game's white, the lesser of it and what is under kept.
@fragment
fn fs_white(painted: Painted) -> @location(0) vec4<f32> {
    return vec4<f32>(WHITE, WHITE, WHITE, 1.0);
}

// The item view's picture (gpu::item_view) laid over what is there, texel for pixel of its own size: its colour is
// already weighted by how much of the pixel it covers, over the game's white (item.wgsl), so taken into whole values.
@fragment
fn fs_view(painted: Painted) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(picture));
    let at = clamp(vec2<i32>(floor(painted.place)), vec2<i32>(0), size - vec2<i32>(1));
    let c = textureLoad(picture, at, 0, 0);
    return vec4<f32>(c.rgb * WHITE, c.a);
}
