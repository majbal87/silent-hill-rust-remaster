// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The renderer's lasting resources: meshes, pictures and skeletons by our record names (engine::assets, read through
//! engine::named), each read once and put on the card once by loader threads of their own (never the game's thread,
//! never the drawing's: the drawing only files what comes in under its lasting id). Nothing is put on the card again
//! per frame.
//!
//! The game's loads ask for the records it will draw where it reads their files (`Reader`, engine::loads `Drawing`),
//! and the step boundary waits for those, so they are on the card before the picture that names them. A mesh read
//! brings its pictures: it counts as in only once they are asked too. A thing named in a frame that no load asked for
//! is asked then and left out of that frame's picture; it appears once it is in, and nothing waits for it. The game's
//! 2D pictures (engine::draw2d `Textures`) are put on the card once when the canvas adds them, and let go when it
//! removes them.
//!
//! A picture is a texture array on the card: one layer per colour row, 8-bit red, green and blue as the disc reader
//! wrote them and the texel's mark in alpha (clear, see-through, solid), read texel by texel (nearest, never smoothed).
//! A 3D picture's marks are kept here too, so the renderer can tell once per mesh part whether any texel it can reach
//! is cut out (`Resources::part_whole`): a part with none is drawn without the cut, and the card skips its hidden
//! pixels before shading them. Likewise whether any texel a draw can reach is solid (`GpuPicture::any_solid`): a
//! draw of the solid texels alone that can reach none writes nothing, and is left out.
//!
//! A finer picture handed in (`set_finer`; docs/notes/clear-textures-hook.md): SH Studio's Clear Textures page hands
//! in one colour row of a 3D picture made finer, and the renderer draws it in place of that row while it is there.
//! The game hands none in: every picture is its own, exactly.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use engine::assets::{Material, Mesh, MeshPart, Picture, Skeleton};
use engine::draw2d::{self, TexId, TextureChange, Textures};
use engine::scene::Blend;

use crate::device::Gpu;
use crate::ground::ahead::{self, Ahead};
use crate::ground::room_file;
use crate::ground::surface::{LaidFace, laid_of};

/// A mesh on the card, by a lasting number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshId(pub u32);

/// A picture on the card, by a lasting number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PictureId(pub u32);

/// A skeleton kept, by a lasting number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SkeletonId(pub u32);

/// The bytes of one corner on the card: place (3 x f32), facing (3 x f32), texel place (2 x f32), shade (4 x u8),
/// bone (u32), its stack (u32).
pub const CORNER_BYTES: u64 = 44;
/// Where a corner's bone is among its bytes (an effect's corner names its draw's record there instead).
pub const CORNER_BONE_AT: usize = 36;

/// The corners' layout for the scene's shaders.
pub const CORNER_ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
    0 => Float32x3,
    1 => Float32x3,
    2 => Float32x2,
    3 => Unorm8x4,
    4 => Uint32,
    5 => Uint32,
];

/// One corner as the scene's shaders read it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corner {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub place: [f32; 2],
    pub shade: [u8; 4],
    pub bone: u32,
    /// How many half steps nearer it is drawn, in depth only (`stack_words`): two for each face lying in its face's
    /// plane the game draws before it (`Mesh::stacks`), and one more for the fourth corner of a quad folded flat on
    /// itself (`folded_flat`); and above its low 8 bits, its face's sheet plus one (`Flat::sheet`; 0: none).
    pub stack: u32,
}

impl Corner {
    pub fn write(&self, out: &mut Vec<u8>) {
        let mut words = [[0u8; 4]; CORNER_BYTES as usize / 4];
        let floats = self.position.iter().chain(&self.normal).chain(&self.place).map(|v| v.to_le_bytes());
        for (word, v) in words.iter_mut().zip(floats.chain([self.shade, self.bone.to_le_bytes(), self.stack.to_le_bytes()])) {
            *word = v;
        }
        out.extend_from_slice(words.as_flattened());
    }
}

/// How a material is drawn, its picture found.
#[derive(Clone, Debug)]
pub struct GpuMaterial {
    /// The picture, or None for a part with no picture (drawn in its shades alone).
    pub picture: Option<PictureId>,
    pub layer: u32,
    pub blend: Blend,
    pub see_through: bool,
    /// The game dithers it (laid 4 lower: scene.wgsl `laid`).
    pub dither: bool,
    /// The view depth of its fixed place of the game's drawing order (`Material::ordered_at`; 0: its own depth).
    pub ordered_at: f32,
    /// Drawn flat: its corners' own colour, no light, no fog (`Material::flat`).
    pub flat: bool,
}

/// A mesh on the card.
pub struct GpuMesh {
    pub corners: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    /// Its corners and each corner's face, as the shaders test the original's facing rule (facing.wgsl).
    pub faces: wgpu::BindGroup,
    pub parts: Vec<MeshPart>,
    pub materials: Vec<GpuMaterial>,
    pub bounds: [f32; 6],
    /// Its corners name bones of their own (a bent mesh's joints); otherwise the whole mesh takes its part's bone.
    pub own_bones: bool,
    /// Each part's texel places: least u, least v, most u, most v (None: a part with no corners).
    pub part_places: Vec<Option<[f32; 4]>>,
    /// The planes its faces lie in, for faces of two things lying in one plane (renderer.rs `InPlane`).
    pub flats: Vec<Flat>,
    /// How many sheets its faces make (`Flat::sheet`): each corner names its face's (scene.wgsl `stack_of`).
    pub sheets: u32,
    /// Each part's box around its corners, as `bounds` (None: a part with no corners).
    pub part_bounds: Vec<Option<[f32; 6]>>,
    /// Its marks' faces (`marks_of`), for the marks' rule between things (renderer.rs `marks_on`).
    pub marks: Vec<Mark>,
    /// Each corner on the card's unit plus one (0: none), as its `stack` names it (`flats_laid`).
    pub units: Vec<u32>,
    /// Its parts with no picture that hold a solid thing all the same (`solid_with_no_picture`).
    pub solid_bare: Vec<bool>,
    /// Each part's cut-out check, made once its picture is in (`Resources::part_whole`).
    part_checks: Vec<Cell<u8>>,
}

/// `GpuMesh::part_checks`: each texel mode's check made, and its answer (every reachable texel drawn).
const CHECKED: [u8; 2] = [1, 4];
const WHOLE: [u8; 2] = [2, 8];

/// A picture on the card.
pub struct GpuPicture {
    pub group: wgpu::BindGroup,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    /// A 2D finer picture's texels across and down to each texel of the game's (draw2d `Textures::add_finer`); 1, 1
    /// for every other picture.
    pub detail: [u32; 2],
    /// Each texel's mark as the shaders read it (`MARK_CLEAR`, `MARK_SEE_THROUGH`, `MARK_SOLID`), layer after layer:
    /// kept for 3D pictures only (empty for the 2D ones).
    marks: Arc<[u8]>,
    /// Whether a span of a layer's texels holds a solid one (`any_solid`): each span looked at once, the first time a
    /// draw reaches it, and kept (a picture's texels never change once it is in).
    solid_in: RefCell<HashMap<(u32, [i64; 4]), bool>>,
}

/// A 3D picture's marks as kept (`GpuPicture`), shared: what the grounding reads of a picture off the drawing's
/// thread (gpu::ground's still models).
#[derive(Clone)]
pub(crate) struct Marks {
    width: u32,
    height: u32,
    layers: u32,
    marks: Arc<[u8]>,
}

/// One colour row (`layer`) of the 3D picture `picture` handed in finer (`Resources::set_finer`): a picture of one
/// layer on the card, `detail` of its texels across and down to each of the game's.
pub struct FinerPicture {
    pub picture: PictureId,
    pub layer: u32,
    pub group: wgpu::BindGroup,
    pub detail: u32,
}

/// The most texels across and down a finer picture has to each of the game's.
pub const FINEST: u32 = 8;

/// A texel's mark from its alpha byte, as the shaders take it (alpha / 255 below 0.25 clear, below 0.75 see-through).
const MARK_CLEAR: u8 = 0;
const MARK_SEE_THROUGH: u8 = 1;
const MARK_SOLID: u8 = 2;

fn mark_of(alpha: u8) -> u8 {
    match alpha {
        0..=63 => MARK_CLEAR,
        64..=191 => MARK_SEE_THROUGH,
        _ => MARK_SOLID,
    }
}

impl GpuPicture {
    /// Every texel of `layer` that a shape with texel places in `places` (least u, v, most u, v) can reach is drawn:
    /// none clear, or (`solid_only`) every one solid. A texel past the places' box by one is counted too (the
    /// shaders take the texel under the place, clamped to the picture), so a true answer is never wrong.
    pub fn all_drawn(&self, layer: u32, places: [f32; 4], solid_only: bool) -> bool {
        let Some([x0, y0, x1, y1]) = self.reached(layer, places) else { return false };
        let (w, h) = (self.width as i64, self.height as i64);
        let layer_start = layer as usize * (w * h) as usize;
        (y0..=y1).all(|y| {
            let row = layer_start + (y * w) as usize;
            self.marks[row + x0 as usize..=row + x1 as usize].iter().all(|&m| if solid_only { m == MARK_SOLID } else { m != MARK_CLEAR })
        })
    }

    /// Some texel of `layer` that a shape with texel places in `places` (least u, v, most u, v) can reach is solid, as
    /// `all_drawn` reaches them (a texel past the places' box by one counted too), so a draw of its solid texels can
    /// write a pixel; true where that is not known (no marks kept, a layer it lacks, a place not finite). Each span is
    /// looked at once and its answer kept (`solid_in`).
    pub fn any_solid(&self, layer: u32, places: [f32; 4]) -> bool {
        let Some(span) = self.reached(layer, places) else { return true };
        if let Some(&known) = self.solid_in.borrow().get(&(layer, span)) {
            return known;
        }
        let [x0, y0, x1, y1] = span;
        let (w, h) = (self.width as i64, self.height as i64);
        let layer_start = layer as usize * (w * h) as usize;
        let any = (y0..=y1).any(|y| {
            let row = layer_start + (y * w) as usize;
            self.marks[row + x0 as usize..=row + x1 as usize].contains(&MARK_SOLID)
        });
        self.solid_in.borrow_mut().insert((layer, span), any);
        any
    }

    /// The texels of `layer` a shape with texel places in `places` can reach (least x, y, most x, y, each included):
    /// the places' box and one texel more each way (the shaders take the texel under the place, or an effect's nearest
    /// to it, clamped to the picture). None where the marks cannot tell (none kept, a layer it lacks, a place not
    /// finite).
    fn reached(&self, layer: u32, places: [f32; 4]) -> Option<[i64; 4]> {
        if layer >= self.layers || self.marks.is_empty() || places.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let (w, h) = (self.width as i64, self.height as i64);
        let span = |least: f32, most: f32, size: i64| ((least.floor() as i64 - 1).clamp(0, size - 1), (most.floor() as i64 + 1).clamp(0, size - 1));
        let (x0, x1) = span(places[0], places[2], w);
        let (y0, y1) = span(places[1], places[3], h);
        Some([x0, y0, x1, y1])
    }

    /// (The looks' grounding: gpu::ground.) The share of the texels of `layer` within the texel places' box `places`
    /// (least u, v, most u, v) that are cut out (clear); 0 for a picture whose marks are not kept.
    pub fn clear_share(&self, layer: u32, places: [f32; 4]) -> f32 {
        self.marks().clear_share(layer, places)
    }

    /// Its marks, shared.
    pub(crate) fn marks(&self) -> Marks {
        Marks { width: self.width, height: self.height, layers: self.layers, marks: self.marks.clone() }
    }
}

impl Marks {
    /// The share of the texels of `layer` within the texel places' box `places` (least u, v, most u, v) that are cut
    /// out (clear); 0 for a picture whose marks are not kept.
    pub fn clear_share(&self, layer: u32, places: [f32; 4]) -> f32 {
        if layer >= self.layers || self.marks.is_empty() || places.iter().any(|v| !v.is_finite()) {
            return 0.0;
        }
        let (w, h) = (self.width as i64, self.height as i64);
        let span = |least: f32, most: f32, size: i64| (least.floor().clamp(0.0, (size - 1) as f32) as i64, (most.ceil() as i64 - 1).clamp(0, size - 1));
        let (x0, x1) = span(places[0], places[2], w);
        let (y0, y1) = span(places[1], places[3], h);
        let layer_start = layer as usize * (w * h) as usize;
        let (mut clear, mut all) = (0usize, 0usize);
        for y in y0..=y1 {
            let row = layer_start + (y * w) as usize;
            for &m in &self.marks[row + x0 as usize..=row + x1.max(x0) as usize] {
                clear += (m == MARK_CLEAR) as usize;
                all += 1;
            }
        }
        if all == 0 { 0.0 } else { clear as f32 / all as f32 }
    }
}

/// A skeleton kept: its rest pose on the card (12 numbers a bone, as the record holds it) and its parents.
pub struct GpuSkeleton {
    pub parents: Vec<i16>,
    pub rest: wgpu::Buffer,
}

enum Slot<T> {
    /// Asked for, not in yet.
    Wanted,
    Ready(T),
    /// No such record, or one that could not be read: never asked again.
    Missing,
}

impl<T> Slot<T> {
    fn ready(&self) -> Option<&T> {
        match self {
            Slot::Ready(t) => Some(t),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Mesh,
    Picture,
    Skeleton,
}

/// What the loader brought, on the card already: a mesh (its materials' pictures still by name, and a room's faces laid on
/// others of its own: none for a mesh with no baked grounding of a room's), a picture, a skeleton.
enum Brought {
    Mesh(GpuMesh, Vec<Material>, Option<Vec<LaidFace>>),
    Picture(GpuPicture),
    Skeleton(GpuSkeleton),
}

struct Loader {
    asks: Reader,
    brought: Receiver<(Kind, Arc<str>, Option<Brought>)>,
}

/// The card as the loader threads put things on it: the device, its queue, the layout of a picture's bind group.
#[derive(Clone)]
struct Card {
    device: wgpu::Device,
    queue: wgpu::Queue,
    picture_layout: wgpu::BindGroupLayout,
    face_layout: wgpu::BindGroupLayout,
}

/// Who asked a record of the loader threads: the game's loads (with the file it comes from: the step boundary waits for
/// it) or the drawing itself (a thing named that no load asked: it is left out until in, and nothing waits for it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    Loads,
    Drawing,
}

/// A record asked of the loader threads: whether a load asked it, whether it is brought, and (a mesh brought) the
/// pictures it brought with it.
struct AskedRecord {
    by: By,
    brought: bool,
    pictures: Vec<Arc<str>>,
}

/// The records asked of the loader threads, by the drawing or the game's loads alike: each name once.
#[derive(Default)]
struct Asked {
    records: HashMap<(Kind, Arc<str>), AskedRecord>,
    /// Asked by the loads and not brought yet: what the step boundary waits for.
    for_loads: usize,
    /// Asked by either and not brought yet (less `for_loads`: what a check's run waits for after a picture).
    out: usize,
}

impl Asked {
    /// Record `name` of `kind` now counted as the loads' (and, a mesh brought already, the pictures it brought).
    fn for_loads(&mut self, kind: Kind, name: &Arc<str>) {
        let Some(r) = self.records.get_mut(&(kind, name.clone())) else { return };
        if r.by == By::Loads {
            return;
        }
        r.by = By::Loads;
        if !r.brought {
            self.for_loads += 1;
            return;
        }
        for picture in std::mem::take(&mut r.pictures) {
            self.for_loads(Kind::Picture, &picture);
        }
    }
}

struct Shared {
    jobs: Mutex<Sender<(Kind, Arc<str>)>>,
    /// Records made in memory (engine::loads `Drawing::made`): their bytes, read in place of a file.
    made: Mutex<HashMap<Arc<str>, Arc<[u8]>>>,
    asked: Mutex<Asked>,
    /// Told each time a record is brought.
    brought: Condvar,
    /// (The looks' grounding: gpu::ground.) The rooms' bakes, read with their meshes.
    ahead: Arc<Ahead>,
}

/// The records' reader as the game's loads hold it (engine::loads `Drawing`): asks by name from any thread, and waits
/// until those the loads asked are on the card.
#[derive(Clone)]
pub struct Reader(Arc<Shared>);

impl Reader {
    fn asked(&self) -> std::sync::MutexGuard<'_, Asked> {
        // A loader thread that stopped mid-way leaves the list as it was: still the list.
        self.0.asked.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Record `name` of `kind` asked by `by` (read once; asked again by the loads, it is theirs from then on).
    fn ask_kind(&self, kind: Kind, name: &str, by: By) {
        let name: Arc<str> = Arc::from(name);
        let mut asked = self.asked();
        let again = kind == Kind::Mesh && asked.records.get(&(kind, name.clone())).is_some_and(|r| r.brought);
        self.ask_in(&mut asked, kind, name.clone(), by);
        drop(asked);
        // (A room walked back to: its mesh is here still, its baked shade perhaps let go.)
        if again {
            self.0.ahead.loaded(&name);
        }
    }

    fn ask_in(&self, asked: &mut Asked, kind: Kind, name: Arc<str>, by: By) {
        if asked.records.contains_key(&(kind, name.clone())) {
            if by == By::Loads {
                asked.for_loads(kind, &name);
            }
            return;
        }
        let sent = self.0.jobs.lock().unwrap_or_else(|e| e.into_inner()).send((kind, name.clone())).is_ok();
        // The threads gone: never coming, so nothing waits for it.
        asked.records.insert((kind, name), AskedRecord { by, brought: !sent, pictures: Vec::new() });
        if sent {
            asked.out += 1;
            asked.for_loads += usize::from(by == By::Loads);
        }
    }

    /// Record `name` of `kind` brought (on the card, or never coming); a mesh brings `pictures`, asked as it was, before
    /// it counts as brought.
    fn done(&self, kind: Kind, name: &Arc<str>, pictures: Vec<Arc<str>>) {
        let mut asked = self.asked();
        let by = asked.records.get(&(kind, name.clone())).map_or(By::Drawing, |r| r.by);
        for picture in &pictures {
            self.ask_in(&mut asked, Kind::Picture, picture.clone(), by);
        }
        if let Some(r) = asked.records.get_mut(&(kind, name.clone()))
            && !r.brought
        {
            r.brought = true;
            r.pictures = pictures;
            asked.out = asked.out.saturating_sub(1);
            if by == By::Loads {
                asked.for_loads = asked.for_loads.saturating_sub(1);
            }
        }
        drop(asked);
        self.0.brought.notify_all();
    }

    /// Waits until `left` (of the list) is none (up to `deadline`); how many were left when it began, and whether none is.
    fn wait(&self, deadline: Duration, left: fn(&Asked) -> usize) -> (usize, bool) {
        let until = Instant::now() + deadline;
        let mut asked = self.asked();
        let first = left(&asked);
        while left(&asked) > 0 {
            let time = until.saturating_duration_since(Instant::now());
            if time.is_zero() {
                return (first, false);
            }
            asked = self.0.brought.wait_timeout(asked, time).unwrap_or_else(|e| e.into_inner()).0;
        }
        (first, true)
    }
}

/// The kind of record `name` (`<kind>/<name>`) the drawing draws: a mesh, a 3D picture or a skeleton; none for another.
fn kind_of(name: &str) -> Option<Kind> {
    match name.split_once('/').map(|(kind, _)| kind) {
        Some(k) if k == <Mesh as engine::named::Record>::KIND => Some(Kind::Mesh),
        Some(k) if k == <Picture as engine::named::Record>::KIND => Some(Kind::Picture),
        Some(k) if k == <Skeleton as engine::named::Record>::KIND => Some(Kind::Skeleton),
        _ => None,
    }
}

impl Reader {
    /// Whether every record the game's loads asked is on the card now (what the step boundary waits for), looked at
    /// without waiting.
    pub fn loads_in(&self) -> bool {
        self.asked().for_loads == 0
    }
}

impl engine::loads::Drawing for Reader {
    /// A mesh, a 3D picture or a skeleton asked by the game's loads; any other kind is not the drawing's.
    fn ask(&self, name: &str) {
        if let Some(kind) = kind_of(name) {
            self.ask_kind(kind, name, By::Loads);
        }
    }

    /// A record made in memory: kept by its name (the first kept), then asked as the loads ask, so the step boundary
    /// waits for it.
    fn made(&self, name: &str, bytes: Vec<u8>) {
        let Some(kind) = kind_of(name) else { return };
        self.0.made.lock().unwrap_or_else(|e| e.into_inner()).entry(Arc::from(name)).or_insert_with(|| Arc::from(bytes));
        self.ask_kind(kind, name, By::Loads);
    }

    /// A mesh, a 3D picture or a skeleton asked for the drawing alone (the farther drawing's chunks): read as one the
    /// drawing names itself, nothing waiting for it.
    fn ask_drawn(&self, name: &str) {
        if let Some(kind) = kind_of(name) {
            self.ask_kind(kind, name, By::Drawing);
        }
    }

    fn settle(&self, deadline: Duration) -> usize {
        let (out, all) = self.wait(deadline, |a| a.for_loads);
        if !all {
            eprintln!("[gpu] {} records the loads asked not on the card after {deadline:?}: drawn once in", self.asked().for_loads);
        }
        out
    }
}

/// A job of a loader thread. However it ends it is told: brought (with the pictures a mesh brings) and handed to the
/// resources; or, the thread stopping mid-way (a panic in the card's driver), never coming. Either way nothing waits
/// for it any more.
struct Job<'a> {
    reader: &'a Reader,
    back: &'a Sender<(Kind, Arc<str>, Option<Brought>)>,
    kind: Kind,
    name: Arc<str>,
    /// Handed to the resources already.
    handed: bool,
}

impl Job<'_> {
    /// The record handed to the resources (a room's laid faces to the reader of its bake first, so it is asked for before
    /// anything can draw the room); false when they are gone.
    fn hand(mut self, mut record: Option<Brought>) -> bool {
        if let Some(Brought::Mesh(_, _, laid)) = &mut record {
            self.reader.0.ahead.brought(&self.name, laid.take());
        }
        let pictures = match &record {
            // A mesh's pictures asked before the mesh counts as in, so it never is without them.
            Some(Brought::Mesh(_, materials, _)) => materials.iter().filter(|m| !m.picture.is_empty()).map(|m| Arc::from(m.picture.as_str())).collect(),
            _ => Vec::new(),
        };
        self.handed = true;
        let sent = self.back.send((self.kind, self.name.clone(), record)).is_ok();
        self.reader.done(self.kind, &self.name, pictures);
        sent
    }
}

impl Drop for Job<'_> {
    fn drop(&mut self) {
        if !self.handed {
            let _ = self.back.send((self.kind, self.name.clone(), None));
            self.reader.done(self.kind, &self.name, Vec::new());
        }
    }
}

impl Loader {
    fn start(dir: PathBuf, card: Card) -> Loader {
        let (jobs, inbox) = mpsc::channel::<(Kind, Arc<str>)>();
        let inbox = Arc::new(Mutex::new(inbox));
        let (back, brought) = mpsc::channel();
        let asks = Reader(Arc::new(Shared { jobs: Mutex::new(jobs), made: Mutex::default(), asked: Mutex::new(Asked::default()), brought: Condvar::new(), ahead: Arc::default() }));
        // As many threads as the game's loads have (engine::loads), so a map's records come in side by side.
        for _ in 0..engine::loads::loaders() {
            let (inbox, back, dir, card, asks) = (inbox.clone(), back.clone(), dir.clone(), card.clone(), asks.clone());
            std::thread::Builder::new()
                .name("gpu records".into())
                .spawn(move || {
                    loop {
                        // The next job (the inbox let go before it is read); none: the resources are gone.
                        let job = inbox.lock().unwrap_or_else(|e| e.into_inner()).recv().ok();
                        let Some((kind, name)) = job else { return };
                        let job = Job { reader: &asks, back: &back, kind, name: name.clone(), handed: false };
                        let made = asks.0.made.lock().unwrap_or_else(|e| e.into_inner()).get(&name).cloned();
                        if !job.hand(read(&dir, made.as_deref(), &card, kind, &name)) {
                            return;
                        }
                    }
                })
                .expect("the records thread starts");
        }
        // (A bake gives way to what the step boundary waits for.)
        let loads = asks.clone();
        ahead::start(&asks.0.ahead, &dir, &card.device, move |most| {
            loads.wait(most, |a| a.for_loads);
        });
        Loader { asks, brought }
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.asks.0.ahead.end();
    }
}

/// Record `name` (`<kind>/<name>`) of `kind` read from under `dir` (or from `made`, its bytes made in memory) and put on
/// the card, or None (said once on the error stream).
fn read(dir: &Path, made: Option<&[u8]>, card: &Card, kind: Kind, name: &str) -> Option<Brought> {
    let bytes = match made {
        Some(b) => Ok(b.to_vec()),
        None => engine::named::file_of(dir, name).and_then(std::fs::read),
    };
    let record = bytes.and_then(|b| {
        Ok(match kind {
            Kind::Mesh => {
                let mesh: Mesh = engine::named::decode(&b)?;
                let (on_card, laid) = mesh_on_card(&card.device, &card.face_layout, "mesh", &mesh);
                Brought::Mesh(on_card, mesh.materials, room_file(dir, name).is_file().then_some(laid))
            }
            Kind::Picture => {
                let picture: Picture = engine::named::decode(&b)?;
                let on_card = upload_picture(&card.device, &card.queue, &card.picture_layout, &picture, "picture");
                Brought::Picture(on_card.with_marks(&picture))
            }
            Kind::Skeleton => Brought::Skeleton(skeleton_on_card(&card.device, "skeleton", &engine::named::decode(&b)?)),
        })
    });
    match record {
        Ok(r) => Some(r),
        Err(e) => {
            eprintln!("[gpu] {name}: not read ({e})");
            None
        }
    }
}

/// The renderer's lasting resources.
pub struct Resources {
    meshes: Vec<Slot<GpuMesh>>,
    pictures: Vec<Slot<GpuPicture>>,
    skeletons: Vec<Slot<GpuSkeleton>>,
    mesh_names: HashMap<Arc<str>, MeshId>,
    picture_names: HashMap<Arc<str>, PictureId>,
    skeleton_names: HashMap<Arc<str>, SkeletonId>,
    /// The records' reader (none: only what is added by hand).
    loader: Option<Loader>,
    /// (The looks' grounding: gpu::ground.) The records' folder, and the meshes added by hand, so a mesh's record can
    /// be read again whole.
    records_dir: Option<std::path::PathBuf>,
    by_hand: HashMap<MeshId, Mesh>,
    /// The game's 2D pictures on the card.
    pictures_2d: HashMap<TexId, GpuPicture>,
    /// The layout every picture's bind group has (one texture array).
    pub picture_layout: wgpu::BindGroupLayout,
    /// The layout every mesh's faces have (`GpuMesh::faces`).
    pub face_layout: wgpu::BindGroupLayout,
    /// A white picture with solid texels, and one with see-through texels: for parts and shapes with no picture.
    pub white_solid: GpuPicture,
    pub white_see_through: GpuPicture,
    /// What an effect with no picture is drawn from: one see-through texel of the game's 128 (128 = "as it is" against a
    /// corner's byte, so the corner's byte is its colour).
    pub untextured: GpuPicture,
    uploads: u64,
    /// The finer pictures handed in (`set_finer`): none in the game.
    finer: Vec<FinerPicture>,
}

impl Resources {
    /// Resources read from the records under `records` (none: only what is added by hand).
    pub fn new(gpu: &Gpu, records: Option<&Path>) -> Resources {
        let picture_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("picture"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let white = |mark: u8| {
            let picture = Picture { width: 1, height: 1, layers: 1, texels: vec![255, 255, 255, mark] };
            upload_picture(&gpu.device, &gpu.queue, &picture_layout, &picture, "white")
        };
        let white_solid = white(draw2d::Texel::SOLID);
        let white_see_through = white(draw2d::Texel::SEE_THROUGH);
        let untextured = upload_picture(
            &gpu.device,
            &gpu.queue,
            &picture_layout,
            &Picture { width: 1, height: 1, layers: 1, texels: vec![128, 128, 128, draw2d::Texel::SEE_THROUGH] },
            "untextured",
        );
        let face = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let face_layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("faces"),
            entries: &[face(0), face(1)],
        });
        let card = Card {
            device: gpu.device.clone(),
            queue: gpu.queue.clone(),
            picture_layout: picture_layout.clone(),
            face_layout: face_layout.clone(),
        };
        Resources {
            meshes: Vec::new(),
            pictures: Vec::new(),
            skeletons: Vec::new(),
            mesh_names: HashMap::new(),
            picture_names: HashMap::new(),
            skeleton_names: HashMap::new(),
            loader: records.map(|dir| Loader::start(dir.to_path_buf(), card)),
            records_dir: records.map(|dir| dir.to_path_buf()),
            by_hand: HashMap::new(),
            pictures_2d: HashMap::new(),
            picture_layout,
            face_layout,
            white_solid,
            white_see_through,
            untextured,
            uploads: 0,
            finer: Vec::new(),
        }
    }

    /// How many meshes, pictures and skeletons have been put on the card so far (each once).
    pub fn uploads(&self) -> u64 {
        self.uploads
    }

    /// Mesh `id` and every picture its materials name are in, as far as they ever will be (one that is missing counts).
    pub fn mesh_in(&self, id: MeshId) -> bool {
        match &self.meshes[id.0 as usize] {
            Slot::Wanted => false,
            Slot::Missing => true,
            Slot::Ready(m) => m.materials.iter().filter_map(|m| m.picture).all(|p| self.picture_in(p)),
        }
    }

    /// Picture `id` is in, as far as it ever will be (one that is missing counts).
    pub fn picture_in(&self, id: PictureId) -> bool {
        !matches!(self.pictures[id.0 as usize], Slot::Wanted)
    }

    /// How many records are asked for and not in yet.
    pub fn waiting(&self) -> usize {
        let wanted = |n: usize, is: &dyn Fn(usize) -> bool| (0..n).filter(|&i| is(i)).count();
        wanted(self.meshes.len(), &|i| matches!(self.meshes[i], Slot::Wanted))
            + wanted(self.pictures.len(), &|i| matches!(self.pictures[i], Slot::Wanted))
            + wanted(self.skeletons.len(), &|i| matches!(self.skeletons[i], Slot::Wanted))
    }

    // ---- Adding by hand (records made in memory) ----

    /// `mesh` put on the card under `name` (the name's earlier mesh, if any, kept: names are lasting).
    pub fn add_mesh(&mut self, gpu: &Gpu, name: &str, mesh: &Mesh) -> MeshId {
        if let Some(&id) = self.mesh_names.get(name)
            && self.meshes[id.0 as usize].ready().is_some()
        {
            return id;
        }
        let id = self.mesh_id(name, false);
        let (on_card, _) = mesh_on_card(&gpu.device, &self.face_layout, name, mesh);
        let ready = self.with_materials(on_card, &mesh.materials);
        self.meshes[id.0 as usize] = Slot::Ready(ready);
        self.by_hand.insert(id, mesh.clone());
        id
    }

    /// `picture` put on the card under `name`.
    pub fn add_picture(&mut self, gpu: &Gpu, name: &str, picture: &Picture) -> PictureId {
        if let Some(&id) = self.picture_names.get(name)
            && self.pictures[id.0 as usize].ready().is_some()
        {
            return id;
        }
        let id = self.picture_id(name, false);
        let on_card = upload_picture(&gpu.device, &gpu.queue, &self.picture_layout, picture, name);
        self.pictures[id.0 as usize] = Slot::Ready(on_card.with_marks(picture));
        self.uploads += 1;
        id
    }

    /// `skeleton` kept under `name`.
    pub fn add_skeleton(&mut self, gpu: &Gpu, name: &str, skeleton: &Skeleton) -> SkeletonId {
        if let Some(&id) = self.skeleton_names.get(name)
            && self.skeletons[id.0 as usize].ready().is_some()
        {
            return id;
        }
        let id = self.skeleton_id(name, false);
        self.skeletons[id.0 as usize] = Slot::Ready(skeleton_on_card(&gpu.device, name, skeleton));
        self.uploads += 1;
        id
    }

    // ---- A finer picture handed in (SH Studio's Clear Textures page) ----

    /// Colour row `layer` of the 3D picture `name` drawn from `finer` from now on: a picture of one layer, the game's
    /// width and height times `detail` (1 to `FINEST`), each texel's alpha its mark as a record's. None: the game's own
    /// row again. A picture of another size is not taken (said once on the error stream).
    pub fn set_finer(&mut self, gpu: &Gpu, name: &str, layer: u32, finer: Option<(&Picture, u32)>) {
        let id = self.picture_id(name, false);
        self.finer.retain(|f| !(f.picture == id && f.layer == layer));
        let Some((picture, detail)) = finer else { return };
        if detail == 0 || detail > FINEST || picture.layers != 1 || picture.texels.len() != (picture.width * picture.height * 4) as usize {
            eprintln!("[gpu] a finer picture of {name}: one layer at a detail of 1 to {FINEST} is taken; this one is not");
            return;
        }
        let on_card = upload_picture(&gpu.device, &gpu.queue, &self.picture_layout, picture, name);
        self.finer.push(FinerPicture { picture: id, layer, group: on_card.group, detail });
    }

    /// The finer picture handed in for colour row `layer` of picture `id`: its number (`finer`) and its detail.
    pub fn finer_of(&self, id: PictureId, layer: u32) -> Option<(u32, u32)> {
        self.finer.iter().position(|f| f.picture == id && f.layer == layer).map(|i| (i as u32, self.finer[i].detail))
    }

    pub fn finer(&self, number: u32) -> Option<&FinerPicture> {
        self.finer.get(number as usize)
    }

    // ---- By name, asked once ----

    /// Mesh `name`'s id; asked for from the records the first time.
    pub fn mesh_id(&mut self, name: &str, ask: bool) -> MeshId {
        if let Some(&id) = self.mesh_names.get(name) {
            return id;
        }
        let id = MeshId(self.meshes.len() as u32);
        let name: Arc<str> = Arc::from(name);
        self.meshes.push(self.ask(Kind::Mesh, &name, ask));
        self.mesh_names.insert(name, id);
        id
    }

    /// Picture `name`'s id; asked for from the records the first time.
    pub fn picture_id(&mut self, name: &str, ask: bool) -> PictureId {
        if let Some(&id) = self.picture_names.get(name) {
            return id;
        }
        let id = PictureId(self.pictures.len() as u32);
        let name: Arc<str> = Arc::from(name);
        self.pictures.push(self.ask(Kind::Picture, &name, ask));
        self.picture_names.insert(name, id);
        id
    }

    /// Skeleton `name`'s id; asked for from the records the first time.
    pub fn skeleton_id(&mut self, name: &str, ask: bool) -> SkeletonId {
        if let Some(&id) = self.skeleton_names.get(name) {
            return id;
        }
        let id = SkeletonId(self.skeletons.len() as u32);
        let name: Arc<str> = Arc::from(name);
        self.skeletons.push(self.ask(Kind::Skeleton, &name, ask));
        self.skeleton_names.insert(name, id);
        id
    }

    /// A new name's slot: asked of the loader threads (`ask`; nothing more when a load asked it already: it is filed
    /// once brought), or left wanted for a record added by hand.
    fn ask<T>(&self, kind: Kind, name: &Arc<str>, ask: bool) -> Slot<T> {
        match (&self.loader, ask) {
            (Some(loader), true) => {
                loader.asks.ask_kind(kind, name, By::Drawing);
                Slot::Wanted
            }
            (None, true) => Slot::Missing,
            (_, false) => Slot::Wanted,
        }
    }

    /// The records' reader for the game's loads (none: no records folder).
    pub fn reader(&self) -> Option<Reader> {
        self.loader.as_ref().map(|l| l.asks.clone())
    }

    /// Part `part` of `mesh`, drawn from layer `layer` of `picture` (None: a white one, never cut), has no texel cut
    /// out where it lies, for every texel drawn (`solid_only` false) or its solid texels only. Checked once per part
    /// and mode; false while its picture is not in. The one picture whose layer the game picks a step (the drains' wave)
    /// clears the same texels on every layer (convert's `every_wave_layer_clears_the_same_texels`), so the first layer's
    /// answer is every layer's.
    pub fn part_whole(&self, mesh: &GpuMesh, part: usize, picture: Option<PictureId>, layer: u32, solid_only: bool) -> bool {
        let Some(id) = picture else { return !solid_only };
        let mode = solid_only as usize;
        let Some(check) = mesh.part_checks.get(part) else { return false };
        let known = check.get();
        if known & CHECKED[mode] != 0 {
            return known & WHOLE[mode] != 0;
        }
        let Some(picture) = self.picture(id) else { return false };
        let whole = mesh.part_places[part].is_some_and(|places| picture.all_drawn(layer, places, solid_only));
        check.set(known | CHECKED[mode] | if whole { WHOLE[mode] } else { 0 });
        whole
    }

    // ---- A check's (tools/drawn-check): a thing's name, and whether its record is there at all ----

    /// (The looks' grounding: gpu::ground.) Mesh `id`'s record read again whole (its corners, faces and materials), or
    /// the mesh added by hand; none when there is none (a mesh made in memory by a load is read from its bytes).
    pub fn mesh_record(&self, id: MeshId) -> Option<Mesh> {
        if let Some(m) = self.by_hand.get(&id) {
            return Some(m.clone());
        }
        let name = self.mesh_name(id)?;
        let made = self.loader.as_ref().and_then(|l| l.asks.0.made.lock().unwrap_or_else(|e| e.into_inner()).get(name).cloned());
        let bytes = match made {
            Some(b) => b.to_vec(),
            None => engine::named::file_of(self.records_dir.as_ref()?, name).and_then(std::fs::read).ok()?,
        };
        engine::named::decode(&bytes).ok()
    }

    /// Mesh `name`'s id, if it was ever asked for (nothing asked).
    /// How many meshes are known by name so far (asked for or not).
    pub fn meshes_known(&self) -> usize {
        self.meshes.len()
    }

    pub fn mesh_known(&self, name: &str) -> Option<MeshId> {
        self.mesh_names.get(name).copied()
    }

    /// Mesh `id`'s record when it is kept in memory (added by hand, or made by the loader): none for one read from
    /// the records' folder (read it there off the drawing's thread).
    pub fn mesh_in_memory(&self, id: MeshId) -> Option<Mesh> {
        if let Some(m) = self.by_hand.get(&id) {
            return Some(m.clone());
        }
        let name = self.mesh_name(id)?;
        let made = self.loader.as_ref().and_then(|l| l.asks.0.made.lock().unwrap_or_else(|e| e.into_inner()).get(name).cloned())?;
        engine::named::decode(&made).ok()
    }

    /// (The looks' grounding: gpu::ground.) The rooms' bakes read ahead with their meshes (none: no records folder).
    pub(crate) fn ahead(&self) -> Option<&Arc<Ahead>> {
        self.loader.as_ref().map(|l| &l.asks.0.ahead)
    }

    /// The records' folder (none: only what is added by hand).
    pub fn records_dir(&self) -> Option<&Path> {
        self.records_dir.as_deref()
    }

    /// Mesh `id`'s record name.
    pub fn mesh_name(&self, id: MeshId) -> Option<&str> {
        self.mesh_names.iter().find(|&(_, &m)| m == id).map(|(name, _)| &**name)
    }

    /// Picture `id`'s record name.
    pub fn picture_name(&self, id: PictureId) -> Option<&str> {
        self.picture_names.iter().find(|&(_, &p)| p == id).map(|(name, _)| &**name)
    }

    /// Mesh `id` has no record that could be read (never coming).
    pub fn no_mesh(&self, id: MeshId) -> bool {
        matches!(self.meshes.get(id.0 as usize), Some(Slot::Missing))
    }

    /// Picture `id` has no record that could be read (never coming).
    pub fn no_picture(&self, id: PictureId) -> bool {
        matches!(self.pictures.get(id.0 as usize), Some(Slot::Missing))
    }

    pub fn mesh(&self, id: MeshId) -> Option<&GpuMesh> {
        self.meshes.get(id.0 as usize)?.ready()
    }

    pub fn picture(&self, id: PictureId) -> Option<&GpuPicture> {
        self.pictures.get(id.0 as usize)?.ready()
    }

    pub fn skeleton(&self, id: SkeletonId) -> Option<&GpuSkeleton> {
        self.skeletons.get(id.0 as usize)?.ready()
    }

    /// The game's 2D picture `id`, if on the card.
    pub fn picture_2d(&self, id: TexId) -> Option<&GpuPicture> {
        self.pictures_2d.get(&id)
    }

    // ---- What the loader brought ----

    /// Everything the loader has brought (on the card already) filed under its id (never waits).
    pub fn receive(&mut self) {
        loop {
            let Some(loader) = &self.loader else { return };
            match loader.brought.try_recv() {
                Ok(brought) => self.take(brought),
                Err(_) => return,
            }
        }
    }

    /// Waits until nothing the drawing itself asked for (no load asked it) is still out (up to `deadline`), then files
    /// all that came: for a check's run and for tests. What the loads asked is waited for at the step boundary
    /// (`Reader`'s `settle`), never here. True when none is out.
    pub fn wait(&mut self, deadline: Duration) -> bool {
        let Some(loader) = &self.loader else { return self.waiting() == 0 };
        let (_, all) = loader.asks.wait(deadline, |a| a.out - a.for_loads);
        self.receive();
        all
    }

    /// What the loader brought filed under its name's id (a name first asked by the game's loads gets its id now).
    fn take(&mut self, (kind, name, record): (Kind, Arc<str>, Option<Brought>)) {
        let i = match kind {
            Kind::Mesh => self.mesh_id(&name, false).0,
            Kind::Picture => self.picture_id(&name, false).0,
            Kind::Skeleton => self.skeleton_id(&name, false).0,
        } as usize;
        let ready = match kind {
            Kind::Mesh => self.meshes[i].ready().is_some(),
            Kind::Picture => self.pictures[i].ready().is_some(),
            Kind::Skeleton => self.skeletons[i].ready().is_some(),
        };
        if ready {
            // Added by hand while it was being read: kept as it is (the one brought let go).
            return;
        }
        match (kind, record) {
            (Kind::Mesh, Some(Brought::Mesh(mesh, materials, _))) => {
                self.meshes[i] = Slot::Ready(self.with_materials(mesh, &materials));
            }
            (Kind::Picture, Some(Brought::Picture(picture))) => {
                self.pictures[i] = Slot::Ready(picture);
                self.uploads += 1;
            }
            (Kind::Skeleton, Some(Brought::Skeleton(skeleton))) => {
                self.skeletons[i] = Slot::Ready(skeleton);
                self.uploads += 1;
            }
            (Kind::Mesh, _) => self.meshes[i] = Slot::Missing,
            (Kind::Picture, _) => self.pictures[i] = Slot::Missing,
            (Kind::Skeleton, _) => self.skeletons[i] = Slot::Missing,
        }
    }

    // ---- The game's 2D pictures ----

    /// The canvas's picture changes since last time: each added picture put on the card once, each removed let go.
    /// Whether there was any.
    pub fn sync_2d(&mut self, gpu: &Gpu, textures: &mut Textures) -> bool {
        let mut any = false;
        for change in textures.take_changes() {
            any = true;
            match change {
                TextureChange::Added(id) => {
                    if let Some(p) = textures.get(id) {
                        // (Its texels written from where the game keeps them: a finer map's picture is tens of
                        // megabytes, and each copy on this thread is a part of a picture's time.)
                        let mut on_card = upload_texels(&gpu.device, &gpu.queue, &self.picture_layout, [p.width, p.height, 1], p.texels.as_flattened(), "2d picture");
                        on_card.detail = textures.detail(id);
                        self.pictures_2d.insert(id, on_card);
                        self.uploads += 1;
                    }
                }
                TextureChange::Removed(id) => {
                    self.pictures_2d.remove(&id);
                }
            }
        }
        any
    }

    // ---- Uploads ----

    /// `mesh` (on the card already) with its materials, their pictures found by name (each asked for the first time).
    fn with_materials(&mut self, mut mesh: GpuMesh, materials: &[Material]) -> GpuMesh {
        mesh.materials = materials
            .iter()
            .map(|m| GpuMaterial {
                picture: (!m.picture.is_empty()).then(|| self.picture_id(&m.picture, true)),
                layer: m.layer,
                blend: m.blend,
                see_through: m.see_through,
                dither: m.dither,
                ordered_at: m.ordered_at,
                flat: m.flat,
            })
            .collect();
        self.uploads += 1;
        mesh
    }
}

/// A face's fourth corner when it is a triangle (facing.wgsl `NO_CORNER`).
const NO_CORNER: u32 = u32::MAX;

/// The faces of `mesh` as the card draws them (facing.wgsl): its indices, which of its corners each corner on the card
/// is, and each card corner's face (a quad's four corners, a triangle's three and `NO_CORNER`). A quad is two triangles
/// one after the other in a part, 0-1-2 then 2-1-3 of its four corners (as the converter writes the game's quads:
/// convert's meshes.rs `halves`); any other triangle is a face of its own. Each corner on the card belongs to one face:
/// a corner a face shares with one before it is copied for it (the converter's meshes share none, so none is copied).
pub(crate) fn faces_of(mesh: &Mesh, corners: usize) -> (Vec<u32>, Vec<u32>, Vec<[u32; 4]>) {
    let mut indices = mesh.indices.clone();
    let mut source: Vec<u32> = (0..corners as u32).collect();
    let mut faces: Vec<[u32; 4]> = (0..corners as u32).map(|i| [i, i, i, NO_CORNER]).collect();
    let mut owned = vec![false; corners];
    for part in &mesh.parts {
        let end = (part.first as usize + part.count as usize).min(indices.len());
        let mut t = part.first as usize;
        while t + 3 <= end {
            let [a, b, c] = [indices[t], indices[t + 1], indices[t + 2]];
            let quad = t + 6 <= end && indices[t + 3] == c && indices[t + 4] == b;
            let span = if quad { 6 } else { 3 };
            let named: &[u32] = if quad { &[a, b, c, indices[t + 5]] } else { &[a, b, c] };
            if named.iter().any(|&i| i as usize >= corners) {
                t += span;
                continue;
            }
            // Its corners on the card, each its own (a shared one copied).
            let mut face = [NO_CORNER; 4];
            for (k, &i) in named.iter().enumerate() {
                face[k] = match named[..k].iter().position(|&j| j == i) {
                    Some(earlier) => face[earlier],
                    None if !owned[i as usize] => {
                        owned[i as usize] = true;
                        i
                    }
                    None => {
                        source.push(i);
                        faces.push([0; 4]);
                        (source.len() - 1) as u32
                    }
                };
            }
            for index in &mut indices[t..t + span] {
                let k = named.iter().position(|&j| j == *index).unwrap_or(0);
                *index = face[k];
            }
            for &corner in &face[..named.len()] {
                faces[corner as usize] = face;
            }
            t += span;
        }
    }
    (indices, source, faces)
}

/// Whether a quad at `p` is folded flat on itself: its second half (corners 2-1-3) turned over onto its first (0-1-2),
/// the two in one plane (docs/notes/coplanar-faces.md, "A face folded flat on itself"). They share the edge 1-2, so
/// turned opposite ways they lie on the same side of it, over each other as far as the shorter one reaches; in one plane
/// when there they are no farther apart than the stacks' `IN_PLANE`. (Farther apart, the depth orders them by itself.)
pub(crate) fn folded_flat(p: [[f64; 3]; 4]) -> bool {
    let way = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| -> Option<[f64; 3]> {
        let (u, v) = (sub3(b, a), sub3(c, a));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let length = dot3(n, n).sqrt();
        (length >= 1e-12).then(|| n.map(|c| c / length))
    };
    let (Some(first), Some(second)) = (way(p[0], p[1], p[2]), way(p[2], p[1], p[3])) else { return false };
    let apart = dot3(first, sub3(p[3], p[0])).abs().min(dot3(second, sub3(p[0], p[2])).abs());
    dot3(first, second) < 0.0 && apart <= f64::from(IN_PLANE)
}

/// Each card corner's `Corner::stack` (the corners as `faces_of` gives them, the sheets and the laid faces as
/// `flats_laid`): its face's stack and sheet, a laid face's its own. And the quads folded flat on themselves
/// (`folded_flat`): the game hands a quad over as one, and its first half (0-1-2) is drawn before its second (2-1-3),
/// which so lies on top (Version 1's gpu/raster.rs `draw_polygon`); in a depth buffer the two would tie. The fourth
/// corner, the second half's alone, is drawn half a step nearer than the rest, so that half leans over the first from
/// the edge they share (where both show the same place of the picture), and stays under every face the game draws
/// after the quad, a whole step nearer. It moves with the quad: its sheet is the first half's.
pub(crate) fn stack_words(mesh: &Mesh, drawn: &[u32], source: &[u32], faces: &[[u32; 4]], sheet_of: &[u32], restacked: &[Restacked]) -> Vec<u32> {
    let word = |stack: u8, unit: u32| u32::from(stack.min(127)) * 2 | unit << 8;
    let mut words: Vec<u32> = source.iter().map(|&i| word(mesh.stacks.get(i as usize).copied().unwrap_or(0), sheet_of.get(i as usize).copied().unwrap_or(0))).collect();
    // The faces the laid rule draws in another plane, or higher in theirs: each corner of theirs on the card (its own:
    // `faces_of` copies a shared one) takes its face's unit and stack.
    for r in restacked {
        for &c in drawn.iter().skip(r.first).take(3) {
            if let Some(w) = words.get_mut(c as usize) {
                *w = word(r.stack, r.unit);
            }
        }
    }
    let at = |c: u32| -> [f64; 3] { std::array::from_fn(|k| f64::from(mesh.positions[source[c as usize] as usize * 3 + k])) };
    let bone = |c: u32| mesh.bones.get(source[c as usize] as usize).copied().unwrap_or(0);
    for (c, face) in faces.iter().enumerate() {
        // Each quad once, at its first corner. (One bent across bones keeps no plane as it moves.)
        let quad = face[0] == c as u32 && face[3] != NO_CORNER && face[3] != face[0];
        if quad && face.iter().all(|&k| bone(k) == bone(face[0])) && folded_flat(face.map(at)) {
            // (Its corners as the first half's own one has them: one unit, whatever the laid rule gave its other side.)
            let first = words[face[0] as usize];
            for k in 1..4 {
                words[face[k] as usize] = first + u32::from(k == 3);
            }
        }
    }
    words
}

/// `mesh` put on the card (its materials left for `Resources::with_materials`, which finds their pictures), with its
/// faces (`faces_of`) bound by `face_layout`; and its laid faces, for its baked grounding (ground/surface.rs).
fn mesh_on_card(device: &wgpu::Device, face_layout: &wgpu::BindGroupLayout, name: &str, mesh: &Mesh) -> (GpuMesh, Vec<LaidFace>) {
    use wgpu::util::DeviceExt;
    let (drawn, source, faces) = faces_of(mesh, mesh.positions.len() / 3);
    let (mut flats, sheet_of, sheets, restacked) = flats_laid(mesh);
    let marks = marks_of(mesh, &flats, &sheet_of, &restacked);
    for s in flats.iter_mut().flat_map(|f| &mut f.surface) {
        s.corners = s.corners.map(|at| drawn.get(at as usize).copied().unwrap_or(0));
    }
    let stacks = stack_words(mesh, &drawn, &source, &faces, &sheet_of, &restacked);
    let mut bytes = Vec::with_capacity(source.len() * CORNER_BYTES as usize);
    let mut units = Vec::with_capacity(source.len());
    for (card, &i) in source.iter().enumerate() {
        let i = i as usize;
        let three = |v: &[f32]| -> [f32; 3] { std::array::from_fn(|k| v.get(i * 3 + k).copied().unwrap_or(0.0)) };
        let corner = Corner {
            position: three(&mesh.positions),
            normal: three(&mesh.normals),
            place: std::array::from_fn(|k| mesh.places.get(i * 2 + k).copied().unwrap_or(0.0)),
            shade: std::array::from_fn(|k| mesh.colours.get(i * 4 + k).copied().unwrap_or(128)),
            bone: mesh.bones.get(i).copied().unwrap_or(0) as u32,
            stack: stacks[card],
        };
        units.push(corner.stack >> 8);
        corner.write(&mut bytes);
    }
    if bytes.is_empty() {
        bytes.resize(CORNER_BYTES as usize, 0);
    }
    let mut index_bytes: Vec<u8> = drawn.iter().flat_map(|i| i.to_le_bytes()).collect();
    if index_bytes.is_empty() {
        index_bytes.resize(4, 0);
    }
    let mut face_bytes: Vec<u8> = faces.iter().flatten().flat_map(|i| i.to_le_bytes()).collect();
    if face_bytes.is_empty() {
        face_bytes.resize(16, 0);
    }
    let corners = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(name),
        contents: &bytes,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::STORAGE,
    });
    let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(name),
        contents: &index_bytes,
        usage: wgpu::BufferUsages::INDEX,
    });
    let face_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(name),
        contents: &face_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let laid = laid_of(&drawn, &faces, restacked);
    let faces = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(name),
        layout: face_layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: corners.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: face_buffer.as_entire_binding() },
        ],
    });
    let part_places = mesh
        .parts
        .iter()
        .map(|part| {
            let range = part.first as usize..(part.first as usize + part.count as usize).min(mesh.indices.len());
            let mut places: Option<[f32; 4]> = None;
            for &i in mesh.indices.get(range).unwrap_or(&[]) {
                let i = i as usize;
                let uv = [mesh.places.get(i * 2).copied().unwrap_or(0.0), mesh.places.get(i * 2 + 1).copied().unwrap_or(0.0)];
                let p = places.get_or_insert([uv[0], uv[1], uv[0], uv[1]]);
                *p = [p[0].min(uv[0]), p[1].min(uv[1]), p[2].max(uv[0]), p[3].max(uv[1])];
            }
            places
        })
        .collect();
    let part_bounds = mesh
        .parts
        .iter()
        .map(|part| {
            let range = part.first as usize..(part.first as usize + part.count as usize).min(mesh.indices.len());
            let mut bounds: Option<[f32; 6]> = None;
            for &i in mesh.indices.get(range).unwrap_or(&[]) {
                let p: [f32; 3] = std::array::from_fn(|k| mesh.positions.get(i as usize * 3 + k).copied().unwrap_or(0.0));
                let b = bounds.get_or_insert([p[0], p[1], p[2], p[0], p[1], p[2]]);
                *b = std::array::from_fn(|k| if k < 3 { b[k].min(p[k]) } else { b[k].max(p[k - 3]) });
            }
            bounds
        })
        .collect();
    let on_card = GpuMesh {
        corners,
        indices,
        faces,
        parts: mesh.parts.clone(),
        materials: Vec::new(),
        bounds: mesh.bounds,
        own_bones: mesh.bones.iter().any(|&b| b != 0),
        part_places,
        flats,
        sheets,
        part_bounds,
        marks,
        units,
        solid_bare: mesh.parts.iter().map(|p| solid_with_no_picture(mesh, p)).collect(),
        part_checks: mesh.parts.iter().map(|_| Cell::new(0)).collect(),
    };
    (on_card, laid)
}

/// Whether `part` has no picture and holds a solid thing: faces joined by their corners, at least a box's twelve
/// triangles, that look every way, so that their turned areas cancel. The faces the disc gives no material are flat
/// sheets (the backs of walls, the ground a thing was built on), but for four: the levers of the drawbridge's panel
/// (0.05 of their area is left over; no other body of the disc's rooms has under 0.6: docs/notes/no-material.md).
pub(crate) fn solid_with_no_picture(mesh: &Mesh, part: &MeshPart) -> bool {
    if mesh.materials.get(part.material as usize).is_some_and(|m| !m.picture.is_empty()) {
        return false;
    }
    let range = part.first as usize..(part.first as usize + part.count as usize).min(mesh.indices.len());
    let at = |i: u32| -> [f64; 3] { std::array::from_fn(|k| f64::from(mesh.positions.get(i as usize * 3 + k).copied().unwrap_or(0.0))) };
    let triangles: Vec<[[f64; 3]; 3]> = mesh.indices.get(range).unwrap_or(&[]).chunks_exact(3).map(|t| [at(t[0]), at(t[1]), at(t[2])]).collect();
    // The bodies: triangles that share a corner's place are one (`up`: each points towards its body's first).
    fn body(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut up: Vec<usize> = (0..triangles.len()).collect();
    let mut first: std::collections::HashMap<[i64; 3], usize> = std::collections::HashMap::new();
    for (t, corners) in triangles.iter().enumerate() {
        for c in corners {
            let other = *first.entry(c.map(|v| (v * 1024.0).round() as i64)).or_insert(t);
            let (a, b) = (body(&mut up, other), body(&mut up, t));
            up[b] = a;
        }
    }
    let mut bodies: std::collections::HashMap<usize, ([f64; 3], f64, usize)> = std::collections::HashMap::new();
    for (t, [a, b, c]) in triangles.iter().enumerate() {
        let (u, v) = (sub3(*b, *a), sub3(*c, *a));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let of = bodies.entry(body(&mut up, t)).or_default();
        of.0 = std::array::from_fn(|k| of.0[k] + n[k]);
        of.1 += dot3(n, n).sqrt();
        of.2 += 1;
    }
    bodies.values().any(|(turned, area, count)| *count >= 12 && dot3(*turned, *turned).sqrt() < area / 4.0)
}

/// Faces this near one plane's offset lie in it (metres): a twentieth of the game's unit (1/256 m), as the converter's
/// stacks take it (convert's meshes.rs `IN_PLANE`).
pub(crate) const IN_PLANE: f32 = 0.05 / 256.0;
/// Faces whose ways are at least this alike face one way (the cosine between them; the converter's `SAME_WAY`).
pub(crate) const SAME_WAY: f32 = 0.9999;

/// One plane faces of one mesh lie in (of one bone: 0 for a mesh that is not bent): the way its faces face (by their
/// corners' turn: a mesh's face is seen from that side only, Version 1's `faces_camera`), its offset, the box its
/// faces lie in, and its patches.
#[derive(Clone, Debug, PartialEq)]
pub struct Flat {
    pub bone: u16,
    pub normal: [f32; 3],
    pub offset: f32,
    pub bounds: [f32; 6],
    pub patches: Vec<Patch>,
    /// Within each sheet, each patch of a farther place in the order under each of a nearer place (the sheet, the
    /// farther patch's unit, the nearer's): moved over another thing's faces, a patch takes the nearer patches of its
    /// sheet with it, so the mesh's own order (its stacks) holds.
    pub layered: Vec<(u32, u32, u32)>,
    /// The side the mesh's faces are seen from, along `normal` (the way of their corners' turn): 1 or -1 (`seen_side`).
    pub side: f32,
    /// Its patches laid on a surface (`flats_laid`, the laid rule).
    pub laid: Vec<Laid>,
    /// Its faces another thing's may be laid on (renderer.rs `laid_on`): those of a layer behind another
    /// (`MeshPart::behind` over 0), where they are drawn.
    pub surface: Vec<SurfaceFace>,
    /// How far the farthest of `surface`'s corners stands from the plane (metres): a hair for nearly every plane, but a
    /// plane's faces need only run its way at its offset (0.19 m at most on the disc).
    pub off: f32,
}

/// A laid face and the face it is drawn over, as the original files them (`filed_over`): their corners (a triangle's
/// last one twice) and how many steps of the order their layers lie apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filed {
    pub face: [[f32; 3]; 4],
    pub cover: [[f32; 3]; 4],
    pub steps: u8,
}

/// Whether the original draws `f`'s face over its cover seen from `eye` looking along `way` (one long): it files each
/// whole face at the depth of its farthest corner, a cover its layer's steps farther (Version 1's gfx/mesh.rs, the
/// shaded path; `ORDER_STEP`). The nearer a wall is to edge on, the farther along the view a face behind it lies, until
/// it is filed behind the wall: then the wall hides it whole, there as here.
pub(crate) fn filed_over(f: &Filed, eye: [f32; 3], way: [f32; 3]) -> bool {
    let far = |c: &[[f32; 3]; 4]| c.iter().map(|p| (0..3).map(|k| way[k] * (p[k] - eye[k])).sum::<f32>()).fold(f32::NEG_INFINITY, f32::max);
    far(&f.face) < far(&f.cover) + f32::from(f.steps) * ORDER_STEP as f32
}

/// A patch laid on a surface: its unit (`Patch::sheet`), how far behind that surface its own plane lies (as
/// `Patch::lift`), and the groups of the faces it is laid on (`MeshPart::group`): in a picture that shows none of them
/// there is no surface to lie on, and it is drawn at its own depth. Its faces (`halves`: a quad's two, a triangle once),
/// where they lie themselves, and their group: what of the game's effects lies on it is asked of them (renderer.rs
/// `RaisedFace`).
#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    pub sheet: u32,
    pub lift: f32,
    pub on: Vec<u16>,
    pub filed: Filed,
    pub halves: Vec<[[f32; 3]; 3]>,
    pub group: u16,
}

/// A face something may be laid on (one half of a quad): its corners, its place in the game's drawing order, its group
/// and its unit (`Patch::sheet`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceFace {
    pub p: [[f32; 3]; 3],
    /// The whole face's corner that is none of `p`'s (a triangle: its last again).
    pub fourth: [f32; 3],
    /// `p`'s places in `Mesh::indices`; on the card (`GpuMesh::flats`) their corners' numbers there, by which what is laid
    /// on it reads its contact shade (ground.rs `Ground::lay_on_rooms`).
    pub corners: [u32; 3],
    pub behind: u8,
    pub group: u16,
    pub sheet: u32,
}

/// Faces of one plane of a mesh that overlap one another, of one place in the game's drawing order (`MeshPart::behind`):
/// their unit (`sheet`: drawn nearer together over another thing's faces they lie on, renderer.rs `InPlane`, and nothing
/// else of the mesh with them), the sheet they are of (`group`: the faces overlapping in the plane, of every place in
/// the order; their stacks order them among themselves), their box and their highest stack (`Mesh::stacks`). Each
/// patch moves on its own: where a mesh's sheet lies across another's, each one's nearer layer over the other's
/// farther (the two chunks' floors at a seam, each one's grating over the other's sand), one move for a whole sheet
/// cannot give both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub sheet: u32,
    pub group: u32,
    pub behind: u8,
    pub bounds: [f32; 6],
    pub top: u8,
    /// How far its faces lie behind the plane they are drawn in (along the plane's `normal`, metres; 0 for faces lying
    /// in it): faces laid on a surface of a farther layer (`flats_laid`, the laid rule) are drawn in that surface's
    /// plane, their own plane being the flat's offset less this.
    pub lift: f32,
}

/// A step of the original's drawing order (metres): the game files a face at its depth in steps of 8 of its 1/256 m
/// units (Version 1's gfx/mesh.rs `entry`, the world's shift), and a model's layer puts its faces that many steps back
/// (`MeshPart::behind`).
pub(crate) const ORDER_STEP: f64 = 8.0 / 256.0;

/// How far behind a surface a face may lie and still be laid on it (metres): four of the order's steps, the spread of
/// the original's near layers (its places 0, 2 and 4). A face deeper than that is a thing standing behind the wall,
/// whatever its layers' reach (the far layers' is up to 99 steps): drawn at the wall's depth it would cover what stands
/// between them (Harry at the dark school's shelves), so it stays where its depth puts it. A limit on the distance, not on
/// the layers: a notice and a door's picture lie a few of the game's units behind walls of the far layers.
pub(crate) const LAID_DEEPEST: f64 = 4.0 * ORDER_STEP;

/// A face of a mesh drawn otherwise than its corners give, by the laid rule (`flats_laid`): its triangle (the first of
/// its three places in `Mesh::indices`), its unit plus one (the corner's `stack` high bits) and its stack.
#[derive(Clone, Debug, PartialEq)]
pub struct Restacked {
    pub first: usize,
    pub unit: u32,
    pub stack: u8,
    /// For a laid face (on its first half): the faces of the surface over it, the frontmost first, each half of a quad by
    /// itself: its contact shade is theirs (ground/surface.rs). Its own, baked where it really lies, under them, is dark.
    pub ground: Vec<Place>,
}

/// Where a face lies on another: that one's first place in `Mesh::indices`, and each of the face's corners (a triangle's
/// last one twice) among its corners (weights; under 0: off it).
pub type Place = (usize, [[f32; 3]; 4]);

/// A plane's way to a 16th: planes turned one way (`SAME_WAY`) are at most a quarter of that apart, so a plane's
/// neighbours are under the keys either side of its own (`way_keys`).
pub(crate) fn way_key(n: [f64; 3]) -> [i32; 3] {
    n.map(|c| (c * 16.0).round() as i32)
}

pub(crate) fn way_keys(n: [f64; 3]) -> Vec<[i32; 3]> {
    let (lo, hi) = (n.map(|c| (c * 16.0).floor() as i32), n.map(|c| (c * 16.0).ceil() as i32));
    let mut keys = Vec::with_capacity(8);
    for x in [lo[0], hi[0]] {
        for y in [lo[1], hi[1]] {
            for z in [lo[2], hi[2]] {
                if !keys.contains(&[x, y, z]) {
                    keys.push([x, y, z]);
                }
            }
        }
    }
    keys
}

/// A face of a mark: a picture the game blends onto what is painted already (`Material::see_through`: blood, a stain, a
/// sheet of paper with soft edges), its unit, its place in the order and its corners in the mesh.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    /// Its face's (a quad's halves the same), by its first corner's place in `Mesh::indices`.
    pub face: u32,
    /// Its corners' units (a corner names the unit of the first face that used it).
    pub units: [u32; 3],
    pub behind: u8,
    pub corners: [[f32; 3]; 3],
}

/// The most a mark is drawn nearer than it lies (metres): one step of the game's order. Within one step the original's
/// order cannot tell the mark's depth from the surface's, so the layers alone decide, and the mark is on the surface.
pub(crate) const MARK_MOST: f64 = ORDER_STEP;

/// Seven points of a face, a hair inside its corners, by their weights: a face lies wholly over a surface where all do.
pub(crate) const FACE_POINTS: [[f64; 3]; 7] =
    [[1.0, 1.0, 1.0], [6.0, 1.0, 1.0], [1.0, 6.0, 1.0], [1.0, 1.0, 6.0], [4.0, 4.0, 1.0], [4.0, 1.0, 4.0], [1.0, 4.0, 4.0]];

/// Point `w` (`FACE_POINTS`) of triangle `t`.
pub(crate) fn face_point(t: &[[f64; 3]; 3], w: &[f64; 3]) -> [f64; 3] {
    let s = w[0] + w[1] + w[2];
    std::array::from_fn(|x| (t[0][x] * w[0] + t[1][x] * w[1] + t[2][x] * w[2]) / s)
}

/// The marks' triangles of a mesh that stand where their corners do (not laid already).
pub(crate) fn marks_of(mesh: &Mesh, flats: &[Flat], sheet_of: &[u32], restacked: &[Restacked]) -> Vec<Mark> {
    let own: std::collections::HashMap<usize, u32> = restacked.iter().map(|r| (r.first, r.unit)).collect();
    let lifted: std::collections::HashSet<u32> = flats.iter().flat_map(|f| &f.patches).filter(|p| p.lift != 0.0).map(|p| p.sheet).collect();
    let mut marks = Vec::new();
    let mut before: Option<[u32; 3]> = None;
    for part in mesh.parts.iter().filter(|p| mesh.materials.get(p.material as usize).is_some_and(|m| m.see_through)) {
        let range = part.first as usize..(part.first as usize + part.count as usize).min(mesh.indices.len());
        let start = range.start;
        for (nth, t) in mesh.indices.get(range).unwrap_or(&[]).chunks_exact(3).enumerate() {
            let units = t.iter().map(|&c| own.get(&(start + 3 * nth)).copied().or_else(|| sheet_of.get(c as usize).copied()).unwrap_or(0));
            let units: Vec<u32> = units.filter(|&u| u > 0 && !lifted.contains(&(u - 1))).map(|u| u - 1).collect();
            if let [a, b, c] = units[..] {
                let corners = std::array::from_fn(|k| std::array::from_fn(|a| mesh.positions.get(t[k] as usize * 3 + a).copied().unwrap_or(0.0)));
                let half = before.filter(|b: &[u32; 3]| t[0] == b[2] && t[1] == b[1]);
                let face = half.map_or(t[0], |b| b[0]);
                marks.push(Mark { face, units: [a, b, c], behind: part.behind, corners });
            }
            before = [t[0], t[1], t[2]].into();
        }
    }
    // (Each face's one after the other: they are asked a face at a time.)
    marks.sort_by_key(|m: &Mark| m.face);
    marks
}

/// Triangle `a` cut by the sides of triangle `b`, each side carried along the way `along` gives at its first corner (one
/// way for all: `b` laid on `a`'s plane along it; from an eye through each corner: `b` as that eye sees it): the corners
/// of what they share (none: they do not meet), all in `a`'s plane.
pub(crate) fn cut_by(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3], along: impl Fn([f64; 3]) -> [f64; 3]) -> Vec<[f64; 3]> {
    let cross = |u: [f64; 3], v: [f64; 3]| [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let turn = dot3(cross(sub3(b[1], b[0]), sub3(b[2], b[0])), along(b[0])).signum();
    let mut shape = a.to_vec();
    for k in 0..3 {
        let (from, m) = (b[k], cross(along(b[k]), sub3(b[(k + 1) % 3], b[k])).map(|c| c * turn));
        let inside = |q: [f64; 3]| dot3(sub3(q, from), m);
        let mut kept = Vec::with_capacity(shape.len() + 1);
        for i in 0..shape.len() {
            let (q, r) = (shape[i], shape[(i + 1) % shape.len()]);
            let (dq, dr) = (inside(q), inside(r));
            if dq >= 0.0 {
                kept.push(q);
            }
            if (dq > 0.0 && dr < 0.0) || (dq < 0.0 && dr > 0.0) {
                kept.push(std::array::from_fn(|x| q[x] + (r[x] - q[x]) * dq / (dq - dr)));
            }
        }
        shape = kept;
        if shape.len() < 3 {
            return Vec::new();
        }
    }
    shape
}

/// Where `q` lies among the corners of triangle `t` (in its plane), as weights.
pub(crate) fn weights_in(t: &[[f64; 3]; 3], q: [f64; 3]) -> [f64; 3] {
    let (e0, e1, w) = (sub3(t[1], t[0]), sub3(t[2], t[0]), sub3(q, t[0]));
    let (d00, d01, d11, d20, d21) = (dot3(e0, e0), dot3(e0, e1), dot3(e1, e1), dot3(w, e0), dot3(w, e1));
    let det = d00 * d11 - d01 * d01;
    if det.abs() < 1e-18 {
        return [1.0, 0.0, 0.0];
    }
    let (v, u) = ((d11 * d20 - d01 * d21) / det, (d00 * d21 - d01 * d20) / det);
    [1.0 - v - u, v, u]
}

/// The step of a plane's offset where it is looked up (`plane_key`): four times `IN_PLANE`.
pub(crate) const PLANE_CELL: f32 = IN_PLANE * 4.0;

/// Where a plane is looked up: its way to a 64th and its offset to `PLANE_CELL`.
pub(crate) fn plane_key(normal: [f32; 3], offset: f32) -> [i32; 4] {
    let n = normal.map(|v| nearest_whole(v * 64.0));
    [n[0], n[1], n[2], offset_cell(offset)]
}

/// The offset's part of `plane_key`.
pub(crate) fn offset_cell(offset: f32) -> i32 {
    whole_below(offset / PLANE_CELL)
}

/// `v.round() as i32`, for every `v`. (Spelled out: a processor asked for no more than Windows asks of every PC rounds by
/// a call to a library, many times the work, and an effect's planes ask it a dozen times.)
fn nearest_whole(v: f32) -> i32 {
    // (The number just under a half, so what lies just under a half itself is not carried up by the sum.)
    (v + 0.5f32.next_down().copysign(v)) as i32
}

/// `v.floor() as i32`, for every `v` (as `nearest_whole`).
fn whole_below(v: f32) -> i32 {
    let toward_zero = v as i32;
    toward_zero.saturating_sub(i32::from(toward_zero as f32 > v))
}

/// Whether two triangles of one plane overlap (not only touch): their corners on the plane's two widest axes, each
/// drawn in a hundredth towards its middle, apart along none of their edges (the converter's stacks' test).
pub(crate) fn triangles_overlap(normal: [f64; 3], a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> bool {
    let most = (0..3).max_by(|&i, &j| normal[i].abs().total_cmp(&normal[j].abs())).unwrap_or(0);
    let (u, v) = match most {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let flat = |t: &[[f64; 3]; 3]| {
        let t = t.map(|p| [p[u], p[v]]);
        let mid = [(t[0][0] + t[1][0] + t[2][0]) / 3.0, (t[0][1] + t[1][1] + t[2][1]) / 3.0];
        t.map(|p| [mid[0] + (p[0] - mid[0]) * 0.99, mid[1] + (p[1] - mid[1]) * 0.99])
    };
    let (a, b) = (flat(a), flat(b));
    for t in [&a, &b] {
        for i in 0..3 {
            let (p, q) = (t[i], t[(i + 1) % 3]);
            let axis = [p[1] - q[1], q[0] - p[0]];
            let span = |s: &[[f64; 2]; 3]| {
                let d = s.map(|x| x[0] * axis[0] + x[1] * axis[1]);
                (d[0].min(d[1]).min(d[2]), d[0].max(d[1]).max(d[2]))
            };
            let ((a0, a1), (b0, b1)) = (span(&a), span(&b));
            if a1 <= b0 || b1 <= a0 {
                return false;
            }
        }
    }
    true
}

/// The side a mesh's faces are seen from along the way their corners turn (`Flat::side`): that of the game's own
/// normals on most of its faces (the original's facing rule keeps the corners' order; facing.wgsl), -1 for the rooms.
fn seen_side(mesh: &Mesh) -> f64 {
    let at = |i: u32| -> [f64; 3] { std::array::from_fn(|a| f64::from(mesh.positions.get(i as usize * 3 + a).copied().unwrap_or(0.0))) };
    let normal = |i: u32| -> [f64; 3] { std::array::from_fn(|a| f64::from(mesh.normals.get(i as usize * 3 + a).copied().unwrap_or(0.0))) };
    let (mut with, mut against) = (0usize, 0usize);
    for t in mesh.indices.chunks_exact(3) {
        let p = [at(t[0]), at(t[1]), at(t[2])];
        let (u, v) = (sub3(p[1], p[0]), sub3(p[2], p[0]));
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let k = (0..3).fold([0.0; 3], |s, c| { let m = normal(t[c]); [s[0] + m[0], s[1] + m[1], s[2] + m[2]] });
        let d = n[0] * k[0] + n[1] * k[1] + n[2] * k[2];
        if d > 0.0 { with += 1 } else if d < 0.0 { against += 1 }
    }
    if with > against { 1.0 } else { -1.0 }
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Whether `q`, lying in the plane of triangle `t`, is inside it (its edges included, to a hair).
pub(crate) fn inside_triangle(t: &[[f64; 3]; 3], q: [f64; 3]) -> bool {
    let (e0, e1, w) = (sub3(t[1], t[0]), sub3(t[2], t[0]), sub3(q, t[0]));
    let (d00, d01, d11, d20, d21) = (dot3(e0, e0), dot3(e0, e1), dot3(e1, e1), dot3(w, e0), dot3(w, e1));
    let det = d00 * d11 - d01 * d01;
    if det.abs() < 1e-18 {
        return false;
    }
    let (v, u) = ((d11 * d20 - d01 * d21) / det, (d00 * d21 - d01 * d20) / det);
    const HAIR: f64 = 1e-6;
    v >= -HAIR && u >= -HAIR && v + u <= 1.0 + HAIR
}

/// A mesh's planes (`GpuMesh::flats`), each with its patches: its triangles by bone and plane (faces turned the other
/// way in one plane are another: they are never seen together, so never tie), those of a plane that overlap one
/// another a sheet. A triangle whose corners are placed by more than one bone (a bent joint) lies in no fixed plane
/// and is left out. With each corner's sheet plus one (its first face's; 0 for a bent one) and how many sheets there
/// are, and the faces the laid rule draws otherwise than their corners give (`Restacked`).
///
/// The laid rule (docs/notes/coplanar-faces.md, "Faces laid on a surface"). The game draws whole faces in its order:
/// a face at its depth plus its layer's steps (`ORDER_STEP`, `MeshPart::behind`), so a face of a nearer layer lying a
/// little behind a face of a farther layer is drawn over it, as long as it lies less than their layers' steps behind.
/// The game lays its flat pieces on its walls and floors so: a notice, a plaque, a sign, a poster, a door's picture,
/// a whole number of its units behind the surface they hang on, and draws them over it. The card decides by depth and
/// would hide them. So a face that lies wholly under faces of farther layers turned its way (seven points of it each
/// under one within their layers' reach), parallel to one of them at one distance (its corners within `IN_PLANE` of
/// one distance behind that face's plane), nearer than their layers' reach and than `LAID_DEEPEST`, is drawn in that face's plane (the
/// frontmost such face's; if that face is itself laid, where it is drawn): in depth only, so it stays on the screen
/// exactly where the game draws it (`Patch::lift`; renderer.rs `InPlane` gives each picture how much nearer, scene.wgsl
/// `nearer_of`). There it takes its place among the plane's faces by the stacks' rule (its layer first). A face that
/// meets the surface at a slant is laid only where it is a mark, a picture blended onto what is painted already
/// (`Material::see_through`), by the marks' rule: a mark's face that lies wholly along faces of farther layers turned
/// to its side (seven points of it, each going under one by less than `MARK_MOST` or standing off it by less than
/// `LAID_DEEPEST`) and goes under them somewhere is drawn nearer, whole and in depth only, by the deepest it goes under
/// (at most `MARK_MOST`), and a stack's step over them: a blood pool on bent ground, the blood on a washbasin's bowl.
/// A solid face at a slant (the lighthouse's trim along its curved wall) is a shape of its own: left by depth, as
/// "What covers what" decided (docs/plan/what-we-changed.md).
pub(crate) fn flats_laid(mesh: &Mesh) -> (Vec<Flat>, Vec<u32>, u32, Vec<Restacked>) {
    struct Tri {
        p: [[f64; 3]; 3],
        normal: [f64; 3],
        offset: f64,
        bone: u16,
        behind: u8,
        top: u8,
        bounds: [f32; 6],
        corners: [u32; 3],
        group: u16,
        /// The other half of its face, where the face is a quad (its place in the list), and the face's corners.
        half: Option<usize>,
        face: [[f64; 3]; 4],
        /// Its first place in `Mesh::indices`.
        first: usize,
        /// Whether it is a mark's (`Material::see_through`).
        mark: bool,
        /// How far it is drawn from its own plane (along `normal`, metres; the laid rule), and whether it is laid.
        lift: f64,
        laid: bool,
    }
    let at = |i: u32| -> [f64; 3] { std::array::from_fn(|a| f64::from(mesh.positions.get(i as usize * 3 + a).copied().unwrap_or(0.0))) };
    let bone = |i: u32| mesh.bones.get(i as usize).copied().unwrap_or(0);
    let mut tris: Vec<Tri> = Vec::new();
    for part in &mesh.parts {
        let range = part.first as usize..(part.first as usize + part.count as usize).min(mesh.indices.len());
        let start = range.start;
        let mark = mesh.materials.get(part.material as usize).is_some_and(|m| m.see_through);
        for (nth, t) in mesh.indices.get(range).unwrap_or(&[]).chunks_exact(3).enumerate() {
            if bone(t[0]) != bone(t[1]) || bone(t[0]) != bone(t[2]) {
                continue;
            }
            let p = [at(t[0]), at(t[1]), at(t[2])];
            let (u, v) = (std::array::from_fn::<f64, 3, _>(|a| p[1][a] - p[0][a]), std::array::from_fn::<f64, 3, _>(|a| p[2][a] - p[0][a]));
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if length < 1e-12 {
                continue;
            }
            let normal = n.map(|c| c / length);
            let offset = normal[0] * p[0][0] + normal[1] * p[0][1] + normal[2] * p[0][2];
            let top = t.iter().map(|&i| mesh.stacks.get(i as usize).copied().unwrap_or(0)).max().unwrap_or(0);
            let bounds = std::array::from_fn(|k| {
                let v = p.iter().map(|c| c[k % 3] as f32);
                if k < 3 { v.fold(f32::INFINITY, f32::min) } else { v.fold(f32::NEG_INFINITY, f32::max) }
            });
            tris.push(Tri { p, normal, offset, bone: bone(t[0]), behind: part.behind, top, bounds, corners: [t[0], t[1], t[2]], group: part.group, mark, half: None, face: [p[0], p[1], p[2], p[2]], first: start + 3 * nth, lift: 0.0, laid: false });
        }
    }
    // The game's faces: a quad's halves are 0-1-2 and 2-1-3, one after the other (`faces_of`).
    let mut i = 0;
    while i + 1 < tris.len() {
        let (a, b) = (&tris[i], &tris[i + 1]);
        if b.first == a.first + 3 && b.corners[0] == a.corners[2] && b.corners[1] == a.corners[1] {
            let face = [a.p[0], a.p[1], a.p[2], b.p[2]];
            (tris[i].half, tris[i].face) = (Some(i + 1), face);
            (tris[i + 1].half, tris[i + 1].face) = (Some(i), face);
            i += 1;
        }
        i += 1;
    }
    // The laid rule: which faces lie on a surface of a farther layer, and how far each is drawn from its own plane.
    let side = seen_side(mesh);
    let mut grounds: Vec<Vec<Place>> = vec![Vec::new(); tris.len()];
    let mut on: std::collections::HashMap<usize, Vec<u16>> = std::collections::HashMap::new();
    let mut filed: std::collections::HashMap<usize, Filed> = std::collections::HashMap::new();
    {
        // The faces by their way (`way_key`) and the metre cells their box covers across it, a face's own way's widest
        // axis left out.
        let across = |n: [f64; 3]| match (0..3).max_by(|&i, &j| n[i].abs().total_cmp(&n[j].abs())).unwrap_or(0) {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        
        let mut ways: std::collections::HashMap<([i32; 3], i32, i32), Vec<usize>> = std::collections::HashMap::new();
        for (i, t) in tris.iter().enumerate() {
            let (u, v) = across(t.normal);
            let k = way_key(t.normal);
            for cu in t.bounds[u].floor() as i32..=t.bounds[u + 3].floor() as i32 {
                for cv in t.bounds[v].floor() as i32..=t.bounds[v + 3].floor() as i32 {
                    ways.entry((k, cu, cv)).or_default().push(i);
                }
            }
        }
        // How wide a face is (metres): its area, both halves of a quad, over its longest reach.
        fn width(tris: &[Tri], i: usize) -> f64 {
            let area = |t: &Tri| {
                let (u, v) = (sub3(t.p[1], t.p[0]), sub3(t.p[2], t.p[0]));
                dot3([u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]], t.normal).abs() / 2.0
            };
            let a = &tris[i];
            let reach = |m: usize, n: usize| {
                let e = sub3(a.face[m], a.face[n]);
                dot3(e, e).sqrt()
            };
            let long = (1..4).flat_map(|m| (0..m).map(move |n| (m, n))).map(|(m, n)| reach(m, n)).fold(0.0, f64::max);
            (area(a) + a.half.map_or(0.0, |h| area(&tris[h]))) / long
        }
        // Each face's direct cover: the frontmost face of a farther layer it lies parallel to at one distance, and that
        // distance (metres, along the side it is seen from).
        let mut cover: Vec<Option<(usize, f64)>> = vec![None; tris.len()];
        let mut middle: Vec<Option<usize>> = vec![None; tris.len()];
        // The faces of farther layers round each laid face: those it may be laid on.
        let mut round: Vec<(usize, Vec<usize>)> = Vec::new();
        for (i, a) in tris.iter().enumerate() {
            if mesh.parts.iter().all(|q| q.behind <= a.behind) {
                continue;
            }
            let (u, v) = across(a.normal);
            // (Moved along its way as far as a face may be laid, a slanted face goes this far across.)
            let slant = (1.0 - a.normal[3 - u - v].powi(2)).max(0.0).sqrt() * LAID_DEEPEST + 0.01;
            let mut near: Vec<usize> = Vec::new();
            for key in way_keys(a.normal) {
                for cu in (a.bounds[u] as f64 - slant).floor() as i32..=(a.bounds[u + 3] as f64 + slant).floor() as i32 {
                    for cv in (a.bounds[v] as f64 - slant).floor() as i32..=(a.bounds[v + 3] as f64 + slant).floor() as i32 {
                        if let Some(list) = ways.get(&(key, cu, cv)) {
                            near.extend(list.iter().copied().filter(|&j| {
                                let b = &tris[j];
                                j != i && b.behind > a.behind && b.bone == a.bone && dot3(a.normal, b.normal) >= f64::from(SAME_WAY)
                            }));
                        }
                    }
                }
            }
            near.sort_unstable();
            near.dedup();
            if near.is_empty() {
                continue;
            }
            // How far behind a face of a farther layer `b` this one may lie: their layers' steps apart in the order,
            // and never deeper than a laid face lies (`LAID_DEEPEST`).
            let reach = |b: &Tri| (f64::from(b.behind - a.behind) * ORDER_STEP).min(LAID_DEEPEST);
            let ahead = |b: &Tri, q: [f64; 3]| -> f64 { side * (b.offset - dot3(b.normal, q)) };
            let mut best: Option<(usize, f64)> = None;
            for &j in &near {
                let b = &tris[j];
                let d = a.p.map(|q| ahead(b, q));
                let (lo, hi) = (d[0].min(d[1]).min(d[2]), d[0].max(d[1]).max(d[2]));
                let mid = (lo + hi) / 2.0;
                if hi - lo > f64::from(IN_PLANE) || mid <= f64::from(IN_PLANE) || mid >= reach(b) || best.is_some_and(|(_, g)| g >= mid) {
                    continue;
                }
                let far = mid as f32 + IN_PLANE;
                if (0..3).any(|x| a.bounds[x] > b.bounds[x + 3] + far || b.bounds[x] > a.bounds[x + 3] + far) {
                    continue;
                }
                let moved = a.p.map(|q| std::array::from_fn(|x| q[x] + b.normal[x] * side * mid));
                if triangles_overlap(b.normal, &moved, &b.p) {
                    best = Some((j, mid));
                }
            }
            let Some(best) = best else { continue };
            // (Narrower than it lies deep: an edge of a solid thing behind the surface, no picture on it.)
            if width(&tris, i) < best.1 {
                continue;
            }
            // Wholly under: seven points of it, each under some face of a farther layer turned its way within reach.
            let under = |q: [f64; 3]| {
                near.iter().any(|&j| {
                    let b = &tris[j];
                    let at = ahead(b, q);
                    at > f64::from(IN_PLANE) && at < reach(b) && inside_triangle(&b.p, std::array::from_fn(|x| q[x] + b.normal[x] * side * at))
                })
            };
            let points = [[1.0, 1.0, 1.0], [6.0, 1.0, 1.0], [1.0, 6.0, 1.0], [1.0, 1.0, 6.0], [4.0, 4.0, 1.0], [4.0, 1.0, 4.0], [1.0, 4.0, 4.0]];
            if points.iter().all(|w: &[f64; 3]| {
                let s = w[0] + w[1] + w[2];
                under(std::array::from_fn(|x| (a.p[0][x] * w[0] + a.p[1][x] * w[1] + a.p[2][x] * w[2]) / s))
            }) {
                cover[i] = Some(best);
                // The frontmost face over its middle (a quad's, on its halves' shared edge): the one the original's order
                // is asked against (`Filed`).
                let mid: [f64; 3] = std::array::from_fn(|x| if a.half.is_some() { (a.face[1][x] + a.face[2][x]) / 2.0 } else { (a.p[0][x] + a.p[1][x] + a.p[2][x]) / 3.0 });
                let mut front: Option<(usize, f64)> = None;
                for &j in &near {
                    let b = &tris[j];
                    let at = ahead(b, mid);
                    let on: [f64; 3] = std::array::from_fn(|x| mid[x] + b.normal[x] * side * at);
                    if at > f64::from(IN_PLANE) && at < reach(b) && front.is_none_or(|(_, g)| at > g) && inside_triangle(&b.p, on) {
                        front = Some((j, at));
                    }
                }
                middle[i] = front.map(|f| f.0);
                round.push((i, near));
            }
        }
        let mut alone: Vec<usize> = Vec::new();
        // Each is drawn in the plane of the face at the end of its covers (a sign on its plate on the wall: the wall's),
        // so that it is one of that plane's faces whatever the rounding of its own corners. (Deeper than a laid face lies
        // through its covers, it is not laid at all.)
        fn end(i: usize, cover: &[Option<(usize, f64)>], depth: usize) -> usize {
            match cover[i] {
                Some((j, _)) if depth < 16 => end(j, cover, depth + 1),
                _ => i,
            }
        }
        // A face is laid whole or not at all: both halves of a quad in one plane (their corners are shared on the card).
        for i in 0..tris.len() {
            if let Some(h) = tris[i].half {
                let plane = |i: usize| cover[i].map(|_| (tris[end(i, &cover, 0)].offset / f64::from(IN_PLANE)).round());
                if middle[i].is_none() || middle[h].is_none() || plane(i).zip(plane(h)).is_none_or(|(a, b)| (a - b).abs() > 1.0) {
                    alone.extend([i, h]);
                }
            } else if middle[i].is_none() {
                alone.push(i);
            }
        }
        for i in alone {
            cover[i] = None;
        }
        for (i, m) in middle.iter().enumerate() {
            if let Some(j) = *m {
                let whole = |i: usize| tris[i].face.map(|c| c.map(|v| v as f32));
                filed.insert(i, Filed { face: whole(i), cover: whole(j), steps: tris[j].behind - tris[i].behind });
            }
        }
        // The faces of farther layers over each laid face, the frontmost first: whose shade it takes (`Restacked::ground`).
        for (i, near) in &round {
            let (i, half) = (*i, tris[*i].half);
            if cover[i].is_none() || half.is_some_and(|h| h < i) {
                continue;
            }
            let face = tris[i].face;
            let halves = || [Some(i), half].into_iter().flatten().map(|k| &tris[k].p);
            let mut over: Vec<(f64, Place)> = Vec::new();
            let other = round.iter().find(|x| Some(x.0) == half).map_or(&[][..], |x| x.1.as_slice());
            let mut all: Vec<usize> = near.iter().chain(other).copied().collect();
            all.sort_unstable();
            all.dedup();
            for b in all.into_iter().map(|j| &tris[j]) {
                let onto = |q: [f64; 3]| -> [f64; 3] { std::array::from_fn(|x| q[x] + b.normal[x] * (b.offset - dot3(b.normal, q))) };
                let at = side * (b.offset - dot3(b.normal, face[1]));
                let reach = (f64::from(b.behind - tris[i].behind) * ORDER_STEP).min(LAID_DEEPEST);
                if at > f64::from(IN_PLANE) && at < reach && halves().any(|p| triangles_overlap(b.normal, &p.map(onto), &b.p)) {
                    over.push((at, (b.first, face.map(|q| weights_in(&b.p, onto(q)).map(|w| w as f32)))));
                }
            }
            over.sort_by(|a, b| b.0.total_cmp(&a.0));
            grounds[i] = over.into_iter().map(|o| o.1).collect();
        }
        for i in 0..tris.len() {
            let last = end(i, &cover, 0);
            if last == i {
                continue;
            }
            // (The last one is laid nowhere: its plane is its own.)
            let (normal, offset) = (tris[last].normal, tris[last].offset);
            let t = &mut tris[i];
            let lift = t.face.iter().map(|&q| offset - dot3(normal, q)).sum::<f64>() / 4.0;
            if side * lift >= LAID_DEEPEST {
                continue;
            }
            t.p = t.p.map(|q| std::array::from_fn(|x| q[x] + normal[x] * lift));
            (t.normal, t.offset, t.lift, t.laid) = (normal, offset, lift, true);
            t.bounds = std::array::from_fn(|k| {
                let v = t.p.iter().map(|c| c[k % 3] as f32);
                if k < 3 { v.fold(f32::INFINITY, f32::min) } else { v.fold(f32::NEG_INFINITY, f32::max) }
            });
        }
        // The groups of the faces each is laid on: those of farther layers it overlaps in the plane it is drawn in.
        for (i, near) in round {
            let a = &tris[i];
            if a.laid {
                let mut groups: Vec<u16> = near
                    .into_iter()
                    .map(|j| &tris[j])
                    .filter(|b| (dot3(b.normal, a.p[0]) - b.offset).abs() <= 2.0 * f64::from(IN_PLANE) && triangles_overlap(b.normal, &a.p, &b.p))
                    .map(|b| b.group)
                    .collect();
                groups.sort_unstable();
                groups.dedup();
                on.insert(i, groups);
            }
        }
    }
    // The marks' rule: each mark's face not laid yet, those of the farther layers first, and in one layer as the stacks'
    // rule has it (the lower stack first, then the later face, so the earlier ends on top): each lies on the marks laid
    // before it where they are drawn, so two that overlap never tie. With each, the faces it goes over, so it stays over
    // them where another thing moves them.
    let mut mark_over: Vec<(usize, usize)> = Vec::new();
    let mut marked: Vec<usize> = (0..tris.len()).filter(|&i| tris[i].mark && !tris[i].laid).collect();
    marked.sort_by_key(|&i| (std::cmp::Reverse(tris[i].behind), tris[i].top, std::cmp::Reverse(i)));
    // The faces a mark may lie on, by the metre cells of a grid in plan round the marks (asked with the mark's box grown
    // by the farthest it may stand off, so a face laid above, moved at most a step, is found too).
    let off = LAID_DEEPEST as f32;
    let nearest = marked.iter().map(|&i| tris[i].behind).min();
    let mut round = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
    for b in marked.iter().map(|&i| &tris[i].bounds) {
        round = [round[0].min(b[0]), round[1].min(b[2]), round[2].max(b[3]), round[3].max(b[5])];
    }
    let from = [(round[0] - 2.0 * off).floor(), (round[1] - 2.0 * off).floor()];
    let size = [0, 1].map(|n| if marked.is_empty() { 0 } else { (round[n + 2] + 2.0 * off - from[n]).floor() as i32 + 1 });
    // (A box's cells, none where it lies outside the grid.)
    let cells = move |b: &[f32; 6], grown: f32| {
        let along = |n: usize| {
            let (low, high) = ([b[0], b[2]][n] - grown - from[n], [b[3], b[5]][n] + grown - from[n]);
            (low.floor() as i32).max(0)..(high.floor() as i32 + 1).min(size[n])
        };
        let (x, z) = (along(0), along(1));
        x.flat_map(move |x| z.clone().map(move |z| (x * size[1] + z) as usize))
    };
    let mut in_cells: Vec<Vec<usize>> = vec![Vec::new(); size[0] as usize * size[1] as usize];
    for (j, b) in tris.iter().enumerate().filter(|(_, b)| nearest.is_some_and(|n| b.behind > n || b.mark)) {
        for cell in cells(&b.bounds, 0.0) {
            in_cells[cell].push(j);
        }
    }
    for i in marked {
        // (A quad's halves together: laid whole, by one amount, or not at all; their corners are shared on the card.)
        let halves = || [Some(i), tris[i].half].into_iter().flatten();
        if tris[i].laid || tris[i].half.is_some_and(|h| h < i && tris[h].mark && !tris[h].laid) || halves().any(|k| !tris[k].mark || tris[k].laid) {
            continue;
        }
        let Some(under) = halves().map(|k| {
            let a = &tris[k];
            let mut near: Vec<usize> = cells(&a.bounds, 2.0 * off)
                .flat_map(|c| &in_cells[c])
                .copied()
                .filter(|&j| {
                    let b = &tris[j];
                    (b.behind > a.behind || (b.behind == a.behind && b.mark && b.laid)) && b.bone == a.bone && dot3(a.normal, b.normal) > 0.0 && (0..3).all(|x| a.bounds[x] <= b.bounds[x + 3] + off && b.bounds[x] <= a.bounds[x + 3] + off)
                })
                .collect();
            near.sort_unstable();
            near.dedup();
            // How far face `b` lies in front of point `q` along the mark's own way, and whether the mark lies along it
            // there. (A mark of its own layer is no surface to lie on, only to be over.)
            let ahead = |b: &Tri, q: [f64; 3]| side * (b.offset - dot3(b.normal, q)) / dot3(a.normal, b.normal);
            let reach = |b: &Tri| if b.behind == a.behind { MARK_MOST } else { LAID_DEEPEST.min(f64::from(b.behind - a.behind) * ORDER_STEP) };
            let along = |b: &Tri, at: f64| at <= MARK_MOST && at >= -reach(b);
            let over = |b: &Tri, q: [f64; 3], at: f64| inside_triangle(&b.p, std::array::from_fn(|x| q[x] + a.normal[x] * side * at));
            let wholly = FACE_POINTS.iter().all(|w| {
                let q = face_point(&a.p, w);
                near.iter().map(|&j| &tris[j]).any(|b| b.behind > a.behind && along(b, ahead(b, q)) && over(b, q, ahead(b, q)))
            });
            // Each face it lies along, with how far under it goes.
            let along_it: Vec<(usize, f64)> = near
                .iter()
                .filter_map(|&j| {
                    let b = &tris[j];
                    let shared = cut_by(&a.p, &b.p, |_| a.normal);
                    // (Slivers along an edge the two only touch at are not shared.)
                    let size = (1..shared.len().max(1) - 1).map(|k| {
                        let (u, v) = (sub3(shared[k], shared[0]), sub3(shared[k + 1], shared[0]));
                        dot3([u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]], a.normal).abs()
                    });
                    let most = shared.iter().map(|&q| ahead(b, q)).fold(f64::NEG_INFINITY, f64::max);
                    (size.sum::<f64>() > f64::from(IN_PLANE).powi(2) && shared.iter().all(|&q| along(b, ahead(b, q)))).then_some((j, most))
                })
                .collect();
            // (One it only stands off it need not be raised over.)
            let under: Vec<(usize, f64)> = along_it.iter().copied().filter(|u| u.1 >= -f64::from(IN_PLANE)).collect();
            // (Lying in one plane with all of them is the same-plane rule's, whose stacks hold it already.)
            let slants = under.iter().any(|&(j, at)| at > f64::from(IN_PLANE) || (tris[j].top > 0 && dot3(a.normal, tris[j].normal) < f64::from(SAME_WAY)));
            wholly.then_some((k, under, along_it, slants))
        }).collect::<Option<Vec<_>>>() else { continue };
        let all = || under.iter().flat_map(|(_, u, _, _)| u);
        let deepest = all().map(|u| u.1).fold(0.0f64, f64::max);
        let top = all().map(|u| tris[u.0].top).max().unwrap_or(0).saturating_add(1);
        let mut groups: Vec<u16> = all().map(|u| &tris[u.0]).filter(|b| b.behind > tris[i].behind).map(|b| b.group).collect();
        groups.sort_unstable();
        groups.dedup();
        if groups.is_empty() || !under.iter().any(|u| u.3) {
            continue;
        }
        // (The original's order is asked face by face where a laid piece has one wall behind it (`Filed`). A mark lies over
        // several faces of one bent surface, some nearer and some farther than itself: asked of one of them it would come
        // and go whole as the camera moves. So it is asked of none: always over, by a step of the order at most.)
        let asked = Filed { face: [[0.0; 3]; 4], cover: [[0.0; 3]; 4], steps: 1 };
        // The surface's faces it lies along, the frontmost over its middle first: whose shade it takes (`Restacked::ground`).
        {
            let (n, face) = (tris[i].normal, tris[i].face);
            let mut along: Vec<usize> = under.iter().flat_map(|u| &u.2).map(|u| u.0).filter(|&j| tris[j].behind > tris[i].behind).collect();
            along.sort_unstable();
            along.dedup();
            let onto = |j: usize, q: [f64; 3]| (tris[j].offset - dot3(tris[j].normal, q)) / dot3(n, tris[j].normal);
            along.sort_by(|&a, &b| (side * onto(b, face[1])).total_cmp(&(side * onto(a, face[1]))));
            grounds[i] = along.into_iter().map(|j| (tris[j].first, face.map(|q| weights_in(&tris[j].p, std::array::from_fn(|x| q[x] + n[x] * onto(j, q))).map(|w| w as f32)))).collect();
        }
        for (k, u, _, _) in under {
            on.insert(k, groups.clone());
            filed.insert(k, asked);
            mark_over.extend(u.into_iter().map(|(j, _)| (j, k)));
            let t = &mut tris[k];
            let way = t.normal.map(|c| c * side * deepest);
            t.p = t.p.map(|q| std::array::from_fn(|x| q[x] + way[x]));
            t.offset += side * deepest;
            t.lift = side * deepest;
            t.top = t.top.max(top);
            t.laid = true;
            t.bounds = std::array::from_fn(|x| {
                let v = t.p.iter().map(|c| c[x % 3] as f32);
                if x < 3 { v.fold(f32::INFINITY, f32::min) } else { v.fold(f32::NEG_INFINITY, f32::max) }
            });
        }
    }
    // The planes: triangles of one bone lying in one plane (a plane's cell and its neighbours'), and in each plane the
    // sheets: triangles overlapping one another.
    fn find(root: &mut [usize], mut a: usize) -> usize {
        while root[a] != a {
            root[a] = root[root[a]];
            a = root[a];
        }
        a
    }
    let key = |t: &Tri| plane_key(t.normal.map(|c| c as f32), t.offset as f32);
    let mut cells: std::collections::HashMap<[i32; 4], Vec<usize>> = std::collections::HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        cells.entry(key(t)).or_default().push(i);
    }
    let in_plane = |a: &Tri, b: &Tri| {
        a.bone == b.bone
            && a.normal[0] * b.normal[0] + a.normal[1] * b.normal[1] + a.normal[2] * b.normal[2] >= f64::from(SAME_WAY)
            && (a.offset - b.offset).abs() <= f64::from(IN_PLANE)
    };
    let (mut plane, mut sheet): (Vec<usize>, Vec<usize>) = ((0..tris.len()).collect(), (0..tris.len()).collect());
    let mut keys: Vec<&[i32; 4]> = cells.keys().collect();
    keys.sort();
    for k in keys {
        // The cell's triangles with the next cell's, swept along an axis the plane runs along (not its way's largest).
        let mut list: Vec<usize> = cells[k].clone();
        list.extend(cells.get(&[k[0], k[1], k[2], k[3] + 1]).map_or(&[][..], |v| v.as_slice()));
        let way = tris[list[0]].normal;
        let x = if way[0].abs() >= way[1].abs() && way[0].abs() >= way[2].abs() { 1 } else { 0 };
        list.sort_by(|&a, &b| tris[a].bounds[x].total_cmp(&tris[b].bounds[x]).then(a.cmp(&b)));
        list.dedup();
        // Each triangle joined to the first of the planes met so far it lies in (a cell holds few).
        let mut planes: Vec<usize> = Vec::new();
        for &i in &list {
            match planes.iter().find(|&&r| in_plane(&tris[r], &tris[i])) {
                Some(&r) => {
                    let (ra, rb) = (find(&mut plane, r), find(&mut plane, i));
                    plane[ra.max(rb)] = ra.min(rb);
                }
                None => planes.push(i),
            }
        }
        for (n, &i) in list.iter().enumerate() {
            for &j in &list[n + 1..] {
                let (a, b) = (&tris[i], &tris[j]);
                if b.bounds[x] >= a.bounds[x + 3] {
                    break;
                }
                if !in_plane(a, b) {
                    continue;
                }
                let apart = (0..3).any(|x| a.bounds[x] >= b.bounds[x + 3] || b.bounds[x] >= a.bounds[x + 3]) && {
                    // Flat across an axis, a box has no width there: apart only by more than the plane's reach.
                    (0..3).any(|x| a.bounds[x] > b.bounds[x + 3] + IN_PLANE || b.bounds[x] > a.bounds[x + 3] + IN_PLANE)
                };
                if !apart && triangles_overlap(a.normal, &a.p, &b.p) {
                    let (ra, rb) = (find(&mut sheet, i), find(&mut sheet, j));
                    sheet[ra.max(rb)] = ra.min(rb);
                }
            }
        }
    }
    // A laid quad's halves are one sheet (they touch and do not overlap), so the whole face has one unit.
    for i in 0..tris.len() {
        if let Some(h) = tris[i].half.filter(|&h| h > i && tris[i].laid) {
            let (a, b) = (find(&mut sheet, i), find(&mut sheet, h));
            sheet[a.max(b)] = a.min(b);
        }
    }
    // The laid faces' places among the faces of the plane they are drawn in: the stacks' rule (convert's meshes.rs
    // `stacks`) over that plane's faces with them, the farther layer first; in one layer the one that lies deepest
    // first (the game files it farthest), the plane's own faces after those laid on it; at one depth by the stacks the
    // converter gave, and else the later face first, so the earlier ends on top; each face a step over the highest of those before it that it overlaps, and never lower than its own stack.
    // Only the faces round the laid ones are asked (the rest keep their stacks).
    let mut restack: std::collections::HashMap<usize, u8> = std::collections::HashMap::new();
    if tris.iter().any(|t| t.laid) {
        let mut by_plane: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
        for i in 0..tris.len() {
            by_plane.entry(find(&mut plane, i)).or_default().push(i);
        }
        let mut roots: Vec<usize> = by_plane.keys().copied().collect();
        roots.sort_unstable();
        for root in roots {
            let members = &by_plane[&root];
            let laid: Vec<usize> = members.iter().copied().filter(|&i| tris[i].laid).collect();
            if laid.is_empty() {
                continue;
            }
            let reach: [f32; 6] = std::array::from_fn(|k| {
                let v = laid.iter().map(|&i| tris[i].bounds[k]);
                if k < 3 { v.fold(f32::INFINITY, f32::min) - IN_PLANE } else { v.fold(f32::NEG_INFINITY, f32::max) + IN_PLANE }
            });
            let mut order: Vec<usize> = members.iter().copied().filter(|&i| (0..3).all(|x| tris[i].bounds[x] <= reach[x + 3] && reach[x] <= tris[i].bounds[x + 3])).collect();
            let depth = |i: usize| (tris[i].lift.abs() / f64::from(IN_PLANE)).round() as i64;
            order.sort_by_key(|&i| (std::cmp::Reverse(tris[i].behind), std::cmp::Reverse(depth(i)), tris[i].top, std::cmp::Reverse(i)));
            let mut stack: Vec<u8> = Vec::with_capacity(order.len());
            for n in 0..order.len() {
                let a = &tris[order[n]];
                let over = (0..n).filter(|&m| triangles_overlap(a.normal, &a.p, &tris[order[m]].p)).map(|m| stack[m].saturating_add(1)).max().unwrap_or(0);
                let s = over.max(a.top);
                stack.push(s);
                if a.laid || s != a.top {
                    restack.insert(order[n], s);
                }
            }
        }
        for (&i, &s) in &restack {
            tris[i].top = s;
        }
        // (A mark lies in a plane of its own, so a surface stacked anew above takes the marks on it along, those on the
        // farther surfaces first, as they were laid.)
        for &(under, over) in &mark_over {
            let least = tris[under].top.saturating_add(1);
            if tris[over].top < least {
                tris[over].top = least;
                restack.insert(over, least);
            }
            // (Both halves of a quad alike.)
            if let Some(h) = tris[over].half.filter(|&h| tris[h].laid && tris[h].top != tris[over].top) {
                let most = tris[over].top.max(tris[h].top);
                for k in [over, h] {
                    tris[k].top = most;
                    restack.insert(k, most);
                }
            }
        }
    }
    // Numbered in the triangles' order: planes, sheets, and each sheet's patches (one per place in the order, and
    // each laid face its own).
    let mut flats: Vec<Flat> = Vec::new();
    let (mut flat_of, mut sheet_of) = (std::collections::HashMap::new(), std::collections::HashMap::new());
    let mut patch_of: std::collections::HashMap<(usize, u8, u64, usize), (usize, usize)> = std::collections::HashMap::new();
    let mut corners = vec![0u32; mesh.positions.len() / 3];
    let mut restacked: Vec<Restacked> = Vec::with_capacity(restack.len());
    let mut unit_of: Vec<u32> = Vec::with_capacity(tris.len());
    for i in 0..tris.len() {
        let (rp, rs) = (find(&mut plane, i), find(&mut sheet, i));
        let t = &tris[i];
        let f = *flat_of.entry(rp).or_insert_with(|| {
            flats.push(Flat {
                bone: t.bone,
                normal: t.normal.map(|c| c as f32),
                offset: t.offset as f32,
                bounds: t.bounds,
                patches: Vec::new(),
                layered: Vec::new(),
                side: side as f32,
                laid: Vec::new(),
                surface: Vec::new(),
                off: 0.0,
            });
            flats.len() - 1
        });
        let next = sheet_of.len() as u32;
        let s = *sheet_of.entry(rs).or_insert(next);
        let flat = &mut flats[f];
        flat.bounds = std::array::from_fn(|k| if k < 3 { flat.bounds[k].min(t.bounds[k]) } else { flat.bounds[k].max(t.bounds[k]) });
        // (A laid face its own: whether it is seen over its surface is asked face by face. 0: the others together.)
        let key = (rs, t.behind, t.lift.to_bits(), if t.laid { 1 + t.half.map_or(i, |h| h.min(i)) } else { 0 });
        let unit = match patch_of.get(&key) {
            Some(&(pf, pp)) => {
                let patch = &mut flats[pf].patches[pp];
                patch.top = patch.top.max(t.top);
                patch.bounds = std::array::from_fn(|k| if k < 3 { patch.bounds[k].min(t.bounds[k]) } else { patch.bounds[k].max(t.bounds[k]) });
                patch.sheet
            }
            None => {
                let unit = patch_of.len() as u32;
                if t.laid && let Some(&filed) = filed.get(&i) {
                    // (On the faces under either half.)
                    let mut on: Vec<u16> = [Some(i), t.half].into_iter().flatten().filter_map(|i| on.get(&i)).flatten().copied().collect();
                    on.sort_unstable();
                    on.dedup();
                    flat.laid.push(Laid { sheet: unit, lift: t.lift as f32, on, filed, halves: Vec::with_capacity(2), group: t.group });
                }
                patch_of.insert(key, (f, flat.patches.len()));
                flat.patches.push(Patch { sheet: unit, group: s, behind: t.behind, bounds: t.bounds, top: t.top, lift: t.lift as f32 });
                unit
            }
        };
        if t.laid && let Some(l) = flats[f].laid.iter_mut().find(|l| l.sheet == unit) {
            l.halves.push(t.p.map(|q| std::array::from_fn(|x| (q[x] - t.normal[x] * t.lift) as f32)));
        }
        unit_of.push(unit);
        if t.behind > 0 {
            let whole = t.face.map(|c| c.map(|v| v as f32));
            // (A quad's halves are its corners 0-1-2 and 2-1-3.)
            let fourth = if t.half.is_some_and(|h| h < i) { whole[0] } else { whole[3] };
            let corners = std::array::from_fn(|k| (t.first + k) as u32);
            let flat = &mut flats[f];
            let way = flat.normal.map(f64::from);
            flat.off = t.p.iter().map(|&c| (dot3(way, c) - f64::from(flat.offset)).abs() as f32).fold(flat.off, f32::max);
            flat.surface.push(SurfaceFace { p: t.p.map(|c| c.map(|v| v as f32)), fourth, corners, behind: t.behind, group: t.group, sheet: unit });
        }
        if let Some(&stack) = restack.get(&i) {
            restacked.push(Restacked { first: t.first, unit: unit + 1, stack, ground: if t.laid { grounds.get_mut(i).map(std::mem::take).unwrap_or_default() } else { Vec::new() } });
        }
        for &c in &t.corners {
            if let Some(c) = corners.get_mut(c as usize).filter(|c| **c == 0) {
                *c = unit + 1;
            }
        }
    }
    // Within each sheet, each farther patch under each nearer one.
    for flat in &mut flats {
        for a in &flat.patches {
            for b in &flat.patches {
                if a.group == b.group && a.behind > b.behind {
                    flat.layered.push((a.group, a.sheet, b.sheet));
                }
            }
        }
    }
    // And each mark over the faces it lies on, wherever they are (`Flat::layered` of the plane they are in).
    let mut patch_at: std::collections::HashMap<u32, (usize, u32)> = std::collections::HashMap::new();
    if !mark_over.is_empty() {
        for (f, flat) in flats.iter().enumerate() {
            patch_at.extend(flat.patches.iter().map(|p| (p.sheet, (f, p.group))));
        }
    }
    for (under, over) in mark_over {
        let (under, over) = (unit_of[under], unit_of[over]);
        if let Some(&(f, group)) = patch_at.get(&under)
            && under != over
            && !flats[f].layered.contains(&(group, under, over))
        {
            flats[f].layered.push((group, under, over));
        }
    }
    let count = patch_of.len() as u32;
    (flats, corners, count, restacked)
}

/// `skeleton` kept, its rest pose put on the card.
fn skeleton_on_card(device: &wgpu::Device, name: &str, skeleton: &Skeleton) -> GpuSkeleton {
    use wgpu::util::DeviceExt;
    let mut bytes: Vec<u8> = skeleton.rest.iter().flat_map(|v| v.to_le_bytes()).collect();
    if bytes.is_empty() {
        bytes.resize(4, 0);
    }
    let rest = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(name),
        contents: &bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    GpuSkeleton { parents: skeleton.parents.clone(), rest }
}

/// A picture put on the card as a texture array (one layer per colour row), with its bind group.
fn upload_picture(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout, picture: &Picture, name: &str) -> GpuPicture {
    upload_texels(device, queue, layout, [picture.width, picture.height, picture.layers], &picture.texels, name)
}

/// A picture of `size` (across, down, layers) on the card from its `texels`, four bytes each (missing ones clear),
/// written to the card from where they are (copied only when some are missing).
fn upload_texels(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout, size: [u32; 3], texels: &[u8], name: &str) -> GpuPicture {
    let (width, height) = (size[0].max(1), size[1].max(1));
    let layers = size[2].max(1);
    let size = wgpu::Extent3d { width, height, depth_or_array_layers: layers };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(name),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let whole = (width * height * layers * 4) as usize;
    let texels: std::borrow::Cow<'_, [u8]> = if texels.len() >= whole {
        texels[..whole].into()
    } else {
        let mut padded = texels.to_vec();
        padded.resize(whole, 0);
        padded.into()
    };
    // Every layer in one write; one write a layer where the second would start at a place the card copies from none
    // (`COPY_START`: Direct3D 12, a height wgpu's rows make no multiple of; it then waited without end).
    let layer = u64::from((width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)) * u64::from(height);
    let each = if layer.is_multiple_of(crate::ground::COPY_START) { layers } else { 1 };
    for first in (0..layers).step_by(each as usize) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { origin: wgpu::Origin3d { x: 0, y: 0, z: first }, ..texture.as_image_copy() },
            &texels,
            wgpu::TexelCopyBufferLayout { offset: u64::from(first) * u64::from(width * height * 4), bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
            wgpu::Extent3d { depth_or_array_layers: each, ..size },
        );
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(name),
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }],
    });
    GpuPicture { group, width, height, layers, detail: [1, 1], marks: Arc::from(Vec::new()), solid_in: RefCell::default() }
}

impl GpuPicture {
    /// The picture's marks kept (a 3D picture's), from the texels as put on the card (missing ones clear).
    fn with_marks(mut self, picture: &Picture) -> GpuPicture {
        let whole = (self.width * self.height * self.layers) as usize;
        self.marks = (0..whole).map(|i| mark_of(picture.texels.get(i * 4 + 3).copied().unwrap_or(0))).collect::<Vec<u8>>().into();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole numbers a plane is looked up by are the library's, over numbers of every size, halves and their neighbours.
    #[test]
    fn whole_numbers_are_the_library_s() {
        let halves = (-300..300).flat_map(|n| {
            let v = n as f32 * 0.5;
            [v, v.next_up(), v.next_down()]
        });
        // (All 2^32 were compared once, Dec 27, 2026: none differs.)
        for v in halves.chain((0..=u32::MAX).step_by(65_521).map(f32::from_bits)) {
            assert_eq!(nearest_whole(v), v.round() as i32, "{v}");
            assert_eq!(whole_below(v), v.floor() as i32, "{v}");
        }
    }

    fn mesh(corners: usize, indices: Vec<u32>, parts: &[(u32, u32)]) -> Mesh {
        let parts = parts.iter().map(|&(first, count)| MeshPart { material: 0, first, count, group: 0, behind: 0 }).collect();
        Mesh { positions: vec![0.0; corners * 3], indices, parts, ..Mesh::default() }
    }

    #[test]
    fn a_quad_is_one_face_and_a_triangle_another() {
        // A quad's halves 0-1-2 and 2-1-3 as the converter writes them, then a triangle of its own.
        let m = mesh(7, vec![0, 1, 2, 2, 1, 3, 4, 5, 6], &[(0, 9)]);
        let (indices, source, faces) = faces_of(&m, 7);
        assert_eq!(indices, m.indices);
        assert_eq!(source, (0..7).collect::<Vec<u32>>());
        for face in &faces[..4] {
            assert_eq!(*face, [0, 1, 2, 3]);
        }
        for face in &faces[4..] {
            assert_eq!(*face, [4, 5, 6, NO_CORNER]);
        }
    }

    #[test]
    fn a_quad_folded_flat_on_itself_leans_its_second_half_over_its_first() {
        // A square cut from its corner 0 to a fourth corner past the shared edge, then on it, and folded back over the
        // first half in its plane, a hair off it and a millimetre off it.
        let quad = |fourth: [f32; 3]| Mesh {
            positions: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], fourth].concat(),
            indices: vec![0, 1, 2, 2, 1, 3],
            stacks: vec![2; 4],
            bones: vec![0; 4],
            parts: vec![MeshPart { material: 0, first: 0, count: 6, group: 0, behind: 0 }],
            ..Mesh::default()
        };
        let words = |m: &Mesh| {
            let (drawn, source, faces) = faces_of(m, 4);
            let (_, sheet_of, _, restacked) = flats_laid(m);
            stack_words(m, &drawn, &source, &faces, &sheet_of, &restacked)
        };
        let steps = |m: &Mesh| words(m).iter().map(|w| w & 0xFF).collect::<Vec<u32>>();
        assert_eq!(steps(&quad([1.0, 1.0, 0.0])), [4, 4, 4, 4], "a flat quad");
        assert_eq!(steps(&quad([0.5, 0.5, 0.0])), [4, 4, 4, 4], "a triangle with a corner on its edge");
        assert_eq!(steps(&quad([0.4, 0.4, 0.001])), [4, 4, 4, 4], "folded, a millimetre off itself: the depth's to order");
        for z in [0.0, 0.0001] {
            let w = words(&quad([0.4, 0.4, z]));
            assert_eq!(w.iter().map(|w| w & 0xFF).collect::<Vec<u32>>(), [4, 4, 4, 5], "folded flat");
            assert!(w.iter().all(|x| x >> 8 == w[0] >> 8), "its halves move together");
        }
        // Bent across two bones it keeps no plane.
        let bent = Mesh { bones: vec![0, 0, 0, 1], ..quad([0.4, 0.4, 0.0]) };
        assert_eq!(steps(&bent), [4, 4, 4, 4]);
    }

    #[test]
    fn a_shared_corner_is_copied() {
        // Two triangles in two parts naming corners 2 and 1 both: two faces, the second's shared corners copied.
        let m = mesh(4, vec![0, 1, 2, 2, 1, 3], &[(0, 3), (3, 3)]);
        let (indices, source, faces) = faces_of(&m, 4);
        assert_eq!(indices, vec![0, 1, 2, 4, 5, 3]);
        assert_eq!(source, vec![0, 1, 2, 3, 2, 1]);
        assert_eq!(faces[0], [0, 1, 2, NO_CORNER]);
        assert_eq!(faces[3], [4, 5, 3, NO_CORNER]);
        assert_eq!(faces[4], [4, 5, 3, NO_CORNER]);
    }
}
