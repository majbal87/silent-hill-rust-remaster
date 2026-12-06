// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The time step rule (U0), the main loop's own (main_loop.rs:150-176), made from the whole frames the app ran only. A
//! step has two parts, each taken where the game takes it:
//! - its frames, counted at the end of the tick before it, from the frames passed since the last count, by the play
//!   state that tick ends in: out of gameplay they are counted at once, so the frame then waited for counts toward
//!   the step after; in gameplay a running fade takes a frame first, then they are counted, and counted on a frame at
//!   a time until they reach the least frames a step (the 30 lock); at most 4 counted;
//! - its time, at the tick's own top, from the whole frames since the last tick's top: 263 of the game's time units a
//!   frame, at most 1052, and the time step and gravity from them in 4.12.
//!
//! A tick that ends in gameplay with no fade running and its frames already enough waits for no frame: the next tick
//! runs at once, in the same frame (its time 0 frames; the tick after it counts the frames from there). A state that
//! waits for the file queue inside its tick holds the tick (its frames counted with the step after); its marker is
//! the wait itself. While an attract demo plays, a step is the demo's: it lasts the frames its recorded frame was
//! recorded with and its time is made from those, whatever passed (`Clock::demo_step`). The comparison build (feature `compare`) records each tick's step, to be compared with Version 1's at
//! the same game step. The game never matches the console's timing hiccups; only the comparing run may give a tick,
//! at its top, Version 1's seed and time step of the same moment, to line the two up (`StepRecord::given_at_top`).

use crate::{Clock, LoadWait, PlayState, World};
#[cfg(feature = "compare")]
use crate::GameState;

/// The game's time units in a frame, and the most in one step.
const UNITS_PER_FRAME: i32 = 263;
const MOST_UNITS: i32 = 1052;
/// The most frames one step counts.
const MOST_FRAMES: i32 = 4;
/// Seconds and gravity (9.8) per time unit, 4.12 times 4096.
const SECONDS_PER_UNIT: i32 = 1063;
const GRAVITY_PER_UNIT: i32 = 10419;

/// Whole frames between two readings of `passed`, as the game counts them.
fn between(now: u64, then: u64) -> i32 {
    now.saturating_sub(then).min(i32::MAX as u64) as i32
}

/// A frame's start: the frames run since the last frame's start, from the app's pace.
pub(crate) fn frame_passed(w: &mut World, frames: u32) {
    w.clock.passed = w.clock.passed.saturating_add(u64::from(frames));
}

/// The end of a tick (main_loop.rs:150-170): the next step's frames counted by the play state the tick ends in. True
/// when the next tick runs in this same frame: the tick ended in gameplay with no fade running and the frames already
/// reach the least a step.
pub(crate) fn end_tick(w: &mut World) -> bool {
    // A demo's step, whatever the play state (main_loop.rs:136-156): it lasts the frames its recorded frame was
    // recorded with (1 with no frame), at least the least frames a step and at least one frame from here.
    if crate::input::demo::playing(w) {
        w.clock.demo_step = Some(crate::input::demo::step_frames(w));
        w.clock.counting = Some(0);
        return false;
    }
    let c = &mut w.clock;
    if w.states.play_state != PlayState::Gameplay {
        count(c);
        return false;
    }
    c.counting = Some(0);
    // A running fade takes this frame first: the frames are counted from the next frame's start.
    if !crate::fade::fade_idle(w) {
        return false;
    }
    count_on(w)
}

/// A frame's start while a tick that ended in gameplay counts on toward the least frames a step: the frames passed
/// counted; true once they reach it (the step's frames taken: the next tick runs).
pub(crate) fn count_on(w: &mut World) -> bool {
    let c = &mut w.clock;
    let frames = between(c.passed, c.counted_at);
    let least = c.demo_step.map_or(c.min_frames, |recorded| recorded.max(c.min_frames));
    if frames < least {
        c.counting = Some(frames);
        return false;
    }
    count(c);
    // A demo's step counts the frames it was recorded with, whatever passed.
    if let Some(recorded) = c.demo_step {
        c.frames = recorded;
    }
    true
}

/// The step's frames counted now: those passed since the last count, at most 4 kept.
fn count(c: &mut Clock) {
    let frames = between(c.passed, c.counted_at);
    c.counted_at = c.passed;
    c.counting = None;
    c.uncapped_frames = frames;
    c.frames = frames.min(MOST_FRAMES);
}

/// A tick's top: the step's time from the whole frames since the last tick's top; those frames.
pub(crate) fn top(w: &mut World) -> i32 {
    let c = &mut w.clock;
    let frames = between(c.passed, c.top_at);
    c.top_at = c.passed;
    match c.demo_step.take() {
        // A demo's step: its time from the frames it was recorded with (not held to the most a step), and the raw
        // time from the frames really waited.
        Some(recorded) => {
            let units = |frames: i32| frames.wrapping_mul(UNITS_PER_FRAME);
            c.delta_time = units(recorded).wrapping_mul(SECONDS_PER_UNIT) >> 12;
            c.delta_time_raw = units(c.uncapped_frames).wrapping_mul(SECONDS_PER_UNIT) >> 12;
            c.gravity = units(recorded).wrapping_mul(GRAVITY_PER_UNIT) >> 12;
        }
        None => set_time(c, frames.min(MOST_FRAMES).wrapping_mul(UNITS_PER_FRAME)),
    }
    frames
}

/// The step's time: `units` of the game's time (at most 1052), the time step and gravity from them.
fn set_time(clock: &mut Clock, units: i32) {
    let units = units.min(MOST_UNITS);
    clock.delta_time = units.wrapping_mul(SECONDS_PER_UNIT) >> 12;
    clock.delta_time_raw = clock.delta_time;
    clock.gravity = units.wrapping_mul(GRAVITY_PER_UNIT) >> 12;
}

/// A tick's row for the comparison build's record of steps: the step the tick runs with, as the main loop measured it
/// at its top (its frames and its time step and gravity; a play state's own change to the time step inside the tick,
/// such as the world stopped while a room changes, is the game's logic and not the step), whether a load was pending at
/// its top, and whether it pairs with Version 1's (no loading screen at it: a loading screen loads at once, the
/// owner's Loading rule). Each paired tick's step is compared with Version 1's at the same game step; the console's
/// timing hiccups are never matched, and nothing is fed in here.
#[cfg(feature = "compare")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepRow {
    pub frames: i32,
    pub delta_time: i32,
    pub gravity: i32,
    pub loading: bool,
    pub pairs: bool,
}

/// The comparison build's record of the steps (never in the shipped game): each tick's row, taken by the comparing run
/// after the frame.
#[cfg(feature = "compare")]
#[derive(Clone, Debug, Default)]
pub struct StepRecord {
    pub rows: Vec<StepRow>,
    /// The comparing run's look at the World at each tick's top, after its row (tools/check-v1 reads the named values
    /// there); none: no look. It only reads.
    pub at_top: Option<fn(&World)>,
    /// The comparing run's line-up with Version 1, asked at each tick's top after the look: what the tick runs with
    /// (tools/check-v1 gives Version 1's of the same moment: its loads and its console timing ran other ticks than
    /// ours); none, or nothing given: the game's own stays.
    pub given_at_top: Option<fn(&World) -> Given>,
}

/// The comparison build: what the comparing run gives a tick at its top (each none: the game's own stays).
#[cfg(feature = "compare")]
#[derive(Clone, Copy, Debug, Default)]
pub struct Given {
    /// The seed the tick draws its random numbers from.
    pub seed: Option<u32>,
    /// The time step the tick runs with: the time step, its raw copy and gravity, as Version 1 measured them.
    pub step: Option<[i32; 3]>,
}

#[cfg(feature = "compare")]
thread_local! {
    /// The comparison build: where each random number was drawn since the comparing run last took them.
    static DRAWS: std::cell::RefCell<Vec<&'static std::panic::Location<'static>>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The comparison build: a random number drawn at `at` (the game's code that asked for it).
#[cfg(feature = "compare")]
pub(crate) fn note_draw(at: &'static std::panic::Location<'static>) {
    DRAWS.with(|d| d.borrow_mut().push(at));
}

/// The comparison build: where the random numbers were drawn since the last call, in their order (tools/check-v1
/// takes them at each tick's top: the tick before's).
#[cfg(feature = "compare")]
pub fn take_draws() -> Vec<&'static std::panic::Location<'static>> {
    DRAWS.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

/// The comparison build: a tick's top, after its own time: its row, with the step it runs with.
#[cfg(feature = "compare")]
pub(crate) fn record_step(w: &mut World) {
    let loading = w.files.length() > 0;
    let pairs = !matches!(w.states.game_state, GameState::LoadScreen | GameState::LoadStatusScreen | GameState::LoadMapScreen);
    let c = &w.clock;
    w.step_record.rows.push(StepRow { frames: c.frames, delta_time: c.delta_time, gravity: c.gravity, loading, pairs });
    if let Some(look) = w.step_record.at_top {
        look(w);
    }
    if let Some(line_up) = w.step_record.given_at_top {
        let given = line_up(w);
        if let Some(seed) = given.seed {
            w.random.seed = seed;
        }
        if let Some([delta_time, raw, gravity]) = given.step {
            (w.clock.delta_time, w.clock.delta_time_raw, w.clock.gravity) = (delta_time, raw, gravity);
        }
    }
}

/// The next tick waits: a tick ended in gameplay and its step's frames are still counted on.
pub(crate) fn counting(w: &World) -> bool {
    w.clock.counting.is_some()
}

/// The marker of a tick held on a wait for the file queue inside it (part 1's `frame::wait_for_loads`): while set,
/// the state's function resumes at that wait, none of its frame's logic run again (decision CHUNKWAIT).
pub(crate) fn waiting_in_tick(w: &World) -> bool {
    w.clock.load_wait != LoadWait::None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GameState;

    fn world(play_state: PlayState, min_frames: i32) -> World {
        let mut w = World::default();
        w.states.game_state = GameState::MainMenu;
        w.states.play_state = play_state;
        w.clock.min_frames = min_frames;
        w.fade.status = 1;
        w
    }

    /// A tick: its top (its time), then its end (the next step's frames); (frames, uncapped, delta, gravity) at its top
    /// and whether the next runs in the same frame.
    fn tick(w: &mut World) -> ((i32, i32, i32, i32), bool) {
        top(w);
        let at = (w.clock.frames, w.clock.uncapped_frames, w.clock.delta_time, w.clock.gravity);
        (at, end_tick(w))
    }

    /// The game starts with 1 the least frames a step (screen_data's interval).
    #[test]
    fn starts_at_one_least_frame() {
        assert_eq!(World::default().clock.min_frames, 1);
    }

    /// Worked: n frames are 263 n units (at most 1052); delta = units x 1063 >> 12, gravity = units x 10419 >> 12.
    /// Out of gameplay a tick a frame: each counts the frame since the count before (1) at its end, and its top the
    /// frame since the top before; frames passed in one go are counted whole, at most 4 kept.
    #[test]
    fn whole_frames_out_of_gameplay() {
        let mut w = world(PlayState::Paused, 2);
        for n in [1, 2, 3, 4, 5, 6] {
            frame_passed(&mut w, n);
            let (at, now) = tick(&mut w);
            assert!(!now);
            let units = n.min(4) as i32 * 263;
            assert_eq!(at.2, units * 1063 >> 12);
            assert_eq!(at.3, units * 10419 >> 12);
            // The frames counted at the tick's end: the n passed since the last count, at most 4 kept.
            assert_eq!((w.clock.frames, w.clock.uncapped_frames), ((n as i32).min(4), n as i32));
        }
        assert_eq!((w.clock.delta_time, w.clock.gravity, w.clock.delta_time_raw), (273, 2675, 273));
    }

    /// In gameplay at the least frames 2 (the 30 lock): a tick's end counts none since its own frame's start, so the
    /// next tick waits two frames; at the least frames 1, one.
    #[test]
    fn the_least_frames_in_gameplay() {
        for least in [1, 2] {
            let mut w = world(PlayState::Gameplay, least);
            for _ in 0..3 {
                top(&mut w);
                assert!(!end_tick(&mut w), "no frame passed since the count: the next tick waits");
                let mut waited = 0;
                loop {
                    frame_passed(&mut w, 1);
                    waited += 1;
                    if count_on(&mut w) {
                        break;
                    }
                    assert!(counting(&w));
                }
                assert!(!counting(&w));
                assert_eq!((waited, w.clock.frames), (least, least));
            }
        }
    }

    /// The game's order at a change to gameplay (the loading screen's last step setting in_game): the tick before ends
    /// out of gameplay and counts its frame; the step-12 tick ends in gameplay with no fade, its frame already counted
    /// toward the least 1, so in_game's first tick runs in the same frame, at its top 1 frame counted and no time
    /// passed; it ends out of gameplay (an event called) with no frame passed, so the tick after has 0 frames counted
    /// and a whole frame's time (the original's ticks 818-821, measured on the disc's own program; Version 1's pacing rows).
    #[test]
    fn a_change_to_gameplay_runs_the_next_tick_at_once() {
        let mut w = world(PlayState::OptionsMenu, 1);
        frame_passed(&mut w, 1);
        tick(&mut w);
        frame_passed(&mut w, 1);
        top(&mut w);
        w.states.play_state = PlayState::Gameplay;
        assert!(end_tick(&mut w), "the step-12 tick waits for no frame");
        top(&mut w);
        assert_eq!((w.clock.frames, w.clock.delta_time, w.clock.gravity), (1, 0, 0));
        w.states.play_state = PlayState::EventCall;
        assert!(!end_tick(&mut w));
        frame_passed(&mut w, 1);
        top(&mut w);
        assert_eq!((w.clock.frames, w.clock.uncapped_frames, w.clock.delta_time, w.clock.gravity), (0, 0, 68, 668));
    }

    /// A tick ending in gameplay while a fade runs takes a frame before its frames are counted, even with them enough.
    #[test]
    fn a_running_fade_takes_a_frame_first() {
        let mut w = world(PlayState::OptionsMenu, 1);
        frame_passed(&mut w, 1);
        tick(&mut w);
        frame_passed(&mut w, 1);
        top(&mut w);
        w.states.play_state = PlayState::Gameplay;
        w.fade.status = 7;
        assert!(!end_tick(&mut w));
        frame_passed(&mut w, 1);
        assert!(count_on(&mut w));
        assert_eq!(w.clock.frames, 2, "the frame waited for the fade counted");
    }

    /// The comparison build: a tick's row holds the step it runs with, measured at its top, whatever its play state does
    /// to the time step after; a loading screen's tick does not pair.
    #[cfg(feature = "compare")]
    #[test]
    fn rows_hold_the_step_at_the_top() {
        let mut w = world(PlayState::Paused, 1);
        frame_passed(&mut w, 2);
        top(&mut w);
        record_step(&mut w);
        w.clock.delta_time = 0;
        let row = w.step_record.rows[0];
        assert_eq!((row.delta_time, row.gravity, row.pairs), (136, 1337, true));
        w.states.game_state = GameState::LoadScreen;
        record_step(&mut w);
        assert!(!w.step_record.rows[1].pairs);
    }
}
