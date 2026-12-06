// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What the map asks of Harry (decisions PLAYLOOP, CHARSIN, HARRYFRAME, MAPNAME; translation actor/player/map_side.rs
//! and scripts.rs:224-268): his control handed back after a script, a script's walk along a path, and his move while a
//! script holds him (every map's code holds the same move; only which scripted states collide and which maps keep
//! their own collision result differ, listed by the running map's name, every map's).
//!
//! Every state below 58 moves him against the walls and the ground, and the scripted states each map lists beside
//! them (map_side.rs:453-494): map0_s00's none (its state 74 only in map 5, never true there), and the café's
//! (map0_s01) not even his walk forward, where the scene's track carries him between the seats. The held item is shown
//! again on unfreezing (scripts.rs:228, except in map0_s00 and map0_s01).

use engine::Services;

use super::scripts::{script_state, unlock_animation, walk};
use super::{flag, lower, set_state, state, upper};
use crate::physics::{STATE_NPC, Shape};
use crate::{World, chars, maths};

/// His collision cylinder's outer radius, his box's top and its eyes' height by default (player/mod.rs:184-187).
pub(super) const OUTER_RADIUS: i16 = 942;
pub(super) const BOX_TOP: i16 = -6553;
pub(super) const BOX_EYES: i16 = -4505;

/// His flags unfreezing clears (player/mod.rs:155-163): flag 2, a sound of his animation sounded, damaged, moving.
const UNK_2: i32 = 1 << 2;
const DAMAGED: i32 = 1 << 14;

/// The maps that keep their own collision result for his scripted moves, apart from his own (map_side.rs:475-477).
const OWN_COLLISION_RESULT: [&str; 10] =
    ["map0_s00", "map2_s01", "map3_s00", "map3_s06", "map5_s02", "map5_s03", "map6_s01", "map6_s04", "map7_s02", "map7_s03"];

/// The scripted states that move Harry against the walls, beside every state below 58, by the map (map_side.rs:453-473):
/// the maps not listed collide only below 58.
const COLLIDING_SCRIPT_STATES: [(&str, &[i32]); 17] = [
    ("map1_s01", &[59, 60]),
    ("map1_s02", &[59, 60, 74]),
    ("map1_s03", &[59, 60]),
    ("map1_s06", &[59, 60]),
    ("map2_s00", &[59, 60]),
    ("map3_s01", &[59, 60]),
    ("map3_s03", &[59, 60]),
    ("map3_s04", &[59, 60]),
    ("map3_s05", &[59, 60, 81]),
    ("map4_s03", &[128, 129]),
    ("map4_s05", &[109]),
    ("map5_s00", &[59, 60]),
    ("map5_s02", &[59, 60]),
    ("map5_s03", &[59, 60]),
    ("map7_s01", &[59, 60]),
    ("map7_s02", &[59, 60]),
    ("map7_s03", &[176]),
];

/// The idle animation's status and keyframe he stands at when handed back idle (scripts.rs:216-224).
const IDLE_STATUS: u8 = 26 << 1 | 1;
const IDLE_KEYFRAME: i16 = 503;

/// A script's walk along a path: its step, the point walked to, the heading to it and to the next, the distance to it
/// last frame (map_side.rs:37-40).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Walk {
    pub step: u8,
    pub point: i32,
    pub heading: i16,
    pub toward_next: i16,
    pub distance: i32,
}

/// Split Head's push on Harry this frame (`x`, `z`, kept for his move) and the push it gives (`push`): turned along it, knocked back
/// (pushed front or back) when it has gone on long enough, hurt from a side otherwise, his health taken by its strength. Only map1_s05's
/// boss pushes him so; the same code on map1_s06 does nothing (map_side.rs:203-285).
pub fn pushed_by_boss(w: &mut World, s: &mut Services<'_>, boss: usize, x: i32, z: i32, push: [i32; 3]) {
    if w.map.name != "map1_s05" {
        return;
    }
    let toward = (maths::atan2(push[0], push[2]) + 4096) & 4095;
    let h = &mut w.harry;
    if push[0] == 0 && push[2] == 0 {
        if h.boss_push_time != 0 {
            h.boss_push_time = 0;
        }
    } else {
        h.boss_push_heading = toward as i16;
    }
    if x == 0 && z == 0 {
        return;
    }
    h.boss_push = [x, z];
    if w.chars.list[boss].health <= 0 || h.walk_run_change || h.health <= 0 {
        return;
    }
    let strength = push[0].wrapping_mul(push[0]).wrapping_add(push[2].wrapping_mul(push[2]));
    let root = maths::sqrt(strength as u32) as i32;
    h.boss_push_time = h.boss_push_time.wrapping_add(root);
    let state = h.state;
    if strength > 3072 && !(29..31).contains(&state) {
        let along = (toward - (h.rotation[1] as u16 as i32) + 4096) & 4095;
        if h.boss_push_time > 7168 {
            if (23..27).contains(&state) {
                h.state_step = 0;
                h.control_state = 0;
                h.upper.state_step = 0;
                h.upper.control_state = 0;
            }
            set_state(h, if (1024..3072).contains(&along) { 30 } else { 29 });
            let at = h.position;
            crate::sound::requests::play_at(w, s, 1326, at, 32, 0);
        } else if !(23..27).contains(&state) && state != 29 && state != 30 {
            let hurt = match along {
                512..=1535 => 26,
                1536..=2559 => 24,
                2560..=3583 => 25,
                _ => 23,
            };
            set_state(h, hurt);
        }
        let h = &mut w.harry;
        h.flags &= !flag::UNK_12;
        h.idle_time = 0;
        h.aim.flex_toward = 0;
        h.aiming = 0;
        w.combat.harry.phase = crate::combat::OVER;
        w.harry.flags &= !flag::UNK_9;
    }
    let h = &mut w.harry;
    let damage = root.wrapping_mul(if strength > 7168 { 4 } else { 64 });
    h.damage = damage;
    if h.flags & DAMAGED == 0 && strength > 3072 && strength <= 7168 {
        let at = h.position;
        crate::sound::requests::play_at(w, s, 1327, at, 32, 0);
        w.harry.step_loudness = 64;
        w.harry.flags |= DAMAGED;
    }
    if damage != 0 {
        let h = &mut w.harry;
        h.flags &= !UNK_2;
        h.health = h.health.wrapping_sub(damage);
        crate::input::hurt(w, damage);
        w.harry.damage = 0;
    }
}

/// His whole collision shape back to its defaults: his box and its offsets, his cylinder's radius and outer radius.
///
/// An original bug fixed (the owner, Nov 15): the states that lay him down or pin him (an enemy's blow, the Romper's
/// leap) shrink and shift his cylinder and box, and only their own end puts them back. Placing him at a map point
/// clears his state, so a room change during such a state left them shrunk and shifted for good, and he walked
/// through walls and doors until the next map was entered (the speedrunners' "Romper out of bounds"). Placed at a
/// point he now stands there with his collision whole, as he does entering a map.
pub fn reset_collision(shape: &mut Shape) {
    reset_collision_box(shape);
    shape.radius = super::logic::CYLINDER_RADIUS;
    shape.outer_radius = OUTER_RADIUS;
}

/// His collision box and offsets back to their defaults (player/mod.rs:458-466).
pub(super) fn reset_collision_box(shape: &mut Shape) {
    shape.top = BOX_TOP;
    shape.bottom = 0;
    shape.eyes = BOX_EYES;
    shape.cylinder_z = 0;
    shape.cylinder_x = 0;
    shape.box_z = 0;
    shape.box_x = 0;
}

/// Hands Harry's control back after a script (map_side.rs:22-25, scripts.rs:200-245): with `idle` he stands idle (both
/// bodies at the idle animation's keyframe 503), else his state starts over; the attack on him, the enemies holding
/// him and the controls are cleared, his collision and flags back to normal, his animation moving on; his upper body's
/// turn too, but not in map0_s00.
pub fn unfreeze(w: &mut World, _s: &mut Services<'_>, idle: u32) {
    let reset_flex = w.map.name != "map0_s00";
    if !matches!(w.map.name.as_str(), "map0_s00" | "map0_s01") {
        crate::items::held::show(w, true);
    }
    let h = &mut w.harry;
    h.control_disabled = false;
    if idle != 0 {
        h.state = state::NONE;
        h.upper_state = upper::NONE;
        h.lower_state = lower::NONE;
        for anim in [&mut h.anim, &mut h.upper.anim] {
            anim.status = IDLE_STATUS;
            anim.keyframe = IDLE_KEYFRAME;
            anim.time = (IDLE_KEYFRAME as i32) << 12;
            anim.alpha = 4096;
        }
    } else {
        set_state(h, state::NONE);
    }
    h.attack_received = -1;
    h.attacker = -1;
    h.holders[1] = -1;
    h.holders[0] = -1;
    h.input.release();
    h.aiming = 0;
    h.shape.outer_radius = OUTER_RADIUS;
    reset_collision_box(&mut h.shape);
    h.flags &= !(UNK_2 | flag::SOUND_PLAYED | DAMAGED | flag::MOVING);
    h.frozen = false;
    h.shape.state = STATE_NPC;
    unlock_animation(w);
    let h = &mut w.harry;
    h.previous_position[0] = h.position[0];
    h.previous_position[2] = h.position[2];
    if reset_flex {
        h.flex_y = 0;
        h.flex_x = 0;
    }
}

/// Walks Harry along a script's path, one step a call (map_side.rs:34-175): `path` the waypoints (x, y, z), `count`
/// how many he walks: turn to the first point (by the turn states; on the spot within 5.6 degrees) and start the walk
/// or run `state` unless he is already there; then point by point, turning toward the next at most 2.8 degrees a frame
/// (22.5 when far off), his head toward it, the next point taken when he is near (nearer the slower the state) or
/// moving away; at the last, turn to `angle` and stand. True once he stands at the end.
pub fn walk_path(w: &mut World, state: i32, path: &[[i32; 3]], angle: i16, count: i32) -> bool {
    let delta_time = w.clock.delta_time;
    let angle = ((angle as i32 + 4096) & 4095) as i16;
    let point = |i: i32| usize::try_from(i).ok().and_then(|i| path.get(i)).copied().unwrap_or_default();
    let h = &mut w.harry;
    let [x, _, z] = h.position;
    let distance_to = |i: i32| {
        let p = point(i);
        let dx = x.wrapping_sub(p[0]) >> 4;
        let dz = z.wrapping_sub(p[2]) >> 4;
        maths::sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)) as u32) as i32
    };
    let heading_to = |i: i32| {
        let p = point(i);
        maths::atan2(p[0].wrapping_sub(x), p[2].wrapping_sub(z))
    };
    let turn_state = |h: &mut super::Harry, turn: i32| {
        if turn < 0 {
            h.cutscene_walk = walk::TURN_LEFT;
            set_state(h, script_state::TURN_LEFT);
        } else {
            h.cutscene_walk = walk::TURN_RIGHT;
            set_state(h, script_state::TURN_RIGHT);
        }
    };
    let near = |turn: i32| turn.abs() < 64;
    let facing = |h: &super::Harry| h.rotation[1] as i32;
    h.flex_y = 0;
    match h.walk.step {
        0 => {
            h.walk.point = 0;
            h.walk.step = 1;
        }
        1 => {
            let first = point(0);
            if first[0] == x && first[2] == z {
                h.walk.step = 6;
            } else {
                h.walk.heading = ((heading_to(0) + 4096) & 4095) as i16;
                let turn = maths::shortest_turn(facing(h), h.walk.heading as i32);
                if near(turn) {
                    h.rotation[1] = h.walk.heading;
                    h.walk.step = 3;
                } else {
                    turn_state(h, turn);
                    h.walk.step = 2;
                }
            }
        }
        2 => {
            let turn = maths::shortest_turn(facing(h), h.walk.heading as i32);
            if near(turn) {
                h.rotation[1] = h.walk.heading;
                h.walk.step = 3;
            }
        }
        3 => {
            if distance_to(0).wrapping_abs() < 38 {
                set_state(h, script_state::RESET);
                h.walk.step = 8;
            } else {
                set_state(h, state);
                match state {
                    script_state::RUN_FORWARD => h.cutscene_walk = walk::RUN_FORWARD,
                    script_state::WALK_FORWARD => h.cutscene_walk = walk::WALK_FORWARD,
                    _ => {}
                }
                h.walk.step = 4;
            }
        }
        4 => {
            let at = h.walk.point;
            h.walk.heading = ((heading_to(at) + 4096) & 4095) as i16;
            h.walk.toward_next = if at + 1 < count { ((heading_to(at + 1) + 4096) & 4095) as i16 } else { h.walk.heading };
            h.walk.distance = distance_to(at);
            h.walk.step = 5;
            h.flex_y = (maths::shortest_turn(facing(h), h.walk.toward_next as i32) as i16).clamp(-512, 512);
        }
        5 => {
            let at = h.walk.point;
            let next = if at + 1 < count { at + 1 } else { at };
            h.walk.toward_next = heading_to(next) as i16;
            h.walk.toward_next = ((h.walk.toward_next as i32 + 4096) & 4095) as i16;
            let turn = maths::shortest_turn(facing(h), h.walk.toward_next as i32);
            let angle_step = (if turn < 512 { 32i32 } else { 256 }).wrapping_mul(delta_time) / 136;
            if near(turn) {
                h.rotation[1] = h.walk.toward_next;
            } else if turn < 0 {
                h.rotation[1] = h.rotation[1].wrapping_sub(angle_step as i16);
            } else {
                h.rotation[1] = h.rotation[1].wrapping_add(angle_step as i16);
            }
            h.rotation[1] = ((h.rotation[1] as i32 + 4096) & 4095) as i16;
            let mut distance = distance_to(at);
            // (the walk's reach from the state's number, as the game does)
            let reach = (state - 53).wrapping_mul(614).wrapping_add(614) >> 4;
            if distance < reach || h.walk.distance < distance && at != count - 1 {
                h.walk.point = at.wrapping_add(1) as i16 as i32;
                distance = distance_to(h.walk.point);
                h.walk.step = if h.walk.point == count { 6 } else { 4 };
            }
            h.walk.distance = distance;
            h.flex_y = (maths::shortest_turn(facing(h), h.walk.toward_next as i32) as i16).clamp(-512, 512);
        }
        6 => {
            let turn = maths::shortest_turn(facing(h), angle as i32);
            if near(turn) {
                h.rotation[1] = angle;
                h.walk.step = 8;
            } else {
                turn_state(h, turn);
                h.walk.step = 7;
            }
        }
        7 => {
            let turn = maths::shortest_turn(facing(h), angle as i32);
            if near(turn) {
                h.rotation[1] = angle;
                set_state(h, script_state::RESET);
                h.cutscene_walk = walk::RUN_FORWARD;
                h.walk.step = 8;
            }
        }
        8 => {
            h.restart_asked = 1;
            h.walk.heading = 0;
            h.walk.step = 0;
            h.speed = 0;
            return true;
        }
        _ => {}
    }
    false
}

/// Whether Harry moves against the map's walls and ground in his state (map_side.rs:479-494): every state below 58,
/// and the map's scripted ones (state 74 only in map 5, map0_s00's included); in the café (map0_s01) never while he
/// walks forward.
fn collides(w: &World) -> bool {
    let state = w.harry.state;
    let mut collides = state < 58;
    if !collides {
        if w.map.name == "map0_s00" {
            if state == 74 {
                collides = w.save.map == 5;
            }
        } else if let Some((_, states)) = COLLIDING_SCRIPT_STATES.iter().find(|(m, _)| *m == w.map.name) {
            collides = states.contains(&state) && (state != 74 || w.save.map == 5);
        }
    }
    if w.map.name == "map0_s01" && state == script_state::WALK_FORWARD {
        collides = false;
    }
    collides
}

/// Harry's move while a script holds him (map_side.rs:500-580, the map hook BC): by his speed and fall, against the
/// walls and the ground in the states the map lets collide (his speed slowed on a slope), else straight through on the
/// ground plane (held at height 0 but in states 87-88 and 106); his turn speed from the map's turn; his root bone
/// follows him.
pub(super) fn script_move(w: &mut World, _s: &mut Services<'_>) {
    let data = std::sync::Arc::clone(&w.data);
    let delta_time = w.clock.delta_time;
    let colliding = collides(w);
    let own_result = OWN_COLLISION_RESULT.contains(&w.map.name.as_str());
    let heading = w.harry.heading as i32;
    let (along_x, along_z) = if colliding {
        let [x, _, z] = w.harry.position;
        let surface = chars::with_space(w, |physics, space, _| physics.ground_at(space, x, z));
        let speed = w.harry.move_speed;
        let move_x = speed.wrapping_mul(maths::sin(&data, heading)) >> 12;
        let move_z = speed.wrapping_mul(maths::cos(&data, heading)) >> 12;
        let slope_x = maths::cos(&data, (surface.tilt_x as i32).abs() >> 3) as i16 as i32;
        let slope_z = maths::cos(&data, (surface.tilt_z as i32).abs() >> 3) as i16 as i32;
        (
            ((move_x.wrapping_mul(slope_x) >> 12).wrapping_mul(slope_x) >> 12) as i16 as i32,
            ((move_z.wrapping_mul(slope_z) >> 12).wrapping_mul(slope_z) >> 12) as i16 as i32,
        )
    } else {
        let speed = w.harry.move_speed;
        (
            (speed.wrapping_mul(maths::sin(&data, heading)) >> 12) as i16 as i32,
            (speed.wrapping_mul(maths::cos(&data, heading)) >> 12) as i16 as i32,
        )
    };
    let h = &mut w.harry;
    let length = maths::sqrt((along_x * along_x).wrapping_add(along_z * along_z) as u32) as i32;
    h.move_speed = if h.move_speed >= 0 { length } else { length.wrapping_neg() };
    let step = ((h.move_speed as i64 * delta_time as i64) >> 12) as i32;
    let scale_out = if step.wrapping_add(32767) as u32 >= 65535 { 4 } else { 0 };
    let scale_in = scale_out >> 1;
    let scaled = |trig: i32| ((((step >> scale_in) as i64 * (trig >> scale_in) as i64) >> 12) as i32) << scale_out;
    let offset = [
        scaled(maths::sin(&data, heading)),
        ((h.fall_speed as i64 * delta_time as i64) >> 12) as i32,
        scaled(maths::cos(&data, heading)),
    ];
    if colliding {
        let (_, mut result) = chars::with_space(w, |physics, space, _| physics.collide_character(space, space.bodies.len() - 1, offset));
        let h = &mut w.harry;
        let [rx, ry, rz] = result.offset;
        h.position = [h.position[0].wrapping_add(rx), h.position[1].wrapping_add(ry), h.position[2].wrapping_add(rz)];
        if result.ground.kind == 0 {
            result.ground.height = h.ground_height;
        }
        if h.position[1] > result.ground.height {
            h.position[1] = result.ground.height;
            h.fall_speed = 0;
        }
        if own_result {
            h.script_collision = result;
        } else {
            h.collision = result;
        }
    } else {
        h.position[0] = h.position[0].wrapping_add(offset[0]);
        h.position[2] = h.position[2].wrapping_add(offset[2]);
        if h.state < 87 || h.state >= 89 && h.state != 106 {
            h.position[1] = 0;
        }
        h.fall_speed = 0;
    }
    let h = &mut w.harry;
    h.rotation_speed[1] = if delta_time == 0 { 0 } else { (h.script_turn << 8).wrapping_div(delta_time) as i16 };
    let position = h.position;
    if let Some(root) = h.bones.list.first_mut() {
        root.local.translation = position.map(|p| p >> 4);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::{data, with_services, world};
    use crate::harry::scripts::freeze;

    /// Unfreezing in map0_s00 (scripts.rs:200-245, map_side.rs:22-25): control back, idle at keyframe 503 on both bodies,
    /// the attack and holders cleared, the box back to its default, not frozen, colliding as an NPC; his upper body's turn
    /// kept (map0_s00 keeps it); in another map it is cleared.
    #[test]
    fn freeze_then_unfreeze_in_map0_s00() {
        let mut w = world(data());
        w.map.name = "map0_s00".into();
        with_services(Path::new("/nonexistent"), |s| {
            freeze(&mut w, s);
            (w.harry.attack_received, w.harry.holders, w.harry.flex_y) = (48, [2, 1, -1, -1], 300);
            unfreeze(&mut w, s, 1);
        });
        let h = &w.harry;
        assert!(!h.control_disabled && !h.frozen);
        assert_eq!((h.state, h.anim.status, h.anim.keyframe, h.upper.anim.time), (0, 53, 503, 503 << 12));
        assert_eq!((h.attack_received, h.holders[0], h.holders[1]), (-1, -1, -1));
        assert_eq!((h.shape.top, h.shape.eyes, h.shape.outer_radius, h.shape.state), (BOX_TOP, BOX_EYES, OUTER_RADIUS, STATE_NPC));
        assert!(h.anim.unlocked && h.upper.anim.unlocked);
        assert_eq!(h.flex_y, 300);
        w.map.name = "map0_s01".into();
        with_services(Path::new("/nonexistent"), |s| unfreeze(&mut w, s, 0));
        assert_eq!(w.harry.flex_y, 0);
    }

    /// The states that move him against the walls (map_side.rs:453-494): every state below 58 in any map, but his walk
    /// forward (53) in the café, where the others below 58 still do; a map's listed states (map3_s05's 81, map7_s03's
    /// 176), none of an unlisted map; state 74 only in map 5 (map1_s02 itself, never the first street).
    #[test]
    fn states_that_collide_by_map() {
        let mut w = world(data());
        let mut collides_in = |map: &str, save_map: i32, state: i32| {
            w.map.name = map.into();
            w.save.map = save_map;
            w.harry.state = state;
            collides(&w)
        };
        assert!(collides_in("map0_s00", 0, 53) && collides_in("map6_s02", 36, 53));
        assert!(!collides_in("map0_s01", 1, 53));
        assert!(collides_in("map0_s01", 1, 51) && collides_in("map0_s01", 1, 52));
        assert!(!collides_in("map0_s01", 1, 93));
        assert!(collides_in("map3_s05", 21, 81) && !collides_in("map3_s05", 21, 69));
        assert!(collides_in("map7_s03", 43, 176) && !collides_in("map7_s03", 43, 153));
        assert!(collides_in("map4_s03", 26, 128) && collides_in("map4_s05", 28, 109) && collides_in("map1_s06", 9, 60));
        assert!(!collides_in("map6_s01", 35, 70));
        assert!(collides_in("map1_s02", 5, 74) && !collides_in("map1_s02", 4, 74));
        assert!(!collides_in("map0_s00", 0, 74) && collides_in("map0_s00", 5, 74));
    }

    /// A scripted walk to one point 4 metres ahead along +z (map_side.rs:34-175), facing it: the walk's first step starts,
    /// the second finds him facing it, the fourth starts the walk (state 53), the fifth and sixth take the point when he is within reach, then he
    /// turns to the end angle he already faces and stands: true, his speed 0 and a restart asked.
    #[test]
    fn scripted_walk_to_a_point() {
        let mut w = world(data());
        w.clock.delta_time = 136;
        w.harry.position = [0, 0, 0];
        let path = [[0, 0, 4 << 12]];
        let walk = |w: &mut World| walk_path(w, script_state::WALK_FORWARD, &path, 0, 1);
        assert!(!walk(&mut w));
        assert_eq!(w.harry.walk.step, 1);
        assert!(!walk(&mut w));
        assert_eq!(w.harry.walk.step, 3);
        assert!(!walk(&mut w));
        assert_eq!((w.harry.walk.step, w.harry.state, w.harry.cutscene_walk), (4, 53, walk::WALK_FORWARD));
        assert!(!walk(&mut w));
        assert_eq!((w.harry.walk.step, w.harry.walk.distance), (5, 1024));
        // Walked there: within the walk's reach (614 >> 4 = 38).
        w.harry.position = [0, 0, (4 << 12) - 100];
        assert!(!walk(&mut w));
        assert_eq!((w.harry.walk.point, w.harry.walk.step), (1, 6));
        assert!(!walk(&mut w));
        assert_eq!(w.harry.walk.step, 8);
        w.harry.speed = 900;
        assert!(walk(&mut w));
        assert_eq!((w.harry.walk.step, w.harry.speed, w.harry.restart_asked), (0, 0, 1));
    }
}
