// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's move and his landing (decision FEEL: move and land, translation actor/player/update.rs:147-246): his speed
//! slowed on a slope, the move collided with the walls and the characters, the run distance counted, then the ground:
//! he stands on it, and a drop of 0.65 metre or more makes him fall. His root bone follows him.
//!
//! The school boss's push (update.rs:179-202) acts only on that boss's map (map1_s05): Split Head's push added to his move, and what
//! the walls take back of it handed on to its next step.

use super::{set_state, state, upper};
use crate::{World, chars, maths};

/// The room of map1_s00 whose ground is level (map 3, room 13).
const MAP1_S00: i32 = 3;
const LEVEL_ROOM: i32 = 13;

/// A drop this deep (0.65 metre) makes him fall.
const FALL_DROP: i32 = 2662;

/// Moves Harry by his speed and fall (update.rs:147-246): his speed slowed on a slope (by the ground's tilt, squared),
/// the move collided, his run distance counted while his upper body runs, then the ground: he stands on it (never
/// below), and a drop of 0.65 metre or more makes him fall, backward when he moved within 90 degrees of his back
/// (unless he jumps backward), forward otherwise. His root bone follows him.
pub(super) fn move_and_land(w: &mut World) {
    let data = std::sync::Arc::clone(&w.data);
    let delta_time = w.clock.delta_time;
    w.harry.previous_position = w.harry.position;
    let [x, _, z] = w.harry.position;
    let surface = chars::with_space(w, |physics, space, _| physics.ground_at(space, x, z));
    let h = &mut w.harry;
    let move_x = h.move_speed.wrapping_mul(maths::sin(&data, h.heading as i32)) >> 12;
    let move_z = h.move_speed.wrapping_mul(maths::cos(&data, h.heading as i32)) >> 12;
    let slope_x = maths::cos(&data, (surface.tilt_x as i32).abs() >> 3) as i16 as i32;
    let slope_z = maths::cos(&data, (surface.tilt_z as i32).abs() >> 3) as i16 as i32;
    let along_x = ((move_x.wrapping_mul(slope_x) >> 12).wrapping_mul(slope_x) >> 12) as i16 as i32;
    let along_z = ((move_z.wrapping_mul(slope_z) >> 12).wrapping_mul(slope_z) >> 12) as i16 as i32;
    let length = maths::sqrt((along_x * along_x).wrapping_add(along_z * along_z) as u32) as i32;
    h.move_speed = if h.move_speed >= 0 { length } else { length.wrapping_neg() };
    let step = ((h.move_speed as i64 * delta_time as i64) >> 12) as i32;
    let heading = h.heading as i32;
    // A long step is scaled down for the product and back up after.
    let scale_out = if step.wrapping_add(32767) as u32 > 65534 { 4 } else { 0 };
    let scale_in = scale_out >> 1;
    let scaled = |trig: i32| ((((step >> scale_in) as i64 * (trig >> scale_in) as i64) >> 12) as i32) << scale_out;
    let boss_map = w.map.name == "map1_s05";
    let boss_push = h.boss_push;
    let mut offset = [
        scaled(maths::sin(&data, heading)),
        ((h.fall_speed as i64 * delta_time as i64) >> 12) as i32,
        scaled(maths::cos(&data, heading)),
    ];
    if boss_map {
        offset[0] = offset[0].wrapping_add(boss_push[0]);
        offset[2] = offset[2].wrapping_add(boss_push[1]);
    }
    let (_, result) = chars::with_space(w, |physics, space, _| physics.collide_character(space, space.bodies.len() - 1, offset));
    if boss_map {
        let back = |push: i32, wanted: i32, got: i32| {
            if push != 0 && ((wanted >= 0) != (got >= 0) || wanted.wrapping_abs() >= got.wrapping_abs()) { wanted.wrapping_sub(got) } else { 0 }
        };
        let back_x = back(boss_push[0], offset[0], result.offset[0]);
        let back_z = back(boss_push[1], offset[2], result.offset[2]);
        chars::split_head_add_move(w, back_x.wrapping_neg(), back_z.wrapping_neg());
    }
    let h = &mut w.harry;
    h.collision = result;
    let [rx, ry, rz] = result.offset;
    h.position = [h.position[0].wrapping_add(rx), h.position[1].wrapping_add(ry), h.position[2].wrapping_add(rz)];
    if matches!(h.upper_state, upper::RUN_FORWARD | upper::RUN_RIGHT | upper::RUN_LEFT) {
        let moved = maths::sqrt(rx.wrapping_mul(rx).wrapping_add(ry.wrapping_mul(ry)).wrapping_add(rz.wrapping_mul(rz)) as u32);
        h.run_distance = h.run_distance.wrapping_add(moved as i32);
    } else {
        h.run_distance = 0;
    }
    if w.save.map == MAP1_S00 && w.save.room == LEVEL_ROOM {
        h.collision.ground.height = 0;
    }
    if h.collision.ground.kind == 0 {
        h.collision.ground.height = h.ground_height;
    }
    if h.position[1] > h.collision.ground.height {
        h.position[1] = h.collision.ground.height;
        h.fall_speed = 0;
    }
    let moved_toward = ((maths::atan2(
        h.position[0].wrapping_sub(h.previous_position[0]),
        h.position[2].wrapping_sub(h.previous_position[2]),
    ) + 4096)
        & 4095) as i16 as i32;
    let falling = (state::FALL_FORWARD..state::KICK_ENEMY).contains(&h.state);
    if !falling && !h.walk_run_change && h.collision.ground.height.wrapping_sub(h.position[1]) >= FALL_DROP {
        let off_facing = (h.rotation[1] as i32 - moved_toward).abs();
        if (1024..3072).contains(&off_facing) {
            if h.lower_state != super::lower::JUMP_BACKWARD {
                set_state(h, state::FALL_BACKWARD);
            }
        } else {
            set_state(h, state::FALL_FORWARD);
        }
        h.aiming = 0;
    }
    h.ground_height = h.collision.ground.height;
    let position = h.position;
    if let Some(root) = h.bones.list.first_mut() {
        root.local.translation = position.map(|p| p >> 4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chars::testing::{data, folder, load_chunk, with_services, world};

    /// A fall (update.rs:220-235): over the test chunk's ground a metre up (y -4096), Harry standing still 0.65 metre
    /// above it falls forward, 1/4096 less does not; moving away from his facing he falls backward; landing below the
    /// ground he is put on it and stops falling; his root bone follows him.
    #[test]
    fn fall_at_065_metre() {
        let dir = folder("harry-fall");
        let mut w = world(data());
        with_services(&dir, |s| load_chunk(&mut w, s, &dir));
        let at = w.harry.position;
        let ground = -4096;
        let mut run = |y: i32, heading: i16, speed: i32| {
            let mut w2 = World { data: std::sync::Arc::clone(&w.data), ..World::default() };
            std::mem::swap(&mut w2.map, &mut w.map);
            w2.harry.position = [at[0], y, at[2]];
            w2.harry.heading = heading;
            w2.harry.move_speed = speed;
            w2.harry.bones.fit(1);
            w2.clock.delta_time = 136;
            move_and_land(&mut w2);
            std::mem::swap(&mut w2.map, &mut w.map);
            w2.harry
        };
        let h = run(ground - 2661, 0, 0);
        assert_eq!((h.state, h.ground_height), (state::NONE, ground));
        let h = run(ground - 2662, 0, 0);
        assert_eq!(h.state, state::FALL_FORWARD);
        let h = run(ground - 2662, 2048, 4096);
        assert_eq!(h.state, state::FALL_BACKWARD);
        let h = run(ground + 100, 0, 0);
        assert_eq!((h.position[1], h.fall_speed, h.state), (ground, 0, state::NONE));
        assert_eq!(h.bones.list[0].local.translation, [at[0] >> 4, ground >> 4, at[2] >> 4]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
