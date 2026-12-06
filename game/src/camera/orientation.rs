// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Which way the camera faces: base angles (zero, or on a settling road a heading within the road's range and a pitch
//! from a curve), the look's angles against them, turned toward the look's target at a limited speed while keeping
//! the subject in the picture, and the camera's system from both, left for the view (with a shake from the eyes).

use super::frame::Given;
use super::{Angles, Camera, flag, mode, polyline};
use crate::maths::{self, Matrix, Order, Transform, Vector, approach_turn_speed, compose, length, mul_fixed, to_angles, to_angles_yxz, wrap};
use crate::records::tables3d::Turning;

/// The rotation from three angles turned back (Z-X-Y negated).
fn rotation(f: &Given, a: Angles) -> Matrix {
    maths::rotation(f.data, a.map(|v| v as i32), Order::ZxyInverse)
}

/// `m` transposed.
fn transpose(m: &Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| m[c][r]))
}

/// `v` turned by `m`, each component held to 16 bits (saturated) as the game's short vectors take them.
fn apply_short(m: &Matrix, v: Vector) -> Vector {
    maths::rotate(m, v).map(|c| c.clamp(i16::MIN as i32, i16::MAX as i32))
}

/// Angles held to the game's 16 bits.
fn short(v: Vector) -> Angles {
    v.map(|c| c as i16)
}

impl Camera {
    /// Turns the camera this frame: new base angles (re-expressing the look's offset when they change), the look's
    /// target angles against them (moved to keep the subject in the picture if `subject_in_view`), the offset turned
    /// toward them at the speed `params` allow (or set at once on `flag::WARP_LOOK`), and the camera's system and
    /// angles.
    pub(super) fn turn(&mut self, f: &Given, params: &Turning, cam_mode: u32, subject_in_view: bool) {
        let base = self.new_base_angles(f, cam_mode);
        if base != self.base_angles {
            self.rebase(f, base);
        }
        let base_inverse = transpose(&rotation(f, self.base_angles));
        let mut target = self.look_angles(&base_inverse);
        if subject_in_view {
            let (to_bottom, to_top) = self.subject_angles(&base_inverse);
            self.keep_subject_in_view(&mut target, &to_bottom, &to_top);
        }
        if self.flags & flag::WARP_LOOK != 0 {
            self.offset_angles = target;
            self.offset_speed = [0; 3];
        } else {
            self.turn_offset(f, &target, params);
        }
        self.make_matrix(f, base);
    }

    /// The base angles this frame: zero but on a settling road (the automatic camera's look); there the heading to the
    /// look kept within the road's range of headings (`angle_x`..`angle_y`; past it, the nearer end), turning at most
    /// a third of a turn a second from last frame's while the subject moves and the look is not steep (else last
    /// frame's; any at once on `flag::WARP_LOOK`); the pitch from the pitch to the look along a curve (0 to a quarter
    /// turn, its sign kept).
    fn new_base_angles(&self, f: &Given, cam_mode: u32) -> Angles {
        let q8 = |a: i32, b: i32| a.wrapping_sub(b) >> 4;
        let (look, pos) = (self.look_target, self.position);
        let (dx, dy, dz) = (q8(look[0], pos[0]), q8(look[1], pos[1]), q8(look[2], pos[2]));
        if self.flags & flag::USER_LOOK != 0 || cam_mode != mode::SETTLE {
            return [0; 3];
        }
        let road = self.current_road();
        let last_yaw = self.base_angles[1];
        let pitch = maths::atan2(dy.wrapping_neg(), length(dx, 0, dz)) as i16;
        let heading = maths::atan2(dx, dz) as i16;
        let from = ((road.angle_x as i32) << 4) as i16;
        let to = ((road.angle_y as i32) << 4) as i16;
        let past_from = wrap(heading as i32 - from as i32);
        let past_to = wrap(heading as i32 - to as i32);
        let mut yaw = if past_from >= 0 && past_to <= 0 {
            heading
        } else if past_from.abs() < past_to.abs() {
            from
        } else {
            to
        };
        if self.flags & flag::WARP_LOOK == 0 {
            if self.subject_speed != 0 && pitch < 853 && pitch > -853 {
                let change = wrap(yaw as i32 - last_yaw as i32);
                let most = ((f.dt as i64 * 1365) >> 12) as i16 as i32;
                let change = if change < -most {
                    -most
                } else if change > most {
                    most
                } else {
                    change
                };
                yaw = (last_yaw as i32 + change) as i16;
            } else {
                yaw = last_yaw;
            }
        }
        let steep = (pitch as i32).abs() as i16;
        let base_pitch = (polyline(&self.tables.settle_pitches, steep as i32, 0, 1024) as i16 as i32).clamp(0, 1024);
        [(if pitch < 0 { -base_pitch } else { base_pitch }) as i16, yaw, 0]
    }

    /// Changes the base angles to `base`, keeping the look where it is: the look's offset angles re-expressed against
    /// them (new base inverse x old base x offset).
    fn rebase(&mut self, f: &Given, base: Angles) {
        let old_base = rotation(f, self.base_angles);
        let new_inverse = transpose(&rotation(f, base));
        let offset = rotation(f, self.offset_angles);
        let change = maths::mul(&new_inverse, &old_base);
        let offset = maths::mul(&change, &offset);
        self.offset_angles = short(to_angles_yxz(&offset));
        self.base_angles = base;
    }

    /// The angles to the look's target against the base (`base_inverse`, the base rotation transposed), with the
    /// look's roll.
    fn look_angles(&self, base_inverse: &Matrix) -> Angles {
        let q8 = |a: i32, b: i32| (a.wrapping_sub(b) >> 4) as i16 as i32;
        let (look, pos) = (self.look_target, self.position);
        let offset = apply_short(base_inverse, [q8(look[0], pos[0]), q8(look[1], pos[1]), q8(look[2], pos[2])]);
        let (angles, _) = to_angles(offset);
        [angles[0] as i16, angles[1] as i16, self.look_roll]
    }

    /// The angles from the camera to the subject's bottom and top against the base (`base_inverse`).
    fn subject_angles(&self, base_inverse: &Matrix) -> (Angles, Angles) {
        let (camera, subject) = (self.position, self.subject);
        let to = |y: i32| {
            let offset = [
                (subject[0].wrapping_sub(camera[0]) >> 4) as i16 as i32,
                (y.wrapping_sub(camera[1]) >> 4) as i16 as i32,
                (subject[2].wrapping_sub(camera[2]) >> 4) as i16 as i32,
            ];
            short(to_angles(apply_short(base_inverse, offset)).0)
        };
        (to(self.subject_bottom), to(self.subject_top))
    }

    /// Turns the look's angles `angles` so the subject stays in the picture: its top within the picture's width and
    /// height, its bottom within its height (the top first where both cannot), by at most 30 degrees up or down.
    fn keep_subject_in_view(&self, angles: &mut Angles, to_bottom: &Angles, to_top: &Angles) {
        let bottom_pitch = wrap(to_bottom[0] as i32 - angles[0] as i32);
        let top_pitch = wrap(to_top[0] as i32 - angles[0] as i32);
        let top_yaw = wrap(to_top[1] as i32 - angles[1] as i32);
        let half_x = self.half_view_x as i32;
        let yaw = if top_yaw > half_x {
            top_yaw - half_x
        } else if -half_x > top_yaw {
            half_x + top_yaw
        } else {
            0
        } as i16;
        let half_y = self.half_view_y as i32;
        let mut pitch = (if bottom_pitch >= -half_y { 0 } else { bottom_pitch + half_y }) as i16;
        if half_y < top_pitch - pitch as i32 {
            pitch = (top_pitch - half_y) as i16;
        }
        let pitch = (pitch as i32).clamp(-341, 341);
        angles[1] = angles[1].wrapping_add(yaw);
        angles[0] = (pitch + angles[0] as i32) as i16;
    }

    /// Turns the look's offset angles toward `target` this frame: each turning speed accelerated toward the target
    /// and braked to arrive (pitch and yaw as `params` say, roll at fixed rates), then the angles moved by them.
    fn turn_offset(&mut self, f: &Given, target: &Angles, params: &Turning) {
        let (angles, speed) = (self.offset_angles, self.offset_speed);
        let brake_x = mul_fixed(params.accel_x, 32768);
        let brake_y = mul_fixed(params.accel_y, 12288);
        let turn = |i: usize, accel: i32, max: i32, brake: i32| {
            approach_turn_speed(f.dt, speed[i] as i32, angles[i] as i32, target[i] as i32, accel, max, brake)
        };
        let x = turn(0, params.accel_x, params.max_speed_x as i32, brake_x);
        let y = turn(1, params.accel_y, params.max_speed_y as i32, brake_y);
        let z = turn(2, 1638, 1638, 12288);
        let step = |a: i16, s: i16| a.wrapping_add(((s as i64 * f.dt as i64) >> 12) as i16);
        self.offset_speed = [x as i16, y as i16, z as i16];
        self.offset_angles = [step(angles[0], x as i16), step(angles[1], y as i16), step(angles[2], z as i16)];
    }

    /// The camera's system (its position in 256ths of a metre, and the base rotation `base` times the offset's) and
    /// its angles.
    fn make_matrix(&mut self, f: &Given, base: Angles) {
        let rotation = maths::mul(&rotation(f, base), &rotation(f, self.offset_angles));
        self.matrix = Transform { rotation, translation: self.position.map(|c| c >> 4) };
        self.angles = short(to_angles_yxz(&rotation));
    }

    /// Leaves the system the view is drawn from: orbiting Harry's head when asked once, a system the game set when
    /// asked once, from the eyes with a shake, else the camera's own.
    pub(super) fn hand_to_view(&mut self, f: &Given, cam_mode: u32) {
        if self.look_from_head {
            self.look_from_head = false;
            self.view = compose(f.head_bone, &orbit(f, [0, -204, 1228], 2048, 0, -819, 4096));
        } else if self.use_look_at_matrix {
            self.use_look_at_matrix = false;
            self.view = self.look_at_matrix;
        } else if cam_mode == mode::SELF_VIEW {
            self.self_view_time = self.self_view_time.wrapping_add(f.dt);
            let time = self.self_view_time;
            let shake_angles = [shake_noise(f, 4, 5688, 9102, time) as i16, shake_noise(f, 2, 4551, 11377, time) as i16, 0];
            let mut shake = rotation(f, shake_angles);
            for (row, col, speed_1, speed_2) in
                [(0, 0, 7964, 10240), (0, 1, 6826, 11377), (0, 2, 6826, 9102), (1, 0, 5688, 5688), (1, 1, 10240, 4551), (1, 2, 7395, 10808)]
            {
                shake[row][col] = (shake[row][col] as i16).wrapping_add(shake_noise(f, 12, speed_1, speed_2, time) as i16) as i32;
            }
            self.view = Transform { rotation: maths::mul(&self.matrix.rotation, &shake), translation: self.matrix.translation };
        } else {
            self.view = self.matrix;
        }
    }
}

/// A system around the point `at` (4096 to a metre) in its parent: `distance` away on the ground at heading
/// `heading` and `height` above it (Y down), looking back at the point (pitched by the height over the distance),
/// rolled by `roll`.
fn orbit(f: &Given, at: Vector, heading: i16, roll: i16, height: i32, distance: i32) -> Transform {
    let pitch = maths::atan2(height.wrapping_neg(), distance).wrapping_neg() as i16;
    let yaw = ((heading as i32).wrapping_add(2048) & 0xFFF) as i16;
    let rotation = rotation(f, [pitch, yaw, roll]);
    let translation = [
        (at[0] >> 4).wrapping_add((distance >> 4).wrapping_mul(maths::sin(f.data, heading as i32)) >> 12),
        (at[1] >> 4).wrapping_add(height >> 4),
        (at[2] >> 4).wrapping_add((distance >> 4).wrapping_mul(maths::cos(f.data, heading as i32)) >> 12),
    ];
    Transform { rotation, translation }
}

/// A shake of up to `amount`: the mean of two cosines turning at `speed_1` and `speed_2` (4.12 turns a second) at time
/// `time`, times `amount`.
fn shake_noise(f: &Given, amount: i32, speed_1: i32, speed_2: i32, time: i32) -> i32 {
    let first = maths::cos(f.data, mul_fixed(speed_1, time));
    let noise = first.wrapping_add(maths::cos(f.data, mul_fixed(speed_2, time))) >> 1;
    amount.wrapping_mul(noise) >> 12
}

#[cfg(test)]
mod tests {
    use super::super::frame::Given;
    use super::super::tests::{data, tables};
    use super::super::{Camera, RoadList, RoadRef, flag, mode};
    use super::*;
    use crate::records::maps::{CameraRoad, RoadArea};
    use engine::draw2d::Screen;

    fn frame(d: &crate::GameData) -> Given<'_> {
        static BONE: Transform = Transform { rotation: [[0; 3]; 3], translation: [0; 3] };
        Given { data: d, dt: 68, view_reversed: false, self_view: false, screen: Screen { width: 320, height: 224 }, sighted: &[], head_bone: &BONE, anim_status: 0 }
    }

    /// A camera on a settling road whose headings run from -0.25 to 0.25 of a turn (angles -64 and 64 sixteenths).
    fn settling() -> Camera {
        let area = RoadArea { min_x: -512, max_x: 512, min_z: -512, max_z: 512 };
        let road = CameraRoad { area, switch_area: area, mode: 1, angle_x: -64, angle_y: 64, ..CameraRoad::default() };
        let mut cam = Camera::default();
        let mut switches = 0;
        cam.start_in_map(&data(), &[road], 0, &tables(), [0; 3], &mut switches, 224);
        cam.current.road = RoadRef { list: RoadList::Map, place: 0 };
        cam
    }

    #[test]
    fn settle_pitch() {
        let d = data();
        let f = frame(&d);
        let mut cam = settling();
        cam.flags = flag::WARP_LOOK;
        cam.position = [0; 3];
        // Looking straight along +z, level: base pitch 0, yaw 0.
        cam.look_target = [0, 0, 40960];
        assert_eq!(cam.new_base_angles(&f, mode::SETTLE), [0, 0, 0]);
        // Looking down a quarter of a quarter turn (256): the curve's 682 at 512, 170 at 256.
        cam.look_target = [0, 40960, 40960];
        let pitch = maths::atan2(-(40960 >> 4), length(0, 0, 40960 >> 4)) as i16 as i32;
        assert_eq!(pitch, -512);
        assert_eq!(cam.new_base_angles(&f, mode::SETTLE), [-682, 0, 0]);
        // Facing past the road's range (a half turn): its nearer end; heading -1024 vs 1024 equally far: the far end.
        cam.look_target = [-40960, 0, 0];
        assert_eq!(cam.new_base_angles(&f, mode::SETTLE)[1], -1024);
        // Not warping, the subject still: last frame's yaw kept.
        cam.flags = 0;
        cam.base_angles = [0, 100, 0];
        assert_eq!(cam.new_base_angles(&f, mode::SETTLE)[1], 100);
        // Moving: at most a third of a turn a second (68 x 1365 >> 12 = 22 a frame).
        cam.subject_speed = 4096;
        assert_eq!(cam.new_base_angles(&f, mode::SETTLE)[1], 100 - 22);
        // Any other mode, or the game's look: none.
        assert_eq!(cam.new_base_angles(&f, mode::CHASE), [0; 3]);
    }

    #[test]
    fn subject_kept_in_view() {
        let mut cam = Camera { half_view_x: 300, half_view_y: 200, ..Camera::default() };
        // The top 400 off to the right: turned 100 toward it. The bottom 500 below would pitch down 300, but the top
        // (level) would then leave the picture: the top first, pitched down only 200.
        let mut angles = [0, 0, 0];
        cam.keep_subject_in_view(&mut angles, &[-500, 0, 0], &[0, 400, 0]);
        assert_eq!(angles, [-200, 100, 0]);
        let mut angles = [0, 0, 0];
        cam.keep_subject_in_view(&mut angles, &[-500, 0, 0], &[-400, 0, 0]);
        assert_eq!(angles, [-300, 0, 0]);
        // At most 341 down.
        cam.half_view_y = 100;
        let mut angles = [0, 0, 0];
        cam.keep_subject_in_view(&mut angles, &[-900, 0, 0], &[-900, 0, 0]);
        assert_eq!(angles, [-341, 0, 0]);
    }

    #[test]
    fn turning_toward_the_look() {
        let d = data();
        let f = frame(&d);
        let mut cam = Camera::default();
        // From rest toward a yaw 1000 off: the yaw speed 9011 x 68 >> 12 = 149 a second, its step 149 x 68 >> 12 = 2.
        cam.turn_offset(&f, &[0, 1000, 0], &tables().auto_turn);
        assert_eq!(cam.offset_speed, [0, 149, 0]);
        assert_eq!(cam.offset_angles, [0, 2, 0]);
    }
}
