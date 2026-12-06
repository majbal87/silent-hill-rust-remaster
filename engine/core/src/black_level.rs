// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Black Level's settings, Version 1's (the owner's word, Nov 15; docs/notes/black-level.md): on or off, COLOR for each
//! Brightness Level, Black Level in Lit Places and its amount. One value, read from the app's settings file, changed by
//! the game's Brightness screen (its rows BLACK LEVEL, LIT PLACES and COLOR) and drawn by the renderer
//! (gpu::black_level). The settings file's keys, the same SH Studio's Black Level page writes:
//! `black_level=on|off` (on), `black_level.colour.<level>=<%>`, `black_level.lit_places=on|off` (on),
//! `black_level.lit_places.amount=<0-24>` (`LIT_AMOUNT`).
//!
//! COLOR is Version 1's rule (its frontend `Shared::colours`, `base_colour`, `set_colour`; hdr-app.md decision 7): a
//! level's key is written only for a level the player changed, and every key in the file is such a level (the table's
//! value too). A level he never changed takes its base: 37 % while HDR is in use, else the table
//! (`COLOUR_BY_LEVEL`). Set back to its base, a level is unchanged again (its key taken out), so a later change of the
//! base reaches it; Default makes every level unchanged.

use crate::settings::Settings;

/// COLOR by Brightness Level (0-7), in %: Version 1's table (the owner's pick, the colours as rich at every level).
pub const COLOUR_BY_LEVEL: [i16; 8] = [20, 37, 43, 50, 49, 52, 57, 63];
/// The COLOR of a level the player never changed while HDR is in use (Version 1's `HDR_COLOUR`).
pub const HDR_COLOUR: i16 = 37;
/// COLOR's range: below 0 greyer than the game, 0 the game's own colours.
pub const COLOUR_RANGE: (i16, i16) = (-50, 100);
/// The grey taken away in a lit place, a byte as the screen shows it, and its range.
pub const LIT_AMOUNT: u8 = 6;
pub const LIT_AMOUNT_MAX: u8 = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlackLevel {
    pub on: bool,
    /// COLOR of each Brightness Level the player changed, in % (none: never changed, its base: `colour`).
    pub colours: [Option<i16>; 8],
    /// Black Level in Lit Places, and the grey it takes away.
    pub lit_places: bool,
    pub lit_amount: u8,
}

impl Default for BlackLevel {
    fn default() -> BlackLevel {
        BlackLevel { on: true, colours: [None; 8], lit_places: true, lit_amount: LIT_AMOUNT }
    }
}

/// A level's COLOR when the player never changed it: 37 % while HDR is in use (`hdr`), else the table's.
pub fn base_colour(level: u8, hdr: bool) -> i16 {
    if hdr { HDR_COLOUR } else { COLOUR_BY_LEVEL[level.min(7) as usize] }
}

impl BlackLevel {
    /// Off: the picture exactly as the game draws it.
    pub const OFF: BlackLevel = BlackLevel { on: false, colours: [None; 8], lit_places: true, lit_amount: LIT_AMOUNT };

    /// Level `level`'s COLOR, with HDR in use or not (`hdr`): the player's, else its base.
    pub fn colour(&self, level: u8, hdr: bool) -> i16 {
        self.colours[level.min(7) as usize].unwrap_or_else(|| base_colour(level, hdr))
    }

    /// Level `level`'s COLOR set to `value` (held to the range); its base (with HDR in use or not) makes it unchanged.
    pub fn set_colour(&mut self, level: u8, value: i16, hdr: bool) {
        let v = value.clamp(COLOUR_RANGE.0, COLOUR_RANGE.1);
        self.colours[level.min(7) as usize] = (v != base_colour(level, hdr)).then_some(v);
    }

    /// Black Level as the settings give it; a key missing or not readable keeps its default (and says so). Each COLOR
    /// key is a level the player changed.
    pub fn from_settings(settings: &Settings) -> BlackLevel {
        let mut b = BlackLevel::default();
        let on_off = |key: &str, default: bool| match settings.get(key) {
            None => default,
            Some("on") => true,
            Some("off") => false,
            Some(text) => {
                eprintln!("[settings] {key}={text}: on or off: {} kept", if default { "on" } else { "off" });
                default
            }
        };
        let number = |key: &str, (low, high): (i32, i32)| -> Option<i32> {
            let text = settings.get(key)?;
            match text.parse::<i32>() {
                Ok(v) => Some(v.clamp(low, high)),
                Err(_) => {
                    eprintln!("[settings] {key}={text}: a whole number {low} to {high}: the default kept");
                    None
                }
            }
        };
        b.on = on_off("black_level", true);
        b.lit_places = on_off("black_level.lit_places", true);
        if let Some(v) = number("black_level.lit_places.amount", (0, LIT_AMOUNT_MAX as i32)) {
            b.lit_amount = v as u8;
        }
        for (level, colour) in b.colours.iter_mut().enumerate() {
            *colour = number(&format!("black_level.colour.{level}"), (COLOUR_RANGE.0 as i32, COLOUR_RANGE.1 as i32)).map(|v| v as i16);
        }
        b
    }

    /// Every setting as the settings file's keys and values (what `from_settings` reads back): COLOR only for the
    /// levels the player changed.
    pub fn keys(&self) -> Vec<(String, String)> {
        let on = |b: bool| if b { "on" } else { "off" }.to_string();
        let mut keys = vec![("black_level".to_string(), on(self.on))];
        for (level, colour) in self.colours.iter().enumerate() {
            if let Some(c) = colour {
                keys.push((format!("black_level.colour.{level}"), c.to_string()));
            }
        }
        keys.push(("black_level.lit_places".to_string(), on(self.lit_places)));
        keys.push(("black_level.lit_places.amount".to_string(), self.lit_amount.to_string()));
        keys
    }

    /// The keys of the settings that differ from `before`, with their values: what to write into the settings file
    /// when the player has changed `before` into `self`.
    pub fn changed_keys(&self, before: &BlackLevel) -> Vec<(String, String)> {
        let old = before.keys();
        self.keys().into_iter().filter(|(k, v)| !old.iter().any(|(ok, ov)| ok == k && ov == v)).collect()
    }

    /// The keys `before` has that these settings have not (a level made unchanged again): to take out of the file.
    pub fn gone_keys(&self, before: &BlackLevel) -> Vec<String> {
        let now = self.keys();
        before.keys().into_iter().filter(|(k, _)| !now.iter().any(|(nk, _)| nk == k)).map(|(k, _)| k).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_their_defaults() {
        let path = std::env::temp_dir().join(format!("black-level-{}.txt", std::process::id()));
        std::fs::write(&path, "black_level.colour.3=70\nblack_level.colour.5=999\nblack_level.lit_places.amount=x\n").unwrap();
        let b = BlackLevel::from_settings(&Settings::open(&path));
        assert!(b.on && b.lit_places);
        assert_eq!((b.colours[3], b.colours[5], b.colours[0], b.lit_amount), (Some(70), Some(100), None, LIT_AMOUNT));
        assert_eq!((b.colour(0, false), b.colour(0, true), b.colour(3, true)), (20, HDR_COLOUR, 70), "an unchanged level: its base");
        std::fs::write(&path, "black_level=off\nblack_level.lit_places=off\nblack_level.lit_places.amount=10\n").unwrap();
        let b = BlackLevel::from_settings(&Settings::open(&path));
        assert!(!b.on && !b.lit_places);
        assert_eq!(b.lit_amount, 10);
        let _ = std::fs::remove_file(&path);
        assert_eq!(BlackLevel::from_settings(&Settings::default()), BlackLevel::default());
    }

    /// The keys written read back as the same settings; only what changed is written.
    #[test]
    fn keys_read_back() {
        let path = std::env::temp_dir().join(format!("black-level-keys-{}.txt", std::process::id()));
        let mut b = BlackLevel { on: false, lit_places: false, lit_amount: 9, ..BlackLevel::default() };
        b.set_colour(2, -50, false);
        let text: String = b.keys().iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        std::fs::write(&path, text).unwrap();
        assert_eq!(BlackLevel::from_settings(&Settings::open(&path)), b);
        let _ = std::fs::remove_file(&path);
        let changed = b.changed_keys(&BlackLevel::default());
        let names: Vec<&str> = changed.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["black_level", "black_level.colour.2", "black_level.lit_places", "black_level.lit_places.amount"]);
        assert!(b.changed_keys(&b).is_empty());
        // Back to its base, a level is unchanged: its key goes.
        let mut again = b;
        again.set_colour(2, 43, false);
        assert_eq!((again.colours[2], again.gone_keys(&b)), (None, vec!["black_level.colour.2".to_string()]));
        again.set_colour(3, HDR_COLOUR, true);
        assert_eq!(again.colours[3], None, "37 % with HDR in use is the base");
        again.set_colour(3, HDR_COLOUR, false);
        assert_eq!(again.colours[3], Some(HDR_COLOUR), "without HDR it is a change of level 3");
    }
}
