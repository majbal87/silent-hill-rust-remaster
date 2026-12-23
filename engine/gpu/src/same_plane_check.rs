// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The standing check of faces lying in one plane (docs/notes/worm-floor-seam.md; run: `sh tools/same-plane-check.sh`).
//!
//! Two faces lying in one plane have the same depth to within the card's rounding, so which one is seen is decided by
//! the order the renderer gives them (a stack's step each, `scene.wgsl` `STACK_STEP`): each face's stack in its mesh
//! (`Mesh::stacks`) and its unit's move over other things' faces (renderer.rs `InPlane`: `flats_laid`, `meet`, `raise`).
//! The game's own order for them: the farther layer first (a part's `behind`); of one place, the thing handed over
//! first on top; within a mesh, its stacks (the converter's, by the same rule). This walks every map's rooms (each
//! chunk's mesh at its grid place, from the prepared data), works out the order the renderer gives their faces with
//! its own functions, and lists every two overlapping faces in one plane where that order differs from the game's:
//! a tie (the two fight pixel by pixel, flipping as the camera moves) or the wrong one on top (the game's top face
//! hidden). It fails if any is found.
//!
//! A quad folded flat on itself (docs/notes/coplanar-faces.md, "A face folded flat on itself") is seen from both sides, so
//! it is held against the faces turned either way; that its own second half is drawn over its first is a check of its own,
//! over every mesh there is (rooms, objects, characters, items): `every_folded_quad_shows_its_second_half`.
//!
//! What it covers: the rooms' own faces (the chunks' models placed in them), within one room and between rooms. What it
//! does not: things the game's code places while playing (the map's objects, pick-ups, characters, effects), faces
//! that only nearly share a plane (more than `IN_PLANE` apart: the depth buffer orders those by itself), and every
//! other kind of picture fault (a wrong texture, colour or light, a missing face).
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use engine::assets::Mesh;
use engine::scene::Transform;

use super::{EFFECT_BEHIND, Order, PlacedFlat, WorldFlat, cells_near, meet, raise};
use crate::resources::{IN_PLANE, Patch, SAME_WAY, faces_of, flats_laid, plane_key, stack_words, triangles_overlap};

/// The game's chunk: a room's mesh is placed this many metres per grid step (game/src/map/chunks.rs `chunk_world`).
const CHUNK_METRES: f32 = 40.0;

/// A room's face in the world: its room (its place in the hand-over), its corners, plane and box, its place in the
/// game's order, its stack in its mesh and the depth steps it is drawn nearer (its stack and its unit's move). A folded
/// quad's halves are here twice, the second time turned round (`turned`): the faces they are seen among from behind.
#[derive(Clone, Copy)]
struct Face {
    room: usize,
    p: [[f64; 3]; 3],
    normal: [f64; 3],
    offset: f64,
    bounds: [f64; 6],
    behind: u8,
    stack: u8,
    steps: u32,
    /// Its unit among all the rooms' (`InPlane`'s), if its corners name one.
    unit: Option<usize>,
    /// Its corners in its room's mesh and its material there (for its texels: `seen`).
    corners: [u32; 3],
    material: u32,
    /// Its quad (that one's first place in its mesh's indices), and whether it is a folded quad's half turned round.
    quad: usize,
    turned: bool,
}

/// The four corners of a mesh's quads (each quad's first place in `Mesh::indices`), as the converter writes them: two
/// triangles one after the other, 0-1-2 then 2-1-3.
fn quads_of(m: &Mesh) -> Vec<(usize, [u32; 4])> {
    let mut out = Vec::new();
    for part in &m.parts {
        let (mut t, end) = (part.first as usize, (part.first as usize + part.count as usize).min(m.indices.len()));
        while t + 3 <= end {
            match m.indices.get(t..t + 6) {
                Some(&[a, b, c, d, e, f]) if t + 6 <= end && d == c && e == b => {
                    out.push((t, [a, b, c, f]));
                    t += 6;
                }
                _ => t += 3,
            }
        }
    }
    out
}

/// Whether a quad's two halves lie on each other (worked out here, not asked of the rule): on one side of the edge they
/// share, and where the shorter of them ends no farther from the other's plane than faces of one plane are (`IN_PLANE`).
fn lies_on_itself(p: [[f64; 3]; 4]) -> bool {
    let sub = |a: [f64; 3], b: [f64; 3]| -> [f64; 3] { std::array::from_fn(|k| a[k] - b[k]) };
    let dot = |a: [f64; 3], b: [f64; 3]| -> f64 { (0..3).map(|k| a[k] * b[k]).sum() };
    let edge = sub(p[2], p[1]);
    let long = dot(edge, edge);
    if long < 1e-18 {
        return false;
    }
    // Each far corner's way off the shared edge.
    let off = |q: [f64; 3]| -> [f64; 3] {
        let v = sub(q, p[1]);
        let along = dot(v, edge) / long;
        std::array::from_fn(|k| v[k] - edge[k] * along)
    };
    let (a, b) = (off(p[0]), off(p[3]));
    let (wide_a, wide_b) = (dot(a, a).sqrt(), dot(b, b).sqrt());
    if wide_a < 1e-9 || wide_b < 1e-9 {
        return false;
    }
    let cos = dot(a, b) / (wide_a * wide_b);
    cos > 0.0 && (1.0 - cos * cos).max(0.0).sqrt() * wide_a.min(wide_b) <= f64::from(IN_PLANE)
}

/// Every quad of every mesh whose two halves lie on each other: the second (its fourth corner's) is drawn over the
/// first, as the original draws them, and under a face a whole step nearer; all four corners move together. A bent one
/// (its corners on several bones) keeps no plane as it moves and is only counted.
#[test]
#[ignore = "reads the prepared data: sh tools/same-plane-check.sh"]
fn every_folded_quad_shows_its_second_half() {
    let data = PathBuf::from(std::env::var("SH_RECORDS").expect("SH_RECORDS: the prepared data folder (its meshes/)"));
    let mut names: Vec<String> = std::fs::read_dir(data.join("meshes")).expect("the prepared data's meshes").filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".rec").map(str::to_string)).collect();
    names.sort();
    let (mut folded, mut bent, mut wrong): (BTreeMap<&str, (usize, usize)>, usize, Vec<String>) = Default::default();
    let (mut highest, mut on_a_surface) = (0u8, 0usize);
    let (mut took, mut most) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
    for name in &names {
        let Ok(m) = engine::named::read_record::<Mesh>(&data, name) else { continue };
        let (drawn, source, faces) = faces_of(&m, m.positions.len() / 3);
        let (flats, sheet_of, _, restacked) = flats_laid(&m);
        // (Half steps in eight bits: `stack_words` holds a stack at 127.)
        let tallest = m.stacks.iter().copied().chain(restacked.iter().map(|r| r.stack)).max().unwrap_or(0);
        highest = highest.max(tallest);
        let started = std::time::Instant::now();
        let words = stack_words(&m, &drawn, &source, &faces, &sheet_of, &restacked);
        let this = started.elapsed();
        (took, most) = (took + this, most.max(this));
        let at = |i: u32| -> [f64; 3] { std::array::from_fn(|a| f64::from(m.positions[i as usize * 3 + a])) };
        let mut here = 0;
        for (t, c) in quads_of(&m) {
            if !lies_on_itself(c.map(at)) {
                continue;
            }
            let bone = |i: u32| m.bones.get(i as usize).copied().unwrap_or(0);
            if c.iter().any(|&i| bone(i) != bone(c[0])) {
                bent += 1;
                continue;
            }
            here += 1;
            let unit = words[drawn[t] as usize] >> 8;
            on_a_surface += usize::from(flats.iter().flat_map(|f| &f.laid).any(|l| l.sheet + 1 == unit));
            let w = [drawn[t], drawn[t + 1], drawn[t + 2], drawn[t + 5]].map(|i| words[i as usize]);
            let steps = w.map(|w| w & 0xFF);
            if w.iter().any(|x| x >> 8 != w[0] >> 8) || steps[..3] != [steps[0]; 3] || steps[0] % 2 != 0 || steps[3] != steps[0] + 1 {
                wrong.push(format!("{name}, the quad at triangle {}: its corners' half steps {steps:?}, sheets {:?}", t / 3, w.map(|w| w >> 8)));
            }
        }
        if here > 0 {
            let kind = if name.starts_with("CHARA") { "characters" } else if name.starts_with("ITEM") { "items" } else if name.contains('.') { "objects" } else { "rooms" };
            let e = folded.entry(kind).or_default();
            *e = (e.0 + here, e.1 + 1);
        }
    }
    println!("{} meshes; quads folded flat on themselves (how many, in how many meshes): {folded:?}; bent across bones, left to depth: {bent}; of them laid on a surface: {on_a_surface}; the highest stack {highest}; working out every corner's steps {:.1} ms for all of them, {:.2} ms at most for one", names.len(), took.as_secs_f64() * 1e3, most.as_secs_f64() * 1e3);
    for w in &wrong {
        println!("{w}");
    }
    assert!(highest < 128, "a stack of {highest}: too high for a corner's half steps (`stack_words`)");
    assert!(!folded.is_empty(), "no folded quad found: the check sees nothing");
    assert!(wrong.is_empty(), "{} folded quads whose second half is not drawn over their first", wrong.len());
}

#[test]
#[ignore = "reads the prepared data: sh tools/same-plane-check.sh"]
fn every_two_faces_in_one_plane_are_drawn_in_the_games_order() {
    let data = PathBuf::from(std::env::var("SH_RECORDS").expect("SH_RECORDS: the prepared data folder (its meshes/)"));
    // The rooms: every chunk mesh (its map's tag and two hexadecimal numbers, x then z), by map.
    let mut maps: BTreeMap<String, Vec<(i32, i32, String)>> = BTreeMap::new();
    for e in std::fs::read_dir(data.join("meshes")).expect("the prepared data's meshes") {
        let name = e.expect("a file").file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".rec") else { continue };
        if stem.contains('.') || stem.len() < 5 {
            continue;
        }
        let (tag, grid) = stem.split_at(stem.len() - 4);
        let (Ok(x), Ok(z)) = (u8::from_str_radix(&grid[0..2], 16), u8::from_str_radix(&grid[2..4], 16)) else { continue };
        if tag.is_empty() || !tag.bytes().all(|c| c.is_ascii_uppercase() || c == b'_') {
            continue;
        }
        maps.entry(tag.to_string()).or_default().push((x as i8 as i32, z as i8 as i32, stem.to_string()));
    }
    assert!(!maps.is_empty(), "no rooms in {}", data.display());
    let mut found: Found = BTreeMap::new();
    let mut pictures: HashMap<String, Option<engine::assets::Picture>> = HashMap::new();
    let (mut rooms_seen, mut pairs_seen) = (0usize, 0usize);
    for (tag, list) in &mut maps {
        list.sort();
        let rooms: Vec<(String, Mesh, Transform)> = list
            .iter()
            .filter_map(|(x, z, name)| {
                let mesh = engine::named::read_record::<Mesh>(&data, name).ok()?;
                Some((name.clone(), mesh, Transform { translation: [*x as f32 * CHUNK_METRES, 0.0, *z as f32 * CHUNK_METRES], ..Transform::IDENTITY }))
            })
            .collect();
        rooms_seen += rooms.len();
        // The renderer's order among the rooms' faces in one plane, as `InPlane` works out the rooms' part.
        let flats: Vec<_> = rooms.iter().map(|(_, m, _)| flats_laid(m)).collect();
        let mut firsts = Vec::with_capacity(rooms.len());
        let mut units = 0usize;
        for (_, _, count, _) in &flats {
            firsts.push(units);
            units += *count as usize;
        }
        let mut placed: Vec<(usize, usize, PlacedFlat)> = Vec::new();
        for (r, (_, _, world)) in rooms.iter().enumerate() {
            for f in &flats[r].0 {
                placed.push((r, firsts[r], PlacedFlat::of(f, world)));
            }
        }
        // Each unit's plane (the placed plane its patch is in).
        let mut plane_of: HashMap<usize, (usize, usize)> = HashMap::new();
        for (i, (_, first, f)) in placed.iter().enumerate() {
            for (n, (patch, _)) in f.patches.iter().enumerate() {
                plane_of.insert(first + patch.sheet as usize, (i, n));
            }
        }
        let mut cells: HashMap<[i32; 4], Vec<usize>> = HashMap::new();
        for (i, (_, _, f)) in placed.iter().enumerate() {
            cells.entry(plane_key(f.normal, f.offset)).or_default().push(i);
        }
        let (mut boxes, mut over): ([Vec<(usize, [f32; 6])>; 2], Vec<Order>) = Default::default();
        for (i, (r, first, f)) in placed.iter().enumerate() {
            let a = WorldFlat { handed: *r, first: *first, flat: f };
            for cell in cells_near(f.normal, f.offset) {
                for &j in cells.get(&cell).map_or(&[][..], |v| v.as_slice()) {
                    let (s, first, g) = &placed[j];
                    if j > i && s != r {
                        meet(&a, &WorldFlat { handed: *s, first: *first, flat: g }, &mut boxes, &mut over);
                    }
                }
            }
        }
        let raised = raise(units, &mut over);
        let ordered: std::collections::HashSet<(usize, usize)> = over.iter().map(|o| (o.0, o.1)).collect();
        // Why two units' planes did not meet (`meet`'s tests, in its order).
        let why_apart = |t: usize, u: usize| -> &'static str {
            let (Some(&(i, pi)), Some(&(j, pj))) = (plane_of.get(&t), plane_of.get(&u)) else { return "a face in no plane" };
            let (a, b) = (&placed[i].2, &placed[j].2);
            let way = a.normal[0] * b.normal[0] + a.normal[1] * b.normal[1] + a.normal[2] * b.normal[2];
            if way < SAME_WAY {
                "their planes turned apart"
            } else if (a.offset - b.offset).abs() > IN_PLANE {
                "their planes' offsets more than IN_PLANE apart, though these two faces are within it"
            } else if !cells_near(a.normal, a.offset).contains(&plane_key(b.normal, b.offset)) {
                "their planes in cells not looked up"
            } else if !super::overlap(&a.bounds, &b.bounds) {
                "their planes' boxes only touch"
            } else if !super::overlap(&a.patches()[pi].1.get(), &b.patches()[pj].1.get()) {
                "their patches' boxes only touch"
            } else {
                "met, yet no order"
            }
        };
        // Every face with the depth steps it is drawn at.
        let mut faces: Vec<Face> = Vec::new();
        for (r, (_, m, world)) in rooms.iter().enumerate() {
            let t = world.translation.map(f64::from);
            let at = |i: u32| -> [f64; 3] { std::array::from_fn(|a| f64::from(m.positions.get(i as usize * 3 + a).copied().unwrap_or(0.0)) + t[a]) };
            let bone = |i: u32| m.bones.get(i as usize).copied().unwrap_or(0);
            // The faces the laid rule draws otherwise (resources.rs `flats_laid`): their unit, stack and how far from
            // their own plane they are drawn (their patch's lift, along the way of their corners' turn).
            let restacked: HashMap<usize, (u32, u8)> = flats[r].3.iter().map(|x| (x.first, (x.unit, x.stack))).collect();
            // Its quads folded flat on themselves: both halves with the first one's sheet, as `stack_words` gives them.
            let quads: HashMap<usize, (usize, bool)> = quads_of(m)
                .into_iter()
                .flat_map(|(q, c)| {
                    let folded = c.iter().all(|&i| bone(i) == bone(c[0])) && lies_on_itself(c.map(at));
                    [(q, (q, folded)), (q + 3, (q, folded))]
                })
                .collect();
            let lift_of: HashMap<u32, f64> = flats[r].0.iter().flat_map(|f| &f.patches).map(|p| (p.sheet + 1, f64::from(p.lift))).collect();
            for part in &m.parts {
                let range = part.first as usize..(part.first as usize + part.count as usize).min(m.indices.len());
                let start = range.start;
                for (nth, c) in m.indices.get(range).unwrap_or(&[]).chunks_exact(3).enumerate() {
                    if bone(c[0]) != bone(c[1]) || bone(c[0]) != bone(c[2]) {
                        continue;
                    }
                    let p = [at(c[0]), at(c[1]), at(c[2])];
                    let (u, v) = (std::array::from_fn::<f64, 3, _>(|a| p[1][a] - p[0][a]), std::array::from_fn::<f64, 3, _>(|a| p[2][a] - p[0][a]));
                    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    if length < 1e-12 {
                        continue;
                    }
                    let normal = n.map(|x| x / length);
                    let mut stack = m.stacks.get(c[0] as usize).copied().unwrap_or(0);
                    // (Its first corner's unit: a corner names the unit of the first face that used it.)
                    let mut unit = flats[r].1.get(c[0] as usize).copied().unwrap_or(0);
                    let mut p = p;
                    let (quad, folded) = quads.get(&(start + 3 * nth)).copied().unwrap_or((start + 3 * nth, false));
                    let own = if folded { quad } else { start + 3 * nth };
                    if let Some(&(own_unit, own_stack)) = restacked.get(&own) {
                        (unit, stack) = (own_unit, own_stack);
                        let lift = lift_of.get(&own_unit).copied().unwrap_or(0.0);
                        p = p.map(|q| std::array::from_fn(|a| q[a] + normal[a] * lift));
                    }
                    let moved = if unit > 0 { raised.get(firsts[r] + unit as usize - 1).copied().unwrap_or(0) } else { 0 };
                    let bounds = std::array::from_fn(|k| {
                        let v = p.iter().map(|q| q[k % 3]);
                        if k < 3 { v.fold(f64::INFINITY, f64::min) } else { v.fold(f64::NEG_INFINITY, f64::max) }
                    });
                    let offset = normal[0] * p[0][0] + normal[1] * p[0][1] + normal[2] * p[0][2];
                    let unit = (unit > 0).then(|| firsts[r] + unit as usize - 1);
                    let face = Face { room: r, p, normal, offset, bounds, behind: part.behind, stack, steps: u32::from(stack) + moved, unit, corners: [c[0], c[1], c[2]], material: part.material, quad, turned: false };
                    if folded {
                        faces.push(Face { normal: normal.map(|x| -x), offset: -offset, turned: true, ..face });
                    }
                    faces.push(face);
                }
            }
        }
        // Every two faces in one plane that overlap: by plane and by a grid of 2 m along the plane's two widest ways.
        const GRID: f64 = 2.0;
        let axes = |n: [f64; 3]| match (0..3).max_by(|&i, &j| n[i].abs().total_cmp(&n[j].abs())).unwrap_or(0) {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let key = |f: &Face| plane_key(f.normal.map(|x| x as f32), f.offset as f32);
        let mut grid: HashMap<([i32; 4], i64, i64), Vec<usize>> = HashMap::new();
        let span = |f: &Face, (u, v): (usize, usize)| {
            ((f.bounds[u] / GRID).floor() as i64, (f.bounds[u + 3] / GRID).floor() as i64, (f.bounds[v] / GRID).floor() as i64, (f.bounds[v + 3] / GRID).floor() as i64)
        };
        for (i, f) in faces.iter().enumerate() {
            let (k, (u0, u1, v0, v1)) = (key(f), span(f, axes(f.normal)));
            for gu in u0..=u1 {
                for gv in v0..=v1 {
                    grid.entry((k, gu, gv)).or_default().push(i);
                }
            }
        }
        for (i, a) in faces.iter().enumerate() {
            let (k, ax) = (key(a), axes(a.normal));
            let (u0, u1, v0, v1) = span(a, ax);
            for gu in u0..=u1 {
                for gv in v0..=v1 {
                    for dk in [0, 1] {
                        let other = [k[0], k[1], k[2], k[3] + dk];
                        for &j in grid.get(&(other, gu, gv)).map_or(&[][..], |v| v.as_slice()) {
                            if dk == 0 && j <= i {
                                continue;
                            }
                            let b = &faces[j];
                            // (A folded quad's halves: the other check's. Two turned round: seen as they are already.)
                            if a.turned && b.turned || a.room == b.room && a.quad == b.quad {
                                continue;
                            }
                            // The pair once: in the grid cell of the corner where their boxes begin to share.
                            let (su, sv) = (a.bounds[ax.0].max(b.bounds[ax.0]), a.bounds[ax.1].max(b.bounds[ax.1]));
                            if (su / GRID).floor() as i64 != gu || (sv / GRID).floor() as i64 != gv {
                                continue;
                            }
                            let way = a.normal[0] * b.normal[0] + a.normal[1] * b.normal[1] + a.normal[2] * b.normal[2];
                            if way < f64::from(SAME_WAY) || (a.offset - b.offset).abs() > f64::from(IN_PLANE) {
                                continue;
                            }
                            let reach = f64::from(IN_PLANE);
                            if (0..3).any(|x| a.bounds[x] > b.bounds[x + 3] + reach || b.bounds[x] > a.bounds[x + 3] + reach) {
                                continue;
                            }
                            if !triangles_overlap(a.normal, &a.p, &b.p) {
                                continue;
                            }
                            pairs_seen += 1;
                            // The game's top face: within a room its higher stack; between rooms the nearer layer, then
                            // the room handed over first.
                            let (top, under, kind) = if a.room == b.room {
                                if a.stack == b.stack {
                                    let look = seen(&data, &rooms, &mut pictures, a, b);
                                    found_one(&mut found, tag, &rooms, &ordered, &why_apart, look, a, b, "one room: two faces at one step (they fight)");
                                    continue;
                                }
                                if a.stack > b.stack { (a, b, "one room") } else { (b, a, "one room") }
                            } else if (a.behind, a.room) < (b.behind, b.room) {
                                (a, b, "two rooms")
                            } else {
                                (b, a, "two rooms")
                            };
                            let look = if top.steps <= under.steps { seen(&data, &rooms, &mut pictures, top, under) } else { (0, 0, 0.0) };
                            if top.steps == under.steps {
                                found_one(&mut found, tag, &rooms, &ordered, &why_apart, look, top, under, if kind == "two rooms" { "two rooms: at one step (they fight)" } else { "one room: at one step (they fight)" });
                            } else if top.steps < under.steps {
                                found_one(&mut found, tag, &rooms, &ordered, &why_apart, look, top, under, if kind == "two rooms" { "two rooms: the game's top face under the other (hidden)" } else { "one room: the game's top face under the other (hidden)" });
                            }
                        }
                    }
                }
            }
        }
    }
    let mut kinds: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for ((tag, a, b, kind), (count, at, why, layers, differ, both, area)) in &found {
        let e = kinds.entry(kind).or_default();
        e.0 += 1;
        e.1 += count;
        let size = format!("; they overlap over {:.1} square centimetres", area * 10000.0);
        let look = if *both == 0 { format!("{size}, too thin to sample") } else if *differ == 0 { format!("{size}; their texels alike at all {both} points there: which one is seen changes nothing") } else { format!("{size}; their texels differ at {differ} of {both} points there") };
        println!("{tag} {a} / {b}: {kind}: {count} pairs of faces, one near ({:.2}, {:.2}, {:.2}) m ({layers}{}{why}{look})", at[0], at[1], at[2], if why.is_empty() { "" } else { "; " });
    }
    println!("{rooms_seen} rooms in {} maps, {pairs_seen} pairs of overlapping faces in one plane", maps.len());
    for (kind, (places, pairs)) in &kinds {
        println!("{kind}: {places} places, {pairs} pairs of faces");
    }
    assert!(found.is_empty(), "{} places where faces in one plane are drawn otherwise than the game orders them", found.len());
}

/// One pair of faces drawn out of the game's order, counted by map, rooms and kind (the first's place kept).
/// With why, between two rooms: the renderer gave their units an order it then could not keep, or none at all, and
/// then which of `meet`'s tests kept their planes apart.
fn found_one(found: &mut Found, tag: &str, rooms: &[(String, Mesh, Transform)], ordered: &std::collections::HashSet<(usize, usize)>, why_apart: &dyn Fn(usize, usize) -> &'static str, look: (usize, usize, f64), top: &Face, under: &Face, kind: &'static str) {
    let at = std::array::from_fn(|k| (top.bounds[k] + top.bounds[k + 3]) / 2.0);
    let names = (rooms[top.room].0.clone(), rooms[under.room].0.clone());
    let why = match (top.unit, under.unit) {
        _ if top.room == under.room => "",
        (Some(t), Some(u)) if ordered.contains(&(u, t)) || ordered.contains(&(t, u)) => "ordered, the order not kept",
        (Some(t), Some(u)) => why_apart(t, u),
        _ => "a face in no plane",
    };
    let layers = format!("layers' places {} over {}, steps {} and {}", top.behind, under.behind, top.steps, under.steps);
    let e = found.entry((tag.to_string(), names.0, names.1, kind)).or_insert((0, at, why, layers, 0, 0, 0.0));
    e.0 += 1;
    e.4 += look.0;
    e.5 += look.1;
    e.6 += look.2;
}

/// Whether a player could tell the two faces apart where they overlap: at points spread over the first face that lie
/// in the second, each face's own texel there (its picture's colour row, its corners' texel places spread across it)
/// compared; how many points differ of how many lie in both. Alike everywhere, which of the two is seen makes no
/// difference to the picture (the same picture continued across a join).
fn seen(data: &std::path::Path, rooms: &[(String, Mesh, Transform)], pictures: &mut HashMap<String, Option<engine::assets::Picture>>, a: &Face, b: &Face) -> (usize, usize, f64) {
    let most = (0..3).max_by(|&i, &j| a.normal[i].abs().total_cmp(&a.normal[j].abs())).unwrap_or(0);
    let (u, v) = match most {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let weights = |f: &Face, q: [f64; 2]| -> Option<[f64; 3]> {
        let t = f.p.map(|p| [p[u], p[v]]);
        let d = (t[1][1] - t[2][1]) * (t[0][0] - t[2][0]) + (t[2][0] - t[1][0]) * (t[0][1] - t[2][1]);
        if d.abs() < 1e-12 {
            return None;
        }
        let w0 = ((t[1][1] - t[2][1]) * (q[0] - t[2][0]) + (t[2][0] - t[1][0]) * (q[1] - t[2][1])) / d;
        let w1 = ((t[2][1] - t[0][1]) * (q[0] - t[2][0]) + (t[0][0] - t[2][0]) * (q[1] - t[2][1])) / d;
        let w = [w0, w1, 1.0 - w0 - w1];
        w.iter().all(|&x| x > -1e-9).then_some(w)
    };
    let mut texel = |f: &Face, w: [f64; 3]| -> Option<[u8; 4]> {
        let m = &rooms[f.room].1;
        let mat = m.materials.get(f.material as usize)?;
        let pic = pictures.entry(mat.picture.clone()).or_insert_with(|| {
            mat.picture.strip_prefix("pictures3d/").and_then(|n| engine::named::read_record::<engine::assets::Picture>(data, n).ok())
        });
        let pic = pic.as_ref()?;
        let place = |k: usize| -> f64 { (0..3).map(|i| w[i] * f64::from(m.places.get(f.corners[i] as usize * 2 + k).copied().unwrap_or(0.0))).sum() };
        let (x, y) = ((place(0).floor() as i64).rem_euclid(i64::from(pic.width.max(1))), (place(1).floor() as i64).rem_euclid(i64::from(pic.height.max(1))));
        let layer = i64::from(mat.layer.min(pic.layers.saturating_sub(1)));
        let at = (((layer * i64::from(pic.height) + y) * i64::from(pic.width) + x) * 4) as usize;
        pic.texels.get(at..at + 4).map(|t| [t[0], t[1], t[2], t[3]])
    };
    // Where they overlap: the first face clipped by the second (on the plane's two widest ways), its area and points
    // spread over it (its corners drawn in towards its middle, and the middle).
    let mut poly: Vec<[f64; 2]> = a.p.iter().map(|p| [p[u], p[v]]).collect();
    let tb: Vec<[f64; 2]> = b.p.iter().map(|p| [p[u], p[v]]).collect();
    let turn = |t: &[[f64; 2]]| (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0]);
    let way = turn(&tb).signum();
    for k in 0..3 {
        let (e0, e1) = (tb[k], tb[(k + 1) % 3]);
        let side = |q: [f64; 2]| way * ((e1[0] - e0[0]) * (q[1] - e0[1]) - (e1[1] - e0[1]) * (q[0] - e0[0]));
        let mut out = Vec::new();
        for n in 0..poly.len() {
            let (p0, p1) = (poly[n], poly[(n + 1) % poly.len()]);
            let (s0, s1) = (side(p0), side(p1));
            if s0 >= 0.0 {
                out.push(p0);
            }
            if (s0 >= 0.0) != (s1 >= 0.0) {
                let t = s0 / (s0 - s1);
                out.push([p0[0] + (p1[0] - p0[0]) * t, p0[1] + (p1[1] - p0[1]) * t]);
            }
        }
        poly = out;
        if poly.len() < 3 {
            return (0, 0, 0.0);
        }
    }
    let area = (0..poly.len()).map(|n| { let (p0, p1) = (poly[n], poly[(n + 1) % poly.len()]); p0[0] * p1[1] - p1[0] * p0[1] }).sum::<f64>().abs() / 2.0;
    let mid = [poly.iter().map(|q| q[0]).sum::<f64>() / poly.len() as f64, poly.iter().map(|q| q[1]).sum::<f64>() / poly.len() as f64];
    let mut points = vec![mid];
    points.extend(poly.iter().map(|q| [mid[0] + (q[0] - mid[0]) * 0.8, mid[1] + (q[1] - mid[1]) * 0.8]));
    let (mut differ, mut both) = (0, 0);
    for q in points {
        let (Some(wa), Some(wb)) = (weights(a, q), weights(b, q)) else { continue };
        let (Some(ta), Some(tb)) = (texel(a, wa), texel(b, wb)) else { continue };
        both += 1;
        // Two clear texels show the same (nothing); otherwise the colour and the mark must agree.
        if !(ta[3] == 0 && tb[3] == 0) && ta != tb {
            differ += 1;
        }
    }
    (differ, both, area)
}

/// The places found: by map, the two rooms and the kind; how many pairs of faces, the first's place, why and its layers.
type Found = BTreeMap<(String, String, String, &'static str), (usize, [f64; 3], &'static str, String, usize, usize, f64)>;

/// The orders' rule written out plainly: the layers' orders first, then the hand-over's, each kept unless `under` is over
/// `top` by those kept; each unit as high as the longest way up to it. With whether any order gave way.
fn by_the_rule(units: usize, over: &[Order]) -> (Vec<u32>, bool) {
    let mut asked = over.to_vec();
    asked.sort_unstable_by_key(|&(under, top, steps, layers)| (!layers, under, top, steps));
    asked.dedup();
    let mut above = vec![vec![false; units]; units];
    (0..units).for_each(|u| above[u][u] = true);
    let mut kept: Vec<Order> = Vec::new();
    for &o in asked.iter() {
        if above[o.1][o.0] {
            continue;
        }
        kept.push(o);
        let from_top = above[o.1].clone();
        for list in above.iter_mut().filter(|list| list[o.0]) {
            list.iter_mut().zip(&from_top).for_each(|(a, &b)| *a |= b);
        }
    }
    let mut raised = vec![0u32; units];
    while kept.iter().any(|o| raised[o.1] < raised[o.0] + o.2) {
        for o in &kept {
            raised[o.1] = raised[o.1].max(raised[o.0] + o.2);
        }
    }
    (raised, kept.len() < asked.len())
}

#[test]
fn every_order_holds_and_a_ring_gives_way_by_the_rule() {
    // Two layers of one mesh (0 under 1) round another thing's face (2), over the first and under the second by the
    // hand-over, and an order that would close them: the hand-over's last gives way.
    let mut ring: Vec<Order> = vec![(0, 1, 0, true), (1, 2, 1, false), (2, 0, 1, false)];
    assert_eq!(raise(3, &mut ring), [0, 0, 1]);
    // Orders by chance, few and many among the units, one way only (no ring) and both ways.
    let mut seed = 7u32;
    let mut next = |n: usize| -> usize {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n
    };
    let mut rings = [0usize; 2];
    for n in 0..4000 {
        let (units, both) = (2 + next(12), n % 2);
        let mut over: Vec<Order> = (0..next(4 * units))
            .map(|_| {
                let (a, b) = (next(units), next(units));
                let (under, top) = if both == 1 { (a, b) } else { (a.max(b), a.min(b)) };
                (under, top, next(4) as u32, next(3) == 0)
            })
            .filter(|o| o.0 != o.1)
            .collect();
        let (wanted, ring) = by_the_rule(units, &over);
        rings[both] += usize::from(ring);
        assert_eq!(raise(units, &mut over), wanted, "{over:?}");
    }
    assert!(rings[0] == 0 && rings[1] > 500, "{rings:?}");
}

#[test]
fn two_effects_are_ordered_alike_from_both_sides() {
    // Pools on the ground, some a hair apart in height, some touching at an edge only: what two planes say turned up, they say
    // turned down, so the renderer asks them one way (`InPlane::of`).
    let pool = |x: f32, z: f32, half: f32, up: f32, way: f32| {
        let bounds = [x - half, up, z - half, x + half, up, z + half];
        let mut flat = PlacedFlat::default();
        flat.place_one([0.0, -way, 0.0], -way * up, way, Patch { sheet: 0, group: 0, behind: EFFECT_BEHIND, bounds, top: 0, lift: 0.0 });
        flat
    };
    let pools = [(0.0, 0.0, 0.5, 0.75), (0.3, 0.1, 0.4, 0.75), (1.0, 0.0, 0.5, 0.75), (0.2, 0.2, 0.3, 0.75 + IN_PLANE * 0.9), (0.2, 0.2, 0.3, 0.75 + IN_PLANE * 3.0)];
    let said = |way: f32| {
        let (mut boxes, mut over): ([Vec<(usize, [f32; 6])>; 2], Vec<Order>) = Default::default();
        for (i, a) in pools.iter().enumerate() {
            for (j, b) in pools.iter().enumerate().skip(i + 1) {
                let (a, b) = (pool(a.0, a.1, a.2, a.3, way), pool(b.0, b.1, b.2, b.3, way));
                if cells_near(a.normal, a.offset).contains(&plane_key(b.normal, b.offset)) {
                    meet(&WorldFlat { handed: i, first: i, flat: &a }, &WorldFlat { handed: j, first: j, flat: &b }, &mut boxes, &mut over);
                }
            }
        }
        over
    };
    assert_eq!(said(1.0), said(-1.0));
    assert_eq!(said(1.0), [(1, 0, 1, false), (3, 0, 1, false), (2, 1, 1, false), (3, 1, 1, false)]);
}
