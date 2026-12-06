// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Where an Air Screamer heads on the maps after the café: on the ground or in the air at a spot, near its spawn point, at
//! Harry's edge, away from where its head aims, where it meets Harry. Each sets its target and picks its waypoint
//! (`route::plan_route`).
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:3223-3525 (Version 2), the same in each copy of its code on the
//! player's disc.
//!
//! Fixed numbers, who decided them (the game's own, all): near its spawn point, the spreads and the inner rings below, each
//! wider with its first choice; 60 degrees either side of the way to it; the evasive point 4 to 8 off, 16 headings 22.5
//! degrees apart, within 150 degrees of straight away, 0.1 better to replace the best; meeting Harry, 60 degrees ahead, at
//! least 1.0 a second of closing speed, else 10 seconds; 1.5 to 2 (1.7, 2 by Harry) above the ground.

use super::ground::spawn_place;
use super::route::{clear_path, cruise_height, plan_route};
use super::{div, ground_height, heading_to, mul, posture, q12, root, square};
use crate::World;
use crate::chars::with_space;
use crate::maths::{self, distance_xz, wrap};

/// Its target at `to`; then its waypoint.
fn head_for(w: &mut World, who: usize, to: [i32; 3]) {
    w.chars.list[who].air_mut().target = to;
    plan_route(w, who);
}

/// The point `distance` along `heading` from `from`, on the ground plane.
fn along(w: &World, from: [i32; 3], distance: i32, heading: i32) -> (i32, i32) {
    (from[0].wrapping_add(mul(distance, maths::sin(&w.data, heading))), mul(distance, maths::cos(&w.data, heading)).wrapping_add(from[2]))
}

/// Its target on the ground `distance` along `heading` from it; then its waypoint.
pub(super) fn target_ground_toward(w: &mut World, who: usize, distance: i32, heading: i32) {
    let (x, z) = along(w, w.chars.list[who].position, distance, heading);
    let y = ground_height(w, x, z);
    head_for(w, who, [x, y, z]);
}

/// Its target on the ground at a random point within `radius` of `at`; then its waypoint.
pub(super) fn target_ground_near(w: &mut World, who: usize, at: [i32; 3], radius: i32) {
    let reach = mul(radius, w.random.next_fraction());
    let angle = w.random.next_fraction();
    let (x, z) = along(w, at, reach, angle);
    let y = ground_height(w, x, z);
    head_for(w, who, [x, y, z]);
}

/// Its target on the ground at Harry's edge (his radius from him toward it); then its waypoint.
pub(super) fn target_harry_edge(w: &mut World, who: usize) {
    let [hx, _, hz] = w.harry.position;
    let radius = w.harry.shape.radius as i32;
    let [x, _, z] = w.chars.list[who].position;
    let heading = maths::atan2(x.wrapping_sub(hx), z.wrapping_sub(hz));
    let (tx, tz) = along(w, w.harry.position, radius, heading);
    let y = ground_height(w, tx, tz);
    head_for(w, who, [tx, y, tz]);
}

/// Its target on the ground under where its head aims; then its waypoint.
pub(super) fn target_ground_at_head_target(w: &mut World, who: usize) {
    let [x, _, z] = w.chars.list[who].air().head_target;
    let y = ground_height(w, x, z);
    head_for(w, who, [x, y, z]);
}

/// The ground it would keep over a point at (`x`, `z`): the ground there or the ground it is over, whichever is higher.
fn ground_kept(w: &mut World, who: usize, x: i32, z: i32) -> i32 {
    let own = w.chars.list[who].air().ground_height;
    own.min(ground_height(w, x, z))
}

/// Its target at a random point within `radius` of `at`, 1.5 to 2 over the ground there (or the ground it is over, if
/// higher), no higher than its cruise height; then its waypoint.
pub(super) fn target_air_near(w: &mut World, who: usize, at: [i32; 3], radius: i32) {
    let reach = mul(radius, w.random.next_fraction());
    let angle = w.random.next_fraction();
    let (x, z) = along(w, at, reach, angle);
    let ground = ground_kept(w, who, x, z);
    let y = ground.wrapping_sub(6144 + w.random.next_fraction() / 2).max(cruise_height(w));
    head_for(w, who, [x, y, z]);
}

/// Its target 1.7 over the ground under where its head aims (or the ground it is over, if higher), no higher than its
/// cruise height; then its waypoint.
pub(super) fn target_air_at_head_target(w: &mut World, who: usize) {
    let [x, _, z] = w.chars.list[who].air().head_target;
    let ground = ground_kept(w, who, x, z);
    let y = ground.wrapping_sub(q12(1.7)).max(cruise_height(w));
    head_for(w, who, [x, y, z]);
}

/// Its spawn point moved toward it, give or take 60 degrees (a random draw), by half of how much farther than `inner` it
/// is.
fn toward_spawn(w: &mut World, who: usize, inner: i32) -> [i32; 3] {
    let point = w.chars.list[who].spawn_point;
    let mut spot = spawn_place(w, point);
    let position = w.chars.list[who].position;
    let radius = distance_xz(spot, position);
    let angle = heading_to(spot, position);
    let angle = angle.wrapping_add(mul(w.random.next_fraction() - 2048, 1365));
    let radius = radius.wrapping_sub(inner) / 2;
    spot[0] = spot[0].wrapping_add(mul(radius, maths::sin(&w.data, angle)));
    spot[2] = spot[2].wrapping_add(mul(radius, maths::cos(&w.data, angle)));
    spot
}

/// With its first choice, `wider`; else `usual`.
fn by_choice(w: &World, who: usize, usual: (i32, i32), wider: (i32, i32)) -> (i32, i32) {
    if w.chars.list[who].air().choice != 0 { wider } else { usual }
}

/// Its target round its spawn point on the ground: from the spawn point toward it, within 4 (5 with its first choice) of
/// the point half of how much farther than 2 (3) it is; its waypoint again.
pub(super) fn target_near_spawn(w: &mut World, who: usize) {
    let (spread, inner) = by_choice(w, who, (q12(4.0), q12(2.0)), (q12(5.0), q12(3.0)));
    let spot = toward_spawn(w, who, inner);
    target_ground_near(w, who, spot, spread);
    plan_route(w, who);
}

/// `target_near_spawn` in the air: from 3 (4 with its first choice), a point within 5 (6) taken over the ground.
pub(super) fn target_high_near_spawn(w: &mut World, who: usize) {
    let (spread, inner) = by_choice(w, who, (q12(5.0), q12(3.0)), (q12(6.0), q12(4.0)));
    let spot = toward_spawn(w, who, inner);
    target_air_near(w, who, spot, spread);
    plan_route(w, who);
}

/// `target_near_spawn` in the air, wider: from 4 (5 with its first choice), a point within 6 (8) taken over the ground.
pub(super) fn target_air_near_spawn(w: &mut World, who: usize) {
    let (spread, inner) = by_choice(w, who, (q12(6.0), q12(4.0)), (q12(8.0), q12(5.0)));
    let spot = toward_spawn(w, who, inner);
    target_air_near(w, who, spot, spread);
    plan_route(w, who);
}

/// Its target away from where its head aims; then its waypoint. Of 16 headings 22.5 degrees apart (one way round or the
/// other at random) from the one away from that point, those within 150 degrees of it, a point 4 to 8 along each (taken
/// 1.5 to 2 over the ground there, or the ground it is over if higher, no higher than its cruise height; in posture 1 the
/// point keeps the height it had), cut where its way is blocked; the one with the most of (its distance from the head's
/// target) + 2 x (its distance from it), on the ground in posture 1. Whether that point is nearer the head's target than
/// it is now.
pub(super) fn target_evasive(w: &mut World, who: usize) -> bool {
    let c = &w.chars.list[who];
    let a = *c.air();
    let [x, _, z] = c.position;
    let (dx, dz) = (x.wrapping_sub(a.head_target[0]), z.wrapping_sub(a.head_target[2]));
    let on_ground = posture(w, who) == 1;
    let away = maths::atan2(dx, dz);
    let now = root(square(dx).wrapping_add(square(dz)));
    let reach = w.random.next_fraction() * 4 + q12(4.0);
    let step = if w.random.next_fraction() < q12(0.5) { 256 } else { -256 };
    let (mut chosen, mut nearer, mut best, mut angle) = ([0; 3], false, -1, away);
    let mut point = [0; 3];
    for _ in 0..16 {
        // Within 150 degrees (1706) either side, compared unsigned as the game does.
        if (wrap(angle.wrapping_sub(away)) + 1706) as u32 <= 3412 {
            let (px, pz) = along(w, w.chars.list[who].position, reach, angle);
            point[0] = px;
            point[2] = pz;
            if !on_ground {
                let ground = ground_height(w, px, pz).min(a.ground_height);
                point[1] = ground.wrapping_sub(6144 + w.random.next_fraction() / 2).max(cruise_height(w));
            }
            point = clear_path(w, who, point, true).1;
            let from_aim = distance_xz(a.head_target, point);
            let score = from_aim.wrapping_add(distance_xz(w.chars.list[who].position, point).wrapping_mul(2));
            if best < score {
                nearer = from_aim < now;
                best = score.wrapping_add(q12(0.1));
                chosen = point;
            }
        }
        angle = angle.wrapping_add(step);
    }
    if on_ground {
        chosen[1] = ground_height(w, chosen[0], chosen[2]);
    }
    head_for(w, who, chosen);
    nearer
}

/// Its target where it meets Harry; then its waypoint; the time to get there (4096ths of a second). Harry's way is his
/// heading and speed, or, when his step this frame runs into something, the step he is left with. Within 60 degrees ahead
/// of it, the time is his distance over how fast it closes on him (at least 1.0 a second), and the target leads him by how
/// far he goes in that time; else 10 seconds and the target on him. The target is at the height of his head, no higher
/// than 2 over the ground there (or the ground it is over, if higher; that ground no higher than its cruise height).
pub(super) fn target_intercept(w: &mut World, who: usize) -> i32 {
    let (mut heading, mut speed) = (w.harry.heading as i32, w.harry.move_speed);
    let [hx, hy, hz] = w.harry.position;
    let c = &w.chars.list[who];
    let [x, _, z] = c.position;
    let (facing, own_speed) = (c.rotation[1] as i32, c.move_speed);
    let delta_time = w.clock.delta_time;
    let step = [
        mul(delta_time, mul(speed, maths::sin(&w.data, heading))),
        0,
        mul(delta_time, mul(speed, maths::cos(&w.data, heading))),
    ];
    let harry = w.chars.list.len();
    if delta_time != 0 {
        let (blocked, result) = with_space(w, |physics, space, _| physics.collide_character(space, harry, step));
        if blocked != 0 {
            let [rx, _, rz] = result.offset;
            speed = div(root(square(rx).wrapping_add(square(rz))).wrapping_shl(12), delta_time);
            heading = maths::atan2(rx, rz);
        }
    }
    let along_it = maths::cos(&w.data, wrap(facing.wrapping_sub(heading)));
    let (dx, dz) = (hx.wrapping_sub(x), hz.wrapping_sub(z));
    let closing = own_speed.wrapping_sub(mul(speed, along_it));
    let off = wrap(maths::atan2(dx, dz).wrapping_sub(facing));
    let (time, lead_x, lead_z);
    if (-682..682).contains(&off) {
        let distance = root(square(dx).wrapping_add(square(dz)));
        time = div(distance.wrapping_shl(12), closing.max(q12(1.0)));
        let lead = mul(speed, time);
        lead_x = mul(lead, maths::sin(&w.data, heading));
        lead_z = mul(lead, maths::cos(&w.data, heading));
    } else {
        time = q12(10.0);
        lead_x = 0;
        lead_z = 0;
    }
    let (tx, tz) = (hx.wrapping_add(lead_x), hz.wrapping_add(lead_z));
    let head = hy.wrapping_add(w.harry.shape.top as i32);
    let ground = ground_height(w, tx, tz).min(w.chars.list[who].air().ground_height).max(cruise_height(w));
    head_for(w, who, [tx, head.max(ground.wrapping_sub(q12(2.0))), tz]);
    time
}
