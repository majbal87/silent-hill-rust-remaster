// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The fire's look (the owner's, Nov 15), set for the whole game and for each of the game's fires (the owner: "for each
//! scene, maybe I need to control the intensity of the fire"; "HDR has elements set for the entire game, and also we
//! can control it per scene"). A look the owner chose, not the game's rule: at the defaults the fire is drawn as before.
//!
//! - Its flames over what stands in them (Option A; docs/notes/courtyard-splats-fire-bar-lines.md). The game's fire
//!   draws its flakes at their own depth, so a figure standing in the flames hides every flake just behind its surface.
//!   Version 1 sorts each face by its middle's depth (a model's default layer two steps back), so flakes some
//!   centimetres behind the figure are drawn over it and the flame shows stronger, while the figure still shows
//!   through. Here a flake (`Item::flame`) is drawn over whatever stands up to `over_figure` metres in front of it, in
//!   depth only; 0 draws it at its own depth.
//! - Its size: the fire the game hands over, every flake, ember, glint and puff of smoke of it, drawn `size` times as
//!   big round the foot of its column (`scene::Burning::foot`): each one's place `size` times as far from the foot, and
//!   its side `size` times as long. The game's own flakes, as they rise, swirl and burn; only drawn bigger or smaller.
//!   1 draws them where and as big as the game hands them over.
//!
//! The settings (the app's settings file), the whole game's and a fire's own (by the name the game gives it,
//! game::effects::fire::FIRES), a fire's own winning over the whole game's for that fire alone:
//! `fire.over_figure=<cm>` (0 to 50, `OVER_FIGURE_CM` 12.5), `fire.size=<%>` (20 to 300, 100),
//! `fire.<name>.over_figure=<cm>`, `fire.<name>.size=<%>`.

use engine::settings::Settings;

/// The default flames over what stands in them, in centimetres: Option A (32 of the game's 256ths of a metre).
pub const OVER_FIGURE_CM: f32 = 12.5;
/// Its range, in centimetres.
pub const OVER_FIGURE_RANGE_CM: (f32, f32) = (0.0, 50.0);
/// The default size, in percent of the game's: the game's own.
pub const SIZE_PERCENT: f32 = 100.0;
/// Its range, in percent.
pub const SIZE_RANGE_PERCENT: (f32, f32) = (20.0, 300.0);

/// A fire's look as it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FireLook {
    /// How far in front of a flake something may stand and still be drawn under it, in metres.
    pub over_figure: f32,
    /// How big the fire is drawn, 1 the game's own.
    pub size: f32,
}

impl Default for FireLook {
    fn default() -> FireLook {
        FireLook { over_figure: OVER_FIGURE_CM / 100.0, size: SIZE_PERCENT / 100.0 }
    }
}

impl FireLook {
    /// The flakes at their own depth and the game's size, as the game draws them.
    pub const GAME: FireLook = FireLook { over_figure: 0.0, size: 1.0 };

    /// A flake handed over at `place`, `side` long, as this look draws it, its fire's foot at `foot`: farther from the
    /// foot and bigger by the size (the same, exactly, at the game's size).
    pub fn sized(&self, place: [f32; 3], side: [f32; 2], foot: [f32; 3]) -> ([f32; 3], [f32; 2]) {
        if self.size == 1.0 {
            return (place, side);
        }
        let k = self.size;
        (std::array::from_fn(|c| foot[c] + (place[c] - foot[c]) * k), side.map(|s| s * k))
    }
}

/// A fire's own look: each value it sets wins over the whole game's (none: the whole game's).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OwnLook {
    pub over_figure: Option<f32>,
    pub size: Option<f32>,
}

/// The fire's look: the whole game's and each fire's own, by its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Flames {
    pub whole: FireLook,
    pub fires: Vec<(String, OwnLook)>,
}

impl Default for Flames {
    fn default() -> Flames {
        Flames { whole: FireLook::default(), fires: Vec::new() }
    }
}

impl Flames {
    /// Every fire as the game draws it (the renderer's start).
    pub const OWN_DEPTH: Flames = Flames { whole: FireLook::GAME, fires: Vec::new() };

    /// The look fire `name` is drawn with: its own values where it has them, the whole game's for the rest (no name:
    /// the whole game's).
    pub fn of(&self, name: Option<&str>) -> FireLook {
        let own = name.and_then(|n| self.fires.iter().find(|(f, _)| f == n)).map(|(_, o)| *o).unwrap_or_default();
        FireLook { over_figure: own.over_figure.unwrap_or(self.whole.over_figure), size: own.size.unwrap_or(self.whole.size) }
    }

    /// The look as the settings give it; a value not readable keeps the default (and says so).
    pub fn from_settings(settings: &Settings) -> Flames {
        let mut f = Flames::default();
        for (key, text) in settings.under("fire.") {
            let rest = &key["fire.".len()..];
            let (name, what) = match rest.rsplit_once('.') {
                Some((name, what)) => (Some(name), what),
                None => (None, rest),
            };
            let (over_figure, size) = match what {
                "over_figure" => (centimetres(key, text), None),
                "size" => (None, percent(key, text)),
                _ => {
                    eprintln!("[settings] {key}: not a setting of the fire (over_figure, size)");
                    continue;
                }
            };
            match name {
                None => {
                    f.whole.over_figure = over_figure.unwrap_or(f.whole.over_figure);
                    f.whole.size = size.unwrap_or(f.whole.size);
                }
                Some(name) => {
                    let at = match f.fires.iter().position(|(n, _)| n == name) {
                        Some(at) => at,
                        None => {
                            f.fires.push((name.to_string(), OwnLook::default()));
                            f.fires.len() - 1
                        }
                    };
                    let own = &mut f.fires[at].1;
                    own.over_figure = over_figure.or(own.over_figure);
                    own.size = size.or(own.size);
                }
            }
        }
        f
    }
}

/// `text` as centimetres held to the range, in metres; None (and said) when it is not a number.
fn centimetres(key: &str, text: &str) -> Option<f32> {
    match text.parse::<f32>() {
        Ok(cm) if cm.is_finite() => Some(cm.clamp(OVER_FIGURE_RANGE_CM.0, OVER_FIGURE_RANGE_CM.1) / 100.0),
        _ => {
            eprintln!("[settings] {key}={text}: centimetres {} to {}: not used", OVER_FIGURE_RANGE_CM.0, OVER_FIGURE_RANGE_CM.1);
            None
        }
    }
}

/// `text` as percent held to the range, as a fraction; None (and said) when it is not a number.
fn percent(key: &str, text: &str) -> Option<f32> {
    match text.trim_end_matches('%').trim().parse::<f32>() {
        Ok(p) if p.is_finite() => Some(p.clamp(SIZE_RANGE_PERCENT.0, SIZE_RANGE_PERCENT.1) / 100.0),
        _ => {
            eprintln!("[settings] {key}={text}: percent {} to {}: not used", SIZE_RANGE_PERCENT.0, SIZE_RANGE_PERCENT.1);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Flames {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!("flames-{}-{}.txt", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::write(&path, text).unwrap();
        let f = Flames::from_settings(&Settings::open(&path));
        let _ = std::fs::remove_file(&path);
        f
    }

    #[test]
    fn settings_and_their_default() {
        let none = Flames::from_settings(&Settings::default());
        assert_eq!(none.of(None), FireLook { over_figure: 0.125, size: 1.0 });
        assert_eq!(none.of(Some("courtyard")), none.whole, "no fire's own: the whole game's");
        for (text, metres) in [("0", 0.0), ("19", 0.19), ("80", 0.5), ("-3", 0.0), ("x", 0.125)] {
            assert!((read(&format!("fire.over_figure={text}\n")).whole.over_figure - metres).abs() < 1e-6, "{text}");
        }
        for (text, size) in [("100", 1.0), ("150", 1.5), ("60%", 0.6), ("5", 0.2), ("900", 3.0), ("big", 1.0)] {
            assert!((read(&format!("fire.size={text}\n")).whole.size - size).abs() < 1e-6, "{text}");
        }
    }

    /// A fire's own value wins over the whole game's for that fire alone; a value it does not set is the whole game's;
    /// the other fires keep the whole game's.
    #[test]
    fn a_fires_own_value_wins_for_that_fire_alone() {
        let f = read("fire.size=150\nfire.over_figure=20\nfire.basement.size=60\nfire.shop.over_figure=0\n");
        assert_eq!(f.of(None), FireLook { over_figure: 0.2, size: 1.5 });
        assert_eq!(f.of(Some("basement")), FireLook { over_figure: 0.2, size: 0.6 });
        assert_eq!(f.of(Some("shop")), FireLook { over_figure: 0.0, size: 1.5 });
        assert_eq!(f.of(Some("courtyard")), FireLook { over_figure: 0.2, size: 1.5 });
        // Its own size alone, the whole game at its defaults: the rest of that fire and every other fire as before.
        let f = read("fire.courtyard.size=200\n");
        assert_eq!(f.of(Some("courtyard")), FireLook { over_figure: 0.125, size: 2.0 });
        assert_eq!(f.of(Some("basement")), FireLook::default());
    }

    /// At the game's size a flake is where and as big as handed over, exactly; bigger, it stands farther from the foot.
    #[test]
    fn the_size_grows_the_fire_round_its_foot() {
        let place = [1.3, -0.7, 2.9];
        let foot = [1.0, 0.0, 2.0];
        assert_eq!(FireLook::default().sized(place, [0.2, 0.2], foot), (place, [0.2, 0.2]));
        let (p, s) = FireLook { size: 2.0, ..FireLook::default() }.sized(place, [0.2, 0.2], foot);
        assert!((p[0] - 1.6).abs() < 1e-6 && (p[1] + 1.4).abs() < 1e-6 && (p[2] - 3.8).abs() < 1e-6);
        assert_eq!(s, [0.4, 0.4]);
    }
}
