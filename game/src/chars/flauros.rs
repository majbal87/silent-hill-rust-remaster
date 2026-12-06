// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Flauros (the park, map6_s04): the pyramid that holds Alessa's power, a character that only plays its animation, with
//! five bones (6 to 10, its rays) that grow in from nothing over keyframes 13 to 21.
//!
//! Facts: the translation's actor/enemy/flauros.rs.

use engine::Services;

use super::enemy::{anim, set_animation};
use super::npc::{self, place_root, turn_root};
use crate::World;
use crate::physics::movement::scale_bone;

/// Its control states: none (to be set up), playing.
const NONE: u8 = 0;
const PLAYING: u8 = 1;

/// Its rays: bones 6 to 10.
const FIRST_RAY: usize = 6;
const LAST_RAY: usize = 10;

/// The keyframes the rays grow over.
const RAYS_START: i32 = 13 << 12;
const RAYS_FULL: i32 = 21 << 12;

/// Its frame: set up when new (animation 1 playing from keyframe 0, its blend cleared); its rays' scale by the animation's
/// keyframe (none up to keyframe 13, then growing to full size at 21); placed, its animation played, its rays scaled
/// (flauros.rs:24-49).
pub(super) fn update(w: &mut World, _s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    if c.control_state == NONE {
        c.anim.alpha = 0;
        c.control_state = PLAYING;
        c.state_step = 0;
        set_animation(c, anim(1, true), 0);
    }
    let time = c.anim.time;
    let scale = if time > RAYS_FULL {
        4096
    } else if time > RAYS_START {
        (time - RAYS_START) >> 3
    } else {
        0
    };
    let kind = c.kind;
    turn_root(w, who);
    place_root(w, who);
    let table = npc::table_named(w, "flauros");
    npc::play(w, who, table);
    if let Some(model) = w.chars.models.kind_mut(kind) {
        for bone in FIRST_RAY..=LAST_RAY {
            scale_bone(&mut model.bones, bone, scale, scale, scale);
        }
    }
}
