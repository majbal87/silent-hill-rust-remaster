// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's lower body (decisions FEEL, SOUND3D; translation actor/player/lower_body.rs): the distance he walks and
//! runs, then what his lower body state does (standing and aiming: turning on the spot and starting to move; walking,
//! running, stepping, running to a side, walking backward, the quick turn, the jump backward, the stumbles and wall
//! stops, attacking and reloading: each its animation, its speed, the changes between them by the controls and what is
//! ahead of him; the moving states also aiming, as their state plus 20, and locked on in the combat state), then his
//! exhaustion and his footsteps by the ground under him.

use engine::Services;
use engine::controller::Buttons;

use super::control::{DEAD_ZONE, buttons, stick_y};
use super::movement::{quick_turn, quick_turn_stepping, start_lower_state, turn, wall_ahead};
use super::{FIRST_GUN, Harry, anim_info_mut, flag, lower, set_state, state, upper};
use crate::combat::weapons::attack;
use crate::{World, chars, sound};

/// Running this far (10 metres, compared unsigned) into a wall makes him stumble.
const STUMBLE_DISTANCE: u32 = 10 << 12;

/// Speeds (4.12 metres a second; lower_body.rs:75-85): walking forward 1.4, backward 1.15, stepping 1.25, running to
/// a side 3.1739, a wall stop from 3.125.
const WALK_SPEED: i16 = 5734;
const BACK_SPEED: i16 = 4710;
const STEP_SPEED: i16 = 5120;
const SIDE_RUN_SPEED: i16 = 13000;
const WALL_STOP_SPEED: i16 = 12800;

/// The speed zones of the map: Harry runs slower or faster there.
const ZONE_SLOW: i32 = 0;
const ZONE_FAST: i32 = 2;

/// The step from a weapon's tap to its hold; the motor weapons, the hunting rifle and the Hyper Blaster.
const STEP: i32 = attack::STEP;
const CHAINSAW: i32 = attack::CHAINSAW;
const ROCK_DRILL: i32 = attack::ROCK_DRILL;
const HUNTING_RIFLE: i32 = attack::HUNTING_RIFLE;
const HYPER_BLASTER: i32 = attack::HYPER_BLASTER;

/// The status of an active animation.
const fn active(anim: i32) -> i32 {
    anim << 1 | 1
}

/// `k` for this frame's time (`k` at 30 frames a second).
fn pace(w: &World, k: i32) -> i32 {
    k.wrapping_mul(w.clock.delta_time) / 136
}

/// Slows Harry by `step`, stopping him when he would go backward.
fn slow(h: &mut Harry, step: i32) {
    if h.speed != 0 {
        h.speed = h.speed.wrapping_sub(step as i16);
        if h.speed < 0 {
            h.speed = 0;
        }
    }
}

/// His lower body's animation `anim` (a status) started at its state's first step.
fn start_anim(h: &mut Harry, anim: i32) {
    if h.state_step == 0 {
        h.anim.status = anim as u8;
        h.state_step = h.state_step.wrapping_add(1);
    }
}

/// His lower body's state starts over.
fn restart(h: &mut Harry) {
    h.state_step = 0;
    h.control_state = 0;
}

/// The heading he moves along, from his facing.
fn set_heading(h: &mut Harry, angle: i16) {
    h.move_heading = angle;
    h.heading_offset = angle as i32;
}

/// His still pose's entry (status 0): its end and the status it links to, set as he changes between a walk and a run
/// (lower_body.rs:123-126).
fn link_still(h: &mut Harry, end: i16, link: i32) {
    if let Some(info) = anim_info_mut(h, 0) {
        info.end_keyframe = end;
        info.link_status = link as u8;
    }
}

/// The fastest speed zone of the running map's kind at (`x`, `z`) (map 0: 1; translation world/enter.rs:463-482): a
/// zone's box in 16ths of a metre, compared shifted up by 8.
fn speed_zone(w: &World, x: i32, z: i32) -> i32 {
    let mut fastest = 0;
    if w.save.map == 0 {
        return 1;
    }
    let kind = w.data.maps.map(&w.map.name).map(|m| m.kind);
    let Some(zones) = kind.and_then(|k| usize::try_from(k).ok()).and_then(|k| w.data.maps.kinds.get(k)).map(|k| &k.speed_zones) else {
        return fastest;
    };
    for zone in zones {
        let bound = |v: i16| (v as i32) << 8;
        let kind = zone.kind as i32;
        if x >= bound(zone.min_x) && bound(zone.max_x) >= x && z >= bound(zone.min_z) && bound(zone.max_z) >= z && fastest < kind {
            fastest = kind;
        }
    }
    fastest
}

/// The run pressed: the run button held, or with the walk/run option, let go.
fn run_pressed(w: &World) -> bool {
    let walk_run = w.options.walk_run;
    walk_run && w.harry.input.running == 0 || !walk_run && w.harry.input.running != 0
}

/// Stopping a move (lower_body.rs:148-162): while aiming a melee weapon whose attack is swinging (the aim's swing, the
/// lock's or the attack's), the attack carries on as his lower body's (flag 10); else his lower body aims or has no
/// state, `clear` clearing flag 10.
fn stop(w: &mut World, aim: i32, clear: bool) {
    let attack = w.items.weapon.attack as i32;
    let h = &mut w.harry;
    let upper_status = h.upper.anim.status as i32;
    let swing = (upper_status == active(29) || upper_status == active(30)) && attack != CHAINSAW && attack != ROCK_DRILL
        || upper_status == active(31);
    if attack < FIRST_GUN && aim != 0 && swing {
        h.flags |= flag::UNK_10;
        restart(h);
        h.lower_state = lower::ATTACK;
    } else {
        h.lower_state = aim;
        if clear {
            h.flags &= !flag::UNK_10;
        }
    }
}

/// The jump backward starts: his lower and upper body's, the upper body starting over.
fn jump_backward(h: &mut Harry) {
    h.lower_state = lower::JUMP_BACKWARD;
    h.upper_state = upper::JUMP_BACKWARD;
    h.upper.state_step = 0;
    h.upper.control_state = 0;
}

/// The weapon's keyframe entry `entry`'s last keyframe (0 with no weapon equipped since the game began).
fn last_of(w: &World, entry: usize) -> i32 {
    w.combat.held.last_keyframe(entry) as i32
}

/// Harry's lower body this frame (lower_body.rs:107-750): the distance walked or run, then his lower body's state,
/// each moving state also aiming (its state plus 20: `aim`), then his footsteps.
pub(super) fn update(w: &mut World, s: &mut Services<'_>) {
    let aim = if w.harry.lower_state < lower::AIM { 0 } else { lower::AIM };
    let mut ahead = wall_ahead(w);
    let [x, _, z] = w.harry.position;
    let zone = speed_zone(w, x, z);
    let dx = x.wrapping_sub(w.harry.previous_position[0]);
    let dz = z.wrapping_sub(w.harry.previous_position[2]);
    let moved = crate::maths::sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)) as u32);
    let count = |distance: &mut u32| {
        *distance = distance.wrapping_add(moved);
        *distance = (*distance).clamp(1, 0xF424_0000);
    };
    match w.harry.lower_state {
        lower::NONE | lower::AIM | lower::ATTACK => {}
        1 | 4 | 5 | 6 | 21 | 24 | 25 | 26 => count(&mut w.save.walk_distance),
        _ => count(&mut w.save.run_distance),
    }
    let stick = stick_y(w);
    let (held, _) = buttons(w);
    let delta_time = w.clock.delta_time;
    let attack = w.items.weapon.attack as i32;
    let combat_state = w.harry.state == state::COMBAT;
    let weapon_control = w.options.weapon_control;
    let anim_stop_aiming = w.combat.held.info.anim_stop_aiming as i32;
    let (last_0, last_5) = (last_of(w, 0), last_of(w, 5));
    match w.harry.lower_state {
        lower::NONE | lower::AIM => {
            let step = if aim != 0 { pace(w, 1638) } else { pace(w, 1638).wrapping_mul(2) };
            let h = &mut w.harry;
            if h.anim.status as i32 == active(2) {
                h.state_step = 0;
            }
            slow(h, step);
            let aiming = h.aiming != 0;
            if h.lower_state == lower::NONE {
                if h.upper_state == upper::AIM_STOP {
                    if !aiming {
                        start_anim(h, anim_stop_aiming);
                    }
                } else if h.exhaustion < 10 << 12 && h.health >= 30 << 12 {
                    start_anim(h, 26 << 1);
                } else {
                    start_anim(h, 27 << 1);
                }
            } else {
                if h.upper_state == upper::AIM_STOP {
                    if !aiming {
                        start_anim(h, anim_stop_aiming);
                    }
                } else if attack < FIRST_GUN {
                    let revving = (attack == CHAINSAW || attack == ROCK_DRILL) && h.gas_timer != 0;
                    start_anim(h, if revving { 33 << 1 } else { 28 << 1 });
                } else if h.flags & flag::UNK_6 != 0 {
                    start_anim(h, 34 << 1);
                } else if h.upper_state == upper::AIM_START_TARGET_LOCK {
                    start_anim(h, 32 << 1);
                } else if attack == HUNTING_RIFLE {
                    start_anim(h, 29 << 1);
                } else {
                    start_anim(h, 28 << 1);
                }
                h.flags &= !flag::UNK_6;
            }
            let status = h.anim.status as i32;
            let keyframe = h.anim.keyframe as i32;
            let both_active = status & 1 != 0 && h.upper.anim.status & 1 != 0;
            if combat_state {
                if both_active && (status >= 29 << 1 || keyframe == last_0 || keyframe == last_5) {
                    if h.input.move_forward != 0 {
                        h.lower_state = lower::AIM_WALK_FORWARD;
                    } else if h.input.move_backward != 0 {
                        h.lower_state = lower::AIM_WALK_BACKWARD;
                    }
                }
                start_lower_state(h, aim);
            } else {
                if both_active && (aim == 0 && h.speed == 0 || status >= 29 << 1 || keyframe == last_0) {
                    if h.input.move_forward != 0 {
                        let held_control = weapon_control != 0;
                        let lowered = held_control && h.input.aiming == 0 || !held_control && h.input.aiming != 0;
                        let runs = h.input.running != 0 && ahead == lower::NONE && (aim == 0 || lowered && attack % STEP == 1);
                        h.lower_state = if runs { lower::RUN_FORWARD } else { aim + lower::WALK_FORWARD };
                    } else if h.input.move_backward != 0 {
                        h.lower_state = aim + lower::WALK_BACKWARD;
                    } else if h.input.step_right_hold != 0 {
                        h.heading = h.heading.wrapping_add(1024);
                        ahead = wall_ahead(w);
                        let h = &mut w.harry;
                        let runs = h.input.running != 0 && aim == 0 && ahead == lower::NONE;
                        h.lower_state = if runs { lower::RUN_RIGHT } else { aim + lower::SIDESTEP_RIGHT };
                    } else if h.input.step_left_hold != 0 {
                        h.heading = h.heading.wrapping_sub(1024);
                        ahead = wall_ahead(w);
                        let h = &mut w.harry;
                        let runs = h.input.running != 0 && aim == 0 && ahead == lower::NONE;
                        h.lower_state = if runs { lower::RUN_LEFT } else { aim + lower::SIDESTEP_LEFT };
                    }
                    let jumps = aim == 0 && w.harry.aiming == 0 && run_pressed(w) && w.harry.input.move_backward != 0;
                    let h = &mut w.harry;
                    if jumps {
                        jump_backward(h);
                    }
                    if h.lower_state == aim && !h.walk_run_change {
                        quick_turn(h, aim);
                    }
                }
                start_lower_state(&mut w.harry, aim);
                let speed = if w.harry.input.running != 0 { 10 } else { 7 };
                turn(w, speed);
                let h = &mut w.harry;
                if aim != 0 && h.upper_state == upper::AIM {
                    if h.turn != 0 {
                        let t = h.turn;
                        let turning_speed = match attack {
                            0 => Some(((t.wrapping_mul(0x465) as u32) >> 9) as i16),
                            5 | 6 | 7 => Some(((t.wrapping_mul(0x15F9) as u32) >> 11) as i16),
                            1 | 4 => Some(((t.wrapping_mul(0xD2F) as u32) >> 10) as i16),
                            2 | 32 | 33 | 34 | 35 => Some((t.wrapping_mul(0x87F0).wrapping_neg() >> 14) as i16),
                            _ => None,
                        };
                        if let Some(speed) = turning_speed {
                            h.speed = speed;
                        }
                        if delta_time != 0 {
                            h.speed = ((h.speed as i32).wrapping_mul(0x88) / delta_time) as i16;
                        }
                        if h.turn != 0 {
                            h.idle_time = 0;
                        }
                    }
                } else if h.turn != 0 {
                    h.idle_time = 0;
                }
                // Turning on the spot.
                let idling = |h: &Harry| h.anim.status as i32 == active(26) || h.anim.status as i32 == active(27);
                if h.input.turn_left != 0 && h.state_step == 1 && idling(h) {
                    h.state_step = 2;
                    h.anim.status = (12 << 1) as u8;
                } else if h.input.turn_right != 0 && h.state_step == 1 && idling(h) {
                    h.state_step = 2;
                    h.anim.status = (13 << 1) as u8;
                }
                let status = h.anim.status as i32;
                if h.input.turn_left == 0 && h.input.turn_right == 0 && h.state_step == 2 && (status == active(13) || status == active(12)) {
                    h.anim.status = (26 << 1) as u8;
                    h.state_step = 0;
                }
            }
            let h = &mut w.harry;
            if h.speed == 0 || h.input.turn_left != 0 || h.input.turn_right != 0 {
                set_heading(h, 0);
            }
        }
        lower::WALK_FORWARD | lower::AIM_WALK_FORWARD => {
            if w.harry.input.move_forward == 0 {
                w.harry.stop_flags |= 1;
            }
            let h = &w.harry;
            if h.stop_flags & 1 != 0 && h.lower_state < lower::AIM && h.upper_state != upper::AIM_STOP {
                let step = pace(w, 1638).wrapping_mul(2);
                slow(&mut w.harry, step);
            } else {
                let keyframe = h.anim.keyframe as i32;
                walk_speed(w, stick <= -DEAD_ZONE, stick, WALK_SPEED, held.any(Buttons::MOVE_UP), keyframe);
            }
            let h = &mut w.harry;
            start_anim(h, 2 << 1);
            let keyframe = h.anim.keyframe as i32;
            let stopping_keyframe = h.lower_state < lower::AIM && h.upper_state != upper::AIM_STOP
                || (10..=11).contains(&keyframe)
                || keyframe == 22
                || keyframe == 21;
            if combat_state {
                if h.stop_flags & 1 != 0 && stopping_keyframe {
                    h.lower_state = lower::AIM;
                }
                start_lower_state(h, aim | 1);
                if attack != HYPER_BLASTER {
                    turn(w, 5);
                }
            } else {
                if h.stop_flags & 1 == 0 {
                    if h.input.running != 0
                        && aim == 0
                        && ahead == lower::NONE
                        && (h.upper_state == upper::WALK_FORWARD || h.upper_state == upper::AIM_STOP)
                    {
                        if (10..=11).contains(&keyframe) {
                            h.lower_state = lower::RUN_FORWARD;
                            link_still(h, 36, active(3));
                            h.flags |= flag::STEP_1_SOUNDED;
                        } else if (21..=22).contains(&keyframe) {
                            h.lower_state = lower::RUN_FORWARD;
                            link_still(h, 26, active(3));
                        }
                    }
                } else if stopping_keyframe {
                    stop(w, aim, true);
                }
                let h = &mut w.harry;
                if h.lower_state == aim + lower::WALK_FORWARD && !h.walk_run_change {
                    quick_turn(h, aim);
                }
                start_lower_state(h, aim | 1);
                turn(w, 5);
            }
            let h = &mut w.harry;
            set_heading(h, 0);
            if h.lower_state == lower::RUN_FORWARD {
                h.anim.status = 0;
                h.state_step = h.state_step.wrapping_add(1);
                h.walk_run_change = true;
            }
        }
        lower::RUN_FORWARD => run_forward(w, ahead, zone, stick, held),
        lower::RUN_WALL_STOP => {
            let step = pace(w, 1638) >> 1;
            let h = &mut w.harry;
            slow(h, step);
            start_anim(h, if h.flags & flag::WALL_STOP_RIGHT != 0 { 9 << 1 } else { 10 << 1 });
            if h.upper_state != upper::AIM_START_TARGET_LOCK {
                let (status, keyframe) = (h.anim.status as i32, h.anim.keyframe as i32);
                if status == active(10) && keyframe >= 168 || status == active(9) && keyframe >= 158 {
                    h.lower_state = lower::NONE;
                    start_lower_state(h, lower::RUN_WALL_STOP);
                }
                turn(w, 4);
            }
        }
        lower::WALK_BACKWARD | lower::AIM_WALK_BACKWARD => {
            if w.harry.input.move_backward == 0 {
                w.harry.stop_flags |= 2;
            }
            let h = &w.harry;
            if h.stop_flags & 2 != 0 && h.lower_state < lower::AIM && h.upper_state != upper::AIM_STOP {
                let step = pace(w, 1638).wrapping_mul(2);
                slow(&mut w.harry, step);
            } else {
                let keyframe = h.anim.keyframe as i32;
                walk_speed(w, stick >= DEAD_ZONE, stick, BACK_SPEED, held.any(Buttons::MOVE_DOWN), keyframe);
            }
            start_anim(&mut w.harry, 4 << 1);
            let runs = run_pressed(w);
            let h = &mut w.harry;
            let keyframe = h.anim.keyframe as i32;
            let stopping_keyframe = h.lower_state < lower::AIM && h.upper_state != upper::AIM_STOP
                || (56..=57).contains(&keyframe)
                || keyframe == 67
                || keyframe == 66;
            if combat_state {
                if h.stop_flags & 2 != 0 && stopping_keyframe {
                    h.lower_state = lower::AIM;
                }
                start_lower_state(h, aim + lower::WALK_BACKWARD);
                if attack != HYPER_BLASTER {
                    turn(w, 5);
                }
            } else {
                if h.stop_flags & 2 == 0 {
                    let jump_keyframe = (66..=67).contains(&keyframe) || keyframe == 46 || keyframe == 47;
                    if jump_keyframe && aim == 0 && h.upper_state != upper::AIM_STOP && runs && h.input.move_backward != 0 {
                        jump_backward(h);
                    }
                } else if stopping_keyframe {
                    stop(w, aim, true);
                }
                let h = &mut w.harry;
                if h.lower_state == aim + lower::WALK_BACKWARD && !h.walk_run_change {
                    quick_turn(h, aim);
                }
                start_lower_state(h, aim + lower::WALK_BACKWARD);
                turn(w, 4);
            }
            set_heading(&mut w.harry, 2048);
        }
        state @ (lower::SIDESTEP_RIGHT | lower::AIM_SIDESTEP_RIGHT | lower::SIDESTEP_LEFT | lower::AIM_SIDESTEP_LEFT) => {
            let right = state == lower::SIDESTEP_RIGHT || state == lower::AIM_SIDESTEP_RIGHT;
            // Its speed-up keyframes, its animation, its end keyframe, the run it can turn into.
            let (from, until, anim, end, run) = if right { (100, 112, 6, 117, lower::RUN_RIGHT) } else { (75, 87, 5, 92, lower::RUN_LEFT) };
            let step = pace(w, 1638);
            let h = &mut w.harry;
            let hold = if right { h.input.step_right_hold } else { h.input.step_left_hold };
            if h.speed > STEP_SPEED {
                h.speed = h.speed.wrapping_sub(step as i16);
                if h.speed < STEP_SPEED {
                    h.speed = STEP_SPEED;
                }
            } else {
                let keyframe = h.anim.keyframe as i32;
                if (from..until).contains(&keyframe) {
                    h.speed = h.speed.wrapping_add(step as i16);
                } else if keyframe >= until {
                    h.speed = h.speed.wrapping_sub(step as i16);
                }
                h.speed = h.speed.clamp(0, STEP_SPEED);
            }
            start_anim(h, anim << 1);
            if h.anim.status as i32 == active(anim) && h.anim.keyframe as i32 >= end {
                if hold == 0 {
                    stop(w, aim, false);
                } else if h.input.running != 0 && aim == 0 && ahead == lower::NONE && h.upper_state != upper::AIM_STOP {
                    h.lower_state = run;
                }
            }
            let h = &mut w.harry;
            if right {
                quick_turn(h, aim);
                start_lower_state(h, aim + lower::SIDESTEP_RIGHT);
            } else {
                quick_turn_stepping(h, aim);
                start_lower_state(h, aim + lower::SIDESTEP_LEFT);
            }
            turn(w, 3);
            set_heading(&mut w.harry, if right { 1024 } else { -1024 });
        }
        state @ (lower::RUN_RIGHT | lower::RUN_LEFT) => {
            let right = state == lower::RUN_RIGHT;
            let (down, up) = (pace(w, 1638), pace(w, 3072));
            let h = &mut w.harry;
            h.exhaustion = h.exhaustion.wrapping_add(delta_time);
            if h.speed > SIDE_RUN_SPEED {
                h.speed = h.speed.wrapping_sub(down as i16);
                if h.speed < SIDE_RUN_SPEED {
                    h.speed = SIDE_RUN_SPEED;
                }
            } else if h.speed < SIDE_RUN_SPEED {
                h.speed = h.speed.wrapping_add(up as i16);
                h.speed = h.speed.clamp(0, SIDE_RUN_SPEED);
            }
            // Its animation, the keyframes it hops at, where it ends, the stumble and wall stop it turns into.
            let (anim, hops, end, stumble, wall_stop) =
                if right { (8, [139, 145], 147, lower::RUN_RIGHT_STUMBLE, lower::RUN_RIGHT_WALL_STOP) } else { (7, [125, 132], 132, lower::RUN_LEFT_STUMBLE, lower::RUN_LEFT_WALL_STOP) };
            let hold = if right { h.input.step_right_hold } else { h.input.step_left_hold };
            start_anim(h, anim << 1);
            let keyframe = h.anim.keyframe as i32;
            if hops.contains(&keyframe) && h.position[1] == h.ground_height {
                h.fall_speed = -4096;
            }
            if h.upper_state != upper::AIM_START_TARGET_LOCK {
                let far = h.run_distance as u32 >= STUMBLE_DISTANCE;
                let ended = h.anim.status as i32 == active(anim) && keyframe >= end;
                let letting_go = h.input.running == 0 || hold == 0;
                match ahead {
                    lower::WALK_FORWARD => {
                        if far {
                            h.lower_state = stumble;
                        } else if ended {
                            h.lower_state = lower::NONE;
                        }
                    }
                    lower::RUN_FORWARD => {
                        if far {
                            h.lower_state = wall_stop;
                        } else if ended {
                            h.lower_state = lower::NONE;
                        }
                    }
                    _ => {
                        if h.run_steps >= 5 && h.speed >= WALL_STOP_SPEED {
                            let crash = if right { keyframe >= 144 } else { keyframe > 128 };
                            if crash && letting_go {
                                h.lower_state = wall_stop;
                            }
                        } else if ended && letting_go {
                            h.lower_state = lower::NONE;
                        }
                    }
                }
            }
            start_lower_state(h, state);
            turn(w, 4);
            set_heading(&mut w.harry, if right { 1024 } else { -1024 });
        }
        state @ (lower::QUICK_TURN_RIGHT | lower::AIM_QUICK_TURN_RIGHT | lower::QUICK_TURN_LEFT | lower::AIM_QUICK_TURN_LEFT) => {
            let right = state == lower::QUICK_TURN_RIGHT || state == lower::AIM_QUICK_TURN_RIGHT;
            // Its animation, the keyframes it turns from, changes from and ends at.
            let (anim, turns, changes, ends) = if right { (14, 206, 213, 216) } else { (15, 219, 226, 229) };
            let step = pace(w, 2048);
            let h = &mut w.harry;
            h.heading_offset = 0;
            slow(h, step);
            if h.control_state == 0 {
                h.quick_turn_heading = h.rotation[1];
            }
            start_anim(h, anim << 1);
            if h.control_state == 0 {
                h.control_state = h.control_state.wrapping_add(1);
            }
            let spin = delta_time.wrapping_mul(24);
            let keyframe = h.anim.keyframe as i32;
            h.turn = if h.anim.status as i32 == active(anim) && keyframe >= turns {
                if right { spin } else { spin.wrapping_neg() }
            } else {
                0
            };
            let apart = (h.quick_turn_heading as i32 - h.rotation[1] as i32).abs();
            if apart > 2048 - (spin >> 4) && apart < (spin >> 4) + 2048 {
                h.rotation[1] = h.quick_turn_heading.wrapping_add(2048);
                h.speed = WALK_SPEED;
                h.turn = 0;
                if keyframe >= changes {
                    let runs = h.input.running != 0 && aim == 0;
                    let next = if h.input.move_forward != 0 {
                        Some(if runs { lower::RUN_FORWARD } else { aim + lower::WALK_FORWARD })
                    } else if h.input.move_backward != 0 {
                        Some(if runs { lower::JUMP_BACKWARD } else { aim + lower::WALK_BACKWARD })
                    } else if h.input.step_right_hold != 0 {
                        h.heading = h.heading.wrapping_add(1024);
                        Some(if runs { lower::RUN_RIGHT } else { aim + lower::SIDESTEP_RIGHT })
                    } else if h.input.step_left_hold != 0 {
                        h.heading = h.heading.wrapping_sub(1024);
                        Some(if runs { lower::RUN_LEFT } else { aim + lower::SIDESTEP_LEFT })
                    } else if keyframe >= ends {
                        Some(aim)
                    } else {
                        None
                    };
                    if let Some(next) = next {
                        h.lower_state = next;
                        restart(h);
                    }
                }
            }
            set_heading(h, 0);
        }
        lower::JUMP_BACKWARD => {
            let step = pace(w, 1638).wrapping_mul(2);
            let h = &mut w.harry;
            start_anim(h, 16 << 1);
            let status = h.anim.status as i32;
            if (16 << 1..=active(16)).contains(&status) && h.anim.keyframe < 245 {
                if h.control_state == 0 {
                    h.fall_speed = -8192;
                }
                h.control_state = h.control_state.wrapping_add(1);
                h.speed = 9216;
                h.state_speed = 9216;
            } else {
                slow(h, step);
                h.state_speed = h.speed as i32;
            }
            if h.anim.status as i32 == active(16) && h.anim.keyframe == 246 {
                if h.position[1] < h.ground_height {
                    set_state(h, state::FALL_BACKWARD);
                    h.speed = STEP_SPEED;
                } else {
                    h.lower_state = aim;
                    restart(h);
                    h.fall_speed = 0;
                }
            }
            set_heading(h, 2048);
        }
        lower::STUMBLE => {
            let (step, hard) = (pace(w, 1638).wrapping_mul(2) / 3, pace(w, 1638).wrapping_mul(4));
            let h = &mut w.harry;
            slow(h, step);
            if h.wall_ahead.distance <= 2048 {
                slow(h, hard);
            }
            start_anim(h, 11 << 1);
            if h.anim.status as i32 == active(11) && h.anim.keyframe == 179 {
                h.lower_state = lower::NONE;
                start_lower_state(h, lower::STUMBLE);
            }
        }
        lower::RUN_LEFT_WALL_STOP => wall_stop_from_side_run(w, 36, 37, 335, lower::RUN_LEFT_WALL_STOP, -1024, aim),
        lower::RUN_RIGHT_WALL_STOP => wall_stop_from_side_run(w, 40, 41, 364, lower::RUN_RIGHT_WALL_STOP, 1024, aim),
        state @ (lower::RUN_LEFT_STUMBLE | lower::RUN_RIGHT_STUMBLE) => {
            let right = state == lower::RUN_RIGHT_STUMBLE;
            let (anim, end) = if right { (21, 378) } else { (19, 349) };
            let step = pace(w, 1638) >> 2;
            let h = &mut w.harry;
            slow(h, step);
            if h.wall_ahead.distance < 1393 {
                h.speed = 0;
            }
            start_anim(h, anim << 1);
            if h.anim.status as i32 == active(anim) && h.anim.keyframe as i32 == end {
                h.lower_state = lower::NONE;
                start_lower_state(h, state);
            }
            if h.lower_state == lower::NONE {
                set_heading(h, 0);
            } else {
                set_heading(h, if right { 1024 } else { -1024 });
            }
        }
        lower::ATTACK => attacking(w),
        lower::RELOAD => {
            let h = &mut w.harry;
            start_anim(h, 31 << 1);
            if ready_to_move(h, last_0) {
                if h.input.move_forward != 0 {
                    h.lower_state = lower::AIM_WALK_FORWARD;
                } else if h.input.move_backward != 0 {
                    if h.speed == 0 {
                        h.lower_state = lower::AIM_WALK_BACKWARD;
                    }
                } else if !combat_state {
                    if h.input.step_right_hold != 0 {
                        h.lower_state = lower::AIM_SIDESTEP_RIGHT;
                    } else if h.input.step_left_hold != 0 {
                        h.lower_state = lower::AIM_SIDESTEP_LEFT;
                    }
                }
                if h.lower_state != lower::RELOAD {
                    start_lower_state(h, lower::AIM);
                }
            }
        }
        _ => {}
    }
    footstep_effects(w, s);
}

/// Both bodies' animations active and the lower body's past its aim's start (or at the aim's last keyframe
/// `last_0`): it may move on (lower_body.rs:859-865).
fn ready_to_move(h: &Harry, last_0: i32) -> bool {
    let status = h.anim.status as i32;
    status & 1 != 0 && h.upper.anim.status & 1 != 0 && (status >= 29 << 1 || h.anim.keyframe as i32 == last_0)
}

/// The lower body's attack (lower_body.rs:867-949): the katana's lunge, slowing down, the attack's animation (copied
/// from the upper body's while it swings or stops a move), and moving on from it (not with the swinging melee
/// weapons).
fn attacking(w: &mut World) {
    let attack = w.items.weapon.attack as i32;
    let info = w.combat.held.info;
    let first_entry = w.combat.held.first_keyframe(w.harry.special) as i32;
    let (last_0, last_5) = (last_of(w, 0), last_of(w, 5));
    let (slow_katana, slow_other) = (pace(w, 0x444), pace(w, 1638));
    let h = &mut w.harry;
    let katana = attack < FIRST_GUN && attack % STEP == 6;
    if katana {
        if attack == 16 {
            if h.speed == 0 && h.upper.anim.keyframe as i32 >= first_entry + 7 {
                h.speed = 20480;
                h.heading_offset = 0;
            }
        } else if h.state_step == 0 && h.input.attacking == 0 {
            h.speed = 20480;
            h.heading_offset = 0;
        }
    }
    slow(h, if katana { slow_katana } else { slow_other });
    let anim = info.anim_attack as i32;
    let copy_upper = |h: &mut Harry| {
        h.anim.status = h.upper.anim.status;
        h.anim.keyframe = h.upper.anim.keyframe;
        h.anim.time = h.upper.anim.time;
        h.state_step = h.state_step.wrapping_add(1);
    };
    if h.target.is_none() || attack < FIRST_GUN {
        if attack >= FIRST_GUN {
            start_anim(h, if h.flags & flag::UNK_11 != 0 { anim - 12 } else { anim });
        } else if h.flags & flag::UNK_10 != 0 {
            start_anim(h, if attack == CHAINSAW || attack == ROCK_DRILL { anim } else { 28 << 1 });
            let keyframe = h.anim.keyframe as i32;
            if keyframe == last_0 || keyframe == last_5 {
                copy_upper(h);
            }
        } else if attack == ROCK_DRILL {
            start_anim(h, match h.aim.way {
                1 => anim + 2,
                -1 => anim + 4,
                _ => anim,
            });
        } else {
            let upper_status = h.upper.anim.status as i32;
            if upper_status == active(30) {
                copy_upper(h);
            } else if h.input.attacking != 0 || upper_status == active(29) {
                start_anim(h, anim - 4);
            } else if h.input.shooting != 0 || upper_status == active(31) {
                start_anim(h, anim);
            }
        }
    } else {
        start_anim(h, info.anim_attack_hold as i32 - 1);
    }
    let swinging = attack < FIRST_GUN && matches!(attack % STEP, 1 | 4 | 2 | 6);
    if !swinging && ready_to_move(h, last_0) {
        if h.input.move_forward == 0 {
            if h.input.move_backward != 0 {
                if h.speed == 0 {
                    h.lower_state = lower::AIM_WALK_BACKWARD;
                }
            } else if h.state != state::COMBAT {
                if h.input.step_right_hold == 0 {
                    if h.input.step_left_hold != 0 {
                        h.lower_state = lower::AIM_SIDESTEP_LEFT;
                    }
                } else {
                    h.lower_state = lower::AIM_SIDESTEP_RIGHT;
                }
            }
        } else {
            h.lower_state = lower::AIM_WALK_FORWARD;
        }
        if h.lower_state != lower::ATTACK {
            start_lower_state(h, lower::AIM);
        }
    }
}

/// The run forward (lower_body.rs:368-470): faster in a fast zone, slower in a slow one; by the analog stick or easing
/// to the top speed; the hops off the ground; the stumble, the wall stop or the change to a walk by what is ahead,
/// the run let go and the steps run.
fn run_forward(w: &mut World, ahead: i32, zone: i32, stick: i32, held: Buttons) {
    let delta_time = w.clock.delta_time;
    let slow_down = pace(w, 1638);
    let quick = pace(w, 3072);
    w.harry.exhaustion = w.harry.exhaustion.wrapping_add(delta_time);
    let top: i32 = match zone {
        ZONE_FAST => 20480,
        ZONE_SLOW => 14336,
        _ => 16384,
    };
    // Speeding up: quickly below 3.5, slowly above.
    let accel = |s: i32| if s < 14336 { quick } else { delta_time.wrapping_add(if delta_time < 0 { 3 } else { 0 }) >> 2 };
    if stick <= -DEAD_ZONE {
        w.harry.move_stick = stick.unsigned_abs() as u8;
        let up = accel(w.harry.speed as i32);
        stick_run_speed(w, 8192, top, up, slow_down);
    } else {
        if w.harry.move_stick != 0 {
            let up = accel(w.harry.speed as i32);
            stick_run_speed(w, 8192, top, up, slow_down);
        } else {
            let h = &mut w.harry;
            if h.speed as i32 > top {
                h.speed = h.speed.wrapping_sub(slow_down as i16);
                if (h.speed as i32) < top {
                    h.speed = top as i16;
                }
            } else if (h.speed as i32) < top {
                h.speed = h.speed.wrapping_add(accel(h.speed as i32) as i16);
                h.speed = (h.speed as i32).clamp(0, top) as i16;
            }
        }
        if held.any(Buttons::MOVE_UP) {
            w.harry.move_stick = 0;
        }
    }
    let h = &mut w.harry;
    start_anim(h, 3 << 1);
    let keyframe = h.anim.keyframe as i32;
    if (keyframe == 43 || keyframe == 33) && h.position[1] == h.ground_height {
        h.fall_speed = -5120;
    }
    if h.upper_state != upper::AIM_START_TARGET_LOCK && h.anim.status as i32 == active(3) {
        let walk_link = |h: &mut Harry| {
            if (30..=31).contains(&keyframe) {
                h.lower_state = lower::WALK_FORWARD;
                link_still(h, 8, active(2));
            } else if (41..=42).contains(&keyframe) {
                h.lower_state = lower::WALK_FORWARD;
                link_still(h, 20, active(2));
            }
        };
        let far = h.run_distance as u32 >= STUMBLE_DISTANCE;
        match ahead {
            lower::WALK_FORWARD => {
                if far {
                    h.lower_state = lower::STUMBLE;
                } else {
                    walk_link(h);
                }
            }
            lower::RUN_FORWARD => {
                if far {
                    h.lower_state = lower::RUN_WALL_STOP;
                } else {
                    walk_link(h);
                }
            }
            _ => {
                if h.input.running == 0 || h.input.move_forward == 0 {
                    if h.input.move_forward != 0 {
                        walk_link(h);
                    } else if h.run_steps >= 5 && h.speed >= WALL_STOP_SPEED {
                        if (33..=34).contains(&keyframe) {
                            h.lower_state = lower::RUN_WALL_STOP;
                            h.flags &= !flag::WALL_STOP_RIGHT;
                        } else if (43..=44).contains(&keyframe) {
                            h.lower_state = lower::RUN_WALL_STOP;
                            h.flags |= flag::WALL_STOP_RIGHT;
                        }
                    } else {
                        walk_link(h);
                    }
                }
            }
        }
    }
    if h.lower_state != lower::RUN_FORWARD {
        start_lower_state(h, lower::RUN_FORWARD);
    }
    turn(w, 4);
    let h = &mut w.harry;
    h.heading_offset = 0;
    h.move_heading = 0;
    if h.lower_state == lower::WALK_FORWARD {
        h.anim.status = 0;
        h.state_step = h.state_step.wrapping_add(1);
        h.walk_run_change = true;
    }
}

/// A walk's speed (forward or backward, top `top`): by the analog stick when pushed past the dead zone, else easing to
/// the walk's speed (from its third keyframe on); a press of the game's direction drops the stick (lower_body.rs:755-778).
fn walk_speed(w: &mut World, stick_pushed: bool, stick: i32, top: i16, pad_pressed: bool, keyframe: i32) {
    if stick_pushed {
        w.harry.move_stick = stick.unsigned_abs() as u8;
        stick_walk_speed(w, 3072, top as i32, 2);
        return;
    }
    let (down, up) = (pace(w, 1638).wrapping_mul(2), pace(w, 1638));
    if w.harry.move_stick != 0 {
        stick_walk_speed(w, 3072, top as i32, 2);
    } else {
        let h = &mut w.harry;
        if h.speed > top {
            h.speed = h.speed.wrapping_sub(down as i16);
            if h.speed < top {
                h.speed = top;
            }
        } else if h.speed < top {
            if keyframe >= 2 {
                h.speed = h.speed.wrapping_add(up as i16);
            }
            h.speed = h.speed.clamp(0, top);
        }
    }
    if pad_pressed {
        w.harry.move_stick = 0;
    }
}

/// `x` kept from 0 to `top`, 0 first.
fn between_0_and(x: i32, top: i32) -> i32 {
    if x < 0 { 0 } else if x > top { top } else { x }
}

/// How far the move stick is pushed: as last set, else the left stick's y either way.
fn stick_push(w: &World) -> i32 {
    if w.harry.move_stick != 0 { w.harry.move_stick as i32 } else { stick_y(w).abs() }
}

/// A walk's speed by the analog stick (lower_body.rs:794-810): its target from `slowest` (the stick at the dead zone's
/// edge) to `fastest` (pushed fully); above it he slows by 0.8 a second at 30 frames a second down to it, below it he
/// speeds up by 0.4 (from keyframe `keyframe` on), never below 0 or past it.
fn stick_walk_speed(w: &mut World, slowest: i32, fastest: i32, keyframe: i32) {
    let target = slowest.wrapping_add(fastest.wrapping_sub(slowest).wrapping_mul(stick_push(w) - DEAD_ZONE) / DEAD_ZONE);
    let (down, up) = (pace(w, 1638).wrapping_mul(2), pace(w, 1638));
    let h = &mut w.harry;
    if target < h.speed as i32 {
        let slower = (h.speed as i32).wrapping_sub(down) as i16;
        h.speed = slower;
        if (slower as i32) < target {
            h.speed = target as i16;
        }
    } else if (h.speed as i32) < target {
        if h.anim.keyframe as i32 >= keyframe {
            h.speed = (h.speed as i32).wrapping_add(up) as i16;
        }
        h.speed = between_0_and(h.speed as i32, target) as i16;
    }
}

/// A run's speed by the analog stick (lower_body.rs:817-838): while the run's animation is between keyframes 30 and 35
/// or 40 and 45 the top speed `fastest` is scaled by the stick from `slowest`; above it he slows by `slow_down` down to
/// it, below it he speeds up by `speed_up`, never below 0 or past it.
fn stick_run_speed(w: &mut World, slowest: i32, fastest: i32, speed_up: i32, slow_down: i32) {
    let keyframe = w.harry.anim.keyframe as i32;
    let mut top = fastest;
    if (40..46).contains(&keyframe) || (30..36).contains(&keyframe) {
        top = slowest.wrapping_add(fastest.wrapping_sub(slowest).wrapping_mul(stick_push(w) - DEAD_ZONE) / DEAD_ZONE);
    }
    let h = &mut w.harry;
    if top < h.speed as i32 {
        h.speed = h.speed.wrapping_sub(slow_down as i16);
        if (h.speed as i32) < top {
            h.speed = top as i16;
        }
    } else if (h.speed as i32) < top {
        h.speed = h.speed.wrapping_add(speed_up as i16);
        h.speed = between_0_and(h.speed as i32, top) as i16;
    }
}

/// A wall stop out of a run to a side (lower_body.rs:846-863): he slows by 0.2 a second at 30 frames a second; status
/// `first` starts; unless he is starting to aim at a target, at keyframe `keyframe` of status `then` his lower body
/// goes to `aim` (aiming or no state) and `state` starts over, and the turn buttons turn him. He heads straight on once
/// his lower body has no state, else at `heading`.
fn wall_stop_from_side_run(w: &mut World, first: i32, then: i32, keyframe: i32, state: i32, heading: i16, aim: i32) {
    let step = pace(w, 1638) >> 1;
    let h = &mut w.harry;
    slow(h, step);
    start_anim(h, first);
    if h.upper_state != upper::AIM_START_TARGET_LOCK {
        if h.anim.status as i32 == then && h.anim.keyframe as i32 >= keyframe {
            h.lower_state = aim;
            start_lower_state(h, state);
        }
        turn(w, 2);
    }
    let h = &mut w.harry;
    if h.lower_state == lower::NONE {
        set_heading(h, 0);
    } else {
        set_heading(h, heading);
    }
}

/// Harry's exhaustion (up while running, down faster while standing; full exhaustion's idle ends when he recovers),
/// his footsteps and other movement sounds by his lower body's state, and his state's speed for the frame
/// (lower_body.rs:955-1092; decision SOUND3D).
fn footstep_effects(w: &mut World, s: &mut Services<'_>) {
    let ground = w.harry.collision.ground.kind;
    let (sound, pitch, pitch_2) = chars::footstep_sound(w, ground);
    let delta_time = w.clock.delta_time;
    let h = &mut w.harry;
    let lower_state = h.lower_state;
    if lower_state != lower::JUMP_BACKWARD && lower_state != lower::RELOAD {
        h.state_speed = h.speed as i32;
    }
    let status = h.anim.status as i32;
    let keyframe = h.anim.keyframe as i32;
    match lower_state {
        lower::RUN_FORWARD | lower::RUN_RIGHT | lower::RUN_LEFT => {
            if status & 1 != 0 && status >= active(3) {
                h.exhaustion = h.exhaustion.wrapping_add(delta_time);
            }
        }
        lower::NONE | lower::RUN_WALL_STOP | lower::STUMBLE | lower::RUN_LEFT_STUMBLE | lower::RUN_RIGHT_STUMBLE | lower::AIM => {
            h.exhaustion = h.exhaustion.wrapping_sub(delta_time.wrapping_mul(2));
        }
        _ => h.exhaustion = h.exhaustion.wrapping_sub(delta_time),
    }
    h.exhaustion = h.exhaustion.clamp(0, 35 << 12);
    if status == active(27) && h.exhaustion < 10 << 12 && h.health >= 30 << 12 {
        restart(h);
        h.upper.state_step = 0;
        h.upper.control_state = 0;
    }
    // One of his two footsteps of animation `anim` at keyframes `k1` and `k2`; whether one sounded.
    let mut step = |w: &mut World, anim: i32, k1: i32, k2: i32, pitch: i8| {
        let h = &w.harry;
        let now = (h.anim.status as i32, h.anim.keyframe as i32);
        let at = h.position;
        match chars::play_footsteps(w, s, now, at, active(anim), k1, k2, sound, pitch) {
            Some(loudness) => {
                w.harry.step_loudness = loudness;
                true
            }
            None => false,
        }
    };
    let moving = |w: &mut World, on: bool| {
        if on {
            w.harry.flags |= flag::MOVING;
        } else {
            w.harry.flags &= !flag::MOVING;
        }
    };
    match lower_state {
        lower::NONE | lower::AIM => {
            let upper_state = w.harry.upper_state;
            if upper_state == upper::TURN_RIGHT {
                step(w, 13, 204, 200, pitch);
            } else if upper_state == upper::TURN_LEFT {
                step(w, 12, 187, 191, pitch);
            }
            let standing = (active(26)..=27 << 1).contains(&status) || status == active(28);
            if w.harry.flags & flag::MOVING != 0 && standing {
                let at = w.harry.position;
                sound::requests::play_pitched_at(w, s, sound, at, 24, pitch);
                w.harry.step_loudness = (pitch as i32 + 0x10) as u8;
                w.harry.flags &= !flag::MOVING;
            }
            if keyframe == 246 && w.harry.flags & flag::STEP_1_SOUNDED == 0 {
                let at = w.harry.position;
                sound::requests::play_pitched_at(w, s, sound, at, 128, pitch_2);
                w.harry.step_loudness = (pitch_2 as i32 + 0x20) as u8;
                w.harry.flags |= flag::STEP_1_SOUNDED;
            }
        }
        lower::WALK_BACKWARD | lower::AIM_WALK_BACKWARD => {
            step(w, 4, 52, 63, pitch);
            moving(w, true);
        }
        lower::WALK_FORWARD | lower::AIM_WALK_FORWARD => {
            step(w, 2, 18, 6, pitch);
            moving(w, true);
        }
        state @ (lower::RUN_FORWARD | lower::RUN_RIGHT | lower::RUN_LEFT) => {
            let (anim, k1, k2) = match state {
                lower::RUN_FORWARD => (3, 31, 41),
                lower::RUN_RIGHT => (8, 145, 139),
                _ => (7, 131, 125),
            };
            if step(w, anim, k1, k2, pitch_2) {
                w.harry.run_steps = w.harry.run_steps.wrapping_add(1);
            }
            moving(w, true);
        }
        lower::SIDESTEP_RIGHT => {
            step(w, 6, 118, 108, pitch);
            moving(w, true);
        }
        lower::SIDESTEP_LEFT => {
            step(w, 5, 93, 83, pitch);
            moving(w, true);
        }
        lower::RUN_WALL_STOP => {
            if w.harry.flags & flag::WALL_STOP_RIGHT != 0 {
                if keyframe < 152 { step(w, 9, 151, 154, pitch_2) } else { step(w, 9, 156, 154, pitch_2) };
            } else if keyframe < 162 {
                step(w, 10, 164, 161, pitch_2);
            } else {
                step(w, 10, 164, 166, pitch_2);
            }
            moving(w, false);
        }
        lower::RUN_LEFT_WALL_STOP => {
            if keyframe < 323 { step(w, 18, 322, 324, pitch_2) } else { step(w, 18, 327, 324, pitch_2) };
            moving(w, false);
        }
        lower::RUN_RIGHT_WALL_STOP => {
            if keyframe < 352 { step(w, 20, 353, 351, pitch_2) } else { step(w, 20, 353, 356, pitch_2) };
            moving(w, false);
        }
        lower::STUMBLE => {
            if keyframe < 172 { step(w, 11, 171, 174, pitch_2) } else { step(w, 11, 176, 174, pitch_2) };
            moving(w, false);
        }
        lower::RUN_LEFT_STUMBLE => {
            if keyframe < 338 {
                step(w, 19, 337, 341, pitch);
            } else if keyframe < 344 {
                step(w, 19, 343, 341, pitch);
            } else {
                step(w, 19, 356, 346, pitch_2);
            }
            moving(w, false);
        }
        lower::RUN_RIGHT_STUMBLE => {
            if keyframe < 367 {
                step(w, 21, 366, 370, pitch);
            } else if keyframe < 373 {
                step(w, 21, 372, 370, pitch);
            } else {
                step(w, 21, 385, 375, pitch_2);
            }
            moving(w, false);
        }
        lower::QUICK_TURN_LEFT | lower::AIM_QUICK_TURN_LEFT => {
            step(w, 15, 222, 224, pitch);
            moving(w, false);
        }
        lower::QUICK_TURN_RIGHT | lower::AIM_QUICK_TURN_RIGHT => {
            step(w, 14, 209, 211, pitch);
            moving(w, false);
        }
        lower::JUMP_BACKWARD | lower::UNK_31 => {
            if keyframe < 243 {
                w.harry.flags &= !flag::STEP_1_SOUNDED;
            }
            if w.harry.position[1] == w.harry.collision.ground.height {
                step(w, 16, 243, 245, pitch_2);
            }
            moving(w, false);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use engine::controller::Stick;

    use super::*;
    use crate::chars::testing::{data, with_services, world};
    use crate::input::Pad;

    /// A world on map0_s00 at 30 frames a second, the stick at `y` (the game's 128ths) and Harry in lower body state
    /// `state` asked forward.
    fn walking(state: i32, y: i32) -> World {
        let mut w = world(data());
        w.input.pads = vec![Pad { left: Stick { x: 0.0, y: y as f32 / 128.0 }, ..Pad::default() }];
        w.harry.lower_state = state;
        w.harry.input.move_forward = 1;
        w.harry.health = 100 << 12;
        w
    }

    fn frames(w: &mut World, n: usize) -> Vec<i16> {
        with_services(Path::new("/nonexistent"), |s| {
            (0..n)
                .map(|_| {
                    update(w, s);
                    w.harry.speed
                })
                .collect()
        })
    }

    /// Walking with the stick pushed fully up: its speed eases up by 1638 a frame to the walk's 5734 (3072 at the dead
    /// zone's edge to 5734 pushed fully); pushed to -96, halfway, to 3072 + 2662 * 32 / 64 = 4403. His animation is
    /// the walk's (status 4), the speed his state's for the frame.
    #[test]
    fn walk_speed_by_stick() {
        let mut w = walking(lower::WALK_FORWARD, -128);
        w.harry.anim.keyframe = 2;
        assert_eq!(frames(&mut w, 5), [1638, 3276, 4914, 5734, 5734]);
        assert_eq!((w.harry.move_stick, w.harry.anim.status, w.harry.state_speed), (128, 4, 5734));
        let mut w = walking(lower::WALK_FORWARD, -96);
        w.harry.anim.keyframe = 2;
        assert_eq!(frames(&mut w, 4), [1638, 3276, 4403, 4403]);
        // Before its third keyframe the walk does not speed up.
        let mut w = walking(lower::WALK_FORWARD, -128);
        assert_eq!(frames(&mut w, 2), [0, 0]);
    }

    /// Running on map 0 (its speed zone 1: top 4 metres a second): from standing it speeds up by 3072 a frame below
    /// 3.5 metres a second, then by 136 >> 2 = 34; the stick pushed fully keeps the top outside the keyframes it
    /// scales it at; by the stick at keyframe 31 pushed to -96 the top is 8192 + 8192 * 32 / 64 = 12288.
    #[test]
    fn run_speed_by_stick() {
        let mut w = walking(lower::RUN_FORWARD, 0);
        w.harry.input.running = 1;
        assert_eq!(frames(&mut w, 6), [3072, 6144, 9216, 12288, 15360, 15394]);
        assert_eq!(w.harry.anim.status, 6);
        let mut w = walking(lower::RUN_FORWARD, -128);
        w.harry.input.running = 1;
        assert_eq!(frames(&mut w, 2), [3072, 6144]);
        let mut w = walking(lower::RUN_FORWARD, -96);
        w.harry.input.running = 1;
        w.harry.anim.keyframe = 31;
        w.harry.speed = 15000;
        // Above the stick's top he slows by 1638 a frame down to it.
        assert_eq!(frames(&mut w, 3), [13362, 12288, 12288]);
    }

    /// The walk's footstep at its keyframe (status 5, steps at 18 and 6): at keyframe 6 the second step sounds with the
    /// ground's sound and pitch (from seed 0 the pitch on concrete is 7, on metal, ground kind 6, 3), its loudness the
    /// pitch + 16; not again while the keyframe holds.
    #[test]
    fn footstep_at_its_keyframe() {
        for (ground, loudness) in [(0i8, 23u8), (6, 19)] {
            let mut w = walking(lower::WALK_FORWARD, 0);
            w.harry.anim = crate::anim::ModelAnim { status: 5, keyframe: 6, ..Default::default() };
            w.harry.state_step = 1;
            w.harry.collision.ground.kind = ground;
            w.random.seed = 0;
            frames(&mut w, 1);
            assert_eq!((w.harry.step_loudness, w.harry.flags & flag::STEP_2_SOUNDED), (loudness, flag::STEP_2_SOUNDED), "ground {ground}");
            assert_ne!(w.harry.flags & flag::MOVING, 0);
            w.harry.step_loudness = 0;
            frames(&mut w, 1);
            assert_eq!(w.harry.step_loudness, 0);
        }
    }

    /// A walking step moved 5 (3, 4) adds 5 to the save's walk distance; a running step that moved nothing holds the
    /// run distance at 1 from 0 (lower_body.rs:146-153).
    #[test]
    fn distances_counted_in_the_save() {
        let mut w = walking(lower::WALK_FORWARD, 0);
        w.harry.previous_position = [w.harry.position[0] - 3, w.harry.position[1], w.harry.position[2] - 4];
        frames(&mut w, 1);
        assert_eq!((w.save.walk_distance, w.save.run_distance), (5, 0));
        let mut w = walking(lower::RUN_FORWARD, 0);
        w.harry.previous_position = w.harry.position;
        frames(&mut w, 1);
        assert_eq!((w.save.walk_distance, w.save.run_distance), (0, 1));
    }

    /// Standing with a move forward asked (both bodies active, his idle started, still): he starts to walk, and with the run held to
    /// run; a walk changing to a run at keyframe 10 links his still pose to the run (end 36, status 7) and holds it.
    #[test]
    fn standing_starts_and_walk_links_to_run() {
        let mut w = walking(lower::NONE, 0);
        (w.harry.anim.status, w.harry.upper.anim.status, w.harry.state_step) = (53, 1, 1);
        frames(&mut w, 1);
        assert_eq!(w.harry.lower_state, lower::WALK_FORWARD);
        let mut w = walking(lower::NONE, 0);
        (w.harry.anim.status, w.harry.upper.anim.status, w.harry.input.running, w.harry.state_step) = (53, 1, 1, 1);
        frames(&mut w, 1);
        assert_eq!(w.harry.lower_state, lower::RUN_FORWARD);
        let mut w = walking(lower::WALK_FORWARD, 0);
        w.harry.anims.base = vec![crate::anim::AnimInfo {
            playback: crate::anim::Playback::BlendLinear,
            status: 0,
            link_status: 0,
            duration: crate::anim::Duration::Constant(0),
            start_keyframe: -1,
            end_keyframe: 0,
        }];
        (w.harry.anim.keyframe, w.harry.state_step, w.harry.input.running, w.harry.upper_state) = (10, 1, 1, upper::WALK_FORWARD);
        frames(&mut w, 1);
        let still = w.harry.anims.base[0];
        assert_eq!((w.harry.lower_state, still.end_keyframe, still.link_status, w.harry.anim.status), (lower::RUN_FORWARD, 36, 7, 0));
        assert!(w.harry.walk_run_change);
    }

    /// Aiming, asked forward with both bodies' aims up: he walks aiming, never runs; locked on in the combat state too;
    /// a melee swing stopping a move carries on as his lower body's attack.
    #[test]
    fn aiming_walks() {
        for combat in [false, true] {
            let mut w = walking(lower::AIM, 0);
            w.items.weapon.attack = 32;
            w.harry.input.running = 1;
            w.harry.state = if combat { state::COMBAT } else { state::NONE };
            (w.harry.anim.status, w.harry.upper.anim.status, w.harry.state_step) = (59, 59, 1);
            frames(&mut w, 1);
            assert_eq!(w.harry.lower_state, lower::AIM_WALK_FORWARD, "combat {combat}");
        }
        let mut w = walking(lower::AIM_SIDESTEP_RIGHT, 0);
        w.items.weapon.attack = 0;
        (w.harry.anim.status, w.harry.anim.keyframe, w.harry.upper.anim.status, w.harry.state_step) = (13, 117, 63, 1);
        frames(&mut w, 1);
        assert_eq!(w.harry.lower_state, lower::ATTACK);
        assert_ne!(w.harry.flags & flag::UNK_10, 0);
    }
}
