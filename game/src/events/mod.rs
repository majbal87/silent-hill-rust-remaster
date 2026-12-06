// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map's events: what starts them near Harry and how they run.
//!
//! A map event is a function of the map's module the play state runs every frame while it runs: each frame it runs
//! the case of its step (the play state's counters, `w.states.play_steps`), and the commands it calls wait by
//! returning without moving the step and finish by moving it on. Counter 0 is the event's step; a command given `sub`
//! moves counter 1 instead (the sub-steps of a command that runs several). The maths, branches, order and values are
//! the translation's (event/triggers.rs, steps.rs, places.rs, actors.rs, camera.rs, doors.rs); the event table and
//! the map's points are the map's converted record (decision MAPDATA).

mod actors;
mod camera;
mod doors;
mod items;
mod messages;
mod places;
pub(crate) mod screen;
mod steps;
mod triggers;

use engine::Services;

use crate::World;

pub use actors::{
    AnimCommand, Walker, animate, play_to_end, set_waypoint, unlock_and_play_to_end, walk_character, walk_character_on,
    walk_harry,
};
pub use camera::{look_camera, look_camera_along, move_camera, move_camera_along};
pub use doors::{DoorMessage, door_jammed, door_locked, door_unlocked};
pub use items::{CommonPickup, ItemCommand, item_command, stop_time_near_the_living, take_common_item, take_item};
#[cfg(test)]
pub(crate) use items::testing as items_testing;
pub use messages::{MapMessage, draw_map_message, set_silent_yes, show_message, show_message_with_sound, show_spoken_message};
pub use places::{place_harry, put_harry_on_ground};
pub use screen::{
    BORDERS_ALL_IN, BORDERS_GONE, BORDERS_IN_START, BORDERS_NONE, BORDERS_OUT_START, BORDERS_SHOWN, BORDERS_SLIDING_IN,
    BORDERS_SLIDING_OUT, Borders, EventPictures, FADE_AUTO, FADE_BLACK, FADE_CUTSCENE_BORDERS, FADE_SCREEN_BORDERS,
    FADE_START, FADE_WAIT, FADE_WHITE, PictureCommand, borders_gone, borders_shown, cross_fade_pictures, draw_picture,
    draw_picture_part, draw_picture_sprites, draw_read_picture, fade_in_picture, fade_out_picture, hide_borders, picture, read_picture, screen_fade, show_borders,
    update_borders,
};
pub use steps::{
    advance_cutscene_timer, branch_on_flag, next_step, reset_tween, set_step, tween_linear, wait, wait_until_harry_stops,
};
pub use triggers::{facing_in_turned_box, facing_point, in_turned_box, map_point, use_item_here};

/// The events' own state.
#[derive(Clone, Debug, Default)]
pub struct Events {
    /// The point an eighth of a metre ahead of Harry the facing trigger measures from, and the tick it was found at.
    pub(crate) ahead: [i32; 2],
    pub(crate) ahead_tick: i32,
    /// The item events Harry stands in this frame: each its item and its event's place in the map's table, in the
    /// table's order.
    pub(crate) item_triggers: Vec<ItemTrigger>,
    /// The item Harry used this frame (0: none), and the one used last.
    pub used_item: u8,
    pub last_used_item: u8,
    /// The tweens' timers, by the tween's number.
    pub(crate) tweens: Vec<i32>,
    /// The paths the events give Harry and another character.
    pub harry_path: Waypoints,
    pub character_path: Waypoints,
    /// A character's walk along its path: the waypoint walked to, the heading to it and the distance to it last
    /// frame.
    pub(crate) character_walk: CharacterWalk,
    /// The map message shown: its layout, its rollout, its choice, its timer and voice.
    pub message: MapMessage,
    /// The cutscene borders: their step and how far in they are.
    pub borders: Borders,
    /// The still pictures an event shows.
    pub pictures: EventPictures,
}

/// An item event Harry stands in: the item it needs and its event's place in the map's table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ItemTrigger {
    pub item: u8,
    pub event: usize,
}

/// A path an event gives: its waypoints (x, y, z; 4096ths of a metre) and the heading to face at its end (one for the
/// whole path).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Waypoints {
    pub points: Vec<[i32; 3]>,
    pub heading: i16,
}

/// A character's walk along its path (the map's own values of it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CharacterWalk {
    pub point: i16,
    pub heading: i16,
    pub distance: i32,
}

/// The triggers checked: the event to run picked and written to `w.play` (`no_button`: no button events this frame).
pub fn run_triggers(w: &mut World, _s: &mut Services<'_>, no_button: bool) {
    triggers::update(w, no_button);
}

/// The event running, one frame's work.
pub fn run_event(_w: &mut World, _s: &mut Services<'_>) {}

/// Whether story flag `flag` is set in the save.
pub(crate) fn story_flag(w: &World, flag: i32) -> bool {
    w.save.story_flag(flag)
}

/// Sets story flag `flag` in the save.
pub(crate) fn set_story_flag(w: &mut World, flag: i32) {
    w.save.set_story_flag(flag);
}

/// What the events' tests share: a world on map0_s00 with its first events and points as the map's file holds them.
#[cfg(test)]
pub(crate) mod testing {
    use std::sync::Arc;

    use crate::records::maps::{Event, Map, Point};
    use crate::{GameData, World};

    /// An event of the table.
    #[allow(clippy::too_many_arguments)]
    pub fn event(needed_flag: i16, done_flag: i16, trigger: i8, start: u8, point: u8, play_state: u8, parameter: u8) -> Event {
        Event { needed_flag, done_flag, trigger, start, point, play_state, parameter, ..Event::default() }
    }

    /// A point of the map.
    pub fn point(x: i32, z: i32, parameter_0: u8, parameter_1: u8) -> Point {
        Point { x, z, parameter_0, parameter_1, ..Point::default() }
    }

    /// map0_s00's first events as its file holds them (entries 0-8; entry 4 facing in a turned box on the button,
    /// entry 7 setting flag 12 only, entry 8 an exclusive turned box), entry 33 (the map change), and its points 0-16
    /// (points 0, 5 and 7-14 as the file holds them, the others at 0).
    pub fn map0_s00() -> Map {
        let mut events = vec![
            event(0, 1, 0, 0, 0, 10, 2),
            event(0, 2, 1, 0, 7, 10, 3),
            event(0, 2, 1, 0, 8, 10, 4),
            event(0, 2, 1, 0, 9, 10, 5),
            event(0, 2, 3, 2, 5, 10, 5),
            event(2, 3, 0, 0, 0, 4, 16),
            event(3, 4, 0, 0, 0, 10, 6),
            event(4, 12, 4, 1, 10, 11, 0),
            event(12, 13, 4, 1, 11, 10, 7),
        ];
        for e in &mut events[..5] {
            e.transition_flags = 1;
        }
        let mut change = event(26, 0, 0, 0, 0, 5, 4);
        change.map = 1;
        events.resize(33, event(0, 0, 0, 0, 0, 0, 0));
        // The made-up entries between never start (they need flag 999).
        for e in &mut events[9..33] {
            e.needed_flag = 999;
        }
        events.push(change);
        let mut points = vec![Point::default(); 17];
        points[0] = Point { x: -25395, z: 657408, paper_map: 1, room_music: 0, loading_screen: 1, parameter_0: 128, parameter_1: 0 };
        points[5] = point(123289, 630784, 192, 12);
        points[7] = point(-40960, 589824, 8, 4);
        points[8] = point(16384, 589824, 48, 4);
        points[9] = point(86016, 589824, 20, 4);
        points[10] = point(-253952, 368640, 128, 96);
        points[11] = point(-253952, 409600, 0, 96);
        points[12] = point(-274432, 471040, 192, 104);
        points[13] = point(-86016, 491520, 64, 200);
        points[14] = point(-253952, 516096, 224, 128);
        Map { name: "map0_s00".into(), events, points, ..Map::default() }
    }

    /// A world on `map` with the game's sine table, at 30 frames a second.
    pub fn world(map: Map) -> World {
        let mut d = GameData { sine: crate::chars::testing::sine(), ..GameData::default() };
        d.maps.maps = vec![map];
        let mut w = World::new(Arc::new(d));
        w.map.name = "map0_s00".into();
        w.clock.delta_time = 136;
        w.clock.delta_time_raw = 136;
        w
    }
}
