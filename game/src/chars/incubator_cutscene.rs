// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Incubator in the cutscenes (map7_s03: its kind's update outside the fight). Like a story character it does what the
//! scripts set: its control state picks an animation on the state's first step, and it moves at the scripted speed along
//! its heading, on the ground plane, without collision. The bloody Incubator works the same way.
//!
//! Facts: the translation's actor/enemy/incubator_cutscene.rs; its anim table is the place's `incubator_cutscene`.

use super::npc::{self, INCUBATOR, start_at_first_keyframe, turn_root, walk_flat};
use super::{reset_collision, reset_if_asked, start};
use crate::World;

/// Its control states: none, then the three scripted animations.
const ANIM_2: i32 = 1;
const ANIM_3: i32 = 2;
const ANIM_1: i32 = 3;

/// Its frame: set up when new (the game asks whether its place holds another kind), its control state, its move, its
/// animation (incubator_cutscene.rs:31-39).
pub(super) fn update(w: &mut World, who: usize) {
    if w.chars.list[who].kind != INCUBATOR {
        reset_collision(&mut w.chars.list[who]);
    }
    control(w, who);
    walk_flat(w, who);
    let table = npc::table_named(w, "incubator_cutscene");
    npc::play(w, who, table);
}

/// Its control state's animation (2 blending in, 3 from its first keyframe, or 1 blending in); then its heading, speed and
/// fall (incubator_cutscene.rs:61-79).
fn control(w: &mut World, who: usize) {
    let table = npc::table_named(w, "incubator_cutscene");
    let super::Chars { list, map_anims, .. } = &mut w.chars;
    let infos = table.and_then(|t| map_anims.get(t)).map(Vec::as_slice);
    let c = &mut list[who];
    match c.npc.control_state {
        ANIM_2 => {
            start(c, 2, false);
            reset_if_asked(c);
        }
        ANIM_3 => {
            start_at_first_keyframe(c, 3, infos);
            reset_if_asked(c);
        }
        ANIM_1 => {
            start(c, 1, false);
            reset_if_asked(c);
        }
        _ => {}
    }
    face_and_fall(w, who);
}

/// The end of a scripted character's control step without a turn: its heading along its facing, its speed the scripted one,
/// falling faster, its root bone turned (incubator_cutscene.rs:83-89).
pub(super) fn face_and_fall(w: &mut World, who: usize) {
    let gravity = w.clock.gravity;
    let c = &mut w.chars.list[who];
    c.heading = c.rotation[1];
    c.move_speed = c.npc.move_speed as i32;
    c.fall_speed = c.fall_speed.wrapping_add(gravity);
    turn_root(w, who);
}
