// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map3_s00: the hospital in the fog, first floor. Harry meets Dr. Kaufmann: the door shuts behind him,
//! Kaufmann comes in with his gun raised, they talk along the cutscene's track and Kaufmann leaves. The save point, the
//! hospital map on the wall and a first aid kit lie by the reception; the trunk and the birds by the door; west of x 24 m
//! a sound may be heard once.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map3_s00.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the voice commands and the places the code reads).
//! The rooms' music is the shared rule (`maps::music`, hospital_fog).
//!
//! The file's table of event functions, by their place in it: 0 a door jammed, 1 a door locked, 2 nothing (no event of
//! the table calls it), 3 the first aid kit, 4 meeting Kaufmann, 5 the hospital map.

use engine::Services;

use crate::effects::blood;
use crate::events::{self, AnimCommand, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START, Walker, set_story_flag};
use crate::maps::doors;
use crate::maps::objects::in_chunk;
use crate::maps::pickups;
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_auto, back_to_play, deg, flag, next_step, q8, q12, set_step, step};
use crate::maps::{self, MapState, harry_in_chunk};
use crate::maths::{self, Vector};
use crate::play::SESSION_CUTSCENE;
use crate::sound::requests;
use crate::{World, chars, harry, items, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The map's mark on the first floor's stairs (locked); Kaufmann met and gone (both set as the cutscene ends); the first
/// aid kit and the hospital map taken; the sound west of x 24 m heard.
const STAIRS_LOCKED_MARK: i32 = 1427;
const KAUFMANN_MET: i32 = 197;
const KAUFMANN_GONE: i32 = 198;
const FIRST_AID_KIT_TAKEN: i32 = 199;
const MAP_TAKEN: i32 = 207;
const SOUND_HEARD: i32 = 200;

// ---- The code's own values, read from the place's file --------------------------------------------------------------

/// The spoken lines' voice commands, in the order they are said.
const VOICE_COMMANDS: [u16; 32] = [
    4348, 4351, 4301, 4282, 4211, 4234, 4332, 4214, 4251, 4296, 4188, 4261, 4233, 4237, 4288, 4232, 4277, 4210, 4309, 4263, 4298,
    4231, 4260, 4199, 4313, 4259, 4278, 4191, 4281, 4286, 4254, 4274,
];
/// Where the door's sounds play, as Harry comes in and as Kaufmann leaves (the place's file holds this place twice, at
/// the one the entry's sound reads and at the one the leaving's two sounds read: the same values); where the blood
/// pools lie.
const DOOR_PLACE: Vector = [387_481, -4915, 415_744];
const POOL_PLACES: [Vector; 3] = [[392_396, 0, 414_801], [393_420, 0, 413_982], [393_625, 0, 412_385]];
/// The cutscene's file and its tracks' names: Harry's and Kaufmann's.
const TRACK: &str = "cutscenes/HP1F03";
const HERO: &[u8] = b"HERO";
const KAUFMANN_TRACK: &[u8] = b"KAU";
/// Where the sound west of x 24 m plays.
const SOUND_PLACE: Vector = [92_160, -6144, 561_152];

// ---- Names ----------------------------------------------------------------------------------------------------------

/// Kaufmann; the first character's place (where the story character is).
const KAUFMANN: i32 = 38;
const FIRST: usize = 0;
/// The hospital's paper map.
const HOSPITAL_MAP: i32 = 17;
/// Sounds: a door opening and closing, the sound west of x 24 m; the sound command that stops the voice.
const DOOR_OPENS: i32 = 1309;
const DOOR_CLOSES: i32 = 1310;
const WEST_SOUND: i32 = 1492;
const STOP_VOICE: i32 = 19;
/// Map messages: "Hold it...", a pause, "Stop! Don't shoot!", "Thank God. Another human being.", "So maybe you can tell
/// me what's going on?", "Have you seen a little girl anywhere?", "Your wife, she's here with you?", "Well, I'd better
/// be going.", "There is a Hospital map. Take it?".
const HOLD_IT: i32 = 15;
const PAUSE: i32 = 16;
const DONT_SHOOT: i32 = 17;
const THANK_GOD: i32 = 20;
const WHATS_GOING_ON: i32 = 23;
const LITTLE_GIRL: i32 = 34;
const YOUR_WIFE: i32 = 41;
const BETTER_BE_GOING: i32 = 44;
const TAKE_MAP: i32 = 48;
/// Harry's animations: startled as Kaufmann raises his gun, standing, watching Kaufmann turn away.
const HARRY_STARTLED: i32 = 0x73;
const HARRY_STANDS: i32 = 51;
const HARRY_WATCHES: i32 = 0x48;
/// The cutscene's steps: from 4 on a skip goes to 36 (skipping), up to 32 (Kaufmann at the door).
const SKIPPABLE_FROM: i32 = 4;
const AT_THE_DOOR: i32 = 32;
const SKIPPING: i32 = 36;

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (38, chars::Update::Kaufmann),
    (39, chars::Update::Kaufmann),
];

// ---- The place's objects --------------------------------------------------------------------------------------------

/// The models' names: the trunk, the two birds, the save point, the hospital map on the wall and taken, the first aid
/// kit.
const TRUNK: &str = "TRUNK_HI";
const BIRD_1: &str = "BIRD_HID";
const BIRD_2: &str = "BIRD2_HI";
const SAVE_POINT: &str = "PAD_NEAR";
const WALL_MAP: &str = "MAP_HIDE";
const WALL_MAP_TAKEN: &str = "MAP2_HID";
const FIRST_AID_KIT: &str = "AIDKIT_N";
const TRUNK_AT: Vector = [q12(97.2496), 0, q12(100.3428)];
const BIRDS_AT: Vector = [q12(98.4512), 0, q12(101.087)];
const SAVE_POINT_AT: (Vector, [i16; 3]) = ([q12(26.0), q12(-1.0198), q12(144.5498)], [0, deg(163.8), 0]);
const WALL_MAP_AT: (Vector, [i16; 3]) = ([q12(24.6), q12(-1.56), q12(143.16)], [0, deg(180.0), 0]);
const FIRST_AID_KIT_AT: (Vector, [i16; 3]) = ([q12(27.6), q12(-0.45), q12(143.6)], [0, deg(-90.0), 0]);

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The spoken line counter.
    pub voice_line: u8,
    /// The objects' models, by name in the place's list.
    pub models: Models,
}

/// The objects' models.
#[derive(Clone, Copy, Debug, Default)]
pub struct Models {
    trunk: usize,
    birds: [usize; 2],
    save_point: usize,
    wall_map: usize,
    wall_map_taken: usize,
    first_aid_kit: usize,
}

/// The place's name.
pub const NAME: &str = "map3_s00";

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
    MapState::Map3S00(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map3S00(_)) {
        w.maps = MapState::Map3S00(Box::default());
    }
    match &mut w.maps {
        MapState::Map3S00(state) => state,
        _ => unreachable!(),
    }
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        3 => events::take_common_item(w, s, CommonPickup::FirstAidKit, FIRST_AID_KIT_TAKEN),
        4 => meet_kaufmann(w, s),
        5 => take_hospital_map(w, s),
        _ => {}
    }
}

// ---- Pick-ups -------------------------------------------------------------------------------------------------------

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

// ---- Kaufmann -------------------------------------------------------------------------------------------------------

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

/// Moves the cutscene's timeline on at `speed` keyframes a second; past `end` it stops there and the result is true.
fn run_timeline(w: &mut World, speed: i32, end: i32) -> bool {
    let moved = shared::script(w).time.wrapping_add(maths::mul_fixed(w.clock.delta_time, speed));
    let past = moved > end;
    shared::script(w).time = if past { end } else { moved };
    past
}

/// The track's time moved on by the event command: at `speed` keyframes a second from `start` to `end`.
fn advance(w: &mut World, speed: i32, start: i32, end: i32, clamp: bool, then_next: bool) {
    let time = shared::script(w).time;
    let time = events::advance_cutscene_timer(w, time, speed, start, end, clamp, then_next);
    shared::script(w).time = time;
}

/// Meeting Kaufmann. The door shuts behind Harry (the map marks the stairs locked), the track is read, Kaufmann comes
/// (at (100, 100) m, placed by the track), three blood pools lie by the door, Harry's hands are empty. Kaufmann raises his
/// gun ("Hold it...", "Stop! Don't shoot!"); after a fade they talk ("Thank God...", "So maybe you can tell me...", "Have
/// you seen a little girl...", "Your wife..."), the time running 1.5 times as fast while Kaufmann turns away (steps 24 to
/// 27); "Well, I'd better be going."; Kaufmann goes out (the door opens, closes). Harry and Kaufmann follow the track, the
/// camera its targets, while the timeline is set. From step 4 a skip fades out and ends it at once. At the end: the voice
/// stops, flags 197 and 198, Harry's weapon back.
pub fn meet_kaufmann(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= SKIPPABLE_FROM && step(w) < AT_THE_DOOR && shared::skip_pressed(w) {
        set_step(w, SKIPPING);
    }
    if step(w) >= 24 && step(w) < 28 {
        w.clock.delta_time = maths::mul_fixed(w.clock.delta_time, q12(1.5));
    }
    let kaufmann = Walker::Character(FIRST);
    let now = step(w);
    match now {
        0 => {
            harry::freeze(w, s);
            requests::play_at(w, s, DOOR_CLOSES, DOOR_PLACE, q8(0.5), 0);
            set_story_flag(w, STAIRS_LOCKED_MARK);
            shared::read_track(w, s, TRACK);
            shared::wait_then(w, s, track_read);
            return;
        }
        1 => {
            animate(w, kaufmann, 6);
            next_step(w);
        }
        2 => {
            events::animate(w, AnimCommand::Lock, kaufmann, 0, false);
            fade_auto(w, false);
        }
        3 | 4 => {
            if now == 3 {
                events::animate(w, AnimCommand::Unlock, kaufmann, 0, false);
                next_step(w);
            }
            if run_timeline(w, q12(12.0), q12(10.0)) {
                next_step(w);
            }
        }
        5 => {
            events::animate(w, AnimCommand::AwaitEnd, kaufmann, 0, false);
            advance(w, q12(10.0), q12(11.0), q12(25.0), true, false);
            say(w, s, HOLD_IT);
        }
        6 | 7 => {
            if now == 6 {
                animate(w, kaufmann, 7);
                animate(w, Walker::Harry, HARRY_STARTLED);
                next_step(w);
            }
            say(w, s, HOLD_IT);
            if run_timeline(w, q12(10.0), q12(25.0)) {
                next_step(w);
            }
        }
        8 | 9 => {
            if now == 8 {
                next_step(w);
            }
            say(w, s, HOLD_IT);
            run_timeline(w, q12(10.0), q12(109.0));
        }
        10 => {
            say(w, s, PAUSE);
            run_timeline(w, q12(10.0), q12(109.0));
        }
        11 => {
            say(w, s, DONT_SHOOT);
            events::wait(w, q12(7.0), false);
            run_timeline(w, q12(10.0), q12(109.0));
        }
        12 | 13 => {
            if now == 12 {
                animate(w, kaufmann, 8);
                next_step(w);
            }
            say(w, s, DONT_SHOOT);
            run_timeline(w, q12(10.0), q12(109.0));
        }
        14 => fade_auto(w, true),
        15 | 16 => {
            if now == 15 {
                shared::script(w).time = q12(110.0);
                animate(w, Walker::Harry, HARRY_STANDS);
                animate(w, kaufmann, 5);
                next_step(w);
            }
            fade_auto(w, false);
        }
        17 => say(w, s, THANK_GOD),
        18 => {
            shared::script(w).time = q12(111.0);
            say(w, s, WHATS_GOING_ON);
        }
        19 => events::wait(w, q12(1.5), false),
        20 => say(w, s, LITTLE_GIRL),
        21 | 22 => {
            if now == 21 {
                animate(w, kaufmann, 9);
                next_step(w);
            }
            advance(w, q12(10.0), q12(112.0), q12(174.0), true, false);
            events::wait(w, q12(1.5), false);
        }
        23 => {
            say(w, s, YOUR_WIFE);
            run_timeline(w, q12(10.0), q12(174.0));
        }
        24 | 25 => {
            if now == 24 {
                animate(w, kaufmann, 1);
                next_step(w);
            }
            advance(w, q12(15.0), q12(175.0), q12(182.0), true, true);
        }
        26 | 27 => {
            if now == 26 {
                animate(w, Walker::Harry, HARRY_WATCHES);
                next_step(w);
            }
            advance(w, q12(15.0), q12(175.0), q12(220.0), true, true);
        }
        28 | 29 => {
            if now == 28 {
                animate(w, kaufmann, 10);
                animate(w, Walker::Harry, HARRY_STANDS);
                next_step(w);
            }
            advance(w, q12(10.0), q12(221.0), q12(242.0), true, false);
            say(w, s, BETTER_BE_GOING);
        }
        30 | 31 => {
            if now == 30 {
                chars::despawn(w, FIRST);
                shared::script(w).time = q12(243.0);
                next_step(w);
            }
            events::wait(w, q12(0.2), false);
        }
        32 | 33 => {
            if now == AT_THE_DOOR {
                requests::play_at(w, s, DOOR_OPENS, DOOR_PLACE, q8(0.5), 0);
                next_step(w);
            }
            events::wait(w, q12(1.2), false);
        }
        34 | 35 => {
            if now == 34 {
                requests::play_at(w, s, DOOR_CLOSES, DOOR_PLACE, q8(0.5), 0);
                next_step(w);
            }
            events::wait(w, q12(0.7), false);
        }
        SKIPPING => fade_auto(w, true),
        37 => {
            shared::script(w).time = q12(243.0);
            chars::despawn(w, FIRST);
            next_step(w);
        }
        _ => {
            back_to_play(w, s, 0);
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            back_to_auto(w, true);
            requests::request(w, s, STOP_VOICE);
            shared::script(w).time = -1;
            set_story_flag(w, KAUFMANN_MET);
            set_story_flag(w, KAUFMANN_GONE);
            items::held::show(w, true);
            harry::restore_weapon(w);
        }
    }
    place_by_track(w);
}

/// The track in: Kaufmann comes, the three blood pools, Harry's hands empty, the borders up.
fn track_read(w: &mut World, _s: &mut Services<'_>) {
    chars::spawn(w, KAUFMANN, 0, q12(100.0), q12(100.0), 0, 3);
    maps::reset_movement(maps::first_character(w));
    w.events.borders.step = events::BORDERS_SHOWN;
    shared::script(w).time = 0;
    st(w).voice_line = 0;
    w.play.session_flags |= SESSION_CUTSCENE;
    for place in POOL_PLACES {
        blood::pool_at(w, place, 0x48, 2, 1);
    }
    items::held::show(w, false);
    harry::empty_hand(w);
    next_step(w);
    place_by_track(w);
}

/// While the timeline runs: Harry and Kaufmann on the track, the camera along it.
fn place_by_track(w: &mut World) {
    let time = shared::script(w).time;
    if time >= 0 {
        shared::place_harry(w, HERO, time);
        shared::place_first(w, KAUFMANN_TRACK, time);
        shared::camera_along_track(w, time);
    }
}

// ---- World objects --------------------------------------------------------------------------------------------------

/// The place's objects named.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let models = Models {
        trunk: map::set_model_name(w, TRUNK),
        birds: [map::set_model_name(w, BIRD_1), map::set_model_name(w, BIRD_2)],
        save_point: map::set_model_name(w, SAVE_POINT),
        wall_map: map::set_model_name(w, WALL_MAP),
        wall_map_taken: map::set_model_name(w, WALL_MAP_TAKEN),
        first_aid_kit: map::set_model_name(w, FIRST_AID_KIT),
    };
    st(w).models = models;
}

/// Each frame, by the 40 m chunk Harry is in: by the door, the trunk (until Kaufmann is gone) and the birds; by the save
/// point, the save point, the hospital map (on the wall or taken), the first aid kit until taken; and there, once, west of
/// x 24 m, a sound heard anywhere (7/8 loud) with a chance a frame of sin((24 m - x) / 3) in 3.0.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    let models = st(w).models;
    if harry_in_chunk(x, 3) && harry_in_chunk(z, 3) {
        if !flag(w, KAUFMANN_GONE) {
            map::add_object(w, models.trunk, TRUNK_AT, [0; 3]);
        }
        map::add_object(w, models.birds[0], BIRDS_AT, [0; 3]);
        map::add_object(w, models.birds[1], BIRDS_AT, [0; 3]);
    }
    if in_chunk(x, 0, 0, -1, 1) && harry_in_chunk(z, 4) {
        map::add_object(w, models.save_point, SAVE_POINT_AT.0, SAVE_POINT_AT.1);
        let wall_map = if flag(w, MAP_TAKEN) { models.wall_map_taken } else { models.wall_map };
        map::add_object(w, wall_map, WALL_MAP_AT.0, WALL_MAP_AT.1);
        if !flag(w, FIRST_AID_KIT_TAKEN) {
            map::add_object(w, models.first_aid_kit, FIRST_AID_KIT_AT.0, FIRST_AID_KIT_AT.1);
        }
        if !flag(w, SOUND_HEARD) && x < q12(24.0) {
            let chance = w.random.next_15_bits() % q12(3.0);
            let past = x.wrapping_sub(q12(24.0));
            let angle = if past >= 0 { past / 3 } else { q12(24.0).wrapping_sub(x) / 3 };
            if chance < maths::sin(&w.data, angle) {
                requests::play_at(w, s, WEST_SOUND, SOUND_PLACE, q8(7.0 / 8.0), requests::ANY_DISTANCE);
                set_story_flag(w, SOUND_HEARD);
            }
        }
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

    /// The table's function 2 does nothing.
    #[test]
    fn the_events() {
        with_services(Path::new("/nonexistent"), |s| {
            for index in [2, 6] {
                let mut w = place_world();
                event(&mut w, s, index);
                assert!(!w.harry.control_disabled, "function {index} does nothing");
            }
        });
    }

    /// The talk's end: gameplay, both flags, the timeline off; steps 24 to 27 run the time 1.5 times as fast.
    #[test]
    fn the_end_of_the_talk() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            w.states.play_state = PlayState::EventCall;
            w.states.play_steps[0] = 38;
            shared::script(&mut w).time = q12(243.0);
            meet_kaufmann(&mut w, s);
            assert_eq!(w.states.play_state, PlayState::Gameplay);
            assert!(w.save.story_flag(KAUFMANN_MET) && w.save.story_flag(KAUFMANN_GONE));
            assert_eq!(shared::script(&mut w).time, -1);

            let mut w = place_world();
            w.states.play_steps[0] = 25;
            w.clock.delta_time = 136;
            shared::script(&mut w).time = q12(180.0);
            meet_kaufmann(&mut w, s);
            assert_eq!(w.clock.delta_time, 204);
        });
    }

    /// The timeline stops past its end, the true of a step that moves on when it does; exactly at it, not yet.
    #[test]
    fn the_timeline() {
        let mut w = place_world();
        w.clock.delta_time = 4096;
        shared::script(&mut w).time = q12(9.0);
        assert!(!run_timeline(&mut w, q12(1.0), q12(10.0)));
        assert_eq!(shared::script(&mut w).time, q12(10.0));
        assert!(run_timeline(&mut w, q12(1.0), q12(10.0)));
        assert_eq!(shared::script(&mut w).time, q12(10.0));
    }
}
