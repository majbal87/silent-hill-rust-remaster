// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Play: the in-game frame and its play states, the values the play loop keeps from frame to frame and the running
//! event's, and the save played (its record is `crate::saves::record`).

mod game_over;
mod in_game;
mod menus;
mod pause;
mod play_states;
mod save_menu;

pub(crate) use in_game::in_game;
pub(crate) use menus::load_status_screen;

use engine::named::Value;

use crate::{PlayState, World};

/// What the area change is (the process flags): a room, a map, a new game, a save loaded, a continue, a demo.
pub(crate) const ROOM_CHANGE: u32 = 1;
pub(crate) const MAP_CHANGE: u32 = 2;
pub(crate) const NEW_GAME: u32 = 4;
pub(crate) const LOAD_SAVE: u32 = 8;
pub(crate) const CONTINUE: u32 = 16;
pub(crate) const DEMO: u32 = 32;

/// The music's flags the play loop sets and tests, in `w.sound.requests.music_flags`: paused (the world stopped under a
/// still picture or a load), and flag 6.
pub(crate) const MUSIC_PAUSE: u32 = 1;
pub(crate) const MUSIC_FLAG_6: u32 = 64;

/// The session's switches, in `Play::session_flags`: a demo playing, a cutscene, no enemy appearing, switch 5 (the
/// world's time stopped; enemies ignored by the camera), the camera on a rail, a menu open, a load running.
pub(crate) const SESSION_DEMO: u32 = 2;
pub(crate) const SESSION_CUTSCENE: u32 = 8;
pub(crate) const SESSION_NO_ENEMY_SPAWN: u32 = 16;
pub(crate) const SESSION_FLAG_5: u32 = 32;
pub(crate) const SESSION_CAMERA_RAIL: u32 = 64;
pub(crate) const SESSION_MENU: u32 = 128;
pub(crate) const SESSION_LOADING: u32 = 1024;

/// The play loop's values kept from frame to frame, and the running event's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Play {
    /// The frame's time step, kept while the world stops (a menu, a message, an event has the screen).
    pub delta_time_kept: i32,
    /// The map message set: cleared each gameplay frame, counted by the map message.
    pub message_set: i32,
    /// The fade-out done and the chunks in view in.
    pub loading_done: bool,
    /// What the area change is: `ROOM_CHANGE`, `MAP_CHANGE`, `NEW_GAME`, `LOAD_SAVE`, `CONTINUE`, `DEMO`.
    pub process_flags: u32,
    /// The session's switches: `SESSION_DEMO`, `SESSION_CUTSCENE`, `SESSION_NO_ENEMY_SPAWN`, `SESSION_FLAG_5`,
    /// `SESSION_CAMERA_RAIL`, `SESSION_MENU`, `SESSION_LOADING`.
    pub session_flags: u32,
    /// The area change's transition flags, its sound pair and its loading screen.
    pub transition_flags: u32,
    pub sound_pair: u8,
    pub loading_screen: u8,
    /// The area loads since the sound pair 7.
    pub area_loads: u8,
    /// The map point Harry arrives at, the door's offset added when the point says so.
    pub arrival: Point,
    /// The event running (None: no event).
    pub event: Option<RunningEvent>,
    /// The play state the event asks for (None: it asks for none).
    pub event_play_state: Option<PlayState>,
    /// The event's parameter.
    pub event_parameter: u32,
    /// The pause's blink (the raw time, from 0).
    pub pause_blink: i32,
    /// The tip game over shows (0-14) and its picture's request in the file queue.
    pub tip_shown: u8,
    pub tip_picture: Option<u32>,
}

/// The running event: its index in the map's event table, and its values the play states and the map's code read,
/// copied from the map's records when it is picked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunningEvent {
    pub index: usize,
    pub parameter: u32,
    /// The story flag set when it is done.
    pub done_flag: i32,
    pub transition_flags: u32,
    pub map: u32,
    pub sound_pair: u8,
    pub map_point: u8,
    pub camera_rail: bool,
    /// The map's point at its parameter, and at its map point.
    pub target: Point,
    pub door: Point,
}

/// A map point's values by name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub z: i32,
    pub paper_map: u8,
    pub room_music: u8,
    pub loading_screen: u8,
    /// The first trigger parameter, a Q8 angle.
    pub heading: u8,
    /// The second: relative when 1, a step forward when 2 or more.
    pub param_1: u8,
}

/// What game over and the pause decide, by name, on their own frames.
pub(crate) fn named(w: &World, put: &mut dyn FnMut(&str, Value)) {
    match w.states.play_state {
        PlayState::GameOver => {
            put("game_over.tip", Value::Int(w.play.tip_shown as i64));
            put("game_over.continues", Value::Int(w.save_list.autosave.stats.continues as i64));
        }
        PlayState::Paused => put("pause.blink", Value::Int(w.play.pause_blink as i64)),
        _ => {}
    }
}

/// The save played: the save record (`crate::saves::record`), here where the play loop keeps it.
pub use crate::saves::{ItemSlot, Save, SavedPlace, Statistics};

#[cfg(test)]
mod tests {
    use super::*;

    /// The session switches and process flags keep the game's bit values.
    #[test]
    fn flag_values_are_the_games() {
        let session = [
            SESSION_DEMO,
            SESSION_CUTSCENE,
            SESSION_NO_ENEMY_SPAWN,
            SESSION_FLAG_5,
            SESSION_CAMERA_RAIL,
            SESSION_MENU,
            SESSION_LOADING,
        ];
        assert_eq!(session, [2, 8, 16, 32, 64, 128, 1024]);
        let process = [ROOM_CHANGE, MAP_CHANGE, NEW_GAME, LOAD_SAVE, CONTINUE, DEMO];
        assert_eq!(process, [1, 2, 4, 8, 16, 32]);
        assert_eq!((MUSIC_PAUSE, MUSIC_FLAG_6), (1, 64));
    }

    /// A new play has no switch set and a new save no item toggled.
    #[test]
    fn new_play_and_save_start_clear() {
        assert_eq!(Play::default().session_flags, 0);
        assert_eq!(Save::default().item_toggles, 0);
    }
}
