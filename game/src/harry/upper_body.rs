// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's upper body (decisions HARRYFRAME, PLAYLOOP; translation actor/player/upper_body.rs, upper_states.rs:117-235,
//! status.rs:23-25, update.rs:262-391): its state following his lower body's, the animation each plain state plays (idle
//! looking around after ten seconds, walking, running, stepping, turning, the stumbles), the weapon's states
//! (`upper_weapon`: aiming, attacking, reloading), its breathing and stumbling sounds, aiming and attacking, whether he
//! attacks, and his upper body's turn from his legs once his animations have played (toward his target in the combat
//! state, eased back to straight with no state, his head in the cutscene states, the match held up in his right arm).

use engine::Services;

use super::sounds::play_animation_sound;
use super::{FIRST_GUN, Harry, flag, lower, state, upper_weapon};
use crate::{World, input, maths};

/// His upper body's states this file reads (upper_body.rs:10-31).
mod up {
    pub const NONE: i32 = 0;
    pub const WALK_FORWARD: i32 = 1;
    pub const RUN_FORWARD: i32 = 2;
    pub const SIDESTEP_RIGHT: i32 = 4;
    pub const SIDESTEP_LEFT: i32 = 5;
    pub const WALK_BACKWARD: i32 = 8;
    pub const TURN_RIGHT: i32 = 11;
    pub const TURN_LEFT: i32 = 12;
    pub const STUMBLE: i32 = 14;
    pub const RUN_LEFT_STUMBLE: i32 = 17;
    pub const SIDESTEP_RIGHT_STUMBLE: i32 = 18;
    pub const AIM: i32 = 19;
    pub const AIM_TARGET_LOCK: i32 = 20;
    pub const AIM_START_TARGET_LOCK: i32 = 22;
    pub const AIM_TARGET_LOCK_SWITCH: i32 = 23;
    pub const ATTACK: i32 = 25;
    pub const RELOAD: i32 = 26;
}

/// His states this file reads (player/mod.rs:104-122): combat, idle, the kick and the stomp, the reset, the cutscene states
/// from 58 and 59, state 180.
const COMBAT: i32 = 1;
const IDLE: i32 = 2;
const STOMP_ENEMY: i32 = 6;
const RESET: i32 = 52;
const UNK_58: i32 = 58;
const UNK_59: i32 = 59;
const UNK_180: i32 = 180;

/// His flag of a wall stop on the right foot (player/mod.rs:155-163).
const WALL_STOP_RIGHT: i32 = 1 << 3;

/// Sounds: heavy breathing, the two stumbles (upper_body.rs:47-50); the ground kind that makes the second.
const HEAVY_BREATH: i32 = 1320;
const STUMBLE_0: i32 = 1314;
const STUMBLE_1: i32 = 1333;
const STUMBLE_1_GROUND: u8 = 10;

/// His bones the turn moves (update.rs:21-28).
const TORSO: usize = 1;
const HEAD: usize = 2;
const LEFT_UPPER_ARM: usize = 4;
const RIGHT_UPPER_ARM: usize = 8;
const RIGHT_FOREARM: usize = 9;
const RIGHT_HAND: usize = 10;

/// Whether Harry attacks: his upper body's attack, or a kick or a stomp (status.rs:23-25).
pub fn attacking(w: &World) -> bool {
    let h = &w.harry;
    h.upper_state == up::ATTACK || matches!(h.state, state::KICK_ENEMY | STOMP_ENEMY)
}

/// His upper body's animation `anim` (a status) started at its state's first step.
fn start_anim(h: &mut Harry, anim: i32) {
    if h.upper.state_step == 0 {
        h.upper.anim.status = anim as u8;
        h.upper.state_step = h.upper.state_step.wrapping_add(1);
    }
}

/// His upper body's state from his lower body's (upper_body.rs:56-115): walk, run, sidestep, ... each its own;
/// standing, a turn by the turn buttons as `turn` says (0 or 2 none, 1 either way, 3 left, 4 right). A new state starts
/// the upper body's control state over; between a walk and a run it takes the lower body's animation as it is.
fn follow_lower_body(h: &mut Harry, state: i32, turn: i32) {
    let previous = h.upper_state;
    let from_lower = match h.lower_state {
        1 => Some(up::WALK_FORWARD),
        2 => Some(up::RUN_FORWARD),
        3 => Some(3),
        4 => Some(up::WALK_BACKWARD),
        5 => Some(up::SIDESTEP_RIGHT),
        6 => Some(up::SIDESTEP_LEFT),
        7 => Some(6),
        8 => Some(7),
        9 => Some(9),
        10 => Some(10),
        11 => Some(13),
        12 => Some(up::STUMBLE),
        13 => Some(15),
        14 => Some(16),
        15 => Some(up::RUN_LEFT_STUMBLE),
        16 => Some(up::SIDESTEP_RIGHT_STUMBLE),
        0 => {
            let (left, right) = (h.input.turn_left != 0, h.input.turn_right != 0);
            match turn {
                0 | 2 => Some(up::NONE),
                1 if right => Some(up::TURN_RIGHT),
                1 if left => Some(up::TURN_LEFT),
                3 if left => Some(up::TURN_LEFT),
                3 if !right => Some(up::NONE),
                4 if right => Some(up::TURN_RIGHT),
                4 if !left => Some(up::NONE),
                _ => None,
            }
        }
        _ => None,
    };
    if let Some(next) = from_lower {
        h.upper_state = next;
    }
    if h.upper_state != state {
        h.upper.state_step = 0;
        h.upper.control_state = 0;
    }
    let walk_run = previous == up::WALK_FORWARD && h.upper_state == up::RUN_FORWARD
        || previous == up::RUN_FORWARD && h.upper_state == up::WALK_FORWARD;
    if walk_run {
        let from = h.anim;
        h.upper.anim.status = from.status;
        h.upper.anim.keyframe = from.keyframe;
        h.upper.anim.time = from.time;
        h.upper.state_step = h.upper.state_step.wrapping_add(1);
    }
}

/// What his upper body plays in its plain states (upper_states.rs:117-235). True when he starts idling (the rest of
/// his upper body's frame is skipped).
fn plain_states(h: &mut Harry) -> bool {
    let keep_time = |h: &mut Harry, anim: i32| {
        if h.upper.anim.status as i32 == anim << 1 | 1 {
            h.upper.anim.time = h.anim.time;
        }
    };
    let face_ahead = |h: &mut Harry| h.angle_to_target = h.rotation[1];
    match h.upper_state {
        up::NONE => {
            let status = h.upper.anim.status as i32;
            if (status == 2 << 1 | 1 || status == 3 << 1 | 1) && h.upper.state_step != 0 {
                h.upper.state_step = 0;
            }
            if h.exhaustion < 10 << 12 && h.health >= 30 << 12 {
                start_anim(h, 26 << 1);
                follow_lower_body(h, up::NONE, 1);
            } else {
                h.idle_time = 0;
                if h.upper.anim.status as i32 != 26 << 1 | 1 {
                    start_anim(h, 26 << 1);
                    follow_lower_body(h, up::NONE, 1);
                } else {
                    h.upper.state_step = 0;
                    start_anim(h, 27 << 1);
                }
            }
            if h.upper_state != up::NONE {
                h.idle_time = 0;
            }
            face_ahead(h);
            if h.upper_state == up::NONE {
                h.idle_time = h.idle_time.wrapping_add(1);
                if h.idle_time >= 300 && h.health >= 60 << 12 {
                    h.idle_time = 0;
                    h.state = IDLE;
                    h.state_step = 0;
                    h.control_state = 0;
                    h.upper.state_step = 0;
                    h.upper.control_state = 0;
                    h.upper_state = up::NONE;
                    h.lower_state = lower::NONE;
                    return true;
                }
            }
        }
        1 => {
            start_anim(h, 2 << 1);
            keep_time(h, 2);
            follow_lower_body(h, 1, 0);
            face_ahead(h);
        }
        2 => {
            start_anim(h, 3 << 1);
            keep_time(h, 3);
            follow_lower_body(h, 2, 2);
            face_ahead(h);
        }
        3 => {
            let anim = if h.flags & WALL_STOP_RIGHT != 0 { 9 } else { 10 };
            start_anim(h, anim << 1);
            follow_lower_body(h, 3, 0);
            follow_lower_body(h, 3, 0);
            face_ahead(h);
        }
        // Stepping, walking backward and turning: the animation, kept in step with the lower body.
        s @ (4 | 5 | 8 | 11 | 12 | 15 | 16) => {
            let (anim, turn) = match s {
                4 => (6, 0),
                5 => (5, 0),
                8 => (4, 0),
                11 => (13, 3),
                12 => (12, 4),
                15 => (18, 0),
                _ => (20, 0),
            };
            start_anim(h, anim << 1);
            follow_lower_body(h, s, turn);
            face_ahead(h);
        }
        // Running to a side: the time follows the lower body after the state is updated.
        s @ (6 | 7) => {
            let anim = if s == 6 { 8 } else { 7 };
            start_anim(h, anim << 1);
            follow_lower_body(h, s, 0);
            face_ahead(h);
            keep_time(h, anim);
        }
        // Quick turns.
        s @ (9 | 10) => {
            let anim = if s == 9 { 14 } else { 15 };
            start_anim(h, anim << 1);
            follow_lower_body(h, s, 0);
            keep_time(h, anim);
            face_ahead(h);
        }
        // The jump backward and the stumbles: the time follows the lower body first.
        s @ (13 | 14 | 17 | 18) => {
            let anim = match s {
                13 => 16,
                14 => 11,
                17 => 19,
                _ => 21,
            };
            start_anim(h, anim << 1);
            keep_time(h, anim);
            follow_lower_body(h, s, 0);
            face_ahead(h);
        }
        _ => {}
    }
    false
}

/// His upper body's animation and state (upper_states.rs:117-140): unless he aims locked on or attacks, his aim time
/// starts over; then the plain states or the weapon's. True when its frame is done (he starts idling, or the attack
/// ended).
fn main_states(w: &mut World, s: &mut Services<'_>) -> bool {
    let h = &mut w.harry;
    if h.upper_state != up::AIM_TARGET_LOCK && h.upper_state != up::ATTACK {
        h.aim.time = 0;
    }
    if h.upper_state >= up::AIM {
        return upper_weapon::states(w, s);
    }
    plain_states(h)
}

/// Harry's upper body this frame (upper_body.rs:117-139): its animation and state (done when he starts idling or an
/// attack ends), then the breathing and stumbling sounds (a stumble jolts the controller), then aiming and attacking.
pub(super) fn update(w: &mut World, s: &mut Services<'_>) {
    if main_states(w, s) {
        return;
    }
    let stumble = if w.harry.wall_ahead.ground_kind == STUMBLE_1_GROUND { STUMBLE_1 } else { STUMBLE_0 };
    let stumbled = match w.harry.upper_state {
        up::NONE => {
            play_animation_sound(w, s, 55, 551, HEAVY_BREATH);
            false
        }
        up::STUMBLE => play_animation_sound(w, s, 23, 173, stumble),
        up::RUN_LEFT_STUMBLE => play_animation_sound(w, s, 39, 340, stumble),
        up::SIDESTEP_RIGHT_STUMBLE => play_animation_sound(w, s, 43, 369, stumble),
        _ => false,
    };
    if stumbled {
        input::stumble_jolt(w);
    }
    upper_weapon::aim_and_attack(w);
}

/// Turns bone `bone` by (z, x, y) when he has it.
fn turn_bone(w: &mut World, bone: usize, z: i16, x: i16, y: i32) {
    if bone < w.harry.bones.list.len() {
        let data = std::sync::Arc::clone(&w.data);
        w.harry.bones.turn(&data, bone, z, x, y);
    }
}

/// Bends his torso and upper arms by his upper body's turn (update.rs:275-279).
fn bend(w: &mut World) {
    let (flex_x, flex_y) = (w.harry.flex_x as i32, w.harry.flex_y as i32);
    turn_bone(w, TORSO, 0, (flex_x >> 1) as i16, flex_y);
    let data = std::sync::Arc::clone(&w.data);
    for arm in [LEFT_UPPER_ARM, RIGHT_UPPER_ARM] {
        if let Some(bone) = w.harry.bones.list.get_mut(arm) {
            bone.local.rotation = maths::rotate_z(&data, &bone.local.rotation, flex_x >> 1);
        }
    }
}

/// The combat state's turn toward his target (update.rs:288-341): with a melee weapon or reloading, straight (and no
/// bend); with a gun his upper body tilts by his aim and turns by where he aims from his facing, eased in while he
/// locks on (after a delay by gun, none when switching targets; toward the turn he switched from), held to 640 and 384.
/// Whether it bends.
fn combat_turn(w: &mut World) -> bool {
    let attack = w.items.weapon.attack as i32;
    // How fast he eases in, and how long he aims before.
    let (pace, delay): (i32, i32) = match attack {
        32 => (20, 2),
        33 => (18, 6),
        34 => (26, 3),
        35 => (30, 0),
        _ => (12, 6),
    };
    let delta_time = w.clock.delta_time;
    let h = &mut w.harry;
    if h.upper_state == up::RELOAD || attack < FIRST_GUN {
        h.flex_x = 0;
        h.flex_y = 0;
        return false;
    }
    h.flex_x = (h.aim.tilt as i32 - 1024) as i16;
    let (target, facing) = (h.angle_to_target as i32, h.rotation[1] as i32);
    h.flex_y = if (target - facing).abs() > 2048 {
        if target > facing { -((facing + 4096 - target) & 4095) as i16 } else { ((target + 4096 - facing) & 4095) as i16 }
    } else {
        (target - facing) as i16
    };
    let upper_state = h.upper_state;
    if h.aim.still_frames != 0 || upper_state == up::AIM_START_TARGET_LOCK || upper_state == up::AIM_TARGET_LOCK_SWITCH {
        let delay = if h.flags & flag::UNK_8 != 0 { 0 } else { delay };
        let aimed = h.aim.still_frames;
        let ease = |steps: i32, by: i32| steps.wrapping_mul(pace.wrapping_add(by).wrapping_mul(delta_time) / 136);
        let toward = h.aim.flex_toward;
        if toward != 0 {
            let step = toward.wrapping_sub(h.flex_x as i32);
            if (h.flex_x as i32) < toward {
                let most = ease(aimed, aimed);
                if most < step {
                    h.flex_x = toward.wrapping_sub(most) as i16;
                }
            } else {
                let most = ease(aimed, aimed).wrapping_neg();
                if step < most {
                    h.flex_x = toward.wrapping_sub(most) as i16;
                }
            }
        } else if aimed < delay {
            h.flex_x = 0;
            h.flex_y = 0;
        } else {
            let steps = aimed.wrapping_add(1).wrapping_sub(delay);
            let most = ease(steps, steps.wrapping_mul(2).wrapping_add(4));
            for flex in [&mut h.flex_x, &mut h.flex_y] {
                let v = *flex as i32;
                if v > 0 && most < v {
                    *flex = most as i16;
                } else if v < 0 && v < most.wrapping_neg() {
                    *flex = most.wrapping_neg() as i16;
                }
            }
        }
    }
    h.flex_x = (h.flex_x as i32).clamp(-640, 640) as i16;
    h.flex_y = (h.flex_y as i32).clamp(-384, 384) as i16;
    true
}

/// Harry's upper body turned from his legs (update.rs:262-391, the last step of his frame): with no state it eases back
/// to straight (around x by 32 a frame first, then both by 24 at 30 frames a second); in state 180 his torso and head
/// turn a set way while it is turned; in the cutscene states 52-58 his head turns by it; in every other state it is
/// straight. The match held up turns his right arm while it is lit (not in the cutscene states from 58 on).
pub(super) fn turn_upper_body(w: &mut World, _s: &mut Services<'_>) {
    let state = w.harry.state;
    match state {
        state::NONE => {
            let h = &mut w.harry;
            if h.flex_x > 0 {
                h.flex_x = h.flex_x.wrapping_sub(32);
            } else if h.flex_x < 0 {
                h.flex_x = h.flex_x.wrapping_add(32);
            }
            let step = (24 * w.clock.delta_time / 136) as i16;
            for flex in [&mut h.flex_x, &mut h.flex_y] {
                if *flex > 0 {
                    *flex = flex.wrapping_sub(step);
                    if *flex < 0 {
                        *flex = 0;
                    }
                } else if *flex < 0 {
                    *flex = flex.wrapping_add(step);
                    if *flex > 0 {
                        *flex = 0;
                    }
                }
            }
            bend(w);
        }
        UNK_180 => {
            if w.harry.flex_y != 0 {
                turn_bone(w, TORSO, 0, 0, 192);
                turn_bone(w, HEAD, 0, 320, 224);
            }
        }
        COMBAT => {
            if combat_turn(w) {
                bend(w);
            }
        }
        _ => {
            if (RESET..UNK_59).contains(&state) {
                let flex_y = w.harry.flex_y as i32;
                turn_bone(w, HEAD, 0, 0, flex_y);
            } else {
                w.harry.flex_x = 0;
                w.harry.flex_y = 0;
            }
        }
    }
    if w.harry.match_lit && state < UNK_58 {
        turn_bone(w, RIGHT_UPPER_ARM, 0, 720, -100);
        turn_bone(w, RIGHT_FOREARM, -160, 256, -350);
        turn_bone(w, RIGHT_HAND, 150, 0, 0);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::{data, with_services, world};

    /// Attacking in the upper body's attack state, the kick and the stomp; not walking (status.rs:23-25).
    #[test]
    fn attacking_in_attack_state() {
        let mut w = world(data());
        assert!(!attacking(&w));
        w.harry.upper_state = up::ATTACK;
        assert!(attacking(&w));
        (w.harry.upper_state, w.harry.state) = (up::WALK_FORWARD, STOMP_ENEMY);
        assert!(attacking(&w));
    }

    /// With no state his upper body eases back to straight (update.rs:354-376): flex x 100 less 32, then less 24 each
    /// frame at 136 (30 frames a second), never past 0; flex y -30 up by 24, then to 0.
    #[test]
    fn eases_back_to_straight() {
        let mut w = world(data());
        w.clock.delta_time = 136;
        (w.harry.flex_x, w.harry.flex_y) = (100, -30);
        with_services(Path::new("/nonexistent"), |s| {
            turn_upper_body(&mut w, s);
            assert_eq!((w.harry.flex_x, w.harry.flex_y), (100 - 32 - 24, -6));
            turn_upper_body(&mut w, s);
            assert_eq!((w.harry.flex_x, w.harry.flex_y), (0, 0));
        });
    }

    /// In a state outside the cutscene ones the turn is straight at once; in state 53 it is kept (his head turns).
    #[test]
    fn straight_outside_cutscene_states() {
        let mut w = world(data());
        with_services(Path::new("/nonexistent"), |s| {
            (w.harry.state, w.harry.flex_y) = (53, 200);
            turn_upper_body(&mut w, s);
            assert_eq!(w.harry.flex_y, 200);
            w.harry.state = 23;
            turn_upper_body(&mut w, s);
            assert_eq!(w.harry.flex_y, 0);
        });
    }

    /// The upper body follows a walk: walking forward (lower state 1) from none, it takes upper state 1 and starts
    /// over; from a walk to a run it takes the lower body's animation as it is.
    #[test]
    fn follows_the_lower_body() {
        let mut w = world(data());
        let h = &mut w.harry;
        (h.lower_state, h.upper.state_step) = (lower::WALK_FORWARD, 2);
        plain_states(h);
        assert_eq!((h.upper_state, h.upper.state_step), (up::WALK_FORWARD, 0));
        h.lower_state = lower::RUN_FORWARD;
        (h.anim.status, h.anim.keyframe, h.anim.time) = (7, 40, 40 << 12);
        plain_states(h);
        assert_eq!((h.upper_state, h.upper.anim.status, h.upper.anim.keyframe, h.upper.state_step), (up::RUN_FORWARD, 7, 40, 1));
    }
}
