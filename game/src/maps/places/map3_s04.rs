// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The place map3_s04: the other hospital, its first floor, where Harry meets Lisa.
//!
//! Lisa talks with Harry about the town, his daughter and the basement until his head hurts and the picture fades. A
//! locked door with a sound beyond it, the Examination room key used on the women's bathroom, the Plate of Queen, the
//! pick-ups; sounds when Harry first comes near the save point and when he comes back up the hall; the Puppet Doctors'
//! spawn points woken after that. The map's objects: the plate, the save point, a pair of double doors.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map3_s04.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the common pick-ups' places, the spoken lines'
//! voice commands).
//!
//! The file's table of event functions, by their place in it:
//!     0: map1_s01::door_jammed,map4_s01::door_jammed
//!     1: map3_s04::locked_door
//!     2: map3_s04::take_pickup
//!     3: map3_s04::use_examination_room_key
//!     4: map3_s04::talk_with_lisa
//!     5: map3_s04::take_plate
//!     6: elevator::elevator

use engine::Services;

use crate::environment::Attachment;
use crate::events::{self, AnimCommand, BORDERS_SHOWN, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_START, FADE_WAIT, Walker};
use crate::maps::doors::{self, KeyUse};
use crate::maps::elevator;
use crate::maps::objects::{self, ByFlag, LyingPickup, cell};
use crate::maps::pickups::{self, Pickup};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_play, deg, flag, next_step, q8, q12, say, script, set_step, step};
use crate::maps::{MapState, box_on_screen, first_character, reset_movement};
use crate::maths::Vector;
use crate::play::SESSION_CUTSCENE;
use crate::sound::requests;
use crate::{World, chars, harry, items, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The sound beyond the locked door heard; the Plate of Queen taken; the key used; the talk with Lisa over, the basement
/// asked about, the talk's last line; the sound by the save point played; Harry gone down the hall; the sound up the
/// hall played; the bathroom marked broken on the map; the pick-ups taken.
const SOUND_BEYOND_HEARD: i32 = 232;
const PLATE_TAKEN: i32 = 241;
const KEY_USED: i32 = 258;
const TALK_OVER: i32 = 294;
const BASEMENT_ASKED: i32 = 298;
const LAST_LINE: i32 = 299;
const SAVE_POINT_SOUND_PLAYED: i32 = 300;
const DOWN_THE_HALL: i32 = 301;
const HALL_SOUND_PLAYED: i32 = 316;
const BATHROOM_MARKED: i32 = 1475;
const DRINK_0_TAKEN: i32 = 687;
const DRINK_1_TAKEN: i32 = 688;
const DRINK_2_TAKEN: i32 = 689;
const DRINK_3_TAKEN: i32 = 690;
const BULLETS_TAKEN: i32 = 691;

// ---- Names ----------------------------------------------------------------------------------------------------------

const LISA: i32 = 32;
const PUPPET_DOCTOR: i32 = 18;
/// The kinds that count as a live enemy here.
const FIRST_ENEMY_KIND: i32 = 1;
const LAST_ENEMY_KIND: i32 = 24;
const SPAWN_FLAG_0: i32 = 1;
const EXAMINATION_ROOM_KEY: u8 = 75;
const PLATE_OF_QUEEN: u8 = 106;
const TALK_TRACK: &str = "cutscenes/HSPTL3";
const LOCKED_LINE: i32 = 12;
const PLATE_LINE: i32 = 47;
const KEY_USED_LINE: i32 = 48;
const SOUND_BEYOND_LINE: i32 = 54;
const DOOR_LOCKED_SOUND: i32 = 1344;
const RINGING: i32 = 1522;
const KNOCK: i32 = 1529;
const HALL_SOUND: i32 = 1528;
const SAVE_POINT_SOUND: i32 = 1530;
/// A sound played as loud anywhere.
const ANY_DISTANCE: i32 = 2;

/// The talk's voice commands, by spoken line (the place's file).
const TALK_VOICES: [u16; 32] = [
    4220, 4331, 4230, 4316, 4190, 4272, 4221, 4308, 4213, 4304, 4217, 4245, 4209, 4253, 4202, 4342, 4269, 4187, 4317, 4268,
    4198, 4197, 4240, 4206, 4280, 4284, 4303, 4347, 4244, 4250, 4255, 4247,
];
/// The tracks' names.
const HERO: &[u8] = b"HERO";
const LISA_TRACK: &[u8] = b"LISA";

/// The knock beyond the door, by the save point, up the hall (the place's file).
const KNOCK_PLACE: Vector = [59392, -4096, 573030];
const SAVE_POINT_SOUND_PLACE: Vector = [393216, -4915, 244940];
const HALL_SOUND_PLACE: Vector = [575488, -7372, 401408];

const SAVE_POINT: &str = "PAD_NEAR";
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];
const DOOR_NAMES: [&str; 6] = ["DR1L_HID", "DR1R_HID", "DR3L_HID", "DR3R_HID", "DR2L_HID", "DR2R_HID"];
const DOORS_X: i32 = q12(19.1);
const DOORS_Z: i32 = q12(59.1);

/// The plate until taken and the save point (cell 19, 18 by the game's numbering).
const OBJECTS: &[ByFlag] = &[
    ByFlag { name: "PLATE_NE", at: [q12(100.0), 0, q12(60.0)], turn: [0, 0, 0], cells: &[cell(19, 18)], needs: 0, hidden_by: PLATE_TAKEN },
    ByFlag { name: SAVE_POINT, at: [q12(102.5972), q12(-0.8191), q12(58.7896)], turn: [0, deg(86.0), 0], cells: &[cell(19, 18)], needs: 0, hidden_by: 0 },
];

/// The pick-ups lying about: a health drink in chunk (4, 2), the handgun bullets in chunk (3, 3), until taken.
const GROUND_PICKUPS: [LyingPickup; 2] = [
    LyingPickup { x: (1, 4, -1, 4), z: (1, 2, -1, 2), taken: DRINK_0_TAKEN, model: 1, at: [585113, -3686, 238387], turn: [0, 0, 0] },
    LyingPickup { x: (1, 3, -1, 3), z: (1, 3, -1, 3), taken: BULLETS_TAKEN, model: 3, at: [410009, -3481, 400998], turn: [0, 0, 0] },
];

/// The pick-ups by map point.
const PICKUPS: [Pickup; 5] = [
    Pickup { point: 52, kind: CommonPickup::HealthDrink, flag: DRINK_0_TAKEN },
    Pickup { point: 53, kind: CommonPickup::HealthDrink, flag: DRINK_1_TAKEN },
    Pickup { point: 54, kind: CommonPickup::HealthDrink, flag: DRINK_2_TAKEN },
    Pickup { point: 55, kind: CommonPickup::HealthDrink, flag: DRINK_3_TAKEN },
    Pickup { point: 56, kind: CommonPickup::HandgunBullets, flag: BULLETS_TAKEN },
];

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (16, chars::Update::PuppetNurse),
    (17, chars::Update::PuppetNurse),
    (18, chars::Update::PuppetDoctor),
    (19, chars::Update::PuppetDoctor),
    (32, chars::Update::Lisa),
];

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The talk: its spoken line; the headache's ringing's three repeats' delays (4096ths of a second) and its fade.
    talk_line: u8,
    ring_delays: [i16; 3],
    ring_fade: i16,
    door_models: [usize; 6],
    object_models: Vec<usize>,
    common_models: [usize; 6],
}

/// The place's name.
pub const NAME: &str = "map3_s04";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    spawn: Some(wake_puppet_doctors as Hook),
    event: Some(event),
    waits_for_loads: Some(shared::waits_for_loads),
    resume: Some(shared::resume),
    characters: CHARACTERS,
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map3S04(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map3S04(_)) {
        w.maps = MapState::Map3S04(Box::default());
    }
    match &mut w.maps {
        MapState::Map3S04(state) => state,
        _ => unreachable!(),
    }
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => locked_door(w, s),
        2 => pickups::take_pickup(w, s, &PICKUPS),
        3 => doors::use_key(w, s, &KeyUse { key: EXAMINATION_ROOM_KEY, message: KEY_USED_LINE, flags: &[KEY_USED, BATHROOM_MARKED] }),
        4 => talk_with_lisa(w, s),
        5 => events::take_item(w, s, PLATE_OF_QUEEN, 1, PLATE_TAKEN, PLATE_LINE),
        6 => elevator::run(w, s, &elevator::HOSPITAL),
        _ => {}
    }
}

/// A locked door ("It's locked." with its sound at the event's map point). At map point 5, until it was heard, the world
/// stands still while an enemy lives: Harry stops, the locked sound, 0.2 s, "It's locked.", a knock beyond the door twice
/// 0.2 s apart, 0.8 s, "A sound is heard from beyond the door."; Harry free, the sound heard.
pub fn locked_door(w: &mut World, s: &mut Services<'_>) {
    let at = shared::at_event_point(w);
    let point = w.play.event.map_or(0, |e| e.map_point);
    if flag(w, SOUND_BEYOND_HEARD) || point != 5 {
        events::show_message_with_sound(w, s, LOCKED_LINE, DOOR_LOCKED_SOUND, at);
        return;
    }
    let enemy_alive = w.chars.list.iter().any(|c| (FIRST_ENEMY_KIND..=LAST_ENEMY_KIND).contains(&c.kind) && c.health > 0);
    if enemy_alive {
        w.clock.delta_time = 0;
    }
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                requests::play_at(w, s, DOOR_LOCKED_SOUND, at, q8(0.5), 0);
                next_step(w);
            }
            events::wait(w, q12(0.2), false);
        }
        2 => say(w, s, LOCKED_LINE),
        3..=6 => {
            if now == 3 {
                next_step(w);
            }
            if now != 5 {
                requests::play_at(w, s, KNOCK, KNOCK_PLACE, q8(0.5), 0);
                next_step(w);
            }
            events::wait(w, q12(0.2), false);
        }
        7 => events::wait(w, q12(0.8), false),
        8 => say(w, s, SOUND_BEYOND_LINE),
        _ => {
            if now == 9 {
                next_step(w);
            }
            back_to_play(w, s, 0);
            events::set_story_flag(w, SOUND_BEYOND_HEARD);
        }
    }
}

/// Spoken line `line` of the talk, the counter kept.
fn speak(w: &mut World, s: &mut Services<'_>, line: i32) {
    let at = st(w).talk_line;
    let next = events::show_spoken_message(w, s, line, &TALK_VOICES, at);
    st(w).talk_line = next;
}

/// The timeline along the talk's second stretch (Harry's headache): 23 to 139 at 9 keyframes a second.
fn advance(w: &mut World) {
    let time = script(w).time;
    script(w).time = events::advance_cutscene_timer(w, time, q12(9.0), q12(23.0), q12(139.0), true, false);
}

/// The talk with Lisa. The talk's track loads, Lisa's model (freeing every other) and Lisa spawned at (4.4, 269.9) m, her
/// movement reset; the borders up, the flashlight on, the lens flare off, the light placed; Harry's held item hidden, his
/// hand emptied; the timeline at 0, the ringing's repeats at 2.2, 2.1 and 2.6 s. Lisa 5 and Harry 51 as the picture fades
/// in; her lines; the timeline 1 to 21 at 10 keyframes a second during "Harry, tell me what's happening here?"; Lisa 7 at
/// 22; the lines through "What did you say was down there?"; Harry's headache (Harry 125, Lisa 8, the ringing) with the
/// timeline 23 to 139 at 9 through a pause, 0.5 s, "Damn! My head...", "Harry, let me help you." with 2.2 s, then the
/// picture fades out over 1 s; the last pause. The skip button from steps 2 to 22 fades out. At the end Harry is free, his
/// weapon back, Lisa gone, the talk over and the bathroom marked, the lens flare back. While ringing, the ringing fades at
/// half a unit a second and its loudness follows; each repeat in turn counts down and plays it again from the start. While
/// the timeline runs Harry, Lisa and the camera follow the track.
pub fn talk_with_lisa(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    if (2..23).contains(&now) && shared::skip_pressed(w) {
        set_step(w, 25);
    }
    let h = Walker::Harry;
    let lisa = Walker::Character(0);
    let now = step(w);
    match now {
        0 => {
            harry::freeze(w, s);
            let state = st(w);
            state.ring_delays = [q12(2.2) as i16, q12(2.1) as i16, q12(2.6) as i16];
            state.talk_line = 0;
            shared::read_track(w, s, TALK_TRACK);
            chars::free_models(w, s);
            chars::load_model(w, s, LISA);
            shared::wait_then(w, s, talk_ready);
            return;
        }
        1 | 2 => {
            if now == 1 {
                events::animate(w, AnimCommand::SetState, lisa, 5, false);
                events::animate(w, AnimCommand::SetState, h, 51, false);
                next_step(w);
            }
            shared::fade_auto(w, false);
        }
        3 => speak(w, s, 15),
        4 | 5 => {
            if now == 4 {
                events::animate(w, AnimCommand::SetState, lisa, 6, false);
                next_step(w);
            }
            speak(w, s, 19);
            let time = script(w).time;
            script(w).time = events::advance_cutscene_timer(w, time, q12(10.0), q12(1.0), q12(21.0), true, false);
        }
        6 => {
            script(w).time = q12(22.0);
            events::animate(w, AnimCommand::SetState, lisa, 7, false);
            next_step(w);
        }
        7 => events::wait(w, q12(0.5), false),
        8 | 9 => {
            if now == 8 {
                next_step(w);
            }
            speak(w, s, 23);
        }
        10 => events::wait(w, q12(0.7), false),
        11 => speak(w, s, 25),
        12 => events::wait(w, q12(0.8), false),
        13 => speak(w, s, 27),
        14 => {
            speak(w, s, 34);
            events::set_story_flag(w, BASEMENT_ASKED);
        }
        15 => speak(w, s, 40),
        16..=18 => {
            if now == 16 {
                next_step(w);
            }
            if now <= 17 {
                events::animate(w, AnimCommand::SetState, h, 125, false);
                events::animate(w, AnimCommand::SetState, lisa, 8, false);
                requests::request(w, s, RINGING);
                st(w).ring_fade = st(w).ring_fade.wrapping_add(1);
                next_step(w);
            }
            speak(w, s, 42);
            advance(w);
        }
        19 => {
            events::wait(w, q12(0.5), false);
            advance(w);
        }
        20 => {
            speak(w, s, 43);
            advance(w);
        }
        21 => {
            speak(w, s, 45);
            events::wait(w, q12(2.2), false);
            advance(w);
            if step(w) != 21 {
                events::screen_fade(w, FADE_START, true, FADE_BLACK, q12(1.0), false);
            }
        }
        22 => {
            speak(w, s, 45);
            advance(w);
        }
        23 => {
            events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false);
            advance(w);
        }
        24 => {
            speak(w, s, 46);
            events::set_story_flag(w, LAST_LINE);
        }
        25 => events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false),
        _ => {
            back_to_play(w, s, 0);
            harry::restore_weapon(w);
            chars::despawn(w, 0);
            script(w).time = -1;
            events::set_story_flag(w, TALK_OVER);
            events::set_story_flag(w, BATHROOM_MARKED);
            w.environment.flare_off = false;
        }
    }
    talk_every_frame(w, s);
}

/// The talk's first step after the wait for its track and Lisa's model.
fn talk_ready(w: &mut World, s: &mut Services<'_>) {
    chars::spawn(w, LISA, 0, q12(4.4), q12(269.9), 0, 3);
    reset_movement(first_character(w));
    w.events.borders.step = BORDERS_SHOWN;
    crate::fade::fade_in_default_speed(w);
    w.play.session_flags |= SESSION_CUTSCENE;
    w.environment.flashlight_on(&mut w.save.item_toggles);
    w.environment.attachment = Attachment {
        strength: q12(0.7) as i16,
        bone: None,
        turn_bone: None,
        place: [q12(58.34), q12(-1.93), q12(141.8)],
        angles: [deg(-15.0), deg(-177.0), 0],
    };
    w.environment.flare_off = true;
    items::held::show(w, false);
    harry::empty_hand(w);
    script(w).time = 0;
    st(w).ring_fade = 0;
    next_step(w);
    talk_every_frame(w, s);
}

/// What the talk does each frame after its step's work: the ringing while it rings, the track while the timeline runs.
fn talk_every_frame(w: &mut World, s: &mut Services<'_>) {
    if st(w).ring_fade != 0 {
        let dt = w.clock.delta_time;
        let state = st(w);
        state.ring_fade = state.ring_fade.wrapping_add((dt >> 1) as i16);
        if state.ring_fade as i32 > q12(1.0) {
            state.ring_fade = q12(1.0) as i16;
        }
        let loudness = ((state.ring_fade as i32) >> 4).wrapping_neg() as u8;
        requests::update_playing(w, s, RINGING as u16, 0, loudness, 0);
        for i in 0..3 {
            let delay = st(w).ring_delays[i];
            if delay != 0 {
                let left = delay.wrapping_sub(dt as i16);
                if left <= 0 {
                    st(w).ring_delays[i] = 0;
                    requests::request(w, s, RINGING);
                    st(w).ring_fade = 1;
                } else {
                    st(w).ring_delays[i] = left;
                }
                break;
            }
        }
    }
    let time = script(w).time;
    if time >= 0 {
        shared::place_harry(w, HERO, time);
        shared::place_first(w, LISA_TRACK, time);
        shared::camera_along_track(w, time);
    }
}

// ---- World objects ------------------------------------------------------------------------------------------------------

/// The place's objects named; the double doors' six models at (19.1, 0, 59.1) m, shut.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let door_models = DOOR_NAMES.map(|name| map::set_model_name(w, name));
    let object_models = objects::name_models(w, OBJECTS);
    let common_models = COMMON_MODELS.map(|name| map::set_model_name(w, name));
    let state = st(w);
    state.door_models = door_models;
    state.object_models = object_models;
    state.common_models = common_models;
    script(w).elevator.door_z = [DOORS_Z; elevator::DOORS];
}

/// Each frame, by the chunk Harry is in. In cell (17, 18) the double doors. Near the save point (chunk (3, 2), past x
/// 101.5 m and z 59 m) a sound once, as loud anywhere, and the map's spawn point 3 cleared if its point 2 is set. In chunk
/// (4, 3), once Harry went below z 100 m and came back past 104 m, a sound up the hall once while its end is off screen.
/// The plate, the save point; the pick-ups until taken. (The original also plays the locked door's knock here at any press
/// of the right stick's button, wherever Harry is, the only place of the game that reads that button: by all signs the
/// makers' try of the sound left in. It is left out; the knock is `locked_door`'s.)
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    let models = st(w).object_models.clone();
    objects::show_by_flag(w, &models, OBJECTS);
    if objects::harry_cell(w) == cell(17, 18) {
        let doors = st(w).door_models;
        shared::draw_elevator_doors(w, &doors, DOORS_X, DOORS_Z);
    }
    let in_chunk = |cx: i32, cz: i32| objects::in_chunk(x, 1, cx, -1, cx) && objects::in_chunk(z, 1, cz, -1, cz);
    if in_chunk(3, 2) && !flag(w, SAVE_POINT_SOUND_PLAYED) && x > q12(101.5) && z > q12(59.0) {
        requests::play_at(w, s, SAVE_POINT_SOUND, SAVE_POINT_SOUND_PLACE, 255, ANY_DISTANCE);
        events::set_story_flag(w, SAVE_POINT_SOUND_PLAYED);
        let map = w.save.map as usize;
        if let Some(word) = w.save.enemy_states.get_mut(map) {
            if *word & (1 << 2) != 0 {
                *word &= !(1 << 3);
            }
        }
    }
    if in_chunk(4, 3) && !flag(w, HALL_SOUND_PLAYED) {
        if flag(w, DOWN_THE_HALL)
            && z > q12(104.0)
            && !box_on_screen(&w.view, q12(139.0), q12(142.0), q12(-3.0), 0, q12(98.8), q12(99.0))
        {
            requests::play_at(w, s, HALL_SOUND, HALL_SOUND_PLACE, 0xFF, ANY_DISTANCE);
            events::set_story_flag(w, HALL_SOUND_PLAYED);
        }
        if z < q12(100.0) {
            events::set_story_flag(w, DOWN_THE_HALL);
        }
    }
    let common = st(w).common_models;
    objects::show_pickups(w, &common, &GROUND_PICKUPS);
}

/// Once the sound by the save point played, the Puppet Doctors' spawn points 2 and 3 get their first flag.
pub fn wake_puppet_doctors(w: &mut World, _s: &mut Services<'_>) {
    if flag(w, SAVE_POINT_SOUND_PLAYED) {
        chars::set_spawn_flags(w, PUPPET_DOCTOR, 2, SPAWN_FLAG_0);
        chars::set_spawn_flags(w, PUPPET_DOCTOR, 3, SPAWN_FLAG_0);
    }
}

#[cfg(test)]
mod tests {
    use engine::controller::Buttons;

    use super::*;
    use crate::chars::testing::{data, with_services, world};

    /// No button plays a sound of the place by itself: the knock is the locked door's alone (`locked_door`).
    #[test]
    fn no_button_knocks() {
        let mut w = world(data());
        w.map.name = NAME.into();
        w.input.pads = vec![crate::input::Pad::default()];
        with_services(std::path::Path::new("/nonexistent"), |s| {
            requests::start_keyed(&mut w);
            for button in 0..16 {
                w.input.pads[0].pressed = Buttons(1 << button);
                update_world_objects(&mut w, s);
                assert_eq!(requests::take_keyed(&mut w), [], "button {button}");
            }
        });
    }
}
