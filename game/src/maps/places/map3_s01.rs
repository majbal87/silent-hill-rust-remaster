// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map3_s01: the hospital in the fog, its other floors. The shattered vial and the liquid emptied into the
//! Plastic bottle; the Plastic bottle, the two maps and the Basement key to take; the basement door opened with the key;
//! the generator, which hums in its room while on; the newspaper with its article clipped out; the first elevator. The
//! lights by the 40 m chunk Harry is in (the elevator car's lamp hung under its ceiling).
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map3_s01.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the places the code reads). The rooms' music is
//! the shared rule (`maps::music`, hospital_fog).
//!
//! The file's table of event functions, by their place in it: 0 a door jammed, 1 a door locked, 2 a pick-up, 3 the first
//! aid kit, 4 the basement door, 5 the elevator, 6 the vial looked at, 7 the bottle filled, 8 the bottle taken, 9 the
//! hospital map, 10 the basement map, 11 the Basement key, 12 the generator's switch, 13 the newspaper, 14 the generator
//! on.

use engine::Services;

use crate::environment::{self, Attachment};
use crate::events::{
    self, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_START, FADE_WAIT, ItemCommand, PictureCommand, Walker, set_story_flag,
};
use crate::maps::doors::{self, KeyUse};
use crate::maps::elevator;
use crate::maps::inspect;
use crate::maps::objects::in_chunk;
use crate::maps::pickups::{self, BEND_DOWN, Pickup, STAND_UP};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_play, deg, flag, next_step, q8, q12, step};
use crate::maps::{MapState, harry_in_chunk};
use crate::maths::Vector;
use crate::sound::requests;
use crate::{World, chars, harry, input, items, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The first aid kit by the save point taken, the newspaper read, the vial looked at, the Plastic bottle and the liquid
/// taken, the two maps and the Basement key taken, the generator on, the health drink taken; the marks on the map: the
/// basement door's, and the two set by trying the doors of the second and third floors' halls (the game's names for them
/// are another map's): with both the elevator car shows its plate with a fourth button.
const FIRST_AID_KIT_TAKEN: i32 = 199;
const NEWSPAPER_READ: i32 = 203;
const VIAL_SEEN: i32 = 204;
const BOTTLE_TAKEN: i32 = 205;
const LIQUID_TAKEN: i32 = 206;
const HOSPITAL_MAP_TAKEN: i32 = 207;
const BASEMENT_MAP_TAKEN: i32 = 208;
const BASEMENT_KEY_TAKEN: i32 = 209;
const BASEMENT_DOOR_OPEN: i32 = 210;
const GENERATOR_ON: i32 = 211;
const DRINK_TAKEN: i32 = 681;
const BASEMENT_DOOR_MARK: i32 = 1449;
const PREP_ROOM_ARROW: i32 = 1552;
const CORRIDOR_ARROWS: i32 = 1558;

// ---- Names ----------------------------------------------------------------------------------------------------------

/// Items: the Basement key, the Plastic bottle, the unknown liquid.
const BASEMENT_KEY: u8 = 73;
const PLASTIC_BOTTLE: u8 = 101;
const UNKNOWN_LIQUID: u8 = 102;
/// The paper maps: the hospital's basement, the hospital.
const BASEMENT_MAP: i32 = 16;
const HOSPITAL_MAP: i32 = 17;
/// Pictures: the shattered vial, the newspaper.
const VIAL_PICTURE: i32 = 1942;
const NEWSPAPER_PICTURE: i32 = 1916;
/// Map messages: "A glass vial lies shattered.", "The remaining liquid is emptied into the Plastic bottle.", "There is
/// a Plastic bottle. Take it?", "There is a Hospital map. Take it?", "There is a Hospital basement map. Take it?",
/// "There is a Basement key. Take it?", "The in-house generator powers elevators, ICUs and operating rooms only." (then
/// "Do you want to press the switch?"), "The generator is on.", "Used the Basement key.", "There is a newspaper.".
const VIAL_LINE: i32 = 16;
const EMPTIED_LINE: i32 = 18;
const BOTTLE_LINE: i32 = 21;
const HOSPITAL_MAP_LINE: i32 = 22;
const BASEMENT_MAP_LINE: i32 = 23;
const BASEMENT_KEY_LINE: i32 = 24;
const GENERATOR_LINE: i32 = 25;
const GENERATOR_ON_LINE: i32 = 27;
const KEY_USED_LINE: i32 = 28;
const NEWSPAPER_LINE: i32 = 36;
/// Sounds: a paper picked up, the liquid poured, the generator's switch, the generator starting and humming.
const PAPER: i32 = 1308;
const POURED: i32 = 1493;
const SWITCH: i32 = 1494;
const GENERATOR_STARTS: i32 = 1495;
const GENERATOR_HUMS: i32 = 1503;

/// The basement door's key.
const BASEMENT_DOOR: KeyUse = KeyUse { key: BASEMENT_KEY, message: KEY_USED_LINE, flags: &[BASEMENT_DOOR_MARK, BASEMENT_DOOR_OPEN] };
/// The health drink, by map point.
const PICKUPS: [Pickup; 1] = [Pickup { point: 101, kind: CommonPickup::HealthDrink, flag: DRINK_TAKEN }];

// ---- The code's own values, read from the place's file --------------------------------------------------------------

/// Where sounds play: the liquid, the generator's switch, the newspaper, the generator.
const LIQUID_PLACE: Vector = [579_993, -409, 84_992];
const SWITCH_PLACE: Vector = [575_488, -2048, -84_377];
const NEWSPAPER_PLACE: Vector = [252_805, -3276, 411_688];
const GENERATOR_PLACE: Vector = [576_716, -4915, -81_920];
/// The health drink's place.
const DRINK_PLACE: Vector = [80_691, -3686, 245_555];

// ---- The place's objects --------------------------------------------------------------------------------------------

/// The models' names.
const BOTTLE: &str = "BOT_HIDE";
const MAP_ON_WALL: &str = "MAP_HIDE";
const KEY: &str = "KEY_HIDE";
const CAR_PLATES: [&str; 2] = ["BT3_HIDE", "BT4_HIDE"];
const CAR_DOORS: [&str; elevator::DOORS] = ["DR1L_HID", "DR1R_HID", "DR3L_HID", "DR3R_HID", "DR2L_HID", "DR2R_HID"];
const EMPTY_FRAME: &str = "MAP2_HID";
const SAVE_POINT: &str = "PAD_NEAR";
const FIRST_AID_KIT: &str = "AIDKIT_N";
const DRINK: &str = "DRINK_NE";

const BOTTLE_AT: Vector = [q12(20.3), 0, q12(59.25)];
const BASEMENT_MAP_AT: (Vector, [i16; 3]) = ([q12(60.0), 0, q12(60.0)], [0, deg(9.7), 0]);
const KEY_AT: (Vector, [i16; 3]) = ([q12(100.3), 0, q12(58.9)], [0, deg(72.8), 0]);
const CAR_AT: Vector = [q12(59.1), 0, q12(19.1)];
const SAVE_POINT_AT: (Vector, [i16; 3]) = ([q12(26.0), q12(-1.0198), q12(144.5498)], [0, deg(163.8), 0]);
const WALL_MAP_AT: (Vector, [i16; 3]) = ([q12(24.6), q12(-1.56), q12(143.16)], [0, deg(180.0), 0]);
const FIRST_AID_KIT_AT: (Vector, [i16; 3]) = ([q12(27.6), q12(-0.45), q12(143.6)], [0, deg(-90.0), 0]);

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (11, chars::Update::Creeper),
];

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// Which room's lights are set: 0 none yet, 1 to 6 by room.
    pub lights_for: u8,
    /// The generator's sound: 0 to start, 1 humming.
    pub generator_sound: u8,
    /// The objects' models, by name in the place's list.
    pub models: Models,
}

/// The objects' models.
#[derive(Clone, Copy, Debug, Default)]
pub struct Models {
    bottle: usize,
    map_on_wall: usize,
    empty_frame: usize,
    key: usize,
    car_plates: [usize; 2],
    car_doors: [usize; elevator::DOORS],
    save_point: usize,
    first_aid_kit: usize,
    drink: usize,
}

/// The place's name.
pub const NAME: &str = "map3_s01";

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
    MapState::Map3S01(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map3S01(_)) {
        w.maps = MapState::Map3S01(Box::default());
    }
    match &mut w.maps {
        MapState::Map3S01(state) => state,
        _ => unreachable!(),
    }
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => pickups::take_pickup(w, s, &PICKUPS),
        3 => events::take_common_item(w, s, CommonPickup::FirstAidKit, FIRST_AID_KIT_TAKEN),
        4 => doors::use_key(w, s, &BASEMENT_DOOR),
        5 => elevator::run(w, s, &elevator::FIRST_HOSPITAL),
        6 => look_at_vial(w, s),
        7 => fill_bottle(w, s),
        8 => events::take_item(w, s, PLASTIC_BOTTLE, 1, BOTTLE_TAKEN, BOTTLE_LINE),
        9 => take_hospital_map(w, s),
        10 => take_basement_map(w, s),
        11 => events::take_item(w, s, BASEMENT_KEY, 1, BASEMENT_KEY_TAKEN, BASEMENT_KEY_LINE),
        12 => press_generator_switch(w, s),
        13 => read_newspaper(w, s),
        14 => generator_is_on(w, s),
        _ => {}
    }
}

/// The hospital map on the wall.
fn take_hospital_map(w: &mut World, s: &mut Services<'_>) {
    if pickups::take_paper_map(w, s, HOSPITAL_MAP, HOSPITAL_MAP_TAKEN, HOSPITAL_MAP_LINE) {
        shared::wait_then(w, s, ask_about_hospital_map);
    }
}

fn ask_about_hospital_map(w: &mut World, s: &mut Services<'_>) {
    pickups::ask_about_paper_map(w, s, HOSPITAL_MAP, HOSPITAL_MAP_LINE);
}

/// The basement map.
fn take_basement_map(w: &mut World, s: &mut Services<'_>) {
    if pickups::take_paper_map(w, s, BASEMENT_MAP, BASEMENT_MAP_TAKEN, BASEMENT_MAP_LINE) {
        shared::wait_then(w, s, ask_about_basement_map);
    }
}

fn ask_about_basement_map(w: &mut World, s: &mut Services<'_>) {
    pickups::ask_about_paper_map(w, s, BASEMENT_MAP, BASEMENT_MAP_LINE);
}

// ---- The vial and the liquid ----------------------------------------------------------------------------------------

fn fade_auto(w: &mut World, out: bool) {
    events::screen_fade(w, FADE_AUTO, out, FADE_BLACK, 0, false);
}

/// Steps 0 and 1 of what starts by stopping Harry.
fn stop_harry(w: &mut World, s: &mut Services<'_>, now: i32) {
    if now == 0 {
        harry::freeze(w, s);
        next_step(w);
    }
    events::wait_until_harry_stops(w);
}

/// The shattered vial: Harry stops (its picture loading) and bends down; the screen fades out, the picture comes up, "A
/// glass vial lies shattered." over it, fades out and back to the room; Harry stands up and is free; the vial seen.
pub fn look_at_vial(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                events::picture(w, s, PictureCommand::Read, VIAL_PICTURE, false);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, BEND_DOWN),
        3 | 4 => {
            if now == 3 {
                events::screen_fade(w, FADE_START, true, FADE_BLACK, 0, false);
                next_step(w);
            }
            events::picture(w, s, PictureCommand::AwaitRead, 0, false);
        }
        5 => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false),
        6 => {
            events::draw_picture(w, s);
            fade_auto(w, false);
        }
        7 => {
            events::draw_picture(w, s);
            events::show_message(w, s, false, VIAL_LINE, 0, 0, 0, false);
        }
        8 => {
            events::draw_picture(w, s);
            fade_auto(w, true);
        }
        9 => fade_auto(w, false),
        10 => events::play_to_end(w, Walker::Harry, STAND_UP),
        _ => {
            back_to_play(w, s, 0);
            set_story_flag(w, VIAL_SEEN);
        }
    }
}

/// The Plastic bottle used on the liquid: Harry stops and bends down, the liquid poured, "The remaining liquid is
/// emptied into the Plastic bottle."; Harry stands up and is free, the bottle swapped for the unknown liquid.
pub fn fill_bottle(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => stop_harry(w, s, now),
        2 => events::play_to_end(w, Walker::Harry, BEND_DOWN),
        3 | 4 => {
            if now == 3 {
                requests::play_at(w, s, POURED, LIQUID_PLACE, q8(0.5), 0);
                next_step(w);
            }
            events::show_message(w, s, false, EMPTIED_LINE, 0, 0, 0, false);
        }
        5 => events::play_to_end(w, Walker::Harry, STAND_UP),
        _ => {
            back_to_play(w, s, 0);
            set_story_flag(w, LIQUID_TAKEN);
            items::inventory::remove(w, PLASTIC_BOTTLE, 1);
            events::item_command(w, s, ItemCommand::Add, UNKNOWN_LIQUID, 1, false);
        }
    }
}

// ---- The generator and the newspaper --------------------------------------------------------------------------------

/// The generator, while off: Harry stops, "The in-house generator powers elevators, ICUs and operating rooms only. Do
/// you want to press the switch?" (yes chosen silently); yes: the switch's sound, the generator starts, on and humming,
/// 2.5 s, again on and humming; then (or on no) Harry free. While on, the controller rumbles (144).
pub fn press_generator_switch(w: &mut World, s: &mut Services<'_>) {
    const PRESS: i32 = 3;
    let now = step(w);
    match now {
        0 | 1 => stop_harry(w, s, now),
        2 => {
            events::set_silent_yes(w, true);
            events::show_message(w, s, true, GENERATOR_LINE, PRESS, -1, 0, false);
        }
        PRESS | 4 => {
            if now == PRESS {
                requests::play_at(w, s, SWITCH, SWITCH_PLACE, q8(0.5), 0);
                requests::request(w, s, GENERATOR_STARTS);
                set_story_flag(w, GENERATOR_ON);
                st(w).generator_sound = 1;
                next_step(w);
            }
            events::wait(w, q12(2.5), false);
        }
        _ => {
            if now == 5 {
                set_story_flag(w, GENERATOR_ON);
                st(w).generator_sound = 1;
                next_step(w);
            }
            back_to_play(w, s, 0);
        }
    }
    if flag(w, GENERATOR_ON) {
        crate::input::feel::because(w, crate::input::feel::Cause::Machine); // the controller feel's note
        input::rumble(w, 144);
    }
}

/// The generator, once on: Harry stops, "The generator is on.", Harry free; the controller rumbles (96) all along.
pub fn generator_is_on(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => stop_harry(w, s, now),
        2 => events::show_message(w, s, false, GENERATOR_ON_LINE, 0, 0, 0, false),
        _ => back_to_play(w, s, 0),
    }
    crate::input::feel::because(w, crate::input::feel::Cause::Machine); // the controller feel's note
    input::rumble(w, 0x60);
}

/// The newspaper: a paper's sound the first frame, "There is a newspaper. This article's been clipped out..." over its
/// picture; the newspaper read.
pub fn read_newspaper(w: &mut World, s: &mut Services<'_>) {
    if w.states.play_steps[1] == 0 {
        requests::play_at(w, s, PAPER, NEWSPAPER_PLACE, q8(0.5), 0);
    }
    inspect::show_message_over_picture(w, s, NEWSPAPER_PICTURE, 0, 0, NEWSPAPER_LINE);
    set_story_flag(w, NEWSPAPER_READ);
}

// ---- World objects --------------------------------------------------------------------------------------------------

/// The place's objects named; no room's lights set, the generator's sound to start; the elevator's six doors where they
/// stand (at z 19.1 m).
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let models = Models {
        bottle: map::set_model_name(w, BOTTLE),
        map_on_wall: map::set_model_name(w, MAP_ON_WALL),
        empty_frame: map::set_model_name(w, EMPTY_FRAME),
        key: map::set_model_name(w, KEY),
        car_plates: CAR_PLATES.map(|name| map::set_model_name(w, name)),
        car_doors: CAR_DOORS.map(|name| map::set_model_name(w, name)),
        save_point: map::set_model_name(w, SAVE_POINT),
        first_aid_kit: map::set_model_name(w, FIRST_AID_KIT),
        drink: map::set_model_name(w, DRINK),
    };
    let state = st(w);
    state.lights_for = 0;
    state.generator_sound = 0;
    state.models = models;
    state.script.elevator.door_z = [CAR_AT[2]; elevator::DOORS];
}

/// Room `room`'s lights set once on coming in: presets `off` and `on`, the flashlight off if `dark`.
fn lights(w: &mut World, room: u8, off: i32, on: i32, dark: bool) {
    if st(w).lights_for != room {
        environment::set_presets(w, off, on);
        if dark {
            w.environment.flashlight_off(&mut w.save.item_toggles);
        }
        st(w).lights_for = room;
    }
}

/// Each frame, by where Harry is (x, z in m): the Plastic bottle until taken (0 to 40, 40 to 80); the basement map until
/// taken (40 to 80, 40 to 80); the Basement key until taken (80 to 120, 40 to 80). The lights, each set once on coming
/// in: presets 7 and 4, the flashlight off (40 to 80, -40 to 0); presets 13, the flashlight off ((0 to 40, -40 to 0) or
/// (80 to 120, 0 to 40)); presets 2 ((0 to 40, 0 to 40), (-40 to 0, 0 to 40), (-40 to 0, -40 to 0)). In the elevator car
/// (40 to 80, 0 to 40): presets 4 and the lamp hung at (59.1, -3, 19.1) m pointing down at 0.7, no flare, the doors put
/// back at z 19.1 m; then each frame its six door halves and its button plate (the one with a fourth button once both
/// marks are set). In the generator's room (120 to 160, -40 to 0) while it is on: started, then humming at its place; out
/// of the room it stops. The save point, the hospital map (until taken, then its empty frame) and the first aid kit
/// (until taken) (0 to 40, 120 to 160); the health drink until taken (0 to 40, 40 to 80).
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    let x_in = |chunk: i32| harry_in_chunk(x, chunk);
    let z_in = |chunk: i32| harry_in_chunk(z, chunk);
    let x_first = in_chunk(x, 0, 0, -1, 1);
    let z_first = in_chunk(z, 0, 0, -1, 1);
    let x_minus_first = in_chunk(x, 1, -1, 0, 0);
    let z_minus_first = in_chunk(z, 1, -1, 0, 0);
    let models = st(w).models;

    if x_first && z_in(2) && !flag(w, BOTTLE_TAKEN) {
        map::add_object(w, models.bottle, BOTTLE_AT, [0; 3]);
    }
    if x_in(2) && z_in(2) && !flag(w, BASEMENT_MAP_TAKEN) {
        map::add_object(w, models.map_on_wall, BASEMENT_MAP_AT.0, BASEMENT_MAP_AT.1);
    }
    if x_in(3) && z_in(2) && !flag(w, BASEMENT_KEY_TAKEN) {
        map::add_object(w, models.key, KEY_AT.0, KEY_AT.1);
    }
    if x_in(2) && z_minus_first {
        lights(w, 1, 7, 4, true);
    }
    if (x_first && z_minus_first) || (x_in(3) && z_first) {
        lights(w, 2, 13, 13, true);
    }
    if x_first && z_first {
        lights(w, 3, 2, 2, false);
    }
    if x_in(2) && z_first {
        elevator_car(w, &models);
    }
    if x_minus_first && z_first {
        lights(w, 5, 2, 2, false);
    }
    if x_minus_first && z_minus_first {
        lights(w, 6, 2, 2, false);
    }
    if x_in(4) && z_minus_first {
        if flag(w, GENERATOR_ON) {
            if st(w).generator_sound == 0 {
                requests::request(w, s, GENERATOR_HUMS);
                st(w).generator_sound = 1;
            } else if st(w).generator_sound == 1 {
                requests::update_with_falloff(w, s, GENERATOR_STARTS, GENERATOR_PLACE, 0x80, q12(16.0), 0);
                requests::update_with_falloff(w, s, GENERATOR_HUMS, GENERATOR_PLACE, 0x80, q12(16.0), 0);
            }
        }
    } else if st(w).generator_sound == 1 {
        requests::stop(w, s, GENERATOR_STARTS);
        requests::stop(w, s, GENERATOR_HUMS);
        st(w).generator_sound = 0;
    }
    if x_first && z_in(4) {
        map::add_object(w, models.save_point, SAVE_POINT_AT.0, SAVE_POINT_AT.1);
        let wall_map = if flag(w, HOSPITAL_MAP_TAKEN) { models.empty_frame } else { models.map_on_wall };
        map::add_object(w, wall_map, WALL_MAP_AT.0, WALL_MAP_AT.1);
        if !flag(w, FIRST_AID_KIT_TAKEN) {
            map::add_object(w, models.first_aid_kit, FIRST_AID_KIT_AT.0, FIRST_AID_KIT_AT.1);
        }
    }
    if x_first && z_in(2) && !flag(w, DRINK_TAKEN) {
        map::add_object(w, models.drink, DRINK_PLACE, [0; 3]);
    }
}

/// The elevator car's lamp, door halves and button plate.
fn elevator_car(w: &mut World, models: &Models) {
    if st(w).lights_for != 4 {
        st(w).lights_for = 4;
        environment::set_presets(w, 4, 4);
        w.environment.attachment = Attachment {
            strength: q12(0.7) as i16,
            bone: None,
            turn_bone: None,
            place: [CAR_AT[0], q12(-3.0), CAR_AT[2]],
            angles: [deg(-90.0), 0, 0],
        };
        w.environment.flare_off = true;
        shared::script(w).elevator.door_z = [CAR_AT[2]; elevator::DOORS];
    }
    for (i, &door) in models.car_doors.iter().enumerate() {
        let place = [CAR_AT[0], CAR_AT[1], shared::script(w).elevator.door_z[i]];
        map::add_object(w, door, place, [0; 3]);
    }
    let second = (flag(w, PREP_ROOM_ARROW) && flag(w, CORRIDOR_ARROWS)) as usize;
    map::add_object(w, models.car_plates[second], CAR_AT, [0; 3]);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::PlayState;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::records::maps::Map;

    fn place_world() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w
    }

    /// Yes at the generator: on and humming; the last step: Harry free.
    #[test]
    fn the_generator() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            w.states.play_steps[0] = 3;
            press_generator_switch(&mut w, s);
            assert!(w.save.story_flag(GENERATOR_ON));
            assert_eq!(st(&mut w).generator_sound, 1);
            assert_eq!(w.states.play_steps[0], 4);
            w.states.play_state = PlayState::EventCall;
            w.states.play_steps[0] = 6;
            press_generator_switch(&mut w, s);
            assert_eq!(w.states.play_state, PlayState::Gameplay);
        });
    }

    /// The elevator car's chunk: the lamp hung at 0.7 pointing down, no flare, once on coming in, the six door halves
    /// put back.
    #[test]
    fn the_elevator_car() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            init_world_objects(&mut w, s);
            shared::script(&mut w).elevator.door_z[0] = 0;
            w.harry.position = [q12(59.0), 0, q12(19.0)];
            update_world_objects(&mut w, s);
            assert_eq!(st(&mut w).lights_for, 4);
            assert_eq!(shared::script(&mut w).elevator.door_z, [q12(19.1); elevator::DOORS]);
            let lamp = w.environment.attachment;
            assert_eq!((lamp.strength, lamp.bone, lamp.turn_bone), (q12(0.7) as i16, None, None));
            assert_eq!((lamp.place, lamp.angles), ([q12(59.1), q12(-3.0), q12(19.1)], [deg(-90.0), 0, 0]));
            assert!(w.environment.flare_off);
        });
    }

    /// The generator's room: humming only while on and there; out of it the sound stops.
    #[test]
    fn the_generators_room() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            init_world_objects(&mut w, s);
            w.save.set_story_flag(GENERATOR_ON);
            w.harry.position = [q12(140.0), 0, q12(-10.0)];
            update_world_objects(&mut w, s);
            assert_eq!(st(&mut w).generator_sound, 1);
            w.harry.position = [q12(100.0), 0, q12(-10.0)];
            update_world_objects(&mut w, s);
            assert_eq!(st(&mut w).generator_sound, 0);
        });
    }
}
