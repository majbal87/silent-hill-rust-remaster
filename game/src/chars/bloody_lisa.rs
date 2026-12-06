// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Lisa in blood: after the truth comes out, walking toward Harry (map7_s01, map7_s02, map7_s03). Control state 6 walks
//! her, her footsteps at the walk's keyframes; she moves on the ground plane, without collision.
//!
//! Facts: the translation's actor/npc/bloody_lisa.rs. Her turn is a value only her set-up writes (0): no value here.
//!
//! Fixed numbers, who decided them (the game's own, all): her control states, the walk's keyframes.

use engine::Services;

use super::enemy::anim;
use super::footsteps::npc_footsteps;
use super::npc::{self, finish_step, ground_footsteps, walk_flat};
use super::{reset_collision, reset_if_asked, start};
use crate::World;

/// Her control states: none (to be set up), walking; her walk's animation.
const NONE: i32 = 0;
const WALK: i32 = 6;
const WALK_ANIM: i32 = 1;

/// Her frame: set up when new, her control state, her move, her animation (bloody_lisa.rs:33-42).
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state as i32 == NONE {
        reset_collision(&mut w.chars.list[who]);
    }
    control(w, s, who);
    walk_flat(w, who);
    let table = npc::table_named(w, "bloody_lisa");
    npc::play(w, who, table);
}

/// Walking: her walk's animation and her footsteps (three pairs over the walk's keyframes); then her heading, speed and
/// fall (bloody_lisa.rs:62-79).
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    if c.npc.control_state == WALK {
        start(c, WALK_ANIM, false);
        reset_if_asked(c);
    }
    let (sound, pitch, _) = ground_footsteps(w, who);
    let c = &w.chars.list[who];
    if c.npc.control_state == WALK {
        let (first, second) = match c.anim.keyframe {
            ..=12 => (12, 27),
            13..=49 => (49, 27),
            _ => (92, 69),
        };
        npc_footsteps(w, s, who, anim(WALK_ANIM, true), first, second, sound, pitch as i32);
    }
    let speed = w.chars.list[who].npc.move_speed as i32;
    finish_step(w, who, 0, speed);
}
