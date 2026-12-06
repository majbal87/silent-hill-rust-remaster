// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map2_s04: the police station, three rooms. The front room by the door to the fog streets (the Shopping
//! district map on the wall, three pick-ups); the back room through the inner door (a save point, the shotgun, the memo
//! on the desk, the chalkboard, two pick-ups); the room at x -100 m entered from the other world's streets (a second save
//! point, two pick-ups), whose lights (presets 7 and 4) are set once each time Harry comes into its chunk.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map2_s04.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the pick-ups' places at byte 0x4AAC, 20 bytes each).
//!
//! The file's table of event functions, by their place in it: 0 a door jammed, 1 a door locked, 2 the pick-ups, 3 the
//! memo, 4 the chalkboard, 5 the Shopping district map, 6 the shotgun.

use engine::Services;

use crate::events::{self, CommonPickup};
use crate::maps::objects::{self, LyingPickup, in_chunk};
use crate::maps::pickups::{self, Pickup};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, flag};
use crate::maps::{MapState, doors, harry_in_chunk, inspect};
use crate::maths::Vector;
use crate::{World, chars, environment, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The pick-ups taken (674-680), the chalkboard seen, the Shopping district map taken (shared with map2_s00), the
/// shotgun taken (its flag named for the school's).
const SHOTGUN_SHELLS_0_TAKEN: i32 = 674;
const HANDGUN_BULLETS_0_TAKEN: i32 = 675;
const HANDGUN_BULLETS_1_TAKEN: i32 = 676;
const SHOTGUN_SHELLS_1_TAKEN: i32 = 677;
const HANDGUN_BULLETS_2_TAKEN: i32 = 678;
const HANDGUN_BULLETS_3_TAKEN: i32 = 679;
const RIFLE_SHELLS_TAKEN: i32 = 680;
const CHALKBOARD_SEEN: i32 = 145;
const MAP_TAKEN: i32 = 171;
const SHOTGUN_TAKEN: i32 = 95;

// ---- Names ----------------------------------------------------------------------------------------------------------

/// The shotgun and the shells that come with it; the Shopping district map (paper map 2).
const SHOTGUN: u8 = 162;
const SHOTGUN_SHELLS_WITH_IT: i32 = 6;
const SHOPPING_DISTRICT_MAP: i32 = 2;
/// The pictures: the memo and the chalkboard (their files), and the memo's brightness (10/32 of the picture's own).
const MEMO_PICTURE: i32 = 1932;
const CHALKBOARD_PICTURE: i32 = 1931;
const MEMO_LEVEL: u8 = 80;
/// Map messages: "There's a memo on the desk." (15-18), "There's something on it." (19-22), "There is a Shopping
/// district map. Take it?" (23), "There is a Shotgun. Take it?" (26).
const MEMO: i32 = 15;
const CHALKBOARD: i32 = 19;
const TAKE_MAP: i32 = 23;
const TAKE_SHOTGUN: i32 = 26;

/// The pick-ups by map point; a point not named is a first aid kit with no flag.
const PICKUPS: [Pickup; 7] = [
    Pickup { point: 24, kind: CommonPickup::ShotgunShells, flag: SHOTGUN_SHELLS_0_TAKEN },
    Pickup { point: 25, kind: CommonPickup::HandgunBullets, flag: HANDGUN_BULLETS_0_TAKEN },
    Pickup { point: 26, kind: CommonPickup::HandgunBullets, flag: HANDGUN_BULLETS_1_TAKEN },
    Pickup { point: 27, kind: CommonPickup::ShotgunShells, flag: SHOTGUN_SHELLS_1_TAKEN },
    Pickup { point: 28, kind: CommonPickup::HandgunBullets, flag: HANDGUN_BULLETS_2_TAKEN },
    Pickup { point: 29, kind: CommonPickup::HandgunBullets, flag: HANDGUN_BULLETS_3_TAKEN },
    Pickup { point: 30, kind: CommonPickup::RifleShells, flag: RIFLE_SHELLS_TAKEN },
];

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
];

// ---- The place's objects --------------------------------------------------------------------------------------------

/// The common pick-ups' models the place names, in the game's order: first aid kit, health drink, ampoule, bullets,
/// shells, shotgun shells; a save point's; the map on the wall's and the shotgun's.
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];
const SAVE_POINT: &str = "PAD_NEAR";
const WALL_MAP: &str = "MAP_HIDE";
const SHOTGUN_OBJECT: &str = "SHOTGUN_";
/// The common models by number: bullets, rifle shells, shotgun shells.
const BULLETS: usize = 3;
const RIFLE: usize = 4;
const SHOTGUN_SHELLS: usize = 5;
/// The objects' places and turns, the game's own whole numbers: a save point at (-60.9976, -0.8289, 20.1067) m turned
/// -100.7 degrees, the map on the wall at (-20.0, 0, 20.45) turned 180, the other save point at (-102.8699, -1.25,
/// 57.15) turned -117.55, the shotgun at (-59.484, -0.8443, 18.1517) turned -23.3.
const SAVE_POINT_0_AT: (Vector, [i16; 3]) = ([-0x3_CFF6, -3395, 0x1_41B5], [0, -1145, 0]);
const WALL_MAP_AT: (Vector, [i16; 3]) = ([-0x1_4000, 0, 0x1_4733], [0, 2048, 0]);
const SAVE_POINT_1_AT: (Vector, [i16; 3]) = ([-0x6_6DEB, -5120, 0x3_9266], [0, -1337, 0]);
const SHOTGUN_AT: (Vector, [i16; 3]) = ([-0x3_B7BE, -3458, 0x1_226D], [0, -265, 0]);

/// The front room's chunk (x from -40 to 0 m, z from 0 to 40 m), the back room's and the third's.
const FRONT_X: (i32, i32, i32, i32) = (1, -1, 0, 0);
const BACK_X: (i32, i32, i32, i32) = (1, -2, -1, -2);
const THIRD_X: (i32, i32, i32, i32) = (1, -3, -1, -3);
const FIRST_Z: (i32, i32, i32, i32) = (0, 0, -1, 1);
const THIRD_Z: (i32, i32, i32, i32) = (1, 2, -1, 2);

/// The pick-ups lying about, from the place's file: their chunks, flags, common model and place.
const LYING_PICKUPS: [LyingPickup; 7] = [
    LyingPickup { x: FRONT_X, z: FIRST_Z, taken: SHOTGUN_SHELLS_0_TAKEN, model: SHOTGUN_SHELLS, at: [-70574, -1638, 68526], turn: [0, 1183, 0] },
    LyingPickup { x: FRONT_X, z: FIRST_Z, taken: HANDGUN_BULLETS_0_TAKEN, model: BULLETS, at: [-75325, -5734, 85483], turn: [0, 1399, 0] },
    LyingPickup { x: FRONT_X, z: FIRST_Z, taken: HANDGUN_BULLETS_1_TAKEN, model: BULLETS, at: [-74301, -5734, 85237], turn: [0, 352, 0] },
    LyingPickup { x: BACK_X, z: FIRST_Z, taken: SHOTGUN_SHELLS_1_TAKEN, model: SHOTGUN_SHELLS, at: [-243015, -3338, 74833], turn: [0, 341, 0] },
    LyingPickup { x: BACK_X, z: FIRST_Z, taken: HANDGUN_BULLETS_2_TAKEN, model: BULLETS, at: [-249610, -3338, 87121], turn: [0, 1228, 0] },
    LyingPickup { x: THIRD_X, z: THIRD_Z, taken: HANDGUN_BULLETS_3_TAKEN, model: BULLETS, at: [-418611, -5734, 249282], turn: [0, 227, 0] },
    LyingPickup { x: THIRD_X, z: THIRD_Z, taken: RIFLE_SHELLS_TAKEN, model: RIFLE, at: [-402227, -5734, 249446], turn: [0, 261, 0] },
];

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The objects' models, by name in the place's list.
    pub models: Models,
    /// The third room's lights set since Harry came into its chunk.
    pub third_room_lit: bool,
}

/// The objects' models.
#[derive(Clone, Copy, Debug, Default)]
pub struct Models {
    save_point: usize,
    wall_map: usize,
    shotgun: usize,
    common: [usize; 6],
}

/// The place's name.
pub const NAME: &str = "map2_s04";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    event: Some(event),
    waits_for_loads: Some(shared::waits_for_loads),
    resume: Some(shared::resume),
    characters: CHARACTERS,
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map2S04(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map2S04(_)) {
        w.maps = MapState::Map2S04(Box::default());
    }
    match &mut w.maps {
        MapState::Map2S04(state) => state,
        _ => unreachable!(),
    }
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => pickups::take_pickup(w, s, &PICKUPS),
        3 => read_memo(w, s),
        4 => read_chalkboard(w, s),
        5 => take_shopping_district_map(w, s),
        6 => events::take_item(w, s, SHOTGUN, SHOTGUN_SHELLS_WITH_IT, SHOTGUN_TAKEN, TAKE_SHOTGUN),
        _ => {}
    }
}

// ---- Events ---------------------------------------------------------------------------------------------------------

/// The memo on the desk (the coroner's note), over its picture at 10/32 of its brightness.
fn read_memo(w: &mut World, s: &mut Services<'_>) {
    w.events.pictures.level = Some(MEMO_LEVEL);
    inspect::show_message_over_picture(w, s, MEMO_PICTURE, 0, 0, MEMO);
}

/// The chalkboard, over its picture; seen (from the event's first frame, as the game sets it each frame).
fn read_chalkboard(w: &mut World, s: &mut Services<'_>) {
    inspect::show_message_over_picture(w, s, CHALKBOARD_PICTURE, 0, 0, CHALKBOARD);
    w.save.set_story_flag(CHALKBOARD_SEEN);
}

/// The Shopping district map on the wall ("There is a Shopping district map. Take it?").
fn take_shopping_district_map(w: &mut World, s: &mut Services<'_>) {
    if pickups::take_paper_map(w, s, SHOPPING_DISTRICT_MAP, MAP_TAKEN, TAKE_MAP) {
        shared::wait_then(w, s, ask_about_map);
    }
}

/// The map's picture in: its question.
fn ask_about_map(w: &mut World, s: &mut Services<'_>) {
    pickups::ask_about_paper_map(w, s, SHOPPING_DISTRICT_MAP, TAKE_MAP);
}

// ---- World objects --------------------------------------------------------------------------------------------------

/// The place's objects named; the third room's lights not set.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let models = Models {
        save_point: map::set_model_name(w, SAVE_POINT),
        wall_map: map::set_model_name(w, WALL_MAP),
        shotgun: map::set_model_name(w, SHOTGUN_OBJECT),
        common: COMMON_MODELS.map(|name| map::set_model_name(w, name)),
    };
    let state = st(w);
    state.models = models;
    state.third_room_lit = false;
}

/// Each frame, by the 40 m chunk Harry is in: in the back room the save point and the shotgun until taken; in the front
/// room the map on the wall until taken; in the third room the other save point, its lights (presets 7 and 4) set once
/// on coming in (again after leaving its chunk); then the pick-ups not taken.
pub fn update_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    let models = st(w).models;
    if harry_in_chunk(x, -2) && in_chunk(z, FIRST_Z.0, FIRST_Z.1, FIRST_Z.2, FIRST_Z.3) {
        map::add_object(w, models.save_point, SAVE_POINT_0_AT.0, SAVE_POINT_0_AT.1);
        if !flag(w, SHOTGUN_TAKEN) {
            map::add_object(w, models.shotgun, SHOTGUN_AT.0, SHOTGUN_AT.1);
        }
    }
    if in_chunk(x, FRONT_X.0, FRONT_X.1, FRONT_X.2, FRONT_X.3) && in_chunk(z, FIRST_Z.0, FIRST_Z.1, FIRST_Z.2, FIRST_Z.3) && !flag(w, MAP_TAKEN) {
        map::add_object(w, models.wall_map, WALL_MAP_AT.0, WALL_MAP_AT.1);
    }
    if harry_in_chunk(x, -3) && harry_in_chunk(z, 2) {
        if !st(w).third_room_lit {
            environment::set_presets(w, 7, 4);
            st(w).third_room_lit = true;
        }
        map::add_object(w, models.save_point, SAVE_POINT_1_AT.0, SAVE_POINT_1_AT.1);
    } else {
        st(w).third_room_lit = false;
    }
    objects::show_pickups(w, &models.common, &LYING_PICKUPS);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::PlayState;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::maps::shared::q12;
    use crate::records::maps::Map;

    fn place_world() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w
    }

    /// Function 7 and on: none in the table, nothing happens.
    #[test]
    fn the_events() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            event(&mut w, s, 7);
            assert!(!w.harry.control_disabled);
        });
    }

    /// The chalkboard is seen from the event's first frame; the memo's picture is at 10/32 the frame it is shown.
    #[test]
    fn the_memo_and_the_chalkboard() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            w.states.play_state = PlayState::EventCall;
            event(&mut w, s, 4);
            assert!(w.save.story_flag(CHALKBOARD_SEEN));
            let mut w = place_world();
            w.states.play_state = PlayState::EventCall;
            event(&mut w, s, 3);
            assert!(!w.save.story_flag(CHALKBOARD_SEEN));
        });
    }

    /// The rooms' chunks as the game numbers them: the front room's x from -40 to 0 m, the back room's from -80 to -40,
    /// the third's from -120 to -80 and its z from 40 to 80; the pick-ups lie in their own rooms' chunks.
    #[test]
    fn the_rooms_chunks() {
        let x_in = |x: f32, c: (i32, i32, i32, i32)| in_chunk(q12(x), c.0, c.1, c.2, c.3);
        assert!(x_in(-20.0, FRONT_X) && !x_in(-60.0, FRONT_X) && !x_in(5.0, FRONT_X));
        assert!(x_in(-60.0, BACK_X) && harry_in_chunk(q12(-60.0), -2));
        assert!(x_in(-100.0, THIRD_X) && harry_in_chunk(q12(-100.0), -3) && harry_in_chunk(q12(57.0), 2));
        assert!(x_in(17.0, FIRST_Z) && !x_in(45.0, FIRST_Z) && x_in(57.0, THIRD_Z));
        for p in LYING_PICKUPS {
            assert!(in_chunk(p.at[0], p.x.0, p.x.1, p.x.2, p.x.3) && in_chunk(p.at[2], p.z.0, p.z.1, p.z.2, p.z.3));
        }
    }

    /// The third room's lights are set once on coming into its chunk, and again after leaving it.
    #[test]
    fn the_third_rooms_lights() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            init_world_objects(&mut w, s);
            w.harry.position = [q12(-100.0), 0, q12(56.0)];
            update_world_objects(&mut w, s);
            assert!(st(&mut w).third_room_lit);
            w.harry.position = [q12(-60.0), 0, q12(19.0)];
            update_world_objects(&mut w, s);
            assert!(!st(&mut w).third_room_lit);
        });
    }
}
