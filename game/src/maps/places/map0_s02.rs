// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map map0_s02's own code: rooms off Old Silent Hill's streets, with the gasoline tank, the katana and the
//! channeling stone to take, three save points, and health drinks, a first aid kit and bullets lying about.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places.
//!
//! Facts: Version 2's maps/map0_s02.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the windows' place and names, the pick-ups' places). Its music is the
//! roads' rule it shares with six other places (game/src/maps/music.rs `town_road`, reading this file's limit tables).

use engine::Services;

use crate::effects::snow_maps::SnowMap;
use crate::environment;
use crate::events::{self, story_flag};
use crate::maps::MapState;
use crate::maps::objects::{self, ByFlag, LyingPickup, cell};
use crate::maps::pickups::{self, Pickup};
use crate::maps::places::{Hook, NONE, Place};
use crate::events::CommonPickup;
use crate::maths::Vector;
use crate::{World, map};

/// `x` in 4096ths, as the game writes it (`x * 4096` in single precision, cut toward zero).
const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The items taken here.
const KATANA_TAKEN: i32 = 56;
const GASOLINE_TANK_TAKEN: i32 = 60;
const CHANNELING_STONE_TAKEN: i32 = 144;
/// The gasoline tank's and the channeling stone's places unlocked; the story's flags that pick the windows' models and
/// the rooms' lights.
const GASOLINE_TANK_UNLOCKED: i32 = 62;
const CHANNELING_STONE_UNLOCKED: i32 = 58;
const FLAG_131: i32 = 131;
const FLAG_134: i32 = 134;
const FLAG_159: i32 = 159;

/// The items (the inventory's numbers).
const CHANNELING_STONE: u8 = 88;
const KATANA: u8 = 134;
const GASOLINE_TANK: u8 = 226;

// ---- The code's own values, read from the map's file ----------------------------------------------------------------

/// The windows' place.
const WINDOWS_AT: Vector = [q12(-100.0), 0, q12(20.0)];
/// The windows' names, "WINR" while flag 131 is set, else "WINU".
const WINDOWS: [[&str; 4]; 2] = [["WINR_0_N", "WINR_1_H", "WINR_2_H", "WINR_4_N"], ["WINU_0_N", "WINU_1_H", "WINU_2_H", "WINU_4_N"]];
/// The objects by flag: the first save point, the second with the gasoline tank, the third with the channeling stone.
const SAVE_POINT: &str = "PAD_NEAR";
const OBJECTS: &[ByFlag] = &[
    ByFlag { name: SAVE_POINT, at: [q12(-100.47), q12(-1.575), q12(22.22)], turn: [0, deg(-75.8), 0], cells: &[cell(13, 17)], needs: 0, hidden_by: 0 },
    ByFlag { name: SAVE_POINT, at: [q12(-178.08), q12(-0.705), q12(22.0298)], turn: [0, deg(12.1), 0], cells: &[cell(11, 17)], needs: 0, hidden_by: 0 },
    ByFlag { name: SAVE_POINT, at: [q12(-146.4248), q12(-0.911), q12(21.325)], turn: [0, deg(8.0), 0], cells: &[cell(12, 17)], needs: 0, hidden_by: 0 },
    ByFlag { name: "GAS_HIDE", at: [q12(-177.2998), q12(-1.2522), q12(21.125)], turn: [0, deg(-145.55), 0], cells: &[cell(11, 17)], needs: GASOLINE_TANK_UNLOCKED, hidden_by: GASOLINE_TANK_TAKEN },
    ByFlag { name: "COSMO_HI", at: [q12(-145.75), q12(-0.92), q12(18.3274)], turn: [0, deg(-55.1), 0], cells: &[cell(12, 17)], needs: CHANNELING_STONE_UNLOCKED, hidden_by: CHANNELING_STONE_TAKEN },
];
/// The katana (unturned).
const KATANA_OBJECT: (&str, Vector) = ("KATANA1_", [q12(-140.8628), q12(-0.5511), q12(62.3404)]);

/// `degrees` as an angle (4096 to a turn), the same way.
const fn deg(degrees: f32) -> i16 {
    (degrees / 360.0 * 4096.0) as i32 as i16
}

/// The common pick-ups' models, in the game's order: first aid kit, health drink, ampoule, bullets, shells, shotgun
/// shells.
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];

/// The pick-ups lying about, by map point (29-35).
const PICKUPS: [Pickup; 7] = [
    Pickup { point: 29, kind: CommonPickup::FirstAidKit, flag: 598 },
    Pickup { point: 30, kind: CommonPickup::HealthDrink, flag: 599 },
    Pickup { point: 31, kind: CommonPickup::HealthDrink, flag: 600 },
    Pickup { point: 32, kind: CommonPickup::HealthDrink, flag: 601 },
    Pickup { point: 33, kind: CommonPickup::HandgunBullets, flag: 602 },
    Pickup { point: 34, kind: CommonPickup::HealthDrink, flag: 603 },
    Pickup { point: 35, kind: CommonPickup::HealthDrink, flag: 604 },
];

/// The pick-ups lying on the ground.
const GROUND_PICKUPS: [LyingPickup; 7] = [
    LyingPickup { x: (1, -4, -1, -4), z: (0, 0, -1, 1), taken: 598, model: 0, at: [-602624, -5734, 90931], turn: [0, 910, 0] },
    LyingPickup { x: (1, -4, -1, -4), z: (0, 0, -1, 1), taken: 599, model: 1, at: [-580513, -5120, 86016], turn: [0, 329, 0] },
    LyingPickup { x: (1, -4, -1, -4), z: (0, 0, -1, 1), taken: 600, model: 1, at: [-577536, -5120, 77926], turn: [0, 227, 0] },
    LyingPickup { x: (1, -4, -1, -4), z: (0, 0, -1, 1), taken: 601, model: 1, at: [-564224, -5120, 76185], turn: [0, 329, 0] },
    LyingPickup { x: (1, -5, -1, -5), z: (0, 0, -1, 1), taken: 602, model: 3, at: [-749056, 0, 79769], turn: [0, 705, 0] },
    LyingPickup { x: (1, -3, -1, -3), z: (0, 0, -1, 1), taken: 603, model: 1, at: [-410869, -6430, 77291], turn: [0, 0, 0] },
    LyingPickup { x: (1, -3, -1, -3), z: (0, 0, -1, 1), taken: 604, model: 1, at: [-411115, -6430, 76759], turn: [0, 955, 0] },
];

// ---- The place's state ----------------------------------------------------------------------------------------------

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The katana room's lights set this visit.
    pub katana_room_lit: bool,
    /// The objects' models.
    pub models: Vec<usize>,
    pub window_models: [[usize; 4]; 2],
    pub katana_model: usize,
    pub common_models: [usize; 6],
}

/// The place's name.
pub const NAME: &str = "map0_s02";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    snow_and_rain: Some(SnowMap::Map0S02),
    event: Some(event),
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map0S02(Box::default())
}

/// The place's state (made at its start values if the place's file read has not made it).
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map0S02(_)) {
        w.maps = MapState::Map0S02(Box::default());
    }
    match &mut w.maps {
        MapState::Map0S02(state) => state,
        _ => unreachable!(),
    }
}

fn flag(w: &World, f: i32) -> bool {
    story_flag(w, f)
}

// ---- The event functions ---------------------------------------------------------------------------------------------

/// The place's event function `index` (its place in the file's list: 0 and 1 name none, 3 no event of the table calls).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        2 => pickups::take_pickup(w, s, &PICKUPS),
        4 => events::take_item(w, s, GASOLINE_TANK, 1, GASOLINE_TANK_TAKEN, 19),
        5 => events::take_item(w, s, KATANA, 1, KATANA_TAKEN, 20),
        6 => events::take_item(w, s, CHANNELING_STONE, 1, CHANNELING_STONE_TAKEN, 21),
        _ => {}
    }
}

// ---- World objects ---------------------------------------------------------------------------------------------------

/// The place's objects named: the katana room not lit yet; the rooms' lights (presets 7 and 4) when flag 159 is set and
/// 131 not; the windows' two sets, the objects by flag, the katana, the common pick-ups' models.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    st(w).katana_room_lit = false;
    if !flag(w, FLAG_131) && flag(w, FLAG_159) {
        environment::set_presets(w, 7, 4);
    }
    let window_models = WINDOWS.map(|set| set.map(|name| map::set_model_name(w, name)));
    let models = objects::name_models(w, OBJECTS);
    let katana_model = map::set_model_name(w, KATANA_OBJECT.0);
    let common_models = COMMON_MODELS.map(|name| map::set_model_name(w, name));
    let state = st(w);
    state.window_models = window_models;
    state.models = models;
    state.katana_model = katana_model;
    state.common_models = common_models;
}

/// Each frame, by the 40 m chunk Harry is in: a save point in each of three rooms; with the first the four windows; with
/// the second the gasoline tank once unlocked, until taken; with the third the channeling stone the same way. In the
/// katana's room its lights once a visit, unless flag 159 is set without 134, and the katana until taken. Then the
/// pick-ups not taken.
pub fn update_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    let in_cell = |x_chunk: i32, z_pair: (i32, i32, i32, i32)| objects::in_chunk(x, 1, x_chunk, -1, x_chunk) && objects::in_chunk(z, z_pair.0, z_pair.1, z_pair.2, z_pair.3);
    const FIRST: (i32, i32, i32, i32) = (0, 0, -1, 1);
    let models = st(w).models.clone();
    objects::show_by_flag(w, &models, OBJECTS);
    if in_cell(-3, FIRST) {
        let set = !flag(w, FLAG_131) as usize;
        let windows = st(w).window_models[set];
        for model in windows {
            map::add_object(w, model, WINDOWS_AT, [0, 0, 0]);
        }
    }
    if in_cell(-4, (1, 2, -1, 2)) {
        if !st(w).katana_room_lit && (flag(w, FLAG_134) || !flag(w, FLAG_159)) {
            environment::set_presets(w, 13, 13);
            st(w).katana_room_lit = true;
        }
        if !flag(w, KATANA_TAKEN) {
            let model = st(w).katana_model;
            map::add_object(w, model, KATANA_OBJECT.1, [0, 0, 0]);
        }
    }
    let common = st(w).common_models;
    objects::show_pickups(w, &common, &GROUND_PICKUPS);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::records::maps::Map;

    fn rooms_world() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w
    }

    /// The event table of the file: pick-ups 2, the gasoline tank 4, the katana 5, the channeling stone 6; 0, 1, 3, none.
    #[test]
    fn the_events() {
        with_services(Path::new("/nonexistent"), |s| {
            for index in [0, 1, 3, 7] {
                let mut w = rooms_world();
                event(&mut w, s, index);
                assert!(!w.harry.control_disabled, "function {index} does nothing");
            }
        });
    }

    /// The rooms' cells as the game's chunk numbers name them: the first save point's chunk -3 (x from -120 to -80 m) is
    /// cell 13, the second's -5 cell 11, the third's -4 cell 12.
    #[test]
    fn the_rooms_cells() {
        let mut w = rooms_world();
        w.harry.position = [-100 * 4096, 0, 10 * 4096];
        assert_eq!(objects::harry_cell(&w), cell(13, 17));
        w.harry.position = [-170 * 4096, 0, 10 * 4096];
        assert_eq!(objects::harry_cell(&w), cell(11, 17));
        w.harry.position = [-140 * 4096, 0, 10 * 4096];
        assert_eq!(objects::harry_cell(&w), cell(12, 17));
    }
}
