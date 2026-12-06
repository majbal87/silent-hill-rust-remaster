// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's upper body with a weapon (translation actor/player/upper_states.rs:235-779, upper_body.rs:155-362; Version
//! 2's copies): raising the weapon (a gun locks onto the enemy found ahead; ours: not topped up silently), the
//! kick or stomp on an enemy on the floor, aiming (turning to and switching targets), lowering the weapon, the attack
//! (its animation by weapon and input, its hit window, sounds and ammo, the melee second tap) and the reload.
//!
//! The reload by hand is ours, not the game's (the owner's, Dec 3: "I want to trigger the reload manually"): the run
//! button pressed while he aims a gun standing starts the game's own reload (`start_reload`, the one an empty gun
//! starts when fired), when the gun is not full and has spare ammo; nothing of the reload itself is ours.
//!
//! The weapon's keyframe entry an attack reads is kept where the game keeps it: the same place as the map's special
//! animation Harry plays (`w.harry.special`; one byte in the game).
//!
//! The fixed numbers, and who decided them: the aiming animations (statuses 28-36), the picks' reaches and radii (in
//! the dark nearer), the keyframes of the taps' second-tap windows, the reload's keyframe 588, the turn speeds, the
//! sounds' loudness and the footstep loudness of each act: the game's.

use engine::Services;

use super::aim::{LEVEL, NONE as NO_AIM, closer_target, heading_to, pick_target, place_of};
use super::{FIRST_GUN, Harry, anim_info, flag, lower, set_state, state, upper, weapon};
use crate::combat::weapons::{attack, step_motor_sounds};
use crate::{World, maths};

/// The step from a weapon's tap to its hold and from a hold to a second tap.
const STEP: i32 = attack::STEP;

/// The motor weapons, the hunting rifle and the Hyper Blaster.
const CHAINSAW: i32 = attack::CHAINSAW;
const ROCK_DRILL: i32 = attack::ROCK_DRILL;
const HUNTING_RIFLE: i32 = attack::HUNTING_RIFLE;
const HYPER_BLASTER: i32 = attack::HYPER_BLASTER;

/// The status of an active animation.
const fn active(anim: i32) -> i32 {
    anim << 1 | 1
}

/// The status whose entry gives the motor weapons' aim without power (its end keyframe) and a gun's reload (its start
/// keyframe for the sound, its end).
const MOTOR_AIM_STATUS: u8 = 57;
const RELOAD_STATUS: u8 = 63;

/// The keyframe the reload ends on, aiming again.
const AIMED_KEYFRAME: i16 = 588;

/// The motor weapons' power when revved (60 seconds).
const GAS_FULL: i32 = 60 << 12;

/// The weapon attack Harry makes.
fn weapon_attack(w: &World) -> i32 {
    w.items.weapon.attack as i32
}

fn set_weapon_attack(w: &mut World, attack: i32) {
    w.items.weapon.attack = attack as i8;
}

/// The held weapon's keyframe entry `entry`'s first and last keyframes.
fn first_of(w: &World, entry: usize) -> i16 {
    w.combat.held.first_keyframe(entry)
}

fn last_of(w: &World, entry: usize) -> i16 {
    w.combat.held.last_keyframe(entry)
}

/// The weapon's keyframe entry the attack reads (kept in the special animation's place, one byte).
fn entry(h: &Harry) -> usize {
    h.special
}

fn set_entry(h: &mut Harry, entry: i32) {
    h.special = entry as u8 as usize;
}

/// The room is dark: targets are looked for nearer.
fn dark(w: &World) -> bool {
    w.environment.current.preset.flags & crate::environment::DARK != 0
}

/// His upper body's animation `anim` started at its state's first step.
fn start_upper(h: &mut Harry, anim: i32) {
    if h.upper.state_step == 0 {
        h.upper.anim.status = anim as u8;
        h.upper.state_step = h.upper.state_step.wrapping_add(1);
    }
}

fn restart_upper(h: &mut Harry) {
    h.upper.state_step = 0;
    h.upper.control_state = 0;
}

fn restart_lower(h: &mut Harry) {
    h.state_step = 0;
    h.control_state = 0;
}

fn bump_upper(h: &mut Harry) {
    h.upper.control_state = h.upper.control_state.wrapping_add(1);
}

/// Everything the controls asked dropped (the reload by hand's ask kept: ours, so one press of it is never lost to the
/// switch control's drop while he is locked on).
fn drop_controls(h: &mut Harry) {
    h.has_action_input = false;
    h.has_move_input = false;
    let reload = h.input.reload;
    h.input.release();
    h.input.reload = reload;
}

/// He faces where he aims.
fn face_ahead(h: &mut Harry) {
    h.angle_to_target = h.rotation[1];
}

/// His upper body's animation is `anim`, active, at `keyframe`.
fn at(h: &Harry, anim: i32, keyframe: i16) -> bool {
    h.upper.anim.status as i32 == active(anim) && h.upper.anim.keyframe == keyframe
}

/// The character the aim picks from where his attack comes from.
fn pick(w: &mut World, reach: i16, radius: i32, mode: i32) -> Option<i32> {
    let from = w.harry.aim.position;
    pick_target(w, from, reach, radius, mode)
}

/// The heading toward character `id`, a whole turn wrapped.
fn toward(w: &World, id: Option<i32>) -> i16 {
    place_of(w, id).map_or(0, |i| ((heading_to(w, i) + 4096) & 0xFFF) as i16)
}

/// A sound at Harry's place.
fn play(w: &mut World, s: &mut Services<'_>, sound: i32, loudness: i32) {
    let at = w.harry.position;
    crate::sound::requests::play_at(w, s, sound, at, loudness, 0);
}

/// An entry's start or end keyframe (0 with no entry).
fn start_keyframe(h: &Harry, status: u8) -> i16 {
    anim_info(h, status).map_or(0, |i| i.start_keyframe)
}

fn end_keyframe(h: &Harry, status: u8) -> i16 {
    anim_info(h, status).map_or(0, |i| i.end_keyframe)
}

/// His upper body's weapon states this frame (upper_states.rs:235-533). True when the attack ended this frame (his
/// upper body's sounds and aiming then wait for the next).
pub(super) fn states(w: &mut World, s: &mut Services<'_>) -> bool {
    let attack = weapon_attack(w);
    let delta_time = w.clock.delta_time;
    match w.harry.upper_state {
        upper::AIM => {
            w.harry.target = None;
            if attack == CHAINSAW || attack == ROCK_DRILL {
                if w.harry.gas_timer != 0 {
                    if w.combat.harry.phase <= 0 {
                        w.combat.harry.phase = 1;
                    }
                    start_upper(&mut w.harry, 34 << 1);
                } else {
                    let keyframe = end_keyframe(&w.harry, MOTOR_AIM_STATUS);
                    let a = &mut w.harry.upper.anim;
                    a.status = active(28) as u8;
                    a.keyframe = keyframe;
                    a.time = (keyframe as i32) << 12;
                }
            }
            let h = &mut w.harry;
            h.flags &= !flag::UNK_6;
            face_ahead(h);
            if attack >= FIRST_GUN {
                let status = h.upper.anim.status as i32;
                if status != active(28) && status != active(34) {
                    if h.input.attacking != 0 || h.input.shooting != 0 {
                        h.flags |= flag::UNK_11;
                    } else {
                        h.flags &= !flag::UNK_11;
                        start_upper(h, 34 << 1);
                    }
                } else {
                    h.flags &= !flag::UNK_11;
                }
            }
        }
        upper::AIM_TARGET_LOCK => aim_locked(w),
        upper::AIM_START => {
            face_ahead(&mut w.harry);
            let motor = attack == CHAINSAW || attack == ROCK_DRILL;
            if motor {
                let h = &mut w.harry;
                start_upper(h, if h.gas_timer != 0 { 33 << 1 } else { 28 << 1 });
                let aiming = h.upper.anim.status as i32 == active(28);
                let keyframe = h.upper.anim.keyframe as i32;
                let first = first_of(w, 0) as i32;
                let revved = attack == CHAINSAW && aiming && keyframe >= first + 5 || attack == ROCK_DRILL && aiming && keyframe >= first + 9;
                if revved && w.harry.flags & flag::UNK_2 == 0 {
                    w.harry.gas_timer = GAS_FULL;
                    step_motor_sounds(w, Some(&mut *s), attack, 0);
                    w.harry.step_loudness = 0x40;
                    w.harry.flags |= flag::UNK_2;
                }
            } else if attack == HUNTING_RIFLE {
                start_upper(&mut w.harry, 29 << 1);
            } else {
                start_upper(&mut w.harry, 28 << 1);
            }
            let keyframe = w.harry.upper.anim.keyframe;
            let (last_0, last_1, last_5) = (last_of(w, 0), last_of(w, 1), last_of(w, 5));
            if motor {
                if keyframe == last_0 || keyframe == last_5 {
                    if keyframe == last_0 {
                        step_motor_sounds(w, Some(&mut *s), attack, 1);
                    }
                    let h = &mut w.harry;
                    h.upper_state = upper::AIM;
                    restart_upper(h);
                    h.flags &= !flag::UNK_2;
                    if h.gas_timer != 0 {
                        w.combat.harry.phase = 1;
                    }
                }
            } else if keyframe == last_0 || keyframe == last_1 {
                w.harry.upper_state = upper::AIM;
            }
        }
        upper::AIM_START_TARGET_LOCK | upper::AIM_TARGET_LOCK_SWITCH => locking(w, delta_time),
        upper::AIM_STOP => {
            let info = w.combat.held.info;
            let h = &mut w.harry;
            set_entry(h, (info.entries & 0xF) as i32);
            start_upper(h, info.anim_stop_aiming as i32);
            let e = entry(h);
            let keyframe = h.upper.anim.keyframe;
            let running = matches!(h.lower_state, lower::RUN_FORWARD | lower::RUN_RIGHT | lower::RUN_LEFT);
            if keyframe == first_of(w, e) || running && keyframe <= last_of(w, e) {
                let h = &mut w.harry;
                h.upper_state = match h.lower_state {
                    lower::RUN_FORWARD => upper::RUN_FORWARD,
                    lower::RUN_RIGHT => upper::RUN_RIGHT,
                    // (the aiming run left, not the run left, as in the game: running left ends in none)
                    lower::AIM_RUN_LEFT => upper::RUN_LEFT,
                    _ => upper::NONE,
                };
                restart_upper(h);
                if h.lower_state == lower::NONE {
                    restart_lower(h);
                }
                h.target = None;
            }
            face_ahead(&mut w.harry);
        }
        upper::ATTACK => {
            if attack_animation(w, s) {
                return true;
            }
        }
        upper::RELOAD => {
            let info = w.combat.held.info;
            start_upper(&mut w.harry, 31 << 1);
            let h = &w.harry;
            let sound_at = start_keyframe(h, RELOAD_STATUS) as i32 + info.reload_keyframe as i32;
            if sound_at <= h.upper.anim.keyframe as i32 && h.flags & flag::UNK_2 == 0 {
                play(w, s, info.reload_sound as i32, 128);
                w.harry.step_loudness = 0x20;
                w.harry.flags |= flag::UNK_2;
            }
            let h = &mut w.harry;
            if h.upper.anim.keyframe == end_keyframe(h, RELOAD_STATUS) {
                h.aim.picked = None;
                h.upper_state = upper::AIM;
                h.target = None;
                h.state = state::NONE;
                h.flags &= !flag::UNK_2;
                h.upper.anim.status = active(28) as u8;
                h.upper.anim.keyframe = AIMED_KEYFRAME;
                h.upper.anim.time = (AIMED_KEYFRAME as i32) << 12;
                if h.lower_state == lower::RELOAD {
                    h.lower_state = lower::AIM;
                }
                if w.items.weapon.spare != 0 {
                    weapon::reload(w);
                    weapon::write_ammo(w);
                }
            }
        }
        _ => {}
    }
    false
}

/// Aiming locked onto a target (upper_states.rs:265-333): the aim held longer; the turn buttons, once the lock's
/// animation is up, switch to the next target that way (none: back to aiming free); else the target followed (looked
/// for again when it or he moved), lost when no longer found.
fn aim_locked(w: &mut World) {
    let h = &mut w.harry;
    h.aim.time = h.aim.time.wrapping_add(w.clock.delta_time);
    h.flags &= !flag::UNK_6;
    let mut way = if h.input.turn_right != 0 { 1 } else { (h.input.turn_left != 0) as i32 * 2 };
    let h = &w.harry;
    let up = at(h, 29, last_of(w, 1)) || at(h, 30, last_of(w, 2)) || at(h, 32, last_of(w, 4));
    let h = &mut w.harry;
    if !up {
        way = 0;
        h.aim.still_frames = h.aim.still_frames.wrapping_add(1);
    } else {
        h.aim.still_frames = 0;
    }
    if way != 0 {
        h.flags &= !flag::UNK_9;
        h.aim.flex_toward = h.flex_x as i32;
        let picked = if !dark(w) { pick(w, 2730, 40960, way) } else { pick(w, 1365, 12288, way) };
        let h = &mut w.harry;
        h.aim.picked = picked;
        if picked.is_none() {
            h.flags &= !flag::UNK_12;
            h.state_step = 0;
            h.aim.tilt = LEVEL;
            h.upper_state = upper::AIM;
            h.input.shooting = 0;
            h.state = state::NONE;
            h.input.attacking = 0;
            restart_upper(h);
            if h.lower_state == lower::ATTACK {
                h.lower_state = lower::AIM;
                restart_lower(h);
            }
        } else {
            h.upper_state = upper::AIM_TARGET_LOCK_SWITCH;
            h.flags |= flag::UNK_12;
            restart_upper(h);
        }
        h.target = picked;
    } else {
        let target = w.harry.target;
        let target_position = place_of(w, target).map(|i| w.chars.list[i].position);
        let enemy = if w.harry.upper.control_state != 0 {
            let h = &w.harry;
            let moved = target_position != Some(h.aim.target_position) || h.previous_position != h.position;
            if moved {
                let enemy = if !dark(w) { pick(w, 568, 40960, 0) } else { pick(w, 284, 12288, 0) };
                w.harry.aim.target_position = target_position.unwrap_or(w.harry.aim.target_position);
                enemy
            } else {
                target
            }
        } else {
            w.harry.aim.target_position = target_position.unwrap_or(w.harry.aim.target_position);
            target
        };
        if enemy == w.harry.target && enemy.is_some() {
            w.harry.angle_to_target = toward(w, enemy);
        } else {
            let h = &mut w.harry;
            h.flags &= !flag::UNK_12;
            h.state_step = 0;
            h.aim.tilt = LEVEL;
            h.target = None;
            h.state = state::NONE;
            h.upper_state = upper::AIM;
            restart_upper(h);
        }
    }
    if w.harry.upper.control_state == 0 {
        bump_upper(&mut w.harry);
    }
}

/// Locking onto a target, from raising the weapon or switching (upper_states.rs:368-466): a raise looks for one; the
/// lock's animation; none: aiming free. He turns toward it (by himself, or with the auto aim his aim turns); turned,
/// the attack asked starts when the lock's animation ends, else the lock holds.
fn locking(w: &mut World, delta_time: i32) {
    let starting = w.harry.upper_state == upper::AIM_START_TARGET_LOCK;
    if starting {
        let picked = if w.options.auto_aim {
            let radius = if dark(w) { 12288 } else { 40960 };
            pick(w, 568, radius, 0)
        } else if !dark(w) {
            pick(w, 12288, 28672, 4)
        } else {
            pick(w, 3686, 8601, 4)
        };
        w.harry.aim.picked = picked;
        w.harry.target = picked;
    }
    let weapon_control = w.options.weapon_control;
    let h = &mut w.harry;
    set_entry(h, 1);
    h.aim.still_frames = h.aim.still_frames.wrapping_add(1);
    if weapon_control == 0 {
        drop_controls(h);
    }
    bump_upper(h);
    start_upper(h, if starting { 32 << 1 } else { 29 << 1 });
    if h.target.is_none() {
        h.aim.tilt = LEVEL;
        h.upper_state = upper::AIM;
        h.state = state::NONE;
        h.flags &= !flag::UNK_12;
        restart_upper(h);
        return;
    }
    let last_4 = last_of(w, 4);
    let locked = |h: &mut Harry| {
        if starting {
            h.flags &= !flag::UNK_8;
        } else {
            h.flags |= flag::UNK_8;
        }
        if h.flags & flag::UNK_9 != 0 {
            if h.upper.anim.keyframe == last_4 {
                h.upper_state = upper::ATTACK;
                if h.lower_state == lower::AIM {
                    h.lower_state = lower::ATTACK;
                    restart_lower(h);
                }
                h.flags &= !flag::UNK_9;
                restart_upper(h);
            }
        } else if h.upper.anim.keyframe == last_4 {
            h.upper_state = upper::AIM_TARGET_LOCK;
            restart_upper(h);
        }
    };
    let target = w.harry.target;
    let toward = toward(w, target) as i32;
    let last_entry = last_of(w, entry(&w.harry));
    let h = &mut w.harry;
    if !w.options.auto_aim {
        let status = h.upper.anim.status as i32;
        if (status == active(29) || status == active(32)) && h.upper.anim.keyframe == last_entry {
            h.rotation[1] = toward as i16;
        }
        let turn = maths::shortest_turn(h.rotation[1] as i32, toward);
        h.turn = (h.upper.control_state as i32 * 3 + 12).wrapping_mul(delta_time).clamp(0, 0xFFF);
        if turn.abs() >= 128 {
            if turn < 0 {
                h.turn = h.turn.wrapping_neg();
            }
        } else {
            h.rotation[1] = toward as i16;
            h.turn = 0;
            h.angle_to_target = toward as i16;
            locked(h);
        }
        face_ahead(h);
        return;
    }
    let turn = maths::shortest_turn(h.rotation[1] as i32, toward).clamp(-384, 384) as i16;
    let speed = (delta_time.wrapping_mul(15) as i16).clamp(0, 0xFFF);
    let aim_turn = maths::shortest_turn(h.angle_to_target as i32, toward);
    if aim_turn.abs() > 128 {
        let speed = if aim_turn < 0 { speed.wrapping_neg() } else { speed };
        h.angle_to_target = ((h.angle_to_target as i32 + (speed as i32 >> 4) + 4096) & 4095) as i16;
    } else {
        h.angle_to_target = h.rotation[1].wrapping_add(turn);
        locked(h);
    }
}

/// The attack (upper_states.rs:540-779): its animation and hit window chosen when it starts (by the weapon, a melee
/// hold, the rock drill's way), turning to the target, the hit window's attack, sound and ammo (an empty gun clicks and
/// skips back), its end back to aiming, the melee second tap. True when it ends this frame.
fn attack_animation(w: &mut World, s: &mut Services<'_>) -> bool {
    let first_attack = weapon_attack(w) as u8;
    // The keyframes of a tap where a second tap makes a multi-tap.
    let (tap_end, tap_start) = match weapon_attack(w) {
        0 => (619, 613),
        5 => (630, 624),
        2 => (568, 568),
        7 => (625, 618),
        1 | 4 => (648, 642),
        6 => (619, 612),
        _ => (0, 0),
    };
    let delta_time = w.clock.delta_time;
    let weapon_control = w.options.weapon_control;
    let info = w.combat.held.info;
    let mode = (info.entries >> 4) as i32;
    let hold_anim = info.anim_attack_hold as i32;
    let h = &mut w.harry;
    if h.state == state::COMBAT {
        h.aim.time = h.aim.time.wrapping_add(delta_time);
        if weapon_control == 0 {
            drop_controls(h);
        }
    }
    if h.upper.control_state == 0 {
        h.aim.input_kind = 0;
        h.aim.multi_tap = false;
        h.flags &= !flag::SHOOTING;
        h.flags &= !flag::UNK_6;
        let attack = weapon_attack(w);
        let h = &w.harry;
        let (kind, anim, entry) = if attack >= FIRST_GUN {
            (0, hold_anim, mode)
        } else if h.input.attacking != 0 && attack != ROCK_DRILL {
            (1, hold_anim - 4, mode - 2)
        } else if attack != ROCK_DRILL || h.aim.way == 0 {
            (0, hold_anim, mode)
        } else if h.aim.way == -1 {
            (0, hold_anim + 4, mode + 2)
        } else {
            (0, hold_anim + 2, mode + 1)
        };
        let h = &mut w.harry;
        h.aim.input_kind = kind;
        h.aim.animation = anim;
        set_entry(h, entry);
        bump_upper(h);
        if attack < FIRST_GUN {
            set_weapon_attack(w, attack % STEP);
        }
        let attack = weapon_attack(w) + w.harry.aim.input_kind * STEP;
        set_weapon_attack(w, attack);
        set_window(w);
    }
    let attack = weapon_attack(w);
    if w.harry.target.is_some() && attack >= FIRST_GUN {
        let enemy = if !w.options.auto_aim {
            let radius = if dark(w) { 12288 } else { 40960 };
            let enemy = pick(w, 568, radius, 0);
            let from = w.harry.aim.position;
            if let Some((target, tilt, heading)) = closer_target(w, from, enemy, 227) {
                let aim = &mut w.harry.aim;
                aim.picked = Some(target);
                aim.held_tilt = tilt;
                aim.held_heading = heading;
            }
            enemy
        } else {
            w.harry.target
        };
        if enemy.is_none() && enemy == w.harry.aim.picked {
            w.harry.aim.held_heading = NO_AIM;
            w.harry.aim.held_tilt = NO_AIM;
        }
        w.harry.angle_to_target = if enemy == w.harry.target { toward(w, enemy) } else { w.harry.rotation[1] };
        start_upper(&mut w.harry, 30 << 1);
    } else {
        if w.harry.target.is_some() && !w.options.auto_aim {
            let reach = if dark(w) { 4096 } else { 12288 };
            let enemy = pick(w, reach as i16, reach, 5);
            if enemy == w.harry.target {
                let toward = toward(w, enemy);
                let h = &mut w.harry;
                let turn = maths::shortest_turn(h.rotation[1] as i32, toward as i32);
                h.turn = delta_time.wrapping_mul(15);
                if turn.abs() >= 0x80 {
                    if turn < 0 {
                        h.turn = h.turn.wrapping_neg();
                    }
                } else {
                    h.rotation[1] = toward;
                    h.angle_to_target = h.rotation[1];
                    h.turn = 0;
                }
            }
        } else {
            let h = &mut w.harry;
            h.aim.tilt = LEVEL;
            h.angle_to_target = h.rotation[1];
        }
        let h = &mut w.harry;
        let anim = info.anim_attack as i32;
        let anim = if attack >= FIRST_GUN {
            if h.flags & flag::UNK_11 != 0 { anim - 12 } else { anim }
        } else if h.input.attacking != 0 && attack != ROCK_DRILL {
            anim - 4
        } else if attack != ROCK_DRILL || h.aim.way == 0 {
            anim
        } else if h.aim.way == -1 {
            anim + 4
        } else {
            anim + 2
        };
        start_upper(h, anim);
    }
    // The hit window: the attack, its sound, the ammo.
    let h = &w.harry;
    let keyframe = h.upper.anim.keyframe as i32;
    let in_window = keyframe >= h.aim.window_start && h.aim.window_end >= keyframe;
    if attack < FIRST_GUN {
        let kind = attack % STEP;
        if kind != CHAINSAW && kind != ROCK_DRILL {
            if in_window {
                if h.flags & flag::UNK_2 == 0 {
                    w.combat.harry.phase = 1;
                    play(w, s, info.attack_sound as i32, 128);
                    w.harry.step_loudness = 0x40;
                    w.harry.flags |= flag::UNK_2;
                }
            } else if h.aim.window_end < keyframe {
                w.harry.flags &= !flag::UNK_2;
            }
        } else if h.gas_timer == 0 {
            if in_window && h.flags & flag::UNK_2 == 0 {
                w.combat.harry.phase = 1;
                w.harry.flags |= flag::UNK_2;
            }
        } else {
            if w.combat.harry.phase <= 0 {
                w.combat.harry.phase = 1;
            }
            w.harry.step_loudness = 0x40;
        }
    } else if in_window && h.flags & flag::SHOOTING == 0 {
        w.harry.flags |= flag::SHOOTING;
        if w.items.weapon.loaded != 0 {
            w.combat.harry.phase = 1;
            if attack != HYPER_BLASTER {
                let weapon = &mut w.items.weapon;
                weapon.loaded = weapon.loaded.wrapping_sub(1);
                if let Some(slot) = usize::try_from(weapon.slot).ok().and_then(|i| w.save.items.get_mut(i)) {
                    slot.count = slot.count.wrapping_sub(1);
                }
                play(w, s, info.attack_sound as i32, 128);
            } else {
                play(w, s, info.attack_sound as i32, 48);
            }
            w.harry.step_loudness = 200;
        } else {
            play(w, s, info.empty_sound as i32, 128);
            w.harry.step_loudness = 32;
            let back = last_of(w, entry(&w.harry)) as i32 - 3;
            let h = &mut w.harry;
            h.upper.anim.keyframe = back as i16;
            h.upper.anim.time = back << 12;
            if h.lower_state == lower::AIM {
                h.anim.keyframe = back as i16;
                h.anim.time = back << 12;
            }
        }
    }
    // The attack's end: back to aiming (still locked on, or not).
    let back_to_aiming = |h: &mut Harry, release_lower: bool| {
        if h.flags & flag::UNK_0 != 0 {
            h.state = state::COMBAT;
            h.upper_state = upper::AIM_TARGET_LOCK;
            if h.lower_state == lower::ATTACK {
                h.lower_state = lower::AIM;
            }
        } else {
            h.state = state::NONE;
            h.upper_state = upper::AIM;
            restart_upper(h);
            if h.lower_state == lower::ATTACK {
                h.lower_state = lower::AIM;
                h.flags &= !flag::UNK_10;
                if release_lower {
                    restart_lower(h);
                }
            }
        }
    };
    let attack = weapon_attack(w);
    let last_entry = last_of(w, entry(&w.harry));
    let last_0 = last_of(w, 0);
    let h = &mut w.harry;
    let status = h.upper.anim.status as i32;
    let ended = h.upper.anim.keyframe == last_entry;
    if attack < FIRST_GUN {
        if matches!(status, 59 | 61 | 63) && ended {
            h.upper.anim.status = active(28) as u8;
            h.upper.anim.keyframe = last_0;
            h.upper.anim.time = (last_0 as i32) << 12;
            back_to_aiming(h, false);
            h.aim.time = 0;
            h.flags &= !flag::UNK_2;
            h.flags &= !flag::SHOOTING;
            set_weapon_attack(w, attack % STEP);
            return true;
        }
    } else if (status == active(30) || status == active(36)) && ended {
        back_to_aiming(h, true);
        h.aim.held_heading = NO_AIM;
        h.aim.held_tilt = NO_AIM;
        h.aim.time = 0;
        h.flags &= !flag::SHOOTING;
        return true;
    }
    h.flags |= flag::UNK_6;
    // The melee second tap: a second press late in a tap.
    let keyframe = h.upper.anim.keyframe as i32;
    if attack < FIRST_GUN
        && h.aim.input_kind == 0
        && attack != ROCK_DRILL
        && keyframe >= tap_start
        && keyframe < tap_end
        && status == active(31)
        && (h.input.attacking != 0 || h.input.shooting != 0)
    {
        h.aim.multi_tap = true;
    }
    if h.aim.multi_tap && status == active(31) && keyframe >= tap_end {
        h.upper.state_step = 0;
        if h.lower_state == lower::ATTACK {
            h.state_step = 0;
        }
        h.aim.animation = hold_anim - 2;
        set_entry(h, mode - 1);
        h.aim.input_kind = 2;
        set_weapon_attack(w, first_attack as i32 % STEP + 2 * STEP);
        start_upper(&mut w.harry, info.anim_attack as i32 - 2);
        set_window(w);
        let h = &mut w.harry;
        h.aim.multi_tap = false;
        h.flags &= !flag::UNK_2;
    }
    false
}

/// The attack's hit window from its animation's first keyframe: the attack kind's start and length on.
fn set_window(w: &mut World) {
    let attack = weapon_attack(w);
    let kind = usize::try_from(attack).ok().and_then(|a| w.data.tables3d.attack_kinds.get(a));
    let (hit_start, hit_length) = kind.map_or((0, 0), |k| (k.hit_start as i32, k.hit_length as i32));
    let h = &mut w.harry;
    let start = start_keyframe(h, h.aim.animation as u8) as i32;
    h.aim.window_start = start + hit_start;
    h.aim.window_end = start + hit_start + hit_length;
}

/// Aiming and attacking after his upper body's state (upper_body.rs:155-300): raising the weapon (a gun locks onto
/// the enemy found ahead, its ammo written back to the inventory; ours: not topped up silently), the kick or stomp on
/// an enemy on the floor, and while aiming, lowering the weapon or starting an attack once the aim reaches its attack
/// keyframe (a gun locks onto or switches to the target found; an empty gun reloads).
pub(super) fn aim_and_attack(w: &mut World) {
    let attack = weapon_attack(w);
    let free = [upper::NONE, upper::WALK_FORWARD, 4, 5, 8, upper::TURN_RIGHT, upper::TURN_LEFT];
    // Raising the weapon.
    let h = &w.harry;
    if free.contains(&h.upper_state) && !h.walk_run_change && (h.input.aiming != 0 && attack >= 0 || h.aiming != 0) {
        w.harry.aiming = 1;
        let picked = if attack < FIRST_GUN {
            None
        } else if w.options.auto_aim {
            let radius = if dark(w) { 12288 } else { 40960 };
            pick(w, 568, radius, 0)
        } else if !dark(w) {
            pick(w, 12288, 28672, 4)
        } else {
            pick(w, 3686, 8601, 4)
        };
        let h = &mut w.harry;
        h.aim.picked = picked;
        h.target = picked;
        if h.target.is_none() {
            h.upper_state = upper::AIM_START;
            h.aim.tilt = LEVEL;
        } else {
            h.state = state::COMBAT;
            h.upper_state = upper::AIM_START_TARGET_LOCK;
        }
        if h.lower_state == lower::NONE {
            h.lower_state = lower::AIM;
            restart_lower(h);
        } else if h.lower_state < lower::AIM {
            h.lower_state += lower::AIM;
        }
        restart_upper(h);
        h.aim.still_frames = 0;
        // The game tops a gun up silently from its spare ammo as it is raised (upper_body.rs:212-219); ours leaves that
        // out (the owner, Dec 3: "I think it shouldn't reload silently"): the gun keeps what it holds, refilled only by
        // the game's own animated reload (an empty gun fired, or the reload by hand).
        if attack >= FIRST_GUN {
            weapon::write_ammo(w);
        }
    }
    // The kick or stomp on an enemy on the floor.
    let h = &w.harry;
    if (free.contains(&h.upper_state) || h.upper_state == upper::AIM) && super::aim::enemy_in_kick_reach(w) {
        let h = &mut w.harry;
        if h.input.attacking != 0 {
            set_state(h, state::STOMP_ENEMY);
            return;
        }
        if h.input.shooting != 0 {
            set_state(h, state::KICK_ENEMY);
            return;
        }
    }
    let h = &mut w.harry;
    if !matches!(h.upper_state, upper::AIM | upper::AIM_TARGET_LOCK) {
        return;
    }
    // Lowering the weapon: the aim button let go (held control) or pressed again.
    let held_control = w.options.weapon_control != 0;
    if held_control && h.input.aiming == 0 || !held_control && h.input.aiming != 0 {
        h.aim.flex_toward = 0;
        h.upper_state = upper::AIM_STOP;
        h.target = None;
        h.flags &= !flag::UNK_0;
        h.state = state::NONE;
        h.aiming = 0;
        h.flags &= !flag::UNK_9;
        if h.lower_state == lower::AIM || h.lower_state == lower::ATTACK {
            h.lower_state = lower::NONE;
            restart_lower(h);
            restart_upper(h);
            return;
        }
        if h.lower_state >= lower::AIM_WALK_FORWARD {
            h.lower_state -= lower::AIM;
        }
        restart_upper(h);
        return;
    }
    let wants = h.input.attacking != 0 || h.input.shooting != 0;
    if !wants || h.lower_state == lower::AIM_QUICK_TURN_RIGHT || h.lower_state == lower::AIM_QUICK_TURN_LEFT {
        h.flags &= !flag::UNK_9;
        if !wants {
            reload_by_hand(w, attack);
        }
        return;
    }
    if !at_attack_keyframe(w, attack) {
        return;
    }
    w.harry.flags &= !flag::UNK_0;
    if attack < FIRST_GUN {
        let picked = if !dark(w) { pick(w, 12288, 12288, 5) } else { pick(w, 4096, 4096, 5) };
        w.harry.aim.picked = picked;
        w.harry.target = picked;
    } else {
        w.harry.aim.picked = if !dark(w) { pick(w, 28672, 28672, 5) } else { pick(w, 8601, 8601, 5) };
    }
    let h = &mut w.harry;
    let attack_lower = |h: &mut Harry| {
        if h.lower_state == lower::AIM {
            h.lower_state = lower::ATTACK;
            restart_lower(h);
        }
    };
    let mut no_target = h.aim.picked.is_none();
    if !no_target {
        if attack >= FIRST_GUN {
            h.state = state::COMBAT;
            h.flags |= flag::UNK_0 | flag::UNK_9;
            if h.target != h.aim.picked {
                h.upper_state = upper::AIM_TARGET_LOCK_SWITCH;
            } else {
                h.upper_state = upper::ATTACK;
                attack_lower(h);
            }
            h.target = h.aim.picked;
        } else {
            h.upper_state = upper::ATTACK;
            attack_lower(h);
            // (on to the case of no target, as in the game)
            no_target = true;
        }
    }
    if no_target {
        h.aim.tilt = LEVEL;
        h.upper_state = upper::ATTACK;
        h.flags &= !flag::UNK_9;
        attack_lower(h);
    }
    if attack >= FIRST_GUN {
        let gun_equipped = crate::items::group(w.save.equipped_weapon) == crate::items::GUNS;
        let weapon = w.items.weapon;
        let h = &mut w.harry;
        if weapon.loaded == 0 && gun_equipped && weapon.spare != 0 {
            start_reload(h);
        }
    } else {
        h.upper_state = upper::ATTACK;
        if h.lower_state == lower::AIM || matches!(attack % STEP, 1 | 4 | 2 | 6) {
            h.lower_state = lower::ATTACK;
            restart_lower(h);
        }
    }
    restart_upper(&mut w.harry);
}

/// The gun's reload begun (upper_body.rs:325-330): his upper body reloads, and his lower body too while it aims or
/// attacks (else it goes on moving).
fn start_reload(h: &mut Harry) {
    h.upper_state = upper::RELOAD;
    h.flags &= !flag::UNK_9;
    if h.lower_state == lower::AIM || h.lower_state == lower::ATTACK {
        h.lower_state = lower::RELOAD;
        restart_lower(h);
    }
}

/// The reload by hand (ours; the ask: `control::Input::reload`), while he aims and no shot is asked: with a gun
/// equipped that is not full and has spare ammo, Harry standing (aiming or just after a shot), the game's own reload
/// starts once the aim is up, where the game starts it for an empty gun (until then the ask waits, the button held or
/// let go).
/// A full gun, no spare ammo, another weapon, or Harry moving: the ask is dropped and nothing happens, as before.
fn reload_by_hand(w: &mut World, attack: i32) {
    if w.harry.input.reload == 0 {
        return;
    }
    let weapon = w.items.weapon;
    let gun_equipped = crate::items::group(w.save.equipped_weapon) == crate::items::GUNS;
    let magazine = crate::items::inventory::magazine(&w.data.magazines, weapon.attack as u8);
    let room = attack >= FIRST_GUN && gun_equipped && weapon.spare != 0 && weapon.loaded < magazine;
    let standing = matches!(w.harry.lower_state, lower::AIM | lower::ATTACK);
    if !room || !standing {
        w.harry.input.reload = 0;
        return;
    }
    if !at_attack_keyframe(w, attack) {
        return;
    }
    let h = &mut w.harry;
    h.input.reload = 0;
    start_reload(h);
    restart_upper(h);
}

/// Whether the aiming animation his upper body plays is at a keyframe where an attack may start (upper_body.rs:
/// 340-362): the aim's and the lock's last keyframes; the motor weapons also during their revving keyframes (34);
/// guns also at 32's, 36's and 34's first.
fn at_attack_keyframe(w: &World, attack: i32) -> bool {
    let h = &w.harry;
    let (status, keyframe) = (h.upper.anim.status as i32, h.upper.anim.keyframe);
    let at = |anim: i32, k: i16| status == active(anim) && keyframe == k;
    let common = at(28, last_of(w, 0)) || at(29, last_of(w, 1));
    let later = at(30, last_of(w, 2)) || at(31, last_of(w, 3));
    if attack < FIRST_GUN {
        if attack == CHAINSAW || attack == ROCK_DRILL {
            let revving = status == active(34) && keyframe >= first_of(w, 6) && last_of(w, 6) >= keyframe;
            common || revving || later || at(33, last_of(w, 5))
        } else {
            common || later
        }
    } else {
        common || later || at(32, last_of(w, 4)) || at(36, last_of(w, 8)) || at(34, first_of(w, 6))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::anim::{AnimInfo, Duration, Playback};
    use crate::chars::testing::{data, with_services, world};
    use crate::records::tables3d::{AttackKeyframes, AttackKind, WeaponInfo};
    use crate::saves::ItemSlot;

    /// The handgun held (attack 32) with 3 loaded and 20 bullets in the inventory (slots 0 and 1): its aims' last
    /// keyframes 600 + the entry, its first 590 + the entry; its attack kind's window two keyframes on for three; its
    /// statuses 56-75 starting at keyframe 610; its sounds 10 (the shot), 11 (the reload), 12 (empty); its held
    /// attack's animation 60, its attack's 62, its entries 4 and 0.
    fn gun_world() -> World {
        let mut d = data();
        d.magazines = crate::items::testing::magazines();
        d.tables3d.attack_kinds = vec![AttackKind::default(); 70];
        (d.tables3d.attack_kinds[32].hit_start, d.tables3d.attack_kinds[32].hit_length) = (2, 3);
        let mut w = world(d);
        w.items.weapon = crate::items::Weapon { attack: 32, loaded: 3, spare: 20, slot: 0 };
        w.save.items = vec![ItemSlot::default(); 40];
        w.save.items[0] = ItemSlot { item: 160, count: 3, ..Default::default() };
        w.save.items[1] = ItemSlot { item: 192, count: 20, ..Default::default() };
        w.save.equipped_weapon = 160;
        w.combat.held.info = WeaponInfo {
            attack_sound: 10,
            reload_sound: 11,
            empty_sound: 12,
            anim_stop_aiming: 54,
            anim_attack: 62,
            anim_attack_hold: 60,
            reload_keyframe: 0,
            entries: 0x40,
        };
        w.combat.held.keyframes = (0..10).map(|i| AttackKeyframes { first: 590 + i, last: 600 + i, ..Default::default() }).collect();
        let info = AnimInfo { playback: Playback::Once, status: 0, link_status: 0, duration: Duration::Constant(0), start_keyframe: 610, end_keyframe: 640 };
        w.harry.anims.weapon = vec![Some(info); 20];
        w.harry.health = 100 << 12;
        w.sound.requests.recording = true;
        w
    }

    /// Raising the handgun with no enemy about: aiming free from the start of the aim, his lower body aiming, his tilt
    /// level; the gun not topped up (ours: no silent reload), both counts as they were.
    #[test]
    fn raising_a_gun() {
        let mut w = gun_world();
        w.harry.input.aiming = 1;
        aim_and_attack(&mut w);
        let h = &w.harry;
        assert_eq!((h.upper_state, h.lower_state, h.aiming, h.aim.tilt, h.target), (upper::AIM_START, lower::AIM, 1, LEVEL, None));
        assert_eq!((w.items.weapon.loaded, w.items.weapon.spare), (3, 20));
        assert_eq!((w.save.items[0].count, w.save.items[1].count), (3, 20));
    }

    /// The aim's start ends at its entry's last keyframe: aiming.
    #[test]
    fn the_aim_comes_up() {
        let mut w = gun_world();
        w.harry.upper_state = upper::AIM_START;
        with_services(Path::new("/nonexistent"), |s| {
            states(&mut w, s);
            assert_eq!((w.harry.upper_state, w.harry.upper.anim.status), (upper::AIM_START, 28 << 1));
            w.harry.upper.anim.keyframe = 600;
            states(&mut w, s);
        });
        assert_eq!(w.harry.upper_state, upper::AIM);
    }

    /// A shot asked at the aim's attack keyframe: the attack; its first frame chooses the held attack's animation and
    /// window (612-615); in the window the gun fires once (one round off the gun and its slot, the shot's sound), and
    /// at the entry's last keyframe the attack ends back to aiming.
    #[test]
    fn a_shot() {
        let mut w = gun_world();
        (w.harry.upper_state, w.harry.lower_state) = (upper::AIM, lower::AIM);
        (w.harry.upper.anim.status, w.harry.upper.anim.keyframe) = (active(28) as u8, 600);
        w.harry.input.shooting = 1;
        aim_and_attack(&mut w);
        assert_eq!((w.harry.upper_state, w.harry.lower_state), (upper::ATTACK, lower::ATTACK));
        with_services(Path::new("/nonexistent"), |s| {
            states(&mut w, s);
            let h = &w.harry;
            assert_eq!((h.aim.animation, h.special, h.aim.window_start, h.aim.window_end), (60, 4, 612, 615));
            assert_eq!(w.items.weapon.loaded, 3, "not in the window yet");
            w.harry.upper.anim.keyframe = 613;
            states(&mut w, s);
            assert_eq!((w.items.weapon.loaded, w.save.items[0].count, w.combat.harry.phase), (2, 2, 1));
            assert_eq!(w.sound.requests.played, [10]);
            states(&mut w, s);
            assert_eq!(w.items.weapon.loaded, 2, "once a window");
            (w.harry.upper.anim.status, w.harry.upper.anim.keyframe) = (active(30) as u8, 604);
            assert!(states(&mut w, s), "the attack ends");
        });
        let h = &w.harry;
        assert_eq!((h.upper_state, h.lower_state, h.state), (upper::AIM, lower::AIM, state::NONE));
        assert_eq!((h.aim.held_heading, h.aim.held_tilt), (NO_AIM, NO_AIM));
    }

    /// An empty gun at its window clicks and skips back three keyframes before its entry's last.
    #[test]
    fn an_empty_gun_clicks() {
        let mut w = gun_world();
        w.items.weapon.loaded = 0;
        (w.harry.upper_state, w.harry.upper.control_state, w.harry.special) = (upper::ATTACK, 1, 4);
        (w.harry.aim.window_start, w.harry.aim.window_end, w.harry.upper.anim.keyframe) = (612, 615, 613);
        with_services(Path::new("/nonexistent"), |s| states(&mut w, s));
        assert_eq!((w.sound.requests.played.as_slice(), w.harry.upper.anim.keyframe, w.combat.harry.phase), (&[12][..], 601, 0));
    }

    /// An empty gun asked to shoot with bullets left reloads, both bodies; the reload's end tops it up.
    #[test]
    fn an_empty_gun_reloads() {
        let mut w = gun_world();
        w.items.weapon.loaded = 0;
        w.save.items[0].count = 0;
        (w.harry.upper_state, w.harry.lower_state) = (upper::AIM, lower::AIM);
        (w.harry.upper.anim.status, w.harry.upper.anim.keyframe) = (active(28) as u8, 600);
        w.harry.input.shooting = 1;
        aim_and_attack(&mut w);
        assert_eq!((w.harry.upper_state, w.harry.lower_state), (upper::RELOAD, lower::RELOAD));
        // The reload's entry (status 63) ends at 640 (its sound from 610).
        w.harry.upper.anim.keyframe = 640;
        with_services(Path::new("/nonexistent"), |s| states(&mut w, s));
        assert_eq!((w.harry.upper_state, w.harry.lower_state, w.harry.upper.anim.keyframe), (upper::AIM, lower::AIM, 588));
        assert_eq!((w.items.weapon.loaded, w.items.weapon.spare, w.save.items[1].count), (15, 5, 5));
        assert_eq!(w.sound.requests.played, [11]);
    }

    /// The run button pressed while he aims the handgun standing (3 of its 15 loaded): the game's own reload, both
    /// bodies, as an empty gun's (`an_empty_gun_reloads`); its end tops the gun up from the bullets with the reload's
    /// sound; the ask is used once.
    #[test]
    fn a_press_reloads_a_gun_not_full() {
        let mut w = gun_world();
        (w.harry.upper_state, w.harry.lower_state) = (upper::AIM, lower::AIM);
        (w.harry.upper.anim.status, w.harry.upper.anim.keyframe) = (active(28) as u8, 600);
        w.harry.input.reload = 1;
        aim_and_attack(&mut w);
        assert_eq!((w.harry.upper_state, w.harry.lower_state, w.harry.input.reload), (upper::RELOAD, lower::RELOAD, 0));
        w.harry.upper.anim.keyframe = 640;
        with_services(Path::new("/nonexistent"), |s| states(&mut w, s));
        assert_eq!((w.harry.upper_state, w.harry.lower_state, w.harry.upper.anim.keyframe), (upper::AIM, lower::AIM, 588));
        assert_eq!((w.items.weapon.loaded, w.items.weapon.spare, w.save.items[0].count, w.save.items[1].count), (15, 8, 15, 8));
        assert_eq!(w.sound.requests.played, [11]);
    }

    /// The ask waits while the aim is not up (after a shot), and the reload starts when it is; a shot asked meanwhile
    /// goes first, as before.
    #[test]
    fn a_reload_by_hand_waits_for_the_aim() {
        let mut w = gun_world();
        (w.harry.upper_state, w.harry.lower_state) = (upper::AIM, lower::ATTACK);
        (w.harry.upper.anim.status, w.harry.upper.anim.keyframe) = (active(34) as u8, 597);
        w.harry.input.reload = 1;
        aim_and_attack(&mut w);
        assert_eq!((w.harry.upper_state, w.harry.input.reload), (upper::AIM, 1));
        w.harry.upper.anim.keyframe = 596;
        aim_and_attack(&mut w);
        assert_eq!((w.harry.upper_state, w.harry.lower_state), (upper::RELOAD, lower::RELOAD));
        let mut w = gun_world();
        (w.harry.upper_state, w.harry.lower_state) = (upper::AIM, lower::AIM);
        (w.harry.upper.anim.status, w.harry.upper.anim.keyframe) = (active(28) as u8, 600);
        (w.harry.input.reload, w.harry.input.shooting) = (1, 1);
        aim_and_attack(&mut w);
        assert_eq!(w.harry.upper_state, upper::ATTACK);
    }

    /// With the switch control, a locked-on shot drops what the controls asked each frame (the game's own), but not the
    /// reload by hand's ask: one press is kept for when the aim is up again.
    #[test]
    fn a_locked_on_shot_keeps_the_reload_asked() {
        let mut w = gun_world();
        w.options.weapon_control = 0;
        (w.harry.state, w.harry.upper_state, w.harry.lower_state) = (state::COMBAT, upper::ATTACK, lower::ATTACK);
        (w.harry.input.reload, w.harry.input.shooting) = (1, 1);
        with_services(Path::new("/nonexistent"), |s| states(&mut w, s));
        assert_eq!((w.harry.input.reload, w.harry.input.shooting), (1, 0));
        w.harry.input.shooting = 1;
        drop_controls(&mut w.harry);
        assert_eq!((w.harry.input.reload, w.harry.input.shooting), (1, 0));
    }

    /// R2 and the run button pressed together while the handgun is still being lowered (R2 let go a moment before; the
    /// held control), each frame read from the controller as in play: the gun cannot come up that frame; the press is
    /// kept through the lowering, the gun comes up the frame the lowering ends, and once it is aimed the game's own
    /// reload starts, once: the frames after ask nothing more.
    #[test]
    fn a_press_with_the_aim_during_the_lowering_reloads_once() {
        use crate::input::Pad;
        use engine::controller::Buttons;
        let mut w = gun_world();
        // The options' aim (4) and run (6).
        let (aim, run) = (Buttons::R2, Buttons::EAST);
        (w.options.controls[4], w.options.controls[6], w.options.weapon_control) = (aim, run, 1);
        // Lowering, the stop animation part way (entry 0's first keyframe, 590, ends it).
        (w.harry.upper_state, w.harry.lower_state, w.harry.aiming) = (upper::AIM_STOP, lower::NONE, 0);
        (w.harry.upper.state_step, w.harry.upper.anim.keyframe) = (1, 595);
        let frame = |w: &mut World, s: &mut Services<'_>, held: Buttons, pressed: Buttons| {
            w.input.pads = vec![Pad { held, pressed, ..Pad::default() }];
            super::super::control::read(w);
            states(w, s);
            aim_and_attack(w);
        };
        with_services(Path::new("/nonexistent"), |s| {
            frame(&mut w, s, aim | run, aim | run);
            assert_eq!((w.harry.upper_state, w.harry.input.reload), (upper::AIM_STOP, 1), "no raise while lowering");
            frame(&mut w, s, aim, Buttons::NONE);
            assert_eq!((w.harry.upper_state, w.harry.input.reload), (upper::AIM_STOP, 1), "kept through the lowering");
            // The lowering ends: the gun comes up that frame.
            w.harry.upper.anim.keyframe = 590;
            frame(&mut w, s, aim, Buttons::NONE);
            let h = &w.harry;
            assert_eq!((h.upper_state, h.lower_state, h.aiming, h.input.reload), (upper::AIM_START, lower::AIM, 1, 1));
            frame(&mut w, s, aim, Buttons::NONE);
            assert_eq!((w.harry.upper_state, w.harry.input.reload), (upper::AIM_START, 1), "kept while it comes up");
            // The aim's animation played up to its last keyframe: aimed, and the reload starts.
            (w.harry.upper.anim.status, w.harry.upper.anim.keyframe) = (active(28) as u8, 600);
            frame(&mut w, s, aim, Buttons::NONE);
            assert_eq!((w.harry.upper_state, w.harry.lower_state, w.harry.input.reload), (upper::RELOAD, lower::RELOAD, 0));
            // The reload's end, then aiming on with R2 held: the gun full, no second reload.
            w.harry.upper.anim.keyframe = 640;
            frame(&mut w, s, aim, Buttons::NONE);
            frame(&mut w, s, aim, Buttons::NONE);
        });
        let h = &w.harry;
        assert_eq!((h.upper_state, h.lower_state, h.input.reload), (upper::AIM, lower::AIM, 0));
        assert_eq!((w.items.weapon.loaded, w.items.weapon.spare), (15, 8));
        assert_eq!(w.sound.requests.played, [11], "one reload");
    }

    /// No reload by hand, the ask dropped and nothing else changed: a full gun, no spare ammo, a melee weapon, Harry
    /// walking while he aims.
    #[test]
    fn no_reload_by_hand_where_the_game_has_none() {
        let cases: [fn(&mut World); 4] = [
            |w| w.items.weapon.loaded = 15,
            |w| w.items.weapon.spare = 0,
            |w| (w.items.weapon.attack, w.save.equipped_weapon) = (0, 128),
            |w| w.harry.lower_state = lower::AIM_WALK_FORWARD,
        ];
        for case in cases {
            let mut w = gun_world();
            (w.harry.upper_state, w.harry.lower_state) = (upper::AIM, lower::AIM);
            (w.harry.upper.anim.status, w.harry.upper.anim.keyframe) = (active(28) as u8, 600);
            case(&mut w);
            w.harry.input.reload = 1;
            let at = |w: &World| {
                let h = &w.harry;
                (h.upper_state, h.lower_state, h.state, h.flags, h.target, h.upper.state_step, h.state_step, w.items.weapon)
            };
            let before = at(&w);
            aim_and_attack(&mut w);
            assert_eq!((w.harry.input.reload, at(&w)), (0, before));
        }
    }

    /// The aim button pressed again (pressed control) lowers the weapon: no target, not aiming, his lower body free.
    #[test]
    fn lowering_the_weapon() {
        let mut w = gun_world();
        (w.harry.upper_state, w.harry.lower_state, w.harry.aiming, w.harry.target) = (upper::AIM, lower::AIM, 1, Some(4));
        w.harry.input.aiming = 1;
        aim_and_attack(&mut w);
        let h = &w.harry;
        assert_eq!((h.upper_state, h.lower_state, h.aiming, h.target), (upper::AIM_STOP, lower::NONE, 0, None));
    }

    /// A melee tap pressed again late in the tap (keyframes 613-618 for the knife) becomes the second tap: its attack
    /// 20, the attack's animation two before the hold's.
    #[test]
    fn a_second_tap() {
        let mut w = gun_world();
        w.items.weapon.attack = 0;
        (w.harry.upper_state, w.harry.upper.control_state, w.harry.upper.state_step, w.harry.special) = (upper::ATTACK, 1, 1, 4);
        (w.harry.upper.anim.status, w.harry.upper.anim.keyframe) = (active(31) as u8, 615);
        w.harry.input.shooting = 1;
        with_services(Path::new("/nonexistent"), |s| {
            states(&mut w, s);
            assert!(w.harry.aim.multi_tap);
            w.harry.upper.anim.keyframe = 619;
            states(&mut w, s);
        });
        assert_eq!((w.items.weapon.attack, w.harry.aim.input_kind, w.harry.aim.animation, w.harry.special), (20, 2, 58, 3));
        assert!(!w.harry.aim.multi_tap);
    }

    /// An enemy on the floor in reach and the action button tapped: the kick; held: the stomp.
    #[test]
    fn kick_and_stomp() {
        for (shooting, attacking, want) in [(1, 0, state::KICK_ENEMY), (0, 1, state::STOMP_ENEMY)] {
            let mut w = gun_world();
            w.items.weapon.attack = -1;
            let enemy = crate::chars::Character { id: 2, kind: 4, health: 1, position: [0, 0, 2048], flags: 2, ..Default::default() };
            w.chars.list.push(enemy);
            (w.harry.input.shooting, w.harry.input.attacking) = (shooting, attacking);
            aim_and_attack(&mut w);
            assert_eq!((w.harry.state, w.harry.target), (want, Some(2)));
        }
    }
}
