// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map map5_s03's own code: Norman's Motel, in the resort area.
//!
//! A crack in the floor with something glinting inside, too small to reach in; the Magnet to take, which brings the
//! Motorcycle key up out of it; the old motorcycle opened with the key and the vial in its tank, until Kaufmann comes in
//! and takes it; the diary ("September 10"), the newspaper, the shelf pushed aside. The objects: the shelf, the save
//! points, the Magnet, the common pick-ups.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! music's layers are the rule the town's shared rooms use (`maps/music.rs`).
//!
//! Facts: Version 2's maps/map5_s03.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the pick-ups' places, the voice commands).
//!
//! A bug of the original fixed (the owner's word, Nov 14): its newspaper set no flag, so the newspaper read here never
//! lay in Nowhere (maps 7_s01 and 7_s02 draw it and let it be read only with that flag). Reading it sets the flag
//! now, as the game's other read events do; listed for the owner (docs/notes/differences-from-the-original.md).

use engine::Services;

use crate::events::{self, AnimCommand, CommonPickup, ItemCommand, PictureCommand, Walker};
use crate::maps::doors;
use crate::maps::inspect;
use crate::maps::objects::in_chunk;
use crate::maps::pickups::{self, Pickup};
use crate::maps::places::resort::{self, in_x, in_z, put_harry};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::script::{self, deg, flag, next_step, q12, set_flag, set_step, step};
use crate::maps::MapState;
use crate::maths::Vector;
use crate::physics::FLAG_OBJECTS;
use crate::play::SESSION_CUTSCENE;
use crate::sound::requests;
use crate::{World, chars, harry, items, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The vial looked at in the hospital (map 3_s01), the Magnet taken, the shelf pushed, the Motorcycle key taken, the vial
/// taken by Kaufmann, Kaufmann here; the newspaper read (the flag Nowhere's newspaper needs); the three things read
/// about the drugs: the safe opened in the Indian Runner, its diary and this map's diary; the pick-ups taken.
const HOSPITAL_VIAL_SEEN: i32 = 204;
const MAGNET_TAKEN: i32 = 386;
const SHELF_PUSHED: i32 = 389;
const MOTORCYCLE_KEY_TAKEN: i32 = 390;
const VIAL_TAKEN: i32 = 391;
const SECOND_NEWSPAPER_SEEN: i32 = 393;
const KAUFMANN_HERE: i32 = 395;
const SAFE_KEY_USED: i32 = 396;
const INDIAN_RUNNER_DIARY_READ: i32 = 397;
const DIARY_READ: i32 = 398;
const DRINK_0_TAKEN: i32 = 716;
const SHELLS_TAKEN: i32 = 717;
const DRINK_1_TAKEN: i32 = 718;

// ---- Names ----------------------------------------------------------------------------------------------------------

const KAUFMANN: i32 = 38;

/// Items: the Magnet, the Motorcycle key, the vial held in the cutscene.
const MAGNET: u8 = 115;
const MOTORCYCLE_KEY: u8 = 116;
const VIAL_IN_HAND: i32 = 166;

/// The talk's tracks; the pictures of the vial, the crack, the diary and the newspaper.
const TALK_TRACK: &str = "cutscenes/GARAGE1";
const VIAL_PICTURE: i32 = 1800;
const CRACK_PICTURE: i32 = 1895;
const DIARY_PICTURE: i32 = 1819;
const NEWSPAPER_PICTURE: i32 = 1917;

/// The song as Kaufmann comes in.
const KAUFMANN_SONG: i32 = 34;

/// Map messages.
const MOTORCYCLE_KEY_LINE: i32 = 15;
const CRACK_LINE: i32 = 17;
const VIAL_LINE: i32 = 24;
const LIKE_HOSPITAL_VIAL_LINE: i32 = 26;
const DRUG_RACKET_LINE: i32 = 38;
const WASTED_TIME_LINE: i32 = 42;
const PISSED_LINE: i32 = 44;
const NEWSPAPER_LINE: i32 = 46;
const ARTICLE_LINE: i32 = 48;
const DIARY_LINE: i32 = 49;
const MAGNET_LINE: i32 = 53;
const KEY_USED_LINE: i32 = 54;
const SHELF_LINE: i32 = 66;

/// The talk's spoken lines' voice commands.
const VOICES: [u16; 15] = [4550, 4547, 4526, 4485, 4565, 4515, 4548, 4507, 4524, 4504, 4559, 4494, 4497, 4529, 4481];

/// Sounds: the key drawn up, the confirmation, the motorcycle's key and tank, the garage's door, the shelf starting and
/// scraping; the command that stops the voice.
const KEY_DRAWN_UP: i32 = 1598;
const MENU_CONFIRM: i32 = 1307;
const MOTORCYCLE_KEY_TURNS: i32 = 1597;
const TANK_OPENS: i32 = 1596;
const GARAGE_DOOR: i32 = 1595;
const SHELF_STARTS: i32 = 1520;
const SHELF_SCRAPES: i32 = 1538;
const STOP_VOICE: i32 = 19;

/// Where sounds play: the crack, the motorcycle, the garage's door.
const CRACK_PLACE: Vector = [q12(104.25), q12(0.1), q12(60.0)];
const MOTORCYCLE_PLACE: Vector = [q12(101.706), q12(-0.889), q12(19.7684)];
const GARAGE_DOOR_PLACE: Vector = [q12(103.0), q12(-1.2), q12(17.6)];

/// The scene's track names.
const KAUFMANN_TRACK: &[u8] = b"KAU";
const LIGHT_TRACK: &[u8] = b"LIGHT";
const LIGHT_TARGET_TRACK: &[u8] = b"L_INT";

/// The shelf, its model; the Magnet.
const SHELF_NAME: &str = "MOVACHES";
const SHELF_AT: Vector = [q12(104.2225), q12(-0.1683), q12(60.0667)];
const MAGNET_NAME: &str = "MAG_HIDE";
const MAGNET_AT: (Vector, [i16; 3]) = ([q12(61.1727), q12(0.43), q12(18.6243)], [0, deg(60.3), 0]);
/// The save point's two places.
const SAVE_POINTS: [(Vector, [i16; 3]); 2] = [
    ([q12(58.1048), q12(-0.9), q12(62.5574)], [0, deg(17.41), 0]),
    ([q12(57.905), q12(-0.9), q12(22.5574)], [0, deg(17.41), 0]),
];
/// The common pick-ups lying about: place, turn (the file's).
const PICKUP_PLACES: [(Vector, [i16; 3]); 3] = [
    ([421314, -3686, 258457], [0, 261, 0]),
    ([412672, -4423, 85770], [0, 273, 0]),
    ([410173, -2703, 84746], [0, 386, 0]),
];
/// The pick-ups' map points.
const PICKUPS: [Pickup; 3] = [
    Pickup { point: 37, kind: CommonPickup::HealthDrink, flag: DRINK_0_TAKEN },
    Pickup { point: 38, kind: CommonPickup::ShotgunShells, flag: SHELLS_TAKEN },
    Pickup { point: 39, kind: CommonPickup::HealthDrink, flag: DRINK_1_TAKEN },
];

/// The characters on this place: Kaufmann (kinds 38, 39).
const CHARACTERS: &[(i32, chars::Update)] = &[(KAUFMANN, chars::Update::Kaufmann), (39, chars::Update::Kaufmann)];

// ---- The place's state ----------------------------------------------------------------------------------------------

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The vial's picture's read.
    pub vial_read: Option<u32>,
    /// The talk's timeline (4096ths of a keyframe), or -1: none.
    pub talk_time: i32,
    pub voice_line: u8,
    pub scrape_loudness: i16,
    pub shelf_z: i32,
    pub shelf_model: usize,
    pub save_point_model: usize,
    pub magnet_model: usize,
    pub common_models: [usize; 6],
}

/// The place's name.
pub const NAME: &str = "map5_s03";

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

crate::place_state!(Map5S03);

// ---- Waits for the file queue -----------------------------------------------------------------------------------

const WAIT_LOADS: u32 = 1;

/// The tick resumed in the talk's wait: the rest of the step and of the function.
fn resume(w: &mut World, s: &mut Services<'_>) -> bool {
    let Some(_) = script::resume_wait(w, s) else { return false };
    skip_tail(w);
    follow_track(w);
    true
}

/// The rest of the skip's step after its wait.
fn skip_tail(w: &mut World) {
    script::back_to_auto(w, true);
    script::fade(w, events::FADE_START, false, events::FADE_BLACK);
    st(w).talk_time = q12(122.0);
    next_step(w);
}

// ---- The event functions ---------------------------------------------------------------------------------------------

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => doors::unlocked(w, s),
        3 => pickups::take_pickup(w, s, &PICKUPS),
        4 => draw_key_up_with_magnet(w, s),
        5 => look_into_crack(w, s),
        6 => read_diary(w, s),
        7 => events::take_item(w, s, MAGNET, 1, MAGNET_TAKEN, MAGNET_LINE),
        8 => open_motorcycle(w, s),
        9 => read_newspaper(w, s),
        10 => push_shelf(w, s),
        _ => {}
    }
}

/// The newspaper, "Newspaper." and the article over its picture, dimmed; the newspaper read. The original set no flag
/// here (its bug, fixed): flag 393 is the one Nowhere's newspaper needs (maps 7_s01 and 7_s02's tables and objects).
fn read_newspaper(w: &mut World, s: &mut Services<'_>) {
    inspect::show_messages_over_dimmed_picture(w, s, NEWSPAPER_PICTURE, 0, 0, NEWSPAPER_LINE, ARTICLE_LINE);
    set_flag(w, SECOND_NEWSPAPER_SEEN);
}

/// The diary, "September 10 ..." over its picture (the screen out over 2.5 s, back over 2 s); the diary read.
fn read_diary(w: &mut World, s: &mut Services<'_>) {
    inspect::show_message_over_picture(w, s, DIARY_PICTURE, q12(2.5), q12(2.0), DIARY_LINE);
    set_flag(w, DIARY_READ);
}

/// The Magnet used on the crack: the key's model loads, the screen fades out and Harry is put at the crack; he lowers the
/// Magnet, 3.8 s, he holds still and the key comes up; the key turns on screen with "I've got a Motorcycle key."; Harry
/// finishes the animation. Then Harry free, the camera back, the Magnet given up for the key, the screen faded in.
fn draw_key_up_with_magnet(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::item_command(w, s, ItemCommand::ReadModel, MOTORCYCLE_KEY, 0, false);
                script::fade(w, events::FADE_START, true, events::FADE_SCREEN_BORDERS);
                put_harry(w, q12(103.64), q12(59.49), deg(51.0));
                resort::cut_to(w, [q12(103.54), q12(-2.91), q12(59.2)], [q12(104.65), q12(0.72), q12(60.44)]);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 | 3 => {
            if s0 == 2 {
                script::animate(w, Walker::Harry, 187);
                next_step(w);
            }
            events::wait(w, q12(3.8), false);
        }
        4 | 5 => {
            if s0 == 4 {
                events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
                resort::sound_at(w, s, KEY_DRAWN_UP, CRACK_PLACE);
                next_step(w);
            }
            events::item_command(w, s, ItemCommand::AwaitModel, MOTORCYCLE_KEY, 0, false);
        }
        6 => {
            if items::picked_up::animate(w) {
                script::say(w, s, MOTORCYCLE_KEY_LINE);
                if step(w) != 6 {
                    requests::request(w, s, MENU_CONFIRM);
                }
            }
        }
        7 => events::unlock_and_play_to_end(w, Walker::Harry),
        _ => {
            script::back_to_play(w, s, 0);
            script::back_to_auto(w, true);
            items::inventory::remove(w, MAGNET, 1);
            events::item_command(w, s, ItemCommand::Add, MOTORCYCLE_KEY, 1, false);
            set_flag(w, MOTORCYCLE_KEY_TAKEN);
            script::fade(w, events::FADE_START, false, events::FADE_SCREEN_BORDERS);
        }
    }
}

/// The crack: Harry stops (its picture loading) and bends down; the screen fades out, the picture comes up with the
/// message over it, then back to the room; Harry stands up and is free.
fn look_into_crack(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::picture(w, s, PictureCommand::Read, CRACK_PICTURE, false);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, pickups::BEND_DOWN),
        3 => script::fade_auto(w, true),
        4 => events::picture(w, s, PictureCommand::AwaitRead, 0, false),
        5 => {
            script::fade_auto(w, false);
            events::picture(w, s, PictureCommand::Draw, 0, false);
        }
        6 => {
            script::say(w, s, CRACK_LINE);
            events::picture(w, s, PictureCommand::Draw, 0, false);
        }
        7 => {
            script::fade_auto(w, false);
            events::picture(w, s, PictureCommand::Draw, 0, false);
        }
        8 => script::fade_auto(w, false),
        9 => events::play_to_end(w, Walker::Harry, pickups::STAND_UP),
        _ => script::back_to_play(w, s, 0),
    }
}

/// The shelf: Harry stops, "Do you want to push the shelf?"; no: Harry free. Yes: the screen fades out, Harry pushes the
/// shelf (state 105), the shelf moves on 0.14 m a second, the scraping louder until the shelf is past z 60.35 m, then
/// quieter while the screen fades out, the shelf stopped at 60.44 m. Then the shelf pushed, Harry free, the camera back.
fn push_shelf(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => script::ask(w, s, SHELF_LINE, 4, 3),
        3 => script::back_to_play(w, s, 0),
        4..=6 => {
            if s0 == 4 {
                script::fade(w, events::FADE_START, true, events::FADE_SCREEN_BORDERS);
                put_harry(w, q12(104.17), q12(59.5), 0);
                resort::cut_to(w, [q12(102.07), q12(-1.42), q12(58.77)], [q12(105.14), q12(0.37), q12(60.61)]);
                script::animate(w, Walker::Harry, 105);
                requests::request(w, s, SHELF_STARTS);
                next_step(w);
            }
            let dt = w.clock.delta_time;
            let advance = crate::maths::mul_fixed(dt, q12(0.14));
            w.harry.position[2] = w.harry.position[2].wrapping_add(advance);
            let state = st(w);
            state.shelf_z = state.shelf_z.wrapping_add(advance);
            let loudness = state.scrape_loudness as i32;
            let change = dt.wrapping_mul(2);
            if step(w) == 5 {
                if st(w).shelf_z > q12(60.35) {
                    set_step(w, 6);
                }
                st(w).scrape_loudness = loudness.wrapping_add(change).min(q12(1.0)) as i16;
            } else {
                let z = st(w).shelf_z;
                if z > q12(60.44) {
                    let past = z.wrapping_sub(q12(60.44));
                    w.harry.position[2] = w.harry.position[2].wrapping_sub(past);
                    st(w).shelf_z = z.wrapping_sub(past);
                }
                st(w).scrape_loudness = if loudness.wrapping_sub(change) >= 0 { loudness.wrapping_sub(change) as i16 } else { 0 };
                script::fade_auto(w, true);
            }
            let z = st(w).shelf_z;
            let loudness = (st(w).scrape_loudness as i32) >> 5;
            requests::update_with_falloff(w, s, SHELF_SCRAPES, [SHELF_AT[0], SHELF_AT[1], z], loudness, q12(12.0), 0);
        }
        _ => {
            set_flag(w, SHELF_PUSHED);
            script::fade(w, events::FADE_START, false, events::FADE_SCREEN_BORDERS);
            script::fade(w, events::FADE_START, false, events::FADE_BLACK);
            script::back_to_play(w, s, 1);
            script::back_to_auto(w, true);
            requests::stop(w, s, SHELF_STARTS);
        }
    }
}

// ---- The motorcycle and Kaufmann ------------------------------------------------------------------------------------

/// The talk's spoken line.
fn speak(w: &mut World, s: &mut Services<'_>, line: i32) {
    let voice = st(w).voice_line;
    let after = events::show_spoken_message(w, s, line, &VOICES, voice);
    st(w).voice_line = after;
}

/// The talk's timeline moved on at 10 keyframes a second, held at the end.
fn advance(w: &mut World, start: i32, end: i32, then_next: bool) {
    let time = st(w).talk_time;
    let time = events::advance_cutscene_timer(w, time, q12(10.0), q12(start as f32), q12(end as f32), true, then_next);
    st(w).talk_time = time;
}

/// The Motorcycle key used on the motorcycle: the vial, Kaufmann comes in and takes it; see the file's header. Steps as
/// the game's.
fn open_motorcycle(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 14 && step(w) < 29 && script::skip_pressed(w) {
        set_step(w, 32);
    }
    let s0 = step(w);
    let kaufmann = Walker::Character(0);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                let state = st(w);
                state.voice_line = 0;
                state.talk_time = -1;
                resort::show_held_item(w, false);
                harry::empty_hand(w);
                resort::hold(w, VIAL_IN_HAND);
                let name = w.data.record_name(VIAL_PICTURE);
                let read = w.files.request_picture(s.loads, &name);
                st(w).vial_read = Some(read);
                script::read_track(w, s, TALK_TRACK);
                chars::free_models(w, s);
                chars::load_model(w, s, KAUFMANN);
                resort::sound_at(w, s, MOTORCYCLE_KEY_TURNS, MOTORCYCLE_PLACE);
                next_step(w);
            }
            script::say(w, s, KEY_USED_LINE);
        }
        2 => script::fade_auto(w, true),
        3 | 4 => {
            if s0 == 3 {
                resort::sound_at(w, s, TANK_OPENS, MOTORCYCLE_PLACE);
                next_step(w);
            }
            let read = st(w).vial_read;
            if read.is_none_or(|n| w.files.is_done(n)) {
                next_step(w);
                resort::show_held_item(w, true);
            }
        }
        5 => {
            draw_vial(w, s);
            script::fade_auto(w, false);
        }
        6 => {
            draw_vial(w, s);
            script::say(w, s, VIAL_LINE);
            if step(w) != 6 && !flag(w, HOSPITAL_VIAL_SEEN) {
                set_step(w, 8);
            }
        }
        7 => {
            draw_vial(w, s);
            script::say(w, s, LIKE_HOSPITAL_VIAL_LINE);
        }
        8 => {
            script::fade_auto(w, true);
            draw_vial(w, s);
        }
        9 | 10 => {
            if s0 == 9 {
                chars::finish_loads(w, s);
                script::take_track(w, s);
                next_step(w);
            }
            requests::crossfade_to(w, s, KAUFMANN_SONG);
        }
        11 => {
            w.events.borders.step = events::BORDERS_SHOWN;
            w.play.session_flags |= SESSION_CUTSCENE;
            w.environment.flare_off = true;
            resort::light_off_harry(w);
            st(w).talk_time = 0;
            script::animate(w, Walker::Harry, 159);
            next_step(w);
        }
        12 => {
            script::fade_auto(w, false);
            events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
        }
        13 | 14 => {
            if s0 == 13 {
                chars::spawn(w, KAUFMANN, 0, q12(140.5), q12(23.0), 0, 3);
                resort::sound_at(w, s, GARAGE_DOOR, GARAGE_DOOR_PLACE);
                events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
                set_flag(w, KAUFMANN_HERE);
                next_step(w);
            }
            advance(w, 0, 17, true);
            if let Some(c) = w.chars.list.get_mut(0) {
                c.anim.unlocked = false;
            }
        }
        15 => {
            events::play_to_end(w, kaufmann, 16);
            if let Some(c) = w.chars.list.get_mut(0) {
                c.anim.unlocked = true;
            }
            advance(w, 18, 38, false);
        }
        16 => {
            speak(w, s, 27);
            advance(w, 18, 38, false);
        }
        17 | 18 => {
            if s0 == 17 {
                script::animate(w, Walker::Harry, 169);
                script::animate(w, kaufmann, 15);
                next_step(w);
            }
            advance(w, 39, 75, true);
        }
        19 | 20 => {
            if s0 == 19 {
                script::animate(w, Walker::Harry, 51);
                script::animate(w, kaufmann, 5);
                resort::show_held_item(w, false);
                st(w).talk_time = q12(76.0);
                next_step(w);
            }
            speak(w, s, 29);
        }
        21 => {
            speak(w, s, 32);
            st(w).talk_time = q12(77.0);
        }
        22 => {
            st(w).talk_time = q12(78.0);
            speak(w, s, 36);
        }
        23 | 24 => {
            if s0 == 23 {
                script::animate(w, Walker::Harry, 72);
                next_step(w);
            }
            advance(w, 78, 98, true);
        }
        25 | 26 => {
            if s0 == 25 {
                script::animate(w, kaufmann, 1);
                harry::restore_weapon(w);
                resort::hold_last_weapon(w);
                harry::empty_hand(w);
                next_step(w);
            }
            advance(w, 99, 121, true);
        }
        27 | 28 => {
            if s0 == 27 {
                chars::despawn(w, 0);
                resort::sound_at(w, s, GARAGE_DOOR, GARAGE_DOOR_PLACE);
                script::clear_flag(w, KAUFMANN_HERE);
                st(w).talk_time = q12(122.0);
                next_step(w);
            }
            let all_read = flag(w, SAFE_KEY_USED) && flag(w, INDIAN_RUNNER_DIARY_READ) && flag(w, DIARY_READ);
            script::say(w, s, if all_read { DRUG_RACKET_LINE } else { PISSED_LINE });
        }
        29 | 30 => {
            if s0 == 29 {
                script::back_to_auto(w, true);
                st(w).talk_time = -1;
                harry::restore_weapon(w);
                resort::show_held_item(w, true);
                w.environment.flare_off = false;
                resort::light_on_chest(w);
                next_step(w);
            }
            script::say(w, s, WASTED_TIME_LINE);
        }
        31 => crate::end_play_steps(w),
        32 => script::fade_auto(w, true),
        33 => {
            harry::restore_weapon(w);
            resort::hold_last_weapon(w);
            chars::despawn(w, 0);
            if !script::begin_wait(w, s, WAIT_LOADS) {
                return;
            }
            skip_tail(w);
        }
        _ => {
            script::back_to_play(w, s, 0);
            script::back_to_auto(w, true);
            set_flag(w, VIAL_TAKEN);
            script::fade(w, events::FADE_START, false, events::FADE_SCREEN_BORDERS);
            st(w).talk_time = -1;
            w.environment.flare_off = false;
            resort::light_on_chest(w);
            requests::request(w, s, STOP_VOICE);
            harry::restore_weapon(w);
            resort::show_held_item(w, true);
        }
    }
    follow_track(w);
}

/// The vial's picture drawn whole over the 3D picture, the music paused meanwhile.
fn draw_vial(w: &mut World, s: &mut Services<'_>) {
    let read = st(w).vial_read;
    events::draw_read_picture(w, s, read);
}

/// While the timeline runs Harry, Kaufmann, the camera and the light follow the track.
fn follow_track(w: &mut World) {
    let time = st(w).talk_time;
    if time < 0 {
        return;
    }
    script::harry_on_track(w, time);
    script::character_on_track(w, 0, KAUFMANN_TRACK, time);
    script::camera_on_track(w, time);
    script::light_on_track(w, LIGHT_TRACK, LIGHT_TARGET_TRACK, time);
}

// ---- World objects ---------------------------------------------------------------------------------------------------

/// The place's objects named and placed.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let shelf_model = map::set_model_name(w, SHELF_NAME);
    let save_point_model = map::set_model_name(w, resort::SAVE_POINT);
    let magnet_model = map::set_model_name(w, MAGNET_NAME);
    let common_models = resort::name_common(w);
    let state = st(w);
    state.shelf_model = shelf_model;
    state.save_point_model = save_point_model;
    state.magnet_model = magnet_model;
    state.common_models = common_models;
    state.shelf_z = SHELF_AT[2];
    state.scrape_loudness = 0;
    state.talk_time = -1;
}

/// Each frame by where Harry is: the shelf (solid until pushed), the save points, the Magnet until taken, the pick-ups
/// not taken; the collision triggers cleared and the shelf's set.
pub fn update_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let z_first = in_chunk(w.harry.position[2], 0, 0, -1, 1);
    let (save_point, shelf, magnet, common) = {
        let state = st(w);
        (state.save_point_model, state.shelf_model, state.magnet_model, state.common_models)
    };
    let mut triggers = 0u16;
    if in_x(w, 3) && in_z(w, 2) {
        if flag(w, SHELF_PUSHED) {
            // 60.4453 m, where the push leaves it.
            st(w).shelf_z = 0x3C720;
        } else {
            triggers = FLAG_OBJECTS;
        }
        let z = st(w).shelf_z;
        map::add_object(w, shelf, [SHELF_AT[0], SHELF_AT[1], z], [0, 0, 0]);
    } else {
        w.map.physics.clear_flag_bits(0xFFFF);
    }
    if in_x(w, 2) && in_z(w, 2) {
        map::add_object(w, save_point, SAVE_POINTS[0].0, SAVE_POINTS[0].1);
    }
    if in_x(w, 2) && z_first {
        map::add_object(w, save_point, SAVE_POINTS[1].0, SAVE_POINTS[1].1);
        if !flag(w, MAGNET_TAKEN) {
            map::add_object(w, magnet, MAGNET_AT.0, MAGNET_AT.1);
        }
    }
    let pickup = |w: &mut World, model: usize, place: usize, taken: i32| {
        if !flag(w, taken) {
            map::add_one_of(w, model, place, PICKUP_PLACES[place].0, PICKUP_PLACES[place].1);
        }
    };
    if in_x(w, 3) && in_z(w, 2) {
        pickup(w, common[1], 0, DRINK_0_TAKEN);
    }
    if in_x(w, 3) && z_first {
        pickup(w, common[5], 1, SHELLS_TAKEN);
        pickup(w, common[1], 2, DRINK_1_TAKEN);
    }
    w.map.physics.clear_flag_bits(0xFFFF);
    w.map.physics.set_flag_bits(triggers);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::records::maps::Map;

    fn motel() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w
    }

    /// The event table of the file names no unknown index: functions past the last do nothing.
    #[test]
    fn functions_past_the_end_do_nothing() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = motel();
            event(&mut w, s, 11);
            assert!(!w.harry.control_disabled);
        });
    }

    /// The newspaper read (event 9) sets the flag Nowhere's newspaper needs (the original's bug fixed).
    #[test]
    fn newspaper_sets_its_flag() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = motel();
            assert!(!flag(&w, SECOND_NEWSPAPER_SEEN));
            event(&mut w, s, 9);
            assert!(flag(&w, SECOND_NEWSPAPER_SEEN));
        });
    }

    /// The shelf, its objects' models named once; its place is the file's.
    #[test]
    fn objects_placed() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = motel();
            init_world_objects(&mut w, s);
            assert_eq!(st(&mut w).shelf_z, SHELF_AT[2]);
            assert_eq!(st(&mut w).talk_time, -1);
        });
    }
}
