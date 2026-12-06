// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Where the automatic camera goes: an ideal place for the mode (behind the subject within its road, at a
//! fixed-angle road's angle, from the eyes, on the through-door rail), a target point that moves toward it a limited
//! step a frame (swung out of the way in front of the subject, kept within the road's heights), and the camera itself,
//! accelerating toward the target point and braking to arrive.

use super::frame::Given;
use super::roads::{Check, box_distance, keep_in_road, shrink_axis};
use super::{Camera, bounds, clamp, flag, mode, polyline, road_flag, size};
use crate::maths::{self, Steer, Vector, approach_speed, length, mul_fixed, steer_xz, wrap};
use crate::records::maps::RoadArea;
use crate::records::tables3d::Movement;

/// How far behind the head the eyes' camera sits (0.18 metres).
const BEHIND_HEAD: i32 = 737;

/// The map kinds whose doors have the narrower through-door turn.
const ER2: i32 = 10;
const HP: i32 = 13;
const HU: i32 = 14;

impl Camera {
    /// Moves the target point this frame: toward the ideal place for the mode (jumping there on `flag::WARP_TARGET`),
    /// at most a step (`max_target_step`; from the eyes, a metre), swung out of the way in front of the subject while
    /// following (unless the road says not to), kept within the road's heights (but on the through-door rail); then
    /// its heading, velocity and speed. Still when no time passed.
    pub(super) fn auto_target(&mut self, f: &Given, cam_mode: u32, params: &Movement, road_flags: u8, size: u8) {
        // On the through-door rail with the rail off the ideal place is left where it was: the target itself.
        let mut ideal = self.target;
        match cam_mode {
            mode::SELF_VIEW => ideal = self.ideal_from_head(f),
            mode::FIXED_ANGLE => ideal = self.fixed_angle_place(f),
            mode::THROUGH_DOOR => {
                if let Some(place) = self.ideal_through_door(f) {
                    ideal = place;
                }
            }
            _ => ideal = self.road_place(f, size),
        }
        if self.flags & flag::WARP_TARGET != 0 {
            self.target = ideal;
        }
        let step = if cam_mode != mode::SELF_VIEW {
            let most = self.max_target_step(f, params);
            let mut step = self.basic_step(f, &ideal, most);
            if cam_mode == mode::CHASE && road_flags & road_flag::NO_FRONT_FLIP == 0 {
                self.flip_out_of_front(f, &mut step, most, size);
            }
            if cam_mode != mode::THROUGH_DOOR {
                self.limit_step_height(&mut step);
            }
            step
        } else {
            self.basic_step(f, &ideal, 4096)
        };
        self.target_heading = maths::atan2(step[0], step[2]) as i16;
        if f.dt != 0 || self.flags & flag::WARP_TARGET != 0 {
            for i in 0..3 {
                self.target[i] = self.target[i].wrapping_add(step[i]);
                let moved = step[i].wrapping_mul(4096);
                // The game's rule for a warp in a frame where no time passes (an event step putting the camera back to
                // the automatic one, warped, while the game's clock stands still): the target's speed on each axis is
                // -1 for a step of 0 or more, else 1, for that frame.
                self.target_velocity[i] =
                    if f.dt == 0 { if moved >= 0 { -1 } else { 1 } } else { moved.wrapping_div(f.dt) };
            }
            self.target_speed = length(self.target_velocity[0], 0, self.target_velocity[2]);
            return;
        }
        self.target_velocity[0] = 0;
        self.target_velocity[2] = 0;
        self.target_speed = 0;
    }

    /// How far the target point may move this frame on the ground: the subject's speed plus a metre a second plus 8
    /// times its turning speed, at least 2.2 metres a second, at most the parameters' top speed.
    fn max_target_step(&self, f: &Given, params: &Movement) -> i32 {
        let turning = (self.subject_turn_speed as i32 * 8).wrapping_abs();
        let speed = self.subject_speed.wrapping_add(4096).wrapping_add(turning).max(9011);
        let speed = if params.max_speed_xz > speed { speed } else { params.max_speed_xz };
        mul_fixed(speed, f.dt)
    }

    /// The ideal place on a fixed-angle road: back from the subject along the road's yaw by 1.5 metres plus half the
    /// subject's distance from the road's box, and up to 0.7 metres along where it faces while the camera is within 7
    /// metres; at the subject's height; within the road.
    fn fixed_angle_place(&self, f: &Given) -> Vector {
        let d = f.data;
        let road = self.current_road();
        let yaw = ((road.angle_y as i32) << 4) as i16;
        let road_area = road.area;
        let (x0, x1, z0, z1) = bounds(&self.current.area);
        let (_, off_x, off_z) = box_distance(self.subject[0], self.subject[2], x0, x1, z0, z1, false);
        let farthest = off_z.wrapping_abs().max(off_x.wrapping_abs());
        let back = (farthest >> 1) + 6144;
        let (subject, position, facing) = (self.subject, self.position, self.subject_facing as i32);
        let to_camera = length(subject[0].wrapping_sub(position[0]), 0, subject[2].wrapping_sub(position[2]));
        let forward = if to_camera >= 28672 {
            0
        } else if to_camera > 6144 {
            ((to_camera - 28672).wrapping_mul(4096) / -22528).wrapping_mul(2867) >> 12
        } else {
            2867
        };
        let behind = yaw as i32 + 2048;
        let x = subject[0].wrapping_add(forward.wrapping_mul(maths::sin(d, facing)) >> 12);
        let x = x.wrapping_add(back.wrapping_mul(maths::sin(d, behind)) >> 12);
        let z = subject[2].wrapping_add(forward.wrapping_mul(maths::cos(d, facing)) >> 12);
        let z = z.wrapping_add(back.wrapping_mul(maths::cos(d, behind)) >> 12);
        let (x, z) = keep_in_road(x, z, &road_area);
        [x, subject[1], z]
    }

    /// The ideal place on an ordinary road: behind the subject, swinging round with it (an eighth of a turn at most a
    /// frame while it turns slowly), 1.8, 2 or 2.5 metres back by the size of the place (closer as the subject nears
    /// its road's edge or the camera is far above or below it), 0.4 metres below its top within the road's heights;
    /// within the road.
    fn road_place(&mut self, f: &Given, size: u8) -> Vector {
        let d = f.data;
        let behind = (self.subject_facing as i32 + 2048) as i16;
        let mut swing = wrap(self.ideal_heading as i32 - behind as i32);
        if (self.subject_turn_speed as i32).abs() > 227 {
            swing = clamp(swing, -136, 136);
        } else {
            swing = if swing >= 0 { 136 } else { -136 };
        }
        self.ideal_heading = wrap(swing + behind as i32) as i16;
        let usual: i32 = match size {
            size::TINY => 7372,
            size::SMALL => 8192,
            _ => 10240,
        };
        let (subject, ideal_heading) = (self.subject, self.ideal_heading as i32);
        let area = self.current.area;
        let road = self.current_road();
        let y = clamp(self.subject_top.wrapping_sub(1638), (road.min_y as i32) << 8, (road.max_y as i32) << 8);
        let height = self.position[1].wrapping_sub(subject[1]).wrapping_abs().wrapping_sub(6144).max(0);
        let (in_x, in_z) = keep_in_road(subject[0], subject[2], &area);
        let out = length(in_x.wrapping_sub(subject[0]), height, in_z.wrapping_sub(subject[2])) >> 4;
        let (blend_min, blend_max) = if size == size::TINY {
            (179, 512)
        } else if size < size::WIDE {
            (179, 768)
        } else {
            (512, 1280)
        };
        let distance = if blend_max < out {
            1638
        } else if blend_min < out {
            usual.wrapping_add((1638 - usual).wrapping_mul(out - blend_min) / (blend_max - blend_min))
        } else {
            usual
        };
        let x = subject[0].wrapping_add(mul_fixed(distance, maths::sin(d, ideal_heading)));
        let z = subject[2].wrapping_add(mul_fixed(distance, maths::cos(d, ideal_heading)));
        let (x, z) = keep_in_road(x, z, &area);
        [x, y, z]
    }

    /// The target point's step toward `ideal`: straight there when nearer than `most` on the ground, else `most`
    /// toward it; the height straight there (no change when no time passed, unless warping).
    fn basic_step(&self, f: &Given, ideal: &Vector, most: i32) -> Vector {
        let target = self.target;
        let dx = ideal[0].wrapping_sub(target[0]);
        let dz = ideal[2].wrapping_sub(target[2]);
        let distance = length(dx, 0, dz);
        let heading = maths::atan2(dx, dz) as i16 as i32;
        let (x, z) = if distance < most {
            (dx, dz)
        } else {
            (most.wrapping_mul(maths::sin(f.data, heading)) >> 12, most.wrapping_mul(maths::cos(f.data, heading)) >> 12)
        };
        let y = if f.dt == 0 && self.flags & flag::WARP_TARGET == 0 { 0 } else { ideal[1].wrapping_sub(target[1]) };
        [x, y, z]
    }

    /// Keeps the target point's height within the road's: on a settling or fixed-angle road between its two heights
    /// by how near the target is to the subject (1.2 to 7 metres); from the eyes, between them; else within a quarter
    /// of its distance past 0.3 metres of the subject's top, less a quarter metre.
    fn limit_step_height(&self, step: &mut Vector) {
        let (road, subject, target, top) = (self.current_road(), self.subject, self.target, self.subject_top);
        let to_subject = length(subject[0].wrapping_sub(target[0]), 0, subject[2].wrapping_sub(target[2]));
        let near = mul_fixed(28672 - clamp(to_subject, 4915, 28672), 706).clamp(0, 4096);
        let mix = |a: i8, b: i8| mul_fixed((a as i32) << 8, 4096 - near).wrapping_add(mul_fixed((b as i32) << 8, near));
        let (min_y, max_y) = match road.height_mode as u32 {
            mode::SETTLE => {
                let y = mix(road.max_y, road.min_y);
                (y, y)
            }
            mode::FIXED_ANGLE => {
                let y = mix(road.min_y, road.max_y);
                (y, y)
            }
            mode::SELF_VIEW => ((road.min_y as i32) << 8, (road.max_y as i32) << 8),
            _ => {
                let spread = (to_subject.wrapping_sub(1228) >> 2).max(0);
                (top.wrapping_sub(spread).wrapping_sub(1024), spread.wrapping_add(top).wrapping_sub(1024))
            }
        };
        let y = clamp(target[1].wrapping_add(step[1]), min_y, max_y);
        step[1] = y.wrapping_sub(target[1]);
    }

    /// Swings the target point's step out of the area kept clear in front of the subject (`keep_front_clear`): pushed
    /// out along the angle from the subject, within the road (a merging road's neighbour of its kind when the point
    /// has left it), at most `most` on the ground.
    fn flip_out_of_front(&mut self, f: &Given, step: &mut Vector, most: i32, size: u8) {
        let d = f.data;
        let target = self.target;
        let before_x = step[0].wrapping_add(target[0]);
        let before_z = step[2].wrapping_add(target[2]);
        let (push, push_heading, radius) = self.keep_front_clear(f, self.clear_radius, before_x, before_z, size);
        self.clear_radius = radius;
        if push <= 0 {
            return;
        }
        let current = self.current;
        let road = self.current_road();
        let area: RoadArea = if road.flags & road_flag::MERGE != 0 {
            match self.nearest_of_kind(Check::Road, road.kind, before_x, before_z, true) {
                (None, _) => self.tables.no_near_road.area,
                (Some(_), distance) if distance > 0 => current.area,
                (Some(near), _) => near.area,
            }
        } else {
            current.area
        };
        let after_x = before_x.wrapping_add(push.wrapping_mul(maths::sin(d, push_heading as i32)) >> 12);
        let after_z = before_z.wrapping_add(push.wrapping_mul(maths::cos(d, push_heading as i32)) >> 12);
        let (min_x, max_x) = shrink_axis(area.min_x, area.max_x);
        let (min_z, max_z) = shrink_axis(area.min_z, area.max_z);
        step[0] = clamp(after_x, min_x, max_x).wrapping_sub(target[0]);
        step[2] = clamp(after_z, min_z, max_z).wrapping_sub(target[2]);
        if most < length(step[0], 0, step[2]) {
            let heading = maths::atan2(step[0], step[2]) as i16 as i32;
            step[0] = mul_fixed(most, maths::sin(d, heading));
            step[2] = mul_fixed(most, maths::cos(d, heading));
        }
    }

    /// How far the point (`x`, `z`) is inside the area kept clear around the subject (0 outside), the angle from the
    /// subject to it, and the area's radius this frame (the next frame's `last_radius`). The radius depends on the
    /// angle from where the subject faces (the clear radii times 0.7 or 1 metre by the size of the place), and shrinks
    /// by at most half a metre a second from last frame's (`last_radius`, -1 none).
    pub(super) fn keep_front_clear(&self, f: &Given, last_radius: i32, x: i32, z: i32, size: u8) -> (i32, i16, i32) {
        let subject = self.subject;
        let toward = maths::atan2(x.wrapping_sub(subject[0]), z.wrapping_sub(subject[2])) as i16;
        let off_facing = wrap(toward as i32 - self.subject_facing as i32).abs() as i16;
        let base: i32 = match size {
            size::SMALL | size::WIDE => 4096,
            _ => 2867,
        };
        let mut radius = base.wrapping_mul(polyline(&self.tables.clear_radii, off_facing as i32, 0, 2048)) >> 12;
        if last_radius != -1 {
            let shrink_most = ((f.dt as i64 * -2048) >> 12) as i32;
            let change = radius.wrapping_sub(last_radius).max(shrink_most);
            radius = last_radius.wrapping_add(change);
        }
        let distance = length(x.wrapping_sub(subject[0]), 0, z.wrapping_sub(subject[2]));
        (if distance < radius { radius.wrapping_sub(distance) } else { 0 }, toward, radius)
    }

    /// Moves the camera this frame: onto the target point at once on `flag::WARP_CAMERA` (facing the way it jumped,
    /// still); else accelerated toward it on the ground (braking to stop 0.1 metres short) and in height, as the
    /// parameters say, then moved by its velocity.
    pub(super) fn move_camera(&mut self, f: &Given, params: &Movement) {
        let (pos, target, velocity) = (self.position, self.target, self.velocity);
        if self.flags & flag::WARP_CAMERA != 0 {
            self.heading = maths::atan2(target[0].wrapping_sub(pos[0]), target[2].wrapping_sub(pos[2])) as i16;
            self.position = target;
            self.velocity = [0; 3];
            return;
        }
        let steer = Steer {
            radius: 409,
            accel: params.accel_xz,
            max_speed: params.max_speed_xz,
            brake_forward: mul_fixed(params.accel_xz, 1638),
            brake_side: 49152,
        };
        let (vx, vz) = steer_xz(f.data, f.dt, velocity[0], velocity[2], pos, target, &steer);
        let brake_y = mul_fixed(params.accel_y, 4096);
        let vy = approach_speed(f.dt, velocity[1], pos[1], target[1], params.accel_y, params.max_speed_y, brake_y);
        self.velocity = [vx, vy, vz];
        self.heading = maths::atan2(vx, vz) as i16;
        for (i, v) in [vx, vy, vz].into_iter().enumerate() {
            self.position[i] = self.position[i].wrapping_add(mul_fixed(v, f.dt));
        }
    }

    /// The ideal place from the eyes: the subject's top when the look warps there; else just behind its head, turned
    /// 170 degrees from where it faces and 0.1 metres below it (with the eyes option on, 140 degrees and 0.07).
    fn ideal_from_head(&self, f: &Given) -> Vector {
        if self.flags & flag::WARP_LOOK != 0 {
            return [self.subject[0], self.subject_top, self.subject[2]];
        }
        let head = self.subject_head;
        let (turn, down) = if f.self_view { (1592, 286) } else { (1934, 409) };
        let heading = (self.subject_facing as i32).wrapping_add(turn);
        [
            head[0].wrapping_add(maths::sin(f.data, heading).wrapping_mul(BEHIND_HEAD) >> 12),
            head[1].wrapping_add(down),
            head[2].wrapping_add(maths::cos(f.data, heading).wrapping_mul(BEHIND_HEAD) >> 12),
        ]
    }

    /// The ideal place on the through-door rail, only while it is on: on its first frame 1.3 metres back along the
    /// rail; else ahead along the rail, less the more the subject faces away from it past a threshold (15 degrees in
    /// maps of kind ER2, HP and HU, else 45), and to the side as it faces; at the rail start's height.
    fn ideal_through_door(&self, f: &Given) -> Option<Vector> {
        let d = f.data;
        let (rail, facing) = (self.through_door, self.subject_facing as i32);
        if !rail.active {
            return None;
        }
        let (forward, lateral) = if self.start_through_door {
            (-5324, 0)
        } else {
            let (threshold, forward, lateral, scale): (i32, i32, i32, i32) = match self.map_kind {
                ER2 | HP | HU => (170, 3481, 2457, 2867),
                _ => (512, 3072, 2867, 2457),
            };
            let off = wrap(facing.wrapping_sub(rail.rail_heading as i32)).abs();
            let past = (off - threshold).max(0);
            // The part past the threshold, spread over the rest of half a turn (as the game scales it).
            let angle = past.wrapping_mul(0x80_0000 / (2048 - threshold)).wrapping_mul(16) >> 16;
            let forward = forward.wrapping_add(lateral.wrapping_neg().wrapping_mul(maths::cos(d, angle)) >> 12);
            let facing = facing.wrapping_sub(rail.rail_heading as i32);
            (forward, scale.wrapping_neg().wrapping_mul(maths::sin(d, facing)) >> 12)
        };
        let heading = rail.rail_heading as i32;
        let start = rail.rail_start;
        let x = start[0]
            .wrapping_add(forward.wrapping_mul(maths::sin(d, heading)) >> 12)
            .wrapping_add(lateral.wrapping_mul(maths::cos(d, heading)) >> 12);
        let z = start[2]
            .wrapping_add(forward.wrapping_mul(maths::cos(d, heading)) >> 12)
            .wrapping_add(lateral.wrapping_mul(maths::sin(d, heading).wrapping_neg()) >> 12);
        Some([x, start[1], z])
    }
}

#[cfg(test)]
mod tests {
    use super::super::frame::Given;
    use super::super::tests::{data, tables};
    use super::super::{Camera, Subject};
    use super::*;
    use crate::maths::Transform;
    use engine::draw2d::Screen;

    fn frame(d: &crate::GameData) -> Given<'_> {
        static BONE: Transform = Transform { rotation: [[0; 3]; 3], translation: [0; 3] };
        Given { data: d, dt: 68, view_reversed: false, self_view: false, screen: Screen { width: 320, height: 224 }, sighted: &[], head_bone: &BONE, anim_status: 0 }
    }

    fn camera() -> Camera {
        let mut cam = Camera::default();
        let mut switches = 0;
        cam.start_in_map(&data(), &[], 0, &tables(), [0; 3], &mut switches, 224);
        cam
    }

    #[test]
    fn clear_circle() {
        let d = data();
        let f = frame(&d);
        let mut cam = camera();
        cam.set_subject(&Subject { position: [0; 3], facing: 0, ..Subject::default() }, 0, 0);
        // Straight ahead in a wide place: 4 metres clear (16384 x 1.0); a point 1 metre ahead is 3 metres inside.
        assert_eq!(cam.keep_front_clear(&f, -1, 0, 4096, 2), (12288, 0, 16384));
        // Tiny: 0.7 of it (2867 x 16384 >> 12 = 11468).
        assert_eq!(cam.keep_front_clear(&f, -1, 0, 4096, 0).2, 11468);
        // Behind (half a turn off): the last radius, 6144; outside it, nothing to push.
        assert_eq!(cam.keep_front_clear(&f, -1, 0, -8192, 2), (0, 2048, 6144));
        // Shrinking at most half a metre a second: from 16384 by 68 x 2048 >> 12 = 34 a frame.
        assert_eq!(cam.keep_front_clear(&f, 16384, 0, -8192, 2).2, 16384 - 34);
        // Growing at once.
        assert_eq!(cam.keep_front_clear(&f, 6144, 0, 4096, 2).2, 16384);
    }

    #[test]
    fn step_limits() {
        let d = data();
        let f = frame(&d);
        let mut cam = camera();
        cam.set_subject(&Subject { position: [0; 3], move_speed: 0, ..Subject::default() }, 0, 0);
        // At least 2.2 metres a second: 9011 x 68 >> 12 = 149 a frame.
        assert_eq!(cam.max_target_step(&f, &tables().auto_move), 149);
        // Running at 4 metres a second, turning: (16384 + 4096 + 8 x 100) capped at the top speed 24576.
        cam.subject_speed = 16384;
        cam.subject_turn_speed = 100;
        assert_eq!(cam.max_target_step(&f, &tables().auto_move), (16384 + 4096 + 800) * 68 >> 12);
        cam.subject_speed = 40000;
        assert_eq!(cam.max_target_step(&f, &tables().auto_move), 24576 * 68 >> 12);
        // A step toward a far point: the most along the way; the height straight there.
        cam.flags = 0;
        cam.target = [0; 3];
        assert_eq!(cam.basic_step(&f, &[0, -100, 10000], 149), [0, -100, 149]);
        // No time passing: no change of height.
        let still = Given { dt: 0, ..frame(&d) };
        assert_eq!(cam.basic_step(&still, &[0, -100, 100], 149), [0, 0, 100]);
    }

    #[test]
    fn camera_moves_and_warps() {
        let d = data();
        let f = frame(&d);
        let mut cam = camera();
        cam.flags = flag::WARP_CAMERA;
        cam.position = [0; 3];
        cam.target = [4096, 0, 0];
        cam.move_camera(&f, &tables().auto_move);
        assert_eq!((cam.position, cam.velocity, cam.heading), ([4096, 0, 0], [0; 3], 1024));
        // From rest toward a target 5 metres along +z: accelerated by 40960 x 68 >> 12 = 680 a second.
        cam.flags = 0;
        cam.target = [4096, 0, 4096 * 5];
        cam.move_camera(&f, &tables().auto_move);
        assert_eq!(cam.velocity, [0, 0, 680]);
        assert_eq!(cam.position, [4096, 0, 680 * 68 >> 12]);
        assert_eq!(cam.heading, 0);
    }
}
