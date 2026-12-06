// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The screen's clock when the system gives none: a steady beat at the screen's rate from the Mac's own clock. Only
//! a fallback (the display link is the screen's real clock): the show time is the next beat, a guess of when the
//! screen refreshes. Missed beats are skipped, never bunched; the game's frames still come from the game's clock.

use std::time::Duration;

use crate::runner::Callback;

/// A steady beat. Times are any steady clock's, from any start, as in `Callback`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beat {
    interval: Duration,
    /// The next beat (none until the first time is handed in).
    next: Option<Duration>,
}

impl Beat {
    /// A beat every `interval`. A zero interval is refused.
    pub fn new(interval: Duration) -> Beat {
        assert!(!interval.is_zero(), "a beat takes some time");
        Beat { interval, next: None }
    }

    /// A beat at the screen's rate, `hertz` refreshes a second (the system's; 60 when it tells none).
    pub fn at_rate(hertz: Option<f64>) -> Beat {
        let hertz = hertz.filter(|h| h.is_finite() && *h >= 1.0).unwrap_or(60.0);
        Beat::new(Duration::from_secs_f64(1.0 / hertz))
    }

    /// The callback due by `now`, if a beat has come: the first time handed in is a beat. Its picture is shown at the
    /// next beat after `now`; beats missed meanwhile are skipped.
    pub fn due(&mut self, now: Duration) -> Option<Callback> {
        let beat = *self.next.get_or_insert(now);
        if now < beat {
            return None;
        }
        let passed = ((now - beat).as_nanos() / self.interval.as_nanos()) as u32;
        let next = beat + self.interval * (passed + 1);
        self.next = Some(next);
        Some(Callback { now, show_at: next })
    }

    /// When to wake for the next beat (none before the first time is handed in).
    pub fn next(&self) -> Option<Duration> {
        self.next
    }

    pub fn interval(&self) -> Duration {
        self.interval
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: u64) -> Duration {
        Duration::from_millis(v)
    }

    #[test]
    fn a_beat_on_its_grid() {
        let mut b = Beat::new(ms(10));
        assert_eq!(b.next(), None);
        assert_eq!(b.due(ms(5)), Some(Callback { now: ms(5), show_at: ms(15) }));
        assert_eq!(b.due(ms(14)), None);
        assert_eq!(b.due(ms(15)), Some(Callback { now: ms(15), show_at: ms(25) }));
        // Woken late: shown at the next beat on the grid, the missed ones skipped.
        assert_eq!(b.due(ms(47)), Some(Callback { now: ms(47), show_at: ms(55) }));
        assert_eq!(b.next(), Some(ms(55)));
    }

    #[test]
    fn the_rate() {
        assert_eq!(Beat::at_rate(Some(120.0)).interval(), Duration::from_secs_f64(1.0 / 120.0));
        assert_eq!(Beat::at_rate(None).interval(), Duration::from_secs_f64(1.0 / 60.0));
        assert_eq!(Beat::at_rate(Some(0.0)).interval(), Duration::from_secs_f64(1.0 / 60.0));
    }
}
