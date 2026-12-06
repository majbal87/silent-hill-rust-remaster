// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Where the automatic camera looks: at a point on a circle around the subject (pulled toward it when the camera is
//! close), or a road's fixed direction; ahead of the subject when the view button is held (at the nearest enemy when
//! there is one); and, from the subject's eyes, where Harry's head points.

use super::frame::Given;
use super::{Camera, mode, size};
use crate::maths::{self, Vector, from_angles, length, mul_fixed, to_angles_yxz, wrap};

impl Camera {
    /// The look this frame: the point ahead (`look_ahead_point`); from the eyes, that point, else the normal look
    /// moved toward it by `look_ahead`; then mixed toward where Harry's head points by `self_view`; no lower than the
    /// look's lowest height.
    pub(super) fn auto_look(
        &mut self,
        f: &Given,
        cam_mode: u32,
        size: u8,
        look_ahead: i32,
        self_view: i32,
        ground: &mut dyn FnMut(i32, i32) -> (i8, i32),
    ) {
        let ahead = self.look_ahead_point(f, size, ground);
        if cam_mode != mode::SELF_VIEW {
            self.normal_look(f, cam_mode, size);
            if look_ahead != 0 {
                let toward = |p: i32, to: i32| p.wrapping_add(look_ahead.wrapping_mul(to.wrapping_sub(p)) >> 12);
                for i in 0..3 {
                    self.look_target[i] = toward(self.look_target[i], ahead[i]);
                }
            }
        } else {
            self.look_target = ahead;
        }
        self.mix_eye_look(f, self_view as i16);
        if self.look_target[1] > self.look_max_y {
            self.look_target[1] = self.look_max_y;
        }
    }

    /// The normal look (no roll): on a fixed-angle road, a metre along the road's angles from the camera; else on a
    /// circle around the subject (1 metre in small places, 2.5 in bigger ones) at the side it faces, pulled toward the
    /// camera's side when the camera is within the circle's reach while following, at the road's look height above
    /// the subject's bottom (from the eyes: its middle).
    fn normal_look(&mut self, f: &Given, cam_mode: u32, size: u8) {
        self.look_roll = 0;
        let road = self.current_road();
        if cam_mode == mode::FIXED_ANGLE {
            let angles = [
                wrap(((road.angle_x as i32) << 4) as i16 as i32),
                wrap(((road.angle_y as i32) << 4) as i16 as i32),
                0,
            ];
            let direction = from_angles(f.data, angles, 1024);
            for i in 0..3 {
                self.look_target[i] = (direction[i] << 4).wrapping_add(self.position[i]);
            }
            return;
        }
        let look_height = road.look_height as i32;
        let (subject, position) = (self.subject, self.position);
        let to_camera = length(subject[0].wrapping_sub(position[0]), 0, subject[2].wrapping_sub(position[2]));
        let (radius, reach) = match size {
            size::TINY | size::SMALL => (4096, 12288),
            _ => (10240, 22528),
        };
        let pull = match cam_mode {
            mode::CHASE | mode::THROUGH_DOOR if to_camera < radius + reach => radius + reach - to_camera,
            _ => 0,
        };
        let y = (look_height << 8).wrapping_add(self.subject_bottom);
        let (x, z) = set_look_xz(f, &subject, &position, pull, radius, self.subject_facing);
        self.look_target[0] = x;
        self.look_target[2] = z;
        self.look_target[1] = if cam_mode == mode::SELF_VIEW { self.subject_middle } else { y };
    }

    /// Mixes the look and its roll toward the eyes' look by `rate`: the look as far from the camera, along Harry's
    /// head (his head bone's world system), steadied by what Harry is doing (his animation's status: aiming,
    /// attacking, walking, running, ...), pitched by the angle to the old look.
    fn mix_eye_look(&mut self, f: &Given, rate: i16) {
        let d = f.data;
        let anim = f.anim_status;
        let (target, position, enemy_near) = (self.look_target, self.position, self.nearest_enemy.is_some());
        let dx = target[0].wrapping_sub(position[0]);
        let dy = target[1].wrapping_sub(position[1]);
        let dz = target[2].wrapping_sub(position[2]);
        let distance = length(dx, dy, dz);
        let pitch = maths::atan2(dy.wrapping_neg(), length(dx, 0, dz)).clamp(-796, 796);
        let eye = to_angles_yxz(&f.head_bone.rotation);
        let mut eye: [i16; 3] = [eye[0] as i16, eye[1] as i16, eye[2] as i16];
        let harry_yaw = self.subject_facing;
        let head_turn = wrap(eye[1] as i32 - harry_yaw as i32);
        // Roll: kept while walking backwards (6, 7), none while aiming at an enemy (34, 35), else halved.
        match anim {
            6 | 7 => {}
            34 | 35 => {
                if enemy_near {
                    eye[2] = 0;
                }
            }
            _ => eye[2] = ((eye[2] as i32) >> 1) as i16,
        }
        // Yaw: Harry's facing, turned a little toward where his head points.
        match anim {
            44..=47 => {}
            34 | 35 => {
                if enemy_near {
                    eye[1] = harry_yaw;
                } else {
                    eye[1] = eye[1].wrapping_add(341);
                }
            }
            52 | 53 => {
                let size = head_turn.abs();
                let turn = if size > 45 {
                    let t = ((size - 45) >> 3) + 45;
                    if head_turn < 0 { -t } else { t }
                } else {
                    head_turn
                };
                eye[1] = (harry_yaw as i32 + turn) as i16;
            }
            4..=7 | 24..=27 => {
                let turn = (head_turn >> 3).clamp(-113, 113);
                eye[1] = (harry_yaw as i32 + turn) as i16;
            }
            _ => eye[1] = harry_yaw,
        }
        // Pitch: lowered for some actions.
        let lower = |eye: &mut [i16; 3], by: i32| eye[0] = (eye[0] as i32 - by) as i16;
        match anim {
            54 | 55 => {
                eye[0] = ((eye[0] as i32) >> 1) as i16;
                lower(&mut eye, 91);
            }
            52 | 53 => lower(&mut eye, 91),
            34 | 35 => {
                if enemy_near {
                    eye[0] = -79;
                } else {
                    lower(&mut eye, 91);
                }
            }
            24..=27 => {
                let direction = ((harry_yaw as i32) >> 7) & 0xF;
                if direction == 0 || direction == 5 {
                    lower(&mut eye, 11);
                }
                lower(&mut eye, 68);
            }
            _ => {}
        }
        match anim {
            4..=7 | 24..=27 | 34 | 35 | 52 | 53 => eye[0] = (eye[0] as i32 + (pitch >> 1)) as i16,
            _ => eye[0] = (pitch.wrapping_mul(2867) >> 12) as i16,
        }
        eye[0] = (eye[0] as i32).clamp(-910, 910) as i16;
        let roll = self.look_roll;
        let roll_turn = wrap(eye[2] as i32 - roll as i32);
        self.look_roll = roll.wrapping_add(mul_fixed(roll_turn, rate as i32) as i16);
        // The eyes' look, as far from the camera.
        let (pitch, yaw) = (eye[0] as i32, eye[1] as i32);
        let x = position[0]
            .wrapping_add(maths::cos(d, pitch).wrapping_mul(distance.wrapping_mul(maths::sin(d, yaw)) >> 12) >> 12);
        let z = position[2]
            .wrapping_add(maths::cos(d, pitch).wrapping_mul(distance.wrapping_mul(maths::cos(d, yaw)) >> 12) >> 12);
        let y = position[1].wrapping_sub(distance.wrapping_mul(maths::sin(d, pitch)) >> 12);
        let mix = |p: i32, to: i32| p.wrapping_add(mul_fixed(to.wrapping_sub(p), rate as i32));
        self.look_target = [mix(self.look_target[0], x), mix(self.look_target[1], y), mix(self.look_target[2], z)];
    }

    /// The point ahead of the subject: along where it faces, as far as the place allows (2.8, 5.5 or 10 metres), at
    /// 0.8 metres up; with an enemy near, short of it (0.7 metres, less when closer; at least 0.4), at the height the
    /// enemy's kind is looked at (above it; the ground under it, asked of `ground` here, its own height where the
    /// ground's kind is 0; or the events' look height), and not lower than half the enemy's distance minus 0.5 metres
    /// below the subject.
    fn look_ahead_point(&self, f: &Given, size: u8, ground: &mut dyn FnMut(i32, i32) -> (i8, i32)) -> Vector {
        let mut reach = match size {
            size::TINY => 11468,
            size::SMALL => 22528,
            _ => 40960,
        };
        let subject = self.subject;
        let mut y = subject[1].wrapping_sub(3276);
        if let Some(enemy) = self.nearest_enemy.and_then(|id| f.sighted(id)) {
            let mut distance = self.nearest_enemy_distance;
            distance = distance.wrapping_add(if distance < 6963 { distance.wrapping_mul(-2867) / 6963 } else { -2867 });
            if distance < reach {
                reach = distance;
            }
            if reach < 1638 {
                reach = 1638;
            }
            let (anchor, offset) = f.data.tables3d.characters.get(enemy.kind as usize).map_or((0, 0), |k| (k.camera_anchor, k.camera_offset_y));
            let offset = (offset as i32) << 4;
            y = match anchor {
                1 => {
                    let (kind, height) = ground(enemy.x, enemy.z);
                    let base = if kind == 0 { enemy.y } else { height };
                    base.wrapping_add(offset)
                }
                2 => self.look_y.wrapping_add(offset),
                _ => enemy.y.wrapping_add(offset),
            };
            let limit = (self.nearest_enemy_distance >> 1).wrapping_sub(2048);
            if subject[1].wrapping_add(limit) < y {
                y = subject[1].wrapping_add(limit);
            }
        }
        let facing = self.subject_facing as i32;
        [
            subject[0].wrapping_add(reach.wrapping_mul(maths::sin(f.data, facing)) >> 12),
            y,
            subject[2].wrapping_add(reach.wrapping_mul(maths::cos(f.data, facing)) >> 12),
        ]
    }

    /// The height of the look at `look` from the camera at `camera`, kept from looking up more than it may when
    /// looking ahead: the angle to a point 13 metres off and 5 metres below the camera's height, less half the
    /// picture's height (`projection` the projection distance); a look above that is lowered to it.
    pub(super) fn limit_look_up(&self, f: &Given, look: &Vector, camera: &Vector, projection: i16) -> i32 {
        let max_pitch = max_look_up(f, camera[1], projection);
        let distance = length(look[0].wrapping_sub(camera[0]), 0, look[2].wrapping_sub(camera[2]));
        let pitch = maths::atan2(look[1].wrapping_neg().wrapping_add(camera[1]), distance) as i16;
        if pitch > max_pitch {
            let up = (distance >> 4).wrapping_mul(maths::sin(f.data, max_pitch as i32));
            // Never 0: only a limit straight down has no cosine, and that needs the camera 30.9 metres or more above
            // the world's zero height (with the screen's projection; a longer one needs it higher, and an automatic
            // look has no shorter one: cutscenes that shorten it set their own look). The automatic camera stays
            // within a few metres of Harry's top, and the highest ground of the disc is 12.6 metres up
            // (`tests::no_limit_straight_down`, convert's chunks test `highest_ground`).
            let across = maths::cos(f.data, max_pitch as i32);
            return camera[1].wrapping_sub((up / across).wrapping_mul(16));
        }
        look[1]
    }
}

/// The highest a look may be when looking ahead from a camera at height `camera_y`: the angle to a point 13 metres off
/// and 5 metres below it, less half the picture's height (`projection` the projection distance).
fn max_look_up(f: &Given, camera_y: i32, projection: i16) -> i16 {
    (maths::atan2(camera_y.wrapping_add(20480), 53248) - maths::atan2(f.screen.height as i32 / 2, projection as i32))
        as i16
}

/// The look's ground point: `radius` from `center` toward `heading`, plus `pull` toward the side away from the camera
/// at `camera`; x then z.
fn set_look_xz(f: &Given, center: &Vector, camera: &Vector, pull: i32, radius: i32, heading: i16) -> (i32, i32) {
    let d = f.data;
    let away = maths::atan2(center[0].wrapping_sub(camera[0]), center[2].wrapping_sub(camera[2])) as i16 as i32;
    let x = mul_fixed(pull, maths::sin(d, away)).wrapping_add(mul_fixed(radius, maths::sin(d, heading as i32)));
    let z = mul_fixed(pull, maths::cos(d, away)).wrapping_add(mul_fixed(radius, maths::cos(d, heading as i32)));
    (center[0].wrapping_add(x), center[2].wrapping_add(z))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{data, tables};
    use super::super::{Camera, Sighted, Subject};
    use super::*;
    use crate::GameData;
    use crate::maths::Transform;
    use crate::records::tables3d::CharacterKind;
    use engine::draw2d::Screen;

    #[test]
    fn ahead_with_an_enemy() {
        let mut d = data();
        let mut kinds = vec![CharacterKind::default(); 7];
        kinds[5] = CharacterKind { camera_anchor: 1, camera_offset_y: -64, ..CharacterKind::default() };
        kinds[6] = CharacterKind { camera_anchor: 0, camera_offset_y: -64, ..CharacterKind::default() };
        let mut t3 = d.tables3d.clone();
        t3.characters = kinds;
        d = GameData { tables3d: t3, ..d };
        let mut cam = Camera::default();
        let mut switches = 0;
        cam.start_in_map(&d, &[], 0, &tables(), [0; 3], &mut switches, 224);
        cam.set_subject(&Subject { position: [0, -100, 0], facing: 0, ..Subject::default() }, 0, 0);
        let enemy = Sighted { id: 9, kind: 5, health: 1, x: 300, y: -50, z: 16384, ..Sighted::default() };
        let list = [enemy, Sighted { id: 10, kind: 6, ..enemy }];
        let bone = Transform::default();
        let f = Given { data: &d, dt: 68, view_reversed: false, self_view: false, screen: Screen { width: 320, height: 224 }, sighted: &list, head_bone: &bone, anim_status: 0 };
        // The ground query: counted, and where it was asked.
        let mut asked = Vec::new();
        let mut kind = 1i8;
        let mut ground = |x: i32, z: i32| {
            asked.push((x, z));
            (kind, -10)
        };
        // No enemy: 5.5 metres ahead in a small place, 0.8 metres up; the ground not asked.
        assert_eq!(cam.look_ahead_point(&f, 1, &mut ground), [0, -100 - 3276, 22528]);
        // An enemy 4 metres ahead whose kind anchors on the ground: 0.7 short of it, at the ground under it (asked
        // once, at its x and z) less 4 x 16 x 16.
        cam.nearest_enemy = Some(9);
        cam.nearest_enemy_distance = 16384;
        assert_eq!(cam.look_ahead_point(&f, 1, &mut ground), [0, -10 - 1024, 16384 - 2867]);
        drop(ground);
        assert_eq!(asked, vec![(300, 16384)]);
        // Ground of kind 0 under it: its own height.
        kind = 0;
        let mut ground = |x: i32, z: i32| {
            asked.push((x, z));
            (kind, -10)
        };
        assert_eq!(cam.look_ahead_point(&f, 1, &mut ground)[1], -50 - 1024);
        // A kind anchored on its own height: the ground not asked.
        cam.nearest_enemy = Some(10);
        assert_eq!(cam.look_ahead_point(&f, 1, &mut ground)[1], -50 - 1024);
        // Close: at least 0.4 metres ahead; the look no lower than the limit from the subject.
        cam.nearest_enemy_distance = 1000;
        let p = cam.look_ahead_point(&f, 1, &mut ground);
        assert_eq!(p[2], 1638);
        assert_eq!(p[1], -100 + (1000 >> 1) - 2048);
        drop(ground);
        assert_eq!(asked.len(), 2);
    }

    /// The look from the eyes (the self-view option's mode): the point ahead, then fully toward where Harry's head
    /// points, read from his head bone and what he is doing.
    #[test]
    fn look_from_the_eyes() {
        let d = data();
        let mut cam = Camera::default();
        let mut switches = 0;
        cam.start_in_map(&d, &[], 0, &tables(), [0; 3], &mut switches, 224);
        cam.set_subject(&Subject { position: [0, -100, 0], facing: 1024, ..Subject::default() }, 0, 0);
        cam.position = [0, -100 - 3276, 0];
        let bone = Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [0; 3] };
        let f = Given { data: &d, dt: 68, view_reversed: false, self_view: true, screen: Screen { width: 320, height: 224 }, sighted: &[], head_bone: &bone, anim_status: 0 };
        let mut no_ground = |_: i32, _: i32| -> (i8, i32) { panic!("the ground is asked only for an enemy") };
        // Standing (status 0): the eyes look where he faces (+x), level: 5.5 metres ahead, as far as the point ahead.
        cam.auto_look(&f, mode::SELF_VIEW, 1, 0, 4096, &mut no_ground);
        assert_eq!(cam.look_target, [22528, -100 - 3276, 0]);
        // Aiming with no enemy near (status 34): the head bone's yaw (0) turned by 341, the pitch lowered by 91 (the
        // look level, so half of 0 added).
        let aiming = Given { anim_status: 34, ..f };
        cam.auto_look(&aiming, mode::SELF_VIEW, 1, 0, 4096, &mut no_ground);
        let (cp, sp) = (maths::cos(&d, -91), maths::sin(&d, -91));
        let distance = 22528;
        assert_eq!(
            cam.look_target,
            [
                cp.wrapping_mul(distance * maths::sin(&d, 341) >> 12) >> 12,
                -100 - 3276 - (distance.wrapping_mul(sp) >> 12),
                cp.wrapping_mul(distance * maths::cos(&d, 341) >> 12) >> 12,
            ]
        );
    }

    #[test]
    fn look_circle() {
        let d = data();
        let mut cam = Camera::default();
        let mut switches = 0;
        cam.start_in_map(&d, &[], 0, &tables(), [0; 3], &mut switches, 224);
        cam.set_subject(&Subject { position: [0, 0, 0], facing: 1024, ..Subject::default() }, -500, -6963);
        cam.position = [0, -4096, -40960];
        let bone = Transform::default();
        let f = Given { data: &d, dt: 68, view_reversed: false, self_view: false, screen: Screen { width: 320, height: 224 }, sighted: &[], head_bone: &bone, anim_status: 0 };
        // Wide (the no-roads road): 2.5 metres to the side it faces (+x), no pull with the camera far off; at the
        // road's look height (8 x 256) above the bottom.
        cam.normal_look(&f, 0, 2);
        assert_eq!(cam.look_target, [10240, -500 + 2048, 0]);
        // The camera close behind: pulled away from it (toward +z) by reach + radius - distance.
        cam.position = [0, -4096, -8192];
        cam.normal_look(&f, 0, 2);
        assert_eq!(cam.look_target, [10240, -500 + 2048, 10240 + 22528 - 8192]);
    }

    /// The look-up limit has a cosine for every camera height below 30.9 metres up (to 32 metres down) and every
    /// projection an automatic look has (the screen's height to 377), so its division never meets 0; at 31 metres up
    /// with the screen's projection it would be straight down.
    #[test]
    fn no_limit_straight_down() {
        let d = data();
        let bone = Transform::default();
        let f = Given { data: &d, dt: 68, view_reversed: false, self_view: false, screen: Screen { width: 320, height: 224 }, sighted: &[], head_bone: &bone, anim_status: 0 };
        for projection in [224i16, 240, 300, 377] {
            for camera_y in -126_600..=131_072 {
                let pitch = max_look_up(&f, camera_y, projection);
                assert_ne!(maths::cos(&d, pitch as i32), 0, "camera {camera_y}, projection {projection}");
            }
        }
        assert_eq!(max_look_up(&f, -31 * 4096, 224), -1024);
    }
}
