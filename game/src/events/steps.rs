// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Moving an event on (translation event/steps.rs): its steps, its waits, a cutscene's timer and the tweens.

use super::story_flag;
use crate::{World, harry, next_play_step_at, set_play_step_at};

/// Moves the event's step on, or with `sub` its sub-step.
pub fn next_step(w: &mut World, sub: bool) {
    next_play_step_at(w, if sub { 1 } else { 0 });
}

/// Sets the event's step to `step`, or with `sub` its sub-step.
pub fn set_step(w: &mut World, sub: bool, step: i32) {
    set_play_step_at(w, if sub { 1 } else { 0 }, step);
}

/// Goes to step `if_set` or `if_clear` by story flag `flag`.
pub fn branch_on_flag(w: &mut World, flag: i32, if_set: i32, if_clear: i32, sub: bool) {
    let step = if story_flag(w, flag) { if_set } else { if_clear };
    set_step(w, sub, step);
}

/// The time the step has waited (4096ths of a second), the frame's raw time step added.
fn add_wait_time(w: &mut World) -> i32 {
    let data = &mut w.states.play_step_data[1];
    *data = data.wrapping_add(w.clock.delta_time_raw);
    *data
}

/// Waits until Harry stands still, at most a second, then moves the step on.
pub fn wait_until_harry_stops(w: &mut World) {
    add_wait_time(w);
    // The time is read again after Harry is looked at, as the original does.
    if harry::standing_still(w) || w.states.play_step_data[1] > 4096 {
        next_play_step_at(w, 0);
    }
}

/// Waits `delay` (4096ths of a second), then moves the step on (or with `sub` the sub-step).
pub fn wait(w: &mut World, delay: i32, sub: bool) {
    if delay < add_wait_time(w) {
        next_step(w, sub);
    }
}

/// Moves a cutscene's `timer` (4096ths of a keyframe of its track) on by `rate` a second, from `start` (a timer before
/// it only jumps to it); past `end` it stops there if `stop_at_end`, and the event's step moves on if `then_next`. The
/// timer moved on.
pub fn advance_cutscene_timer(w: &mut World, timer: i32, rate: i32, start: i32, end: i32, stop_at_end: bool, then_next: bool) -> i32 {
    if timer < start {
        return start;
    }
    let mut timer = timer.wrapping_add((w.clock.delta_time as i64 * rate as i64 >> 12) as i32);
    if timer > end {
        if stop_at_end {
            timer = end;
        }
        if then_next {
            next_play_step_at(w, 0);
        }
    }
    timer
}

/// Tween `timer`'s time, kept as long as the tweens' numbers need.
fn tween(w: &mut World, timer: i32) -> &mut i32 {
    let i = usize::try_from(timer).unwrap_or(0);
    let tweens = &mut w.events.tweens;
    if tweens.len() <= i {
        tweens.resize(i + 1, 0);
    }
    &mut tweens[i]
}

/// Restarts tween timer `timer`.
pub fn reset_tween(w: &mut World, timer: i32) {
    *tween(w, timer) = 0;
}

/// Runs tween timer `timer` on, up to `duration`, and gives `target` times how far it is.
pub fn tween_linear(w: &mut World, target: i32, duration: i32, timer: i32) -> i32 {
    let step = w.clock.delta_time;
    let t = tween(w, timer);
    *t = t.wrapping_add(step);
    *t = if duration < *t { duration } else { *t };
    let t = *t;
    if duration == 0 { 0 } else { target.wrapping_mul(t).wrapping_div(duration) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::testing::{map0_s00, world};

    /// wait_until_harry_stops (Version 1 the same: reference/v1/native/src/event/steps.rs:31-46, the raw time step
    /// reference/v1/native/src/core/main_loop.rs:181): Harry moving, the step waits a second counted by frames (the raw
    /// time step, 136 a frame at 30 frames a second) and moves on at the frame past 4096; Harry still, it moves on at once.
    #[test]
    fn wait_until_harry_stops_counts_frames() {
        let mut w = world(map0_s00());
        w.states.play_steps = [2, 0, 0];
        w.harry.speed = 1000;
        let mut frames = 0;
        while w.states.play_steps[0] == 2 {
            wait_until_harry_stops(&mut w);
            frames += 1;
            assert!(frames < 100);
        }
        // 31 frames reach 4216 > 4096 (30 reach 4080).
        assert_eq!((frames, w.states.play_steps[0]), (31, 3));
        // Its time starts again with the new step.
        assert_eq!(w.states.play_step_data[1], 0);
        w.harry.speed = 0;
        wait_until_harry_stops(&mut w);
        assert_eq!(w.states.play_steps[0], 4);
    }

    /// A wait of 1.5 seconds moves the step on at the frame past it; with sub, the sub-step.
    #[test]
    fn wait_counts_frames() {
        let mut w = world(map0_s00());
        let mut frames = 0;
        while w.states.play_steps[0] == 0 {
            wait(&mut w, 6144, false);
            frames += 1;
        }
        // 46 frames reach 6256 > 6144 (45 reach 6120).
        assert_eq!(frames, 46);
        wait(&mut w, 0, true);
        assert_eq!(w.states.play_steps, [1, 1, 0]);
    }

    /// The flag picks the step.
    #[test]
    fn branch_by_flag() {
        let mut w = world(map0_s00());
        branch_on_flag(&mut w, 7, 6, 5, false);
        assert_eq!(w.states.play_steps[0], 5);
        crate::events::set_story_flag(&mut w, 7);
        branch_on_flag(&mut w, 7, 6, 5, false);
        assert_eq!(w.states.play_steps[0], 6);
    }

    /// A linear tween over 5 seconds: 136 a frame, its share of the target; held at the target past its end.
    #[test]
    fn linear_tween() {
        let mut w = world(map0_s00());
        reset_tween(&mut w, 2);
        assert_eq!(tween_linear(&mut w, 16384, 20480, 2), 16384 * 136 / 20480);
        for _ in 0..200 {
            tween_linear(&mut w, 16384, 20480, 2);
        }
        assert_eq!(tween_linear(&mut w, 16384, 20480, 2), 16384);
        reset_tween(&mut w, 2);
        assert_eq!(tween_linear(&mut w, -6144, 20480, 2), -6144 * 136 / 20480);
    }

    /// A cutscene timer jumps to its start, then runs at its rate; past its end it stops there and moves the step on.
    #[test]
    fn cutscene_timer() {
        let mut w = world(map0_s00());
        assert_eq!(advance_cutscene_timer(&mut w, 0, 4096 * 30, 4096, 40960, true, true), 4096);
        assert_eq!(advance_cutscene_timer(&mut w, 4096, 4096 * 30, 4096, 40960, true, true), 4096 + 4080);
        assert_eq!(w.states.play_steps[0], 0);
        assert_eq!(advance_cutscene_timer(&mut w, 40000, 4096 * 30, 4096, 40960, true, true), 40960);
        assert_eq!(w.states.play_steps[0], 1);
    }
}
