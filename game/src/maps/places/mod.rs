// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The places: one module per place with code of its own, and the place table, one row per place keyed by our place
//! name. A row holds the place's state and its hooks (what the game asks of the place's own code), each "none" where
//! the place has no such hook; a place with no row has none at all.
//!
//! Adding a place: its module, its `mod` line and its row here, and a `MapState` variant if it keeps its own values
//! from frame to frame.
//!
//! Facts: the original names a place's hooks in its file's header, a slot each (53 of them used), and one update per
//! character kind (`charaUpdateFuncs`). The rows name the ones the rules reach, each by what it does: the state made as
//! the place's file is read, the world objects' set-up (`initWorldObjects`) and update (`updateWorldObjects`), the step
//! after the camera (`func_44`), the spawn event (`npcSpawnEvent`), the light's value, the snow and rain and the
//! place's own particle step (`particleSystemUpdate`), the hand-over, the room's music (`bgmEvent`), the event
//! functions (`mapEventFuncs`), the event's wait for loads and its resume, and each character kind's update. Whose
//! anim table a character reads is no hook: the game's one switch finds it by the character's name
//! (`chars::npc::anim_table`), on every place.

pub mod map0_s00;
pub mod map0_s01;
pub mod map0_s02;
pub mod map2_s00;
pub mod map6_s00;
pub mod map6_s01;
pub mod map6_s02;
pub mod map6_s03;
pub mod map4_s01;
pub mod map4_s02;
pub mod map4_s03;
pub mod map4_s04;
pub mod map4_s05;
pub mod map5_s00;
pub mod map5_s01;
pub mod map5_s02;
pub mod map5_s03;
pub mod resort;
pub mod map6_s02_ufo;
pub mod map6_s04;
pub mod map7_s00;
pub mod map7_s01;
pub mod map7_s02;
pub mod map7_s03;
pub mod map1_s00;
pub mod map1_s01;
pub mod map1_s02;
pub mod map1_s03;
pub mod map1_s05;
pub mod map1_s06;
pub mod map2_s01;
pub mod map2_s02;
pub mod map2_s04;
pub mod map3_s00;
pub mod map3_s01;
pub mod map3_s02;
pub mod map3_s03;
pub mod map3_s04;
pub mod map3_s05;
pub mod map3_s06;

use engine::Services;
use engine::scene::Frame;

use crate::effects::snow_maps::SnowMap;
use crate::maps::shared;
use crate::{World, chars};

/// A place's own state from frame to frame, held while the place is the running one: none for a place whose module
/// keeps none (decision MAPOWN).
#[derive(Clone, Debug, Default)]
pub enum MapState {
    #[default]
    None,
    Map0S00(Box<map0_s00::State>),
    Map0S01(Box<map0_s01::State>),
    Map0S02(Box<map0_s02::State>),
    Map2S00(Box<map2_s00::State>),
    Map6S00(Box<map6_s00::State>),
    Map6S01(Box<map6_s01::State>),
    Map6S02(Box<map6_s02::State>),
    Map6S03(Box<map6_s03::State>),
    Map5S00(Box<map5_s00::State>),
    Map5S01(Box<map5_s01::State>),
    Map5S02(Box<map5_s02::State>),
    Map5S03(Box<map5_s03::State>),
    Map4S01(Box<map4_s01::State>),
    Map4S02(Box<map4_s02::State>),
    Map4S03(Box<map4_s03::State>),
    Map4S04(Box<map4_s04::State>),
    Map4S05(Box<map4_s05::State>),
    Map6S04(Box<map6_s04::State>),
    Map7S00(Box<map7_s00::State>),
    Map7S01(Box<map7_s01::State>),
    Map7S02(Box<map7_s02::State>),
    Map1S00(Box<map1_s00::State>),
    Map1S01(Box<map1_s01::State>),
    Map1S02(Box<map1_s02::State>),
    Map1S03(Box<map1_s03::State>),
    Map1S05(Box<map1_s05::State>),
    Map1S06(Box<map1_s06::State>),
    Map2S01(Box<map2_s01::State>),
    Map2S02(Box<map2_s02::State>),
    Map2S04(Box<map2_s04::State>),
    Map3S00(Box<map3_s00::State>),
    Map3S01(Box<map3_s01::State>),
    Map3S02(Box<map3_s02::State>),
    Map3S03(Box<map3_s03::State>),
    Map3S04(Box<map3_s04::State>),
    Map3S05(Box<map3_s05::State>),
    Map3S06(Box<map3_s06::State>),
}

impl MapState {
    /// The running place's `shared::Script`, for the places that keep one.
    pub fn script(&mut self) -> Option<&mut shared::Script> {
        match self {
            MapState::Map7S02(s) => Some(&mut s.script),
            MapState::Map1S00(s) => Some(&mut s.script),
            MapState::Map1S01(s) => Some(&mut s.script),
            MapState::Map1S02(s) => Some(&mut s.script),
            MapState::Map1S03(s) => Some(&mut s.script),
            MapState::Map1S05(s) => Some(&mut s.script),
            MapState::Map1S06(s) => Some(&mut s.script),
            MapState::Map2S01(s) => Some(&mut s.script),
            MapState::Map2S02(s) => Some(&mut s.script),
            MapState::Map2S04(s) => Some(&mut s.script),
            MapState::Map3S00(s) => Some(&mut s.script),
            MapState::Map3S01(s) => Some(&mut s.script),
            MapState::Map3S02(s) => Some(&mut s.script),
            MapState::Map3S03(s) => Some(&mut s.script),
            MapState::Map3S04(s) => Some(&mut s.script),
            MapState::Map3S05(s) => Some(&mut s.script),
            MapState::Map3S06(s) => Some(&mut s.script),
            MapState::Map7S01(s) => Some(&mut s.script),
            _ => None,
        }
    }

    /// The same, to read.
    pub fn script_ref(&self) -> Option<&shared::Script> {
        match self {
            MapState::Map7S02(s) => Some(&s.script),
            MapState::Map1S00(s) => Some(&s.script),
            MapState::Map1S01(s) => Some(&s.script),
            MapState::Map1S02(s) => Some(&s.script),
            MapState::Map1S03(s) => Some(&s.script),
            MapState::Map1S05(s) => Some(&s.script),
            MapState::Map1S06(s) => Some(&s.script),
            MapState::Map2S01(s) => Some(&s.script),
            MapState::Map2S02(s) => Some(&s.script),
            MapState::Map2S04(s) => Some(&s.script),
            MapState::Map3S00(s) => Some(&s.script),
            MapState::Map3S01(s) => Some(&s.script),
            MapState::Map3S02(s) => Some(&s.script),
            MapState::Map3S03(s) => Some(&s.script),
            MapState::Map3S04(s) => Some(&s.script),
            MapState::Map3S05(s) => Some(&s.script),
            MapState::Map3S06(s) => Some(&s.script),
            MapState::Map7S01(s) => Some(&s.script),
            _ => None,
        }
    }
}

/// A hook run with the world and the services.
pub type Hook = fn(&mut World, &mut Services<'_>);

/// A place's row: its name, its state, its hooks.
#[derive(Clone, Copy)]
pub struct Place {
    /// Our place name (its file's name in lower case).
    pub name: &'static str,
    /// The place's own state as its file is read.
    pub start_state: Option<fn() -> MapState>,
    /// The world objects set up as the place is entered, and updated once a frame.
    pub init_world_objects: Option<Hook>,
    pub update_world_objects: Option<Hook>,
    /// The place's step each frame after the camera follows Harry.
    pub after_camera: Option<Hook>,
    /// The spawn event, run first as a room's characters spawn.
    pub spawn: Option<Hook>,
    /// The value driving the light's transition.
    pub light_value: Option<fn(&World) -> i32>,
    /// The place's particle system runs the snow and rain by its map's shelters and rooms, with the wind's sound (else
    /// the bare step).
    pub snow_and_rain: Option<SnowMap>,
    /// The place's own particle step after its snow and rain (`starting`: the system starts afresh).
    pub particles: Option<fn(&mut World, &mut Services<'_>, bool)>,
    /// The place's own step after the effect slots, when its bit in `map_fx.systems` is set (rule half of its drawing).
    pub after_effects: Option<fn(&mut World)>,
    /// What the place's own effects look like this step, handed over.
    pub hand_over: Option<fn(&World, &mut Frame)>,
    /// The room's music for room song `room_song` (1 as the place starts, 0 each frame).
    pub room_music: Option<fn(&mut World, &mut Services<'_>, u32)>,
    /// The event function at `index` in the place's table.
    pub event: Option<fn(&mut World, &mut Services<'_>, i32)>,
    /// The running event waits for the file queue inside its tick.
    pub waits_for_loads: Option<fn(&World) -> bool>,
    /// The tick resumed in that wait; true once the event's function has ended.
    pub resume: Option<fn(&mut World, &mut Services<'_>) -> bool>,
    /// Each character kind's update on this place (no fixed count; a kind not named has none).
    pub characters: &'static [(i32, chars::Update)],
}

/// The row with no hooks: every place's default.
pub const NONE: Place = Place {
    name: "",
    start_state: None,
    init_world_objects: None,
    update_world_objects: None,
    after_camera: None,
    spawn: None,
    light_value: None,
    snow_and_rain: None,
    particles: None,
    after_effects: None,
    hand_over: None,
    room_music: None,
    event: None,
    waits_for_loads: None,
    resume: None,
    characters: &[],
};

/// The place table.
pub const PLACES: &[Place] = &[
    map0_s00::PLACE,
    map0_s01::PLACE,
    map0_s02::PLACE,
    map2_s00::PLACE,
    map6_s00::PLACE,
    map6_s01::PLACE,
    map6_s02::PLACE,
    map6_s03::PLACE,
    map5_s00::PLACE,
    map5_s01::PLACE,
    map5_s02::PLACE,
    map5_s03::PLACE,
    map4_s01::PLACE,
    map4_s02::PLACE,
    map4_s03::PLACE,
    map4_s04::PLACE,
    map4_s05::PLACE,
    map6_s04::PLACE,
    map7_s00::PLACE,
    map7_s01::PLACE,
    map7_s02::PLACE,
    map7_s03::PLACE,
    map1_s00::PLACE,
    map1_s01::PLACE,
    map1_s02::PLACE,
    map1_s03::PLACE,
    map1_s05::PLACE,
    map1_s06::PLACE,
    map2_s01::PLACE,
    map2_s02::PLACE,
    map2_s04::PLACE,
    map3_s00::PLACE,
    map3_s01::PLACE,
    map3_s02::PLACE,
    map3_s03::PLACE,
    map3_s04::PLACE,
    map3_s05::PLACE,
    map3_s06::PLACE,
    // The five places with no code of their own: each uses only shared kinds, named in its row as they land. What the
    // original's file for each holds (table.tsv overlays 14, 22, 29, 35, 45): map1_s04 the particle system, no room
    // music, no world objects; map2_s03 the snow, room music, world objects, doors jammed and locked, the first aid
    // kit and paper map pick-ups, and Kaufmann; map4_s00 and map4_s06 room music; map6_s05 room music by its
    // conditions.
    Place { name: "map1_s04", ..NONE },
    Place { name: "map2_s03", ..NONE },
    Place { name: "map4_s00", ..NONE },
    Place { name: "map4_s06", ..NONE },
    Place { name: "map6_s05", ..NONE },
];

/// The row of the place named `name`; the row with no hooks for a place with none.
pub fn place(name: &str) -> &'static Place {
    PLACES.iter().find(|p| p.name == name).unwrap_or(&NONE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row's name is its own: no place named twice, none empty.
    #[test]
    fn each_place_named_once() {
        for (i, p) in PLACES.iter().enumerate() {
            assert!(!p.name.is_empty());
            assert!(PLACES[..i].iter().all(|q| q.name != p.name), "{} named twice", p.name);
        }
    }

    /// A place found by its name; an unknown name and the shared-only places have no hooks.
    #[test]
    fn rows_by_name() {
        assert_eq!(place("map0_s00").name, "map0_s00");
        assert!(place("map0_s00").start_state.is_some());
        for name in ["", "map9", "map1_s04", "map2_s03", "map4_s00", "map4_s06", "map6_s05"] {
            let p = place(name);
            assert!(p.start_state.is_none() && p.event.is_none() && p.room_music.is_none() && p.snow_and_rain.is_none());
            assert!(p.characters.is_empty());
        }
    }
}
