// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Lisa, the nurse Harry meets in the hospital (map3_s04, map4_s04, map7_s00, map7_s01, map7_s02). Each control state plays
//! one animation (walking at walking speed, standing slowing to a stop, her scenes' gestures), her footsteps at its
//! keyframes (map7_s00 adds a sound to state 15); she moves on the ground plane, without collision. The copies differ
//! only there.
//!
//! Facts: the translation's actor/npc/lisa.rs. Her turn is a value only her set-up writes (0): no value here.
//!
//! Fixed numbers, who decided them (the game's own, all): her control states, animations, keyframes, sounds; state 12's
//! first pair's 263 where the other checks suggest 258 is the game's own.

use engine::Services;

use super::enemy::{anim, play_anim_sound};
use super::footsteps::npc_footsteps;
use super::npc::{self, finish_step, ground_footsteps, start_at_first_keyframe, toward_walk_speed, walk_flat};
use super::{reset_collision, reset_if_asked, slow_to_stop, start};
use crate::World;

/// Her control states: none (to be set up), walking, standing (5: from the animation's first keyframe, 20: playing it
/// on), one leading into 20 at keyframe 72 (7), the scenes' others.
const NONE: i32 = 0;
const WALK: i32 = 1;
const STAND: i32 = 5;
const STAND_ON: i32 = 20;
const LEADS_TO_STAND: i32 = 7;
const LEADS_TO_STAND_AT: i16 = 72;

/// Her footsteps' sound, and the sound map7_s00 adds to state 15.
const FOOTSTEP: i32 = 1529;
const STATE_15_SOUND: i32 = 1639;

/// How each control state plays its animation: the animation, whether from its first keyframe, whether a script's reset
/// is taken (states 14 and 15 take none).
fn state_animation(state: i32) -> Option<(i32, bool, bool)> {
    Some(match state {
        6 => (3, false, true),
        8 => (5, false, true),
        9 => (6, true, true),
        10 => (7, false, true),
        11 => (8, true, true),
        12 => (9, true, true),
        13 => (10, false, true),
        14 => (11, true, false),
        15 => (12, false, false),
        16 => (13, false, true),
        17 => (14, true, true),
        18 => (15, true, true),
        19 => (16, false, true),
        21 => (17, false, true),
        _ => return None,
    })
}

/// Her frame: set up when new, her control state, her move, her animation (lisa.rs:40-49).
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state as i32 == NONE {
        reset_collision(&mut w.chars.list[who]);
    }
    control(w, s, who);
    walk_flat(w, who);
    let table = npc::table_named(w, "lisa");
    npc::play(w, who, table);
}

/// Her control state's animation, then her footsteps at its keyframes (and map7_s00's sound in state 15), her heading,
/// speed and fall (lisa.rs:100-165).
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let table = npc::table_named(w, "lisa");
    let super::Chars { list, map_anims, .. } = &mut w.chars;
    let infos = table.and_then(|t| map_anims.get(t)).map(Vec::as_slice);
    let c = &mut list[who];
    match c.npc.control_state {
        NONE => {}
        WALK => {
            toward_walk_speed(c, delta_time);
            start(c, 2, false);
            reset_if_asked(c);
        }
        state @ (STAND | STAND_ON) => {
            slow_to_stop(c, delta_time);
            if state == STAND {
                start_at_first_keyframe(c, 1, infos);
            } else {
                start(c, 1, true);
            }
            reset_if_asked(c);
        }
        LEADS_TO_STAND => {
            start(c, 4, false);
            if c.anim.keyframe == LEADS_TO_STAND_AT {
                c.npc.control_state = STAND_ON;
                c.state_step = 0;
            }
        }
        state => {
            if let Some((animation, from_first, resets)) = state_animation(state) {
                if from_first {
                    start_at_first_keyframe(c, animation, infos);
                } else {
                    start(c, animation, false);
                }
                if resets {
                    reset_if_asked(c);
                }
            }
        }
    }
    let (_, pitch, pitch_2) = ground_footsteps(w, who);
    let (pitch, pitch_2) = (pitch as i32, pitch_2 as i32);
    let keyframe = w.chars.list[who].anim.keyframe as i32;
    // Three pairs of steps over an animation: the first pair up to keyframe `a`, the second up to `b`, then the third.
    let thirds = |a: i32, b: i32, pairs: [(i32, i32); 3]| {
        if keyframe <= a {
            pairs[0]
        } else if keyframe <= b {
            pairs[1]
        } else {
            pairs[2]
        }
    };
    let steps = match w.chars.list[who].npc.control_state {
        WALK => Some((2, (14, 31), pitch)),
        8 => Some((5, thirds(125, 153, [(125, 138), (153, 138), (189, 184)]), pitch)),
        12 => Some((9, if keyframe <= 258 { (263, 258) } else { (263, 266) }, pitch_2)),
        13 => Some((10, thirds(332, 344, [(332, 337), (344, 337), (352, 348)]), pitch)),
        11 => Some((8, (240, 240), pitch)),
        15 => {
            if w.map.name == "map7_s00" {
                play_anim_sound(w, s, who, anim(12, true), 408, STATE_15_SOUND);
            }
            Some((12, (406, 406), pitch))
        }
        16 => Some((13, thirds(423, 429, [(423, 425), (429, 425), (435, 432)]), pitch)),
        17 => Some((14, thirds(460, 497, [(460, 477), (497, 477), (536, 516)]), pitch)),
        18 => Some((15, thirds(551, 559, [(551, 555), (559, 555), (564, 564)]), pitch)),
        _ => None,
    };
    if let Some((animation, (first, second), pitch)) = steps {
        npc_footsteps(w, s, who, anim(animation, true), first, second, FOOTSTEP, pitch);
    }
    let speed = w.chars.list[who].npc.move_speed as i32;
    finish_step(w, who, 0, speed);
}
