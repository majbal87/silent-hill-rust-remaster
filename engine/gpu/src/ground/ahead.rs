// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The baked grounding read ahead: a room's bake is read when the room's mesh is loaded, not when the room is first
//! drawn, so the room stands with its shade in its first picture (asked for from the first drawing on, it stood without
//! for a few pictures and then darkened); and with it the still things' that darken it, so each has its shade in the
//! first picture that knows it stands still (`still`: its second game step).
//!
//! **When.** A mesh read by the loader threads (`resources`) that has a bake (a room) tells its laid faces, which its
//! planes were just worked with (`Ahead::brought`), and its bake is read; loaded by the game again (a walk back), it is
//! read again where the atlas has let it go (`Ahead::loaded`). A room read, its still placements are worked
//! (`still::work`). Only while the grounding is drawn (`Ahead::set_on`).
//!
//! **What waits for it: nothing.** It is read on threads of its own, begun once nothing the game's step waits for is
//! still being read, what the drawing asked for first. What it brings is ready for the card (its texels in a buffer the
//! atlas is copied from), so laying it is a copy the card makes.
//!
//! **The atlas's order is the drawing's.** A room or a still placement is asked for when it is first drawn, with the next
//! number (`Ground::lay_in_order`); read already, it is only handed over sooner. What is never drawn takes no place in
//! the atlas, so the atlas is laid out, and the picture drawn, as if nothing were read ahead.
//!
//! **What is never drawn does not pile up**: past `MOST_ROOMS` and `MOST_STILLS` the one longest since loaded is let go
//! (and read when it is drawn), and what a room shown for `NOT_SHOWN` still has not drawn.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::objects::{PLACEMENTS, placement_name, read_stored};
use super::still::{self, Done, Job, Kept, RoomShades, Worked};
use super::surface::{LaidFace, read_shaded};
use super::{RoomGround, room_file};

/// The bytes of rooms' texels read ahead and not drawn yet, at most (the streets' nine chunks around the camera are 44 MB
/// at most, 29 at the middle of the old town's; a room's 2.5 MB on the mean).
const MOST_ROOMS: u64 = 48 << 20;
/// The bytes of still placements worked ahead and not drawn yet, at most (one is 3.6 MB on the mean as the drawing
/// keeps it, a room's all together 86 MB at most).
const MOST_STILLS: u64 = 96 << 20;
/// A room shown this long, those of its still placements that were not drawn are let go (a door's other state, a thing
/// taken before): read when they are drawn.
const NOT_SHOWN: Duration = Duration::from_secs(30);
/// The threads reading the rooms' bakes (the still placements have one of their own).
const READERS: usize = 2;
/// The longest what is read ahead waits for what the game's step waits for.
const GIVES_WAY: Duration = Duration::from_millis(250);

/// A room's bake as the drawing lays it: its texels made the atlas's four bytes each, in rows as the card copies them
/// (`row` bytes each), and its corners' places in it (texels).
pub(crate) struct Bake {
    pub width: u32,
    pub height: u32,
    pub row: u32,
    pub texels: wgpu::Buffer,
    pub places: Vec<[f32; 2]>,
}

/// Where a bake asked for by the drawing goes: the number it was asked with, its room, and it (none: no bake).
pub(super) type Asked = Sender<(u64, String, Option<Bake>)>;

/// How far something read ahead is.
enum At<T> {
    /// Not begun.
    Wanted,
    Reading,
    /// Read, not drawn yet.
    In(T),
}

struct Room {
    name: Arc<str>,
    /// (None: it has no bake, or no texel.)
    at: At<Option<Bake>>,
    /// The drawing asked for it before it was in: with this number, to be sent here.
    asked: Option<(u64, Asked)>,
}

impl Room {
    fn bytes(&self) -> u64 {
        if let At::In(Some(b)) = &self.at { b.texels.size() } else { 0 }
    }
}

/// A still placement of a room read: its file's name, and that room.
struct Placement {
    file: Arc<str>,
    room: Arc<str>,
    shades: Option<RoomShades>,
    at: At<Worked>,
    /// The drawing asked for it while it was being worked.
    asked: Option<(Job, Sender<Done>)>,
    /// When its room was first drawn.
    shown: Option<Instant>,
}

impl Placement {
    fn bytes(&self) -> u64 {
        if let At::In(w) = &self.at { w.bytes() } else { 0 }
    }
}

/// The still placements stored: their files' names, and each room's.
#[derive(Default)]
struct Stored {
    files: HashSet<String>,
    of_room: HashMap<String, Vec<Arc<str>>>,
    /// Both are known.
    listed: bool,
}

#[derive(Default)]
struct State {
    /// The grounding is drawn.
    on: bool,
    /// The resources are gone: the readers end.
    gone: bool,
    /// Each mesh read: a room's faces laid on others of its own, as its load found them; none for one with no room's bake.
    laid: HashMap<Arc<str>, Option<Arc<Vec<LaidFace>>>>,
    /// The rooms the drawing asked for and holds.
    held: HashSet<String>,
    /// The rooms wanted, being read, or read and not drawn yet, the longest since loaded first.
    rooms: Vec<Room>,
    stored: Stored,
    /// The still placements (files' names) the drawing asked for and holds.
    stills_held: HashSet<String>,
    /// Those of the rooms read, as `rooms`.
    stills: Vec<Placement>,
    /// Those the drawing asked for that are not among them, each with where it goes.
    jobs: VecDeque<(Job, Sender<Done>)>,
    /// One of those is being worked.
    working: bool,
}

impl State {
    /// The still placements of room `room` wanted (`shades`: its bake as their work reads it, where it is at hand; `shown`:
    /// since when it is drawn), those the drawing holds aside.
    fn want_stills(&mut self, room: &Arc<str>, shades: Option<RoomShades>, shown: Option<Instant>) {
        let files = self.stored.of_room.get(&**room).filter(|_| self.on).cloned().unwrap_or_default();
        for file in files {
            if !self.stills_held.contains(&*file) && self.stills.iter().all(|p| p.file != file) {
                self.stills.push(Placement { file, room: room.clone(), shades: shades.clone(), at: At::Wanted, asked: None, shown });
            }
        }
    }
}

/// The baked grounding read ahead (the module's words), shared by the loader threads, the game's loads and the drawing.
#[derive(Default)]
pub(crate) struct Ahead {
    state: Mutex<State>,
    told: Condvar,
}

/// What `list` holds past `most` bytes let go, the longest since loaded first (dropped by the caller, the lock let go).
fn past<T>(list: &mut Vec<T>, most: u64, bytes: impl Fn(&T) -> u64) -> Vec<T> {
    let mut all: u64 = list.iter().map(&bytes).sum();
    let mut gone = Vec::new();
    while all > most
        && let Some(i) = list.iter().position(|x| bytes(x) > 0)
    {
        let x = list.remove(i);
        all -= bytes(&x);
        gone.push(x);
    }
    gone
}

impl Ahead {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---- The loads' side ----

    /// Whether the grounding is drawn: not drawn, nothing is read ahead and what was is let go.
    pub fn set_on(&self, on: bool) {
        let mut state = self.state();
        state.on = on;
        let gone = (!on).then(|| {
            let rooms: Vec<Room> = state.rooms.extract_if(.., |r| r.asked.is_none()).collect();
            let stills: Vec<Placement> = state.stills.extract_if(.., |p| p.asked.is_none()).collect();
            (rooms, stills)
        });
        drop(state);
        drop(gone);
        self.told.notify_all();
    }

    /// Mesh `name` read by a loader thread, with its laid faces (none: it has no room's bake).
    pub fn brought(&self, name: &Arc<str>, laid: Option<Vec<LaidFace>>) {
        self.state().laid.insert(name.clone(), laid.map(Arc::new));
        self.loaded(name);
    }

    /// Mesh `name` loaded by the game, its record read (now or before): a room's bake is read, unless the drawing holds
    /// it.
    pub fn loaded(&self, name: &Arc<str>) {
        let mut state = self.state();
        if !state.on || state.laid.get(name).is_none_or(Option::is_none) || state.held.contains(&**name) {
            return;
        }
        // (Loaded again before it was drawn: the latest again.)
        let room = match state.rooms.iter().position(|r| r.name == *name) {
            Some(i) => state.rooms.remove(i),
            None => Room { name: name.clone(), at: At::Wanted, asked: None },
        };
        state.rooms.push(room);
        drop(state);
        self.told.notify_all();
    }

    /// The readers end.
    pub fn end(&self) {
        let mut state = self.state();
        state.gone = true;
        let gone = (std::mem::take(&mut state.rooms), std::mem::take(&mut state.stills));
        drop(state);
        drop(gone);
        self.told.notify_all();
    }

    // ---- The drawing's side ----

    /// Room `name` first drawn, asked for with number `asked`: its bake where it is in (or it is known to have none), else
    /// sent to `to` once it is.
    pub(super) fn ask(&self, name: &str, asked: u64, to: &Asked) -> Option<Option<Bake>> {
        let mut state = self.state();
        state.held.insert(name.to_string());
        if state.laid.get(name).is_some_and(Option::is_none) {
            return Some(None);
        }
        let now = Some(Instant::now());
        state.stills.iter_mut().filter(|p| &*p.room == name).for_each(|p| p.shown = p.shown.or(now));
        match state.rooms.iter().position(|r| &*r.name == name) {
            Some(i) if matches!(state.rooms[i].at, At::In(_)) => match state.rooms.remove(i).at {
                At::In(bake) => return Some(bake),
                _ => return None,
            },
            Some(i) => state.rooms[i].asked = Some((asked, to.clone())),
            None => state.rooms.push(Room { name: Arc::from(name), at: At::Wanted, asked: Some((asked, to.clone())) }),
        }
        drop(state);
        self.told.notify_all();
        None
    }

    /// The drawing let room `name` go: read ahead again when the game loads it again.
    pub(super) fn let_go(&self, name: &str) {
        self.state().held.remove(name);
    }

    /// The still placement of `job` first drawn: as worked where it is in, with the job back; else sent to `to` once it
    /// is. (One that keeps being seen is worked with what the grounding takes as it is set: never ahead.)
    pub(super) fn ask_still(&self, job: Job, to: &Sender<Done>) -> Option<Done> {
        let file = placement_name(&job.name, &job.world);
        let mut state = self.state();
        let mut gone = None;
        match state.stills.iter().position(|p| *p.file == *file) {
            Some(i) if job.kept_seen() || matches!(state.stills[i].at, At::Wanted) => {
                gone = Some(state.stills.remove(i));
                state.jobs.push_back((job, to.clone()));
            }
            Some(i) if matches!(state.stills[i].at, At::In(_)) => {
                let placement = state.stills.remove(i);
                state.stills_held.insert(file);
                return match placement.at {
                    At::In(worked) => Some(job.done(worked)),
                    _ => None,
                };
            }
            Some(i) => state.stills[i].asked = Some((job, to.clone())),
            None => state.jobs.push_back((job, to.clone())),
        }
        if state.stored.files.contains(&file) {
            state.stills_held.insert(file);
        }
        drop(state);
        drop(gone);
        self.told.notify_all();
        None
    }

    /// The drawing let the still placement of file `file` go.
    pub(super) fn still_let_go(&self, file: &str) {
        self.state().stills_held.remove(file);
    }

    /// Nothing is wanted or being read.
    pub(super) fn quiet(&self) -> bool {
        let state = self.state();
        let rooms = state.rooms.iter().all(|r| matches!(r.at, At::In(_)));
        rooms && state.jobs.is_empty() && !state.working && state.stills.iter().all(|p| matches!(p.at, At::In(_))) && (state.stored.listed || !state.on)
    }

    // ---- The readers' side ----

    /// Room `name`'s laid faces as its mesh's load found them (none: its mesh was not read by a loader thread).
    pub(super) fn laid(&self, name: &str) -> Option<Arc<Vec<LaidFace>>> {
        self.state().laid.get(name).cloned().flatten()
    }

    /// What `pick` takes, waited for (asked again each time something changed, and now and then); none: the resources are
    /// gone.
    fn wait<T>(&self, pick: impl Fn(&mut State) -> Option<T>) -> Option<T> {
        let mut state = self.state();
        loop {
            if state.gone {
                return None;
            }
            if let Some(it) = pick(&mut state) {
                return Some(it);
            }
            state = self.told.wait_timeout(state, NOT_SHOWN).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// The next room to read: one the drawing asked for first; whether it did.
    fn next_room(&self) -> Option<(Arc<str>, bool)> {
        self.wait(|state| {
            let wanted = |r: &Room| matches!(r.at, At::Wanted);
            let i = state.rooms.iter().position(|r| wanted(r) && r.asked.is_some()).or_else(|| state.rooms.iter().position(wanted))?;
            let r = &mut state.rooms[i];
            r.at = At::Reading;
            Some((r.name.clone(), r.asked.is_some()))
        })
    }

    /// Room `name` read (`shades`: as the still placements' work reads it): sent to the drawing where it asked, else
    /// kept for it; its still placements wanted.
    fn room_read(&self, name: &Arc<str>, bake: Option<Bake>, shades: Option<RoomShades>) {
        let mut state = self.state();
        // (Let go while it was read: the grounding turned off.)
        let Some(i) = state.rooms.iter().position(|r| r.name == *name) else { return };
        let shown = state.rooms[i].asked.is_some().then(Instant::now);
        if shades.is_some() {
            state.want_stills(name, shades, shown);
        }
        if let Some((asked, to)) = state.rooms[i].asked.take() {
            state.rooms.remove(i);
            let _ = to.send((asked, name.to_string(), bake));
        } else {
            state.rooms[i].at = At::In(bake);
        }
        let gone = past(&mut state.rooms, MOST_ROOMS, Room::bytes);
        drop(state);
        drop(gone);
        self.told.notify_all();
    }

    /// The still placement of file `file` worked: sent to the drawing where it asked, else kept for it.
    fn still_worked(&self, file: &str, worked: Option<Worked>) {
        let mut state = self.state();
        let Some(i) = state.stills.iter().position(|p| *p.file == *file) else { return };
        let mut gone = Vec::new();
        match (state.stills[i].asked.take(), worked) {
            (Some((job, to)), worked) => {
                state.stills.remove(i);
                let _ = to.send(job.done(worked.unwrap_or_default()));
            }
            (None, Some(worked)) => {
                state.stills[i].at = At::In(worked);
                gone = past(&mut state.stills, MOST_STILLS, Placement::bytes);
            }
            (None, None) => gone.push(state.stills.remove(i)),
        }
        drop(state);
        drop(gone);
    }

    /// The stored placements listed: their files, then each room's (a model of a room's own is named for it; one of a
    /// library stands in many, and its file says which rooms it darkens).
    fn list(&self, records: &Path) {
        let mut names: Vec<String> = std::fs::read_dir(records.join(PLACEMENTS)).into_iter().flatten().filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| n.ends_with(".bin")).collect();
        names.sort();
        self.state().stored.files = names.iter().cloned().collect();
        let mut of_room: HashMap<String, Vec<Arc<str>>> = HashMap::new();
        for name in names {
            let own = name.split('@').next().and_then(|mesh| mesh.rsplit_once('.')).map(|(room, _)| format!("meshes/{room}")).filter(|room| room_file(records, room).is_file());
            let rooms: Vec<String> = match own {
                Some(room) => vec![room],
                None => read_stored(&records.join(PLACEMENTS).join(&name)).map(|(_, _, p)| p.rooms.into_iter().map(|r| r.room).collect()).unwrap_or_default(),
            };
            let file: Arc<str> = Arc::from(name);
            for room in rooms {
                let files = of_room.entry(room).or_default();
                if files.last() != Some(&file) {
                    files.push(file.clone());
                }
            }
        }
        let mut state = self.state();
        state.stored.of_room = of_room;
        state.stored.listed = true;
        // (The rooms read before this was known.)
        let read: Vec<Arc<str>> = state.rooms.iter().filter(|r| matches!(r.at, At::In(_))).map(|r| r.name.clone()).collect();
        read.iter().for_each(|room| state.want_stills(room, None, None));
        let held: Vec<Arc<str>> = state.held.iter().map(|r| Arc::from(r.as_str())).collect();
        held.iter().for_each(|room| state.want_stills(room, None, Some(Instant::now())));
    }
}

/// The readers of the bakes under `records` for `ahead`, each waiting (`give_way`, up to the time it is given) for what
/// the game's step waits for before one the drawing did not ask for.
pub(crate) fn start(ahead: &Arc<Ahead>, records: &Path, device: &wgpu::Device, give_way: impl Fn(Duration) + Clone + Send + 'static) {
    let spawn = |name: &str, go: Box<dyn FnOnce() + Send>| {
        std::thread::Builder::new().name(name.into()).spawn(go).expect("the grounding's reader starts");
    };
    for _ in 0..READERS {
        let (ahead, records, device, give_way) = (ahead.clone(), records.to_path_buf(), device.clone(), give_way.clone());
        spawn(
            "ground in",
            Box::new(move || {
                while let Some((name, asked)) = ahead.next_room() {
                    if !asked {
                        give_way(GIVES_WAY);
                    }
                    let shades = read_shaded(&records, &name, ahead.laid(&name)).map(Arc::new);
                    let bake = shades.as_ref().and_then(|s| bake(&device, &s.0));
                    ahead.room_read(&name, bake, shades);
                }
            }),
        );
    }
    let (ahead, records, device) = (ahead.clone(), records.to_path_buf(), device.clone());
    spawn(
        "ground still",
        Box::new(move || {
            // (Nothing listed while the grounding was never drawn: the disc's conversion, a check of the records.)
            if ahead.wait(|s| (s.on || !s.jobs.is_empty()).then_some(())).is_none() {
                return;
            }
            ahead.list(&records);
            let mut kept = Kept::new(ahead.clone());
            enum Next {
                Asked(Box<(Job, Sender<Done>)>),
                Ahead(Arc<str>, Arc<str>, Option<RoomShades>),
                /// (Let go here, the lock let go: megabytes.)
                Gone(Vec<Placement>),
            }
            let next = || {
                ahead.wait(|state| {
                    if let Some(job) = state.jobs.pop_front() {
                        state.working = true;
                        return Some(Next::Asked(Box::new(job)));
                    }
                    let gone: Vec<Placement> = state.stills.extract_if(.., |p| p.asked.is_none() && p.shown.is_some_and(|s| s.elapsed() > NOT_SHOWN)).collect();
                    if !gone.is_empty() {
                        return Some(Next::Gone(gone));
                    }
                    let wanted = |p: &Placement| matches!(p.at, At::Wanted);
                    let i = state.stills.iter().position(wanted)?;
                    let p = &mut state.stills[i];
                    p.at = At::Reading;
                    Some(Next::Ahead(p.file.clone(), p.room.clone(), p.shades.take()))
                })
            };
            while let Some(next) = next() {
                match next {
                    Next::Gone(gone) => drop(gone),
                    Next::Asked(asked) => {
                        let (job, to) = *asked;
                        let worked = still::work(&job, &records, &device, &mut kept);
                        let _ = to.send(job.done(worked));
                        ahead.state().working = false;
                    }
                    Next::Ahead(file, room, shades) => {
                        give_way(GIVES_WAY);
                        if let Some(shades) = shades {
                            kept.keep_room(&room, shades);
                        }
                        ahead.still_worked(&file, still::work_ahead(&records.join(PLACEMENTS).join(&*file), &records, &device, &mut kept));
                    }
                }
            }
        }),
    );
}

/// Bake `room` as read, ready for the card.
fn bake(device: &wgpu::Device, room: &RoomGround) -> Option<Bake> {
    if room.width == 0 || room.height == 0 || room.width > super::SIDE || room.height > super::SIDE {
        return None;
    }
    let row = (room.width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let texels = for_the_card(device, u64::from(row) * u64::from(room.height), |to| {
        for (line, from) in to.chunks_exact_mut(row as usize).zip(room.texels.chunks_exact(room.width as usize * 2)) {
            for (to, t) in line.chunks_exact_mut(4).zip(from.chunks_exact(2)) {
                to.copy_from_slice(&[t[0], t[1], 0, 255]);
            }
        }
    });
    Some(Bake { width: room.width, height: room.height, row, texels, places: room.places.clone() })
}

/// A buffer of `bytes` bytes the card copies from as it is, written by `write` here, once (never on the drawing's
/// thread).
pub(super) fn for_the_card(device: &wgpu::Device, bytes: u64, write: impl FnOnce(&mut [u8])) -> wgpu::Buffer {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ground read"),
        size: bytes,
        usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: true,
    });
    write(&mut buffer.slice(..).get_mapped_range_mut());
    buffer.unmap();
    buffer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::Gpu;
    use crate::ground::write_room;

    /// The rooms loaded are read while the grounding is drawn; past `MOST_ROOMS` those longest since loaded are let go,
    /// and read when the drawing asks; one the drawing holds is not read again until it lets it go; the grounding turned
    /// off, nothing is kept or read.
    #[test]
    fn rooms_loaded_and_never_drawn_do_not_pile_up() {
        let gpu = Gpu::headless().unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}"));
        let dir = std::env::temp_dir().join(format!("engine-gpu-ground-ahead-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let name = |i: usize| -> Arc<str> { Arc::from(format!("meshes/R{i}")) };
        let (width, height) = (2048, 1536);
        for i in 0..6 {
            let room = RoomGround { width, height, texels: vec![i as u8; (width * height * 2) as usize], places: vec![[1.0, 1.0]] };
            write_room(&room_file(&dir, &name(i)), &room).unwrap();
        }
        let ahead: Arc<Ahead> = Arc::default();
        start(&ahead, &dir, &gpu.device, |_| ());
        let quiet = || {
            let until = Instant::now() + Duration::from_secs(20);
            while !ahead.quiet() {
                assert!(Instant::now() < until, "read in time");
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let read = |i: usize| ahead.state().rooms.iter().any(|r| r.name == name(i));
        // Not drawn: nothing is read.
        ahead.brought(&name(0), Some(Vec::new()));
        assert!(!read(0));
        ahead.set_on(true);
        for i in 0..6 {
            ahead.brought(&name(i), Some(Vec::new()));
            quiet();
        }
        // (Four of 12 MB.)
        assert_eq!((0..6).map(read).collect::<Vec<_>>(), [false, false, true, true, true, true]);
        assert!(ahead.state().rooms.iter().map(Room::bytes).sum::<u64>() <= MOST_ROOMS);
        // The drawing's: one in is handed over at once, one let go is read and sent.
        let (to, came) = std::sync::mpsc::channel();
        assert!(ahead.ask("meshes/R5", 7, &to).flatten().is_some_and(|b| b.texels.size() == 12 << 20));
        assert!(ahead.ask("meshes/R0", 8, &to).is_none());
        let (asked, room, bake) = came.recv_timeout(Duration::from_secs(20)).expect("sent");
        assert!((asked, room.as_str()) == (8, "meshes/R0") && bake.is_some());
        // A mesh with no bake: known at once.
        ahead.brought(&Arc::from("meshes/R9"), None);
        assert!(matches!(ahead.ask("meshes/R9", 9, &to), Some(None)));
        // Held by the drawing: the game's load reads nothing; let go: it does.
        ahead.loaded(&name(5));
        assert!(!read(5));
        ahead.let_go("meshes/R5");
        ahead.loaded(&name(5));
        assert!(read(5));
        quiet();
        ahead.set_on(false);
        assert!(ahead.state().rooms.is_empty());
        ahead.loaded(&name(1));
        assert!(ahead.state().rooms.is_empty());
        ahead.end();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
