// The grounding traced against the real shapes (gpu::ground; engine::looks): rays from a place out over its side, each
// followed through a tree of boxes round the shapes' triangles (`Tree` in ground.rs) to the first it meets.
//
// How open a place is, two numbers (1 open):
// - contact: every ray that meets a shape within the reach takes away more the nearer it meets it ((1 - t / reach)
//   squared), over all the rays: where walls meet floors, in corners, under props.
// - sky: of the rays going up, those that meet a shape within the sky's reach, the nearer the more (1 - t / reach):
//   under an awning, a car, a porch, along a wall's foot in a narrow way. A place no ray goes up from (a ceiling) is
//   open. On a face whose chart says so (the bus's roof, the owner's word) it fades as the face looks down (`cs_bake`).
// Open ground (no shape within the reach over it) is exactly 1 in both.
// And whether the place lies within a shape (the bake, `closed_in`): nearly every ray (`WITHIN`) meets a face from
// behind first, near enough that the place is nearly dark, so no way out of it is open: under a model resting on it, a
// paper lying on the floor, a model's face sunk in another.
// Such a place is never seen; the bake leaves it out of its texel (`cs_bake`), or gives a texel all within its seen
// neighbours' value (ground/objects.rs `seen_spread`), so the atlas read between texels at a model's foot reads what is
// seen there. The still models' bake also looks along a room face for a way out (`way_out`): under a thing lying a
// little above it, higher than the rays start (a save notebook's frame 1.2 cm over its table), the slot under its edge
// is one, and the place is seen through it, dark, as the yardstick traces it; it is kept. A triangle's lit side (its first row's w: 1 the side its edges' cross points to, -1 the other, 0 not
// known) is its face's corners'.
//
// The rays are spread evenly over the side by the cosine of their angle (the light from all round lights a surface by
// how squarely it comes), a sunflower's spiral turned by a number of the place's own so neighbours do not share their
// gaps.

struct Trace {
    // x: the contact's reach, y: the sky's reach (metres), z: the first job of this dispatch, w: how many jobs.
    reach: vec4<f32>,
    // x, y: the picture's size (the reference); z: rays a place; w: 1 when the bake keeps a place closed in that has a
    // way out along its face (`way_out`: the room faces a still model darkens).
    size: vec4<u32>,
};

@group(0) @binding(0) var<storage, read> nodes: array<vec4<u32>>;
@group(0) @binding(1) var<storage, read> triangles: array<vec4<f32>>;
@group(0) @binding(2) var<uniform> trace: Trace;

// The share of a place's rays that meet a face from behind for it to lie within a shape (a few let through where
// triangles meet).
const WITHIN: f32 = 0.9;

// The nearest of the shapes' triangles a ray from `o` along `d` meets, before `most` (`most` when none), and the side
// it meets it from (1 its lit side, -1 behind, 0 none or not known).
fn nearest(o: vec3<f32>, d: vec3<f32>, most: f32) -> vec2<f32> {
    let inv = vec3<f32>(
        select(1e30, 1.0 / d.x, abs(d.x) > 1e-9),
        select(1e30, 1.0 / d.y, abs(d.y) > 1e-9),
        select(1e30, 1.0 / d.z, abs(d.z) > 1e-9),
    );
    var best = most;
    var side = 0.0;
    var stack: array<u32, 64>;
    var top = 1u;
    stack[0] = 0u;
    // (A bound on the nodes visited, so no ray runs on.)
    var visits = 0u;
    loop {
        if top == 0u || visits > 100000u {
            break;
        }
        visits += 1u;
        top -= 1u;
        let n = stack[top];
        let lo = nodes[n * 2u];
        let hi = nodes[n * 2u + 1u];
        let t0 = (bitcast<vec3<f32>>(lo.xyz) - o) * inv;
        let t1 = (bitcast<vec3<f32>>(hi.xyz) - o) * inv;
        let near = max(max(min(t0.x, t1.x), min(t0.y, t1.y)), min(t0.z, t1.z));
        let far = min(min(max(t0.x, t1.x), max(t0.y, t1.y)), max(t0.z, t1.z));
        if far < max(near, 0.0) || near > best {
            continue;
        }
        let first = lo.w;
        let count = hi.w;
        if count == 0u {
            if top + 2u <= 64u {
                stack[top] = first;
                stack[top + 1u] = first + 1u;
                top += 2u;
            }
            continue;
        }
        for (var i = first; i < first + count; i = i + 1u) {
            let a = triangles[i * 3u].xyz;
            let e1 = triangles[i * 3u + 1u].xyz;
            let e2 = triangles[i * 3u + 2u].xyz;
            let p = cross(d, e2);
            let det = dot(e1, p);
            if abs(det) < 1e-12 {
                continue;
            }
            let k = 1.0 / det;
            let s = o - a;
            let u = dot(s, p) * k;
            if u < 0.0 || u > 1.0 {
                continue;
            }
            let q = cross(s, e1);
            let v = dot(d, q) * k;
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let t = dot(e2, q) * k;
            if t > 0.0 && t < best {
                best = t;
                side = triangles[i * 3u].w * sign(det);
            }
        }
    }
    return vec2<f32>(best, side);
}

// A whole number mixed into one that looks random (the same for the same number every time).
fn mixed(i: u32) -> u32 {
    var x = i * 747796405u + 2891336453u;
    x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
    return (x >> 22u) ^ x;
}

// Rays `first`, `first + step`, ... (`count` of them) of a spread of `step * count` from place `p` facing `n` (one
// long), turned by `seed`: the contact they take (hidden), how many rise and how much of those is covered, and how
// many meet a face from behind first.
fn rays_from(p: vec3<f32>, n: vec3<f32>, seed: u32, first: u32, step: u32, count: u32) -> vec4<f32> {
    let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.9);
    let a = normalize(cross(up, n));
    let b = cross(n, a);
    let turn = f32(mixed(seed) & 0xffffu) / 65536.0 * 6.28318531;
    let start = p + n * 0.01;
    let reach = trace.reach.x;
    let sky_reach = trace.reach.y;
    let rays = step * count;
    var hidden = 0.0;
    var rising = 0.0;
    var covered = 0.0;
    var behind = 0u;
    for (var j = 0u; j < count; j = j + 1u) {
        let i = first + j * step;
        let r = sqrt((f32(i) + 0.5) / f32(rays));
        let angle = f32(i) * 2.39996323 + turn;
        let x = r * cos(angle);
        let y = r * sin(angle);
        let d = normalize(a * x + b * y + n * sqrt(max(1.0 - r * r, 0.0)));
        let met = nearest(start, d, max(reach, sky_reach));
        let t = met.x;
        behind += u32(met.y < 0.0);
        if t < reach {
            let k = 1.0 - t / reach;
            hidden += k * k;
        }
        // (The world's up is -y.)
        if d.y < -0.05 {
            rising += 1.0;
            if t < sky_reach {
                covered += 1.0 - t / sky_reach;
            }
        }
    }
    return vec4<f32>(hidden, rising, covered, f32(behind));
}

// Whether the place `rays` rays (`rays_from`) went out from lies within a shape: the shape closes it in, nearly every
// ray meeting one of its faces from behind first, and near enough that the place is nearly dark (its contact taken by
// nearly as much). A place under a paper, under a model resting on it, in a face sunk in another. (A place the backs
// of faces far off look down on, as in a room the game leaves open toward its camera, is seen: the camera stands
// between.)
fn closed_in(g: vec4<f32>, rays: u32) -> bool {
    return g.w >= WITHIN * f32(rays) && g.x >= WITHIN * f32(rays);
}

// The rays a place sends along its face looking for a way out (`way_out`), evenly round it.
const ALONG: u32 = 16u;
// How far they rise from the face (a twentieth: 3 degrees, about as low as the spread's lowest ray).
const ALONG_RISE: f32 = 0.05;

// Whether a way out of place `p` facing `n` (one long) is open along its face: one of `ALONG` rays from its start
// (`rays_from`'s) skimming the face meets no face from behind first. Within a shape every one meets the shape; under a
// thing lying a little above the face, the cosine spread's rays that leave through the slot at its edge are too few
// to tell, these find it.
fn way_out(p: vec3<f32>, n: vec3<f32>) -> bool {
    let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.9);
    let a = normalize(cross(up, n));
    let b = cross(n, a);
    let start = p + n * 0.01;
    for (var i = 0u; i < ALONG; i = i + 1u) {
        let angle = f32(i) * 6.28318531 / f32(ALONG);
        let d = normalize(a * cos(angle) + b * sin(angle) + n * ALONG_RISE);
        if nearest(start, d, trace.reach.x).y >= 0.0 {
            return true;
        }
    }
    return false;
}

// How open place `p` facing `n` (one long) is: contact and sky (`Trace`), by `rays` rays turned by `seed`; and 1 when
// it lies within a shape (0 not).
fn openness(p: vec3<f32>, n: vec3<f32>, seed: u32, rays: u32) -> vec3<f32> {
    let g = rays_from(p, n, seed, 0u, 1u, rays);
    let contact = 1.0 - g.x / f32(rays);
    let sky = select(1.0, 1.0 - g.z / g.y, g.y > 0.0);
    return vec3<f32>(contact, sky, select(0.0, 1.0, closed_in(g, rays)));
}

// ---- The bake: every texel of the atlas's charts of a room or a model ----

// Each chart: its face's corners a, b, c, d (a triangle's d unused), its facing (w: 1 for a quad), its place in the
// atlas (x, y of its first texel, its inside's width and height in texels; then its layer, and 1 when the roof over
// it fades as it looks down: ground.rs `mark_fading`), and its corners' own facings a, b, c, d (w: 1 when the texels are
// traced round them, as the game lights them: every bake).
@group(0) @binding(3) var<storage, read> charts: array<vec4<f32>>;
// Each job: its chart, and its texel in the chart (x, then y above 16 bits).
@group(0) @binding(4) var<storage, read> jobs: array<vec2<u32>>;
@group(0) @binding(5) var atlas: texture_storage_2d_array<rgba8unorm, write>;

const CHART_WORDS: u32 = 11u;
// The texels round each chart's inside, so the atlas read between texels at its edge reads its own.
const GUTTER: f32 = 1.0;

// A place on a chart: where it lies in the world, and the facing it is traced round.
struct Place {
    p: vec3<f32>,
    n: vec3<f32>,
}

// Chart `c`'s place at shares (u, v) of its inside, held to the face.
fn chart_place(c: u32, u_in: f32, v_in: f32) -> Place {
    let a = charts[c].xyz;
    let b = charts[c + 1u].xyz;
    let cc = charts[c + 2u].xyz;
    let d = charts[c + 3u].xyz;
    let facing = charts[c + 4u];
    var u = clamp(u_in, 0.0, 1.0);
    var v = clamp(v_in, 0.0, 1.0);
    let quad = facing.w > 0.5;
    var p: vec3<f32>;
    if !quad && u + v > 1.0 {
        let s = u + v;
        u /= s;
        v /= s;
    }
    // The corners' own facings spread over the face as the drawing spreads them (its two triangles), or the face's.
    let na = charts[c + 7u];
    let nb = charts[c + 8u].xyz;
    let nc = charts[c + 9u].xyz;
    let nd = charts[c + 10u].xyz;
    var m: vec3<f32>;
    if u + v <= 1.0 {
        p = a + u * (b - a) + v * (cc - a);
        m = na.xyz + u * (nb - na.xyz) + v * (nc - na.xyz);
    } else {
        p = d + (1.0 - u) * (cc - d) + (1.0 - v) * (b - d);
        m = nd + (1.0 - u) * (nc - nd) + (1.0 - v) * (nb - nd);
    }
    var n = facing.xyz;
    if na.w > 0.5 && dot(m, m) > 1e-12 {
        n = normalize(m);
    }
    return Place(p, n);
}

// Where a texel's rays start, in texels from its middle along each of the chart's two ways: four by four evenly over
// the texel's own area, each held to the face (a gutter texel's on its edge). A line thinner than a texel, where a thin
// thing meets a face, then comes out even along the texels instead of in beads where their middles happen to fall.
const SPREAD = array<f32, 4>(-0.375, -0.125, 0.125, 0.375);
const STARTS: u32 = 16u;

// (Every texel's rays the same way round, so a face's texels agree with their neighbours: no grain. Its rays are
// dealt to its sixteen starts in turn, so together they go the ways one place's would.)
@compute @workgroup_size(64)
fn cs_bake(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= u32(trace.reach.w) {
        return;
    }
    let job = jobs[u32(trace.reach.z) + id.x];
    let c = job.x * CHART_WORDS;
    let rect = charts[c + 5u];
    let at = vec2<i32>(i32(rect.x + f32(job.y & 0xffffu)), i32(rect.y + f32(job.y >> 16u)));
    let layer = i32(charts[c + 6u].x);
    // The texel's middle in texels from the face's inside's first corner (a gutter texel's lies outside it).
    let tx = f32(job.y & 0xffffu) + 0.5 - GUTTER;
    let ty = f32(job.y >> 16u) + 0.5 - GUTTER;
    let each = max(trace.size.z / STARTS, 1u);
    // A start within a shape (with no way out along its face, the still models' bake) is never seen: left out, unless
    // every start is.
    var seen = vec4<f32>(0.0);
    var all = vec4<f32>(0.0);
    var open = 0u;
    for (var k = 0u; k < STARTS; k = k + 1u) {
        let here = chart_place(c, (tx + SPREAD[k & 3u]) / rect.z, (ty + SPREAD[k >> 2u]) / rect.w);
        let g = rays_from(here.p, here.n, 0u, k, STARTS, each);
        all += g;
        if !closed_in(g, each) || (trace.size.w == 1u && way_out(here.p, here.n)) {
            seen += g;
            open += 1u;
        }
    }
    var g = seen;
    var count = open;
    if open == 0u {
        g = all;
        count = STARTS;
    }
    let contact = 1.0 - g.x / f32(count * each);
    var sky = select(1.0, 1.0 - g.z / g.y, g.y > 0.0);
    // A face whose roof over it fades as it looks down (its chart's flag): all of it looking level, none looking
    // straight down, by the facing at the texel's middle (the world's up is -y).
    if charts[c + 6u].y > 0.5 {
        let down = clamp(chart_place(c, tx / rect.z, ty / rect.w).n.y, 0.0, 1.0);
        sky = 1.0 - (1.0 - sky) * (1.0 - down);
    }
    textureStore(atlas, at, layer, vec4<f32>(contact, sky, select(0.0, 1.0, open == 0u), 1.0));
}

// ---- The yardstick: every pixel of the picture traced ----

@group(0) @binding(6) var places: texture_2d<f32>;
@group(0) @binding(7) var facings: texture_2d<f32>;
@group(0) @binding(8) var traced: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn cs_reference(@builtin(global_invocation_id) id: vec3<u32>) {
    let first = u32(trace.reach.z);
    let y = id.y + first;
    if id.x >= trace.size.x || y >= trace.size.y || id.y >= u32(trace.reach.w) {
        return;
    }
    let at = vec2<i32>(i32(id.x), i32(y));
    let w = textureLoad(places, at, 0);
    if w.a < 0.5 {
        textureStore(traced, at, vec4<f32>(1.0, 1.0, 0.0, 0.0));
        return;
    }
    let n = textureLoad(facings, at, 0).xyz;
    let o = openness(w.xyz, normalize(n), id.x * 7919u + y * 104729u, trace.size.z);
    textureStore(traced, at, vec4<f32>(o.xy, 0.0, 1.0));
}
