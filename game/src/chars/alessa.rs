// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Alessa: the girl Harry follows through the school, the hospital and the park, kneeling at the end (map3_s02, map6_s02,
//! map6_s04, map7_s03, the same code in each). Each control state plays one animation; she moves on the ground plane,
//! without collision, as the scripts turn and speed her.
//!
//! Facts: the translation's actor/npc/alessa.rs. Her turn for the frame is a value of the place's that only her set-up
//! writes (0): no value here.
//!
//! Fixed numbers, who decided them (the game's own, all): her control states, animations, keyframes, the crumple's sound.

use engine::Services;

use super::enemy::{anim, play_anim_sound};
use super::footsteps::npc_footsteps;
use super::npc::{self, finish_step, ground_footsteps, start_at_first_keyframe, toward_walk_speed, walk_flat};
use super::{reset_collision, reset_if_asked, slow_to_stop, start};
use crate::World;

/// Her control states: none (to be set up), standing, walking, a stumble, the force push, crumpling, her gestures. Each
/// plays the animation of its own number.
const NONE: i32 = 0;
const STAND: i32 = 1;
const WALK: i32 = 2;
const STUMBLE_TURN: i32 = 3;
const FORCE_PUSH: i32 = 4;
const CRUMPLE: i32 = 5;
const LOOK_UP: i32 = 6;
const SHAKE_HEAD: i32 = 7;
const LOOK_RIGHT: i32 = 8;
const CRUMPLED: i32 = 9;
const KNEEL: i32 = 10;

/// The sound of her crumpling.
const CRUMPLE_SOUND: i32 = 1638;

/// Her frame: set up when new, her control state, her move, her animation (alessa.rs:61-69).
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state as i32 == NONE {
        reset_collision(&mut w.chars.list[who]);
    }
    control(w, s, who);
    walk_flat(w, who);
    let table = npc::table_named(w, "alessa");
    npc::play(w, who, table);
}

/// Her control state's animation, then her footsteps and the crumple's sound at their keyframes, her heading, speed and
/// fall (alessa.rs:91-147).
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let table = npc::table_named(w, "alessa");
    let super::Chars { list, map_anims, .. } = &mut w.chars;
    let infos = table.and_then(|t| map_anims.get(t)).map(Vec::as_slice);
    let c = &mut list[who];
    let state = c.npc.control_state;
    match state {
        WALK => {
            toward_walk_speed(c, delta_time);
            start(c, WALK, false);
            reset_if_asked(c);
        }
        STAND => {
            slow_to_stop(c, delta_time);
            start_at_first_keyframe(c, STAND, infos);
            reset_if_asked(c);
        }
        FORCE_PUSH | STUMBLE_TURN | CRUMPLE | LOOK_UP | SHAKE_HEAD | LOOK_RIGHT | CRUMPLED | KNEEL => {
            start(c, state, false);
            reset_if_asked(c);
        }
        _ => {}
    }
    let (sound, pitch, pitch_2) = ground_footsteps(w, who);
    let (pitch, pitch_2) = (pitch as i32, pitch_2 as i32);
    let c = &w.chars.list[who];
    let (state, status, keyframe) = (c.npc.control_state, c.anim.status as i32, c.anim.keyframe as i32);
    let steps = |w: &mut World, s: &mut Services<'_>, animation: i32, first: i32, second: i32, pitch: i32| {
        npc_footsteps(w, s, who, anim(animation, true), first, second, sound, pitch);
    };
    match state {
        WALK => steps(w, s, WALK, 24, 37, pitch),
        STUMBLE_TURN => match keyframe {
            ..=60 => steps(w, s, STUMBLE_TURN, 60, 71, pitch),
            61..=81 => steps(w, s, STUMBLE_TURN, 81, 71, pitch),
            82..=89 => steps(w, s, STUMBLE_TURN, 89, 89, pitch),
            90..=111 => steps(w, s, STUMBLE_TURN, 121, 111, pitch_2),
            _ => steps(w, s, STUMBLE_TURN, 121, 128, pitch_2),
        },
        CRUMPLE => {
            play_anim_sound(w, s, who, status, 210, CRUMPLE_SOUND);
            // (the keyframe read again after the sound)
            if w.chars.list[who].anim.keyframe <= 173 {
                steps(w, s, CRUMPLE, 182, 173, pitch);
            } else {
                steps(w, s, CRUMPLE, 182, 199, pitch);
            }
        }
        LOOK_RIGHT => steps(w, s, LOOK_RIGHT, 298, 298, pitch),
        _ => {}
    }
    let speed = w.chars.list[who].npc.move_speed as i32;
    finish_step(w, who, 0, speed);
}
