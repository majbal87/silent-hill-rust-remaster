// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map1_s00: the school in the fog, its first floor, courtyard and basement.
//!
//! The clock tower in the courtyard: its hands show 10:00, 12:00 once the Golden Sun is in its place, 5:00 once the
//! Silver Moon is too. The papers by the reception with the poems in blood, the school map, the teachers' list, the
//! boiler's switch in the basement (the green light blinks while it starts, the floor shakes while it runs), a ladder
//! climbed down and up, and which grey children come once the silver medallion is taken.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map1_s00.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the sound places and the pick-ups' places).
//! The room's music is `maps::music`'s (`school_fog`).
//!
//! Left out, with who decided it (GUARD.md question 3, the console's): the screen memory a picture covered kept aside
//! and put back around the symbols' cross-fade (a picture is our own 2D drawing by its number).
//!
//! The file's table of event functions, by their place in it:
//!     0: map1_s01::door_jammed,map4_s01::door_jammed
//!     1: map1_s01::door_locked
//!     2: map1_s01::door_unlocked
//!     3: map0_s01::take_pickup,map0_s02::take_pickup,map1_s00::take_pickup,map1_s01::take_pickup,map1_s02::take_pickup,map1_s03::take_pickup,map3_s06::take_first_aid_kit,map4_s03::take_pickup,map5_s00::take_pickup,map5_s01::take_pickup,map5_s02::take_pickup,map5_s03::take_pickup,map6_s00::take_pickup,map6_s01::take_pickup,map6_s03::take_pickup,map7_s01::take_pickup,mod::take_pickup
//!     4: map1_s00::look_at_golden_sun_place
//!     5: map1_s00::look_at_golden_sun
//!     6: map1_s00::set_golden_sun
//!     7: map1_s00::look_at_silver_moon_place
//!     8: map1_s00::look_at_silver_moon
//!     9: map1_s00::set_silver_moon
//!     10: map1_s00::look_at_clock_tower
//!     11: map1_s00::look_at_locked_door_with_paper,map4_s03::show_flicker
//!     12: map1_s00::read_paper_1
//!     13: map1_s00::read_paper_2
//!     14: map1_s00::read_paper_3
//!     15: map1_s00::climb_down_ladder
//!     16: map1_s00::climb_up_ladder
//!     17: map1_s00::look_at_door_picture
//!     18: map1_s00::press_boiler_switch
//!     19: map1_s00::press_switch_in_vain
//!     20: map1_s00::take_school_map
//!     21: map1_s00::read_teachers_list
//!     22: map1_s00::nothing_happens
//!     23: map1_s00::look_at_running_boiler

use engine::Services;

use crate::effects::glow;
use crate::effects::snow_maps::SnowMap;
use crate::events::{self, AnimCommand, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_START, FADE_WAIT, PictureCommand, Walker};
use crate::maps::doors;
use crate::maps::inspect;
use crate::maps::objects::{self, LyingPickup};
use crate::maps::pickups::{self, Pickup};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_auto, back_to_play, deg, flag, next_step, q12, say, step};
use crate::maps::{MapState, clear_story_flag};
use crate::maths::{self, Vector};
use crate::sound::requests;
use crate::{World, chars, fade, harry, input, items, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The Golden Sun and the Silver Moon in their places, and the clock tower's circle on the school map.
const GOLDEN_SUN_PLACED: i32 = 71;
const SILVER_MOON_PLACED: i32 = 72;
const CLOCK_TOWER_MARK: i32 = 1120;
/// The boiler: its switch pressed, running, its start over.
const SWITCH_PRESSED: i32 = 83;
const BOILER_RUNNING: i32 = 73;
const BOILER_STARTED: i32 = 84;
/// The ladder: where Harry arrives at its foot (each cleared with its pair); which end he climbed up from; one cleared
/// as he starts up.
const ARRIVE_BY_TOWER: i32 = 78;
const ARRIVE_BY_TOWER_PAIR: i32 = 184;
const ARRIVE_UNDER: i32 = 81;
const ARRIVE_UNDER_PAIR: i32 = 185;
const CLIMBED_FROM_16: i32 = 79;
const CLIMBED_FROM_17: i32 = 80;
const LADDER_FLAG_82: i32 = 82;
/// The school map taken; the silver medallion taken upstairs.
const SCHOOL_MAP_TAKEN: i32 = 67;
const SILVER_MEDALLION_TAKEN: i32 = 70;
/// Arrived at the school once; saved on arrival.
const AT_SCHOOL: i32 = 147;
const ARRIVAL_SAVED: i32 = 226;

// ---- The code's own values, read from the place's file ---------------------------------------------------------------

/// Where the switch and the boiler sound; the switch's light; where the boiler hums in its room and through the wall.
const SWITCH_SOUND_AT: Vector = [83968, -4915, -71680];
const BOILER_SOUND_AT: Vector = [77004, 16384, -71680];
const SWITCH_LIGHT_AT: Vector = [84295, -4669, -71311];
const HUM_AT: Vector = [77004, -4096, -71680];
const HUM_NEXT_ROOM_AT: Vector = [212992, -4096, -65536];
/// The switch's light's size.
const SWITCH_LIGHT_SIZE: u16 = 0x385;

/// Pictures: the clock at 10:00, 12:00, 5:00; the receptacles empty and filled; the papers in blood; the picture of a
/// door; the teachers' list.
const CLOCK_AT_10: i32 = 1809;
const CLOCK_AT_12: i32 = 1810;
const CLOCK_AT_5: i32 = 1811;
const GOLD_EMPTY: i32 = 1850;
const GOLD_FILLED: i32 = 1851;
const SILVER_EMPTY: i32 = 1943;
const SILVER_FILLED: i32 = 1944;
const PAPER_1: i32 = 1923;
const PAPER_2: i32 = 1924;
const PAPER_3: i32 = 1925;
const DOOR_PICTURE: i32 = 1936;
const TEACHERS_LIST: i32 = 1992;

/// The paper map picked up here, and its question.
const SCHOOL_PAPER_MAP: i32 = 6;
const SCHOOL_MAP_MESSAGE: i32 = 37;

/// Harry's ladder animations.
const CLIMB_DOWN: i32 = 88;
const CLIMB_UP: i32 = 87;

/// Sounds: a locked door; the symbol set in place, then its click; the switch; the boiler starting; the one as Harry
/// comes east; the boiler's hum.
const DOOR_LOCKED: i32 = 1344;
const SYMBOL_SET: i32 = 1416;
const SYMBOL_CLICK: i32 = 1419;
const SWITCH_SOUND: i32 = 1420;
const BOILER_SOUND: i32 = 1422;
const APPROACH_SOUND: i32 = 1359;
const HUM: i32 = 1430;

/// The grey children's kind, their spawn flags; the difficulties.
const GREY_CHILD: i32 = 8;
const SPAWN_FLAGS_0_1: i32 = 1 | 2;
const SPAWN_FLAG_3: i32 = 8;
const EASY: i32 = -1;
const HARD: i32 = 1;

/// The Note to School.
const NOTE_TO_SCHOOL: u8 = 83;

/// The common pick-ups' models and the save point's.
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];
const SAVE_POINT: &str = "PAD_NEAR";

/// The six things on the desk by the door's picture (unturned).
const DESK_THINGS: [(&str, Vector); 6] = [
    ("PAPER1_H", [q12(133.63), q12(-0.816), q12(17.089)]),
    ("NOTE_HID", [q12(133.991), q12(-0.8), q12(16.307)]),
    ("TINORI1_", [q12(133.6), q12(-1.7), q12(16.0)]),
    ("TINORI2_", [q12(133.6), q12(-1.19), q12(18.2)]),
    ("TINORI3_", [q12(134.486), q12(-1.19), q12(18.2)]),
    ("GRID2_HI", [q12(134.4), q12(-0.91), q12(17.9568)]),
];

/// The objects that stand still (unturned): each symbol, each one's empty place; the switch, its light, the boiler's
/// green light.
const GOLDEN_SUN: (&str, Vector) = ("GOLD_HID", [q12(-12.2), q12(-1.0999), q12(-67.88)]);
const SILVER_MOON: (&str, Vector) = ("SILVER_H", [q12(-13.5198), q12(-1.0999), q12(-69.0999)]);
const GOLDEN_SUN_HOLE: (&str, Vector) = ("ANA3_HID", [q12(-12.72), q12(-1.0), q12(-68.5999)]);
const SILVER_MOON_HOLE: (&str, Vector) = ("ANA2_HID", [q12(-12.7898), q12(-1.0), q12(-69.6199)]);
const SWITCH_UNLIT: (&str, Vector) = ("REDX_HID", [q12(20.4568), q12(-0.8345), q12(-17.97)]);
const SWITCH_LIT: (&str, Vector) = ("R_HIDE_I", [q12(19.5799), 0, q12(-18.3)]);
const GREEN_LIGHT: (&str, Vector) = ("G_HIDE_I", [q12(19.5799), 0, q12(-18.3)]);

/// The objects turned: the picture of a door, the save point, the school map.
const DOOR_PICTURE_OBJECT: (&str, Vector, [i16; 3]) = ("PICT00_H", [q12(133.294), q12(-0.8614), q12(19.04)], [0, deg(162.6), 0]);
const SAVE_POINT_OBJECT: (&str, Vector, [i16; 3]) = (SAVE_POINT, [q12(61.8531), q12(-0.805), q12(140.6099)], [0, deg(92.9), 0]);
const SCHOOL_MAP_OBJECT: (&str, Vector, [i16; 3]) = ("MAP_HIDE", [q12(96.9405), q12(-0.3365), q12(21.0918)], [0, deg(66.8), 0]);

/// The chunk from 0 either way, as the game's pair names it.
const FIRST: (i32, i32, i32, i32) = (0, 0, -1, 1);

/// The pick-ups lying about, by map point (94-98).
const PICKUPS: [Pickup; 5] = [
    Pickup { point: 94, kind: CommonPickup::HandgunBullets, flag: 605 },
    Pickup { point: 95, kind: CommonPickup::HandgunBullets, flag: 606 },
    Pickup { point: 96, kind: CommonPickup::HandgunBullets, flag: 607 },
    Pickup { point: 97, kind: CommonPickup::HealthDrink, flag: 608 },
    Pickup { point: 98, kind: CommonPickup::FirstAidKit, flag: 609 },
];

/// The pick-ups lying on the ground.
const GROUND_PICKUPS: [LyingPickup; 5] = [
    LyingPickup { x: (1, 2, -1, 2), z: FIRST, taken: 605, model: 3, at: [244654, -2048, 75243], turn: [0, 386, 0] },
    LyingPickup { x: (1, 3, -1, 3), z: (1, 4, -1, 4), taken: 606, model: 3, at: [422092, -2252, 569344], turn: [0, 182, 0] },
    LyingPickup { x: (1, 4, -1, 4), z: (1, 3, -1, 3), taken: 607, model: 3, at: [578355, -2826, 430489], turn: [0, 113, 0] },
    LyingPickup { x: (1, 2, -1, 2), z: (1, 4, -1, 4), taken: 608, model: 1, at: [250961, -3563, 586956], turn: [0, 0, 0] },
    LyingPickup { x: (1, 2, -1, 2), z: (1, 4, -1, 4), taken: 609, model: 0, at: [247971, -3686, 583680], turn: [0, 170, 0] },
];

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (6, chars::Update::LarvalStalker),
    (7, chars::Update::Stalker),
    (8, chars::Update::Stalker),
    (9, chars::Update::Stalker),
];

/// The objects' models, by their number among the world objects'.
#[derive(Clone, Copy, Debug, Default)]
pub struct Models {
    door_picture: usize,
    desk: [usize; 6],
    golden_sun: usize,
    silver_moon: usize,
    golden_sun_hole: usize,
    silver_moon_hole: usize,
    switch_unlit: usize,
    switch_lit: usize,
    green_light: usize,
    save_point: usize,
    school_map: usize,
    common: [usize; 6],
}

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// How long the boiler's green light has blinked.
    pub blink_time: i32,
    /// The sound as Harry comes east: 0 not played, 1 played once softer, 2 played again louder.
    pub approach_sound: u8,
    /// The boiler's hum's level (1.0 loudest; 0 not humming).
    pub hum_level: i16,
    pub models: Models,
}

/// The place's name.
pub const NAME: &str = "map1_s00";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    spawn: Some(set_enemy_spawns as Hook),
    snow_and_rain: Some(SnowMap::Map1S00),
    event: Some(event),
    waits_for_loads: Some(shared::waits_for_loads),
    resume: Some(shared::resume),
    characters: CHARACTERS,
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map1S00(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map1S00(_)) {
        w.maps = MapState::Map1S00(Box::default());
    }
    match &mut w.maps {
        MapState::Map1S00(state) => state,
        _ => unreachable!(),
    }
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => doors::unlocked(w, s),
        3 => pickups::take_pickup(w, s, &PICKUPS),
        4 => look_at(w, s, GOLD_EMPTY, 19),
        5 => look_at(w, s, GOLD_FILLED, 19),
        6 => set_symbol(w, s, GOLD_EMPTY, GOLD_FILLED, 19, GOLDEN_SUN_PLACED),
        7 => look_at(w, s, SILVER_EMPTY, 20),
        8 => look_at(w, s, SILVER_FILLED, 20),
        9 => set_symbol(w, s, SILVER_EMPTY, SILVER_FILLED, 20, SILVER_MOON_PLACED),
        10 => look_at_clock_tower(w, s),
        11 => look_at_locked_door_with_paper(w, s),
        12 => inspect::show_messages_over_dimmed_picture(w, s, PAPER_1, q12(2.5), q12(1.5), 25, 22),
        13 => inspect::show_messages_over_dimmed_picture(w, s, PAPER_2, q12(2.5), q12(1.5), 25, 23),
        14 => inspect::show_messages_over_dimmed_picture(w, s, PAPER_3, q12(2.5), q12(1.5), 25, 24),
        15 => climb_down_ladder(w, s),
        16 => climb_up_ladder(w, s),
        17 => inspect::show_message_over_picture(w, s, DOOR_PICTURE, 0, 0, 27),
        18 => press_boiler_switch(w, s),
        19 => press_switch_in_vain(w, s),
        20 => take_school_map(w, s),
        21 => read_teachers_list(w, s),
        22 => nothing_happens(w, s),
        23 => look_at_running_boiler(w, s),
        _ => {}
    }
}

// ---- The clock tower ------------------------------------------------------------------------------------------------

/// A symbol's place looked at: its picture and its name, the game's time stopped.
fn look_at(w: &mut World, s: &mut Services<'_>, picture: i32, message: i32) {
    w.clock.delta_time = 0;
    inspect::show_message_over_picture(w, s, picture, q12(2.5), q12(2.0), message);
}

/// The second picture read, the step waiting for it (the first stays shown; on the third counter, as the picture
/// commands' read and wait).
fn read_second_then_wait(w: &mut World, s: &mut Services<'_>, file: i32) {
    if w.states.play_steps[2] == 0 {
        let name = w.data.record_name(file);
        w.events.pictures.second = Some(w.files.request_picture(s.loads, &name));
        crate::set_play_step_at(w, 2, 1);
    } else if map::chunks_loaded(w, s) {
        next_step(w);
    }
}

/// The second picture drawn.
fn draw_second(w: &mut World, s: &mut Services<'_>) {
    let second = w.events.pictures.second;
    events::draw_read_picture(w, s, second);
}

/// A symbol used on its place (the same code in both): with the game's time stopped, the empty place fades in; the
/// filled picture read while it shows, then the two cross-faded (in 16 frames, a sound), a click, the name; the picture
/// fades out, the symbol's flag and the tower's map mark set, and Harry is free.
fn set_symbol(w: &mut World, s: &mut Services<'_>, empty: i32, filled: i32, message: i32, placed: i32) {
    w.clock.delta_time = 0;
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, true, FADE_BLACK, q12(2.5), false);
                next_step(w);
            }
            shared::picture(w, s, PictureCommand::Auto, empty);
        }
        2 => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false),
        3 | 4 => {
            if s0 == 3 {
                events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(2.0), false);
                next_step(w);
            }
            events::draw_picture(w, s);
            read_second_then_wait(w, s, filled);
        }
        5 => {
            events::draw_picture(w, s);
            events::screen_fade(w, FADE_WAIT, false, FADE_BLACK, 0, false);
        }
        6 => {
            events::draw_picture(w, s);
            events::wait(w, q12(0.5), false);
        }
        7 | 8 => {
            if s0 == 7 {
                requests::request(w, s, SYMBOL_SET);
                next_step(w);
            }
            let (from, to) = (w.events.pictures.first, w.events.pictures.second);
            let alpha = w.states.play_step_data[0];
            events::cross_fade_pictures(w, s, from, to, alpha);
            w.states.play_step_data[0] = alpha.wrapping_add(q12(1.0 / 16.0));
            if w.states.play_step_data[0] > q12(1.0) {
                next_step(w);
            }
        }
        9 | 10 => {
            if s0 == 9 {
                requests::request(w, s, SYMBOL_CLICK);
                next_step(w);
            }
            draw_second(w, s);
            events::wait(w, q12(1.0), false);
        }
        11 => {
            draw_second(w, s);
            say(w, s, message);
        }
        12 => {
            draw_second(w, s);
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, q12(2.0), false);
        }
        _ => {
            events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(2.5), false);
            w.save.set_story_flag(placed);
            w.save.set_story_flag(CLOCK_TOWER_MARK);
            back_to_play(w, s, 0);
        }
    }
}

/// The clock tower's door: "The tower door is locked.", then the clock's picture with its hands (10:00, 12:00 with the
/// Golden Sun placed, 5:00 with the Silver Moon) and the time they show.
fn look_at_clock_tower(w: &mut World, s: &mut Services<'_>) {
    w.clock.delta_time = 0;
    let (clock, time_message) = if flag(w, SILVER_MOON_PLACED) {
        (CLOCK_AT_5, 18)
    } else if flag(w, GOLDEN_SUN_PLACED) {
        (CLOCK_AT_12, 17)
    } else {
        (CLOCK_AT_10, 16)
    };
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait(w, q12(0.3), false);
        }
        2 => say(w, s, 15),
        3 => events::fade_in_picture(w, s, clock, q12(3.0), q12(2.0)),
        4 => {
            events::draw_picture(w, s);
            say(w, s, time_message);
        }
        5 => events::fade_out_picture(w, s, q12(3.0), q12(2.0)),
        _ => back_to_play(w, s, 0),
    }
}

// ---- Papers and pictures --------------------------------------------------------------------------------------------

/// A locked door with the first paper in blood on it: the locked door's sound at the event's point, "It's locked.",
/// then the paper's picture until enter or cancel is pressed. The game's time stays stopped.
fn look_at_locked_door_with_paper(w: &mut World, s: &mut Services<'_>) {
    let at = shared::at_event_point(w);
    w.clock.delta_time = 0;
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                requests::play_at(w, s, DOOR_LOCKED, at, 128, 0);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => say(w, s, 12),
        3 => events::fade_in_picture(w, s, PAPER_1, q12(3.0), q12(2.0)),
        4 => {
            events::draw_picture(w, s);
            if shared::confirm_pressed(w) {
                next_step(w);
            }
        }
        5 => events::fade_out_picture(w, s, q12(3.0), q12(2.0)),
        _ => back_to_play(w, s, 0),
    }
}

/// The school map (paper map 6); the wait for its picture is the tick's.
fn take_school_map(w: &mut World, s: &mut Services<'_>) {
    if pickups::take_paper_map(w, s, SCHOOL_PAPER_MAP, SCHOOL_MAP_TAKEN, SCHOOL_MAP_MESSAGE) {
        shared::wait_then(w, s, ask_about_school_map);
    }
}

fn ask_about_school_map(w: &mut World, s: &mut Services<'_>) {
    pickups::ask_about_paper_map(w, s, SCHOOL_PAPER_MAP, SCHOOL_MAP_MESSAGE);
}

/// The teachers' list, its picture at 13/32 brightness, shown at once.
fn read_teachers_list(w: &mut World, s: &mut Services<'_>) {
    w.events.pictures.level = Some(104);
    inspect::show_message_over_picture(w, s, TEACHERS_LIST, 0, 0, 38);
}

/// An event that does nothing: Harry is stopped and freed at once.
fn nothing_happens(w: &mut World, s: &mut Services<'_>) {
    harry::freeze(w, s);
    back_to_play(w, s, 0);
}

// ---- The ladder -----------------------------------------------------------------------------------------------------

/// Moves Harry up or down at `speed` (y grows downwards).
fn climb(w: &mut World, speed: i32) {
    let delta_time = w.clock.delta_time;
    w.harry.position[1] = w.harry.position[1].wrapping_add(maths::mul_fixed(delta_time, speed));
}

/// Harry climbs down the ladder: the camera above him looking down, he starts 2.3 m up and goes down for 3.5 seconds,
/// then the picture fades out; he is placed at the foot the story flags say (by the tower facing north, or 0.6 m down
/// facing south: each clears its flags), the picture fades in and he is free. The skip button during the climb ends it
/// with a fade back in at the default speed.
fn climb_down_ladder(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 3 && step(w) < 5 && shared::skip_pressed(w) {
        fade::fade_in_default_speed(w);
        crate::end_play_steps(w);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 | 3 => {
            if s0 == 2 {
                events::move_camera(w, None, q12(-56.41), q12(-5.67), q12(-55.39), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(-56.4), q12(-1.8699), q12(-54.16), 0, 0, 0, 0, true);
                w.harry.position[1] = q12(-2.3);
                w.harry.rotation[1] = 0;
                events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(1.5), false);
                events::animate(w, AnimCommand::SetState, Walker::Harry, CLIMB_DOWN, false);
                next_step(w);
            }
            events::wait(w, q12(3.5), false);
            climb(w, q12(0.3));
        }
        4 => {
            climb(w, q12(0.3));
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, q12(1.5), false);
        }
        _ => {
            if flag(w, ARRIVE_BY_TOWER) {
                w.harry.position = [q12(-60.0), 0, q12(-63.7)];
                w.harry.rotation[1] = 0;
                clear_story_flag(w, ARRIVE_BY_TOWER_PAIR);
                clear_story_flag(w, ARRIVE_BY_TOWER);
            } else if flag(w, ARRIVE_UNDER) {
                w.harry.position = [q12(-60.0), q12(0.6), q12(-56.3)];
                w.harry.rotation[1] = deg(180.0);
                clear_story_flag(w, ARRIVE_UNDER_PAIR);
                clear_story_flag(w, ARRIVE_UNDER);
            }
            events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(1.5), false);
            back_to_play(w, s, 1);
            back_to_auto(w, true);
        }
    }
}

/// Harry climbs up the ladder: the picture fades out, he is placed at its foot (2.28 m up, the camera below looking up),
/// the end he came from noted (map point 16 or 17), the picture fades in and he goes up for 3.5 seconds, then it fades
/// out and he is free, on the ground. The skip button during the climb ends it.
fn climb_up_ladder(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 4 && step(w) < 6 && shared::skip_pressed(w) {
        fade::fade_in_default_speed(w);
        crate::end_play_steps(w);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                clear_story_flag(w, LADDER_FLAG_82);
                clear_story_flag(w, CLIMBED_FROM_16);
                clear_story_flag(w, CLIMBED_FROM_17);
                events::screen_fade(w, FADE_START, true, FADE_BLACK, q12(1.5), false);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false),
        3 | 4 => {
            if s0 == 3 {
                events::move_camera(w, None, q12(-56.74), q12(-1.7698), q12(-55.13), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(-55.43), q12(-5.5), q12(-54.56), 0, 0, 0, 0, true);
                w.harry.position = [q12(-56.34), q12(-2.276), q12(-55.1)];
                w.harry.rotation[1] = 0;
                events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(1.5), false);
                events::animate(w, AnimCommand::SetState, Walker::Harry, CLIMB_UP, false);
                match w.play.event.map_or(0, |e| e.map_point) {
                    16 => w.save.set_story_flag(CLIMBED_FROM_16),
                    17 => w.save.set_story_flag(CLIMBED_FROM_17),
                    _ => {}
                }
                next_step(w);
            }
            events::wait(w, q12(3.5), false);
            w.harry.rotation[1] = 0;
            climb(w, q12(-0.3));
        }
        5 => {
            climb(w, q12(-0.3));
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, q12(1.5), false);
        }
        _ => {
            back_to_play(w, s, 1);
            w.harry.position[1] = 0;
        }
    }
}

// ---- The boiler -----------------------------------------------------------------------------------------------------

/// The switch's question (message 29, yes chosen without its sound): yes goes to step 3.
fn ask_about_the_switch(w: &mut World, s: &mut Services<'_>) {
    events::set_silent_yes(w, true);
    events::show_message(w, s, true, 29, 3, -1, 0, false);
}

/// The boiler's switch before the boiler runs: yes: the switch's sound, the green light blinks for 3.5 seconds (0.45 of
/// each 0.85), the boiler starts with its sound and runs. While the switch is pressed the pad rumbles at 144, while the
/// boiler runs at 112.
fn press_boiler_switch(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => ask_about_the_switch(w, s),
        3 | 4 => {
            if s0 == 3 {
                requests::play_at(w, s, SWITCH_SOUND, SWITCH_SOUND_AT, 128, 0);
                w.save.set_story_flag(SWITCH_PRESSED);
                next_step(w);
            }
            events::wait(w, q12(1.0), false);
        }
        5 => {
            let delta_time = w.clock.delta_time;
            let state = st(w);
            state.blink_time = state.blink_time.wrapping_add(delta_time);
            let (blink, model) = (state.blink_time, state.models.green_light);
            if blink % q12(0.8499) < q12(0.45) {
                map::add_object(w, model, GREEN_LIGHT.1, [0, 0, 0]);
            }
            if blink > q12(3.5) {
                next_step(w);
            }
        }
        6 | 7 => {
            if s0 == 6 {
                requests::play_at(w, s, BOILER_SOUND, BOILER_SOUND_AT, 128, 0);
                next_step(w);
            }
            w.save.set_story_flag(BOILER_RUNNING);
            events::wait(w, q12(1.5), false);
        }
        8 => {
            crate::end_play_steps(w);
            w.save.set_story_flag(BOILER_STARTED);
        }
        _ => back_to_play(w, s, 0),
    }
    if flag(w, BOILER_RUNNING) {
        crate::input::feel::because(w, crate::input::feel::Cause::Machine); // the controller feel's note
        input::rumble(w, 112);
    } else if flag(w, SWITCH_PRESSED) {
        crate::input::feel::because(w, crate::input::feel::Cause::Machine); // the controller feel's note
        input::rumble(w, 144);
    }
}

/// The switch where pressing it does nothing: the same question; yes: its sound, "Nothing appears to happen."
fn press_switch_in_vain(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => ask_about_the_switch(w, s),
        3 | 4 => {
            if s0 == 3 {
                requests::play_at(w, s, SWITCH_SOUND, SWITCH_SOUND_AT, 128, 0);
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        5 => say(w, s, 30),
        _ => back_to_play(w, s, 0),
    }
}

/// The boiler running looked at: "The boiler is working.", the pad rumbling at 96.
fn look_at_running_boiler(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => say(w, s, 31),
        _ => back_to_play(w, s, 0),
    }
    crate::input::feel::because(w, crate::input::feel::Cause::Machine); // the controller feel's note
    input::rumble(w, 96);
}

// ---- Enemies --------------------------------------------------------------------------------------------------------

/// The place's enemy spawns: with the silver medallion taken, the grey children of spawn points 0 and 1 come.
fn set_enemy_spawns(w: &mut World, _s: &mut Services<'_>) {
    if flag(w, SILVER_MEDALLION_TAKEN) {
        chars::set_spawn_flags(w, GREY_CHILD, 0, SPAWN_FLAGS_0_1);
        chars::set_spawn_flags(w, GREY_CHILD, 1, SPAWN_FLAGS_0_1);
    }
}

// ---- The place's objects --------------------------------------------------------------------------------------------

/// The place's objects named, the sound as Harry comes east not played, the boiler silent. The Note to School is given
/// up and the arrival marked. Fewer grey children on easy, more that come at once on hard.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let models = Models {
        door_picture: map::set_model_name(w, DOOR_PICTURE_OBJECT.0),
        desk: DESK_THINGS.map(|(name, _)| map::set_model_name(w, name)),
        golden_sun: map::set_model_name(w, GOLDEN_SUN.0),
        silver_moon: map::set_model_name(w, SILVER_MOON.0),
        golden_sun_hole: map::set_model_name(w, GOLDEN_SUN_HOLE.0),
        silver_moon_hole: map::set_model_name(w, SILVER_MOON_HOLE.0),
        switch_unlit: map::set_model_name(w, SWITCH_UNLIT.0),
        switch_lit: map::set_model_name(w, SWITCH_LIT.0),
        green_light: map::set_model_name(w, GREEN_LIGHT.0),
        save_point: map::set_model_name(w, SAVE_POINT_OBJECT.0),
        school_map: map::set_model_name(w, SCHOOL_MAP_OBJECT.0),
        common: COMMON_MODELS.map(|name| map::set_model_name(w, name)),
    };
    let state = st(w);
    state.approach_sound = 0;
    state.hum_level = 0;
    state.models = models;
    items::inventory::remove(w, NOTE_TO_SCHOOL, 1);
    w.save.set_story_flag(AT_SCHOOL);
    if w.save.difficulty == EASY {
        chars::set_spawn_flags(w, GREY_CHILD, 3, 0);
        chars::set_spawn_flags(w, GREY_CHILD, 9, 0);
    }
    if w.save.difficulty == HARD {
        chars::set_spawn_flags(w, GREY_CHILD, 10, SPAWN_FLAGS_0_1 | SPAWN_FLAG_3);
        chars::set_spawn_flags(w, GREY_CHILD, 11, SPAWN_FLAGS_0_1);
        chars::set_spawn_flags(w, GREY_CHILD, 12, SPAWN_FLAGS_0_1);
        chars::set_spawn_flags(w, GREY_CHILD, 13, SPAWN_FLAGS_0_1);
    }
}

/// Each frame: the first time, the game saves itself. Then by the 40 m chunk Harry is in: by the clock tower each symbol,
/// or its empty place; coming east along z's chunk -2 a sound, softer then louder; the save point. In the boiler room the
/// switch, its light lit once the Silver Moon is in place (with its glow), and the green light while the boiler runs;
/// with the Silver Moon in place the boiler hums, low until the switch is pressed, then rising to full over its start,
/// full once started. In the next room the started boiler hums through the wall; elsewhere the hum stops. The door's
/// picture and the desk's things, the school map until taken, the pick-ups not taken.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    if !flag(w, ARRIVAL_SAVED) {
        w.save.set_story_flag(ARRIVAL_SAVED);
        crate::saves::autosave(w);
    }
    let [x, _, z] = w.harry.position;
    let in_chunk = |cx: (i32, i32, i32, i32), cz: (i32, i32, i32, i32)| objects::in_chunk(x, cx.0, cx.1, cx.2, cx.3) && objects::in_chunk(z, cz.0, cz.1, cz.2, cz.3);
    let m = st(w).models;
    if in_chunk((1, -1, 0, 0), (1, -2, -1, -2)) {
        let (model, at) = if flag(w, GOLDEN_SUN_PLACED) { (m.golden_sun, GOLDEN_SUN.1) } else { (m.golden_sun_hole, GOLDEN_SUN_HOLE.1) };
        map::add_object(w, model, at, [0, 0, 0]);
        let (model, at) = if flag(w, SILVER_MOON_PLACED) { (m.silver_moon, SILVER_MOON.1) } else { (m.silver_moon_hole, SILVER_MOON_HOLE.1) };
        map::add_object(w, model, at, [0, 0, 0]);
    }
    if in_chunk((1, -3, -1, -3), (1, -2, -1, -2)) && st(w).approach_sound == 0 {
        st(w).approach_sound = 1;
        requests::play(w, s, APPROACH_SOUND, 0, 232);
    }
    if in_chunk((1, -2, -1, -2), (1, -2, -1, -2)) && st(w).approach_sound == 1 {
        st(w).approach_sound = 2;
        requests::play(w, s, APPROACH_SOUND, 0, 216);
    }
    if in_chunk((1, 2, -1, 2), (1, 4, -1, 4)) {
        map::add_object(w, m.save_point, SAVE_POINT_OBJECT.1, SAVE_POINT_OBJECT.2);
    }
    if in_chunk(FIRST, (1, -1, 0, 0)) {
        if flag(w, SILVER_MOON_PLACED) {
            map::add_object(w, m.switch_lit, SWITCH_LIT.1, [0, 0, 0]);
            glow::place(w, SWITCH_LIGHT_AT, SWITCH_LIGHT_SIZE);
        } else {
            map::add_object(w, m.switch_unlit, SWITCH_UNLIT.1, [0, 0, 0]);
        }
        if flag(w, BOILER_RUNNING) {
            map::add_object(w, m.green_light, GREEN_LIGHT.1, [0, 0, 0]);
        }
        if flag(w, SILVER_MOON_PLACED) {
            if st(w).hum_level == 0 {
                requests::request(w, s, HUM);
            }
            let level = if flag(w, BOILER_STARTED) {
                q12(1.0) as i16
            } else if flag(w, SWITCH_PRESSED) {
                let delta_time = w.clock.delta_time;
                let raised = st(w).hum_level.wrapping_add(maths::mul_fixed(delta_time, q12(0.15)) as i16);
                if raised as i32 > q12(1.0) { q12(1.0) as i16 } else { raised }
            } else {
                q12(0.0999) as i16
            };
            st(w).hum_level = level;
            requests::update_with_falloff(w, s, HUM, HUM_AT, level as i32 >> 5, q12(24.0), 0);
        }
    } else if in_chunk((1, 2, -1, 2), (1, -1, 0, 0)) {
        if flag(w, BOILER_STARTED) {
            if st(w).hum_level == 0 {
                requests::request(w, s, HUM);
            }
            st(w).hum_level = q12(0.2) as i16;
            requests::update_with_falloff(w, s, HUM, HUM_NEXT_ROOM_AT, 25, q12(16.0), 0);
        }
    } else {
        if st(w).hum_level != 0 {
            requests::stop(w, s, HUM);
        }
        st(w).hum_level = 0;
    }
    if in_chunk((1, 4, -1, 4), FIRST) {
        map::add_object(w, m.door_picture, DOOR_PICTURE_OBJECT.1, DOOR_PICTURE_OBJECT.2);
        for (i, (_, at)) in DESK_THINGS.iter().enumerate() {
            map::add_object(w, m.desk[i], *at, [0, 0, 0]);
        }
    }
    if in_chunk((1, 3, -1, 3), FIRST) && !flag(w, SCHOOL_MAP_TAKEN) {
        map::add_object(w, m.school_map, SCHOOL_MAP_OBJECT.1, SCHOOL_MAP_OBJECT.2);
    }
    objects::show_pickups(w, &m.common, &GROUND_PICKUPS);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::play::RunningEvent;
    use crate::records::maps::Map;
    use crate::{PlayState, states};

    fn school_world() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        states::set_play_state(&mut w, PlayState::EventCall);
        w
    }

    /// A symbol's last step: its flag and the tower's map mark set, Harry free.
    #[test]
    fn a_symbol_set() {
        let mut w = school_world();
        w.states.play_steps[0] = 13;
        with_services(Path::new("/nonexistent"), |s| event(&mut w, s, 6));
        assert!(w.save.story_flag(GOLDEN_SUN_PLACED) && w.save.story_flag(CLOCK_TOWER_MARK));
        assert_eq!(w.states.play_state, PlayState::Gameplay);
    }

    /// The boiler's blink runs for the switch's 3.5 seconds.
    #[test]
    fn the_boiler_starts() {
        let mut w = school_world();
        w.states.play_steps[0] = 5;
        w.clock.delta_time = q12(1.0);
        with_services(Path::new("/nonexistent"), |s| {
            for _ in 0..4 {
                event(&mut w, s, 18);
            }
        });
        assert_eq!(w.states.play_steps[0], 6);
    }

    /// The ladder's foot, by the flag that says where he arrives; its pair cleared with it.
    #[test]
    fn the_ladders_foot() {
        let mut w = school_world();
        w.save.set_story_flag(ARRIVE_UNDER);
        w.save.set_story_flag(ARRIVE_UNDER_PAIR);
        w.play.event = Some(RunningEvent::default());
        w.states.play_steps[0] = 5;
        with_services(Path::new("/nonexistent"), |s| event(&mut w, s, 15));
        assert_eq!(w.harry.position, [q12(-60.0), q12(0.6), q12(-56.3)]);
        assert!(!w.save.story_flag(ARRIVE_UNDER) && !w.save.story_flag(ARRIVE_UNDER_PAIR));
    }
}
