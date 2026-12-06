// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The ghost doctor: a vision in Nowhere (map7_s02). It stands where a script puts it, playing its animation.
//!
//! Facts: the translation's actor/npc/ghost_doctor.rs.

use super::npc::{self, GHOST_DOCTOR, place_root, turn_root};
use super::{reset_collision, reset_if_asked, start};
use crate::World;

/// Its control state standing still, and the animation it plays then.
const STILL: i32 = 0;
const STILL_ANIM: i32 = 1;

/// Its frame: set up when new (the game asks whether it is not yet of its kind), its control state and turn, its place,
/// its animation (ghost_doctor.rs:28-36, 66-75).
pub(super) fn update(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    if c.kind != GHOST_DOCTOR {
        reset_collision(c);
    }
    if c.npc.control_state == STILL {
        start(c, STILL_ANIM, false);
        reset_if_asked(c);
    }
    turn_root(w, who);
    place_root(w, who);
    let table = npc::table_named(w, "ghost_doctor");
    npc::play(w, who, table);
}
