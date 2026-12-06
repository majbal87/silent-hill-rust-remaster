// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Air Screamer's control states on foot (3 to 17), on the maps after the café: standing and walking about, watchful
//! and roused, eyeing Harry and walking at him, feeding, its standing bite, searching, evading, calming down, its recoil and
//! its stun.
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:5100-5444, :6117-6723 (Version 2), the same in each copy of its code
//! on the player's disc.
//!
//! Fixed numbers, who decided them (the game's own, all): every timer, reach, angle and chance below, each where it is; the
//! blows' shares (1.2 biting, 0.6 recoiling or stunned).

use super::cafe::{go_to, raise, set_timer, strike_steps, struck, take_damage, timed_out, to_target};
use super::appear::appear_walking;
use super::ground::{chance_of_evading, chance_of_going_at, leaves_ground, room_to_fly, strayed, way_ahead_clear};
use super::moves::{settle_facing_target, settle_glancing, step_toward_target, stunned as stunned_moves, turn_in_place, turn_standing, walk_to_waypoint};
use super::route::beyond;
use super::senses::{DRAWN, HEARS, SEES, harry_draw};
use super::steps::{
    after_calming, after_recoil, bites_aside, change_over, evade_end, go_for_harry, harry_free, moves_on, off_harry, off_target,
    on_foot, quarter_to_head_target, reel, set_status, set_step, stand_up, status, step, stop_reeling, turned_from_harry,
};
use super::targets::{target_evasive, target_ground_at_head_target, target_ground_near, target_ground_toward, target_harry_edge, target_near_spawn};
use super::{ATTACK_CRY, STOPPED, anims, heading_to, posture, q12, states};
use crate::World;
use crate::chars::enemy::anim;
use crate::records::maps::AirScreamerTables;

const FEED_BITE: u32 = 1 << 2;

/// A control state on foot, for the frame.
pub(super) fn control(w: &mut World, t: &AirScreamerTables, who: usize, state: u8) {
    match state {
        states::STAND_IDLE => stand_idle(w, t, who),
        states::WALK_ABOUT => walk_about_freely(w, t, who),
        states::WALK_NEAR_SPAWN => walk_near_spawn(w, t, who),
        states::WATCHFUL_ON_FOOT => watchful_on_foot(w, t, who),
        states::ROUSED_ON_FOOT => roused_on_foot(w, t, who),
        states::EYEING_ON_FOOT => eyeing_harry_on_foot(w, t, who),
        states::FEED => feed(w, t, who),
        states::WALK_AT_HARRY => walk_at_harry(w, t, who),
        states::WAIT_BY_HARRY => wait_by_harry(w, t, who),
        states::STAND_BITE => stand_bite(w, t, who),
        states::SEARCH_ON_FOOT => search_on_foot(w, t, who),
        states::EVADE_ON_FOOT => evade_on_foot(w, t, who),
        states::CALM_ON_FOOT => calm_on_foot(w, t, who),
        states::RECOIL_ON_FOOT => recoil_on_foot(w, t, who),
        states::STUNNED_ON_FOOT => stunned_on_foot(w, t, who),
        _ => {}
    }
}

/// What a blow does on foot: a recoil or one from behind to 16, stunned or killed to 17. Whether it was struck.
fn struck_on_foot(w: &mut World, who: usize, hit: i32) -> bool {
    if hit != 0 {
        struck(w, who, hit, states::RECOIL_ON_FOOT, states::RECOIL_ON_FOOT, states::STUNNED_ON_FOOT);
        return true;
    }
    false
}

/// All it sensed of Harry this frame.
fn senses(w: &World) -> u32 {
    w.chars.air_screamers.sensed & (HEARS | DRAWN | SEES)
}

/// Its heading.
fn heading(w: &World, who: usize) -> i32 {
    w.chars.list[who].rotation[1] as i32
}

/// Whether, seeing Harry, it goes for him: when it intends something, or he draws it at 2 or more.
fn goes_for_seen(w: &World, who: usize) -> bool {
    w.chars.list[who].air().intent != 0 || harry_draw(w, who) >= q12(2.0)
}

/// Standing idle (control state 3), settling facing its target, set on the ground 0.1 ahead on step 0. Blows: a recoil or
/// one from behind 16, stunned or killed 17. Unhurt: seeing Harry and going for him, state 10 (reeling, its cry); not seeing
/// him, stopped by a wall, state 7.
fn stand_idle(w: &mut World, t: &AirScreamerTables, who: usize) {
    if step(w, who) == 0 {
        let ahead = heading(w, who);
        target_ground_toward(w, who, q12(0.1), ahead);
        set_step(w, who, 1);
    }
    settle_facing_target(w, t, who);
    let hit = take_damage(w, who, q12(1.0));
    if struck_on_foot(w, who, hit) {
        return;
    }
    if w.chars.air_screamers.sensed & SEES != 0 {
        if goes_for_seen(w, who) {
            go_to(w, who, states::WALK_AT_HARRY);
            reel(w, who);
            raise(w, who, ATTACK_CRY);
        }
    } else if w.chars.list[who].air().flags & STOPPED != 0 {
        go_to(w, who, states::ROUSED_ON_FOOT);
    }
}

/// Steps 1 to 6 of walking about (states 4 and 5). Step 1 sets the timer to `time` (step 2). Steps 1 and 2, by how it leaves
/// the ground: 1, step 3; 2, step 5; within `near` of its target and 5 degrees of facing it, or stopped by a wall, step 0 (a
/// new target); the timer out, step 1; on step 1, the way ahead clear and the target past 6, step 5 to glide, or with room
/// to fly and the target more than 1 above or below it (or, `restless`, within 1.5 at 50%), step 3 to hover. Steps 3 and 4
/// stand up into a hover (giving 1), 5 and 6 into a glide (giving 2); else 0.
fn walk_about(w: &mut World, who: usize, now: i32, near: i32, time: i32, restless: bool) -> i32 {
    match step(w, who) {
        s @ (1 | 2) => {
            let fresh = s == 1;
            if fresh {
                set_timer(w, who, time as u32);
                set_step(w, who, 2);
            }
            let distance = to_target(w, who);
            let angle = off_target(w, who);
            let leaving = leaves_ground(w, who);
            if leaving == 1 {
                set_step(w, who, 3);
            } else if leaving == 2 {
                set_step(w, who, 5);
            } else if (distance < near && (-56..=56).contains(&angle)) || w.chars.list[who].air().flags & STOPPED != 0 {
                set_step(w, who, 0);
            } else if timed_out(w, who) {
                set_step(w, who, 1);
            } else if fresh {
                if way_ahead_clear(w, who) && distance > q12(6.0) {
                    set_step(w, who, 5);
                } else if room_to_fly(w, who) {
                    let lift = restless && distance < q12(1.5) && w.random.next_fraction() < q12(0.5);
                    let c = &w.chars.list[who];
                    let rise = c.air().target[1].wrapping_sub(c.position[1]);
                    if lift || beyond(rise, q12(1.0)) {
                        set_step(w, who, 3);
                    }
                }
            }
        }
        3 => {
            if stand_up(w, who, now, anims::STAND_TO_HOVER, 4) {
                return 1;
            }
        }
        4 => return 1,
        5 => {
            if stand_up(w, who, now, anims::STAND_TO_GLIDE, 6) {
                return 2;
            }
        }
        6 => return 2,
        _ => {}
    }
    0
}

/// Walking about (control state 4), walking to its waypoint. Step 64 appears walking round Harry, step 0 sets its target on
/// the ground within 3 of a point 4 ahead; each then step 1. Steps 1 to 6 walk about (`walk_about`: within 1 of the target,
/// the timer 8 seconds, restless). Blows: a recoil or one from behind 16, stunned or killed 17. Unhurt, sensing Harry: on
/// foot, state 6; hovering (posture 2), 20; gliding (posture 3), 35. Not sensing him: hovering, 18; gliding, 33.
fn walk_about_freely(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let pose = posture(w, who);
    let sensed = senses(w);
    let next = match step(w, who) {
        64 => {
            appear_walking(w, who);
            set_step(w, who, 1);
            0
        }
        0 => {
            let ahead = heading(w, who);
            target_ground_toward(w, who, q12(4.0), ahead);
            let target = w.chars.list[who].air().target;
            target_ground_near(w, who, target, q12(3.0));
            set_step(w, who, 1);
            0
        }
        _ => walk_about(w, who, now, q12(1.0), q12(8.0), true),
    };
    walk_to_waypoint(w, t, who, false);
    let hit = take_damage(w, who, q12(1.0));
    if struck_on_foot(w, who, hit) {
        return;
    }
    match next {
        0 => {
            if sensed != 0 {
                go_to(w, who, states::WATCHFUL_ON_FOOT);
            }
        }
        1 => {
            if pose == 2 {
                go_to(w, who, if sensed != 0 { states::HOVER_WATCHFUL } else { states::HOVER_ABOUT });
            }
        }
        _ => {
            if pose == 3 {
                go_to(w, who, if sensed != 0 { states::GLIDE_WATCHFUL } else { states::GLIDE });
            }
        }
    }
}

/// Walking about near its spawn point (control state 5), walking to its waypoint. Step 0 sets its target round its spawn
/// point (step 1). Steps 1 to 6 walk about (`walk_about`: within 0.5 of the target, the timer 6 seconds). Blows: a recoil or
/// one from behind 16, stunned or killed 17. Unhurt, sensing Harry: on foot, state 6; hovering (posture 2), 20; gliding
/// (posture 3), 35. Not sensing him: hovering, 19; gliding, 34.
fn walk_near_spawn(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let pose = posture(w, who);
    let sensed = senses(w);
    let next = if step(w, who) == 0 {
        target_near_spawn(w, who);
        set_step(w, who, 1);
        0
    } else {
        walk_about(w, who, now, q12(0.5), q12(6.0), false)
    };
    walk_to_waypoint(w, t, who, false);
    let hit = take_damage(w, who, q12(1.0));
    if struck_on_foot(w, who, hit) {
        return;
    }
    match next {
        0 => {
            if sensed != 0 {
                go_to(w, who, states::WATCHFUL_ON_FOOT);
            }
        }
        1 => {
            if pose == 2 {
                go_to(w, who, if sensed != 0 { states::HOVER_WATCHFUL } else { states::HOVER_NEAR_SPAWN });
            }
        }
        _ => {
            if pose == 3 {
                go_to(w, who, if sensed != 0 { states::GLIDE_WATCHFUL } else { states::GLIDE_NEAR_SPAWN });
            }
        }
    }
}

/// Steps 0 to 7 of watching on foot (states 6 and 7). Steps 0 and 1 (0 setting the timer to 6 seconds) set its target on the
/// ground within `radius` of where its head aims, then walk on (step 2), or with room to fly at `take_off` stand up into a
/// hover (step 4). Steps 2 and 3: leaving the ground, step 4; within 1 of its target, step 1; the timer out, step 0 (from
/// step 2 it gives 1); sensing Harry, step 3, and when his noise is over 32 its target 1.5 a quarter of the way toward where
/// its head aims, the timer 6 seconds again. Steps 4 to 7 stand up into a hover (`change_over`: 2 calm, 3 roused).
#[allow(clippy::too_many_arguments)]
fn watch_on_foot(w: &mut World, who: usize, now: i32, sensed: u32, noise: i32, radius: i32, take_off: i32, choice: bool, rouse: bool) -> i32 {
    match step(w, who) {
        s @ (0 | 1) => {
            if s == 0 {
                set_timer(w, who, q12(6.0) as u32);
            }
            let aim = w.chars.list[who].air().head_target;
            target_ground_near(w, who, aim, radius);
            let walks = !room_to_fly(w, who) || w.random.next_fraction() >= take_off;
            set_step(w, who, if walks { 2 } else { 4 });
        }
        s @ (2 | 3) => {
            if leaves_ground(w, who) != 0 {
                set_step(w, who, 4);
            } else if to_target(w, who) < q12(1.0) {
                set_step(w, who, 1);
            } else if timed_out(w, who) {
                set_step(w, who, 0);
                return (s == 2) as i32;
            } else if sensed != 0 {
                set_step(w, who, 3);
                if noise > 32 {
                    let toward = quarter_to_head_target(w, who);
                    target_ground_toward(w, who, q12(1.5), toward);
                    set_timer(w, who, q12(6.0) as u32);
                }
            }
        }
        4..=7 => return change_over(w, who, 4, on_foot(now), anims::STAND_TO_HOVER, choice, rouse, 2),
        _ => {}
    }
    0
}

/// Watchful on foot (control state 6), walking to its waypoint: steps 0 to 7 watch (`watch_on_foot`: within 1.5, taking off at
/// 30%; roused by his drawing it or its seeing him). Blows: a recoil or one from behind 16, stunned or killed 17. Unhurt, on
/// foot: drawn by Harry or seeing him, state 7; else at the timer's end from step 2, at 50% and then moving on, state 15.
/// Hovering (posture 2): state 20, 21 roused.
fn watchful_on_foot(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let pose = posture(w, who);
    let noise = w.chars.air_screamers.harry_noise;
    let sensed = senses(w);
    let alerted = sensed & (DRAWN | SEES) != 0;
    let next = watch_on_foot(w, who, now, sensed, noise, q12(1.5), q12(0.3), alerted, alerted);
    walk_to_waypoint(w, t, who, false);
    let hit = take_damage(w, who, q12(1.0));
    if struck_on_foot(w, who, hit) {
        return;
    }
    match next {
        0 | 1 => {
            if alerted {
                go_to(w, who, states::ROUSED_ON_FOOT);
            } else if next == 1 && w.random.next_fraction() < q12(0.5) && moves_on(w, who) {
                go_to(w, who, states::CALM_ON_FOOT);
            }
        }
        2 => {
            if pose == 2 {
                go_to(w, who, states::HOVER_WATCHFUL);
            }
        }
        _ => {
            if pose == 2 {
                go_to(w, who, states::HOVER_ROUSED);
            }
        }
    }
}

/// Roused on foot (control state 7), walking to its waypoint: steps 0 to 7 watch (`watch_on_foot`: within 2, taking off at
/// 50%; changing over roused when he draws it or it hears him, and taking off sooner sensing him at all). Blows: a recoil or
/// one from behind 16, stunned or killed 17. Unhurt, on foot: seeing Harry, state 8; else at the timer's end from step 2,
/// moving on, state 6. Hovering (posture 2): state 22 seeing him, else 20 (21 roused).
fn roused_on_foot(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let pose = posture(w, who);
    let noise = w.chars.air_screamers.harry_noise;
    let sensed = senses(w);
    let sees = sensed & SEES != 0;
    let choice = sensed & (HEARS | DRAWN) != 0;
    let next = watch_on_foot(w, who, now, sensed, noise, q12(2.0), q12(0.5), choice, sensed != 0);
    walk_to_waypoint(w, t, who, false);
    let hit = take_damage(w, who, q12(1.0));
    if struck_on_foot(w, who, hit) {
        return;
    }
    match next {
        0 | 1 => {
            if sees {
                go_to(w, who, states::EYEING_ON_FOOT);
            } else if next == 1 && moves_on(w, who) {
                go_to(w, who, states::WATCHFUL_ON_FOOT);
            }
        }
        2 => {
            if pose == 2 {
                go_to(w, who, if sees { states::HOVER_EYEING } else { states::HOVER_WATCHFUL });
            }
        }
        _ => {
            if pose == 2 {
                go_to(w, who, if sees { states::HOVER_EYEING } else { states::HOVER_ROUSED });
            }
        }
    }
}

/// Eyeing Harry on foot (control state 8). Steps 0 and 1 (0 setting the timer to 2 seconds, reeling, and deciding at the end)
/// set its target on the ground half way to him; with room to fly at 30% it stands up into a hover (step 4), else at 20%
/// (more with its first choice) it walks there (step 2), or it turns to him (step 3). Step 2, walking to its waypoint:
/// leaving the ground, step 4; the timer out, step 0; within 1 of its target, step 1. Step 3 keeps its target half way to
/// him: leaving the ground, step 4; the timer out, step 0; facing him within 10 degrees it settles, else it turns. Steps 4
/// and 5 stand up into a hover. Blows: a recoil or one from behind 16, stunned or killed 17. Unhurt: not seeing Harry, state
/// 7; deciding, it goes for him (10 at `chance_of_going_at`, 14 at `chance_of_evading`); hovering (posture 2), state 22.
fn eyeing_harry_on_foot(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let distance = w.chars.air_screamers.harry_distance;
    let angles = w.chars.air_screamers.harry_angles;
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let bonus = if w.chars.list[who].air().choice != 0 { q12(0.1) } else { 0 };
    let leaving = leaves_ground(w, who);
    let mut moving = 0;
    match step(w, who) {
        s @ (0 | 1) => {
            if s == 0 {
                next = 1;
                set_timer(w, who, q12(2.0) as u32);
                reel(w, who);
            }
            target_ground_toward(w, who, distance / 2, angles);
            if !room_to_fly(w, who) || w.random.next_fraction() >= q12(0.3) {
                let walks = w.random.next_fraction() < q12(0.2) + bonus * 2;
                set_step(w, who, if walks { 2 } else { 3 });
            } else {
                set_step(w, who, 4);
            }
        }
        2 => {
            moving = 1;
            if leaving != 0 {
                set_step(w, who, 4);
            } else if timed_out(w, who) {
                set_step(w, who, 0);
            } else if to_target(w, who) < q12(1.0) {
                set_step(w, who, 1);
            }
        }
        3 => {
            target_ground_toward(w, who, distance / 2, angles);
            if leaving != 0 {
                set_step(w, who, 4);
            } else if timed_out(w, who) {
                set_step(w, who, 0);
            } else if (-113..113).contains(&off_harry(w, who, angles)) {
                moving = 2;
            }
        }
        4 => {
            if on_foot(now) {
                next = 2;
                set_status(w, who, anim(anims::STAND_TO_HOVER, false));
                set_step(w, who, 5);
            }
        }
        5 => next = 2,
        _ => {}
    }
    match moving {
        1 => walk_to_waypoint(w, t, who, false),
        2 => settle_facing_target(w, t, who),
        _ => turn_standing(w, t, who),
    }
    let hit = take_damage(w, who, q12(1.0));
    if struck_on_foot(w, who, hit) {
        return;
    }
    match next {
        0 => {
            if !sees {
                go_to(w, who, states::ROUSED_ON_FOOT);
            }
        }
        1 => {
            let close = chance_of_going_at(w, who, distance);
            let wide = chance_of_evading(w, who, distance);
            go_for_harry(w, who, close, wide, states::WALK_AT_HARRY, states::EVADE_ON_FOOT);
        }
        _ => {
            if pose == 2 {
                go_to(w, who, states::HOVER_EYEING);
            }
        }
    }
}

/// Feeding (control state 9), settling facing its target. Step 0 sets that on the ground 0.1 ahead and the timer to 56
/// seconds (step 7). Steps 1 to 7: the timer out, it is done; else once the timer is down to 8 seconds a step below the step
/// and its bite has ended, it bites again (step 8, the feeding bite's sound). Step 8 holds the timer (the frame's time back on
/// it); once the bite ends, up to 12 seconds come off the timer at random (down to none) and it goes to the step for what is
/// left (one per 8 seconds, from 1). Blows: a recoil or one from behind 16, stunned or killed 17. Unhurt, with its animation
/// playing: seeing Harry and going for him, it stands and goes to state 10 (reeling, its cry, intending 3); not seeing him,
/// stopped by a wall, drawn by him or his noise past 10, it stands and goes to state 7 (intending 3). Done: it stands and
/// goes to state 15, its death kept.
fn feed(w: &mut World, t: &AirScreamerTables, who: usize) {
    let mut done = false;
    let now = status(w, who);
    match step(w, who) {
        0 => {
            let ahead = heading(w, who);
            target_ground_toward(w, who, q12(0.1), ahead);
            set_step(w, who, 7);
            set_timer(w, who, q12(56.0) as u32);
        }
        s @ 1..=7 => {
            let timer = w.chars.list[who].air().timer;
            if timer == 0 {
                done = true;
            } else if (s as u32 - 1) * q12(8.0) as u32 >= timer && now == anim(anims::STAND_BITE_END, true) {
                set_status(w, who, anim(anims::STAND_BITE_START, false));
                set_step(w, who, 8);
                raise(w, who, FEED_BITE);
            }
        }
        8 => {
            let delta_time = w.clock.delta_time as u32;
            let a = w.chars.list[who].air_mut();
            a.timer = a.timer.wrapping_add(delta_time);
            if now == anim(anims::STAND_BITE_END, true) {
                let bite = (w.random.next_fraction() as u32).wrapping_mul(12);
                let a = w.chars.list[who].air_mut();
                a.timer = if bite < a.timer { a.timer - bite } else { 0 };
                let left = a.timer / q12(8.0) as u32 + 1;
                set_step(w, who, left as u8);
            }
        }
        _ => {}
    }
    settle_facing_target(w, t, who);
    let hit = take_damage(w, who, q12(1.0));
    if struck_on_foot(w, who, hit) {
        return;
    }
    let stand = |w: &mut World| set_status(w, who, anim(anims::STAND_IDLE, false));
    if done {
        stand(w);
        go_to(w, who, states::CALM_ON_FOOT);
        super::cafe::record_death(w, who);
    } else if now & 1 != 0 {
        let k = &w.chars.air_screamers;
        let (sensed, noise) = (k.sensed, k.harry_noise);
        if sensed & SEES != 0 {
            if goes_for_seen(w, who) {
                stand(w);
                go_to(w, who, states::WALK_AT_HARRY);
                reel(w, who);
                raise(w, who, ATTACK_CRY);
                w.chars.list[who].air_mut().intent = 3;
            }
        } else if w.chars.list[who].air().flags & STOPPED != 0 || sensed & DRAWN != 0 || noise > q12(10.0) {
            stand(w);
            go_to(w, who, states::ROUSED_ON_FOOT);
            w.chars.list[who].air_mut().intent = 3;
        }
    }
}

/// Walking at Harry (control state 10), its target at his edge (each frame), walking fast to its waypoint. Step 0, with his
/// distance plus up to 4 at random: the way ahead clear and that past 8, step 4 to glide; with no room to fly, or that within
/// 4 and at 50%, step 1; else step 2 to hover; the timer 4 seconds. Step 1, by how it leaves the ground: 1, step 2; 2, step
/// 4; within 1.1 of its target, with room to fly and its top (plus 0.1) above Harry's box or below his height, step 2; else
/// within 0.6 and 22.5 degrees of facing the target, it is at him; the timer out, step 0. Steps 2 and 3 stand up into a
/// hover, 4 and 5 into a glide. Blows: a recoil or one from behind 16, stunned or killed 17. Unhurt: on its way, strayed state
/// 14, else not seeing him 13; at him, Harry free and on foot, state 12 (held, 11); hovering (posture 2), state 23; gliding
/// (posture 3), state 38.
fn walk_at_harry(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let pose = posture(w, who);
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let harry_distance = w.chars.air_screamers.harry_distance;
    target_harry_edge(w, who);
    let mut next = 0;
    match step(w, who) {
        0 => {
            let distance = harry_distance.wrapping_add(w.random.next_fraction() * 4);
            if way_ahead_clear(w, who) && distance > q12(8.0) {
                set_step(w, who, 4);
            } else if !room_to_fly(w, who) || (distance <= q12(4.0) && w.random.next_fraction() >= q12(0.5)) {
                set_step(w, who, 1);
            } else {
                set_step(w, who, 2);
            }
            set_timer(w, who, q12(4.0) as u32);
        }
        1 => {
            let leaving = leaves_ground(w, who);
            let distance = to_target(w, who);
            if leaving == 1 {
                set_step(w, who, 2);
            } else if leaving == 2 {
                set_step(w, who, 4);
            } else if distance < q12(1.1) {
                let c = &w.chars.list[who];
                let top = c.position[1].wrapping_add(c.shape.top as i32).wrapping_add(q12(0.1));
                let h = &w.harry;
                let (harry_y, height, harry_top) = (h.position[1], h.shape.height as i32, h.shape.top as i32);
                let angle = off_target(w, who);
                if room_to_fly(w, who) && (harry_y.wrapping_add(height) < top || top < harry_y.wrapping_add(harry_top)) {
                    set_step(w, who, 2);
                } else if distance < q12(0.6) && (-0x100..0x100).contains(&angle) {
                    next = 1;
                }
            } else if timed_out(w, who) {
                set_step(w, who, 0);
            }
        }
        2 => {
            if on_foot(now) {
                next = 2;
                set_status(w, who, anim(anims::STAND_TO_HOVER, false));
                set_step(w, who, 3);
            }
        }
        3 => next = 2,
        4 => {
            if on_foot(now) {
                next = 3;
                set_status(w, who, anim(anims::STAND_TO_GLIDE, false));
                set_step(w, who, 5);
            }
        }
        5 => next = 3,
        _ => {}
    }
    walk_to_waypoint(w, t, who, true);
    let hit = take_damage(w, who, q12(1.0));
    if struck_on_foot(w, who, hit) {
        return;
    }
    match next {
        0 => {
            if strayed(w, who) {
                go_to(w, who, states::EVADE_ON_FOOT);
            } else if !sees {
                go_to(w, who, states::SEARCH_ON_FOOT);
            }
        }
        1 => {
            if !harry_free(w) {
                go_to(w, who, states::WAIT_BY_HARRY);
            } else if on_foot(now) {
                go_to(w, who, states::STAND_BITE);
            }
        }
        2 => {
            if pose == 2 {
                go_to(w, who, states::HOVER_AT_HARRY);
            }
        }
        _ => {
            if pose == 3 {
                go_to(w, who, states::GLIDE_AT_HARRY);
            }
        }
    }
}

/// Waiting by Harry while someone holds him (control state 11), its target on the ground where its head aims, stepping toward
/// it. Step 0: with room to fly at 30%, step 2; else the timer 2 seconds, step 1. Step 1: leaving the ground, step 2. Steps 2
/// and 3 stand up into a hover. Blows: a recoil or one from behind 16, stunned or killed 17. Unhurt, on foot: the timer out or
/// Harry past 2, state 10 seeing him, else 13; hovering (posture 2), state 24 seeing him, else 26.
fn wait_by_harry(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let pose = posture(w, who);
    let mut next = 0;
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let distance = w.chars.air_screamers.harry_distance;
    match step(w, who) {
        0 => {
            if !room_to_fly(w, who) || w.random.next_fraction() >= q12(0.7) {
                set_timer(w, who, q12(2.0) as u32);
                set_step(w, who, 1);
            } else {
                set_step(w, who, 2);
            }
        }
        1 => {
            if leaves_ground(w, who) != 0 {
                set_step(w, who, 2);
            }
        }
        2 => {
            if stand_up(w, who, now, anims::STAND_TO_HOVER, 3) {
                next = 1;
            }
        }
        3 => next = 1,
        _ => {}
    }
    target_ground_at_head_target(w, who);
    step_toward_target(w, t, who);
    let hit = take_damage(w, who, q12(1.0));
    if struck_on_foot(w, who, hit) {
        return;
    }
    if next == 0 {
        if timed_out(w, who) || distance > q12(2.0) {
            go_to(w, who, if sees { states::WALK_AT_HARRY } else { states::SEARCH_ON_FOOT });
        }
    } else if pose == 2 {
        go_to(w, who, if sees { states::HOVER_ASIDE } else { states::HOVER_AT_HEAD_TARGET });
    }
}

/// Biting standing (control state 12), turning in place toward its target: the strike (once it stands or walks); blows count
/// 1.2. Blows: a recoil or one from behind 16, stunned or killed 17. Unhurt, once the bite is done: state 11 when it steps
/// aside, else 10.
fn stand_bite(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let (done, cut_short) = strike_steps(w, who, now, on_foot(now), anims::STAND_BITE);
    turn_in_place(w, t, who);
    let hit = take_damage(w, who, q12(1.2));
    if struck_on_foot(w, who, hit) {
        return;
    }
    if done {
        let aside = bites_aside(w, who, cut_short);
        go_to(w, who, if aside { states::WAIT_BY_HARRY } else { states::WALK_AT_HARRY });
    }
}

/// Searching on foot (control state 13), walking to its waypoint. Step 0 sets its target on the ground where its head aims;
/// steps 0 and 1 set the timer to 4 seconds and, with room to fly at 40%, stand up into a hover (step 3), else walk (step 2).
/// Step 2: leaving the ground, step 3; within 0.5 of its target, a new one on the ground within 2 of where its head aims; the
/// timer out, the same and step 1. Steps 3 and 4 stand up into a hover. Blows: a recoil or one from behind 16, stunned or
/// killed 17. Unhurt, on foot: strayed, state 14; seeing Harry, 10; else the timer out and not drawn by him, at 50%, 7.
/// Hovering (posture 2): state 23 seeing him, else 26.
fn search_on_foot(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let sensed = w.chars.air_screamers.sensed;
    let (drawn, sees) = (sensed & DRAWN != 0, sensed & SEES != 0);
    match step(w, who) {
        s @ (0 | 1) => {
            if s == 0 {
                target_ground_at_head_target(w, who);
            }
            set_timer(w, who, q12(4.0) as u32);
            let lifts = room_to_fly(w, who) && w.random.next_fraction() < q12(0.4);
            set_step(w, who, if lifts { 3 } else { 2 });
        }
        2 => {
            if leaves_ground(w, who) != 0 {
                set_step(w, who, 3);
            } else if to_target(w, who) < q12(0.5) {
                let aim = w.chars.list[who].air().head_target;
                target_ground_near(w, who, aim, q12(2.0));
            } else if timed_out(w, who) {
                let aim = w.chars.list[who].air().head_target;
                target_ground_near(w, who, aim, q12(2.0));
                set_step(w, who, 1);
            }
        }
        3 => {
            if stand_up(w, who, now, anims::STAND_TO_HOVER, 4) {
                next = 1;
            }
        }
        4 => next = 1,
        _ => {}
    }
    walk_to_waypoint(w, t, who, false);
    let hit = take_damage(w, who, q12(1.0));
    if struck_on_foot(w, who, hit) {
        return;
    }
    if next == 0 {
        if strayed(w, who) {
            go_to(w, who, states::EVADE_ON_FOOT);
        } else if sees {
            go_to(w, who, states::WALK_AT_HARRY);
        } else if timed_out(w, who) && !drawn && w.random.next_fraction() < q12(0.5) {
            go_to(w, who, states::ROUSED_ON_FOOT);
        }
    } else if pose == 2 {
        go_to(w, who, if sees { states::HOVER_AT_HARRY } else { states::HOVER_AT_HEAD_TARGET });
    }
}

/// Evading on foot (control state 14), walking fast to its waypoint. Step 0 sets its target away from where its head aims;
/// with the way ahead clear and turned from Harry, step 4 to glide; with no room to fly, or Harry 2 or more away and at 60%,
/// the timer 2 seconds (step 1); else step 2 to hover. Step 1, by how it leaves the ground: 1, step 2; 2, step 4; within 2 of
/// its target or stopped by a wall, a new target away; the timer out, step 0. Steps 2 and 3 stand up into a hover, 4 and 5
/// into a glide. Blows: a recoil or one from behind 16, stunned or killed 17. Unhurt, on foot: `evade_end` (10, else 7);
/// hovering (posture 2), state 27; gliding (posture 3), 42.
fn evade_on_foot(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let distance = w.chars.air_screamers.harry_distance;
    let angles = w.chars.air_screamers.harry_angles;
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let target_distance = to_target(w, who);
    let mut nearer = false;
    match step(w, who) {
        0 => {
            nearer = target_evasive(w, who);
            if way_ahead_clear(w, who) && turned_from_harry(w, who, angles, distance) {
                set_step(w, who, 4);
            } else if !room_to_fly(w, who) || (distance >= q12(2.0) && w.random.next_fraction() >= q12(0.4)) {
                set_timer(w, who, q12(2.0) as u32);
                set_step(w, who, 1);
            } else {
                set_step(w, who, 2);
            }
        }
        1 => {
            let leaving = leaves_ground(w, who);
            if leaving == 1 {
                set_step(w, who, 2);
            } else if leaving == 2 {
                set_step(w, who, 4);
            } else if target_distance < q12(2.0) || w.chars.list[who].air().flags & STOPPED != 0 {
                nearer = target_evasive(w, who);
            } else if timed_out(w, who) {
                set_step(w, who, 0);
            }
        }
        2 => {
            if stand_up(w, who, now, anims::STAND_TO_HOVER, 3) {
                next = 1;
            }
        }
        3 => next = 1,
        4 => {
            if stand_up(w, who, now, anims::STAND_TO_GLIDE, 5) {
                next = 2;
            }
        }
        5 => next = 2,
        _ => {}
    }
    walk_to_waypoint(w, t, who, true);
    let hit = take_damage(w, who, q12(1.0));
    if struck_on_foot(w, who, hit) {
        return;
    }
    match next {
        0 => {
            let to = to_target(w, who);
            evade_end(w, who, nearer, sees, distance, to, states::WALK_AT_HARRY, states::ROUSED_ON_FOOT);
        }
        1 => {
            if pose == 2 {
                go_to(w, who, states::EVADE_HOVERING);
            }
        }
        _ => {
            if pose == 3 {
                go_to(w, who, states::EVADE_GLIDING);
            }
        }
    }
}

/// Calming down on foot (control state 15), no longer reeling: its target on the ground 0.5 ahead, settling facing it. Blows: a
/// recoil or one from behind 16, stunned or killed 17. Unhurt: variant 0 walks about (state 4), variants 1 and 3 near the
/// spawn point (5).
fn calm_on_foot(w: &mut World, t: &AirScreamerTables, who: usize) {
    let ahead = heading(w, who);
    target_ground_toward(w, who, q12(0.5), ahead);
    settle_facing_target(w, t, who);
    stop_reeling(w, who);
    let hit = take_damage(w, who, q12(1.0));
    if struck_on_foot(w, who, hit) {
        return;
    }
    after_calming(w, who, states::WALK_ABOUT, states::WALK_NEAR_SPAWN);
}

/// Recoiling on foot (control state 16), settling with its head toward its target. Step 0 sets its target at Harry's edge
/// seeing him, else on the ground 4 toward him, its head aimed there too; steps 1 to 3 recoil, reeling; blows count 0.6. A blow
/// that stuns or kills it goes to state 17; else, once the recoil ends, on to a state on foot (`after_recoil`: 14, 10, 13, 7).
fn recoil_on_foot(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    reel(w, who);
    if step(w, who) == 0 {
        if sees {
            target_harry_edge(w, who);
        } else {
            let toward = heading_to(w.chars.list[who].position, w.harry.position);
            target_ground_toward(w, who, q12(4.0), toward);
            let a = w.chars.list[who].air_mut();
            a.head_target = a.target;
        }
        set_step(w, who, 1);
    }
    let ended = super::cafe::reel_steps(w, who, now, anims::STAND_RECOIL, 1);
    settle_glancing(w, t, who);
    match take_damage(w, who, q12(0.6)) {
        0 | super::cafe::HIT_RECOIL | super::cafe::HIT_REAR => {
            if ended {
                after_recoil(w, who, sees, [states::EVADE_ON_FOOT, states::WALK_AT_HARRY, states::SEARCH_ON_FOOT, states::ROUSED_ON_FOOT]);
            }
        }
        hit => struck(w, who, hit, states::RECOIL_ON_FOOT, states::RECOIL_ON_FOOT, states::STUNNED_ON_FOOT),
    }
}

/// Stunned on foot (control state 17): its stagger into the stun as a recoil (reeling), its moves stunned; blows count 0.6.
/// Once the stagger ends, dying (state 2, intending 1).
fn stunned_on_foot(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    reel(w, who);
    let down = super::cafe::reel_steps(w, who, now, anims::STAND_TO_STUN, 0);
    stunned_moves(w, t, who);
    take_damage(w, who, q12(0.6));
    if down {
        go_to(w, who, states::DYING);
        w.chars.list[who].air_mut().intent = 1;
    }
}
