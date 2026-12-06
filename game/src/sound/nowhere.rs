// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Nowhere's music: which layers of the song sound, by room and story flag.

use engine::Services;

use crate::World;

/// The room music hook of Nowhere's places (`room_song` 1 as the place starts, 0 each frame): the song's layers by room
/// and story flag, the rule in `maps::music::nowhere`.
pub fn room_music(w: &mut World, s: &mut Services<'_>, _room_song: u32) {
    crate::maps::music::nowhere(w, s);
}
