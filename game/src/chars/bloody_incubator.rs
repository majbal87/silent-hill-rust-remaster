// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The bloody Incubator (map7_s03): the Incubator after the Incubus is born from her, in the good endings' scenes. It does
//! what the scripts set: its control state picks one of eleven animations on the state's first step, and it moves at the
//! scripted speed along its heading, on the ground plane, without collision.
//!
//! Facts: the translation's actor/enemy/bloody_incubator.rs.

use engine::Services;

use super::incubator_cutscene::face_and_fall;
use super::npc::{self, BLOODY_INCUBATOR, start_at_first_keyframe, walk_flat};
use super::{reset_collision, reset_if_asked, start};
use crate::World;

/// Its frame: set up when new (the game asks whether its place holds another kind), its control state, its move, its animation.
pub(super) fn update(w: &mut World, _s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].kind != BLOODY_INCUBATOR {
        reset_collision(&mut w.chars.list[who]);
    }
    control(w, who);
    walk_flat(w, who);
    let table = npc::table_named(w, "bloody_incubator");
    npc::play(w, who, table);
}

/// Its control state's animation (control states 1 to 11: the animation and whether it plays from its first keyframe rather
/// than blending in); then its heading, speed and fall.
fn control(w: &mut World, who: usize) {
    let table = npc::table_named(w, "bloody_incubator");
    let super::Chars { list, map_anims, .. } = &mut w.chars;
    let infos = table.and_then(|t| map_anims.get(t)).map(Vec::as_slice);
    let c = &mut list[who];
    let animation = match c.npc.control_state {
        1 => Some((9, true)),
        2 => Some((1, true)),
        3 => Some((2, true)),
        4 => Some((3, true)),
        5 => Some((10, false)),
        6 => Some((4, false)),
        7 => Some((5, false)),
        8 => Some((6, true)),
        9 => Some((7, false)),
        10 => Some((8, false)),
        11 => Some((11, true)),
        _ => None,
    };
    if let Some((index, from_first_keyframe)) = animation {
        if from_first_keyframe {
            start_at_first_keyframe(c, index, infos);
        } else {
            start(c, index, false);
        }
        reset_if_asked(c);
    }
    face_and_fall(w, who);
}
