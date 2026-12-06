// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Air Screamer's control states in a hover (18 to 32), on the maps after the café: hovering about, watchful and roused,
//! eyeing Harry and flying at him, its hovering bite, standing aside while he is held, evading, calming down, its recoil, the
//! blow from behind, flitting about, its stun.
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:4029-4463, :4557-4579, :5446-5817, :6727-6886 (Version 2), the same in
//! each copy of its code on the player's disc.
//!
//! Fixed numbers, who decided them (the game's own, all): every timer, reach, angle and chance below, each where it is; the
//! blows' shares (1.2 biting, 0.6 recoiling or stunned).

use super::appear::appear_flying;
use super::cafe::{HIT_RECOIL, HIT_REAR, go_to, raise, reel_steps, set_timer, strike_steps, struck, take_damage, timed_out, to_target};
use super::flight::{fly_to_waypoint, glance_at_target, glide_toward_target, hover_still, hover_toward_target, turn_to_target};
use super::ground::{chance_of_evading, chance_of_going_at, ground_to_land_on, has_landed, strayed, way_ahead_clear};
use super::moves::drift_toward_target;
use super::route::{target_by_harry, target_toward};
use super::senses::{DRAWN, HEARS, SEES};
use super::steps::{
    after_calming, after_recoil, bites_aside, change_anim, change_over, evade_end, go_for_harry, harry_free, moves_on, off_target,
    quarter_to_head_target, reel, set_status, set_step, status, step, stop_reeling, touched_down, turned_from_harry,
};
use super::targets::{target_air_at_head_target, target_air_near, target_evasive, target_harry_edge, target_high_near_spawn};
use super::{CRY, STOPPED, anims, deg, heading_to, mul, posture, q12, states};
use crate::World;
use crate::chars::enemy::anim;
use crate::maths::wrap;
use crate::records::maps::AirScreamerTables;

/// A control state in a hover, for the frame.
pub(super) fn control(w: &mut World, t: &AirScreamerTables, who: usize, state: u8) {
    match state {
        states::HOVER_ABOUT => hover_about(w, t, who),
        states::HOVER_NEAR_SPAWN => hover_near_spawn(w, t, who),
        states::HOVER_WATCHFUL => hover_watchful(w, t, who),
        states::HOVER_ROUSED => hover_roused(w, t, who),
        states::HOVER_EYEING => hover_eyeing(w, t, who),
        states::HOVER_AT_HARRY => hover_at_harry(w, t, who),
        states::HOVER_ASIDE => hover_aside(w, t, who),
        states::HOVER_BITE => hover_bite(w, t, who),
        states::HOVER_AT_HEAD_TARGET => hover_at_head_target(w, t, who),
        states::EVADE_HOVERING => evade_hovering(w, t, who),
        states::CALM_HOVERING => calm_hovering(w, t, who),
        states::HOVER_RECOIL => hover_recoil(w, t, who),
        states::HOVER_STRUCK_BEHIND => hover_struck_from_behind(w, t, who),
        states::FLIT_HOVERING => flit_hovering(w, t, who),
        states::HOVER_STUNNED => hover_stunned(w, t, who),
        _ => {}
    }
}

/// What a blow does in a hover: a recoil 29, from behind 30, stunned or killed 32. Whether it was struck.
fn struck_hovering(w: &mut World, who: usize, hit: i32) -> bool {
    if hit != 0 {
        struck(w, who, hit, states::HOVER_RECOIL, states::HOVER_STRUCK_BEHIND, states::HOVER_STUNNED);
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

/// Steps 1 and 2 of hovering about (states 18 and 19): step 1 sets the timer to 6 seconds (step 2). Landed, step 3; else
/// within `near` of its target and 5 degrees of facing it, or stopped by a wall, a new target (step 0); the timer out, step 1;
/// on step 1, the way ahead clear and the target farther than `far`, step 5 to glide, or with ground to land on, the target
/// within `land_within` and a chance of `land_chance`, step 3 to land.
#[allow(clippy::too_many_arguments)]
fn hover_on(w: &mut World, who: usize, landed: bool, near: i32, far: i32, land_within: i32, land_chance: i32) {
    let fresh = step(w, who) == 1;
    if fresh {
        set_timer(w, who, q12(6.0) as u32);
        set_step(w, who, 2);
    }
    let distance = to_target(w, who);
    let angle = off_target(w, who);
    if landed {
        set_step(w, who, 3);
    } else if (distance < near && (-56..=56).contains(&angle)) || w.chars.list[who].air().flags & STOPPED != 0 {
        set_step(w, who, 0);
    } else if timed_out(w, who) {
        set_step(w, who, 1);
    } else if fresh {
        if way_ahead_clear(w, who) && distance > far {
            set_step(w, who, 5);
        } else if ground_to_land_on(w, who) && distance < land_within && w.random.next_fraction() < land_chance {
            set_step(w, who, 3);
        }
    }
}

/// Hovering about (control state 18), flying to its waypoint. Step 64 appears flying round Harry; step 0 sets its target 5
/// ahead in the air within 4 of there; steps 1 and 2 hover on (within 1, past 7, within 3 at 70%); step 3 comes down from its
/// hover (step 4), step 5 glides off (step 6). Blows: a recoil 29, from behind 30, stunned or killed 32. Unhurt: sensing Harry
/// while hovering, state 20; come down to stand or walk, state 4 (6 sensing him); in its glide posture (3), the glide (35
/// sensing him).
fn hover_about(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let sensed = senses(w);
    let landed = has_landed(w, who);
    match step(w, who) {
        64 => {
            appear_flying(w, who);
            set_step(w, who, 1);
        }
        0 => {
            let ahead = heading(w, who);
            target_toward(w, who, q12(5.0), ahead);
            let target = w.chars.list[who].air().target;
            target_air_near(w, who, target, q12(4.0));
            set_step(w, who, 1);
        }
        1 | 2 => hover_on(w, who, landed, q12(1.0), q12(7.0), q12(3.0), q12(0.7)),
        3 => {
            if change_anim(w, who, now, anims::HOVER, anims::HOVER_CONSTANT, 4) {
                next = 1;
            }
        }
        4 => next = 1,
        5 => {
            if change_anim(w, who, now, anims::HOVER, anims::HOVER_TO_GLIDE, 6) {
                next = 2;
            }
        }
        6 => next = 2,
        _ => {}
    }
    fly_to_waypoint(w, t, who);
    let hit = take_damage(w, who, q12(1.0));
    if struck_hovering(w, who, hit) {
        return;
    }
    match next {
        0 => {
            if sensed != 0 {
                go_to(w, who, states::HOVER_WATCHFUL);
            }
        }
        1 => {
            if touched_down(w, who, now) {
                go_to(w, who, if sensed == 0 { states::WALK_ABOUT } else { states::WATCHFUL_ON_FOOT });
            }
        }
        _ => {
            if pose == 3 {
                go_to(w, who, if sensed == 0 { states::GLIDE } else { states::GLIDE_WATCHFUL });
            }
        }
    }
}

/// Hovering near its spawn (control state 19), flying to its waypoint. Step 0 sets its target high near its spawn; steps 1 and
/// 2 hover on (within 0.5, past 6, within 2 at 50%); step 3 comes down from its hover (step 4), step 5 stands up into a glide
/// (step 6). Blows: a recoil 29, from behind 30, stunned or killed 32. Unhurt: sensing Harry while hovering, state 20; come
/// down to stand or walk, state 5 (6 sensing him); in its glide posture (3), state 34 (35 sensing him).
fn hover_near_spawn(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let sensed = senses(w);
    let landed = has_landed(w, who);
    match step(w, who) {
        0 => {
            target_high_near_spawn(w, who);
            set_step(w, who, 1);
        }
        1 | 2 => hover_on(w, who, landed, q12(0.5), q12(6.0), q12(2.0), q12(0.5)),
        3 => {
            if change_anim(w, who, now, anims::HOVER, anims::HOVER_CONSTANT, 4) {
                next = 1;
            }
        }
        4 => next = 1,
        5 => {
            if change_anim(w, who, now, anims::HOVER, anims::STAND_TO_GLIDE, 6) {
                next = 2;
            }
        }
        6 => next = 2,
        _ => {}
    }
    fly_to_waypoint(w, t, who);
    let hit = take_damage(w, who, q12(1.0));
    if struck_hovering(w, who, hit) {
        return;
    }
    match next {
        0 => {
            if sensed != 0 {
                go_to(w, who, states::HOVER_WATCHFUL);
            }
        }
        1 => {
            if touched_down(w, who, now) {
                go_to(w, who, if sensed != 0 { states::WATCHFUL_ON_FOOT } else { states::WALK_NEAR_SPAWN });
            }
        }
        _ => {
            if pose == 3 {
                go_to(w, who, if sensed != 0 { states::GLIDE_WATCHFUL } else { states::GLIDE_NEAR_SPAWN });
            }
        }
    }
}

/// Hovering about where its head aims (control state 20), flying to its waypoint. Steps 0 and 1 (0 setting the timer to 6
/// seconds) set its target in the air within 1.5 of where its head aims, then hover on (step 2), or with ground to land on at
/// 20% come down (step 4). Steps 2 and 3: landed, step 4; within 1 of its target, step 1; the timer out, step 0 (from step 2,
/// perhaps leaving); sensing Harry, step 3, and when his noise is over 32 its target 1.5 toward a quarter of the way to where
/// its head aims, the timer 6 seconds again. Step 4 comes down from its hover (step 6, step 7 when he draws it or it sees him),
/// or goes to step 5 when he does; step 5 comes down (step 7); step 6 waits for that (step 7). Blows: a recoil 29, from behind
/// 30, stunned or killed 32. Unhurt, hovering: drawn by Harry or seeing him, state 21; else leaving at the timer's end from
/// step 2 at 70% (60% intending 1), state 28. Come down to stand or walk: state 6 from steps 4 and 6, else 7.
fn hover_watchful(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let noise = w.chars.air_screamers.harry_noise;
    let sensed = senses(w);
    let alerted = sensed & (DRAWN | SEES) != 0;
    let landed = has_landed(w, who);
    let mut next = 0;
    match step(w, who) {
        s @ (0 | 1) => {
            if s == 0 {
                set_timer(w, who, q12(6.0) as u32);
            }
            let aim = w.chars.list[who].air().head_target;
            target_air_near(w, who, aim, q12(1.5));
            let hovers = !ground_to_land_on(w, who) || w.random.next_fraction() >= q12(0.2);
            set_step(w, who, if hovers { 2 } else { 4 });
        }
        s @ (2 | 3) => {
            if landed {
                set_step(w, who, 4);
            } else if to_target(w, who) < q12(1.0) {
                set_step(w, who, 1);
            } else if timed_out(w, who) {
                if s == 2 {
                    next = 1;
                }
                set_step(w, who, 0);
            } else if sensed != 0 {
                set_step(w, who, 3);
                if noise > 32 {
                    let c = &w.chars.list[who];
                    let own = c.rotation[1] as i32;
                    let angle = wrap(heading_to(c.position, c.air().head_target).wrapping_sub(own));
                    target_toward(w, who, q12(1.5), (angle / 4).wrapping_add(own));
                    set_timer(w, who, q12(6.0) as u32);
                }
            }
        }
        4 => {
            if now == anim(anims::HOVER, true) {
                next = 2;
                set_status(w, who, anim(anims::HOVER_CONSTANT, false));
                set_step(w, who, if alerted { 7 } else { 6 });
            } else if alerted {
                set_step(w, who, 5);
            }
        }
        5 => {
            if change_anim(w, who, now, anims::HOVER, anims::HOVER_CONSTANT, 7) {
                next = 3;
            }
        }
        6 => {
            next = 3;
            if alerted {
                set_step(w, who, 7);
            } else {
                next = 2;
            }
        }
        7 => next = 3,
        _ => {}
    }
    fly_to_waypoint(w, t, who);
    let hit = take_damage(w, who, q12(1.0));
    if struck_hovering(w, who, hit) {
        return;
    }
    match next {
        0 | 1 => {
            if alerted {
                go_to(w, who, states::HOVER_ROUSED);
            } else if next == 1 {
                let chance = w.random.next_fraction();
                let less = if w.chars.list[who].air().intent == 1 { q12(0.1) } else { 0 };
                if chance < q12(0.7) - less * 2 {
                    go_to(w, who, states::CALM_HOVERING);
                }
            }
        }
        2 => {
            if touched_down(w, who, now) {
                go_to(w, who, states::WATCHFUL_ON_FOOT);
            }
        }
        _ => {
            if touched_down(w, who, now) {
                go_to(w, who, states::ROUSED_ON_FOOT);
            }
        }
    }
}

/// Roused hovering (control state 21), flying to its waypoint. Steps 0 and 1 (0 setting the timer to 6 seconds) set its target
/// in the air within 2 of where its head aims, then hover on (step 2), or with ground to land on at 10% come down (step 4).
/// Steps 2 and 3: landed, step 4; within 1 of its target, step 1 (from step 2 deciding); the timer out, step 0; sensing Harry,
/// step 3, and when his noise is over 32 its target 2 a quarter of the way toward where its head aims, the timer 6 seconds
/// again. Steps 4 to 7 come down from its hover (`change_over`: roused when he draws it or it hears him, sooner sensing him at
/// all). Blows: a recoil 29, from behind 30, stunned or killed 32. Unhurt, hovering: seeing Harry, state 22; else deciding and
/// moving on, state 20. Come down to stand or walk: state 8 seeing him, else 6 (7 roused).
fn hover_roused(w: &mut World, t: &AirScreamerTables, who: usize) {
    let mut next = 0;
    let now = status(w, who);
    let noise = w.chars.air_screamers.harry_noise;
    let sensed = senses(w);
    let sees = sensed & SEES != 0;
    let landed = has_landed(w, who);
    match step(w, who) {
        s @ (0 | 1) => {
            if s == 0 {
                set_timer(w, who, q12(6.0) as u32);
            }
            let aim = w.chars.list[who].air().head_target;
            target_air_near(w, who, aim, q12(2.0));
            let hovers = !ground_to_land_on(w, who) || w.random.next_fraction() >= q12(0.1);
            set_step(w, who, if hovers { 2 } else { 4 });
        }
        s @ (2 | 3) => {
            if landed {
                set_step(w, who, 4);
            } else if to_target(w, who) < q12(1.0) {
                if s == 2 {
                    next = 1;
                }
                set_step(w, who, 1);
            } else if timed_out(w, who) {
                set_step(w, who, 0);
            } else if sensed != 0 {
                set_step(w, who, 3);
                if noise > 32 {
                    let toward = quarter_to_head_target(w, who);
                    target_toward(w, who, q12(2.0), toward);
                    set_timer(w, who, q12(6.0) as u32);
                }
            }
        }
        4..=7 => {
            let ready = now == anim(anims::HOVER, true);
            let choice = sensed & (HEARS | DRAWN) != 0;
            next = change_over(w, who, 4, ready, anims::HOVER_CONSTANT, choice, sensed != 0, 2);
        }
        _ => {}
    }
    fly_to_waypoint(w, t, who);
    let hit = take_damage(w, who, q12(1.0));
    if struck_hovering(w, who, hit) {
        return;
    }
    match next {
        0 | 1 => {
            if sees {
                go_to(w, who, states::HOVER_EYEING);
            } else if next == 1 && moves_on(w, who) {
                go_to(w, who, states::HOVER_WATCHFUL);
            }
        }
        2 => {
            if touched_down(w, who, now) {
                go_to(w, who, if sees { states::EYEING_ON_FOOT } else { states::WATCHFUL_ON_FOOT });
            }
        }
        _ => {
            if touched_down(w, who, now) {
                go_to(w, who, if sees { states::EYEING_ON_FOOT } else { states::ROUSED_ON_FOOT });
            }
        }
    }
}

/// Eyeing Harry hovering (control state 22). Steps 0 and 1 (0 setting the timer to 2 seconds, reeling, and deciding at the end)
/// set its target half way to him: at 20% (more with its first choice) it flies there (step 2), else it turns to him (step
/// 3). Step 2, flying to its waypoint: landed, step 4; the timer out, step 0; within 1 of its target, step 1. Step 3 keeps its
/// target half way to him: landed, step 4; the timer out, step 0. Steps 4 and 5 come down from its hover. But for step 2 it
/// hovers toward its target. Blows: a recoil 29, from behind 30, stunned or killed 32. Unhurt: not seeing Harry, state 21;
/// deciding, it goes for him (23 at `chance_of_going_at`, 27 at `chance_of_evading`); come down to stand or walk, state 8.
fn hover_eyeing(w: &mut World, t: &AirScreamerTables, who: usize) {
    let mut next = 0;
    let now = status(w, who);
    let distance = w.chars.air_screamers.harry_distance;
    let angles = w.chars.air_screamers.harry_angles;
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let bonus = if w.chars.list[who].air().choice != 0 { q12(0.1) } else { 0 };
    let landed = has_landed(w, who);
    let mut flying = false;
    match step(w, who) {
        2 => {
            flying = true;
            if landed {
                set_step(w, who, 4);
            } else if timed_out(w, who) {
                set_step(w, who, 0);
            } else if to_target(w, who) < q12(1.0) {
                set_step(w, who, 1);
            }
        }
        3 => {
            target_toward(w, who, distance / 2, angles);
            if landed {
                set_step(w, who, 4);
            } else if timed_out(w, who) {
                set_step(w, who, 0);
            }
        }
        4 => {
            if change_anim(w, who, now, anims::HOVER, anims::HOVER_CONSTANT, 5) {
                next = 2;
            }
        }
        5 => next = 2,
        s @ (0 | 1) => {
            if s == 0 {
                next = 1;
                set_timer(w, who, q12(2.0) as u32);
                reel(w, who);
            }
            target_toward(w, who, distance / 2, angles);
            let flies = w.random.next_fraction() < bonus * 2 + q12(0.2);
            set_step(w, who, if flies { 2 } else { 3 });
        }
        _ => {}
    }
    if flying {
        fly_to_waypoint(w, t, who);
    } else {
        hover_toward_target(w, t, who);
    }
    let hit = take_damage(w, who, q12(1.0));
    if struck_hovering(w, who, hit) {
        return;
    }
    match next {
        0 => {
            if !sees {
                go_to(w, who, states::HOVER_ROUSED);
            }
        }
        1 => {
            let close = chance_of_going_at(w, who, distance);
            let wide = chance_of_evading(w, who, distance);
            go_for_harry(w, who, close, wide, states::HOVER_AT_HARRY, states::EVADE_HOVERING);
        }
        _ => {
            if touched_down(w, who, now) {
                go_to(w, who, states::EYEING_ON_FOOT);
            }
        }
    }
}

/// Closing on Harry hovering (control state 23), its target by him (each frame), flying to its waypoint. Step 0, with his
/// distance plus up to 4 at random: the way ahead clear and that past 8, step 4 to glide; with ground to land on, that within
/// 4, Harry facing within 30 degrees of its heading and at 20%, step 2 to land; else step 1; the timer 4 seconds. Step 1:
/// landed, step 2; within its radius and 0.15 of its target (the target from 0.2 below to 0.8 above it) and 22.5 degrees of
/// facing it, it is at him; the timer out, step 0. Step 2 comes down from its hover (step 3), step 4 goes into a glide (step
/// 5). Blows: a recoil 29, from behind 30, stunned or killed 32. Unhurt: on its way, strayed state 27, else not seeing him 26;
/// at him, Harry free, state 25 once it hovers on (held, 24); come down to stand or walk, its target at his edge, state 10; in
/// its glide posture (3), state 38.
fn hover_at_harry(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let harry_distance = w.chars.air_screamers.harry_distance;
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let landed = has_landed(w, who);
    target_by_harry(w, who);
    match step(w, who) {
        0 => {
            let distance = harry_distance.wrapping_add(w.random.next_fraction() * 4);
            let facing = wrap((w.harry.rotation[1] as i32).wrapping_sub(heading(w, who)));
            if way_ahead_clear(w, who) && distance > q12(8.0) {
                set_step(w, who, 4);
            } else if !ground_to_land_on(w, who)
                || distance >= q12(4.0)
                || !(-341..341).contains(&facing)
                || w.random.next_fraction() >= q12(0.2)
            {
                set_step(w, who, 1);
            } else {
                set_step(w, who, 2);
            }
            set_timer(w, who, q12(4.0) as u32);
        }
        1 => {
            let c = &w.chars.list[who];
            let climb = c.air().target[1].wrapping_sub(c.position[1]);
            let reach = if climb > q12(-0.2) && climb < q12(0.8) { (c.shape.radius as i32).wrapping_add(q12(0.15)) } else { -1 };
            let distance = to_target(w, who);
            let angle = off_target(w, who);
            if landed {
                set_step(w, who, 2);
            } else if distance < reach && (-256..256).contains(&angle) {
                next = 1;
            } else if timed_out(w, who) {
                set_step(w, who, 0);
            }
        }
        2 => {
            if change_anim(w, who, now, anims::HOVER, anims::HOVER_CONSTANT, 3) {
                next = 2;
            }
        }
        3 => next = 2,
        4 => {
            if change_anim(w, who, now, anims::HOVER, anims::HOVER_TO_GLIDE, 5) {
                next = 3;
            }
        }
        5 => next = 3,
        _ => {}
    }
    fly_to_waypoint(w, t, who);
    let hit = take_damage(w, who, q12(1.0));
    if struck_hovering(w, who, hit) {
        return;
    }
    match next {
        0 => {
            if strayed(w, who) {
                go_to(w, who, states::EVADE_HOVERING);
            } else if !sees {
                go_to(w, who, states::HOVER_AT_HEAD_TARGET);
            }
        }
        1 => {
            if !harry_free(w) {
                go_to(w, who, states::HOVER_ASIDE);
            } else if now == anim(anims::HOVER, true) {
                go_to(w, who, states::HOVER_BITE);
            }
        }
        2 => {
            if touched_down(w, who, now) {
                target_harry_edge(w, who);
                go_to(w, who, states::WALK_AT_HARRY);
            }
        }
        _ => {
            if pose == 3 {
                go_to(w, who, states::GLIDE_AT_HARRY);
            }
        }
    }
}

/// Hovering aside while Harry is held (control state 24). Step 0 sets the timer to 2 seconds and at 70% its target 8 ahead
/// (step 4), else step 1. Step 1: landed, step 2. Step 4, flying to its waypoint: landed, step 2; faster than 1.5, step 5 to
/// glide; within 3 of its target or the timer out, step 1. Step 2 comes down from its hover (step 3), step 5 goes into a glide
/// (step 6). Else it sets its target in the air where its head aims and glides toward it. Blows: a recoil 29, from behind 30,
/// stunned or killed 32. Unhurt, but on step 4: the timer out or Harry farther than 2, state 23 seeing him, else 26; come down
/// to stand or walk, state 11 seeing him, else 13; gliding (posture 3), state 39.
fn hover_aside(w: &mut World, t: &AirScreamerTables, who: usize) {
    let mut next = 0;
    let now = status(w, who);
    let distance = w.chars.air_screamers.harry_distance;
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let landed = has_landed(w, who);
    match step(w, who) {
        0 => {
            set_timer(w, who, q12(2.0) as u32);
            if w.random.next_fraction() < q12(0.7) {
                next = 2;
                let ahead = heading(w, who);
                target_toward(w, who, q12(8.0), ahead);
                set_step(w, who, 4);
            } else {
                set_step(w, who, 1);
            }
        }
        1 => {
            if landed {
                set_step(w, who, 2);
            }
        }
        4 => {
            next = 2;
            if landed {
                set_step(w, who, 2);
            } else if w.chars.list[who].move_speed > q12(1.5) {
                set_step(w, who, 5);
            } else if to_target(w, who) < q12(3.0) || timed_out(w, who) {
                set_step(w, who, 1);
            }
        }
        2 => {
            if change_anim(w, who, now, anims::HOVER, anims::HOVER_CONSTANT, 3) {
                next = 1;
            }
        }
        3 => next = 1,
        5 => {
            if change_anim(w, who, now, anims::HOVER, anims::HOVER_TO_GLIDE, 6) {
                next = 3;
            }
        }
        6 => next = 3,
        _ => {}
    }
    if next == 2 || next == 3 {
        fly_to_waypoint(w, t, who);
    } else {
        target_air_at_head_target(w, who);
        glide_toward_target(w, t, who);
    }
    let hit = take_damage(w, who, q12(1.0));
    if struck_hovering(w, who, hit) {
        return;
    }
    match next {
        0 => {
            if timed_out(w, who) || distance > q12(2.0) {
                go_to(w, who, if sees { states::HOVER_AT_HARRY } else { states::HOVER_AT_HEAD_TARGET });
            }
        }
        1 => {
            if touched_down(w, who, now) {
                go_to(w, who, if sees { states::WAIT_BY_HARRY } else { states::SEARCH_ON_FOOT });
            }
        }
        2 => {}
        _ => {
            if posture(w, who) == 3 {
                go_to(w, who, states::GLIDE_PAST_HARRY);
            }
        }
    }
}

/// Biting from a hover (control state 25): the strike (`HOVER_BITE` from `HOVER`), its target by Harry and turning to it; blows
/// count 1.2. Blows: a recoil 29, from behind 30, stunned or killed 32. Unhurt, once the bite is done: state 24 when it steps
/// aside (`bites_aside`), else 23.
fn hover_bite(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let (done, cut_short) = strike_steps(w, who, now, now == anim(anims::HOVER, true), anims::HOVER_BITE);
    target_by_harry(w, who);
    turn_to_target(w, t, who);
    let hit = take_damage(w, who, q12(1.2));
    if struck_hovering(w, who, hit) {
        return;
    }
    if done {
        let aside = bites_aside(w, who, cut_short);
        go_to(w, who, if aside { states::HOVER_ASIDE } else { states::HOVER_AT_HARRY });
    }
}

/// Hovering where its head aims (control state 26), flying to its waypoint. Steps 0 and 1 (0 setting its target in the air
/// where its head aims) set the timer to 4 seconds (step 2). Step 2: landed, step 3; within 0.5 of its target, a new one in the
/// air within 2.5 of where its head aims; the timer out, the same and step 1. Step 3 comes down from its hover (step 4). Blows:
/// a recoil 29, from behind 30, stunned or killed 32. Unhurt, hovering: strayed, state 27; seeing Harry, 23; else, the timer out
/// and not drawn by him, at 50% state 21. Come down to stand or walk: state 10 seeing him, else 13.
fn hover_at_head_target(w: &mut World, t: &AirScreamerTables, who: usize) {
    let mut landing = false;
    let now = status(w, who);
    let sensed = w.chars.air_screamers.sensed;
    let (drawn, sees) = (sensed & DRAWN != 0, sensed & SEES != 0);
    let landed = has_landed(w, who);
    match step(w, who) {
        s @ (0 | 1) => {
            if s == 0 {
                target_air_at_head_target(w, who);
            }
            set_timer(w, who, q12(4.0) as u32);
            set_step(w, who, 2);
        }
        2 => {
            if landed {
                set_step(w, who, 3);
            } else if to_target(w, who) < q12(0.5) {
                let aim = w.chars.list[who].air().head_target;
                target_air_near(w, who, aim, q12(2.5));
            } else if timed_out(w, who) {
                let aim = w.chars.list[who].air().head_target;
                target_air_near(w, who, aim, q12(2.5));
                set_step(w, who, 1);
            }
        }
        3 => landing = change_anim(w, who, now, anims::HOVER, anims::HOVER_CONSTANT, 4),
        4 => landing = true,
        _ => {}
    }
    fly_to_waypoint(w, t, who);
    let hit = take_damage(w, who, q12(1.0));
    if struck_hovering(w, who, hit) {
        return;
    }
    if !landing {
        if strayed(w, who) {
            go_to(w, who, states::EVADE_HOVERING);
        } else if sees {
            go_to(w, who, states::HOVER_AT_HARRY);
        } else if timed_out(w, who) && !drawn && w.random.next_fraction() < q12(0.5) {
            go_to(w, who, states::HOVER_ROUSED);
        }
    } else if touched_down(w, who, now) {
        go_to(w, who, if sees { states::WALK_AT_HARRY } else { states::SEARCH_ON_FOOT });
    }
}

/// Evading hovering (control state 27), flying to its waypoint. Step 0 sets its target away from where its head aims; with the
/// way ahead clear, faster than 1.5 and turned from Harry, step 4 to glide; else the timer 2 seconds (step 1). Step 1: landed,
/// step 2; within 2 of its target or stopped by a wall, a new target away; the timer out, step 0. Step 2, hovering, goes into a
/// constant hover (step 3), step 4 into a glide (step 5). Blows: a recoil 29, from behind 30, stunned or killed 32. Unhurt,
/// hovering: `evade_end` (23, else 21). Hovering constantly: come down to stand or walk, state 14. Gliding (posture 3): state
/// 42.
fn evade_hovering(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let mut next = 0;
    let pose = posture(w, who);
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    let distance = w.chars.air_screamers.harry_distance;
    let angles = w.chars.air_screamers.harry_angles;
    let mut target_distance = to_target(w, who);
    let mut nearer = false;
    let landed = has_landed(w, who);
    match step(w, who) {
        0 => {
            nearer = target_evasive(w, who);
            target_distance = to_target(w, who);
            if way_ahead_clear(w, who) && w.chars.list[who].move_speed > q12(1.5) && turned_from_harry(w, who, angles, distance) {
                set_step(w, who, 4);
            } else {
                set_timer(w, who, q12(2.0) as u32);
                set_step(w, who, 1);
            }
        }
        1 => {
            if landed {
                set_step(w, who, 2);
            } else if target_distance < q12(2.0) || w.chars.list[who].air().flags & STOPPED != 0 {
                nearer = target_evasive(w, who);
            } else if timed_out(w, who) {
                set_step(w, who, 0);
            }
        }
        2 => {
            if change_anim(w, who, now, anims::HOVER, anims::HOVER_CONSTANT, 3) {
                next = 1;
            }
        }
        3 => next = 1,
        4 => {
            if change_anim(w, who, now, anims::HOVER, anims::HOVER_TO_GLIDE, 5) {
                next = 2;
            }
        }
        5 => next = 2,
        _ => {}
    }
    fly_to_waypoint(w, t, who);
    let hit = take_damage(w, who, q12(1.0));
    if struck_hovering(w, who, hit) {
        return;
    }
    match next {
        0 => evade_end(w, who, nearer, sees, distance, target_distance, states::HOVER_AT_HARRY, states::HOVER_ROUSED),
        1 => {
            if touched_down(w, who, now) {
                go_to(w, who, states::EVADE_ON_FOOT);
            }
        }
        _ => {
            if pose == 3 {
                go_to(w, who, states::EVADE_GLIDING);
            }
        }
    }
}

/// Calming down hovering (control state 28), no longer reeling: its target 0.5 ahead, hovering toward it. Blows: a recoil 29,
/// from behind 30, stunned or killed 32. Unhurt: variant 0 hovers about (state 18), variants 1 and 3 near the spawn point (19).
fn calm_hovering(w: &mut World, t: &AirScreamerTables, who: usize) {
    let ahead = heading(w, who);
    target_toward(w, who, q12(0.5), ahead);
    hover_toward_target(w, t, who);
    stop_reeling(w, who);
    let hit = take_damage(w, who, q12(1.0));
    if struck_hovering(w, who, hit) {
        return;
    }
    after_calming(w, who, states::HOVER_ABOUT, states::HOVER_NEAR_SPAWN);
}

/// Recoiling hovering (control state 29): its recoil, reeling, glancing at its target; blows count 0.6. A blow from behind goes
/// to state 30, one that stuns or kills it to 32; else, once the recoil ends, on to a hovering state (`after_recoil`: 27, 23,
/// 26, 21).
fn hover_recoil(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    let sees = w.chars.air_screamers.sensed & SEES != 0;
    reel(w, who);
    let ended = reel_steps(w, who, now, anims::HOVER_RECOIL, 0);
    glance_at_target(w, t, who);
    match take_damage(w, who, q12(0.6)) {
        0 | HIT_RECOIL => {
            if ended {
                after_recoil(w, who, sees, [states::EVADE_HOVERING, states::HOVER_AT_HARRY, states::HOVER_AT_HEAD_TARGET, states::HOVER_ROUSED]);
            }
        }
        hit => {
            struck(w, who, hit, states::HOVER_RECOIL, states::HOVER_STRUCK_BEHIND, states::HOVER_STUNNED);
        }
    }
}

/// Struck from behind hovering (control state 30): its injured bite as a recoil, reeling, hovering still; blows count 0.6. A
/// blow that stuns or kills it goes to state 32; else, once the recoil ends, state 31.
fn hover_struck_from_behind(w: &mut World, t: &AirScreamerTables, who: usize) {
    let now = status(w, who);
    reel(w, who);
    let ended = reel_steps(w, who, now, anims::HOVER_INJURED_BITE, 0);
    hover_still(w, t, who);
    match take_damage(w, who, q12(0.6)) {
        0 | HIT_RECOIL | HIT_REAR => {
            if ended {
                go_to(w, who, states::FLIT_HOVERING);
            }
        }
        hit => struck(w, who, hit, states::HOVER_STRUCK_BEHIND, states::HOVER_STRUCK_BEHIND, states::HOVER_STUNNED),
    }
}

/// Flitting about hovering (control state 31), drifting toward its target. Step 0 sets the timer to 0.5 to 2.5 seconds at
/// random and its target 4 ahead give or take 45 degrees (step 1); step 1, the timer out or within 2 of the target, step 0.
/// Blows count 0.6: a recoil or one from behind only a cry of pain; one that stuns or kills it, state 32.
fn flit_hovering(w: &mut World, t: &AirScreamerTables, who: usize) {
    match step(w, who) {
        0 => {
            let time = (w.random.next_fraction() * 2).wrapping_add(q12(0.5));
            set_timer(w, who, time as u32);
            let swing = mul(w.random.next_fraction() - deg(180.0), deg(45.0));
            let toward = heading(w, who).wrapping_add(swing);
            target_toward(w, who, q12(4.0), toward);
            set_step(w, who, 1);
        }
        1 => {
            if timed_out(w, who) || to_target(w, who) < q12(2.0) {
                set_step(w, who, 0);
            }
        }
        _ => {}
    }
    drift_toward_target(w, t, who);
    match take_damage(w, who, q12(0.6)) {
        HIT_RECOIL | HIT_REAR => raise(w, who, CRY),
        hit => struck(w, who, hit, states::FLIT_HOVERING, states::FLIT_HOVERING, states::HOVER_STUNNED),
    }
}

/// Stunned while hovering (control state 32), reeling, hovering still; blows count 0.6. Step 0, its animation playing: from its
/// injured hover or injured bite to `HOVER_INJURED_TO_STUN`, else to `HOVER_TO_STUN` (step 1). Step 1, that begun: a cry of
/// pain (step 2). Step 2, that ended: dying (state 2, intending 1).
fn hover_stunned(w: &mut World, t: &AirScreamerTables, who: usize) {
    let mut down = false;
    let now = status(w, who);
    reel(w, who);
    let falling = |active| now == anim(anims::HOVER_TO_STUN, active) || now == anim(anims::HOVER_INJURED_TO_STUN, active);
    match step(w, who) {
        0 => {
            if now & 1 != 0 {
                let injured = now == anim(anims::HOVER_INJURED, true) || now == anim(anims::HOVER_INJURED_BITE, true);
                let fall = if injured { anims::HOVER_INJURED_TO_STUN } else { anims::HOVER_TO_STUN };
                set_status(w, who, anim(fall, false));
                set_step(w, who, 1);
            }
        }
        1 => {
            if !falling(false) {
                set_step(w, who, 2);
                raise(w, who, CRY);
            }
        }
        2 => down = !falling(true),
        _ => {}
    }
    hover_still(w, t, who);
    take_damage(w, who, q12(0.6));
    if down {
        go_to(w, who, states::DYING);
        w.chars.list[who].air_mut().intent = 1;
    }
}
