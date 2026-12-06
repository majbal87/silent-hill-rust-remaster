// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Where an Air Screamer appears on the maps after the café (its spawn's state step): flying, gliding or walking round
//! Harry, out of his sight, by a box round the place, and the large one calling another of its kind.
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:2914-3219 (Version 2), the same in each copy of its code on the
//! player's disc; the demo's chunk test as actor/common.rs's and input/demo.rs:493-499.
//!
//! Fixed numbers, who decided them (the game's own, all): 19 to 25 metres from Harry and 8 tries 45 degrees apart round him;
//! 20 metres and 16 tries 22.5 degrees apart out of his sight or anywhere round him; 2.2 and 2 metres up; 12, 10 and 15
//! seconds of its timer; 30 metres ahead for its target; failing all, 50 metres off him at twice its cruise height; the
//! box from (-8, -8) to (16, 8) round which it comes in, on the circle of 20 round Harry; the calling thirds: 2 for one
//! stunned or dying, 3 for the others, under 5 by thirds rounded up; spawn step 10.

use super::cafe::set_timer;
use super::flight::mv;
use super::route::{clear_path, cruise_height, plan_route, target_toward};
use super::states;
use super::targets::target_ground_toward;
use super::{GROUND_DEFAULT, deg, ground_height, ground_kind, mul, q12, root, square};
use crate::World;
use crate::chars::spawn;
use crate::maths::{self, wrap};
use crate::records::maps::AirScreamerTables;

/// Whether (`x`, `z`) is among the chunks round the camera, as a demo asks; without a demo, yes.
fn near_camera_chunks(w: &World, x: i32, z: i32) -> bool {
    crate::input::demo::near_chunk_edge(w, x, z)
}

/// It put 50 metres off Harry in x and z at `height`.
fn put_far_off(w: &mut World, who: usize, height: i32) {
    let [hx, _, hz] = w.harry.position;
    w.chars.list[who].position = [hx.wrapping_add(q12(50.0)), height, hz.wrapping_add(q12(50.0))];
}

/// Puts it 19 to 25 from Harry at `height` over the ground there (taken no lower than 0), its target on him: from behind
/// where it faces, up to 8 tries 45 degrees apart (turning by which side of it he is and `side`), until the point is near
/// the camera's chunks (in a demo), its ground is not of the default kind and the way to him is clear; else 50 off him in x
/// and z at twice its cruise height.
fn place_around_harry(w: &mut World, who: usize, height: i32, side: i32) {
    let c = &w.chars.list[who];
    let [x, _, z] = c.position;
    let rotation = c.rotation[1] as i32;
    let [hx, _, hz] = w.harry.position;
    let off = wrap(rotation.wrapping_sub(maths::atan2(x.wrapping_sub(hx), z.wrapping_sub(hz))));
    let mut heading = rotation.wrapping_add(deg(180.0));
    let step = if side != (off > 0) as i32 { deg(45.0) } else { -deg(45.0) };
    let a = w.chars.list[who].air_mut();
    a.target[0] = hx;
    a.target[2] = hz;
    for _ in 0..8 {
        let distance = mul(w.random.next_fraction(), q12(6.0)).wrapping_add(q12(19.0));
        let nx = hx.wrapping_add(mul(distance, maths::sin(&w.data, heading)));
        let nz = hz.wrapping_add(mul(distance, maths::cos(&w.data, heading)));
        let ground = ground_height(w, nx, nz).min(0);
        let c = &mut w.chars.list[who];
        c.position = [nx, ground.wrapping_add(height), nz];
        let y = c.position[1];
        c.air_mut().target[1] = y;
        if near_camera_chunks(w, nx, nz) && ground_kind(w, nx, nz) != GROUND_DEFAULT {
            let target = w.chars.list[who].air().target;
            if clear_path(w, who, target, false).0 {
                return;
            }
        }
        heading = heading.wrapping_add(step);
    }
    let height = cruise_height(w).wrapping_mul(2);
    put_far_off(w, who, height);
}

/// Appears flying 2.2 over the ground round Harry (side 0), its target 30 ahead, its timer 12 seconds.
pub(super) fn appear_flying(w: &mut World, who: usize) {
    place_around_harry(w, who, q12(-2.2), 0);
    let heading = w.chars.list[who].rotation[1] as i32;
    target_toward(w, who, q12(30.0), heading);
    set_timer(w, who, q12(12.0) as u32);
}

/// Appears gliding 2.2 over the ground round Harry (side 1), its target 30 ahead, at move 9's speed, its timer 10 seconds.
pub(super) fn appear_gliding(w: &mut World, t: &AirScreamerTables, who: usize) {
    place_around_harry(w, who, q12(-2.2), 1);
    let heading = w.chars.list[who].rotation[1] as i32;
    target_toward(w, who, q12(30.0), heading);
    w.chars.list[who].move_speed = mv(t, 9).target;
    set_timer(w, who, q12(10.0) as u32);
}

/// Appears walking round Harry (on the ground, side 0), its target on the ground 30 ahead, its timer 15 seconds.
pub(super) fn appear_walking(w: &mut World, who: usize) {
    place_around_harry(w, who, 0, 0);
    let heading = w.chars.list[who].rotation[1] as i32;
    target_ground_toward(w, who, q12(30.0), heading);
    set_timer(w, who, q12(15.0) as u32);
}

/// Tries the point 20 from Harry along `angle`, 2 over the ground: it must lie from his height to 2 above him, no higher
/// than its cruise height, near the camera's chunks (in a demo) and on ground not of the default kind. Then it is put there
/// facing back along `angle` give or take 11.25 degrees, its target 30 ahead at that height (the original took the target's
/// z from the point's x: fixed, listed in the differences); whether the way there is clear.
fn appear_at(w: &mut World, who: usize, angle: i32) -> bool {
    let [hx, hy, hz] = w.harry.position;
    let x = hx.wrapping_add(mul(maths::sin(&w.data, angle), q12(20.0)));
    let z = hz.wrapping_add(mul(maths::cos(&w.data, angle), q12(20.0)));
    let y = ground_height(w, x, z).wrapping_sub(q12(2.0));
    if y < hy.wrapping_sub(q12(2.0))
        || hy < y
        || y < cruise_height(w)
        || !near_camera_chunks(w, x, z)
        || ground_kind(w, x, z) == GROUND_DEFAULT
    {
        return false;
    }
    let turn = ((w.random.next_fraction() - deg(180.0)) >> 4) + deg(180.0);
    let c = &mut w.chars.list[who];
    c.position = [x, y, z];
    c.rotation[1] = angle.wrapping_add(turn) as i16;
    let heading = c.rotation[1] as i32;
    let data = std::sync::Arc::clone(&w.data);
    let a = w.chars.list[who].air_mut();
    a.target = [x.wrapping_add(mul(maths::sin(&data, heading), q12(30.0))), y, z.wrapping_add(mul(maths::cos(&data, heading), q12(30.0)))];
    let target = a.target;
    clear_path(w, who, target, false).0
}

/// At move 9's speed, its timer 10 seconds.
fn set_coming(w: &mut World, t: &AirScreamerTables, who: usize) {
    w.chars.list[who].move_speed = mv(t, 9).target;
    set_timer(w, who, q12(10.0) as u32);
}

/// Appears 20 from Harry out of his sight, 2 over the ground: of 16 headings from him 22.5 degrees apart (from behind him
/// give or take 5.6 degrees, one way round or the other at random), the first more than 90 degrees off where he faces whose
/// point will do (`appear_at`); then at move 9's speed, its timer 10 seconds. None found: 50 off him in x and z at twice its
/// cruise height.
pub(super) fn appear_out_of_sight(w: &mut World, t: &AirScreamerTables, who: usize) {
    let facing = w.harry.rotation[1] as i32;
    let step = if w.random.next_fraction() < q12(0.5) { deg(22.5) } else { -deg(22.5) };
    let behind = ((w.random.next_fraction() - deg(180.0)) >> 5) + deg(180.0);
    let mut angle = facing.wrapping_add(behind);
    let quarter = deg(90.0);
    for _ in 0..16 {
        let off = wrap(facing.wrapping_sub(angle));
        if (off < -quarter || off >= quarter) && appear_at(w, who, angle) {
            set_coming(w, t, who);
            return;
        }
        angle = angle.wrapping_add(step);
    }
    let height = cruise_height(w).wrapping_mul(2);
    put_far_off(w, who, height);
}

/// Appears 20 from Harry, 2 over the ground: of 16 headings from him 22.5 degrees apart, from one at random, the first whose
/// point will do (`appear_at`); then at move 9's speed, its timer 10 seconds. None found: 50 off him at its cruise height.
pub(super) fn appear_round_harry(w: &mut World, t: &AirScreamerTables, who: usize) {
    let mut angle = w.random.next_fraction();
    for _ in 0..16 {
        if appear_at(w, who, angle) {
            set_coming(w, t, who);
            return;
        }
        angle = angle.wrapping_add(deg(22.5));
    }
    let height = cruise_height(w);
    put_far_off(w, who, height);
}

/// Calls another of its kind, at `chance` (a draw made every time): unless the frame was late (4 frames or more passed), it
/// counts those of its kind in the places in use, two for one dying or stunned, three for the others; under 5 by thirds
/// (rounded up), one spawns at spawn point `spawn_point` (its mark among the points out cleared) 20 east of Harry, at spawn
/// step 10.
pub(super) fn call_another(w: &mut World, who: usize, spawn_point: i32, chance: i32) {
    if chance < w.random.next_fraction() || w.clock.uncapped_frames >= 4 {
        return;
    }
    let kind = w.chars.list[who].kind;
    let count: i32 = w
        .chars
        .list
        .iter()
        .filter(|c| c.used && c.kind == kind)
        .map(|c| match c.control_state {
            states::DYING | states::STUNNED_ON_FOOT | states::HOVER_STRUCK_BEHIND | states::HOVER_STUNNED | states::GLIDE_STUNNED => 2,
            _ => 3,
        })
        .sum();
    if (count + 2) / 3 < 5 {
        let point = spawn_point & 0x1F;
        spawn::set_spawned(&mut w.chars, point, false);
        let [hx, _, hz] = w.harry.position;
        spawn::spawn(w, kind, point, hx.wrapping_add(q12(20.0)), hz, 0, 10);
    }
}

/// Which side of Harry `appear_by_box` brings it in from: +z, -z, +x, -x.
const FROM_PLUS_Z: i32 = 0;
const FROM_MINUS_Z: i32 = 1;
const FROM_PLUS_X: i32 = 2;
const FROM_MINUS_X: i32 = 3;

/// Appears on the circle of 20 round Harry at height 2 (up), from a side picked by where he stands against the box from
/// (-8, -8) to (16, 8): outside it, the side the box lies on (off a corner, by which way he is farther out); inside it, the
/// side he faces. Its x (from the +z or -z side) or z (from +x or -x) is halfway between his and its own, kept in the box;
/// where the circle does not reach that far, it is level with him on the other axis and faces along it. Then at move 9's
/// speed, its timer 10 seconds, its target 30 ahead give or take 1.4 degrees.
pub(super) fn appear_by_box(w: &mut World, t: &AirScreamerTables, who: usize) {
    let [x, _, z] = w.chars.list[who].position;
    let [hx, _, hz] = w.harry.position;
    let (min_x, max_x, min_z, max_z) = (q12(-8.0), q12(16.0), q12(-8.0), q12(8.0));
    let column = if hx > max_x { 2 } else { (hx >= min_x) as i32 };
    let row = if hz <= max_z { (hz >= min_z) as i32 } else { 2 };
    let mut side = match column + row * 3 {
        8 => {
            if hx.wrapping_sub(max_x) > hz.wrapping_sub(max_z) { FROM_PLUS_Z } else { FROM_PLUS_X }
        }
        6 => {
            if min_x.wrapping_sub(hx) > hz.wrapping_sub(max_z) { FROM_PLUS_Z } else { FROM_MINUS_X }
        }
        7 => FROM_PLUS_Z,
        5 => FROM_PLUS_X,
        4 => match ((w.harry.rotation[1] as i32 - deg(45.0)) & 0xFFF) / deg(90.0) {
            1 => FROM_MINUS_X,
            2 => FROM_PLUS_Z,
            3 => FROM_PLUS_X,
            _ => FROM_MINUS_Z,
        },
        3 => FROM_MINUS_X,
        1 => FROM_MINUS_Z,
        2 => {
            if hx.wrapping_sub(max_x) > min_z.wrapping_sub(hz) { FROM_MINUS_Z } else { FROM_PLUS_X }
        }
        _ => {
            if min_x.wrapping_sub(hx) > min_z.wrapping_sub(hz) { FROM_MINUS_Z } else { FROM_MINUS_X }
        }
    };
    let (nx, nz);
    if side == FROM_PLUS_Z || side == FROM_MINUS_Z {
        nx = (x.wrapping_add(hx) / 2).clamp(min_x, max_x);
        let left = q12(400.0).wrapping_sub(square(nx.wrapping_sub(hx)));
        if left < 0 {
            nz = hz;
            side = if nx < hx { FROM_PLUS_X } else { FROM_MINUS_X };
        } else {
            let way = root(left);
            nz = if side == FROM_PLUS_Z { way.wrapping_add(hz) } else { hz.wrapping_sub(way) };
        }
    } else {
        nz = (z.wrapping_add(hz) / 2).clamp(min_z, max_z);
        let left = q12(400.0).wrapping_sub(square(nz.wrapping_sub(hz)));
        if left < 0 {
            nx = hx;
            side = if nz < hz { FROM_PLUS_Z } else { FROM_MINUS_Z };
        } else {
            let way = root(left);
            nx = if side == FROM_PLUS_X { way.wrapping_add(hx) } else { hx.wrapping_sub(way) };
        }
    }
    let heading = match side {
        FROM_PLUS_Z => deg(180.0),
        FROM_MINUS_Z => 0,
        FROM_PLUS_X => deg(270.0),
        _ => deg(90.0),
    };
    let c = &mut w.chars.list[who];
    c.rotation[1] = heading as i16;
    c.position = [nx, q12(-2.0), nz];
    c.move_speed = mv(t, 9).target;
    set_timer(w, who, q12(10.0) as u32);
    let heading = (w.chars.list[who].rotation[1] as i32).wrapping_add((w.random.next_fraction() - deg(180.0)) >> 7);
    target_toward(w, who, q12(30.0), heading);
    plan_route(w, who);
}
