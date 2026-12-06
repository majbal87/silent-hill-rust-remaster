// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Parasite: the creature that leaves Cybil (map6_s04), a character that only plays its animation.
//!
//! Facts: the translation's actor/enemy/parasite.rs.

use engine::Services;

use super::enemy::{anim, set_animation};
use super::npc::{self, place_root, turn_root};
use crate::World;

/// Its control states: none (to be set up), playing.
const NONE: u8 = 0;
const PLAYING: u8 = 1;

/// Its frame: set up when new (animation 1 playing from keyframe 0, its blend cleared); placed, its animation played
/// (parasite.rs:16-31).
pub(super) fn update(w: &mut World, _s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    if c.control_state == NONE {
        c.anim.alpha = 0;
        c.control_state = PLAYING;
        c.state_step = 0;
        set_animation(c, anim(1, true), 0);
    }
    turn_root(w, who);
    place_root(w, who);
    let table = npc::table_named(w, "parasite");
    npc::play(w, who, table);
}
