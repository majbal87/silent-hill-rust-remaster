// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The file queue's kept rules (U1c, the facts of the translation's fs/queue.rs). The game queues its loads in the
//! order asked, each with the game's own number (0 first, up by one each); a number is done once the finished count
//! has passed it, and the queue's length is the numbers asked less the numbers finished. Each update is a pass of the
//! game's two cursors: the reading one steps the first entry not read yet, then the finishing one steps the front
//! entry once it is read, running what the game does once it is in; in the order asked, at most one entry each a pass.
//! `reset` drops what is queued: the one entry still loading goes on as the only entry, with nothing to do once in,
//! under a new number, so every number given out before counts as done. `wait_until_empty` is checked once per step
//! by its caller's state, never waiting inside the step: each look one update, the emptying seen at the next look (the
//! translation's wait-for-empty loop).
//!
//! **Reads outside an event** are at once (decision F, difference D7): an entry is read and finished in the pass that
//! finds its load in, so a wait with N entries lasts the frames that loop makes. **A read inside an event** (the game
//! in play, its play state the event's) takes the game's own steps of a read, a pass each (the entry's buffer taken,
//! the read checked free to go), is read once the Mac has its load (no disc drive: the owner, Nov 11), then the game's
//! finishing, begun in the pass the read is done and run in the next (docs/notes/event-loads.md). Who asks is decided
//! at the read's first pass. The waits a map makes for its files (the map
//! entry's wait for the queue, enter.rs:194-198; the world's wait for a chunk needed now, chunks.rs:925-941) call
//! `finish_in`: every entry in is finished at once, in the order asked, so the wait ends on the frame its record is in.
//! The part's records (the map's data, its chunks and their collision, models, textures, animations, cutscene tracks,
//! sound banks and songs) are asked with `request_record`: nothing to do once in, the record taken by its asker.
//!
//! An entry dropped by `reset` while its load is not in yet stays in `entries` under its old number (below the
//! finished count, so it is neither counted nor finished) until its load is in, and is then let go. The game's record
//! for an entry with nothing to do once in stays with the loads, for whoever asked for it to take by its `LoadId`.

use engine::Services;
use engine::draw2d::{Picture, TexId, Textures};
use engine::loads::{FromRecord, LoadId, Loads};
use engine::named::{Field, Named, Record, Visitor};

use super::{After, Asked, Entry, Queue};
use crate::{GameData, GameState, PlayState, World};

/// A read's steps inside an event, a pass each: the game's (its buffer taken, the read checked free to go), then read
/// once its load is in.
const TAKE: u8 = 0;
const CHECK: u8 = 1;
const WAIT: u8 = 2;
/// Finishing an entry read inside an event, a pass each: begun (in the pass its read is done), then run.
const FINISH_BEGIN: u8 = 0;
const FINISH_RUN: u8 = 1;

/// What the queue's reads ask of the game: whether it is inside an event; the file an entry's record was made from
/// (the game's number for it; None: our own record, from no file).
trait Reads {
    fn in_event(&self) -> bool;
    fn file(&self, name: Option<&str>) -> Option<u32>;
}

/// Every read at once: the map's waits for their files in the tests.
struct AtOnce;

impl Reads for AtOnce {
    fn in_event(&self) -> bool {
        false
    }
    fn file(&self, _: Option<&str>) -> Option<u32> {
        None
    }
}

/// The game's reads: inside an event while it plays one; each record's file from the converter's sources.
struct GameReads<'a> {
    in_event: bool,
    data: &'a GameData,
}

impl Reads for GameReads<'_> {
    fn in_event(&self) -> bool {
        self.in_event
    }
    fn file(&self, name: Option<&str>) -> Option<u32> {
        self.data.file_of_record(name?).map(|(n, _)| n)
    }
}

/// The game's reads now.
fn game_reads(w: &mut World) -> (&mut Queue, GameReads<'_>) {
    let in_event = in_event(w);
    let World { files, data, .. } = w;
    (files, GameReads { in_event, data })
}

/// The game is inside an event: in play, its play state the event's.
fn in_event(w: &World) -> bool {
    w.states.game_state == GameState::InGame && w.states.play_state == PlayState::EventCall
}

/// The vibration patterns the wait starts: 0 while the queue is waited for, 1 after.
const WAITING_PATTERN: i32 = 0;
const AFTER_WAIT_PATTERN: i32 = 1;

/// A picture record as the converter writes it: texels RGBA8, row by row.
#[derive(Default)]
struct PictureRecord {
    width: u32,
    height: u32,
    texels: Vec<u8>,
}

impl Named for PictureRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.width.visit_field("width", v);
        self.height.visit_field("height", v);
        self.texels.visit_field("texels", v);
    }
}

impl Record for PictureRecord {
    const KIND: &'static str = "pictures";
}

/// What the queue's rules ask of the loads.
trait Source {
    fn is_done(&self, id: LoadId) -> bool;
    /// The picture of a load that is in (None: it came with nothing).
    fn take_picture(&mut self, id: LoadId) -> Option<Picture>;
    /// Lets a load that is in go.
    fn let_go(&mut self, id: LoadId);
}

impl Source for Loads {
    fn is_done(&self, id: LoadId) -> bool {
        Loads::is_done(self, id)
    }
    fn take_picture(&mut self, id: LoadId) -> Option<Picture> {
        let r = self.take::<PictureRecord>(id)?;
        let size = r.width as usize * r.height as usize;
        if r.texels.len() != size * 4 {
            eprintln!("[files] a picture of {} x {} with {} bytes of texels: not used", r.width, r.height, r.texels.len());
            return None;
        }
        let texels = r.texels.chunks_exact(4).map(|t| [t[0], t[1], t[2], t[3]]).collect();
        Some(Picture { width: r.width, height: r.height, texels })
    }
    fn let_go(&mut self, id: LoadId) {
        Loads::let_go(self, id);
    }
}

/// What finishing an entry does with its picture.
trait Pictures {
    fn add(&mut self, picture: Picture) -> TexId;
    /// Whether picture `tex` is still kept (not let go).
    fn kept(&self, tex: TexId) -> bool;
}

impl Pictures for Textures {
    fn add(&mut self, picture: Picture) -> TexId {
        Textures::add(self, picture)
    }
    fn kept(&self, tex: TexId) -> bool {
        self.get(tex).is_some()
    }
}

/// A picture asked of the loads by name with no entry in the queue.
pub(super) fn request_picture_aside(loads: &mut Loads, name: &str) -> LoadId {
    loads.request::<PictureRecord>(name)
}

/// The picture of a load asked aside that is in (None: it came with nothing).
pub(super) fn take_picture_aside(loads: &mut Loads, id: LoadId) -> Option<Picture> {
    Source::take_picture(loads, id)
}

pub(super) fn request_picture(q: &mut Queue, loads: &mut Loads, name: &str) -> u32 {
    let load = loads.request::<PictureRecord>(name);
    let number = queue_load(q, load, After::Picture);
    q.names.push((number, name.to_string()));
    number
}

pub(super) fn request_record<T: FromRecord>(q: &mut Queue, loads: &mut Loads, name: &str) -> Asked {
    let load = loads.request::<T>(name);
    let number = queue_load(q, load, After::Nothing);
    q.names.push((number, name.to_string()));
    Asked { number, load }
}

pub(super) fn request_let_go<T: FromRecord>(q: &mut Queue, loads: &mut Loads, name: &str) -> u32 {
    let load = loads.request::<T>(name);
    let number = queue_load(q, load, After::LetGo);
    q.names.push((number, name.to_string()));
    number
}

/// Queues `load` as the newest entry; its number.
fn queue_load(q: &mut Queue, load: LoadId, after: After) -> u32 {
    let number = q.asked;
    q.asked = q.asked.wrapping_add(1);
    q.entries.push_back(Entry::new(number, load, after));
    number
}

pub(super) fn is_done(q: &Queue, n: u32) -> bool {
    n < q.finished
}

pub(super) fn length(q: &Queue) -> u32 {
    q.asked.wrapping_sub(q.finished)
}

/// Whether `e` still counts (not dropped by a reset).
fn counted(q: &Queue, e: &Entry) -> bool {
    e.number >= q.finished
}

pub(super) fn reset(q: &mut Queue, loads: &mut Loads) {
    reset_from(q, loads)
}

fn reset_from(q: &mut Queue, loads: &mut impl Source) {
    if length(q) == 0 {
        return;
    }
    // The one loading: the first counted entry not read whose load is not in, or whose read inside an event is under
    // way. Those before it are read and not finished, those after it not started: all dropped.
    let loading = q.entries.iter().position(|e| counted(q, e) && !e.read && (!loads.is_done(e.load) || e.timed && e.step == WAIT));
    let mut kept = Vec::new();
    let mut moved = None;
    for (i, e) in std::mem::take(&mut q.entries).into_iter().enumerate() {
        if Some(i) == loading {
            moved = Some(e);
        } else if loads.is_done(e.load) {
            loads.let_go(e.load);
        } else {
            kept.push(e);
        }
    }
    match moved {
        Some(e) => {
            // It goes on under a new number, with nothing to do once in: every number before it counts as done.
            let number = q.asked;
            q.asked = q.asked.wrapping_add(1);
            q.finished = number;
            q.entries.push_back(Entry { number, after: After::Nothing, ..e });
        }
        None => q.finished = q.asked,
    }
    // The dropped loads not in yet, under their old numbers (below the finished count).
    q.entries.extend(kept);
}

pub(super) fn update(q: &mut Queue, loads: &mut Loads, textures: &mut Textures) {
    update_from(q, loads, textures, &mut AtOnce)
}

pub(super) fn update_in_world(w: &mut World, services: &mut Services<'_>) {
    let (files, mut reads) = game_reads(w);
    update_from(files, services.loads, services.textures, &mut reads)
}

/// The reading cursor's pass on entry `i` (the first counted one not read yet).
fn read_step(q: &mut Queue, i: usize, loads: &mut impl Source, reads: &mut impl Reads) {
    let e = q.entries[i];
    if !e.timed {
        if !e.free {
            let name = q.names.iter().find(|(n, _)| *n == e.number).map(|(_, name)| name.as_str());
            match reads.file(name) {
                // Inside an event, a file not read just before: this pass takes its buffer.
                Some(file) if reads.in_event() && q.last_file != Some(file) => {
                    let e = &mut q.entries[i];
                    e.timed = true;
                    e.file = Some(file);
                    e.step = CHECK;
                    return;
                }
                // Cut from the file read just before: in at once with no pass of its own (the game reads the file
                // once).
                Some(file) if q.last_file == Some(file) => q.entries[i].free = true,
                Some(file) => q.entries[i].file = Some(file),
                // Inside an event, a record of no file of its own: no read of its own either.
                None => q.entries[i].free = reads.in_event(),
            }
        }
        // At once: read in the pass that finds its load in.
        if loads.is_done(e.load) {
            q.entries[i].read = true;
            if let Some(file) = q.entries[i].file {
                q.last_file = Some(file);
            }
        }
        return;
    }
    match e.step {
        TAKE => q.entries[i].step = CHECK,
        CHECK => q.entries[i].step = WAIT,
        _ => {
            if loads.is_done(e.load) {
                q.entries[i].read = true;
                q.last_file = e.file;
                q.entries[i].step = FINISH_BEGIN;
            }
        }
    }
}

fn update_from(q: &mut Queue, loads: &mut impl Source, textures: &mut impl Pictures, reads: &mut impl Reads) {
    // Dropped entries whose loads are in are let go.
    q.entries.retain(|e| {
        let gone = e.number < q.finished && loads.is_done(e.load);
        if gone {
            loads.let_go(e.load);
        }
        !gone
    });
    // The load hold: the passes wait for the player's X.
    if q.held {
        return;
    }
    // The reading cursor: an entry with no read of its own passes in the same pass once in.
    while let Some(i) = q.entries.iter().position(|e| counted(q, e) && !e.read) {
        read_step(q, i, loads, reads);
        if !(q.entries[i].free && q.entries[i].read) {
            break;
        }
    }
    // The finishing cursor: one entry a pass; one with no read of its own is finished with no pass of its own.
    let mut passed = false;
    while let Some(front) = q.entries.iter().position(|e| counted(q, e)) {
        let e = q.entries[front];
        if !e.read || passed && !e.free {
            return;
        }
        if e.timed && e.step == FINISH_BEGIN {
            q.entries[front].step = FINISH_RUN;
            return;
        }
        finish(q, front, loads, textures);
        passed |= !e.free;
    }
}

/// Finishes the front entry `front`, read: its picture handed over, the finished count one more.
fn finish(q: &mut Queue, front: usize, loads: &mut impl Source, textures: &mut impl Pictures) {
    let e = q.entries[front];
    q.entries.remove(front);
    match e.after {
        After::Nothing => {}
        After::LetGo => loads.let_go(e.load),
        After::Picture => {
            // A picture of a record already kept is that same picture (a record never changes while the game runs):
            // the request is given the kept one, so the map's markings, a save screen, the Options or a still read
            // again add nothing. The read itself is the game's, as before.
            let name = q.names.iter().find(|(n, _)| *n == e.number).map(|(_, name)| name.clone());
            let kept = name.as_deref().and_then(|name| {
                q.picture_names.iter().rev().find(|(t, n)| n == name && textures.kept(*t)).map(|&(t, _)| t)
            });
            if let Some(tex) = kept {
                loads.let_go(e.load);
                q.pictures.push((e.number, tex));
            } else if let Some(picture) = loads.take_picture(e.load) {
                let tex = textures.add(picture);
                q.pictures.push((e.number, tex));
                if let Some(name) = name {
                    q.picture_names.push((tex, name));
                }
            }
        }
    }
    q.finished = q.finished.wrapping_add(1);
    // The names of requests finished, dropped or done go.
    q.names.retain(|(n, _)| *n >= q.finished);
}

pub(super) fn finish_in(q: &mut Queue, loads: &mut Loads, textures: &mut Textures) -> bool {
    finish_in_from(q, loads, textures)
}

/// Finishes the front entries that are in, one after another in the order asked, up to the first not in; true when
/// the queue is empty after.
fn finish_in_from(q: &mut Queue, loads: &mut impl Source, textures: &mut impl Pictures) -> bool {
    // A wait with no passes of the game's own runs through the load hold.
    let held = std::mem::take(&mut q.held);
    let empty = loop {
        let finished = q.finished;
        update_from(q, loads, textures, &mut AtOnce);
        if q.finished == finished {
            break length(q) == 0;
        }
    };
    q.held = held;
    empty
}

pub(super) fn picture(q: &Queue, n: u32) -> Option<TexId> {
    q.pictures.iter().rev().find(|(number, _)| *number == n).map(|&(_, tex)| tex)
}

/// The wait begins, once (a later call before it ends does nothing): pattern 0 and one vibration update.
pub(super) fn start_wait(w: &mut World) {
    if begin_wait(&mut w.files) {
        crate::input::start_pattern(w, WAITING_PATTERN);
        crate::input::update_vibration(w);
    }
}

pub(super) fn wait_until_empty(w: &mut World, services: &mut Services<'_>) -> bool {
    // Pattern 0 and one vibration update once, when the wait begins; pattern 1 once, when it ends.
    start_wait(w);
    let (files, mut reads) = game_reads(w);
    let empty = empty_step(files, services.loads, services.textures, &mut reads);
    if empty {
        end_wait(&mut w.files);
        crate::input::start_pattern(w, AFTER_WAIT_PATTERN);
    }
    empty
}

/// The wait's step: true on its first step only (the wait begins).
fn begin_wait(q: &mut Queue) -> bool {
    !std::mem::replace(&mut q.waiting, true)
}

/// The wait is over; the next wait begins anew.
fn end_wait(q: &mut Queue) {
    q.waiting = false;
}

pub(super) fn new_frame(q: &mut Queue) {
    q.asked_by_frame = q.asked;
}

/// One look of the wait (the translation's loop: a frame passes, then the look): empty: true. A request asked this
/// frame is looked at from the next frame on (the game's wait lets a frame pass before it looks at the queue): false.
/// Else the queue's one update, and false: an emptying is seen at the next look.
fn empty_step(q: &mut Queue, loads: &mut impl Source, textures: &mut impl Pictures, reads: &mut impl Reads) -> bool {
    if length(q) == 0 {
        return true;
    }
    if q.asked != q.asked_by_frame {
        return false;
    }
    update_from(q, loads, textures, reads);
    false
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// Loads whose coming in the test decides.
    #[derive(Default)]
    struct Fake {
        next: u64,
        done: HashSet<u64>,
        taken: Vec<u64>,
        let_go: Vec<u64>,
    }

    impl Fake {
        fn ask(&mut self) -> LoadId {
            self.next += 1;
            LoadId(self.next - 1)
        }
        fn come_in(&mut self, id: LoadId) {
            self.done.insert(id.0);
        }
    }

    impl Source for Fake {
        fn is_done(&self, id: LoadId) -> bool {
            self.done.contains(&id.0)
        }
        fn take_picture(&mut self, id: LoadId) -> Option<Picture> {
            self.taken.push(id.0);
            Some(Picture { width: id.0 as u32, height: 1, texels: vec![[0, 0, 0, 255]; id.0 as usize] })
        }
        fn let_go(&mut self, id: LoadId) {
            self.let_go.push(id.0);
        }
    }

    #[derive(Default)]
    struct Added(Vec<u32>);

    impl Pictures for Added {
        fn add(&mut self, picture: Picture) -> TexId {
            let tex = self.0.len() as u32;
            self.0.push(picture.width);
            TexId(tex)
        }
        fn kept(&self, tex: TexId) -> bool {
            (tex.0 as usize) < self.0.len()
        }
    }

    fn ask(q: &mut Queue, loads: &mut Fake, after: After) -> (u32, LoadId) {
        let id = loads.ask();
        (queue_load(q, id, after), id)
    }

    /// Numbers from 0 up by one; the length is asked less finished; an entry finishes only once its load is in, at
    /// most one a call, in the order asked, its picture added on finishing.
    #[test]
    fn length_and_finishing_in_order() {
        let (mut q, mut loads, mut added) = (Queue::default(), Fake::default(), Added::default());
        assert_eq!(length(&q), 0);
        let (a, la) = ask(&mut q, &mut loads, After::Picture);
        let (b, lb) = ask(&mut q, &mut loads, After::Nothing);
        let (c, lc) = ask(&mut q, &mut loads, After::Picture);
        assert_eq!((a, b, c), (0, 1, 2));
        assert_eq!(length(&q), 3);
        assert!(!is_done(&q, a));

        // The second and third are in, the first is not: nothing finishes (in the order asked).
        loads.come_in(lb);
        loads.come_in(lc);
        update_from(&mut q, &mut loads, &mut added, &mut AtOnce);
        assert_eq!(length(&q), 3);
        loads.come_in(la);
        update_from(&mut q, &mut loads, &mut added, &mut AtOnce);
        assert!(is_done(&q, a) && !is_done(&q, b));
        assert_eq!(length(&q), 2);
        assert_eq!(picture(&q, a), Some(TexId(0)));
        update_from(&mut q, &mut loads, &mut added, &mut AtOnce);
        assert_eq!((length(&q), picture(&q, b)), (1, None));
        update_from(&mut q, &mut loads, &mut added, &mut AtOnce);
        assert_eq!(length(&q), 0);
        assert!(is_done(&q, c));
        assert_eq!(picture(&q, c), Some(TexId(1)));
        assert_eq!(loads.taken, vec![la.0, lc.0]);
        // Empty: an update does nothing.
        update_from(&mut q, &mut loads, &mut added, &mut AtOnce);
        assert_eq!((q.asked, q.finished), (3, 3));
        assert_eq!(ask(&mut q, &mut loads, After::Nothing).0, 3);
    }

    /// A reset with nothing queued changes nothing.
    #[test]
    fn reset_when_empty() {
        let (mut q, mut loads, mut added) = (Queue::default(), Fake::default(), Added::default());
        let (_, l) = ask(&mut q, &mut loads, After::Nothing);
        loads.come_in(l);
        update_from(&mut q, &mut loads, &mut added, &mut AtOnce);
        let before = q.clone();
        reset_from(&mut q, &mut loads);
        assert_eq!(q, before);
    }

    /// The translation's reset with a read under way: every number given out before counts as done, the length is 1,
    /// the read goes on with nothing to do once in, and the next number follows it.
    #[test]
    fn reset_with_one_loading() {
        let (mut q, mut loads, mut added) = (Queue::default(), Fake::default(), Added::default());
        let (a, la) = ask(&mut q, &mut loads, After::Picture);
        let (b, lb) = ask(&mut q, &mut loads, After::Picture);
        let (c, lc) = ask(&mut q, &mut loads, After::Picture);
        let (d, ld) = ask(&mut q, &mut loads, After::Picture);
        // `a` in, not finished; `b` loading; `c` in already (not started, in the queue's order); `d` not in.
        loads.come_in(la);
        loads.come_in(lc);
        reset_from(&mut q, &mut loads);
        assert_eq!(length(&q), 1);
        assert!([a, b, c, d].iter().all(|&n| is_done(&q, n)));
        assert_eq!(loads.let_go, vec![la.0, lc.0]);
        let e = ask(&mut q, &mut loads, After::Nothing).0;
        assert_eq!(e, 5);
        assert_eq!(length(&q), 2);

        // `d` comes in: let go, not finished. Then `b` finishes with no picture, then `e`.
        loads.come_in(ld);
        update_from(&mut q, &mut loads, &mut added, &mut AtOnce);
        assert_eq!(loads.let_go, vec![la.0, lc.0, ld.0]);
        assert_eq!(length(&q), 2);
        loads.come_in(lb);
        update_from(&mut q, &mut loads, &mut added, &mut AtOnce);
        assert_eq!(length(&q), 1);
        assert!(loads.taken.is_empty() && added.0.is_empty());
        assert!(!is_done(&q, e));
        let le = q.entries[0].load;
        loads.come_in(le);
        update_from(&mut q, &mut loads, &mut added, &mut AtOnce);
        assert!(is_done(&q, e));
        assert_eq!(length(&q), 0);
        assert!(q.entries.is_empty());
    }

    /// The translation's reset with every read done: nothing goes on, the length is 0 and every number is done.
    #[test]
    fn reset_with_all_in() {
        let (mut q, mut loads) = (Queue::default(), Fake::default());
        let (a, la) = ask(&mut q, &mut loads, After::Picture);
        let (b, lb) = ask(&mut q, &mut loads, After::Nothing);
        loads.come_in(la);
        loads.come_in(lb);
        reset_from(&mut q, &mut loads);
        assert_eq!(length(&q), 0);
        assert!(is_done(&q, a) && is_done(&q, b));
        assert!(q.entries.is_empty());
        assert_eq!(ask(&mut q, &mut loads, After::Nothing).0, 2);
    }

    /// The wait: empty at once is done; a request asked this frame is not looked at; each look after makes one update
    /// (finishing the front once it is in) and the emptying is seen at the next look: N entries in take N + 1 looks.
    #[test]
    fn wait_until_empty_steps() {
        let (mut q, mut loads, mut added) = (Queue::default(), Fake::default(), Added::default());
        assert!(empty_step(&mut q, &mut loads, &mut added, &mut AtOnce));
        let (a, la) = ask(&mut q, &mut loads, After::Picture);
        let (b, lb) = ask(&mut q, &mut loads, After::Picture);
        let (c, lc) = ask(&mut q, &mut loads, After::Picture);
        // Asked this frame: not looked at, even with its load in.
        loads.come_in(la);
        assert!(!empty_step(&mut q, &mut loads, &mut added, &mut AtOnce));
        assert_eq!(length(&q), 3);
        new_frame(&mut q);
        loads.done.remove(&la.0);
        assert!(!empty_step(&mut q, &mut loads, &mut added, &mut AtOnce));
        assert_eq!(length(&q), 3);
        loads.come_in(la);
        loads.come_in(lc);
        assert!(!empty_step(&mut q, &mut loads, &mut added, &mut AtOnce));
        assert!(is_done(&q, a) && !is_done(&q, b));
        assert!(!empty_step(&mut q, &mut loads, &mut added, &mut AtOnce));
        assert_eq!(length(&q), 2);
        loads.come_in(lb);
        assert!(!empty_step(&mut q, &mut loads, &mut added, &mut AtOnce));
        assert!(!empty_step(&mut q, &mut loads, &mut added, &mut AtOnce));
        assert_eq!(length(&q), 0, "emptied by the look's update");
        assert!(is_done(&q, c));
        assert!(empty_step(&mut q, &mut loads, &mut added, &mut AtOnce), "the emptying seen at the next look");
        // The pictures in the order asked.
        assert_eq!(added.0, vec![la.0 as u32, lb.0 as u32, lc.0 as u32]);
        assert_eq!((picture(&q, a), picture(&q, b), picture(&q, c)), (Some(TexId(0)), Some(TexId(1)), Some(TexId(2))));
    }

    /// Every load in: N entries take N looks with an update each, and the next look sees the queue empty.
    #[test]
    fn one_update_a_look() {
        let (mut q, mut loads, mut added) = (Queue::default(), Fake::default(), Added::default());
        for _ in 0..4 {
            let (_, l) = ask(&mut q, &mut loads, After::Nothing);
            loads.come_in(l);
        }
        new_frame(&mut q);
        let looks = (1..=10).find(|_| empty_step(&mut q, &mut loads, &mut added, &mut AtOnce));
        assert_eq!(looks, Some(5));
    }

    /// The wait's first step begins it, the later steps do not, and its end lets the next wait begin anew.
    #[test]
    fn wait_begins_once() {
        let mut q = Queue::default();
        assert!(begin_wait(&mut q));
        assert!(!begin_wait(&mut q));
        assert!(!begin_wait(&mut q));
        end_wait(&mut q);
        assert!(begin_wait(&mut q));
    }

    /// A chunk asked in a frame whose record is in by the map's wait is done on that frame, with the entries asked
    /// before it (the map's data, a model, all in), in the order asked; a record not in yet holds the wait, the
    /// entries before it finished, and the wait ends on the frame it comes in.
    #[test]
    fn a_chunk_request_done_on_its_frame() {
        let (mut q, mut loads, mut added) = (Queue::default(), Fake::default(), Added::default());
        new_frame(&mut q);
        let (map, lmap) = ask(&mut q, &mut loads, After::Nothing);
        let (model, lmodel) = ask(&mut q, &mut loads, After::Nothing);
        let (chunk, lchunk) = ask(&mut q, &mut loads, After::Nothing);
        for l in [lmap, lmodel, lchunk] {
            loads.come_in(l);
        }
        // The frame they are asked in: no frame passes before the map's wait sees them.
        assert!(finish_in_from(&mut q, &mut loads, &mut added));
        assert!([map, model, chunk].iter().all(|&n| is_done(&q, n)));
        assert!(q.entries.is_empty() && added.0.is_empty());

        // The next frame: two chunks asked, the first not in yet.
        new_frame(&mut q);
        let (first, lfirst) = ask(&mut q, &mut loads, After::Nothing);
        let (second, lsecond) = ask(&mut q, &mut loads, After::Nothing);
        loads.come_in(lsecond);
        let mut frames = 0;
        while !finish_in_from(&mut q, &mut loads, &mut added) {
            assert!(!is_done(&q, first) && !is_done(&q, second), "in the order asked");
            frames += 1;
            if frames == 3 {
                loads.come_in(lfirst);
            }
            new_frame(&mut q);
        }
        assert_eq!(frames, 3, "over on the frame the record came in");
        assert!(is_done(&q, first) && is_done(&q, second));
        // An empty queue: the wait is over at once.
        assert!(finish_in_from(&mut q, &mut loads, &mut added));
    }

    /// Reads inside an event, the files looked up in the order asked.
    struct InEvent {
        asked: Vec<u32>,
    }

    impl Reads for InEvent {
        fn in_event(&self) -> bool {
            true
        }
        /// A record named `x/<n>` is made from file n; one named `free` is from no file; one with no name from file
        /// 100.
        fn file(&self, name: Option<&str>) -> Option<u32> {
            match name {
                None => Some(100),
                Some(n) => n.strip_prefix("x/").and_then(|p| p.parse().ok()),
            }
        }
    }

    impl InEvent {
        /// The file of the read at its check step, noted once as its read begins.
        fn note(&mut self, q: &Queue) {
            if let Some(p) = q.entries.iter().find(|e| e.timed && e.step == CHECK).and_then(|e| e.file) {
                if self.asked.last() != Some(&p) {
                    self.asked.push(p);
                }
            }
        }
    }

    /// The passes until entry `n` is finished, a pass a frame.
    fn passes_until_done(q: &mut Queue, loads: &mut Fake, added: &mut Added, reads: &mut InEvent, n: u32) -> u32 {
        let mut passes = 0;
        while !is_done(q, n) {
            update_from(q, loads, added, reads);
            reads.note(q);
            passes += 1;
            assert!(passes < 100);
        }
        passes
    }

    /// Inside an event a read takes the game's steps a pass each (buffer, check), is read in the pass that finds its
    /// load in, and is finished a pass after the pass it is read in: a read whose load is in takes 4 passes. The next
    /// entry's read takes its buffer in the pass the one before is finished. Outside an event an entry is read and
    /// finished in one pass.
    #[test]
    fn a_read_inside_an_event_keeps_the_games_steps() {
        let (mut q, mut loads, mut added) = (Queue::default(), Fake::default(), Added::default());
        let (a, la) = ask(&mut q, &mut loads, After::Nothing);
        loads.come_in(la);
        let mut reads = InEvent { asked: Vec::new() };
        assert_eq!(passes_until_done(&mut q, &mut loads, &mut added, &mut reads, a), 4);

        let (b, lb) = ask(&mut q, &mut loads, After::Picture);
        let (c, lc) = ask(&mut q, &mut loads, After::Nothing);
        q.names = vec![(b, "x/120".into()), (c, "x/103".into())];
        loads.come_in(lb);
        loads.come_in(lc);
        assert_eq!(passes_until_done(&mut q, &mut loads, &mut added, &mut reads, b), 4);
        assert_eq!(added.0.len(), 1, "its picture handed over as it is finished");
        // `c` took its buffer in `b`'s last pass: 3 passes more.
        assert_eq!(passes_until_done(&mut q, &mut loads, &mut added, &mut reads, c), 3);
        assert_eq!(reads.asked, vec![100, 120, 103], "each file read in the order asked");

        // Outside an event: read and finished in one pass.
        let (d, ld) = ask(&mut q, &mut loads, After::Nothing);
        loads.come_in(ld);
        let mut passes = 0;
        while !is_done(&q, d) {
            update_from(&mut q, &mut loads, &mut added, &mut AtOnce);
            passes += 1;
        }
        assert_eq!(passes, 1);
    }

    /// Inside an event, records cut from the file read just before, or from no file, are in at once with no pass of
    /// their own: a file and six such pictures after it take the file's passes alone, the file read once.
    #[test]
    fn records_with_no_read_of_their_own_take_no_pass() {
        let (mut q, mut loads, mut added) = (Queue::default(), Fake::default(), Added::default());
        let (a, la) = ask(&mut q, &mut loads, After::Picture);
        loads.come_in(la);
        q.names.push((a, "x/300".into()));
        let mut last = a;
        for i in 0..6 {
            let (n, l) = ask(&mut q, &mut loads, After::Picture);
            q.names.push((n, if i % 2 == 0 { "x/300" } else { "pictures/free" }.into()));
            loads.come_in(l);
            last = n;
        }
        let mut reads = InEvent { asked: Vec::new() };
        assert_eq!(passes_until_done(&mut q, &mut loads, &mut added, &mut reads, last), 4);
        // All seven finished with their picture: one picture made for each of the two records.
        assert_eq!((length(&q), q.pictures.len(), added.0.len(), reads.asked.len()), (0, 7, 2, 1));
    }

    /// A read inside an event waits for its load however long it takes to come in: read in the pass that finds it in,
    /// finished in the next.
    #[test]
    fn a_read_inside_an_event_waits_for_its_load() {
        let (mut q, mut loads, mut added) = (Queue::default(), Fake::default(), Added::default());
        let (a, la) = ask(&mut q, &mut loads, After::Nothing);
        let mut reads = InEvent { asked: Vec::new() };
        for _ in 0..8 {
            update_from(&mut q, &mut loads, &mut added, &mut reads);
        }
        assert!(!is_done(&q, a), "the load not in");
        loads.come_in(la);
        assert_eq!(passes_until_done(&mut q, &mut loads, &mut added, &mut reads, a), 2);
    }

    /// A reset while a read inside an event is under way (its load not in): it goes on as the only entry.
    #[test]
    fn a_reset_keeps_an_event_read_under_way() {
        let (mut q, mut loads, mut added) = (Queue::default(), Fake::default(), Added::default());
        let (_, la) = ask(&mut q, &mut loads, After::Picture);
        let (_, lb) = ask(&mut q, &mut loads, After::Nothing);
        loads.come_in(lb);
        let mut reads = InEvent { asked: Vec::new() };
        for _ in 0..5 {
            update_from(&mut q, &mut loads, &mut added, &mut reads);
        }
        assert_eq!(q.entries[0].step, WAIT);
        reset_from(&mut q, &mut loads);
        assert_eq!(length(&q), 1);
        assert_eq!((q.entries[0].timed, q.entries[0].step, q.entries[0].after), (true, WAIT, After::Nothing));
        assert!(!loads.is_done(la));
    }

    /// The real loads: a picture record queued, its texture made on finishing; a name not converted yet finishes
    /// with nothing.
    #[test]
    fn a_picture_through_the_loads() {
        let dir = std::env::temp_dir().join(format!("sh-files-queue-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut record = PictureRecord { width: 2, height: 1, texels: vec![1, 2, 3, 255, 4, 5, 6, 128] };
        engine::named::write_record(&dir, "1ST-TEST", &mut record).unwrap();
        let (mut q, mut loads, mut textures) = (Queue::default(), Loads::new(&dir), Textures::new());
        let a = request_picture(&mut q, &mut loads, "pictures/1ST-TEST");
        let b = request_picture(&mut q, &mut loads, "pictures/NOT-CONVERTED");
        let mut frames = 0;
        while !empty_step(&mut q, &mut loads, &mut textures, &mut AtOnce) {
            new_frame(&mut q);
            loads.settle();
            frames += 1;
            assert!(frames < 10, "the loads are not in after {frames} frames");
        }
        assert!(is_done(&q, a) && is_done(&q, b));
        assert!(picture(&q, a).is_some());
        assert_eq!(picture(&q, b), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same picture asked again and again (the map's markings at each opening, a save screen, the Options, a
    /// still): each request is done and drawn as before, with the one picture kept; a picture let go by its owner
    /// (the paper map's) is made again at its next read.
    #[test]
    fn the_same_picture_asked_again_is_kept_once() {
        let dir = std::env::temp_dir().join(format!("sh-files-queue-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut record = PictureRecord { width: 2, height: 1, texels: vec![1, 2, 3, 255, 4, 5, 6, 128] };
        engine::named::write_record(&dir, "1ST-AGAIN", &mut record).unwrap();
        let mut other = PictureRecord { width: 1, height: 1, texels: vec![9, 9, 9, 255] };
        engine::named::write_record(&dir, "1ST-OTHER", &mut other).unwrap();
        let (mut q, mut loads, mut textures) = (Queue::default(), Loads::new(&dir), Textures::new());
        let mut read = |q: &mut Queue, textures: &mut Textures, name: &str| {
            let n = request_picture(q, &mut loads, name);
            let mut frames = 0;
            while !empty_step(q, &mut loads, textures, &mut AtOnce) {
                new_frame(q);
                loads.settle();
                frames += 1;
                assert!(frames < 10, "the loads are not in after {frames} frames");
            }
            assert!(is_done(q, n));
            picture(q, n).expect("the picture is in")
        };
        let first = read(&mut q, &mut textures, "pictures/1ST-AGAIN");
        let other_tex = read(&mut q, &mut textures, "pictures/1ST-OTHER");
        for _ in 0..10 {
            assert_eq!(read(&mut q, &mut textures, "pictures/1ST-AGAIN"), first);
        }
        assert_eq!(textures.len(), 2, "one picture kept for each record");
        assert_eq!(q.picture_names.len(), 2);
        assert_eq!(textures.get(first).map(|p| p.texels.clone()), Some(vec![[1, 2, 3, 255], [4, 5, 6, 128]]));
        assert_ne!(first, other_tex);
        // Let go by its owner: the next read makes it again.
        textures.remove(first);
        let again = read(&mut q, &mut textures, "pictures/1ST-AGAIN");
        assert_ne!(again, first);
        assert_eq!(textures.len(), 2);
        assert_eq!(textures.get(again).map(|p| p.texels.clone()), Some(vec![[1, 2, 3, 255], [4, 5, 6, 128]]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
