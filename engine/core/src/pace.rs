// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The game's pace: whole game frames counted from a steady clock. The engine owns the loop; each call of the game's
//! step is handed how many whole game frames passed since its last step (`Pace::frames_since_last`), and the game's
//! own rules decide what a step does with them (one or two frames a tick by its state, its own cap). The screen never
//! sets the pace: drawing runs at the screen's rate and only fills in between the game's steps.
//!
//! Two parts:
//! - `FrameClock` banks real time into whole game frames. The loop (Part 3) hands it the time of each screen callback
//!   and takes the frames that are due one at a time, running the game's step once for each. Falling more than
//!   `MOST_FRAMES_BEHIND` frames behind (a stall: the app hidden, a debugger) drops the time and restarts from now,
//!   instead of racing through the backlog. It reads no clock itself: the same times in give the same frames out.
//! - `Pace` is what the game reads. `Pace::new` carries the clock for the app; `Pace::counted` has none, and frames are
//!   counted on it directly (`wait_frame`): the headless runner and the tests, the same answer every run.
//!
//! Fixed numbers here, who decided them:
//! - One game frame, 16,717,562 ns (59.8173 a second): the rate the game's voice lines and scenes were made against,
//!   Version 1's pace, so voices and pictures stay in step exactly as in Version 1. Kept, as one named constant.
//! - More than 4 frames behind restarts from now: Version 1's app (its rule after a stall). Kept as the clock's
//!   setting; the loop may measure and set its own.

use std::time::Duration;

/// One game frame: 16,717,562 ns, 59.8173 game frames a second.
pub const GAME_FRAME: Duration = Duration::from_nanos(16_717_562);

/// The most whole game frames the clock runs back to back to catch up; further behind, it restarts from now.
pub const MOST_FRAMES_BEHIND: u32 = 4;

/// Real time banked into whole game frames. Times are any steady clock's, from any start (the screen's own clock in
/// the loop), as a `Duration` since that start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameClock {
    period: Duration,
    most_behind: u32,
    /// When the next game frame is due (none until the first time is handed in).
    next: Option<Duration>,
}

impl FrameClock {
    /// A clock of `period` frames that catches up at most `most_behind` frames. A period of zero is refused.
    pub const fn new(period: Duration, most_behind: u32) -> FrameClock {
        assert!(!period.is_zero(), "a game frame takes some time");
        FrameClock { period, most_behind, next: None }
    }

    /// The game's own clock: `GAME_FRAME` frames, catching up at most `MOST_FRAMES_BEHIND`.
    pub const fn game() -> FrameClock {
        FrameClock::new(GAME_FRAME, MOST_FRAMES_BEHIND)
    }

    /// One game frame due by `now`: taken (true), the next one a frame later. The first time handed in starts the
    /// clock with a frame due at once. Called until false, it runs every due frame one at a time; more than the most
    /// frames behind, the time is dropped and the clock restarts from `now` (that frame still runs). A time earlier
    /// than one before takes nothing.
    pub fn take_due(&mut self, now: Duration) -> bool {
        let next = *self.next.get_or_insert(now);
        if now < next {
            return false;
        }
        let start = if now - next > self.period * self.most_behind { now } else { next };
        self.next = Some(start + self.period);
        true
    }

    /// When the next game frame is due (none before the first time is handed in): with the frame's length, where the
    /// drawing stands between the last two steps.
    pub fn next_due(&self) -> Option<Duration> {
        self.next
    }

    /// One game frame's length.
    pub fn period(&self) -> Duration {
        self.period
    }
}

/// The game's pace: the whole game frames run that the game has not read yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pace {
    /// The app's clock; none on a counted pace.
    clock: Option<FrameClock>,
    /// Frames run since the game's last read.
    unread: u32,
}

impl Pace {
    /// The app's pace: the game's own clock, fed by the loop (`run_due`).
    pub fn new() -> Pace {
        Pace { clock: Some(FrameClock::game()), unread: 0 }
    }

    /// A counted pace: no clock, the frames counted directly (`wait_frame`); the headless runner's and the tests'.
    pub fn counted() -> Pace {
        Pace { clock: None, unread: 0 }
    }

    /// The loop: one game frame due by `now` (see `FrameClock::take_due`) run, so the game's next step reads it. Call
    /// until false, stepping the game after each. A counted pace has no clock: never.
    pub fn run_due(&mut self, now: Duration) -> bool {
        let due = self.clock.as_mut().is_some_and(|c| c.take_due(now));
        if due {
            self.wait_frame();
        }
        due
    }

    /// One game frame passed, counted directly. It never waits.
    pub fn wait_frame(&mut self) {
        self.unread = self.unread.saturating_add(1);
    }

    /// The whole game frames run since the game's last read (its last step), and none from here.
    pub fn frames_since_last(&mut self) -> u32 {
        std::mem::take(&mut self.unread)
    }

    /// The app's clock (none on a counted pace): where the next frame falls, for the drawing.
    pub fn clock(&self) -> Option<&FrameClock> {
        self.clock.as_ref()
    }
}

impl Default for Pace {
    fn default() -> Pace {
        Pace::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(nanos: u64) -> Duration {
        Duration::from_nanos(nanos)
    }

    const P: u64 = 16_717_562;

    /// The frames `clock` takes at `now`, one at a time.
    fn due(clock: &mut FrameClock, now: Duration) -> u32 {
        let mut n = 0;
        while clock.take_due(now) {
            n += 1;
            assert!(n < 1000, "a time hands out a bounded number of frames");
        }
        n
    }

    #[test]
    fn the_game_frame() {
        assert_eq!(GAME_FRAME.as_nanos(), 16_717_562);
        let a_second = 1e9 / GAME_FRAME.as_nanos() as f64;
        assert!((a_second - 59.8173).abs() < 0.0001, "{a_second}");
    }

    /// Counted directly: the frames since the last read, then none.
    #[test]
    fn counted_frames() {
        let mut pace = Pace::counted();
        assert_eq!(pace.frames_since_last(), 0);
        pace.wait_frame();
        assert_eq!(pace.frames_since_last(), 1);
        for _ in 0..3 {
            pace.wait_frame();
        }
        assert_eq!(pace.frames_since_last(), 3);
        assert_eq!(pace.frames_since_last(), 0);
        assert!(!pace.run_due(at(10 * P)), "no clock on a counted pace");
        assert!(pace.clock().is_none());
        // The app's pace before the loop runs a frame: none.
        assert_eq!(Pace::new().frames_since_last(), 0);
    }

    /// The first time starts the clock with a frame at once; the next falls a whole frame later, to the nanosecond.
    #[test]
    fn a_frame_a_period() {
        let mut c = FrameClock::game();
        assert_eq!(c.next_due(), None);
        let start = at(5_000_000_000);
        assert_eq!(due(&mut c, start), 1);
        assert_eq!(c.next_due(), Some(start + GAME_FRAME));
        assert_eq!(due(&mut c, start), 0);
        assert_eq!(due(&mut c, start + at(P - 1)), 0);
        assert_eq!(due(&mut c, start + at(P)), 1);
        // An earlier time takes nothing.
        assert_eq!(due(&mut c, start), 0);
    }

    /// Screen callbacks at 60, 120 and 144 a second for a minute: every game frame due runs once, none lost or doubled,
    /// never two at one callback (each callback comes sooner than a game frame).
    #[test]
    fn steady_at_the_screens_rate() {
        for screen_hz in [60u64, 120, 144] {
            let mut pace = Pace::new();
            let (mut total, mut most) = (0u64, 0);
            let callbacks = 60 * screen_hz;
            let mut last = Duration::ZERO;
            for i in 0..=callbacks {
                last = at(i * 1_000_000_000 / screen_hz);
                let mut n = 0;
                while pace.run_due(last) {
                    n += 1;
                    assert_eq!(pace.frames_since_last(), 1, "the game reads one frame a step");
                }
                total += n;
                most = most.max(n);
            }
            // Frames due from 0 to the last callback's time, the first at 0.
            assert_eq!(total, last.as_nanos() as u64 / P + 1, "{screen_hz} Hz");
            assert_eq!(most, 1, "{screen_hz} Hz");
        }
    }

    /// Behind by up to the most frames: they run back to back, the time kept. Further: the time dropped, one frame
    /// runs and the clock restarts from then.
    #[test]
    fn catch_up_then_restart() {
        // Exactly 4 frames late: the frame due and 4 more, the clock still on its grid.
        let mut c = FrameClock::game();
        due(&mut c, at(0));
        assert_eq!(due(&mut c, at(P + 4 * P)), 5);
        assert_eq!(c.next_due(), Some(at(6 * P)));
        // A nanosecond more than 4 frames late: one frame, then the next a frame from now.
        let mut c = FrameClock::game();
        due(&mut c, at(0));
        let now = at(P + 4 * P + 1);
        assert_eq!(due(&mut c, now), 1);
        assert_eq!(c.next_due(), Some(now + GAME_FRAME));
        // A long stall (10 s): the same, one frame and no race.
        let mut c = FrameClock::game();
        due(&mut c, at(0));
        assert_eq!(due(&mut c, at(10_000_000_000)), 1);
        assert_eq!(due(&mut c, at(10_000_000_000 + P)), 1);
        // The setting: catching up at most 1 frame.
        let mut c = FrameClock::new(GAME_FRAME, 1);
        due(&mut c, at(0));
        assert_eq!(due(&mut c, at(2 * P)), 2);
        assert_eq!(due(&mut c, at(5 * P)), 1);
    }

    /// The same times in, the same frames out, every run.
    #[test]
    fn the_same_every_run() {
        let times: Vec<Duration> = (0..2000u64).map(|i| at(i * 7_919_993 + (i % 13) * 3_000_000 + (i / 500) * 90_000_000)).collect();
        let run = || {
            let mut pace = Pace::new();
            times
                .iter()
                .map(|&t| {
                    while pace.run_due(t) {}
                    pace.frames_since_last()
                })
                .collect::<Vec<u32>>()
        };
        let first = run();
        assert_eq!(first, run());
        assert!(first.iter().sum::<u32>() > 0);
    }

    #[test]
    #[should_panic]
    fn a_zero_frame_is_refused() {
        let _ = FrameClock::new(Duration::ZERO, 4);
    }
}
