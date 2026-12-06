// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map1_s02: the school in the other world, its first floor, courtyard and the way to the boiler room.
//!
//! Harry wakes in the dark courtyard by a clock tower that was not there before. The Picture Card slides into the slot
//! of the door with no knob; the payphone rings with Cheryl's voice; the bathroom door swings open by itself onto the
//! shotgun; two valves turn the doors to the boiler room; the box he stands on there goes down into the dark. The
//! Classroom Key lies where the drain took it in map1_s03. The fans turn and hum and the pick-ups lie about.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map1_s02.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the spoken lines' voices, the pick-ups' places).
//! The room music is `maps::music`'s (shared with map1_s03).
//!
//! Left out, with who decided it (the console's): the screen memory a picture covered kept aside and put back (a picture
//! is our own 2D drawing by its number), the wait for the phone's model from the disc (the model is ready when asked).
//!
//! The file's table of event functions, by their place in it: 0 door jammed, 1 door locked, 2 door unlocked, 3 a pick-up,
//! 5 the arrival, 6 the Golden Sun, 7 the Silver Moon, 8 the tower's door, 10 the door with the slot, 11 the Picture Card
//! slid in, 12 the Picture Card, 13 the Rubber Ball, 14 the phone call, 15 the bathroom door, 16 the book, 17 the shotgun,
//! 18 a valve, 19 the lift, 20 the Classroom Key, 21 the arrival's autosave loaded. No event of the table calls 4 (the
//! lobby key) or 9 (the trial version's end).

use engine::Services;

use crate::effects::water::{self, Segment};
use crate::events::{
    self, AnimCommand, BORDERS_GONE, BORDERS_SHOWN, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START,
    FADE_WAIT, PictureCommand, Walker,
};
use crate::items::held;
use crate::maps::objects::{self, LyingPickup};
use crate::maps::pickups::{self, Pickup};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_auto, back_to_play, deg, flag, next_step, q8, q12, say, set_step, step};
use crate::maps::{MapState, clear_story_flag, doors, inspect};
use crate::maths::{self, Vector};
use crate::sound::{self, requests};
use crate::{PlayState, World, chars, harry, map};

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (7, chars::Update::Stalker),
    (8, chars::Update::Stalker),
    (9, chars::Update::Stalker),
    (11, chars::Update::Creeper),
];

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The courtyard reached (cleared while Harry walks in); the Picture Card, the Rubber Ball, the shotgun and the Classroom
/// Key taken; the door with the slot seen; the key gone down the drain in map1_s03.
const COURTYARD_REACHED: i32 = 92;
const PICTURE_CARD_TAKEN: i32 = 93;
const SLOT_DOOR_SEEN: i32 = 94;
const SHOTGUN_TAKEN: i32 = 95;
const RUBBER_BALL_TAKEN: i32 = 110;
const KEY_DOWN_THE_DRAIN: i32 = 113;
const CLASSROOM_KEY_TAKEN: i32 = 114;
/// The bathroom door swung open; "The Monster Lurks" read; the phone call over and the phone not shown; the door's swing
/// heard (the music changes); the phone heard ringing; the lift down.
const BATHROOM_DOOR_OPEN: i32 = 96;
const MONSTER_LURKS_READ: i32 = 97;
const PHONE_CALL_OVER: i32 = 98;
const PHONE_HIDDEN: i32 = 99;
const DOOR_SWING_HEARD: i32 = 121;
const PHONE_RINGING: i32 = 122;
const LIFT_DOWN: i32 = 120;
/// Harry at the first valve or at the second; the boiler room's doors open.
const AT_FIRST_VALVE: i32 = 118;
const AT_SECOND_VALVE: i32 = 119;
const BOILER_DOORS_OPEN: i32 = 362;
/// Set only while the arrival's autosave is written: its event runs when that save is loaded.
const AUTOSAVE_ON_ARRIVAL: i32 = 225;
/// Map marks: the question mark in the courtyard, the arrows at the secret door, at the reception.
const COURTYARD_QUESTION_MARK: i32 = 1202;
const SECRET_DOOR_ARROWS: i32 = 1207;
const RECEPTION_ARROWS: i32 = 1151;

// ---- The code's own values, read from the map's file ----------------------------------------------------------------

/// The arrival's spoken lines' voices.
const ARRIVAL_VOICES: [u16; 3] = [4179, 4175, 4157];

/// Where sounds play: the card in the slot and the slot's sound; the first valve and the second; the doors turning.
const CARD_SOUND_PLACE: Vector = [228761, -4505, 79052];
const SLOT_SOUND_PLACE: Vector = [229376, -4915, 79052];
const FIRST_VALVE_SOUND_PLACE: Vector = [247808, -2867, -249856];
const SECOND_VALVE_SOUND_PLACE: Vector = [247808, -2867, -241664];
const DOORS_SOUND_PLACE: Vector = [239206, -4096, -245760];

/// The world objects' models, by name: the fan, the bathroom door, the shotgun, the two valves, the boiler room's two
/// doors, the lift's box, a key (the Picture Card's and the Classroom Key's), the phone's two parts, the Rubber Ball, the
/// save point's.
const FAN_NAME: &str = "FAN_HIDE";
const BATHROOM_DOOR_NAME: &str = "DOOR_HID";
const SHOTGUN_NAME: &str = "GUN_HIDE";
const VALVE_1_NAME: &str = "RING1_HI";
const VALVE_2_NAME: &str = "RING2_HI";
const DOOR_2_NAME: &str = "DOOR2_HI";
const DOOR_1_NAME: &str = "DOOR1_HI";
const LIFT_BOX_NAME: &str = "BOX_HIDE";
const KEY_NAME: &str = "KEY_HIDE";
const PHONE_3_NAME: &str = "PHONE3_H";
const PHONE_2_NAME: &str = "PHONE2_H";
const RUBBER_BALL_NAME: &str = "BOLL_HID";
const SAVE_POINT_NAME: &str = "PAD_NEAR";
/// The common pick-ups' models, in the game's order: first aid kit, health drink, ampoule, bullets, shells, shotgun shells.
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];

/// The objects' places (and headings) as the map's set-up gives them.
const BATHROOM_DOOR_AT: Vector = [q12(18.37), q12(-0.8), q12(59.51)];
const SHOTGUN_AT: (Vector, i16) = ([q12(17.8643), q12(-0.04), q12(59.5135)], deg(-215.3));
const VALVE_1_AT: Vector = [q12(60.5), q12(-1.04), q12(-61.0)];
const VALVE_2_AT: Vector = [q12(60.5), q12(-1.04), q12(-59.0)];
const DOOR_2_AT: Vector = [q12(58.4), 0, q12(-60.4)];
const DOOR_1_AT: Vector = [q12(58.4), 0, q12(-59.6)];
const LIFT_BOX_AT: Vector = [q12(54.47), 0, q12(-60.0)];
const PICTURE_CARD_AT: (Vector, i16) = ([q12(139.199), q12(-0.8753), q12(99.3733)], deg(46.2));
const PHONE_AT: (Vector, i16) = ([q12(18.974), q12(-0.9), q12(143.515)], deg(-78.3));
const CLASSROOM_KEY_AT: (Vector, i16) = ([q12(-16.51), q12(-0.11), q12(-51.54)], deg(-19.3));
const RUBBER_BALL_AT: Vector = [q12(100.124), q12(-1.08), q12(101.166)];
const SAVE_POINT_AT: (Vector, i16) = ([q12(60.14), q12(-0.902), q12(141.763)], deg(92.4));
/// The two fans, their places.
const FANS_AT: [Vector; 2] = [[q12(100.0), q12(-1.6), q12(142.9)], [q12(100.0), q12(-1.6), q12(145.25)]];

/// The pick-ups lying about, by map point (107-117), else a first aid kit with no flag.
const PICKUPS: [Pickup; 11] = [
    Pickup { point: 107, kind: CommonPickup::Ampoule, flag: 615 },
    Pickup { point: 108, kind: CommonPickup::ShotgunShells, flag: 616 },
    Pickup { point: 109, kind: CommonPickup::ShotgunShells, flag: 617 },
    Pickup { point: 110, kind: CommonPickup::FirstAidKit, flag: 618 },
    Pickup { point: 111, kind: CommonPickup::HandgunBullets, flag: 619 },
    Pickup { point: 112, kind: CommonPickup::HandgunBullets, flag: 620 },
    Pickup { point: 113, kind: CommonPickup::HandgunBullets, flag: 621 },
    Pickup { point: 114, kind: CommonPickup::Ampoule, flag: 622 },
    Pickup { point: 115, kind: CommonPickup::HealthDrink, flag: 623 },
    Pickup { point: 116, kind: CommonPickup::FirstAidKit, flag: 624 },
    Pickup { point: 117, kind: CommonPickup::HealthDrink, flag: 625 },
];

/// The pick-ups lying on the ground: their chunks, flags, common model and place and turn.
const GROUND_PICKUPS: [LyingPickup; 11] = [
    LyingPickup { x: (0, 0, -1, 1), z: (1, -2, -1, -2), taken: 615, model: 2, at: [78028, -4096, -238223], turn: [0, 0, 0] },
    LyingPickup { x: (0, 0, -1, 1), z: (1, -2, -1, -2), taken: 616, model: 5, at: [78438, -4096, -236462], turn: [0, 182, 0] },
    LyingPickup { x: (0, 0, -1, 1), z: (1, -2, -1, -2), taken: 617, model: 5, at: [78233, -4096, -235110], turn: [0, 261, 0] },
    LyingPickup { x: (1, 3, -1, 3), z: (1, 4, -1, 4), taken: 618, model: 0, at: [402227, -2252, 573849], turn: [0, 193, 0] },
    LyingPickup { x: (1, 3, -1, 3), z: (1, 4, -1, 4), taken: 619, model: 3, at: [399441, -2252, 567705], turn: [0, 477, 0] },
    LyingPickup { x: (0, 0, -1, 1), z: (1, 4, -1, 4), taken: 620, model: 3, at: [89538, -2088, 581222], turn: [0, 0, 0] },
    LyingPickup { x: (1, 2, -1, 2), z: (0, 0, -1, 1), taken: 621, model: 3, at: [235110, -1679, 74096], turn: [0, 147, 0] },
    LyingPickup { x: (1, 3, -1, 3), z: (0, 0, -1, 1), taken: 622, model: 2, at: [399634, -2269, 74018], turn: [0, 0, 0] },
    LyingPickup { x: (1, 2, -1, 2), z: (1, 4, -1, 4), taken: 623, model: 1, at: [251043, -3522, 586956], turn: [0, 273, 0] },
    LyingPickup { x: (1, 2, -1, 2), z: (1, 4, -1, 4), taken: 624, model: 0, at: [251535, -3645, 573399], turn: [0, 580, 0] },
    LyingPickup { x: (1, 3, -1, 3), z: (1, 2, -1, 2), taken: 625, model: 1, at: [448512, -2252, 233062], turn: [0, 0, 0] },
];

/// Pictures: the Golden Sun and the Silver Moon in their places, the door with the slot and the slot, the book.
const GOLDEN_SUN_PICTURE: i32 = 1851;
const SILVER_MOON_PICTURE: i32 = 1944;
const SLOT_DOOR_PICTURE: i32 = 1934;
const SLOT_PICTURE: i32 = 1935;
const MONSTER_LURKS_PICTURE: i32 = 1891;

/// Items: the Classroom Key, the Picture Card, the Rubber Ball, the shotgun (with 6 shells), the phone in Harry's hand.
const CLASSROOM_KEY: u8 = 70;
const PICTURE_CARD: u8 = 85;
const RUBBER_BALL: u8 = 99;
const SHOTGUN: u8 = 162;
const SHOTGUN_SHELLS_WITH_IT: i32 = 6;
const PHONE: i32 = 164;

/// Sounds: the card in the slot and the slot's; the lift; a valve, the doors turning; the fans; the phone picked up, hung
/// up; the voice lines: the phone ringing, Cheryl on the phone, the door's swing.
const CARD_IN_SLOT: i32 = 1454;
const SLOT_SOUND: i32 = 1343;
const LIFT_SOUND: i32 = 1451;
const VALVE_SOUND: i32 = 1452;
const DOORS_TURNING: i32 = 1453;
const FAN_HUM: i32 = 1455;
const PHONE_PICKED_UP: i32 = 1456;
const PHONE_HUNG_UP: i32 = 1457;
const PHONE_RING_VOICE: i32 = 4149;
const CHERYL_ON_THE_PHONE: i32 = 4150;
const DOOR_SWING_VOICE: i32 = 4152;
/// The sound task that stops the voice line.
const STOP_VOICE: i32 = 19;

/// Characters, spawn flags, the difficulties.
const GREY_CHILD: i32 = 8;
const CREEPER: i32 = 11;
const SPAWN_0: i32 = 1;
const SPAWN_1: i32 = 2;
const SPAWN_2: i32 = 4;
const SPAWN_3: i32 = 8;
const EASY: i32 = -1;
const HARD: i32 = 1;

/// Harry's animations: looking about on arrival, sliding the card in and stepping back, the phone call (picking it up,
/// then listening), on the lift, his walk to a waypoint.
const LOOK_ABOUT: i32 = 74;
const SLIDE_CARD: i32 = 94;
const STEP_BACK: i32 = 95;
const PICK_UP_PHONE: i32 = 97;
const LISTEN: i32 = 98;
const ON_THE_LIFT: i32 = 106;
const WALK: i32 = 53;

/// The collision triggers: the objects', the boiler room doors' closed.
const OBJECTS_COLLIDE: u16 = 1 << 1;
const DOORS_CLOSED: u16 = 1 << 2;

// ---- The place's state ----------------------------------------------------------------------------------------------

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The arrival: the camera reached its first place; the spoken lines' place.
    pub camera_arrived: bool,
    pub spoken_line: u8,
    /// The bathroom door's swing, time since it started.
    pub door_time: u16,
    /// The door with the slot: the blend from its picture to the slot's.
    pub slot_blend: i16,
    /// The phone call: skipped before Harry picked the phone up, so his weapon is not given back.
    pub skipped_early: bool,
    /// The valves: how far the doors turned (a half turn and a quarter), the turning speed, the camera moved to the doors,
    /// turning left.
    pub half_turn_done: i16,
    pub quarter_turn_done: i16,
    pub valve_speed: i16,
    pub valve_camera_moved: u8,
    pub turning_left: bool,
    /// The lift's speed down, and its box's height.
    pub lift_speed: i16,
    pub lift_box_y: i32,
    /// The fans' hum playing, the water from the drain running; the fans' rolls.
    pub fan_hum_on: bool,
    pub water_on: bool,
    pub fan_roll: [i16; 2],
    /// The objects' headings: the bathroom door, the boiler room's doors (`door_2`, `door_1`).
    pub bathroom_door: i16,
    pub door_2: i16,
    pub door_1: i16,
    /// The objects' models.
    pub models: Models,
}

/// The objects' models, by number among the world objects' models.
#[derive(Clone, Copy, Debug, Default)]
pub struct Models {
    fan: usize,
    bathroom_door: usize,
    shotgun: usize,
    valve_1: usize,
    valve_2: usize,
    door_2: usize,
    door_1: usize,
    lift_box: usize,
    key: usize,
    phone_3: usize,
    phone_2: usize,
    rubber_ball: usize,
    save_point: usize,
    common: [usize; 6],
}

/// The place's name.
pub const NAME: &str = "map1_s02";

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
    MapState::Map1S02(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map1S02(_)) {
        w.maps = MapState::Map1S02(Box::default());
    }
    match &mut w.maps {
        MapState::Map1S02(state) => state,
        _ => unreachable!(),
    }
}

/// Harry's chunk test, the game's pair of chunk numbers for x and for z.
fn in_chunks(w: &World, x: (i32, i32, i32, i32), z: (i32, i32, i32, i32)) -> bool {
    let [hx, _, hz] = w.harry.position;
    objects::in_chunk(hx, x.0, x.1, x.2, x.3) && objects::in_chunk(hz, z.0, z.1, z.2, z.3)
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => doors::unlocked(w, s),
        3 => pickups::take_pickup(w, s, &PICKUPS),
        5 => arrival(w, s),
        6 => inspect::show_message_over_picture(w, s, GOLDEN_SUN_PICTURE, q12(3.0), q12(2.5), 21),
        7 => inspect::show_message_over_picture(w, s, SILVER_MOON_PICTURE, q12(3.0), q12(2.5), 22),
        8 => tower_door_locked(w, s),
        10 => door_with_slot(w, s),
        11 => slide_picture_card(w, s),
        12 => events::take_item(w, s, PICTURE_CARD, 1, PICTURE_CARD_TAKEN, 29),
        13 => events::take_item(w, s, RUBBER_BALL, 1, RUBBER_BALL_TAKEN, 37),
        14 => phone_call(w, s),
        15 => bathroom_door_swings_open(w, s),
        16 => monster_lurks_book(w, s),
        17 => pickups::take_from_floor(w, s, SHOTGUN, SHOTGUN_SHELLS_WITH_IT, SHOTGUN_TAKEN, 40),
        18 => turn_valve(w, s),
        19 => lift_goes_down(w, s),
        20 => pickups::take_from_floor(w, s, CLASSROOM_KEY, 1, CLASSROOM_KEY_TAKEN, 51),
        21 => resume_from_arrival_save(w, s),
        _ => {}
    }
}

/// The screen fade on the screen's borders and the event's counters, on the step.
fn border_fade(w: &mut World, command: u32, out: bool) {
    events::screen_fade(w, command, out, FADE_SCREEN_BORDERS, 0, false);
}

fn camera(w: &mut World, at: Vector, warp: bool) {
    events::move_camera(w, None, at[0], at[1], at[2], 0, 0, 0, 0, warp);
}

fn look(w: &mut World, at: Vector, warp: bool) {
    events::look_camera(w, None, at[0], at[1], at[2], 0, 0, 0, 0, warp);
}

/// The camera's place in the world (4096ths of a metre).
fn camera_position(w: &World) -> Vector {
    w.view.camera_world.translation.map(|c| c << 4)
}

/// The spoken line `message` on the step.
fn spoken(w: &mut World, s: &mut Services<'_>, message: i32) {
    let line = st(w).spoken_line;
    let line = events::show_spoken_message(w, s, message, &ARRIVAL_VOICES, line);
    st(w).spoken_line = line;
}

// ---- Arrival --------------------------------------------------------------------------------------------------------

/// The dark set: weather 6, the particles started.
fn dark_weather(w: &mut World, s: &mut Services<'_>) {
    crate::maps::particle_weather(w, 6, 127);
    crate::maps::run_particles(w, s, 0);
}

/// Harry wakes in the dark courtyard: the camera on him, the flashlight on, the dark set; he is placed at the gate and
/// walks in. "Where am I?", he looks about, "Have I been here before?", walks on toward the clock tower with the camera
/// following past it, "I don't remember this being here before..."; the courtyard gets its question mark on the map,
/// Harry is free and the game autosaves (flag 225 set only while it does). The skip button puts him at his last place
/// facing the tower.
fn arrival(w: &mut World, s: &mut Services<'_>) {
    let mut skipped = false;
    if step(w) > 0 && step(w) < 10 && shared::skip_pressed(w) {
        skipped = true;
        crate::end_play_steps(w);
    }
    match step(w) {
        0 => {
            camera(w, [q12(-19.96), q12(-1.4), q12(-61.45)], true);
            look(w, [q12(-17.14), q12(-1.49), q12(-64.27)], true);
        }
        1..=6 => {}
        7..=10 => {
            let (m, t) = w.camera.auto_params();
            let (move_xz, move_y) = (m.max_speed_xz >> 3, m.max_speed_y >> 3);
            let (turn_x, turn_y) = (t.max_speed_x as i32 >> 3, t.max_speed_y as i32 >> 3);
            if !st(w).camera_arrived {
                events::move_camera(w, None, q12(-21.2), q12(-2.28), q12(-59.23), 0, 0, move_xz, move_y, false);
                events::look_camera(w, None, q12(-13.1), q12(-1.2), q12(-68.3), 0, 0, turn_x, turn_y, false);
                let view = camera_position(w);
                if view[0].wrapping_sub(q12(-21.2)).wrapping_abs() < q12(0.3) && view[2].wrapping_sub(q12(-59.23)).wrapping_abs() < q12(0.3) {
                    st(w).camera_arrived = true;
                }
            } else {
                events::move_camera(w, None, q12(-17.79), q12(-5.03), q12(-54.09), 0, 0, move_xz, move_y, false);
                events::look_camera(w, None, q12(-19.57), 0, q12(-61.21), 0, 0, turn_x, turn_y, false);
            }
        }
        _ => events::set_story_flag(w, COURTYARD_QUESTION_MARK),
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                w.environment.flashlight_on(&mut w.save.item_toggles);
                dark_weather(w, s);
                w.harry.position[0] = q12(-13.3);
                w.harry.position[2] = q12(-68.1);
                crate::maps::set_waypoint(w, true, false, 0, deg(-45.0), q12(-18.18), q12(-62.24));
                clear_story_flag(w, COURTYARD_REACHED);
                st(w).spoken_line = 0;
                next_step(w);
            }
            events::screen_fade(w, FADE_AUTO, true, FADE_SCREEN_BORDERS, 0, false);
        }
        2 => events::wait(w, q12(1.5), false),
        3 => events::wait_until_harry_stops(w),
        4 => spoken(w, s, 15),
        5 => events::play_to_end(w, Walker::Harry, LOOK_ABOUT),
        6 => spoken(w, s, 16),
        7 => {
            events::set_story_flag(w, COURTYARD_REACHED);
            events::walk_harry(w, WALK, 1, false);
        }
        8 => events::wait(w, q12(2.2), false),
        9 => spoken(w, s, 17),
        10 => events::wait(w, q12(1.0), false),
        _ => {
            if skipped {
                w.harry.position = [q12(-18.18), 0, q12(-62.24)];
                w.harry.rotation[1] = deg(-45.0);
                back_to_play(w, s, 1);
                back_to_auto(w, true);
            } else {
                back_to_play(w, s, 0);
                back_to_auto(w, false);
            }
            border_fade(w, FADE_START, false);
            events::set_story_flag(w, AUTOSAVE_ON_ARRIVAL);
            crate::saves::autosave(w);
            clear_story_flag(w, AUTOSAVE_ON_ARRIVAL);
        }
    }
}

/// The arrival's autosave loaded: the dark set again, its flag cleared, back to play.
fn resume_from_arrival_save(w: &mut World, s: &mut Services<'_>) {
    dark_weather(w, s);
    clear_story_flag(w, AUTOSAVE_ON_ARRIVAL);
    crate::set_play_state(w, PlayState::Gameplay);
}

// ---- The clock tower and the door with the slot ---------------------------------------------------------------------

/// "The tower door is locked." (message 18).
fn tower_door_locked(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => say(w, s, 18),
        _ => back_to_play(w, s, 0),
    }
}

/// The door with no knob: its picture fades in with "What? Is this a door? ..." (23-25; once seen only "If I push it, it
/// moves a bit, ..."). The first time also "What's this?" (26) while its picture blends into the slot's (a 32nd a frame);
/// "In the center of the door is a horizontal slot. What is it for?" (27, 28), then the picture fades out and Harry is
/// free, the door seen.
fn door_with_slot(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, true, FADE_BLACK, 0, false);
                shared::picture(w, s, PictureCommand::Read, SLOT_DOOR_PICTURE);
                st(w).slot_blend = 0;
                next_step(w);
            }
            shared::picture(w, s, PictureCommand::AwaitRead, 0);
        }
        2 => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false),
        3 | 4 => {
            if s0 == 3 {
                let name = w.data.record_name(SLOT_PICTURE);
                w.events.pictures.second = Some(w.files.request_picture(s.loads, &name));
                next_step(w);
            }
            shared::picture(w, s, PictureCommand::Draw, 0);
            events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, 0, false);
        }
        5 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            let message = if flag(w, SLOT_DOOR_SEEN) { 25 } else { 23 };
            say(w, s, message);
        }
        6 => {
            shared::picture(w, s, PictureCommand::Draw, 0);
            shared::picture(w, s, PictureCommand::AwaitRead, 0);
        }
        7 | 8 => {
            if s0 == 7 {
                if flag(w, SLOT_DOOR_SEEN) {
                    next_step(w);
                } else {
                    say(w, s, 26);
                }
            }
            let (first, second, blend) = (w.events.pictures.first, w.events.pictures.second, st(w).slot_blend);
            events::cross_fade_pictures(w, s, first, second, blend as i32);
            let blend = blend.wrapping_add(q12(0.0313) as i16);
            st(w).slot_blend = blend;
            if blend as i32 > q12(1.0) {
                if step(w) == 8 {
                    set_step(w, 9);
                } else {
                    st(w).slot_blend = q12(1.0) as i16;
                }
            }
        }
        9 => {
            let second = w.events.pictures.second;
            events::draw_read_picture(w, s, second);
            say(w, s, 27);
        }
        10 => {
            let second = w.events.pictures.second;
            events::draw_read_picture(w, s, second);
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false);
        }
        _ => {
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            events::set_story_flag(w, SLOT_DOOR_SEEN);
            back_to_play(w, s, 0);
        }
    }
}

/// The Picture Card slid into the slot: Harry is put before the door with the camera on it, the borders shown, his hand
/// emptied; he slides the card in (a sound), "Slid the Picture card into the slot." (30), the slot's sound as he steps
/// back; the picture fades, he is free with his weapon back and the arrows of the secret door are on the map.
fn slide_picture_card(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                harry::stop_moving(w);
                w.events.borders.step = BORDERS_SHOWN;
                w.harry.position[0] = q12(56.5);
                w.harry.position[2] = q12(19.3);
                w.harry.rotation[1] = q12(-0.25) as i16;
                camera(w, [q12(60.59), q12(-0.83), q12(18.34)], true);
                look(w, [q12(56.7698), q12(-1.45), q12(19.34)], true);
                held::show(w, false);
                harry::empty_hand(w);
                next_step(w);
            }
            events::screen_fade(w, FADE_WAIT, false, FADE_BLACK, 0, false);
        }
        2 => events::wait(w, q12(0.2), false),
        3 => events::play_to_end(w, Walker::Harry, SLIDE_CARD),
        4 | 5 => {
            if s0 == 4 {
                requests::play_at(w, s, CARD_IN_SLOT, CARD_SOUND_PLACE, q8(0.5), 0);
                next_step(w);
            }
            say(w, s, 30);
        }
        6 | 7 => {
            if s0 == 6 {
                requests::play_at(w, s, SLOT_SOUND, SLOT_SOUND_PLACE, q8(0.5), 0);
                next_step(w);
            }
            events::play_to_end(w, Walker::Harry, STEP_BACK);
        }
        8 => events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false),
        _ => {
            back_to_play(w, s, 1);
            border_fade(w, FADE_START, false);
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            back_to_auto(w, true);
            events::set_story_flag(w, SECRET_DOOR_ARROWS);
            held::show(w, true);
            harry::restore_weapon(w);
        }
    }
}

// ---- The phone call -------------------------------------------------------------------------------------------------

/// The payphone rings: Harry walks to it, empty-handed with the flashlight on; the camera comes round as he picks it up
/// (the phone read as his held item, the voice line made ready), Cheryl's voice, "Cheryl!"; the camera from above as he
/// listens, "That was Cheryl's voice..."; the picture fades, he hangs up (his weapon back in hand). The skip button jumps
/// to a fade and puts it all back at once (the weapon only when skipped after he took the phone). Then the call is over
/// and the phone shown.
fn phone_call(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 2 && step(w) < 26 && shared::skip_pressed(w) {
        if step(w) < 5 {
            st(w).skipped_early = true;
        }
        set_step(w, 27);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::set_story_flag(w, PHONE_RINGING);
                sound::request(w, s, PHONE_RING_VOICE);
                crate::maps::set_waypoint(w, true, false, 0, deg(-90.0), q12(20.3), q12(143.5));
                events::reset_tween(w, 0);
                events::reset_tween(w, 3);
                st(w).skipped_early = false;
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::wait(w, q12(1.5), false),
        3 => events::screen_fade(w, FADE_AUTO, true, FADE_SCREEN_BORDERS, 0, false),
        4 => {
            events::walk_harry(w, WALK, 1, false);
            events::wait(w, q12(2.0), false);
        }
        5 | 6 => {
            if s0 == 5 {
                held::show(w, false);
                harry::empty_hand(w);
                w.environment.flashlight_on(&mut w.save.item_toggles);
                camera(w, [q12(18.06), q12(-1.99), q12(142.77)], true);
                look(w, [q12(20.95), q12(0.27), q12(144.37)], true);
                next_step(w);
            }
            events::walk_harry(w, WALK, 1, false);
        }
        7 | 8 => {
            if s0 == 7 {
                events::animate(w, AnimCommand::SetState, Walker::Harry, PICK_UP_PHONE, false);
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        9 | 10 => {
            if s0 == 9 {
                let [x, _, z] = w.harry.position;
                camera(w, [x + q12(4.0), q12(-1.5), z], true);
                look(w, [x, q12(-1.0), z], true);
                next_step(w);
            }
            events::wait(w, q12(3.5), false);
        }
        11 | 12 => {
            if s0 == 11 {
                sound::request(w, s, PHONE_PICKED_UP);
                sound::request(w, s, STOP_VOICE);
                held::hold(&mut w.items, PHONE);
                next_step(w);
            }
            held::show(w, true);
            requests::seek_voice_line(w, CHERYL_ON_THE_PHONE);
            next_step(w);
        }
        13 => {
            events::animate(w, AnimCommand::AwaitEnd, Walker::Harry, 0, false);
            requests::seek_voice_line(w, CHERYL_ON_THE_PHONE);
        }
        14 | 15 => {
            if s0 == 14 {
                sound::request(w, s, CHERYL_ON_THE_PHONE);
                next_step(w);
            }
            say(w, s, 31);
            let slide = events::tween_linear(w, q12(-2.8), q12(6.5), 0);
            let [x, _, z] = w.harry.position;
            camera(w, [x + q12(4.0) + slide, q12(-1.5), z], false);
            let slide = events::tween_linear(w, q12(-2.8), q12(6.5), 3);
            let [x, _, z] = w.harry.position;
            look(w, [x + slide, q12(-1.0), z], false);
        }
        16 | 17 => {
            if s0 == 16 {
                camera(w, [q12(17.51), q12(-3.18), q12(144.05)], true);
                look(w, [q12(20.28), q12(-0.42), q12(143.22)], true);
                next_step(w);
            }
            events::wait(w, q12(1.8), false);
        }
        18 | 19 => {
            if s0 == 18 {
                events::animate(w, AnimCommand::SetState, Walker::Harry, LISTEN, false);
                next_step(w);
            }
            events::wait(w, q12(1.0), false);
        }
        20 => {
            events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
            say(w, s, 35);
        }
        21 | 22 => {
            if s0 == 21 {
                events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
                next_step(w);
            }
            events::wait(w, q12(1.5), false);
        }
        23 => events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false),
        24 | 25 => {
            if s0 == 24 {
                harry::restore_weapon(w);
                sound::request(w, s, STOP_VOICE);
                held::hold_last_weapon(&mut w.items);
                border_fade(w, FADE_START, false);
                sound::request(w, s, PHONE_HUNG_UP);
                next_step(w);
            }
            events::wait(w, q12(1.0), false);
        }
        26 => crate::end_play_steps(w),
        27 => events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false),
        28 => {
            sound::request(w, s, STOP_VOICE);
            events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
            if !st(w).skipped_early {
                harry::restore_weapon(w);
            }
            held::hold_last_weapon(&mut w.items);
            held::show(w, true);
            camera(w, [q12(17.51), q12(-3.18), q12(144.05)], true);
            look(w, [q12(20.28), q12(-0.42), q12(143.22)], true);
            w.harry.position[0] = q12(20.3);
            w.harry.position[2] = q12(143.5);
            w.harry.rotation[1] = deg(-90.0);
            shared::wait_then(w, s, phone_ready);
        }
        _ => {
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            back_to_play(w, s, 0);
            events::set_story_flag(w, PHONE_CALL_OVER);
            clear_story_flag(w, PHONE_HIDDEN);
            back_to_auto(w, true);
        }
    }
}

/// The skip's wait for the file queue over: no borders, the last step.
fn phone_ready(w: &mut World, _s: &mut Services<'_>) {
    w.events.borders.step = BORDERS_GONE;
    next_step(w);
}

// ---- The bathroom, the shotgun and the book -------------------------------------------------------------------------

/// The bathroom door swings open by itself (its voice line, the music changes): Harry is hidden and the camera looks at
/// the door, which jerks back, then slowly swings open over 7.5 seconds (the camera backing off after the first second),
/// at most to -112.5 degrees; then Harry is back and free, the door open.
fn bathroom_door_swings_open(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::set_story_flag(w, DOOR_SWING_HEARD);
                sound::request(w, s, DOOR_SWING_VOICE);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => {
            w.harry.anim.visible = false;
            w.environment.flare_off = true;
            events::reset_tween(w, 0);
            events::reset_tween(w, 1);
            camera(w, [q12(21.0), q12(-0.5), q12(60.0)], true);
            look(w, [q12(17.0), q12(-0.5), q12(60.0)], true);
            events::screen_fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0, false);
            next_step(w);
        }
        3 => {
            if st(w).door_time as i32 > q12(1.0) {
                let x = events::tween_linear(w, q12(-1.5), q12(5.0), 0) + q12(21.0);
                camera(w, [x, q12(-0.5), q12(60.0)], false);
                let x = events::tween_linear(w, q12(-1.5), q12(5.0), 0) + q12(17.0);
                let y = events::tween_linear(w, q12(-1.5), q12(5.0), 1) - q12(0.5);
                events::look_camera(w, None, x, y, q12(60.0), q12(3.0), 0, q12(0.3), 0, false);
            }
            let dt = w.clock.delta_time;
            let state = st(w);
            state.door_time = state.door_time.wrapping_add(dt as u16);
            let t = state.door_time as i32;
            let turn: i16 = if t < q12(0.3) {
                0
            } else if t < q12(0.5) {
                deg(-45.0)
            } else if t < q12(1.0) {
                deg(5.0)
            } else if t < q12(8.5) {
                if t - q12(1.0) <= q12(6.0) {
                    (maths::mul_fixed(t - q12(1.0), deg(5.0) as i32) - deg(35.0) as i32) as i16
                } else {
                    deg(-5.5)
                }
            } else {
                next_step(w);
                0
            };
            let state = st(w);
            state.bathroom_door = state.bathroom_door.wrapping_add(maths::mul_fixed(dt, turn as i32) as i16);
            if state.bathroom_door < deg(-112.5) {
                state.bathroom_door = deg(-112.5);
            }
        }
        _ => {
            back_to_play(w, s, 0);
            w.harry.anim.visible = true;
            w.environment.flare_off = false;
            border_fade(w, FADE_START, false);
            back_to_auto(w, true);
            events::set_story_flag(w, BATHROOM_DOOR_OPEN);
        }
    }
}

/// The book "The Monster Lurks" by Leonard Rhine: its cover and its title (message 38, then 39), read.
fn monster_lurks_book(w: &mut World, s: &mut Services<'_>) {
    events::set_story_flag(w, MONSTER_LURKS_READ);
    inspect::show_message_over_picture(w, s, MONSTER_LURKS_PICTURE, 0, 0, 38);
}

// ---- The valves and the lift ----------------------------------------------------------------------------------------

/// This frame's turn of a door: moves `done` on by the turn's size, at most to `limit`; the turn, cut short at the limit.
fn advance(done: &mut i16, turn: i32, limit: i32, left: bool) -> i32 {
    let d = *done as i32;
    if left {
        if d - turn > limit {
            *done = limit as i16;
            d - limit
        } else {
            *done = (d - turn) as i16;
            turn
        }
    } else if d + turn > limit {
        *done = limit as i16;
        limit - d
    } else {
        *done = (d + turn) as i16;
        turn
    }
}

/// A valve by the boiler room's doors: "Turn the valve left. / right. / Stop turning the valve." (41-44). Turned, the
/// camera goes to the doors once (2 seconds), the valve creaks, then the doors turn, speeding up for the first quarter
/// and slowing after (down to 170): the door this valve works a half turn, the other a quarter, with their sound; once
/// both are round they snap to a quarter-turn angle, the sound stops and the question comes again. Stopped: Harry is free
/// (the camera given back if it moved) and which valve he was at forgotten.
fn turn_valve(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                st(w).valve_camera_moved = 0;
                next_step(w);
            }
            events::show_message(w, s, true, 41, 2, 4, -1, false);
            let state = st(w);
            state.turning_left = false;
            state.valve_speed = 0;
            state.quarter_turn_done = 0;
            state.half_turn_done = 0;
        }
        2 | 4 => {
            if s0 == 2 {
                st(w).turning_left = true;
            }
            if st(w).valve_camera_moved == 0 {
                events::move_camera(w, None, q12(61.0), q12(-1.2), q12(-60.0), q12(2.5), q12(0.75), q12(1.5), q12(0.5), false);
                events::wait(w, q12(2.0), false);
                if step(w) != 2 && step(w) != 4 {
                    set_step(w, 5);
                    let state = st(w);
                    state.valve_camera_moved = state.valve_camera_moved.wrapping_add(1);
                }
            } else {
                set_step(w, 5);
            }
        }
        5 | 6 => {
            if s0 == 5 {
                let at = if flag(w, AT_FIRST_VALVE) { FIRST_VALVE_SOUND_PLACE } else { SECOND_VALVE_SOUND_PLACE };
                requests::play_at(w, s, VALVE_SOUND, at, q8(0.5), 0);
                next_step(w);
            }
            events::wait(w, q12(1.0), false);
        }
        7 => {
            if st(w).half_turn_done == 0 {
                sound::request(w, s, DOORS_TURNING);
            }
            let dt = w.clock.delta_time;
            let change = maths::mul_fixed(dt, q12(0.1666)) as i16;
            let at_first = flag(w, AT_FIRST_VALVE);
            let state = st(w);
            if (state.half_turn_done as i32) < q12(0.25) {
                state.valve_speed = state.valve_speed.wrapping_add(change);
            } else {
                state.valve_speed = state.valve_speed.wrapping_sub(change);
                state.valve_speed = (state.valve_speed as i32).max(170) as i16;
            }
            let left = state.turning_left;
            // This frame's turn of the door the valve works (negative to the left), and half of it for the other.
            let full = maths::mul_fixed(dt, (state.valve_speed as i32).min(deg(60.0) as i32));
            let full = if left { full.wrapping_neg() } else { full };
            let half_turn = advance(&mut state.half_turn_done, full, deg(180.0) as i32, left);
            let quarter_turn = advance(&mut state.quarter_turn_done, full >> 1, deg(90.0) as i32, left);
            let (door_2, door_1) = if at_first { (half_turn, quarter_turn) } else { (quarter_turn, half_turn) };
            state.door_2 = state.door_2.wrapping_add(door_2 as i16);
            state.door_1 = state.door_1.wrapping_add(door_1 as i16);
            let loudness = state.valve_speed as i32 >> 3;
            requests::update_with_falloff(w, s, DOORS_TURNING, DOORS_SOUND_PLACE, loudness, q12(18.0), 0);
            let state = st(w);
            if state.half_turn_done == deg(180.0) && state.quarter_turn_done == deg(90.0) {
                state.door_2 = ((state.door_2 as i32 + 0x1040) & 0xC00) as i16;
                state.door_1 = ((state.door_1 as i32 + 0x1040) & 0xC00) as i16;
                requests::stop(w, s, DOORS_TURNING);
                set_step(w, 1);
            }
        }
        _ => {
            back_to_play(w, s, 0);
            clear_story_flag(w, AT_SECOND_VALVE);
            clear_story_flag(w, AT_FIRST_VALVE);
            if st(w).valve_camera_moved != 0 {
                back_to_auto(w, false);
            }
        }
    }
}

/// The lift down: the picture fades from black, Harry stands still, the box he is on starts down with its sound (speeding
/// up to 0.4 m a second, Harry going down with it) while the picture fades to black ever slower (the fade's speed growing
/// to 3); then he is free, down.
fn lift_goes_down(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0, false);
                st(w).lift_speed = 0;
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::wait(w, q12(0.3), false),
        3..=5 => {
            if s0 == 3 {
                events::animate(w, AnimCommand::SetState, Walker::Harry, ON_THE_LIFT, false);
                next_step(w);
            }
            if s0 <= 4 {
                events::screen_fade(w, FADE_START, true, FADE_BLACK, q12(0.03), false);
                next_step(w);
            }
            events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false);
            let grown = w.fade.speed.wrapping_add(maths::mul_fixed(w.clock.delta_time, q12(0.1)));
            w.fade.speed = grown.min(q12(3.0));
        }
        _ => {
            back_to_play(w, s, 0);
            events::set_story_flag(w, LIFT_DOWN);
            requests::stop(w, s, LIFT_SOUND);
        }
    }
    if step(w) >= 2 && step(w) < 6 {
        if st(w).lift_speed == 0 {
            sound::request(w, s, LIFT_SOUND);
        }
        let (box_y, speed) = (st(w).lift_box_y, st(w).lift_speed as i32);
        let at = [LIFT_BOX_AT[0], box_y, LIFT_BOX_AT[2]];
        requests::update_with_falloff(w, s, LIFT_SOUND, at, (speed + q12(0.1)) >> 4, q12(32.0), 0);
        let dt = w.clock.delta_time;
        let state = st(w);
        let speed = (state.lift_speed as i32 + maths::mul_fixed(dt, q12(1.0))).min(q12(0.4));
        state.lift_speed = speed as i16;
        let down = maths::mul_fixed(dt, speed);
        state.lift_box_y = state.lift_box_y.wrapping_add(down);
        w.harry.position[1] = w.harry.position[1].wrapping_add(down);
    }
}

// ---- Enemies and world objects --------------------------------------------------------------------------------------

/// Which enemies come once the story moved on: past the reception's arrows, the grey child 12 stands at (134.1, 21.3) on
/// hard, else stays away; after the phone call creepers 7 and 8 (and 9 on hard) come back.
fn choose_enemies(w: &mut World, _s: &mut Services<'_>) {
    let difficulty = w.save.difficulty;
    if flag(w, RECEPTION_ARROWS) {
        if difficulty == HARD {
            chars::move_spawn(w, GREY_CHILD, 12, q12(134.1), q12(21.3));
        } else {
            chars::set_spawn_flags(w, GREY_CHILD, 12, 0);
        }
    }
    if flag(w, PHONE_CALL_OVER) {
        chars::set_spawn_flags(w, CREEPER, 7, SPAWN_2 | SPAWN_3);
        chars::set_spawn_flags(w, CREEPER, 8, SPAWN_2 | SPAWN_3);
        if difficulty == HARD {
            chars::set_spawn_flags(w, CREEPER, 9, SPAWN_2 | SPAWN_3);
        }
    }
}

/// The school's water from the drain, set up: two streams by the classroom, and the segment after the last.
fn set_up_water(w: &mut World) {
    let stream = |x: i32, heading: i16| Segment {
        x,
        y: q12(0.1) as i16,
        z: q12(-51.2),
        run: q12(1.6) as u16,
        falls: false,
        heading,
        sheet_width: q12(0.4) as u16,
        tile: q12(0.5) as u16,
        flow_speed: q12(0.05) as i16,
        flow: 0,
        drop_width: q12(0.4) as u16,
        streak: q12(0.5) as u16,
        drop_speed: q12(0.05) as i16,
    };
    let last = Segment {
        run: 0,
        y: q12(0.1) as i16,
        sheet_width: q12(0.4) as u16,
        drop_width: q12(0.4) as u16,
        streak: q12(0.5) as u16,
        ..Segment::default()
    };
    let fx = &mut w.effects.map_fx.water;
    fx.segments = vec![stream(q12(-16.4), deg(90.0)), stream(q12(-14.8), deg(270.0)), last];
    fx.drops = 10;
    fx.streams = 2;
}

/// The map's objects: the models named; which enemies come by difficulty; the water from the drain; the fans' hum and
/// the water off; the pick-ups' models.
fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let mut m = Models {
        fan: map::set_model_name(w, FAN_NAME),
        bathroom_door: map::set_model_name(w, BATHROOM_DOOR_NAME),
        shotgun: map::set_model_name(w, SHOTGUN_NAME),
        valve_1: map::set_model_name(w, VALVE_1_NAME),
        valve_2: map::set_model_name(w, VALVE_2_NAME),
        door_2: map::set_model_name(w, DOOR_2_NAME),
        door_1: map::set_model_name(w, DOOR_1_NAME),
        lift_box: map::set_model_name(w, LIFT_BOX_NAME),
        key: map::set_model_name(w, KEY_NAME),
        phone_3: map::set_model_name(w, PHONE_3_NAME),
        phone_2: map::set_model_name(w, PHONE_2_NAME),
        rubber_ball: map::set_model_name(w, RUBBER_BALL_NAME),
        save_point: map::set_model_name(w, SAVE_POINT_NAME),
        common: [0; 6],
    };
    m.common = COMMON_MODELS.map(|name| map::set_model_name(w, name));
    match w.save.difficulty {
        EASY => {
            chars::set_spawn_flags(w, GREY_CHILD, 1, 0);
            chars::set_spawn_flags(w, GREY_CHILD, 3, 0);
            chars::set_spawn_flags(w, GREY_CHILD, 8, 0);
            chars::set_spawn_flags(w, CREEPER, 1, 0);
        }
        HARD => {
            chars::set_spawn_flags(w, GREY_CHILD, 11, SPAWN_0 | SPAWN_1 | SPAWN_3);
            chars::set_spawn_flags(w, GREY_CHILD, 13, SPAWN_0 | SPAWN_1 | SPAWN_3);
            chars::set_spawn_flags(w, GREY_CHILD, 14, SPAWN_0 | SPAWN_1);
            chars::set_spawn_flags(w, GREY_CHILD, 15, SPAWN_0 | SPAWN_1);
            for creeper in [0, 2, 4, 6] {
                chars::set_spawn_flags(w, CREEPER, creeper, SPAWN_0 | SPAWN_2 | SPAWN_3);
            }
            chars::set_spawn_flags(w, CREEPER, 9, SPAWN_0 | SPAWN_1);
        }
        _ => {}
    }
    set_up_water(w);
    let state = st(w);
    state.models = m;
    state.fan_hum_on = false;
    state.water_on = false;
    state.fan_roll = [0; 2];
    state.bathroom_door = 0;
    state.door_2 = 0;
    state.door_1 = 0;
    state.lift_box_y = LIFT_BOX_AT[1];
}

/// Each frame, by the 40 m chunk Harry is in: by the classroom once the key went down the drain, the water runs (started
/// and stopped as he comes and goes) and the key lies there until taken; the two fans turn (a random speed) and hum; the
/// ball, the shotgun until taken; the bathroom door (open once it swung, else it blocks); the valves, the boiler room
/// doors and the box (the doors block until both are round, which is kept as a flag; away from them the doors are put at
/// their kept angles); the card until taken; the phone unless hidden; the save point. Then the collision triggers, and
/// the pick-ups not taken.
fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let m = st(w).models;
    let mut triggers: u16 = 0;
    if in_chunks(w, (1, -1, 0, 0), (1, -2, -1, -2)) {
        if !st(w).water_on && flag(w, KEY_DOWN_THE_DRAIN) {
            water::start(w);
            st(w).water_on = true;
        }
        if flag(w, KEY_DOWN_THE_DRAIN) && !flag(w, CLASSROOM_KEY_TAKEN) {
            map::add_object(w, m.key, CLASSROOM_KEY_AT.0, [0, CLASSROOM_KEY_AT.1, 0]);
        }
    } else if st(w).water_on {
        water::stop(w);
        st(w).water_on = false;
    }
    if in_chunks(w, (1, 3, -1, 3), (1, 4, -1, 4)) {
        let dt = w.clock.delta_time;
        for (i, slowest) in [(0, deg(-180.0)), (1, deg(-205.0))] {
            let speed = slowest as i32 - (w.random.next_15_bits() & 0x1FF);
            let state = st(w);
            state.fan_roll[i] = state.fan_roll[i].wrapping_add(maths::mul_fixed(dt, speed) as i16);
            let roll = state.fan_roll[i];
            map::add_object(w, m.fan, FANS_AT[i], [0, 0, roll]);
        }
        if !st(w).fan_hum_on {
            sound::request(w, s, FAN_HUM);
            st(w).fan_hum_on = true;
        }
        requests::update_with_falloff(w, s, FAN_HUM, FANS_AT[0], q8(0.766), q12(16.0), q8(-0.25) as i8);
    } else if st(w).fan_hum_on {
        st(w).fan_hum_on = false;
        requests::stop(w, s, FAN_HUM);
    }
    if in_chunks(w, (1, 3, -1, 3), (1, 3, -1, 3)) && !flag(w, RUBBER_BALL_TAKEN) {
        map::add_object(w, m.rubber_ball, RUBBER_BALL_AT, [0, 0, 0]);
    }
    if in_chunks(w, (0, 0, -1, 1), (1, 2, -1, 2)) {
        if !flag(w, SHOTGUN_TAKEN) {
            map::add_object(w, m.shotgun, SHOTGUN_AT.0, [0, SHOTGUN_AT.1, 0]);
        }
        if flag(w, BATHROOM_DOOR_OPEN) {
            st(w).bathroom_door = deg(-112.5);
        } else {
            triggers = OBJECTS_COLLIDE;
        }
        let door = st(w).bathroom_door;
        map::add_object(w, m.bathroom_door, BATHROOM_DOOR_AT, [0, door, 0]);
    }
    if in_chunks(w, (1, 2, -1, 2), (1, -2, -1, -2)) {
        map::add_object(w, m.valve_1, VALVE_1_AT, [0, 0, 0]);
        map::add_object(w, m.valve_2, VALVE_2_AT, [0, 0, 0]);
        let (door_2, door_1, box_y) = (st(w).door_2, st(w).door_1, st(w).lift_box_y);
        map::add_object(w, m.door_2, DOOR_2_AT, [0, door_2, 0]);
        map::add_object(w, m.door_1, DOOR_1_AT, [0, door_1, 0]);
        map::add_object(w, m.lift_box, [LIFT_BOX_AT[0], box_y, LIFT_BOX_AT[2]], [0, 0, 0]);
        if door_2 != deg(180.0) || door_1 != door_2 {
            triggers |= DOORS_CLOSED;
            clear_story_flag(w, BOILER_DOORS_OPEN);
        } else {
            events::set_story_flag(w, BOILER_DOORS_OPEN);
        }
        triggers |= OBJECTS_COLLIDE;
    } else {
        let open = flag(w, BOILER_DOORS_OPEN);
        let state = st(w);
        state.door_1 = if open { deg(180.0) } else { deg(90.0) };
        state.door_2 = deg(180.0);
    }
    if in_chunks(w, (1, 4, -1, 4), (1, 3, -1, 3)) && !flag(w, PICTURE_CARD_TAKEN) {
        map::add_object(w, m.key, PICTURE_CARD_AT.0, [0, PICTURE_CARD_AT.1, 0]);
    }
    if in_chunks(w, (0, 0, -1, 1), (1, 4, -1, 4)) && !flag(w, PHONE_HIDDEN) {
        map::add_object(w, m.phone_3, PHONE_AT.0, [0, PHONE_AT.1, 0]);
        map::add_object(w, m.phone_2, PHONE_AT.0, [0, PHONE_AT.1, 0]);
    }
    if in_chunks(w, (1, 2, -1, 2), (1, 4, -1, 4)) {
        map::add_object(w, m.save_point, SAVE_POINT_AT.0, [0, SAVE_POINT_AT.1, 0]);
    }
    w.map.physics.clear_flag_bits(0xFFFF);
    if triggers != 0 {
        w.map.physics.set_flag_bits(triggers);
    }
    objects::show_pickups(w, &m.common, &GROUND_PICKUPS);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::records::maps::Map;

    fn school() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w
    }

    /// The two entries no event calls, and an index past the list, do nothing.
    #[test]
    fn unused_entries() {
        with_services(Path::new("/nonexistent"), |s| {
            for index in [4, 9, 22] {
                let mut w = school();
                event(&mut w, s, index);
                assert!(!w.harry.control_disabled, "function {index} does nothing");
            }
        });
    }

    /// The valve's door turn: to the right up to its limit, cut short there; to the left the same, negative.
    #[test]
    fn a_door_turns_to_its_limit() {
        let mut done = 0;
        assert_eq!(advance(&mut done, 300, 2048, false), 300);
        assert_eq!(done, 300);
        done = 2000;
        assert_eq!(advance(&mut done, 300, 2048, false), 48);
        assert_eq!(done, 2048);
        done = 0;
        assert_eq!(advance(&mut done, -300, 2048, true), -300);
        assert_eq!(done, 300);
    }

    /// The boiler room's doors are open when both stand at 180 degrees, and the flag follows them.
    #[test]
    fn the_boiler_doors_open_when_both_are_round() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = school();
            w.harry.position = [q12(58.0), 0, q12(-60.0)];
            st(&mut w).door_2 = deg(180.0);
            st(&mut w).door_1 = deg(90.0);
            update_world_objects(&mut w, s);
            assert!(!flag(&w, BOILER_DOORS_OPEN));
            st(&mut w).door_1 = deg(180.0);
            update_world_objects(&mut w, s);
            assert!(flag(&w, BOILER_DOORS_OPEN));
        });
    }
}
