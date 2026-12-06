// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The song reader (U8a): a song's events and its state.

mod reader;
mod songs;

pub use songs::Songs;
pub use songs::{Channel, SongEvent, Status};

use crate::World;

/// Starts song `song` from its first event.
pub fn start(world: &mut World, song: i32) {
    songs::start(world, song)
}

/// Reads song `song`'s events due at its next tick.
pub fn read_tick(world: &mut World, song: usize) {
    reader::read_tick(world, song)
}
