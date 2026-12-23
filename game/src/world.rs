// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The game's state: one owned value made of each system's own struct with named fields, passed `&mut` to the kept
//! logic. No global, no home address, no layout.

use std::sync::Arc;

use engine::draw2d::Point;

use crate::{
    Clock, Fade, GameData, Options, States, Text, camera, chars, effects, environment, events, files, harry, input, items, map, maths,
    play,
    screens, sound,
};

/// How this Mac's drawing programs were made (the window's say, `World::programs_made`): each program's first compile
/// stage from the programs file the app carries (all of them), from it in part and made on this Mac for the rest, or
/// made on this Mac (no programs file, or this Mac loads none of it). The second stage is always this Mac's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramsMade {
    Carried,
    Partly,
    OnThisMac,
}

/// The app's version, a number of two or three parts: 1.5, or 1.5.1 (the owner, Dec 21). Read from its words and shown
/// in the same words. In order the third part comes after the version without one: 1.5, 1.5.1, 1.6.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
    pub patch: Option<u16>,
}

impl std::str::FromStr for Version {
    type Err = ();

    fn from_str(words: &str) -> Result<Version, ()> {
        let parts = words.split('.').map(|p| p.parse().map_err(|_| ())).collect::<Result<Vec<u16>, ()>>()?;
        match parts[..] {
            [major, minor] => Ok(Version { major, minor, patch: None }),
            [major, minor, patch] => Ok(Version { major, minor, patch: Some(patch) }),
            _ => Err(()),
        }
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)?;
        self.patch.map_or(Ok(()), |patch| write!(f, ".{patch}"))
    }
}

#[derive(Default)]
pub struct World {
    pub clock: Clock,
    pub states: States,
    pub options: Options,
    /// The Options kept in the settings file (a bug of the original fixed: `settings::keep_options`).
    pub kept_options: crate::KeptOptions,
    /// Black Level (Version 1's, the owner's): the app sets it from the settings file, the Brightness screen's rows
    /// change it, the picture takes it at once, and leaving the Options keeps it in the settings file.
    pub black_level: engine::black_level::BlackLevel,
    /// HDR (the owner's, Nov 15: engine::hdr): the app sets it from the settings file, the Brightness screen's rows
    /// change it, the picture takes it at once, and leaving the Options keeps it in the settings file. The rows show only
    /// on a screen that can show light above white (`hdr_screen`, the window's say).
    pub hdr: engine::hdr::Hdr,
    pub hdr_screen: bool,
    /// Black Level and HDR as a new player starts with them (the app's, at its start): what the Brightness screen's
    /// Default brings back.
    pub start_look: crate::screens::StartLook,
    /// The picture's resolution, Screen Scale and jitter (engine::picture): the app sets it from the settings file, the
    /// Options' Graphics page changes it, the picture takes it at once, and leaving the Options keeps it in the file.
    pub picture: engine::picture::Picture,
    /// How many of the screen's pixels the picture's 4:3 is tall (the app's, each picture; 0: not known): the Graphics
    /// page offers the Resolutions below it.
    pub screen_lines: u32,
    /// The picture's own size in the screen's pixels, beside the window's side bars (the app's, each picture; 0: not
    /// known): with Widescreen on, the game's columns it shows across (`drawn_columns`).
    pub screen_size: [u32; 2],
    /// The pictures' programs being made on a first start (the window's, the app's: the share made, never going back,
    /// as made of asked; 0 of 0: not known yet), the title showing it where its menu is until the last is made; none:
    /// nothing to wait for (a headless run, every program from the Mac's store, or all made).
    pub preparing: Option<(u32, u32)>,
    /// That preparing is a first start's (the window's say): the title's second line, "First start only".
    pub preparing_first: bool,
    /// The app's version (the window's say, from its bundle: a number, e.g. 1.5 or 1.5.1): the title shows it
    /// small in its bottom-left corner. None: not known (a program run outside a made app; a headless run).
    pub version: Option<Version>,
    /// How this Mac's drawing programs were made so far (the window's say, from the programs file's count of its
    /// stages): the title's corner and the line under its preparing bar say it. None: not known yet (a headless run).
    pub programs_made: Option<ProgramsMade>,
    /// The window is making programs now (the app's; a headless run never): play's first picture would wait for them,
    /// so the Options, left for play, waits on its own screen and says so (screens/options.rs `waits_for_programs`).
    pub making: bool,
    /// The frames the Options has waited so, before leaving for play (its words come after half a second).
    pub leave_wait: u32,
    /// What the game asks of the window (the title's EXIT, the Display row) and the window's full screen as the app told
    /// it (engine::window).
    pub window: engine::window::Asks,
    /// The controller's own speaker silenced: the Options' Speaker row Off (the owner, Dec 11; the Remaster's own,
    /// kept in the settings file's `controller.speaker`: settings.rs). The app plays nothing there then; the game's
    /// rules never read it.
    pub speaker_off: bool,
    /// The original's sound: the Options' Sound row Original (the Remaster's own, kept in the settings file's `sound`:
    /// settings.rs; off, Clear). The app hands it to the sound; the game's rules never read it.
    pub sound_original: bool,
    pub fade: Fade,
    pub text: Text,
    /// The picture's offset on the screen (`set_screen_position`).
    pub picture_offset: Point,
    pub logos: screens::Logos,
    pub title: screens::Title,
    pub options_screen: screens::OptionsScreen,
    /// Show the game (the settings pages, screens/show_game.rs): the last picture of play kept, and the page it is shown
    /// on.
    pub shown_game: screens::ShowGame,
    /// The paper map screen.
    pub paper_map: screens::PaperMap,
    pub inventory: screens::inventory::Inventory,
    /// The results screen.
    pub results: screens::results::Results,
    /// The credits.
    pub credits: screens::credits::Credits,
    pub input: input::Input,
    /// The attract mode's demo playing.
    pub demo: input::demo::Demo,
    pub vibration: input::Vibration,
    pub sound: sound::Sound,
    pub songs: sound::SongPlayer,
    pub files: files::Queue,
    pub random: maths::Random,
    /// The warm boot's progress (U0).
    pub warm_boot: crate::WarmBoot,
    /// The game's tables, by name (read only).
    pub data: Arc<GameData>,
    /// The save played: the map and its room, the story flags, Harry's saved place.
    pub save: play::Save,
    /// The list of the player's saves and the one chosen.
    pub save_list: crate::saves::SaveList,
    pub map: map::Map,
    pub harry: harry::Harry,
    /// The characters other than Harry.
    pub chars: chars::Chars,
    /// Harry's weapon and his attack, the motor weapons' sounds.
    pub combat: crate::combat::Combat,
    pub camera: camera::Camera,
    pub events: events::Events,
    /// The light presets, the flashlight and where the light is.
    pub environment: environment::Environment,
    /// The weather the particles run.
    pub weather: environment::Weather,
    /// The world's light and fog as the rules keep them.
    pub light: environment::WorldLight,
    /// The camera's view: its world system, world to view, the projection distance, the logical screen.
    pub view: environment::View,
    pub effects: effects::Effects,
    /// The drawing's answers to the step's question to its picture (the lens flare's light in sight: effects::flare
    /// `take_answer`), the app's; none: nothing answers.
    pub answers: Option<Box<dyn effects::flare::Answers>>,
    /// The items' state the save does not keep: Harry's weapon's ammo and slot, the item picked up, the item in hand.
    pub items: items::Items,
    /// The opening movie.
    pub movie: screens::Movie,
    /// The play loop's kept values and the running event's.
    pub play: play::Play,
    /// The running map's own state from frame to frame (none for a map whose code keeps none).
    pub maps: crate::maps::MapState,
    /// The running scene's track and an event's wait for the file queue (`maps::script`).
    pub track: crate::maps::script::Track,
    /// The named-state line's memory across frames (decision LINEMEMORY): the line's own, not the game's state.
    pub named_line: crate::moments::Line,
    /// The comparison build: the ticks' rows of their steps (recorded to compare with Version 1's, never fed in);
    /// never in the shipped game.
    #[cfg(feature = "compare")]
    pub step_record: crate::clock::StepRecord,
}

impl World {
    pub fn new(data: Arc<GameData>) -> World {
        World { data, ..World::default() }
    }

    /// The game's columns the picture shows across, for what the game decides to draw alone (never a rule): with
    /// Widescreen on, the picture's own width in the game's columns (more than 320 on a screen wider than 4:3:
    /// engine::picture `wide_columns`; below native whole columns each side, `wide_extra`); else the game's screen's
    /// 320 (a run with no picture too).
    pub fn drawn_columns(&self) -> i32 {
        let [width, height] = self.screen_size;
        let columns = engine::picture::GAME_COLUMNS;
        if !self.picture.widescreen.on() || width == 0 || height == 0 {
            return columns as i32;
        }
        if self.picture.level_on(self.screen_lines).is_some() {
            // (Laid as the 4:3 that fills the picture's height would be: the most it widens by.)
            let laid = (height as u64 * 4 / 3).min(width as u64) as u32;
            return (columns + 2 * engine::picture::wide_extra(width, height, laid)) as i32;
        }
        engine::picture::wide_columns(width, height).ceil() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A version of two or three parts is read and shown in the same words; anything else is no version. In order:
    /// 1.5, 1.5.1, 1.6 (and 1.10 after 1.9: numbers, not words).
    #[test]
    fn a_version_has_two_or_three_parts() {
        let read = |words: &str| words.parse::<Version>().ok();
        for words in ["1.0", "1.5", "1.5.1", "1.6", "1.10", "12.0.34"] {
            assert_eq!(read(words).map(|v| v.to_string()).as_deref(), Some(words));
        }
        for words in ["", "1", "1.", ".5", "1.5.", "1..1", "1.5.1.2", "1.5b", "1.5-1", "v1.5", "1.5 .1", "1.70000"] {
            assert_eq!(read(words), None, "{words:?}");
        }
        let order = ["0.9", "1.0", "1.5", "1.5.1", "1.5.2", "1.5.10", "1.6", "1.9", "1.10", "2.0"].map(|words| read(words).unwrap());
        assert!(order.is_sorted_by(|a, b| a < b), "{order:?}");
    }

    /// World::default() holds every system of part 2 as its own named field.
    #[test]
    fn default_holds_every_part2_field() {
        let World { save, map, harry, chars, camera, events, environment, weather, light, view, effects, movie, play: kept, .. } =
            World::default();
        assert_eq!(save, play::Save::default());
        assert_eq!((kept.event, kept.event_play_state), (None, None), "no event, none asking for a play state");
        let _: (map::Map, harry::Harry, chars::Chars, camera::Camera) = (map, harry, chars, camera);
        let _: (events::Events, effects::Effects, screens::Movie) = (events, effects, movie);
        let _: (environment::Environment, environment::Weather, environment::WorldLight) = (environment, weather, light);
        assert_eq!((view.distance, view.screen), (224, environment::LOGICAL_SCREEN));
    }
}
