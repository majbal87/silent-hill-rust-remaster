// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The still models' grounding while playing (gpu::ground; the owner, Nov 22: "the save note, the items like health
//! pack, bullets, so on, they don't have any grounding effects around them", and "when I pick an item and it
//! disappears, the grounding effect in the picking should disappear also with it"): a model that stands still where
//! the game's own code places it has its grounding baked at the disc's conversion (`objects`, traced there with the
//! model standing in its rooms), and here it is only read and laid: its own faces' charts, and the room faces it
//! darkens charted again at its texel. The step it is taken or moves, it all goes; it comes back with it.
//!
//! **Nothing is traced or worked out while playing** (the owner, Nov 22: "in the game itself, there is no ray tracing
//! for the grounding effects"). A still placement's file is read off the drawing's thread (`work`) with the room it
//! stands in (`ahead`), or the first step it stands, found by its mesh and its place alone; one with no file gets nothing
//! and is named once in the log, so what the bake misses is known. The placements are asked for in a fixed order (by the mesh's name and its place) and
//! laid in the order asked, with the rooms (`Ground::lay_in_order`), so the atlas is laid out alike on every run.
//!
//! **Laid as charts of their own** (`Ground::lay_done`): the model's faces are charted in the atlas as baked, and each
//! room face it darkens is charted again at the object texel, the room's own baked texels read between, less what each
//! still model standing on it takes (takes of different models laid together as independent: what each leaves open,
//! multiplied); its corners' places point at the new chart while one of them stands and back at the room's own when
//! none does. Nothing more is read per pixel than the rooms' bake.
//!
//! **What must be found keeps being seen** (`keeps`; the owner, Dec 22, 2026: two keys needed to finish the game all but
//! vanished in an open mailbox and a car's open trunk; they keep about two thirds of their light). A thing the game says
//! so of (`Look::kept_seen`) whose better lit half keeps less than that, under the grounding's strengths, sky and way as
//! they are set, has its own shade made lighter by one share until that half keeps it: the shade keeps its shape, its
//! darkest place still the darkest. Its own faces' charts alone: what it lies in and on, and its shade there, are as
//! baked, and so is a thing that keeps more. Done after its faces laid on others of its own are shaded as those
//! (`shade_model`), so what is made lighter is the shade it is drawn with. The share is worked out once, as its file is
//! read, and again only when the settings it was worked for change.
//!
//! **Still**: a model in the frame at one place (the game's own steps: a turn's 4096ths, a place's 256ths of a metre)
//! since a game step before this one, or back where it stood still before (what was laid for it is kept until the
//! atlas needs the room: `atlas`).
//!
//! Fixed numbers, ours: the placements read laid on the drawing's thread a frame at most (`LAID_A_FRAME`), the
//! rooms' bakes the reader keeps (`KEPT_ROOMS`), and the share of its light a thing that must be found keeps (`SEEN`).

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

use engine::assets::Mesh;
use engine::looks::{GroundWay, Look};
use engine::scene::{Frame, Transform};

use super::ahead::{Ahead, for_the_card};
use super::objects::{PlacementGround, placement_file, placement_name, read_placement, read_stored};
use super::surface::{LaidFace, laid_faces, read_shaded, shade_model, takes};
use super::{Came, GUTTER, Ground, Owner, PLACE_BYTES, RoomAt, RoomGround, Shapes, Surface, Texels, corner_place};
use crate::device::Gpu;
use crate::renderer::LaidOnRoom;
use crate::resources::{MeshId, Resources};

/// The worked placements laid on the drawing's thread a frame at most (every one of a room, in its first picture).
pub(super) const LAID_A_FRAME: usize = 32;
/// The rooms' bakes the reader keeps at most (to read the room's own texels between for the faces charted again).
const KEPT_ROOMS: usize = 8;
/// A room's laid face's number among its faces (`Target::Face`): this and its first corner.
const LAID: u32 = 1 << 31;
/// A model seen since this step stands still whatever the step (a picture of a paused game: `Ground::settle`).
const HELD: u64 = u64::MAX;

/// A placement: the place, the mesh and where it stands, in the game's own steps (a turn's 4096ths, a place's 256ths
/// of a metre), so a still model blended between two steps keeps one key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key {
    place: u64,
    mesh: MeshId,
    turn: [i32; 9],
    at: [i32; 3],
    /// A thing that keeps being seen (`Look::kept_seen`).
    kept_seen: bool,
}

fn key_of(place: u64, mesh: MeshId, world: &Transform, kept_seen: bool) -> Key {
    Key {
        place,
        mesh,
        turn: std::array::from_fn(|i| (world.rotation[i / 3][i % 3] * 4096.0).round() as i32),
        at: world.translation.map(|t| (t * 256.0).round() as i32),
        kept_seen,
    }
}

/// A model in the frames: the step it was first seen there (`HELD`: still whatever the step), the frame it was last
/// seen in, and its mesh's name and place.
struct Seen {
    since: u64,
    frame: u64,
    name: String,
    world: Transform,
}

/// What a still model's grounding is laid on: a room face (its room's mesh name and its face) or a model.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Target {
    Face(Arc<str>, u32),
    Model(Key),
}

/// A placement read and laid: its faces' charts (first texel and inside size), where its corners' places begin, how
/// open each texel is (contact, sky), what it takes of the room faces it darkens, and whether it stands in the frame
/// now.
struct Placed {
    charts: Vec<([u32; 3], [u32; 2])>,
    places: u32,
    corners: u32,
    /// Its faces' corners (a triangle's last `u32::MAX`).
    faces: Vec<[u32; 4]>,
    /// Its stored file's name.
    file: String,
    own: Vec<[f32; 2]>,
    /// A thing that keeps being seen: the share of that shade it is drawn with, and what the grounding took as it was
    /// worked out (`keeps`).
    eased: Option<(Taking, f32)>,
    gives: Vec<(Target, Vec<[f32; 2]>)>,
    present: bool,
}

/// A room face charted again at the object texel: its room's corners, its chart, the room's own texels read between
/// (contact, sky), its corners' places as the room laid them (kept while they point at this chart).
struct Recharted {
    corners: Vec<u32>,
    at: [u32; 3],
    size: [u32; 2],
    base: Vec<[f32; 2]>,
    kept: Option<Vec<u8>>,
}

/// The still models' state on the drawing's thread.
#[derive(Default)]
pub(super) struct Still {
    frames: u64,
    step: u64,
    /// The step a picture of a paused game was asked at: models first seen in it stand still at once.
    held: Option<u64>,
    seen: HashMap<Key, Seen>,
    placed: HashMap<Key, Placed>,
    asked: HashSet<Key>,
    /// Placements with no stored bake, or whose mesh never comes (no grounding), and the meshes named in the log for
    /// it (once a place).
    never: HashSet<Key>,
    named: HashSet<(u64, String)>,
    faces: HashMap<(Arc<str>, u32), Recharted>,
    /// Each target's placements: whose, and which of what it gives.
    givers: HashMap<Target, Vec<(Key, usize)>>,
    /// The charts of the placements laid this step as worked off the drawing's thread (`Worked::ready`): taken as they are
    /// where nothing else changes them (`Ground::lay_target`).
    ready: HashMap<Target, ReadyAt>,
    /// The targets whose models came or went since they were last laid (placements laid: `Ground::lay_in_order`).
    dirty: HashSet<Target>,
    /// The corners reading a room's chart this picture (`Ground::lay_on_rooms`), by their number among the places, each
    /// with its own place, given back when it no longer does.
    lent: HashMap<u32, [u8; PLACE_BYTES as usize]>,
    /// What the grounding takes of a light as it is set now.
    taking: Taking,
}

impl Still {
    fn is_still(&self, s: &Seen) -> bool {
        s.frame == self.frames && (s.since == HELD || s.since != self.step)
    }
}

// ---- What must be found keeps being seen ----

/// The share of its light the better lit half of a thing that keeps being seen keeps at least (the owner's yes, Dec 22,
/// 2026, to the picture made with this number: "about two thirds").
const SEEN: f32 = 0.65;

/// What the grounding takes of a light as it is set (engine::looks): of the place's own light, of a carried light's or
/// a lamp's, how much the open sky counts, and whether only the shade where things meet is taken (the way Contact).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Taking {
    place: f32,
    light: f32,
    sky: f32,
    contact_alone: bool,
}

impl Taking {
    /// As `look` has it in a frame whose place has a light of its own (`lit`) or not (looks.rs `numbers`).
    pub(super) fn of(look: &Look, lit: bool) -> Taking {
        Taking { place: look.ground_strength, light: look.ground_light, sky: look.sky_at(lit), contact_alone: look.ground_way == GroundWay::Contact }
    }

    /// What is left of the light at a texel `t` (contact, sky), of whichever light keeps the least there: looks.wgsl
    /// `grounded` (its `bounced`, `taken` and `OPEN_ENOUGH`), nobody standing near.
    fn leaves(&self, t: [f32; 2]) -> f32 {
        let bounced = |open: f32| {
            if open >= 1.0 {
                return 1.0;
            }
            let albedo = 0.6;
            let (a, b, c) = (2.0404 * albedo - 0.3324, -4.7951 * albedo + 0.6417, 2.7552 * albedo + 0.6903);
            open.max(((a * open + b) * open + c) * open).clamp(0.0, 1.0)
        };
        let taken = |open: f32, strength: f32| (1.0 - strength * (1.0 - open)).max(0.0);
        let enough = |open: f32| (open / 0.98).min(1.0);
        let above = 1.0 - self.sky * (1.0 - t[1]);
        if self.contact_alone {
            let near = bounced(enough(t[0]));
            return (taken(near, self.place) * bounced(enough(above))).min(taken(near, self.light));
        }
        let open = bounced(enough(t[0] * above));
        taken(open, self.place.max(self.light))
    }
}

/// The shade `t` (contact, sky) with the share `k` of it left.
fn lighter(t: [f32; 2], k: f32) -> [f32; 2] {
    t.map(|v| 1.0 - k * (1.0 - v))
}

/// The share of its own shade (`own`: its charts' texels, one chart after the other, of inside sizes `sizes`) a thing is
/// drawn with, for the better lit half of it to keep `SEEN` of its light as the grounding takes it (`taking`): 1 where it
/// does as baked. (By the charts' inside texels: one covers as much of any face.)
fn keeps(sizes: impl Iterator<Item = [u32; 2]>, own: &[[f32; 2]], taking: &Taking) -> f32 {
    let g = GUTTER as usize;
    let mut half: Vec<([f32; 2], f32)> = Vec::new();
    let mut at = 0;
    for [w, h] in sizes.map(|s| s.map(|v| v as usize)) {
        let across = w + 2 * g;
        for row in (g..h + g).map(|y| at + y * across + g) {
            half.extend(own.get(row..row + w).unwrap_or(&[]).iter().map(|&t| (t, taking.leaves(t))));
        }
        at += across * (h + 2 * g);
    }
    half.sort_by(|a, b| b.1.total_cmp(&a.1));
    half.truncate(half.len().div_ceil(2));
    let mean = |k: f32| half.iter().map(|(t, _)| taking.leaves(lighter(*t, k))).sum::<f32>() / half.len() as f32;
    if half.is_empty() || mean(1.0) >= SEEN {
        return 1.0;
    }
    let (mut least, mut most) = (0.0, 1.0);
    for _ in 0..12 {
        let k = (least + most) / 2.0;
        if mean(k) >= SEEN {
            least = k;
        } else {
            most = k;
        }
    }
    least
}

// ---- Off the drawing's thread ----

/// A still placement to read: the number it was asked with, its mesh (its record's name, or the record when kept in
/// memory), where it stands, and what the grounding takes as it is set.
pub(super) struct Job {
    asked: u64,
    key: Key,
    taking: Taking,
    pub(super) name: String,
    pub(super) world: Transform,
    record: Option<Arc<Mesh>>,
}

impl Job {
    /// A thing that keeps being seen: its shade is worked with what the grounding takes as it is set.
    pub(super) fn kept_seen(&self) -> bool {
        self.key.kept_seen
    }

    /// The placement asked for, as `worked`.
    pub(super) fn done(self, worked: Worked) -> Done {
        Done { asked: self.asked, key: self.key, name: self.name, world: self.world, worked }
    }
}

/// A placement read: the number it was asked with, whose it is, and what was worked of it.
pub(super) struct Done {
    pub(super) asked: u64,
    key: Key,
    name: String,
    world: Transform,
    worked: Worked,
}

/// A placement as worked off the drawing's thread (`work`): its faces' charts (corners, a quad, inside size) and how open
/// each texel is (none: no bake for it); the room faces it darkens (each with the room's own texels read between and what
/// it takes); and those charts' texels ready for the card.
#[derive(Default)]
pub(super) struct Worked {
    model: Option<Charted>,
    faces: Vec<FaceTake>,
    ready: Option<Ready>,
}

impl Worked {
    /// The bytes it holds.
    pub(super) fn bytes(&self) -> u64 {
        let texels = self.model.as_ref().map_or(0, |m| m.own.len()) + self.faces.iter().map(|f| f.base.len() + f.take.len()).sum::<usize>();
        (texels * size_of::<[f32; 2]>()) as u64 + self.ready.as_ref().map_or(0, |r| r.texels.size())
    }
}

/// A placement's charts' texels as the atlas takes them, in a buffer the card copies from: its own faces' as baked, then
/// each room face's with it alone standing there; each where it begins and its rows' bytes.
struct Ready {
    texels: wgpu::Buffer,
    at: Vec<(u64, u32)>,
}

/// Placement `from`'s charts ready for one target.
struct ReadyAt {
    from: Key,
    texels: wgpu::Buffer,
    at: Vec<(u64, u32)>,
}

struct Charted {
    faces: Vec<([u32; 4], bool, [u32; 2])>,
    corners: usize,
    own: Vec<[f32; 2]>,
    eased: Option<(Taking, f32)>,
}

struct FaceTake {
    room: Arc<str>,
    face: u32,
    corners: Vec<u32>,
    size: [u32; 2],
    base: Vec<[f32; 2]>,
    take: Vec<[f32; 2]>,
}

/// A mesh's shapes and its faces laid on others of its own.
type ModelShapes = Arc<(Shapes, Vec<LaidFace>)>;
/// A room's bake, its laid faces shaded as the surfaces they lie on, and those.
pub(super) type RoomShades = Arc<(RoomGround, Arc<Vec<LaidFace>>)>;

/// What the reader keeps between placements: each mesh's shapes and each room's bake by name; and where the rooms' laid
/// faces are found as their meshes' loads left them (`ahead`).
pub(super) struct Kept {
    ahead: Arc<Ahead>,
    shapes: HashMap<String, ModelShapes>,
    rooms: HashMap<String, Option<RoomShades>>,
}

impl Kept {
    pub(super) fn new(ahead: Arc<Ahead>) -> Kept {
        Kept { ahead, shapes: HashMap::new(), rooms: HashMap::new() }
    }

    /// Mesh `name`'s shapes: of its record `record` when it is kept in memory, else read from `records`.
    fn shapes(&mut self, name: &str, record: Option<&Arc<Mesh>>, records: &Path) -> Option<ModelShapes> {
        if let Some(s) = self.shapes.get(name) {
            return Some(s.clone());
        }
        let mesh = match record {
            Some(m) => m.clone(),
            None => Arc::new(engine::named::decode::<Mesh>(&std::fs::read(engine::named::file_of(records, name).ok()?).ok()?).ok()?),
        };
        // (Its faces alone are read: whether a part is drawn flat is all they ask of its materials.)
        let surfaces: Vec<Surface> = mesh.materials.iter().map(|m| Surface { flat: m.flat, blended: true, cut: None }).collect();
        let shapes = Arc::new((Shapes::of(&mesh, &surfaces), laid_faces(&mesh)));
        self.shapes.insert(name.to_string(), shapes.clone());
        Some(shapes)
    }

    fn room(&mut self, name: &str, records: &Path) -> Option<RoomShades> {
        if let Some(r) = self.rooms.get(name) {
            return r.clone();
        }
        let room = read_shaded(records, name, self.ahead.laid(name)).map(Arc::new);
        self.keep(name, room.clone());
        room
    }

    /// Room `name`'s bake as its own reader read it, kept.
    pub(super) fn keep_room(&mut self, name: &str, room: RoomShades) {
        if !self.rooms.contains_key(name) {
            self.keep(name, Some(room));
        }
    }

    fn keep(&mut self, name: &str, room: Option<RoomShades>) {
        // (A few rooms kept, the walk's latest: a room's bake is megabytes.)
        if self.rooms.len() >= KEPT_ROOMS {
            self.rooms.clear();
        }
        self.rooms.insert(name.to_string(), room);
    }
}

/// The place among three corners' `at` by the weights `w` (of one chart: its layer is the first's).
fn blend(at: [[f32; 4]; 3], w: [f32; 3]) -> [f32; 4] {
    std::array::from_fn(|k| if k < 2 { at[0][k] * w[0] + at[1][k] * w[1] + at[2][k] * w[2] } else { at[0][k] })
}

/// Texel `i` of a chart of inside `size` (gutter included, row after row): its face's share across and down
/// (trace.wgsl `cs_bake`: a gutter texel takes its edge's place).
pub(super) fn share(size: [u32; 2], quad: bool, i: usize) -> (f32, f32) {
    let cw = (size[0] + 2 * GUTTER) as usize;
    let (tx, ty) = ((i % cw) as f32, (i / cw) as f32);
    let g = GUTTER as f32;
    let mut u = ((tx + 0.5 - g) / size[0] as f32).clamp(0.0, 1.0);
    let mut v = ((ty + 0.5 - g) / size[1] as f32).clamp(0.0, 1.0);
    if !quad && u + v > 1.0 {
        let s = u + v;
        u /= s;
        v /= s;
    }
    (u, v)
}

/// The still placement of `job` read from `records` (the module's words), off the drawing's thread.
pub(super) fn work(job: &Job, records: &Path, device: &wgpu::Device, kept: &mut Kept) -> Worked {
    let stored = read_placement(&placement_file(records, &job.name, &job.world), &job.name, &job.world);
    let shapes = kept.shapes(&job.name, job.record.as_ref(), records);
    let (Some(stored), Some(shapes)) = (stored, shapes) else { return Worked::default() };
    worked(&stored, &shapes, job.key.kept_seen.then_some(job.taking), records, device, kept).unwrap_or_default()
}

/// The still placement in the file `path`, read before the drawing asked for it (none: it cannot be, or not yet).
pub(super) fn work_ahead(path: &Path, records: &Path, device: &wgpu::Device, kept: &mut Kept) -> Option<Worked> {
    let (mesh, _, stored) = read_stored(path)?;
    let shapes = kept.shapes(&mesh, None, records)?;
    worked(&stored, &shapes, None, records, device, kept)
}

/// Placement `stored` of the mesh of `model`, worked; one that keeps being seen with what the grounding takes, `taking`.
fn worked(stored: &PlacementGround, model: &ModelShapes, taking: Option<Taking>, records: &Path, device: &wgpu::Device, kept: &mut Kept) -> Option<Worked> {
    let mut done = Worked::default();
    let (shapes, laid) = &**model;
    if stored.own.len() != shapes.faces.len() {
        return None;
    }
    let unpack = |t: &[u8]| -> Vec<[f32; 2]> { t.chunks_exact(2).map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0]).collect() };
    let faces: Vec<_> = shapes.faces.iter().zip(&stored.own).map(|(f, (size, _))| (f.corners, f.quad, *size)).collect();
    let mut own: Vec<[f32; 2]> = stored.own.iter().flat_map(|(_, t)| unpack(t)).collect();
    shade_model(&faces, &mut own, laid);
    let eased = taking.map(|taking| (taking, keeps(faces.iter().map(|f| f.2), &own, &taking)));
    done.model = Some(Charted { faces, corners: shapes.corners, own, eased });
    let mut rooms: Vec<(&str, RoomShades)> = Vec::new();
    for r in &stored.rooms {
        let Some(shades) = kept.room(&r.room, records) else { continue };
        let (room, laid) = &*shades;
        if rooms.iter().all(|x| x.0 != r.room) {
            rooms.push((&r.room, shades.clone()));
        }
        // (What was traced of a face laid on another is of its own place, under that one: `takes`.)
        if laid.iter().any(|l| l.corners[0] == r.corners[0]) {
            continue;
        }
        done.faces.push(FaceTake {
            room: Arc::from(r.room.as_str()),
            face: r.face,
            corners: r.corners.clone(),
            size: r.size,
            base: room_base(room, &r.corners, r.quad, r.size),
            take: unpack(&r.take),
        });
    }
    // The faces laid on those: charted again too, with what the model takes of the surface there.
    for (name, shades) in rooms {
        let (room, laid) = &*shades;
        let more: Vec<FaceTake> = {
            let taken: Vec<_> = done.faces.iter().filter(|f| &*f.room == name).map(|f| (f.corners.as_slice(), f.size, f.take.as_slice())).collect();
            let of = |(l, size, take): (&LaidFace, [u32; 2], Vec<[f32; 2]>)| {
                let quad = l.corners[3] != u32::MAX;
                let corners = l.corners[..if quad { 4 } else { 3 }].to_vec();
                // (Numbered apart from the bake's own faces, alike for every model: by its first corner.)
                FaceTake { room: Arc::from(name), face: LAID | l.corners[0], base: room_base(room, &corners, quad, size), corners, size, take }
            };
            takes(room, laid, &taken).into_iter().map(of).collect()
        };
        done.faces.extend(more);
    }
    done.ready = ready(device, &done);
    Some(done)
}

/// Charts' texels as the atlas takes them: `base` with the share `share` of its shade left, less each of `takes`.
fn laid_texels(base: &[[f32; 2]], share: f32, takes: &[&[[f32; 2]]]) -> Vec<[u8; 4]> {
    // (A share of 1 leaves a texel as it is, to the last bit.)
    let mut open: Vec<[f32; 2]> = if share < 1.0 { base.iter().map(|&b| lighter(b, share)).collect() } else { base.to_vec() };
    for take in takes {
        for (o, t) in open.iter_mut().zip(*take) {
            o[0] *= 1.0 - t[0];
            o[1] *= 1.0 - t[1];
        }
    }
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    open.into_iter().map(|o| [byte(o[0]), byte(o[1]), 0, 255]).collect()
}

/// The charts of `worked` ready for the card.
fn ready(device: &wgpu::Device, worked: &Worked) -> Option<Ready> {
    let model = worked.model.as_ref()?;
    let whole = |size: [u32; 2]| size.map(|s| s + 2 * GUTTER);
    let sizes = model.faces.iter().map(|f| whole(f.2)).chain(worked.faces.iter().map(|f| whole(f.size)));
    let mut bytes = 0;
    let at: Vec<(u64, u32)> = sizes
        .map(|[w, h]| {
            let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
            let from = bytes;
            bytes += (u64::from(row) * u64::from(h)).next_multiple_of(super::COPY_START);
            (from, row)
        })
        .collect();
    if bytes == 0 {
        return None;
    }
    let texels = for_the_card(device, bytes, |to| {
        let mut write = |(from, row): (u64, u32), size: [u32; 2], texels: &[[u8; 4]]| {
            let across = whole(size)[0] as usize;
            for (y, line) in texels.chunks_exact(across).enumerate() {
                to[from as usize + y * row as usize..][..across * 4].copy_from_slice(line.as_flattened());
            }
        };
        let own = laid_texels(&model.own, 1.0, &[]);
        let mut first = 0;
        for ((_, _, size), &at) in model.faces.iter().zip(&at) {
            let texels = whole(*size).iter().product::<u32>() as usize;
            write(at, *size, own.get(first..first + texels).unwrap_or(&[]));
            first += texels;
        }
        for (f, &at) in worked.faces.iter().zip(&at[model.faces.len()..]) {
            write(at, f.size, &laid_texels(&f.base, 1.0, &[&f.take]));
        }
    });
    Some(Ready { texels, at })
}

/// A room face's own baked texels read between onto its chart charted again (inside `size`), as the atlas reads
/// between texels (the face's corners' places in the room's picture, as `write_room` keeps them).
fn room_base(room: &RoomGround, corners: &[u32], quad: bool, size: [u32; 2]) -> Vec<[f32; 2]> {
    let place = |k: usize| corners.get(k).and_then(|c| room.places.get(*c as usize)).copied().unwrap_or([0.0, 0.0]);
    let (p0, p1, p2) = (place(0), place(1), place(2));
    let (w, h) = (p1[0] - p0[0], p2[1] - p0[1]);
    let at = |x: i64, y: i64| -> [f32; 2] {
        let x = x.clamp(0, room.width as i64 - 1) as usize;
        let y = y.clamp(0, room.height as i64 - 1) as usize;
        let i = (y * room.width as usize + x) * 2;
        [room.texels.get(i).copied().unwrap_or(255) as f32 / 255.0, room.texels.get(i + 1).copied().unwrap_or(255) as f32 / 255.0]
    };
    let whole = ((size[0] + 2 * GUTTER) * (size[1] + 2 * GUTTER)) as usize;
    (0..whole)
        .map(|i| {
            let (u, v) = share(size, quad, i);
            let x = p0[0] + u * w - 0.5;
            let y = p0[1] + v * h - 0.5;
            let (x0, y0) = (x.floor(), y.floor());
            let (fx, fy) = (x - x0, y - y0);
            let (x0, y0) = (x0 as i64, y0 as i64);
            let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
            std::array::from_fn(|k| (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy)
        })
        .collect()
}

// ---- On the drawing's thread ----

/// The frame's models' placements (none: a mesh not known yet).
pub(super) fn frame_keys(frame: &Frame, resources: &Resources) -> Vec<Option<Key>> {
    let place = {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        frame.place.hash(&mut h);
        h.finish()
    };
    frame.models.iter().map(|m| resources.mesh_known(m.mesh.as_str()).map(|id| key_of(place, id, &m.world, m.look.kept_seen))).collect()
}

impl Ground {
    /// The frame's models seen, and the placements of those newly still asked for.
    pub(super) fn still_seen(&mut self, frame: &Frame, keys: &[Option<Key>], resources: &Resources, look: &Look) {
        let still = &mut self.still;
        // (The settings changed: what is eased by them is laid again.)
        let taking = Taking::of(look, !frame.lights.is_empty());
        if still.taking != taking {
            still.taking = taking;
            still.dirty.extend(still.placed.iter().filter(|(_, p)| p.eased.is_some()).map(|(k, _)| Target::Model(*k)));
        }
        still.frames += 1;
        still.step = frame.clock.step;
        let (frames, step) = (still.frames, still.step);
        if still.held != Some(step) {
            still.held = None;
        }
        let since = if still.held.is_some() { HELD } else { step };
        for (m, key) in frame.models.iter().zip(keys) {
            let Some(key) = key else { continue };
            still.seen.entry(*key).and_modify(|s| s.frame = frames).or_insert_with(|| {
                // (A model back where it stood still before stands still at once: what was laid for it is kept.)
                Seen { since: if still.placed.contains_key(key) { HELD } else { since }, frame: frames, name: m.mesh.as_str().to_string(), world: m.world }
            });
        }
        still.seen.retain(|_, s| s.frame == frames);
        self.ask_still(resources);
    }

    /// The frame's still models' grounding: each frame model's places' start (`u32::MAX`: none: it moves, or is not
    /// laid yet), what was laid since (`Ground::lay_in_order`) and what is gone taken away this frame.
    pub(super) fn still_frame(&mut self, keys: &[Option<Key>], resources: &Resources) -> Vec<u32> {
        self.still_step(resources);
        let still = &self.still;
        keys.iter()
            .map(|k| {
                k.and_then(|k| still.placed.get(&k).filter(|p| p.present && !p.charts.is_empty()).map(|p| p.places)).unwrap_or(crate::looks::NO_PLACES)
            })
            .collect()
    }

    /// The models of the frame last drawn stand still from now on (a picture of a paused game: `settle`).
    pub(super) fn hold_still(&mut self) {
        self.still.held = Some(self.still.step);
        let frames = self.still.frames;
        for s in self.still.seen.values_mut() {
            if s.frame == frames {
                s.since = HELD;
            }
        }
    }

    /// The still placements not laid yet (asked, or waiting for what they need).
    pub(super) fn still_out(&self) -> usize {
        let s = &self.still;
        s.seen.iter().filter(|(k, seen)| s.is_still(seen) && !s.placed.contains_key(k) && !s.never.contains(k)).count()
    }

    /// One turn of the still models' work on the drawing's thread: placements newly still asked for, and each target
    /// whose models came or went (or whose placement was laid) laid again.
    pub(super) fn still_step(&mut self, resources: &Resources) {
        self.ask_still(resources);
        let mut dirty = std::mem::take(&mut self.still.dirty);
        // Who stands in the frame now.
        let still = &mut self.still;
        let mut changed = Vec::new();
        for (key, p) in still.placed.iter_mut() {
            let now = still.seen.get(key).is_some_and(|s| s.frame == still.frames && (s.since == HELD || s.since != still.step));
            if now != p.present {
                p.present = now;
                changed.push(*key);
            }
        }
        for key in changed {
            dirty.insert(Target::Model(key));
            for (t, _) in &self.still.placed[&key].gives {
                dirty.insert(t.clone());
            }
        }
        if dirty.is_empty() {
            return;
        }
        for target in dirty {
            self.lay_target(&target);
        }
        self.still.ready.clear();
    }

    /// Each still placement not asked for yet, asked when its mesh and pictures are in, in a fixed order (by the mesh's
    /// name and its place, never the map's): what is read is laid in the order asked (`Ground::lay_in_order`).
    fn ask_still(&mut self, resources: &Resources) {
        let still = &self.still;
        let mut wanted: Vec<(&str, Key)> = still
            .seen
            .iter()
            .filter(|(k, s)| still.is_still(s) && !still.placed.contains_key(k) && !still.asked.contains(k) && !still.never.contains(k))
            .map(|(k, s)| (s.name.as_str(), *k))
            .collect();
        wanted.sort_by(|a, b| (a.0, a.1.place, a.1.turn, a.1.at).cmp(&(b.0, b.1.place, b.1.turn, b.1.at)));
        let wanted: Vec<Key> = wanted.into_iter().map(|(_, k)| k).collect();
        for key in wanted {
            if resources.no_mesh(key.mesh) {
                self.still.never.insert(key);
                continue;
            }
            let Some(job) = self.job(key, self.next_ask, resources) else { continue };
            self.still.asked.insert(key);
            self.next_ask += 1;
            let done = match &self.ahead {
                Some(ahead) => ahead.ask_still(job, &self.stills.0),
                None => Some(job.done(Worked::default())),
            };
            if let Some(done) = done {
                self.came.insert(done.asked, Came::Still(done));
            }
        }
    }

    /// What reading placement `key` needs, when its mesh and pictures are in (asked with the number `asked`).
    fn job(&self, key: Key, asked: u64, resources: &Resources) -> Option<Job> {
        let seen = self.still.seen.get(&key)?;
        let mesh = resources.mesh(key.mesh)?;
        if mesh.materials.iter().filter_map(|m| m.picture).any(|p| resources.picture(p).is_none() && !resources.no_picture(p)) {
            return None;
        }
        Some(Job {
            asked,
            key,
            taking: self.still.taking,
            name: seen.name.clone(),
            world: seen.world,
            record: resources.mesh_in_memory(key.mesh).map(Arc::new),
        })
    }

    /// A placement read, laid: its charts placed and its corners' places written, and the room faces it darkens
    /// charted again; each target it touches laid again (`still_step`). One with no stored bake is named once in the log.
    pub(super) fn lay_done(&mut self, gpu: &Gpu, done: Done) {
        let key = done.key;
        self.still.asked.remove(&key);
        let Worked { model, faces: takes, ready } = done.worked;
        let Some(model) = model else {
            // (Named once a place: a held item stops with Harry at many spots.)
            if self.still.named.insert((key.place, done.name.clone())) {
                let t = done.world.translation;
                eprintln!("[ground] {} standing still at ({:.2}, {:.2}, {:.2}) m: no grounding baked for it", done.name, t[0], t[1], t[2]);
            }
            self.still.never.insert(key);
            return;
        };
        let mut charts = Vec::with_capacity(model.faces.len());
        let mut places = vec![[0.0f32; 4]; model.corners];
        for (corners, quad, size) in &model.faces {
            let Some(at) = self.place_chart(gpu, size[0] + 2 * GUTTER, size[1] + 2 * GUTTER, Owner::Placement(key)) else {
                // No room in the atlas now: read again next step.
                self.room.forget(&Owner::Placement(key));
                return;
            };
            charts.push((at, *size));
            for k in 0..(if *quad { 4 } else { 3 }) {
                if let Some(p) = places.get_mut(corners[k] as usize) {
                    *p = corner_place(at, *size, k);
                }
            }
        }
        let corners = places.len() as u32;
        let start = self.blocks.take(corners);
        self.put_places(gpu, start, &places);
        let faces = model.faces.iter().map(|(c, quad, _)| if *quad { *c } else { [c[0], c[1], c[2], u32::MAX] }).collect();
        self.still.placed.insert(key, Placed { charts, places: start, corners, faces, file: placement_name(&done.name, &done.world), own: model.own, eased: model.eased, gives: Vec::new(), present: false });
        self.still.dirty.insert(Target::Model(key));
        // (Each target's charts among those ready: the model's own, then a room face's each.)
        let ready_at = |at: std::ops::Range<usize>| ready.as_ref().and_then(|r| Some(ReadyAt { from: key, texels: r.texels.clone(), at: r.at.get(at)?.to_vec() }));
        let own = model.faces.len();
        self.still.ready.extend(ready_at(0..own).map(|r| (Target::Model(key), r)));
        for (n, f) in takes.into_iter().enumerate() {
            let at = (f.room.clone(), f.face);
            if !self.still.faces.contains_key(&at) {
                let Some(chart) = self.place_chart(gpu, f.size[0] + 2 * GUTTER, f.size[1] + 2 * GUTTER, Owner::Face(f.room.clone(), f.face)) else { continue };
                self.still.faces.insert(at.clone(), Recharted { corners: f.corners, at: chart, size: f.size, base: f.base, kept: None });
            }
            let target = Target::Face(f.room, f.face);
            if self.still.faces.get(&at).is_some_and(|face| face.size == f.size) {
                self.still.ready.extend(ready_at(own + n..own + n + 1).map(|r| (target.clone(), r)));
            }
            self.give(key, target.clone(), f.take);
            self.still.dirty.insert(target);
        }
    }

    /// The still models' faces laid on a room's face this picture (`on`: renderer.rs `laid_on`, `marks_on`) read their
    /// contact shade there: each whole face at the one place under its middle, in the room face's chart as it is laid now
    /// (charted again while something stands on it, or none while the room has none in). (Its own chart was traced where it
    /// really stands, under that face, and is dark.) A face laid on none any more reads its own chart again.
    pub(crate) fn lay_on_rooms(&mut self, gpu: &Gpu, frame: &Frame, resources: &Resources, on: &[LaidOnRoom]) {
        if on.is_empty() && self.still.lent.is_empty() {
            return;
        }
        let keys = frame_keys(frame, resources);
        let mut now: HashMap<u32, [u8; PLACE_BYTES as usize]> = HashMap::new();
        for l in on {
            let Some(key) = keys.get(l.model).copied().flatten() else { continue };
            let (Some(p), Some(mesh), Some(room)) = (self.still.placed.get(&key).filter(|p| p.present), resources.mesh(key.mesh), frame.rooms.get(l.at.room)) else { continue };
            let place = match self.rooms.get(room.mesh.as_str()) {
                Some(RoomAt::In { places, .. }) => blend(l.at.corners.map(|c| self.place_of(places + c)), l.at.weights),
                _ => [0.0, 0.0, -1.0, 0.0],
            };
            let bytes = std::array::from_fn(|i| place[i / 4].to_le_bytes()[i % 4]);
            let own = |c: u32| mesh.units.get(c as usize) == Some(&(l.unit + 1));
            for &c in p.faces.iter().filter(|f| f.iter().any(|&c| own(c))).flatten().filter(|&&c| c < p.corners) {
                // (A quad's halves are two units: the first's place for both, or the shade runs from one to the other.)
                now.entry(p.places + c).or_insert(bytes);
            }
        }
        let back: Vec<u32> = self.still.lent.keys().copied().filter(|n| !now.contains_key(n)).collect();
        for n in back {
            if let Some(own) = self.still.lent.remove(&n) {
                self.set_place(n, own);
            }
        }
        for (n, bytes) in now {
            if let Some(before) = self.set_place(n, bytes) {
                self.still.lent.entry(n).or_insert(before);
            }
        }
        self.flush_places(gpu);
    }

    /// Place `n` (four numbers) as it is now.
    pub(super) fn place_of(&self, n: u32) -> [f32; 4] {
        let at = (n as u64 * PLACE_BYTES) as usize;
        std::array::from_fn(|k| self.places_bytes.get(at + k * 4..at + k * 4 + 4).map_or(0.0, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])))
    }

    /// Place `n` made `bytes`, to be written with the others changed (`flush_places`); what it was, where that is other.
    pub(super) fn set_place(&mut self, n: u32, bytes: [u8; PLACE_BYTES as usize]) -> Option<[u8; PLACE_BYTES as usize]> {
        let r = (n as u64 * PLACE_BYTES) as usize..((n + 1) as u64 * PLACE_BYTES) as usize;
        let was: [u8; PLACE_BYTES as usize] = self.places_bytes.get(r.clone())?.try_into().ok()?;
        if was == bytes {
            return None;
        }
        self.places_bytes[r.clone()].copy_from_slice(&bytes);
        self.places_changed(r);
        Some(was)
    }

    fn give(&mut self, from: Key, to: Target, take: Vec<[f32; 2]>) {
        if let Some(p) = self.still.placed.get_mut(&from) {
            self.still.givers.entry(to.clone()).or_default().push((from, p.gives.len()));
            p.gives.push((to, take));
        }
    }

    /// Target `target` laid as the still models standing now leave it: what it is open to, less what each of them
    /// takes (a room face with none on it back on the room's own chart); a thing that keeps being seen with the share of
    /// its shade it is drawn with (`keeps`).
    fn lay_target(&mut self, target: &Target) {
        let taking = self.still.taking;
        let mut share = 1.0;
        if let Target::Model(key) = target
            && let Some(p) = self.still.placed.get_mut(key).filter(|p| p.present)
            && let Some((worked, k)) = &mut p.eased
        {
            if *worked != taking {
                (*worked, *k) = (taking, keeps(p.charts.iter().map(|c| c.1), &p.own, &taking));
            }
            share = *k;
        }
        let ready = self.still.ready.remove(target);
        // (Its charts one after the other: each where it is ready, or its texels made here.)
        enum Made {
            Here(Vec<[u8; 4]>),
            Ready(ReadyAt),
        }
        let texels: Option<Made> = {
            let still = &self.still;
            let givers: Vec<&[[f32; 2]]> = still
                .givers
                .get(target)
                .map(|g| {
                    g.iter().filter_map(|(k, n)| still.placed.get(k).filter(|p| p.present).and_then(|p| p.gives.get(*n)).map(|(_, take)| take.as_slice())).collect()
                })
                .unwrap_or_default();
            let base: &[[f32; 2]] = match target {
                Target::Model(key) => match still.placed.get(key).filter(|p| p.present) {
                    Some(p) => &p.own,
                    None => return,
                },
                Target::Face(room, face) => match still.faces.get(&(room.clone(), *face)) {
                    Some(f) => &f.base,
                    None => return,
                },
            };
            // (As worked off this thread where it is just that: the model's own as baked, or a room face with the one it was
            // worked for alone on it.)
            let alone = match target {
                Target::Model(_) => share >= 1.0 && givers.is_empty(),
                Target::Face(..) => givers.len() == 1,
            };
            match ready.filter(|r| alone && still.placed.get(&r.from).is_some_and(|p| p.present)) {
                _ if matches!(target, Target::Face(..)) && givers.is_empty() => None,
                Some(ready) => Some(Made::Ready(ready)),
                None => Some(Made::Here(laid_texels(base, share, &givers))),
            }
        };
        let chart = |n: usize, at: usize, whole: [u32; 2], texels: &Made| match texels {
            Made::Here(t) => Texels::Here(t[at..at + (whole[0] * whole[1]) as usize].to_vec()),
            Made::Ready(r) => Texels::Ready(r.texels.clone(), r.at[n].0, r.at[n].1),
        };
        match target {
            Target::Model(key) => {
                let (Some(texels), Some(p)) = (texels, self.still.placed.get(key)) else { return };
                let charts = p.charts.clone();
                let mut at = 0;
                for (n, (corner, size)) in charts.into_iter().enumerate() {
                    let whole = [size[0] + 2 * GUTTER, size[1] + 2 * GUTTER];
                    self.texels_later(corner, whole, chart(n, at, whole, &texels));
                    at += (whole[0] * whole[1]) as usize;
                }
            }
            Target::Face(room, face) => {
                let Some(RoomAt::In { places: start, .. }) = self.rooms.get(&**room).copied() else { return };
                let at_face = (room.clone(), *face);
                let Some(f) = self.still.faces.get(&at_face) else { return };
                let (at, size, corners, pointed) = (f.at, f.size, f.corners.clone(), f.kept.is_some());
                let range = |c: u32| ((start + c) as u64 * PLACE_BYTES) as usize..((start + c + 1) as u64 * PLACE_BYTES) as usize;
                match texels {
                    None => {
                        // None stands on it: the room's own chart again.
                        let Some(kept) = self.still.faces.get_mut(&at_face).and_then(|f| f.kept.take()) else { return };
                        for (k, c) in corners.iter().enumerate() {
                            let r = range(*c);
                            self.places_bytes[r.clone()].copy_from_slice(&kept[k * 16..k * 16 + 16]);
                            self.places_changed(r);
                        }
                    }
                    Some(texels) => {
                        let whole = [size[0] + 2 * GUTTER, size[1] + 2 * GUTTER];
                        self.texels_later(at, whole, chart(0, 0, whole, &texels));
                        if !pointed {
                            let kept: Vec<u8> = corners.iter().flat_map(|c| self.places_bytes[range(*c)].to_vec()).collect();
                            for (k, c) in corners.iter().enumerate() {
                                let r = range(*c);
                                let bytes: Vec<u8> = corner_place(at, size, k).iter().flat_map(|v| v.to_le_bytes()).collect();
                                self.places_bytes[r.clone()].copy_from_slice(&bytes);
                                self.places_changed(r);
                            }
                            if let Some(f) = self.still.faces.get_mut(&at_face) {
                                f.kept = Some(kept);
                            }
                        }
                    }
                }
            }
        }
    }

    /// The layers the frame's still placements are drawn from, marked drawn (before anything is laid this frame, so
    /// nothing drawn is let go to make room): each placement's charts and the room faces it darkens.
    pub(super) fn still_drawn(&mut self, keys: &[Option<Key>]) {
        let mut layers: Vec<u32> = Vec::new();
        for key in keys.iter().flatten() {
            let Some(p) = self.still.placed.get(key) else { continue };
            layers.extend(p.charts.iter().map(|(at, _)| at[2]));
            for (t, _) in &p.gives {
                if let Target::Face(room, face) = t
                    && let Some(f) = self.still.faces.get(&(room.clone(), *face))
                {
                    layers.push(f.at[2]);
                }
            }
        }
        for layer in layers {
            self.room.drawn(layer, self.frame);
        }
    }

    /// Room `name` laid (again): the room faces charted again on it laid on its corners while a still model stands.
    pub(super) fn room_laid(&mut self, name: &str) {
        let faces: Vec<Target> = self.still.faces.keys().filter(|(r, _)| &**r == name).map(|(r, f)| Target::Face(r.clone(), *f)).collect();
        for t in faces {
            self.lay_target(&t);
        }
    }

    /// Room `name` let go from the atlas: its faces charted again let go with it (and the placements on them).
    pub(super) fn room_let_go(&mut self, gpu: &Gpu, name: &str) {
        let faces: Vec<(Arc<str>, u32)> = self.still.faces.keys().filter(|(r, _)| &**r == name).cloned().collect();
        for (room, face) in faces {
            self.face_let_go(gpu, &room, face);
        }
    }

    /// Placement `key` let go (its charts' layer emptied, or a room face it darkens let go): its places given back,
    /// what it gave taken off (a room face with none left on its room's own chart again). Read again when it stands
    /// again.
    pub(super) fn placement_let_go(&mut self, gpu: &Gpu, key: Key) {
        self.room.forget(&Owner::Placement(key));
        let Some(p) = self.still.placed.remove(&key) else { return };
        if let Some(ahead) = &self.ahead {
            ahead.still_let_go(&p.file);
        }
        self.still.lent.retain(|&n, _| !(p.places..p.places + p.corners).contains(&n));
        self.blocks.give(p.places, p.corners);
        for (target, _) in p.gives {
            if let Some(g) = self.still.givers.get_mut(&target) {
                g.retain(|(k, _)| *k != key);
            }
            if let Target::Face(room, face) = &target
                && self.still.givers.get(&target).is_none_or(|g| g.is_empty())
            {
                self.face_let_go(gpu, room, *face);
            } else {
                self.lay_target(&target);
            }
        }
    }

    /// Room face (`room`, `face`) charted again let go: its room's corners pointed back at the room's own chart (while
    /// the room is laid), and the placements on it let go.
    pub(super) fn face_let_go(&mut self, gpu: &Gpu, room: &Arc<str>, face: u32) {
        self.room.forget(&Owner::Face(room.clone(), face));
        let Some(f) = self.still.faces.remove(&(room.clone(), face)) else { return };
        if let (Some(kept), Some(RoomAt::In { places: start, .. })) = (f.kept, self.rooms.get(&**room).copied()) {
            for (k, c) in f.corners.iter().enumerate() {
                let r = ((start + c) as u64 * PLACE_BYTES) as usize..((start + c + 1) as u64 * PLACE_BYTES) as usize;
                self.places_bytes[r.clone()].copy_from_slice(&kept[k * 16..k * 16 + 16]);
                self.places_changed(r);
            }
        }
        let givers = self.still.givers.remove(&Target::Face(room.clone(), face)).unwrap_or_default();
        for (key, _) in givers {
            self.placement_let_go(gpu, key);
        }
    }
}

