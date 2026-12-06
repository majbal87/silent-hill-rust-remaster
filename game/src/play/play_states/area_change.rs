// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map change and room change play states (the translation's play_states.rs:250-288).

use engine::Services;

use super::super::{MAP_CHANGE, MUSIC_PAUSE, ROOM_CHANGE, SESSION_CAMERA_RAIL, SESSION_LOADING};
use crate::{GameState, PlayState, World, effects, events, sound, states};

/// The sound pair whose area change counts the area loads from 0 and marks the session loading.
const LOADING_PAIR: u8 = 7;

/// A map change or a room change (play_states.rs:250-288): the area's loading screen, transition flags and sound
/// pair from the event, the leaving sound; the map point to arrive at (where Harry stands from the door kept, for a
/// point that says so); then the map to read (read on the loading screen), or the song and the weather changed for a
/// room; the event done, the camera
/// rail as the event says, the music paused, on to the loading screen under the motion blur.
pub(super) fn run(w: &mut World, s: &mut Services<'_>) {
    let event = w.play.event.unwrap_or_default();
    w.play.loading_screen = w.play.arrival.loading_screen;
    w.play.sound_pair = event.sound_pair;
    w.play.transition_flags = event.transition_flags;
    let leaving = w.data.sound_pairs.get(w.play.sound_pair as usize).map_or(0, |p| p[0] as i32);
    sound::request(w, s, leaving);
    w.sound.requests.leaving_sound = leaving as u16;
    if w.play.sound_pair == LOADING_PAIR {
        w.play.area_loads = 0;
        w.play.session_flags |= SESSION_LOADING;
    }
    w.play.arrival = event.target;
    if w.play.arrival.param_1 == 1 {
        let door = event.door;
        let [x, _, z] = w.harry.position;
        let (dx, dz) = (x.wrapping_sub(door.x), z.wrapping_sub(door.z));
        w.play.arrival.x = w.play.arrival.x.wrapping_add(dx);
        w.play.arrival.z = w.play.arrival.z.wrapping_add(dz);
    }
    if w.states.play_state == PlayState::LoadArea {
        // The new map's read starts here, as the original starts it here (Version 1 the same:
        // reference/v1/native/src/core/play_states.rs:258-261, world/enter.rs:429-438): Harry's keyframe set for it
        // asked for, so it is pending from the next tick's top, and his weapon in hand (map::start_map_read);
        // the new map takes over on the loading screen (map::enter_step's first step): the rest of this tick still
        // runs the leaving map, its music hook included (the in-game frame's music update after it
        // runs the hook of the map in memory; Version 1 the same: reference/v1/native/src/core/game_states.rs:125-144,
        // audio/music.rs:352-362).
        w.play.process_flags = MAP_CHANGE;
        w.save.map = event.map as i8 as i32;
        crate::map::start_map_read(w, s, w.save.map);
    } else {
        w.play.process_flags = ROOM_CHANGE;
        sound::requests::change_song(w, event.map as i32);
        let music = event.target.room_music;
        if music != 0 {
            w.weather.map_setting = (music as i32 - 1) as i8;
        }
    }
    events::set_story_flag(w, event.done_flag);
    if event.camera_rail {
        w.play.session_flags |= SESSION_CAMERA_RAIL;
    } else {
        w.play.session_flags &= !SESSION_CAMERA_RAIL;
    }
    w.sound.requests.music_flags |= MUSIC_PAUSE;
    states::set_game_state(w, GameState::LoadScreen);
    effects::motion_blur(w, s, 1);
}

#[cfg(test)]
mod tests {
    use super::super::testing::{run_state, world};
    use super::*;
    use crate::play::{Point, RunningEvent};

    /// A running event of map `map` with done flag 40, sound pair `pair`, its target and door points.
    fn event(map: u32, pair: u8, target: Point, door: Point, camera_rail: bool) -> RunningEvent {
        RunningEvent { done_flag: 40, map, sound_pair: pair, target, door, camera_rail, transition_flags: 2, ..RunningEvent::default() }
    }

    /// A room change: the loading screen of the point arrived at before, the event's sound pair and transition flags,
    /// the leaving sound from the pair, the arrival point carrying Harry's offset from the door when its param_1 is 1,
    /// the song changed to the event's map value, the weather's map setting from the target's room music less 1, the
    /// event done, the camera rail cleared, the music paused, on to the loading screen.
    #[test]
    fn a_room_change() {
        let mut w = world();
        let mut data = (*w.data).clone();
        data.sound_pairs = vec![[0, 0]; 8];
        data.sound_pairs[3] = [301, 302];
        w.data = std::sync::Arc::new(data);
        w.sound.requests.recording = true;
        w.play.arrival.loading_screen = 5;
        w.play.session_flags = SESSION_CAMERA_RAIL;
        w.harry.position = [150, 0, 260];
        let target = Point { x: 1000, z: 2000, param_1: 1, room_music: 3, loading_screen: 9, ..Point::default() };
        w.play.event = Some(event(6, 3, target, Point { x: 100, z: 200, ..Point::default() }, false));
        w.states.play_state = PlayState::LoadAreaNext;
        run_state(&mut w, PlayState::LoadAreaNext);
        assert_eq!((w.play.loading_screen, w.play.sound_pair, w.play.transition_flags), (5, 3, 2));
        assert_eq!((w.sound.requests.made.clone(), w.sound.requests.leaving_sound), (vec![301], 301));
        assert_eq!((w.play.arrival.x, w.play.arrival.z, w.play.arrival.loading_screen), (1050, 2060, 9));
        assert_eq!((w.play.process_flags, w.sound.requests.map_song), (ROOM_CHANGE, 6));
        assert_eq!(w.weather.map_setting, 2);
        assert!(crate::events::story_flag(&w, 40));
        assert_eq!(w.play.session_flags & SESSION_CAMERA_RAIL, 0);
        assert_eq!(w.sound.requests.music_flags & MUSIC_PAUSE, MUSIC_PAUSE);
        assert_eq!(w.states.game_state, GameState::LoadScreen);
        // A point with param_1 0: arrived at as it is; no room music: the weather's setting left.
        let mut w = world();
        let target = Point { x: 1000, z: 2000, ..Point::default() };
        w.weather.map_setting = 4;
        w.play.event = Some(event(0, 0, target, Point { x: 100, z: 200, ..Point::default() }, false));
        run_state(&mut w, PlayState::LoadAreaNext);
        assert_eq!((w.play.arrival.x, w.play.arrival.z, w.weather.map_setting), (1000, 2000, 4));
    }

    /// A map change: the save's map the event's, Harry's keyframe set for it asked for at once, the map left to take
    /// over on the loading screen (the leaving map runs to the tick's end: its music hook still the running map's),
    /// the camera rail switch from the event; the sound pair
    /// 7 counts the area loads from 0 and marks the session loading.
    #[test]
    fn a_map_change() {
        let mut w = world();
        w.map.name = "map0_s00".into();
        w.play.area_loads = 3;
        w.play.event = Some(event(1, 7, Point::default(), Point::default(), true));
        w.states.play_state = PlayState::LoadArea;
        run_state(&mut w, PlayState::LoadArea);
        assert_eq!((w.play.process_flags, w.save.map), (MAP_CHANGE, 1));
        assert_eq!(w.map.name, "map0_s00", "the leaving map still runs");
        assert_eq!(w.harry.keyframes.held, Some(1), "the new map's keyframe set asked for at the change");
        assert_eq!(w.play.session_flags & SESSION_CAMERA_RAIL, SESSION_CAMERA_RAIL);
        assert_eq!((w.play.area_loads, w.play.session_flags & SESSION_LOADING), (0, SESSION_LOADING));
        assert_eq!(w.states.game_state, GameState::LoadScreen);
    }
}
