// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What the loop counts, for the measuring (Part 4): game frames run and their rate, catch-ups, time dropped after a
//! stall, and the time from the controllers' read to the picture being shown. Plain numbers, read at any time; two
//! readings give the rate between them.

use std::time::Duration;

use crate::runner::Callback;

/// The spread of a time measured once a callback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spread {
    pub count: u64,
    pub total: Duration,
    pub least: Duration,
    pub most: Duration,
    pub last: Duration,
}

impl Spread {
    pub fn add(&mut self, d: Duration) {
        if self.count == 0 {
            (self.least, self.most) = (d, d);
        } else {
            self.least = self.least.min(d);
            self.most = self.most.max(d);
        }
        self.count += 1;
        self.total += d;
        self.last = d;
    }

    /// The mean (none before the first).
    pub fn mean(&self) -> Option<Duration> {
        (self.count > 0).then(|| Duration::from_nanos((self.total.as_nanos() / u128::from(self.count)) as u64))
    }
}

/// The loop's counters since it started.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counters {
    /// Screen callbacks.
    pub callbacks: u64,
    /// Game frames run (one game step each).
    pub game_frames: u64,
    /// Steps that drew (scenes handed over).
    pub steps_drew: u64,
    /// Callbacks that ran more than one game frame: catching up after a late callback (or a screen slower than the
    /// game's frames).
    pub catch_ups: u64,
    /// The game frames those callbacks ran beyond the first.
    pub frames_caught_up: u64,
    /// The most game frames one callback ran.
    pub most_frames_at_once: u32,
    /// Times the loop fell too far behind and dropped the time (the clock restarted from then).
    pub restarts: u64,
    /// The time dropped in all.
    pub time_dropped: Duration,
    /// From the controllers' read to the time the picture is shown, each callback.
    pub read_to_show: Spread,
    /// The first callback's show time and the game frames run by it (where the rate is counted from).
    pub first_show: Option<Duration>,
    pub first_frames: u64,
    /// The last callback's show time.
    pub last_show: Duration,
}

impl Counters {
    pub(crate) fn callback(&mut self, at: Callback) {
        self.callbacks += 1;
        self.last_show = at.show_at;
        self.read_to_show.add(at.show_at.saturating_sub(at.now));
    }

    pub(crate) fn ran(&mut self, frames: u32, drew: u32) {
        self.game_frames += u64::from(frames);
        self.steps_drew += u64::from(drew);
        self.most_frames_at_once = self.most_frames_at_once.max(frames);
        if frames > 1 {
            self.catch_ups += 1;
            self.frames_caught_up += u64::from(frames - 1);
        }
        if self.first_show.is_none() {
            self.first_show = Some(self.last_show);
            self.first_frames = self.game_frames;
        }
    }

    pub(crate) fn dropped(&mut self, d: Duration) {
        self.restarts += 1;
        self.time_dropped += d;
    }

    /// Game frames run a second since the first callback (none until time has passed).
    pub fn frames_a_second(&self) -> Option<f64> {
        let first = self.first_show?;
        rate(self.game_frames - self.first_frames, self.last_show.checked_sub(first)?)
    }

    /// Game frames run a second between an `earlier` reading and this one (none if no time passed).
    pub fn frames_a_second_since(&self, earlier: &Counters) -> Option<f64> {
        rate(self.game_frames.checked_sub(earlier.game_frames)?, self.last_show.checked_sub(earlier.last_show)?)
    }
}

fn rate(frames: u64, over: Duration) -> Option<f64> {
    (!over.is_zero()).then(|| frames as f64 / over.as_secs_f64())
}
