// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The still models' grounding while playing (gpu::ground; the owner, Nov 22: "the save note, the items like health
//! pack, bullets, so on, they don't have any grounding effects around them", and "when I pick an item and it
//! disappears, the grounding effect in the picking should disappear also with it"): a model that stands still where
//! the game's own code places it has its grounding baked at the disc's conversion (`objects`, traced there with the
//! model standing in its rooms), and here it is only read and laid: its own faces' charts, and the room faces it
//! darkens charted again at its texel. The step it is taken or moves, it all goes; it comes back with it.
//!
//! **Nothing is traced or worked out while playing** (the owner, Nov 22: "in the game itself, there is no ray tracing
//! for the grounding effects"). A still placement's file is read off the drawing's thread the first step it stands
//! (`work`), found by its mesh and its place alone; one with no file gets nothing and is named once in the log, so
//! what the bake misses is known. The placements are asked for in a fixed order (by the mesh's name and its place) and
//! laid in the order asked, with the rooms (`Ground::lay_in_order`), so the atlas is laid out alike on every run.
//!
//! **Laid as charts of their own** (`Ground::lay_done`): the model's faces are charted in the atlas as baked, and each
//! room face it darkens is charted again at the object texel, the room's own baked texels read between, less what each
//! still model standing on it takes (takes of different models laid together as independent: what each leaves open,
//! multiplied); its corners' places point at the new chart while one of them stands and back at the room's own when
//! none does. Nothing more is read per pixel than the rooms' bake.
//!
//! **Still**: a model in the frame at one place (the game's own steps: a turn's 4096ths, a place's 256ths of a metre)
//! since a game step before this one, or back where it stood still before (what was laid for it is kept until the
//! atlas needs the room: `atlas`).
//!
//! Fixed numbers, ours: the placements read laid on the drawing's thread a frame at most (`LAID_A_FRAME`), and the
//! rooms' bakes the reader keeps (`KEPT_ROOMS`).

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use engine::assets::Mesh;
use engine::scene::{Frame, Transform};

use super::objects::{placement_file, read_placement};
use super::{GUTTER, Ground, Owner, PLACE_BYTES, RoomAt, RoomGround, Shapes, Surface, corner_place, read_room, room_file, surfaces};
use crate::device::Gpu;
use crate::resources::{MeshId, Resources};

/// The worked placements laid on the drawing's thread a frame at most.
pub(super) const LAID_A_FRAME: usize = 1;
/// The rooms' bakes the reader keeps at most (to read the room's own texels between for the faces charted again).
const KEPT_ROOMS: usize = 8;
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
}

fn key_of(place: u64, mesh: MeshId, world: &Transform) -> Key {
    Key {
        place,
        mesh,
        turn: std::array::from_fn(|i| (world.rotation[i / 3][i % 3] * 4096.0).round() as i32),
        at: world.translation.map(|t| (t * 256.0).round() as i32),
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
    own: Vec<[f32; 2]>,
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
    givers: HashMap<Target, Vec<Key>>,
    pub(super) worker: Option<(Sender<Job>, Receiver<Done>)>,
    /// The targets whose models came or went since they were last laid (placements laid: `Ground::lay_in_order`).
    dirty: HashSet<Target>,
}

impl Still {
    fn is_still(&self, s: &Seen) -> bool {
        s.frame == self.frames && (s.since == HELD || s.since != self.step)
    }
}

// ---- Off the drawing's thread ----

/// A still placement to read: the number it was asked with, its mesh (its record's name, or the record when kept in
/// memory, with its materials) and where it stands.
pub(super) struct Job {
    asked: u64,
    key: Key,
    name: String,
    world: Transform,
    surfaces: Arc<Vec<Surface>>,
    record: Option<Arc<Mesh>>,
    records: Option<PathBuf>,
}

/// A placement read: the number it was asked with, its faces' charts (corners, a quad, inside size) and how open each
/// texel is; the room faces it darkens (each with the room's own texels read between and what it takes).
pub(super) struct Done {
    pub(super) asked: u64,
    key: Key,
    name: String,
    world: Transform,
    model: Option<Charted>,
    faces: Vec<FaceTake>,
}

struct Charted {
    faces: Vec<([u32; 4], bool, [u32; 2])>,
    corners: usize,
    own: Vec<[f32; 2]>,
}

struct FaceTake {
    room: Arc<str>,
    face: u32,
    corners: Vec<u32>,
    size: [u32; 2],
    base: Vec<[f32; 2]>,
    take: Vec<[f32; 2]>,
}

/// What the reader keeps between placements: each mesh's shapes and each room's bake by name.
#[derive(Default)]
struct Kept {
    shapes: HashMap<String, Option<Arc<Shapes>>>,
    rooms: HashMap<String, Option<Arc<RoomGround>>>,
}

impl Kept {
    fn shapes(&mut self, job: &Job) -> Option<Arc<Shapes>> {
        if let Some(s) = self.shapes.get(&job.name) {
            return s.clone();
        }
        let mesh = match &job.record {
            Some(m) => Some(m.clone()),
            None => job
                .records
                .as_ref()
                .and_then(|d| engine::named::file_of(d, &job.name).ok())
                .and_then(|f| std::fs::read(f).ok())
                .and_then(|b| engine::named::decode::<Mesh>(&b).ok())
                .map(Arc::new),
        };
        let shapes = mesh.map(|m| Arc::new(Shapes::of(&m, &job.surfaces)));
        self.shapes.insert(job.name.clone(), shapes.clone());
        shapes
    }

    fn room(&mut self, name: &str, records: Option<&PathBuf>) -> Option<Arc<RoomGround>> {
        if let Some(r) = self.rooms.get(name) {
            return r.clone();
        }
        let room = records.and_then(|d| read_room(&room_file(d, name))).map(Arc::new);
        // (A few rooms kept, the walk's latest: a room's bake is megabytes.)
        if self.rooms.len() >= KEPT_ROOMS {
            self.rooms.clear();
        }
        self.rooms.insert(name.to_string(), room.clone());
        room
    }
}

fn worker() -> (Sender<Job>, Receiver<Done>) {
    let (jobs, asked) = channel::<Job>();
    let (sent, done) = channel::<Done>();
    let _ = std::thread::Builder::new().name("ground still".into()).spawn(move || {
        let mut kept = Kept::default();
        while let Ok(job) = asked.recv() {
            if sent.send(work(&job, &mut kept)).is_err() {
                break;
            }
        }
    });
    (jobs, done)
}

/// Texel `i` of a chart of inside `size` (gutter included, row after row): its face's share across and down
/// (trace.wgsl `cs_bake`: a gutter texel takes its edge's place).
fn share(size: [u32; 2], quad: bool, i: usize) -> (f32, f32) {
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

/// A still placement read (the module's words), off the drawing's thread.
fn work(job: &Job, kept: &mut Kept) -> Done {
    let mut done = Done { asked: job.asked, key: job.key, name: job.name.clone(), world: job.world, model: None, faces: Vec::new() };
    let records = job.records.as_ref();
    let stored = records.and_then(|d| read_placement(&placement_file(d, &job.name, &job.world), &job.name, &job.world));
    let (Some(stored), Some(shapes)) = (stored, kept.shapes(job)) else { return done };
    if stored.own.len() != shapes.faces.len() {
        return done;
    }
    let unpack = |t: &[u8]| -> Vec<[f32; 2]> { t.chunks_exact(2).map(|c| [c[0] as f32 / 255.0, c[1] as f32 / 255.0]).collect() };
    done.model = Some(Charted {
        faces: shapes.faces.iter().zip(&stored.own).map(|(f, (size, _))| (f.corners, f.quad, *size)).collect(),
        corners: shapes.corners,
        own: stored.own.iter().flat_map(|(_, t)| unpack(t)).collect(),
    });
    for r in &stored.rooms {
        let Some(room) = kept.room(&r.room, records) else { continue };
        done.faces.push(FaceTake {
            room: Arc::from(r.room.as_str()),
            face: r.face,
            corners: r.corners.clone(),
            size: r.size,
            base: room_base(&room, &r.corners, r.quad, r.size),
            take: unpack(&r.take),
        });
    }
    done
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
fn frame_keys(frame: &Frame, resources: &Resources) -> Vec<Option<Key>> {
    let place = {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        frame.place.hash(&mut h);
        h.finish()
    };
    frame.models.iter().map(|m| resources.mesh_known(m.mesh.as_str()).map(|id| key_of(place, id, &m.world))).collect()
}

impl Ground {
    /// The frame's still models' grounding: each frame model's places' start (`u32::MAX`: none: it moves, or is not
    /// laid yet), what was laid since (`Ground::lay_in_order`) and what is gone taken away this frame.
    pub(super) fn still_frame(&mut self, frame: &Frame, resources: &Resources) -> Vec<u32> {
        let still = &mut self.still;
        still.frames += 1;
        still.step = frame.clock.step;
        let keys = frame_keys(frame, resources);
        let (frames, step) = (still.frames, still.step);
        if still.held != Some(step) {
            still.held = None;
        }
        let since = if still.held.is_some() { HELD } else { step };
        for (m, key) in frame.models.iter().zip(&keys) {
            let Some(key) = key else { continue };
            // (A model back where it stood still before stands still at once: what was laid for it is kept.)
            let since = if still.placed.contains_key(key) { HELD } else { since };
            still
                .seen
                .entry(*key)
                .and_modify(|s| s.frame = frames)
                .or_insert_with(|| Seen { since, frame: frames, name: m.mesh.as_str().to_string(), world: m.world });
        }
        still.seen.retain(|_, s| s.frame == frames);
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
            let still = &mut self.still;
            let (sent, _) = still.worker.get_or_insert_with(worker);
            if sent.send(job).is_ok() {
                still.asked.insert(key);
                self.next_ask += 1;
            }
        }
    }

    /// What reading placement `key` needs, when its mesh and pictures are in (asked with the number `asked`).
    fn job(&self, key: Key, asked: u64, resources: &Resources) -> Option<Job> {
        let seen = self.still.seen.get(&key)?;
        resources.mesh(key.mesh)?;
        let surfaces = surfaces(key.mesh, resources)?;
        Some(Job {
            asked,
            key,
            name: seen.name.clone(),
            world: seen.world,
            surfaces: Arc::new(surfaces),
            record: resources.mesh_in_memory(key.mesh).map(Arc::new),
            records: resources.records_dir().map(|d| d.to_path_buf()),
        })
    }

    /// A placement read, laid: its charts placed and its corners' places written, and the room faces it darkens
    /// charted again; each target it touches laid again (`still_step`). One with no stored bake is named once in the log.
    pub(super) fn lay_done(&mut self, gpu: &Gpu, done: Done) {
        let key = done.key;
        self.still.asked.remove(&key);
        let Some(model) = done.model else {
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
        self.still.placed.insert(key, Placed { charts, places: start, corners, own: model.own, gives: Vec::new(), present: false });
        self.still.dirty.insert(Target::Model(key));
        for f in done.faces {
            let at = (f.room.clone(), f.face);
            if !self.still.faces.contains_key(&at) {
                let Some(chart) = self.place_chart(gpu, f.size[0] + 2 * GUTTER, f.size[1] + 2 * GUTTER, Owner::Face(f.room.clone(), f.face)) else { continue };
                self.still.faces.insert(at.clone(), Recharted { corners: f.corners, at: chart, size: f.size, base: f.base, kept: None });
            }
            let target = Target::Face(f.room, f.face);
            self.give(key, target.clone(), f.take);
            self.still.dirty.insert(target);
        }
    }

    fn give(&mut self, from: Key, to: Target, take: Vec<[f32; 2]>) {
        if let Some(p) = self.still.placed.get_mut(&from) {
            p.gives.push((to.clone(), take));
            self.still.givers.entry(to).or_default().push(from);
        }
    }

    /// Target `target` laid as the still models standing now leave it: what it is open to, less what each of them
    /// takes (a room face with none on it back on the room's own chart).
    fn lay_target(&mut self, target: &Target) {
        let texels: Option<Vec<u8>> = {
            let still = &self.still;
            let givers: Vec<&Vec<[f32; 2]>> = still
                .givers
                .get(target)
                .map(|g| {
                    g.iter()
                        .filter_map(|k| still.placed.get(k).filter(|p| p.present))
                        .flat_map(|p| p.gives.iter().filter(|(t, _)| t == target).map(|(_, take)| take))
                        .collect()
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
            if matches!(target, Target::Face(..)) && givers.is_empty() {
                None
            } else {
                let mut out = Vec::with_capacity(base.len() * 4);
                for (i, b) in base.iter().enumerate() {
                    let mut o = *b;
                    for g in &givers {
                        if let Some(t) = g.get(i) {
                            o[0] *= 1.0 - t[0];
                            o[1] *= 1.0 - t[1];
                        }
                    }
                    out.extend_from_slice(&[(o[0].clamp(0.0, 1.0) * 255.0).round() as u8, (o[1].clamp(0.0, 1.0) * 255.0).round() as u8, 0, 255]);
                }
                Some(out)
            }
        };
        match target {
            Target::Model(key) => {
                let (Some(texels), Some(p)) = (texels, self.still.placed.get(key)) else { return };
                let charts = p.charts.clone();
                let mut at = 0;
                for (corner, size) in charts {
                    let whole = [size[0] + 2 * GUTTER, size[1] + 2 * GUTTER];
                    let n = (whole[0] * whole[1]) as usize * 4;
                    self.texels_later(corner, whole, texels[at..at + n].to_vec());
                    at += n;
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
                        self.texels_later(at, [size[0] + 2 * GUTTER, size[1] + 2 * GUTTER], texels);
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
    pub(super) fn still_drawn(&mut self, frame: &Frame, resources: &Resources) {
        let mut layers: Vec<u32> = Vec::new();
        for key in frame_keys(frame, resources).into_iter().flatten() {
            let Some(p) = self.still.placed.get(&key) else { continue };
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
        self.blocks.give(p.places, p.corners);
        for (target, _) in p.gives {
            if let Some(g) = self.still.givers.get_mut(&target) {
                g.retain(|k| *k != key);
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
        for key in givers {
            self.placement_let_go(gpu, key);
        }
    }
}

