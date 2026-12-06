// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Air Screamer's control states gliding (33 to 45), on the maps after the café: gliding about and near its spawn point,
//! watchful and roused, eyeing Harry, gliding at him and past him, its scratch, gliding where its head aims, evading, calming
//! down, its recoil and its stun.
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:4581-5017, :5819-6110, :6888-7077 (Version 2), the same in each copy of
//! its code on the player's disc.
//!
//! Fixed numbers, who decided them (the game's own, all): every timer, reach, angle and chance below, each where it is; the
//! rows of the table of forward moves each state takes; the blows' shares (1.2 scratching, 0.6 recoiling or stunned).

use super::appear::{appear_by_box, appear_gliding, appear_out_of_sight, appear_round_harry};
use super::cafe::{HIT_RECOIL, HIT_REAR, go_to, raise, reel_steps, set_timer, strike_steps, struck, take_damage, timed_out, to_target};
use super::flight::moves_when_down;
use super::ground::{chance_of_evading, chance_of_going_at, glide_end, ground_to_land_on, room_to_fly, strayed};
use super::moves::{fly_by_table, hover_glancing, hover_straight, rise_to_target};
use super::route::{beyond, target_toward};
use super::senses::{DRAWN, HEARS, SEES};
use super::steps::{
    after_calming, after_recoil, change_anim, change_over, go_for_harry, harry_free, moves_on, off_harry, off_target,
    quarter_to_head_target, reel, set_step, status, step, stop_reeling,
};
use super::targets::{target_air_at_head_target, target_air_near, target_air_near_spawn, target_evasive, target_harry_edge, target_intercept};
use super::{ATTACK_CRY, SMALL, STOPPED, anims, deg, posture, q12, states};
use crate::World;
use crate::chars::enemy::anim;
use crate::maths::wrap;
use crate::records::maps::AirScreamerTables;

/// A control state gliding, for the frame.
pub(super) fn control(w: &mut World, t: &AirScreamerTables, who: usize, state: u8) {
    match state {
        states::GLIDE => glide(w, t, who),
        states::GLIDE_NEAR_SPAWN => glide_near_spawn(w, t, who),
        states::GLIDE_WATCHFUL => glide_watchful(w, t, who),
        states::GLIDE_ROUSED => glide_roused(w, t, who),
        states::GLIDE_EYEING => glide_eyeing(w, t, who),
        states::GLIDE_AT_HARRY => glide_at_harry(w, t, who),
        states::GLIDE_PAST_HARRY => glide_past_harry(w, t, who),
        states::GLIDE_SCRATCH => glide_scratch(w, t, who),
        states::GLIDE_AT_HEAD_TARGET => glide_at_head_target(w, t, who),
        states::EVADE_GLIDING => evade_gliding(w, t, who),
        states::CALM_GLIDING => calm_gliding(w, t, who),
        states::GLIDE_RECOIL => glide_recoil(w, t, who),
        states::GLIDE_STUNNED => stunned_gliding(w, t, who),
        _ => {}
    }
}

/// What a blow does gliding: a recoil or one from behind 44, stunned or killed 45. Whether it was struck.
fn struck_gliding(w: &mut World, who: usize, hit: i32) -> bool {
    if hit != 0 {
        struck(w, who, hit, states::GLIDE_RECOIL, states::GLIDE_RECOIL, states::GLIDE_STUNNED);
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

/// Steps 0 to 5 of gliding (states 33 and 34), step 0 having set its target (`fresh`). Steps 0 and 1, by how its glide ends
/// (`end`): 2, step 2 to land; 1, or with room to fly on step 0 when a wall stopped it and the target lies within 2 or more than
/// 60 degrees off, step 4 to hover; with ground to land on, on step 0, the target within 4 and 30 degrees and at 70%, step 2; the
/// timer out or within `near` of the target, step 0. Step 2 glides down to a walk (step 3, giving 1), step 4 into a hover (step
/// 5, giving 2); else 0.
fn glide_steps(w: &mut World, who: usize, now: i32, end: i32, fresh: bool, near: i32) -> i32 {
    match step(w, who) {
        0 | 1 => {
            let distance = to_target(w, who);
            let angle = off_target(w, who);
            if end == 2 {
                set_step(w, who, 2);
            } else if end == 1
                || (room_to_fly(w, who)
                    && fresh
                    && w.chars.list[who].air().flags & STOPPED != 0
                    && (distance < q12(2.0) || beyond(angle, deg(60.0))))
            {
                set_step(w, who, 4);
            } else if ground_to_land_on(w, who) && fresh && distance < q12(4.0) && (-341..=341).contains(&angle) && w.random.next_fraction() < q12(0.7) {
                set_step(w, who, 2);
            } else if timed_out(w, who) || distance < near {
                set_step(w, who, 0);
            }
        }
        2 => {
            if change_anim(w, who, now, anims::GLIDE, anims::GLIDE_TO_WALK, 3) {
                return 1;
            }
        }
        3 => return 1,
        4 => {
            if change_anim(w, who, now, anims::GLIDE, anims::GLIDE_TO_HOVER, 5) {
                return 2;
            }
        }
        5 => return 2,
        _ => {}
    }
    0
}

/// Gliding (control state 33), by the table of forward moves (0, 1). Step 64 appears gliding round Harry, 65 by a box, 66 out of
/// his sight, 67 anywhere round him (smaller): each then step 1. Step 0 sets the timer to 5 seconds and its target in the air
/// within 5 of a point 6 ahead (step 1). Steps 0 to 5 glide on (`glide_steps`, back to step 0 within 3 of the target). Blows: a
/// recoil or one from behind 44, stunned or killed 45. Unhurt: sensing Harry while gliding, state 35; walking (posture 1), state 4
/// (6 sensing him); hovering (posture 2), 18 (20 sensing him).
fn glide(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let pose = posture(w, who);
    let sensed = senses(w);
    let end = glide_end(w, who);
    let next = match step(w, who) {
        64 => {
            appear_gliding(w, t, who);
            set_step(w, who, 1);
            0
        }
        65 => {
            appear_by_box(w, t, who);
            set_step(w, who, 1);
            0
        }
        66 => {
            appear_out_of_sight(w, t, who);
            set_step(w, who, 1);
            0
        }
        67 => {
            appear_round_harry(w, t, who);
            set_step(w, who, 1);
            raise(w, who, SMALL);
            0
        }
        s => {
            if s == 0 {
                set_timer(w, who, q12(5.0) as u32);
                let ahead = heading(w, who);
                target_toward(w, who, q12(6.0), ahead);
                let target = w.chars.list[who].air().target;
                target_air_near(w, who, target, q12(5.0));
                set_step(w, who, 1);
            }
            glide_steps(w, who, now, end, s == 0, q12(3.0))
        }
    };
    fly_by_table(w, t, who, 0, 1);
    let hit = take_damage(w, who, q12(1.0));
    if struck_gliding(w, who, hit) {
        return;
    }
    match next {
        0 => {
            if sensed != 0 {
                go_to(w, who, states::GLIDE_WATCHFUL);
            }
        }
        1 => {
            if pose == 1 {
                go_to(w, who, if sensed == 0 { states::WALK_ABOUT } else { states::WATCHFUL_ON_FOOT });
            }
        }
        _ => {
            if pose == 2 {
                go_to(w, who, if sensed == 0 { states::HOVER_ABOUT } else { states::HOVER_WATCHFUL });
            }
        }
    }
}

/// Gliding near its spawn point (control state 34), by the table of forward moves (0, 1). Step 0 sets the timer to 5 seconds and
/// its target in the air round its spawn point (step 1). Steps 0 to 5 glide on (`glide_steps`, back to step 0 within 2 of the
/// target). Blows: a recoil or one from behind 44, stunned or killed 45. Unhurt: sensing Harry while gliding, state 35; walking
/// (posture 1), state 5 (6 sensing him); hovering (posture 2), 19 (20 sensing him).
fn glide_near_spawn(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let pose = posture(w, who);
    let sensed = senses(w);
    let end = glide_end(w, who);
    let fresh = step(w, who) == 0;
    if fresh {
        set_timer(w, who, q12(5.0) as u32);
        target_air_near_spawn(w, who);
        set_step(w, who, 1);
    }
    let next = glide_steps(w, who, now, end, fresh, q12(2.0));
    fly_by_table(w, t, who, 0, 1);
    let hit = take_damage(w, who, q12(1.0));
    if struck_gliding(w, who, hit) {
        return;
    }
    match next {
        0 => {
            if sensed != 0 {
                go_to(w, who, states::GLIDE_WATCHFUL);
            }
        }
        1 => {
            if pose == 1 {
                go_to(w, who, if sensed != 0 { states::WATCHFUL_ON_FOOT } else { states::WALK_NEAR_SPAWN });
            }
        }
        _ => {
            if pose == 2 {
                go_to(w, who, if sensed != 0 { states::HOVER_WATCHFUL } else { states::HOVER_NEAR_SPAWN });
            }
        }
    }
}

/// Watchful gliding (control state 35), by the table of forward moves (0, 2). Steps 0 and 1 (0 setting the timer to 6 seconds)
/// set its target in the air within 2 of where its head aims, then glide on (step 2), or with room to fly at 10% go into a hover
/// (step 8). Steps 2 and 3, by how its glide ends: 2, step 4; 1, step 8; the timer out, step 0 (from step 2 deciding); within 1
/// of its target, step 1; sensing Harry, step 3, and when his noise is over 32 its target 2 ahead a quarter of the way toward
/// where its head aims, the timer 6 seconds again. Steps 4 to 7 glide down to a walk, 8 to 11 into a hover (`change_over`, roused
/// by his drawing it or its seeing him). Blows: a recoil or one from behind 44, stunned or killed 45. Unhurt, gliding: drawn by
/// Harry or seeing him, state 36; else deciding and moving on, state 43. Walking (posture 1): state 6, 7 roused. Hovering (posture
/// 2): state 20, 21 roused.
fn glide_watchful(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let noise = w.chars.air_screamers.harry_noise;
    let sensed = senses(w);
    let alerted = sensed & (DRAWN | SEES) != 0;
    let end = glide_end(w, who);
    let ready = now == anim(anims::GLIDE, true);
    match step(w, who) {
        s @ (0 | 1) => {
            if s == 0 {
                set_timer(w, who, q12(6.0) as u32);
            }
            let aim = w.chars.list[who].air().head_target;
            target_air_near(w, who, aim, q12(2.0));
            let hovers = room_to_fly(w, who) && w.random.next_fraction() < q12(0.1);
            set_step(w, who, if hovers { 8 } else { 2 });
        }
        s @ (2 | 3) => {
            if end == 2 {
                set_step(w, who, 4);
            } else if end == 1 {
                set_step(w, who, 8);
            } else if timed_out(w, who) {
                if s == 2 {
                    next = 1;
                }
                set_step(w, who, 0);
            } else if to_target(w, who) < q12(1.0) {
                set_step(w, who, 1);
            } else if sensed != 0 {
                set_step(w, who, 3);
                if noise > 32 {
                    let toward = quarter_to_head_target(w, who);
                    target_toward(w, who, q12(2.0), toward);
                    set_timer(w, who, q12(6.0) as u32);
                }
            }
        }
        4..=7 => next = change_over(w, who, 4, ready, anims::GLIDE_TO_WALK, alerted, alerted, 2),
        8..=11 => next = change_over(w, who, 8, ready, anims::GLIDE_TO_HOVER, alerted, alerted, 4),
        _ => {}
    }
    fly_by_table(w, t, who, 0, 2);
    let hit = take_damage(w, who, q12(1.0));
    if struck_gliding(w, who, hit) {
        return;
    }
    match next {
        0 | 1 => {
            if alerted {
                go_to(w, who, states::GLIDE_ROUSED);
            } else if next == 1 && moves_on(w, who) {
                go_to(w, who, states::CALM_GLIDING);
            }
        }
        2 | 3 => {
            if pose == 1 {
                go_to(w, who, if next == 2 { states::WATCHFUL_ON_FOOT } else { states::ROUSED_ON_FOOT });
            }
        }
        _ => {
            if pose == 2 {
                go_to(w, who, if next == 4 { states::HOVER_WATCHFUL } else { states::HOVER_ROUSED });
            }
        }
    }
}

/// Roused gliding (control state 36), by the table of forward moves (1, 1). Steps 0 and 1 set the timer to 6 seconds and its
/// target in the air within 3 of where its head aims (step 2); step 0 first, with room to fly, turns into a hover one time in ten (step 8; the
/// original rolled for it and went to step 2 regardless, fixed, listed in the differences). Steps 2 and 3, by how its glide ends: 2, step 4; 1, step 8; within 1 of its target, step 0 (from
/// step 2 deciding); the timer out, step 1; sensing Harry, step 3, and when his noise is over 32 its target 3 ahead a quarter of
/// the way toward where its head aims, the timer 6 seconds again. Steps 4 to 7 glide down to a walk, 8 to 11 into a hover
/// (`change_over`: roused when he draws it or it hears him, sooner sensing him at all). Blows: a recoil or one from behind 44,
/// stunned or killed 45. Unhurt, gliding: seeing Harry, state 37; else deciding and moving on, state 35. Walking (posture 1):
/// state 8 seeing him, else 6 (7 roused). Hovering (posture 2): state 22 seeing him, else 20 (21 roused).
fn glide_roused(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let noise = w.chars.air_screamers.harry_noise;
    let sensed = senses(w);
    let sees = sensed & SEES != 0;
    let choice = sensed & (HEARS | DRAWN) != 0;
    let end = glide_end(w, who);
    let ready = now == anim(anims::GLIDE, true);
    match step(w, who) {
        s @ (0 | 1) => {
            let hovers = s == 0 && room_to_fly(w, who) && w.random.next_fraction() < q12(0.1);
            set_timer(w, who, q12(6.0) as u32);
            let aim = w.chars.list[who].air().head_target;
            target_air_near(w, who, aim, q12(3.0));
            set_step(w, who, if hovers { 8 } else { 2 });
        }
        s @ (2 | 3) => {
            if end == 2 {
                set_step(w, who, 4);
            } else if end == 1 {
                set_step(w, who, 8);
            } else if to_target(w, who) < q12(1.0) {
                if s == 2 {
                    next = 1;
                }
                set_step(w, who, 0);
            } else if timed_out(w, who) {
                set_step(w, who, 1);
            } else if sensed != 0 {
                set_step(w, who, 3);
                if noise > 32 {
                    let toward = quarter_to_head_target(w, who);
                    target_toward(w, who, q12(3.0), toward);
                    set_timer(w, who, q12(6.0) as u32);
                }
            }
        }
        4..=7 => next = change_over(w, who, 4, ready, anims::GLIDE_TO_WALK, choice, sensed != 0, 2),
        8..=11 => next = change_over(w, who, 8, ready, anims::GLIDE_TO_HOVER, choice, sensed != 0, 4),
        _ => {}
    }
    fly_by_table(w, t, who, 1, 1);
    let hit = take_damage(w, who, q12(1.0));
    if struck_gliding(w, who, hit) {
        return;
    }
    match next {
        0 | 1 => {
            if sees {
                go_to(w, who, states::GLIDE_EYEING);
            } else if next == 1 && moves_on(w, who) {
                go_to(w, who, states::GLIDE_WATCHFUL);
            }
        }
        2 | 3 => {
            if pose == 1 {
                let calm = if next == 2 { states::WATCHFUL_ON_FOOT } else { states::ROUSED_ON_FOOT };
                go_to(w, who, if sees { states::EYEING_ON_FOOT } else { calm });
            }
        }
        _ => {
            if pose == 2 {
                let calm = if next == 4 { states::HOVER_WATCHFUL } else { states::HOVER_ROUSED };
                go_to(w, who, if sees { states::HOVER_EYEING } else { calm });
            }
        }
    }
}

/// Eyeing Harry gliding (control state 37), by the table of forward moves (2, 0). Steps 0 and 1 (0 setting the timer to 2 seconds,
/// reeling, and deciding at the end) set its target in the air within 4 of where its head aims (step 2). Step 2, by how its glide
/// ends: 2, step 3; 1, step 5; the timer out, step 0; within 1 of its target, step 1. Step 3 glides down to a walk (step 4), step
/// 5 into a hover (step 6). Blows: a recoil or one from behind 44, stunned or killed 45. Unhurt: not seeing Harry, state 36;
/// deciding, it goes for him (38 at `chance_of_going_at`, 0.2 more facing him within 22.5 degrees from 4 to 8 away; 42 at
/// `chance_of_evading`); walking (posture 1), state 8; hovering (posture 2), state 22.
fn glide_eyeing(w: &mut World, t: &AirScreamerTables, who: usize) {
    let mut next = 0;
    let now = status(w, who);
    let pose = posture(w, who);
    let distance = w.chars.air_screamers.harry_distance;
    let angles = w.chars.air_screamers.harry_angles;
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let end = glide_end(w, who);
    match step(w, who) {
        s @ (0 | 1) => {
            if s == 0 {
                next = 1;
                set_timer(w, who, q12(2.0) as u32);
                reel(w, who);
            }
            let aim = w.chars.list[who].air().head_target;
            target_air_near(w, who, aim, q12(4.0));
            set_step(w, who, 2);
        }
        2 => {
            if end == 2 {
                set_step(w, who, 3);
            } else if end == 1 {
                set_step(w, who, 5);
            } else if timed_out(w, who) {
                set_step(w, who, 0);
            } else if to_target(w, who) < q12(1.0) {
                set_step(w, who, 1);
            }
        }
        3 => {
            if change_anim(w, who, now, anims::GLIDE, anims::GLIDE_TO_WALK, 4) {
                next = 2;
            }
        }
        4 => next = 2,
        5 => {
            if change_anim(w, who, now, anims::GLIDE, anims::GLIDE_TO_HOVER, 6) {
                next = 3;
            }
        }
        6 => next = 3,
        _ => {}
    }
    fly_by_table(w, t, who, 2, 0);
    let hit = take_damage(w, who, q12(1.0));
    if struck_gliding(w, who, hit) {
        return;
    }
    match next {
        0 => {
            if !sees {
                go_to(w, who, states::GLIDE_ROUSED);
            }
        }
        1 => {
            let mut close = chance_of_going_at(w, who, distance);
            let wide = chance_of_evading(w, who, distance);
            if (-256..256).contains(&off_harry(w, who, angles)) && distance > q12(4.0) && distance < q12(8.0) {
                close += q12(0.2);
            }
            go_for_harry(w, who, close, wide, states::GLIDE_AT_HARRY, states::EVADE_GLIDING);
        }
        2 => {
            if pose == 1 {
                go_to(w, who, states::EYEING_ON_FOOT);
            }
        }
        _ => {
            if pose == 2 {
                go_to(w, who, states::HOVER_EYEING);
            }
        }
    }
}

/// Gliding at Harry (control state 38), its target where it meets him (each frame), by the table of forward moves (2, 0). Step 0,
/// with his distance plus up to 4 at random: with room to fly, that within 3 and at 20%, step 4 to hover, else step 1; the timer 4
/// seconds. Step 1, by how its glide ends: 2, step 2 to land; 1, step 4; within 0.2 of its target's height, meeting him in 0.35 to
/// 0.55 seconds and within 11.25 degrees of facing the target, it strikes; more than 90 degrees off the target within 4, it passes;
/// the timer out, step 0. Step 2 glides down to a walk (step 3), step 4 to a hover (step 5). Blows: a recoil or one from behind
/// 44, stunned or killed 45. Unhurt: on its way or passing, strayed state 42, else not seeing him 41, seeing him and passing 39;
/// striking, Harry free and still gliding, state 40; walking (posture 1), its target at his edge, state 10; hovering (posture 2),
/// state 23.
fn glide_at_harry(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let harry_distance = w.chars.air_screamers.harry_distance;
    let end = glide_end(w, who);
    let meet_in = target_intercept(w, who);
    match step(w, who) {
        0 => {
            let distance = harry_distance.wrapping_add(w.random.next_fraction() * 4);
            let hover = room_to_fly(w, who) && distance < q12(3.0) && w.random.next_fraction() < q12(0.2);
            set_step(w, who, if hover { 4 } else { 1 });
            set_timer(w, who, q12(4.0) as u32);
        }
        1 => {
            let c = &w.chars.list[who];
            let climb = c.air().target[1].wrapping_sub(c.position[1]);
            let distance = to_target(w, who);
            let angle = off_target(w, who);
            if end == 2 {
                set_step(w, who, 2);
            } else if end == 1 {
                set_step(w, who, 4);
            } else if (-0x333..=0x333).contains(&climb) && meet_in > 0x599 && meet_in < 0x8CD && (-0x80..=0x80).contains(&angle) {
                next = 1;
            } else if beyond(angle, 0x400) && distance < q12(4.0) {
                next = 2;
            } else if timed_out(w, who) {
                set_step(w, who, 0);
            }
        }
        2 => {
            if change_anim(w, who, now, anims::GLIDE, anims::GLIDE_TO_WALK, 3) {
                next = 3;
            }
        }
        3 => next = 3,
        4 => {
            if change_anim(w, who, now, anims::GLIDE, anims::GLIDE_TO_HOVER, 5) {
                next = 4;
            }
        }
        5 => next = 4,
        _ => {}
    }
    fly_by_table(w, t, who, 2, 0);
    let hit = take_damage(w, who, q12(1.0));
    if struck_gliding(w, who, hit) {
        return;
    }
    match next {
        0 | 2 => {
            if strayed(w, who) {
                go_to(w, who, states::EVADE_GLIDING);
            } else if !sees {
                go_to(w, who, states::GLIDE_AT_HEAD_TARGET);
            } else if next == 2 {
                go_to(w, who, states::GLIDE_PAST_HARRY);
            }
        }
        1 => {
            if harry_free(w) && now == anim(anims::GLIDE, true) {
                go_to(w, who, states::GLIDE_SCRATCH);
            }
        }
        3 => {
            if pose == 1 {
                target_harry_edge(w, who);
                go_to(w, who, states::WALK_AT_HARRY);
            }
        }
        _ => {
            if pose == 2 {
                go_to(w, who, states::HOVER_AT_HARRY);
            }
        }
    }
}

/// Gliding past Harry (control state 39), by the table of forward moves (2, 0). Step 0 tries an evasive target, then sets its
/// target ahead between its heading and the angles to Harry (give or take 22.5 degrees at random): 6 off when he is farther than
/// 6, 12 less his distance from 2 to 6, 10 nearer, plus up to 2 at random; the timer 5 seconds (step 1). Step 1, by how its glide
/// ends: 2, step 2 to land; 1, step 4 to hover; within 2 of its target (as the frame began), more than 90 degrees off it or the
/// timer out, it has passed. Step 2 glides down to a walk (step 3), step 4 to a hover (step 5). Blows: a recoil or one from behind
/// 44, stunned or killed 45. Unhurt, gliding: seeing Harry farther than 7, state 38; passed, state 41 (intending 2 unless 3);
/// walking (posture 1), state 13; hovering (posture 2), state 26.
fn glide_past_harry(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let harry_distance = w.chars.air_screamers.harry_distance;
    let harry_angles = w.chars.air_screamers.harry_angles;
    let distance = to_target(w, who);
    let angle = off_target(w, who);
    let end = glide_end(w, who);
    match step(w, who) {
        0 => {
            target_evasive(w, who);
            let mut reach = if harry_distance > q12(6.0) {
                q12(6.0)
            } else if harry_distance > q12(2.0) {
                q12(12.0) - harry_distance
            } else {
                q12(10.0)
            };
            reach += w.random.next_fraction() * 2;
            let own = heading(w, who);
            let between = (wrap(harry_angles.wrapping_add(0x800).wrapping_sub(own)) / 2).wrapping_add(own);
            let swing = (w.random.next_fraction() - 0x800) / 8;
            target_toward(w, who, reach, between.wrapping_add(swing));
            set_timer(w, who, q12(5.0) as u32);
            set_step(w, who, 1);
        }
        1 => {
            if end == 2 {
                set_step(w, who, 2);
            } else if end == 1 {
                set_step(w, who, 4);
            } else if distance < q12(2.0) || beyond(angle, 0x400) || timed_out(w, who) {
                next = 1;
            }
        }
        2 => {
            if change_anim(w, who, now, anims::GLIDE, anims::GLIDE_TO_WALK, 3) {
                next = 2;
            }
        }
        3 => next = 2,
        4 => {
            if change_anim(w, who, now, anims::GLIDE, anims::GLIDE_TO_HOVER, 5) {
                next = 3;
            }
        }
        5 => next = 3,
        _ => {}
    }
    fly_by_table(w, t, who, 2, 0);
    let hit = take_damage(w, who, q12(1.0));
    if struck_gliding(w, who, hit) {
        return;
    }
    match next {
        0 | 1 => {
            if sees && harry_distance > q12(7.0) {
                go_to(w, who, states::GLIDE_AT_HARRY);
            } else if next == 1 {
                if w.chars.list[who].air().intent != 3 {
                    w.chars.list[who].air_mut().intent = 2;
                }
                go_to(w, who, states::GLIDE_AT_HEAD_TARGET);
            }
        }
        2 => {
            if pose == 1 {
                go_to(w, who, states::SEARCH_ON_FOOT);
            }
        }
        _ => {
            if pose == 2 {
                go_to(w, who, states::HOVER_AT_HEAD_TARGET);
            }
        }
    }
}

/// Scratching from a glide (control state 40): the strike (`GLIDE_SCRATCH` from `GLIDE`), its target where it meets Harry, rising
/// or sinking to it; blows count 1.2. Blows: a recoil or one from behind 44, stunned or killed 45. Unhurt, once the scratch is
/// done: cut short while intending 5 (then 1), state 42; else 39.
fn glide_scratch(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let (done, cut_short) = strike_steps(w, who, now, now == anim(anims::GLIDE, true), anims::GLIDE_SCRATCH);
    target_intercept(w, who);
    rise_to_target(w, t, who);
    let hit = take_damage(w, who, q12(1.2));
    if struck_gliding(w, who, hit) {
        return;
    }
    if done {
        if w.chars.list[who].air().intent == 5 && cut_short {
            w.chars.list[who].air_mut().intent = 1;
            go_to(w, who, states::EVADE_GLIDING);
        } else {
            go_to(w, who, states::GLIDE_PAST_HARRY);
        }
    }
}

/// Gliding where its head aims (control state 41), by the table of forward moves (1, 0). Steps 0 and 1 (0 setting its target in
/// the air where its head aims) set the timer to 4 seconds (step 2). Step 2, by how its glide ends: 2, step 3 to land; 1, step 5
/// to hover; within 0.5 of its target, with room to fly at 30% step 5, else it is there; within 4 and more than 90 degrees off,
/// it passes; then the timer out, its target in the air within 2.5 of where its head aims (step 1). Step 3 glides down to a walk
/// (step 4), step 5 to a hover (step 6). Blows: a recoil or one from behind 44, stunned or killed 45. Unhurt, gliding: strayed
/// state 42; seeing Harry 38; passing 39; there 36. Walking (posture 1): state 10 seeing him, else 13. Hovering (posture 2): 23
/// seeing him, else 26.
fn glide_at_head_target(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let end = glide_end(w, who);
    match step(w, who) {
        s @ (0 | 1) => {
            if s == 0 {
                target_air_at_head_target(w, who);
            }
            set_timer(w, who, q12(4.0) as u32);
            set_step(w, who, 2);
        }
        2 => {
            let distance = to_target(w, who);
            let angle = off_target(w, who);
            if end == 2 {
                set_step(w, who, 3);
            } else if end == 1 {
                set_step(w, who, 5);
            } else if distance < q12(0.5) {
                if room_to_fly(w, who) && w.random.next_fraction() < q12(0.3) {
                    set_step(w, who, 5);
                } else {
                    next = 1;
                }
            } else if distance < q12(4.0) && beyond(angle, 0x400) {
                next = 2;
            }
            if timed_out(w, who) {
                let aim = w.chars.list[who].air().head_target;
                target_air_near(w, who, aim, q12(2.5));
                set_step(w, who, 1);
            }
        }
        3 => {
            if change_anim(w, who, now, anims::GLIDE, anims::GLIDE_TO_WALK, 4) {
                next = 3;
            }
        }
        4 => next = 3,
        5 => {
            if change_anim(w, who, now, anims::GLIDE, anims::GLIDE_TO_HOVER, 6) {
                next = 4;
            }
        }
        6 => next = 4,
        _ => {}
    }
    fly_by_table(w, t, who, 1, 0);
    let hit = take_damage(w, who, q12(1.0));
    if struck_gliding(w, who, hit) {
        return;
    }
    match next {
        0..=2 => {
            if strayed(w, who) {
                go_to(w, who, states::EVADE_GLIDING);
            } else if sees {
                go_to(w, who, states::GLIDE_AT_HARRY);
            } else if next == 2 {
                go_to(w, who, states::GLIDE_PAST_HARRY);
            } else if next == 1 {
                go_to(w, who, states::GLIDE_ROUSED);
            }
        }
        3 => {
            if pose == 1 {
                go_to(w, who, if sees { states::WALK_AT_HARRY } else { states::SEARCH_ON_FOOT });
            }
        }
        _ => {
            if pose == 2 {
                go_to(w, who, if sees { states::HOVER_AT_HARRY } else { states::HOVER_AT_HEAD_TARGET });
            }
        }
    }
}

/// Evading gliding (control state 42), by the table of forward moves (2, 0). Step 0 sets its target away; with no room to fly, or
/// Harry 30 degrees or more off its heading, the timer 2 seconds (step 1), else step 4 to hover. Step 1, by how its glide ends: 2,
/// step 2 to land; 1, step 4; within 2 of its target or stopped by a wall, a new target away; the timer out, step 0. Step 2 glides
/// down to a walk (step 3), step 4 into a hover (step 5). Blows: a recoil or one from behind 44, stunned or killed 45. Unhurt,
/// gliding: a new target away, or Harry near (within 4, or 15 seeing him) and it within 1.5 of its target, state 38 at him
/// (intending 3, its cry); Harry farther than 30 and it within 1 of its target, state 36. Walking (posture 1): state 14. Hovering
/// (posture 2): state 27.
fn evade_gliding(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let harry_distance = w.chars.air_screamers.harry_distance;
    let harry_angles = w.chars.air_screamers.harry_angles;
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let mut distance = to_target(w, who);
    let end = glide_end(w, who);
    let mut evaded = false;
    match step(w, who) {
        0 => {
            evaded = target_evasive(w, who);
            distance = to_target(w, who);
            let off = off_harry(w, who, harry_angles);
            if !room_to_fly(w, who) || !(-341..341).contains(&off) {
                set_timer(w, who, q12(2.0) as u32);
                set_step(w, who, 1);
            } else {
                set_step(w, who, 4);
            }
        }
        1 => {
            if end == 2 {
                set_step(w, who, 2);
            } else if end == 1 {
                set_step(w, who, 4);
            } else if distance < q12(2.0) || w.chars.list[who].air().flags & STOPPED != 0 {
                evaded = target_evasive(w, who);
            } else if timed_out(w, who) {
                set_step(w, who, 0);
            }
        }
        2 => {
            if change_anim(w, who, now, anims::GLIDE, anims::GLIDE_TO_WALK, 3) {
                next = 1;
            }
        }
        3 => next = 1,
        4 => {
            if change_anim(w, who, now, anims::GLIDE, anims::GLIDE_TO_HOVER, 5) {
                next = 2;
            }
        }
        5 => next = 2,
        _ => {}
    }
    fly_by_table(w, t, who, 2, 0);
    let hit = take_damage(w, who, q12(1.0));
    if struck_gliding(w, who, hit) {
        return;
    }
    match next {
        0 => {
            let near = (sees && harry_distance < q12(15.0)) || harry_distance < q12(4.0);
            if evaded || (near && distance < q12(1.5)) {
                go_to(w, who, states::GLIDE_AT_HARRY);
                w.chars.list[who].air_mut().intent = 3;
                raise(w, who, ATTACK_CRY);
            } else if harry_distance > q12(30.0) && distance < q12(1.0) {
                go_to(w, who, states::GLIDE_ROUSED);
            }
        }
        1 => {
            if pose == 1 {
                go_to(w, who, states::EVADE_ON_FOOT);
            }
        }
        _ => {
            if pose == 2 {
                go_to(w, who, states::EVADE_HOVERING);
            }
        }
    }
}

/// Calming down gliding (control state 43): its target 0.5 straight ahead, by the table of forward moves (1, 1), no longer reeling.
/// Blows: a recoil or one from behind 44, stunned or killed 45. Unhurt: back to gliding (state 33) for the plain variant, near its
/// spawn point (34) for variants 1 and 3.
fn calm_gliding(w: &mut World, t: &AirScreamerTables, who: usize) {
    let ahead = heading(w, who);
    target_toward(w, who, q12(0.5), ahead);
    fly_by_table(w, t, who, 1, 1);
    stop_reeling(w, who);
    match take_damage(w, who, q12(1.0)) {
        0 => after_calming(w, who, states::GLIDE, states::GLIDE_NEAR_SPAWN),
        hit => struck(w, who, hit, states::GLIDE_RECOIL, states::GLIDE_RECOIL, states::GLIDE_STUNNED),
    }
}

/// Recoiling gliding (control state 44): its recoil, reeling, hovering and glancing at its target; blows count 0.6. A blow that
/// stuns or kills it goes to state 45; else, once the recoil ends, on to a gliding state (`after_recoil`: 42, 38, 41, 36).
fn glide_recoil(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    reel(w, who);
    let ended = reel_steps(w, who, now, anims::GLIDE_RECOIL, 0);
    hover_glancing(w, t, who);
    match take_damage(w, who, q12(0.6)) {
        0 | HIT_RECOIL | HIT_REAR => {
            if ended {
                after_recoil(w, who, sees, [states::EVADE_GLIDING, states::GLIDE_AT_HARRY, states::GLIDE_AT_HEAD_TARGET, states::GLIDE_ROUSED]);
            }
        }
        hit => struck(w, who, hit, states::GLIDE_RECOIL, states::GLIDE_RECOIL, states::GLIDE_STUNNED),
    }
}

/// Stunned while gliding (control state 45): its fall from the glide into the stun as a recoil, reeling, hovering straight in its
/// glide posture (3), else its moves when down; blows count 0.6. Once the fall ends, dying (state 2, intending 1).
fn stunned_gliding(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    reel(w, who);
    let down = reel_steps(w, who, now, anims::GLIDE_TO_STUN, 0);
    if posture(w, who) == 3 {
        hover_straight(w, t, who);
    } else {
        moves_when_down(w, t, who);
    }
    take_damage(w, who, q12(0.6));
    if down {
        go_to(w, who, states::DYING);
        w.chars.list[who].air_mut().intent = 1;
    }
}
