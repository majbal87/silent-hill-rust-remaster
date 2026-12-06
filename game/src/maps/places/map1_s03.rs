// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map1_s03: the school in the other world, its second floor and the roof.
//!
//! On the roof two drains: one with the Classroom Key hanging in it, one the water runs into the wrong way. The Rubber
//! Ball plugs that one; the drainage valve then sends the water down the other and the key goes down the drain, to
//! map1_s02. In the locker room a locker rattles until Harry opens it: nothing inside; a body falls out of the one beside
//! it. The Library Reserve Key lies there after. Two books in the library. On the roof a light in the sky leaves the
//! Channeling Stone. Footsteps run past once on the stairs, the pick-ups lie about, and which enemies come depends on
//! Harry's health.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map1_s03.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the valve's hand point, the light's tour, the
//! spoken line's voice, the pick-ups' places). The water's splashes are `effects::water`'s.
//!
//! The file's table of event functions, by their place in it: 0 door jammed, 1 door locked, 2 door unlocked, 3 the Library
//! Reserve Key used, 4 the Classroom Key used, 5 a pick-up, 7 a drain looked into, 8 the drainage valve, 9 and 10 the
//! books, 11 the opened locker, 12 the rattling locker, 13 the body falling, 14 the Library Reserve Key, 15 the Rubber
//! Ball, 16 the light in the sky. No event of the table calls 6 (a drain without its picture).

use engine::Services;

use crate::effects::water::{self, Segment, SplashSource};
use crate::environment::Attachment;
use crate::events::{
    self, AnimCommand, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_CUTSCENE_BORDERS, FADE_START,
    FADE_WAIT, ItemCommand, PictureCommand, Walker,
};
use crate::items::{held, picked_up};
use crate::maps::doors::{self, KeyUse};
use crate::maps::objects::{self, LyingPickup};
use crate::maps::pickups::{self, BEND_DOWN, Pickup, STAND_UP};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_auto, back_to_play, deg, flag, next_step, q8, q12, say, set_step, step};
use crate::maps::{MapState, clear_story_flag, inspect};
use crate::maths::{self, Vector};
use crate::sound::{self, requests};
use crate::{World, chars, fade, harry, input, map};

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (7, chars::Update::Stalker),
    (8, chars::Update::Stalker),
    (9, chars::Update::Stalker),
    (11, chars::Update::Creeper),
    (25, chars::Update::LockerDeadBody),
];

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The Rubber Ball in the drain; the Classroom Key taken in map1_s02; the key gone down the drain; the hanging key seen;
/// the valve's sign on the roof's map.
const BALL_IN_DRAIN: i32 = 111;
const CLASSROOM_KEY_TAKEN: i32 = 114;
const KEY_DOWN_THE_DRAIN: i32 = 113;
const HANGING_KEY_SEEN: i32 = 112;
const VALVE_MAP_MARK: i32 = 1364;
/// The books read.
const MONSTER_LURKS_READ: i32 = 116;
const FAIRY_TALE_READ: i32 = 117;
/// The lockers: Harry came to the rattling one, reached for it, opened it, it swung open, the opening over or skipped;
/// the body falls from the next one, its door came to rest, the fall over; the Library Reserve Key taken.
const AT_LOCKER: i32 = 100;
const REACHED_FOR_LOCKER: i32 = 101;
const LOCKER_PULLED: i32 = 102;
const LOCKER_OPEN: i32 = 103;
const LOCKER_SCENE_OVER: i32 = 104;
const BODY_FALLS: i32 = 105;
const BODY_DOOR_AT_REST: i32 = 106;
const BODY_FALLEN: i32 = 107;
const RESERVE_KEY_TAKEN: i32 = 108;
/// The light in the sky seen; the footsteps on the stairs heard; the arrows at the library's reserve room on the map.
const LIGHT_SEEN: i32 = 456;
const FOOTSTEPS_HEARD: i32 = 53;
const RESERVE_ROOM_ARROWS: i32 = 1311;

// ---- The code's own values, read from the map's file ----------------------------------------------------------------

/// The point on Harry's right hand that turns the valve (256ths of a metre on the bone).
const HAND_POINT: Vector = [9, 4, 28];
/// The light's tour: the times of its six keyframes (4.12 seconds), its places and where it looks at each.
const TOUR_TIMES: [i32; 6] = [0, 4096, 16384, 22528, 40960, 49152];
const TOUR_PLACES: [Vector; 5] =
    [[-53002, -4300, -58245], [-49807, -9871, -65372], [-53002, -4300, -58245], [-46039, -7290, -68444], [-68362, -20684, -65986]];
const TOUR_TARGETS: [Vector; 5] =
    [[-37355, -81, -55787], [-39198, 204, -72744], [-37355, -81, -55787], [-36413, 4915, -73605], [-65781, -5406, -71393]];
/// The light in the sky: its spoken line's voice; where it starts.
const LIGHT_VOICES: [u16; 1] = [4471];
const SKY_LIGHT_START: Vector = [-57344, -47104, 98304];
/// Where sounds play: the valve and its water; the body's fall; the ball in the drain; where Harry looks at the light;
/// the footsteps; the rattling locker.
const VALVE_SOUND_PLACE: Vector = [-43008, -2048, -52838];
const WATER_SOUND_PLACE: Vector = [-41779, 0, -54681];
const BODY_SOUND_PLACE: Vector = [-246988, 0, 82739];
const BALL_SOUND_PLACE: Vector = [-43008, 0, -71680];
const LIGHT_LOOK_PLACE: Vector = [-56975, -47104, 90562];
const FOOTSTEPS_PLACE: Vector = [-393625, -4915, 580812];
const LOCKER_SOUND_PLACE: Vector = [-240885, -5734, 73809];

/// The light's cutscene track.
const LIGHT_TRACK: &str = "cutscenes/UFO1";
const HERO: &[u8] = b"HERO";

/// The world objects' models and where they stand.
const BALL_NAME: &str = "BALL_HID";
const VALVE_NAME: &str = "VALVE_HI";
const LOCKER_DOOR_0_NAME: &str = "TOBIRA00";
const LOCKER_DOOR_1_NAME: &str = "TOBIRA01";
const BODY_LOCKER_DOOR_NAME: &str = "TOBIRA2_";
const LOCKER_INSIDE_NAME: &str = "HAKO1_HI";
const BODY_LOCKER_INSIDE_NAME: &str = "HAKO2_HI";
const KEY_NAME: &str = "KEY_HIDE";
/// The common pick-ups' models, in the game's order: first aid kit, health drink, ampoule, bullets, shells, shotgun shells.
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];

const BALL_AT: Vector = [q12(-10.25), q12(0.2), q12(-17.75)];
const VALVE_AT: Vector = [q12(-10.49), q12(-0.7), q12(-12.92)];
const LOCKER_DOOR_AT: Vector = [q12(-58.81), q12(-1.4), q12(18.02)];
const BODY_LOCKER_DOOR_AT: Vector = [q12(-61.0), q12(-1.05), q12(20.97)];
const LOCKER_INSIDE_AT: Vector = [q12(-58.81), q12(-1.4), q12(18.02)];
const BODY_LOCKER_INSIDE_AT: Vector = [q12(-61.0), q12(-0.9), q12(20.97)];
/// The key lies at -0.0073 m, tilted 5.3 degrees.
const RESERVE_KEY_AT: Vector = [q12(-60.3184), -30, q12(20.23)];
const RESERVE_KEY_TURN: [i16; 3] = [0, deg(53.2), deg(5.3)];

/// The pick-ups lying about, by map point (84-93), else a first aid kit with no flag.
const PICKUPS: [Pickup; 10] = [
    Pickup { point: 84, kind: CommonPickup::ShotgunShells, flag: 626 },
    Pickup { point: 85, kind: CommonPickup::HandgunBullets, flag: 627 },
    Pickup { point: 86, kind: CommonPickup::HealthDrink, flag: 628 },
    Pickup { point: 87, kind: CommonPickup::HandgunBullets, flag: 629 },
    Pickup { point: 88, kind: CommonPickup::HandgunBullets, flag: 630 },
    Pickup { point: 89, kind: CommonPickup::ShotgunShells, flag: 631 },
    Pickup { point: 90, kind: CommonPickup::HandgunBullets, flag: 632 },
    Pickup { point: 91, kind: CommonPickup::HealthDrink, flag: 633 },
    Pickup { point: 92, kind: CommonPickup::HealthDrink, flag: 634 },
    Pickup { point: 93, kind: CommonPickup::FirstAidKit, flag: 635 },
];

/// The pick-ups lying on the ground.
const GROUND_PICKUPS: [LyingPickup; 10] = [
    LyingPickup { x: (1, -4, -1, -4), z: (1, 3, -1, 3), taken: 626, model: 5, at: [-562790, -2088, 402227], turn: [0, 0, 0] },
    LyingPickup { x: (1, -4, -1, -4), z: (1, 4, -1, 4), taken: 627, model: 3, at: [-581222, -2088, 591339], turn: [0, 0, 0] },
    LyingPickup { x: (1, -1, 0, 0), z: (1, 2, -1, 2), taken: 628, model: 1, at: [-89702, -2088, 257228], turn: [0, 0, 0] },
    LyingPickup { x: (1, -4, -1, -4), z: (1, 2, -1, 2), taken: 629, model: 3, at: [-579461, 0, 246128], turn: [0, 1115, 0] },
    LyingPickup { x: (1, -4, -1, -4), z: (1, 2, -1, 2), taken: 630, model: 3, at: [-578764, 0, 248135], turn: [0, 1035, 0] },
    LyingPickup { x: (1, -4, -1, -4), z: (1, 2, -1, 2), taken: 631, model: 5, at: [-580648, 0, 247848], turn: [0, 762, 0] },
    LyingPickup { x: (1, -2, -1, -2), z: (1, 4, -1, 4), taken: 632, model: 3, at: [-239943, -3686, 573726], turn: [0, 0, 0] },
    LyingPickup { x: (1, -3, -1, -3), z: (1, 2, -1, 2), taken: 633, model: 1, at: [-396902, -2252, 258457], turn: [0, 0, 0] },
    LyingPickup { x: (1, -2, -1, -2), z: (1, 2, -1, 2), taken: 634, model: 1, at: [-198656, -2252, 232652], turn: [0, 0, 0] },
    LyingPickup { x: (1, -3, -1, -3), z: (1, 4, -1, 4), taken: 635, model: 0, at: [-417095, -7004, 567787], turn: [0, 0, 0] },
];

/// Pictures: the drain with the key hanging, without it; the drain with the ball, without it; the book "The Monster
/// Lurks", the fairy tale, the empty locker.
const KEY_HANGING_PICTURE: i32 = 1855;
const KEY_GONE_PICTURE: i32 = 1856;
const BALL_IN_DRAIN_PICTURE: i32 = 1798;
const EMPTY_DRAIN_PICTURE: i32 = 1797;
const MONSTER_LURKS_PICTURE: i32 = 1888;
const FAIRY_TALE_PICTURE: i32 = 1880;
const EMPTY_LOCKER_PICTURE: i32 = 1890;

/// Items: the Library Reserve Key, the Classroom Key, the Channeling Stone.
const LIBRARY_RESERVE_KEY: u8 = 69;
const CLASSROOM_KEY: u8 = 70;
const CHANNELING_STONE: u8 = 88;

/// Sounds: the body's locker door bursting open, a locker door's bang, the rattle, the cat jumping out; the ball pushed
/// in; the valve's creak and its first creak; the water; the body falling; the light's hum; the footsteps.
const BODY_DOOR_BURSTS: i32 = 1460;
const LOCKER_BANG: i32 = 1434;
const LOCKER_RATTLE: i32 = 1435;
const CAT_JUMPS: i32 = 1436;
const BALL_PUSHED_IN: i32 = 1461;
const VALVE_CREAK: i32 = 1462;
const VALVE_FIRST_CREAK: i32 = 1463;
const WATER_SOUND: i32 = 1465;
const BODY_FALLS_SOUND: i32 = 1466;
const LIGHT_HUM: i32 = 1467;
const FOOTSTEPS_SOUND: i32 = 1468;

/// Characters, spawn flags, the difficulties.
const GREY_CHILD: i32 = 8;
const CREEPER: i32 = 11;
const SPAWN_0: i32 = 1;
const SPAWN_1: i32 = 2;
const SPAWN_2: i32 = 4;
const SPAWN_3: i32 = 8;
const EASY: i32 = -1;
const NORMAL: i32 = 0;
const HARD: i32 = 1;

/// Harry's animations: reaching into the locker and pulling it; turning the valve one way and back. His bones: the head,
/// the right hand.
const REACH_FOR_LOCKER: i32 = 85;
const PULL_LOCKER: i32 = 86;
const TURN_VALVE: i32 = 107;
const TURN_VALVE_BACK: i32 = 108;
const HEAD: usize = 2;
const RIGHT_HAND: usize = 10;

/// The trigger is an item used there.
const USED_ITEM: u8 = 3;

// ---- The place's state ----------------------------------------------------------------------------------------------

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The drainage valve: the hand's angle round the valve the frame before; the light's tour along the water, time; how
    /// far the valve is open; frames into Harry's turning animation; the water running; the creaks played this turn (odd
    /// while the hand moves the wrong way); its spin.
    pub hand_angle: u16,
    pub tour_time: u16,
    pub valve_open: i16,
    pub turn_frames: i16,
    pub water_running: bool,
    pub creaks: u8,
    pub valve_spin: i16,
    /// The light in the sky: the spoken line's place; the light's place; the hum's loudness; the time its pitch wavers by.
    pub spoken_line: u8,
    pub sky_light: Vector,
    pub hum_level: i16,
    pub hum_time: i32,
    /// The time on the light's cutscene, or -1.
    pub cutscene_time: i32,
    /// The lockers: how far the door being moved turns each frame, its sign the direction, 0 still; the time the opened
    /// door waits; the opening's stage (0-5 the rattling door opening, 6 done, 7 the body's door swinging); the doors'
    /// headings.
    pub door_speed: i32,
    pub door_wait: i16,
    pub locker_stage: u8,
    pub locker_door: i16,
    pub body_door: i16,
    /// The locker room's camera: 0 the automatic one, 1 following Harry, 2 fixed by the lockers.
    pub locker_camera: u8,
    /// The footsteps on the stairs: how many played and the time Harry spent there.
    pub footsteps: u8,
    pub footsteps_time: i32,
    /// The objects' models.
    pub models: Models,
}

/// The objects' models, by number among the world objects' models.
#[derive(Clone, Copy, Debug, Default)]
pub struct Models {
    ball: usize,
    valve: usize,
    locker_door_0: usize,
    locker_door_1: usize,
    body_locker_door: usize,
    locker_inside: usize,
    body_locker_inside: usize,
    key: usize,
    common: [usize; 6],
}

/// The place's name.
pub const NAME: &str = "map1_s03";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    spawn: Some(choose_enemies as Hook),
    event: Some(event),
    waits_for_loads: Some(shared::waits_for_loads),
    resume: Some(shared::resume),
    characters: CHARACTERS,
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map1S03(Box::new(State { cutscene_time: -1, sky_light: SKY_LIGHT_START, ..State::default() }))
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map1S03(_)) {
        w.maps = start_map_state();
    }
    match &mut w.maps {
        MapState::Map1S03(state) => state,
        _ => unreachable!(),
    }
}

/// Harry's chunk test, the game's pair of chunk numbers for x and for z.
fn in_chunks(w: &World, x: (i32, i32, i32, i32), z: (i32, i32, i32, i32)) -> bool {
    let [hx, _, hz] = w.harry.position;
    objects::in_chunk(hx, x.0, x.1, x.2, x.3) && objects::in_chunk(hz, z.0, z.1, z.2, z.3)
}

fn camera(w: &mut World, at: Vector, warp: bool) {
    events::move_camera(w, None, at[0], at[1], at[2], 0, 0, 0, 0, warp);
}

fn look(w: &mut World, at: Vector, warp: bool) {
    events::look_camera(w, None, at[0], at[1], at[2], 0, 0, 0, 0, warp);
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => doors::unlocked(w, s),
        3 => doors::use_key(w, s, &KeyUse { key: LIBRARY_RESERVE_KEY, message: 37, flags: &[RESERVE_ROOM_ARROWS] }),
        4 => doors::use_key(w, s, &KeyUse { key: CLASSROOM_KEY, message: 38, flags: &[] }),
        5 => pickups::take_pickup(w, s, &PICKUPS),
        7 => look_into_drain(w, s),
        8 => turn_drainage_valve(w, s),
        9 => monster_lurks_book(w, s),
        10 => fairy_tale_book(w, s),
        11 => inspect::show_message_over_picture(w, s, EMPTY_LOCKER_PICTURE, q12(2.5), q12(2.5), 43),
        12 => open_rattling_locker(w, s),
        13 => body_falls_from_locker(w, s),
        14 => take_library_reserve_key(w, s),
        15 => plug_drain_with_ball(w, s),
        16 => light_in_the_sky(w, s),
        _ => {}
    }
}

// ---- Keys and pick-ups ----------------------------------------------------------------------------------------------

/// The Library Reserve Key by the fallen body: Harry bends down while its model loads, it turns on screen with "There is
/// a Library Reserve Key. Take it?" (message 44; its flag set while asked, cleared again on no); yes adds it. Harry stands
/// up and is free.
fn take_library_reserve_key(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::item_command(w, s, ItemCommand::ReadModel, LIBRARY_RESERVE_KEY, 0, false);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, BEND_DOWN),
        3 => events::item_command(w, s, ItemCommand::AwaitModel, LIBRARY_RESERVE_KEY, 0, false),
        4 => {
            events::set_story_flag(w, RESERVE_KEY_TAKEN);
            if picked_up::animate(w) {
                events::show_message(w, s, true, 44, 5, 6, 0, false);
            }
            if step(w) == 6 {
                clear_story_flag(w, RESERVE_KEY_TAKEN);
            }
        }
        5 | 6 => {
            if s0 == 5 {
                events::item_command(w, s, ItemCommand::Add, LIBRARY_RESERVE_KEY, 1, false);
                next_step(w);
            }
            events::play_to_end(w, Walker::Harry, STAND_UP);
        }
        _ => back_to_play(w, s, 0),
    }
}

// ---- The drains on the roof -----------------------------------------------------------------------------------------

/// Whether the event is at the drain the water runs into (map points 19, 20), or at the drain with the key (17, 18).
fn at_ball_drain(w: &World) -> bool {
    matches!(w.play.event.map_or(0, |e| e.map_point), 19 | 20)
}

fn at_key_drain(w: &World) -> bool {
    matches!(w.play.event.map_or(0, |e| e.map_point), 17 | 18)
}

/// Whether the event was started by using an item on it.
fn item_used(w: &World) -> bool {
    let Some(e) = w.play.event else { return false };
    w.data.maps.map(&w.map.name).and_then(|m| m.events.get(e.index)).is_some_and(|e| e.start == USED_ITEM)
}

/// A drain looked into: Harry bends down and its picture fades in. The key's drain: "There's a hanging key..." (32; the
/// key seen), "The key went down the drain." (33) once it did, "Nothing special." (35) once the key is taken. The other
/// drain: the ball used on it plugs it ("Used the Rubber ball.", 36), "The ball is stuffed inside the pipe." (34) once it
/// is, else "Nothing special." Then the picture fades out and Harry stands up.
fn look_into_drain(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                if at_key_drain(w) {
                    if flag(w, KEY_DOWN_THE_DRAIN) {
                        shared::picture(w, s, PictureCommand::Read, KEY_GONE_PICTURE);
                    } else {
                        shared::picture(w, s, PictureCommand::Read, KEY_HANGING_PICTURE);
                        events::set_story_flag(w, HANGING_KEY_SEEN);
                    }
                } else if at_ball_drain(w) {
                    if item_used(w) || flag(w, BALL_IN_DRAIN) {
                        shared::picture(w, s, PictureCommand::Read, BALL_IN_DRAIN_PICTURE);
                    } else {
                        shared::picture(w, s, PictureCommand::Read, EMPTY_DRAIN_PICTURE);
                    }
                }
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, BEND_DOWN),
        3 | 4 => {
            if s0 == 3 {
                events::screen_fade(w, FADE_START, true, FADE_BLACK, 0, false);
                next_step(w);
            }
            shared::picture(w, s, PictureCommand::AwaitRead, 0);
        }
        5 => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false),
        6 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, 0, false);
        }
        7 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            if at_ball_drain(w) {
                if item_used(w) {
                    events::set_story_flag(w, BALL_IN_DRAIN);
                    say(w, s, 36);
                } else if flag(w, BALL_IN_DRAIN) {
                    say(w, s, 34);
                } else {
                    say(w, s, 35);
                }
            } else if flag(w, CLASSROOM_KEY_TAKEN) {
                say(w, s, 35);
            } else if !flag(w, KEY_DOWN_THE_DRAIN) {
                say(w, s, 32);
            } else {
                say(w, s, 33);
            }
        }
        8 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false);
        }
        9 => events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, 0, false),
        10 => events::play_to_end(w, Walker::Harry, STAND_UP),
        _ => back_to_play(w, s, 0),
    }
}

/// The Rubber Ball pushed into the drain the water ran into: Harry bends down, the drain's picture fades in with the
/// ball's sound, "Used the Rubber ball." (36), it fades out and he stands up.
fn plug_drain_with_ball(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                shared::picture(w, s, PictureCommand::Read, BALL_IN_DRAIN_PICTURE);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, BEND_DOWN),
        3 => events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false),
        4 | 5 => {
            if s0 == 4 {
                requests::play_at(w, s, BALL_PUSHED_IN, BALL_SOUND_PLACE, q8(0.5), 0);
                events::set_story_flag(w, BALL_IN_DRAIN);
                next_step(w);
            }
            shared::picture(w, s, PictureCommand::AwaitRead, 0);
        }
        6 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, 0, false);
        }
        7 => {
            say(w, s, 36);
            shared::picture(w, s, PictureCommand::Draw, 0);
        }
        8 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false);
        }
        9 => events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, 0, false),
        10 => events::play_to_end(w, Walker::Harry, STAND_UP),
        _ => back_to_play(w, s, 0),
    }
}

/// The water from the drains set up when the valve opens: the stream from the valve's pipe and the one into the wrong
/// drain, with their splashes; with the ball in the drain a third stream from the far drain (and its splashes), else the
/// second drain's splashes smaller. The last source is the drop at the end.
fn set_up_water(w: &mut World) {
    let ball = flag(w, BALL_IN_DRAIN);
    let mut segments = vec![
        Segment {
            x: q12(-10.2),
            y: q12(-0.35) as i16,
            z: q12(-13.35),
            run: q12(0.45) as u16,
            falls: true,
            sheet_width: q12(0.18) as u16,
            tile: q12(0.25) as u16,
            flow_speed: q12(1.5) as i16,
            drop_width: q12(0.18) as u16,
            streak: q12(0.25) as u16,
            ..Segment::default()
        },
        Segment {
            x: q12(-10.25),
            y: q12(0.1) as i16,
            z: q12(-12.98),
            run: q12(4.92) as u16,
            falls: false,
            heading: deg(180.0),
            sheet_width: q12(0.3) as u16,
            tile: q12(0.5) as u16,
            flow_speed: q12(0.6) as i16,
            drop_width: q12(0.3) as u16,
            streak: q12(0.5) as u16,
            drop_speed: q12(0.8) as i16,
            ..Segment::default()
        },
    ];
    let mut first = SplashSource { x: q12(-10.2), z: q12(-13.35), y: q12(0.12) as i16, spread: q12(0.08) as i16, shape: 2, count: 40, size: q12(0.25) as i16, life: q12(0.3) as i16, ..SplashSource::default() };
    let mut second = SplashSource { x: q12(-10.25), z: q12(-17.72), spread: q12(0.05) as i16, count: 40, ..SplashSource::default() };
    let mut third = SplashSource::default();
    let drops;
    if ball {
        segments.push(Segment {
            x: q12(-10.1),
            y: q12(0.13) as i16,
            z: q12(-17.75),
            run: q12(6.82) as u16,
            falls: false,
            heading: deg(270.0),
            sheet_width: q12(0.3) as u16,
            tile: q12(0.5) as u16,
            flow_speed: q12(0.6) as i16,
            drop_width: q12(0.3) as u16,
            streak: q12(0.5) as u16,
            drop_speed: q12(0.8) as i16,
            ..Segment::default()
        });
        drops = 150;
        second.y = q12(0.22) as i16;
        second.shape = 4;
        second.direction = 0;
        second.size = q12(0.2) as i16;
        second.life = q12(0.35) as i16;
        third.spread = q12(0.06) as i16;
        third.x = q12(-16.86);
        third.z = q12(-17.75);
        third.y = q12(0.2) as i16;
        third.shape = 3;
        third.count = 60;
        third.size = q12(0.2) as i16;
        third.life = q12(0.2) as i16;
    } else {
        drops = 80;
        second.y = q12(0.2) as i16;
        second.shape = 3;
        second.size = q12(0.15) as i16;
        second.life = q12(0.2) as i16;
    }
    let streams = segments.len() as u8;
    segments.push(Segment {
        run: q12(0.5) as u16,
        y: q12(0.16) as i16,
        sheet_width: q12(0.1) as u16,
        drop_width: q12(0.12) as u16,
        streak: q12(0.3) as u16,
        ..Segment::default()
    });
    first.direction = 0;
    let fx = &mut w.effects.map_fx.water;
    fx.segments = segments;
    fx.drops = drops;
    fx.streams = streams;
    fx.splash_sources = vec![first, second, third];
}

/// The camera by the valve, straight there.
fn camera_at_valve(w: &mut World) {
    camera(w, [q12(-12.38), q12(-1.2), q12(-14.07)], true);
    look(w, [q12(-9.24), q12(-0.76), q12(-11.63)], true);
}

/// The drainage valve on the roof: "There is a drainage valve. Do you want to open it?" (40; its sign goes on the map).
/// Yes: the water is set up, Harry put at the valve with empty hands and the camera on it; he turns it (as his hand goes
/// round the valve turns with it, creaking, and from the second creak the water starts, louder the further it is opened).
/// The water runs; Harry is hidden while the light follows it along its tour (the keyframes' places, the camera with it);
/// without the ball in the drain the tour ends halfway with "It drains into the wrong hole. Maybe I could plug that up
/// somehow." (41). Back at the valve he turns it shut (the water stops at the second creak; with the ball in the drain
/// the key has gone down the drain) and is free.
fn turn_drainage_valve(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                let state = st(w);
                state.valve_open = 0;
                state.water_running = false;
                state.creaks = 0;
                events::set_story_flag(w, VALVE_MAP_MARK);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::show_message(w, s, true, 40, 4, 3, 0, false),
        3 => back_to_play(w, s, 0),
        4 | 5 => {
            if s0 == 4 {
                events::screen_fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0, false);
                set_up_water(w);
                w.harry.position[0] = q12(-11.45);
                w.harry.position[2] = q12(-12.95);
                w.harry.rotation[1] = q12(0.25) as i16;
                held::show(w, false);
                harry::empty_hand(w);
                camera_at_valve(w);
                next_step(w);
            }
            events::wait(w, q12(1.5), false);
        }
        6 | 7 => {
            if s0 == 6 {
                st(w).turn_frames = 0;
                next_step(w);
            }
            let state = st(w);
            state.turn_frames = state.turn_frames.wrapping_add(1);
            events::play_to_end(w, Walker::Harry, TURN_VALVE);
        }
        8 | 9 => {
            if s0 == 8 {
                water::start(w);
                water::start_splashes(w, 0);
                water::start_splashes(w, 1);
                if flag(w, BALL_IN_DRAIN) {
                    water::start_splashes(w, 2);
                }
                w.harry.anim.visible = false;
                w.environment.flare_off = true;
                camera(w, TOUR_PLACES[0], true);
                look(w, TOUR_TARGETS[0], true);
                st(w).tour_time = 0;
                next_step(w);
            }
            follow_the_water(w);
        }
        10 => {
            if flag(w, BALL_IN_DRAIN) {
                next_step(w);
            } else {
                say(w, s, 41);
            }
        }
        11 | 12 => {
            if s0 == 11 {
                w.harry.anim.visible = true;
                w.environment.flare_off = false;
                w.environment.attachment = Attachment::on_chest();
                camera_at_valve(w);
                water::stop(w);
                if flag(w, BALL_IN_DRAIN) {
                    events::set_story_flag(w, KEY_DOWN_THE_DRAIN);
                }
                let state = st(w);
                state.creaks = 0;
                state.turn_frames = 0;
                next_step(w);
            }
            let state = st(w);
            state.turn_frames = state.turn_frames.wrapping_add(1);
            events::play_to_end(w, Walker::Harry, TURN_VALVE_BACK);
        }
        _ => {
            back_to_play(w, s, 0);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            back_to_auto(w, true);
            harry::restore_weapon(w);
        }
    }
    let s0 = step(w);
    if s0 == 7 || s0 == 12 {
        turn_valve_with_hand(w, s, s0);
    }
    if st(w).water_running {
        water_sound(w, s);
    }
}

/// The light's tour along the water: the keyframe the tour time is in (1-5); past the last, or past the third without the
/// ball in the drain, the next step. On an odd keyframe the light and its target stay at the place, on an even one they
/// move on from the place before; the camera warps there and the light points along it from there (no bone carries it).
fn follow_the_water(w: &mut World) {
    let dt = w.clock.delta_time;
    let state = st(w);
    state.tour_time = state.tour_time.wrapping_add(dt as u16);
    let time = state.tour_time as i32;
    let ball = flag(w, BALL_IN_DRAIN);
    let mut i = 1;
    while i < 6 {
        if time < TOUR_TIMES[i] {
            break;
        }
        i += 1;
    }
    if i == 6 || (!ball && i > 3) {
        next_step(w);
        return;
    }
    let mut at = i >> 1;
    if ball {
        at += 2;
    }
    let (light, target) = if i & 1 != 0 {
        (TOUR_PLACES[at], TOUR_TARGETS[at])
    } else {
        let done = time.wrapping_sub(TOUR_TIMES[i - 1]);
        let span = TOUR_TIMES[i].wrapping_sub(TOUR_TIMES[i - 1]);
        let between = |from: Vector, to: Vector| -> Vector {
            let one = |a: i32, b: i32| a.wrapping_add(b.wrapping_sub(a).wrapping_mul(done) / span);
            [one(from[0], to[0]), one(from[1], to[1]), one(from[2], to[2])]
        };
        (between(TOUR_PLACES[at - 1], TOUR_PLACES[at]), between(TOUR_TARGETS[at - 1], TOUR_TARGETS[at]))
    };
    let along = crate::camera::Along::Goes("down the drain");
    events::move_camera_along(w, None, light[0], light[1], light[2], along);
    events::look_camera_along(w, None, target[0], target[1], target[2], along);
    let dy = target[1].wrapping_sub(light[1]);
    let level = crate::maps::distance_q6(target[0].wrapping_sub(light[0]), target[2].wrapping_sub(light[2]));
    let heading = maths::atan2(target[0].wrapping_sub(light[0]), target[2].wrapping_sub(light[2]));
    let a = &mut w.environment.attachment;
    a.turn_bone = None;
    a.bone = None;
    a.angles = [maths::atan2(dy, level).wrapping_neg() as i16, heading as i16, 0];
    a.place = [light[0], light[1].max(q12(-1.5)), light[2]];
}

/// While Harry turns the valve (step 7 open, step 12 shut): his hand's angle round the valve. Between keyframes 6 and 36
/// of the animation (from its third frame), the hand moving the turning way turns the valve with it: the first creak at
/// once, then a creak every second time (up to 8); at the second creak the water starts (opening) or stops (shutting).
/// Opening, the valve opens as far as it turned (0 to 358.6 degrees). The hand moving the other way only makes the next
/// creak count.
fn turn_valve_with_hand(w: &mut World, s: &mut Services<'_>, step_now: i32) {
    let world = w.harry.bones.world(RIGHT_HAND);
    let hand = world.apply(HAND_POINT);
    let angle = maths::atan2(hand[1].wrapping_mul(16).wrapping_add(q12(0.7)), hand[2].wrapping_mul(16).wrapping_add(q12(12.92)));
    let keyframe = if st(w).turn_frames > 2 {
        let first = harry::anim_info(&w.harry, w.harry.anim.status).map_or(0, |info| info.start_keyframe as i32);
        (w.harry.anim.time >> 12).wrapping_sub(first)
    } else {
        0
    };
    if (6..37).contains(&keyframe) {
        let turned = |state: &State| maths::wrap_signed(state.hand_angle.wrapping_sub(angle as u16) as i16 as i32);
        let t = turned(st(w));
        if (step_now == 7 && t < 0) || (step_now == 12 && t > 0) {
            let creaks = st(w).creaks;
            if creaks == 0 {
                requests::play_at(w, s, VALVE_FIRST_CREAK, VALVE_SOUND_PLACE, q8(0.5), 0);
                st(w).creaks = creaks.wrapping_add(1);
            } else if creaks & 1 == 0 && creaks < 8 {
                requests::play_at(w, s, VALVE_CREAK, VALVE_SOUND_PLACE, q8(0.5), 0);
                if creaks == 2 {
                    if step_now == 12 {
                        requests::stop(w, s, WATER_SOUND);
                        st(w).water_running = false;
                    } else if step_now == 7 {
                        sound::request(w, s, WATER_SOUND);
                        st(w).water_running = true;
                    }
                }
                let state = st(w);
                state.creaks = state.creaks.wrapping_add(1);
            }
            let state = st(w);
            state.valve_spin = state.valve_spin.wrapping_add(t as i16);
            if state.water_running {
                state.valve_open = state.valve_open.wrapping_sub(t as i16);
                if state.valve_open < 0 {
                    state.valve_open = 0;
                }
                if state.valve_open > deg(358.6) {
                    state.valve_open = deg(358.6);
                }
            }
        } else if st(w).creaks & 1 != 0 {
            let state = st(w);
            state.creaks = state.creaks.wrapping_add(1);
        }
    }
    st(w).hand_angle = angle as u16;
}

/// The water's sound from its place: its balance, and its loudness from how far the valve is open, fading out with the
/// distance of the point between Harry and the camera (full within 1 m, none past 17 m).
fn water_sound(w: &mut World, s: &mut Services<'_>) {
    let balance = requests::stereo_balance(w, WATER_SOUND_PLACE) >> 1;
    let [hx, hy, hz] = w.harry.position;
    let [vx, vy, vz] = w.view.camera_world.translation.map(|c| c << 4);
    let q6 = |v: i32| {
        let v = v >> 6;
        v.wrapping_mul(v)
    };
    let dx = (hx.wrapping_add(vx) >> 1).wrapping_add(q12(10.2));
    let dy = hy.wrapping_add(vy) >> 1;
    let dz = (hz.wrapping_add(vz) >> 1).wrapping_add(q12(13.35));
    let distance = (maths::sqrt(q6(dx).wrapping_add(q6(dy)).wrapping_add(q6(dz)) as u32) as i32) << 6;
    let open = st(w).valve_open as i32;
    let level = if distance < q12(1.0) {
        open
    } else if distance > q12(17.0) {
        0
    } else {
        let fade = distance.wrapping_sub(q12(1.0)).wrapping_shl(12) / q12(16.0);
        maths::mul_fixed(open, q12(1.0).wrapping_sub(fade))
    };
    requests::update_playing(w, s, WATER_SOUND as u16, balance as i8, !(level >> 4) as u8, 0);
}

// ---- The library's books --------------------------------------------------------------------------------------------

/// The book "The Monster Lurks": the first time "What's this?" (15) and, after a moment, its title (16); read again, its
/// picture fades in with chapter 3 on poltergeists (17), then fades out. Read.
fn monster_lurks_book(w: &mut World, s: &mut Services<'_>) {
    const FIRST_TIME: i32 = 3;
    const AGAIN: i32 = 6;
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::branch_on_flag(w, MONSTER_LURKS_READ, AGAIN, FIRST_TIME, false),
        3 => say(w, s, 15),
        4 => events::wait(w, q12(0.6), false),
        5 => say(w, s, 16),
        6 | 7 => {
            if s0 == AGAIN {
                shared::picture(w, s, PictureCommand::Read, MONSTER_LURKS_PICTURE);
                events::screen_fade(w, FADE_START, true, FADE_BLACK, 0, false);
                next_step(w);
            }
            shared::picture(w, s, PictureCommand::AwaitRead, 0);
        }
        8 => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false),
        9 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, 0, false);
        }
        10 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            say(w, s, 17);
        }
        11 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false);
        }
        _ => {
            back_to_play(w, s, 0);
            events::set_story_flag(w, MONSTER_LURKS_READ);
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
        }
    }
}

/// The fairy tale of the hunter and the lizard: its page fades in with the story (23), fades out; the first time Harry
/// adds "This is from an old fairy tale. I remember reading it as a kid." (30). Read.
fn fairy_tale_book(w: &mut World, s: &mut Services<'_>) {
    const DONE: i32 = -1;
    const REMARK: i32 = 8;
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                shared::picture(w, s, PictureCommand::Read, FAIRY_TALE_PICTURE);
                events::screen_fade(w, FADE_START, true, FADE_BLACK, 0, false);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false),
        3 => shared::picture(w, s, PictureCommand::AwaitRead, 0),
        4 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, 0, false);
        }
        5 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            say(w, s, 23);
        }
        6 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false);
        }
        7 => {
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            events::branch_on_flag(w, FAIRY_TALE_READ, DONE, REMARK, false);
        }
        8 => events::screen_fade(w, FADE_WAIT, false, FADE_BLACK, 0, false),
        9 => say(w, s, 30),
        _ => {
            back_to_play(w, s, 0);
            events::set_story_flag(w, FAIRY_TALE_READ);
        }
    }
}

// ---- The lockers ----------------------------------------------------------------------------------------------------

/// The rattling locker: Harry is put before it, the camera on him; he reaches for it and pulls (the locker's door moves
/// on its own, `update_lockers`); once it swung open its picture fades in with "Nothing inside." (43) and fades out. The
/// skip button (steps 3-10) has it all done at once. The camera looks down on the room and Harry is free (fading in if
/// faded out).
fn open_rattling_locker(w: &mut World, s: &mut Services<'_>) {
    const AWAIT_OPEN: i32 = 9;
    const OPEN: i32 = 10;
    const SKIPPED: i32 = 13;
    if step(w) >= 3 && step(w) < 11 && shared::skip_pressed(w) {
        fade::fade_in_default_speed(w);
        events::set_story_flag(w, REACHED_FOR_LOCKER);
        events::set_story_flag(w, LOCKER_PULLED);
        events::set_story_flag(w, LOCKER_OPEN);
        set_step(w, SKIPPED);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::set_story_flag(w, AT_LOCKER);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 | 3 => {
            if s0 == 2 {
                w.harry.position[0] = q12(-59.36);
                w.harry.position[2] = q12(18.37);
                w.harry.speed = 0;
                w.harry.rotation[1] = deg(90.0);
                camera(w, [q12(-60.16), q12(-2.7), q12(19.76)], true);
                look(w, [q12(-58.13), q12(-0.04), q12(17.57)], true);
                held::show(w, false);
                harry::empty_hand(w);
                next_step(w);
            }
            events::screen_fade(w, FADE_AUTO, true, FADE_SCREEN_BORDERS, 0, false);
        }
        4 => events::wait(w, q12(1.0), false),
        5 | 6 => {
            if s0 == 5 {
                events::set_story_flag(w, REACHED_FOR_LOCKER);
                next_step(w);
            }
            events::play_to_end(w, Walker::Harry, REACH_FOR_LOCKER);
        }
        7 | 8 => {
            if s0 == 7 {
                events::set_story_flag(w, LOCKER_PULLED);
                events::animate(w, AnimCommand::SetState, Walker::Harry, PULL_LOCKER, false);
                next_step(w);
            }
            events::wait(w, q12(2.0), false);
        }
        AWAIT_OPEN => events::branch_on_flag(w, LOCKER_OPEN, OPEN, AWAIT_OPEN, false),
        OPEN => events::fade_in_picture(w, s, EMPTY_LOCKER_PICTURE, q12(3.0), q12(1.5)),
        11 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            say(w, s, 43);
        }
        12 => events::fade_out_picture(w, s, q12(1.5), q12(3.0)),
        SKIPPED => {
            events::animate(w, AnimCommand::Reset, Walker::Harry, 0, false);
            events::set_story_flag(w, LOCKER_SCENE_OVER);
            camera(w, [q12(-60.63), q12(-4.14), q12(17.42)], true);
            look(w, [q12(-60.0), 0, q12(18.5)], true);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            next_step(w);
            held::show(w, true);
            harry::restore_weapon(w);
        }
        _ => {
            back_to_play(w, s, 0);
            if fade::faded_out(w) {
                events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            }
        }
    }
}

/// The body falling from the locker beside: the camera on the locker, Harry turned to it and hidden, a moment, the fall's
/// sound; once the door came to rest (`update_lockers`), a moment more. The fall over, Harry shown and free.
fn body_falls_from_locker(w: &mut World, s: &mut Services<'_>) {
    const AWAIT_DOOR: i32 = 4;
    const DOOR_AT_REST: i32 = 5;
    let s0 = step(w);
    match s0 {
        0..=2 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            if s0 <= 1 {
                events::set_story_flag(w, BODY_FALLS);
                camera(w, [q12(-59.93), 0, q12(20.18)], true);
                look(w, [q12(-62.99), q12(-2.29), q12(21.37)], true);
                let [x, _, z] = w.harry.position;
                w.harry.rotation[1] = maths::atan2(q12(-61.4).wrapping_sub(x), q12(20.8).wrapping_sub(z)) as i16;
                w.environment.flare_off = true;
                w.harry.anim.visible = false;
                next_step(w);
            }
            events::wait(w, q12(0.7), false);
        }
        3 | AWAIT_DOOR => {
            if s0 == 3 {
                requests::play_at(w, s, BODY_FALLS_SOUND, BODY_SOUND_PLACE, q8(0.5), 0);
                next_step(w);
            }
            events::branch_on_flag(w, BODY_DOOR_AT_REST, DOOR_AT_REST, AWAIT_DOOR, false);
        }
        DOOR_AT_REST => events::wait(w, q12(0.8), false),
        _ => {
            back_to_play(w, s, 0);
            events::set_story_flag(w, BODY_FALLEN);
            w.harry.anim.visible = true;
            w.environment.flare_off = false;
        }
    }
}

/// The lockers each frame. With no time passing (the game paused) only drawn: the body's locker's inside once it fell,
/// the rattling one's once opened, the three doors. Else: the body's locker door bursts open (a shake, its sound), swings
/// to -168.8 degrees with a bang and bounces back and forth, half as far each time, until it rests (then its flag;
/// afterwards it stands at -157.4). The rattling locker: until Harry pulled it, the door now and then rattles (1 in 32 a
/// frame, a random kick, bouncing off its frame with a rattle). Pulled, it jerks open and bangs shut (a shake), waits 3
/// seconds, then swings open faster and faster with the cat jumping out (its flag once past 39.4 degrees), stopping at
/// 67.5 (or at once when the scene is over or faded out). Opened earlier, it stands open. The two door halves move
/// together.
fn update_lockers(w: &mut World, s: &mut Services<'_>) {
    let m = st(w).models;
    let add_body_inside = |w: &mut World| map::add_object(w, m.body_locker_inside, BODY_LOCKER_INSIDE_AT, [0, 0, 0]);
    let add_inside = |w: &mut World| map::add_object(w, m.locker_inside, LOCKER_INSIDE_AT, [0, 0, 0]);
    let draw_doors = |w: &mut World| {
        let (door, body_door) = (st(w).locker_door, st(w).body_door);
        map::add_object(w, m.locker_door_0, LOCKER_DOOR_AT, [0, door, 0]);
        map::add_object(w, m.locker_door_1, LOCKER_DOOR_AT, [0, door, 0]);
        map::add_object(w, m.body_locker_door, BODY_LOCKER_DOOR_AT, [0, body_door, 0]);
    };
    if w.clock.delta_time == 0 {
        if flag(w, BODY_FALLS) {
            add_body_inside(w);
        }
        if flag(w, REACHED_FOR_LOCKER) && flag(w, LOCKER_PULLED) {
            add_inside(w);
        }
        draw_doors(w);
        return;
    }
    if flag(w, BODY_FALLS) && !flag(w, BODY_DOOR_AT_REST) {
        if st(w).locker_stage == 6 {
            input::start_pattern(w, 18);
            let at = BODY_LOCKER_DOOR_AT;
            requests::play_at(w, s, BODY_DOOR_BURSTS, at, 255, requests::ANY_DISTANCE);
            let state = st(w);
            state.door_speed = deg(-11.3) as i32;
            state.locker_stage = 7;
            state.door_wait = 0;
        }
        let state = st(w);
        state.body_door = state.body_door.wrapping_add(state.door_speed as i16);
        if state.door_speed == deg(-11.3) as i32 {
            if state.body_door < deg(-168.8) {
                state.body_door = deg(-168.8);
                state.door_speed = deg(2.9) as i32;
                requests::play_at(w, s, LOCKER_BANG, BODY_LOCKER_DOOR_AT, 255, requests::ANY_DISTANCE);
            }
        } else if (state.body_door < deg(-168.8) && state.door_speed < 0) || (state.body_door >= deg(-157.45) && state.door_speed > 0) {
            let back = state.door_speed.wrapping_neg() >> 1;
            state.door_speed = back;
            if back.wrapping_abs() == 1 {
                state.door_speed = 0;
            }
        }
        if st(w).door_speed == 0 {
            events::set_story_flag(w, BODY_DOOR_AT_REST);
        }
        add_body_inside(w);
    } else if flag(w, BODY_DOOR_AT_REST) {
        st(w).body_door = deg(-157.4);
        add_body_inside(w);
    }
    if !flag(w, REACHED_FOR_LOCKER) || !flag(w, LOCKER_PULLED) {
        if st(w).door_speed == 0 && w.random.next_15_bits() as u32 % 32 == 0 {
            let kick = (w.random.next_15_bits() as u32 % 8) as i32 + 2;
            st(w).door_speed = kick.wrapping_neg();
        }
        let speed = st(w).door_speed;
        if speed != 0 {
            let state = st(w);
            if speed.wrapping_abs() == 1 {
                state.locker_door = state.locker_door.wrapping_add(speed as i16);
            }
            state.locker_door = state.locker_door.wrapping_add(state.door_speed as i16);
            if state.door_speed > 0 {
                if state.locker_door > 0 {
                    requests::play_at(w, s, LOCKER_RATTLE, LOCKER_SOUND_PLACE, q8(0.5), 0);
                    st(w).locker_door = 0;
                    // The game draws its numbers only as it needs them: one to stop a fast door (from 8 on), one for
                    // the swing back when it does not stop.
                    let speed = st(w).door_speed;
                    if speed >= 8 && w.random.next_15_bits() as u32 % 4 == 0 {
                        st(w).door_speed = 0;
                    } else {
                        let r = (w.random.next_15_bits() as u32 % 4) as i32;
                        st(w).door_speed = r.wrapping_sub(speed).wrapping_add(1);
                    }
                    let state = st(w);
                    state.door_speed = state.door_speed.min(0);
                }
            } else if state.locker_door < deg(-1.8) {
                requests::play_at(w, s, LOCKER_RATTLE, LOCKER_SOUND_PLACE, q8(0.5), 0);
                let r = (w.random.next_15_bits() as u32 % 4) as i32;
                let state = st(w);
                state.door_speed = (!r).wrapping_sub(state.door_speed);
                state.door_speed = state.door_speed.max(1);
            }
        }
    } else if !flag(w, LOCKER_OPEN) || st(w).locker_stage == 5 {
        match st(w).locker_stage {
            stage @ (0 | 1) => {
                let state = st(w);
                if stage == 0 {
                    state.door_speed = deg(-1.45) as i32;
                    state.door_wait = 0;
                    state.locker_stage = 1;
                }
                state.locker_door = state.locker_door.wrapping_add(state.door_speed as i16);
                if state.locker_door < deg(-2.9) {
                    input::start_pattern_at(w, 18, 0x60);
                    requests::play_at(w, s, LOCKER_BANG, LOCKER_SOUND_PLACE, q8(0.7657), requests::ANY_DISTANCE);
                    let state = st(w);
                    state.locker_door = deg(-2.9);
                    state.door_speed = deg(1.45) as i32;
                    state.locker_stage = 2;
                }
            }
            2 => {
                let state = st(w);
                state.door_speed = state.door_speed.wrapping_sub(2);
                state.locker_door = state.locker_door.wrapping_add(state.door_speed as i16);
                if state.locker_door > 0 {
                    requests::play_at(w, s, LOCKER_BANG, LOCKER_SOUND_PLACE, q8(0.7657), requests::ANY_DISTANCE);
                    let state = st(w);
                    state.door_speed = q12(-10.0);
                    state.locker_door = 0;
                    state.locker_stage = 3;
                }
            }
            3 => {
                let dt = w.clock.delta_time;
                let state = st(w);
                state.door_wait = state.door_wait.wrapping_add(dt as i16);
                if state.door_wait as i32 > q12(3.0) {
                    state.locker_stage = 4;
                }
            }
            4 | 5 => {
                let dt = w.clock.delta_time;
                let state = st(w);
                state.door_speed = state.door_speed.wrapping_add(maths::mul_fixed(dt, q12(4.0)));
                state.door_speed = state.door_speed.min(q12(-2.0));
                state.locker_door = state.locker_door.wrapping_add((state.door_speed >> 12) as i16);
                add_inside(w);
                if st(w).locker_stage == 4 && st(w).locker_door < deg(-5.7) {
                    requests::play_at(w, s, CAT_JUMPS, LOCKER_DOOR_AT, q8(0.5), 0);
                    st(w).locker_stage = 5;
                }
                if st(w).locker_door < deg(-39.4) {
                    events::set_story_flag(w, LOCKER_OPEN);
                }
                if flag(w, LOCKER_SCENE_OVER) || fade::faded_out(w) || st(w).locker_door < deg(-67.5) {
                    let state = st(w);
                    state.locker_door = deg(-67.5);
                    state.locker_stage = 6;
                }
            }
            _ => {}
        }
    } else {
        st(w).locker_door = deg(-157.5);
        add_inside(w);
        if !flag(w, BODY_FALLS) {
            st(w).locker_stage = 6;
        }
    }
    draw_doors(w);
}

// ---- The light in the sky -------------------------------------------------------------------------------------------

/// The light in the sky on the roof: its picture and the cutscene load while a hum starts (loudness rising to full over 4
/// seconds, its pitch wavering); Harry, his hands empty and the flashlight on, plays the cutscene's track: "What?" (46,
/// spoken), the timeline runs to 30 seconds, "That light!?" (47); he looks up at it (2.5 seconds), after 4 seconds the
/// light moves off, at 6 the step ends and a last 2.5 seconds pass with the hum fading. He is free with the Channeling
/// Stone, the light seen; the hum stops. Each frame the light is drawn from step 6 to 9, and while the timeline runs Harry
/// and the camera follow it.
fn light_in_the_sky(w: &mut World, s: &mut Services<'_>) {
    let time = st(w).hum_time;
    let quarter = time >> 2;
    let data = std::sync::Arc::clone(&w.data);
    let wave = maths::sin(&data, quarter);
    let slow_wave = maths::cos(&data, time >> 4);
    let pitch = (wave * 2 + slow_wave + maths::cos(&data, maths::sin(&data, quarter * 2))) >> 9;
    let dt = w.clock.delta_time;
    if step(w) >= 10 {
        let state = st(w);
        state.hum_level = state.hum_level.wrapping_sub(maths::mul_fixed(dt, q12(0.5)) as i16);
        if state.hum_level < 0 {
            state.hum_level = 0;
        }
        let level = state.hum_level as i32 >> 4;
        requests::update_playing(w, s, LIGHT_HUM as u16, 0, !level as u8, pitch as i8);
    } else if step(w) > 0 {
        let state = st(w);
        state.hum_level = state.hum_level.wrapping_add(maths::mul_fixed(dt, q12(0.25)) as i16);
        if state.hum_level as i32 > q12(0.9961) {
            state.hum_level = q12(0.9961) as i16;
        }
        let level = state.hum_level as i32 >> 4;
        requests::update_playing(w, s, LIGHT_HUM as u16, 0, !level as u8, pitch as i8);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                st(w).spoken_line = 0;
                crate::effects::shine::read_picture(w, s);
                shared::read_track(w, s, LIGHT_TRACK);
                let state = st(w);
                state.cutscene_time = -1;
                state.hum_level = 0;
                state.hum_time = 0;
                state.sky_light = SKY_LIGHT_START;
                fade::fade_in_default_speed(w);
                sound::request(w, s, LIGHT_HUM);
                requests::update_playing(w, s, LIGHT_HUM as u16, 0, 255, 0);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => {
            if crate::map::chunks_loaded(w, s) {
                shared::wait_then(w, s, track_taken);
            }
        }
        3..=5 => {
            if s0 == 3 {
                st(w).cutscene_time = 0;
                events::screen_fade(w, FADE_START, true, FADE_CUTSCENE_BORDERS, 0, false);
                held::show(w, false);
                harry::empty_hand(w);
                w.environment.flashlight_on(&mut w.save.item_toggles);
                next_step(w);
            }
            if s0 <= 4 {
                events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, 0, false);
            }
            let line = st(w).spoken_line;
            let line = events::show_spoken_message(w, s, 46, &LIGHT_VOICES, line);
            st(w).spoken_line = line;
        }
        6 => {
            let time = st(w).cutscene_time;
            let time = events::advance_cutscene_timer(w, time, q12(40.0), 0, q12(30.0), true, true);
            st(w).cutscene_time = time;
            place_light(w);
        }
        7 => {
            say(w, s, 47);
            place_light(w);
        }
        8 => {
            let bone = w.harry.bones.world(HEAD);
            let data = std::sync::Arc::clone(&w.data);
            w.camera.look_from_bone(&data, &bone, [0, 0, 0], LIGHT_LOOK_PLACE);
            place_light(w);
            events::wait(w, q12(2.5), false);
        }
        9 => {
            place_light(w);
            let delta = w.clock.delta_time;
            w.states.play_step_data[0] = w.states.play_step_data[0].wrapping_add(delta);
            if w.states.play_step_data[0] > q12(4.0) {
                let state = st(w);
                state.sky_light[0] = state.sky_light[0].wrapping_add(maths::mul_fixed(delta, q12(-1.2)));
                state.sky_light[1] = state.sky_light[1].wrapping_add(maths::mul_fixed(delta, q12(-0.4)));
            }
            if w.states.play_step_data[0] > q12(6.0) {
                next_step(w);
            }
        }
        10 => events::wait(w, q12(2.5), false),
        _ => {
            back_to_play(w, s, 0);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            back_to_auto(w, true);
            events::set_story_flag(w, LIGHT_SEEN);
            events::item_command(w, s, ItemCommand::Add, CHANNELING_STONE, 1, false);
            held::show(w, true);
            harry::restore_weapon(w);
            st(w).cutscene_time = -1;
            requests::stop(w, s, LIGHT_HUM);
        }
    }
    let state = st(w);
    state.hum_time = state.hum_time.wrapping_add(dt);
    let time = state.cutscene_time;
    if time >= 0 {
        shared::place_harry(w, HERO, time);
        shared::camera_along_track(w, time);
    }
}

/// The wait for the light's cutscene over: its track taken (by the wait), the next step.
fn track_taken(w: &mut World, _s: &mut Services<'_>) {
    next_step(w);
}

/// The light in the sky put for this step at its place.
fn place_light(w: &mut World) {
    let at = st(w).sky_light;
    crate::effects::shine::place(w, at, q12(0.5) as u16, q12(0.05) as u16, 0);
}

// ---- The map's objects and enemies ----------------------------------------------------------------------------------

/// The map's objects: the locker room's camera automatic, the footsteps' time 0; the models named; fewer enemies on easy.
fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let mut m = Models {
        ball: map::set_model_name(w, BALL_NAME),
        valve: map::set_model_name(w, VALVE_NAME),
        locker_door_0: map::set_model_name(w, LOCKER_DOOR_0_NAME),
        locker_door_1: map::set_model_name(w, LOCKER_DOOR_1_NAME),
        body_locker_door: map::set_model_name(w, BODY_LOCKER_DOOR_NAME),
        locker_inside: map::set_model_name(w, LOCKER_INSIDE_NAME),
        body_locker_inside: map::set_model_name(w, BODY_LOCKER_INSIDE_NAME),
        key: map::set_model_name(w, KEY_NAME),
        common: [0; 6],
    };
    m.common = COMMON_MODELS.map(|name| map::set_model_name(w, name));
    if w.save.difficulty == EASY {
        for child in [1, 5, 6, 7] {
            chars::set_spawn_flags(w, GREY_CHILD, child, 0);
        }
        chars::set_spawn_flags(w, CREEPER, 5, 0);
        chars::set_spawn_flags(w, CREEPER, 6, 0);
    }
    let state = st(w);
    state.models = m;
    state.locker_camera = 0;
    state.footsteps_time = 0;
}

/// The times the footsteps on the stairs play, by how many played: Harry's time on the stairs (4.12 seconds).
const FOOTSTEP_TIMES: [i32; 6] = [q12(2.5), q12(4.0), q12(4.6), q12(7.4), q12(8.6), q12(9.3)];

/// Each frame, by the 40 m chunk Harry is in: on the roof the valve, and the ball once in the drain. In the locker room the
/// lockers (`update_lockers`) and the Library Reserve Key once the body fell, until taken; by the lockers the camera:
/// before Harry came to them it follows him from the end of the row (fixed past -60 m), after the body fell it watches
/// him from the lockers (fixed short of 18.6 m); away from them the automatic camera comes back. While the locker scene
/// is over and the body has not fallen, the camera looks down on the lockers. Until heard, the footsteps on the stairs
/// play at their times as Harry stays (fully counted west of -100 m, in part within the next metre); left after any
/// played, they are heard. Then the pick-ups not taken.
fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let m = st(w).models;
    if in_chunks(w, (1, -1, 0, 0), (1, -1, 0, 0)) {
        let spin = st(w).valve_spin;
        map::add_object(w, m.valve, VALVE_AT, [spin, 0, 0]);
        if flag(w, BALL_IN_DRAIN) {
            map::add_object(w, m.ball, BALL_AT, [0, 0, 0]);
        }
    }
    if in_chunks(w, (1, -2, -1, -2), (0, 0, -1, 1)) {
        update_lockers(w, s);
        if flag(w, BODY_FALLEN) && !flag(w, RESERVE_KEY_TAKEN) {
            map::add_object(w, m.key, RESERVE_KEY_AT, RESERVE_KEY_TURN);
        }
        locker_room_camera(w);
    }
    if flag(w, LOCKER_SCENE_OVER) && !flag(w, BODY_FALLS) {
        camera(w, [q12(-60.63), q12(-4.14), q12(17.42)], true);
        let z = w.harry.position[2];
        look(w, [q12(-60.0), 0, if z < q12(18.5) { q12(18.5) } else { z }], false);
        st(w).locker_camera = 0;
    }
    if !flag(w, FOOTSTEPS_HEARD) && in_chunks(w, (1, -3, -1, -3), (1, 4, -1, 4)) {
        let x = w.harry.position[0];
        let dt = w.clock.delta_time;
        let state = st(w);
        if x < q12(-100.0) {
            state.footsteps_time = state.footsteps_time.wrapping_add(dt);
        } else if x < q12(-99.0) {
            state.footsteps_time = state.footsteps_time.wrapping_add(maths::mul_fixed(dt, x.wrapping_add(q12(100.0))));
        }
        let played = state.footsteps as usize;
        if played < FOOTSTEP_TIMES.len() && state.footsteps_time > FOOTSTEP_TIMES[played] {
            requests::play_at(w, s, FOOTSTEPS_SOUND, FOOTSTEPS_PLACE, 0xFF, requests::ANY_DISTANCE);
            let state = st(w);
            state.footsteps = state.footsteps.wrapping_add(1);
        }
    } else if st(w).footsteps != 0 {
        events::set_story_flag(w, FOOTSTEPS_HEARD);
    }
    objects::show_pickups(w, &m.common, &GROUND_PICKUPS);
}

/// The locker room's camera (see `update_world_objects`).
fn locker_room_camera(w: &mut World) {
    let [x, _, z] = w.harry.position;
    if x < q12(-57.5) && z < q12(21.6) {
        if !flag(w, AT_LOCKER) {
            if x > q12(-60.0) {
                if st(w).locker_camera == 2 {
                    st(w).locker_camera = 0;
                }
                let warp = st(w).locker_camera == 0;
                camera(w, [q12(-61.18), q12(-3.0), z.wrapping_add(q12(0.49))], warp);
                look(w, [q12(-58.48), q12(-0.31), z.wrapping_sub(q12(0.72))], warp);
                st(w).locker_camera = 1;
            } else {
                camera(w, [q12(-58.48), q12(-1.88), q12(22.3)], true);
                look(w, [q12(-60.88), q12(-1.23), q12(19.16)], true);
                st(w).locker_camera = 2;
            }
        } else if flag(w, BODY_FALLEN) {
            if z > q12(18.6) {
                let warp = st(w).locker_camera == 0;
                camera(w, [q12(-60.27), q12(-0.41), z.wrapping_sub(q12(2.25))], warp);
                look(w, [q12(-59.75), q12(-1.09), z.wrapping_add(q12(1.65))], warp);
                st(w).locker_camera = 1;
            } else {
                st(w).locker_camera = 0;
                camera(w, [q12(-60.15), q12(-3.3), q12(20.52)], true);
                look(w, [q12(-59.98), q12(-0.85), q12(17.36)], true);
            }
        }
    } else {
        if st(w).locker_camera == 2 {
            st(w).locker_camera = 1;
        }
        let warp = st(w).locker_camera != 0;
        back_to_auto(w, warp);
        st(w).locker_camera = 0;
    }
}

/// Which enemies come: once the Classroom Key is taken two more grey children (not on easy); once the Library Reserve Key
/// is taken more again (some only on normal or hard, two only on hard). The creepers come by Harry's health, counted lower
/// on easy (-50) and normal (-25): one above 20, two more above 60, two more above 80.
fn choose_enemies(w: &mut World, _s: &mut Services<'_>) {
    let difficulty = w.save.difficulty;
    if flag(w, CLASSROOM_KEY_TAKEN) && difficulty != EASY {
        chars::set_spawn_flags(w, GREY_CHILD, 9, SPAWN_0 | SPAWN_1);
        chars::set_spawn_flags(w, GREY_CHILD, 10, SPAWN_0 | SPAWN_1);
    }
    if flag(w, RESERVE_KEY_TAKEN) {
        if difficulty != EASY {
            chars::set_spawn_flags(w, GREY_CHILD, 12, SPAWN_0 | SPAWN_1);
        }
        if difficulty == HARD {
            chars::set_spawn_flags(w, GREY_CHILD, 13, SPAWN_0 | SPAWN_1);
            chars::set_spawn_flags(w, GREY_CHILD, 11, SPAWN_0 | SPAWN_1 | SPAWN_2);
        }
        chars::set_spawn_flags(w, GREY_CHILD, 14, SPAWN_0 | SPAWN_1 | SPAWN_3);
        chars::set_spawn_flags(w, GREY_CHILD, 15, SPAWN_0 | SPAWN_1);
    }
    let mut health = w.harry.health;
    if difficulty == EASY {
        health = health.wrapping_sub(q12(50.0));
    }
    if difficulty == NORMAL {
        health = health.wrapping_sub(q12(25.0));
    }
    let come = |above: i32| if health > above { SPAWN_0 | SPAWN_1 } else { 0 };
    chars::set_spawn_flags(w, CREEPER, 0, come(q12(20.0)));
    chars::set_spawn_flags(w, CREEPER, 1, come(q12(60.0)));
    chars::set_spawn_flags(w, CREEPER, 2, come(q12(60.0)));
    chars::set_spawn_flags(w, CREEPER, 3, come(q12(80.0)));
    chars::set_spawn_flags(w, CREEPER, 4, come(q12(80.0)));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::maths::Random;
    use crate::records::maps::Map;

    fn school() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w.clock.delta_time = 68;
        w
    }

    /// The rattling locker's door swinging shut past its frame (Version 1's maps/map1_s03.rs `update_lockers`): the game
    /// draws a number to stop it only when it came fast (8 on), and one for the swing back only when it does not stop:
    /// a slow door draws one number, a fast one one or two.
    #[test]
    fn the_rattling_door_draws_its_numbers_as_it_needs_them() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut rattle = |seed: u32, speed: i32| {
                let mut w = school();
                w.random = Random { seed };
                st(&mut w).locker_door = -(speed as i16) + 1;
                st(&mut w).door_speed = speed;
                update_lockers(&mut w, s);
                let mut drawn = Random { seed };
                let mut n = 0;
                while drawn != w.random {
                    drawn.next_15_bits();
                    n += 1;
                    assert!(n < 4, "seed {seed} speed {speed}");
                }
                (n, st(&mut w).door_speed, st(&mut w).locker_door)
            };
            // Slow: one number, the swing back.
            let mut first = Random { seed: 1 };
            let r = (first.next_15_bits() as u32 % 4) as i32;
            assert_eq!(rattle(1, 3), (1, (r - 3 + 1).min(0), 0));
            // Fast: stopped on a draw of 0 (one number), else swung back by a second.
            let mut stops = false;
            let mut swings = false;
            for seed in 1..64 {
                let mut d = Random { seed };
                let r1 = d.next_15_bits() as u32 % 4;
                let r2 = (d.next_15_bits() as u32 % 4) as i32;
                if r1 == 0 {
                    assert_eq!(rattle(seed, 8), (1, 0, 0));
                    stops = true;
                } else {
                    assert_eq!(rattle(seed, 8), (2, (r2 - 8 + 1).min(0), 0));
                    swings = true;
                }
            }
            assert!(stops && swings);
        });
    }
}
