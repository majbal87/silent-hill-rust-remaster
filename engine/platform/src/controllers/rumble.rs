// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Rumble: the game's two motors after its steps, turned into strengths for the player's controller's haptics.
//!
//! The game decides its motors (its patterns, its curves): a small motor on or off and a large one 0-255. How hard a
//! modern controller plays them is the owner's tuning (Version 1's, 2026-10-12): the large motor's amount times `big`
//! (held at full), the small motor at `small` while it runs, and under the small motor the large one at least at
//! `thump` (heartbeats). The two results read as strengths over 255, the most a motor took. The game's own amounts
//! are never changed, only how hard the controller plays them.
//!
//! The tuning lives in the settings file as `rumble.big`, `rumble.small` and `rumble.thump` (missing or unreadable
//! keys keep the owner's values), and `rumble=off` turns the rumble off.

use engine::settings::Settings;

/// The game's motors this step: the small one on or off, the large one 0-255.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motors {
    pub small: bool,
    pub large: u8,
}

/// How hard the controller plays: the large (left, low) and small (right, high) motors' strengths, 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Strengths {
    pub large: f32,
    pub small: f32,
}

impl Strengths {
    pub const STILL: Strengths = Strengths { large: 0.0, small: 0.0 };

    /// One strength for a controller with a single place to rumble: the stronger of the two.
    pub fn one(self) -> f32 {
        self.large.max(self.small)
    }
}

/// The owner's tuning of how hard the game's motors play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RumbleTuning {
    /// The large motor's amount is multiplied by this (1: as the game sends it), held at full.
    pub big: f32,
    /// The small motor's strength while it runs, 0-255.
    pub small: u8,
    /// While the small motor runs, the large one runs at least this hard, 0-255.
    pub thump: u8,
}

impl RumbleTuning {
    /// The owner's tuning (Version 1, 2026-10-12; big 4.5, his newer SH Studio copy and his decision, Nov 8).
    pub const OWNER: RumbleTuning = RumbleTuning { big: 4.5, small: 10, thump: 40 };

    /// The tuning in `settings` (each missing or unreadable key keeps the owner's value); none when `rumble=off`.
    pub fn from_settings(settings: &Settings) -> Option<RumbleTuning> {
        if settings.get("rumble").is_some_and(|v| v.eq_ignore_ascii_case("off")) {
            return None;
        }
        let mut t = RumbleTuning::OWNER;
        if let Some(v) = settings.get("rumble.big").and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite() && *v >= 0.0) {
            t.big = v;
        }
        if let Some(v) = settings.get("rumble.small").and_then(|v| v.parse().ok()) {
            t.small = v;
        }
        if let Some(v) = settings.get("rumble.thump").and_then(|v| v.parse().ok()) {
            t.thump = v;
        }
        Some(t)
    }

    /// How hard the controller plays `m`.
    pub fn strengths(self, m: Motors) -> Strengths {
        let large = (f32::from(m.large) * self.big).round().min(255.0);
        let large = if m.small { large.max(f32::from(self.thump)) } else { large };
        let small = if m.small { f32::from(self.small) } else { 0.0 };
        Strengths { large: large / 255.0, small: small / 255.0 }
    }
}

impl Default for RumbleTuning {
    fn default() -> RumbleTuning {
        RumbleTuning::OWNER
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(large: f32, small: f32) -> Strengths {
        Strengths { large: large / 255.0, small: small / 255.0 }
    }

    /// The owner's tuning, as Version 1 played the same motors.
    #[test]
    fn the_owners_tuning() {
        let t = RumbleTuning::default();
        assert_eq!(t, RumbleTuning { big: 4.5, small: 10, thump: 40 });
        // Still motors: still.
        assert_eq!(t.strengths(Motors::default()), Strengths::STILL);
        // The large motor four and a half times as hard, held at full.
        assert_eq!(t.strengths(Motors { small: false, large: 10 }), s(45.0, 0.0));
        assert_eq!(t.strengths(Motors { small: false, large: 56 }), s(252.0, 0.0));
        assert_eq!(t.strengths(Motors { small: false, large: 57 }), s(255.0, 0.0));
        assert_eq!(t.strengths(Motors { small: false, large: 255 }), s(255.0, 0.0));
        // The small motor alone: 10, with the large one thumping at 40.
        assert_eq!(t.strengths(Motors { small: true, large: 0 }), s(40.0, 10.0));
        // Under the small motor the large one keeps the harder of its own and the thump.
        assert_eq!(t.strengths(Motors { small: true, large: 5 }), s(40.0, 10.0));
        assert_eq!(t.strengths(Motors { small: true, large: 20 }), s(90.0, 10.0));
        // One place to rumble: the stronger.
        assert_eq!(t.strengths(Motors { small: true, large: 20 }).one(), 90.0 / 255.0);
    }

    /// Strengths stay 0 to 1 for every motor amount.
    #[test]
    fn strengths_in_range() {
        let t = RumbleTuning { big: 100.0, small: 255, thump: 255 };
        for large in 0..=255u8 {
            for small in [false, true] {
                let st = t.strengths(Motors { small, large });
                assert!((0.0..=1.0).contains(&st.large) && (0.0..=1.0).contains(&st.small));
            }
        }
        // As the game sends it (big 1): the large amount over 255.
        let plain = RumbleTuning { big: 1.0, small: 255, thump: 0 };
        assert_eq!(plain.strengths(Motors { small: true, large: 128 }), s(128.0, 255.0));
    }

    /// The settings file's keys; missing or unreadable ones keep the owner's; `rumble=off` turns it off.
    #[test]
    fn from_the_settings() {
        let dir = std::env::temp_dir().join(format!("rumble-settings-{}", std::process::id()));
        let path = dir.join("settings.txt");
        let mut st = Settings::open(&path);
        assert_eq!(RumbleTuning::from_settings(&st), Some(RumbleTuning::OWNER));
        st.set("rumble.big", "2.5");
        st.set("rumble.small", "30");
        st.set("rumble.thump", "lots");
        assert_eq!(RumbleTuning::from_settings(&st), Some(RumbleTuning { big: 2.5, small: 30, thump: 40 }));
        st.set("rumble.big", "-1");
        st.set("rumble.small", "300");
        assert_eq!(RumbleTuning::from_settings(&st), Some(RumbleTuning { big: 4.5, small: 10, thump: 40 }));
        st.set("rumble", "Off");
        assert_eq!(RumbleTuning::from_settings(&st), None);
        st.set("rumble", "on");
        assert!(RumbleTuning::from_settings(&st).is_some());
    }
}
