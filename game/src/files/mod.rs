// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The game's queue of loads in the order asked (U1c, the kept rules of fs/queue.rs): each entry a numbered request
//! (the game's own count, up by one each) holding its `LoadId` and what the game does once it is in. Outside an event
//! files are read at once (decision F, difference D7): an entry is read and finished on the first update at the
//! queue's front that finds its load in. Inside an event a read takes the game's own steps, a pass each, and is read
//! once the Mac has its load (docs/notes/event-loads.md; no disc drive is kept). Nothing blocks: `wait_until_empty`
//! stays in its caller's state, checked once per step, and sees the queue's real state.

mod drawing;
mod queue;

pub use drawing::drawn_with_their_files;

use std::collections::VecDeque;

use engine::Services;
use engine::draw2d::{TexId, Textures};
use engine::loads::{FromRecord, LoadId, Loads};

use crate::World;

/// What the game does once a load is in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum After {
    #[default]
    Nothing,
    /// Its picture handed to `Textures::add`.
    Picture,
    /// Let go: a read the game makes for its place in the queue, its record drawn from our own copy by name.
    LetGo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub number: u32,
    pub load: LoadId,
    pub after: After,
    /// Its read is done (the reading cursor has passed it); it is finished next.
    pub read: bool,
    /// Its read runs inside an event: the game's steps, a pass each (decided at its read's first pass).
    pub timed: bool,
    /// Inside an event, it reads no file of its own (a record cut from a file read already, or our own): in at once,
    /// with no pass of its own.
    pub free: bool,
    /// The step its read is at, then, once read, its finishing's.
    pub step: u8,
    /// The file it reads (the game's number for it; none: no file of its own).
    pub file: Option<u32>,
}

impl Entry {
    /// A new entry, its read not begun.
    pub fn new(number: u32, load: LoadId, after: After) -> Entry {
        Entry { number, load, after, read: false, timed: false, free: false, step: 0, file: None }
    }
}

/// A record asked for: its request number and its load, the record taken from the loads once the number is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    pub number: u32,
    pub load: LoadId,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queue {
    pub entries: VecDeque<Entry>,
    /// Requests asked and finished (the game's own counts).
    pub asked: u32,
    pub finished: u32,
    /// The textures made from finished picture loads, by request number, and the record each was made from (HDR's
    /// name of a 2D screen: the picture's own, `Files::picture_name`).
    pub pictures: Vec<(u32, TexId)>,
    pub picture_names: Vec<(TexId, String)>,
    /// A wait for the queue to empty has begun (its first step ran) and is not over yet.
    pub waiting: bool,
    /// The asked count when this frame began: a request numbered from it on was asked this frame.
    pub asked_by_frame: u32,
    /// The record names of the requests not finished yet, by request number (each record's file is the converter's
    /// sources').
    pub names: Vec<(u32, String)>,
    /// The file read last (its number): a record cut from it reads nothing more.
    pub last_file: Option<u32>,
    /// The X note's load hold (the window's, never in a replay): the queue's passes read and finish nothing while it is
    /// up; a wait that finishes what is in at once (`finish_in`) still does.
    pub held: bool,
}

/// Every record the drawing draws of the game's file `file` read for it and on the card by the next step boundary
/// (engine::loads `ask_drawing`), with nothing in the game's queue: a file Version 1 reads into the console's picture
/// memory for what only the drawing holds in ours. Nothing for a file the disc reader made no record of.
pub fn read_for_drawing(w: &World, loads: &mut Loads, file: u32) {
    if let Some(record) = w.data.sources.iter().find_map(|(record, &f)| (f == file).then_some(record)) {
        loads.ask_drawing(record);
    }
}

/// Asks the loads for the picture `name` aside from the game's queue (nothing of the game's reads changes: a picture
/// only an addition of ours draws, such as Version 1's Brightness screen's button icon).
pub(crate) fn request_picture_aside(loads: &mut Loads, name: &str) -> LoadId {
    queue::request_picture_aside(loads, name)
}

/// The picture asked aside once it is in (None: not in yet; Some(None): it came with nothing).
pub(crate) fn take_picture_aside(loads: &mut Loads, id: LoadId) -> Option<Option<engine::draw2d::Picture>> {
    if !loads.is_done(id) {
        return None;
    }
    Some(queue::take_picture_aside(loads, id))
}

impl Queue {
    /// Asks for the picture `name`, handed to the GPU once in (`After::Picture`); its request number.
    pub fn request_picture(&mut self, loads: &mut Loads, name: &str) -> u32 {
        queue::request_picture(self, loads, name)
    }

    /// Asks for the record `name` (`<kind>/<name>`) as a `T`, nothing done once in; its request number.
    pub fn request<T: FromRecord>(&mut self, loads: &mut Loads, name: &str) -> u32 {
        self.request_record::<T>(loads, name).number
    }

    /// Asks for the record `name` (`<kind>/<name>`) as a `T`, let go once in: a read the game makes (its file read
    /// through the queue, its time and place kept) whose record the engine loads by its own name.
    pub fn read<T: FromRecord>(&mut self, loads: &mut Loads, name: &str) -> u32 {
        queue::request_let_go::<T>(self, loads, name)
    }

    /// Asks for the record `name` (`<kind>/<name>`) as a `T` with nothing to do once in: its asker takes it from the
    /// loads by its `LoadId` once its number is done.
    pub fn request_record<T: FromRecord>(&mut self, loads: &mut Loads, name: &str) -> Asked {
        queue::request_record::<T>(self, loads, name)
    }

    /// Request `n` is finished (n below the finished count).
    pub fn is_done(&self, n: u32) -> bool {
        queue::is_done(self, n)
    }

    /// Asked less finished.
    pub fn length(&self) -> u32 {
        queue::length(self)
    }

    /// The entries not started are dropped; the one loading finishes with no after-step.
    pub fn reset(&mut self, loads: &mut Loads) {
        queue::reset(self, loads)
    }

    /// One pass of the queue outside an event: the front entry read and finished once it is in, at most one a call, in
    /// the order asked (a read inside an event begun before goes on with its steps).
    pub fn update(&mut self, loads: &mut Loads, textures: &mut Textures) {
        queue::update(self, loads, textures)
    }

    /// Finishes at once every entry that is in, in the order asked, up to the first not in: true when the queue is
    /// empty after (a map's wait for its files ends on the frame its records are in).
    pub fn finish_in(&mut self, loads: &mut Loads, textures: &mut Textures) -> bool {
        queue::finish_in(self, loads, textures)
    }

    pub fn picture(&self, n: u32) -> Option<TexId> {
        queue::picture(self, n)
    }

    /// The name of the picture the texture `tex` was made from, as the disc names it (`CLOCK` of
    /// `pictures/<folder>-CLOCK`); none for a texture no picture load made.
    pub fn picture_name(&self, tex: TexId) -> Option<&str> {
        let record = self.picture_names.iter().rev().find(|(t, _)| *t == tex)?.1.as_str();
        let file = record.rsplit('/').next().unwrap_or(record);
        Some(file.split_once('-').map_or(file, |(_, name)| name))
    }

    /// A new frame begins: what was asked so far was asked in an earlier frame.
    pub fn new_frame(&mut self) {
        queue::new_frame(self)
    }
}

/// A new frame begins: what was asked so far was asked in an earlier frame.
pub fn new_frame(world: &mut World) {
    world.files.new_frame()
}

/// One pass of the queue (the main pass's, after the sound's): its reading step, then its finishing step; a read
/// inside an event with the game's own steps.
pub fn update(world: &mut World, services: &mut Services<'_>) {
    queue::update_in_world(world, services)
}

/// The wait for the queue begins (vibration pattern 0 and its update) in the frame it is asked for, before a frame
/// passes; `wait_until_empty` then does not begin it again.
pub fn begin_wait(world: &mut World) {
    queue::start_wait(world)
}

/// Checked once per step by its caller's state: true once every entry is finished (vibration pattern 0 while
/// waiting, 1 after).
pub fn wait_until_empty(world: &mut World, services: &mut Services<'_>) -> bool {
    queue::wait_until_empty(world, services)
}
