// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Where an Air Screamer flies: its target (toward a heading, or by Harry), the waypoint on its way there (the target
//! when the way is clear, else the best of nine points round it), whether the way is clear (the walls, the characters
//! but Harry and the ceiling's triggers), the height it keeps.
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:1276-1283, :1302-1542 (Version 2).
//!
//! Fixed numbers, who decided them (the game's own, all): it keeps 2 metres over Harry and at least 3 metres up; a
//! blocked way's end 1.5 to 2 above the ground (or 0.25 above to 1.75 below its own height); the nine points 8 metres
//! off, 22.5 degrees apart; the look 2 metres ahead within 11.25 degrees; the target 1.5 to 2 (by Harry: 2) above the
//! ground; the turn of 60 degrees toward where it faces; the flying height eased in from 12 to 4 metres off, 1.7 above
//! the ground.

use super::{WAY_BLOCKED, div, ground_height, ground_kind, heading_to, mul, posture, root, square};
use super::{GROUND_7, GROUND_DEFAULT, GROUND_NONE};
use crate::World;
use crate::chars::with_space;
use crate::maths::{self, distance_xz, wrap};
use crate::physics::{RayHit, STATE_IGNORE};

/// The height it keeps above Harry: 2 metres over him, at least 3 metres up (up negative).
pub(super) fn cruise_height(w: &World) -> i32 {
    (-3 * 4096_i32).min(w.harry.position[1].wrapping_sub(2 * 4096))
}

/// A line of sight from `from` along `way` against the walls and the characters but Harry (his collision left out for
/// the ray) and the character at `who` itself.
fn sight_without_harry(w: &mut World, who: usize, from: [i32; 3], way: [i32; 3]) -> RayHit {
    let was = w.harry.shape.state;
    w.harry.shape.state = STATE_IGNORE;
    let ray = with_space(w, |physics, space, _| physics.trace_sight(space, from, way, Some(who)));
    w.harry.shape.state = was;
    ray
}

/// Whether the way from where it is to `to` is clear: the line of sight (level in posture 1) against the walls and the
/// characters but Harry, then the ceiling over the way (the triggers'): climbing from under a ceiling already lower
/// than its head's top, the end is lowered to fit its head under it; else a ceiling lower than the end's head cuts the
/// way where the ceiling begins (then blocked). With where the way ends: blocked, given a height: 1.5 to 2 above the
/// ground there when that lies below its cruise height, else 0.25 above to 1.75 below its own height, but no lower than
/// 1.5 to 2 above the ground under it (random draws, in that order). `wanted`: the game asks for the end (the draws
/// are made only then).
pub(super) fn clear_path(w: &mut World, who: usize, to: [i32; 3], wanted: bool) -> (bool, [i32; 3]) {
    let from = w.chars.list[who].position;
    let [x, y, z] = from;
    let rise = if posture(w, who) == 1 { 0 } else { to[1].wrapping_sub(y) };
    let way = [to[0].wrapping_sub(x), rise, to[2].wrapping_sub(z)];
    let mut ray = sight_without_harry(w, who, from, way);
    let mut blocked = ray.hit;
    let mut end = ray.target;
    let (dx, dz) = (end[0].wrapping_sub(x), end[2].wrapping_sub(z));
    let (along, ceiling) = w.map.physics.trigger_ahead(x, z, dx, dz);
    let top = w.chars.list[who].shape.top as i32;
    if rise < 0 && ceiling < y.wrapping_add(top) {
        if end[1].wrapping_add(top) < ceiling {
            end[1] = ceiling.wrapping_sub(top);
        }
    } else if end[1].wrapping_add(top) < ceiling {
        let length = ray.distance;
        if along < length {
            let part = if length == 0 { 0 } else { div(along.wrapping_shl(12), length) };
            blocked = true;
            ray.distance = along;
            ray.hit = true;
            end[0] = mul(dx, part).wrapping_add(x);
            end[1] = mul(rise, part).wrapping_add(y);
            ray.ground_height = end[1];
            end[2] = mul(dz, part).wrapping_add(z);
        }
    }
    let out = end;
    if wanted && blocked {
        // The game gives the new height to the ray's own end after the way's end was handed out (the café's code on
        // the disc, read for this): nothing reads it, only the draws remain.
        if cruise_height(w) < ray.ground_height {
            let _above = w.random.next_fraction() / 2 + 6144;
        } else {
            let [cx, _, cz] = w.chars.list[who].position;
            let _ground = ground_height(w, cx, cz);
            let _lowest = w.random.next_fraction() / 2 + 6144;
            let _lift = w.random.next_fraction() / 2 - 1024;
        }
    }
    (!blocked, out)
}

/// Picks its waypoint toward its target: the target's way's end when the way is clear (`clear_path`). Else (the work
/// area's way blocked), facing the target within 11.25 degrees with something 2 metres ahead whose ground lies below its
/// cruise height: 1.5 above the ground there. Else the best of 9 points 8 metres off, 22.5 degrees apart across the half
/// turn centred halfway between its heading and the target's, at the target's height, each cut where its way is
/// blocked: the lowest (what the way to the target saved less how far it gets) times (how far it leaves to the target),
/// on a tie the least turn. Its height then goes from its own to the target's by how far along the way it lies, and the
/// last point tried is checked once more (its draws made).
pub(super) fn plan_route(w: &mut World, who: usize) {
    let c = &w.chars.list[who];
    let target = c.air().target;
    let position = c.position;
    let [x, y, z] = position;
    let to_target = distance_xz(position, target);
    let heading = c.rotation[1] as i32;
    let off = wrap(heading_to(position, target).wrapping_sub(heading));
    let target_y = target[1];
    let (clear, mut candidate) = clear_path(w, who, target, true);
    if clear {
        w.chars.list[who].air_mut().waypoint = candidate;
        return;
    }
    w.chars.air_screamers.flags |= WAY_BLOCKED;
    if off > -129 && off < 129 {
        let ahead = [maths::sin(&w.data, heading).wrapping_mul(2), 0, maths::cos(&w.data, heading).wrapping_mul(2)];
        let ray = with_space(w, |physics, space, _| physics.trace_sight(space, position, ahead, Some(who)));
        if ray.hit && cruise_height(w) < ray.ground_height {
            let a = w.chars.list[who].air_mut();
            a.waypoint = [ray.target[0], ray.ground_height.wrapping_sub(6144), ray.target[2]];
            return;
        }
    }
    let saved = to_target.wrapping_sub(distance_xz(position, candidate)).wrapping_add(8 * 4096);
    let (mut best, mut best_turn) = (i32::MAX, 4096);
    let mut angle = heading.wrapping_add(off / 2).wrapping_sub(1024);
    for _ in 0..9 {
        candidate = [
            x.wrapping_add(mul(maths::sin(&w.data, angle), 8 * 4096)),
            target_y,
            z.wrapping_add(mul(maths::cos(&w.data, angle), 8 * 4096)),
        ];
        let (clear, end) = clear_path(w, who, candidate, true);
        candidate = end;
        let gets = if !clear { distance_xz(position, candidate) } else { 8 * 4096 };
        let left = distance_xz(candidate, target);
        let score = mul(saved.wrapping_sub(gets), left);
        let turn = wrap(angle.wrapping_sub(heading)).wrapping_abs();
        if score < best || (score == best && turn < best_turn) {
            best = score;
            best_turn = turn;
            w.chars.list[who].air_mut().waypoint = candidate;
        }
        angle = angle.wrapping_add(256);
    }
    let waypoint = w.chars.list[who].air().waypoint;
    let from_it = distance_xz(waypoint, position);
    let to_it = distance_xz(waypoint, target);
    let total = from_it.wrapping_add(to_it);
    if total == 0 {
        w.chars.list[who].air_mut().waypoint[1] = target_y;
        return;
    }
    let height = mul(target_y, from_it).wrapping_add(mul(y, to_it));
    w.chars.list[who].air_mut().waypoint[1] = div(height.wrapping_shl(12), total);
    clear_path(w, who, candidate, true);
}

/// Its target `distance` along `heading` from it, 1.5 to 2 above the ground there (or above the ground it is over, if
/// higher; a random draw), no higher than its cruise height; then its waypoint.
pub(super) fn target_toward(w: &mut World, who: usize, distance: i32, heading: i32) {
    let [px, _, pz] = w.chars.list[who].position;
    let x = px.wrapping_add(mul(distance, maths::sin(&w.data, heading)));
    let z = pz.wrapping_add(mul(distance, maths::cos(&w.data, heading)));
    let ground = ground_height(w, x, z);
    let ground = w.chars.list[who].air().ground_height.min(ground);
    let y = ground.wrapping_sub(6144 + w.random.next_fraction() / 2).max(cruise_height(w));
    w.chars.list[who].air_mut().target = [x, y, z];
    plan_route(w, who);
}

/// Whether `angle` lies more than `range` either side of 0.
pub(super) fn beyond(angle: i32, range: i32) -> bool {
    angle.wrapping_add(range) as u32 > range.wrapping_mul(2) as u32
}

/// Its target by Harry; then its waypoint. The heading to Harry turns 60 degrees toward where it faces when he is
/// farther than his radius and twice its own and more than 60 degrees off its heading; else it turns away (half a
/// turn). The target lies along that heading past Harry: his radius past him at his middle's height when the heading is
/// more than 90 degrees off where he faces, else a quarter of it at his head's height; no lower than 2 above the ground
/// there (or the ground it is over, if higher), that ground no higher than its cruise height.
pub(super) fn target_by_harry(w: &mut World, who: usize) {
    let h = &w.harry;
    let [hx, hy, hz] = h.position;
    let facing = h.rotation[1] as i32;
    let radius = h.shape.radius as i32;
    let (middle, head) = (h.shape.eyes as i32, h.shape.top as i32);
    let c = &w.chars.list[who];
    let [x, _, z] = c.position;
    let heading = c.rotation[1] as i32;
    let own_radius = c.shape.radius as i32;
    let (dx, dz) = (hx.wrapping_sub(x), hz.wrapping_sub(z));
    let distance = root(square(dx).wrapping_add(square(dz)));
    let mut angle = maths::atan2(dx, dz);
    let off = wrap(angle.wrapping_sub(heading));
    if radius.wrapping_add(own_radius.wrapping_mul(2)) < distance && beyond(off, 682) {
        angle = angle.wrapping_add(if off > 0 { -682 } else { 682 });
    } else {
        angle = angle.wrapping_add(2048);
    }
    let (tx, mut ty, tz);
    if beyond(wrap(angle.wrapping_sub(facing)), 1024) {
        tx = hx.wrapping_add(mul(radius, maths::sin(&w.data, angle)));
        ty = hy.wrapping_add(middle);
        tz = hz.wrapping_add(mul(radius, maths::cos(&w.data, angle)));
    } else {
        tx = hx.wrapping_add(mul(radius / 4, maths::sin(&w.data, angle)));
        ty = hy.wrapping_add(head);
        tz = hz.wrapping_add(mul(radius / 4, maths::cos(&w.data, angle)));
    }
    let ground = ground_height(w, tx, tz);
    let ground = w.chars.list[who].air().ground_height.min(ground).max(cruise_height(w));
    ty = ground.wrapping_sub(2 * 4096).max(ty);
    w.chars.list[who].air_mut().target = [tx, ty, tz];
    plan_route(w, who);
}

/// The height to fly at toward a point `distance` away at `height`: from 12 metres off, its own height or 1.7 above
/// the ground under it (or the ground it is over), whichever is higher; from 4 to 12 metres, between that and `height`;
/// nearer, or where the waypoint has no ground (kinds 0, 7, none), `height`. No higher than its cruise height.
pub(super) fn flying_height(w: &mut World, who: usize, height: i32, distance: i32) -> i32 {
    let [x, y, z] = w.chars.list[who].position;
    let ground = ground_height(w, x, z);
    let a = *w.chars.list[who].air();
    let ground = a.ground_height.min(ground).wrapping_sub(6963);
    let kind = ground_kind(w, a.waypoint[0], a.waypoint[2]);
    let distance = if matches!(kind, GROUND_NONE | GROUND_DEFAULT | GROUND_7) { 0 } else { distance };
    let ground = ground.min(y);
    let mut height = height;
    if distance > 12 * 4096 {
        height = ground;
    } else if distance > 4 * 4096 {
        let part = distance.wrapping_sub(4 * 4096).wrapping_shl(12) / (8 * 4096);
        height = height.wrapping_add(mul(ground.wrapping_sub(height), part));
    }
    height.max(cruise_height(w))
}
