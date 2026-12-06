// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map map6_s01's own code: the resort area's bar, where Harry meets Cybil again and Dahlia comes.
//!
//! The meeting: Cybil and Harry talk along the scene's track, Dahlia comes in to tell of the demon and the Flauros and
//! leaves, Cybil goes to the amusement park and Harry to the lighthouse. Later Harry is back and Cybil is not. The light
//! in the sky: a hum swells as five lights hover over the street, he looks up at them and they fly apart; he gets the
//! Channeling Stone. Then the place's objects: the save notepad, the bar's front (hidden while the camera is close by
//! during the meeting) and three pick-ups.
//!
//! Facts: Version 2's maps/map6_s01.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the voice commands, the sound places). The bar's
//! song and layers are `maps::music`'s `boat`.

use engine::Services;

use crate::chars::{self, Update};
use crate::effects::shine;
use crate::environment::{self, Attachment};
use crate::events::{self, AnimCommand, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_CUTSCENE_BORDERS, FADE_SCREEN_BORDERS, FADE_START, ItemCommand, Walker};
use crate::maps::doors;
use crate::maps::objects::{self, LyingPickup};
use crate::maps::pickups::{self, Pickup};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::script::{self, deg, q12, set_flag, step};
use crate::maps::MapState;
use crate::maths::{self, Vector};
use crate::play::SESSION_CUTSCENE;
use crate::sound::requests;
use crate::{World, harry, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The meeting over; Harry back and Cybil not; Dahlia came; the light in the sky seen. The map marks: the lighthouse's
/// circle, the arrow to the amusement park. The pick-ups taken.
const MEETING_OVER: i32 = 424;
const CYBIL_NOT_BACK: i32 = 426;
const DAHLIA_CAME: i32 = 427;
const LIGHT_SEEN: i32 = 459;
const LIGHTHOUSE_MARK: i32 = 1024;
const PARK_ARROW: i32 = 1026;
const SHELLS_TAKEN: i32 = 722;
const BULLETS_TAKEN: i32 = 723;
const DRINK_TAKEN: i32 = 724;

// ---- The code's own values, read from the map's file ----------------------------------------------------------------

/// The meeting's voice commands, Harry back's and the light's.
const MEETING_VOICES: [u16; 69] = [
    4558, 4554, 4543, 4546, 4533, 4563, 4509, 4487, 4553, 4521, 4528, 4486, 4539, 4491, 4503, 4538, 4499, 4514, 4483, 4511, 4496, 4482, 4476, 4506,
    4532, 4520, 4535, 4517, 4557, 4502, 4512, 4561, 4510, 4534, 4537, 4473, 4536, 4513, 4480, 4475, 4501, 4484, 4516, 4474, 4498, 4478, 4472, 4500,
    4493, 4495, 4477, 4489, 4519, 4505, 4542, 4525, 4492, 4488, 4552, 4523, 4479, 4530, 4541, 4518, 4522, 4551, 4545, 4508, 4549,
];
const BACK_VOICES: [u16; 3] = [4527, 4490, 4531];
const LIGHT_VOICES: [u16; 1] = [4471];

/// The tracks: the meeting's and the light's; the names on them.
const MEETING_TRACK: &str = "cutscenes/SIP";
const LIGHT_TRACK: &str = "cutscenes/UFO4";
const SIBYL: &[u8] = b"SIBYL";
const DARIA: &[u8] = b"DARIA";
const LIGHT: &[u8] = b"LIGHT";
const L_INT: &[u8] = b"L_INT";

/// Characters.
const CYBIL: i32 = 26;
const DAHLIA: i32 = 30;
const CYBIL_PLACE: usize = 0;
const DAHLIA_PLACE: usize = 1;

/// Sounds and places: the door opening and shutting, Cybil leaving, the hum; the sound command that ends a cutscene's
/// sounds; half loudness; the bar's door, where Cybil leaves.
const DOOR_OPENS: i32 = 1604;
const DOOR_SHUTS: i32 = 1605;
const CYBIL_LEAVES: i32 = 1609;
const CYBIL_GONE: i32 = 1610;
const HUM: i32 = 1467;
const CUTSCENE_SOUNDS_END: i32 = 19;
const HALF_LOUD: i32 = 128;
const DOOR_AT: Vector = [-87244, -4915, 240435];
const BACK_DOOR_AT: Vector = [-81715, -4915, 248627];

/// The five lights in the sky: each one's distance from the middle and its speed apart; where Harry's head looks.
const LIGHT_COUNT: usize = 5;
const LIGHT_SPREADS: [(i16, i16); 5] = [(-2457, -4915), (-2293, -4259), (-2785, -3850), (-1802, -6635), (-2129, -4628)];
const LOOK_PLACE: Vector = [-95723, -5120, 78970];
const HEAD: usize = 2;

/// The Channeling Stone.
const CHANNELING_STONE: u8 = 88;

/// The place's objects: the save notepad, the bar's front's seven pieces (names and places), the common pick-ups' models.
const SAVE_POINT: &str = "PAD_NEAR";
const NOTEPAD_AT: Vector = [q12(-19.237060546875), q12(-0.90576171875), q12(60.533)];
const NOTEPAD_TURN: i16 = deg(78.93);
const FRONT: [(&str, Vector); 7] = [
    ("DOOR2_HI", [q12(-21.38), q12(-0.95), q12(58.7)]),
    ("BRI3_HID", [q12(-21.29), q12(-1.434814453125), q12(60.31)]),
    ("BAR1_HID", [q12(-21.31), q12(-1.71), q12(59.87)]),
    ("WID1_HID", [q12(-21.38), q12(-0.95), q12(57.8)]),
    ("WID2_HID", [q12(-21.38), q12(-0.95), q12(60.05)]),
    ("GLAS2_HI", [q12(-21.4), q12(-1.4208984375), q12(58.77)]),
    ("RIGHT_HI", [q12(-19.6), q12(-0.825), q12(59.4)]),
];
const FRONT_TURN: i16 = deg(180.0);
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];
const IN_BAR_X: (i32, i32, i32, i32) = (1, -1, 0, 0);
const IN_BAR_Z: (i32, i32, i32, i32) = (1, 2, -1, 2);
/// The pick-ups lying about in the bar.
const GROUND_PICKUPS: [LyingPickup; 3] = [
    LyingPickup { x: IN_BAR_X, z: IN_BAR_Z, taken: SHELLS_TAKEN, model: 4, at: [-76185, -3686, 233553], turn: [0, 318, 0] },
    LyingPickup { x: IN_BAR_X, z: IN_BAR_Z, taken: BULLETS_TAKEN, model: 3, at: [-74956, -2129, 240926], turn: [0, 625, 0] },
    LyingPickup { x: IN_BAR_X, z: IN_BAR_Z, taken: DRINK_TAKEN, model: 1, at: [-79872, -3686, 233963], turn: [0, 113, 0] },
];

/// The pick-ups by map point (13-15).
const PICKUPS: [Pickup; 3] = [
    Pickup { point: 13, kind: CommonPickup::RifleShells, flag: SHELLS_TAKEN },
    Pickup { point: 14, kind: CommonPickup::HandgunBullets, flag: BULLETS_TAKEN },
    Pickup { point: 15, kind: CommonPickup::HealthDrink, flag: DRINK_TAKEN },
];

/// The characters on this place: Cybil (26, 27) and Dahlia (30, 31).
const CHARACTERS: &[(i32, Update)] = &[(26, Update::Cybil), (27, Update::Cybil), (30, Update::Dahlia), (31, Update::Dahlia)];

// ---- The place's state ----------------------------------------------------------------------------------------------

/// What an event's step does once its wait for the file queue is over.
const MEETING_LOADED: u32 = 0;
const DAHLIA_LOADED: u32 = 1;

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// Cybil and Dahlia follow their tracks; the bar's front hidden.
    pub cybil_on_track: bool,
    pub dahlia_on_track: bool,
    pub front_hidden: bool,
    /// The hum's loudness (4096ths, up to 0.9961) and time; the five lights.
    pub hum_level: i16,
    pub hum_time: i32,
    pub lights: [Vector; LIGHT_COUNT],
    /// The voice line of Harry back's messages.
    pub back_voice_line: u8,
    pub notepad_model: usize,
    pub front_models: [usize; 7],
    pub common_models: [usize; 6],
}

/// The place's name.
pub const NAME: &str = "map6_s01";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    event: Some(event),
    waits_for_loads: Some(script::waits_for_loads),
    resume: Some(resume),
    characters: CHARACTERS,
    ..NONE
};

fn start_map_state() -> MapState {
    MapState::Map6S01(Box::default())
}

fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map6S01(_)) {
        w.maps = MapState::Map6S01(Box::default());
    }
    match &mut w.maps {
        MapState::Map6S01(state) => state,
        _ => unreachable!(),
    }
}

/// The place's event function `index`.
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => pickups::take_pickup(w, s, &PICKUPS),
        3 => meet_cybil_and_dahlia(w, s),
        4 => cybil_not_back(w, s),
        5 => light_in_the_sky(w, s),
        _ => {}
    }
}

/// The tick resumed in an event's wait for the file queue.
fn resume(w: &mut World, s: &mut Services<'_>) -> bool {
    let Some(then) = script::resume_wait(w, s) else { return false };
    match then {
        MEETING_LOADED => {
            meeting_loaded(w, s);
            script::fade(w, FADE_AUTO, false, FADE_BLACK);
            follow_meeting_track(w);
        }
        DAHLIA_LOADED => {
            script::next_step(w);
            script::say_spoken(w, s, 46, &MEETING_VOICES);
            follow_meeting_track(w);
        }
        _ => {}
    }
    true
}

fn act(w: &mut World, who: Walker, state: i32) {
    events::animate(w, AnimCommand::SetState, who, state, false);
}

const HARRY_W: Walker = Walker::Harry;
const CYBIL_W: Walker = Walker::Character(CYBIL_PLACE);
const DAHLIA_W: Walker = Walker::Character(DAHLIA_PLACE);

fn set_visible(w: &mut World, who: Walker, shown: bool) {
    match who {
        Walker::Harry => w.harry.anim.visible = shown,
        Walker::Character(i) => {
            if let Some(c) = w.chars.list.get_mut(i) {
                c.anim.visible = shown;
            }
        }
    }
}

fn say(w: &mut World, s: &mut Services<'_>, message: i32) {
    script::say_spoken(w, s, message, &MEETING_VOICES);
}

fn advance(w: &mut World, rate: i32, start: i32, end: i32, then_next: bool) {
    script::advance_track(w, rate, start, end, true, then_next);
}

/// Everything the meeting's first step does once Cybil's model and the track are in: Cybil spawned, her and Dahlia's
/// tracks flags, Harry's hands empty, the light on its own at 0.6, the presets.
fn meeting_loaded(w: &mut World, s: &mut Services<'_>) {
    script::take_track(w, s);
    chars::spawn(w, CYBIL, 0, q12(-19.0), q12(58.0), 0, 3);
    w.track.time = 0;
    w.track.voice_line = 0;
    {
        let state = st(w);
        state.cybil_on_track = true;
        state.dahlia_on_track = false;
    }
    w.items.held.hidden = true;
    harry::empty_hand(w);
    w.environment.attachment.bone = None;
    w.environment.attachment.turn_bone = None;
    w.environment.attachment.strength = q12(0.6) as i16;
    environment::set_presets(w, 16, 16);
    w.environment.flare_off = true;
    script::next_step(w);
}

/// Harry meets Cybil in the bar and Dahlia comes (the skip button ends it from step 3 to 51).
fn meet_cybil_and_dahlia(w: &mut World, s: &mut Services<'_>) {
    if (3..52).contains(&step(w)) && script::skip_pressed(w) {
        script::set_step(w, 53);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                w.events.borders.step = events::BORDERS_SHOWN;
                crate::fade::fade_in_default_speed(w);
                w.play.session_flags |= SESSION_CUTSCENE;
                chars::free_models(w, s);
                chars::load_model(w, s, CYBIL);
                script::read_track(w, s, MEETING_TRACK);
                if !script::begin_wait(w, s, MEETING_LOADED) {
                    return;
                }
                meeting_loaded(w, s);
            }
            script::fade(w, FADE_AUTO, false, FADE_BLACK);
        }
        2 | 3 => {
            if s0 == 2 {
                act(w, HARRY_W, 113);
                act(w, CYBIL_W, 14);
                script::next_step(w);
            }
            say(w, s, 15);
            advance(w, q12(9.5), 0, q12(21.0), false);
        }
        4 => advance(w, q12(9.5), 0, q12(21.0), true),
        5 | 6 => {
            if s0 == 5 {
                act(w, HARRY_W, 51);
                act(w, CYBIL_W, 5);
                w.track.time = q12(22.0);
                script::next_step(w);
            }
            say(w, s, 16);
        }
        7 => say(w, s, 22),
        8 => {
            w.track.time = q12(23.0);
            say(w, s, 26);
        }
        9 => say(w, s, 29),
        10 => {
            w.track.time = q12(24.0);
            say(w, s, 37);
        }
        11 | 12 => {
            if s0 == 11 {
                chars::load_model(w, s, DAHLIA);
                script::next_step(w);
            }
            if map::chunks_loaded(w, s) {
                script::next_step(w);
            }
        }
        13 | 14 => {
            if s0 == 13 {
                if !script::begin_wait(w, s, DAHLIA_LOADED) {
                    return;
                }
                script::next_step(w);
            }
            say(w, s, 46);
        }
        15 | 16 => {
            if s0 == 15 {
                requests::play_at(w, s, DOOR_OPENS, DOOR_AT, HALF_LOUD, 0);
                script::next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        17 | 18 => {
            if s0 == 17 {
                act(w, HARRY_W, 70);
                act(w, CYBIL_W, 17);
                requests::play_at(w, s, DOOR_SHUTS, DOOR_AT, HALF_LOUD, 0);
                script::next_step(w);
            }
            advance(w, q12(10.0), q12(25.0), q12(34.0), true);
        }
        19 | 20 => {
            if s0 == 19 {
                chars::spawn(w, DAHLIA, 0, q12(-19.0), q12(58.0), 0, 3);
                st(w).dahlia_on_track = true;
                act(w, HARRY_W, 51);
                act(w, CYBIL_W, 5);
                act(w, DAHLIA_W, 5);
                set_flag(w, DAHLIA_CAME);
                w.track.time = q12(35.0);
                script::next_step(w);
            }
            say(w, s, 50);
        }
        21 => {
            w.track.time = q12(36.0);
            say(w, s, 52);
        }
        22 | 23 => {
            if s0 == 22 {
                act(w, HARRY_W, 113);
                script::next_step(w);
            }
            say(w, s, 63);
            advance(w, q12(10.0), q12(37.0), q12(49.0), false);
            events::wait(w, q12(1.0), false);
        }
        24 | 25 => {
            if s0 == 24 {
                act(w, HARRY_W, 131);
                script::next_step(w);
            }
            say(w, s, 63);
            advance(w, q12(10.0), q12(37.0), q12(49.0), false);
        }
        26 | 27 => {
            if s0 == 26 {
                act(w, CYBIL_W, 16);
                w.track.time = q12(50.0);
                st(w).front_hidden = true;
                set_visible(w, DAHLIA_W, false);
                script::next_step(w);
            }
            say(w, s, 73);
            events::wait(w, q12(1.5), false);
        }
        28 | 29 => {
            if s0 == 28 {
                act(w, HARRY_W, 71);
                script::next_step(w);
            }
            say(w, s, 73);
        }
        30 | 31 => {
            if s0 == 30 {
                act(w, CYBIL_W, 13);
                st(w).front_hidden = false;
                set_visible(w, DAHLIA_W, true);
                script::next_step(w);
            }
            advance(w, q12(6.0), q12(51.0), q12(60.0), true);
        }
        32 | 33 => {
            if s0 == 32 {
                act(w, HARRY_W, 51);
                script::next_step(w);
            }
            say(w, s, 78);
            advance(w, q12(6.0), q12(61.0), q12(97.0), false);
        }
        34 => advance(w, q12(6.0), q12(61.0), q12(97.0), true),
        35..=37 => {
            if s0 == 35 {
                chars::despawn(w, CYBIL_PLACE);
                requests::play_at(w, s, CYBIL_LEAVES, BACK_DOOR_AT, HALF_LOUD, 0);
                act(w, HARRY_W, 113);
                script::next_step(w);
            }
            if s0 <= 36 {
                events::wait(w, q12(0.3), false);
                if step(w) != 36 {
                    requests::play_at(w, s, CYBIL_GONE, BACK_DOOR_AT, HALF_LOUD, 0);
                }
            }
            if step(w) == 37 {
                events::animate(w, AnimCommand::AwaitEnd, HARRY_W, 0, false);
            }
            advance(w, q12(10.0), q12(98.0), q12(121.0), false);
        }
        38 | 39 => {
            if s0 == 38 {
                act(w, HARRY_W, 131);
                script::next_step(w);
            }
            say(w, s, 79);
            advance(w, q12(10.0), q12(98.0), q12(121.0), false);
            events::wait(w, q12(0.6), false);
        }
        40 | 41 => {
            if s0 == 40 {
                act(w, HARRY_W, 132);
                script::next_step(w);
            }
            say(w, s, 79);
            advance(w, q12(10.0), q12(98.0), q12(121.0), false);
        }
        42 | 43 => {
            if s0 == 42 {
                act(w, DAHLIA_W, 8);
                set_visible(w, HARRY_W, false);
                script::next_step(w);
            }
            say(w, s, 80);
            advance(w, q12(10.0), q12(122.0), q12(142.0), false);
        }
        44 | 45 => {
            if s0 == 44 {
                script::next_step(w);
            }
            say(w, s, 83);
            advance(w, q12(10.0), q12(122.0), q12(157.0), false);
        }
        46 | 47 => {
            if s0 == 46 {
                chars::despawn(w, DAHLIA_PLACE);
                requests::play_at(w, s, DOOR_OPENS, DOOR_AT, HALF_LOUD, 0);
                script::next_step(w);
            }
            events::wait(w, q12(0.3), false);
        }
        48 | 49 => {
            if s0 == 48 {
                requests::play_at(w, s, DOOR_SHUTS, DOOR_AT, HALF_LOUD, 0);
                script::next_step(w);
            }
            events::wait(w, q12(0.6), false);
        }
        50 => {
            events::play_to_end(w, HARRY_W, 71);
            set_visible(w, HARRY_W, true);
            advance(w, q12(10.0), q12(158.0), q12(168.0), false);
        }
        51 => {
            w.track.time = q12(169.0);
            events::wait(w, q12(2.0), false);
        }
        52 => script::next_step(w),
        53 => script::fade(w, FADE_AUTO, true, FADE_BLACK),
        54 => {
            chars::despawn(w, CYBIL_PLACE);
            chars::despawn(w, DAHLIA_PLACE);
            w.track.time = q12(169.0);
            script::next_step(w);
            st(w).front_hidden = false;
        }
        _ => {
            script::back_to_play(w, s, 1);
            w.environment.flashlight_on(&mut w.save.item_toggles);
            environment::set_presets(w, 7, 4);
            w.environment.flare_off = false;
            w.environment.attachment = Attachment::on_chest();
            w.environment.attachment.strength = q12(1.0) as i16;
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            script::back_to_auto(w, true);
            w.track.time = -1;
            requests::request(w, s, CUTSCENE_SOUNDS_END);
            set_flag(w, MEETING_OVER);
            set_flag(w, LIGHTHOUSE_MARK);
            w.items.held.hidden = false;
            harry::restore_weapon(w);
            set_visible(w, HARRY_W, true);
        }
    }
    follow_meeting_track(w);
}

/// Each frame while the meeting's timeline runs: Harry, Cybil and Dahlia on their tracks, the camera, and the light along
/// its track aimed at its target.
fn follow_meeting_track(w: &mut World) {
    let time = w.track.time;
    if time < 0 {
        return;
    }
    script::harry_on_track(w, time);
    if st(w).cybil_on_track {
        script::character_on_track(w, CYBIL_PLACE, SIBYL, time);
    }
    if st(w).dahlia_on_track {
        script::character_on_track(w, DAHLIA_PLACE, DARIA, time);
    }
    script::camera_on_track(w, time);
    script::light_on_track(w, LIGHT, L_INT, time);
}

/// Harry back in the bar and Cybil not (the skip button ends it from step 3 to 7).
fn cybil_not_back(w: &mut World, s: &mut Services<'_>) {
    if (3..8).contains(&step(w)) && script::skip_pressed(w) {
        script::set_step(w, 8);
    }
    fn say_back(w: &mut World, s: &mut Services<'_>, message: i32) {
        let line = st(w).back_voice_line;
        let after = events::show_spoken_message(w, s, message, &BACK_VOICES, line);
        st(w).back_voice_line = after;
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                st(w).back_voice_line = 0;
                crate::fade::fade_in_default_speed(w);
                w.events.borders.step = events::BORDERS_SHOWN;
                w.harry.position[0] = q12(-20.98);
                w.harry.position[2] = q12(58.67);
                w.harry.rotation[1] = deg(90.0);
                events::move_camera(w, None, q12(-18.7), q12(-5.59), q12(57.22), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(-19.46), q12(-1.92), q12(58.62), 0, 0, 0, 0, true);
                requests::play_at(w, s, DOOR_OPENS, DOOR_AT, HALF_LOUD, 0);
                w.environment.flashlight_on(&mut w.save.item_toggles);
                script::next_step(w);
            }
            events::wait(w, q12(0.8), false);
        }
        2 | 3 => {
            if s0 == 2 {
                requests::play_at(w, s, DOOR_SHUTS, DOOR_AT, HALF_LOUD, 0);
                script::next_step(w);
            }
            events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, q12(0.5), false);
        }
        4 => events::wait(w, q12(1.5), false),
        5 => say_back(w, s, 84),
        6 => events::wait(w, q12(3.5), false),
        7 => say_back(w, s, 85),
        8 => script::fade(w, FADE_AUTO, true, FADE_BLACK),
        _ => {
            script::back_to_play(w, s, 0);
            script::back_to_auto(w, true);
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            set_flag(w, CYBIL_NOT_BACK);
            set_flag(w, PARK_ARROW);
        }
    }
}

// ---- The light in the sky -------------------------------------------------------------------------------------------

/// Each light's direction from the ring's middle: a fifth of a turn apart.
fn direction(i: usize) -> i32 {
    ((i as i32) << 12) / 5
}

/// The five lights hovering for this step (the first one's effect flagged when `first_marked`).
fn hover(w: &mut World, first_marked: bool) {
    let lights = st(w).lights;
    for (i, at) in lights.iter().enumerate() {
        shine::place(w, *at, q12(0.5) as u16, q12(0.05) as u16, u32::from(first_marked && i == 0));
    }
}

/// The light in the sky: its picture and the track load while a hum starts, five lights placed in a ring; Harry stops,
/// his hands empty and the flashlight on, he plays the track: "What?", the timeline runs to 30 seconds with the lights
/// hovering, "That light!?"; he looks up at them; the lights fly apart, faster and faster; a last 2.5 seconds. He is free
/// with the Channeling Stone, the light seen; the hum stops.
fn light_in_the_sky(w: &mut World, s: &mut Services<'_>) {
    let dt = w.clock.delta_time;
    st(w).hum_time = st(w).hum_time.wrapping_add(dt);
    if step(w) >= 10 {
        let by = maths::mul_fixed(dt, q12(0.5)) as i16;
        let level = st(w).hum_level.wrapping_sub(by).max(0);
        st(w).hum_level = level;
        requests::update_playing(w, s, HUM as u16, 0, !(i32::from(level) >> 4) as u8, 0);
    } else if step(w) > 0 {
        let by = maths::mul_fixed(dt, q12(0.25)) as i16;
        let level = st(w).hum_level.wrapping_add(by).min(q12(0.9961) as i16);
        st(w).hum_level = level;
        requests::update_playing(w, s, HUM as u16, 0, !(i32::from(level) >> 4) as u8, 0);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                w.track.voice_line = 0;
                shine::read_picture(w, s);
                script::read_track(w, s, LIGHT_TRACK);
                w.track.time = -1;
                crate::fade::fade_in_default_speed(w);
                requests::request(w, s, HUM);
                requests::update_playing(w, s, HUM as u16, 0, 255, 0);
                st(w).hum_level = 0;
                st(w).hum_time = 0;
                for i in 0..LIGHT_COUNT {
                    let d = i32::from(LIGHT_SPREADS[i].0);
                    let x = d.wrapping_mul(maths::sin(&w.data, direction(i))) >> 12;
                    let y = d.wrapping_mul(maths::cos(&w.data, direction(i))) >> 12;
                    st(w).lights[i] = [x.wrapping_sub(q12(23.0)), y.wrapping_sub(q12(1.0)), q12(18.0)];
                }
                script::next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => {
            if map::chunks_loaded(w, s) {
                script::next_step(w);
            }
        }
        3..=5 => {
            if s0 == 3 {
                script::take_track(w, s);
                w.track.time = 0;
                events::screen_fade(w, FADE_START, true, FADE_CUTSCENE_BORDERS, 0, false);
                w.items.held.hidden = true;
                harry::empty_hand(w);
                w.environment.flashlight_on(&mut w.save.item_toggles);
                script::next_step(w);
            }
            if s0 <= 4 {
                script::fade(w, FADE_AUTO, false, FADE_BLACK);
            }
            script::say_spoken(w, s, 89, &LIGHT_VOICES);
        }
        6 => {
            script::advance_track(w, q12(40.0), 0, q12(30.0), true, true);
            hover(w, false);
        }
        7 => {
            events::show_message(w, s, false, 90, 0, 0, 0, false);
            hover(w, false);
        }
        8 => {
            let bone = w.harry.bones.world(HEAD);
            w.camera.look_from_bone(&w.data, &bone, [0, 0, 0], LOOK_PLACE);
            hover(w, true);
            events::wait(w, q12(2.5), false);
        }
        9 => {
            if w.states.play_step_data[0] > q12(0.8) {
                let ramp = (w.states.play_step_data[0].wrapping_sub(q12(0.8)) >> 2).min(q12(0.25));
                let ramp = q12(1.0).wrapping_sub(maths::cos(&w.data, ramp));
                for i in 0..LIGHT_COUNT {
                    let speed = i32::from(LIGHT_SPREADS[i].1);
                    let speed = maths::mul_fixed(ramp, speed).wrapping_add(speed);
                    let speed = maths::mul_fixed(speed, q12(1.2));
                    let sine = speed.wrapping_mul(maths::sin(&w.data, direction(i))) >> 12;
                    let cosine = speed.wrapping_mul(maths::cos(&w.data, direction(i))) >> 12;
                    let dx = maths::mul_fixed(dt, sine);
                    let dy = maths::mul_fixed(dt, cosine);
                    let light = &mut st(w).lights[i];
                    light[0] = light[0].wrapping_add(dx);
                    light[1] = light[1].wrapping_add(dy);
                }
            }
            hover(w, false);
            w.states.play_step_data[0] = w.states.play_step_data[0].wrapping_add(dt);
            if w.states.play_step_data[0] > q12(1.8) {
                script::next_step(w);
            }
        }
        10 => events::wait(w, q12(2.5), false),
        _ => {
            script::back_to_play(w, s, 0);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            script::back_to_auto(w, true);
            set_flag(w, LIGHT_SEEN);
            events::item_command(w, s, ItemCommand::Add, CHANNELING_STONE, 1, false);
            w.items.held.hidden = false;
            harry::restore_weapon(w);
            w.track.time = -1;
            requests::stop(w, s, HUM);
        }
    }
    let time = w.track.time;
    if time >= 0 {
        script::harry_on_track(w, time);
        script::camera_on_track(w, time);
    }
}

// ---- World objects --------------------------------------------------------------------------------------------------

/// The place's objects named: the bar's front shown; the save notepad, the bar's front's pieces, the common pick-ups.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let notepad_model = map::set_model_name(w, SAVE_POINT);
    let front_models = FRONT.map(|(name, _)| map::set_model_name(w, name));
    let common_models = COMMON_MODELS.map(|name| map::set_model_name(w, name));
    let state = st(w);
    state.front_hidden = false;
    state.notepad_model = notepad_model;
    state.front_models = front_models;
    state.common_models = common_models;
}

/// In the bar's chunk: the save notepad, the bar's front unless hidden, and the pick-ups not taken.
pub fn update_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    let in_bar = objects::in_chunk(x, IN_BAR_X.0, IN_BAR_X.1, IN_BAR_X.2, IN_BAR_X.3)
        && objects::in_chunk(z, IN_BAR_Z.0, IN_BAR_Z.1, IN_BAR_Z.2, IN_BAR_Z.3);
    if in_bar {
        let (notepad, front, hidden) = {
            let state = st(w);
            (state.notepad_model, state.front_models, state.front_hidden)
        };
        map::add_object(w, notepad, NOTEPAD_AT, [0, NOTEPAD_TURN, 0]);
        if !hidden {
            for (i, (_, at)) in FRONT.iter().enumerate() {
                map::add_object(w, front[i], *at, [0, FRONT_TURN, 0]);
            }
        }
    }
    let common = st(w).common_models;
    objects::show_pickups(w, &common, &GROUND_PICKUPS);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::records::maps::Map;
    use std::path::Path;

    fn bar() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w
    }

    /// Unused functions name none; a jammed door is the shared rule's.
    #[test]
    fn the_events() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = bar();
            event(&mut w, s, 9);
            assert!(!w.harry.control_disabled);
        });
    }

    /// The five lights are placed in a ring at their own distances.
    #[test]
    fn the_ring_of_lights() {
        assert_eq!(direction(0), 0);
        assert_eq!(direction(4), (4 << 12) / 5);
        assert_eq!(LIGHT_SPREADS.len(), LIGHT_COUNT);
    }
}
