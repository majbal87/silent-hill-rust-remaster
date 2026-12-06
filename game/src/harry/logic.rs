// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's states (decisions HARRYFRAME, STALKER, END, SOUNDREQ; translation actor/player/logic.rs:107-770,
//! setup.rs:176-268, animation.rs:119-162, play_states.rs:455-477): each frame with his control on, the play time and
//! his timers, the health a drink still gives, the controller read, then what his state does (free: his lower and
//! upper body; idle: looking around; hurt, thrown, grabbed, pinned, on the floor, getting up, dying: the map's special
//! animations, the presses that free him, the falls), and last his turn, heading, speed and fall applied to his root.
//! In map0_s00 his death is the nightmare's end: it sets story flag 25 in place of game over (logic.rs:710-713).
//!
//! The motor weapons' sounds follow their power (logic.rs:125-128); the kick and the stomp on an enemy on the floor
//! are his states 5 and 6 (logic.rs:228-235, :777-834). The hook at logic.rs:135-137 runs only in map2_s00 (the gate's
//! padlock, `maps::map2_s00::gate_padlock`). The school boss's push (states 29 and 30, logic.rs:741-762, entered and aimed only by map1_s05's
//! boss, map_side.rs:220-255) joins with map1_s05's part (decision HARRYFRAME (6)).

use engine::Services;

use super::control;
use super::map_side::{BOX_EYES, BOX_TOP, OUTER_RADIUS, reset_collision_box};
use super::scripts::lock_animation;
use super::sounds::play_animation_sound;
use super::{Harry, anim_info, lower, lower_body, set_state, upper, upper_body};
use crate::combat::weapons::{attack, step_motor_sounds};
use crate::maths::{self, Order};
use crate::{PlayState, World, input, sound};

/// His states (player/mod.rs:100-118, logic.rs:37-78).
pub(super) mod st {
    pub const NONE: i32 = 0;
    pub const COMBAT: i32 = 1;
    pub const IDLE: i32 = 2;
    pub const FALL_FORWARD: i32 = 3;
    pub const FALL_BACKWARD: i32 = 4;
    pub const KICK: i32 = 5;
    pub const STOMP: i32 = 6;
    pub const UNK_7: i32 = 7;
    pub const DEATH: i32 = 8;
    pub const INSTANT_DEATH: i32 = 9;
    pub const GRAB_TORSO_FRONT: i32 = 10;
    pub const GRAB_TORSO_BACK: i32 = 13;
    pub const GRAB_LEGS_FRONT: i32 = 14;
    pub const GRAB_LEGS_BACK: i32 = 15;
    pub const RELEASE_UPPER_FRONT: i32 = 16;
    pub const UNK_17: i32 = 17;
    pub const UNK_18: i32 = 18;
    pub const DAMAGE_HEAD: i32 = 19;
    pub const RELEASE_UPPER_BACK: i32 = 20;
    pub const RELEASE_LOWER_FRONT: i32 = 21;
    pub const RELEASE_LOWER_BACK: i32 = 22;
    pub const PUSH_BACK: i32 = 29;
    pub const PUSH_FRONT: i32 = 30;
    pub const GRAB_NECK_FRONT: i32 = 32;
    pub const GRAB_NECK_BACK: i32 = 33;
    pub const UNK_36: i32 = 36;
    pub const PINNED_FRONT_START: i32 = 37;
    pub const PINNED_BACK_START: i32 = 38;
    pub const PINNED_FRONT: i32 = 39;
    pub const PINNED_BACK: i32 = 40;
    pub const RELEASE_PINNED_FRONT: i32 = 41;
    pub const RELEASE_PINNED_BACK: i32 = 42;
    pub const UNK_43: i32 = 43;
    pub const UNK_44: i32 = 44;
    pub const THROWN_FRONT: i32 = 45;
    pub const THROWN_BACK: i32 = 46;
    pub const ON_FLOOR_FRONT: i32 = 47;
    pub const ON_FLOOR_BEHIND: i32 = 48;
    pub const GET_UP_FRONT: i32 = 49;
    pub const GET_UP_BACK: i32 = 50;
}

/// His flags (player/mod.rs:155-163): flag 2, damaged.
pub(super) const UNK_2: i32 = 1 << 2;
pub(super) const DAMAGED: i32 = 1 << 14;

/// His collision cylinder's radius by default (player/mod.rs:184).
pub(super) const CYLINDER_RADIUS: i16 = 1228;

/// The motor weapons' power runs out at 60 seconds; a health drink's effect lasts up to 300 seconds; full health.
const GAS_MAX: i32 = 60 << 12;
const SATURATION_MAX: i32 = 300 << 12;
pub(super) const FULL_HEALTH: i32 = 100 << 12;

/// The map where dying is the nightmare's end (map 0, map0_s00) and the story flag it sets (logic.rs:85-92).
const MAP0_S00: i32 = 0;
/// The old town's streets (the place with the gate's padlock, the map hook logic.rs:135-137).
const MAP2_S00: i32 = 10;
const OPENING_DEATH_FLAG: usize = 25;

/// The sound the instant death requests (logic.rs:208).
const INSTANT_DEATH_SOUND: i32 = 4731;

/// The landing sound of a fall, its volume, and how loud it is (logic.rs:645-646).
const LANDING_SOUND: i32 = 1317;

/// How many of the map's special animations are searched (animation.rs:31).
const SPECIAL_COUNT: usize = 40;

use crate::records::maps::SpecialAnim as Special;

/// The running map's special animations of Harry, read by its name (decision HARRYTABLES; none for a map with none).
pub(super) fn specials(w: &World) -> &[Special] {
    match &w.harry.special_anims {
        Some(list) => list,
        None => w.data.maps.map(&w.map.name).map(|m| m.harry_special_anims.as_slice()).unwrap_or_default(),
    }
}

/// The map's special animations of Harry from now on have `list` in place of its entries from `first` (the park's fight
/// writes four of its own over them): gone again as the map is read.
pub fn replace_specials(w: &mut World, first: usize, list: &[Special]) {
    let mut specials = w.data.maps.map(&w.map.name).map(|m| m.harry_special_anims.clone()).unwrap_or_default();
    for (i, special) in list.iter().enumerate() {
        match specials.get_mut(first + i) {
            Some(entry) => *entry = *special,
            None => specials.push(*special),
        }
    }
    w.harry.special_anims = Some(specials);
}

/// The fall's box at `row` keyframes past the fall's first: its top and its offset (logic.rs:640-660),
/// from the fall forward's or the fall backward's table.
fn fall_box(w: &World, forward: bool, row: i32) -> (i16, i16) {
    let k = &w.data.tables3d.harry_keyframes;
    let table = if forward { &k.fall_forward_box } else { &k.fall_backward_box };
    table[row as usize]
}

/// How far his cylinder slides while dying, `row` keyframes past the special animation's start
/// (logic.rs:688-697).
fn dying_shift(w: &World, row: i32) -> i16 {
    w.data.tables3d.harry_keyframes.dying_shift[row as usize]
}

/// How far his cylinder moves while pinned down, `row` keyframes past the special animation's start (logic.rs:549).
fn pinned_shift(w: &World, row: i32) -> i16 {
    w.data.tables3d.harry_keyframes.pinned_shift[row as usize]
}

/// The save's difficulty: -1 easy, 0 normal, 1 hard.
pub(super) fn difficulty(w: &World) -> i32 {
    w.save.difficulty
}

// ----

/// `ANIM_STATUS(anim, active)`.
const fn status(anim: i32, active: bool) -> i32 {
    anim << 1 | active as i32
}

/// The special animation he plays.
pub(super) fn special(w: &World) -> Option<Special> {
    specials(w).get(w.harry.special).copied()
}

/// Its last keyframe, as his keyframes compare to it (none: never reached).
fn special_end(w: &World) -> Option<i16> {
    special(w).map(|s| s.end_keyframe)
}

/// Starts the map's special animation that stands for `status` on both Harry's bodies, as a blend from where they are
/// (each body only at its state's first step), once per control state; the entry is kept (animation.rs:119-137).
pub(super) fn blend_to_special(w: &mut World, status: i32) {
    if w.harry.upper.control_state != 0 {
        return;
    }
    let found = specials(w).iter().take(SPECIAL_COUNT).position(|s| s.stands_for as i32 == status);
    let Some(i) = found else { return };
    let entry = specials(w)[i];
    let h = &mut w.harry;
    if h.upper.state_step == 0 {
        h.upper.anim.status = entry.status as u8;
        h.upper.state_step = h.upper.state_step.wrapping_add(1);
    }
    if h.state_step == 0 {
        h.anim.status = entry.status as u8;
        h.state_step = h.state_step.wrapping_add(1);
    }
    h.special = i;
    h.upper.control_state = h.upper.control_state.wrapping_add(1);
}

/// Starts the map's special animation that stands for `status` on both Harry's bodies at once, from its first
/// keyframe, once per control state; the entry is kept (animation.rs:143-162).
pub(super) fn start_special(w: &mut World, status: i32) {
    if w.harry.upper.control_state != 0 {
        return;
    }
    let found = specials(w).iter().take(SPECIAL_COUNT).position(|s| s.stands_for as i32 == status);
    let Some(i) = found else { return };
    let entry = specials(w)[i];
    let h = &mut w.harry;
    let active = (entry.status as i32 + 1) as u8;
    h.upper.anim.status = active;
    h.anim.status = active;
    h.upper.state_step = h.upper.state_step.wrapping_add(1);
    h.state_step = h.state_step.wrapping_add(1);
    h.upper.anim.time = (entry.start_keyframe as i32) << 12;
    h.special = i;
    h.anim.time = (entry.start_keyframe as i32) << 12;
    h.upper.control_state = h.upper.control_state.wrapping_add(1);
}

/// Sets story flag `flag` of the save.
fn set_story_flag(w: &mut World, flag: usize) {
    w.save.set_story_flag(flag as i32);
}

/// Clears Harry's states, his upper body's turn, the last hit, aiming (and the motor weapons' sounds with it: their
/// step -1, silent, the motor's power cleared), death and damage, the controls, his counters and damage, the characters
/// he targets and that hold him; he faces 90 degrees from his target and remembers where he is (setup.rs:176-232).
pub fn reset_state(w: &mut World, s: &mut Services<'_>) {
    let h = &mut w.harry;
    h.walk_run_change = false;
    h.state = st::NONE;
    h.upper_state = upper::NONE;
    h.lower_state = lower::NONE;
    h.upper.state_step = 0;
    h.upper.control_state = 0;
    h.state_step = 0;
    h.control_state = 0;
    h.stop_flags = 0;
    h.flex_y = 0;
    h.flex_x = 0;
    h.previous_hit = -1;
    h.aiming = 0;
    step_motor_sounds(w, Some(s), 0, -1);
    let h = &mut w.harry;
    h.angle_to_target = 1024;
    h.dead = false;
    h.damage_disabled = false;
    h.has_action_input = false;
    h.has_move_input = false;
    h.idle_time = 0;
    h.run_steps = 0;
    h.run_distance = 0;
    h.frozen_time = 0;
    h.flags = 0;
    h.speed = 0;
    h.damage = 0;
    h.hit_push = [0; 3];
    h.frozen = false;
    h.previous_position = h.position;
    h.target = None;
    h.attacker = -1;
    h.attack_received = -1;
    h.holders = [-1; 4];
    h.shape.outer_radius = OUTER_RADIUS;
    h.input.release();
}

/// Frees Harry from a grab (setup.rs:244-262): the presses counted, the attacker, the damage flag and the enemies
/// holding him cleared; with `reset_collision` his cylinder and box back to their defaults.
pub fn free_from_grab(h: &mut Harry, reset_collision: bool) {
    h.grab_release_time = 0;
    h.attacker = -1;
    h.flags &= !DAMAGED;
    h.holders = [-1; 4];
    if reset_collision {
        h.shape.radius = CYLINDER_RADIUS;
        h.shape.outer_radius = OUTER_RADIUS;
        reset_collision_box(&mut h.shape);
    }
}

/// Harry's states with his control on (logic.rs:107-248; see the module).
pub(super) fn update(w: &mut World, s: &mut Services<'_>) {
    w.save.count_play_time(w.clock.delta_time_raw);
    let delta_time = w.clock.delta_time;
    let h = &mut w.harry;
    h.state_speed = 0;
    h.turn = 0;
    h.step_loudness >>= 1;
    if h.frozen {
        h.frozen_time = h.frozen_time.wrapping_add(delta_time);
    }
    if h.frozen_time > h.frozen_limit {
        h.frozen_time = 0;
        h.frozen = false;
    }
    if h.gas_timer != 0 {
        h.gas_timer = h.gas_timer.wrapping_sub(delta_time);
    }
    h.gas_timer = h.gas_timer.clamp(0, GAS_MAX);
    let weapon_attack = w.items.weapon.attack as i32;
    if weapon_attack == attack::CHAINSAW || weapon_attack == attack::ROCK_DRILL {
        let step = if w.harry.gas_timer != 0 { 4 } else { 2 };
        step_motor_sounds(w, Some(&mut *s), weapon_attack, step);
    }
    let h = &mut w.harry;
    let save = &mut w.save;
    save.health_saturation = save.health_saturation.wrapping_sub(delta_time).clamp(0, SATURATION_MAX);
    if save.health_saturation != 0 {
        h.health = h.health.wrapping_add(delta_time).clamp(0, FULL_HEALTH);
    }
    if w.save.map == MAP2_S00 {
        crate::maps::map2_s00::gate_padlock(w);
    }
    if delta_time != 0 {
        control::read(w);
    }
    let done = match w.harry.state {
        st::IDLE => {
            let light_heading = w.light.angles[1];
            let h = &mut w.harry;
            h.speed = 0;
            h.quick_turn_heading = light_heading;
            start_animation(h, status(17, false));
            if h.has_move_input || h.has_action_input {
                set_state(h, st::NONE);
                free(w, s);
            }
            false
        }
        st::NONE | st::COMBAT => {
            free(w, s);
            false
        }
        st::UNK_7 => {
            hurt_unk_7(w);
            false
        }
        st::THROWN_FRONT | st::THROWN_BACK => {
            thrown(w);
            false
        }
        st::PINNED_FRONT_START | st::PINNED_BACK_START => {
            pinned_start(w);
            false
        }
        st::GRAB_TORSO_FRONT
        | st::GRAB_TORSO_BACK
        | st::GRAB_LEGS_FRONT
        | st::GRAB_LEGS_BACK
        | st::GRAB_NECK_FRONT
        | st::GRAB_NECK_BACK
        | st::PINNED_FRONT
        | st::PINNED_BACK
        | st::ON_FLOOR_FRONT
        | st::ON_FLOOR_BEHIND => held(w),
        st::FALL_FORWARD
        | st::FALL_BACKWARD
        | st::RELEASE_UPPER_FRONT
        | st::UNK_17
        | st::UNK_18
        | st::DAMAGE_HEAD
        | st::RELEASE_UPPER_BACK
        | st::RELEASE_LOWER_FRONT
        | st::RELEASE_LOWER_BACK
        | st::RELEASE_PINNED_FRONT
        | st::RELEASE_PINNED_BACK
        | st::GET_UP_FRONT
        | st::GET_UP_BACK => {
            recovering(w, s);
            false
        }
        state @ (st::UNK_43 | st::UNK_44) => {
            blend_to_special(w, if state == st::UNK_43 { status(130, true) } else { status(131, false) });
            if Some(w.harry.anim.keyframe) == special_end(w) {
                set_state(&mut w.harry, st::NONE);
                w.harry.shape.outer_radius = OUTER_RADIUS;
            }
            false
        }
        st::UNK_36 => dying(w, s, status(126, false), 30, false),
        st::DEATH => dying(w, s, status(101, false), 32, true),
        st::INSTANT_DEATH => instant_death(w, s),
        23..=30 => {
            knocked(w);
            false
        }
        st::KICK => {
            kick_or_stomp(w, attack::KICK, status(24, true));
            false
        }
        st::STOMP => {
            kick_or_stomp(w, attack::STOMP, status(25, true));
            false
        }
        _ => false,
    };
    if done {
        return;
    }
    let gravity = w.clock.gravity;
    let h = &mut w.harry;
    h.rotation[1] = ((h.rotation[1] as i32).wrapping_add(h.turn >> 4).wrapping_add(4096) & 4095) as i16;
    h.heading = ((h.rotation[1] as i32).wrapping_add(h.heading_offset).wrapping_add(4096) & 4095) as i16;
    h.move_speed = h.state_speed;
    h.fall_speed = h.fall_speed.wrapping_add(gravity);
    h.rotation_speed[1] = (h.turn << 8).wrapping_div(delta_time) as i16;
    let rotation = h.rotation.map(|r| r as i32);
    let matrix = maths::rotation(&w.data, rotation, Order::ZxyInverse);
    if let Some(root) = w.harry.bones.list.first_mut() {
        root.fresh = 0;
        root.local.rotation = matrix;
    }
}

/// Free: his lower body, then (still free) his upper body (logic.rs:251-256).
fn free(w: &mut World, s: &mut Services<'_>) {
    lower_body::update(w, s);
    if (w.harry.state as u32) < st::IDLE as u32 {
        upper_body::update(w, s);
    }
}

/// Both bodies start anim status `anim`, each at its state's first step (logic.rs:259-266).
fn start_animation(h: &mut Harry, anim: i32) {
    if h.upper.state_step == 0 {
        h.upper.anim.status = anim as u8;
        h.upper.state_step = h.upper.state_step.wrapping_add(1);
    }
    if h.state_step == 0 {
        h.anim.status = anim as u8;
        h.state_step = h.state_step.wrapping_add(1);
    }
}

/// Slows Harry's speed by `step`, stopped when it would go backward (logic.rs:273-280).
fn slow_down(h: &mut Harry, step: i32) {
    if h.speed != 0 {
        h.speed = h.speed.wrapping_sub(step as i16);
        if (h.speed as i32 >> 16) & 1 != 0 {
            h.speed = 0;
        }
    }
}

/// `k` for this frame's time (`k` at 30 frames a second).
fn pace(w: &World, k: i32) -> i32 {
    k.wrapping_mul(w.clock.delta_time) / 136
}

/// The push of the hit that knocks Harry: his heading from it, his speed its squared length (not for the attacks 68
/// and 69, which set their own; logic.rs:284-292).
fn pushed_by_hit(h: &mut Harry) {
    let hit = h.attack_received;
    if !(68..70).contains(&hit) {
        let [x, y, z] = h.hit_push;
        h.heading_offset = maths::atan2(x, z).wrapping_sub(h.rotation[1] as i32);
        let squared = x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z)).wrapping_add(y.wrapping_mul(y));
        h.speed = squared as i16;
    }
}

/// When the upper body's special animation ends: the hit is over, back to no state, standing (logic.rs:295-303).
fn knocked_over(w: &mut World) {
    if Some(w.harry.upper.anim.keyframe) == special_end(w) {
        let h = &mut w.harry;
        h.attack_received = -1;
        h.target = None;
        h.flags &= !DAMAGED;
        set_state(h, st::NONE);
        h.speed = 0;
    }
}

/// State 7, a hit: its special animation, sliding to a stop (logic.rs:306-319).
fn hurt_unk_7(w: &mut World) {
    blend_to_special(w, status(100, false));
    let slow = pace(w, 2048);
    let h = &mut w.harry;
    if h.speed != 0 {
        h.speed = h.speed.wrapping_sub(slow as i16);
        if h.speed < 0 {
            h.speed = 0;
        }
    }
    pushed_by_hit(h);
    knocked_over(w);
    let h = &mut w.harry;
    h.state_speed = h.speed as i32;
    h.frozen = true;
    h.attack_received = -1;
}

/// Thrown to the floor, front or back: its animation, then lying on the floor for 10 seconds; sliding to a stop
/// (logic.rs:322-340).
fn thrown(w: &mut World) {
    let (anim, next) = if w.harry.state == st::THROWN_FRONT {
        (status(131, true), st::ON_FLOOR_FRONT)
    } else {
        (status(132, false), st::ON_FLOOR_BEHIND)
    };
    blend_to_special(w, anim);
    if Some(w.harry.anim.keyframe) == special_end(w) {
        set_state(&mut w.harry, next);
        w.harry.idle_time = 10 << 12;
    }
    let slow = pace(w, 2048) >> 3;
    let h = &mut w.harry;
    if h.speed != 0 {
        h.speed = h.speed.wrapping_sub(slow as i16);
        if h.speed < 0 {
            h.speed = 0;
        }
    }
    h.state_speed = h.speed as i32;
}

/// Pulls Harry toward the pin point, 0.05 metre a frame on each axis, onto it once within 0.05 metre (logic.rs:343-355).
fn pull_to_pin(h: &mut Harry) {
    let [pin_x, pin_z] = h.pin_point;
    for (axis, pin) in [(0, pin_x), (2, pin_z)] {
        let at = &mut h.position[axis];
        if at.wrapping_sub(pin).wrapping_abs() <= 204 {
            *at = pin;
        } else if *at >= pin {
            *at = at.wrapping_sub(205);
        } else {
            *at = at.wrapping_add(205);
        }
    }
}

/// Turns Harry by at most 11.25 degrees toward `turn`, or to `facing` once within it (logic.rs:358-366).
fn turn_toward(h: &mut Harry, turn: i16, facing: i32) {
    if (turn as i32).abs() < 128 {
        h.rotation[1] = facing as i16;
    } else if turn > 0 {
        h.rotation[1] = h.rotation[1].wrapping_add(128);
    } else {
        h.rotation[1] = h.rotation[1].wrapping_sub(128);
    }
}

/// The character in `w.chars` at place `who` (none: -1 or past the list).
fn holder_of(w: &World, who: i32) -> Option<usize> {
    usize::try_from(who).ok().filter(|&i| i < w.chars.list.len())
}

/// The shorter turn from his facing to `to`, as the game keeps it (16 bits).
fn turn_to(h: &Harry, to: i32) -> i16 {
    maths::shortest_turn(h.rotation[1] as i32, (to + 4096) & 4095) as i16
}

/// Being pinned down by an enemy: the start, turned to face it (front: toward it; back: away), his cylinder moving
/// with the animation, his animation following the enemy's, pulled to the pin point (logic.rs:370-414).
fn pinned_start(w: &mut World) {
    let data = std::sync::Arc::clone(&w.data);
    let front = w.harry.state == st::PINNED_FRONT_START;
    let (anim, next, who) = if front {
        (status(127, true), st::PINNED_FRONT, w.harry.holders[0])
    } else {
        (status(128, true), st::PINNED_BACK, w.harry.holders[1])
    };
    let enemy = holder_of(w, who).map(|i| (w.chars.list[i].rotation[1] as i32, w.chars.list[i].anim.time));
    let (enemy_facing, enemy_time) = enemy.unwrap_or((0, 0));
    let toward = if front { 2048 } else { 4096 };
    let turn = turn_to(&w.harry, enemy_facing + toward);
    w.harry.speed = 0;
    blend_to_special(w, anim);
    let start = special(w).map_or(0, |s| s.start_keyframe as i32);
    let keyframe = w.harry.anim.keyframe as i32;
    // Read only while his animation plays (blending, his keyframe is not yet the special animation's).
    let shift = if w.harry.anim.status & 1 != 0 { -(pinned_shift(w, keyframe - start) as i32) } else { 0 };
    let h = &mut w.harry;
    h.shape.radius = 1024;
    h.shape.outer_radius = 0;
    if h.anim.status & 1 != 0 {
        h.shape.box_x = 0;
        h.shape.box_z = 0;
        h.shape.cylinder_x = (shift.wrapping_mul(maths::sin(&data, h.rotation[1] as i32)) >> 12) as i16;
        h.shape.cylinder_z = (shift.wrapping_mul(maths::cos(&data, h.rotation[1] as i32)) >> 12) as i16;
    }
    let facing = enemy_facing + if front { 2048 } else { 0 };
    turn_toward(h, turn, facing);
    let turn = turn_to(h, enemy_facing);
    h.heading_offset = turn as i32;
    if Some(w.harry.anim.keyframe) == special_end(w) {
        set_state(&mut w.harry, next);
        w.harry.idle_time = 15 << 12;
    }
    let h = &mut w.harry;
    if h.anim.status & 1 != 0 && (st::PINNED_FRONT_START..st::PINNED_FRONT).contains(&h.state) {
        let first = anim_info(h, h.anim.status).map_or(0, |i| i.start_keyframe as i32);
        let time = (first << 12).wrapping_add(enemy_time).wrapping_add(-32768);
        h.upper.anim.time = time;
        h.anim.time = time;
        h.anim.keyframe = (h.anim.time >> 12) as i16;
        h.upper.anim.keyframe = (h.upper.anim.time >> 12) as i16;
    }
    pull_to_pin(h);
}

/// Held by an enemy, pinned, or lying on the floor (logic.rs:419-549): the presses (by difficulty) that free him, his
/// collision growing back on the floor, turned and pulled to the enemy that holds him (freed at once if it is too far),
/// game over when he lies dead and his time runs out. True when the game ends this frame.
fn held(w: &mut World) -> bool {
    let difficulty = difficulty(w);
    let delta_time = w.clock.delta_time;
    let by_difficulty = |easy: i32, normal: i32, hard: i32| match difficulty {
        -1 => easy,
        1 => hard,
        _ => normal,
    };
    let game_over_if_dead = |w: &mut World| {
        if w.harry.health <= 0 && w.harry.idle_time <= 0 {
            lock_animation(w);
            crate::states::set_play_state(w, PlayState::GameOver);
            w.harry.health = FULL_HEALTH;
            w.harry.gas_timer = 0;
            true
        } else {
            false
        }
    };
    let state = w.harry.state;
    let mut presses = 0;
    let mut release = st::NONE;
    let mut reach: i16 = 0;
    let mut distance: i16 = 0;
    let mut anim = status(0, false);
    w.harry.speed = 0;
    match state {
        st::ON_FLOOR_FRONT | st::ON_FLOOR_BEHIND => {
            presses = by_difficulty(1600, 3200, 4800);
            (anim, release) = if state == st::ON_FLOOR_FRONT {
                (status(132, true), st::GET_UP_FRONT)
            } else {
                (status(133, false), st::GET_UP_BACK)
            };
            let grown = |v: i16, k: i64| v.wrapping_add(((delta_time as i64 * k) >> 12) as i32 as i16);
            let shape = &mut w.harry.shape;
            shape.outer_radius = grown(shape.outer_radius, 1105);
            shape.top = grown(shape.top, 4915);
            shape.eyes = grown(shape.eyes, 3686);
            shape.outer_radius = shape.outer_radius.clamp(OUTER_RADIUS, 2048);
            shape.top = shape.top.clamp(BOX_TOP, -1638);
            shape.eyes = shape.eyes.clamp(BOX_EYES, -819);
            if game_over_if_dead(w) {
                return true;
            }
        }
        st::PINNED_FRONT | st::PINNED_BACK => {
            reach = 2662;
            (presses, anim, release) = if state == st::PINNED_FRONT {
                (by_difficulty(800, 1600, 2400), status(128, false), st::RELEASE_PINNED_FRONT)
            } else {
                (by_difficulty(1200, 2400, 3600), status(129, false), st::RELEASE_PINNED_BACK)
            };
            let shape = &mut w.harry.shape;
            shape.radius = 0;
            shape.cylinder_z = 0;
            shape.cylinder_x = 0;
            shape.box_z = 0;
            shape.box_x = 0;
            pull_to_pin(&mut w.harry);
            if game_over_if_dead(w) {
                return true;
            }
        }
        st::GRAB_TORSO_FRONT => (reach, presses, anim, release) = (4096, by_difficulty(800, 1600, 2400), status(115, false), st::RELEASE_UPPER_FRONT),
        st::GRAB_TORSO_BACK => (reach, presses, anim, release) = (4096, by_difficulty(1000, 2000, 3000), status(117, false), st::RELEASE_UPPER_BACK),
        st::GRAB_LEGS_FRONT => (reach, presses, anim, release) = (3276, by_difficulty(700, 1400, 2100), status(117, true), st::RELEASE_LOWER_FRONT),
        st::GRAB_LEGS_BACK => (reach, presses, anim, release) = (3276, by_difficulty(800, 1600, 2400), status(118, false), st::RELEASE_LOWER_BACK),
        st::GRAB_NECK_FRONT => (reach, presses, anim, release) = (6144, by_difficulty(3600, 7200, 10800), status(125, true), st::RELEASE_UPPER_FRONT),
        st::GRAB_NECK_BACK => (reach, presses, anim, release) = (6144, by_difficulty(3600, 7200, 10800), status(125, true), st::RELEASE_UPPER_BACK),
        _ => {}
    }
    // Turned toward the enemy that holds him from the front, away from the one behind.
    let holder = |w: &World, slot: usize| holder_of(w, w.harry.holders[slot]);
    let (slot, toward) = match state {
        st::GRAB_TORSO_FRONT | st::GRAB_LEGS_FRONT | st::GRAB_NECK_FRONT | st::PINNED_FRONT => (Some(0), 2048),
        st::GRAB_TORSO_BACK | st::GRAB_LEGS_BACK | st::GRAB_NECK_BACK | st::PINNED_BACK => (Some(1), 4096),
        _ => (None, 0),
    };
    let mut turn: i16 = 0;
    if let Some(i) = slot.and_then(|slot| holder(w, slot)) {
        let (position, facing) = (w.chars.list[i].position, w.chars.list[i].rotation[1] as i32);
        let h = &mut w.harry;
        let dx = h.position[0].wrapping_sub(position[0]);
        let dz = h.position[2].wrapping_sub(position[2]);
        distance = maths::sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)) as u32) as i16;
        turn = turn_to(h, facing + toward);
        turn_toward(h, turn, facing + (toward & 2048));
    }
    // (the turn on the floor is left as the game's stack holds it: none of ours, 0)
    if state == st::PINNED_FRONT
        && let Some(i) = holder(w, 0)
    {
        turn = turn_to(&w.harry, w.chars.list[i].rotation[1] as i32);
    }
    if matches!(state, st::PINNED_FRONT | st::PINNED_BACK)
        && let Some(i) = holder(w, 1)
    {
        turn = turn_to(&w.harry, w.chars.list[i].rotation[1] as i32);
    }
    w.harry.heading_offset = turn as i32;
    blend_to_special(w, anim);
    let h = &mut w.harry;
    if h.health > 0 && (h.has_move_input || h.has_action_input) {
        h.grab_release_time = h.grab_release_time.wrapping_add(delta_time);
    }
    if !(st::ON_FLOOR_FRONT..st::GET_UP_FRONT).contains(&state) && reach < distance {
        w.harry.grab_release_time = presses;
        for (pinned, slot) in [(st::PINNED_FRONT, 0), (st::PINNED_BACK, 1)] {
            if state == pinned
                && let Some(i) = holder(w, slot)
            {
                w.chars.list[i].move_speed = 0;
            }
        }
    }
    let h = &mut w.harry;
    if h.grab_release_time >= presses {
        free_from_grab(h, false);
        set_state(h, release);
        h.frozen = true;
    }
    false
}

/// Falling, released from a grab or getting up (logic.rs:554-670): sliding to a stop, the state's special animation (a
/// fall plays its own), and when it ends back to no state (released from being pinned: a last step; a fall from below
/// 6.5 metres kills); the fall's landing sound and jolt, his box following the fall's keyframes.
fn recovering(w: &mut World, s: &mut Services<'_>) {
    let state = w.harry.state;
    let slow = if state != st::FALL_BACKWARD { pace(w, 1638) >> 1 } else { pace(w, 1638) >> 2 };
    slow_down(&mut w.harry, slow);
    let anim = match state {
        st::GET_UP_FRONT => status(133, true),
        st::GET_UP_BACK => status(134, false),
        st::RELEASE_PINNED_FRONT => status(129, true),
        st::RELEASE_PINNED_BACK => status(130, false),
        st::RELEASE_UPPER_FRONT => status(120, false),
        st::RELEASE_UPPER_BACK => status(122, false),
        st::UNK_17 => status(120, true),
        st::UNK_18 => status(121, true),
        st::RELEASE_LOWER_FRONT => status(122, true),
        st::RELEASE_LOWER_BACK => status(123, false),
        st::DAMAGE_HEAD => status(121, false),
        st::FALL_FORWARD => status(22, false),
        st::FALL_BACKWARD => status(23, false),
        _ => status(0, false),
    };
    if !(st::FALL_FORWARD..st::KICK).contains(&state) {
        blend_to_special(w, anim);
    }
    let end = special_end(w);
    let start = special(w).map_or(0, |s| s.start_keyframe as i32);
    let h = &mut w.harry;
    h.state_speed = h.speed as i32;
    h.frozen = true;
    let keyframe = h.anim.keyframe;
    let clear_offsets = |h: &mut Harry| {
        h.shape.cylinder_z = 0;
        h.shape.cylinder_x = 0;
        h.shape.box_z = 0;
        h.shape.box_x = 0;
    };
    match state {
        st::GET_UP_FRONT | st::GET_UP_BACK => {
            h.damage = 0;
            h.idle_time = 0;
            if Some(keyframe) == end {
                h.flags &= !DAMAGED;
                set_state(h, st::NONE);
                h.shape.radius = CYLINDER_RADIUS;
                h.shape.outer_radius = OUTER_RADIUS;
                h.shape.top = BOX_TOP;
                clear_offsets(h);
                h.shape.bottom = 0;
                h.shape.eyes = BOX_EYES;
            }
            h.attack_received = -1;
        }
        st::RELEASE_PINNED_FRONT | st::RELEASE_PINNED_BACK => {
            h.idle_time = 0;
            clear_offsets(h);
            h.shape.radius = if h.anim.status & 1 != 0 { ((keyframe as i32 - start).wrapping_mul(1228) / 21) as i16 } else { 0 };
            if Some(keyframe) == end {
                h.flags &= !DAMAGED;
                let next = if state == st::RELEASE_PINNED_FRONT { st::UNK_43 } else { st::UNK_44 };
                set_state(h, next);
                h.shape.radius = CYLINDER_RADIUS;
                clear_offsets(h);
                h.attack_received = -1;
            }
        }
        st::RELEASE_UPPER_FRONT
        | st::UNK_17
        | st::UNK_18
        | st::DAMAGE_HEAD
        | st::RELEASE_UPPER_BACK
        | st::RELEASE_LOWER_FRONT
        | st::RELEASE_LOWER_BACK => {
            if keyframe as i32 == start + 4 {
                h.attack_received = -1;
            }
            if Some(keyframe) == end {
                h.flags &= !DAMAGED;
                set_state(h, st::NONE);
                h.shape.radius = CYLINDER_RADIUS;
                clear_offsets(h);
            }
        }
        st::FALL_FORWARD | st::FALL_BACKWARD => {
            start_animation(h, anim);
            if h.upper.control_state == 0 && h.position[1] >= h.ground_height {
                h.upper.control_state = h.upper.control_state.wrapping_add(1);
                let at = h.position;
                sound::requests::play_at(w, s, LANDING_SOUND, at, 32, 0);
                w.harry.step_loudness = 128;
                input::land_jolt(w);
            }
            let forward = state == st::FALL_FORWARD;
            let (first, info) = if forward { (379, 45) } else { (418, 47) };
            w.harry.fell_backward = !forward;
            if w.harry.anim.status & 1 != 0 {
                (w.harry.shape.top, w.harry.shape.eyes) = fall_box(w, forward, keyframe as i32 - first);
            }
            let h = &mut w.harry;
            if anim_info(h, info).is_some_and(|i| keyframe == i.end_keyframe) {
                let next = if h.position[1] > 26624 { st::DEATH } else { st::NONE };
                set_state(h, next);
                h.shape.top = BOX_TOP;
                h.shape.bottom = 0;
                h.shape.eyes = BOX_EYES;
                h.shape.radius = CYLINDER_RADIUS;
            }
        }
        _ => {}
    }
    w.harry.attack_received = -1;
}

/// Dying (`anim`; logic.rs:675-721): the death sounds at the animation's keyframes 12 and `late`, (`moves`: his
/// cylinder sliding with the fall), then game over, or in map0_s00 the nightmare's end (story flag 25); his state reset
/// and his health full for what follows. True when it ends this frame.
fn dying(w: &mut World, s: &mut Services<'_>, anim: i32, late: i32, moves: bool) -> bool {
    let data = std::sync::Arc::clone(&w.data);
    w.harry.attack_received = -1;
    blend_to_special(w, anim);
    if moves {
        w.harry.shape.outer_radius = 0;
    }
    let end = special_end(w);
    let start = special(w).map_or(0, |s| s.start_keyframe as i32);
    let keyframe = w.harry.anim.keyframe as i32;
    let anim_status = w.harry.anim.status;
    if anim_status & 1 != 0 {
        if start + 12 >= keyframe {
            play_animation_sound(w, s, anim_status, start + 12, 1318);
        } else {
            play_animation_sound(w, s, anim_status, start + late, 1319);
        }
        if moves {
            let here = dying_shift(w, keyframe - start) as i32;
            let next = if Some(keyframe as i16) != end { dying_shift(w, keyframe + 1 - start) as i32 } else { here };
            let h = &mut w.harry;
            let shift = here.wrapping_add(next.wrapping_sub(here).wrapping_mul(h.anim.time & 0xFFF) >> 12);
            h.shape.box_x = 0;
            h.shape.box_z = 0;
            h.shape.cylinder_x = (shift.wrapping_mul(maths::sin(&data, h.rotation[1] as i32)) >> 12) as i16;
            h.shape.cylinder_z = (shift.wrapping_mul(maths::cos(&data, h.rotation[1] as i32)) >> 12) as i16;
            h.shape.radius = CYLINDER_RADIUS;
        }
    }
    if Some(keyframe as i16) != end {
        return false;
    }
    lock_animation(w);
    if moves && w.save.map == MAP0_S00 {
        set_story_flag(w, OPENING_DEATH_FLAG);
    } else {
        crate::states::set_play_state(w, PlayState::GameOver);
    }
    reset_state(w, s);
    let h = &mut w.harry;
    h.upper.control_state = h.upper.control_state.wrapping_add(1);
    h.health = FULL_HEALTH;
    h.control_state = h.control_state.wrapping_add(1);
    h.gas_timer = 0;
    true
}

/// The instant death (logic.rs:206-223): its sound asked once, its special animation, no outer radius; 25 keyframes
/// before its end, game over with his state reset and his health full. True when it ends this frame.
/// The kick or the stomp (weapon attack `weapon_attack`, 8 or 9) on the enemy on the floor Harry targets
/// (logic.rs:777-834): his animation `anim` from its start (each body at its first step), turned toward the enemy by at
/// most 8.4 degrees a frame, the attack during the attack kind's keyframes (once), his collision box following his
/// foot, and at its end no state, his weapon the one equipped again, no target, not aiming.
fn kick_or_stomp(w: &mut World, weapon_attack: i32, anim: i32) {
    start_animation(&mut w.harry, anim - 1);
    let from = w.harry.aim.position;
    if let Some(i) = super::aim::place_of(w, w.harry.target) {
        let c = &w.chars.list[i];
        let toward = ((maths::atan2(
            c.position[0].wrapping_add(c.shape.box_x as i32).wrapping_sub(from[0]),
            c.position[2].wrapping_add(c.shape.box_z as i32).wrapping_sub(from[2]),
        ) + 4096)
            & 4095) as i16;
        let h = &mut w.harry;
        h.angle_to_target = toward;
        let turn = maths::shortest_turn(h.rotation[1] as i32, toward as i32);
        if turn.abs() >= 96 {
            h.rotation[1] = if turn < 0 { h.rotation[1].wrapping_sub(96) } else { h.rotation[1].wrapping_add(96) };
        }
    }
    let kind = w.data.tables3d.attack_kinds.get(weapon_attack as usize);
    let (hit_start, hit_length) = kind.map_or((0, 0), |k| (k.hit_start as i32, k.hit_length as i32));
    let h = &w.harry;
    let first = anim_info(h, anim as u8).map_or(0, |i| i.start_keyframe as i32) + hit_start;
    let upper_keyframe = h.upper.anim.keyframe as i32;
    if upper_keyframe >= first && first + hit_length >= upper_keyframe {
        w.items.weapon.attack = weapon_attack as i8;
        if w.harry.flags & UNK_2 == 0 {
            w.combat.harry.phase = 1;
            w.harry.flags |= UNK_2;
        }
    }
    let data = std::sync::Arc::clone(&w.data);
    let k = &data.tables3d.harry_keyframes;
    let h = &mut w.harry;
    let mut foot = |table: &[i16], first: i32| {
        let reach = table.get((h.anim.keyframe as i32 - first) as usize).copied().unwrap_or(0) as i32;
        let heading = h.rotation[1] as i32;
        h.shape.box_x = (reach.wrapping_mul(maths::cos(&data, heading)) >> 12) as i16;
        h.shape.box_z = (reach.wrapping_mul(maths::sin(&data, heading)) >> 12).wrapping_neg() as i16;
        h.shape.cylinder_x = 0;
        h.shape.cylinder_z = 0;
    };
    let lower_active = h.anim.status & 1 != 0;
    if anim == status(24, true) && lower_active {
        foot(&k.kick_reach, KICK_FIRST_KEYFRAME);
    }
    if anim == status(25, true) && lower_active {
        foot(&k.stomp_reach, STOMP_FIRST_KEYFRAME);
    }
    let end = anim_info(h, anim as u8).map(|i| i.end_keyframe);
    if h.anim.status as i32 == anim && Some(h.anim.keyframe) == end {
        h.flags &= !UNK_2;
        set_state(h, st::NONE);
        h.shape.cylinder_z = 0;
        h.shape.cylinder_x = 0;
        h.shape.box_z = 0;
        h.shape.box_x = 0;
        h.target = None;
        h.aiming = 0;
        let equipped = w.save.equipped_weapon as i32;
        w.items.weapon.attack = if equipped == 0 { attack::NONE as i8 } else { (equipped + 128) as i8 };
    }
}

/// The keyframes the kick's and the stomp's reach tables start at.
const KICK_FIRST_KEYFRAME: i32 = 457;
const STOMP_FIRST_KEYFRAME: i32 = 485;

fn instant_death(w: &mut World, s: &mut Services<'_>) -> bool {
    if w.harry.upper.control_state == 0 {
        sound::request(w, s, INSTANT_DEATH_SOUND);
    }
    blend_to_special(w, status(101, true));
    w.harry.shape.outer_radius = 0;
    let at_end = special_end(w).is_some_and(|end| w.harry.anim.keyframe as i32 == end as i32 - 25);
    if !at_end {
        return false;
    }
    lock_animation(w);
    crate::states::set_play_state(w, PlayState::GameOver);
    reset_state(w, s);
    let h = &mut w.harry;
    h.upper.control_state = h.upper.control_state.wrapping_add(1);
    h.health = FULL_HEALTH;
    h.control_state = h.control_state.wrapping_add(1);
    true
}

/// Knocked back by a hit (torso from each side, feet; logic.rs:726-770): its special animation, sliding to a stop, back
/// to no state when the upper body's animation ends.
fn knocked(w: &mut World) {
    let anim = match w.harry.state {
        23 => status(105, true),
        24 => status(105, false),
        25 => status(106, false),
        26 => status(106, true),
        27 => status(107, true),
        28 => status(107, false),
        st::PUSH_BACK => status(123, true),
        _ => status(124, false),
    };
    blend_to_special(w, anim);
    // Turned along Split Head's push: pushed back, toward its heading when within 90 degrees; pushed front, away from it
    // (logic.rs:741-763).
    let h = &mut w.harry;
    let to = h.boss_push_heading as i32;
    let turn = maths::shortest_turn(h.rotation[1] as i32, to) as i16 as i32;
    match h.state {
        st::PUSH_BACK if turn.abs() < 1024 => {
            if turn.abs() < 64 {
                h.rotation[1] = h.boss_push_heading;
            } else {
                h.rotation[1] = h.rotation[1].wrapping_add((turn.signum() << 6) as i16);
            }
        }
        st::PUSH_FRONT if turn.abs() >= 1024 => {
            if turn.abs() >= 1984 {
                h.rotation[1] = ((to + 2048) & 4095) as i16;
            } else {
                h.rotation[1] = h.rotation[1].wrapping_sub((turn.signum() << 6) as i16);
            }
        }
        _ => {}
    }
    let slow = pace(w, 2048) >> 2;
    slow_down(&mut w.harry, slow);
    pushed_by_hit(&mut w.harry);
    knocked_over(w);
    let h = &mut w.harry;
    h.state_speed = h.speed as i32;
    h.frozen = true;
}

/// Test data with Harry's tables as the player's disc holds them where the opening reads them (convert-harry-tables'
/// conversion of it): map0_s00's 17 special animations and Harry's map table, the fall forward's box rows 0, 8 and 38,
/// the death's slide rows 0-36, the attack kinds' hurt sound picks of the claw (48), the grab (49) and the held grab
/// (50); every other row 0.
#[cfg(test)]
pub(super) mod testing {
    use crate::GameData;
    use crate::records::maps::{CharacterAnim, SpecialAnim};
    use crate::records::tables3d::AttackKind;

    pub fn harry_data() -> GameData {
        let mut d = crate::chars::testing::data();
        let specials = [
            (0x4D4C, 0, 676, 677),
            (0x4F4E, 202, 678, 713),
            (0x5150, 210, 714, 732),
            (0x5352, 211, 733, 751),
            (0x5554, 212, 752, 770),
            (0x5756, 213, 771, 789),
            (0x5958, 235, 790, 807),
            (0x5B5A, 236, 808, 825),
            (0x5D5C, 245, 826, 843),
            (0x5F5E, 246, 844, 861),
            (0x6160, 340, 862, 882),
            (0x6362, 341, 883, 903),
            (0x6564, 342, 904, 914),
            (0x6766, 343, 915, 925),
            (0x6968, 350, 926, 972),
            (0x6B6A, 356, 973, 993),
            (0x6D6C, 357, 994, 1026),
        ];
        let map = &mut d.maps.maps[0];
        map.harry_special_anims = specials
            .iter()
            .map(|&(status, stands_for, start_keyframe, end_keyframe)| SpecialAnim { status, stands_for, start_keyframe, end_keyframe })
            .collect();
        // Harry's map table: each special animation's blend into it (from its status, 4 or 3 keyframes a second, its
        // first keyframe's link) and its play once at 6 a second.
        map.harry_anims = specials
            .iter()
            .flat_map(|&(status, _, start, end)| {
                let blend = status as u8;
                [
                    CharacterAnim { playback: CharacterAnim::BLEND_LINEAR, status: blend, link_status: blend + 1, variable: false, duration: 40960, start_keyframe: -1, end_keyframe: start },
                    CharacterAnim { playback: CharacterAnim::ONCE, status: blend + 1, link_status: blend + 1, variable: false, duration: 61440, start_keyframe: start, end_keyframe: end },
                ]
            })
            .collect();
        let k = &mut d.tables3d.harry_keyframes;
        k.fall_forward_box = vec![(0, 0); 39];
        k.fall_forward_box[0] = (-6553, -4505);
        k.fall_forward_box[8] = (-6389, -4423);
        k.fall_forward_box[38] = (-6553, -4505);
        k.fall_backward_box = vec![(0, 0); 39];
        k.kick_reach = vec![0; 28];
        k.stomp_reach = vec![0; 18];
        k.dying_shift = vec![0; 198];
        k.dying_shift[..37].copy_from_slice(&DYING_SHIFT);
        k.pinned_shift = vec![0; 8];
        d.tables3d.attack_kinds = vec![AttackKind::default(); 70];
        d.tables3d.attack_kinds[48].hurt_sound = 2;
        d.tables3d.attack_kinds[49].hurt_sound = 5;
        d
    }

    /// The death's slide, rows 0-36.
    pub const DYING_SHIFT: [i16; 37] = [
        0, 163, 327, 491, 655, 819, 983, 1146, 1310, 1474, 1638, 1802, 1966, 2129, 2293, 2457, 2621, 2785, 2949, 3112,
        3276, 3440, 3604, 3768, 3932, 4096, 4259, 4423, 4587, 4751, 4915, 5079, 5242, 5406, 5570, 5734, 0,
    ];
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::testing::{DYING_SHIFT, harry_data};
    use super::*;
    use crate::chars::testing::{data, with_services, world};

    /// Reset (setup.rs:176-232): no state, the hit and the holders none, he faces 90 degrees from his target.
    #[test]
    fn reset_clears_the_hit() {
        let mut w = world(data());
        (w.harry.state, w.harry.attack_received, w.harry.holders, w.harry.previous_hit) = (8, 48, [1, 2, 3, 4], 5);
        with_services(std::path::Path::new("/nonexistent"), |s| reset_state(&mut w, s));
        let h = &w.harry;
        assert_eq!((h.state, h.attack_received, h.holders, h.previous_hit, h.angle_to_target), (0, -1, [-1; 4], -1, 1024));
    }

    /// Reset stops the motor weapons' sounds with his aiming (setup.rs:195, their step -1): the chainsaw's motor
    /// running and its power up, a reset leaves it silent, its volume back to full and its power cleared.
    #[test]
    fn reset_stops_the_motor_weapons() {
        let mut w = world(data());
        w.clock.delta_time = 68;
        with_services(std::path::Path::new("/nonexistent"), |s| {
            step_motor_sounds(&mut w, Some(&mut *s), attack::CHAINSAW, 0);
            w.combat.motor.volume = 9;
            w.harry.gas_timer = 100;
            assert!(w.combat.motor.running());
            reset_state(&mut w, s);
        });
        let m = &w.combat.motor;
        assert!(!m.running());
        assert_eq!((m.volume, m.flags, w.harry.gas_timer), (32, 0, 0));
    }

    /// map0_s00's death (stands for 202) is the map's entry 1: the blend into it starts (status 0x4E on both bodies);
    /// a status the map's table lacks (200) starts nothing.
    #[test]
    fn special_found_or_none() {
        let mut w = world(harry_data());
        blend_to_special(&mut w, status(100, false));
        assert_eq!((w.harry.special, w.harry.anim.status, w.harry.upper.control_state), (0, 0, 0));
        blend_to_special(&mut w, status(101, false));
        let h = &w.harry;
        assert_eq!((h.special, h.anim.status, h.upper.anim.status, h.upper.control_state), (1, 0x4E, 0x4E, 1));
    }

    /// Dying in map0_s00 (logic.rs:675-721, :710-713): his cylinder slides by the death's slide at each keyframe past
    /// the animation's start (rows 0-35, facing heading 0: along z), and at its last keyframe (713) story flag 25 is
    /// set in place of game over, his health full; in another map it is game over.
    #[test]
    fn death_in_map0_s00_sets_flag_25() {
        for map in [MAP0_S00, 1] {
            let mut w = world(harry_data());
            w.save.map = map;
            (w.harry.state, w.harry.health) = (st::DEATH, -1);
            let ended = with_services(Path::new("/nonexistent"), |s| dying(&mut w, s, status(101, false), 32, true));
            assert!(!ended);
            w.harry.anim.status = 0x4F;
            for row in 0..=35 {
                let keyframe = 678 + row;
                (w.harry.anim.keyframe, w.harry.anim.time) = (keyframe as i16, keyframe << 12);
                let ended = with_services(Path::new("/nonexistent"), |s| dying(&mut w, s, status(101, false), 32, true));
                if row < 35 {
                    assert!(!ended);
                    assert_eq!((w.harry.shape.cylinder_x, w.harry.shape.cylinder_z), (0, DYING_SHIFT[row as usize]), "row {row}");
                } else {
                    assert!(ended);
                }
            }
            let flag_25 = w.save.story_flags.get(OPENING_DEATH_FLAG).copied().unwrap_or(false);
            assert_eq!(flag_25, map == MAP0_S00);
            assert_eq!(w.states.play_state == PlayState::GameOver, map != MAP0_S00);
            assert_eq!((w.harry.health, w.harry.state), (FULL_HEALTH, st::NONE));
        }
    }

    /// A new save is normal (0), and the difficulty read is the save's.
    #[test]
    fn difficulty_is_the_saves() {
        let mut w = world(data());
        assert_eq!((crate::play::Save::default().difficulty, difficulty(&w)), (0, 0));
        w.save.difficulty = 1;
        assert_eq!(difficulty(&w), 1);
    }

    /// Grabbed by the torso from the front (logic.rs:416-473): freed at 800, 1600 and 2400 presses on easy, normal and
    /// hard, one short keeps him held.
    #[test]
    fn torso_grab_presses_by_difficulty() {
        for (difficulty, presses) in [(-1, 800), (0, 1600), (1, 2400)] {
            for (time, freed) in [(presses - 1, false), (presses, true)] {
                let mut w = world(harry_data());
                with_services(std::path::Path::new("/nonexistent"), |s| super::super::reset_state(&mut w, s));
                w.save.difficulty = difficulty;
                (w.harry.state, w.harry.health, w.harry.grab_release_time) = (st::GRAB_TORSO_FRONT, 100 << 12, time);
                held(&mut w);
                let state = if freed { st::RELEASE_UPPER_FRONT } else { st::GRAB_TORSO_FRONT };
                assert_eq!(w.harry.state, state, "difficulty {difficulty}, {time} presses");
            }
        }
    }

    /// Falling forward (logic.rs:640-660): his box's top and offset by the fall forward's table at the keyframe less
    /// 379: keyframe 387 row 8, keyframe 417 row 38.
    #[test]
    fn fall_forward_box_rows() {
        for (keyframe, row) in [(387, 8), (417, 38)] {
            let mut w = world(harry_data());
            (w.harry.state, w.harry.state_step, w.harry.anim.status, w.harry.anim.keyframe) = (st::FALL_FORWARD, 1, 45, keyframe);
            with_services(Path::new("/nonexistent"), |s| recovering(&mut w, s));
            let k = &w.data.tables3d.harry_keyframes;
            assert_eq!((w.harry.shape.top, w.harry.shape.eyes), k.fall_forward_box[row]);
        }
    }

    /// harry::update's order (update.rs:57-83). Control on: the claw's damage lands before his logic (hurt from behind,
    /// state 23, 5 points twice in map0_s00), so his logic plays state 23's knock in the same frame (the map's entry 3,
    /// standing for 211) and holds him; his play time counted, his move taken.
    /// Control off: the map's scripted state (56, the turn: the map's turn 952) and then its scripted move (his turn
    /// speed from that turn: 952 * 256 / 136). A frame that takes no time runs none.
    #[test]
    fn update_order() {
        let mut w = world(harry_data());
        w.harry.bones.fit(1);
        with_services(std::path::Path::new("/nonexistent"), |s| reset_state(&mut w, s));
        w.harry.health = 100 << 12;
        (w.harry.attack_received, w.harry.damage, w.harry.attacker) = (48, 5 << 12, -1);
        w.clock.delta_time_raw = 136;
        w.harry.previous_position = [1, 2, 3];
        with_services(Path::new("/nonexistent"), |s| crate::harry::update(&mut w, s));
        let h = &w.harry;
        assert_eq!((h.state, h.health, h.special, h.frozen), (23, 90 << 12, 3, true));
        assert_eq!(w.save.play_time, 136);
        assert_ne!(h.previous_position, [1, 2, 3]);

        let mut w = world(harry_data());
        w.harry.bones.fit(1);
        with_services(std::path::Path::new("/nonexistent"), |s| reset_state(&mut w, s));
        (w.harry.control_disabled, w.harry.state) = (true, 56);
        with_services(Path::new("/nonexistent"), |s| crate::harry::update(&mut w, s));
        assert_eq!((w.harry.script_turn, w.harry.rotation_speed[1]), (952, 1792));

        let mut w = world(harry_data());
        w.harry.bones.fit(1);
        w.clock.delta_time = 0;
        w.harry.health = 100 << 12;
        (w.harry.attack_received, w.harry.damage) = (48, 5 << 12);
        w.clock.delta_time_raw = 136;
        with_services(Path::new("/nonexistent"), |s| crate::harry::update(&mut w, s));
        assert_eq!((w.harry.state, w.harry.health, w.harry.attack_received, w.save.play_time), (0, 100 << 12, 48, 0));
    }
}
