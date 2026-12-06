// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The actors' scripted moves (translation event/actors.rs): their animations and the paths they walk. Harry's go
//! through his own script functions (game/src/harry); another character's through the characters' shared script
//! functions here (translation actor/common.rs's character animation and path walk), on its place in `w.chars`.

use super::{CharacterWalk, steps::next_step};
use crate::anim::{Duration, Playback};
use crate::{World, harry, maps, maths, next_play_step_at};

/// Who an animation command or a walk is for: Harry, or the character at a place in `w.chars`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Walker {
    Harry,
    Character(usize),
}

/// An animation command: set the animation state, wait until it ends (then move the step on), stop it moving on, let
/// it move on, start it over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimCommand {
    SetState,
    AwaitEnd,
    Lock,
    Unlock,
    Reset,
}

/// Which path an event gives: Harry's, or the other character's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    Harry,
    Character,
}

/// Where an animation is: played once to its end; a blend; neither.
const ENDED: i32 = 1;
const ACTIVE: i32 = 0;
const BLEND: i32 = -2;
const INVALID: i32 = -1;

/// Within this of a heading counts as facing it (a 64th of a turn).
const FACING: i32 = 64;

/// Runs animation command `command` on `who` (translation actors.rs:25-69).
pub fn animate(w: &mut World, command: AnimCommand, who: Walker, state: i32, sub: bool) {
    match (command, who) {
        (AnimCommand::SetState, Walker::Harry) => harry::set_script_state(w, state),
        (AnimCommand::SetState, Walker::Character(c)) => set_control_state(w, c, state),
        (AnimCommand::AwaitEnd, _) => {
            let playback = match who {
                Walker::Harry => harry::map_animation_state(w),
                Walker::Character(c) => character_playback(w, c),
            };
            if playback == ENDED {
                next_step(w, sub);
            }
        }
        (AnimCommand::Lock, Walker::Harry) => harry::lock_animation(w),
        (AnimCommand::Lock, Walker::Character(c)) => set_unlocked(w, c, false),
        (AnimCommand::Unlock, Walker::Harry) => harry::unlock_animation(w),
        (AnimCommand::Unlock, Walker::Character(c)) => set_unlocked(w, c, true),
        (AnimCommand::Reset, Walker::Harry) => {
            harry::unlock_animation(w);
            harry::request_restart(w);
        }
        (AnimCommand::Reset, Walker::Character(c)) => {
            if let Some(ch) = w.chars.list.get_mut(c) {
                ch.npc.reset_control_state = 1;
            }
        }
    }
}

/// Sets `who`'s animation state and waits until it ends (sub-steps 0 and on), then moves the step on.
pub fn play_to_end(w: &mut World, who: Walker, state: i32) {
    match w.states.play_steps[1] {
        0 => {
            animate(w, AnimCommand::SetState, who, state, false);
            next_play_step_at(w, 1);
        }
        1 => animate(w, AnimCommand::AwaitEnd, who, 0, true),
        _ => next_play_step_at(w, 0),
    }
}

/// Lets `who`'s animation move on and waits until it ends (sub-steps 0 and on), then moves the step on.
pub fn unlock_and_play_to_end(w: &mut World, who: Walker) {
    match w.states.play_steps[1] {
        0 => {
            animate(w, AnimCommand::Unlock, who, 0, false);
            next_play_step_at(w, 1);
        }
        1 => animate(w, AnimCommand::AwaitEnd, who, 0, true),
        _ => next_play_step_at(w, 0),
    }
}

/// Sets waypoint `i` of path `path` at Harry's height: at (`x`, `z`) if `absolute`, else that far from Harry; and the
/// path's heading. One heading for the whole path (the original's): of several waypoints set in one frame only the
/// last one's heading is kept.
pub fn set_waypoint(w: &mut World, absolute: bool, path: Path, i: usize, heading: i16, x: i32, z: i32) {
    let [hx, hy, hz] = w.harry.position;
    let point = if absolute { [x, hy, z] } else { [hx.wrapping_add(x), hy, hz.wrapping_add(z)] };
    let path = match path {
        Path::Harry => &mut w.events.harry_path,
        Path::Character => &mut w.events.character_path,
    };
    if path.points.len() <= i {
        path.points.resize(i + 1, [0; 3]);
    }
    path.points[i] = point;
    path.heading = heading;
}

/// Walks Harry along the first `count` waypoints of his path playing `animation` (a walk or a run state); moves the
/// step on once he is there.
pub fn walk_harry(w: &mut World, animation: i32, count: i32, sub: bool) {
    let path = w.events.harry_path.clone();
    if harry::walk_path(w, animation, &path.points, path.heading, count) {
        next_step(w, sub);
    }
}

/// Walks the character at `who` along the first `count` waypoints of the other path in its walk control `walk`; moves
/// the step on once it is there.
pub fn walk_character(w: &mut World, who: usize, walk: i32, count: i32, sub: bool) {
    if walk_path(w, who, walk, count) {
        next_step(w, sub);
    }
}

/// Walks the character at `who` along the other path, not waiting.
pub fn walk_character_on(w: &mut World, who: usize, walk: i32, count: i32) {
    walk_path(w, who, walk, count);
}

/// Puts the character at `who` in control state `state` at its first step, stopped and not frozen.
fn set_control_state(w: &mut World, who: usize, state: i32) {
    let Some(c) = w.chars.list.get_mut(who) else { return };
    c.npc.move_speed = 0;
    c.npc.reset_control_state = 0;
    c.npc.frozen = 0;
    c.npc.control_state = state;
    c.state_step = 0;
}

/// Lets the character at `who`'s animation move on, or stops it.
fn set_unlocked(w: &mut World, who: usize, unlocked: bool) {
    if let Some(c) = w.chars.list.get_mut(who) {
        c.anim.unlocked = unlocked;
    }
}

/// Where the character at `who`'s animation is, by its map's anim table: played once through, at its end keyframe
/// (its start one when it plays backward) or not yet; a blend; else neither.
fn character_playback(w: &World, who: usize) -> i32 {
    let Some(c) = w.chars.list.get(who) else { return INVALID };
    let info = maps::character_anims(w, c.kind, false)
        .and_then(|table| w.chars.map_anims.get(table))
        .and_then(|table| table.get(c.anim.status as usize));
    let Some(info) = info else { return INVALID };
    match info.playback {
        Playback::Once => {
            let forward = match info.duration {
                Duration::Constant(d) => d > 0,
                Duration::Variable => false,
            };
            let last = if forward { info.end_keyframe } else { info.start_keyframe };
            if c.anim.keyframe == last { ENDED } else { ACTIVE }
        }
        Playback::BlendLinear => BLEND,
        _ => INVALID,
    }
}

/// Walks the character at `who` along `count` waypoints of the other path, one step of its walk a call (its path
/// step): turn toward the first waypoint (control 4 turning left, 3 right, until within a 64th of a turn), then walk
/// (control `walk`) waypoint by waypoint, steering toward the next one at a limited turn speed and moving on when within
/// reach or once past it, then turn to the path's heading, and done: true once, its walk and speeds cleared. Already
/// at the first waypoint, it only turns (translation common.rs:780-909).
fn walk_path(w: &mut World, who: usize, walk: i32, count: i32) -> bool {
    if who >= w.chars.list.len() {
        return false;
    }
    let delta_time = w.clock.delta_time;
    let path = &w.events.character_path;
    let heading = ((path.heading as i32 + 4096) & 4095) as i16;
    let point = |i: i32| usize::try_from(i).ok().and_then(|i| path.points.get(i)).copied().unwrap_or_default();
    let walk_state: &mut CharacterWalk = &mut w.events.character_walk;
    let c = &mut w.chars.list[who];
    let angle_to = |c: &crate::chars::Character, i: i32| {
        let p = point(i);
        maths::atan2(p[0].wrapping_sub(c.position[0]), p[2].wrapping_sub(c.position[2]))
    };
    let distance_to = |c: &crate::chars::Character, i: i32| {
        let p = point(i);
        let dx = c.position[0].wrapping_sub(p[0]) >> 4;
        let dz = c.position[2].wrapping_sub(p[2]) >> 4;
        maths::sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)) as u32) as i32
    };
    let turn_to = |c: &crate::chars::Character, to: i16| maths::shortest_turn(c.rotation[1] as i32, to as i32);
    // Start turning: left (control 4) or right (3).
    let start_turn = |c: &mut crate::chars::Character, turn: i32, next: i32| {
        c.npc.control_state = if turn < 0 { 4 } else { 3 };
        c.state_step = 0;
        c.npc.path_step = next;
    };
    match c.npc.path_step {
        0 => {
            walk_state.point = 0;
            c.npc.path_step = 1;
        }
        1 => {
            let first = point(0);
            if first[0] == c.position[0] && first[2] == c.position[2] {
                c.npc.path_step = 6;
            } else {
                walk_state.heading = ((angle_to(c, 0) + 4096) & 4095) as i16;
                let turn = turn_to(c, walk_state.heading);
                if turn.abs() < FACING {
                    c.rotation[1] = walk_state.heading;
                    c.npc.path_step = 3;
                } else {
                    start_turn(c, turn, 2);
                }
            }
        }
        2 => {
            if turn_to(c, walk_state.heading).abs() < FACING {
                c.rotation[1] = walk_state.heading;
                c.npc.path_step = 3;
            }
        }
        3 => {
            // (The absolute value of a distance that is never negative: the original's.)
            if distance_to(c, 0).abs() < 38 {
                c.npc.control_state = 0;
                c.state_step = 0;
                c.npc.path_step = 8;
            } else {
                c.npc.control_state = walk;
                c.state_step = 0;
                c.npc.path_step = 4;
            }
        }
        4 => {
            let i = walk_state.point as i32;
            walk_state.heading = ((angle_to(c, i) + 4096) & 4095) as i16;
            walk_state.distance = distance_to(c, i);
            c.npc.path_step = 5;
        }
        5 => {
            // Steer toward the next waypoint, or the last one.
            let i = walk_state.point as i32;
            let toward = angle_to(c, if i + 1 < count { i + 1 } else { i }) as i16;
            walk_state.heading = ((toward as i32 + 4096) & 4095) as i16;
            let turn = turn_to(c, walk_state.heading);
            let speed: i32 = if turn < 512 { 32 } else { 256 };
            let turn_step = speed.wrapping_mul(delta_time) / 136;
            if turn.abs() < FACING {
                c.rotation[1] = walk_state.heading;
            } else if turn < 0 {
                c.rotation[1] = c.rotation[1].wrapping_sub(turn_step as i16);
            } else {
                c.rotation[1] = c.rotation[1].wrapping_add(turn_step as i16);
            }
            c.rotation[1] = ((c.rotation[1] as i32 + 4096) & 4095) as i16;
            let mut now = distance_to(c, walk_state.point as i32);
            // Within reach (0.15 metres per walk speed), or past the waypoint (farther than before) unless it is the
            // last.
            let reach = (walk - 1).wrapping_mul(614).wrapping_add(614) >> 4;
            if now < reach || (walk_state.distance < now && walk_state.point as i32 != count - 1) {
                walk_state.point = walk_state.point.wrapping_add(1);
                now = distance_to(c, walk_state.point as i32);
                c.npc.path_step = if walk_state.point as i32 == count { 6 } else { 4 };
            }
            walk_state.distance = now;
        }
        6 => {
            let turn = turn_to(c, heading);
            if turn.abs() < FACING {
                c.rotation[1] = heading;
                c.npc.path_step = 8;
            } else {
                start_turn(c, turn, 7);
            }
        }
        7 => {
            if turn_to(c, heading).abs() < FACING {
                c.rotation[1] = heading;
                c.npc.control_state = 0;
                c.state_step = 0;
                c.npc.path_step = 8;
            }
        }
        8 => {
            c.npc.anim_reset = 1;
            walk_state.heading = 0;
            c.npc.path_step = 0;
            // Its script speed and its own speed, one word in the original.
            c.npc.script_speed = 0;
            c.npc.move_speed = 0;
            return true;
        }
        _ => {}
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chars::Character;
    use crate::events::testing::{map0_s00, world};

    /// Waypoints from Harry or where given, at his height; the path's heading the last one set.
    #[test]
    fn waypoints_set() {
        let mut w = world(map0_s00());
        w.harry.position = [1000, -200, 3000];
        set_waypoint(&mut w, false, Path::Harry, 0, 1024, 10, 20);
        set_waypoint(&mut w, true, Path::Harry, 1, -2048, -247808, 897024);
        assert_eq!(w.events.harry_path.points, [[1010, -200, 3020], [-247808, -200, 897024]]);
        assert_eq!(w.events.harry_path.heading, -2048);
        set_waypoint(&mut w, true, Path::Character, 0, 2048, 5, 6);
        assert_eq!((w.events.character_path.points[0], w.events.character_path.heading), ([5, -200, 6], 2048));
    }

    /// Harry's animation commands: a script state, then its end awaited (his map animation played once to its last
    /// keyframe moves the step on); locked and unlocked; reset unlocks and asks a restart.
    #[test]
    fn harry_animation_commands() {
        let mut w = world(map0_s00());
        animate(&mut w, AnimCommand::SetState, Walker::Harry, 53, false);
        assert_eq!(w.harry.state, 53);
        animate(&mut w, AnimCommand::Lock, Walker::Harry, 0, false);
        assert!(!w.harry.anim.unlocked && !w.harry.upper.anim.unlocked);
        animate(&mut w, AnimCommand::Reset, Walker::Harry, 0, false);
        assert!(w.harry.anim.unlocked && w.harry.restart_asked == 1);
        // No anim info for his status: neither ended nor playing; the step waits.
        animate(&mut w, AnimCommand::AwaitEnd, Walker::Harry, 0, false);
        assert_eq!(w.states.play_steps[0], 0);
    }

    /// A character's commands: its control state set, stopped and not frozen; a reset asked; its end awaited by its
    /// map's table (none here: the step waits).
    #[test]
    fn character_animation_commands() {
        let mut w = world(map0_s00());
        let mut c = Character::default();
        c.npc.frozen = 1;
        c.npc.move_speed = 300;
        c.state_step = 4;
        w.chars.list = vec![c];
        play_to_end(&mut w, Walker::Character(0), 5);
        let c = &w.chars.list[0];
        assert_eq!((c.npc.control_state, c.npc.frozen, c.npc.move_speed, c.state_step), (5, 0, 0, 0));
        assert_eq!(w.states.play_steps[1], 1);
        play_to_end(&mut w, Walker::Character(0), 5);
        assert_eq!(w.states.play_steps, [0, 1, 0]);
        animate(&mut w, AnimCommand::Reset, Walker::Character(0), 0, false);
        assert_eq!(w.chars.list[0].npc.reset_control_state, 1);
        animate(&mut w, AnimCommand::Lock, Walker::Character(0), 0, false);
        assert!(!w.chars.list[0].anim.unlocked);
    }

    /// A character's walk along one waypoint 2 metres ahead (+z), facing it: its path steps 0, 1, 3 (walk control 2),
    /// 4, then steering at 5 until within reach (moved here by hand), then turning to the path's heading at 6 (a
    /// quarter turn: control 3, turning right at 7) and done at 8: true once, its speeds cleared.
    #[test]
    fn character_walks_a_path() {
        let mut w = world(map0_s00());
        w.chars.list = vec![Character::default()];
        set_waypoint(&mut w, true, Path::Character, 0, 1024, 0, 8192);
        let mut steps = Vec::new();
        let mut walk_once = |w: &mut World| {
            let done = walk_path(w, 0, 2, 1);
            steps.push(w.chars.list[0].npc.path_step);
            done
        };
        assert!(!walk_once(&mut w));
        assert!(!walk_once(&mut w));
        assert!(!walk_once(&mut w));
        assert_eq!(w.chars.list[0].npc.control_state, 2);
        assert!(!walk_once(&mut w));
        assert_eq!(w.events.character_walk.distance, 512);
        assert!(!walk_once(&mut w));
        // Not near yet: still steering.
        assert_eq!(w.chars.list[0].npc.path_step, 5);
        w.chars.list[0].position = [0, 0, 8192 - 100];
        assert!(!walk_once(&mut w));
        assert!(!walk_once(&mut w));
        assert_eq!(w.chars.list[0].npc.control_state, 3);
        w.chars.list[0].rotation[1] = 1000;
        assert!(!walk_once(&mut w));
        w.chars.list[0].npc.script_speed = 99;
        assert!(walk_once(&mut w));
        assert_eq!(steps, [1, 3, 4, 5, 5, 6, 7, 8, 0]);
        let c = &w.chars.list[0];
        assert_eq!((c.rotation[1], c.npc.control_state, c.npc.anim_reset, c.npc.script_speed), (1024, 0, 1, 0));
    }
}
