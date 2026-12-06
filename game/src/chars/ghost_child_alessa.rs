// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The ghost of the child Alessa: the visions in Nowhere (map7_s01, map7_s02). Each control state plays one animation (two
//! walks at the scripted speed, then states 6 to 11; state 6's leads into state 7's at keyframe 63); she moves on the
//! ground plane, without collision, and makes no sound.
//!
//! Her turn is the place's scripted-turn value for Harry too (the game keeps one for both: Harry's `script_turn`).
//!
//! Facts: the translation's actor/npc/ghost_child_alessa.rs.
//!
//! Fixed numbers, who decided them (the game's own, all): her control states and animations, the keyframe 63.

use super::npc::{self, GHOST_CHILD_ALESSA, finish_step, walk_flat};
use super::{reset_collision, reset_if_asked, start};
use crate::World;

/// The control state whose animation leads into the next one's, and the keyframe where it does.
const LEADS_ON: i32 = 6;
const LEADS_ON_AT: i16 = 63;

/// Her frame: set up when new (the game asks whether she is not yet of her kind), her control state, her move, her
/// animation (ghost_child_alessa.rs:33-42).
pub(super) fn update(w: &mut World, who: usize) {
    if w.chars.list[who].kind != GHOST_CHILD_ALESSA {
        reset_collision(&mut w.chars.list[who]);
        w.harry.script_turn = 0;
    }
    control(w, who);
    walk_flat(w, who);
    let table = npc::table_named(w, "ghost_child_alessa");
    npc::play(w, who, table);
}

/// Her control state's animation (states 1 and 2 walking at the scripted speed: animations 1 and 2; states 6 to 11:
/// animations 3 to 8), then her turn, heading, speed and fall (ghost_child_alessa.rs:62-88).
fn control(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    match c.npc.control_state {
        state @ (1 | 2) => {
            c.npc.move_speed = c.npc.script_speed;
            start(c, state, false);
            reset_if_asked(c);
        }
        LEADS_ON => {
            start(c, 3, false);
            if c.anim.keyframe == LEADS_ON_AT {
                c.npc.control_state = LEADS_ON + 1;
                c.state_step = 0;
            }
        }
        state @ 7..=11 => {
            start(c, state - 3, false);
            reset_if_asked(c);
        }
        _ => {}
    }
    let (turn, speed) = (w.harry.script_turn, w.chars.list[who].npc.move_speed as i32);
    finish_step(w, who, turn, speed);
}
