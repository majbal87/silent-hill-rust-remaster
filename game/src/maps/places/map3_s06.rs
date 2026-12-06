// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map3_s06: the hospital's first floor, back from the other world. Harry wakes ("Was I dreaming?") and Dahlia
//! is there: a cutscene (her door, the ambience started again, "It's you...", the darkness devouring the town, the other
//! church, the mark of Samael) after which she leaves and the Antique shop key lies where she stood. The save point, the
//! hospital map (on the wall or taken), the key, a first aid kit, the newspaper; with both the key and the town map, the
//! map marks the antique shop.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map3_s06.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the voice commands and the places the code
//! reads). The rooms' music is the shared rule (`maps::music`, hospital_fog).
//!
//! The file's table of event functions, by their place in it: 0 a door jammed, 1 a door locked, 2 nothing (no event of
//! the table calls it), 3 the first aid kit, 4 meeting Dahlia, 5 the hospital map, 6 the Antique shop key, 7 the
//! newspaper.

use engine::Services;

use crate::events::{self, AnimCommand, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START, FADE_WAIT, Walker, set_story_flag};
use crate::maps::doors;
use crate::maps::inspect;
use crate::maps::pickups;
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_auto, back_to_play, deg, flag, next_step, q8, q12, set_step, step};
use crate::maps::{self, MapState, harry_in_chunk};
use crate::maths::Vector;
use crate::play::SESSION_CUTSCENE;
use crate::sound::{self, requests};
use crate::{World, chars, harry, items, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The first aid kit and the hospital map taken (shared with map3_s00); the newspaper read; Dahlia met; the Antique shop
/// key taken; Dahlia gone, the key left; the town map taken; the antique shop marked on it.
const FIRST_AID_KIT_TAKEN: i32 = 199;
const MAP_TAKEN: i32 = 207;
const NEWSPAPER_READ: i32 = 203;
const DAHLIA_MET: i32 = 295;
const KEY_TAKEN: i32 = 296;
const DAHLIA_GONE: i32 = 297;
const TOWN_MAP_TAKEN: i32 = 171;
const ANTIQUE_SHOP_MARKED: i32 = 317;

// ---- The code's own values, read from the place's file --------------------------------------------------------------

/// The spoken lines' voice commands, in the order they are said.
const VOICE_COMMANDS: [u16; 19] = [
    4319, 4279, 4341, 4227, 4267, 4330, 4212, 4184, 4223, 4215, 4226, 4185, 4182, 4186, 4229, 4337, 4218, 4243, 4315,
];
/// Where Dahlia's door sounds play; where the newspaper's sound plays.
const DOOR_PLACE: Vector = [387_481, -4915, 415_744];
const NEWSPAPER_PLACE: Vector = [252_805, -3276, 411_688];
/// The cutscene's file and its tracks' names: Harry's and Dahlia's.
const TRACK: &str = "cutscenes/HSPTL2";
const HERO: &[u8] = b"HERO";
const DAHLIA_TRACK: &[u8] = b"DARIA";

// ---- Names ----------------------------------------------------------------------------------------------------------

/// Dahlia; the first character's place; the newspaper's picture.
const DAHLIA: i32 = 30;
const FIRST: usize = 0;
const NEWSPAPER_PICTURE: i32 = 1916;
/// The hospital's paper map; the Antique shop key.
const HOSPITAL_MAP: i32 = 17;
const ANTIQUE_SHOP_KEY: u8 = 76;
/// Sounds: a door opening and closing, the map's sound, the sound stopped as the cutscene starts; the sound command that
/// stops the voice.
const DOOR_OPENS: i32 = 1309;
const DOOR_CLOSES: i32 = 1310;
const MAP_SOUND: i32 = 1308;
const STOPPED_SOUND: i32 = 1522;
const STOP_VOICE: i32 = 19;
/// Map messages: "Was I dreaming?", "You were too late.", "It's you...", "Yes. Dahlia Gillespie.", "Tell me everything
/// you know...", "Believe the evidence of your eyes.", "Have you not seen the crest...", "Hey! Wait!", "There is a
/// Hospital map. Take it?", "There is an Antique shop key. Take it?", "There is a newspaper.".
const WAS_I_DREAMING: i32 = 15;
const TOO_LATE: i32 = 16;
const ITS_YOU: i32 = 17;
const DAHLIA_GILLESPIE: i32 = 18;
const TELL_ME: i32 = 19;
const BELIEVE: i32 = 25;
const THE_CREST: i32 = 28;
const HEY_WAIT: i32 = 33;
const TAKE_MAP: i32 = 35;
const TAKE_KEY: i32 = 36;
const NEWSPAPER: i32 = 41;
/// Harry's animations: waking, standing, watching Dahlia go.
const HARRY_WAKES: i32 = 117;
const HARRY_STANDS: i32 = 51;
const HARRY_WATCHES: i32 = 111;
/// The cutscene's steps: from 4 up to 29 a skip goes to 30 (fading out).
const SKIPPABLE_FROM: i32 = 4;
const FADING_OUT: i32 = 30;

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (30, chars::Update::Dahlia),
    (31, chars::Update::Dahlia),
];

// ---- The place's objects --------------------------------------------------------------------------------------------

/// The models' names.
const SAVE_POINT: &str = "PAD_NEAR";
const WALL_MAP: &str = "MAP_HIDE";
const WALL_MAP_TAKEN: &str = "MAP2_HID";
const KEY: &str = "KEY_HIDE";
const FIRST_AID_KIT: &str = "AIDKIT_N";
const SAVE_POINT_AT: (Vector, [i16; 3]) = ([q12(26.0), q12(-1.02), q12(144.55)], [0, deg(163.8), 0]);
const WALL_MAP_AT: (Vector, [i16; 3]) = ([q12(24.6), q12(-1.56), q12(143.16)], [0, deg(180.0), 0]);
const KEY_AT: (Vector, [i16; 3]) = ([q12(95.734), q12(-0.8062), q12(99.8885)], [0, deg(-35.9), 0]);
const FIRST_AID_KIT_AT: (Vector, [i16; 3]) = ([q12(27.6), q12(-0.45), q12(143.6)], [0, deg(-90.0), 0]);

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The spoken line counter.
    pub voice_line: u8,
    /// Whether Dahlia follows the track.
    pub dahlia_on_track: bool,
    /// The door sounds played.
    pub door_sounds: u8,
    /// The time waited for the ambience.
    pub ambience_wait: i16,
    /// The objects' models, by name in the place's list.
    pub models: Models,
}

/// The objects' models.
#[derive(Clone, Copy, Debug, Default)]
pub struct Models {
    save_point: usize,
    wall_map: usize,
    wall_map_taken: usize,
    key: usize,
    first_aid_kit: usize,
}

/// The place's name.
pub const NAME: &str = "map3_s06";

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
    MapState::Map3S06(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map3S06(_)) {
        w.maps = MapState::Map3S06(Box::default());
    }
    match &mut w.maps {
        MapState::Map3S06(state) => state,
        _ => unreachable!(),
    }
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        3 => events::take_common_item(w, s, CommonPickup::FirstAidKit, FIRST_AID_KIT_TAKEN),
        4 => meet_dahlia(w, s),
        5 => take_hospital_map(w, s),
        6 => events::take_item(w, s, ANTIQUE_SHOP_KEY, 1, KEY_TAKEN, TAKE_KEY),
        7 => read_newspaper(w, s),
        _ => {}
    }
}

// ---- Pick-ups and the newspaper -------------------------------------------------------------------------------------

/// The hospital map on the wall ("There is a Hospital map. Take it?").
fn take_hospital_map(w: &mut World, s: &mut Services<'_>) {
    if pickups::take_paper_map(w, s, HOSPITAL_MAP, MAP_TAKEN, TAKE_MAP) {
        shared::wait_then(w, s, ask_about_map);
    }
}

/// The map's picture in: its question.
fn ask_about_map(w: &mut World, s: &mut Services<'_>) {
    pickups::ask_about_paper_map(w, s, HOSPITAL_MAP, TAKE_MAP);
}

/// The newspaper: the map's sound as it opens, then "There is a newspaper." over its picture.
pub fn read_newspaper(w: &mut World, s: &mut Services<'_>) {
    if w.states.play_steps[1] == 0 {
        requests::play_at(w, s, MAP_SOUND, NEWSPAPER_PLACE, q8(0.5), 0);
    }
    inspect::show_message_over_picture(w, s, NEWSPAPER_PICTURE, 0, 0, NEWSPAPER);
    set_story_flag(w, NEWSPAPER_READ);
}

// ---- Dahlia ---------------------------------------------------------------------------------------------------------

fn animate(w: &mut World, who: Walker, state: i32) {
    events::animate(w, AnimCommand::SetState, who, state, false);
}

fn fade_auto(w: &mut World, out: bool) {
    events::screen_fade(w, FADE_AUTO, out, FADE_BLACK, 0, false);
}

/// A spoken line of the cutscene.
fn say(w: &mut World, s: &mut Services<'_>, message: i32) {
    let line = st(w).voice_line;
    let after = events::show_spoken_message(w, s, message, &VOICE_COMMANDS, line);
    st(w).voice_line = after;
}

/// The track's time moved on by the event command: at `speed` keyframes a second from `start` to `end`.
fn advance(w: &mut World, speed: i32, start: i32, end: i32, clamp: bool, then_next: bool) {
    let time = shared::script(w).time;
    let time = events::advance_cutscene_timer(w, time, speed, start, end, clamp, then_next);
    shared::script(w).time = time;
}

/// A door sound once the step's own time is past `after`, while fewer than `count` door sounds have played: the `count`th
/// sound is `sound`.
fn door_sound_after(w: &mut World, s: &mut Services<'_>, after: i32, count: u8, sound: i32) -> bool {
    if st(w).door_sounds == count && w.states.play_step_data[0] > after {
        requests::play_at(w, s, sound, DOOR_PLACE, q8(0.5), 0);
        st(w).door_sounds += 1;
        return true;
    }
    false
}

/// The step's own time moved on by the frame.
fn time_the_doors(w: &mut World) {
    let dt = w.clock.delta_time;
    let data = &mut w.states.play_step_data[0];
    *data = data.wrapping_add(dt);
}

/// Dahlia's cutscene. Harry wakes ("Was I dreaming?", her door opening at 0.3 s and closing at 1.6 s; "You were too
/// late."), the room's ambience starts again (waited for at least 2 s), "It's you...", "Yes. Dahlia Gillespie."; after a
/// fade they talk ("Tell me everything you know...", "Believe the evidence of your eyes.", "Have you not seen the
/// crest..."), Harry's model hidden from keyframe 120 until Dahlia turns to go; she leaves the key (flag 297) and goes (the
/// door closing at 0.6 s, "Hey! Wait!"). Harry and Dahlia follow the track, the camera its targets, while the timeline is
/// set. From step 4 a skip fades out at once (the key left too). At the end: the ambience again, the voice stopped,
/// Dahlia gone, Harry's weapon back, the flashlight off.
pub fn meet_dahlia(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= SKIPPABLE_FROM && step(w) < FADING_OUT && shared::skip_pressed(w) {
        set_step(w, FADING_OUT);
        set_story_flag(w, DAHLIA_GONE);
    }
    let dahlia = Walker::Character(FIRST);
    let now = step(w);
    match now {
        0 => {
            harry::freeze(w, s);
            w.events.borders.step = events::BORDERS_SHOWN;
            crate::fade::fade_in_default_speed(w);
            w.play.session_flags |= SESSION_CUTSCENE;
            requests::stop(w, s, STOPPED_SOUND);
            shared::read_track(w, s, TRACK);
            shared::wait_then(w, s, track_read);
            return;
        }
        1 | 2 => {
            if now == 1 {
                events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
                chars::free_models(w, s);
                chars::load_model(w, s, DAHLIA);
                animate(w, Walker::Harry, HARRY_WAKES);
                next_step(w);
            }
            events::screen_fade(w, FADE_WAIT, false, FADE_BLACK, 0, false);
            events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
        }
        3 => {
            shared::wait_then(w, s, dahlia_loaded);
            return;
        }
        4 => waking_up(w, s),
        5 | 6 => {
            if now == 5 {
                events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
                st(w).door_sounds = 0;
                next_step(w);
            }
            say(w, s, TOO_LATE);
            advance(w, q12(6.0), 0, q12(39.0), true, false);
            if st(w).door_sounds != 2 {
                time_the_doors(w);
                if !door_sound_after(w, s, q12(0.3), 0, DOOR_OPENS) {
                    door_sound_after(w, s, q12(1.6), 1, DOOR_CLOSES);
                }
            }
        }
        7 | 8 => {
            if now == 7 && sound::ambience::start(w, s) == 0 {
                next_step(w);
            }
            let dt = w.clock.delta_time as i16;
            let state = st(w);
            state.ambience_wait = state.ambience_wait.wrapping_add(dt);
            let waited = state.ambience_wait as i32;
            if waited > q12(2.0) && step(w) == 8 {
                set_step(w, 9);
            }
            advance(w, q12(6.0), 0, q12(39.0), true, false);
        }
        9 => say(w, s, ITS_YOU),
        10 => events::wait(w, q12(1.5), false),
        11 | 12 => {
            if now == 11 {
                animate(w, dahlia, 11);
                next_step(w);
            }
            say(w, s, DAHLIA_GILLESPIE);
            advance(w, q12(6.5), q12(40.0), q12(60.0), true, false);
        }
        13 => advance(w, q12(6.5), q12(40.0), q12(60.0), true, true),
        14 => fade_auto(w, true),
        15 | 16 => {
            if now == 15 {
                animate(w, Walker::Harry, HARRY_STANDS);
                animate(w, dahlia, 0);
                next_step(w);
            }
            fade_auto(w, false);
            shared::script(w).time = q12(61.0);
        }
        17 => events::wait(w, q12(2.0), false),
        18 => {
            say(w, s, TELL_ME);
            advance(w, q12(2.0), q12(61.0), q12(100.0), true, false);
        }
        19 | 20 => {
            if now == 19 {
                animate(w, dahlia, 9);
                next_step(w);
            }
            say(w, s, BELIEVE);
            advance(w, q12(2.0), q12(61.0), q12(126.0), true, false);
            if shared::script(w).time >= q12(120.0) {
                w.harry.anim.visible = false;
            }
        }
        21 | 22 => {
            if now == 21 {
                animate(w, dahlia, 10);
                w.harry.anim.visible = true;
                next_step(w);
            }
            say(w, s, THE_CREST);
            advance(w, q12(10.0), q12(127.0), q12(177.0), true, false);
            events::wait(w, q12(9.8), false);
        }
        23 | 24 => {
            if now == 23 {
                animate(w, dahlia, 0);
                next_step(w);
            }
            say(w, s, THE_CREST);
            advance(w, q12(10.0), q12(127.0), q12(177.0), true, false);
        }
        25 | 26 => {
            if now == 25 {
                set_story_flag(w, DAHLIA_GONE);
                animate(w, dahlia, 11);
                next_step(w);
            }
            advance(w, q12(13.5), q12(178.0), q12(194.0), true, true);
        }
        27 | 28 => {
            if now == 27 {
                animate(w, Walker::Harry, HARRY_WATCHES);
                chars::despawn(w, FIRST);
                st(w).door_sounds = 0;
                next_step(w);
            }
            say(w, s, HEY_WAIT);
            if st(w).door_sounds != 1 {
                time_the_doors(w);
                door_sound_after(w, s, q12(0.6), 0, DOOR_CLOSES);
            }
            advance(w, q12(10.0), q12(199.0), q12(244.0), true, false);
        }
        29 => advance(w, q12(10.0), q12(199.0), q12(244.0), true, true),
        FADING_OUT => fade_auto(w, true),
        31 => {
            shared::script(w).time = q12(244.0);
            st(w).dahlia_on_track = false;
            next_step(w);
        }
        _ => {
            // Step 32 waits for the ambience before the end.
            let ready = now != 32 || {
                let started = sound::ambience::start(w, s) == 0;
                if started {
                    next_step(w);
                }
                started
            };
            if ready {
                events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
                back_to_play(w, s, 1);
                back_to_auto(w, true);
                shared::script(w).time = -1;
                items::held::show(w, true);
                harry::restore_weapon(w);
                events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
                events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
                set_story_flag(w, DAHLIA_MET);
                requests::request(w, s, STOP_VOICE);
                chars::despawn(w, FIRST);
                w.harry.anim.visible = true;
                w.environment.flashlight_off(&mut w.save.item_toggles);
            }
        }
    }
    place_by_track(w);
}

/// The track in: the timeline at its start, Harry's hands empty.
fn track_read(w: &mut World, _s: &mut Services<'_>) {
    shared::script(w).time = 0;
    let state = st(w);
    state.voice_line = 0;
    state.dahlia_on_track = false;
    state.door_sounds = 0;
    state.ambience_wait = 0;
    items::held::show(w, false);
    harry::empty_hand(w);
    next_step(w);
    place_by_track(w);
}

/// Dahlia's model in: she comes (at (98, 100) m, placed by the track) and Harry's first line starts.
fn dahlia_loaded(w: &mut World, s: &mut Services<'_>) {
    chars::spawn(w, DAHLIA, 0, q12(98.0), q12(100.0), 0, 3);
    maps::reset_movement(maps::first_character(w));
    st(w).dahlia_on_track = true;
    next_step(w);
    waking_up(w, s);
    place_by_track(w);
}

/// "Was I dreaming?" as the timeline starts.
fn waking_up(w: &mut World, s: &mut Services<'_>) {
    say(w, s, WAS_I_DREAMING);
    advance(w, q12(6.0), 0, q12(39.0), true, false);
}

/// While the timeline runs: Harry and (once she is on it) Dahlia on the track, the camera along it.
fn place_by_track(w: &mut World) {
    let time = shared::script(w).time;
    if time >= 0 {
        shared::place_harry(w, HERO, time);
        if st(w).dahlia_on_track {
            shared::place_first(w, DAHLIA_TRACK, time);
        }
        shared::camera_along_track(w, time);
    }
}

// ---- World objects --------------------------------------------------------------------------------------------------

/// The place's objects named.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let models = Models {
        save_point: map::set_model_name(w, SAVE_POINT),
        wall_map: map::set_model_name(w, WALL_MAP),
        wall_map_taken: map::set_model_name(w, WALL_MAP_TAKEN),
        key: map::set_model_name(w, KEY),
        first_aid_kit: map::set_model_name(w, FIRST_AID_KIT),
    };
    st(w).models = models;
}

/// Each frame, by the 40 m chunk Harry is in: by the save point, the save point, the hospital map (on the wall or
/// taken), the first aid kit until taken; where Dahlia stood, the key once she is gone until taken. With the key and the
/// town map both taken, the map marks the antique shop.
pub fn update_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    let models = st(w).models;
    if harry_in_chunk(x, 1) && harry_in_chunk(z, 4) {
        map::add_object(w, models.save_point, SAVE_POINT_AT.0, SAVE_POINT_AT.1);
        let wall_map = if flag(w, MAP_TAKEN) { models.wall_map_taken } else { models.wall_map };
        map::add_object(w, wall_map, WALL_MAP_AT.0, WALL_MAP_AT.1);
        if !flag(w, FIRST_AID_KIT_TAKEN) {
            map::add_object(w, models.first_aid_kit, FIRST_AID_KIT_AT.0, FIRST_AID_KIT_AT.1);
        }
    }
    if harry_in_chunk(x, 3) && harry_in_chunk(z, 3) && !flag(w, KEY_TAKEN) && flag(w, DAHLIA_GONE) {
        map::add_object(w, models.key, KEY_AT.0, KEY_AT.1);
    }
    if flag(w, KEY_TAKEN) && flag(w, TOWN_MAP_TAKEN) {
        set_story_flag(w, ANTIQUE_SHOP_MARKED);
    }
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

    /// The end of the cutscene: gameplay, Dahlia met, the timeline off.
    #[test]
    fn the_end_of_the_talk() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            w.states.play_state = PlayState::EventCall;
            w.states.play_steps[0] = 33;
            shared::script(&mut w).time = q12(244.0);
            meet_dahlia(&mut w, s);
            assert_eq!(w.states.play_state, PlayState::Gameplay);
            assert!(w.save.story_flag(DAHLIA_MET));
            assert_eq!(shared::script(&mut w).time, -1);
        });
    }

    /// The key and the town map both taken mark the antique shop.
    #[test]
    fn the_antique_shop_marked() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            init_world_objects(&mut w, s);
            w.save.set_story_flag(KEY_TAKEN);
            update_world_objects(&mut w, s);
            assert!(!w.save.story_flag(ANTIQUE_SHOP_MARKED));
            w.save.set_story_flag(TOWN_MAP_TAKEN);
            update_world_objects(&mut w, s);
            assert!(w.save.story_flag(ANTIQUE_SHOP_MARKED));
        });
    }
}
