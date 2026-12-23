// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The still models' bake at the disc's conversion (app/src/grounding.rs; the owner, Nov 22: "the reason that we
//! have ray tracing is that it will help us to bake things into elements in the game"): each placement the game's own
//! code fixes (game::map::placements) traced once on the card with the model standing there, as the rooms are, and
//! written to a file of its own beside the rooms' (`grounding-objects/`, under a stamp of its own). While playing the
//! file is only read and laid (gpu::ground's still models).
//!
//! **What a placement's file holds** (`PlacementGround`): the model's own faces, charted a texel every `texel_of`
//! (2 cm, a small model's finer) in the world where it stands, how open each texel is (contact, sky) with the rooms
//! round it and itself; and each room face within the reach of it that it darkens, charted again at its texel (finer
//! under a part of it lying a little over the face: `face_texel`), the finest of all the still models that darken it
//! (`Baker::stands`, before the bakes) and never coarser than the room's own chart of it (`rooms`: the desk's top
//! under a bottle), so the room's own texels read between there keep their detail, with what the model takes of each
//! texel: the face traced with the model and without it, the same rays each time, the take 1 - with / without. While
//! playing the room's own baked texels are read between on that chart, less the takes of the still models standing on
//! it, texel by texel: every model's take of one face is charted alike (a key and a health pack on one table).
//!
//! **One rule for every texel** (the review against the yardstick, Nov 22, tools/ground-check/review; the rooms' the
//! same): each is traced round the facing the game lights it by, its corners' own spread over the face
//! (`Ground::chart`), as the yardstick traces each pixel; its rays start from sixteen places spread
//! evenly over the texel's own area (trace.wgsl `cs_bake`), so a contact line thinner than a texel comes out even along
//! it, not in beads; a start whose place lies within a shape (under the model where it rests, a model's face sunk in
//! the floor: trace.wgsl `WITHIN`) with no way out along its face (`way_out`) is never seen and is left out, and a
//! texel with every start within takes its seen neighbours' value (`seen_spread`), so the read between texels at the
//! model's foot reads what is seen there, not the dark within. Under a thing lying a little above a room face (a save
//! notebook's frame over its table) the slot at its edge is a way out: the place is seen through it and keeps its
//! dark, as the yardstick has it. (A model's own face sunk in what it stands on has its way out under that, below a
//! table's top, never seen: its own faces are not looked along.)
//!
//! The file is found by the placement alone (`placement_file`): its mesh's name and its world place in the game's own
//! steps (a turn's 4096ths, a place's 256ths of a metre), so the drawing finds it from what the game hands over.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use engine::scene::Transform;

use super::{EMPTY, Face, GUTTER, Ground, Key, Shapes, Tree, cross, grow, length, moved, near_box, sub, world_box};
use crate::device::Gpu;
use crate::resources::{MeshId, Resources};

/// Metres a texel of a still model's charts, and of the room faces it darkens, covers at most (a door, a shelf).
pub(crate) const OBJECT_TEXEL: f32 = 0.02;
/// A smaller model's texel is its largest side over this many (`texel_of`), so the line where a key or a knife meets
/// what it lies on, under a centimetre on a slant, is held whole instead of read between texels in beads...
pub(crate) const TEXELS_ACROSS: f32 = 24.0;
/// ...down to this (metres).
pub(crate) const SMALLEST_TEXEL: f32 = 0.005;

/// The texel of a still model of `bounds` (its mesh's box), and of the room faces it darkens (or a finer model's on
/// them): its largest side over `TEXELS_ACROSS`, from `SMALLEST_TEXEL` to `OBJECT_TEXEL`.
pub(crate) fn texel_of(bounds: &[f32; 6]) -> f32 {
    let side = (0..3).map(|k| bounds[k + 3] - bounds[k]).fold(0.0f32, f32::max);
    (side / TEXELS_ACROSS).clamp(SMALLEST_TEXEL, OBJECT_TEXEL)
}

/// The finest texel of the still models that darken each room face (its room's mesh name, its face): `Baker::stands`.
pub(crate) type FaceTexels = HashMap<(String, u32), f32>;

/// Metres over a face the bake's rays start from (trace.wgsl `rays_from`: a centimetre out along its facing).
pub(crate) const START: f32 = 0.01;
/// A room face a part of a still model lies a little over is charted at the height it lies at over this many
/// (`face_texel`)...
const SLOT_ACROSS: f32 = 4.0;
/// ...a part lying over it being one whose facing is within 45 degrees of the face's way, either side (the cosine).
const LYING: f32 = 0.7;

/// The texel a still model of texel `texel` (its triangles `tris`, in the world) charts room face `f` of a room at
/// `world` at: its own; or, where a part of it lies over the face a little higher than the rays start (a save
/// notebook's frame 1.2 cm over its table), finer: a quarter of the lowest such part's height. The face under it is
/// seen through the slot at its edge, dark, a band about as wide as the slot is high from the game's camera looking
/// down, and the read between texels blurs a step over a texel each side; a quarter of the height holds the band whole.
fn face_texel(f: &Face, world: &Transform, tris: &[[[f32; 3]; 3]], texel: f32) -> f32 {
    let n = if f.quad { 4 } else { 3 };
    let corners: Vec<[f32; 3]> = f.places[..n].iter().map(|p| moved(world, *p)).collect();
    let turned: [f32; 3] = std::array::from_fn(|k| world.rotation[k][0] * f.facing[0] + world.rotation[k][1] * f.facing[1] + world.rotation[k][2] * f.facing[2]);
    let long = length(turned);
    if long < 1e-9 {
        return texel;
    }
    let facing = turned.map(|v| v / long);
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // (A quad's two triangles share their second and third corners.)
    let halves: &[[usize; 3]] = if f.quad { &[[0, 1, 2], [2, 1, 3]] } else { &[[0, 1, 2]] };
    let over = |p: [f32; 3]| halves.iter().any(|&[a, b, c]| within(p, corners[a], corners[b], corners[c]));
    let mut lowest = f32::MAX;
    for t in tris {
        let normal = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let area = length(normal);
        if area < 1e-12 || dot(normal, facing).abs() < LYING * area {
            continue;
        }
        let height = t.iter().map(|p| dot(sub(*p, corners[0]), facing)).fold(f32::MAX, f32::min);
        if height <= START || height >= lowest {
            continue;
        }
        let middle: [f32; 3] = std::array::from_fn(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
        if t.iter().chain([&middle]).any(|p| over(*p)) {
            lowest = height;
        }
    }
    if lowest < f32::MAX { texel.min(lowest / SLOT_ACROSS) } else { texel }
}

/// Whether place `p`, seen straight along triangle `a`, `b`, `c`'s facing, falls on it.
fn within(p: [f32; 3], a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> bool {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (u, v, w) = (sub(c, a), sub(b, a), sub(p, a));
    let (uu, uv, uw, vv, vw) = (dot(u, u), dot(u, v), dot(u, w), dot(v, v), dot(v, w));
    let d = uu * vv - uv * uv;
    if d.abs() < 1e-18 {
        return false;
    }
    let (s, t) = ((vv * uw - uv * vw) / d, (uu * vw - uv * uw) / d);
    s >= -1e-4 && t >= -1e-4 && s + t <= 1.0 + 1e-4
}

/// The faces of room `s` at `world` a still model darkens (its box `mine`, its faces' corners `points` in the world):
/// those within `reach` of its box that it stands in front of, each with its number.
fn faces_before(s: &Shapes, world: &Transform, mine: &[f32; 6], points: &[[f32; 3]], reach: f32) -> Vec<(u32, Face)> {
    s.faces
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            let n = if f.quad { 4 } else { 3 };
            let mut b = EMPTY;
            for p in &f.places[..n] {
                grow(&mut b, moved(world, *p));
            }
            let corner = moved(world, f.places[0]);
            let facing: [f32; 3] = std::array::from_fn(|k| world.rotation[k][0] * f.facing[0] + world.rotation[k][1] * f.facing[1] + world.rotation[k][2] * f.facing[2]);
            near_box(mine, &b, reach) && points.iter().any(|p| (0..3).map(|k| (p[k] - corner[k]) * facing[k]).sum::<f32>() > 0.001)
        })
        .map(|(fi, f)| (fi as u32, f.clone()))
        .collect()
}
/// The objects' bake's file's first bytes and its version (the bake's numbers: `OBJECT_TEXEL`, the rays, the reach).
const MAGIC: &[u8; 8] = b"GOBJ0001";

/// A still placement's grounding as the conversion bakes it: the model's own faces' charts (each its inside size and
/// its texels, contact and sky, the chart whole with its gutter, row after row), and the room faces it darkens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlacementGround {
    pub own: Vec<([u32; 2], Vec<u8>)>,
    pub rooms: Vec<RoomTake>,
}

/// A room face a still placement darkens: the room's mesh, the face's number and corners (a quad's four), its chart's
/// inside size at its texel (the finest of the still models that darken it), and what the model takes of each of its
/// texels (contact, sky; whole with its gutter, row after row).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomTake {
    pub room: String,
    pub face: u32,
    pub quad: bool,
    pub corners: Vec<u32>,
    pub size: [u32; 2],
    pub take: Vec<u8>,
}

/// A world place's numbers in the game's own steps: its turn's nine (4096ths) and its place's three (256ths of a
/// metre).
pub(crate) fn steps_of(world: &Transform) -> [i32; 12] {
    let mut n = [0; 12];
    for i in 0..9 {
        n[i] = (world.rotation[i / 3][i % 3] * 4096.0).round() as i32;
    }
    for i in 0..3 {
        n[9 + i] = (world.translation[i] * 256.0).round() as i32;
    }
    n
}

/// The still placements' folder under the records'.
pub(super) const PLACEMENTS: &str = "grounding-objects";

/// The file of mesh `mesh`'s placement at `world` under the records' folder `records`
/// (`grounding-objects/<its name>@<its place's numbers, hashed>.bin`).
pub fn placement_file(records: &Path, mesh: &str, world: &Transform) -> PathBuf {
    records.join(PLACEMENTS).join(placement_name(mesh, world))
}

/// That file's name.
pub(super) fn placement_name(mesh: &str, world: &Transform) -> String {
    let name = mesh.rsplit('/').next().unwrap_or(mesh);
    // (FNV-1a over the name and the numbers: the same on every machine and every build.)
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in mesh.bytes().chain(steps_of(world).iter().flat_map(|v| v.to_le_bytes())) {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{name}@{h:016x}.bin")
}

/// A placement's grounding written (compressed) to `path`, with its mesh's name and place to check it by.
pub fn write_placement(path: &Path, mesh: &str, world: &Transform, p: &PlacementGround) -> std::io::Result<()> {
    let mut raw = Vec::new();
    let word = |raw: &mut Vec<u8>, v: u32| raw.extend_from_slice(&v.to_le_bytes());
    word(&mut raw, mesh.len() as u32);
    raw.extend_from_slice(mesh.as_bytes());
    for v in steps_of(world) {
        raw.extend_from_slice(&v.to_le_bytes());
    }
    word(&mut raw, p.own.len() as u32);
    for (size, texels) in &p.own {
        word(&mut raw, size[0]);
        word(&mut raw, size[1]);
        raw.extend_from_slice(texels);
    }
    word(&mut raw, p.rooms.len() as u32);
    for r in &p.rooms {
        word(&mut raw, r.room.len() as u32);
        raw.extend_from_slice(r.room.as_bytes());
        word(&mut raw, r.face);
        word(&mut raw, r.quad as u32);
        for k in 0..4 {
            word(&mut raw, r.corners.get(k).copied().unwrap_or(u32::MAX));
        }
        word(&mut raw, r.size[0]);
        word(&mut raw, r.size[1]);
        raw.extend_from_slice(&r.take);
    }
    let mut file = MAGIC.to_vec();
    file.extend(zstd::encode_all(&raw[..], 9)?);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, file)
}

/// A placement's grounding read from `path` (none: no file, not this bake's, or another placement's).
pub fn read_placement(path: &Path, mesh: &str, world: &Transform) -> Option<PlacementGround> {
    read_stored(path).filter(|(name, at, _)| name == mesh && *at == steps_of(world)).map(|(_, _, p)| p)
}

/// The placement in the file `path`: its mesh, its place (`steps_of`) and its grounding (none: no file, or not this
/// bake's).
pub(super) fn read_stored(path: &Path) -> Option<(String, [i32; 12], PlacementGround)> {
    let file = std::fs::read(path).ok()?;
    let raw = zstd::decode_all(file.strip_prefix(&MAGIC[..])?).ok()?;
    // (Read in order; each part by its length.)
    let mut out = PlacementGround::default();
    let mut read = Reader { raw: &raw, at: 0 };
    let n = read.word()? as usize;
    let mesh = String::from_utf8(read.bytes(n)?.to_vec()).ok()?;
    let mut at = [0; 12];
    for v in &mut at {
        *v = read.word()? as i32;
    }
    for _ in 0..read.word()? {
        let size = [read.word()?, read.word()?];
        let n = ((size[0] + 2 * GUTTER) * (size[1] + 2 * GUTTER) * 2) as usize;
        out.own.push((size, read.bytes(n)?.to_vec()));
    }
    for _ in 0..read.word()? {
        let n = read.word()? as usize;
        let room = String::from_utf8(read.bytes(n)?.to_vec()).ok()?;
        let face = read.word()?;
        let quad = read.word()? != 0;
        let corners: Vec<u32> = (0..4).map(|_| read.word()).collect::<Option<Vec<_>>>()?.into_iter().take(if quad { 4 } else { 3 }).collect();
        let size = [read.word()?, read.word()?];
        let n = ((size[0] + 2 * GUTTER) * (size[1] + 2 * GUTTER) * 2) as usize;
        out.rooms.push(RoomTake { room, face, quad, corners, size, take: read.bytes(n)?.to_vec() });
    }
    Some((mesh, at, out))
}

struct Reader<'a> {
    raw: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn bytes(&mut self, n: usize) -> Option<&[u8]> {
        let b = self.raw.get(self.at..self.at + n)?;
        self.at += n;
        Some(b)
    }

    fn word(&mut self) -> Option<u32> {
        self.bytes(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

impl Ground {
    /// (The disc's conversion, before the bakes: `Baker::stands`.) The room faces still model `model` standing among
    /// the rooms `rooms` (each its mesh, its place and its name) darkens within `reach`, each its room's name and its
    /// number, and the texel the model charts it at (`face_texel`). None: a mesh or a picture it needs is not in.
    pub fn faces_darkened(&mut self, resources: &Resources, model: (MeshId, &Transform), rooms: &[(MeshId, Transform, String)], reach: f32) -> Option<Vec<((String, u32), f32)>> {
        let shapes = self.shapes_of(model.0, resources)?;
        let mine = world_box(model.1, &shapes.bounds);
        let texel = texel_of(&shapes.bounds);
        let tris: Vec<[[f32; 3]; 3]> = shapes.casting.iter().map(|t| t.map(|p| moved(model.1, p))).collect();
        let points: Vec<[f32; 3]> = tris.iter().flatten().copied().collect();
        let mut faces = Vec::new();
        for (id, world, name) in rooms {
            let s = self.shapes_of(*id, resources)?;
            if near_box(&mine, &world_box(world, &s.bounds), reach) {
                let (_, room) = self.room_texels(*id, world, &s);
                faces.extend(faces_before(&s, world, &mine, &points, reach).into_iter().map(|(fi, f)| ((name.clone(), fi), face_texel(&f, world, &tris, texel).min(room[fi as usize]))));
            }
        }
        Some(faces)
    }

    /// (The disc's conversion: app/src/grounding.rs.) A still placement's grounding traced once: model `model` standing
    /// at its place among the rooms `rooms` (each its mesh, its place and its name), within `reach` (and the sky's
    /// reach), each room face it darkens at the finest texel `finer` has for it (its own when finer or none), the roof
    /// over the faces of the parts `fades` names fading as they look down (`Ground::mark_fading`: its own by the first,
    /// the rooms' it darkens by the second, each room by its name). None: a mesh or a picture it needs is not in, or its
    /// charts do not fit the atlas.
    #[allow(clippy::too_many_arguments)]
    pub fn bake_placement(&mut self, gpu: &Gpu, resources: &Resources, model: (MeshId, &Transform), rooms: &[(MeshId, Transform, String)], reach: f32, finer: &FaceTexels, fades: (&[(u16, &str)], super::SkyFades)) -> Option<PlacementGround> {
        self.fresh();
        let shapes = self.shapes_of(model.0, resources)?;
        let mine = world_box(model.1, &shapes.bounds);
        let model_key = Key { mesh: model.0, at: [i32::MIN; 3] };
        let texel = texel_of(&shapes.bounds);
        self.chart(gpu, model_key, &shapes.faces, shapes.corners, model.1, |_| texel, super::LARGEST);
        self.mark_fading(resources, model_key, model.0, &shapes.faces, fades.0);
        let tris: Vec<[[f32; 3]; 3]> = shapes.casting.iter().map(|t| t.map(|p| moved(model.1, p))).collect();
        let points: Vec<[f32; 3]> = tris.iter().flatten().copied().collect();
        // The rooms' triangles near it (each with its lit side), and the room faces within reach it stands in front
        // of, charted again, those of one texel together.
        let mut walls: Vec<([[f32; 3]; 3], f32)> = Vec::new();
        let mut picked: Vec<(Key, usize, Vec<(u32, Face)>)> = Vec::new();
        for (i, (id, world, name)) in rooms.iter().enumerate() {
            let s = self.shapes_of(*id, resources)?;
            if !near_box(&mine, &world_box(world, &s.bounds), reach.max(super::SKY_REACH)) {
                continue;
            }
            walls.extend(s.placed(world));
            let (_, room) = self.room_texels(*id, world, &s);
            let mut by_texel: Vec<(f32, Vec<(u32, Face)>)> = Vec::new();
            for (fi, f) in faces_before(&s, world, &mine, &points, reach) {
                let own = face_texel(&f, world, &tris, texel).min(room[fi as usize]);
                let t = finer.get(&(name.clone(), fi)).map_or(own, |t| t.min(own));
                match by_texel.iter_mut().find(|(at, _)| *at == t) {
                    Some((_, near)) => near.push((fi, f)),
                    None => by_texel.push((t, vec![(fi, f)])),
                }
            }
            for (j, (t, near)) in by_texel.into_iter().enumerate() {
                let key = Key { mesh: *id, at: [i as i32, i32::MIN, j as i32] };
                let faces: Vec<Face> = near.iter().map(|(_, f)| f.clone()).collect();
                self.chart(gpu, key, &faces, s.corners, world, |_| t, super::LARGEST_AGAIN);
                self.mark_fading(resources, key, *id, &faces, super::fades_of(fades.1, name));
                picked.push((key, i, near));
            }
        }
        // Every chart in the atlas, and how far each layer is used (each layer's picture read back).
        if self.baked.values().any(|b| b.charts.iter().any(|c| c[24] >= super::atlas::MOST_LAYERS as f32)) {
            return None;
        }
        let mut used: Vec<(u32, u32)> = Vec::new();
        for c in self.baked.values().flat_map(|b| b.charts.iter()) {
            let layer = c[24] as usize;
            if used.len() <= layer {
                used.resize(layer + 1, (0, 0));
            }
            let (w, h) = &mut used[layer];
            *w = (*w).max(c[20] as u32 + c[22] as u32 + 2 * GUTTER);
            *h = (*h).max(c[21] as u32 + c[23] as u32 + 2 * GUTTER);
        }
        let read_layers = |ground: &Ground| -> Vec<(u32, Vec<u8>)> {
            used.iter().enumerate().map(|(l, &(w, h))| (w, if w == 0 { Vec::new() } else { ground.read_back(gpu, l as u32, w, h) })).collect()
        };
        let mut with = walls.clone();
        with.extend(shapes.placed(model.1));
        let tree = |t: &[([[f32; 3]; 3], f32)]| {
            let (tris, sides): (Vec<[[f32; 3]; 3]>, Vec<f32>) = t.iter().copied().unzip();
            Tree::of_sided(&tris, &sides)
        };
        let (with, without) = (tree(&with), tree(&walls));
        // (A way out along the face is looked for on the room faces only: a model's own face sunk in what it stands on
        // has its way out under that, below a table's top, never seen.)
        self.trace(gpu, &model_key, &with, reach, false);
        for (key, _, _) in &picked {
            self.trace(gpu, key, &with, reach, true);
        }
        let traced_with = read_layers(self);
        for (key, _, _) in &picked {
            self.trace(gpu, key, &without, reach, true);
        }
        let traced_without = read_layers(self);
        // Each chart's texels out of its layer's picture (contact, sky), and which lie within a shape.
        let chart_of = |pictures: &[(u32, Vec<u8>)], c: &[f32; super::CHART]| -> (Vec<[u8; 2]>, Vec<bool>) {
            let (width, picture) = (pictures[c[24] as usize].0, &pictures[c[24] as usize].1);
            let (x, y) = (c[20] as u32, c[21] as u32);
            let (cw, ch) = (c[22] as u32 + 2 * GUTTER, c[23] as u32 + 2 * GUTTER);
            let mut out = Vec::with_capacity((cw * ch) as usize);
            let mut within = Vec::with_capacity((cw * ch) as usize);
            for ty in 0..ch {
                for tx in 0..cw {
                    let i = (((y + ty) * width + x + tx) * 4) as usize;
                    out.push([picture[i], picture[i + 1]]);
                    within.push(picture[i + 2] > 127);
                }
            }
            (out, within)
        };
        let mut out = PlacementGround::default();
        for c in &self.baked[&model_key].charts {
            let (mut texels, within) = chart_of(&traced_with, c);
            seen_spread(&mut texels, &within, c[22] as usize + 2 * GUTTER as usize);
            out.own.push(([c[22] as u32, c[23] as u32], texels.into_iter().flatten().collect()));
        }
        for (key, i, near) in &picked {
            for (c, (fi, f)) in self.baked[key].charts.iter().zip(near) {
                let ((with, within), (without, _)) = (chart_of(&traced_with, c), chart_of(&traced_without, c));
                let mut take: Vec<[u8; 2]> = with
                    .iter()
                    .zip(without)
                    .map(|(w, o)| {
                        let k = |w: u8, o: u8| if o == 0 { 0 } else { ((1.0 - w as f32 / o as f32).clamp(0.0, 1.0) * 255.0).round() as u8 };
                        [k(w[0], o[0]), k(w[1], o[1])]
                    })
                    .collect();
                seen_spread(&mut take, &within, c[22] as usize + 2 * GUTTER as usize);
                let take: Vec<u8> = take.into_iter().flatten().collect();
                // (A face it takes nothing of is left out.)
                if take.iter().all(|&t| t == 0) {
                    continue;
                }
                let n = if f.quad { 4 } else { 3 };
                out.rooms.push(RoomTake { room: rooms[*i].2.clone(), face: *fi, quad: f.quad, corners: f.corners[..n].to_vec(), size: [c[22] as u32, c[23] as u32], take });
            }
        }
        Some(out)
    }
}

/// A chart's texels (`width` a row) that lie within a shape (`within`) given their seen neighbours' value, ring after
/// ring from the seen ones (each the mean of its eight neighbours seen or given before); a chart with none seen is left.
pub(super) fn seen_spread(texels: &mut [[u8; 2]], within: &[bool], width: usize) {
    if width == 0 || within.iter().all(|&w| w) || !within.iter().any(|&w| w) {
        return;
    }
    let height = texels.len() / width;
    let mut known: Vec<bool> = within.iter().map(|&w| !w).collect();
    loop {
        let mut given = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let i = y * width + x;
                if known[i] {
                    continue;
                }
                let (mut sum, mut n) = ([0u32; 2], 0u32);
                for (dx, dy) in [(-1i64, -1i64), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                        continue;
                    }
                    let j = ny as usize * width + nx as usize;
                    if known[j] {
                        sum = [sum[0] + texels[j][0] as u32, sum[1] + texels[j][1] as u32];
                        n += 1;
                    }
                }
                if n > 0 {
                    given.push((i, [((sum[0] + n / 2) / n) as u8, ((sum[1] + n / 2) / n) as u8]));
                }
            }
        }
        if given.is_empty() {
            break;
        }
        for (i, v) in given {
            texels[i] = v;
            known[i] = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::seen_spread;

    #[test]
    fn texels_within_a_shape_take_their_seen_neighbours_value() {
        // A chart 5 by 5: the middle 3 by 3 lie within (dark as traced), the ring round them seen, one corner darker.
        let within: Vec<bool> = (0..25).map(|i| (1..=3).contains(&(i % 5)) && (1..=3).contains(&(i / 5))).collect();
        let mut texels: Vec<[u8; 2]> = within.iter().map(|&w| if w { [255, 255] } else { [100, 50] }).collect();
        texels[0] = [10, 10];
        seen_spread(&mut texels, &within, 5);
        // The first ring: each the mean of its seen neighbours; the middle: of the ring given before it.
        assert_eq!(texels[6], [82, 42]);
        assert_eq!(texels[8], [100, 50]);
        assert!((82..=100).contains(&texels[12][0]), "{:?}", texels[12]);
        assert!(texels.iter().all(|t| t[0] < 255));
        // A chart all within is left as traced.
        let mut all = vec![[255u8, 255u8]; 4];
        seen_spread(&mut all, &[true; 4], 2);
        assert_eq!(all, vec![[255, 255]; 4]);
    }
}
