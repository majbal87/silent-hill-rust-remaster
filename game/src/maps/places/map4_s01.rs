// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map map4_s01's own code: the antique shop, Cybil there, and the altar behind its cabinet.
//!
//! Harry pushes the cabinet aside and Cybil comes in after him: they talk along a track (the roads out of town, the girl
//! on Bachman Road, Dahlia Gillespie, the drugs, the space behind the cabinet, the other world). Behind the cabinet Harry
//! finds the altar; a vision overtakes him (a light from above, its hum, the picture lit over itself) and Cybil finds him.
//! By x 19.6 m Harry wakes up again. The axe and the clock; the map's objects.
//!
//! Each event function is a play state's function run once a frame through its steps; the track is `w.track`.
//!
//! Facts: Version 2's maps/map4_s01.rs and Version 1's (their maths, branches, order and values), the place's file on the
//! player's disc (its event table, voice commands and places).
//!
//! Who decided what: the game's: every step, flag, message, sound, place, the light's and hum's numbers. The console's,
//! removed: the track and the character model's loads named by addresses (the waits stay, the game's own), the screen
//! memory reading of the picture lit over itself (here the picture lit over itself asked each step, the renderer's).

use engine::Services;

use crate::chars;
use crate::effects::shine;
use crate::effects::slots::Slot;
use crate::environment::{self, Transition};
use crate::events::{self, AnimCommand, BORDERS_SHOWN, FADE_AUTO, FADE_START, Walker, take_item};
use crate::maps::doors;
use crate::maps::inspect;
use crate::maps::objects;
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::script::{self, animate, back_to_play, deg, flag, next_step, q12, set_flag, step};
use crate::maps::MapState;
use crate::environment::Attachment;
use crate::maths::{self, Vector};
use crate::play::SESSION_CUTSCENE;
use crate::sound::requests;
use crate::{PlayState, World, harry, items, map};

// ---- Story flags ------------------------------------------------------------------------------------------------------

const CABINET_PUSHED: i32 = 302;
const TALK_OVER: i32 = 303;
const ALTAR_FOUND: i32 = 305;
const VISION_OVER: i32 = 306;
const WOKEN_AGAIN: i32 = 309;
const AXE_TAKEN: i32 = 310;
const CYBIL_MET: i32 = 311;
const VISION_BEGUN: i32 = 312;
const WALL_SHOWN: i32 = 313;

// ---- The code's own values, read from the place's file ----------------------------------------------------------------

const CYBIL: i32 = 26;
const TALK_TRACK: &str = "cutscenes/AQSH1";
const ALTAR_TRACK: &str = "cutscenes/AQRM";
const WAKE_TRACK: &str = "cutscenes/SQSU";
const CYBIL_NAME: &[u8] = b"SIBYL";
const LIGHT: &[u8] = b"LIGHT";
const LIGHT_TARGET: &[u8] = b"L_INT";
const CLOCK_PICTURE: i32 = 1812;

const AXE: u8 = 135;
const HANDGUN: i32 = 160;

const DOOR_JAMMED: i32 = 11;
const CABINET_TRACE: i32 = 100;
const ALTAR_LINE: i32 = 91;
const AXE_LINE: i32 = 113;
const CLOCK_LINE: i32 = 114;

const DOOR_JAMMED_SOUND: i32 = 1541;
const SCRAPING: i32 = 1538;
const HUM: i32 = 1540;
const DOOR_OPENS: i32 = 1309;
const DOOR_CLOSES: i32 = 1310;
const STOP_VOICE: i32 = 19;

/// The voice commands the talk's, the altar's, the waking's and the vision's messages say their lines by.
const TALK_VOICES: [u16; 83] = [
    4312, 4327, 4333, 4239, 4203, 4323, 4235, 4242, 4314, 4289, 4276, 4258, 4257, 4295, 4326, 4271, 4266, 4275, 4222, 4225, 4297, 4265,
    4189, 4236, 4205, 4340, 4262, 4252, 4204, 4300, 4346, 4329, 4201, 4311, 4299, 4241, 4310, 4294, 4264, 4293, 4285, 4224, 4219, 4228,
    4322, 4318, 4325, 4321, 4302, 4328, 4350, 4200, 4292, 4283, 4345, 4305, 4291, 4216, 4339, 4338, 4344, 4307, 4183, 4287, 4306, 4208,
    4196, 4249, 4207, 4194, 4238, 4343, 4192, 4349, 4336, 4290, 4195, 4256, 4270, 4248, 4193, 4335, 4246,
];
const ALTAR_VOICES: [u16; 4] = [4195, 4256, 4270, 0];
const VISION_VOICES: [u16; 4] = [4248, 4193, 4335, 4246];
const WAKE_VOICES: [u16; 4] = [4440, 4439, 0, 0];

/// Where sounds play: the shop's door, the vision's hum.
const DOOR_PLACE: Vector = [745472, -4915, 241254];
const HUM_PLACE: Vector = [722124, -6144, 78561];

/// Where the track's wait goes on, once the file queue is empty.
const THEN_TALK_TRACK: u32 = 0;
const THEN_TALK_END: u32 = 1;
const THEN_ALTAR_TRACK: u32 = 2;
const THEN_ALTAR_END: u32 = 3;
const THEN_WAKE_TRACK: u32 = 4;
const THEN_VISION_11: u32 = 5;
const THEN_VISION_22: u32 = 6;

// ---- The place's state ------------------------------------------------------------------------------------------------

/// The place's own values from frame to frame.
#[derive(Clone, Debug)]
pub struct State {
    /// The cabinet's z and its scraping's loudness (4.12, 0 to 1.0).
    cabinet_z: i32,
    scrape_loudness: i32,
    /// Cybil follows the talk's track.
    cybil_on_track: bool,
    /// The vision: its hum playing, the light presets' blend (4.12, 0 to 100), the picture lit over itself.
    hum_on: bool,
    vision_blend: i32,
    picture_lit: bool,
    /// The vision's own spoken-line counter: Version 1 keeps one a scene here (its maps/map4_s01.rs:132-146) and the
    /// vision never sets its own back, so it starts at 0 with the place's file whatever the altar's line left.
    vision_line: u8,
    /// Which of the two boxes shows.
    box_shown: usize,
    /// The models.
    cabinet_model: usize,
    axe_model: usize,
    save_point_model: usize,
    wall_model: usize,
    box_models: [usize; 2],
}

impl Default for State {
    fn default() -> State {
        State {
            cabinet_z: 0x3_FAE7,
            scrape_loudness: 0,
            cybil_on_track: false,
            hum_on: false,
            vision_blend: 0,
            picture_lit: false,
            vision_line: 0,
            box_shown: 0,
            cabinet_model: 0,
            axe_model: 0,
            save_point_model: 0,
            wall_model: 0,
            box_models: [0; 2],
        }
    }
}

/// The place's name.
pub const NAME: &str = "map4_s01";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    light_value: Some(light_value),
    event: Some(event),
    waits_for_loads: Some(script::waits_for_loads),
    resume: Some(resume),
    characters: CHARACTERS,
    ..NONE
};

const CHARACTERS: &[(i32, chars::Update)] = &[(26, chars::Update::Cybil), (27, chars::Update::Cybil)];

fn start_map_state() -> MapState {
    MapState::Map4S01(Box::default())
}

/// The place's state (made at its start values if the place's file read has not made it).
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map4S01(_)) {
        w.maps = MapState::Map4S01(Box::default());
    }
    match &mut w.maps {
        MapState::Map4S01(state) => state,
        _ => unreachable!(),
    }
}

/// The value the light's transition reads: the vision's blend.
fn light_value(w: &World) -> i32 {
    match &w.maps {
        MapState::Map4S01(state) => state.vision_blend,
        _ => 0,
    }
}

// ---- Shared steps -----------------------------------------------------------------------------------------------------

fn fade(w: &mut World, command: u32, out: bool, kind: i32, speed: i32) {
    events::screen_fade(w, command, out, kind, speed, false);
}

/// The time on the track, as the event has it (-1: none).
fn time(w: &World) -> i32 {
    w.track.time
}

fn set_time(w: &mut World, at: i32) {
    w.track.time = at;
}

/// Harry and (while `cybil`) Cybil follow the track at the time set, the camera its targets.
fn follow_track(w: &mut World, cybil: bool) {
    let t = time(w);
    script::harry_on_track(w, t);
    if cybil {
        script::character_on_track(w, 0, CYBIL_NAME, t);
    }
    script::camera_on_track(w, t);
}

fn follow_light(w: &mut World) {
    let t = time(w);
    script::light_on_track(w, LIGHT, LIGHT_TARGET, t);
}

fn advance(w: &mut World, rate: f32, start: i32, end: i32, then_next: bool) {
    script::advance_track(w, q12(rate), q12(start as f32), q12(end as f32), true, then_next);
}

fn say(w: &mut World, s: &mut Services<'_>, message: i32, voices: &[u16]) {
    script::say_spoken(w, s, message, voices);
}

fn strength(w: &mut World, s: f32) {
    w.environment.attachment.strength = q12(s) as i16;
}

fn light_free(w: &mut World) {
    let light = &mut w.environment.attachment;
    light.bone = None;
    light.turn_bone = None;
}

fn hold_item(w: &mut World, hidden: bool) {
    w.items.held.hidden = hidden;
}

fn set_borders(w: &mut World) {
    w.events.borders.step = BORDERS_SHOWN;
    w.play.session_flags |= SESSION_CUTSCENE;
}

// ---- The event functions ----------------------------------------------------------------------------------------------

/// The place's event function `index` (its place in the file's list: 1 names none, 2 no event of the table calls).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => jammed_door(w, s),
        3 => cybil_comes_in(w, s),
        4 => find_altar(w, s),
        5 => vision(w, s),
        6 => push_cabinet(w, s),
        7 => wake_up_again(w, s),
        8 => take_item(w, s, AXE, 1, AXE_TAKEN, AXE_LINE),
        9 => inspect::show_message_over_picture(w, s, CLOCK_PICTURE, 0, 0, CLOCK_LINE),
        _ => {}
    }
}

/// A jammed door: its own sound at the event's point and "The door is jammed."
fn jammed_door(w: &mut World, s: &mut Services<'_>) {
    let at = doors::event_door(w);
    events::show_message_with_sound(w, s, DOOR_JAMMED, DOOR_JAMMED_SOUND, at);
}

/// The running event's wait for the file queue is over: the step it was in goes on from there.
pub fn resume(w: &mut World, s: &mut Services<'_>) -> bool {
    let Some(then) = script::resume_wait(w, s) else { return false };
    match then {
        THEN_TALK_TRACK => {
            talk_start(w, s);
            fade(w, FADE_AUTO, false, 0, 0);
            talk_tail(w, s);
        }
        THEN_TALK_END => talk_end_rest(w, s),
        THEN_ALTAR_TRACK => {
            altar_start(w, s);
            altar_tail(w);
        }
        THEN_ALTAR_END => altar_end_rest(w, s),
        THEN_WAKE_TRACK => {
            wake_start(w, s);
            wake_tail(w);
        }
        THEN_VISION_11 => {
            next_step(w);
            vision_tail(w, s);
        }
        THEN_VISION_22 => {
            next_step(w);
            events::wait(w, q12(0.3), false);
            vision_tail(w, s);
        }
        _ => {}
    }
    true
}

// ---- Pushing the cabinet ----------------------------------------------------------------------------------------------

/// Pushing the cabinet: Harry stops, "Do you want to push the cabinet?"; yes: the screen fades out and after 1.5 s the
/// camera is by it, the scraping starts, Harry pushes (state 105), his hands empty but the handgun held, Cybil's model
/// loading, the cabinet pushed; north 0.22 m a second to z 63.6814 m, the scraping loudening at 2.0 a second to full, then
/// fading as the screen fades over 3 s. At the end, pushed: the scraping stopped and play goes on with Harry still frozen,
/// the screen faded in at once; else (no) Harry free.
pub fn push_cabinet(w: &mut World, s: &mut Services<'_>) {
    let at_step = step(w);
    match at_step {
        0 | 1 => {
            if at_step == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::show_message(w, s, true, CABINET_TRACE, 3, -1, 0, false),
        3 | 4 => {
            if at_step == 3 {
                fade(w, FADE_START, true, 2, 0);
                next_step(w);
            }
            events::wait(w, q12(1.5), false);
        }
        5 | 6 => {
            if at_step == 5 {
                events::move_camera(w, None, q12(179.35), q12(-1.5), q12(61.0098), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(176.98), q12(-0.49), q12(64.07), 0, 0, 0, 0, true);
                requests::request(w, s, SCRAPING);
                animate(w, Walker::Harry, 105);
                w.harry.position[0] = q12(178.3);
                w.harry.position[2] = q12(61.9);
                w.harry.rotation[1] = 0;
                hold_item(w, true);
                harry::empty_hand(w);
                items::held::hold(&mut w.items, HANDGUN);
                chars::free_models(w, s);
                chars::load_model(w, s, CYBIL);
                set_flag(w, CABINET_PUSHED);
                next_step(w);
            }
            let moved = maths::mul_fixed(w.clock.delta_time, q12(0.22));
            w.harry.position[2] = w.harry.position[2].wrapping_add(moved);
            let dt = w.clock.delta_time;
            let z = {
                let state = st(w);
                state.cabinet_z = state.cabinet_z.wrapping_add(moved);
                state.scrape_loudness += maths::mul_fixed(dt, q12(2.0));
                state.scrape_loudness = state.scrape_loudness.min(q12(1.0));
                state.cabinet_z
            };
            if z > q12(63.6814) {
                let past = z.wrapping_sub(q12(63.6814));
                w.harry.position[2] = w.harry.position[2].wrapping_sub(past);
                st(w).cabinet_z = z.wrapping_sub(past);
                next_step(w);
            }
            scrape(w, s);
        }
        7 => {
            let dt = w.clock.delta_time;
            {
                let state = st(w);
                state.scrape_loudness -= maths::mul_fixed(dt, q12(2.0));
                state.scrape_loudness = state.scrape_loudness.max(0);
            }
            fade(w, FADE_AUTO, true, 0, q12(3.0));
            scrape(w, s);
        }
        _ => {
            if flag(w, CABINET_PUSHED) {
                requests::stop(w, s, SCRAPING);
                crate::set_play_state(w, PlayState::Gameplay);
                fade(w, FADE_START, false, 2, 0);
                return;
            }
            back_to_play(w, s, 0);
        }
    }
}

fn scrape(w: &mut World, s: &mut Services<'_>) {
    let (z, loudness) = {
        let state = st(w);
        (state.cabinet_z, state.scrape_loudness)
    };
    requests::update_with_falloff(w, s, SCRAPING, [0xB_244A, -1585, z], loudness >> 5, q12(12.0), 0);
}

// ---- Cybil comes in ---------------------------------------------------------------------------------------------------

fn talk_start(w: &mut World, s: &mut Services<'_>) {
    script::take_track(w, s);
    set_time(w, 0);
    animate(w, Walker::Harry, 51);
    set_borders(w);
    w.environment.flare_off = true;
    light_free(w);
    strength(w, 1.0);
    next_step(w);
}

fn talk_tail(w: &mut World, _s: &mut Services<'_>) {
    let t = time(w);
    if t >= 0 {
        let cybil = st(w).cybil_on_track;
        follow_track(w, cybil);
        follow_light(w);
    }
}

fn talk_end_rest(w: &mut World, s: &mut Services<'_>) {
    hold_item(w, false);
    requests::request(w, s, STOP_VOICE);
    set_flag(w, TALK_OVER);
    w.environment.flare_off = false;
    w.environment.attachment = Attachment::on_chest();
    strength(w, 1.0);
    script::clear_flag(w, WALL_SHOWN);
    w.events.borders.step = events::BORDERS_GONE;
    talk_tail(w, s);
}

/// Cybil comes in, and their talk: see Version 2's `cybil_comes_in` (its steps kept one for one).
pub fn cybil_comes_in(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 3 && step(w) < 41 && script::skip_pressed(w) {
        script::set_step(w, 43);
    }
    let cybil = Walker::Character(0);
    let at_step = step(w);
    match at_step {
        0 | 1 => {
            if at_step == 0 {
                w.track.voice_line = 0;
                st(w).cybil_on_track = false;
                script::read_track(w, s, TALK_TRACK);
                if !script::begin_wait(w, s, THEN_TALK_TRACK) {
                    return;
                }
                talk_start(w, s);
            }
            fade(w, FADE_AUTO, false, 0, 0);
        }
        2 | 3 => {
            if at_step == 2 {
                chars::finish_loads(w, s);
                next_step(w);
            }
            say(w, s, 15, &TALK_VOICES);
        }
        4 | 5 => {
            if at_step == 4 {
                requests::play_at(w, s, DOOR_OPENS, DOOR_PLACE, 128, 0);
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        6 | 7 => {
            if at_step == 6 {
                animate(w, Walker::Harry, 118);
                requests::play_at(w, s, DOOR_CLOSES, DOOR_PLACE, 128, 0);
                next_step(w);
            }
            events::wait(w, q12(1.0), false);
        }
        8 | 9 => {
            if at_step == 8 {
                chars::spawn(w, CYBIL, 0, q12(183.0), q12(61.0), 0, 3);
                st(w).cybil_on_track = true;
                animate(w, cybil, 5);
                hold_item(w, false);
                next_step(w);
            }
            events::animate(w, AnimCommand::AwaitEnd, Walker::Harry, 0, false);
            advance(w, 10.0, 0, 28, false);
        }
        10 => {
            say(w, s, 16, &TALK_VOICES);
            advance(w, 10.0, 0, 28, false);
        }
        11 => events::play_to_end(w, Walker::Harry, 119),
        12 | 13 => {
            if at_step == 12 {
                animate(w, Walker::Harry, 51);
                animate(w, cybil, 1);
                hold_item(w, true);
                set_flag(w, CYBIL_MET);
                next_step(w);
            }
            say(w, s, 18, &TALK_VOICES);
            advance(w, 16.0, 29, 56, true);
        }
        14 | 15 => {
            if at_step == 14 {
                animate(w, cybil, 5);
                set_time(w, q12(57.0));
                strength(w, 0.7);
                next_step(w);
            }
            say(w, s, 18, &TALK_VOICES);
        }
        16 => say(w, s, 21, &TALK_VOICES),
        17 => say(w, s, 27, &TALK_VOICES),
        18 => {
            set_time(w, q12(58.0));
            strength(w, 1.0);
            say(w, s, 33, &TALK_VOICES);
        }
        19 => say(w, s, 38, &TALK_VOICES),
        20 | 24 => events::wait(w, q12(1.5), false),
        21 => say(w, s, 41, &TALK_VOICES),
        22 => {
            set_time(w, q12(59.0));
            strength(w, 0.7);
            say(w, s, 47, &TALK_VOICES);
        }
        23 => say(w, s, 50, &TALK_VOICES),
        25 | 26 => {
            if at_step == 25 {
                animate(w, Walker::Harry, 72);
                animate(w, cybil, 1);
                next_step(w);
            }
            advance(w, 10.0, 59, 64, true);
        }
        27 => {
            advance(w, 16.0, 65, 83, true);
            strength(w, 1.0);
        }
        28 | 29 => {
            if at_step == 28 {
                events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
                animate(w, Walker::Harry, 51);
                animate(w, cybil, 5);
                set_time(w, q12(87.0));
                strength(w, 0.5);
                next_step(w);
            }
            say(w, s, 61, &TALK_VOICES);
        }
        30 | 31 => {
            if at_step == 30 {
                animate(w, Walker::Harry, 140);
                strength(w, 1.0);
                next_step(w);
            }
            set_time(w, q12(88.0));
            say(w, s, 73, &TALK_VOICES);
        }
        32 => events::wait(w, q12(0.8), false),
        33 => {
            say(w, s, 74, &TALK_VOICES);
            advance(w, 10.0, 88, 121, false);
        }
        34 => advance(w, 10.0, 88, 121, true),
        35 | 36 => {
            if at_step == 35 {
                set_time(w, q12(122.0));
                st(w).box_shown = 1;
                strength(w, 1.2);
                animate(w, Walker::Harry, 51);
                next_step(w);
            }
            say(w, s, 76, &TALK_VOICES);
        }
        37 => say(w, s, 86, &TALK_VOICES),
        38 | 39 => {
            if at_step == 38 {
                animate(w, Walker::Harry, 130);
                st(w).box_shown = 0;
                strength(w, 1.0);
                next_step(w);
            }
            say(w, s, 90, &TALK_VOICES);
            advance(w, 10.0, 123, 139, false);
        }
        40 => {
            events::play_to_end(w, Walker::Harry, 120);
            strength(w, 1.4);
            set_flag(w, WALL_SHOWN);
            advance(w, 10.0, 140, 165, false);
        }
        41 | 42 => {
            if at_step == 41 {
                harry::restore_weapon(w);
                items::held::hold_last_weapon(&mut w.items);
                harry::empty_hand(w);
                next_step(w);
            }
            fade(w, FADE_AUTO, true, 0, 0);
            if step(w) != 42 {
                harry::restore_weapon(w);
                crate::end_play_steps(w);
            }
        }
        43 => fade(w, FADE_AUTO, true, 0, 0),
        _ => {
            if at_step == 44 {
                harry::restore_weapon(w);
                items::held::hold_last_weapon(&mut w.items);
                next_step(w);
            }
            back_to_play(w, s, 0);
            set_time(w, -1);
            st(w).box_shown = 0;
            chars::despawn(w, 0);
            if !script::begin_wait(w, s, THEN_TALK_END) {
                return;
            }
            talk_end_rest(w, s);
            return;
        }
    }
    talk_tail(w, s);
}

// ---- The altar --------------------------------------------------------------------------------------------------------

fn altar_start(w: &mut World, s: &mut Services<'_>) {
    script::take_track(w, s);
    set_borders(w);
    crate::fade::fade_in_default_speed(w);
    w.track.voice_line = 0;
    set_time(w, 0);
    set_borders(w);
    animate(w, Walker::Harry, 121);
    w.environment.flashlight_on(&mut w.save.item_toggles);
    harry::empty_hand(w);
    hold_item(w, true);
    next_step(w);
    set_borders(w);
}

fn altar_tail(w: &mut World) {
    if time(w) >= 0 {
        follow_track(w, false);
    }
}

fn altar_end_rest(w: &mut World, s: &mut Services<'_>) {
    fade(w, FADE_START, false, 0, 0);
    fade(w, FADE_START, false, 2, 0);
    requests::request(w, s, STOP_VOICE);
    harry::restore_weapon(w);
    hold_item(w, false);
}

/// The altar found: see Version 2's `find_altar`.
pub fn find_altar(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 3 && step(w) < 10 && script::skip_pressed(w) {
        script::set_step(w, 10);
    }
    let at_step = step(w);
    match at_step {
        0 => {
            harry::freeze(w, s);
            script::read_track(w, s, ALTAR_TRACK);
            if !script::begin_wait(w, s, THEN_ALTAR_TRACK) {
                return;
            }
            altar_start(w, s);
        }
        1..=3 => {
            if at_step == 1 {
                fade(w, FADE_START, false, 0, 0);
                next_step(w);
            }
            if at_step <= 2 {
                next_step(w);
            }
            advance(w, 10.0, 0, 34, true);
        }
        4 => {
            events::play_to_end(w, Walker::Harry, 116);
            advance(w, 10.0, 35, 71, false);
        }
        5 | 6 => {
            if at_step == 5 {
                animate(w, Walker::Harry, 53);
                next_step(w);
            }
            advance(w, 15.0, 72, 93, true);
        }
        7 => next_step(w),
        8 | 9 => {
            if at_step == 8 {
                animate(w, Walker::Harry, 51);
                set_time(w, q12(95.0));
                next_step(w);
            }
            say(w, s, ALTAR_LINE, &ALTAR_VOICES);
        }
        10 => {
            fade(w, FADE_AUTO, true, 0, 0);
            if step(w) != 10 {
                set_time(w, q12(95.0));
            }
        }
        _ => {
            set_time(w, -1);
            back_to_play(w, s, 0);
            set_flag(w, ALTAR_FOUND);
            script::back_to_auto(w, true);
            if !script::begin_wait(w, s, THEN_ALTAR_END) {
                return;
            }
            altar_end_rest(w, s);
        }
    }
    altar_tail(w);
}

// ---- The vision -------------------------------------------------------------------------------------------------------

/// The light from above set up (state 3, at (176.3, 19.18) m) and started.
fn light_from_above(w: &mut World) {
    let fire = &mut w.effects.map_fx.fire;
    fire.name = crate::effects::fire::SHOP;
    fire.mode = 3;
    fire.flags = 1 << 4 | 1;
    fire.slots = 0xFA;
    fire.top = -0x2333;
    fire.bottom = -0x1333;
    fire.radius = 0x400;
    fire.rise = -0x800;
    fire.spread = 0x40;
    fire.narrow_height = 0x80;
    fire.narrow_share = 0xFF;
    fire.swirl_radius = 0x80;
    fire.middle_x = 0xB_04B0;
    fire.middle_z = 0x1_32CE;
    fire.flake_size = 0x14;
    fire.swirl_speed = 0x1000;
    fire.growth = 8;
    crate::effects::fire::start(w);
}

fn clear_effects(w: &mut World) {
    for slot in &mut w.effects.slots.list {
        *slot = Slot::Free;
    }
}

fn vision_blend_up(w: &mut World) {
    let dt = w.clock.delta_time;
    let state = st(w);
    state.vision_blend = state.vision_blend.wrapping_add(maths::mul_fixed(dt, q12(12.0)));
}

/// A line of the vision, said by the vision's own counter.
fn say_vision(w: &mut World, s: &mut Services<'_>, message: i32) {
    let line = st(w).vision_line;
    let after = events::show_spoken_message(w, s, message, &VISION_VOICES, line);
    st(w).vision_line = after;
}

fn vision_tail(w: &mut World, s: &mut Services<'_>) {
    if st(w).hum_on {
        let loudness = 128 - maths::mul_fixed(w.effects.map_fx.fire.strength as i32, 128);
        requests::update_with_falloff(w, s, HUM, HUM_PLACE, loudness, q12(16.0), 0);
    }
    let t = time(w);
    if t >= 0 {
        follow_track(w, step(w) >= 10);
        if step(w) >= 21 {
            follow_light(w);
        }
    }
    if st(w).picture_lit {
        shine::light_picture(w);
    }
}

/// The vision: see Version 2's `vision`. The strength its step rises and falls (a value written only) is left out.
pub fn vision(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 2 && step(w) < 29 && script::skip_pressed(w) {
        script::set_step(w, 30);
    }
    let cybil = Walker::Character(0);
    let at_step = step(w);
    match at_step {
        0..=2 => {
            if at_step == 0 {
                harry::freeze(w, s);
                st(w).picture_lit = false;
                w.events.borders.step = BORDERS_SHOWN;
                w.play.session_flags |= SESSION_CUTSCENE;
                set_time(w, q12(96.0));
                light_from_above(w);
                light_free(w);
                script::place_light(w, [0xB_04B0, q12(-2.0), 0x1_32CE + q12(1.5)], deg(-90.0), 0);
                w.environment.change_presets(&w.data.tables3d.light, 11, 11, Some(Transition { from: 0, to: q12(100.0) }));
                w.environment.flare_off = true;
                st(w).vision_blend = 0;
                strength(w, 2.5);
                w.harry.position[0] = q12(180.0);
                w.harry.position[2] = q12(60.0);
                map::choose_chunks(w, s);
                requests::request(w, s, HUM);
                st(w).hum_on = true;
                set_flag(w, VISION_BEGUN);
                hold_item(w, true);
                harry::empty_hand(w);
                next_step(w);
            }
            if at_step <= 1 {
                animate(w, Walker::Harry, 142);
                st(w).picture_lit = true;
                next_step(w);
            }
            vision_blend_up(w);
            say_vision(w, s, 95);
            advance(w, 5.0, 96, 115, false);
        }
        3 => {
            advance(w, 5.0, 96, 115, true);
            vision_blend_up(w);
        }
        4..=7 => {
            if at_step == 4 {
                next_step(w);
            }
            if at_step <= 5 {
                next_step(w);
            }
            if at_step <= 6 {
                animate(w, Walker::Harry, 51);
                next_step(w);
            }
            set_time(w, q12(139.0));
            vision_blend_up(w);
            if st(w).vision_blend >= q12(100.0) {
                next_step(w);
            }
        }
        8 => fade(w, FADE_AUTO, true, 0, q12(0.5)),
        9 => {
            st(w).picture_lit = false;
            clear_effects(w);
            st(w).hum_on = false;
            requests::stop(w, s, HUM);
            set_time(w, q12(140.0));
            environment::set_presets(w, 7, 4);
            light_free(w);
            strength(w, 1.0);
            script::place_light(w, [q12(178.8), 0, q12(62.8)], deg(30.0), deg(-90.0));
            next_step(w);
        }
        10 => {
            chars::spawn(w, CYBIL, 0, q12(183.0), q12(61.0), 0, 3);
            w.harry.anim.visible = false;
            next_step(w);
        }
        11 => {
            animate(w, cybil, 18);
            fade(w, FADE_START, false, 0, 0);
            if !script::begin_wait(w, s, THEN_VISION_11) {
                return;
            }
            next_step(w);
        }
        12 => {
            events::animate(w, AnimCommand::Lock, cybil, 0, false);
            events::wait(w, q12(1.0), false);
        }
        13 | 14 => {
            if at_step == 13 {
                events::animate(w, AnimCommand::Unlock, cybil, 0, false);
                next_step(w);
            }
            say_vision(w, s, 97);
            advance(w, 10.0, 140, 200, false);
        }
        15 => advance(w, 10.0, 140, 200, true),
        16 | 17 => {
            if at_step == 16 {
                animate(w, cybil, 19);
                next_step(w);
            }
            say_vision(w, s, 98);
            advance(w, 2.0, 201, 216, false);
        }
        18 => advance(w, 2.0, 201, 216, true),
        19 => events::animate(w, AnimCommand::AwaitEnd, cybil, 0, false),
        20 | 30 => fade(w, FADE_AUTO, true, 0, 0),
        21 => {
            animate(w, cybil, 20);
            script::place_light(w, [q12(175.9), q12(-1.0), q12(22.8)], 0, deg(60.0));
            strength(w, 1.0);
            set_time(w, q12(217.0));
            next_step(w);
        }
        22 | 23 => {
            if at_step == 22 {
                events::animate(w, AnimCommand::Lock, cybil, 0, false);
                fade(w, FADE_START, false, 0, 0);
                if !script::begin_wait(w, s, THEN_VISION_22) {
                    return;
                }
                next_step(w);
            }
            events::wait(w, q12(0.3), false);
        }
        24 | 25 => {
            if at_step == 24 {
                events::animate(w, AnimCommand::Unlock, cybil, 0, false);
                next_step(w);
            }
            say_vision(w, s, 99);
            advance(w, 8.0, 217, 259, false);
        }
        26 => advance(w, 8.0, 217, 259, true),
        27 => events::wait(w, q12(1.4), false),
        28 => fade(w, FADE_AUTO, true, 0, q12(0.5)),
        29 => script::set_step(w, -1),
        _ => {
            back_to_play(w, s, 0);
            st(w).picture_lit = false;
            clear_effects(w);
            fade(w, FADE_START, false, 2, 0);
            set_time(w, -1);
            requests::request(w, s, STOP_VOICE);
            fade(w, FADE_START, false, 0, 0);
            set_flag(w, VISION_OVER);
            w.harry.anim.visible = true;
            strength(w, 1.0);
            hold_item(w, false);
            harry::restore_weapon(w);
        }
    }
    vision_tail(w, s);
}

// ---- Waking up again --------------------------------------------------------------------------------------------------

fn wake_start(w: &mut World, s: &mut Services<'_>) {
    script::take_track(w, s);
    set_time(w, 0);
    w.track.voice_line = 0;
    animate(w, Walker::Harry, 124);
    events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
    w.environment.flare_off = true;
    light_free(w);
    script::place_light(w, [q12(19.6), q12(2.0), q12(62.0)], deg(90.0), 0);
    strength(w, 1.0);
    environment::set_presets(w, 14, 14);
    hold_item(w, true);
    harry::empty_hand(w);
    next_step(w);
    fade(w, FADE_AUTO, false, 0, q12(0.5));
}

fn wake_tail(w: &mut World) {
    if time(w) >= 0 {
        follow_track(w, false);
    }
}

/// Waking up again, elsewhere: see Version 2's `wake_up_again`.
pub fn wake_up_again(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 2 && step(w) < 13 && script::skip_pressed(w) {
        requests::request(w, s, STOP_VOICE);
        w.states.play_steps[0] = 14;
    }
    let at_step = step(w);
    match at_step {
        0 | 1 => {
            if at_step == 0 {
                harry::freeze(w, s);
                w.events.borders.step = BORDERS_SHOWN;
                crate::fade::fade_in_default_speed(w);
                w.play.session_flags |= SESSION_CUTSCENE;
                script::read_track(w, s, WAKE_TRACK);
                if !script::begin_wait(w, s, THEN_WAKE_TRACK) {
                    return;
                }
                wake_start(w, s);
            } else {
                fade(w, FADE_AUTO, false, 0, q12(0.5));
            }
        }
        2 => {
            events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
            say(w, s, 102, &WAKE_VOICES);
            advance(w, 10.0, 0, 106, false);
        }
        3 => {
            events::wait(w, q12(1.5), false);
            advance(w, 10.0, 0, 106, false);
        }
        4 => {
            say(w, s, 103, &WAKE_VOICES);
            advance(w, 10.0, 0, 106, false);
        }
        5 => advance(w, 10.0, 0, 106, true),
        6 | 7 => {
            if at_step == 6 {
                animate(w, Walker::Harry, 153);
                next_step(w);
            }
            advance(w, 10.0, 107, 128, true);
        }
        8..=12 => {
            match at_step {
                8 => script::say(w, s, 104),
                9 => events::wait(w, q12(1.5), false),
                10 => script::say(w, s, 108),
                11 => events::wait(w, q12(0.6), false),
                _ => fade(w, FADE_AUTO, true, 0, q12(1.0)),
            }
            advance(w, 3.8, 129, 228, false);
        }
        13 => crate::end_play_steps(w),
        14 => fade(w, FADE_AUTO, true, 0, 0),
        _ => {
            back_to_play(w, s, 1);
            set_flag(w, WOKEN_AGAIN);
            script::back_to_auto(w, true);
            fade(w, FADE_START, false, 2, 0);
            fade(w, FADE_START, false, 0, 0);
            environment::set_presets(w, 7, 4);
            w.environment.flare_off = false;
            w.environment.attachment = Attachment::on_chest();
            strength(w, 1.0);
            w.environment.flashlight_on(&mut w.save.item_toggles);
            set_time(w, -1);
            hold_item(w, false);
            harry::restore_weapon(w);
        }
    }
    wake_tail(w);
}

// ---- World objects ----------------------------------------------------------------------------------------------------

/// The map's objects: the cabinet, 0.935 m further south until it is pushed; the axe; the save point's model; the wall;
/// the two boxes, the first shown.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let cabinet_model = map::set_model_name(w, "MOV1_HID");
    let axe_model = map::set_model_name(w, "MOV1_HID");
    let save_point_model = map::set_model_name(w, "PAD_NEAR");
    let wall_model = map::set_model_name(w, "WALLX_HI");
    let box_models = [map::set_model_name(w, "CUBE90_H"), map::set_model_name(w, "CUBE9_HI")];
    let pushed = flag(w, CABINET_PUSHED);
    let state = st(w);
    state.cabinet_z = if pushed { 0x3_FAE7 } else { 0x3_EBF2 };
    state.cabinet_model = cabinet_model;
    state.axe_model = axe_model;
    state.save_point_model = save_point_model;
    state.wall_model = wall_model;
    state.box_models = box_models;
    state.box_shown = 0;
}

const NO_TURN: [i16; 3] = [0, 0, 0];
const CABINET_XY: [i32; 2] = [0xB_244A, -1585];
const AXE_AT: Vector = [0xA_ECF5, -5815, 0x1_5559];
const SAVE_POINT_AT: [(Vector, [i16; 3]); 2] = [([0xB_7622, -5190, 0x3_CF37], [0, 0x2EF, 0]), ([0x1_7666, -3727, 0x3_CCCC], [0, 0x404, 0])];
const WALL_AT: Vector = [0xB_5385, 0, 0x3_D339];
const BOX_AT: Vector = [0xB_4909, -2056, 0x3_FE2A];

/// Each frame, by the 40 m chunk Harry is in (see Version 2's `update_world_objects`).
pub fn update_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    let shop = crate::maps::harry_in_chunk(x, 5) && crate::maps::harry_in_chunk(z, 2);
    if shop {
        if flag(w, CABINET_PUSHED) {
            w.map.physics.clear_flag_bits(0xFFFF);
        } else {
            w.map.physics.set_flag_bits(crate::physics::FLAG_OBJECTS);
        }
        let state = st(w);
        let (model, cabinet_at) = (state.cabinet_model, [CABINET_XY[0], CABINET_XY[1], state.cabinet_z]);
        let save_point = state.save_point_model;
        let wall = state.wall_model;
        let shown = state.box_models[state.box_shown];
        map::add_object(w, model, cabinet_at, NO_TURN);
        map::add_object(w, save_point, SAVE_POINT_AT[0].0, SAVE_POINT_AT[0].1);
        if flag(w, WALL_SHOWN) {
            map::add_object(w, wall, WALL_AT, NO_TURN);
        }
        map::add_object(w, shown, BOX_AT, NO_TURN);
    } else {
        w.map.physics.clear_flag_bits(0xFFFF);
    }
    if crate::maps::harry_in_chunk(x, 5) && objects::in_chunk(z, 0, 0, -1, 1) && !flag(w, AXE_TAKEN) {
        let axe = st(w).axe_model;
        map::add_object(w, axe, AXE_AT, NO_TURN);
    }
    if objects::in_chunk(x, 0, 0, -1, 1) && crate::maps::harry_in_chunk(z, 2) {
        let save_point = st(w).save_point_model;
        map::add_object(w, save_point, SAVE_POINT_AT[1].0, SAVE_POINT_AT[1].1);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::records::maps::Map;

    fn shop_world() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w
    }

    /// Unlisted event functions do nothing; the door's message is the place's own.
    #[test]
    fn empty_events() {
        with_services(Path::new("/nonexistent"), |s| {
            for index in [1, 2, 10] {
                let mut w = shop_world();
                event(&mut w, s, index);
                assert!(!w.harry.control_disabled);
            }
        });
    }

    /// The cabinet starts south of its pushed place until the push; the place's own state follows the flag.
    #[test]
    fn cabinet_starts_south() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = shop_world();
            init_world_objects(&mut w, s);
            assert_eq!(st(&mut w).cabinet_z, 0x3_EBF2);
            // The cabinet and the axe, both named MOV1_HID, each keep a model of their own (found in their own rooms).
            let state = st(&mut w);
            assert_ne!(state.cabinet_model, state.axe_model);
            set_flag(&mut w, CABINET_PUSHED);
            init_world_objects(&mut w, s);
            assert_eq!(st(&mut w).cabinet_z, 0x3_FAE7);
        });
    }
}
