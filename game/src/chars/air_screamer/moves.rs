// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What the Air Screamer's control states on the maps after the café aim its channels at: settling on foot, turning where
//! it stands, walking to its waypoint, stepping toward its target, stunned, flying by the table of forward moves, hovering,
//! rising to its target, drifting toward it.
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:3529-3790 (Version 2), the same in each copy of its code on the
//! player's disc.
//!
//! Fixed numbers, who decided them (the game's own, all): every move row and anim status below; 60 and 30 degrees ahead to
//! walk or go fast; 0.05 past its radius to its waypoint; its stagger's keyframe 64; 45 and 135 degrees for the table's
//! bands; 0.05 of rise before it climbs.

use super::flight::{aim_head, aim_turn, aim_turn_move, channel, mv, to_target_angle};
use super::route::flying_height;
use super::{CLIMB, FORWARD, TURN, anims, deg, heading_to, q12};
use crate::World;
use crate::chars::enemy::anim;
use crate::maths::{distance_xz, wrap};
use crate::records::maps::AirScreamerTables;

/// The way to its waypoint: the distance on the ground plane and the angle off its heading.
fn to_waypoint(w: &World, who: usize) -> (i32, i32) {
    let c = &w.chars.list[who];
    let to = c.air().waypoint;
    (distance_xz(c.position, to), wrap(heading_to(c.position, to).wrapping_sub(c.rotation[1] as i32)))
}

/// Its animation's status, its playing bit set.
fn playing(w: &World, who: usize) -> i32 {
    w.chars.list[who].anim.status as i32 | 1
}

/// The climb with move 12 standing up into a hover, else 11.
fn climb_on_foot(w: &mut World, t: &AirScreamerTables, who: usize) {
    let row = if playing(w, who) == anim(anims::STAND_TO_HOVER, true) { 12 } else { 11 };
    channel(w, CLIMB).aim_move(mv(t, row));
}

/// Forward with move 2, the climb with move 11, the turn slowing to none with move 30.
fn settle(w: &mut World, t: &AirScreamerTables) {
    channel(w, TURN).target = 0;
    channel(w, FORWARD).aim_move(mv(t, 2));
    channel(w, CLIMB).aim_move(mv(t, 11));
    channel(w, TURN).rate = mv(t, 30).rate;
}

/// Settles, its head toward its target.
pub(super) fn settle_facing_target(w: &mut World, t: &AirScreamerTables, who: usize) {
    let angle = to_target_angle(w, who);
    settle(w, t);
    aim_head(w, who, angle);
}

/// Settles, its head a quarter of the way toward its target.
pub(super) fn settle_glancing(w: &mut World, t: &AirScreamerTables, who: usize) {
    let angle = to_target_angle(w, who);
    settle(w, t);
    aim_head(w, who, angle / 4);
}

/// Turns toward its target where it is: forward with move 2 and the climb with move 11, both braking at once; turning at
/// half move 30's speed; its head half that way.
pub(super) fn turn_in_place(w: &mut World, t: &AirScreamerTables, who: usize) {
    let angle = to_target_angle(w, who);
    let (m2, m11, m30) = (mv(t, 2), mv(t, 11), mv(t, 30));
    channel(w, FORWARD).aim_within(m2.target, m2.rate, 0);
    channel(w, CLIMB).aim_within(m11.target, m11.rate, 0);
    aim_turn(w, angle, m30.target / 2, m30.rate);
    aim_head(w, who, angle / 2);
}

/// Walks to its waypoint: while standing up into a glide, forward with move 3 turning with move 31; within its radius and
/// 0.05 of the waypoint, forward with move 2 turning with move 30; else within 60 degrees ahead forward with move 0 turning
/// with move 28 (`fast`: within 30 degrees with move 3 and 31), farther off with move 2 and 30. Forward brakes within the
/// distance (not while standing up into a glide); the climb with move 11 (12 standing up into a hover, 13 into a glide);
/// its head half the way to the waypoint.
pub(super) fn walk_to_waypoint(w: &mut World, t: &AirScreamerTables, who: usize, fast: bool) {
    let (distance, angle) = to_waypoint(w, who);
    let status = playing(w, who);
    let to_glide = status == anim(anims::STAND_TO_GLIDE, true);
    let climb = if status == anim(anims::STAND_TO_HOVER, true) {
        12
    } else if to_glide {
        13
    } else {
        11
    };
    let radius = w.chars.list[who].shape.radius as i32;
    let (forward, turn) = if to_glide {
        (3, 31)
    } else if radius.wrapping_add(q12(0.05)) >= distance {
        (2, 30)
    } else {
        let range = (if fast { deg(30.0) } else { deg(60.0) }) as u32;
        if (angle as u32).wrapping_add(range) < range * 2 {
            if fast { (3, 31) } else { (0, 28) }
        } else {
            (2, 30)
        }
    };
    let ahead = channel(w, FORWARD);
    ahead.aim_move(mv(t, forward));
    if !to_glide {
        ahead.distance = distance;
        ahead.brake = 1;
    }
    aim_turn_move(w, t, angle, turn);
    channel(w, CLIMB).aim_move(mv(t, climb));
    aim_head(w, who, angle / 2);
}

/// Turns toward its target standing: forward with move 2 braking at once, turning with move 30, the climb with move 11 (12
/// standing up into a hover), its head half that way.
pub(super) fn turn_standing(w: &mut World, t: &AirScreamerTables, who: usize) {
    let angle = to_target_angle(w, who);
    let m2 = mv(t, 2);
    channel(w, FORWARD).aim_within(m2.target, m2.rate, 0);
    aim_turn_move(w, t, angle, 30);
    climb_on_foot(w, t, who);
    aim_head(w, who, angle / 2);
}

/// Steps toward its target: forward with move 1, the climb with move 11 (12 standing up into a hover), turning with move
/// 29, its head half that way.
pub(super) fn step_toward_target(w: &mut World, t: &AirScreamerTables, who: usize) {
    let angle = to_target_angle(w, who);
    channel(w, FORWARD).aim_move(mv(t, 1));
    climb_on_foot(w, t, who);
    aim_turn_move(w, t, angle, 29);
    aim_head(w, who, angle / 2);
}

/// Its moves stunned: forward with move 2, the climb with move 11, the turn slowing to none with move 30, its head
/// straight; past 64 into its stagger from standing, forward with move 4 and the turn slowing with move 32.
pub(super) fn stunned(w: &mut World, t: &AirScreamerTables, who: usize) {
    let c = &w.chars.list[who];
    let staggered = c.anim.status as i32 == anim(anims::STAND_TO_STUN, true) && c.anim.time > q12(64.0);
    let (forward, turn) = if staggered { (4, 32) } else { (2, 30) };
    channel(w, FORWARD).aim_move(mv(t, forward));
    channel(w, CLIMB).aim_move(mv(t, 11));
    let turning = channel(w, TURN);
    turning.rate = mv(t, turn).rate;
    turning.target = 0;
    aim_head(w, who, 0);
}

/// Flies to its waypoint by the table of forward moves: the move for how far off ahead the waypoint lies (within 45, within
/// 135 degrees, beyond) and `row`, `column` (each 0 to 3), turning with that move + 28; gliding down to a walk, forward
/// with move 10 and the climb with move 25; standing up into a glide, the climb with move 24; else climbing to the height
/// to fly at, braking within it: move 21 down (more than 0.05), 23 up (more than 0.05) or 22. Its head half the way to the
/// waypoint.
pub(super) fn fly_by_table(w: &mut World, t: &AirScreamerTables, who: usize, row: usize, column: usize) {
    let (distance, angle) = to_waypoint(w, who);
    let waypoint_y = w.chars.list[who].air().waypoint[1];
    let height = flying_height(w, who, waypoint_y, distance);
    let rise = height.wrapping_sub(w.chars.list[who].position[1]);
    let status = playing(w, who);
    let band = if (-deg(45.0)..=deg(45.0)).contains(&angle) {
        0
    } else if (-deg(135.0)..=deg(135.0)).contains(&angle) {
        1
    } else {
        2
    };
    let entry = t.forward_moves.get(16 * band + 4 * (row & 3) + (column & 3)).copied().unwrap_or(0) as usize;
    let mut forward = entry;
    let mut brake_climb = false;
    let climb = if status == anim(anims::GLIDE_TO_WALK, true) {
        forward = 10;
        25
    } else if status == anim(anims::STAND_TO_GLIDE, true) {
        24
    } else {
        brake_climb = true;
        if rise > q12(0.05) {
            21
        } else if rise < -q12(0.05) {
            23
        } else {
            22
        }
    };
    channel(w, FORWARD).aim_move(mv(t, forward));
    let climbing = channel(w, CLIMB);
    climbing.aim_move(mv(t, climb));
    if brake_climb {
        climbing.distance = rise;
        climbing.brake = 1;
    }
    aim_turn_move(w, t, angle, entry + 28);
    aim_head(w, who, angle / 2);
}

/// Forward with move 9, the climb with move `climb`, the turn slowing to none with move 37.
fn hover_with(w: &mut World, t: &AirScreamerTables, climb: usize) {
    channel(w, TURN).target = 0;
    channel(w, FORWARD).aim_move(mv(t, 9));
    channel(w, CLIMB).aim_move(mv(t, climb));
    channel(w, TURN).rate = mv(t, 37).rate;
}

/// Hovers, glancing at its target: forward with move 9, the climb with move 27, the turn slowing to none with move 37, its
/// head a quarter of the way toward the target.
pub(super) fn hover_glancing(w: &mut World, t: &AirScreamerTables, who: usize) {
    let angle = to_target_angle(w, who);
    hover_with(w, t, 27);
    aim_head(w, who, angle / 4);
}

/// Hovers, its head straight: forward with move 9, the climb with move 26, the turn slowing to none with move 37.
pub(super) fn hover_straight(w: &mut World, t: &AirScreamerTables, who: usize) {
    hover_with(w, t, 26);
    aim_head(w, who, 0);
}

/// Rises or sinks to its target's height: the climb with move 22 braking within it, turning toward the target at half move
/// 37's speed, forward with move 9, its head half that way.
pub(super) fn rise_to_target(w: &mut World, t: &AirScreamerTables, who: usize) {
    let c = &w.chars.list[who];
    let rise = c.air().target[1].wrapping_sub(c.position[1]);
    let angle = to_target_angle(w, who);
    let (m22, m37) = (mv(t, 22), mv(t, 37));
    channel(w, CLIMB).aim_within(m22.target, m22.rate, rise);
    aim_turn(w, angle, m37.target / 2, m37.rate);
    channel(w, FORWARD).aim_move(mv(t, 9));
    aim_head(w, who, angle / 2);
}

/// Drifts toward its target: forward at half move 5's speed, turning toward it at half move 33's speed (braking within
/// it), the climb with move 19, its head half that way.
pub(super) fn drift_toward_target(w: &mut World, t: &AirScreamerTables, who: usize) {
    let angle = to_target_angle(w, who);
    let (m5, m33) = (mv(t, 5), mv(t, 33));
    channel(w, FORWARD).aim(m5.target / 2, m5.rate);
    aim_turn(w, angle, m33.target / 2, m33.rate);
    channel(w, CLIMB).aim_move(mv(t, 19));
    aim_head(w, who, angle / 2);
}
