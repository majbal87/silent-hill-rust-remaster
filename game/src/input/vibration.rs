// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Vibration's patterns, steps and curves (U5, vibration.rs's rules). A pattern is a chain of steps; its first step
//! runs at once when it starts, with the strength asked for; each frame every run goes through its steps for the time
//! passed (5 units a frame), and the highest level each motor reaches is mixed into the motors (`motors`). The steps:
//! a start (a new run, at most one of its group, or the others of its group stopped), a second part beside a run, a
//! strength curve over a time, the motors' control (on, off, held off, let run, every run stopped), the motor set at
//! once. The patterns' steps and curves are the game's tables (`GameData`, by name), with the game's values.

use super::feel::{Cause, Started};
use super::{Vibration, motors};
use crate::{GameData, World};

/// One running pattern: its key in the list, the pattern a start took it for (a second part: its group), its group,
/// its step (none: done), the time on that step, its strength, the motor it drives (0 small, 1 large), whether it set
/// a level this frame and the level, the mask its level plays under and the mask it was started with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub id: u32,
    pub key: i32,
    pub pattern: i32,
    pub group: i32,
    pub step: Option<usize>,
    pub step_time: u16,
    pub strength: u8,
    pub actuator: u8,
    pub level_set: bool,
    pub level: u32,
    pub play_mask: u16,
    pub start_mask: u16,
    /// What started it, for the controller feel's note (never read by the game's rules).
    pub cause: Cause,
}

/// The motors' control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    On,
    Off,
    HoldOff,
    LetRun,
    StopAll,
}

/// A strength curve: the motor and mask, where its points start in the curves, its length (units), the units a point,
/// a point's width (0: a bit a point; 1-4 bytes, the first the highest), and whether a point blends to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Curve {
    actuator: u8,
    mask: u16,
    at: usize,
    length: u32,
    per_point: u32,
    width: u32,
    blend: bool,
}

/// What a step does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    /// A start: not while one of its group runs (`only_one`), or the others of its group stopped; its mask set if
    /// `sets_mask`.
    Start { only_one: bool, stop_others: bool, sets_mask: bool, mask: u16, group: i32, key: i32 },
    /// A second part: a run keyed the same, right after this one, running `second` from its start.
    Side { sets_mask: bool, mask: u16, second: usize, key: i32 },
    Curve(Curve),
    Control(Control),
    /// The motor set at once to the run's strength.
    Motor { actuator: u8, mask: u16, group: i32, key: i32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Step {
    next: Option<usize>,
    action: Action,
}

/// Step `n` of the patterns, from the game's tables (`GameData::vibration_steps`, read from the player's program file);
/// none past them.
fn step(data: &GameData, n: usize) -> Option<Step> {
    let s = data.vibration_steps.get(n)?;
    let index = |i: i32| usize::try_from(i).ok();
    let action = match s.kind {
        0 => Action::Start {
            only_one: s.only_one,
            stop_others: s.stop_others,
            sets_mask: s.sets_mask,
            mask: s.mask,
            group: s.group,
            key: s.key,
        },
        1 => Action::Side { sets_mask: s.sets_mask, mask: s.mask, second: index(s.second)?, key: s.key },
        2 => Action::Curve(Curve {
            actuator: s.actuator,
            mask: s.mask,
            at: index(s.curve)?,
            length: s.length,
            per_point: s.per_point,
            width: s.width,
            blend: s.blend,
        }),
        3 => Action::Control(match s.control {
            0 => Control::On,
            1 => Control::Off,
            2 => Control::HoldOff,
            3 => Control::LetRun,
            4 => Control::StopAll,
            _ => return None,
        }),
        4 => Action::Motor { actuator: s.actuator, mask: s.mask, group: s.group, key: s.key },
        _ => return None,
    };
    Some(Step { next: index(s.next), action })
}

/// The usual strength.
const USUAL: u8 = 128;
/// The shared rumble's pattern; the landing's jolt; Harry hurt; a motor weapon running.
const RUMBLE: i32 = 9;
const JOLT: i32 = 19;
const HURT: i32 = 10;
const MOTOR: i32 = 21;

pub(super) fn start_pattern(w: &mut World, pattern: i32) {
    start_pattern_at(w, pattern, USUAL)
}

/// Pattern `pattern`'s first step run at once at `strength`. The feel's note: the runs it made take the cause named
/// for it (taken by this start, whether or not it begins one), and a start that began a run is counted.
pub(super) fn start_pattern_at(w: &mut World, pattern: i32, strength: u8) {
    let cause = std::mem::take(&mut w.vibration.feel.next_cause);
    if let Some(n) = usize::try_from(pattern).ok() {
        let mut time = strength as u32;
        let first = w.vibration.next_id;
        run_step(&mut w.vibration, &w.data, None, n, &mut time);
        let v = &mut w.vibration;
        let made = v.next_id.wrapping_sub(first);
        let mut began = false;
        for r in v.runs.iter_mut().filter(|r| r.id.wrapping_sub(first) < made) {
            r.cause = cause;
            began = true;
        }
        if began {
            v.feel.begun = v.feel.begun.wrapping_add(1);
            v.feel.last_begun = Started { pattern: pattern as u8, cause };
        }
    }
}

pub(super) fn rumble(w: &mut World, strength: i32) {
    start_pattern_at(w, RUMBLE, strength as u8)
}

pub(super) fn rumble_medium(w: &mut World) {
    start_pattern_at(w, RUMBLE, 160)
}

pub(super) fn rumble_heavy(w: &mut World) {
    start_pattern_at(w, RUMBLE, 160)
}

pub(super) fn rumble_strong(w: &mut World) {
    start_pattern_at(w, RUMBLE, 224)
}

pub(super) fn land_jolt(w: &mut World) {
    start_pattern_at(w, JOLT, 160)
}

pub(super) fn stumble_jolt(w: &mut World) {
    start_pattern_at(w, JOLT, 160)
}

/// Pattern 10 at a strength from 100 (under 5) to 200 (over 25), `damage` in 4.12.
pub(super) fn hurt(w: &mut World, damage: i32) {
    let strength = if damage > 25 * 4096 {
        200
    } else if damage < 5 * 4096 {
        100
    } else {
        (damage + 15 * 4096) / (5 * 4096) * 25
    };
    start_pattern_at(w, HURT, strength as u8)
}

/// Once the frames counted reach 6 (chainsaw) or 24 (rock drill), the strength walks on by a random 20-35 (chainsaw)
/// or 60-79 (rock drill), wrapping at 128; pattern 21 at that strength plus 32.
pub(super) fn motor_weapon(w: &mut World, chainsaw: bool) {
    let v = &mut w.vibration;
    v.motor_frames = v.motor_frames.wrapping_add(w.clock.frames as u8);
    let every = if chainsaw { 6 } else { 24 };
    if v.motor_frames as i32 >= every {
        let random = w.random.next_fraction();
        let walk = if chainsaw { (random.wrapping_mul(16) >> 12) + 20 } else { (random.wrapping_mul(20) >> 12) + 60 };
        let v = &mut w.vibration;
        v.motor_walk = ((v.motor_walk as i32).wrapping_add(walk) & 0x7F) as u8;
    }
    let strength = (w.vibration.motor_walk as i32 + 32) as u8;
    start_pattern_at(w, MOTOR, strength)
}

/// The frame's vibration: set up if it is not, on or off by the options, every run stepped by the frames passed
/// (none while held off; a run done leaves the list), the levels mixed into the motors.
pub(super) fn update(w: &mut World) {
    let on = w.options.vibration != 0;
    let frames = w.clock.frames as u32;
    let v = &mut w.vibration;
    if !v.set_up {
        motors::set_up(v);
    }
    if on { motors::turn_on(v) } else { motors::turn_off(v) }
    let time = if v.held_off { 0 } else { frames };
    let mut levels = [0u32; 2];
    let mut owners = [None; 2];
    let mut current = v.runs.first().map(|r| r.id);
    while let Some(id) = current {
        let next = motors::place(v, id).and_then(|i| v.runs.get(i + 1)).map(|r| r.id);
        let before = levels;
        let running = run_steps(v, &w.data, id, 0xFFFF, time, &mut levels);
        // The feel's note: the run that raised a motor's level (only read).
        for a in 0..2 {
            if levels[a] > before[a] {
                owners[a] = motors::run(v, id).map(|r| Started { pattern: r.pattern as u8, cause: r.cause });
            }
        }
        if !running {
            motors::remove(v, id);
        }
        current = next.filter(|&n| motors::place(v, n).is_some());
    }
    motors::mix(v, levels[0], levels[1]);
    v.feel.owners = owners;
}

/// Run `id` stepped through `frames` frames (5 units a frame); if it set a level under `mask`, its motor's level
/// raised to it. Whether it still runs.
fn run_steps(v: &mut Vibration, data: &GameData, id: u32, mask: u32, frames: u32, levels: &mut [u32; 2]) -> bool {
    let mut time = frames.wrapping_mul(5);
    if let Some(r) = motors::run(v, id) {
        r.level = 0;
        r.level_set = false;
    }
    while let Some(step) = motors::run(v, id).and_then(|r| r.step) {
        if !run_step(v, data, Some(id), step, &mut time) {
            break;
        }
    }
    let Some(r) = motors::run(v, id) else {
        return false;
    };
    if r.level_set && mask & r.play_mask as u32 != 0 {
        if let Some(level) = levels.get_mut(r.actuator as usize) {
            if *level < r.level {
                *level = r.level;
            }
        }
    }
    r.step.is_some()
}

/// Step `step` on run `id` (none: a pattern's start, `time` its strength; running, `time` the units left). Whether
/// it goes on to the next step (a start: whether it started). A step past the tables does nothing.
fn run_step(v: &mut Vibration, data: &GameData, id: Option<u32>, step: usize, time: &mut u32) -> bool {
    let Some(Step { next, action }) = self::step(data, step) else {
        if let Some(r) = id.and_then(|id| motors::run(v, id)) {
            r.step = None;
        }
        return false;
    };
    match action {
        Action::Start { only_one, stop_others, sets_mask, mask, group, key } => {
            if only_one || stop_others {
                if only_one {
                    if v.runs.iter().any(|r| r.group == group) {
                        if let Some(r) = id.and_then(|id| motors::run(v, id)) {
                            r.step = None;
                        }
                        return false;
                    }
                } else {
                    v.runs.retain(|r| Some(r.id) == id || r.group != group);
                }
            }
            let id = match id {
                Some(id) => id,
                None => {
                    let Some(id) = motors::insert(v, key) else {
                        return false;
                    };
                    let r = motors::run(v, id).expect("the run just made");
                    r.strength = *time as u8;
                    r.pattern = step as i32;
                    id
                }
            };
            let Some(r) = motors::run(v, id) else {
                return false;
            };
            r.step = next;
            r.step_time = 0;
            r.group = group;
            if sets_mask {
                r.start_mask = mask;
            }
            true
        }
        Action::Side { sets_mask, mask, second, key } => {
            let (id, key) = match id {
                None => {
                    let Some(id) = motors::insert(v, key) else {
                        return false;
                    };
                    motors::run(v, id).expect("the run just made").strength = *time as u8;
                    (id, key)
                }
                Some(id) => {
                    let Some(r) = motors::run(v, id) else {
                        return false;
                    };
                    if r.step != Some(step) {
                        r.step = None;
                        return false;
                    }
                    (id, r.key)
                }
            };
            let r = motors::run(v, id).expect("the run");
            r.step = next;
            r.step_time = 0;
            if sets_mask {
                r.start_mask = mask;
            }
            let (group, strength, start_mask, cause) = (r.group, r.strength, r.start_mask, r.cause);
            if let Some(side) = motors::insert(v, key) {
                // Moved from where it was put to right after its run.
                let from = motors::place(v, side).expect("the run just made");
                let mut s = v.runs.remove(from);
                s.step = Some(second);
                s.step_time = 0;
                s.group = group;
                s.pattern = group;
                s.strength = strength;
                s.start_mask = start_mask;
                s.cause = cause;
                let at = motors::place(v, id).expect("the run") + 1;
                v.runs.insert(at, s);
            }
            true
        }
        Action::Curve(c) => {
            let Some(r) = id.and_then(|id| motors::run(v, id)) else {
                return false;
            };
            curve_step(r, &data.vibration_curves, step, next, &c, time)
        }
        Action::Control(c) => {
            if id.is_some() {
                return false;
            }
            match c {
                Control::On => motors::turn_on(v),
                Control::Off => motors::turn_off(v),
                Control::HoldOff => motors::hold_off(v),
                Control::LetRun => motors::let_run(v),
                Control::StopAll => motors::stop_all(v),
            }
            true
        }
        Action::Motor { actuator, mask, group, key } => match id.and_then(|id| motors::run(v, id)) {
            Some(r) => {
                r.actuator = actuator & 0x7F;
                r.play_mask = mask;
                r.step = next;
                r.level_set = true;
                r.level = (r.strength as u32) << 24;
                false
            }
            None => {
                let Some(id) = motors::insert(v, key) else {
                    return false;
                };
                let r = motors::run(v, id).expect("the run just made");
                r.step = Some(step);
                r.strength = *time as u8;
                r.group = group;
                r.pattern = step as i32;
                true
            }
        },
    }
}

/// A curve point's byte (past the curves: 0).
fn point_byte(curves: &[u8], c: &Curve, i: u32) -> u8 {
    curves.get(c.at.wrapping_add(i as usize)).copied().unwrap_or(0)
}

/// A strength curve: on its first frame of a step (the level not set yet) the motor and mask taken and the level worked
/// out from the curve at the time on the step (blended to the next point if it says so) times the strength; then the
/// time moved on, past the curve's length on to the next step with the time left over. Whether it moved on.
fn curve_step(r: &mut super::Run, curves: &[u8], step: usize, next: Option<usize>, c: &Curve, time: &mut u32) -> bool {
    if r.step != Some(step) {
        r.step = None;
        return false;
    }
    let mut on_step = r.step_time as u32;
    if !r.level_set {
        r.level_set = true;
        let strength = r.strength as u32;
        let per_point = c.per_point;
        let mut width = c.width;
        r.actuator = c.actuator & 0x7F;
        r.play_mask = c.mask;
        let (mut point, mut between) =
            if per_point == 0 { (on_step, 0) } else { (on_step / per_point, on_step % per_point) };
        if !c.blend {
            between = 0;
        }
        let (level, next_level);
        if width == 0 {
            let bit = |i: u32| ((point_byte(curves, c, i >> 3) as i32 >> (i & 7)) & 1) as u32;
            level = bit(point).wrapping_neg();
            next_level = bit(point.wrapping_add(1)).wrapping_neg();
        } else {
            if width >= 5 {
                width = 4;
            }
            point = point.wrapping_mul(width);
            let mut after = point.wrapping_add(width);
            let (mut a, mut b) = (0u32, 0u32);
            let mut shift = 24;
            for _ in 0..width {
                a = a.wrapping_add(((point_byte(curves, c, point) as i32) << shift) as u32);
                b = b.wrapping_add(((point_byte(curves, c, after) as i32) << shift) as u32);
                shift -= 8;
                point = point.wrapping_add(1);
                after = after.wrapping_add(1);
            }
            level = a;
            next_level = b;
        }
        let mixed = if between == 0 {
            level
        } else {
            let share = (u32::MAX / per_point + 1).wrapping_mul(between);
            let from = ((level as u64 * share.wrapping_neg() as u64) >> 32) as u32;
            let to = ((next_level as u64 * share as u64) >> 32) as u32;
            to.wrapping_add(from)
        };
        let scaled = (mixed as u64 * strength as u64) >> 7;
        r.level = if scaled > 0xFFFF_FFFF { 0xFFFF_FFFF } else { scaled as u32 };
    }
    on_step = on_step.wrapping_add(*time);
    if on_step >= c.length {
        r.step = next;
        r.step_time = 0;
        *time = on_step - c.length;
        return true;
    }
    r.step_time = on_step as u16;
    *time = 0;
    false
}
