// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The weather the rules keep (the particles' weather, maps/particles.rs's change_weather in V1 and V2): what the map
//! and its code asked for, whether the last change has settled, the weather word now and the one it eases to, snow and
//! rain on or off, how much rain has fallen, the rain's level and the snow's kind, the snow's lift from the wind. The
//! particles' frame (effects/particles.rs) eases it and reads it.

/// The weather. `setting_word`: the light mode's shading bits (4, 8, 12) and the weather's kind (low 4 bits: the rain
/// level times 4 plus the snow kind); `now` and `target`: the rain level and the snow kind in their top 4 bits, then the
/// two particle kinds' spawn codes (6 bits each).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Weather {
    /// The snow setting the map's code asked for, and the one the particles run (0 none, 1-4 snow kinds, 5-8 rain).
    pub map_setting: i8,
    pub setting: i8,
    /// The last change has settled: a new one may start.
    pub settled: bool,
    pub setting_word: u16,
    pub now: u16,
    pub target: u16,
    pub snowing: bool,
    pub raining: bool,
    /// How much rain has fallen (the rain particles out, summed).
    pub rain_fallen: i32,
    /// 0 none, 1 snow, 2 rain.
    pub rain_level: i32,
    /// The snow's kind (0-3; 0 and 2 light, 1 and 3 full; 2 and 3 windy: particles.rs `update_particles`).
    pub snow_kind: i32,
    /// How much the wind lifts the light snow.
    pub lift: i32,
}

impl Weather {
    /// The weather's values a map's file holds, as a new map's file takes over: the weather word's halves, snow and
    /// rain on, the rain fallen, the rain's level and the snow's kind and the wind's lift all at their start, 0 (each
    /// place's file carries its own copy, read in afresh with the place); the settings asked for and whether a change
    /// may start are the game's for the whole session and stay.
    pub fn take_new_map(&mut self) {
        let (map_setting, setting, settled) = (self.map_setting, self.setting, self.settled);
        *self = Weather { map_setting, setting, settled, ..Weather::default() };
    }

    /// Starts a change of weather to `setting` (0 none, 1-4 snow kinds, 5-8 rain kinds) once the last change has
    /// settled; returns whether it started. The rain fallen restarts only on a map with rain (`has_rain`), the wind's
    /// lift is set only on a map with particles (`has_particles`). Snow or rain turned on here; off only when the change
    /// settles.
    pub fn change(&mut self, setting: i32, has_rain: bool, has_particles: bool) -> bool {
        if !self.settled {
            return false;
        }
        self.map_setting = setting as i8;
        self.setting = setting as i8;
        self.rain_level = if setting == 0 {
            0
        } else if setting < 5 {
            1
        } else {
            2
        };
        if self.rain_level != 0 {
            self.snow_kind = (setting.wrapping_sub(1) as u32 % 4) as i32;
        }
        match self.rain_level {
            1 => self.snowing = true,
            2 => {
                self.raining = true;
                if has_rain {
                    self.rain_fallen = 0;
                }
            }
            _ => {}
        }
        // The new kind in the top 4 bits; the old spawn codes moved a kind down (3 bits each) and the new kind's code
        // added at its place.
        self.target &= 0xFFF;
        let top = ((self.rain_level as u16 as i32).wrapping_mul(4).wrapping_add(self.snow_kind) << 12) as u16;
        let codes = self.target as i32 | top as i32;
        self.target = ((self.target as i32 | top as i32) & 0xF000) as u16;
        let codes = codes.wrapping_mul(8) & 0xE38;
        if self.rain_level != 0 {
            let code = (self.snow_kind + 4) << 12 >> (self.rain_level * 6);
            self.target = self.target.wrapping_add(codes.wrapping_add(code) as u16);
        } else {
            self.target = self.target.wrapping_add(codes as u16);
        }
        if self.target != self.now {
            self.settled = false;
        }
        if has_particles {
            self.lift = if self.snow_kind == 0 || self.snow_kind == 2 { 2 } else { 0 };
        }
        self.setting_word = ((self.setting_word as i32 & !0xF).wrapping_add(self.target as i32 >> 12)) as u16;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new map's file: its own weather values at their start, the session's settings kept (light snow's lift from
    /// the last map gone).
    #[test]
    fn new_map_starts_its_own_values() {
        let mut w = Weather { settled: true, ..Weather::default() };
        assert!(w.change(1, false, true));
        w.rain_fallen = 500;
        w.take_new_map();
        assert_eq!(w, Weather { map_setting: 1, setting: 1, settled: false, ..Weather::default() });
    }

    /// Not settled: nothing changes.
    #[test]
    fn waits_until_settled() {
        let mut w = Weather { map_setting: 1, ..Weather::default() };
        assert!(!w.change(6, true, true));
        assert_eq!(w, Weather { map_setting: 1, ..Weather::default() });
    }

    /// Full rain (6) from nothing: level 2, kind 1, raining with none fallen yet; the target 0x9005 (kind 9 on top,
    /// the rain's code 5 in the low 6 bits), so not settled; no lift (a full kind); the word's kind 9.
    #[test]
    fn to_full_rain() {
        let mut w = Weather { settled: true, rain_fallen: 500, setting_word: 0x1110, ..Weather::default() };
        assert!(w.change(6, true, true));
        assert_eq!((w.map_setting, w.setting, w.rain_level, w.snow_kind), (6, 6, 2, 1));
        assert_eq!((w.raining, w.snowing, w.rain_fallen), (true, false, 0));
        assert_eq!((w.target, w.settled, w.lift, w.setting_word), (0x9005, false, 0, 0x1119));
        // On a map without rain the rain fallen stays.
        let mut w = Weather { settled: true, rain_fallen: 500, ..Weather::default() };
        w.change(6, false, false);
        assert_eq!((w.rain_fallen, w.lift), (500, 0));
    }

    /// Then light snow (1): the rain's code moves down a kind (5 << 3 = 0x28), the snow's code 4 at its place
    /// (4 << 6 = 0x100), kind 4 on top: 0x4128; plain snow lifts by 2; raining stays on until the change settles.
    #[test]
    fn rain_to_light_snow() {
        let mut w = Weather { settled: true, target: 0x9005, now: 0x9005, raining: true, rain_level: 2, snow_kind: 1, ..Weather::default() };
        assert!(w.change(1, true, true));
        assert_eq!((w.rain_level, w.snow_kind, w.snowing, w.raining), (1, 0, true, true));
        assert_eq!((w.target, w.settled, w.lift, w.setting_word), (0x4128, false, 2, 4));
    }

    /// To none (0): the kind and level 0, the old codes moved down; the snow's kind kept as it was.
    #[test]
    fn to_none() {
        let mut w = Weather { settled: true, target: 0x4128, now: 0x4128, snow_kind: 2, ..Weather::default() };
        assert!(w.change(0, true, true));
        // (0x4128 & 0xFFF) | (2 << 12) = 0x2128; x 8 = 0x10940, & 0xE38 = 0x800 (the snow's code 4 moved down a
        // kind, the rain's gone); no new code.
        assert_eq!((w.rain_level, w.snow_kind, w.target), (0, 2, 0x2800));
        assert_eq!(w.lift, 2);
    }
}
