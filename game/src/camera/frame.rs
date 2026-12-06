// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The camera's run each frame: what it knows before it moves (the view button, the picture's angles, the
//! through-door rail, the nearest enemy, the roads near the subject), how it moves this frame (`mode`), how far it
//! looks ahead and how much from the subject's eyes, and the flags and parameters that follow.

use engine::draw2d::Screen;

use super::{Camera, Inputs, Sighted, Subject, flag, mode, road_flag};
use crate::GameData;
use crate::maths::{self, Transform, Vector, length, mul_fixed, wrap};
use crate::records::tables3d::{Movement, Turning};

/// No enemy within this distance (15 metres).
const NO_ENEMY_DISTANCE: i32 = 61440;

/// The longest a dead character's time is counted (10 seconds, 4.12).
const DEATH_TIME_MAX: i32 = 40960;

/// The map kinds with a stretch where the eyes' camera is barred.
const THR: i32 = 0;
const SPR: i32 = 3;

/// What the through-door rail is told: start at the subject, end, follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ThroughDoorCommand {
    Start,
    End,
    Follow,
}

/// What a frame reads besides the camera: the game's tables, the frame's inputs, the sighted characters and what the
/// subject's eyes need.
pub(super) struct Given<'a> {
    pub data: &'a GameData,
    pub dt: i32,
    pub view_reversed: bool,
    pub self_view: bool,
    pub screen: Screen,
    pub sighted: &'a [Sighted],
    pub head_bone: &'a Transform,
    pub anim_status: i32,
}

impl Given<'_> {
    /// Whether the view button counts as pressed: held, or not held with the option reversed.
    pub fn view_pressed(&self, held: bool) -> bool {
        self.view_reversed != held
    }

    /// The sighted character whose id is `id`.
    pub fn sighted(&self, id: i32) -> Option<&Sighted> {
        self.sighted.iter().find(|s| s.id == id)
    }
}

impl Camera {
    /// The camera's run: the death times counted, the subject's roads and the nearest enemy, the mode, the target
    /// point and the camera moved, the look set and turned to, the view's system left. Returns whether the camera
    /// moved smoothly (`mode::SETTLE`) or jumped (`mode::CHASE`), for the motion blur; `CHASE` when off.
    pub(super) fn run(
        &mut self,
        data: &GameData,
        subject: &Subject,
        sighted: &mut [Sighted],
        inputs: &Inputs,
        ground: &mut dyn FnMut(i32, i32) -> (i8, i32),
    ) -> u32 {
        let (old_position, old_angles) = (self.position, self.angles);
        if !self.active {
            return mode::CHASE;
        }
        count_death_times(sighted, inputs.delta_time);
        let f = Given {
            data,
            dt: inputs.delta_time,
            view_reversed: inputs.view_reversed,
            self_view: inputs.self_view,
            screen: inputs.screen,
            sighted,
            head_bone: &subject.head_bone,
            anim_status: subject.anim_status,
        };
        self.prepare(&f, inputs.view_held, inputs.enemies_ignored);
        let warp = self.choose_current();
        let road = self.current_road();
        let (road_flags, size) = (road.flags, road.size);
        let cam_mode = self.current_mode(&f);
        let look_ahead = self.look_ahead_rate(&f, f.view_pressed(self.flags & flag::VIEW_HELD != 0), cam_mode);
        let self_view = self.self_view_rate(cam_mode);
        if self.flags & (flag::USER_MOVE | flag::USER_LOOK) == 0 {
            self.set_mode_flags(&f, cam_mode, look_ahead, warp);
        }
        if self.flags & flag::WARP_TARGET != 0 {
            self.clear_radius = -1;
        }
        let (turn_params, move_params) = self.choose_params(self_view);
        if self.flags & flag::USER_MOVE == 0 {
            self.auto_target(&f, cam_mode, &move_params, road_flags, size);
        }
        self.move_camera(&f, &move_params);
        if self.flags & flag::USER_LOOK == 0 {
            self.auto_look(&f, cam_mode, size, look_ahead, self_view, ground);
            let road = self.current_road();
            if road.flags & road_flag::LIMIT_LOOK_UP != 0
                && (road.mode as i16 as u32 == mode::CHASE || cam_mode == mode::SELF_VIEW)
            {
                self.look_target[1] = self.limit_look_up(&f, &self.look_target, &self.position, self.projection);
            }
        }
        self.turn(&f, &turn_params, cam_mode, self.flags & flag::SUBJECT_IN_VIEW != 0);
        let from = if self.look_from_head {
            super::ViewFrom::Head
        } else if self.use_look_at_matrix {
            super::ViewFrom::Set
        } else {
            super::ViewFrom::Own
        };
        self.view_from = [from, self.view_from[0]];
        self.hand_to_view(&f, cam_mode);
        self.start_through_door = false;
        let warped = self.flags & (flag::WARP_CAMERA | flag::WARP_LOOK) != 0;
        self.cut = warped && self.warp_jumps(f.dt);
        let looked_at = (self.flags & flag::WARP_LOOK != 0).then_some(self.look_target);
        self.before = (self.position, looked_at, self.projection);
        self.along_before = if warped { self.along } else { None };
        (self.along, self.jumped) = (None, false);
        self.flags &= !flag::WARP_ALL;
        smoothness(f.data, f.dt, &old_position, &self.position, &old_angles, &self.angles)
    }

    /// Whether this frame's warp jumps, so the hand-over cuts (the Efficient app's rule, Nov 28; the original has no
    /// blend, a warp there only puts the camera somewhere this frame): not where a placement goes on from last frame's
    /// (`Along`: a track's same shot, the eyes, a place's camera going along) with no jump since, nor where each part
    /// the placement puts is where it was (the camera on the place it stood on if warped, the look on the point last
    /// frame's look was warped to if warped, a track's projection kept: a still shot put again, its look turning or not,
    /// the borders' zoom sliding on; only a track's keys put a projection), each with the view drawn from what it was
    /// last frame; any other warp is one (a new shot, a placement's first step, a road's warp in
    /// or out, back to the automatic camera warped, the view taken from a bone or the head or given back).
    fn warp_jumps(&self, dt: i32) -> bool {
        let goes_on = !self.jumped
            && matches!((self.along, self.along_before), (Some(now), Some(before)) if now.goes_on_from(&before, dt));
        let (stood, looked_at, projection) = self.before;
        let tracked = matches!(self.along, Some(super::Along::Track { .. }));
        let put_again = (self.flags & flag::WARP_CAMERA == 0 || self.position == stood)
            && (self.flags & flag::WARP_LOOK == 0 || looked_at == Some(self.look_target))
            && (!tracked || self.projection == projection);
        !((goes_on || put_again) && self.view_from[0] == self.view_from[1])
    }

    /// How the camera moves this frame: from the subject's eyes when that option is on, the view button pressed and
    /// nothing stops it; along the through-door rail while that lasts (ending it when done); else as its road says.
    fn current_mode(&mut self, f: &Given) -> u32 {
        if f.self_view
            && f.view_pressed(self.flags & flag::VIEW_HELD != 0)
            && self.flags & (flag::USER_MOVE | flag::USER_LOOK | flag::NO_LOOK_AHEAD) == 0
            && !self.self_view_barred(self.subject[0], self.subject[2])
        {
            return mode::SELF_VIEW;
        }
        if self.through_door.active {
            if !self.through_door_over(f) {
                return mode::THROUGH_DOOR;
            }
            self.set_through_door(ThroughDoorCommand::End, f.dt);
        }
        self.current_road().mode as i16 as u32
    }

    /// How far the camera looks ahead of the subject, 4.12 (0 to 1): none while the game sets the look or forbids it;
    /// following or settling, fully while the view button is pressed; on the through-door rail, fully while pressed,
    /// else less the farther the subject is along the rail and the more it faces away from it. None where the camera
    /// from the eyes is barred while it is wanted.
    fn look_ahead_rate(&self, f: &Given, pressed: bool, cam_mode: u32) -> i32 {
        let mut rate;
        if self.flags & (flag::USER_LOOK | flag::NO_LOOK_AHEAD) != 0 {
            rate = 0;
        } else {
            match cam_mode {
                mode::CHASE | mode::SETTLE => rate = (pressed as i32) << 12,
                mode::THROUGH_DOOR => {
                    rate = 4096;
                    if !pressed {
                        let distance = self.through_door.distance;
                        rate = (3686 - distance.wrapping_mul(3686) / 9420).max(0);
                        if distance > 2048 {
                            let (start, subject) = (self.through_door.rail_start, self.subject);
                            let dx = subject[0].wrapping_sub(start[0]);
                            let dz = subject[2].wrapping_sub(start[2]);
                            let facing = self.subject_facing as i32;
                            let off = facing.wrapping_sub(maths::atan2(dx, dz));
                            let away = if off << 20 < 0 { -wrap(off) } else { wrap(off) };
                            rate = (rate.wrapping_mul(796 - away) / 796).max(0);
                        }
                    }
                }
                _ => rate = 0,
            }
        }
        if f.self_view
            && f.view_pressed(self.flags & flag::VIEW_HELD != 0)
            && self.flags & (flag::USER_MOVE | flag::USER_LOOK | flag::NO_LOOK_AHEAD) == 0
            && self.self_view_barred(self.subject[0], self.subject[2])
        {
            rate = 0;
        }
        rate
    }

    /// How much the look comes from the subject's eyes, 0 to 1 (4.12; 0.35 at most on the through-door rail): only
    /// from the eyes or on the rail, less as the camera gets farther from the head (none past 1.2 metres), and none
    /// with an enemy within 2 metres (fully past 4).
    fn self_view_rate(&self, cam_mode: u32) -> i32 {
        if !(mode::SELF_VIEW..=mode::THROUGH_DOOR).contains(&cam_mode) {
            return 0;
        }
        let most: i32 = if cam_mode == mode::SELF_VIEW { 4096 } else { 1433 };
        let q8 = |a: i32, b: i32| a.wrapping_sub(b) >> 4;
        let (pos, head) = (self.position, self.subject_head);
        let distance = length(q8(pos[0], head[0]), q8(pos[1], head[1]), q8(pos[2], head[2]));
        let by_distance = if distance < 128 {
            most
        } else if distance > 307 {
            0
        } else {
            most.wrapping_mul(307 - distance) / 179
        };
        let enemy = self.nearest_enemy_distance;
        let by_enemy = if enemy > 16384 {
            4096
        } else if enemy < 8192 {
            0
        } else {
            enemy.wrapping_sub(8192) / 2
        };
        let rate = by_distance.wrapping_mul(by_enemy) >> 12;
        if rate < 0 { 0 } else { rate.min(most) }
    }

    /// The flags for this frame's mode: keep the subject in the picture when following or settling without looking
    /// ahead; from the eyes, warp the camera and its target (and the look too when the button was just pressed); warp
    /// everything on `all_warp`; warp the target while looking ahead.
    fn set_mode_flags(&mut self, f: &Given, cam_mode: u32, look_ahead: i32, all_warp: bool) {
        if look_ahead == 0 {
            match cam_mode {
                mode::CHASE | mode::SETTLE => self.flags |= flag::SUBJECT_IN_VIEW,
                mode::FIXED_ANGLE | mode::SELF_VIEW | mode::THROUGH_DOOR => self.flags &= !flag::SUBJECT_IN_VIEW,
                _ => {}
            }
        } else {
            self.flags &= !flag::SUBJECT_IN_VIEW;
        }
        if cam_mode == mode::SELF_VIEW {
            self.flags |= flag::WARP_CAMERA | flag::WARP_TARGET;
            self.along = Some(super::Along::Eyes);
            if f.view_pressed(self.flags & flag::VIEW_HELD != 0)
                && !f.view_pressed(self.flags & flag::VIEW_WAS_HELD != 0)
                && f.self_view
            {
                self.flags |= flag::WARP_LOOK;
                self.jumped = true;
            }
        }
        if all_warp {
            self.flags |= flag::WARP_ALL;
            self.jumped = true;
        }
        if look_ahead != 0 {
            self.flags |= flag::WARP_TARGET;
        }
    }

    /// Before the camera moves: whether the view button is held (and was), the picture's half angles, the
    /// through-door rail (started if asked, followed), the nearest enemy, the roads near the subject (within 20
    /// metres).
    fn prepare(&mut self, f: &Given, view_held: bool, enemies_ignored: bool) {
        if f.dt != 0 {
            if self.flags & flag::VIEW_HELD != 0 {
                self.flags |= flag::VIEW_WAS_HELD;
            } else {
                self.flags &= !flag::VIEW_WAS_HELD;
            }
            if view_held {
                self.flags |= flag::VIEW_HELD;
            } else {
                self.flags &= !flag::VIEW_HELD;
            }
        }
        let projection = self.projection as i32;
        self.half_view_x = (maths::atan2(f.screen.width as i32, projection) >> 1) as i16;
        self.half_view_y = (maths::atan2(f.screen.height as i32, projection) >> 1) as i16;
        if self.start_through_door {
            self.set_through_door(ThroughDoorCommand::Start, f.dt);
        }
        self.set_through_door(ThroughDoorCommand::Follow, f.dt);
        self.find_nearest_enemy(f.sighted, enemies_ignored);
        self.find_near(0x14000, self.nearest_enemy.is_some());
    }

    /// The through-door rail: start it at the subject (its facing, 1.95 metres above the ground), end it, or follow
    /// it (the subject's distance from its start on the ground, the time on by `dt`).
    pub(super) fn set_through_door(&mut self, command: ThroughDoorCommand, dt: i32) {
        match command {
            ThroughDoorCommand::Start => {
                let door = &mut self.through_door;
                door.active = true;
                door.timer = 0;
                door.rail_heading = self.subject_facing;
                door.rail_start = [self.subject[0], self.subject_ground.wrapping_sub(7987), self.subject[2]];
            }
            ThroughDoorCommand::End => {
                self.through_door.active = false;
                self.through_door.timer = 0;
            }
            ThroughDoorCommand::Follow if self.through_door.active => {
                let start = self.through_door.rail_start;
                let dx = self.subject[0].wrapping_sub(start[0]);
                let dz = self.subject[2].wrapping_sub(start[2]);
                let door = &mut self.through_door;
                door.distance = length(dx, 0, dz);
                door.timer = door.timer.wrapping_add(dt);
            }
            ThroughDoorCommand::Follow => {}
        }
    }

    /// The nearest enemy on the ground within 15 metres, and its distance: an active one if any (any but one that
    /// holds still, unless Harry aims at it; stalkers always), else the nearest of all. Dead ones count for 1.5
    /// seconds; none while enemies are ignored.
    fn find_nearest_enemy(&mut self, sighted: &[Sighted], enemies_ignored: bool) {
        let mut nearest = (None, NO_ENEMY_DISTANCE);
        let mut nearest_active = (None, NO_ENEMY_DISTANCE);
        if enemies_ignored {
            self.nearest_enemy = None;
            self.nearest_enemy_distance = NO_ENEMY_DISTANCE;
            return;
        }
        let subject = self.subject;
        for npc in sighted {
            // An enemy (Air Screamer to Monster Cybil), alive or dead for less than 1.5 seconds, not hidden.
            let kind = npc.kind;
            if !((2..=24).contains(&kind) && (npc.death_time as i32 <= 6144 || npc.health >= 0)) || npc.hidden {
                continue;
            }
            let dx = npc.x.wrapping_sub(subject[0]);
            let dz = npc.z.wrapping_sub(subject[2]);
            if dx.wrapping_abs() >= NO_ENEMY_DISTANCE || dz.wrapping_abs() >= NO_ENEMY_DISTANCE {
                continue;
            }
            let distance = length(dx, 0, dz);
            if distance < nearest.1 {
                nearest = (Some(npc.id), distance);
            }
            // Stalkers and their kind (7-9) always count as active; others unless they hold still, except the one
            // Harry aims at.
            let active = if !(7..10).contains(&kind) { !npc.still || npc.aimed_at } else { true };
            if active && distance < nearest_active.1 {
                nearest_active = (Some(npc.id), distance);
            }
        }
        let (enemy, distance) = if nearest_active.0.is_none() { nearest } else { nearest_active };
        self.nearest_enemy = enemy;
        self.nearest_enemy_distance = distance;
    }

    /// The turning and movement parameters this frame: the game's when it sets the look or the move; else the
    /// automatic turning blended toward the eyes' by `self_view` (with yaw acceleration added for the subject's speed,
    /// up to 2 metres a second; kept as this frame's blend), and the automatic movement.
    fn choose_params(&mut self, self_view: i32) -> (Turning, Movement) {
        let turn = if self.flags & flag::USER_LOOK != 0 {
            self.user_turn.clone()
        } else {
            let (to, from) = (&self.tables.self_view_turn, &self.tables.auto_turn);
            let blend = |to: i32, from: i32| mul_fixed(to.wrapping_sub(from), self_view).wrapping_add(from);
            let mut out = Turning {
                accel_x: blend(to.accel_x, from.accel_x),
                accel_y: blend(to.accel_y, from.accel_y),
                max_speed_x: blend(to.max_speed_x as i32, from.max_speed_x as i32) as i16,
                max_speed_y: blend(to.max_speed_y as i32, from.max_speed_y as i32) as i16,
            };
            let extra = self.subject_speed.clamp(0, 8192);
            out.accel_y = out.accel_y.wrapping_add(extra);
            self.blended_turn = out.clone();
            out
        };
        let moves = if self.flags & flag::USER_MOVE != 0 { self.user_move.clone() } else { self.tables.auto_move.clone() };
        (turn, moves)
    }

    /// Whether the through-door camera is over: it is off; on for 1.2 seconds with an enemy within 1.2 metres; the
    /// subject past 2.3 metres from the rail's start, or past 0.5 metres and facing more than 70 degrees away from the
    /// way out from the start.
    fn through_door_over(&self, _f: &Given) -> bool {
        let rail = self.through_door;
        let distance = rail.distance;
        if !rail.active {
            return true;
        }
        if rail.timer > 4915 && self.nearest_enemy_distance < 4915 {
            return true;
        }
        if distance > 9420 {
            return true;
        }
        if distance > 2048 {
            let (start, subject) = (rail.rail_start, self.subject);
            let out = maths::atan2(subject[0].wrapping_sub(start[0]), subject[2].wrapping_sub(start[2]));
            let off = wrap((self.subject_facing as i32).wrapping_sub(out)).abs();
            if off > 796 {
                return true;
            }
        }
        false
    }

    /// Whether the eyes' camera is barred at (`x`, `z`): in maps of kind THR at x 201.8 to 230 metres, z -92 to -68; in
    /// maps of kind SPR at x -230 to -201, z -12 to 12.
    fn self_view_barred(&self, x: i32, z: i32) -> bool {
        match self.map_kind {
            THR => (826572..=942080).contains(&x) && (-376832..=-278528).contains(&z),
            SPR => (-942080..=-823296).contains(&x) && (-49152..=49152).contains(&z),
            _ => false,
        }
    }
}

/// Counts how long each dead character has been dead (4.12, up to 10 seconds) by the frame's time step `dt`; a living
/// one's count is 0; a place with no character is left.
fn count_death_times(sighted: &mut [Sighted], dt: i32) {
    for npc in sighted.iter_mut() {
        if npc.kind == 0 {
            continue;
        }
        if npc.health <= 0 {
            npc.death_time = npc.death_time.wrapping_add(dt as u16);
        } else {
            npc.death_time = 0;
        }
        if npc.death_time as i32 > DEATH_TIME_MAX {
            npc.death_time = DEATH_TIME_MAX as u16;
        }
    }
}

/// Whether the camera moved smoothly this frame: `mode::SETTLE` when it moved and turned little (per 60th of a second,
/// the turn scaled by the pitch's cosine), else `mode::CHASE`.
fn smoothness(data: &GameData, dt: i32, old_pos: &Vector, new_pos: &Vector, old_angles: &[i16; 3], new_angles: &[i16; 3]) -> u32 {
    // The frame's time in 60ths of a second, 4.12, 1 to 4 (a 60th being 68).
    let frames = (dt.wrapping_mul(4096) / 68).clamp(4096, 16384);
    let q8 = |a: i32, b: i32| a.wrapping_sub(b) >> 4;
    let moved = length(q8(new_pos[0], old_pos[0]), q8(new_pos[1], old_pos[1]), q8(new_pos[2], old_pos[2]));
    if moved.wrapping_mul(4096) / frames > 51 {
        return mode::CHASE;
    }
    let pitch = (new_angles[0] as i32 - old_angles[0] as i32).abs();
    if pitch * 4096 / frames > 227 {
        return mode::CHASE;
    }
    let yaw = wrap(new_angles[1] as i32 - old_angles[1] as i32).abs() * 4096 / frames;
    let yaw = yaw.wrapping_mul(maths::cos(data, new_angles[0] as i32)) >> 12;
    if yaw <= 341 { mode::SETTLE } else { mode::CHASE }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{data, tables};
    use super::*;
    use crate::records::maps::{CameraRoad, RoadArea};

    fn enemy(id: i32, kind: i32, x: i32, z: i32) -> Sighted {
        Sighted { id, kind, health: 100, x, z, ..Sighted::default() }
    }

    #[test]
    fn death_times() {
        let mut list = [
            Sighted { kind: 5, health: 0, death_time: 100, ..Sighted::default() },
            Sighted { kind: 5, health: 10, death_time: 100, ..Sighted::default() },
            Sighted { kind: 0, health: 0, death_time: 100, ..Sighted::default() },
            Sighted { kind: 5, health: -1, death_time: 40900, ..Sighted::default() },
        ];
        count_death_times(&mut list, 68);
        assert_eq!(list.map(|s| s.death_time), [168, 0, 100, 40960]);
    }

    #[test]
    fn nearest_enemy() {
        let mut cam = Camera { subject: [0, 0, 0], ..Camera::default() };
        // Kind 1 (not an enemy) and a hidden one are passed; a still one counts only when nothing active is near.
        let mut still = enemy(3, 5, 4096, 0);
        still.still = true;
        let mut hidden = enemy(4, 5, 100, 0);
        hidden.hidden = true;
        let far = enemy(5, 5, 8192, 0);
        let list = [enemy(1, 1, 10, 0), hidden, still, far];
        cam.find_nearest_enemy(&list, false);
        assert_eq!((cam.nearest_enemy, cam.nearest_enemy_distance), (Some(5), 8192));
        // Aimed at, the still one is active.
        let mut aimed = still;
        aimed.aimed_at = true;
        cam.find_nearest_enemy(&[aimed, far], false);
        assert_eq!((cam.nearest_enemy, cam.nearest_enemy_distance), (Some(3), 4096));
        // Only the still one: the nearest of all.
        cam.find_nearest_enemy(&[still], false);
        assert_eq!(cam.nearest_enemy, Some(3));
        // A stalker (7) holding still is active.
        let mut stalker = enemy(6, 7, 2048, 0);
        stalker.still = true;
        cam.find_nearest_enemy(&[stalker, far], false);
        assert_eq!(cam.nearest_enemy, Some(6));
        // A dead one counts for 1.5 seconds of its death time.
        let mut dead = enemy(7, 5, 1024, 0);
        dead.health = -1;
        dead.death_time = 6144;
        cam.find_nearest_enemy(&[dead], false);
        assert_eq!(cam.nearest_enemy, Some(7));
        dead.death_time = 6145;
        cam.find_nearest_enemy(&[dead], false);
        assert_eq!((cam.nearest_enemy, cam.nearest_enemy_distance), (None, NO_ENEMY_DISTANCE));
        // 15 metres or more on an axis: none; switch 32: none.
        cam.find_nearest_enemy(&[enemy(8, 5, 61440, 0)], false);
        assert_eq!(cam.nearest_enemy, None);
        cam.find_nearest_enemy(&[far], true);
        assert_eq!((cam.nearest_enemy, cam.nearest_enemy_distance), (None, NO_ENEMY_DISTANCE));
    }

    #[test]
    fn smooth_or_not() {
        let d = data();
        let o = [0, 0, 0];
        // One 60th: 51 sixteenths of a metre (816 world units) is still smooth, 832 is not.
        assert_eq!(smoothness(&d, 68, &o, &[816, 0, 0], &[0; 3], &[0; 3]), mode::SETTLE);
        assert_eq!(smoothness(&d, 68, &o, &[832, 0, 0], &[0; 3], &[0; 3]), mode::CHASE);
        // Two 60ths allow twice as much.
        assert_eq!(smoothness(&d, 136, &o, &[1632, 0, 0], &[0; 3], &[0; 3]), mode::SETTLE);
        // Pitch 227 a 60th, yaw 341 a 60th.
        assert_eq!(smoothness(&d, 68, &o, &o, &[0; 3], &[227, 0, 0]), mode::SETTLE);
        assert_eq!(smoothness(&d, 68, &o, &o, &[0; 3], &[228, 0, 0]), mode::CHASE);
        assert_eq!(smoothness(&d, 68, &o, &o, &[0; 3], &[0, 341, 0]), mode::SETTLE);
        assert_eq!(smoothness(&d, 68, &o, &o, &[0; 3], &[0, 342, 0]), mode::CHASE);
        // Time standing still counts as a 60th.
        assert_eq!(smoothness(&d, 0, &o, &[816, 0, 0], &[0; 3], &[0; 3]), mode::SETTLE);
    }

    fn road(area: RoadArea, mode: i8, flags: u8) -> CameraRoad {
        CameraRoad { switch_area: area, area, mode, flags, size: 1, max_y: -16, min_y: -64, look_height: -26, ..CameraRoad::default() }
    }

    /// The hand-over cuts only where the view jumps: a placement's first step and any other warp do, the next steps of
    /// a placement going on and a still shot put again do not; a track goes on only in the same shot.
    #[test]
    fn cuts_only_where_the_view_jumps() {
        use super::super::Along;
        let d = data();
        let area = RoadArea { min_x: -512, max_x: 512, min_z: -512, max_z: 512 };
        let mut cam = Camera::default();
        let mut switches = 0;
        cam.start_in_map(&d, &[road(area, 0, 0)], 1, &tables(), [0; 3], &mut switches, 224);
        let subject = Subject { head: [0, -6553, 0], ..Subject::default() };
        let inputs = Inputs { enemies_ignored: false, delta_time: 68, view_held: false, view_reversed: false, self_view: false, screen: Screen { width: 320, height: 224 } };
        let mut frame = |cam: &mut Camera| {
            cam.frame(&d, &subject, &mut [], &inputs, &mut |_, _| (0, 0));
            cam.cut
        };
        assert!(frame(&mut cam), "the start warps everything");
        let goes = Along::Goes("along");
        let mut along = |cam: &mut Camera, x: i32| {
            cam.move_along([x, -4096, -8192], None, goes);
            cam.look_along([x, -4096, 0], None, goes);
        };
        along(&mut cam, 0);
        assert!(frame(&mut cam), "a placement's first step");
        along(&mut cam, 400);
        assert!(!frame(&mut cam), "its next step");
        along(&mut cam, 800);
        cam.move_to([800, -4096, -8000], None, true);
        assert!(frame(&mut cam), "a jump in the same step");
        let mut still = |cam: &mut Camera| {
            cam.move_to([4096, -4096, 4096], None, true);
            cam.look_at([0, -4096, 0], None, true);
        };
        still(&mut cam);
        assert!(frame(&mut cam), "a still shot's first step");
        still(&mut cam);
        assert!(!frame(&mut cam), "the still shot put again");
        // The camera put on its spot again, its look turning toward a point moving on (not warped).
        cam.move_to([4096, -4096, 4096], None, true);
        cam.look_at([400, -4096, 0], None, false);
        assert!(!frame(&mut cam), "the camera put again, its look turning");
        cam.move_to([4096, -4096, 4096], None, true);
        cam.look_at([0, -4096, 400], None, true);
        assert!(frame(&mut cam), "its look warped to another point");
        cam.move_to([4096, -4096, 4096], None, true);
        cam.look_at([0, -4096, 400], None, true);
        cam.set_projection(300);
        assert!(!frame(&mut cam), "put again as the borders zoom (only a track's keys put a projection)");
        let key = |cam: &mut Camera, shot: usize, time: i32, projection: i16| {
            let at = Along::Track { origin: [0; 3], shots: 3, keys: 40, shot: Some(shot), time };
            cam.move_along([4096, -4096, 4096], None, at);
            cam.look_along([0, -4096, 400], None, at);
            cam.set_projection(projection);
        };
        key(&mut cam, 1, 0x1000, 300);
        assert!(!frame(&mut cam), "a track's first key where the still shot stood, as it was");
        key(&mut cam, 2, 0x1000 + 2720, 250);
        assert!(frame(&mut cam), "a track's new shot zooming where it stood");
        along(&mut cam, 0);
        assert!(frame(&mut cam), "a placement after the still shot");
        cam.back_to_auto(true, 224);
        assert!(frame(&mut cam), "back to the automatic camera warped");
        assert!(!frame(&mut cam), "no warp");
        let track = |shot: Option<usize>, time: i32| Along::Track { origin: [0; 3], shots: 3, keys: 40, shot, time };
        // 40 keyframes a second for a 60th, and for two; held; a keyframe on in a 60th is a timer set.
        assert!(track(Some(1), 0x1000 + 2720).goes_on_from(&track(Some(1), 0x1000), 68));
        assert!(track(Some(1), 0x1000 + 5440).goes_on_from(&track(Some(1), 0x1000), 136));
        assert!(track(Some(1), 0x1000).goes_on_from(&track(Some(1), 0x1000), 68));
        assert!(!track(Some(1), 0x2000).goes_on_from(&track(Some(1), 0x1000), 68), "a keyframe on at once");
        assert!(!track(Some(2), 0x3000).goes_on_from(&track(Some(1), 0x2F80), 68), "a new shot");
        assert!(!track(Some(1), 0x1000).goes_on_from(&track(Some(1), 0x1100), 68), "time gone back");
        assert!(!track(None, 0x9000).goes_on_from(&track(None, 0x8F80), 68), "past the shots");
        let other = Along::Track { origin: [1, 0, 0], shots: 3, keys: 40, shot: Some(1), time: 0x1080 };
        assert!(!other.goes_on_from(&track(Some(1), 0x1000), 68), "another track");
        assert!(!goes.goes_on_from(&Along::Eyes, 68) && Along::Eyes.goes_on_from(&Along::Eyes, 68));
    }

    /// A frame of follow on one chasing road: Harry standing at the origin facing +z, the camera started behind him.
    #[test]
    fn a_frame_of_follow() {
        let d = data();
        let area = RoadArea { min_x: -512, max_x: 512, min_z: -512, max_z: 512 };
        let mut cam = Camera::default();
        let mut switches = 0;
        cam.start_in_map(&d, &[road(area, 0, 0)], 1, &tables(), [0; 3], &mut switches, 224);
        let head = [0, -6553, 0];
        let subject = Subject { position: [0; 3], head, ground: 0, head_bone: Transform::default(), ..Subject::default() };
        let inputs = Inputs { enemies_ignored: false, delta_time: 68, view_held: false, view_reversed: false, self_view: false, screen: Screen { width: 320, height: 224 } };
        let mut sighted: [Sighted; 0] = [];
        cam.frame(&d, &subject, &mut sighted, &inputs, &mut |_, _| (0, 0));
        // The map's road taken; everything warped on the first frame; the flags cleared after.
        assert_eq!(cam.current.road, super::super::RoadRef { list: super::super::RoadList::Map, place: 0 });
        assert_eq!(cam.flags & flag::WARP_ALL, 0);
        assert_ne!(cam.flags & flag::SUBJECT_IN_VIEW, 0);
        // The ideal place: 2 metres back (a small place) at the heading behind him swung 136 to the side (he is not
        // turning): -1912, so x = 8192 x sin(-1912) >> 12, z = 8192 x cos(-1912) >> 12; 0.4 metres below his top (1.7
        // metres up), within the road's heights (-64 x 256 .. -16 x 256).
        assert_eq!(cam.ideal_heading, -1912);
        let (s, c) = (maths::sin(&d, -1912), maths::cos(&d, -1912));
        assert_eq!(cam.target, [8192 * s >> 12, -8601, 8192 * c >> 12]);
        assert_eq!(cam.position, cam.target);
        // The half angles of a 320 x 224 picture at projection 224.
        assert_eq!(cam.half_view_x, (maths::atan2(320, 224) >> 1) as i16);
        // Looking at the look circle's point 1 metre ahead of him, pulled away from the camera (it is within the
        // circle's reach): about (1696, 12110) from the camera's (-1696, -8014), a yaw of 109.
        assert_eq!(cam.angles[1], 109);
        assert_eq!(cam.view.translation, cam.position.map(|c| c >> 4));
        assert_eq!(cam.moved_smoothly(), mode::CHASE);
        // A second frame with nothing moving: smooth.
        let before = cam.position;
        cam.frame(&d, &subject, &mut sighted, &inputs, &mut |_, _| (0, 0));
        assert_eq!(cam.position, before);
        assert_eq!(cam.moved_smoothly(), mode::SETTLE);
    }

    #[test]
    fn view_button_and_reversed() {
        let d = data();
        let area = RoadArea { min_x: -512, max_x: 512, min_z: -512, max_z: 512 };
        let mut cam = Camera::default();
        let mut switches = 0;
        cam.start_in_map(&d, &[road(area, 0, 0)], 1, &tables(), [0; 3], &mut switches, 224);
        let f = Given {
            data: &d,
            dt: 68,
            view_reversed: true,
            self_view: false,
            screen: Screen { width: 320, height: 224 },
            sighted: &[],
            head_bone: &Transform::default(),
            anim_status: 0,
        };
        cam.prepare(&f, true, false);
        assert_ne!(cam.flags & flag::VIEW_HELD, 0);
        // Reversed: held is not pressed; not held is.
        assert!(!f.view_pressed(true));
        assert_eq!(cam.look_ahead_rate(&f, f.view_pressed(false), mode::CHASE), 4096);
        // No time passing: the button is not read.
        let still = Given { dt: 0, ..f };
        cam.prepare(&still, false, false);
        assert_ne!(cam.flags & flag::VIEW_HELD, 0);
    }

    /// The self-view option: with the view button pressed, the camera goes to the eyes; without the option, the
    /// road's own mode.
    #[test]
    fn self_view_option() {
        let d = data();
        let area = RoadArea { min_x: -512, max_x: 512, min_z: -512, max_z: 512 };
        let mut cam = Camera::default();
        let mut switches = 0;
        cam.start_in_map(&d, &[road(area, 1, 0)], 1, &tables(), [0; 3], &mut switches, 224);
        cam.current.road = super::super::RoadRef { list: super::super::RoadList::Map, place: 0 };
        cam.flags |= flag::VIEW_HELD;
        let bone = Transform::default();
        let f = Given { data: &d, dt: 68, view_reversed: false, self_view: true, screen: Screen { width: 320, height: 224 }, sighted: &[], head_bone: &bone, anim_status: 0 };
        assert_eq!(cam.current_mode(&f), mode::SELF_VIEW);
        let off = Given { self_view: false, ..f };
        assert_eq!(cam.current_mode(&off), 1);
        // The button not pressed: the road's mode.
        cam.flags &= !flag::VIEW_HELD;
        assert_eq!(cam.current_mode(&f), 1);
    }
}
