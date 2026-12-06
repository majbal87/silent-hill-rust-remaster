// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map2_s01: the Balkan Church, in the old town. Harry comes in and Dahlia is waiting ("Were you ringing that
//! bell?"); she speaks of the girl and the path of the hermit, gives him the Flauros and the Drawbridge key, sends him to
//! the hospital and leaves ("Wait! Don't go yet!"). The doors (one jammed, the locked ones), the Flauros and the key to
//! take, a health drink, the save point, and the camera that looks down at the key on the altar while Harry stands by it.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map2_s01.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the voice commands and the places the code
//! reads).
//!
//! The file's table of event functions, by their place in it: 0 a door jammed, 1 a door locked, 2 a pick-up, 3 Dahlia's
//! talk, 4 the Flauros, 5 the Drawbridge key.

use engine::Services;

use crate::events::{self, AnimCommand, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START, Walker};
use crate::maps::objects::in_chunk;
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_auto, back_to_play, deg, flag, next_step, q8, q12, set_step, step};
use crate::maps::{self, MapState, doors};
use crate::maths::Vector;
use crate::play::SESSION_CUTSCENE;
use crate::sound::requests;
use crate::{PlayState, World, chars, environment, harry, items, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// Dahlia has given the Flauros (set as she holds it out); the Flauros taken; the Drawbridge key taken; the talk over;
/// the door at map point 2 tried; the talk started; the health drink taken; the hospital circled on both town maps; the
/// church checked on the old town's map.
const FLAUROS_GIVEN: i32 = 176;
const FLAUROS_TAKEN: i32 = 177;
const KEY_TAKEN: i32 = 178;
const TALK_OVER: i32 = 179;
const DOOR_TRIED: i32 = 180;
const TALK_STARTED: i32 = 182;
const DRINK_TAKEN: i32 = 668;
const HOSPITAL_CIRCLED_FOG: i32 = 946;
const HOSPITAL_CIRCLED_OTHER: i32 = 980;
const CHURCH_CHECKED: i32 = 927;

// ---- The code's own values, read from the place's file --------------------------------------------------------------

/// The spoken lines' voice commands, in the order they are said.
const VOICE_COMMANDS: [u16; 20] =
    [4174, 4153, 4177, 4172, 4167, 4181, 4176, 4166, 4169, 4178, 4158, 4171, 4156, 4162, 4160, 4163, 4159, 4164, 4154, 4170];
/// Where the church's door sounds as Dahlia leaves.
const CHURCH_DOOR: Vector = [49_152, -4915, 98_304];
/// The talk's track and its characters' names: Harry's and Dahlia's.
const TRACK: &str = "cutscenes/CHRC";
const HERO: &[u8] = b"HERO";
const DAHLIA_TRACK: &[u8] = b"DAHLIA";

// ---- Names ----------------------------------------------------------------------------------------------------------

/// Dahlia; the first character's place.
const DAHLIA: i32 = 30;
const FIRST: usize = 0;
/// Items: the Flauros, the Drawbridge key.
const FLAUROS: u8 = 100;
const DRAWBRIDGE_KEY: u8 = 72;
/// Map messages: "It's locked.", "It won't open.", "There is a [Flauros]. Take it?", "There is a Drawbridge key. Take
/// it?"; the talk's lines: "Were you ringing that bell?" (15 to 17), "I knew you'd come." (18 to 22), "You know
/// something!? Tell me!", "Stay back!", "Nothing is to be gained from floundering about at random." (25 to 28), "Here,
/// the Flauros, a cage of peace." (29 to 32), "Make haste to the hospital before it's too late.", "Wait! Don't go yet!".
const LOCKED_LINE: i32 = 12;
const WONT_OPEN_LINE: i32 = 38;
const FLAUROS_LINE: i32 = 35;
const KEY_LINE: i32 = 36;
const RINGING_THAT_BELL: i32 = 15;
const I_KNEW: i32 = 18;
const TELL_ME: i32 = 23;
const STAY_BACK: i32 = 24;
const NOTHING_GAINED: i32 = 25;
const THE_FLAUROS: i32 = 29;
const MAKE_HASTE: i32 = 33;
const DONT_GO: i32 = 34;
/// The map point whose door has its own sound; the health drink's map point.
const POINT_2_DOOR_POINT: i32 = 2;
const DRINK_POINT: i32 = 25;
/// Sounds: a locked door, the door at map point 2, the church's door opening and closing behind Dahlia; the sound
/// command that stops the voice.
const DOOR_LOCKED: i32 = 1344;
const POINT_2_DOOR: i32 = 1486;
const CHURCH_DOOR_OPENS: i32 = 1323;
const CHURCH_DOOR_CLOSES: i32 = 1324;
const STOP_VOICE: i32 = 19;
/// Harry's and Dahlia's animations in the talk: Harry standing, turning to her, calling after her; Dahlia standing,
/// holding out the Flauros (two), sending him on, turning away.
const HARRY_STANDS: i32 = 51;
const HARRY_TURNS: i32 = 113;
const HARRY_CALLS: i32 = 111;
const DAHLIA_STANDS: i32 = 0;
const DAHLIA_REACHES: i32 = 9;
const DAHLIA_GIVES: i32 = 10;
const DAHLIA_SENDS: i32 = 8;
const DAHLIA_TURNS: i32 = 1;
/// The talk's steps: from 1 up to 30 a skip goes to 31 (fading out).
const FADING_OUT: i32 = 31;

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (30, chars::Update::Dahlia),
    (31, chars::Update::Dahlia),
];

// ---- The place's objects --------------------------------------------------------------------------------------------

/// The models' names: the Flauros, the key, the save point, the common pick-ups (the health drink the second).
const FLAUROS_MODEL: &str = "ITEM_HID";
const KEY_MODEL: &str = "KEY_HIDE";
const SAVE_POINT: &str = "PAD_NEAR";
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];
const HEALTH_DRINK: usize = 1;
/// Where they stand and how they are turned.
const FLAUROS_AT: Vector = [q12(19.8289), q12(-1.3633), q12(24.0735)];
const KEY_AT: (Vector, [i16; 3]) = ([q12(20.073), q12(-0.858), q12(24.1469)], [0, deg(23.0), 0]);
const SAVE_POINT_AT: (Vector, [i16; 3]) = ([q12(18.3345), q12(-0.9102), q12(14.1985)], [0, deg(10.5), 0]);
const DRINK_AT: Vector = [63_488, -4587, 103_424];

/// The camera that looks down at the key: where Harry stands for it (x, z and how near, then how far he may go before it
/// lets go), and where it stands and looks.
const KEY_SPOT: (i32, i32) = (q12(20.0), q12(23.9));
const KEY_NEAR: (i32, i32) = (q12(0.7), q12(0.5));
const KEY_LEAVE: (i32, i32) = (q12(1.2004), q12(1.0004));
const KEY_CAMERA: Vector = [q12(19.57), q12(-2.91), q12(23.91)];
const KEY_LOOK: Vector = [q12(20.69), q12(0.92), q12(24.22)];

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The spoken line counter.
    pub voice_line: u8,
    /// Whether the camera looks down at the key.
    pub key_camera: bool,
    /// The objects' models, by name in the place's list.
    pub models: Models,
}

/// The objects' models.
#[derive(Clone, Copy, Debug, Default)]
pub struct Models {
    flauros: usize,
    key: usize,
    save_point: usize,
    common: [usize; 6],
}

/// The place's name.
pub const NAME: &str = "map2_s01";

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
    MapState::Map2S01(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map2S01(_)) {
        w.maps = MapState::Map2S01(Box::default());
    }
    match &mut w.maps {
        MapState::Map2S01(state) => state,
        _ => unreachable!(),
    }
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => locked_door(w, s),
        2 => take_pickup(w, s),
        3 => dahlia_in_church(w, s),
        4 => events::take_item(w, s, FLAUROS, 1, FLAUROS_TAKEN, FLAUROS_LINE),
        5 => events::take_item(w, s, DRAWBRIDGE_KEY, 1, KEY_TAKEN, KEY_LINE),
        _ => {}
    }
}

// ---- Doors and pick-ups ---------------------------------------------------------------------------------------------

/// The event's map point.
fn map_point(w: &World) -> i32 {
    w.play.event.map_or(0, |e| e.map_point as i32)
}

/// A locked door. At map point 2 with its own sound: "It's locked." the first time, "It won't open." once tried (the
/// flag set again while playing); elsewhere "It's locked." with the locked door's sound.
fn locked_door(w: &mut World, s: &mut Services<'_>) {
    let at = doors::event_door(w);
    if map_point(w) == POINT_2_DOOR_POINT {
        if flag(w, DOOR_TRIED) {
            events::show_message_with_sound(w, s, WONT_OPEN_LINE, POINT_2_DOOR, at);
            if w.states.play_state == PlayState::Gameplay {
                events::set_story_flag(w, DOOR_TRIED);
            }
        } else {
            events::show_message_with_sound(w, s, LOCKED_LINE, POINT_2_DOOR, at);
        }
    } else {
        events::show_message_with_sound(w, s, LOCKED_LINE, DOOR_LOCKED, at);
    }
}

/// A pick-up: the health drink at map point 25, else a first aid kit with no flag.
fn take_pickup(w: &mut World, s: &mut Services<'_>) {
    let (kind, taken) = match map_point(w) {
        DRINK_POINT => (CommonPickup::HealthDrink, DRINK_TAKEN),
        _ => (CommonPickup::FirstAidKit, 0),
    };
    events::take_common_item(w, s, kind, taken);
}

// ---- Dahlia in the church -------------------------------------------------------------------------------------------

fn animate(w: &mut World, who: Walker, state: i32) {
    events::animate(w, AnimCommand::SetState, who, state, false);
}

/// A spoken line of the talk.
fn say(w: &mut World, s: &mut Services<'_>, message: i32) {
    let line = st(w).voice_line;
    let after = events::show_spoken_message(w, s, message, &VOICE_COMMANDS, line);
    st(w).voice_line = after;
}

/// The track's time moved on by the event command: at `speed` keyframes a second from `start` to `end`, held there.
fn advance(w: &mut World, start: f32, speed: f32, end: f32, then_next: bool) {
    let time = shared::script(w).time;
    let time = events::advance_cutscene_timer(w, time, q12(speed), q12(start), q12(end), true, then_next);
    shared::script(w).time = time;
}

/// Dahlia's talk. Harry stops, the talk's track and Dahlia's model load, she appears at (20, 23.5) m, the borders up; the
/// screen fades in. The lines follow one another, the timeline playing in stretches: 1 to 23 as Harry asks what she knows
/// (he turns, state 113), 24 to 141 while she gives the Flauros (states 9 and 10; the Flauros on the altar from her
/// keyframes 21 to 30), 142 to 165 as she sends him to the hospital (state 8), 166 to 180 as she turns away (state 1),
/// 166 to 253 as Harry calls after her (state 111); the church's door opens and closes behind her and she is gone.
/// Skipping (after the first step) fades out and jumps the timeline to its end. Then Harry is free, the camera back, the
/// flags set (the hospital circled on the maps), the voice stopped, his held item shown again.
pub fn dahlia_in_church(w: &mut World, s: &mut Services<'_>) {
    if step(w) > 0 && step(w) < FADING_OUT && shared::skip_pressed(w) {
        set_step(w, FADING_OUT);
    }
    let dahlia = Walker::Character(FIRST);
    let now = step(w);
    match now {
        0 => {
            harry::freeze(w, s);
            shared::read_track(w, s, TRACK);
            chars::free_models(w, s);
            chars::load_model(w, s, DAHLIA);
            shared::wait_then(w, s, talk_ready);
            return;
        }
        1 => shared::fade_auto(w, false),
        2 => say(w, s, RINGING_THAT_BELL),
        3 => say(w, s, I_KNEW),
        4 => {
            say(w, s, TELL_ME);
            events::wait(w, q12(1.2), false);
        }
        5 | 6 => {
            if now == 5 {
                animate(w, Walker::Harry, HARRY_TURNS);
                next_step(w);
            }
            say(w, s, TELL_ME);
            advance(w, 1.0, 5.0, 23.0, false);
        }
        7 => {
            say(w, s, STAY_BACK);
            advance(w, 1.0, 5.0, 23.0, false);
        }
        8 => {
            events::animate(w, AnimCommand::Reset, Walker::Harry, 0, false);
            events::wait(w, q12(0.8), false);
        }
        9 => say(w, s, NOTHING_GAINED),
        10 | 11 => {
            if now == 10 {
                animate(w, dahlia, DAHLIA_REACHES);
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        12 => {
            events::animate(w, AnimCommand::AwaitEnd, dahlia, 0, false);
            say(w, s, THE_FLAUROS);
        }
        13 => {
            events::wait(w, q12(2.0), false);
            say(w, s, THE_FLAUROS);
        }
        14 | 15 => {
            if now == 14 {
                animate(w, dahlia, DAHLIA_GIVES);
                next_step(w);
            }
            events::animate(w, AnimCommand::AwaitEnd, dahlia, 0, false);
            say(w, s, THE_FLAUROS);
        }
        16 | 17 => {
            if now == 16 {
                next_step(w);
            }
            say(w, s, THE_FLAUROS);
        }
        18 | 19 => {
            if now == 18 {
                animate(w, dahlia, DAHLIA_SENDS);
                next_step(w);
            }
            say(w, s, MAKE_HASTE);
            advance(w, 142.0, 10.0, 165.0, false);
        }
        20 => {
            events::wait(w, q12(0.3), false);
            advance(w, 142.0, 10.0, 165.0, false);
        }
        21 | 22 => {
            if now == 21 {
                animate(w, dahlia, DAHLIA_TURNS);
                next_step(w);
            }
            events::wait(w, q12(0.8), false);
            advance(w, 166.0, 15.0, 180.0, false);
        }
        23 | 24 => {
            if now == 23 {
                animate(w, Walker::Harry, HARRY_CALLS);
                next_step(w);
            }
            say(w, s, DONT_GO);
            advance(w, 166.0, 15.0, 253.0, false);
        }
        25 => advance(w, 166.0, 15.0, 253.0, true),
        26 => events::wait(w, q12(0.8), false),
        27 | 28 => {
            if now == 27 {
                requests::play_at(w, s, CHURCH_DOOR_OPENS, CHURCH_DOOR, q8(0.5), 0);
                next_step(w);
            }
            events::wait(w, q12(1.2), false);
        }
        29 | 30 => {
            if now == 29 {
                requests::play_at(w, s, CHURCH_DOOR_CLOSES, CHURCH_DOOR, q8(0.5), 0);
                chars::despawn(w, FIRST);
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        FADING_OUT => {
            shared::fade_auto(w, true);
            if step(w) != FADING_OUT {
                shared::script(w).time = q12(253.0);
            }
        }
        _ => {
            back_to_play(w, s, 0);
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            back_to_auto(w, true);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            events::set_story_flag(w, TALK_OVER);
            events::set_story_flag(w, FLAUROS_GIVEN);
            events::set_story_flag(w, HOSPITAL_CIRCLED_FOG);
            events::set_story_flag(w, HOSPITAL_CIRCLED_OTHER);
            chars::despawn(w, FIRST);
            shared::script(w).time = -1;
            requests::request(w, s, STOP_VOICE);
            items::held::show(w, true);
        }
    }
    talk_every_frame(w, now);
}

/// The track and Dahlia's model in (the rest of the first step): Dahlia at (20, 23.5) m, her movement reset; the timeline
/// at 0, the borders up, a cutscene; Harry standing and Dahlia standing, Harry's held item hidden, the talk started, the
/// line counter at 0; then the fade in begins.
fn talk_ready(w: &mut World, _s: &mut Services<'_>) {
    chars::spawn(w, DAHLIA, 0, q12(20.0), q12(23.5), 0, 3);
    maps::reset_movement(maps::first_character(w));
    shared::script(w).time = 0;
    w.events.borders.step = events::BORDERS_SHOWN;
    w.play.session_flags |= SESSION_CUTSCENE;
    animate(w, Walker::Harry, HARRY_STANDS);
    animate(w, Walker::Character(FIRST), DAHLIA_STANDS);
    items::held::show(w, false);
    events::set_story_flag(w, TALK_STARTED);
    st(w).voice_line = 0;
    next_step(w);
    events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, 0, false);
    talk_every_frame(w, 0);
}

/// What the talk does each frame after its step's work (`now`: the step it began in): while she gives the Flauros, the
/// timeline 24 to 141 and the Flauros on the altar once her animation is between its keyframes 21 and 30; while the
/// timeline runs, Harry and Dahlia on the track and the camera along it.
fn talk_every_frame(w: &mut World, now: i32) {
    if (10..15).contains(&now) {
        advance(w, 24.0, 10.0, 141.0, false);
        if now > 13 {
            let start = chars::npc::anim_start(w, FIRST).unwrap_or(0);
            let time = w.chars.list.get(FIRST).map_or(0, |c| c.anim.time);
            let keyframes_in = time.wrapping_sub(start.wrapping_shl(12));
            if keyframes_in <= q12(30.0) && keyframes_in >= q12(21.0) {
                events::set_story_flag(w, FLAUROS_GIVEN);
            }
        }
    }
    let time = shared::script(w).time;
    if time >= 0 {
        shared::place_harry(w, HERO, time);
        shared::place_first(w, DAHLIA_TRACK, time);
        shared::camera_along_track(w, time);
    }
}

// ---- World objects --------------------------------------------------------------------------------------------------

/// The place's objects: the light presets, the Flauros, the key, the save point named; the key's camera off; the common
/// pick-ups' models named.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    environment::set_presets(w, 1, 1);
    let flauros = map::set_model_name(w, FLAUROS_MODEL);
    let key = map::set_model_name(w, KEY_MODEL);
    let save_point = map::set_model_name(w, SAVE_POINT);
    let common = COMMON_MODELS.map(|name| map::set_model_name(w, name));
    let state = st(w);
    state.key_camera = false;
    state.models = Models { flauros, key, save_point, common };
}

/// Whether Harry's coordinate `harry` is in the church's chunk, 0 to 40 m (the pair of chunks whose negative side never
/// matches).
fn in_church_chunk(harry: i32) -> bool {
    in_chunk(harry, 0, 0, -1, 1)
}

/// Whether `value` is less than `tolerance` from `base`.
fn near(value: i32, base: i32, tolerance: i32) -> bool {
    let d = value.wrapping_sub(base);
    if d >= 0 { d < tolerance } else { base.wrapping_sub(value) < tolerance }
}

/// Each frame, in the church (x and z 0 to 40 m): the Flauros once Dahlia has given it, until taken; the key until taken
/// (the church unchecked on the map until then, checked after); the save point. While the key is there and Harry within
/// 0.7 m of x 20 m and 0.5 m of z 23.9 m, the camera looks down at the altar, until he is 1.2 m or 1 m away. Then the
/// health drink until taken.
pub fn update_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    let models = st(w).models;
    let in_church = in_church_chunk(x) && in_church_chunk(z);
    if in_church {
        if flag(w, FLAUROS_GIVEN) && !flag(w, FLAUROS_TAKEN) {
            map::add_object(w, models.flauros, FLAUROS_AT, [0, 0, 0]);
        }
        if !flag(w, KEY_TAKEN) {
            map::add_object(w, models.key, KEY_AT.0, KEY_AT.1);
            w.save.clear_story_flag(CHURCH_CHECKED);
        } else {
            events::set_story_flag(w, CHURCH_CHECKED);
        }
        map::add_object(w, models.save_point, SAVE_POINT_AT.0, SAVE_POINT_AT.1);
    }
    if !st(w).key_camera {
        if !flag(w, KEY_TAKEN) && near(x, KEY_SPOT.0, KEY_NEAR.0) && near(z, KEY_SPOT.1, KEY_NEAR.1) {
            let [cx, cy, cz] = KEY_CAMERA;
            events::move_camera(w, None, cx, cy, cz, 0, 0, 0, 0, true);
            let [lx, ly, lz] = KEY_LOOK;
            events::look_camera(w, None, lx, ly, lz, 0, 0, 0, 0, true);
            st(w).key_camera = true;
        }
    } else if !(near(x, KEY_SPOT.0, KEY_LEAVE.0) && near(z, KEY_SPOT.1, KEY_LEAVE.1)) {
        back_to_auto(w, true);
        st(w).key_camera = false;
    }
    if in_church && !flag(w, DRINK_TAKEN) {
        map::add_object(w, models.common[HEALTH_DRINK], DRINK_AT, [0, 0, 0]);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::records::maps::Map;

    fn place_world() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w
    }

    /// The end of the talk: gameplay, the flags set, the timeline off.
    #[test]
    fn the_end_of_the_talk() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            w.states.play_state = PlayState::EventCall;
            w.states.play_steps[0] = FADING_OUT + 1;
            shared::script(&mut w).time = q12(253.0);
            dahlia_in_church(&mut w, s);
            assert_eq!(w.states.play_state, PlayState::Gameplay);
            for f in [TALK_OVER, FLAUROS_GIVEN, HOSPITAL_CIRCLED_FOG, HOSPITAL_CIRCLED_OTHER] {
                assert!(w.save.story_flag(f));
            }
            assert_eq!(shared::script(&mut w).time, -1);
        });
    }

    /// The church's map mark: unchecked while the key lies on the altar, checked once it is taken.
    #[test]
    fn the_church_checked_once_the_key_is_taken() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            init_world_objects(&mut w, s);
            w.harry.position = [q12(18.0), 0, q12(14.0)];
            w.save.set_story_flag(CHURCH_CHECKED);
            update_world_objects(&mut w, s);
            assert!(!w.save.story_flag(CHURCH_CHECKED));
            w.save.set_story_flag(KEY_TAKEN);
            update_world_objects(&mut w, s);
            assert!(w.save.story_flag(CHURCH_CHECKED));
        });
    }

    /// The camera looks down at the key once Harry is by the altar and lets go once he walks off.
    #[test]
    fn the_key_camera() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            init_world_objects(&mut w, s);
            w.harry.position = [q12(20.3), 0, q12(23.7)];
            update_world_objects(&mut w, s);
            assert!(st(&mut w).key_camera);
            w.harry.position = [q12(21.0), 0, q12(23.7)];
            update_world_objects(&mut w, s);
            assert!(st(&mut w).key_camera);
            w.harry.position = [q12(21.3), 0, q12(23.7)];
            update_world_objects(&mut w, s);
            assert!(!st(&mut w).key_camera);
        });
    }
}
