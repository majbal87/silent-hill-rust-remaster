// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! HDR's settings: light brighter than white on a screen that can show it (the owner, Nov 15), Version 1's HDR whole
//! (the owner, Nov 20: "they have to be exactly the same as the original HDR"; docs/notes/hdr.md). Every value is a key
//! of the app's settings file, which the game reads at its start (and again when SH Studio saves it) and SH Studio's
//! HDR page writes:
//!
//! - `hdr=off|dark|lit`: HDR off, or on with the profile mastered for a dark or a lit room (the Brightness screen's HDR
//!   row; missing: off, as Version 1; `on`, Version 1's word before its two profiles: dark).
//! - `hdr_peak=<number>`: HDR PEAK, 240 to 4000 (missing: 1600; a number past the range: its nearest end; any number
//!   within it is kept as written). The
//!   stored number is against the screen's own level, whatever screen the game is on: 1600 (the default) is "this
//!   screen's own level" on every screen, 800 half of it, 3200 twice (the lead's rule, Dec 4, after the owner's "a
//!   solution that will work everywhere, from the Mac Pro to the Mac Air"). At the level the picture takes the whole
//!   room above white the screen gives now, a lower step its share of the room above white (`Hdr::headroom`): lower,
//!   the light above white lowers step by step and never goes while the screen has room. Past the level it asks more
//!   than the screen shows (the room times HDR PEAK / 1600): brighter, the brightest cut off by the screen, the
//!   player's choice (the owner, Dec 2). On the owner's MacBook Pro (most room 16) 1600 and every number
//!   above draw the picture they drew before this rule, to the last bit.
//!   What the row SHOWS (`shown_peak`, `stepped_peak`) is the stored number's share of the screen's own level in per
//!   cent, on every screen alike: "100 %" at 1600, in steps of 5 % (80 as stored) from 15 % to 250 % (240 to 4000).
//!   No nits anywhere on the row: macOS tells a game a screen's room above white only as a ratio, never in nits (the
//!   owner, on his 500-nit MacBook Air: "it doesn't go to that crazy nit level"; the lead's decision, Dec 4: one style
//!   on every screen). A stored number off the steps (500 or 700 saved before: 31 %, 44 %) shows as the nearest whole
//!   per cent and moves onto the steps only when the player moves the row. A label: it never feeds the picture.
//! - HDR is in use only with Black Level on, on a screen with room above white (`Hdr::in_use`, Version 1's rule).
//! - Each profile's look, `hdr.<profile>.<element>=<values>` (`<profile>`: `dark` or `lit`). Every value but
//!   `game_light`'s may start with `off`: the element switched off, its values kept (Version 1's rows' On).
//!   - `game_light=on|off`: the light the game's own drawing puts past white (its colours times its light, its added
//!     layers) shown above white.
//!   - `glow.<kind>=<Glow>` (0 to 8): a light the game draws as its own layer (`KINDS`: the flashlight's beam and
//!     flare, a fire, gunfire, the map's smoke and steam puffs...) shows its own light 1 + Glow times.
//!   - `bright_surfaces=<Boost>` (0 to 8, 0 off): a world surface's own bright light lifted (white becomes 1 + Boost
//!     times white), from a knee at 30 % of white's light.
//!   - `lit.<source>=<Strength> <Reach> <Softness>` (0 to 8, 0 to 100 %, 0 to 100 %): the light the frame's light
//!     source puts on walls, floor and characters (`SOURCES`) 1 + Strength times, where it reaches.
//!   - `text_in_play=<Lift> <Start>`: the game's text over the 3D world, its bright part lifted (white becomes 1 +
//!     Lift; Start, % of white's light, where the lift begins).
//!   - `lift.<kind>.picture=<Lift> <Start>`, `lift.<kind>.text=<Lift> <Start>`: each kind of 2D screen's picture and
//!     its text (`SCREENS`: menus, close-ups, the item screen, the paper map, movies, logos and tips).
//!   - A level or a place of its own: `hdr.<profile>.<level>.<element>=<values>` (a level of `LEVELS`: `resort`) and
//!     `hdr.<profile>.<place>.<element>=<values>` (the place by the game's name of its map, `map6_s04`): the place takes
//!     its own values, else its level's, else the general ones; for every element but the 2D screens' lifts.
//!   - One 2D screen of its own: `hdr.<profile>.screen.<name>.picture=<Lift> <Start>` and `.text=` (`<name>` as the
//!     game names the screen, draw2d `Canvas::screen_name`: `title`, `load`, `save`, `options`,
//!     `options-screen-position`, `options-controller`, `options-extra`, `items`, `results`, `warning`, `konami`,
//!     `kcet`, `memory-card`, `auto-load`, `game-over`, `credits`, or the picture's or movie's own name: a close-up
//!     `CLOCK`, a paper map `MP_1F`, a movie `C1`): that screen's own lift, else its kind's.
//!
//! **A screen with less room than the looks were made for** (the owner's MacBook Air, Dec 4: "the HDR is overblown").
//! Every strength above (Glow, Boost, Strength, Lift: "white becomes 1 + value") is a multiplier of light the owner
//! tuned on a screen whose most room above white is 16 (HDR PEAK's default over SDR's white, `made_for`). On a screen
//! whose most room is less, the same multipliers lift a lit wall far past what the screen shows, and the fit presses all
//! of it flat under the screen's ceiling. So each strength is scaled in stops to the room it is sized for (`target_room`):
//! T = 1 + (the screen's most room - 1) x HDR PEAK / 1600, at most 16: the screen's own most room at the level, less
//! under it (HDR PEAK lowered dims the picture and keeps its detail: the lifts and the ceiling lower together), more
//! above it. 1 + value becomes (1 + value) to the power ln(T) / ln(16) (`strengths_power`, `ProfileLook::for_screen`):
//! a strength that took a share of his screen's stops takes the same share of T's. Only where the values are handed to
//! the renderer: the settings' keys and values, the menu and SH Studio keep his numbers. Where T is 16 or more the power
//! is exactly 1 and nothing is touched (his MacBook Pro at 1600 and every step above: the same picture to the last
//! bit; a brighter screen shows his looks as he made them: stronger looks than his were never tuned). None stays
//! none and some never becomes none (`to_power`), so the picture's programs are the same ones on every screen.
//!
//! The defaults (`DEFAULTS`, both profiles alike) are the owner's tuning in SH Studio's HDR Viewer (his dark-room.json
//! and lit-room.json, the same, saved Oct 28), every value carried over: his rooms by their maps, his level, and his
//! 2D screens by the game's name of each (his close-ups, named by Version 1 by a hash of their picture, are the pictures
//! whose texels give that hash).

use crate::draw2d::Shows;
use crate::settings::Settings;

/// HDR PEAK's default (the screen's own level, on every screen: the row's 100 %), range and step as stored (15 % to
/// 250 % of the default, 5 % a step: `shown_peak`, `stepped_peak`), and SDR's white in nits (the looks were made for
/// the default over it: `made_for`). Until Dec 4 the row showed the stored number as nits, 400 to 4000 in steps of 100.
pub const PEAK_DEFAULT: u16 = 1600;
pub const PEAK_RANGE: (u16, u16) = (240, 4000);
pub const PEAK_STEP: u16 = 80;
pub const WHITE_NITS: f32 = 100.0;

/// The profiles: off, or the look mastered for a dark room or a lit room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Profile {
    #[default]
    Off,
    DarkRoom,
    LitRoom,
}

impl Profile {
    /// The settings' word for it.
    pub fn word(self) -> &'static str {
        match self {
            Profile::Off => "off",
            Profile::DarkRoom => "dark",
            Profile::LitRoom => "lit",
        }
    }

    /// The Brightness screen's next (`step` 1) or previous (-1) one, round.
    pub fn stepped(self, step: i32) -> Profile {
        let all = [Profile::Off, Profile::DarkRoom, Profile::LitRoom];
        let at = all.iter().position(|&p| p == self).unwrap_or(0) as i32;
        all[(at + step).rem_euclid(3) as usize]
    }
}

/// The player's HDR: the profile and HDR PEAK (the Brightness screen's rows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hdr {
    pub profile: Profile,
    pub peak: u16,
}

impl Default for Hdr {
    /// HDR Off, HDR PEAK 1600 (Version 1's, and its Brightness screen's Default).
    fn default() -> Hdr {
        Hdr { profile: Profile::Off, peak: PEAK_DEFAULT }
    }
}

impl Hdr {
    /// HDR as the settings give it; a value not understood keeps the default (and says so).
    pub fn from_settings(settings: &Settings) -> Hdr {
        let mut h = Hdr::default();
        match settings.get("hdr") {
            None => {}
            Some("off") => h.profile = Profile::Off,
            Some("dark" | "on") => h.profile = Profile::DarkRoom,
            Some("lit") => h.profile = Profile::LitRoom,
            Some(t) => eprintln!("[settings] hdr={t}: off, dark or lit: off kept"),
        }
        if let Some(t) = settings.get("hdr_peak") {
            match t.parse::<u32>() {
                Ok(v) => h.peak = Hdr::peak_of(v),
                Err(_) => eprintln!("[settings] hdr_peak={t}: a number, {} to {}: {PEAK_DEFAULT} kept", PEAK_RANGE.0, PEAK_RANGE.1),
            }
        }
        h
    }

    /// HDR PEAK of the number `stored`: itself within the range, else the range's nearest end (until Dec 4 the
    /// nearest step of 100, Version 1's `set_hdr_peak`: a number saved before the row's steps were 5 % is kept as it
    /// is until the player moves the row, `stepped_peak`).
    pub fn peak_of(stored: u32) -> u16 {
        stored.clamp(PEAK_RANGE.0 as u32, PEAK_RANGE.1 as u32) as u16
    }

    /// HDR is in use (Version 1's rule): HDR on and Black Level on (`black_level`); a screen with room above white is
    /// the window's say. Otherwise the picture is today's.
    pub fn in_use(&self, black_level: bool) -> bool {
        self.profile != Profile::Off && black_level
    }

    /// The settings file's keys and values (what `from_settings` reads back).
    pub fn keys(&self) -> Vec<(String, String)> {
        vec![("hdr".into(), self.profile.word().into()), ("hdr_peak".into(), self.peak.to_string())]
    }

    /// The keys that differ from `before`, with their values.
    pub fn changed_keys(&self, before: &Hdr) -> Vec<(String, String)> {
        self.keys().into_iter().zip(before.keys()).filter(|(n, o)| n.1 != o.1).map(|(n, _)| n).collect()
    }

    /// The room above white the picture takes on a screen whose room above white is `now` (how many times white it
    /// shows now; 1: none). HDR PEAK's default (1600) stands for the screen's own level on every screen (`screen`, the
    /// constant; `_most`, the most room the screen can reach, is not asked: until Dec 4 a screen whose most room is
    /// past 16 had 100 x most here and took 1600's share of its room at the default; now it takes its whole room. For
    /// every most room of 16 or less this is what it was, to the last bit). HDR PEAK untouched takes the screen's room
    /// and no more, on every screen (a player who never moved the row is never past the screen). HDR PEAK below the
    /// level takes its share of the room above white now, 1 + (now - 1) x HDR PEAK / 1600: every step keeps light
    /// above white while the screen has room. At the level it takes the whole room. Past it, the room times HDR PEAK /
    /// 1600: brighter, the brightest cut off by the screen (the owner's word, Dec 2: the player may push past the
    /// screen; the screen's own say never caps the hand).
    pub fn headroom(&self, now: f32, _most: f32) -> f32 {
        if self.profile == Profile::Off || now <= 1.0 {
            return 1.0;
        }
        let screen = PEAK_DEFAULT as f32;
        let peak = self.peak as f32;
        if peak > screen {
            return now * peak / screen;
        }
        // (Written so that at the level it is now x screen / screen: the room before, to the last bit.)
        (now * peak + (screen - peak)) / screen
    }
}

/// The kinds of light the game draws as their own layer, by their settings name (`glow.<name>`), in this order. `smoke`:
/// the map's smoke and steam puffs (the cure's cloud, the parasite's, the melting hand's: the blood picture's smoke row,
/// added), which Version 1's HDR left with the surface behind them; a kind of their own so the owner can give them light
/// of their own (his word, Nov 28: "I want the smoke a little bit stronger"). The gun's smoke stays with the surface
/// behind it: as a light layer it is drawn otherwise under HDR at Glow 0 too (docs/notes/smoke-hdr.md).
pub const KINDS: [&str; 21] = [
    "flashlight",
    "fire",
    "gunfire",
    "lighter",
    "hyper-blaster",
    "tv-room-flashlight",
    "tv-screens",
    "tv-light",
    "boiler-glow",
    "boiler-lamps",
    "flauros",
    "carousel",
    "lighthouse-floor",
    "resort-floor",
    "ufo-light",
    "lock",
    "sewer-key",
    "nowhere-glow",
    "boss-sparks",
    "boss-halo",
    "smoke",
];

/// The sources of the world's light a frame can have, by their settings name (`lit.<name>`).
pub const SOURCES: [&str; 6] = ["flashlight", "lighter", "place", "gunfire-flash", "daylight", "tv-room-flashlight"];

/// The kinds of 2D screen, by their settings name (`lift.<name>`).
pub const SCREENS: [&str; 6] = ["menu", "close-up", "item", "map", "movie", "logo"];

/// One source's lit area: Strength (0 to 8; 0 off), Reach and Softness (%).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lit {
    pub strength: f32,
    pub reach: f32,
    pub softness: f32,
}

/// A lift of a picture's bright part: Lift (0 to 2; 0 off) and Start (% of white's light, 0 to 95).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lift {
    pub lift: f32,
    pub start: f32,
}

/// One profile's look at one place.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub game_light: bool,
    pub glow: [f32; KINDS.len()],
    pub bright_surfaces: f32,
    pub lit: [Lit; SOURCES.len()],
    pub text_in_play: Lift,
    /// Per kind of 2D screen (`SCREENS`): its picture's lift and its text's.
    pub lift: [[Lift; 2]; SCREENS.len()],
}

/// The look's starting values (before `DEFAULTS`): every light as the game draws it, nothing lifted.
fn zero() -> Look {
    Look {
        game_light: false,
        glow: [0.0; KINDS.len()],
        bright_surfaces: 0.0,
        lit: [Lit { strength: 0.0, reach: 75.0, softness: 50.0 }; SOURCES.len()],
        text_in_play: Lift { lift: 0.0, start: 50.0 },
        lift: [[Lift { lift: 0.0, start: 50.0 }; 2]; SCREENS.len()],
    }
}

/// The game's levels (Version 1's HDR Viewer's, its levels.txt: an area as the game has it, the other world's version
/// its own level) and the places under each, by the game's names of their maps.
pub const LEVELS: [(&str, &[&str]); 14] = [
    ("opening", &["map0_s00"]),
    ("old-town", &["map0_s01", "map0_s02", "map2_s00", "map2_s01"]),
    ("school", &["map1_s00", "map1_s01", "map1_s06"]),
    ("school-other", &["map1_s02", "map1_s03", "map1_s05"]),
    ("central-town", &["map2_s02", "map2_s04", "map4_s01"]),
    ("hospital", &["map3_s00", "map3_s01", "map3_s06"]),
    ("hospital-other", &["map3_s02", "map3_s03", "map3_s04", "map3_s05", "map4_s04"]),
    ("town-other", &["map4_s02", "map4_s03", "map4_s05"]),
    ("sewer", &["map5_s00"]),
    ("resort", &["map5_s01", "map5_s02", "map5_s03"]),
    ("resort-other", &["map6_s00", "map6_s01", "map6_s02"]),
    ("sewer-other", &["map6_s03"]),
    ("park", &["map6_s04"]),
    ("nowhere", &["map7_s00", "map7_s01", "map7_s02", "map7_s03"]),
];

/// The level of the place `place` (none: a place in no level).
pub fn level_of(place: &str) -> Option<&'static str> {
    LEVELS.iter().find(|(_, places)| places.contains(&place)).map(|(level, _)| *level)
}

/// The defaults of both profiles, as settings keys after `hdr.<profile>.` (see the module's notes): the owner's
/// dark-room.json and lit-room.json of Oct 28 (SH Studio's hdr folder), every value.
pub const DEFAULTS: &[(&str, &str)] = &[
    ("game_light", "on"),
    ("glow.flashlight", "3"),
    ("glow.fire", "4"),
    ("glow.gunfire", "6.5"),
    ("glow.lighter", "5.5"),
    ("glow.hyper-blaster", "8"),
    ("glow.tv-room-flashlight", "2.5"),
    ("glow.tv-screens", "5"),
    ("glow.tv-light", "2.5"),
    ("glow.boiler-glow", "5.5"),
    ("glow.boiler-lamps", "6"),
    ("glow.flauros", "2"),
    ("glow.carousel", "4.5"),
    ("glow.lighthouse-floor", "1"),
    ("glow.resort-floor", "2.5"),
    ("glow.ufo-light", "1"),
    ("glow.lock", "1"),
    ("glow.sewer-key", "2.5"),
    ("glow.nowhere-glow", "1.5"),
    ("glow.boss-sparks", "3.5"),
    ("glow.boss-halo", "1"),
    // The map's smoke and steam: his pick in SH Studio, Nov 28 (hdr.dark.glow.smoke=4.8, set in the Dark Room), both
    // rooms alike as every default here.
    ("glow.smoke", "4.8"),
    ("bright_surfaces", "4"),
    ("lit.flashlight", "3.5 75 70"),
    ("lit.lighter", "5 60 70"),
    ("lit.place", "2 60 100"),
    ("lit.gunfire-flash", "4.5 75 75"),
    ("lit.daylight", "1.5 75 50"),
    ("lit.tv-room-flashlight", "1.5 60 35"),
    ("text_in_play", "0.6 50"),
    // The menus and close-ups share one value in Version 1 (its 2D screens'), each kind's own here.
    ("lift.menu.picture", "2 0"),
    ("lift.menu.text", "0.7 50"),
    ("lift.close-up.picture", "2 0"),
    ("lift.close-up.text", "0.7 50"),
    ("lift.item.picture", "0 50"),
    ("lift.item.text", "0 50"),
    ("lift.map.picture", "0 50"),
    ("lift.map.text", "0 50"),
    ("lift.movie.picture", "1 50"),
    ("lift.movie.text", "0 50"),
    ("lift.logo.picture", "0 50"),
    ("lift.logo.text", "0 50"),
    // His level: the resort area at night.
    ("resort.lit.place", "4.5 75 100"),
    // His rooms: the antique shop, the other world's streets and the room of TV screens, the lighthouse, the sewer to
    // the park, the park, the last room.
    ("map4_s01.lit.place", "3 55 100"),
    ("map4_s02.lit.flashlight", "2.75 45 55"),
    ("map4_s02.lit.tv-room-flashlight", "2.75 45 55"),
    ("map4_s03.lit.tv-room-flashlight", "1.5 20 35"),
    ("map6_s02.lit.place", "1.75 55 100"),
    ("map6_s03.lit.flashlight", "1.5 60 65"),
    ("map6_s03.lit.tv-room-flashlight", "1.5 60 65"),
    ("map6_s04.bright_surfaces", "off 0"),
    ("map6_s04.lit.flashlight", "1.5 100 65"),
    ("map6_s04.lit.place", "4 75 50"),
    ("map6_s04.lit.tv-room-flashlight", "1.25 60 65"),
    ("map7_s03.glow.boss-halo", "off 0.5"),
    ("map7_s03.lit.place", "0.5 70 100"),
    // His 2D screens: the menus, the item screens, and each close-up by its picture (Version 1's name of it after).
    ("screen.items.picture", "0.95 0"),
    ("screen.title.picture", "1 0"),
    ("screen.options.picture", "1.25 0"),
    ("screen.options-controller.picture", "1 0"),
    ("screen.save.picture", "1 0"),
    ("screen.CLOCK.picture", "1.8 0"), // School: the clock tower
    ("screen.PAPER1.picture", "1.2 15"), // School: a note written in blood
    ("screen.USCBOOK.picture", "2 0"), // School: the list of teachers
    ("screen.GOLD1.picture", "2 0"), // School: the Golden Sun's place in the door
    ("screen.GOLD1.text", "off 0.5 50"), // School: the Golden Sun's place in the door
    ("screen.LIBRBOOK.picture", "0.65 0"), // School: a book in the library
    ("screen.LIBRBOOK.text", "off 0.5 50"), // School: a book in the library
    ("screen.SKETCHBK.picture", "2 0"), // Town: the sketchbook's cover
    ("screen.STKENNEL.text", "off 0.7 50"), // Town: the note on the doghouse
    ("screen.DORPANEL.picture", "0.5 0"), // Town at night: a door's keypad
    ("screen.RECEPPIC.picture", "2 0"), // School: a picture of a door
    ("screen.PAPER2.text", "off 0.5 50"), // School: the 12:00 verse over the book
    ("screen.PIANO1.picture", "0.6 0"), // School: blood on the piano's keys
    ("screen.LMONSTER.text", "off 0 50"), // Other school: the first book in the library
    ("screen.PLCSMEMO.text", "off 0.7 50"), // Police station: the memo
    ("screen.PLCSBORD.text", "off 0.7 50"), // Police station: the blackboard
    ("screen.NEWSP1.picture", "2 0"), // Hospital: the newspaper article
    ("screen.SHATVIAL.picture", "2 0"), // Hospital: the smashed vial
    ("screen.PLATECLR.picture", "0.5 0"), // Other hospital: Sky on a sunny day
    ("screen.PLATECLR.text", "0.5 50"), // Other hospital: Sky on a sunny day
    ("screen.DIARYMTL.picture", "0.95 0"), // Motel: the notebook
    ("screen.DIARYMTL.text", "off 0.5 50"), // Motel: the notebook
    ("screen.CLOCKKEY.picture", "0.9 0"), // Nowhere: the old clock
    ("screen.ABUSEDSK.text", "off 0.7 50"), // Nowhere: the carvings
    ("screen.options-extra.picture", "1.25 0"),
    ("screen.PAPER3.text", "off 0.7 50"), // School: a verse on a book, 5:00
    ("screen.GOLD2.text", "off 0.7 50"), // School: the Golden Sun in the door
    ("screen.SILVER2.text", "off 0.7 50"), // School: the Silver Moon in the door
    ("screen.SILVER1.text", "off 0.7 50"), // School: the Silver Moon's empty place in the door
    ("screen.PIANO2.picture", "1.6 0"), // School: the piano's keys
    ("screen.SCORE.text", "off 0.7 50"), // School: a poem written in blood, A Raven flies in
    ("screen.CLOCKATQ.picture", "1 0"), // Antique shop: a clock, nothing special
    ("screen.ELEVAT_4.picture", "0.6 0"), // Other hospital: the elevator's panel
    ("screen.ELCWIRE0.picture", "1.15 0"), // Other hospital: a steel plate screwed to the wall
    ("screen.LITHGR_2.picture", "1.6 0"), // Other hospital: a slate, nothing more
    ("screen.ALESSA.text", "off 0.7 50"), // Other hospital: Alessa's picture
    ("screen.DIARYINR.text", "off 0.7 50"), // Indian Runner: a diary
    ("screen.PICT_INR.text", "off 0.7 50"), // Indian Runner: a picture, Norman's Grand Opening
    ("screen.MEMO_INR.picture", "1.2 0"), // Indian Runner: a shopping memo
    ("screen.MEMO_INR.text", "off 0.7 50"), // Indian Runner: a shopping memo
    ("screen.NEWSP2.text", "off 0.7 50"), // Motel: a newspaper, investigation
    ("screen.UFO4.picture", "1.35 0"), // Lighthouse: the UFO ending, the aliens and Harry
    ("screen.UFO2.picture", "1.05 0"), // Lighthouse: the UFO ending, have you seen a little girl
    ("screen.LITHGRPH.picture", "1.25 0"), // Nowhere: a slate, the Grim Reaper's list
    ("screen.LITHGR_3.picture", "1.3 0"), // Nowhere: a lithograph, the headcount is set
    ("screen.LITHGR_3.text", "off 0.7 50"), // Nowhere: a lithograph, the headcount is set
    ("screen.ALERTDOR.picture", "1.45 0"), // Nowhere: a door's letter panel
    ("screen.LISDIARY.text", "off 0.7 50"), // Nowhere: a diary
    ("screen.HS_7.picture", "1.45 0"), // Nowhere: a door with a picture and a keypad, the bull
    ("screen.HS_0.picture", "1.55 0"), // Nowhere: a picture over a number: the scales, 2
    ("screen.HS_1.picture", "1.45 0"), // Nowhere: a door with a picture and a keypad, the twins
    ("screen.HS_PANEL.picture", "1.4 0"), // Nowhere: the keypad, 1 to 9
    ("screen.HS_3.picture", "1.45 0"), // Nowhere: a door with a picture and a keypad, the archer
    ("screen.3X3HINT1.picture", "2 0"), // Nowhere: a painting with the arrow signs
    ("screen.3X3PICT1.text", "off 0.7 50"), // Nowhere: a painting, the light to the future
    ("screen.NEWSP3.text", "off 0.7 50"), // Nowhere: a newspaper, fire broke out in town
    ("screen.PLANTBK.text", "off 0.7 50"), // Nowhere: a book, White Claudia
    ("screen.3X3DOR.picture", "1.1 0"), // Nowhere: a door's three 3x3 panels
    ("screen.CHAINRF1.picture", "1.1 0"), // Nowhere: the chain, open
    ("screen.CHAINRF2.picture", "1.1 0"), // Nowhere: the chain fixed with the ring (the message)
    ("screen.LASTDOOR.picture", "1.5 0"), // Nowhere: the last door, evoke five rites
    ("screen.LASTDOOR.text", "off 0.7 50"), // Nowhere: the last door, evoke five rites
    ("screen.HS_6.picture", "1.45 0"), // Nowhere: a picture over a number: the ram, 4
    ("screen.HS_9.picture", "1.45 0"), // Nowhere: a picture over a number: the crab, 10
    ("screen.HS_10.picture", "1.45 0"), // Nowhere: a picture over a number: the fish, 0
    ("screen.ELCWIRE1.picture", "1.45 0"), // Nowhere: the Key of Aratron on a wire
    ("screen.results.picture", "0.95 0"),
];

/// A scope's name as the settings write it: a place, by the game's map name (`map<n>_s<nn>`), or a level (`LEVELS`).
fn is_place(word: &str) -> bool {
    word.starts_with("map") && word.contains("_s") || LEVELS.iter().any(|(level, _)| *level == word)
}

/// One profile: its general values, each level's and place's own (`places`: keys after `hdr.<profile>.<scope>.`, as
/// given) and each 2D screen's own lifts (`screens`: keys `picture`, `text` after `hdr.<profile>.screen.<name>.`).
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileLook {
    pub general: Look,
    pub places: Vec<(String, Vec<(String, String)>)>,
    pub screens: Vec<(String, Vec<(String, String)>)>,
    /// The power every strength is taken to where it is read (`at`, `lifts`): 1, the settings' values as they are;
    /// less where the room the strengths are sized for is less than the looks were made for (`for_screen`). The values
    /// kept here stay his.
    pub power: f32,
}

/// The room above white the looks were made for: HDR PEAK's default over SDR's white (16, the most the owner's
/// MacBook Pro's screen gives).
pub fn made_for() -> f32 {
    PEAK_DEFAULT as f32 / WHITE_NITS
}

/// The room above white the strengths are sized for on a screen whose room above white is `now` and at the most `most`
/// (the larger of the two when now is past most), with HDR PEAK `peak`: T = 1 + (most - 1) x HDR PEAK / 1600, at most
/// `made_for` (16: the looks as he made them, never stronger). At the level (1600) it is the screen's own most room;
/// each step lower sizes the strengths for less (dimmer, the detail kept), each step higher for more. On a screen with
/// no room (HDR is not in use there): `made_for`, nothing to size.
pub fn target_room(now: f32, most: f32, peak: u16) -> f32 {
    let most = most.max(now);
    if !(most > 1.0) {
        return made_for();
    }
    let target = 1.0 + (most - 1.0) * peak as f32 / PEAK_DEFAULT as f32;
    if !(target < made_for()) {
        return made_for();
    }
    target
}

/// The power every strength is taken to on that screen with that HDR PEAK: ln(T) / ln(`made_for`) (`target_room`),
/// so 1 + value there is (1 + value) to that power (the strength's share of the room's stops kept); exactly 1 where T
/// is `made_for` (16) or more (the owner's MacBook Pro at 1600 and every step above: 1 + 15 x 1600 / 1600 is exactly
/// 16), and on a screen with no room.
pub fn strengths_power(now: f32, most: f32, peak: u16) -> f32 {
    let target = target_room(now, most, peak);
    if !(target < made_for()) {
        return 1.0;
    }
    target.ln() / made_for().ln()
}

/// A strength (white becomes 1 + `value`) to the power `power`; the power 1 leaves it as it is; none stays none, and
/// some never becomes none (on a room a hair above white the power is next to nothing: the strength is then the least
/// step above white a number holds, so the picture's programs, made for none or some, stay the same ones).
fn to_power(value: f32, power: f32) -> f32 {
    if power == 1.0 || value <= 0.0 {
        return value;
    }
    ((1.0 + value).powf(power) - 1.0).max(f32::EPSILON.min(value))
}

/// What the HDR PEAK row shows for the stored `peak`: its share of the screen's own level, HDR PEAK / 1600, in whole
/// per cent (a half up): 100 at the default, 15 to 250 over the range, a whole 5 at every step.
pub fn shown_peak(peak: u16) -> u32 {
    (peak as u32 * 100 + PEAK_DEFAULT as u32 / 2) / PEAK_DEFAULT as u32
}

/// The stored HDR PEAK one step up (`step` 1) or down (-1) from `peak`: the next number on the row's steps (every 80,
/// 5 %, from 240 to 4000), so a number off them (500 or 700 saved before) moves onto them at the first press; none
/// further that way: as it is.
pub fn stepped_peak(peak: u16, step: i32) -> u16 {
    let next = match step {
        s if s > 0 => (peak / PEAK_STEP + 1) * PEAK_STEP,
        s if s < 0 => peak.saturating_sub(1) / PEAK_STEP * PEAK_STEP,
        _ => return peak,
    };
    if next < PEAK_RANGE.0 || next > PEAK_RANGE.1 { peak } else { next }
}

/// `key`'s value in a scope's list, the newest given winning.
fn keep(list: &mut Vec<(String, Vec<(String, String)>)>, scope: &str, key: &str, value: &str) {
    let at = match list.iter().position(|(p, _)| p == scope) {
        Some(i) => i,
        None => {
            list.push((scope.to_string(), Vec::new()));
            list.len() - 1
        }
    };
    let keys = &mut list[at].1;
    keys.retain(|(k, _)| k != key);
    keys.push((key.to_string(), value.to_string()));
}

impl ProfileLook {
    /// The profile `word` (`dark`, `lit`) from the defaults and then the settings' own keys.
    pub fn from_settings(settings: &Settings, word: &str) -> ProfileLook {
        let mut p = ProfileLook { general: zero(), places: Vec::new(), screens: Vec::new(), power: 1.0 };
        let prefix = format!("hdr.{word}.");
        let given: Vec<(String, String)> =
            settings.under(&prefix).into_iter().map(|(k, v)| (k[prefix.len()..].to_string(), v.to_string())).collect();
        for (key, value) in DEFAULTS.iter().map(|(k, v)| (k.to_string(), v.to_string())).chain(given) {
            p.take(&key, &value, &prefix);
        }
        p
    }

    fn take(&mut self, key: &str, value: &str, prefix: &str) {
        let screen = key.strip_prefix("screen.").and_then(|r| r.rsplit_once('.'));
        match (screen, key.split_once('.')) {
            (Some((name, part @ ("picture" | "text"))), _) if !name.is_empty() && !name.contains('.') => {
                match zero().set(&format!("lift.menu.{part}"), value) {
                    Ok(()) => keep(&mut self.screens, name, part, value),
                    Err(e) => eprintln!("[settings] {prefix}{key}={value}: {e}"),
                }
            }
            (_, Some((place, rest))) if is_place(place) => keep(&mut self.places, place, rest, value),
            _ => {
                if let Err(e) = self.general.set(key, value) {
                    eprintln!("[settings] {prefix}{key}={value}: {e}");
                }
            }
        }
    }

    /// This profile for a screen whose room above white is `now` and at the most `most`, with HDR PEAK `peak`: the
    /// same values, each strength read to the power of the room it is sized for (`strengths_power`; 1 where that
    /// room is the one the looks were made for or more: the same profile).
    pub fn for_screen(&self, now: f32, most: f32, peak: u16) -> ProfileLook {
        ProfileLook { power: strengths_power(now, most, peak), ..self.clone() }
    }

    /// The look at `place` (the game's map name; none: the general look): each element its place's own value, else its
    /// level's, else the general one (Version 1's `value_at`); the 2D screens' lifts are never a place's (`lifts`).
    /// Every strength to the screen's power (`for_screen`).
    pub fn at(&self, place: &str) -> Look {
        let mut look = self.general.clone();
        for scope in level_of(place).into_iter().chain([place]) {
            if let Some((_, keys)) = self.places.iter().find(|(p, _)| p == scope) {
                for (k, v) in keys.iter().filter(|(k, _)| !k.starts_with("lift.")) {
                    let _ = look.set(k, v);
                }
            }
        }
        look.to_power(self.power);
        look
    }

    /// The lifts of a picture showing `shows` (its picture's and its text's) with the place's look `look` (`at`'s: its
    /// lifts are to the screen's power already; a screen's own are taken to it here): in play the
    /// text's alone (Text in play; its picture none); on a 2D screen its kind's, each part the screen's own where it
    /// has one (`screen`: draw2d `Canvas::screen_name`); none on a screen of the app's own.
    pub fn lifts(&self, look: &Look, shows: Shows, screen: Option<&str>) -> [Lift; 2] {
        let none = Lift { lift: 0.0, start: 50.0 };
        let Some(k) = shows.screen() else {
            return if shows == Shows::Play { [none, look.text_in_play] } else { [none; 2] };
        };
        let mut parts = look.lift[k];
        let own = screen.and_then(|name| self.screens.iter().find(|(n, _)| n == name));
        for (part, value) in own.map_or(&[][..], |(_, keys)| keys.as_slice()) {
            let at = (part == "text") as usize;
            let mut l = zero();
            if l.set(&format!("lift.{}.{part}", SCREENS[k]), value).is_ok() {
                parts[at] = Lift { lift: to_power(l.lift[k][at].lift, self.power), ..l.lift[k][at] };
            }
        }
        parts
    }

    /// Every value as settings keys after `hdr.<profile>.` (what `from_settings` reads back).
    pub fn keys(&self) -> Vec<(String, String)> {
        let mut out = self.general.keys();
        for (place, keys) in &self.places {
            out.extend(keys.iter().map(|(k, v)| (format!("{place}.{k}"), v.clone())));
        }
        for (name, keys) in &self.screens {
            out.extend(keys.iter().map(|(k, v)| (format!("screen.{name}.{k}"), v.clone())));
        }
        out
    }
}

/// Both profiles.
#[derive(Clone, Debug, PartialEq)]
pub struct Looks {
    pub dark: ProfileLook,
    pub lit: ProfileLook,
}

impl Looks {
    pub fn from_settings(settings: &Settings) -> Looks {
        Looks { dark: ProfileLook::from_settings(settings, "dark"), lit: ProfileLook::from_settings(settings, "lit") }
    }

    /// The profile's look (none when off).
    pub fn of(&self, profile: Profile) -> Option<&ProfileLook> {
        match profile {
            Profile::Off => None,
            Profile::DarkRoom => Some(&self.dark),
            Profile::LitRoom => Some(&self.lit),
        }
    }
}

impl Default for Looks {
    fn default() -> Looks {
        Looks::from_settings(&Settings::default())
    }
}

fn numbers(value: &str, n: usize) -> Result<Vec<f32>, String> {
    let v: Vec<f32> = value.split_whitespace().map(|w| w.parse::<f32>()).collect::<Result<_, _>>().map_err(|_| "not numbers".to_string())?;
    if v.len() != n || v.iter().any(|x| !x.is_finite()) {
        return Err(format!("{n} numbers"));
    }
    Ok(v)
}

impl Look {
    /// Every strength (Glow, Boost, each lit area's Strength, each Lift) to the power `power` (`to_power`); Reach,
    /// Softness, Start and the game light as they are.
    fn to_power(&mut self, power: f32) {
        if power == 1.0 {
            return;
        }
        for g in &mut self.glow {
            *g = to_power(*g, power);
        }
        self.bright_surfaces = to_power(self.bright_surfaces, power);
        for l in &mut self.lit {
            l.strength = to_power(l.strength, power);
        }
        self.text_in_play.lift = to_power(self.text_in_play.lift, power);
        for l in self.lift.iter_mut().flatten() {
            l.lift = to_power(l.lift, power);
        }
    }

    /// One element set from its settings key (after the profile and place) and value.
    /// A value starting with `off`: the element switched off (Version 1's row's On), so as none (Glow, Boost, Strength,
    /// Lift 0); `on` before a value is the same as none.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let (on, value) = match value.trim().split_once(' ') {
            Some(("off", rest)) if key != "game_light" => (false, rest),
            Some(("on", rest)) if key != "game_light" => (true, rest),
            _ => (true, value),
        };
        self.set_on(key, value)?;
        if !on {
            self.switch_off(key);
        }
        Ok(())
    }

    /// An element as none (it keeps its Reach, Softness and Start).
    fn switch_off(&mut self, key: &str) {
        let parts: Vec<&str> = key.split('.').collect();
        match parts.as_slice() {
            ["glow", kind] => {
                if let Some(i) = KINDS.iter().position(|k| k == kind) {
                    self.glow[i] = 0.0;
                }
            }
            ["bright_surfaces"] => self.bright_surfaces = 0.0,
            ["lit", source] => {
                if let Some(i) = SOURCES.iter().position(|k| k == source) {
                    self.lit[i].strength = 0.0;
                }
            }
            ["text_in_play"] => self.text_in_play.lift = 0.0,
            ["lift", screen, part] => {
                if let Some(i) = SCREENS.iter().position(|k| k == screen) {
                    self.lift[i][(*part == "text") as usize].lift = 0.0;
                }
            }
            _ => {}
        }
    }

    fn set_on(&mut self, key: &str, value: &str) -> Result<(), String> {
        let lift = |value: &str| -> Result<Lift, String> {
            let v = numbers(value, 2)?;
            Ok(Lift { lift: v[0].clamp(0.0, 2.0), start: v[1].clamp(0.0, 95.0) })
        };
        let parts: Vec<&str> = key.split('.').collect();
        match parts.as_slice() {
            ["game_light"] => {
                self.game_light = match value {
                    "on" => true,
                    "off" => false,
                    _ => return Err("on or off".into()),
                }
            }
            ["glow", kind] => {
                let at = KINDS.iter().position(|k| k == kind).ok_or("no such kind of light")?;
                self.glow[at] = numbers(value, 1)?[0].clamp(0.0, 8.0);
            }
            ["bright_surfaces"] => self.bright_surfaces = numbers(value, 1)?[0].clamp(0.0, 8.0),
            ["lit", source] => {
                let at = SOURCES.iter().position(|k| k == source).ok_or("no such source of light")?;
                let v = numbers(value, 3)?;
                self.lit[at] = Lit { strength: v[0].clamp(0.0, 8.0), reach: v[1].clamp(0.0, 100.0), softness: v[2].clamp(0.0, 100.0) };
            }
            ["text_in_play"] => self.text_in_play = lift(value)?,
            ["lift", screen, part] => {
                let at = SCREENS.iter().position(|k| k == screen).ok_or("no such kind of 2D screen")?;
                let which = match *part {
                    "picture" => 0,
                    "text" => 1,
                    _ => return Err("picture or text".into()),
                };
                self.lift[at][which] = lift(value)?;
            }
            _ => return Err("no such element".into()),
        }
        Ok(())
    }

    /// Every element as settings keys (after the profile).
    pub fn keys(&self) -> Vec<(String, String)> {
        let f = |x: f32| format!("{x}");
        let lift = |l: Lift| format!("{} {}", l.lift, l.start);
        let mut out = vec![("game_light".to_string(), if self.game_light { "on" } else { "off" }.to_string())];
        for (k, g) in KINDS.iter().zip(self.glow) {
            out.push((format!("glow.{k}"), f(g)));
        }
        out.push(("bright_surfaces".into(), f(self.bright_surfaces)));
        for (s, l) in SOURCES.iter().zip(self.lit) {
            out.push((format!("lit.{s}"), format!("{} {} {}", l.strength, l.reach, l.softness)));
        }
        out.push(("text_in_play".into(), lift(self.text_in_play)));
        for (s, l) in SCREENS.iter().zip(self.lift) {
            out.push((format!("lift.{s}.picture"), lift(l[0])));
            out.push((format!("lift.{s}.text"), lift(l[1])));
        }
        out
    }

    /// A kind of light's Glow by its name (0 for a name not in `KINDS`).
    pub fn glow_of(&self, kind: &str) -> f32 {
        KINDS.iter().position(|k| *k == kind).map_or(0.0, |i| self.glow[i])
    }

    /// A source's lit area by its name.
    pub fn lit_of(&self, source: &str) -> Option<Lit> {
        SOURCES.iter().position(|k| *k == source).map(|i| self.lit[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stored numbers the tests walk, rising: every step of the row (80 apart) and every 100 (the steps before
    /// Dec 4: what a player's file may still hold), from 200 to 4000.
    fn stored() -> impl Iterator<Item = u16> {
        (200u16..=4000).step_by(20).filter(|p| p % PEAK_STEP == 0 || p % 100 == 0)
    }

    #[test]
    fn defaults_and_scopes() {
        let looks = Looks::default();
        let g = &looks.dark.general;
        assert!(g.game_light);
        assert_eq!((g.glow_of("fire"), g.bright_surfaces), (4.0, 4.0));
        // A place's own, its level's, the general value.
        let park = looks.dark.at("map6_s04");
        assert_eq!(park.bright_surfaces, 0.0, "switched off there");
        assert_eq!(park.lit_of("place").unwrap().strength, 4.0);
        assert_eq!(looks.dark.at("map5_s02").lit_of("place").unwrap(), Lit { strength: 4.5, reach: 75.0, softness: 100.0 });
        assert_eq!(looks.dark.at("map7_s03").glow_of("boss-halo"), 0.0);
        assert_eq!(looks.lit.at("map0_s00"), looks.lit.general);
        // The map's smoke and steam: his pick, both rooms.
        assert_eq!((looks.dark.at("map6_s04").glow_of("smoke"), looks.lit.at("map6_s04").glow_of("smoke")), (4.8, 4.8));
        assert_eq!(Hdr::default(), Hdr { profile: Profile::Off, peak: 1600 });
        // The 2D screens: a kind's value, a screen's own part, the other part its kind's; in play the text's alone.
        let p = &looks.dark;
        let lift = |l: f32, s: f32| Lift { lift: l, start: s };
        assert_eq!(p.lifts(g, Shows::Menu, Some("load")), [lift(2.0, 0.0), lift(0.7, 50.0)]);
        assert_eq!(p.lifts(g, Shows::Menu, Some("title")), [lift(1.0, 0.0), lift(0.7, 50.0)]);
        assert_eq!(p.lifts(g, Shows::CloseUp, Some("CLOCK")), [lift(1.8, 0.0), lift(0.7, 50.0)]);
        assert_eq!(p.lifts(g, Shows::CloseUp, Some("GOLD1")), [lift(2.0, 0.0), lift(0.0, 50.0)], "its text off");
        assert_eq!(p.lifts(g, Shows::Item, Some("items")), [lift(0.95, 0.0), lift(0.0, 50.0)]);
        assert_eq!(p.lifts(g, Shows::Play, None), [lift(0.0, 50.0), lift(0.6, 50.0)]);
        assert_eq!(p.lifts(g, Shows::Covered, Some("title")), [lift(0.0, 50.0); 2]);
    }

    #[test]
    fn keys_read_back() {
        let path = std::env::temp_dir().join(format!("hdr-keys-{}.txt", std::process::id()));
        std::fs::write(
            &path,
            "hdr=lit\nhdr_peak=949\nhdr.lit.glow.fire=1.5\nhdr.lit.map3_s00.bright_surfaces=2\nhdr.dark.lit.place=1 2 3\n\
             hdr.lit.school.glow.fire=off 3\nhdr.lit.map1_s01.glow.fire=2\nhdr.lit.screen.title.text=0.25 10\n",
        )
        .unwrap();
        let s = Settings::open(&path);
        let h = Hdr::from_settings(&s);
        assert_eq!((h.profile, h.peak), (Profile::LitRoom, 949), "a number off the steps is kept as written");
        let looks = Looks::from_settings(&s);
        assert_eq!(looks.lit.general.glow_of("fire"), 1.5);
        assert_eq!(looks.dark.general.glow_of("fire"), 4.0);
        assert_eq!(looks.lit.at("map3_s00").bright_surfaces, 2.0);
        assert_eq!((looks.lit.at("map1_s00").glow_of("fire"), looks.lit.at("map1_s01").glow_of("fire")), (0.0, 2.0));
        assert_eq!(looks.lit.lifts(&looks.lit.general, Shows::Menu, Some("title"))[1], Lift { lift: 0.25, start: 10.0 });
        assert_eq!(looks.dark.general.lit_of("place").unwrap(), Lit { strength: 1.0, reach: 2.0, softness: 3.0 });
        // The keys written are read back as the same profile.
        let text: String = looks.lit.keys().iter().map(|(k, v)| format!("hdr.lit.{k}={v}\n")).collect();
        std::fs::write(&path, text).unwrap();
        assert_eq!(Looks::from_settings(&Settings::open(&path)).lit, looks.lit);
        std::fs::write(&path, "hdr=on\nhdr_peak=99999\n").unwrap();
        assert_eq!(Hdr::from_settings(&Settings::open(&path)), Hdr { profile: Profile::DarkRoom, peak: 4000 });
        let _ = std::fs::remove_file(&path);
        let dark = Hdr { profile: Profile::DarkRoom, peak: 1600 };
        assert_eq!(Hdr::default().headroom(4.0, 16.0), 1.0);
        assert_eq!(dark.headroom(4.0, 16.0), 4.0);
        assert_eq!(dark.headroom(1.0, 16.0), 1.0);
        let at = |peak: u16, now: f32, most: f32| Hdr { profile: Profile::LitRoom, peak }.headroom(now, most);
        // Lower steps keep their share of the room above white: the owner's screen giving 3 (the Mac bright, white
        // about 533 nits) has room above white at 400 and 500, and each step lower takes less.
        assert_eq!(at(400, 3.0, 16.0), 1.5);
        assert_eq!(at(500, 3.0, 16.0), 1.625);
        for (now, most) in [(1.25, 16.0), (3.0, 16.0), (16.0, 16.0), (2.0, 5.0), (12.0, 30.0)] {
            let mut last = 1.0;
            for peak in (200..=4000).step_by(100) {
                let h = at(peak, now, most);
                let past = peak > 1600;
                assert!(h > 1.0 && h >= last && (past || h <= now), "{peak} at {now} of {most}: {h}");
                last = h;
            }
        }
        // Past the screen's peak the player's hand wins, as before this rule: 4000 on the owner's screen giving 3 now
        // asks 7.5 (the screen cuts the brightest off); a brighter screen (most 30) takes its whole room at 1600, its
        // own level (until Dec 4: 1600's share of it), and asks past it above.
        assert_eq!(at(4000, 3.0, 16.0), 7.5);
        for peak in (1600u16..=4000).step_by(100) {
            for now in [1.25f32, 2.0, 3.0, 4.0, 6.4, 16.0] {
                let before = (now * peak as f32 / 1600.0).max(1.0);
                assert_eq!(at(peak, now, 16.0).to_bits(), before.to_bits(), "{peak} at {now}");
            }
        }
        assert_eq!(at(1600, 12.0, 30.0), 12.0);
        assert_eq!(at(3000, 12.0, 30.0), 22.5);
        assert_eq!(at(800, 12.0, 30.0), 6.5);
        // The owner's screen (most 16) at HDR PEAK 1600: the room, to the last bit, the rule before this one took
        // (the screen's room times HDR PEAK / 1600) at every room the screen can give.
        let mut now = 1.0f32;
        while now <= 16.0 {
            let before = (now * 1600.0f32 / 1600.0).max(1.0);
            assert_eq!(dark.headroom(now, 16.0).to_bits(), before.to_bits(), "room {now}");
            now = f32::from_bits(now.to_bits() + 1);
        }
        // A screen with less than 1600 nits (another Mac's, a second screen: most 1.5, 2, 5, 10): HDR PEAK untouched
        // (1600) takes the screen's room and no more, and 1600 and every step above take, to the last bit, what the
        // rule before this one took there (the screen's room times HDR PEAK / 1600); every lower step keeps light above
        // white, less at each step down.
        for most in [1.5f32, 2.0, 5.0, 10.0, 15.9] {
            for now in [1.25f32, 1.5, 2.0, 3.7, 5.0, 10.0, 15.9] {
                if now > most {
                    continue;
                }
                assert_eq!(at(1600, now, most).to_bits(), now.to_bits(), "1600 at {now} of {most}");
                let mut last = 1.0;
                for peak in (200u16..=4000).step_by(100) {
                    let h = at(peak, now, most);
                    let before = (now * peak as f32 / 1600.0).max(1.0);
                    assert!(h > 1.0 && h > last, "{peak} at {now} of {most}: {h} after {last}");
                    assert!(if peak < 1600 { h < now } else { h.to_bits() == before.to_bits() }, "{peak} at {now} of {most}: {h}, before {before}");
                    last = h;
                }
            }
        }
        assert!(dark.in_use(true) && !dark.in_use(false) && !Hdr::default().in_use(true));
        assert_eq!(Profile::Off.stepped(-1), Profile::LitRoom);
        // A number under the range's lowest is 240 (15 %), one past the highest 4000, one within as it is.
        assert_eq!([0, 120, 239, 249, 500, 700, 1520, 4049].map(Hdr::peak_of), [240, 240, 240, 249, 500, 700, 1520, 4000]);
    }

    /// The ceiling with the screen's level as the constant 1600 against the rule before it (Version 1.1's, written out
    /// here: the screen's peak 100 x its most room, at least 1600): the same number to the last bit on every screen
    /// whose most room is 16 or less, at every step of the row and every room the screen can give (the owner's MacBook
    /// Pro, most 16: every room there is between 1 and 16 at 1600, 2000 and 4000, and every 193rd at every step). A
    /// screen past 16 takes its whole room at the level, where before it took 1600's share.
    #[test]
    fn the_ceiling_is_the_one_before_on_every_screen_up_to_16() {
        let before = |h: Hdr, now: f32, most: f32| -> f32 {
            if h.profile == Profile::Off || now <= 1.0 {
                return 1.0;
            }
            let screen = (WHITE_NITS * most.max(now)).round().max(PEAK_DEFAULT as f32);
            let peak = h.peak as f32;
            if peak > screen {
                return now * peak / screen;
            }
            (now * peak + (screen - peak)) / screen
        };
        for profile in [Profile::Off, Profile::DarkRoom, Profile::LitRoom] {
            for peak in stored() {
                let h = Hdr { profile, peak };
                let every = [1600, 2000, 4000].contains(&peak) && profile == Profile::LitRoom;
                for most in [1.0f32, 1.25, 2.0, 2.67, 4.329, 5.0, 10.0, 15.9, 16.0] {
                    if every && most != 16.0 {
                        continue;
                    }
                    let mut now = 0.5f32;
                    while now <= most {
                        assert_eq!(h.headroom(now, most).to_bits(), before(h, now, most).to_bits(), "{profile:?} {peak} at {now} of {most}");
                        now = f32::from_bits(now.to_bits() + if every { 1 } else { 193 });
                    }
                }
                for now in [1.0f32, 2.67, 4.329, 16.0] {
                    assert_eq!(h.headroom(now, 16.0).to_bits(), before(h, now, 16.0).to_bits(), "{profile:?} {peak} at {now} of 16");
                }
            }
        }
        let lit = |peak: u16| Hdr { profile: Profile::LitRoom, peak };
        assert_eq!((lit(1600).headroom(5.0, 20.0), before(lit(1600), 5.0, 20.0)), (5.0, 4.2));
        assert_eq!((lit(2000).headroom(5.0, 20.0), lit(800).headroom(5.0, 20.0)), (6.25, 3.0));
    }

    /// The row's number: the stored number's share of the screen's own level in per cent, on every screen alike; 100
    /// at the default, a whole 5 at every step from 15 to 250; a number off the steps is shown as it is and moves onto
    /// them when the row is moved.
    #[test]
    fn the_row_shows_the_share_of_the_screens_level() {
        assert_eq!([240, 480, 500, 560, 700, 800, 1520, 1600, 1680, 2000, 3200, 4000].map(shown_peak), [15, 30, 31, 35, 44, 50, 95, 100, 105, 125, 200, 250]);
        let (mut peak, mut shown) = (PEAK_RANGE.0, 15);
        loop {
            assert_eq!(shown_peak(peak), shown);
            let next = stepped_peak(peak, 1);
            if next == peak {
                break;
            }
            assert_eq!((next, stepped_peak(next, -1)), (peak + PEAK_STEP, peak));
            (peak, shown) = (next, shown + 5);
        }
        assert_eq!((peak, shown, stepped_peak(PEAK_RANGE.0, -1), stepped_peak(1600, 0)), (4000, 250, 240, 1600));
        // The default is on the steps: one press up 105 %, one down 95 %.
        assert_eq!((stepped_peak(1600, 1), stepped_peak(1600, -1)), (1680, 1520));
        // Off the steps (saved before): the first press moves onto them (500: down to 30 %, up to 35 %; 700: 40 %,
        // 45 %; 1700: 105 %, 110 %).
        assert_eq!((stepped_peak(500, -1), stepped_peak(500, 1), stepped_peak(700, -1), stepped_peak(700, 1)), (480, 560, 640, 720));
        assert_eq!((stepped_peak(1700, -1), stepped_peak(1700, 1), stepped_peak(3990, 1), stepped_peak(250, -1)), (1680, 1760, 4000, 240));
    }

    /// A screen with less room than the looks were made for takes every strength in its own stops; one with that room
    /// or more, the looks as they are, to the last bit; the settings' values stay his on every screen.
    #[test]
    fn strengths_follow_the_screens_most_room() {
        let looks = Looks::default();
        let places: Vec<&str> = LEVELS.iter().flat_map(|(_, places)| places.iter().copied()).chain(["", "map9_s09"]).collect();
        assert_eq!(made_for(), 16.0);
        // The owner's screen (most 16) at any room now, and a brighter one, at HDR PEAK 1600 and every step above: the
        // power exactly 1, the same profile, the same look at every place and the same lifts on every screen, to the
        // last bit.
        for (now, most) in [(1.0, 16.0), (2.67, 16.0), (4.329, 16.0), (8.0, 16.0), (16.0, 16.0), (4.0, 20.0), (12.0, 30.0), (17.0, 16.0)] {
            for peak in (1600u16..=4000).step_by(100) {
                assert_eq!(strengths_power(now, most, peak).to_bits(), 1.0f32.to_bits(), "{peak} at {now} of {most}");
                assert_eq!(target_room(now, most, peak), 16.0);
                assert_eq!(looks.lit.for_screen(now, most, peak), looks.lit);
            }
            for p in [&looks.dark, &looks.lit] {
                let s = p.for_screen(now, most, if now == 8.0 { 4000 } else { 1600 });
                assert_eq!(&s, p);
                for place in &places {
                    let (a, b) = (s.at(place), p.at(place));
                    assert_eq!(a, b);
                    let names: Vec<Option<&str>> = p.screens.iter().map(|(n, _)| Some(n.as_str())).chain([None]).collect();
                    for name in &names {
                        for shows in [Shows::Play, Shows::Menu, Shows::CloseUp, Shows::Item, Shows::Covered] {
                            let (x, y) = (s.lifts(&a, shows, *name), p.lifts(&b, shows, *name));
                            assert_eq!(x.map(|l| (l.lift.to_bits(), l.start.to_bits())), y.map(|l| (l.lift.to_bits(), l.start.to_bits())));
                        }
                    }
                }
            }
        }
        // No screen to scale to: none (HDR is not in use there), and nothing odd from a number that is none.
        for (now, most) in [(1.0, 1.0), (0.0, 0.0), (f32::NAN, f32::NAN), (1.0, f32::INFINITY)] {
            for peak in [200, 1600, 4000] {
                assert_eq!(strengths_power(now, most, peak), 1.0, "{peak} at {now} of {most}");
            }
        }
        // The room the strengths are sized for: the screen's own most room at the level; under it less (the owner's
        // screen at 500: 5.6875, a 2-times screen at 500: 1.3125, at half the level 1.5), above it more (a 2-times
        // screen at twice the level: 3), never more than the looks were made for (16), and more at every step up.
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert_eq!((target_room(4.329, 16.0, 500), target_room(2.0, 2.0, 500), target_room(1.25, 2.0, 800)), (5.6875, 1.3125, 1.5));
        assert_eq!((target_room(2.0, 2.0, 1600), target_room(2.0, 2.0, 3200), target_room(2.0, 2.0, 4000), target_room(1.3, 5.0, 1600)), (2.0, 3.0, 3.5, 5.0));
        assert_eq!((target_room(4.0, 10.0, 4000), target_room(4.0, 20.0, 800), target_room(4.0, 20.0, 1200)), (16.0, 10.5, 15.25));
        assert!(near(strengths_power(4.329, 16.0, 500), 0.62696) && near(strengths_power(2.0, 2.0, 500), 0.09808) && near(strengths_power(4.329, 16.0, 1500), 0.97822));
        for most in [1.0001f32, 1.25, 2.0, 5.0, 10.0, 16.0, 20.0] {
            let mut last = 0.0;
            for peak in stored() {
                let power = strengths_power(most, most, peak);
                assert!(power > 0.0 && power <= 1.0 && power >= last && (power > last || power == 1.0), "{peak} of {most}: {power} after {last}");
                last = power;
            }
        }
        // A screen whose most room is 2 (a quarter of 16's stops): 1 + value to the power 1/4. The flashlight's Glow 3
        // (4 times) is the square root of 2 there, its lit area's 3.5 (4.5 times) 1.4565; Reach and Softness stay.
        assert!((strengths_power(2.0, 2.0, 1600) - 0.25).abs() < 1e-6 && (strengths_power(1.3, 2.0, 1600) - 0.25).abs() < 1e-6);
        assert!((strengths_power(4.0, 4.0, 1600) - 0.5).abs() < 1e-6);
        let air = looks.lit.for_screen(2.0, 2.0, 1600);
        let (his, there) = (looks.lit.at("map7_s02"), air.at("map7_s02"));
        assert!(near(there.glow_of("flashlight"), 2.0f32.sqrt() - 1.0), "{}", there.glow_of("flashlight"));
        let (a, b) = (his.lit_of("flashlight").unwrap(), there.lit_of("flashlight").unwrap());
        assert!(near(b.strength, (1.0 + a.strength).powf(0.25) - 1.0) && (b.reach, b.softness) == (a.reach, a.softness));
        assert!(near(there.bright_surfaces, 5.0f32.powf(0.25) - 1.0) && there.game_light == his.game_light);
        // Every strength, on every screen from a hair above white to his own, at every step of the row: none stays none
        // (switched off stays off) and some never becomes none, so the picture's programs are the same ones (they are
        // made for none or some: gpu::hdr `steps`); one stays one and is less wherever the power is under 1. The 2D
        // screens' own lifts the same (each of his screens, both parts).
        let hair = f32::from_bits(1.0f32.to_bits() + 1);
        let names: Vec<Option<&str>> = looks.dark.screens.iter().map(|(n, _)| Some(n.as_str())).chain([None]).collect();
        for most in [hair, 1.0001f32, 1.01, 1.25, 1.5, 2.0, 5.0, 10.0, 15.9, 16.0] {
            for peak in stored() {
                let scaled = looks.dark.for_screen(most, most, peak);
                let power = scaled.power;
                assert!((0.0..=1.0).contains(&power));
                let same = |a: f32, b: f32, what: &str| {
                    assert!(if a == 0.0 { b == 0.0 } else { b > 0.0 && b <= a && (b < a || power == 1.0) }, "{what} at {peak} of {most}: {a} to {b}");
                    assert!(near(b, to_power(a, power)));
                };
                for place in &places {
                    let (his, there) = (looks.dark.at(place), scaled.at(place));
                    let pairs = his.glow.iter().zip(&there.glow).map(|(a, b)| (*a, *b));
                    let pairs = pairs.chain([(his.bright_surfaces, there.bright_surfaces), (his.text_in_play.lift, there.text_in_play.lift)]);
                    let pairs = pairs.chain(his.lit.iter().zip(&there.lit).map(|(a, b)| (a.strength, b.strength)));
                    let pairs = pairs.chain(his.lift.iter().flatten().zip(there.lift.iter().flatten()).map(|(a, b)| (a.lift, b.lift)));
                    for (a, b) in pairs {
                        same(a, b, place);
                    }
                    assert_eq!(his.lit.map(|l| (l.reach, l.softness)), there.lit.map(|l| (l.reach, l.softness)));
                    assert_eq!(his.lift.map(|p| p.map(|l| l.start)), there.lift.map(|p| p.map(|l| l.start)));
                    assert_eq!(his.game_light, there.game_light);
                }
                let (his, there) = (looks.dark.at(""), scaled.at(""));
                for name in &names {
                    for shows in [Shows::Play, Shows::Menu, Shows::CloseUp, Shows::Item, Shows::Covered] {
                        let (x, y) = (looks.dark.lifts(&his, shows, *name), scaled.lifts(&there, shows, *name));
                        for (a, b) in x.iter().zip(&y) {
                            same(a.lift, b.lift, name.unwrap_or("a screen"));
                            assert_eq!(a.start, b.start);
                        }
                    }
                }
            }
        }
        // A strength of his own writing, however small, on a room a hair above white: still some, never more than his.
        assert_eq!((to_power(0.0, 0.0), to_power(0.5, 0.0), to_power(1e-9, 0.0), to_power(3.0, 1.0)), (0.0, f32::EPSILON, 1e-9, 3.0));
        assert_eq!(air.at("map6_s04").bright_surfaces, 0.0, "switched off there");
        // The 2D screens: a kind's lift and a screen's own, each once to the power; a text switched off stays off.
        let g = air.at("");
        let lifts = air.lifts(&g, Shows::Menu, Some("load"));
        assert!(near(lifts[0].lift, 3.0f32.powf(0.25) - 1.0) && near(lifts[1].lift, 1.7f32.powf(0.25) - 1.0) && (lifts[0].start, lifts[1].start) == (0.0, 50.0));
        assert!(near(air.lifts(&g, Shows::Menu, Some("title"))[0].lift, 2.0f32.powf(0.25) - 1.0));
        let gold = air.lifts(&g, Shows::CloseUp, Some("GOLD1"));
        assert!(near(gold[0].lift, 3.0f32.powf(0.25) - 1.0) && gold[1].lift == 0.0);
        assert!(near(air.lifts(&g, Shows::Play, None)[1].lift, 1.6f32.powf(0.25) - 1.0));
        // His numbers stay his: the keys and values written are the settings' own on every screen.
        assert_eq!(air.keys(), looks.lit.keys());
        assert_eq!((air.general.clone(), air.places.clone(), air.screens.clone()), (looks.lit.general.clone(), looks.lit.places.clone(), looks.lit.screens.clone()));
    }
}
