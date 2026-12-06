// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Cheryl, Harry's daughter in the opening, running ahead of him down the alley (decisions MOVE, CHARSIN, CHARDATA).
//! She stands, walks or runs as the opening's scripts say, or walks on the spot while turning (states 3 and 4); her
//! move collides with the map; her footsteps quieter the farther she is from Harry while he plays. Her anim table is
//! the running map's table 0 (`w.chars.map_anims`), whose walk and run durations she writes as she goes. The maths,
//! branches, order and values are the translation's (actor/npc/cheryl.rs, actor/npc/mod.rs).

use engine::Services;

use super::footsteps::{NPC_STEP_1_PLAYED, NPC_STEP_2_PLAYED, footstep_sound, npc_footsteps};
use super::{CHERYL, Character, anim_status, reset_collision, reset_if_asked, slow_to_stop, start, with_space};
use crate::World;
use crate::anim::{self, Duration, Pose};
use crate::maths::{self, Order};
use crate::sound::requests::play_pitched_at;

/// Her control states: standing, walking, running, walking on the spot turning right or left.
pub(super) const IDLE: i32 = 0;
pub(super) const WALK: i32 = 1;
pub(super) const RUN: i32 = 2;
pub(super) const TURN_RIGHT: i32 = 3;
pub(super) const TURN_LEFT: i32 = 4;

/// Her animations.
const IDLE_ANIM: i32 = 1;
const WALK_ANIM: i32 = 2;
const RUN_ANIM: i32 = 3;

/// Her footsteps' sound.
pub(super) const FOOTSTEP: i32 = 1353;

/// Her right and left footstep played (her step flags).
const RIGHT_PLAYED: i32 = NPC_STEP_2_PLAYED;
const LEFT_PLAYED: i32 = NPC_STEP_1_PLAYED;

/// Her speed's cap (2.5 metres a second), the speed up to which her run's animation speeds up with her (1.5), and the
/// factors her walk's and her run's speeds take (30.2 and 18.6), her run's full speed (27.9 less one), as the game
/// holds them (4.12, the decimal values rounded down).
const MAX_SPEED: i32 = 10240;
const RUN_SCALED_UP_TO: i32 = 6144;
const WALK_FACTOR: i32 = 123_699;
const RUN_FACTOR: i32 = 76_185;
const RUN_FULL: i32 = 114_278 - 1;

/// Her table among the running map's anim tables.
const TABLE: usize = 0;

/// Her frame: set up when not of her kind yet, her control state, her move, her animation (cheryl.rs:57-65).
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].kind != CHERYL {
        init(w, who);
    }
    control(w, s, who);
    walk(w, who);
    animate(w, who);
}

/// Set up: her collision shape cleared, not turning (cheryl.rs:186-191).
fn init(w: &mut World, who: usize) {
    reset_collision(&mut w.chars.list[who]);
    w.chars.cheryl_turn = 0;
}

/// Her animation: while walking her speed scaled into her walk's duration (entry 5); her speed capped at 2.5 m/s;
/// while running her run's animation as fast as she runs (up to 1.5 m/s, then its full speed); played unless frozen
/// (cheryl.rs:72-90, npc/mod.rs:77-82).
fn animate(w: &mut World, who: usize) {
    let walk_entry = anim_status(WALK_ANIM, true) as usize;
    let run_entry = anim_status(RUN_ANIM, true) as usize;
    let c = &w.chars.list[who];
    if c.npc.control_state == WALK {
        let walked = ((c.move_speed as i64 * WALK_FACTOR as i64) >> 12) as i32;
        set_duration(w, walk_entry, walked);
    }
    let c = &mut w.chars.list[who];
    let speed = c.move_speed.min(MAX_SPEED);
    c.move_speed = speed;
    if c.npc.control_state == RUN {
        let duration = if speed <= RUN_SCALED_UP_TO { ((speed as i64 * RUN_FACTOR as i64) >> 12) as i32 } else { RUN_FULL };
        set_duration(w, run_entry, duration);
    }
    play(w, who);
}

/// Her table's entry `entry` given the duration `duration`, as the game writes it into the map's held table.
fn set_duration(w: &mut World, entry: usize, duration: i32) {
    if let Some(info) = w.chars.map_anims.get_mut(TABLE).and_then(|t| t.get_mut(entry)) {
        info.duration = Duration::Constant(duration);
    }
}

/// Her animation played by her table, unless a script froze it (npc/mod.rs:77-82).
fn play(w: &mut World, who: usize) {
    let World { chars, clock, .. } = w;
    let c = &mut chars.list[who];
    if c.npc.frozen != 0 {
        return;
    }
    let Some(info) = chars.map_anims.get(TABLE).and_then(|t| t.get(c.anim.status as usize)) else { return };
    let Some(model) = chars.models.kind_mut(CHERYL) else { return };
    let Some(file) = model.anim_file.as_deref() else { return };
    anim::play(&mut c.anim, info, &Pose::of(file), &mut model.bones, clock.delta_time, &mut || 0);
}

/// Her move this frame: along her heading at her speed and her fall, a long move scaled down by 2 bits for the
/// products and back up by 4 after; through the collision, which gives her height (her move across the ground is her
/// own, as the game's); not below the ground it reaches (her fall stops there); her root bone placed there
/// (cheryl.rs:92-101, npc/mod.rs:84-140).
fn walk(w: &mut World, who: usize) {
    let c = &w.chars.list[who];
    let delta_time = w.clock.delta_time;
    let this_frame = |rate: i32| ((delta_time as i64 * rate as i64) >> 12) as i32;
    let distance = this_frame(c.move_speed);
    let heading = c.heading as i32;
    let restore = if distance.wrapping_add(32767) as u32 >= 65535 { 4 } else { 0 };
    let reduce = restore >> 1;
    let along = |trig: i32| (((((distance >> reduce) as i64 * (trig >> reduce) as i64) >> 12) as u32) << restore) as i32;
    let offset = [along(maths::sin(&w.data, heading)), this_frame(c.fall_speed), along(maths::cos(&w.data, heading))];
    let (_, result) = with_space(w, |physics, space, _| physics.collide_character(space, who, offset));
    let c = &mut w.chars.list[who];
    c.position[0] = c.position[0].wrapping_add(offset[0]);
    c.position[1] = c.position[1].wrapping_add(result.offset[1]);
    c.position[2] = c.position[2].wrapping_add(offset[2]);
    if c.position[1] > result.ground.height {
        c.position[1] = result.ground.height;
        c.fall_speed = 0;
    }
    let position = c.position;
    if let Some(model) = w.chars.models.kind_mut(CHERYL) {
        model.bones.fit(1);
        model.bones.list[0].local.translation = position.map(|p| p >> 4);
    }
}

/// Her control state: standing (slowing to a stop), walking or running at the scripted speed, or walking on the spot
/// while turning right or left (7 256ths a frame; slowing to a stop, Harry's moving heading held at 0); then her
/// footsteps (by Harry's control: at half volume while it is off, else by her distance to him), her turn, heading,
/// speed (the scripted one) and fall (cheryl.rs:103-153).
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    w.chars.cheryl_turn = 0;
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    match c.npc.control_state {
        IDLE => {
            slow_to_stop(c, delta_time);
            start(c, IDLE_ANIM, false);
            reset_if_asked(c);
            c.npc.script_speed = 0;
        }
        WALK => {
            c.npc.move_speed = c.npc.script_speed;
            start(c, WALK_ANIM, false);
            reset_if_asked(c);
        }
        RUN => {
            c.npc.move_speed = c.npc.script_speed;
            start(c, RUN_ANIM, false);
            reset_if_asked(c);
        }
        state @ (TURN_RIGHT | TURN_LEFT) => {
            slow_to_stop(c, delta_time);
            let rate = if state == TURN_RIGHT { 7 } else { -7 };
            start(c, WALK_ANIM, false);
            reset_if_asked(c);
            c.npc.script_speed = 0;
            w.chars.cheryl_turn = delta_time.wrapping_mul(rate);
            w.harry.move_heading = 0;
        }
        _ => {}
    }
    let [x, _, z] = w.chars.list[who].position;
    let ground = with_space(w, |physics, space, _| physics.ground_at(space, x, z).kind);
    let (_, pitch, pitch_2) = footstep_sound(w, ground);
    let c = &w.chars.list[who];
    let dx = c.position[0].wrapping_sub(w.harry.position[0]) >> 4;
    let dz = c.position[2].wrapping_sub(w.harry.position[2]) >> 4;
    let distance_sq = dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz));
    let steps = match c.npc.control_state {
        WALK => Some((WALK_ANIM, 16, 28, pitch)),
        RUN => Some((RUN_ANIM, 53, 42, pitch_2)),
        _ => None,
    };
    if let Some((animation, left, right, pitch)) = steps {
        let status = anim_status(animation, true);
        if w.harry.control_disabled {
            npc_footsteps(w, s, who, status, left, right, FOOTSTEP, pitch as i32);
        } else {
            footsteps(w, s, who, status, left, right, distance_sq, pitch as i32);
        }
    }
    let speed = w.chars.list[who].npc.script_speed as i32;
    finish_step(w, who, w.chars.cheryl_turn, speed);
}

/// Her two footsteps while she plays anim status `status`: once when her keyframe reaches `right`, once when it
/// reaches `left` (each again after the keyframe falls back below), louder the nearer she is to Harry (`distance_sq`,
/// 256ths of a metre squared: loudest within 2000, silent from 12,000,000 on), at pitch `pitch`. Whether a step
/// sounded (cheryl.rs:155-184).
#[allow(clippy::too_many_arguments)]
fn footsteps(w: &mut World, s: &mut Services<'_>, who: usize, status: i32, left: i32, right: i32, distance_sq: i32, pitch: i32) -> bool {
    const NEAR: i32 = 2000 * 2000;
    const SILENT: i32 = 12_000_000;
    if w.chars.list[who].anim.status as i32 != status {
        return false;
    }
    let loudness = ((SILENT - distance_sq.clamp(NEAR, SILENT)) >> 16) & 0xFF;
    for (keyframe, played) in [(right, RIGHT_PLAYED), (left, LEFT_PLAYED)] {
        let c = &mut w.chars.list[who];
        if c.anim.keyframe as i32 >= keyframe {
            if c.npc.flags & played == 0 {
                let at = c.position;
                play_pitched_at(w, s, FOOTSTEP, at, loudness, pitch as i8);
                w.chars.list[who].npc.flags |= played;
                return true;
            }
        } else {
            c.npc.flags &= !played;
        }
    }
    false
}

/// The end of her control step: turned by `turn` (256ths a frame, to 16ths), her heading along, her speed the scripted
/// one, falling faster, her root bone turned and marked out of date (npc/mod.rs:178-187).
fn finish_step(w: &mut World, who: usize, turn: i32, speed: i32) {
    let gravity = w.clock.gravity;
    let c: &mut Character = &mut w.chars.list[who];
    c.rotation[1] = ((c.rotation[1] as i32).wrapping_add(turn >> 4).wrapping_add(4096) & 0xFFF) as i16;
    c.heading = c.rotation[1];
    c.move_speed = speed;
    c.fall_speed = c.fall_speed.wrapping_add(gravity);
    let rotation = c.rotation.map(|r| r as i32);
    let matrix = maths::rotation(&w.data, rotation, Order::ZxyInverse);
    if let Some(model) = w.chars.models.kind_mut(CHERYL) {
        model.bones.fit(1);
        let root = &mut model.bones.list[0];
        root.fresh = 0;
        root.local.rotation = matrix;
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::anim::Duration;
    use crate::chars::testing::*;
    use crate::chars::{load_map_anims, spawn};

    /// A world with Cheryl's table and model, Cheryl in place 0 at the origin in control state `state` (her animation
    /// unlocked and shown, as the update leaves it), Harry 30 metres away.
    fn with_cheryl(state: i32, script_speed: i16) -> World {
        let mut w = world(data());
        load_map_anims(&mut w);
        cheryl_model(&mut w);
        w.chars.list = vec![Character { kind: CHERYL, used: true, ..Character::default() }];
        w.chars.list[0].anim.unlocked = true;
        w.chars.list[0].anim.visible = true;
        w.chars.list[0].npc.control_state = state;
        w.chars.list[0].npc.script_speed = script_speed;
        w.harry.position = [0, 0, 30 * 4096];
        w
    }

    fn frame(w: &mut World) {
        with_services(Path::new("/nonexistent"), |s| update(w, s, 0));
    }

    /// Her run step (cheryl.rs:103-153, :72-90): the run's blend begun (status 6, its control step moved on to 1),
    /// her speed the scripted 2 m/s, her move 136 x 8192 >> 12 = 272 along her heading (z); above 1.5 m/s her run's
    /// duration its full 114277; her root bone at her place (in 16ths) and turned by her rotation (none); the blend
    /// played on (40960 x 136 >> 12 = 1360 of 4096), bone 1 between her keyframe 0 and 33 (x 33 x 1360 >> 12 = 10).
    #[test]
    fn run_step() {
        let mut w = with_cheryl(RUN, 8192);
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.anim.status, c.state_step, c.npc.move_speed, c.move_speed), (6, 1, 8192, 8192));
        assert_eq!([c.position[0], c.position[2]], [0, 272]);
        assert_eq!(w.chars.map_anims[0][7].duration, Duration::Constant(114_277));
        assert_eq!(c.anim.alpha, 1360);
        let bones = &w.chars.models.kind(CHERYL).unwrap().bones;
        assert_eq!(bones.list[0].local.translation, [0, c.position[1] >> 4, 17]);
        assert_eq!(bones.list[0].local.rotation, [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]]);
        assert_eq!(bones.list[1].local.translation, [10, 0, 0]);
        // At 1 m/s the run's animation speeds with her: 4096 x 76185 >> 12.
        let mut w = with_cheryl(RUN, 4096);
        frame(&mut w);
        assert_eq!(w.chars.map_anims[0][7].duration, Duration::Constant(76_185));
    }

    /// Walking, her walk's entry 5 takes her speed times 30.2 each frame (Version 1 the same:
    /// reference/v1/native/src/actor/npc/cheryl.rs:67-89): 1.25 m/s gives
    /// 5120 x 123699 >> 12 = 154623; the table is fresh again when the map's file is read.
    #[test]
    fn walk_writes_its_duration() {
        let mut w = with_cheryl(WALK, 5120);
        frame(&mut w);
        assert_eq!(w.chars.map_anims[0][5].duration, Duration::Constant(154_623));
        assert_eq!(w.chars.list[0].anim.status, 4);
        load_map_anims(&mut w);
        assert_eq!(w.chars.map_anims[0][5].duration, Duration::Constant(122_880));
    }

    /// Turning right (state 3): the walk's blend begun, Harry's moving heading held at 0, her scripted speed 0; she
    /// turns 136 x 7 = 952 256ths, 59 of a turn's 4096.
    #[test]
    fn turn_holds_harrys_heading() {
        let mut w = with_cheryl(TURN_RIGHT, 300);
        w.harry.move_heading = 77;
        w.chars.list[0].npc.move_speed = 4096;
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!(w.harry.move_heading, 0);
        assert_eq!((c.anim.status, c.npc.script_speed, c.rotation[1], c.heading), (4, 0, 59, 59));
        // Slowed to a stop by 2 x (1638 x 136 / 136) a frame.
        assert_eq!(c.npc.move_speed, 4096 - 2 * 1638);
        assert_eq!(w.chars.cheryl_turn, 952);
    }

    /// Her steps at keyframes 28 (right) and 16 (left) of her walk (status 5): with Harry's control off by the shared
    /// story-character rule, on by her own (louder nearer him); each once until the keyframe falls back below.
    #[test]
    fn two_steps_with_control_on_and_off() {
        for control_disabled in [true, false] {
            let mut w = with_cheryl(WALK, 0);
            w.harry.control_disabled = control_disabled;
            w.sound.requests.recording = true;
            let c = &mut w.chars.list[0];
            c.state_step = 1;
            c.anim.status = 5;
            c.anim.keyframe = 16;
            frame(&mut w);
            assert_eq!(w.sound.requests.played, [FOOTSTEP], "left step, control off {control_disabled}");
            assert_eq!(w.chars.list[0].npc.flags, LEFT_PLAYED);
            w.chars.list[0].anim.keyframe = 20;
            frame(&mut w);
            assert_eq!(w.sound.requests.played.len(), 1, "held");
            w.chars.list[0].anim.keyframe = 28;
            frame(&mut w);
            assert_eq!(w.sound.requests.played, [FOOTSTEP, FOOTSTEP]);
            assert_eq!(w.chars.list[0].npc.flags, LEFT_PLAYED | RIGHT_PLAYED);
            w.chars.list[0].anim.keyframe = 6;
            frame(&mut w);
            assert_eq!(w.chars.list[0].npc.flags, 0);
        }
    }

    /// Spawned at a point of the chunk, she stands on its ground (a metre up: -4096); walking into the rim her move
    /// across the ground is her own (the collision's result gives only her height, as the game's), and past the rim
    /// she is on the ground beyond it, 4 metres up.
    #[test]
    fn spawn_on_ground_and_walk_into_a_wall() {
        let dir = folder("wall");
        let mut w = world(data());
        load_map_anims(&mut w);
        cheryl_model(&mut w);
        with_services(&dir, |s| {
            load_chunk(&mut w, s, &dir);
            let (x, z) = ((CHUNK_X + 1280) << 4, (CHUNK_Z + 512) << 4);
            let at = spawn(&mut w, CHERYL, 0, x, z, 0, 1);
            assert_eq!(at, Some(0));
            let c = &w.chars.list[0];
            assert_eq!((c.position, c.kind, c.used, c.anim.visible, c.state_step), ([x, -4096, z], CHERYL, true, true, 1));
            w.chars.list[0].npc.control_state = RUN;
            w.chars.list[0].npc.script_speed = 8192;
            let mut places = Vec::new();
            for _ in 0..40 {
                update(&mut w, s, 0);
                places.push(w.chars.list[0].position);
            }
            for (k, p) in places.iter().enumerate() {
                assert_eq!([p[0], p[2]], [x, z + 272 * (k as i32 + 1)], "frame {k}");
            }
            let beyond = places.iter().find(|p| p[2] >> 4 > CHUNK_Z + 1024 + 64).unwrap();
            assert_eq!(beyond[1], -1024 << 4);
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}
