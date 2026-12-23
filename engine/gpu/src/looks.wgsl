
// ---- The new looks (gpu::looks; engine::looks): lighting worked per pixel, shadows, grounding ----
//
// This module is scene.wgsl and facing.wgsl with this after them; only the looks' own pipelines are made from it, so
// with every look off nothing here runs and today's pipelines draw today's picture. A mesh's draw takes these
// pipelines; an effect keeps today's. Each look is a constant of the pipeline (`LIGHTING`, `SHADOWS`, `GROUNDING`,
// `REFERENCE`), so a look off is not in the code at all.
//
// What each changes, and only that (looks.rs):
// - Lighting: a surface's colour worked at each pixel by the game's own formula (`game_shade`) from the pixel's own
//   place and facing, instead of at the corners and spread across the face; a character's by its own rule
//   (`character_light`: the light worked at the part's middle, as the game does, by the pixel's own facing; across a
//   joint each corner's own part's: `SeenLooks::apart`). The fog
//   stays the corners' (the game's, spread as the game spread it). Its own behaviour, each the game's own until SH
//   Studio sets it (`looks.lighting`): the pool eased into its brightest (`eased_hold`), the lamp's beam alone
//   (`around_smooth` left out), the lamp's light held the soft way (`soft_light`: no hold in a line). The part of the
//   light's bearer the lamp sits on takes the lamp's light only on the side the lamp shines to (`looked`).
// - Shadows: the light's share of the colour (the colour less the colour lit only to the unlit base) taken by how much
//   of the light reaches the pixel (`shadow_at`). The ambient light is never touched.
// - Grounding: the ambient light's share (the colour lit only to the unlit base) taken by how open the place is
//   (`ground_at`), and the light's share by the same openness at its own strength (`looks.ground_light`): what a corner
//   misses of the light the surroundings send back, so it grounds in the dark places the flashlight alone lights. The
//   fog is laid over after, as the game lays it.
//
// Two ways of making the shadows (`BEAM`, engine::looks `ShadowSystem`): the beam's one depth picture along the
// light's way (`beam_shadow_at`), or the first system's six all round the light (`shadow_at`).

struct Looks {
    // x: the light's size (metres; how soft a shadow's edge is), y: how much of the light a shadow takes (0 .. 1), z: a
    // texel of the shadow map at its middle, as a turn (radians), w: 1 when the frame's light casts shadows.
    shadow: vec4<f32>,
    // x: how much of the ambient light the grounding takes at most, y: its reach (metres), z: how much the open sky
    // counts, w: the characters' contact.
    ground: vec4<f32>,
    // x: the rows of the characters among the occluders (each a sphere round its bones, its reach, then its bones),
    // y: the boxes after them (models); z: 1 when a shadow takes only the beam's light; w: 1 when the beam's edge is
    // even (as wide everywhere), else sharp at contact.
    counts: vec4<u32>,
    // The place the shadow map is drawn from (the light's), w: its near plane (metres).
    shadow_from: vec4<f32>,
    // The shadow map's six faces, each as three rows: right, up and forward.
    faces: array<vec4<f32>, 18>,
    // x: how much of the light's share the grounding takes at most (`looks.grounding.light`). y: what the strengths
    // take (`looks.grounding.way`): 0 all of the grounding, 1 the contact alone.
    ground_light: vec4<f32>,
    // The lighting's own behaviour (engine::looks): x how much of the light the game sends all round near the lamp is
    // left out on surfaces (0: the game's own; 1: the beam alone), y how softly the pool eases into its brightest (0: the
    // game's hard rim), z the bone of the light's bearer the lamp sits on (below 0: none), w the way the light is thrown
    // and held (gpu::looks `light_way`: 0 the game's formula as it is; -1 soft, `soft_light`; over 0 the lamp's beam,
    // `lamp_beam`).
    lighting: vec4<f32>,
    // The beam's two depth pictures (gpu::looks `Beam`): the world's casters seen from the light itself, and the
    // light's bearer seen from a point behind him (his own shadow at a natural size).
    beams: array<BeamRows, 2>,
    // A light a scene places beside the frame's own (gpu::looks `numbers`: the light above Alessa in the park): its
    // place, w its strength (0: none); its way. The lamp alone takes it (`second_shade`).
    second: vec4<f32>,
    second_way: vec4<f32>,
};

// A beam's depth picture's rows: the place it is drawn from (w its near plane, metres; 0: no picture); its way ahead
// (w: the tangent of its half angle); its right (w: its texels a side); its up.
struct BeamRows {
    eye: vec4<f32>,
    ahead: vec4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
};

@group(3) @binding(0) var<uniform> looks: Looks;
// Each draw's own: x where its mesh's corners' places in the grounding's atlas begin (`NO_PLACES`: none), y its flags
// (`CASTS`, `BY_BONES`; above bit 8: the model it is plus one, so its own box does not darken it), z and w the bones
// that cast (a bit each) when `BY_BONES`.
@group(3) @binding(1) var<storage, read> look_draws: array<vec4<u32>>;
@group(3) @binding(2) var<storage, read> ground_places: array<vec4<f32>>;
@group(3) @binding(3) var ground_atlas: texture_2d_array<f32>;
@group(3) @binding(4) var ground_sampler: sampler;
@group(3) @binding(5) var shadow_map: texture_depth_cube;
@group(3) @binding(6) var shadow_compare: sampler_comparison;
@group(3) @binding(7) var shadow_plain: sampler;
@group(3) @binding(8) var<storage, read> occluders: array<vec4<f32>>;
@group(3) @binding(9) var reference_ground: texture_2d<f32>;
// The beam's depth pictures and their blocks' nearest and farthest (`beam.wgsl`): the world's, and the bearer's.
@group(3) @binding(11) var beam_map: texture_depth_2d;
@group(3) @binding(12) var beam_ranges: texture_2d<f32>;
@group(3) @binding(13) var bearer_map: texture_depth_2d;
@group(3) @binding(14) var bearer_ranges: texture_2d<f32>;

override LIGHTING: bool = false;
override SHADOWS: bool = false;
override GROUNDING: bool = false;
// The grounding read from the picture traced against the real shapes (the yardstick: `trace.wgsl`) instead of the
// atlas and the occluders.
override REFERENCE: bool = false;
// (Ours, for looking at the grounding alone.) A surface's opaque pixel drawn as what the grounding leaves of its light,
// grey.
override SHOW_GROUND: bool = false;
// (Likewise.) A surface's or character's opaque pixel drawn as how much of the light reaches it (red where the light
// adds nothing).
override SHOW_SHADOW: bool = false;
// The shadows made by the beam's one depth picture (else the first system's six).
override BEAM: bool = false;
// The lighting's ways a picture's own looks pipelines are made for (gpu::looks `Ways`), as the looks' paths (scene.wgsl
// `PATH_NEVER`, `PATH_ALWAYS`, `PATH_BY_VIEW`, the default: by the looks' numbers): the way the frame's light is thrown
// and held, his setting at the frame's light, and the lighting's beam and rim, his settings at the place.
// - `SOFT_WAY`: the soft way (`looks.lighting.w` -1). `LAMP_WAY`: the lamp's beam (`looks.lighting.w` over 0).
// - `BEAM_RIM`: the beam alone or the pool's rim on the game's formula (`looks.lighting.x` or `y` over 0).
override SOFT_WAY: u32 = PATH_BY_VIEW;
override LAMP_WAY: u32 = PATH_BY_VIEW;
override BEAM_RIM: u32 = PATH_BY_VIEW;

const NO_PLACES: u32 = 0xffffffffu;
// How open a place must be to count as open (the grounding leaves it untouched).
const OPEN_ENOUGH: f32 = 0.98;
// How far before the bearer's light (along its way) a part of his arm must be to cast (metres).
const BEFORE_THE_LIGHT: f32 = 0.05;
const CASTS: u32 = 1u;
const BY_BONES: u32 = 2u;
// The draw casts only where it is before the light (the bearer's arms and what he holds).
const FRONT_ONLY: u32 = 4u;
// The light's bearer or what he holds: keeps the game's own light (no shadow or grounding on him; under the lighting
// the part the lamp sits on takes it only on the side the lamp shines to: `looked`); by the beam casts from nearer
// than the light itself.
const BEARER: u32 = 8u;

struct SeenLooks {
    @builtin(position) clip: vec4<f32>,
    @location(0) place: vec2<f32>,
    @location(1) @interpolate(flat) draw: u32,
    @location(2) depth: f32,
    @location(3) @interpolate(linear) lit: vec3<f32>,
    @location(4) @interpolate(linear) fog: vec2<f32>,
    @location(5) @interpolate(linear) base: vec3<f32>,
    @location(6) @interpolate(linear) over_base: f32,
    // The pixel's place in the world, its facing (xyz one long, w the game's own length) and its corners' own shade (w:
    // `apart`'s share of the ambient light).
    @location(7) world: vec3<f32>,
    @location(8) normal: vec4<f32>,
    @location(9) shade: vec4<f32>,
    // Its place in the grounding's atlas, and the atlas's layer (below 0: none).
    @location(10) ground: vec2<f32>,
    @location(11) @interpolate(flat) ground_layer: i32,
    // Steady 3D's (scene.wgsl `Seen`).
    @location(12) @interpolate(linear) flat_place: vec2<f32>,
    @location(13) @interpolate(flat) steady: u32,
    // (scene.wgsl `Seen`'s: its face's time in Version 1's order, `IN_ORDER`.)
    @location(14) @interpolate(flat) order: f32,
    // A character's face stitched across a joint: how far the light of the part each corner belongs to is from the
    // light of the part drawn (`PartLight`: xyz its row, w what it lights all round), by the frame's light and by the
    // second. All 0 at the part's own corners, so a face with no shared corner is lit exactly by its part's light.
    @location(15) apart: vec4<f32>,
    @location(16) second_apart: vec4<f32>,
};

// A mesh's corner: `vs_mesh`'s, and the corner's place, facing and shade for the pixel's own light.
@vertex
fn vs_mesh_looks(corner: Corner, @builtin(instance_index) instance: u32, @builtin(vertex_index) number: u32) -> SeenLooks {
    let seen = mesh_seen(corner, instance, number);
    let draw = draws[instance];
    var out: SeenLooks;
    out.clip = seen.clip;
    out.flat_place = seen.flat_place;
    out.steady = seen.steady;
    out.place = seen.place;
    out.draw = seen.draw;
    out.depth = seen.depth;
    out.lit = seen.lit;
    out.fog = seen.fog;
    out.base = seen.base;
    out.over_base = seen.over_base;
    let placed_at = placed(corner, draw);
    out.world = drawn_at(corner, draw, placed_at.world);
    let n = length(placed_at.normal);
    out.normal = vec4<f32>(select(vec3<f32>(0.0), placed_at.normal / n, n > 0.0), n);
    out.shade = vec4<f32>(floor(corner.shade.rgb * 255.0 + 0.5), 0.0);
    if LIGHTING && draw.texels.w == CHARACTER {
        let own = corner_centre(corner, draw);
        let drawn = part_centre(draw);
        if any(own != drawn) {
            out.apart = apart(frame_light(own), frame_light(drawn));
            out.shade.w = view.game_light.x * (part_fade(own) - part_fade(drawn));
            if lamp_on() && second_on() {
                out.second_apart = apart(second_character(own), second_character(drawn));
            }
        }
    }
    if IN_ORDER {
        out.order = face_order(instance, number);
    }
    let own = look_draws[instance];
    // (The corners of the part the lamp sits on keep its rule, `looked`, on the faces of the parts stitched to it too:
    // Harry's neck where it meets his torso. Else his collar glows from behind, as his shoulders did.)
    if LIGHTING && (own.y & BEARER) != 0u && draw.texels.w == CHARACTER && light_kind() == 1u && draw.bones.w == 1u && draw.bones.z == 1u {
        if f32(corner.bone) == looks.lighting.z && f32(draw.bones.y) != looks.lighting.z {
            let shone = shone_side(placed_at.normal);
            out.lit = min(seen.lit, seen.base) + max(seen.lit - seen.base, vec3<f32>(0.0)) * shone;
            out.over_base = seen.over_base * shone;
        }
    }
    out.ground_layer = -1;
    if own.x != NO_PLACES {
        let g = ground_places[own.x + number];
        out.ground = g.xy;
        out.ground_layer = i32(g.z);
    }
    return out;
}

// ---- Lighting: the game's formula at the pixel ----

// The frame's light for the part of a character whose middle is at `centre`: the lamp's, or the game's formula's.
fn frame_light(centre: vec3<f32>) -> PartLight {
    if lamp_on() {
        return character_lamp(centre);
    }
    return character_light(centre);
}

// How far a part's light is from the light of the part drawn (`SeenLooks::apart`), and that light moved so far.
fn apart(own: PartLight, drawn: PartLight) -> vec4<f32> {
    return vec4<f32>(own.row - drawn.row, own.round - drawn.round);
}

fn moved(drawn: PartLight, by: vec4<f32>) -> PartLight {
    return PartLight(drawn.row + by.xyz, drawn.round + by.w);
}

struct PixelLight {
    lit: vec3<f32>,
    base: vec3<f32>,
    over_base: f32,
};

// `game_corner`'s colour worked at the pixel (a surface or a character), with the corners' fog.
fn pixel_light(s: SeenLooks, draw: Draw) -> PixelLight {
    let base = draw.colour.rgb * s.shade.rgb;
    let normal = select(vec3<f32>(0.0), normalize(s.normal.xyz) * s.normal.w, dot(s.normal.xyz, s.normal.xyz) > 0.0);
    var lit = base;
    var unlit = base;
    var over_base = 0.0;
    if draw.texels.w == SURFACE {
        let shade_now = pixel_shade(s.world, normal);
        lit = base * view.tint.rgb * shade_now / 128.0;
        let floor_shade = min(floor(view.game_light.x * 128.0), select(255.0, floor(view.game_light.y * 128.0), light_kind() == 1u));
        unlit = base * view.tint.rgb * min(shade_now, floor_shade) / 128.0;
        over_base = max(shade_now - floor_shade, 0.0);
        // (`game_corner`'s rule: with a light and no fog, a shade under 8 is black.)
        if fog_off() && soft_way() {
            // (The soft way's own black: `soft_dark`.)
            let left = soft_dark(shade_now);
            lit = lit * left;
            unlit = unlit * left;
        } else if fog_off() && light_kind() != 0u && shade_now < 8.0 {
            lit = vec3<f32>(0.0);
            unlit = vec3<f32>(0.0);
        }
        // (The lamp's light ends in no step: `lamp_dark`.)
        if lamp_on() && fog_off() && shade_now < 8.0 {
            let left = lamp_dark(shade_now);
            lit = base * view.tint.rgb * shade_now / 128.0 * left;
            unlit = base * view.tint.rgb * min(shade_now, floor_shade) / 128.0 * left;
        }
        let blend = draw.texels.z;
        let sums = blend == 1u || blend == 2u || blend == 4u;
        let f = s.fog.x;
        // (No fog this picture: no share laid over.)
        let over = select(min(f + view.fog_rule.z, 1.0) * view.fog_colour.w, 0.0, FOG == PATH_NEVER);
        lit = lit * select(1.0 - f, 1.0 - over, sums);
        unlit = unlit * select(1.0 - f, 1.0 - over, sums);
    } else {
        // (The part's light is the same all over the part; on a face stitched across a joint each corner's is its own
        // part's (scene.wgsl `corner_centre`), spread across the face as the game spreads its corners' light.)
        let centre = part_centre(draw);
        var light = part_lit(normal, moved(frame_light(centre), s.apart));
        if lamp_on() && second_on() {
            light = light + part_lit(normal, moved(second_character(centre), s.second_apart));
        }
        lit = base * view.tint.rgb * light;
        let alone = view.game_light.x * part_fade(centre) + s.shade.w;
        unlit = base * view.tint.rgb * min(light, alone);
        over_base = max(light - alone, 0.0) * 128.0;
    }
    var out: PixelLight;
    out.lit = clamp(lit, vec3<f32>(0.0), vec3<f32>(255.0));
    out.base = clamp(unlit, vec3<f32>(0.0), vec3<f32>(255.0));
    out.over_base = over_base;
    return out;
}

// The game's light worked at the pixel, smooth: `game_shade` with the light's formula taken whole (`point_smooth`), not in
// the console's whole numbers (those steps, worked at every pixel, ring the flashlight's pool).
// With `looks.lighting.x`, that share of the light the game sends all round near the lamp left out (`around_smooth`). The
// brightest: the game's hold, or eased into (`eased_hold`).
fn pixel_shade(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let ambient = view.game_light.x * 128.0;
    if light_kind() == 1u {
        let o = world - view.light_place.xyz;
        let d = length(o);
        let facing = select(0.0, dot(normal, -o) / d, d > 0.0);
        if lamp_on() {
            if second_on() {
                return min(lamp_shade(o, facing) + second_shade(world, normal), floor(view.game_light.y * 128.0));
            }
            return lamp_shade(o, facing);
        }
        let rim = looks.lighting.y;
        let beam = looks.lighting.x;
        let room = floor(view.game_light.y * 128.0) - ambient;
        if soft_way() && room > 0.0 {
            return ambient + soft_light(o, facing, room, beam);
        }
        if path_on(BEAM_RIM, beam > 0.0 || rim > 0.0) {
            let brightest = floor(view.game_light.y * 128.0);
            let light = (point_smooth(o, facing) - beam * around_smooth(o, facing)) * 128.0;
            let over = brightest - ambient;
            if rim > 0.0 && over > 0.0 {
                return ambient + eased_hold(light, over, rim * over);
            }
            return min(light + ambient, brightest);
        }
        // (The point's light a value of its own before the ambient light is added to it, scene.wgsl `held`: in a
        // program with the point light and the lighting's ways constants the card's compiler worked the two sums
        // together, and with the fog on the game's formula's light moved by a step on a few hundred pixels: Nov 24, the
        // light switched off and on in the infirmary with `looks.lighting.way=today`, the way every point light but
        // the flashlight is thrown.)
        return min(held(point_smooth(o, facing) * 128.0) + ambient, floor(view.game_light.y * 128.0));
    }
    return game_shade(world, normal);
}

// The pool's rim (`looks.lighting.rim`). The game holds a place's light at the brightest: the pool is flat up to a
// line and falls away past it, which the original hid by spreading the light between corners; a real lamp's pool has
// no such line. `v` held at `most` through a curve `k` wide either side of the hold: as it is below it, flat above,
// one slope where they meet (a parabola). The light is never over the game's brightest, and outside the curve it is
// the game's own.
fn eased_hold(v: f32, most: f32, k: f32) -> f32 {
    if v <= most - k {
        return v;
    }
    if v >= most + k {
        return most;
    }
    let u = v - (most - k);
    return v - u * u / (4.0 * k);
}

// The soft way (`looks.lighting.way=soft`; the owner, Nov 21: "it feels like a wall of light, especially on the
// sides... it should be fading a little bit naturally"). The game's formula lets the lamp's light fall off to the
// sides by the cosine of the angle from the beam, to nothing at the plane through the lamp; but its strength is many
// times what the dark rooms' brightest can show, and the game holds each place at the brightest by itself, after that
// falloff: everything ahead of the plane is flat at the brightest, and the falloff is squeezed into the last few
// degrees before it (a wall a metre beside the lamp: all of it in ten centimetres). The original spread that step
// over a face; at each pixel it is a line across the walls, the floor and the ceiling that turns with Harry.
//
// One rule: the lamp's light meets no hold in a line. The brightest holds the beam, not each place by itself, and
// each hold is eased: at the brightest, at the plane behind which the beam gives nothing, and at the shade under
// which the game draws black (`soft_dark`).
// `middle` is the formula at the place's own distance and facing as if it lay on the beam's middle line, `around` the
// same with nothing of the beam (the light the game sends all round), `here` the formula as it is: so `here` less
// `around` over `middle` less `around` is the share of the beam the formula gives the place for its angle. The share
// starts from the plane eased (`SOFT_PLANE`). The middle is held at the brightest, eased (`eased_hold`, `SOFT_EASE`
// of the light's room either side); the place takes its share of the held middle, eased into it as wide as the hold
// took (at most the whole beam's width: twice the share, a parabola). Past `SOFT_PLANE` from the plane and with the
// middle under the hold the light is the formula's own; it is never over the formula's held light anywhere.
// `room`: the brightest over the ambient light (128ths); `beam`: `looks.lighting.x`. Returns the light over the
// ambient (128ths).
fn soft_light(o: vec3<f32>, facing: f32, room: f32, beam: f32) -> f32 {
    let strength = view.game_light.z;
    let p = o * 256.0;
    let r2 = max(dot(p, p), 1.0);
    let depth = min(r2 / 4096.0, 65535.0);
    let reach = select(16.0 / max(depth, 1e-6), 131071.0 / 65536.0, depth <= 8.0);
    let far = sqrt(r2);
    let x = clamp(reach * strength * dot(view.light_direction.xyz, p), 0.0, 2047.0);
    let x_middle = clamp(reach * strength * far, 0.0, 2047.0);
    let y = clamp(reach * facing * far, 0.0, 2047.0);
    let cue = clamp(16.0 * reach * floor(16.0 * strength), 0.0, 4096.0);
    let all_round = soft_term(0.0, y, cue);
    let around = (1.0 - beam) * all_round;
    let here = soft_term(x, y, cue) - beam * all_round;
    let middle = soft_term(x_middle, y, cue) - beam * all_round;
    let k = SOFT_EASE * room;
    let held = eased_hold(middle, room, k);
    let low = eased_hold(around, room, k);
    let along = middle - around;
    let left = held - low;
    if along <= 0.0 || left <= 0.0 {
        return low;
    }
    let formula_share = clamp((here - around) / along, 0.0, 1.0);
    let share = formula_share * smoothstep(0.0, SOFT_PLANE, formula_share);
    let over = min(along / left, 2.0);
    return low + left * eased_hold(over * share, 1.0, over - 1.0);
}

// How wide the soft way eases the hold along the beam, either side of the brightest, as a share of the light's room.
const SOFT_EASE: f32 = 0.5;
// How far from the plane through the lamp the soft way eases the beam's start, as a share of the beam (the cosine of
// the angle from it: the last 30 degrees before the plane).
const SOFT_PLANE: f32 = 0.5;

// The lamp's light held the soft way (`looks.lighting.way=soft`): a point light's only.
fn soft_way() -> bool {
    return path_on(SOFT_WAY, looks.lighting.w == -1.0) && light_kind() == 1u;
}

// The soft way's black: in a dark place without fog the game draws a shade under 8 black, a step from 8 to nothing
// (a line on the floor 2.3 m round the lamp). Here the colour is the game's own down to that 8 and runs out, eased,
// by a shade of 4: nothing the game lights changes; past its black line a last trace of the light is left (under
// 4 128ths of the texture, falling to nothing).
fn soft_dark(shade: f32) -> f32 {
    return smoothstep(4.0, 8.0, shade);
}

// The formula's light (128ths) for its beam term `x`, its facing term `y` and its depth term `cue` (`point_smooth`'s
// last two lines).
fn soft_term(x: f32, y: f32, cue: f32) -> f32 {
    return max((x * y + y * (cue / 16.0)) / 32.0 - 16.0, 0.0) + min(x / 2.0 + cue / 4.0, 48.0);
}

// `point_smooth` with nothing along the beam: the light the game sends all round near the lamp, whichever way the lamp
// points (`all_round_shade`, taken whole).
fn around_smooth(o: vec3<f32>, facing: f32) -> f32 {
    let strength = view.game_light.z;
    let p = o * 256.0;
    let r2 = max(dot(p, p), 1.0);
    let depth = min(r2 / 4096.0, 65535.0);
    let reach = select(16.0 / max(depth, 1e-6), 131071.0 / 65536.0, depth <= 8.0);
    let y = clamp(reach * facing * sqrt(r2), 0.0, 2047.0);
    let cue = clamp(16.0 * reach * floor(16.0 * strength), 0.0, 4096.0);
    let lit = max((y * (cue / 16.0)) / 32.0 - 16.0, 0.0);
    return (lit + min(cue / 4.0, 48.0)) / 128.0;
}

// `point_shade` taken whole: the same terms and holds, without the whole numbers' steps.
fn point_smooth(o: vec3<f32>, facing: f32) -> f32 {
    let strength = view.game_light.z;
    let p = o * 256.0;
    let r2 = max(dot(p, p), 1.0);
    let depth = min(r2 / 4096.0, 65535.0);
    let reach = select(16.0 / max(depth, 1e-6), 131071.0 / 65536.0, depth <= 8.0);
    let x = clamp(reach * strength * dot(view.light_direction.xyz, p), 0.0, 2047.0);
    let y = clamp(reach * facing * sqrt(r2), 0.0, 2047.0);
    let cue = clamp(16.0 * reach * floor(16.0 * strength), 0.0, 4096.0);
    let lit = max((x * y + y * (cue / 16.0)) / 32.0 - 16.0, 0.0);
    return (lit + min(x / 2.0 + cue / 4.0, 48.0)) / 128.0;
}

// ---- The flashlight as a hand lamp throws it (`looks.lighting.way=lamp`; engine::looks `LightWay::Lamp`) ----
//
// The owner, Nov 21: "it cuts very hard... it feels like a wall of light, especially on the sides, the left side and the
// right side, or top and bottom. So I think it should be fading a little bit naturally."
//
// Why the game's formula makes a wall. It throws the light as a bare flat lamp does: by the cosine of the angle from
// the lamp's way (`point_shade`'s `x`), over the whole half of the world before the lamp, and over the square of the
// distance. A wall or floor beside Harry is near, so the square lifts it to the brightest almost at once past the
// lamp's own plane, where the cosine starts with its full slope: a wall 1 m beside him goes from 116 to the brightest
// 255 within 10 cm, on a line that walks and turns with him. The original spread the light between corners; worked at
// every pixel the line is exact.
//
// The lamp is the game's formula with a hand lamp's beam in the bare cosine's place (`lamp_beam`), and nothing else of
// it moved: the same place and way (the game's, on Harry's chest), the same strength, colour, fall with the distance
// and light all round near the lamp, so along the beam's middle it is the game's light, and the room round Harry is
// as readable as the game leaves it by that light all round. Its cuts are eased, each over its own room, so the light
// leaves no line: the hold at the brightest (`lamp_shade`), the game's "less 16" (`point_lamp`), its black under a
// shade of 8 (`lamp_dark`). Characters keep the game's rule, by the lamp's light at each part's middle
// (`character_lamp`). The flashlight alone (gpu::looks `lamp_beam`); the light's bearer is the game's own as before.

fn lamp_on() -> bool {
    return path_on(LAMP_WAY, looks.lighting.w > 0.0) && light_kind() == 1u;
}

// The lamp's beam: the share of its light thrown toward a place whose way from the lamp makes the cosine `c` with the
// lamp's own way. The cosine raised to the lamp's number (`looks.lighting.w`; gpu::looks `LAMP_BEAM`): brightest along
// its way, nothing at the lamp's plane and behind it, met with no slope, so no line there.
fn lamp_beam(c: f32) -> f32 {
    return pow(max(c, 0.0), looks.lighting.w);
}

// `point_smooth` by the lamp: the same terms and holds, `x` by the lamp's beam, and the "less 16" eased over its own
// room (a parabola from nothing up to 32, the game's line from there on), so the light ends in no corner. `along`: 1
// the whole light, 0 only what the lamp sends all round near it (`around_smooth`'s).
fn point_lamp(o: vec3<f32>, facing: f32, along: f32) -> f32 {
    let strength = view.game_light.z;
    let p = o * 256.0;
    let r2 = max(dot(p, p), 1.0);
    let r = sqrt(r2);
    let depth = min(r2 / 4096.0, 65535.0);
    let reach = select(16.0 / max(depth, 1e-6), 131071.0 / 65536.0, depth <= 8.0);
    let x = clamp(along * reach * strength * r * lamp_beam(dot(view.light_direction.xyz, p) / r), 0.0, 2047.0);
    let y = clamp(reach * facing * r, 0.0, 2047.0);
    let cue = clamp(16.0 * reach * floor(16.0 * strength), 0.0, 4096.0);
    let faced = (x * y + y * (cue / 16.0)) / 32.0;
    let lit = select(faced - 16.0, faced * faced / 64.0, faced < 32.0);
    return (lit + min(x / 2.0 + cue / 4.0, 48.0)) / 128.0;
}

// The lamp's shade of a surface's pixel (`pixel_shade`'s): the lamp's light (less the share of the light all round
// that `looks.lighting.beam` leaves out), held at the game's brightest through `eased_hold`: the game's own values up
// to the picture as it is (a shade of 128), eased from there into the brightest, so the pool has no rim; wider where
// the Soft rim row asks for more.
fn lamp_shade(o: vec3<f32>, facing: f32) -> f32 {
    let ambient = view.game_light.x * 128.0;
    let brightest = floor(view.game_light.y * 128.0);
    let light = (point_lamp(o, facing, 1.0) - looks.lighting.x * point_lamp(o, facing, 0.0)) * 128.0;
    let over = brightest - ambient;
    let eased = max(clamp(brightest - 128.0, 0.0, over), looks.lighting.y * over);
    if eased > 0.0 {
        return ambient + eased_hold(light, over, eased);
    }
    return min(light + ambient, brightest);
}

// What the lamp leaves of a surface's colour under the game's "black under a shade of 8" (`pixel_light`): eased from
// nothing to all of it over those 8, so the light's far end is no step.
fn lamp_dark(shade: f32) -> f32 {
    return smoothstep(0.0, 8.0, shade);
}

// `character_light` by the lamp: the game's rule for a point light (the light worked once at the part's middle, facing
// it, halved and held, a quarter of it whichever way the part faces, the rest by the way to the light), with the
// lamp's light at the middle.
fn character_lamp(centre: vec3<f32>) -> PartLight {
    let fade = part_fade(centre);
    let ambient = view.game_light.x * fade;
    let o = centre - view.light_place.xyz;
    let strength = min(point_lamp(o, 1.0, 1.0) * 64.0, floor(view.game_light.y * 128.0)) * fade;
    let around = min(strength / 4.0, 40.0);
    let d = length(o);
    let way = select(vec3<f32>(0.0), -o / d, d > 0.0);
    let row = clamp(way * (strength - around) / 128.0, vec3<f32>(-1.4), vec3<f32>(1.4));
    return PartLight(row, ambient + around / 128.0 * fade);
}

// ---- A second light: one a scene places beside the frame's own, taken by the lamp ----
//
// The owner's pick (Dec 2): in the park's scene where Harry first sees Alessa, a light above her, pointing down ("some
// kind of ethereal look"); under the lamp she stood in the dark there, the scene's one light (Harry's flashlight) thrown
// away from her. The game's formula for a point light (`point_smooth`'s terms, its "less 16" and holds) with the second
// light's own place, way and strength: added to the lamp's shade of a surface, held at the brightest, and to a
// character's light by the game's rule for a point light (`character_light`). The lamp alone takes it: with the Lighting
// off and with the soft edges the game's own light shows her already, and those pictures stay as they are.

fn second_on() -> bool {
    return looks.second.w > 0.0;
}

// The second light's share at `o` from it, on a surface facing it by `facing` (the game's 128ths of a shade, / 128).
fn second_formula(o: vec3<f32>, facing: f32) -> f32 {
    let strength = looks.second.w;
    let p = o * 256.0;
    let r2 = max(dot(p, p), 1.0);
    let depth = min(r2 / 4096.0, 65535.0);
    let reach = select(16.0 / max(depth, 1e-6), 131071.0 / 65536.0, depth <= 8.0);
    let x = clamp(reach * strength * dot(looks.second_way.xyz, p), 0.0, 2047.0);
    let y = clamp(reach * facing * sqrt(r2), 0.0, 2047.0);
    let cue = clamp(16.0 * reach * floor(16.0 * strength), 0.0, 4096.0);
    let lit = max((x * y + y * (cue / 16.0)) / 32.0 - 16.0, 0.0);
    return (lit + min(x / 2.0 + cue / 4.0, 48.0)) / 128.0;
}

// A surface pixel's shade from the second light (128ths).
fn second_shade(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let o = world - looks.second.xyz;
    let d = length(o);
    let facing = select(0.0, dot(normal, -o) / d, d > 0.0);
    return second_formula(o, facing) * 128.0;
}

// A character part's light from the second light (`character_lamp`'s rule, without the ambient light it already has).
fn second_character(centre: vec3<f32>) -> PartLight {
    let fade = part_fade(centre);
    let o = centre - looks.second.xyz;
    let strength = min(second_formula(o, 1.0) * 64.0, floor(view.game_light.y * 128.0)) * fade;
    let around = min(strength / 4.0, 40.0);
    let d = length(o);
    let way = select(vec3<f32>(0.0), -o / d, d > 0.0);
    let row = clamp(way * (strength - around) / 128.0, vec3<f32>(-1.4), vec3<f32>(1.4));
    return PartLight(row, around / 128.0 * fade);
}

// ---- Shadows: how much of the frame's point light reaches the pixel ----

// Two ways square to `d` (one long), so a disk of taps can be laid round it.
fn square_to(d: vec3<f32>) -> mat2x3<f32> {
    let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(d.y) > 0.9);
    let a = normalize(cross(up, d));
    return mat2x3<f32>(a, cross(d, a));
}

// Tap `i` of `n` spread evenly over a disk of radius 1 (a sunflower's spiral).
fn disk_tap(i: u32, n: u32) -> vec2<f32> {
    let r = sqrt((f32(i) + 0.5) / f32(n));
    let a = f32(i) * 2.39996323;
    return r * vec2<f32>(cos(a), sin(a));
}

// The shadow map's depth of a place `d` from the light (reversed: the near plane over its distance along the map
// face's own way).
fn map_depth(d: vec3<f32>) -> f32 {
    let a = abs(d);
    return looks.shadow_from.w / max(max(a.x, a.y), a.z);
}

const SEARCH_TAPS: u32 = 32u;
const FILTER_TAPS: u32 = 64u;
// The nearest a thing that casts is taken to stand by the light when its shadow's edge is searched for (metres).
const NEAREST_CASTER: f32 = 0.15;

// How much of the light reaches `world` (facing `normal`, one long): 1 all of it, 0 none. Soft as from a light of the
// looks' size: the casters near the place found first (their mean distance from the light), then the light's disk
// seen past them sets how wide the shadow's edge is there.
fn shadow_at(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let source = looks.shadow_from.xyz;
    let to = world - source;
    let far = max(max(abs(to.x), abs(to.y)), abs(to.z));
    // Moved off its surface, toward the light's side, by a few of the map's texels there.
    let towards = select(normal, -normal, dot(normal, to) > 0.0);
    let texel = looks.shadow.z * far;
    let p = world + towards * (texel * 2.0 + 0.004) - normalize(to) * (texel * 1.0);
    let d = p - source;
    let r = length(d);
    let way = d / r;
    let across = square_to(way);
    let size = looks.shadow.x;
    // The casters, searched within the light's disk seen from the place past the nearest a caster stands.
    let search = clamp(size / NEAREST_CASTER, 2.0 * looks.shadow.z, 0.3);
    var found = 0.0;
    var sum = 0.0;
    for (var i = 0u; i < SEARCH_TAPS; i = i + 1u) {
        let t = disk_tap(i, SEARCH_TAPS) * search;
        let q = normalize(way + across * t) * r;
        let stored = textureSampleLevel(shadow_map, shadow_plain, q, 0);
        let mine = map_depth(q);
        if stored > mine {
            found += 1.0;
            sum += looks.shadow_from.w / stored * (r / max(max(abs(q.x), abs(q.y)), abs(q.z)));
        }
    }
    if found == 0.0 {
        return 1.0;
    }
    let caster = sum / found;
    let edge = clamp(size * (r - caster) / max(caster * r, 0.001), 1.5 * looks.shadow.z, 0.3);
    var lit = 0.0;
    for (var i = 0u; i < FILTER_TAPS; i = i + 1u) {
        let t = disk_tap(i, FILTER_TAPS) * edge;
        let q = normalize(way + across * t) * r;
        lit += textureSampleCompareLevel(shadow_map, shadow_compare, q, map_depth(q));
    }
    return lit / f32(FILTER_TAPS);
}

// The share of the light at the pixel that the shadow takes: all of it, or (`looks.shadows.beam`) only the beam's, the
// game's light less what it sends all round near it (its depth term alone: `point_shade` with nothing along the beam).
fn beam_share(s: SeenLooks, normal: vec3<f32>) -> f32 {
    if looks.counts.z == 0u {
        return 1.0;
    }
    let o = s.world - view.light_place.xyz;
    let d = length(o);
    let facing = select(1.0, select(0.0, dot(normal, -o) / d, d > 0.0), draws[s.draw].texels.w == SURFACE);
    let all = point_shade(o, facing);
    let around = all_round_shade(o, facing);
    return clamp((all - around) / max(all, 1e-4), 0.0, 1.0);
}

// `point_shade` with nothing along the beam (x = 0): the light the game sends all round near it.
fn all_round_shade(o: vec3<f32>, facing: f32) -> f32 {
    let strength = view.game_light.z;
    let p = o * 256.0;
    let r2 = max(dot(p, p), 1.0);
    let reach = light_reach(r2);
    let y = floor(clamp(reach * facing * sqrt(r2), 0.0, 2047.0));
    let cue = floor(clamp(16.0 * reach * floor(16.0 * strength), 0.0, 4096.0));
    let lit = max(floor((y * floor(cue / 16.0)) / 32.0) - 16.0, 0.0);
    return (lit + min(floor(cue / 4.0), 48.0)) / 128.0;
}

// ---- Shadows by the beam's one depth picture ----
//
// The picture is drawn from `beam_eye` along `beam_ahead`, out to the fog's reach (the renderer's `beam_pass`); its
// stored depth is the near plane over the distance ahead. A place's shadow: its surface's own plane is followed under
// every tap (so a surface never shadows itself, without pushing the shadow off its caster); the blocks' nearest and
// farthest answer most places at once (all lit, or all in shadow); else the casters near are found (their mean
// distance) and the light's disk seen past them sets the edge's width: hard where a caster meets what it shades, softer
// farther away. Every width is held within a block (`BEAM_BLOCK` texels), so the taps stay near and cheap.

// Texels a side of a block of the beam's ranges (gpu::looks `BEAM_BLOCK`).
const BEAM_BLOCK: f32 = 16.0;
// The casters searched by four gathers (four texels each), the edge softened by eight compares (four texels each).
const BEAM_SEARCH_GATHERS: u32 = 4u;
const BEAM_FILTER_TAPS: u32 = 8u;

// The beam picture's place (0 .. 1, y down) of the beam's `uv` (-1 .. 1 across its sides).
fn beam_place(uv: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(0.5 + 0.5 * uv.x, 0.5 - 0.5 * uv.y);
}

// How far ahead the plane through the place `v` (from the eye) facing `n` (toward the eye) lies along the beam's way
// through `uv`, held within `hold` of the place's own `z`.
fn plane_ahead(b: BeamRows, n: vec3<f32>, v: vec3<f32>, uv: vec2<f32>, z: f32, hold: f32) -> f32 {
    let t = b.ahead.w;
    let d = b.ahead.xyz + b.right.xyz * (uv.x * t) + b.up.xyz * (uv.y * t);
    let nd = dot(n, d);
    var ahead = z + hold;
    if nd < -1e-4 {
        ahead = dot(n, v) / nd;
    }
    return clamp(ahead, z - hold, z + hold);
}

// How much of the light reaches `world` (facing `normal`, one long) by the beam's pictures: 1 all of it, 0 none. The
// world's casters from the light itself (a monster's shadow grows on the wall as it nears the light, as Silent Hill 2
// and 3's), the bearer from behind him.
fn beam_shadow_at(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    var lit = beam_picture_at(looks.beams[0], beam_map, beam_ranges, world, normal);
    if looks.beams[1].eye.w > 0.0 {
        lit = min(lit, beam_picture_at(looks.beams[1], bearer_map, bearer_ranges, world, normal));
    }
    return lit;
}

// How much of the light reaches `world` by one beam picture `b` (its depth `map`, its blocks' `ranges`).
fn beam_picture_at(b: BeamRows, map: texture_depth_2d, ranges_of: texture_2d<f32>, world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let near = b.eye.w;
    let tangent = b.ahead.w;
    let side = b.right.w;
    let offset = world - b.eye.xyz;
    let z0 = dot(offset, b.ahead.xyz);
    if z0 <= near * 2.0 {
        return 1.0;
    }
    // The surface's facing toward the eye, the place moved off it by a texel there.
    let n = select(normal, -normal, dot(normal, offset) > 0.0);
    let texel = z0 * tangent * 2.0 / side;
    let v = offset + n * (texel + 0.002);
    let z = dot(v, b.ahead.xyz);
    let uv = vec2<f32>(dot(v, b.right.xyz), dot(v, b.up.xyz)) / (z * tangent);
    let edge = max(abs(uv.x), abs(uv.y));
    if edge >= 0.98 {
        return 1.0;
    }
    // (Faded out toward the picture's sides, so there is no line where the shadows end.)
    let fade = smoothstep(0.8, 0.98, edge);
    let at = beam_place(uv);
    let a_texel = 2.0 / side;
    let reach = BEAM_BLOCK * a_texel;
    let hold = texel * BEAM_BLOCK * 4.0;
    let bias = texel + 0.003;
    // The block's nearest and farthest (stored: the near plane over the distance; 0 nothing).
    let ranges = textureLoad(ranges_of, vec2<i32>(at * side / BEAM_BLOCK), 0).xy;
    if ranges.x <= 0.0 {
        return 1.0;
    }
    let even = looks.counts.w == 1u;
    if even {
        return mix(beam_tent(b, map, n, v, uv, z, hold, bias, side), 1.0, fade);
    }
    let size = looks.shadow.x;
    // The surface's plane over what the taps can reach: the whole block's.
    let span = reach;
    var plane_near = z;
    var plane_far = z;
    for (var k = 0u; k < 4u; k = k + 1u) {
        let corner = vec2<f32>(select(-1.0, 1.0, (k & 1u) != 0u), select(-1.0, 1.0, (k & 2u) != 0u));
        let p = plane_ahead(b, n, v, uv + corner * span, z, hold);
        plane_near = min(plane_near, p);
        plane_far = max(plane_far, p);
    }
    let nearest = near / ranges.x;
    // Nothing nearer than the surface anywhere there: all lit.
    if nearest >= plane_far - bias {
        return 1.0;
    }
    // Everything there nearer than the surface: all in shadow.
    if ranges.y > 0.0 && near / ranges.y < plane_near - bias {
        return fade;
    }
    // The casters: searched as wide as the light's disk, seen from the place, could reach past the nearest there.
    let search = clamp(size * (z - nearest) / max(z * nearest, 1e-4) / tangent, a_texel, reach);
    var found = 0.0;
    var sum = 0.0;
    for (var i = 0u; i < BEAM_SEARCH_GATHERS; i = i + 1u) {
        let corner = vec2<f32>(select(-0.5, 0.5, (i & 1u) != 0u), select(-0.5, 0.5, (i & 2u) != 0u));
        let o = uv + corner * search;
        let plane = plane_ahead(b, n, v, o, z, hold) - bias;
        let four = textureGather(map, shadow_plain, beam_place(o));
        for (var j = 0u; j < 4u; j = j + 1u) {
            let ahead = near / max(four[j], 1e-12);
            if ahead < plane {
                found += 1.0;
                sum += ahead;
            }
        }
    }
    if found == 0.0 {
        return 1.0;
    }
    if found == f32(BEAM_SEARCH_GATHERS * 4u) && search >= reach * 0.5 {
        return fade;
    }
    let caster = sum / found;
    let width = clamp(size * (z - caster) / max(z * caster, 1e-4) / tangent, a_texel, reach);
    var lit = 0.0;
    for (var i = 0u; i < BEAM_FILTER_TAPS; i = i + 1u) {
        let o = uv + disk_tap(i, BEAM_FILTER_TAPS) * width;
        let ahead = max(plane_ahead(b, n, v, o, z, hold) - bias, near);
        lit += textureSampleCompareLevel(map, shadow_compare, beam_place(o), near / ahead);
    }
    return mix(lit / f32(BEAM_FILTER_TAPS), 1.0, fade);
}

// The even edge (Silent Hill 2 and 3): a fixed soft filter, a three-texel tent laid by four gathers (sixteen texels),
// each texel compared with the surface's own plane under it.
fn beam_tent(b: BeamRows, map: texture_depth_2d, n: vec3<f32>, v: vec3<f32>, uv: vec2<f32>, z: f32, hold: f32, bias: f32, side: f32) -> f32 {
    let near = b.eye.w;
    let t = beam_place(uv) * side - 0.5;
    let base = floor(t);
    let f = t - base;
    // Each column's and row's share of the tent (columns base - 1 .. base + 2).
    let wx = array<f32, 4>(1.0 - f.x, 1.0, 1.0, f.x);
    let wy = array<f32, 4>(1.0 - f.y, 1.0, 1.0, f.y);
    var lit = 0.0;
    var shaded = 0.0;
    for (var k = 0u; k < 4u; k = k + 1u) {
        let i = 2u * (k & 1u);
        let j = 2u * (k >> 1u);
        // The gather's place: between texels base - 1 + i .. base + i, and rows likewise.
        let at = (base + vec2<f32>(f32(i), f32(j))) / side;
        let o = vec2<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0);
        let plane = plane_ahead(b, n, v, o, z, hold) - bias;
        let four = textureGather(map, shadow_plain, at);
        // (A gather's texels: x left bottom, y right bottom, z right top, w left top.)
        let w = array<f32, 4>(wx[i] * wy[j + 1u], wx[i + 1u] * wy[j + 1u], wx[i + 1u] * wy[j], wx[i] * wy[j]);
        for (var q = 0u; q < 4u; q = q + 1u) {
            let ahead = near / max(four[q], 1e-12);
            if ahead < plane {
                shaded += w[q];
            } else {
                lit += w[q];
            }
        }
    }
    return lit / (lit + shaded);
}

// ---- Grounding: how open a place is ----

// How much a sphere (centre `c`, radius `r`) hides of the light from all round a place `p` facing `n` (one long): the
// share of the cosine-weighted sky it covers, with its part under the horizon cut (the sphere's form factor).
fn sphere_hides(p: vec3<f32>, n: vec3<f32>, c: vec3<f32>, r: f32) -> f32 {
    let di = c - p;
    // (A place inside the sphere, the floor under a foot's bone, is taken as just outside it.)
    let l = max(length(di), r * 1.05);
    let nl = dot(n, di / max(length(di), 1e-6));
    let h = l / r;
    let h2 = h * h;
    let k2 = 1.0 - h2 * nl * nl;
    var res = max(0.0, nl) / h2;
    if k2 > 0.0 {
        let s = sqrt((h2 - 1.0) / max(1.0 - nl * nl, 1e-6));
        res = nl * acos(clamp(-nl * s, -1.0, 1.0)) - sqrt(k2 * (h2 - 1.0));
        res = res / h2 + atan(sqrt(k2 / (h2 - 1.0)));
        res /= 3.14159265;
    }
    return clamp(res, 0.0, 1.0);
}

// What is left by distance `d` of what an occluder hides, at the grounding's reach: all of it close by, none past the
// reach (as the traced grounding counts a ray's hit).
fn within_reach(d: f32) -> f32 {
    let t = clamp(d / looks.ground.y, 0.0, 1.0);
    return (1.0 - t) * (1.0 - t);
}

// How open `p` facing `n` is to the characters' bones and the models' boxes (1 open), but its own model's box.
fn open_to_occluders(p: vec3<f32>, n: vec3<f32>, draw: u32) -> f32 {
    var open = 1.0;
    let own_record = look_draws[draw];
    let own = own_record.y >> 8u;
    // The characters and boxes near the draw (a bit each; the renderer's lists).
    let near_characters = own_record.z;
    let spheres = looks.counts.x;
    // Each character: a sphere round all its bones (w: minus its bones' count), then its bones.
    var i = 0u;
    var which = 0u;
    loop {
        if i + 2u > spheres || looks.ground.w <= 0.0 {
            break;
        }
        let round = occluders[i];
        let bones = u32(-round.w);
        let bound = occluders[i + 1u].x;
        let first = i + 2u;
        i = first + bones;
        which = which + 1u;
        if (near_characters & (1u << (which - 1u))) == 0u || length(round.xyz - p) - bound > looks.ground.y {
            continue;
        }
        for (var k = 0u; k < bones; k = k + 1u) {
            let s = occluders[first + k];
            let d = max(length(s.xyz - p) - s.w, 0.0);
            if d < looks.ground.y {
                open *= 1.0 - looks.ground.w * sphere_hides(p, n, s.xyz, s.w) * within_reach(d);
            }
        }
    }
    // (Characters darken what is near them by at most a third: a soft contact, never a black blot.)
    return max(open, CHARACTERS_DARKEN_MOST);
}

const CHARACTERS_DARKEN_MOST: f32 = 0.7;

// What the grounding leaves of the pixel's light (1 all of it): x of the place's own light, y of a carried light's or a
// lamp's share. From how open the place is (1 open), with the light its surroundings send back once more: to the
// rooms' shapes (baked into the atlas, or traced at the pixel for the yardstick), to the open sky where that counts,
// and to the characters and the models; the strengths take it (`taken`). By the way (`looks.grounding.way`): all of
// it as one, or the contact alone: then the strengths take what is near (the shade where things meet), and the sky's
// share, a wide soft dimming under roofs and between walls, stays as it is whatever the strengths and is none of a
// carried light's or a lamp's (such a light comes off the things round it, never from the sky), so rooms and lit walls
// keep more of their light.
fn grounded(s: SeenLooks, normal: vec3<f32>) -> vec2<f32> {
    var contact = 1.0;
    var sky = 1.0;
    if REFERENCE {
        let traced = textureLoad(reference_ground, vec2<i32>(s.clip.xy), 0);
        if traced.a > 0.5 {
            contact = traced.r;
            sky = traced.g;
        }
    } else {
        if s.ground_layer >= 0 {
            let g = textureSampleLevel(ground_atlas, ground_sampler, s.ground, s.ground_layer, 0.0);
            contact = g.r;
            sky = g.g;
        }
        contact *= open_to_occluders(s.world, normal, s.draw);
    }
    // (Less than 2 % hidden is the floor's own grain, a street's slight unevenness: none, so open ground keeps
    // exactly its brightness however strong the grounding.)
    if looks.ground_light.y > 0.5 {
        let near = bounced(min(contact / OPEN_ENOUGH, 1.0));
        let above = bounced(min((1.0 - looks.ground.z * (1.0 - sky)) / OPEN_ENOUGH, 1.0));
        return vec2<f32>(taken(near, looks.ground.x) * above, taken(near, looks.ground_light.x));
    }
    let open = bounced(min(contact * (1.0 - looks.ground.z * (1.0 - sky)) / OPEN_ENOUGH, 1.0));
    return vec2<f32>(taken(open, looks.ground.x), taken(open, looks.ground_light.x));
}

// What a strength leaves of a light at a place `open` (1 all of it): past 100 % that many times as much is taken,
// never past black.
fn taken(open: f32, strength: f32) -> f32 {
    return max(1.0 - strength * (1.0 - open), 0.0);
}

// How much of the pixel's light the grounding leaves (1 all of it): the ambient's share by the grounding's strength,
// the light's share by its own (the grey view's).
fn ground_left(s: SeenLooks, normal: vec3<f32>) -> f32 {
    var lit = floor(s.lit);
    var base = floor(s.base);
    if LIGHTING {
        let l = pixel_light(s, draws[s.draw]);
        lit = l.lit;
        base = l.base;
    }
    let g = grounded(s, normal);
    let b = dot(base, vec3<f32>(1.0));
    let l = dot(max(lit - base, vec3<f32>(0.0)), vec3<f32>(1.0));
    if b + l <= 0.0 {
        return g.x;
    }
    return (b * g.x + l * g.y) / (b + l);
}

// What a place `open` to the light from all round has with the light its surroundings send back to it once more (the
// walls and floor that hide the light are lit too): Jimenez, Wu, Pesce and Jarabo's fit (2016) for surroundings that
// send back 60 % of their light; open ground stays exactly as it was.
fn bounced(open: f32) -> f32 {
    if open >= 1.0 {
        return 1.0;
    }
    let albedo = 0.6;
    let a = 2.0404 * albedo - 0.3324;
    let b = -4.7951 * albedo + 0.6417;
    let c = 2.7552 * albedo + 0.6903;
    return clamp(max(open, ((a * open + b) * open + c) * open), 0.0, 1.0);
}

// ---- The pixel ----

// How much of the lamp's light the part it sits on takes facing `normal` (`looked`): by how squarely that is the way
// the lamp shines, none on the side away from it.
fn shone_side(normal: vec3<f32>) -> f32 {
    return select(0.0, max(dot(normalize(normal), view.light_direction.xyz), 0.0), dot(normal, normal) > 0.0);
}

// The seen corner as the pixel's colour takes it, with its colour worked at the pixel (`LIGHTING`), its light's share
// taken by the shadow (`SHADOWS`) and its ambient light's share by the grounding (`GROUNDING`): what scene.wgsl's
// pixel stage reads (`colour_of`, `lights_of`) is then the look's.
fn looked(s: SeenLooks) -> Seen {
    return looked_as(s, false);
}

// `looked`, the grounded light's sum worked as HDR's opaque program works it (`as_lit`; `looked_opaque`). As written,
// the card's compiler (Metal's fast math) works the base's share and the light's share of the light a pixel takes in
// an order of its program's own: in HDR's opaque program the lit share reads the base's share (scene.wgsl `lights_of`,
// `seen.base`), so the compiler works that share first, a value of its own with what the two sums share, and lays the
// light's share onto it in one fused step; a program that reads only the light (today's; HDR's with the lit share left
// out; any averaged or added draw's) works it otherwise, and a few pixels of a picture fall on the other side of a half
// float's step (his hospital office, save 22: 80 of them; docs/notes/lit-ground.md). So such a program drawing what
// HDR's opaque program drew holds HDR's order, written out; every other program keeps the sums as written (each the
// benchmark's own way). Only with the grounding: without it the sum has no products and every program works it alike.
fn looked_as(s: SeenLooks, as_lit: bool) -> Seen {
    var seen: Seen;
    seen.order = s.order;
    seen.clip = s.clip;
    seen.place = s.place;
    seen.draw = s.draw;
    seen.depth = s.depth;
    seen.lit = s.lit;
    seen.fog = s.fog;
    seen.base = s.base;
    seen.over_base = s.over_base;
    seen.flat_place = s.flat_place;
    seen.steady = s.steady;
    let draw = draws[s.draw];
    let how = draw.texels.w;
    // (The light's bearer and what he holds keep exactly the game's own light: no light of the looks on him, no
    // shadow of his own light, as the owner asked, Nov 16.)
    let bearer = (look_draws[s.draw].y & BEARER) != 0u;
    if (how != SURFACE && how != CHARACTER) || bearer {
        // (But one thing under the lighting, the owner, Nov 21: "I can see Harry's shoulders glowing from behind...
        // just darken the shoulders without darkening the entire character." The game works the lamp at each part's
        // middle and gives the part a share of it whichever way it faces; the lamp sits on his torso, so his back and
        // shoulders glow as if lit from inside him. The part the lamp sits on takes the lamp's light only on the side
        // the lamp shines to, by how squarely it faces that way; every other part of him is the game's own.)
        if LIGHTING && bearer && how == CHARACTER && light_kind() == 1u && draw.bones.w == 1u && f32(draw.bones.y) == looks.lighting.z {
            let shone = shone_side(s.normal.xyz);
            seen.lit = min(s.lit, s.base) + max(s.lit - s.base, vec3<f32>(0.0)) * shone;
            seen.over_base = s.over_base * shone;
        }
        return seen;
    }
    var lit = kept(s.lit);
    var base = kept(s.base);
    var over = s.over_base;
    if LIGHTING {
        let l = pixel_light(s, draw);
        lit = l.lit;
        base = l.base;
        over = l.over_base;
        smooth_light = true;
    }
    let normal = normalize(select(vec3<f32>(0.0, -1.0, 0.0), s.normal.xyz, dot(s.normal.xyz, s.normal.xyz) > 0.0));
    var reaches = 1.0;
    if SHADOWS {
        if !bearer && light_kind() == 1u && looks.shadow.w > 0.5 && over > 0.0 {
            if BEAM {
                // Only where the shadow can show (half a step of the colour or more), never on a light the game draws
                // as its own layer (a glow); sunk into the fog as the light is.
                let share = looks.shadow.y * beam_share(s, normal) * (1.0 - s.fog.x);
                let light = max(lit - base, vec3<f32>(0.0));
                let shows = max(max(light.r, light.g), light.b) * share >= 0.5 && draw.light.y < 0.5;
                if shows {
                    reaches = 1.0 - share * (1.0 - beam_shadow_at(s.world, normal));
                }
            } else {
                reaches = 1.0 - looks.shadow.y * beam_share(s, normal) * (1.0 - shadow_at(s.world, normal));
            }
        }
    }
    let light = max(lit - base, vec3<f32>(0.0));
    var open = 1.0;
    var open_light = 1.0;
    if GROUNDING {
        // (Only where there is light to take: the ambient's, or a light's at the light's own strength.)
        let ambient = any(base > vec3<f32>(0.0));
        let shone = looks.ground_light.x > 0.0 && any(light > vec3<f32>(0.0));
        if how == SURFACE && !bearer && (ambient || shone) {
            let g = grounded(s, normal);
            open = g.x;
            open_light = g.y;
        }
    }
    // (The per-pixel lighting keeps its own precision: `smooth_light`.)
    if GROUNDING && as_lit {
        // The base's share the grounding leaves worked first, a value of its own, with what its cut and the light's
        // share have in common (the per-pixel light's 1/256, laid on in the same fused step; the smooth base's half
        // step; the whole step's base itself), the light's share laid onto it in one step, as HDR's opaque program
        // works it (`as_lit`).
        let left = held3(base * open);
        if smooth_light {
            seen.base = fma(base, vec3<f32>(open), vec3<f32>(1.0 / 256.0));
            seen.lit = fma(light * reaches, vec3<f32>(open_light), seen.base);
        } else if smooth_base() {
            let under = held3(left - vec3<f32>(0.5));
            seen.lit = max(fma(light * reaches, vec3<f32>(open_light), under), vec3<f32>(0.0)) + vec3<f32>(1.0 / 256.0);
            seen.base = max(under, vec3<f32>(0.0)) + vec3<f32>(1.0 / 256.0);
        } else {
            seen.lit = floor(fma(light * reaches, vec3<f32>(open_light), left)) + vec3<f32>(1.0 / 256.0);
            seen.base = floor(left) + vec3<f32>(1.0 / 256.0);
        }
    } else {
        seen.lit = lit_level(base * open + light * reaches * open_light) + vec3<f32>(1.0 / 256.0);
        seen.base = lit_level(base * open) + vec3<f32>(1.0 / 256.0);
    }
    seen.over_base = over * reaches * open_light;
    return seen;
}

// `held` (scene.wgsl) a channel at a time.
fn held3(v: vec3<f32>) -> vec3<f32> {
    return max(v, vec3<f32>(-3.0e38));
}

// An opaque draw's seen corner (`looked`): as HDR's opaque program takes it, its lit share written (scene.wgsl
// `lights_of`), wherever that share is left out of the program (`HDR_LIT` off: HDR's own where the frame's source has no
// lit area, today's for a picture with HDR in use whose planes nothing reads; gpu::picture `Paths::with_hdr`).
fn looked_opaque(s: SeenLooks) -> Seen {
    return looked_as(s, !HDR_LIT);
}

@fragment
fn fs_opaque_looks(s: SeenLooks) -> Targets {
    in_order_looks(s);
    let seen = looked_opaque(s);
    var out: Targets;
    out.scene = opaque_looks(s, seen);
    out.mark = vec4<f32>(mark_written(seen));
    return out;
}

// `fs_opaque_looks` with no marks picture (scene.wgsl `fs_opaque_unmarked`).
@fragment
fn fs_opaque_looks_unmarked(s: SeenLooks) -> @location(0) vec4<f32> {
    in_order_looks(s);
    return opaque_looks(s, looked_opaque(s));
}

// An opaque pixel's colour under the looks, `seen` the look's (`looked`).
fn opaque_looks(s: SeenLooks, seen: Seen) -> vec4<f32> {
    var scene = colour_of(seen);
    let how = draws[s.draw].texels.w;
    if SHOW_SHADOW && (how == SURFACE || how == CHARACTER) {
        let normal = normalize(select(vec3<f32>(0.0, -1.0, 0.0), s.normal.xyz, dot(s.normal.xyz, s.normal.xyz) > 0.0));
        let v = select(shadow_at(s.world, normal), beam_shadow_at(s.world, normal), BEAM);
        scene = vec4<f32>(vec3<f32>(v) * 200.0 / WHITE, 0.0);
    }
    if SHOW_GROUND && draws[s.draw].texels.w == SURFACE {
        let normal = normalize(select(vec3<f32>(0.0, -1.0, 0.0), s.normal.xyz, dot(s.normal.xyz, s.normal.xyz) > 0.0));
        scene = vec4<f32>(vec3<f32>(ground_left(s, normal)) * 200.0 / WHITE, 0.0);
    }
    return scene;
}

@fragment
fn fs_average_looks(s: SeenLooks) -> @location(0) vec4<f32> {
    let seen = looked(s);
    let c = halved(colour_of(seen).rgb);
    let share = draws[seen.draw].colour.a;
    return vec4<f32>(c * share, share);
}

@fragment
fn fs_blend_looks(s: SeenLooks) -> @location(0) vec4<f32> {
    in_order_looks(s);
    let seen = looked(s);
    let c = colour_of(seen).rgb;
    if draws[seen.draw].texels.z == 4u {
        return vec4<f32>(quarter(c), 0.0);
    }
    return vec4<f32>(c, 0.0);
}

@fragment
fn fs_hold_looks(s: SeenLooks) -> @location(0) vec4<f32> {
    _ = colour_of(looked(s));
    return vec4<f32>(0.0);
}

@fragment
fn fs_hold_white_looks(s: SeenLooks) -> @location(0) vec4<f32> {
    in_order_looks(s);
    _ = colour_of(looked(s));
    return vec4<f32>(1.0);
}

// HDR's (scene.wgsl "HDR") with the looks.

@fragment
fn fs_opaque_hdr_looks(s: SeenLooks) -> LitTargets {
    in_order_looks(s);
    let seen = looked_opaque(s);
    let l = lights_of(seen);
    var out: LitTargets;
    out.scene = l.scene;
    out.mark = vec4<f32>(mark_written(seen));
    out.over = l.over;
    out.layer = l.layer;
    out.lit = l.lit;
    return out;
}

// `fs_opaque_hdr_looks` with no marks picture (scene.wgsl `fs_opaque_unmarked`).
@fragment
fn fs_opaque_hdr_looks_unmarked(s: SeenLooks) -> LitBlended {
    in_order_looks(s);
    let l = lights_of(looked_opaque(s));
    var out: LitBlended;
    out.scene = l.scene;
    out.over = l.over;
    out.layer = l.layer;
    out.lit = l.lit;
    return out;
}

@fragment
fn fs_average_hdr_looks(s: SeenLooks) -> LitBlended {
    let seen = looked(s);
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

@fragment
fn fs_blend_hdr_looks(s: SeenLooks) -> LitBlended {
    in_order_looks(s);
    let seen = looked(s);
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

@fragment
fn fs_hold_hdr_looks(s: SeenLooks) -> LitBlended {
    _ = colour_of(looked(s));
    var out: LitBlended;
    out.scene = vec4<f32>(0.0);
    out.over = vec4<f32>(0.0);
    out.layer = vec4<f32>(0.0);
    out.lit = vec4<f32>(0.0);
    return out;
}

// ---- The shadow map: the scene's casters seen from the light, one face of six at a time ----

struct ShadowFace {
    // x: which face (0 .. 5).
    at: vec4<u32>,
};

@group(3) @binding(10) var<uniform> shadow_face: ShadowFace;

struct SeenFromLight {
    @builtin(position) clip: vec4<f32>,
    @location(0) place: vec2<f32>,
    @location(1) @interpolate(flat) draw: u32,
};

// Whether corner `i` of a draw that casts by its bones (the light's bearer: his arms, never his body) casts.
fn bone_casts(own: vec4<u32>, bone: u32) -> bool {
    if (own.y & BY_BONES) == 0u {
        return true;
    }
    if bone < 32u {
        return (own.z & (1u << bone)) != 0u;
    }
    return bone < 64u && (own.w & (1u << (bone - 32u))) != 0u;
}

// A mesh's corner seen from the light on the shadow map's face: no facing rule (a caster casts by either side); a face
// of a draw that casts by its bones only when every corner's bone casts.
@vertex
fn vs_shadow(corner: Corner, @builtin(instance_index) instance: u32, @builtin(vertex_index) number: u32) -> SeenFromLight {
    let draw = draws[instance];
    let own = look_draws[instance];
    var out: SeenFromLight;
    out.place = corner.place;
    out.draw = instance;
    let f = shadow_face.at.x;
    let p = placed(corner, draw).world - looks.shadow_from.xyz;
    let right = looks.faces[f * 3u].xyz;
    let up = looks.faces[f * 3u + 1u].xyz;
    let ahead = looks.faces[f * 3u + 2u].xyz;
    out.clip = vec4<f32>(dot(p, right), dot(p, up), looks.shadow_from.w, dot(p, ahead));
    var casts = (own.y & CASTS) != 0u && draw.texels.y != 6u;
    if casts && (own.y & (BY_BONES | FRONT_ONLY)) != 0u {
        let face = faces[number];
        let quad = face.w != NO_CORNER;
        for (var k = 0u; k < select(3u, 4u, quad); k = k + 1u) {
            let i = face[k];
            let b = select(draw.bones.y, face_corner_bone(i), draw.bones.z == 1u);
            // His arm (and what he holds) casts where it is before the light (raised, aiming): hanging at his side it
            // is beside the chest the light sits in, which a light worn on the chest never shines back through.
            let s = system_of(face_corner_bone(i), draw);
            let w = apply(s.row0, s.row1, s.row2, face_corner_place(i)) - looks.shadow_from.xyz;
            casts = casts && bone_casts(own, b) && dot(w, view.light_direction.xyz) > BEFORE_THE_LIGHT;
        }
    }
    if !casts {
        out.clip = OFF_SCREEN;
    }
    return out;
}

// A caster's texel: none where the opaque pass draws none (a cut-out texel casts no shadow).
@fragment
fn fs_shadow(seen: SeenFromLight) {
    let draw = draws[seen.draw];
    let texel = texel_at(seen.place, draw);
    if !drawn(draw.texels.y, mark_of(texel.a), texel.rgb) {
        discard;
    }
}

// ---- The beam's depth picture: the casters seen from its eye along its way ----

// A texel cut out casts nothing (made off for a draw whose texels are never cut).
override BEAM_CUTS: bool = true;

struct SeenFromBeam {
    @builtin(position) clip: vec4<f32>,
    @location(0) place: vec2<f32>,
    @location(1) @interpolate(flat) draw: u32,
};

@vertex
fn vs_beam_shadow(corner: Corner, @builtin(instance_index) instance: u32) -> SeenFromBeam {
    let draw = draws[instance];
    let own = look_draws[instance];
    var out: SeenFromBeam;
    out.place = corner.place;
    out.draw = instance;
    // (The picture: the world's casters from the light (0), or the light's bearer from behind him (1).)
    let which = shadow_face.at.x;
    let b = looks.beams[which];
    let p = placed(corner, draw).world - b.eye.xyz;
    let ahead = dot(p, b.ahead.xyz);
    let t = b.ahead.w;
    out.clip = vec4<f32>(dot(p, b.right.xyz), dot(p, b.up.xyz), b.eye.w * t, ahead * t);
    let bearer = (own.y & BEARER) != 0u;
    if (own.y & CASTS) == 0u || draw.texels.y == 6u || bearer != (which == 1u) {
        out.clip = OFF_SCREEN;
    }
    return out;
}

@fragment
fn fs_beam_shadow(seen: SeenFromBeam) {
    if BEAM_CUTS {
        let draw = draws[seen.draw];
        let texel = texel_at(seen.place, draw);
        if !drawn(draw.texels.y, mark_of(texel.a), texel.rgb) {
            discard;
        }
    }
}

// ---- The yardstick's places: each pixel's nearest opaque surface, its place and facing, for the tracing (trace.wgsl
// `cs_reference`) ----

struct GroundPlaces {
    // xyz the place; a: 1 for a surface the grounding darkens.
    @location(0) place: vec4<f32>,
    @location(1) facing: vec4<f32>,
};

@fragment
fn fs_ground_places(s: SeenLooks) -> GroundPlaces {
    let seen = looked_plain(s);
    let draw = draws[seen.draw];
    let limited = draw.texels.w == SURFACE || draw.texels.w == LIT_ITEM || draw.texels.w == FLAT;
    if view.fog_rule.w > 0.0 && seen.depth > view.fog_rule.w && limited {
        discard;
    }
    _ = picked_marked(seen);
    var out: GroundPlaces;
    out.place = vec4<f32>(s.world, select(0.0, 1.0, draw.texels.w == SURFACE));
    out.facing = vec4<f32>(normalize(select(vec3<f32>(0.0, -1.0, 0.0), s.normal.xyz, dot(s.normal.xyz, s.normal.xyz) > 0.0)), 0.0);
    return out;
}

// A light in Version 1's order (scene.wgsl `IN_ORDER`, `in_order`), with the looks: left out where an opaque face there
// is drawn after it.
fn in_order_looks(s: SeenLooks) {
    if IN_ORDER && s.order <= textureLoad(order_picture, vec2<i32>(s.clip.xy), 0).r {
        discard;
    }
}

// The seen corner as it is.
fn looked_plain(s: SeenLooks) -> Seen {
    var seen: Seen;
    seen.order = s.order;
    seen.clip = s.clip;
    seen.place = s.place;
    seen.draw = s.draw;
    seen.depth = s.depth;
    seen.lit = s.lit;
    seen.fog = s.fog;
    seen.base = s.base;
    seen.over_base = s.over_base;
    seen.flat_place = s.flat_place;
    seen.steady = s.steady;
    return seen;
}
