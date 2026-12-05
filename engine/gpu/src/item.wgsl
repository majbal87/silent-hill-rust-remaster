// The item view (rules-track E3; gpu::item_view): the things the game shows in a 3D view of their own (the item picked
// up turning before the camera, the inventory's ring and equipped weapon), drawn with their own camera, lights and
// depth into a picture of their own, laid between the 2D layers by the canvas.
//
// The light is the game's: the ambient light plus each of the thing's own lights from one way, by how squarely the
// surface faces back along it, worked out at each corner on the game's facing and held as the game holds a corner's
// colour (at 255), spread across the shape; times the texel's 5 bits (128 = the texel as it is, held at 255) or, for a
// shape with no picture, alone; laid as Version 1 lays it in Full Color, as the scene's (scene.wgsl `laid`): a shape
// the game dithers 4 lower, one it does not at its 5 bits, an averaged one 4 lower again and a quarter-added one 12.
// The picture holds the game's whole values over its white (248 is 1), as the scene's.
//
// The picture holds the colour already weighted by how much of the pixel it covers (premultiplied): solid texels cover
// it all, an averaged see-through texel half, an added or subtracted one none (a subtracted one's colour taken off).

struct View {
    // World (the view's own space) to the camera: three rows of (turn | move).
    row0: vec4<f32>,
    row1: vec4<f32>,
    row2: vec4<f32>,
    // x, y: the lens (clip x = x * lens.x, clip y = -y * lens.y); z: the near plane.
    lens: vec4<f32>,
    // x: the ambient light (1 = the picture as it is); the jitter (gpu::picture): y the share of the console's dot laid
    // over Full Color (0: none), z its colour, w the console's dots to a pixel down; `jitter_from`: xy where they start,
    // z how many times more go to a pixel across (the game's grid is 320 x 224 on the 4:3), w above 2.5 in the
    // original's own colours and dither (Color Look Original Dither: the whole of the console's dot, the console's own
    // quarter).
    ambient: vec4<f32>,
    jitter_from: vec4<f32>,
    // Where the jitter's dots sit (gpu::picture `Dots`; scene.wgsl's): x 2 a dot on each of the drawn picture's pixels, y
    // of them to a pixel; else on the game's pixels (the dots whole are the scene's alone: here as on the game's pixels).
    // w: Fine Jitter's step (scene.wgsl `fine_jittered`; 0: today's jitter).
    jitter_dots: vec4<f32>,
    // Steady 3D (gpu::picture `steady_numbers`; scene.wgsl `steady`): xy the game's pixels across half the view (0: it
    // does not act), z the jobs (the things shown are still things: 1 corners on whole pixels, 2 textures flat).
    steady: vec4<f32>,
};

struct Record {
    // Model to the view's space: three rows of (turn and size | move).
    world0: vec4<f32>,
    world1: vec4<f32>,
    world2: vec4<f32>,
    // x: the picture's layer; y: which texels (0 every one not clear, 1 solid, 2 see-through); z: the blend (0 opaque,
    // 1 add, 2 subtract, 3 average, 4 add a quarter); w: 1 when it has a picture, plus 2 when the game dithers it.
    info: vec4<u32>,
    // x: its first light in `lights`; y: how many.
    lit: vec4<u32>,
};

struct Light {
    // xyz: the way it travels (one long); w unused.
    direction: vec4<f32>,
    colour: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> records: array<Record>;
@group(0) @binding(2) var<storage, read> lights: array<Light>;
@group(1) @binding(0) var picture: texture_2d_array<f32>;

struct Corner {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) place: vec2<f32>,
    @location(3) shade: vec4<f32>,
};

struct Seen {
    @builtin(position) clip: vec4<f32>,
    @location(0) place: vec2<f32>,
    // The corner's colour (the game's colour values, 0 .. 255 a channel), spread across the shape.
    @location(1) corner: vec3<f32>,
    @location(2) @interpolate(flat) record: u32,
    // The texture's place spread flat on the screen (Steady 3D's, the console's).
    @location(3) @interpolate(linear) flat_place: vec2<f32>,
};

// Steady 3D's jobs now (scene.wgsl `STEADY_SNAPPED`, `STEADY_FLAT`).
fn item_jobs() -> u32 {
    return select(0u, u32(view.steady.z + 0.5), view.steady.x > 0.0);
}

// A clip place's x and y on the nearest pixel centre of the game's screen (scene.wgsl `snapped`).
fn item_snapped(xy: vec2<f32>, w: f32) -> vec2<f32> {
    if w <= 0.0 {
        return xy;
    }
    let half = view.steady.xy;
    return ((floor((xy / w + vec2<f32>(1.0)) * half) + vec2<f32>(0.5)) / half - vec2<f32>(1.0)) * w;
}

// A facing turned into the view's space by the record's turn (its size taken off).
fn turned(r: Record, n: vec3<f32>) -> vec3<f32> {
    let t = vec3<f32>(dot(r.world0.xyz, n), dot(r.world1.xyz, n), dot(r.world2.xyz, n));
    let l = length(t);
    return select(vec3<f32>(0.0), t / l, l > 1e-8);
}

// The light at a surface facing `n` (one long; none: the ambient light alone), per channel.
fn light_at(r: Record, n: vec3<f32>) -> vec3<f32> {
    var c = vec3<f32>(view.ambient.x);
    for (var k = 0u; k < r.lit.y; k = k + 1u) {
        let l = lights[r.lit.x + k];
        c = c + l.colour.rgb * max(dot(n, -l.direction.xyz), 0.0);
    }
    return c;
}

// A place of the record's mesh in the camera's space.
fn in_view(r: Record, position: vec3<f32>) -> vec3<f32> {
    let p = vec4<f32>(position, 1.0);
    let w = vec4<f32>(dot(r.world0, p), dot(r.world1, p), dot(r.world2, p), 1.0);
    return vec3<f32>(dot(view.row0, w), dot(view.row1, w), dot(view.row2, w));
}

@vertex
fn vs_item(corner: Corner, @builtin(instance_index) record: u32, @builtin(vertex_index) number: u32) -> Seen {
    let r = records[record];
    let v = in_view(r, corner.position);
    var out: Seen;
    out.clip = vec4<f32>(v.x * view.lens.x, -v.y * view.lens.y, view.lens.z, v.z);
    // Off the screen when its face is not drawn by the original's facing rule (facing.wgsl).
    let snaps = (item_jobs() & 1u) != 0u;
    let face = faces[number];
    let quad = face.w != NO_CORNER;
    var at: array<vec3<f32>, 4>;
    var p: array<vec3<f32>, 4>;
    var own = 0u;
    for (var k = 0u; k < select(3u, 4u, quad); k = k + 1u) {
        at[k] = in_view(r, face_corner_place(face[k]));
        p[k] = vec3<f32>(at[k].x * view.lens.x, -at[k].y * view.lens.y, at[k].z);
        if snaps {
            p[k] = vec3<f32>(item_snapped(p[k].xy, p[k].z), p[k].z);
        }
        if face[k] == number {
            own = k;
        }
    }
    // Steady 3D: on its whole pixel when snapped (the facing tested on the corners so placed), at the depth its face's
    // plane has there (scene.wgsl `steadied`: the depth would otherwise tilt across the face by its slope times the move).
    if snaps {
        let xy = item_snapped(out.clip.xy, out.clip.w);
        let w = out.clip.w;
        let t = select(vec3<u32>(0u, 1u, 2u), vec3<u32>(2u, 1u, 3u), own == 3u);
        let n = cross(at[t.y] - at[t.x], at[t.z] - at[t.x]);
        let a = dot(n, vec3<f32>(out.clip.x / (w * view.lens.x), -out.clip.y / (w * view.lens.y), 1.0));
        let b = dot(n, vec3<f32>(xy.x / (w * view.lens.x), -xy.y / (w * view.lens.y), 1.0));
        out.clip = vec4<f32>(xy, out.clip.zw);
        if w >= view.lens.z && a * b > 0.0 {
            out.clip.z = view.lens.z * w / (w * a / b);
        }
    }
    if !face_drawn(p, quad) {
        out.clip = OFF_SCREEN;
    }
    // (Snapped, a hair over its whole texel: scene.wgsl `steadied`.)
    let hair = select(0.0, 1.0 / 256.0, snaps);
    out.place = corner.place + vec2<f32>(hair);
    out.flat_place = corner.place + vec2<f32>(hair);
    out.record = record;
    // The corner's colour as the game makes it: its shade times the light, in whole steps, held at 255.
    let shade = floor(corner.shade.rgb * 255.0 + 0.5);
    out.corner = min(floor(shade * light_at(r, turned(r, corner.normal))), vec3<f32>(255.0));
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


// The jitter (gpu::picture; scene.wgsl `jittered`): a write the game dithers, `v` (whole, 0 .. 255), its Full Color
// value `full` moved by a share of the console's own dither of it at `at` (its 4x4 dot at the game's own pixel, cut to
// the 5-bit step), the difference moved toward its grey by the colour.
fn jittered(v: vec3<f32>, full: vec3<f32>, at: vec2<f32>) -> vec3<f32> {
    var g = vec2<i32>(floor((at - view.jitter_from.xy) * view.ambient.w * vec2<f32>(view.jitter_from.z, 1.0)));
    if view.jitter_dots.x > 1.5 {
        g = vec2<i32>(floor((at - view.jitter_from.xy) * view.jitter_dots.y));
    }
    if view.jitter_dots.w > 0.0 {
        // Fine Jitter (scene.wgsl `fine_jittered`): Full Color's value cut to the finer step by the same dot. The item
        // view's values are whole, so it stays whole.
        let s = view.jitter_dots.w;
        let cut = clamp(floor((full + vec3<f32>((console_dot(g) + 4.5) * s / 8.0)) / s) * s, vec3<f32>(0.0), vec3<f32>(248.0));
        let fine = cut - full;
        let fine_grey = dot(fine, vec3<f32>(0.299, 0.587, 0.114));
        return clamp(round(full + view.ambient.y * (fine + (1.0 - view.ambient.z) * (vec3<f32>(fine_grey) - fine))), vec3<f32>(0.0), vec3<f32>(248.0));
    }
    let console = clamp(floor((v + vec3<f32>(console_dot(g))) / 8.0), vec3<f32>(0.0), vec3<f32>(31.0)) * 8.0;
    let dot_of = console - full;
    let grey = dot(dot_of, vec3<f32>(0.299, 0.587, 0.114));
    let moved = dot_of + (1.0 - view.ambient.z) * (vec3<f32>(grey) - dot_of);
    return clamp(round(full + view.ambient.y * moved), vec3<f32>(0.0), vec3<f32>(248.0));
}

@fragment
fn fs_item(seen: Seen) -> @location(0) vec4<f32> {
    let r = records[seen.record];
    let size = vec2<i32>(textureDimensions(picture));
    let place = select(seen.place, seen.flat_place, (item_jobs() & 2u) != 0u);
    let at = clamp(vec2<i32>(floor(place)), vec2<i32>(0), size - vec2<i32>(1));
    let texel = textureLoad(picture, at, i32(r.info.x), 0);
    let mark = mark_of(texel.a);
    var keep = mark != 0u;
    if r.info.y == 1u {
        keep = mark == 2u;
    } else if r.info.y == 2u {
        keep = mark == 1u;
    }
    if !keep {
        discard;
    }
    // The corner's colour times the texel's 5 bits (128 = as it is, held at 255), or the corner's colour alone.
    var v = floor(seen.corner + 0.5);
    if (r.info.w & 1u) != 0u {
        let t = floor(floor(texel.rgb * 255.0 + 0.5) / 8.0) * 8.0;
        v = min(floor(t * v / 128.0), vec3<f32>(255.0));
    }
    // One write, Version 1's Full Color (scene.wgsl `laid`), and what a blend's half or quarter loses.
    let own = floor(v / 8.0) * 8.0;
    let shaded = min(max(v - vec3<f32>(4.0), vec3<f32>(0.0)), vec3<f32>(248.0));
    var whole = select(own, shaded, (r.info.w & 2u) != 0u);
    if (r.info.w & 2u) != 0u && view.ambient.y > 0.0 {
        whole = jittered(v, shaded, seen.clip.xy);
    }
    if r.info.z == 3u {
        whole = max(whole - vec3<f32>(4.0), vec3<f32>(0.0));
    } else if r.info.z == 4u {
        // (Its quarter, the fraction dropped, times the 4 the weighting below takes; in the original's own colours the
        // console's quarter of its 5-bit step.)
        whole = select(floor(max(whole - vec3<f32>(12.0), vec3<f32>(0.0)) / 4.0) * 4.0, floor(whole / 32.0) * 32.0, view.jitter_from.w > 2.5);
    }
    let c = whole / 248.0;
    // Weighted by how much of the pixel it covers: solid all; averaged half; added (a quarter added) none.
    switch r.info.z {
        case 1u: {
            return vec4<f32>(c, 0.0);
        }
        case 2u: {
            return vec4<f32>(c, 0.0);
        }
        case 3u: {
            return vec4<f32>(c * 0.5, 0.5);
        }
        case 4u: {
            return vec4<f32>(c * 0.25, 0.0);
        }
        default: {
            return vec4<f32>(c, 1.0);
        }
    }
}
