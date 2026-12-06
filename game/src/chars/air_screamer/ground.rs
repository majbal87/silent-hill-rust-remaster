// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Where an Air Screamer may fly and land, on the maps after the café: the ground it would land on, a low ceiling coming
//! down on it, whether the way ahead is clear to glide, how its glide ends, whether it leaves the ground, whether it has
//! strayed from its spawn point, the chances its control states go on to go for Harry.
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:1285-1302, :2709-2910 (Version 2), the same in each copy of its
//! code on the player's disc.
//!
//! Fixed numbers, who decided them (the game's own, all): landing within 0.2 of the ground, a low ceiling within 2 (gliding)
//! or 1 (hovering); no ground to land on below 3 metres; 0.7 above the ground it has left it; 1.5 a second is fast enough to
//! glide away; the look 2 ahead and 0.5 lower; 1.2 below the ground to clear what lies ahead; 40 metres is straying; the
//! chances, each where it is.

use super::route::clear_path;
use super::senses::harry_draw;
use super::{
    ALMOST_STILL, GROUND_7, GROUND_DEFAULT, GROUND_NONE, LARGE, WAY_BLOCKED, anims, ground_height, ground_kind, mul, q12,
};
use crate::World;
use crate::chars::enemy::anim;
use crate::environment::DARK;
use crate::maths::{self, distance_xz};

/// The Air Screamer's kind (the Night Flutter's differs).
const AIR_SCREAMER: i32 = 2;

/// Whether the dark keeps it from its ground moves: in a dark room on easy or normal, and for the Air Screamer kind on
/// hard too.
pub(super) fn dark_for_it(w: &World, who: usize) -> bool {
    w.environment.current.preset.flags & DARK != 0 && (w.save.difficulty <= 0 || w.chars.list[who].kind == AIR_SCREAMER)
}

/// Ground it does not land on: the default kind, kind 7 and none.
pub(super) fn no_landing_ground(kind: i32) -> bool {
    matches!(kind, GROUND_DEFAULT | GROUND_7 | GROUND_NONE)
}

/// Where spawn point `point` of the running place is: its place on the ground plane, on the ground there.
pub(super) fn spawn_place(w: &mut World, point: i32) -> [i32; 3] {
    let (x, z) = usize::try_from(point).ok().and_then(|i| crate::chars::spawn::point_in_force(w, i)).map_or((0, 0), |p| (p.x, p.z));
    [x, ground_height(w, x, z), z]
}

/// Whether it has come near the ground: within 0.2 of it.
pub(super) fn near_ground(w: &mut World, who: usize) -> bool {
    let [x, y, z] = w.chars.list[who].position;
    ground_height(w, x, z).wrapping_sub(q12(0.2)) < y
}

/// Whether it has come down: hovering (variable or constant) with ground to land on, and either falling (or still) within
/// 0.2 of the ground or brought down by a low ceiling within 1.
pub(super) fn has_landed(w: &mut World, who: usize) -> bool {
    let status = w.chars.list[who].anim.status as i32;
    (status == anim(anims::HOVER, true) || status == anim(anims::HOVER_CONSTANT, true))
        && ground_to_land_on(w, who)
        && ((w.chars.list[who].fall_speed >= 0 && near_ground(w, who)) || ceiling_brings_down(w, who, q12(1.0)))
}

/// Whether a low ceiling ahead brings it down: the ceiling of the trigger on its way to its target (its waypoint while the
/// way is blocked) begins within `reach`, it would fit under that ceiling on the ground where it is, and its head is above
/// it (where it is when its target lies lower, else at the target's height).
pub(super) fn ceiling_brings_down(w: &mut World, who: usize, reach: i32) -> bool {
    let c = &w.chars.list[who];
    let a = c.air();
    let to = if w.chars.air_screamers.flags & WAY_BLOCKED != 0 { a.waypoint } else { a.target };
    let [x, y, z] = c.position;
    let (dx, dy, dz) = (to[0].wrapping_sub(x), to[1].wrapping_sub(y), to[2].wrapping_sub(z));
    let top = c.shape.top as i32;
    let (along, ceiling) = w.map.physics.trigger_ahead(x, z, dx, dz);
    if reach < along || ground_height(w, x, z).wrapping_add(top) < ceiling {
        return false;
    }
    let head = (if dy < 0 { y } else { to[1] }).wrapping_add(top);
    head < ceiling
}

/// Whether it stays clear of the ground ahead: at the point it reaches in `time` (4096ths of a second) at its speed along
/// its heading, it is higher than 1.2 below the ground (or that point has no ground to land on).
pub(super) fn clears_ground_ahead(w: &mut World, who: usize, time: i32) -> bool {
    let c = &w.chars.list[who];
    let speed = mul(c.move_speed, time);
    let heading = c.heading as i32;
    let [px, y, pz] = c.position;
    let x = px.wrapping_add(mul(maths::sin(&w.data, heading), speed));
    let z = pz.wrapping_add(mul(maths::cos(&w.data, heading), speed));
    if no_landing_ground(ground_kind(w, x, z)) {
        return true;
    }
    ground_height(w, x, z).wrapping_add(q12(1.2)) > y
}

/// Whether the way ahead is clear to glide: not in the dark for it, and the way to the point 2 ahead and 0.5 lower clear.
pub(super) fn way_ahead_clear(w: &mut World, who: usize) -> bool {
    if dark_for_it(w, who) {
        return false;
    }
    let c = &w.chars.list[who];
    let [x, y, z] = c.position;
    let heading = c.rotation[1] as i32;
    let point = [
        x.wrapping_add(mul(maths::sin(&w.data, heading), q12(2.0))),
        y.wrapping_add(q12(0.5)),
        z.wrapping_add(mul(maths::cos(&w.data, heading), q12(2.0))),
    ];
    clear_path(w, who, point, false).0
}

/// Whether it has room to fly where it is: no ground to land on there, or the ceiling of the trigger it is in lies above
/// twice its height over the ground.
pub(super) fn room_to_fly(w: &mut World, who: usize) -> bool {
    let [x, _, z] = w.chars.list[who].position;
    let (_, ceiling) = w.map.physics.trigger_ahead(x, z, 0, 0);
    if no_landing_ground(ground_kind(w, x, z)) {
        return true;
    }
    let top = w.chars.list[who].shape.top as i32;
    ground_height(w, x, z).wrapping_add(top * 2) >= ceiling
}

/// Whether there is ground under it to land on: a kind it lands on, and no lower than 3 (down positive).
pub(super) fn ground_to_land_on(w: &mut World, who: usize) -> bool {
    let [x, _, z] = w.chars.list[who].position;
    if no_landing_ground(ground_kind(w, x, z)) {
        return false;
    }
    ground_height(w, x, z) <= q12(3.0)
}

/// How its glide ends, 0 while it glides on (or does not glide): 1 when it is almost still or in the dark for it; with
/// ground to land on and either near the ground or a low ceiling within 2 bringing it down, 1 when it clears the ground
/// ahead for a second, else 2.
pub(super) fn glide_end(w: &mut World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    if c.anim.status as i32 != anim(anims::GLIDE, true) {
        return 0;
    }
    if c.air().flags & ALMOST_STILL != 0 || dark_for_it(w, who) {
        return 1;
    }
    if ground_to_land_on(w, who) && (near_ground(w, who) || ceiling_brings_down(w, who, q12(2.0))) {
        return if clears_ground_ahead(w, who, q12(1.0)) { 1 } else { 2 };
    }
    0
}

/// Whether it leaves the ground: walking or standing more than 0.7 above the ground, 2 to glide away (the way ahead clear
/// and faster than 1.5), else 1 when the ceiling of the trigger it is in lies more than 2 above its head; 0 otherwise.
pub(super) fn leaves_ground(w: &mut World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    let status = c.anim.status as i32;
    if status != anim(anims::WALK, true) && status != anim(anims::STAND_IDLE, true) {
        return 0;
    }
    let [x, y, z] = c.position;
    if y >= ground_height(w, x, z).wrapping_sub(q12(0.7)) {
        return 0;
    }
    if way_ahead_clear(w, who) && w.chars.list[who].move_speed > q12(1.5) {
        return 2;
    }
    let (_, ceiling) = w.map.physics.trigger_ahead(x, z, 0, 0);
    let c = &w.chars.list[who];
    let head = c.position[1].wrapping_add(c.shape.top as i32);
    (ceiling < head.wrapping_sub(q12(2.0))) as i32
}

/// Whether variant 1 has strayed more than 40 from its spawn point; false for the others.
pub(super) fn strayed(w: &mut World, who: usize) -> bool {
    if w.chars.list[who].air().variant != 1 {
        return false;
    }
    let point = w.chars.list[who].spawn_point;
    let home = spawn_place(w, point);
    distance_xz(w.chars.list[who].position, home) > q12(40.0)
}

/// The chance (4096ths) its control state goes on to circle Harry at `distance` from him: intending 5 only, a 128th of how
/// much nearer than 10 it is plus a fifth of how strongly he draws it, less 0.2 with its first choice; halved above 300
/// health; none for the large variant; for variant 1 none in an even place of the list and halved in an odd one, for
/// variant 0 halved in an even place.
pub(super) fn chance_of_evading(w: &World, who: usize, distance: i32) -> i32 {
    let c = &w.chars.list[who];
    let a = c.air();
    let bonus = if a.choice != 0 { q12(0.1) } else { 0 };
    let mut chance = 0;
    if a.intent == 5 {
        chance = (q12(10.0).wrapping_sub(distance) / 128).max(0);
        chance = chance.wrapping_add((harry_draw(w, who) / 5).wrapping_sub(bonus * 2));
    }
    if c.health > q12(300.0) {
        chance /= 2;
    }
    let even_place = who & 1 == 0;
    match a.variant {
        LARGE => chance = 0,
        1 => chance = if even_place { 0 } else { chance / 2 },
        0 if even_place => chance /= 2,
        _ => {}
    }
    chance
}

/// The chance (4096ths) its control state goes on to go for Harry at `distance` from him, by what it intends: 3 certain, 2
/// 0.7, 0 0.4, 5 0.2, 1 and 4 0.4 and a 64th of how much nearer than 10 it is, else none; with its first choice 0.2 more
/// (0.4 for 5); plus an eighth of how much more than 1.0 Harry draws it.
pub(super) fn chance_of_going_at(w: &World, who: usize, distance: i32) -> i32 {
    let a = w.chars.list[who].air();
    let bonus = if a.choice != 0 { q12(0.1) } else { 0 };
    let base = match a.intent {
        3 => q12(1.0),
        2 => q12(0.7) + bonus * 2,
        0 => q12(0.4) + bonus * 2,
        5 => q12(0.2) + bonus * 4,
        1 | 4 => (q12(10.0).wrapping_sub(distance) / 64).max(0).wrapping_add(q12(0.4) + bonus * 2),
        _ => 0,
    };
    base.wrapping_add(harry_draw(w, who).wrapping_sub(q12(1.0)) / 8)
}
