// The scene: rooms, models, characters and effects in real 3D, drawn as the game shades them.
//
// Every corner reaches the card in world metres with its facing (normal); the vertex shader bends a character's
// corners by its bones, places a room's or model's by its world system, then sees them through the camera (the view
// keeps the game's axes: x right, y down, z ahead). The depth buffer is reversed with no far plane: depth = near / z.
//
// Colour is the game's own, in its own colour values (0 .. 255 a channel, 128 the texel as it is), laid as Version 1
// lays it in Full Color:
// - Each corner's colour is worked out as the game works it out (`game_corner`): its own shade, the game's ambient light,
//   brightest and tint, its light by the game's own formula, and the fog by the ramp's entry for the corner's depth;
//   spread across the shape as the game spread it.
// - Each pixel takes its texel's own colour (5 bits a channel, as the disc holds it) times its corner colour (128 = as it
//   is, held at 255), the fog's colour laid over as the game lays it (`written`).
// - Each write is Version 1's Full Color (`laid`; its Full Detail picture): no dither and no dots. A shape the game
//   dithers keeps its whole value, laid 4 lower (what the console's cut took from it on average, so the picture is as
//   light as the console's); one it does not dither keeps the console's own value, its 5 bits. An averaged layer loses
//   4 more and a quarter-added one 12, what the console's whole-number halves lost on average. The picture holds the
//   game's whole values over its white (31 steps of 8, 248, is 1), so the blends work on those values as the game's
//   did; output.wgsl takes them on and shows them as the screen does (`shown`).
//
// Textures read their own texels, nearest, at the place the depth gives (exact corners, textures by depth); at
// Resolution Original Steady 3D's rows may leave the console's on the 3D (`steady`): corners on whole pixels, textures
// flat on the screen.

struct View {
    // World to view: three rows of (turn | move).
    row0: vec4<f32>,
    row1: vec4<f32>,
    row2: vec4<f32>,
    // fx, fy, near; w unused.
    lens: vec4<f32>,
    // The fog's colour (the game's values, 0 .. 1 of 255); w: 1 with the fog on.
    fog_colour: vec4<f32>,
    // x: metres of view depth per ramp entry; y: the ramp's entries; z: the fog's intensity; w: how far the game draws
    // with the fog on (metres of view depth; 0: no limit).
    fog_rule: vec4<f32>,
    // The game's own light values (1 = the picture as it is): x the ambient light, y the brightest, z the light's
    // strength as the game set it; w the light's kind (0 none, 1 a point light, 2 a light from one way).
    game_light: vec4<f32>,
    // The world's tint (1 = as it is).
    tint: vec4<f32>,
    // The light's place.
    light_place: vec4<f32>,
    // The light's direction (a unit vector).
    light_direction: vec4<f32>,
    // The light's colour (the game's colour rows, 1 = as it is).
    light_colour: vec4<f32>,
    // The lens's move: clip x and y taken away per view depth (0 for a picture; the picture of one of its pixels moves
    // that pixel to its middle, renderer.rs `ask`).
    pick: vec4<f32>,
    // The jitter (gpu::picture): x the share of the console's dot laid over Full Color (0: none), y its colour, z the
    // console's dots to a pixel down, w which picture is drawn: 0 the Color Look's, 1 the effects' area's in Full
    // Color, 2 the effects' area's in the console's own dither (the Effects row; gpu::area), 3 the Color Look's in the
    // original's own colours and dither (Original Dither: gpu::picture `ORIGINAL`); under 0 the Color Look's with the
    // game's light layers written as the original writes them (`original_write`: -1 each dot one of the game's pixels,
    // -2 fine; gpu::picture `EFFECTS_ORIGINAL`, `EFFECTS_FINE`); `jitter_from`: xy where the
    // dots start, z the console's own dots to a pixel down, w how many times more go to a pixel across (the dots sit on
    // the pixels of the screen the game set, 320 x 224 in play, on the 4:3).
    jitter: vec4<f32>,
    jitter_from: vec4<f32>,
    // Where the jitter's dots sit (gpu::picture `Dots`): x 0 on the game's pixels, each pixel of a dot cut by its own
    // value; 1 the same dots each whole, the value at the game's pixel's middle (`middle_of`); 2 a dot on each pixel of
    // the drawn picture, y of them to a pixel. z: 1 when the base is carried smooth (`smooth_base`). w: Fine Jitter's
    // step in the game's values (`fine_jittered`; 0: today's jitter).
    jitter_dots: vec4<f32>,
    // HDR's lit area of the frame's light source (hdr.rs `lit_numbers`): x its Strength (0: none), y the edge and z the
    // fade's width, in the game's light values over the unlit base (`Seen::over_base`).
    lit_area: vec4<f32>,
    // Steady 3D (gpu::picture `steady_numbers`): xy the game's pixels across half the view (0: it does not act, every
    // corner exact, every texture by depth), z the still things' jobs, w a character's drawing's
    // (`STEADY_SNAPPED`, `STEADY_FLAT`).
    steady: vec4<f32>,
    // The camera's own place in the world (w unused).
    eye: vec4<f32>,
};

struct Draw {
    // Model to world: three rows of (turn | move). Unused for a bent mesh.
    world0: vec4<f32>,
    world1: vec4<f32>,
    world2: vec4<f32>,
    // A multiplier of the colour (the look's fade, a character's light faded by the fog, an effect's colour); a: the
    // see-through share for the averaged blend.
    colour: vec4<f32>,
    // x: the draw's first bone in the frame's bones; y: the part's bone; z: 1 when each corner names its own bone;
    // w: 1 when the mesh is bent by bones.
    bones: vec4<u32>,
    // x: the picture's layer (`layer_of`, `detail_of`, `NEAREST_TEXELS`); y: which texels are drawn (0 every one not
    // clear, 1 solid, 2 see-through, 3 every one not clear of a see-through primitive the game draws as one quad:
    // `written`, renderer.rs `one_quad`); z: the blend (0 opaque, 1 add, 2 subtract, 3 average, 4 add a quarter); w: how
    // it is lit (`SURFACE`, `CHARACTER`, `LIT_ITEM`, `AS_HANDED`, `FLAT`).
    texels: vec4<u32>,
    // x: a character's fog (0 .. 1); y: metres it is drawn nearer in depth (an item's own, and its place in the
    // game's drawing order: renderer.rs `InPlane`); z: 1 when the game dithers the shape; w: above 0, the view depth
    // it is drawn at whatever its own (an item at a fixed place of the game's order: `Item::ordered_at`); below 0,
    // minus one more than where its mesh's sheets begin in `sheets` (how much nearer each sheet's faces are drawn
    // over another thing's faces in their plane: renderer.rs `InPlane`); 0 neither.
    extra: vec4<f32>,
    // HDR (hdr.wgsl): x the Glow of the kind of light it is, y 1 when it is a light the game draws as its own layer;
    // z 1 when it is a character's drawing, or what one holds (Steady 3D's Moving Only); w 1 when it is a light layer
    // of HDR's alone (`light_layer`), which the effects' area does not take, -1 when it is dust (`over_add`).
    light: vec4<f32>,
};

struct Bone {
    row0: vec4<f32>,
    row1: vec4<f32>,
    row2: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> draws: array<Draw>;
@group(0) @binding(2) var<storage, read> bones: array<Bone>;
@group(0) @binding(3) var<storage, read> ramp: array<f32>;
@group(0) @binding(4) var<storage, read> sheets: array<f32>;
// The game's flat added light models in Version 1's drawing order (`IN_ORDER`; renderer.rs `order_pass`): the order's
// picture (`fs_order`: when, in that order, each pixel's last opaque face is drawn), and each draw's place in the order:
// x its layer's steps (`MeshPart::behind`), y 1 when its faces go into the order at their corners' average depth (a
// character's: Version 1's gfx/mesh.rs `draw_lit_mesh`), 0 at their farthest corner's (a room's, an object's and a
// flat model's: `visible_quad`, `draw_flat_mesh`), z where among faces at one place its thing's lie (0 .. 1, the
// higher drawn later: the thing linked earlier). Read by those pipelines alone.
@group(0) @binding(5) var order_picture: texture_2d<f32>;
@group(0) @binding(6) var<storage, read> orders: array<vec4<f32>>;
@group(1) @binding(0) var picture: texture_2d_array<f32>;

const SURFACE: u32 = 0u;
const CHARACTER: u32 = 1u;
const LIT_ITEM: u32 = 2u;
const AS_HANDED: u32 = 3u;
// A part the game draws flat (a model of its flat modes, Version 1's gfx/mesh.rs `draw_flat_mesh`): its corners' own
// colour, no light, no fog; like a surface, nothing of it past the game's drawing limit.
const FLAT: u32 = 4u;

struct Corner {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) place: vec2<f32>,
    @location(3) shade: vec4<f32>,
    @location(4) bone: u32,
    // How many half steps nearer it is drawn, in its low 8 bits: two for each face lying in its face's plane the game
    // draws before it (convert's meshes.rs `stacks`; 0 for most), one more for the corner a folded quad's second half
    // leans by (resources.rs `stack_words`); above them its face's sheet plus one (resources.rs `Flat::sheet`; 0 none).
    @location(5) stack: u32,
};

// A step of a stack of faces in one plane, nearer in depth only (metres): a millimetre. Where faces lie in one plane
// (a notepad on a counter, a picture on its wall) the depth buffer's rounding would pick between them pixel by pixel
// and frame by frame; the game's drawing order decides, so each face the game draws over another is drawn this much
// nearer, and the one it draws last is seen. A millimetre is far more than the view's rounding moves a corner and far
// less than anything stands in front of a surface it does not lie on. Ours.
const STACK_STEP: f32 = 0.001;

struct Seen {
    @builtin(position) clip: vec4<f32>,
    @location(0) place: vec2<f32>,
    @location(1) @interpolate(flat) draw: u32,
    @location(2) depth: f32,
    // The corner's colour (the game's colour values, 128 = as it is), spread across the shape as the game spread it; and
    // its fog (x: how much the fog fades it, y: how much of the fog's colour is laid over it).
    @location(3) @interpolate(linear) lit: vec3<f32>,
    @location(4) @interpolate(linear) fog: vec2<f32>,
    // (HDR's: hdr.wgsl.) The corner's colour without its light source's share (lit only to the unlit base), and the
    // light value the source put over that base (the game's 128ths).
    @location(5) @interpolate(linear) base: vec3<f32>,
    @location(6) @interpolate(linear) over_base: f32,
    // Steady 3D: the texture's place spread flat on the screen (the console's), and the draw's jobs (`steady_jobs`).
    @location(7) @interpolate(linear) flat_place: vec2<f32>,
    @location(8) @interpolate(flat) steady: u32,
    // An effect's place across its own quad, 0 .. 1 each way (`held_in`); a mesh's corners all 0.
    @location(9) across: vec2<f32>,
    // When its face is drawn in Version 1's drawing order (`face_order`; the later, the higher): set only by the
    // pipelines made with `IN_ORDER`, else 0.
    @location(10) @interpolate(flat) order: f32,
};

// The picture's paths a pipeline is made for (gpu::picture `Paths`): for each of the looks' paths, whether the pictures
// it draws never take it (`PATH_NEVER`), always take it (`PATH_ALWAYS`), or take it by the view's numbers
// (`PATH_BY_VIEW`, the default: the game's question, a check, a picture until its own pipelines are made). A pipeline
// made for a picture's own paths leaves out of its pixel program each path the picture does not take (a row that is
// off costs nothing) and the test of each it does (`path_on`). Each stands for the one test of the view's numbers it
// is named for, so the same view draws the same picture with either (checked on the card: its compiler may round what
// a program keeps differently once a path is left out, so a path is made a constant only where the pictures stay the
// same byte for byte; the dots whole are not: left out, one step of the 16-bit picture changed in about a thousand dark
// pixels of the café, Nov 23; nor is the smooth base where it is taken: taken without its test, his picture at the
// infirmary changed, Nov 24. gpu::picture `Paths::UNTESTED`).
// - `STEADY_3D`: Steady 3D acts (`view.steady.x` above 0).
// - `JITTER`: the jitter's share (`view.jitter.x` above 0). `FINE_JITTER`: Fine Jitter's step (`view.jitter_dots.w`
//   above 0). `DOTS_PIXEL`: a dot on each of the drawn picture's pixels (`view.jitter_dots.x` 2).
// - `EFFECTS_ORIGINAL`: the light layers written as the original writes them (`view.jitter.w` under 0).
// - `OWN_PICTURE`: the effects' area's picture or the original's own colours (`view.jitter.w` above 0).
// - `SMOOTH`: the base carried smooth (`view.jitter_dots.z` above 0).
// - `FOG`: the game's fog on (`view.fog_colour.w` 1; the frame's fog on with a step, as the renderer's `fog_on`). Never
//   taken where the game turns its fog off (the dark places: the school, the dark streets, the boat): its writes, its
//   marks, its ramp and its share then give nothing, and are left out (`fog_on`, `written`, `written_over`,
//   `fog_entry`; looks.wgsl `pixel_light`). A picture with the fog on keeps its test (its programs today's).
// - `POINT_LIGHT`: the frame's light a point light (`view.game_light.w` 1: the flashlight, the lighter, a shot's
//   flash): the light's kind a constant, the other kinds' code left out (`light_kind`). A picture without one (no light,
//   a spot) keeps the view's kind, never or by view alike (left out where there is no light, the café's picture rounds
//   otherwise: 90 to 95 dark pixels by a step of the 16-bit picture, Nov 24).
// - `EFFECTS_FINE`: the effects' dots fine (`view.jitter.w` under -1.5: `fine_effects`), a light layer's write worked
//   at the pixel itself. Always with Effects Fine: the other way, the write at the game pixel's middle (Effects Large's:
//   `to_middle`, `held_in`, `seen_at` and their derivatives), is left out; never with Effects Large: its test left out.
//   (Left out, the card took the light layer's dot index in another order and one column of the flashlight's flare
//   changed; the product is now held in the one order every program took before: `dots_each_way`.)
override STEADY_3D: u32 = PATH_BY_VIEW;
override JITTER: u32 = PATH_BY_VIEW;
override FINE_JITTER: u32 = PATH_BY_VIEW;
override DOTS_PIXEL: u32 = PATH_BY_VIEW;
override EFFECTS_ORIGINAL: u32 = PATH_BY_VIEW;
override OWN_PICTURE: u32 = PATH_BY_VIEW;
override SMOOTH: u32 = PATH_BY_VIEW;
override FOG: u32 = PATH_BY_VIEW;
override POINT_LIGHT: u32 = PATH_BY_VIEW;
override EFFECTS_FINE: u32 = PATH_BY_VIEW;
// HDR's planes beside the picture (`lights_of`) a picture's own pipelines work out only where its final pass reads them
// (gpu::picture `Paths::with_hdr`); the shader's defaults work out both, as a pipeline that draws any view. `HDR_OVER`:
// the over picture's light (its colour), which the final pass reads only for the game's light past white, shown only
// where the game lays its Brightness Level grey (hdr.wgsl step 5; its fourth value, the world surface, is always
// worked out). `HDR_LIT`: the lit area's share, none where the frame's light source has no lit area (`View::lit_area`
// x 0: every share 0 then, as the picture's clear). Both off in today's programs drawing a picture with HDR in use
// whose planes nothing reads: an opaque draw's program with `HDR_LIT` off works the grounded light as HDR's opaque
// program with the lit share works it (looks.wgsl `looked_opaque`).
override HDR_OVER: bool = true;
override HDR_LIT: bool = true;
// The draw's kind (renderer.rs `Kind::no_layer`): an opaque draw that is none of the game's light layers (its record's
// `light.y` and `light.w` both 0: `light_layer`) is drawn by a pipeline made with this on, whose program holds nothing
// only a light layer takes: no write as the original writes it (`original_write`, `worked_from`), no layer's share
// (`light_layer`), no second write for the layers' plane. Each of those is the record's own test, so such a draw is the
// same pixels either way (checked on the card: the pictures byte for byte); the light layers, and every draw of a set
// made for any picture, keep the program with the tests (off, the default).
override NO_LAYER: bool = false;
// The game's flat added light models in Version 1's drawing order (renderer.rs `Cmd::in_order`; docs/notes/hdr-study.md,
// cause 3): a pipeline made with this on draws with no depth test (its depth state's), each face's time in that order
// worked by its corners (`face_order`), and a pixel left out where an opaque face there is drawn after it (`in_order`,
// reading the order's picture). Every other pipeline has it off (the default): no test, the same program.
override IN_ORDER: bool = false;
const PATH_NEVER: u32 = 0u;
const PATH_ALWAYS: u32 = 1u;
const PATH_BY_VIEW: u32 = 2u;

// Whether the picture takes `path`, whose test of the view's numbers is `test`.
fn path_on(path: u32, test: bool) -> bool {
    return path == PATH_ALWAYS || (path == PATH_BY_VIEW && test);
}

// A value kept a value of its own. The card's compiler (Metal's fast math) works a sum or a product together with
// the code around it (a factor two products share taken out of their sum, a product folded into the sum after it), so
// the same lines round otherwise in a program that leaves other code out, as a picture's own pipelines do. A max that
// changes no value (a light's, never under 0) keeps what is inside it worked by itself, in every program alike.
fn held(v: f32) -> f32 {
    return max(v, -3.0e38);
}

// The game's fog is on this picture (`FOG`).
fn fog_on() -> bool {
    return path_on(FOG, view.fog_colour.w > 0.5);
}

// The game's fog is off this picture, as the rules below ask it (`FOG`).
fn fog_off() -> bool {
    return FOG == PATH_NEVER || (FOG == PATH_BY_VIEW && view.fog_colour.w < 0.5);
}

// Steady 3D's jobs (docs/notes/steady-3d.md): what the console did to a 3D draw that is left on it at Resolution
// Original: its corners on whole pixels of the game's screen, its texture spread flat on the screen across each
// triangle.
const STEADY_SNAPPED: u32 = 1u;
const STEADY_FLAT: u32 = 2u;

// The jobs of draw `d`: none when Steady 3D does not act; a mesh's by the view's numbers for a character's drawing or
// a still thing; an effect's (the game's own sprites and shapes, not its mesh drawing) the console's.
fn steady_jobs(d: u32, mesh: bool) -> u32 {
    if !path_on(STEADY_3D, view.steady.x > 0.0) {
        return 0u;
    }
    if !mesh {
        return STEADY_SNAPPED | STEADY_FLAT;
    }
    return u32(select(view.steady.z, view.steady.w, draws[d].light.z > 0.5) + 0.5);
}

// A clip place's x and y (`xy`, its w `w`) on the nearest pixel centre of the game's screen; a corner not before the
// camera as it is.
fn snapped(xy: vec2<f32>, w: f32) -> vec2<f32> {
    if w <= 0.0 {
        return xy;
    }
    let half = view.steady.xy;
    let pixels = (xy / w + vec2<f32>(1.0)) * half;
    return ((floor(pixels) + vec2<f32>(0.5)) / half - vec2<f32>(1.0)) * w;
}

// Where the pixel reads its texture: by depth, or flat on the screen (Steady 3D's `STEADY_FLAT`).
fn texel_place(seen: Seen) -> vec2<f32> {
    if STEADY_3D == PATH_NEVER {
        return seen.place;
    }
    return select(seen.place, seen.flat_place, (seen.steady & STEADY_FLAT) != 0u);
}

// The draw's layer of its picture, and the texels of its picture to each of the game's across and down: 1 for the
// game's own picture, more for a finer one handed in (renderer.rs `with_finer` puts it above the layer).
fn layer_of(draw: Draw) -> i32 {
    return i32(draw.texels.x & 0xffffu);
}

fn detail_of(draw: Draw) -> f32 {
    return f32(max((draw.texels.x >> 16u) & 0x7fffu, 1u));
}

// The top bit of a draw's layer: an effect, which takes its texels as Version 1's drawing takes them (renderer.rs
// `add_item`, `NEAREST_TEXELS`; `texel_at`).
const NEAREST_TEXELS: u32 = 1u << 31u;

// The texel of the draw's picture under a place in the game's texels (nearest; a finer picture's finer texel there):
// the one the place lies in. An effect marked `NEAREST_TEXELS` (renderer.rs `add_item`: every kind but those the game
// keeps on today's, engine::scene `Frame::today_texels`) is taken as Version 1's drawing takes it (its console
// drawing's gpu/raster.rs `Attribs::at`, `span`): each place starts half a texel on at its corner and the texel is
// its whole part, so the place names texel middles and the texel is the one whose middle is nearest.
fn texel_at(place: vec2<f32>, draw: Draw) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(picture));
    let nearest = (draw.texels.x & NEAREST_TEXELS) != 0u;
    let p = select(place, place + vec2<f32>(0.5), nearest);
    let at = clamp(vec2<i32>(floor(p * detail_of(draw))), vec2<i32>(0), size - vec2<i32>(1));
    return textureLoad(picture, at, layer_of(draw), 0);
}

fn apply(r0: vec4<f32>, r1: vec4<f32>, r2: vec4<f32>, p: vec3<f32>) -> vec3<f32> {
    let q = vec4<f32>(p, 1.0);
    return vec3<f32>(dot(r0, q), dot(r1, q), dot(r2, q));
}

fn turn(r0: vec4<f32>, r1: vec4<f32>, r2: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(r0.xyz, v), dot(r1.xyz, v), dot(r2.xyz, v));
}

struct Placed {
    world: vec3<f32>,
    normal: vec3<f32>,
};

// The system a corner naming bone `own` is placed by: that bone's (a bent draw), or its draw's world system.
fn system_of(own: u32, draw: Draw) -> Bone {
    if draw.bones.w == 1u {
        return bones[draw.bones.x + select(draw.bones.y, own, draw.bones.z == 1u)];
    }
    return Bone(draw.world0, draw.world1, draw.world2);
}

// A corner in the world: bent by its bone, or placed by its draw's world system.
fn placed(corner: Corner, draw: Draw) -> Placed {
    let s = system_of(corner.bone, draw);
    var out: Placed;
    out.world = apply(s.row0, s.row1, s.row2, corner.position);
    out.normal = turn(s.row0, s.row1, s.row2, corner.normal);
    return out;
}

// An effect's corner names its own draw's record, with this bit set (a mesh's corner names a bone), so the effects
// that follow one another with the same picture and blend are one draw.
const EFFECT: u32 = 1u << 31u;

// A check's own settings (tools/drawn-check; renderer.rs `Check`), both off in every pipeline the app's picture is
// drawn with, so its picture and its cost are as without them. `SHAKE`: each corner is drawn up to this many metres
// nearer or farther in depth only, by its number (`shake_of`): where the picture comes out different, what is seen
// there was decided by less than that. `NAMES`: an opaque pixel is written as its draw's number, not its colour.
override SHAKE: f32 = 0.0;
override NAMES: bool = false;

// A corner's share of the shake, -1 .. 1, the same for the same corner every time (a whole-number hash of its number).
fn shake_of(i: u32) -> f32 {
    var x = i * 747796405u + 2891336453u;
    x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
    x = (x >> 22u) ^ x;
    return f32(x & 0xffffu) / 32767.5 - 1.0;
}

// An effect's corner (`vs_scene`), or a mesh's (`vs_mesh`).
@vertex
fn vs_scene(corner: Corner, @builtin(instance_index) instance: u32, @builtin(vertex_index) number: u32) -> Seen {
    var out = scene_seen(corner, instance, number);
    if IN_ORDER {
        // (An effect in Version 1's order: at its own depth less its bias (its record's extra y, `Item::nearer`: where
        // its own rule links it, the flare's hidden halo 7 steps farther when the cone points away), or at the fixed
        // place of the order the game links it at (`Item::ordered_at`, its record's extra w), no layer's steps.)
        let at = draws[out.draw].extra.w;
        out.order = orders[out.draw].z - (orders[out.draw].x + order_steps(select(out.depth - draws[out.draw].extra.y, at, at > 0.0)));
    }
    return out;
}

fn scene_seen(corner: Corner, instance: u32, number: u32) -> Seen {
    var seen = seen_corner(corner, instance, number);
    if (corner.bone & EFFECT) != 0u {
        // (An effect is six corners, its quad's four as two triangles: top left, top right, bottom left, then top
        // right, bottom right, bottom left; renderer.rs `add_item`.)
        var quad = array<vec2<f32>, 6>(vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0));
        seen.across = quad[number % 6u];
    }
    let jobs = steady_jobs(0u, false);
    if (jobs & STEADY_SNAPPED) == 0u {
        return steadied(seen, jobs, vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 1.0);
    }
    // (An effect lies in the plane its facing gives: a sprite's and a streak's toward the camera, a decal's and a
    // shaded shape's its own; one at a fixed depth keeps it.)
    let draw = draws[seen.draw];
    let p = placed(corner, draw);
    let at = apply(view.row0, view.row1, view.row2, p.world);
    let n = select(turn(view.row0, view.row1, view.row2, p.normal), vec3<f32>(0.0), draw.extra.w > 0.0);
    return steadied(seen, jobs, at, n, nearer_of(corner, draw, at.z, number), 1.0);
}

// A seen corner with Steady 3D's jobs `jobs` (`steady_jobs`): on its whole pixel when `STEADY_SNAPPED`, and drawn at
// the depth its face's plane (through its view place `at`, facing `n`; none: 0) has where it is now drawn, `nearer` its
// depth less its bias as `seen_corner` drew it, `share` its sheet's (`nearer_of`: a laid face's depth moves by its
// surface's plane's, its own times the share). Snapping moves a corner on the screen, not in depth: across the face
// the depth would then tilt by the face's depth slope times the move, far more than the steps that keep faces in one
// plane in the game's order (docs/notes/coplanar-faces.md: a stack's millimetre, a sheet's move, an effect's bias), and
// a face the game draws later (the notepad's mat on the café counter) would sink under the one it lies on. At the
// plane's own depth every pixel of a face keeps the depth the face has there, so the order holds as with exact
// corners. A corner the plane cannot place (the face edge-on there, nearer than the near plane) keeps its depth.
fn steadied(seen: Seen, jobs: u32, at: vec3<f32>, n: vec3<f32>, nearer: f32, share: f32) -> Seen {
    var out = seen;
    out.steady = jobs;
    if (jobs & STEADY_SNAPPED) == 0u {
        return out;
    }
    let w = seen.clip.w;
    let xy = snapped(seen.clip.xy, w);
    out.clip = vec4<f32>(xy, seen.clip.zw);
    // (A hair over its whole texel, as the corner's colour: a snapped corner lies on a pixel's middle, so that pixel
    // takes the corner's own place, which spread across the shape may arrive a rounding error under it, and the
    // pixel floors it into the texel beside.)
    out.place = seen.place + vec2<f32>(1.0 / 256.0);
    out.flat_place = seen.flat_place + vec2<f32>(1.0 / 256.0);
    if w < view.lens.z {
        return out;
    }
    // The view rays (z 1) through the corner's place before and after: its own, and where it is drawn now.
    let before = vec3<f32>(seen.clip.x / (w * view.lens.x), -seen.clip.y / (w * view.lens.y), 1.0);
    let now = vec3<f32>(xy.x / (w * view.lens.x), -xy.y / (w * view.lens.y), 1.0);
    let a = dot(n, before);
    let b = dot(n, now);
    if a * b <= 0.0 {
        return out;
    }
    // The plane's depth on the new ray (the corner lies on it: n . at = at.z * a), the bias kept.
    let moved = nearer + share * (at.z * a / b - at.z);
    out.clip.z = min(view.lens.z / max(moved / share, view.lens.z), 1.0) * w / share;
    return out;
}

// The two numbers of a corner's sheet in `sheets` (renderer.rs `InPlane`): how much nearer its faces are drawn over
// another thing's faces in their plane, and its share (`nearer_of`); none and 1 where its mesh has none.
fn sheet_of(corner: Corner, draw: Draw) -> vec2<f32> {
    let sheet = corner.stack >> 8u;
    if draw.extra.w >= 0.0 || sheet == 0u {
        return vec2<f32>(0.0, 1.0);
    }
    let at = 2u * (u32(-draw.extra.w) - 1u + sheet - 1u);
    return vec2<f32>(sheets[at], sheets[at + 1u]);
}

// The depth a corner at view depth `z` is drawn at before the near plane holds it: nearer by the draw's bias and its
// face's sheet and stack, or the draw's fixed depth (`seen_corner`). The sheet's share: a face laid on a surface of a farther layer (resources.rs `flats_laid`, the laid rule: a notice on its wall, a sign on its
// plate) is drawn at that surface's depth on its own ray, its depth times the share (the two planes lie parallel, so
// on every ray the same share): in depth only, to the numbers' rounding, nothing moved on the screen.
fn nearer_of(corner: Corner, draw: Draw, z: f32, number: u32) -> f32 {
    let sheet = sheet_of(corner, draw);
    var nearer = z * sheet.y - draw.extra.y - sheet.x - f32(corner.stack & 0xFFu) * (0.5 * STACK_STEP);
    if draw.extra.w > 0.0 {
        nearer = draw.extra.w;
    }
    if SHAKE != 0.0 {
        nearer -= SHAKE * shake_of(number);
    }
    return nearer;
}

// Where a corner is drawn in the world: its own place, or, for a face laid on a surface (`nearer_of`'s share), the
// surface's point on the same ray from the eye, so the pixel's own light, shadow and contact shade (looks.wgsl) are
// those of the place it is seen at, the surface it lies on. (The eye is the camera's own place, as the share's is
// (renderer.rs `lift_share`): the rows carry the picture's aspect in their heights, so their turn undone gives another.)
fn drawn_at(corner: Corner, draw: Draw, world: vec3<f32>) -> vec3<f32> {
    let share = sheet_of(corner, draw).y;
    if share == 1.0 {
        return world;
    }
    return view.eye.xyz + (world - view.eye.xyz) * share;
}

fn seen_corner(corner: Corner, instance: u32, number: u32) -> Seen {
    let d = select(instance, corner.bone & ~EFFECT, (corner.bone & EFFECT) != 0u);
    let draw = draws[d];
    let p = placed(corner, draw);
    let v = apply(view.row0, view.row1, view.row2, p.world);
    var out: Seen;
    // Depth = near / (z less the draw's bias and the face's stack, held at the near plane): nearer in depth only, never
    // moved on the screen. A face is drawn whole however near the camera it comes, as Version 1 draws it (it leaves
    // out only a face wholly behind the camera): the card cuts it only at the camera itself, and holds a depth nearer
    // than the near plane at the nearest (the scene's pipelines' `unclipped_depth`). A corner nearer than the near
    // plane, or behind the camera, keeps the near plane's term (clip z = near, as every corner of a face with no bias
    // has), so the depth runs on across the face as the face does; with its own z there (negative behind the camera),
    // the card cut the face where that crossed 0, next to its far corner, and the face shrank to a sliver. A bias past
    // the near plane (a thing the game draws in front of everything) stops at it, and never a rounding past it.
    // (A laid face's share holds at that corner too, the depth of its surface's plane there: held without it, the face's
    // depth ran from the surface's to its own across it, and the surface covered it.)
    let share = sheet_of(corner, draw).y;
    let biased = max(nearer_of(corner, draw, v.z, number) / share, view.lens.z);
    let z = max(v.z, view.lens.z);
    let x = view.lens.x * v.x - view.pick.x * v.z;
    let y = -view.lens.y * v.y - view.pick.y * v.z;
    out.clip = vec4<f32>(x, y, min(view.lens.z * z / biased, z) / share, v.z);
    out.place = corner.place;
    out.flat_place = corner.place;
    out.steady = 0u;
    out.across = vec2<f32>(0.0);
    out.draw = d;
    out.depth = v.z;
    let c = game_corner(corner, draw, p.world, p.normal, v.z);
    // (A hair over its whole value: spread across the shape, a corner's whole value may arrive a rounding error under
    // it, and the pixel floors it.)
    out.lit = c.lit + vec3<f32>(1.0 / 256.0);
    out.fog = c.fog;
    out.base = c.base + vec3<f32>(1.0 / 256.0);
    out.over_base = c.over_base;
    return out;
}

// A mesh's corner: as `vs_scene` with the mesh's Steady 3D jobs, and off the screen when its face is not drawn by the
// original's facing rule (facing.wgsl), tested on its face's corners placed as they are drawn (on their whole pixels
// when snapped, as the game tests its whole-pixel corners).
@vertex
fn vs_mesh(corner: Corner, @builtin(instance_index) instance: u32, @builtin(vertex_index) number: u32) -> Seen {
    var out = mesh_seen(corner, instance, number);
    if IN_ORDER {
        out.order = face_order(instance, number);
    }
    return out;
}

// ---- Version 1's drawing order (`IN_ORDER`): the console draws each face at its place in its drawing order, the
// farther first, with no depth: its depth in the order's steps (its view depth in the game's 1/256 m, at least 32, by
// 8: gfx/mesh.rs `entry`, the world's shift 1) plus its model's layer's steps; among faces at one place the one linked
// first is drawn last ----

// When the face of draw `d`'s corner `number` is drawn in Version 1's order: its place in the order, counted down
// (the farther, the earlier), and its thing's share among faces at one place (`orders`' z).
fn face_order(d: u32, number: u32) -> f32 {
    let o = orders[d];
    let draw = draws[d];
    let face = faces[number];
    let quad = face.w != NO_CORNER;
    var far = 0.0;
    var sum = 0.0;
    for (var k = 0u; k < 4u; k = k + 1u) {
        // (A triangle's third corner counts twice in its average, as the game's.)
        let i = face[select(k, 2u, k == 3u && !quad)];
        let s = system_of(face_corner_bone(i), draw);
        let z = apply(view.row0, view.row1, view.row2, apply(s.row0, s.row1, s.row2, face_corner_place(i))).z;
        far = max(far, z);
        sum = sum + z;
    }
    return o.z - (o.x + order_steps(select(far, sum / 4.0, o.y > 0.5)));
}

// A depth (metres) in the drawing order's steps.
fn order_steps(z: f32) -> f32 {
    return floor(max(z * 256.0, 32.0) / 8.0);
}

// The order's picture (renderer.rs `order_pass`): when each pixel's last opaque face is drawn in Version 1's order, of
// all the opaque faces there, whichever stands nearer (Version 1 shows the last drawn, the card the nearest: where they
// differ, Version 1's last face hides the light), its cut texels left out as its own draw leaves them. The pass's depth
// holds the time: any time, earlier or later, in 0 .. 1, the later the greater.
struct OrderTarget {
    @location(0) order: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn fs_order(seen: Seen) -> OrderTarget {
    _ = colour_of(seen);
    return OrderTarget(vec4<f32>(seen.order, 0.0, 0.0, 1.0), exp2((seen.order - 1.0) / 4096.0));
}

// No opaque face at the pixel yet: earlier than any time in the order.
const ORDER_NONE: f32 = -1.0e30;

// The order's picture where the order pass draws, before its faces (renderer.rs `order_pass`: only that box cleared).
@fragment
fn fs_order_clear() -> OrderTarget {
    return OrderTarget(vec4<f32>(ORDER_NONE, 0.0, 0.0, 1.0), 0.0);
}

// A light in Version 1's order (`IN_ORDER`): left out where Version 1 draws an opaque face there after it.
fn in_order(seen: Seen) {
    if seen.order <= textureLoad(order_picture, vec2<i32>(seen.clip.xy), 0).r {
        discard;
    }
}

fn mesh_seen(corner: Corner, instance: u32, number: u32) -> Seen {
    let jobs = steady_jobs(instance, true);
    let seen = seen_corner(corner, instance, number);
    let draw = draws[instance];
    let face = faces[number];
    let quad = face.w != NO_CORNER;
    var at: array<vec3<f32>, 4>;
    var p: array<vec3<f32>, 4>;
    var own = 0u;
    for (var k = 0u; k < select(3u, 4u, quad); k = k + 1u) {
        let i = face[k];
        let s = system_of(face_corner_bone(i), draw);
        at[k] = apply(view.row0, view.row1, view.row2, apply(s.row0, s.row1, s.row2, face_corner_place(i)));
        p[k] = vec3<f32>(view.lens.x * at[k].x, -view.lens.y * at[k].y, at[k].z);
        if (jobs & STEADY_SNAPPED) != 0u {
            p[k] = vec3<f32>(snapped(p[k].xy, p[k].z), p[k].z);
        }
        if i == number {
            own = k;
        }
    }
    // Steady 3D: the corner's face's plane, of the triangle it is drawn in (a quad's fourth corner the second's).
    var out = seen;
    if (jobs & STEADY_SNAPPED) != 0u {
        let t = select(vec3<u32>(0u, 1u, 2u), vec3<u32>(2u, 1u, 3u), own == 3u);
        let n = cross(at[t.y] - at[t.x], at[t.z] - at[t.x]);
        let fixed = draw.extra.w > 0.0;
        out = steadied(seen, jobs, at[own], select(n, vec3<f32>(0.0), fixed), nearer_of(corner, draw, at[own].z, number), sheet_of(corner, draw).y);
    } else {
        out = steadied(seen, jobs, vec3<f32>(0.0), vec3<f32>(0.0), 0.0, 1.0);
    }
    if !face_drawn(p, quad) {
        out.clip = OFF_SCREEN;
    }
    return out;
}

const CLEAR: u32 = 0u;
const SEE_THROUGH: u32 = 1u;
const SOLID: u32 = 2u;

// A texel's mark from its alpha: 0 clear, 128 see-through, 255 solid.
fn mark_of(a: f32) -> u32 {
    if a < 0.25 {
        return CLEAR;
    }
    if a < 0.75 {
        return SEE_THROUGH;
    }
    return SOLID;
}

// Whether a draw drawing `which` texels (the renderer's `texels.y`) draws a texel of `mark` and colour `rgb`: 1 the
// solid ones, 2 the see-through ones, 4 every one (a whole model made see-through: every colour marked, a clear one
// drawn as black), 5 every one but a black see-through one (a whole model made solid: every mark taken away, so that
// one is clear); otherwise every one not clear.
fn drawn(which: u32, mark: u32, rgb: vec3<f32>) -> bool {
    switch which {
        case 1u: { return mark == SOLID; }
        case 2u: { return mark == SEE_THROUGH; }
        case 4u: { return true; }
        case 5u: { return mark == SOLID || (mark == SEE_THROUGH && any(rgb > vec3<f32>(0.0))); }
        case 6u: { return mark == CLEAR; }
        default: { return mark != CLEAR; }
    }
}

// Whether a draw may cut texels out. A draw with no texel cut out where it lies (the renderer checks each part once
// against its picture) is drawn by a pipeline made with this off: it never discards, so the card can skip its hidden
// pixels before shading them. Its pixels are the same either way.
override CUTS: bool = true;

// The pixel's texel (in the game's colour values) and its mark in alpha (`mark_of`): the texel under the pixel, its own,
// nearest; discarded when it is not one this draw draws.
fn picked_marked(seen: Seen) -> vec4<f32> {
    let draw = draws[seen.draw];
    let texel = texel_at(texel_place(seen), draw);
    picked = texel;
    picked_here = !(EFFECTS_ORIGINAL != PATH_NEVER && !NO_LAYER && original_write && !fine_effects());
    if CUTS && !drawn(draw.texels.y, mark_of(texel.a), texel.rgb) {
        discard;
    }
    return texel;
}

// The texel the pixel's colour was worked from (`picked_marked`), and whether it is the one at the pixel's own place
// (not at its game pixel's middle, as a light layer written as the original writes it takes it: `worked_from`): the
// mark the pixel's write leaves is that texel's (`mark_written`), not fetched again.
var<private> picked: vec4<f32>;
var<private> picked_here: bool = false;

// ---- The game's light ----

fn light_kind() -> u32 {
    if POINT_LIGHT == PATH_ALWAYS {
        return 1u;
    }
    return u32(view.game_light.w + 0.5);
}

// The game's point-light shade (its 128ths as a share, 1 = the picture as it is) at offset `o` from the light (metres)
// for a place facing it by `facing` (the cosine of the turn from the light, 1 squarely, none when below 0), without
// the ambient light and before the brightest (V2's gfx/env.rs `normal_shade`, gfx/mesh.rs `shade_by_point_light`), in
// the game's whole numbers and their holds. In the game's 1/256 m: x = 65536 s cos(a) / r (a the place's angle from the
// light's direction, s its strength: nothing behind the light), y = 65536 facing / r, each held at 2047; cue = 2^24 s /
// r^2 held at 4096 (s in the game's 16ths there); the shade is (x y + y (cue / 16)) / 32 less 16 (never below 0), plus x / 2 + cue / 4 at most 48,
// which needs no facing; every division the game's whole-number one. The 65536 / r^2 in each is the game's: it works
// the light out as a projection at distance 16 of the place's offset from the light, so it is 16 over the offset's
// square in whole 4096ths (`light_reach`), and that projection's factor is held just under 2, as the 2047s and the
// 4096 are its holds: within 0.75 m of the light (16 over 8 or less) every term stays at the factor 2 and falls with
// the distance instead of rising, so a place right by the light is lit less, not more (Harry by his own flashlight).
fn point_shade(o: vec3<f32>, facing: f32) -> f32 {
    let strength = view.game_light.z;
    let p = o * 256.0;
    let r2 = max(dot(p, p), 1.0);
    let reach = light_reach(r2);
    let x = floor(clamp(reach * strength * dot(view.light_direction.xyz, p), 0.0, 2047.0));
    let y = floor(clamp(reach * facing * sqrt(r2), 0.0, 2047.0));
    let cue = floor(clamp(16.0 * reach * floor(16.0 * strength), 0.0, 4096.0));
    let lit = max(floor((x * y + y * floor(cue / 16.0)) / 32.0) - 16.0, 0.0);
    return (lit + min(floor(x / 2.0) + floor(cue / 4.0), 48.0)) / 128.0;
}

// The game's light projection's factor for an offset from the light whose square is `r2` (the game's 1/256 m): 16
// over that square in whole 4096ths, its depth (Version 1's gfx/mesh.rs `set_point_light`, `shade_by_point_light`,
// gfx/env.rs `normal_shade`: projected at distance 16; the depth held at 65535), held at the projection's most, just
// under 2 (131071 65536ths), which it reaches at a depth of 8 or less (nearer than 0.75 m).
fn light_reach(r2: f32) -> f32 {
    let depth = min(floor(r2 / 4096.0), 65535.0);
    if depth <= 8.0 {
        return 131071.0 / 65536.0;
    }
    return 16.0 / depth;
}

// The handed light's shade of a thing at `world` facing `normal` by the game's own formula (its 128ths as a share),
// without the ambient light and before the brightest: a point light's (`point_shade`); a light from one way, its
// strength by how squarely it faces along it. With no normal (an effect lit as a whole) the place faces the light.
fn game_light_at(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let faces = dot(normal, normal) > 0.0;
    switch light_kind() {
        case 1u: {
            let o = world - view.light_place.xyz;
            let d = length(o);
            let facing = select(1.0, select(1.0, dot(normal, -o) / d, d > 0.0), faces);
            return point_shade(o, facing);
        }
        case 2u: {
            return view.game_light.z * select(1.0, max(dot(normal, -view.light_direction.xyz), 0.0), faces);
        }
        default: {
            return 0.0;
        }
    }
}

// The light the game sets for one part of a character before it lights the part's corners (its 128ths as a share): the
// light row, by which a corner is lit as squarely as it faces it, counted twice; and `round`, what a corner takes
// whichever way it faces, the ambient light in it.
struct PartLight {
    row: vec3<f32>,
    round: f32,
};

// What a corner (or a pixel) facing `normal` takes of its part's light: the row's light counts twice, as the game's
// light row of 1 lights a colour to 256, twice the picture as it is (the lighting's colour rows are the tint, its
// result the 16th of its sum).
fn part_lit(normal: vec3<f32>, light: PartLight) -> f32 {
    return light.round + 2.0 * max(dot(normal, light.row), 0.0);
}

// The game's light for the part of a character whose middle is at `centre` (Version 1's gfx/mesh.rs `draw_lit_model`,
// `set_point_light`, `set_directional_light`, `set_model_colour`). Everything is faded by the fog at the part's middle
// first (`part_fade`). A point light: its shade worked out once at the middle, facing the light, halved, at most the
// brightest, then faded; a quarter of that, at most 40, goes with the ambient light into the colour the part takes
// whichever way it faces (the game's back colour, faded again with it); the rest lights it by how squarely it faces the
// way from its middle to the light (the game's light row, each of its parts held at 1.4). A light from one way: its
// strength, faded and halved into the row.
fn character_light(centre: vec3<f32>) -> PartLight {
    let fade = part_fade(centre);
    let ambient = view.game_light.x * fade;
    switch light_kind() {
        case 1u: {
            let o = centre - view.light_place.xyz;
            let shade = floor(point_shade(o, 1.0) * 128.0 + 0.5);
            let strength = floor(min(floor(shade / 2.0), floor(view.game_light.y * 128.0)) * fade);
            let around = min(floor(strength / 4.0), 40.0);
            let d = length(o);
            let way = select(vec3<f32>(0.0), -o / d, d > 0.0);
            let row = clamp(way * (strength - around) / 128.0, vec3<f32>(-1.4), vec3<f32>(1.4));
            // (The ambient light and the light all round, each faded, are two products that share the fade: each is
            // kept a value of its own, and their sum (`held`). In a program with the point light a constant
            // (`POINT_LIGHT`) the card's compiler worked the two together, and with the fog on and the light neither
            // at its brightest nor out, the light over Harry's base moved by a step of the HDR picture: Nov 24, the
            // flashlight switched off and on in the infirmary.)
            return PartLight(row, held(held(ambient) + held(around / 128.0 * fade)));
        }
        case 2u: {
            return PartLight(-view.light_direction.xyz * view.game_light.z * fade * 0.5, ambient);
        }
        default: {
            return PartLight(vec3<f32>(0.0), ambient);
        }
    }
}

// What the fog leaves of a character's part's light (0 .. 1), its middle at `centre`: 4096 less 16 times the fog
// ramp's entry (0 .. 255) at the middle's view depth, in 4096ths (Version 1's gfx/mesh.rs `draw_lit_model`; past the
// ramp, 16); all of it with the fog off.
fn part_fade(centre: vec3<f32>) -> f32 {
    let depth = apply(view.row0, view.row1, view.row2, centre).z;
    let entry = floor(fog_entry(depth) * 255.0 + 0.5);
    return (4096.0 - 16.0 * entry) / 4096.0;
}

// The middle of the part drawn by `draw`: its bone's place for a bent mesh, its world system's place otherwise.
fn part_centre(draw: Draw) -> vec3<f32> {
    if draw.bones.w == 1u {
        let bone = bones[draw.bones.x + draw.bones.y];
        return vec3<f32>(bone.row0.w, bone.row1.w, bone.row2.w);
    }
    return vec3<f32>(draw.world0.w, draw.world1.w, draw.world2.w);
}

// The middle of the part whose light a character's corner takes: the part the corner belongs to. A face stitched across
// a joint has corners of two parts, and the game lights each part's corners once, as that part is drawn, in that part's
// light; the parts drawn after it take the lit corners as they are (Version 1's gfx/mesh.rs `light_normals` into the
// slots `draw_lit_mesh` reads), so two faces that meet on a joint have one light along it. (A corner and its facing
// always come from one part: docs/notes/shared-corners.md.) With no light the game gives the whole part it draws one
// colour (`set_model_colour`): the middle of the part drawn.
fn corner_centre(corner: Corner, draw: Draw) -> vec3<f32> {
    if light_kind() == 0u {
        return part_centre(draw);
    }
    let own = system_of(corner.bone, draw);
    return vec3<f32>(own.row0.w, own.row1.w, own.row2.w);
}

// The game's own shade of a surface's corner at `world` facing `normal` (128 = as it is, without the tint), by the
// light's kind: none, the ambient light; a point light, the game's formula from the corner's place from the light in
// its 1/256 m (`o`), how far along the light's direction it lies (`x`) and how squarely it faces the light (`y`), both
// over the square of its distance and held at 2047, and the light's depth term (`cue`): their product less 16, plus the
// ambient light, plus up to 48 near the light, at most the brightest; a light from one way, the ambient light plus the
// light's strength by how squarely the corner faces along it, at most 255. `normal` as the game has it (its own length:
// the game takes its normal as it is, so a model whose normals are short takes that share of the facing light).
fn game_shade(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let ambient = floor(view.game_light.x * 128.0);
    let kind = light_kind();
    let strength = view.game_light.z;
    if kind == 1u {
        let o = world - view.light_place.xyz;
        let d = length(o);
        let facing = select(0.0, dot(normal, -o) / d, d > 0.0);
        return min(floor(point_shade(o, facing) * 128.0 + 0.5) + ambient, floor(view.game_light.y * 128.0));
    }
    if kind == 2u {
        let facing = max(dot(normal, -view.light_direction.xyz), 0.0);
        return min(floor((strength * facing + view.game_light.x) * 128.0), 255.0);
    }
    return ambient;
}

// ---- The fog ----

// The fog at view depth `depth` as the game reads it per corner: the ramp's entry for the depth, all fog past its end;
// none with the fog off. Without the intensity.
fn fog_entry(depth: f32) -> f32 {
    if fog_off() || view.fog_rule.x <= 0.0 {
        return 0.0;
    }
    let i = u32(floor(max(depth, 0.0) / view.fog_rule.x));
    if i >= u32(view.fog_rule.y) {
        return 1.0;
    }
    return ramp[i];
}

struct CornerColour {
    lit: vec3<f32>,
    fog: vec2<f32>,
    // (HDR's.) The colour lit only to the unlit base, and the light over it (`Seen`).
    base: vec3<f32>,
    over_base: f32,
};

// A corner's colour, in the game's colour values (128 = as it is, held to 0 .. 255 as the game held its corner
// colours), and its fog as the game fogged a corner: its colour faded by the ramp's entry, the fog's colour laid over by
// the entry and the intensity. A layer that adds or subtracts is only faded. A character's fog is laid on by its one
// amount (`written`). A lit item (a leaf quad) comes with its colour already faded, as the game fades it: once for
// its whole group (game's map/glows.rs); only the light added here is faded at the corner, and the fog's colour is
// laid over it by the fog at its own depth.
fn game_corner(corner: Corner, draw: Draw, world: vec3<f32>, normal: vec3<f32>, depth: f32) -> CornerColour {
    let shade = floor(corner.shade.rgb * 255.0 + 0.5);
    let base = draw.colour.rgb * shade;
    var lit = base;
    var fog = vec2<f32>(0.0);
    let how = draw.texels.w;
    let blend = draw.texels.z;
    let sums = blend == 1u || blend == 2u || blend == 4u;
    // (HDR's: the colour lit only to the unlit base, and the light the source put over it.)
    var unlit = base;
    var over_base = 0.0;
    switch how {
        case 0u: {
            let shade_now = game_shade(world, normal);
            lit = base * view.tint.rgb * shade_now / 128.0;
            let floor_shade = min(floor(view.game_light.x * 128.0), select(255.0, floor(view.game_light.y * 128.0), light_kind() == 1u));
            unlit = base * view.tint.rgb * min(shade_now, floor_shade) / 128.0;
            over_base = max(shade_now - floor_shade, 0.0);
            // With a light and no fog, a corner whose shade is under 8 is black, not dim (Version 1's gfx/mesh.rs
            // `draw_lit_quad`: its colour faded by the shade only from 8 up).
            if view.fog_colour.w < 0.5 && light_kind() != 0u && shade_now < 8.0 {
                lit = vec3<f32>(0.0);
                unlit = vec3<f32>(0.0);
            }
        }
        case 1u: {
            // A character as the game lights one, at the corner.
            let centre = corner_centre(corner, draw);
            let light = part_lit(normal, character_light(centre));
            lit = base * view.tint.rgb * light;
            let alone = view.game_light.x * part_fade(centre);
            unlit = base * view.tint.rgb * min(light, alone);
            over_base = max(light - alone, 0.0) * 128.0;
        }
        case 2u: {
            lit = shade * (draw.colour.rgb + view.light_colour.rgb * game_light_at(world, normal) * (1.0 - fog_entry(depth)));
            unlit = shade * draw.colour.rgb;
            over_base = game_light_at(world, normal) * (1.0 - fog_entry(depth)) * 128.0;
        }
        default: {}
    }
    if how == SURFACE || how == LIT_ITEM {
        let f = fog_entry(depth);
        let over = min(f + view.fog_rule.z, 1.0) * view.fog_colour.w;
        if how == SURFACE {
            lit = lit * select(1.0 - f, 1.0 - over, sums);
            unlit = unlit * select(1.0 - f, 1.0 - over, sums);
        }
        fog = vec2<f32>(f, select(over, 0.0, sums));
    }
    var out: CornerColour;
    out.lit = clamp(floor(lit), vec3<f32>(0.0), vec3<f32>(255.0));
    out.fog = fog;
    out.base = clamp(floor(unlit), vec3<f32>(0.0), vec3<f32>(255.0));
    out.over_base = over_base;
    return out;
}

// ---- The pixel ----

// The game's white (its 5-bit 31, eight to a step): 1 in the picture, which holds the game's whole values over it. The
// final pass shows them as the screen does (output.wgsl `shown`).
const WHITE: f32 = 248.0;

// One write of a colour of the game's `c` (0 .. 255) as Version 1 lays it in Full Color, in the picture's values: a
// shape the game dithers keeps its whole value 4 lower (never under black nor over the game's white); one it does not
// keeps the console's own value, its 5 bits. With the base smooth the dithered write keeps its value as it is (`kept`).
fn laid(c: vec3<f32>, dithered: bool) -> vec3<f32> {
    return laid_on(cut(c), floor(c), dithered);
}

// `laid` with the jitter worked on `whole`, the write's value as the game's whole steps give it (`c`'s whole value, or
// for a pixel's colour the one its light in whole steps gives: `today_level`): the jitter's dots, their strength and
// their rounding exactly as without the smooth base; with the base smooth, what the whole value dropped (`c` less it)
// is laid back under the jitter, so the jitter is the same over a smooth base.
fn laid_on(c: vec3<f32>, whole: vec3<f32>, dithered: bool) -> vec3<f32> {
    let v = kept(c);
    if middle_pass {
        if middle_count < 2u {
            // (Fine Jitter's dots are of the value as the base carries it.)
            middle_values[middle_count] = select(whole, v, view.jitter_dots.w > 0.0);
        }
        middle_count += 1u;
        return vec3<f32>(0.0);
    }
    // (Only the base's write, the shaded one, takes the smooth value; the console's own 5 bits and its dither are of
    // the whole value, as they always were.)
    let own = floor(min(whole, vec3<f32>(255.0)) / 8.0) * 8.0;
    let shaded = min(max(v - vec3<f32>(4.0), vec3<f32>(0.0)), vec3<f32>(WHITE));
    if EFFECTS_ORIGINAL != PATH_NEVER && !NO_LAYER && original_write {
        // One of the game's light layers written as the original writes it: the console's own value of the write at
        // its game pixel's middle (`worked_from`), so each of its dots is whole.
        return select(own, console_dithered(whole, view.jitter_from.z), dithered) / WHITE;
    }
    if path_on(OWN_PICTURE, view.jitter.w > 0.5) {
        // The effects' area's picture (gpu::area), or the Color Look Original Dither's: never the jitter; with Original
        // Dither every write the game dithers is the console's own value, so it shows the original's whole pixel.
        if dithered && view.jitter.w > 1.5 {
            return console_dithered(whole, view.jitter_from.z) / WHITE;
        }
        return select(own, shaded, dithered) / WHITE;
    }
    if path_on(JITTER, view.jitter.x > 0.0) && path_on(FINE_JITTER, view.jitter_dots.w > 0.0) && dithered {
        // Fine Jitter: the same dots of the value as the base carries it, on its finer step.
        var at = v;
        if view.jitter_dots.x > 0.5 {
            at = dot_value(v);
        }
        return fine_jittered(at, shaded) / WHITE;
    }
    if path_on(JITTER, view.jitter.x > 0.0) && dithered {
        let shaded_whole = min(max(whole - vec3<f32>(4.0), vec3<f32>(0.0)), vec3<f32>(WHITE));
        // (The value the dot is of: the write's own on the game's pixels, else `dot_value`'s; the jitter's sums worked
        // out once for either.)
        var at = whole;
        if view.jitter_dots.x > 0.5 {
            at = dot_value(whole);
        }
        let jittered_whole = jittered(at, shaded_whole);
        if keep_base {
            base_jittered = jittered_whole;
            base_kept = true;
            keep_base = false;
        }
        return min(jittered_whole + (v - whole), vec3<f32>(WHITE)) / WHITE;
    }
    if middle_ready {
        writes_seen += 1u;
    }
    return select(own, shaded, dithered) / WHITE;
}

// (Dots whole) the writes of this pixel's shape worked out at its dot's middle (`middle_of`), in their order, and how
// many; while `middle_ready`, the k-th write of the pixel takes the k-th of them as its dot's value.
var<private> middle_pass: bool = false;
var<private> middle_ready: bool = false;
var<private> middle_values: array<vec3<f32>, 2>;
var<private> middle_count: u32 = 0u;
var<private> writes_seen: u32 = 0u;

// The value a write's dot is taken from: its own (dots on each drawn pixel), or, with the dots whole, the same write's
// at the dot's middle.
fn dot_value(v: vec3<f32>) -> vec3<f32> {
    var at = v;
    if middle_ready {
        if writes_seen < middle_count && writes_seen < 2u {
            at = middle_values[writes_seen];
        }
        writes_seen += 1u;
    }
    return at;
}

// The pixel being written (the jitter's place), and the console's 4x4 dot there on the jitter's grid (`dot_here`): set
// where a pixel's colour is worked out (`at_pixel`). The dot is worked out once a pixel, for every write of the pixel
// the jitter takes (`jittered`, `fine_jittered`), not once a write.
var<private> here: vec2<f32>;
var<private> jitter_dot: f32;

fn at_pixel(at: vec2<f32>) {
    here = at;
    jitter_dot = dot_here();
}

// The picture is the Color Look's with the game's light layers written as the original writes them (`View::jitter.w`
// under 0; gpu::picture `EFFECTS_ORIGINAL`, `EFFECTS_FINE`; engine::picture `Effects::Large`, `Effects::Fine`).
fn effects_original() -> bool {
    return path_on(EFFECTS_ORIGINAL, view.jitter.w < -0.5);
}

// One of the game's light layers written as the original writes it (the owner, Nov 21: "For every other effect that is
// in the game that has this dither pattern, it should look like the original"; docs/notes/look-and-effects.md): the
// pixel is a light layer's (the flashlight's flare, a flame, gunfire...: `Draw::light`). The original works a write
// once for each of its pixels, adds the console's dot there and cuts it to the 5-bit step, so each of its dots is one
// value. With the dots the game pixel's size every pixel of the picture lying in one of the game's pixels takes that
// one write: the layer's value at the game pixel's middle (`worked_from`), the console's dot, the cut (`laid_on`); with
// the dots fine each pixel takes its own value, that game pixel's dot and the cut (`fine_effects`). Laid by the game's
// own blend over the Color Look's picture. Set where a pixel's colour is worked out.
var<private> original_write: bool = false;

// From a pixel to the middle of the dot it lies in (one of the game's pixels, `per` of them to a pixel down), in the
// picture's pixels.
fn to_middle(seen: Seen, per_down: f32) -> vec2<f32> {
    let per = per_down * vec2<f32>(view.jitter_from.w, 1.0);
    let g = floor((seen.clip.xy - view.jitter_from.xy) * per);
    return view.jitter_from.xy + (g + vec2<f32>(0.5)) / per - seen.clip.xy;
}

// A move `d` from a pixel of an effect's quad held inside the quad (`Seen::across`, 0 .. 1 each way): where it would
// leave the quad, the move to the quad's edge there, so a value taken at a dot's middle is never one from beyond the
// effect's own texels. A mesh's pixel (its corners' `across` all 0) as it is.
fn held_in(seen: Seen, d: vec2<f32>) -> vec2<f32> {
    let ax = dpdx(seen.across);
    let ay = dpdy(seen.across);
    let there = seen.across + ax * d.x + ay * d.y;
    let held = clamp(there, vec2<f32>(0.0), vec2<f32>(1.0));
    let det = ax.x * ay.y - ay.x * ax.y;
    if all(held == there) || abs(det) < 1e-12 {
        return d;
    }
    let want = held - seen.across;
    return vec2<f32>(want.x * ay.y - ay.x * want.y, ax.x * want.y - ax.y * want.x) / det;
}

// The shape's values `d` of the picture's pixels from this pixel: each spread across the shape (its corner colour, its
// fog, its texture's place) taken from how it changes from this pixel to the next. Worked out where every pixel of the
// shape still runs (before any is left out).
fn seen_at(seen: Seen, d: vec2<f32>) -> Seen {
    var m = seen;
    m.lit = seen.lit + dpdx(seen.lit) * d.x + dpdy(seen.lit) * d.y;
    m.fog = seen.fog + dpdx(seen.fog) * d.x + dpdy(seen.fog) * d.y;
    m.place = seen.place + dpdx(seen.place) * d.x + dpdy(seen.place) * d.y;
    return m;
}

// The pixel being written set (`here`), and the shape's values its colour is worked from: its own, or for one of the
// game's light layers written as the original writes it (`original_write`) the ones at the middle of its game pixel.
fn worked_from(seen: Seen) -> Seen {
    at_pixel(seen.clip.xy);
    original_write = false;
    if NO_LAYER {
        return seen;
    }
    if !effects_original() {
        return seen;
    }
    // (With the dots fine a light layer's write is worked at the pixel itself: the middle's values are never taken.)
    if fine_effects() {
        original_write = !(draws[seen.draw].light.y < 0.5);
        return seen;
    }
    // (Worked out where every pixel of the shape still runs: before the draw's own test.)
    let there = seen_at(seen, held_in(seen, to_middle(seen, view.jitter_from.z)));
    if draws[seen.draw].light.y < 0.5 {
        return seen;
    }
    original_write = true;
    return there;
}

// The effects' dots fine (gpu::picture `EFFECTS_FINE`, `Effects::Fine`): a light layer's write is worked at each of
// the picture's own pixels (its own value there, the console's dot of the game pixel it lies in, the cut), not once at
// the game pixel's middle, so on a picture finer than the game's a dot is cut by the layer's own texels.
fn fine_effects() -> bool {
    return path_on(EFFECTS_FINE, view.jitter.w < -1.5);
}

// (The looks' per-pixel lighting, looks.wgsl `looked`: the pixel's light worked out at the pixel, smooth: taken at its
// full precision and written as the game writes a shaded (dithered) face, never in the flat faces' 32 steps, so its
// fall-off shows no rings. Never set by today's pipelines.) What the pixel makes of that light is kept by the base's
// rule (`kept`): in whole values, unless the base is smooth.
var<private> smooth_light: bool = false;

// The base carried smooth (gpu::picture `SMOOTH`; Full Color and the jitter's base, never the original's dither): every
// value of the 3D taken on as it is, not cut to the game's whole values.
fn smooth_base() -> bool {
    return path_on(SMOOTH, view.jitter_dots.z > 0.5) && !as_whole;
}

// The game's whole values whatever the base (the effects' area's marks: the pixels a light layer writes something to
// are the same as without the smooth base).
var<private> as_whole: bool = false;

// A value of the 3D as the picture carries it (the light a pixel takes, its colour, a write, the fog's colour by its
// amount): whole, as the game's sums keep it, or as it is with the base smooth. The one rule for the 3D's precision.
fn kept(v: vec3<f32>) -> vec3<f32> {
    return select(floor(v), v, smooth_base());
}

// One of the game's cuts to a whole value (the light a pixel takes, its colour, the fog's colour by its amount): whole,
// as the game's sums keep it, or with the base smooth carried at the middle of its step, half a step lower, what the
// cut drops on average (as Full Color lays the console's 5-bit cut 4 lower, half of its step), so there are no steps
// and where the light falls off its colours keep the original's balance (the red edge of the flashlight's light; the
// owner, Nov 21; docs/notes/smooth-base.md). Never under black.
fn cut(v: vec3<f32>) -> vec3<f32> {
    return select(floor(v), max(v - vec3<f32>(0.5), vec3<f32>(0.0)), smooth_base());
}

// The light a pixel's colour is worked from: the game's whole steps (`cut`), or the per-pixel lighting's own.
fn lit_level(l: vec3<f32>) -> vec3<f32> {
    return select(cut(l), l, smooth_light);
}

// The light in the game's whole steps whatever the base (the per-pixel lighting's own as it is): the colour the jitter
// is worked on (`laid_on`).
fn today_level(l: vec3<f32>) -> vec3<f32> {
    return select(floor(l), l, smooth_light);
}

// The draw's writes are the game's shaded (dithered) ones, or the per-pixel lighting's.
fn dithered_of(draw: Draw) -> bool {
    return draw.extra.z > 0.5 || smooth_light;
}

// The console's 4x4 dot at the game's pixel `g` (Version 1's raster.rs `DITHER`, row then column; -4 .. 3), worked
// out from the pixel's place: half the 4x4 ordered dither's step there (its bits the column's and the row's,
// crossed), less 4. (Looked up from its 16 values, the card built the table in each pixel's own memory at every
// write.)
fn console_dot(g: vec2<i32>) -> f32 {
    let x = g.x & 3;
    let y = g.y & 3;
    let a = x ^ y;
    return f32((((a & 1) << 3u) | ((y & 1) << 2u) | (a & 2) | ((y & 2) >> 1u)) >> 1u) - 4.0;
}

// What the console's own dither makes of a write the game dithers, `v` (whole, 0 .. 255), at this pixel: v plus the
// console's 4x4 dot (Version 1's raster.rs `DITHER`, row then column, at the game's own pixel, `per` of them to a
// pixel) cut to its 5-bit step (`console_cut`). The game's pixel is the pixel's place from the dots' start times the
// dots to a pixel each way (`dots_each_way`): one product, the two scales multiplied first.
fn console_dithered(v: vec3<f32>, per: f32) -> vec3<f32> {
    let g = vec2<i32>(floor((here - view.jitter_from.xy) * dots_each_way(per)));
    return console_cut(v, console_dot(g));
}

// The dots to a pixel across and down (`per` of them down, the width's share more across), as one number each way
// before anything is multiplied by it. Where a dot's edge falls exactly on a pixel's middle the order of the three
// factors decides the dot (a picture 2704 wide, x 1351: (1351.5 - 221) x (0.13207547 x 1.0715865) is 160, and with the
// width multiplied first 159.99998, the dot before), and the card's compiler (fast math) takes a product of three in
// whichever order suits the program around it: with the move to the game pixel's middle in the program (`to_middle`,
// which works the same two scales) it took them first, with that left out (`EFFECTS_FINE` always) the width first, so
// one column of a light layer changed (docs/notes/fine.md). The max changes no value (no scale is that low): a product
// is never taken through it, so every program works the two scales first, as the benchmark's did.
fn dots_each_way(per: f32) -> vec2<f32> {
    return max(per * vec2<f32>(view.jitter_from.w, 1.0), vec2<f32>(-3.0e38));
}

// `v` (whole, 0 .. 255) plus the console's dot `d` cut to its 5-bit step.
fn console_cut(v: vec3<f32>, d: f32) -> vec3<f32> {
    return clamp(floor((v + vec3<f32>(d)) / 8.0), vec3<f32>(0.0), vec3<f32>(31.0)) * 8.0;
}

// The jitter (gpu::picture; output.wgsl has the same for the 2D): a write the game dithers, its Full Color value
// `full` moved by a share of the console's dot of the value `at` (whole, 0 .. 255: the write's own; with the dots
// whole, the same write's at its dot's middle), that dot being what the console's own dither makes of `at` at this
// pixel (`console_cut` by the pixel's `jitter_dot`, on the jitter's grid: `dot_here`) less `at`'s own Full Color, moved
// toward its grey by the colour; whole values, never under black nor over white. (One copy for wherever the dots sit:
// the card's program once held two, one for the dots on the game's pixels and one for the others.)
fn jittered(at: vec3<f32>, full: vec3<f32>) -> vec3<f32> {
    let console = console_cut(at, jitter_dot);
    let dot_of = console - min(max(at - vec3<f32>(4.0), vec3<f32>(0.0)), vec3<f32>(WHITE));
    let grey = dot(dot_of, vec3<f32>(0.299, 0.587, 0.114));
    let moved = dot_of + (1.0 - view.jitter.y) * (vec3<f32>(grey) - dot_of);
    return clamp(round(full + view.jitter.x * moved), vec3<f32>(0.0), vec3<f32>(WHITE));
}

// The console's 4x4 dot at this pixel (Version 1's raster.rs `DITHER`, row then column; -4 .. 3), on the jitter's grid:
// the game's own pixels times the grain (`console_dithered`), or one on each drawn pixel (`jittered`). Worked out
// once a pixel (`at_pixel`).
fn dot_here() -> f32 {
    var g = vec2<i32>(floor((here - view.jitter_from.xy) * view.jitter.z * vec2<f32>(view.jitter_from.w, 1.0)));
    if path_on(DOTS_PIXEL, view.jitter_dots.x > 1.5) {
        g = vec2<i32>(floor((here - view.jitter_from.xy) * view.jitter_dots.y));
    }
    return console_dot(g);
}

// Fine Jitter (gpu::picture `Kind::Fine`; docs/notes/fine-jitter.md; output.wgsl and item.wgsl have the same): the jitter's
// rule on a finer step `s` (`jitter_dots.w`, the game's values: 8 the console's own, 1 the finest). A write the game
// dithers, its value as the base carries it `at` (smooth with the base smooth; the dot's middle's with the dots whole),
// laid as Full Color lays it (4 lower), is cut to the step by the console's dot at this pixel, its eight offsets spread
// across the step, each at its middle (on the console's whole values and its step of 8, the console's own cut exactly);
// what the cut moved it is the dot, moved toward its grey by the colour and laid by the strength over Full Color's
// `full`. Over the 4x4 the dots come to nothing (to within a sixteenth of the step), so the picture is as bright and as
// coloured as Full Color. Kept as the base keeps a value: as it is with the base smooth, else whole (rounded, as the jitter's).
fn fine_jittered(at: vec3<f32>, full: vec3<f32>) -> vec3<f32> {
    let s = view.jitter_dots.w;
    let y = min(max(at - vec3<f32>(4.0), vec3<f32>(0.0)), vec3<f32>(WHITE));
    let cut = clamp(floor((y + vec3<f32>((jitter_dot + 4.5) * s / 8.0)) / s) * s, vec3<f32>(0.0), vec3<f32>(WHITE));
    let dot_of = cut - y;
    let grey = dot(dot_of, vec3<f32>(0.299, 0.587, 0.114));
    let moved = dot_of + (1.0 - view.jitter.y) * (vec3<f32>(grey) - dot_of);
    let v = full + view.jitter.x * moved;
    return clamp(select(round(v), v, smooth_base()), vec3<f32>(0.0), vec3<f32>(WHITE));
}

// (Dots whole) The shape's values at the middle of this pixel's dot (one of the jitter's: the game's pixels times its
// grain), so the whole dot takes one value, as each of the game's pixels does at Original (`seen_at`).
fn middle_of(seen: Seen) -> Seen {
    return seen_at(seen, to_middle(seen, view.jitter.z));
}

// The pixel's colour: its texel's 5 bits times its corner colour (128 = as it is, held at 255), the fog's colour laid
// over as the game lays it; a: the share of the fog's colour the write laid (`written`). Nothing of a surface or a lit item (a leaf quad) is drawn past the game's drawing limit
// (of the surfaces, only a draw that reaches it has the cut on: the renderer's `clipped`): the sky is what shows
// there, as in the game.
fn colour_of(as_seen: Seen) -> vec4<f32> {
    let seen = worked_from(as_seen);
    let draw = draws[seen.draw];
    let whole = path_on(JITTER, view.jitter.x > 0.0) && view.jitter_dots.x > 0.5 && view.jitter_dots.x < 1.5 && view.jitter.w < 0.5 && (NO_LAYER || !original_write);
    var middle = seen;
    if whole {
        middle = middle_of(seen);
    }
    let limited = draw.texels.w == SURFACE || draw.texels.w == LIT_ITEM || draw.texels.w == FLAT;
    if CUTS && view.fog_rule.w > 0.0 && seen.depth > view.fog_rule.w && limited {
        discard;
    }
    let marked = picked_marked(seen);
    let texel = floor(floor(marked.rgb * 255.0 + 0.5) / 8.0) * 8.0;
    let c = min(cut(texel * lit_level(seen.lit) / 128.0), vec3<f32>(255.0));
    let c_whole = min(floor(texel * today_level(seen.lit) / 128.0), vec3<f32>(255.0));
    if whole && dithered_of(draw) {
        // The same writes at the dot's middle: its texel there (the pixel's own mark, so the writes are the same ones),
        // its colour and fog there.
        let there = texel_at(middle.place, draw);
        let t = floor(floor(there.rgb * 255.0 + 0.5) / 8.0) * 8.0;
        middle_pass = true;
        middle_count = 0u;
        _ = written(middle, draw, vec4<f32>(there.rgb, marked.a), min(cut(t * lit_level(middle.lit) / 128.0), vec3<f32>(255.0)), min(floor(t * today_level(middle.lit) / 128.0), vec3<f32>(255.0)));
        middle_pass = false;
        middle_ready = true;
        writes_seen = 0u;
    }
    let out = written(seen, draw, marked, c, c_whole);
    middle_ready = false;
    return out;
}

// Whether a character's texel of alpha `a`, drawn by a draw drawing `which` texels, leaves the see-through mark on its
// pixel as the game writes it: every one of a whole model made see-through (every colour of its pictures marked), none
// of one made solid (every mark taken away), else the texel's own.
fn character_texel_marked(which: u32, a: f32) -> bool {
    switch which {
        case 4u: { return true; }
        case 5u: { return false; }
        default: { return mark_of(a) == SEE_THROUGH; }
    }
}

// The pixel's colour `c` (its texel times its corner colour, 0 .. 255) with the fog's colour laid over as the game lays
// it, each write as Version 1's Full Color (`laid`). `marked`: its texel and mark. The fog's colour in its whole
// values and its amount in the game's 4,096ths. a: the share of the fog's colour laid (0 .. 1; the picture keeps it
// beside the colour so the final pass can leave the fog as drawn: output.wgsl `fs_final`).
fn written(seen: Seen, draw: Draw, marked: vec4<f32>, c: vec3<f32>, c_whole: vec3<f32>) -> vec4<f32> {
    if FOG == PATH_NEVER {
        // No fog this picture: the fog's colour and amount are 0, each write below the plain one (a see-through
        // shape's fog's second write, `texels.y` 6, is drawn only with the fog on: the renderer's `fog_overlay`,
        // `under`). The write kept a value of its own (`held`'s max, no write is that low): returned alone here, the
        // card's compiler worked `laid_on`'s division by the white together with what reads it next (an add's
        // `quarter`, which multiplies by the white), one rounding otherwise than the general program, whose write comes
        // out of the draw kinds' branches below (the lake's nightmare, save 43: a quarter add over the floor moved 53
        // pixels of the HDR picture; docs/notes/lake.md; `laid_over` the same for the over picture).
        return vec4<f32>(max(laid_on(c, c_whole, dithered_of(draw)), vec3<f32>(-3.0e38)), 0.0);
    }
    let blend = draw.texels.z;
    let sums = blend == 1u || blend == 2u || blend == 4u;
    let dithered = dithered_of(draw);
    let fog_colour = floor(view.fog_colour.rgb * 255.0 + 0.5) * view.fog_colour.w;
    let amount = round(seen.fog.y * 4096.0) / 4096.0;
    if draw.texels.y == 6u {
        // A see-through shape's fog's second write where its texels are clear (the renderer's `fog_overlay`): the
        // fog's colour by the fog at the shape's depth and the intensity (its corners' `over`, as `game_corner` gives a
        // shape drawn opaque), added over what shows through; or, drawn solid, a plain face's fog layer under it, where
        // its texels are clear (the renderer's `add_part`, `under`): all of the pixel the fog's.
        let over = round(min(seen.fog.x + view.fog_rule.z, 1.0) * view.fog_colour.w * 4096.0) / 4096.0;
        return vec4<f32>(laid(fog_colour * over, dithered), select(0.0, over, blend == 0u));
    }
    if draw.texels.w == CHARACTER {
        // A character's light is already faded by the fog (the draw's colour); its fog's colour is laid over it by its
        // one amount, as a surface's in fog is: two writes added, held at white. Only where its texel leaves no mark:
        // the game lays that colour as a quad of its own over the character once drawn, only where the picture is
        // unmarked (V1's anim/skeleton.rs `draw`, gfx/env.rs `draw_fog_quad`), so a texel with the see-through mark
        // (every one of a whole model made see-through) keeps its colour, fogless, as Version 1 shows it.
        if !sums && !character_texel_marked(draw.texels.y, marked.a) {
            let fogged = min(laid_on(c, c_whole, dithered) + laid(fog_colour * draw.extra.x, dithered), vec3<f32>(1.0));
            return vec4<f32>(fogged, draw.extra.x * view.fog_colour.w);
        }
        return vec4<f32>(laid_on(c, c_whole, dithered), 0.0);
    }
    if (draw.texels.w == SURFACE || draw.texels.w == LIT_ITEM) && !sums {
        // A surface in fog, drawn as the game draws it in two (V2's gfx/mesh.rs `draw_fogged_quad`,
        // `link_with_overlay`): first the fog's colour by its amount as a shape of its own, then the surface faded by the
        // fog over it, set to add, held at white. Only a texel with the see-through mark adds; one without it covers the
        // fog's colour (it fades toward black only). A see-through shape (a surface's primitive with the game's flag,
        // `texels.y == 3`; a lit item: a leaf quad, V1's gfx/fx/billboard.rs `draw`) is the other way round: the game
        // writes the shape opaque, each texel's mark into the picture as it goes, then adds the fog's colour by the
        // fog at the shape's depth only where the picture has no mark, so a texel without the mark takes the fog and
        // one with it is only faded. Each of the two is a write of its own (`laid`). With no fog, or a black one, this
        // is the one draw.
        let see_through_shape = draw.texels.y == 3u || draw.texels.w == LIT_ITEM;
        let surface = laid_on(c, c_whole, dithered);
        if (mark_of(marked.a) == SEE_THROUGH) == see_through_shape {
            return vec4<f32>(surface, 0.0);
        }
        return vec4<f32>(min(surface + laid(fog_colour * amount, dithered), vec3<f32>(1.0)), amount);
    }
    return vec4<f32>(laid_on(c, c_whole, dithered), 0.0);
}

struct Targets {
    @location(0) scene: vec4<f32>,
    // The pixel's mark as the console keeps it beside each pixel (1 marked): what a draw only where unmarked reads
    // (renderer.rs `marks_pass`).
    @location(1) mark: vec4<f32>,
};

// The mark a write leaves on its pixel, as Version 1's every write leaves it: a texel's own see-through mark (a texel
// without it, or a shape with no picture, leaves none). A see-through shape in fog (a surface's primitive with the
// game's flag, a lit item) is marked wherever it draws: its texels without the mark take the fog's second write,
// which marks what it covers (`written`; V1's gfx/mesh.rs `link_with_overlay`, gfx/fx/billboard.rs `draw`). The texel
// is the one the pixel's colour was worked from (`picked`).
fn mark_written(seen: Seen) -> f32 {
    let draw = draws[seen.draw];
    let fogged = fog_on();
    // (A surface's see-through primitive takes its fog's second write only where the game lays the fog as a layer of
    // its own: the fog's colour not black, or no light; V1's gfx/mesh.rs `draw_shaded_mesh`. A leaf quad in any fog.)
    let layered = fogged && (light_kind() == 0u || any(view.fog_colour.rgb > vec3<f32>(0.0)));
    let shape_marked = (draw.texels.w == SURFACE && draw.texels.y == 3u && layered) || (draw.texels.w == LIT_ITEM && fogged);
    if shape_marked && draw.texels.z == 0u {
        return 1.0;
    }
    // A character in fog is marked wherever it draws: the game lays its fog's colour as a quad of its own over the
    // character once drawn, checking and setting the mark (V1's anim/skeleton.rs `draw`, gfx/env.rs `draw_fog_quad`), so
    // a later draw only where unmarked (a see-through face's fog's second write, the blood's light) leaves it alone:
    // Harry stepping out of the café under its awning takes no second fog from it.
    if draw.texels.w == CHARACTER && fogged {
        return 1.0;
    }
    // (A whole model made solid: the game cleared the mark of every colour of its pictures.)
    if draw.texels.y == 5u {
        return 0.0;
    }
    var a = picked.a;
    if !picked_here {
        a = texel_at(texel_place(seen), draw).a;
    }
    return select(0.0, 1.0, mark_of(a) == SEE_THROUGH);
}

// Opaque and cut-out texels: written with their depth; the picture's a: the share of the fog's colour laid (an opaque
// write sets it; the blends keep it, an averaged layer halves it).
@fragment
fn fs_opaque(seen: Seen) -> Targets {
    if IN_ORDER {
        in_order(seen);
    }
    var out: Targets;
    out.scene = colour_of(seen);
    if NAMES {
        // (A check's: the draw's number in two whole numbers a 16-bit float holds exactly, and 1 for "drawn".)
        out.scene = vec4<f32>(f32(seen.draw % 1024u), f32(seen.draw / 1024u), 1.0, 1.0);
    }
    out.mark = vec4<f32>(mark_written(seen));
    return out;
}

// `fs_opaque` on a frame where no draw reads the marks (renderer.rs `Lists::checks`): no marks picture is drawn, so
// none is worked out (the marks are the console's, read only by a draw only where unmarked). A check's names as there.
@fragment
fn fs_opaque_unmarked(seen: Seen) -> @location(0) vec4<f32> {
    if IN_ORDER {
        in_order(seen);
    }
    var scene = colour_of(seen);
    if NAMES {
        scene = vec4<f32>(f32(seen.draw % 1024u), f32(seen.draw / 1024u), 1.0, 1.0);
    }
    return scene;
}

// The averaged blend in the game's order: half of the new (less the 4 the console's whole-number half lost on average:
// `halved`) over half of what the draws before it left, the fog's share behind halved with it.
@fragment
fn fs_average(seen: Seen) -> @location(0) vec4<f32> {
    let c = halved(colour_of(seen).rgb);
    let share = draws[seen.draw].colour.a;
    return vec4<f32>(c * share, share);
}

// Add, subtract and add a quarter: the blend states do the sums, which come out the same in any order in floating
// point; the shader gives the colour (for add a quarter, a quarter of it less the 12 the console's whole-number
// quarter lost on average, the fraction dropped as the console dropped it).
@fragment
fn fs_blend(seen: Seen) -> @location(0) vec4<f32> {
    if IN_ORDER {
        in_order(seen);
    }
    let c = colour_of(seen).rgb;
    if draws[seen.draw].texels.z == 4u {
        return vec4<f32>(quarter(c), 0.0);
    }
    return vec4<f32>(c, 0.0);
}

// The effects' area (gpu::area, Version 1's "+ Effects": the pixels a light layer's share changes): a draw of one of
// the game's light layers marks each pixel it writes something to (seen, after the whole scene's depth: the same depth
// test as its own draw), every other draw nothing.
@fragment
fn fs_area_mark(seen: Seen) -> @location(0) vec4<f32> {
    if IN_ORDER {
        in_order(seen);
    }
    if !marks_area(seen) {
        discard;
    }
    return vec4<f32>(1.0);
}

// Whether the draw marks the pixel: a light layer's, its write there above black.
fn marks_area(seen: Seen) -> bool {
    as_whole = true;
    let c = colour_of(seen).rgb;
    return !(draws[seen.draw].light.y < 0.5 || all(c <= vec3<f32>(0.0)));
}

// `fs_area_mark` at the end of the scene's own pass (renderer `Renderer::layers_marks`): nothing written to the pass's
// pictures, the mark raised in the stencil where the draw is not left out.
@fragment
fn fs_area_mark_stencil(seen: Seen) {
    if IN_ORDER {
        in_order(seen);
    }
    if !marks_area(seen) {
        discard;
    }
}

// The hold after a subtract held at black: the same texels drawn as black, the blend state keeping the greater of it
// and what is behind, so what the subtract took past black is not taken from what is added after.
@fragment
fn fs_hold(seen: Seen) -> @location(0) vec4<f32> {
    _ = colour_of(seen);
    return vec4<f32>(0.0);
}

// The hold after an add or a quarter added, held at white: the same texels drawn as the game's white (1 in the
// picture's values), the blend state keeping the lesser of it and what is behind, so what the add put past white does
// not show through what is taken away after.
@fragment
fn fs_hold_white(seen: Seen) -> @location(0) vec4<f32> {
    if IN_ORDER {
        in_order(seen);
    }
    _ = colour_of(seen);
    return vec4<f32>(1.0);
}

// ---- The sky: the fog's colour behind everything (black with no fog), as the game drew it: a shaded shape over the
// screen, dithered (Version 1: 78, 72, 84 shows as 74, 68, 80), all of it the fog's colour ----

@fragment
fn fs_sky(@builtin(position) at: vec4<f32>) -> Targets {
    var out: Targets;
    out.scene = sky_at(at);
    // (The game draws its sky marked.)
    out.mark = vec4<f32>(1.0);
    return out;
}

// `fs_sky` with no marks picture (`fs_opaque_unmarked`).
@fragment
fn fs_sky_unmarked(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return sky_at(at);
}

fn sky_at(at: vec4<f32>) -> vec4<f32> {
    at_pixel(at.xy);
    let sky = floor(view.fog_colour.rgb * view.fog_colour.w * 255.0 + 0.5);
    return vec4<f32>(laid_on(sky, sky, true), view.fog_colour.w);
}

@vertex
fn vs_whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

// ---- The marks laid into the stencil: under each draw only where unmarked, before the blends, each pixel it covers
// that the picture's mark holds is marked (renderer.rs `blend_pass`), the marks picture read in the place of the draw's
// picture ----

@group(1) @binding(7) var marks_texture: texture_2d<f32>;

@fragment
fn fs_lay(@builtin(position) at: vec4<f32>) {
    if textureLoad(marks_texture, vec2<i32>(at.xy), 0).r < 0.5 {
        discard;
    }
}

// ---- HDR (hdr.rs; hdr.wgsl shows it): beside the picture, the light past white and the lights' shares ----
//
// With HDR on the scene's draws write three more pictures beside the scene's (the same blends, carried as the scene's
// own values are, the game's whole values over its white):
// - over: the scene's colour as it would be with no cut at white (a texel times its corner colour past 255, an add
//   past white), so over less the scene is the light the game's drawing put past white; a: the pixel shows a world
//   surface (a room, a model, a character, a lit item: what Bright surfaces lifts), a light layer leaving it as it was.
//   Dust in the air over a world surface (`over_add`) leaves the colour as it was and makes a 2 to the power of the
//   light it added (1: none), so the final pass lifts the surface as without it (hdr.wgsl `under_dust`).
// - layer: the share of the lights the game draws as their own layer (the flashlight's flare, a flame...); a: the
//   Glow of the brightest kind of light in it.
// - lit: the share of the frame's light source in a lit surface's colour (its colour less the colour lit only to the
//   unlit base); a: how much the lit area lifts it there (its Strength by how far the source reaches it).

// The draw is one of the game's light layers as HDR takes them: the effects' area's (y), or HDR's alone (w: a flat
// added model, the light's shine on water...).
fn light_layer(d: u32) -> bool {
    return !NO_LAYER && (draws[d].light.y > 0.5 || draws[d].light.w > 0.5);
}

// One write of a colour of the game's `c` as `laid` lays it, but with no cut at white. Kept a value of its own (`held`'s
// max, no write is that low): with the fog off a picture's own program returns this write alone from `written_over`
// (`FOG` never), so the card's compiler worked its division by the white together with what reads it next (an add's
// `quarter`, which multiplies by the white), one rounding otherwise than the general program, whose value comes out
// of the draw kinds' branches (the lighthouse, save 44: one value of the HDR picture by a half float's step;
// docs/notes/lighthouse.md). Held here, the write is the same value for every reader in every program.
fn laid_over(c: vec3<f32>, dithered: bool) -> vec3<f32> {
    let v = kept(c);
    let own = floor(v / 8.0) * 8.0;
    let shaded = max(v - vec3<f32>(4.0), vec3<f32>(0.0));
    return max(select(own, shaded, dithered) / WHITE, vec3<f32>(-3.0e38));
}

// `written` with no cut at white (`c` past 255 as it came, the fog's colour added with no hold).
fn written_over(seen: Seen, draw: Draw, marked: vec4<f32>, c: vec3<f32>) -> vec3<f32> {
    if FOG == PATH_NEVER {
        // (No fog: `written`'s plain write.)
        return laid_over(c, dithered_of(draw));
    }
    let blend = draw.texels.z;
    let sums = blend == 1u || blend == 2u || blend == 4u;
    let dithered = dithered_of(draw);
    let fog_colour = floor(view.fog_colour.rgb * 255.0 + 0.5) * view.fog_colour.w;
    let amount = round(seen.fog.y * 4096.0) / 4096.0;
    if draw.texels.y == 6u {
        let over = round(min(seen.fog.x + view.fog_rule.z, 1.0) * view.fog_colour.w * 4096.0) / 4096.0;
        return laid(fog_colour * over, dithered);
    }
    if draw.texels.w == CHARACTER {
        if !sums {
            return laid_over(c, dithered) + laid(fog_colour * draw.extra.x, dithered);
        }
        return laid_over(c, dithered);
    }
    if (draw.texels.w == SURFACE || draw.texels.w == LIT_ITEM) && !sums {
        let see_through_shape = draw.texels.y == 3u || draw.texels.w == LIT_ITEM;
        let surface = laid_over(c, dithered);
        if (mark_of(marked.a) == SEE_THROUGH) == see_through_shape {
            return surface;
        }
        return surface + laid(fog_colour * amount, dithered);
    }
    return laid_over(c, dithered);
}

// How far the lit area reaches a pixel the source lit `s` over the unlit base: none at or below the edge, then
// smoothly up to all over the fade's width.
fn lit_reach(s: f32) -> f32 {
    if view.lit_area.x <= 0.0 || s <= view.lit_area.y {
        return 0.0;
    }
    if view.lit_area.z <= 0.0 {
        return 1.0;
    }
    return smoothstep(view.lit_area.y, view.lit_area.y + view.lit_area.z, s);
}

// (HDR's.) The jitter's whole value of the base's write `written` laid at this pixel (`laid_on`, asked by `keep_base`),
// kept for the lit area's share, whose first write is that write again, of the same whole value (`lights_of`).
var<private> keep_base: bool = false;
var<private> base_kept: bool = false;
var<private> base_jittered: vec3<f32>;

struct Lights {
    scene: vec4<f32>,
    over: vec4<f32>,
    layer: vec4<f32>,
    lit: vec4<f32>,
};

// The pixel as `colour_of` gives it, and its three pictures beside it.
fn lights_of(as_seen: Seen) -> Lights {
    let seen = worked_from(as_seen);
    let draw = draws[seen.draw];
    let limited = draw.texels.w == SURFACE || draw.texels.w == LIT_ITEM || draw.texels.w == FLAT;
    if CUTS && view.fog_rule.w > 0.0 && seen.depth > view.fog_rule.w && limited {
        discard;
    }
    let marked = picked_marked(seen);
    let texel = floor(floor(marked.rgb * 255.0 + 0.5) / 8.0) * 8.0;
    let raw = cut(texel * lit_level(seen.lit) / 128.0);
    let c = min(raw, vec3<f32>(255.0));
    let c_whole = min(floor(texel * today_level(seen.lit) / 128.0), vec3<f32>(255.0));
    var out: Lights;
    // (The base's is the first jittered write `written` lays: none of a fog's own shape, `texels.y` 6.)
    keep_base = draw.texels.y != 6u;
    base_kept = false;
    out.scene = written(seen, draw, marked, c, c_whole);
    keep_base = false;
    let layer = light_layer(seen.draw);
    let how = draw.texels.w;
    let world = !layer && (how == SURFACE || how == CHARACTER || how == LIT_ITEM);
    // (The light past white only where the final pass reads it, `HDR_OVER`: elsewhere none.)
    var past = vec3<f32>(0.0);
    if HDR_OVER {
        past = written_over(seen, draw, marked, raw);
    }
    out.over = vec4<f32>(past, select(0.0, 1.0, world));
    // (HDR's planes are of the game's whole values whatever the base: what HDR lifts, a light layer's glow and the light's
    // share in the lit area, with the jitter's dots on them, is lifted exactly as without the smooth base; only the base
    // under it is smooth.)
    var layer_value = out.scene.rgb;
    if layer && smooth_base() && !original_write {
        as_whole = true;
        layer_value = written(seen, draw, marked, c_whole, c_whole).rgb;
        as_whole = false;
    }
    out.layer = select(vec4<f32>(0.0), vec4<f32>(layer_value, draw.light.x), layer);
    out.lit = vec4<f32>(0.0);
    let k = lit_reach(seen.over_base);
    if HDR_LIT && world && k > 0.0 {
        let dithered = dithered_of(draw);
        let unlit_whole = min(floor(texel * today_level(seen.base) / 128.0), vec3<f32>(255.0));
        // (Laid as without the smooth base, as the layer's: Fine Jitter's dots on them whole, as today's are. Unrounded,
        // a colour's dots moved toward their grey left a share in a channel the light has none of, which the lit area
        // lifted.)
        as_whole = true;
        // (Its colour's write is the scene's base write of the same whole value: its jitter taken as the scene worked
        // it out, where it did; else laid here.)
        var lit_on: vec3<f32>;
        if base_kept {
            lit_on = min(base_jittered, vec3<f32>(WHITE)) / WHITE;
        } else {
            lit_on = laid(c_whole, dithered);
        }
        out.lit = vec4<f32>(max(lit_on - laid(unlit_whole, dithered), vec3<f32>(0.0)), view.lit_area.x * k);
        as_whole = false;
    }
    return out;
}

struct LitTargets {
    @location(0) scene: vec4<f32>,
    @location(1) mark: vec4<f32>,
    @location(2) over: vec4<f32>,
    @location(3) layer: vec4<f32>,
    @location(4) lit: vec4<f32>,
};

struct LitBlended {
    @location(0) scene: vec4<f32>,
    @location(2) over: vec4<f32>,
    @location(3) layer: vec4<f32>,
    @location(4) lit: vec4<f32>,
};

@fragment
fn fs_opaque_hdr(seen: Seen) -> LitTargets {
    if IN_ORDER {
        in_order(seen);
    }
    let l = lights_of(seen);
    var out: LitTargets;
    out.scene = l.scene;
    out.mark = vec4<f32>(mark_written(seen));
    out.over = l.over;
    out.layer = l.layer;
    out.lit = l.lit;
    return out;
}

// `fs_opaque_hdr` with no marks picture (`fs_opaque_unmarked`): the scene and HDR's three pictures beside it.
@fragment
fn fs_opaque_hdr_unmarked(seen: Seen) -> LitBlended {
    if IN_ORDER {
        in_order(seen);
    }
    let l = lights_of(seen);
    var out: LitBlended;
    out.scene = l.scene;
    out.over = l.over;
    out.layer = l.layer;
    out.lit = l.lit;
    return out;
}

// `fs_average`'s, and the pictures beside it halved alike (their pipelines halve what is behind; the over picture by
// the share given in its alpha, which its pipeline keeps as it was).
@fragment
fn fs_average_hdr(seen: Seen) -> LitBlended {
    let l = lights_of(seen);
    let share = draws[seen.draw].colour.a;
    let c = halved(l.scene.rgb);
    var out: LitBlended;
    out.scene = vec4<f32>(c * share, share);
    out.over = vec4<f32>(halved(l.over.rgb) * share, share);
    out.layer = vec4<f32>(select(vec3<f32>(0.0), c * share, light_layer(seen.draw)), l.layer.a);
    out.lit = vec4<f32>(0.0);
    return out;
}

// A quarter of a whole value (`c` over the white, taken back whole) less 12, the fraction dropped (`fs_blend`'s add a
// quarter). In the original's own colours (Original Dither), and for a light layer written as the original writes it
// (`original_write`, set by the pixel's colour before this), the console's own quarter of its 5-bit step.
fn quarter(c: vec3<f32>) -> vec3<f32> {
    if (OWN_PICTURE != PATH_NEVER && view.jitter.w > 2.5) || (EFFECTS_ORIGINAL != PATH_NEVER && original_write) {
        return floor(round(c * WHITE) / 32.0) * 8.0 / WHITE;
    }
    return floor(max(round(c * WHITE) - vec3<f32>(12.0), vec3<f32>(0.0)) / 4.0) / WHITE;
}

// The new value of an averaged blend before it is halved: 4 lower (what the console's whole-number half lost on
// average), never under black. In the original's own colours (Original Dither) as it is: the grade cuts the picture to
// the 5-bit step (output.wgsl `fs_grade`), which drops the half as the console dropped it.
fn halved(c: vec3<f32>) -> vec3<f32> {
    if OWN_PICTURE != PATH_NEVER && view.jitter.w > 2.5 {
        return c;
    }
    return max(c - vec3<f32>(4.0 / WHITE), vec3<f32>(0.0));
}

// What an added (or subtracted) draw lays on the over picture: its colour `o`, the pixel's mark (a) left as it is. Dust
// (`Draw::light.w` below 0, its colour `c` in the scene) lays no colour there but leaves in the mark how much it added:
// an add's a is multiplied by 1 plus the a laid (renderer.rs `DUSTED`), so a world surface's 1 becomes 2 to the power
// of all the dust over it, whatever the order, and where there is no world surface (0) nothing is kept.
fn over_add(d: u32, c: vec3<f32>, o: vec3<f32>) -> vec4<f32> {
    if draws[d].light.w < -0.5 {
        return vec4<f32>(vec3<f32>(0.0), exp2(max(c.r, max(c.g, c.b))) - 1.0);
    }
    return vec4<f32>(o, 0.0);
}

// `fs_blend`'s, and the pictures beside it added to (subtracted from) alike.
@fragment
fn fs_blend_hdr(seen: Seen) -> LitBlended {
    if IN_ORDER {
        in_order(seen);
    }
    let l = lights_of(seen);
    var c = l.scene.rgb;
    var o = l.over.rgb;
    if draws[seen.draw].texels.z == 4u {
        c = quarter(c);
        o = quarter(o);
    }
    var out: LitBlended;
    out.scene = vec4<f32>(c, 0.0);
    out.over = over_add(seen.draw, c, o);
    out.layer = vec4<f32>(select(vec3<f32>(0.0), c, light_layer(seen.draw)), l.layer.a);
    out.lit = vec4<f32>(0.0);
    return out;
}

// `fs_hold`'s, the over picture held at black alike.
@fragment
fn fs_hold_hdr(seen: Seen) -> LitBlended {
    _ = colour_of(seen);
    var out: LitBlended;
    out.scene = vec4<f32>(0.0);
    out.over = vec4<f32>(0.0);
    out.layer = vec4<f32>(0.0);
    out.lit = vec4<f32>(0.0);
    return out;
}
