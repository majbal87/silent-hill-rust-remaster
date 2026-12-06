// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map1_s06: after Split Head, the school in the fog.
//!
//! Harry wakes up in the boiler room ("Where am I?"), a sound in the air that fades once he is far enough from it; the
//! K. Gordon key lies by the boiler's switch. The teachers' list gives K. Gordon's address, which goes on the map. Leaving,
//! Harry hears a church bell, and the town map shows the church circled. The save point, the picture of a door and the
//! school map are where they were.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map1_s06.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the voices). The room's music is
//! `maps::music`'s (`school_after`).
//!
//! Left out, with who decided it (GUARD.md question 3, the console's): the drive's seek before the town map's picture.
//!
//! The file's table of event functions, by their place in it:
//!     0: map1_s01::door_jammed,map4_s01::door_jammed
//!     1: map1_s01::door_locked
//!     2: map1_s01::door_unlocked
//!     3: map1_s06::empty_event
//!     4: map1_s06::wake_in_boiler_room
//!     5: map1_s06::take_k_gordon_key
//!     6: map1_s06::church_bell
//!     7: map1_s06::read_teachers_list
//!     8: map1_s06::take_school_map,map2_s00::take_town_map,map2_s04::take_shopping_district_map,map3_s00::take_hospital_map,map3_s06::take_hospital_map,map5_s00::take_sewer_map,map5_s01::take_resort_map,map6_s03::take_sewer_map

use engine::Services;

use crate::effects::snow_maps::SnowMap;
use crate::events::{self, BORDERS_SHOWN, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START, FADE_WAIT, ItemCommand, Walker};
use crate::maps::doors;
use crate::maps::inspect;
use crate::maps::objects;
use crate::maps::pickups::{self, BEND_DOWN, STAND_UP};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_auto, back_to_play, deg, fade_auto, flag, next_step, q12, say, set_step, step};
use crate::maps::{MapState, clear_story_flag};
use crate::maths::{self, Vector};
use crate::screens::paper_map::{self, Links, ONE_MARK, SET_MARKS};
use crate::sound::{self, requests};
use crate::{World, camera, chars, environment, fade, harry, items, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// Harry woke up (the sound in the air starts); he got as far as x 80-120 m, z 0-40 m (the sound fades); the waking over.
const WOKEN: i32 = 143;
const FAR_FROM_BOILER: i32 = 142;
const WAKING_OVER: i32 = 134;
/// The K. Gordon key taken; the school map taken; the church marked.
const KEY_TAKEN: i32 = 137;
const SCHOOL_MAP_TAKEN: i32 = 67;
const CHURCH_MARKED: i32 = 136;
/// Marks on the town map: the church's circle, the school's circle and its check, K. Gordon's dot and sign.
const CHURCH_CIRCLE: i32 = 926;
const SCHOOL_CIRCLE: i32 = 930;
const SCHOOL_CHECK: i32 = 931;
const K_GORDON_DOT: i32 = 932;

// ---- The code's own values, read from the place's file ---------------------------------------------------------------

/// The voices of the waking's spoken messages.
const VOICES: [u16; 2] = [4165, 4168];
/// The boiler's switch (unturned), the K. Gordon key, the save point, the picture of a door, the school map.
const SWITCH: (&str, Vector) = ("REDX_HID", [q12(20.4568), q12(-0.8345), q12(-17.97)]);
const KEY_OBJECT: (&str, Vector, [i16; 3]) = ("KEY_HIDE", [q12(20.9021), q12(-0.002), q12(-17.26)], [0, deg(-37.45), 0]);
const SAVE_POINT: (&str, Vector, [i16; 3]) = ("PAD_NEAR", [q12(61.8531), q12(-0.805), q12(140.61)], [0, deg(92.9), 0]);
const DOOR_PICTURE: (&str, Vector, [i16; 3]) = ("PICT00_H", [q12(133.294), q12(-0.8614), q12(19.04)], [0, deg(162.6), 0]);
const SCHOOL_MAP_OBJECT: (&str, Vector, [i16; 3]) = ("MAP_HIDE", [q12(96.9405), q12(-0.3365), q12(21.092)], [0, deg(66.8), 0]);

/// The teachers' list; the paper maps: the town's and the school's picked up here, and its question.
const TEACHERS_LIST: i32 = 1938;
const TOWN_PAPER_MAP: i32 = 1;
const SCHOOL_PAPER_MAP: i32 = 6;
const SCHOOL_MAP_MESSAGE: i32 = 27;

/// The K. Gordon key.
const K_GORDON_KEY: u8 = 71;
/// Sounds: the one map1_s00 plays, stopped here before the waking; the sound in the air; the sound task after a skip.
const MAP1_S00_SOUND: i32 = 1359;
const AIR_SOUND: i32 = 1480;
const TASK_19: i32 = 19;

/// The chunk from 0 either way, as the game's pair names it.
const FIRST: (i32, i32, i32, i32) = (0, 0, -1, 1);

/// The town map's scale in the church bell's scene (half), how far it scrolls, its height.
const HALF: u16 = 2048;
const MAP_SCROLL_END: u16 = 122;
const MAP_Y: u16 = 120;

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (14, chars::Update::SplitHead),
];

/// The objects' models, by their number among the world objects'.
#[derive(Clone, Copy, Debug, Default)]
pub struct Models {
    switch: usize,
    key: usize,
    save_point: usize,
    door_picture: usize,
    school_map: usize,
}

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The spoken line's state in the waking.
    pub spoken_line: u8,
    /// Whether the boiler room's lights are set; whether the sound in the air plays; its level; its stereo balance, moving
    /// toward where it should be.
    pub boiler_room_lit: bool,
    pub sound_on: bool,
    pub sound_level: i16,
    pub sound_balance: i8,
    pub sound_balance_target: i8,
    /// The church bell's scene: the town map's scroll, the paper map Harry had, the church's circle fading in, skipped
    /// while the map shows.
    pub map_scroll: u8,
    pub paper_map_before: u8,
    pub circle_shade: u8,
    pub map_skipped: bool,
    pub models: Models,
}

/// The place's name.
pub const NAME: &str = "map1_s06";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    spawn: Some(camera_after_waking as Hook),
    snow_and_rain: Some(SnowMap::Map1S06),
    event: Some(event),
    waits_for_loads: Some(shared::waits_for_loads),
    resume: Some(shared::resume),
    characters: CHARACTERS,
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map1S06(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map1S06(_)) {
        w.maps = MapState::Map1S06(Box::default());
    }
    match &mut w.maps {
        MapState::Map1S06(state) => state,
        _ => unreachable!(),
    }
}

/// The place's event function `index` (its place in the file's list; 3 no event of the table calls).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => doors::unlocked(w, s),
        4 => wake_in_boiler_room(w, s),
        5 => take_k_gordon_key(w, s),
        6 => church_bell(w, s),
        7 => read_teachers_list(w, s),
        8 => take_school_map(w, s),
        _ => {}
    }
}

// ---- Waking up ------------------------------------------------------------------------------------------------------

/// Harry lying down by the boiler (facing south, hidden).
fn lay_harry_down(w: &mut World) {
    w.harry.position[0] = q12(21.55);
    w.harry.position[2] = q12(-14.6);
    w.harry.rotation[1] = deg(180.0);
    w.harry.anim.visible = false;
}

/// Harry standing by the boiler (facing south).
fn stand_harry_up(w: &mut World) {
    w.harry.position[0] = q12(21.45);
    w.harry.position[2] = q12(-15.26);
    w.harry.rotation[1] = deg(180.0);
}

/// The camera on Harry standing.
fn camera_on_harry_standing(w: &mut World) {
    events::move_camera(w, None, q12(22.11), q12(-5.18), q12(-20.45), 0, 0, 0, 0, true);
    events::look_camera(w, None, q12(21.24), q12(-2.4), q12(-17.71), 0, 0, 0, 0, true);
}

/// Spoken message `message` of the waking.
fn spoken(w: &mut World, s: &mut Services<'_>, message: i32) {
    let line = st(w).spoken_line;
    let after = events::show_spoken_message(w, s, message, &VOICES, line);
    st(w).spoken_line = after;
}

/// Harry wakes up in the boiler room: in the dark (presets 19 and 4, the flashlight off) the screen fades in once the
/// ambience starts; "..." and "What was that...?" (spoken); the sound in the air starts and rises while he waits 1.5 s;
/// "Who in the hell was that?"; then he stands, the flashlight comes on, "Where am I?..." and a 2 s wait. Skippable from
/// the third step to the twelfth: the screen fades out, the sound task, and he is put standing with the flashlight on,
/// the sound at 0.15. At the end the waking is over, the lights set (presets 7 and 4), the camera automatic, the screen
/// fading in, Harry free, and the game saves itself.
fn wake_in_boiler_room(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 3 && step(w) < 13 && shared::skip_pressed(w) {
        set_step(w, 14);
    }
    let s0 = step(w);
    match s0 {
        0..=2 => {
            if s0 == 0 {
                harry::freeze(w, s);
                environment::set_presets(w, 19, 4);
                w.events.borders.step = BORDERS_SHOWN;
                st(w).spoken_line = 0;
                lay_harry_down(w);
                events::move_camera(w, None, q12(22.47), q12(-3.43), q12(-12.94), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(21.59), q12(-1.52), q12(-16.34), 0, 0, 0, 0, true);
                w.environment.flashlight_off(&mut w.save.item_toggles);
                events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(1.0), false);
                next_step(w);
            }
            if s0 <= 1 {
                if sound::ambience::start(w, s) != 0 {
                    return;
                }
                next_step(w);
            }
            events::screen_fade(w, FADE_WAIT, false, FADE_BLACK, 0, false);
        }
        3 => spoken(w, s, 15),
        4 | 5 => {
            if s0 == 4 {
                w.save.set_story_flag(WOKEN);
                next_step(w);
            }
            events::wait(w, q12(1.5), false);
            let delta_time = w.clock.delta_time;
            let state = st(w);
            state.sound_level = state.sound_level.wrapping_add(maths::mul_fixed(delta_time, q12(0.1)) as i16);
        }
        6 => spoken(w, s, 17),
        7 | 8 => {
            if s0 == 7 {
                stand_harry_up(w);
                w.harry.anim.visible = true;
                camera_on_harry_standing(w);
                next_step(w);
            }
            events::wait(w, q12(1.0), false);
        }
        9 | 10 => {
            if s0 == 9 {
                w.environment.flashlight_on(&mut w.save.item_toggles);
                next_step(w);
            }
            events::wait(w, q12(1.0), false);
        }
        11 => say(w, s, 28),
        12 => events::wait(w, q12(2.0), false),
        13 => crate::end_play_steps(w),
        14 => fade_auto(w, true),
        15 => {
            requests::request(w, s, TASK_19);
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            stand_harry_up(w);
            camera_on_harry_standing(w);
            w.harry.anim.visible = true;
            w.environment.flashlight_on(&mut w.save.item_toggles);
            w.save.set_story_flag(WOKEN);
            st(w).sound_level = q12(0.15) as i16;
            next_step(w);
        }
        _ => {
            w.save.set_story_flag(WAKING_OVER);
            environment::set_presets(w, 7, 4);
            back_to_auto(w, false);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            back_to_play(w, s, 0);
            crate::saves::autosave(w);
        }
    }
}

/// After the place loads with Harry standing where the waking leaves him, the camera is put over him (and run once)
/// before the automatic camera takes over. The place's spawn event (its file's table names it there, as the room's
/// characters spawn), not a step of every frame: right after the waking the camera keeps moving on its own.
fn camera_after_waking(w: &mut World, s: &mut Services<'_>) {
    if w.harry.position[0] == q12(21.45) && w.harry.position[2] == q12(-15.26) {
        events::move_camera(w, None, q12(21.69), q12(-2.38), q12(-19.16), 0, 0, 0, 0, true);
        events::look_camera(w, None, q12(21.08), q12(-0.45), q12(-15.71), 0, 0, 0, 0, true);
        camera::follow_harry(w, s);
        back_to_auto(w, false);
    }
}

// ---- The K. Gordon key and the teachers' list -----------------------------------------------------------------------

/// The K. Gordon key by the boiler's switch: Harry stops while its model loads, bends down, it turns on screen with "There
/// is a K. Gordon key. Take it?" (its flag set while asked, cleared again on no); yes adds it. Harry stands up and is
/// free.
fn take_k_gordon_key(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::item_command(w, s, ItemCommand::ReadModel, K_GORDON_KEY, 0, false);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, BEND_DOWN),
        3 => events::item_command(w, s, ItemCommand::AwaitModel, K_GORDON_KEY, 0, false),
        4 => {
            w.save.set_story_flag(KEY_TAKEN);
            if items::picked_up::animate(w) {
                events::show_message(w, s, true, 18, 5, 6, 0, false);
            }
        }
        5 => {
            events::item_command(w, s, ItemCommand::Add, K_GORDON_KEY, 1, false);
            set_step(w, 7);
        }
        6 | 7 => {
            if s0 == 6 {
                clear_story_flag(w, KEY_TAKEN);
                next_step(w);
            }
            events::play_to_end(w, Walker::Harry, STAND_UP);
        }
        _ => back_to_play(w, s, 0),
    }
}

/// The teachers' list (its picture at 7/16 brightness): with the K. Gordon key, his address goes on the map.
fn read_teachers_list(w: &mut World, s: &mut Services<'_>) {
    w.events.pictures.level = Some(112);
    if flag(w, KEY_TAKEN) {
        inspect::show_message_over_picture(w, s, TEACHERS_LIST, 0, 0, 25);
        w.save.set_story_flag(K_GORDON_DOT);
    } else {
        inspect::show_message_over_picture(w, s, TEACHERS_LIST, 0, 0, 24);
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

// ---- The church bell ------------------------------------------------------------------------------------------------

/// The town map at half size, scrolled `scroll_x` pixels, and the marks on it.
fn draw_town_map(w: &mut World, links: &mut Links, scroll_x: u16) {
    paper_map::draw_map(w, links, scroll_x, MAP_Y, HALF);
    paper_map::draw_harry(w, links, TOWN_PAPER_MAP, scroll_x, MAP_Y, HALF);
    paper_map::draw_markings(w, links, SET_MARKS, TOWN_PAPER_MAP, 0, 0, scroll_x, MAP_Y, HALF);
}

/// The town map drawn at `scroll_x`, and the church's circle at `shade` (none: `None`).
fn draw_map_and_circle(w: &mut World, s: &mut Services<'_>, scroll_x: u16, shade: Option<i32>) {
    let mut links = Links::default();
    draw_town_map(w, &mut links, scroll_x);
    if let Some(shade) = shade {
        paper_map::draw_markings(w, &mut links, ONE_MARK, TOWN_PAPER_MAP, CHURCH_CIRCLE, shade, MAP_SCROLL_END, MAP_Y, HALF);
    }
    links.flush(s.canvas);
}

/// The church bell: Harry put at (109.2, 43.2) with the borders up, the screen fading in at the default speed; "I hear a
/// ... A church bell, maybe?"; the town map loads (paper map 1 shown in place of his own), fades in, scrolls 122 pixels
/// after 0.6 s, and after another 0.6 s the church's circle fades in; enter or cancel (or 1.5 s) goes on. Skippable before
/// the map (straight to fading out) and while it shows (a fade out, then the map unloads). At the end the screen fades in,
/// the camera is automatic, his own paper map back, Harry free, and the church marked on the map.
fn church_bell(w: &mut World, s: &mut Services<'_>) {
    const SKIP: i32 = 14;
    let before_map = |w: &World| step(w) > 0 && step(w) < 6;
    let on_map = |w: &mut World| !st(w).map_skipped && step(w) > 6 && step(w) < 12;
    if (before_map(w) || on_map(w)) && shared::skip_pressed(w) {
        if before_map(w) {
            set_step(w, SKIP);
        }
        if on_map(w) {
            st(w).map_skipped = true;
            events::screen_fade(w, FADE_START, true, FADE_BLACK, 0, false);
        }
    }
    if st(w).map_skipped && fade::faded_out(w) {
        st(w).map_skipped = false;
        set_step(w, 13);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                fade::fade_in_default_speed(w);
                w.events.borders.step = BORDERS_SHOWN;
                w.harry.position[0] = q12(109.2);
                w.harry.position[2] = q12(43.2);
                w.harry.rotation[1] = q12(0.4553) as i16;
                let before = w.save.paper_map;
                st(w).paper_map_before = before;
                w.save.paper_map = TOWN_PAPER_MAP as u8;
                st(w).map_skipped = false;
                events::move_camera(w, None, q12(106.5799), q12(-3.6199), q12(45.23), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(109.19), q12(-1.3699), q12(43.2), 0, 0, 0, 0, true);
                next_step(w);
            }
            events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, q12(1.0), false);
        }
        2 => events::wait(w, q12(1.0), false),
        3 => say(w, s, 22),
        4 | 5 => {
            if s0 == 4 {
                next_step(w);
            }
            fade_auto(w, true);
        }
        6 | 7 => {
            if s0 == 6 {
                paper_map::read_map_picture(w, s, TOWN_PAPER_MAP);
                paper_map::read_markings(w, s, TOWN_PAPER_MAP);
                fade::init_screen(w, s.canvas, paper_map::MAP_SCREEN);
                let state = st(w);
                state.map_scroll = 0;
                state.circle_shade = 0;
                next_step(w);
                shared::wait_then(w, s, town_map_up);
                return;
            }
            town_map_up(w, s);
        }
        8 => {
            draw_map_and_circle(w, s, 0, None);
            events::wait(w, q12(0.6), false);
        }
        9 => {
            let state = st(w);
            state.map_scroll = state.map_scroll.wrapping_add(1);
            let scroll = state.map_scroll as u16;
            draw_map_and_circle(w, s, scroll, None);
            if scroll == MAP_SCROLL_END {
                next_step(w);
            }
        }
        10 => {
            draw_map_and_circle(w, s, MAP_SCROLL_END, None);
            events::wait(w, q12(0.6), false);
        }
        11 => {
            let shade = st(w).circle_shade as i32;
            draw_map_and_circle(w, s, MAP_SCROLL_END, Some(shade));
            let state = st(w);
            state.circle_shade = state.circle_shade.wrapping_add(1);
            if state.circle_shade >= 0x80 {
                state.circle_shade = 0x80;
                if shared::confirm_pressed(w) {
                    next_step(w);
                }
                if step(w) == 11 {
                    events::wait(w, q12(1.5), false);
                }
            }
        }
        12 => {
            draw_map_and_circle(w, s, MAP_SCROLL_END, Some(128));
            fade_auto(w, true);
        }
        13 | SKIP => {
            if s0 == 13 {
                fade::init_screen(w, s.canvas, paper_map::PLAY_SCREEN);
                next_step(w);
            }
            fade_auto(w, true);
        }
        _ => {
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            back_to_auto(w, true);
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            let before = st(w).paper_map_before;
            w.save.paper_map = before;
            back_to_play(w, s, 0);
            w.save.set_story_flag(CHURCH_MARKED);
            w.save.set_story_flag(CHURCH_CIRCLE);
        }
    }
}

/// The town map's picture and marks in: the map, its fade in.
fn town_map_up(w: &mut World, s: &mut Services<'_>) {
    draw_map_and_circle(w, s, 0, None);
    fade_auto(w, false);
}

// ---- The place's objects --------------------------------------------------------------------------------------------

/// The place's objects named, the boiler room's lights not set, the sound in the air off; before the waking, map1_s00's
/// sound stopped.
pub fn init_world_objects(w: &mut World, s: &mut Services<'_>) {
    let models = Models {
        switch: map::set_model_name(w, SWITCH.0),
        key: map::set_model_name(w, KEY_OBJECT.0),
        save_point: map::set_model_name(w, SAVE_POINT.0),
        door_picture: map::set_model_name(w, DOOR_PICTURE.0),
        school_map: map::set_model_name(w, SCHOOL_MAP_OBJECT.0),
    };
    let state = st(w);
    state.models = models;
    state.boiler_room_lit = false;
    state.sound_on = false;
    state.sound_level = 0;
    if !flag(w, WOKEN) {
        requests::stop(w, s, MAP1_S00_SOUND);
    }
}

/// Each frame, by the 40 m chunk Harry is in: the school map until taken; the save point. In the boiler room's chunk the
/// switch and the K. Gordon key until taken, its lights once a visit, and after the waking the sound at 0.15. In the chunk
/// at x 40-80 m the lights (presets 2) and the flashlight off once a visit, and until he has got far the sound by his
/// height. Elsewhere: at x 80-120 m, z 0-40 m the flag that he got far is set (and the school checked on the map where it
/// is circled); after it the sound fades (0.2 a second) and stops at 0; before, it is at 0.45. The picture of a door. The
/// sound starts after the waking, before he got far; while on, its balance moves toward a point 16 m north of Harry (by
/// the frame's time / 64) and it plays at its level.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let [x, y, z] = w.harry.position;
    let in_chunk = |cx: (i32, i32, i32, i32), cz: (i32, i32, i32, i32)| objects::in_chunk(x, cx.0, cx.1, cx.2, cx.3) && objects::in_chunk(z, cz.0, cz.1, cz.2, cz.3);
    let m = st(w).models;
    if in_chunk((1, 3, -1, 3), FIRST) && !flag(w, SCHOOL_MAP_TAKEN) {
        map::add_object(w, m.school_map, SCHOOL_MAP_OBJECT.1, SCHOOL_MAP_OBJECT.2);
    }
    if in_chunk((1, 2, -1, 2), (1, 4, -1, 4)) {
        map::add_object(w, m.save_point, SAVE_POINT.1, SAVE_POINT.2);
    }
    if in_chunk(FIRST, (1, -1, 0, 0)) {
        map::add_object(w, m.switch, SWITCH.1, [0, 0, 0]);
        if !flag(w, KEY_TAKEN) {
            map::add_object(w, m.key, KEY_OBJECT.1, KEY_OBJECT.2);
        }
        if !st(w).boiler_room_lit {
            environment::set_presets(w, 7, 4);
            st(w).boiler_room_lit = true;
        }
        if flag(w, WAKING_OVER) {
            st(w).sound_level = q12(0.15) as i16;
        }
    } else if in_chunk((1, 2, -1, 2), (1, -1, 0, 0)) {
        if st(w).boiler_room_lit {
            environment::set_presets(w, 2, 2);
            w.environment.flashlight_off(&mut w.save.item_toggles);
            st(w).boiler_room_lit = false;
        }
        if !flag(w, FAR_FROM_BOILER) {
            st(w).sound_level = maths::mul_fixed(y, q12(-0.2)).wrapping_add(q12(0.25)) as i16;
        }
    } else {
        if in_chunk((1, 3, -1, 3), FIRST) {
            if flag(w, SCHOOL_CIRCLE) {
                w.save.set_story_flag(SCHOOL_CHECK);
            }
            w.save.set_story_flag(FAR_FROM_BOILER);
        }
        if flag(w, FAR_FROM_BOILER) {
            let delta_time = w.clock.delta_time;
            let state = st(w);
            state.sound_level = state.sound_level.wrapping_sub(maths::mul_fixed(delta_time, q12(0.2)) as i16);
            if state.sound_level < 0 {
                state.sound_level = 0;
                state.sound_on = false;
            }
        } else {
            st(w).sound_level = q12(0.45) as i16;
        }
    }
    if in_chunk((1, 4, -1, 4), FIRST) {
        map::add_object(w, m.door_picture, DOOR_PICTURE.1, DOOR_PICTURE.2);
    }
    if !st(w).sound_on {
        if !flag(w, FAR_FROM_BOILER) && flag(w, WOKEN) {
            requests::request(w, s, AIR_SOUND);
            st(w).sound_on = true;
        }
        if !st(w).sound_on {
            return;
        }
    }
    let place = [x, y, z.wrapping_sub(q12(16.0))];
    let target = requests::stereo_balance(w, place) as i8;
    let step_by = w.clock.delta_time >> 6;
    let state = st(w);
    state.sound_balance_target = target;
    if state.sound_balance < target {
        state.sound_balance = (state.sound_balance as i32).wrapping_add(step_by).min(127) as i8;
    }
    if target < state.sound_balance {
        state.sound_balance = (state.sound_balance as i32).wrapping_sub(step_by).max(-127) as i8;
    }
    let (balance, level) = (state.sound_balance, state.sound_level);
    let loudness = (255 - (level as i32 >> 4)).max(0);
    requests::update_playing(w, s, AIR_SOUND as u16, balance, loudness as u8, 0);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::records::maps::Map;
    use crate::{PlayState, states};

    fn school_world() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        states::set_play_state(&mut w, PlayState::EventCall);
        w
    }

    /// The teachers' list with the key puts K. Gordon's address on the map; without it, no mark.
    #[test]
    fn the_teachers_list() {
        let mut w = school_world();
        with_services(Path::new("/nonexistent"), |s| event(&mut w, s, 7));
        assert!(!w.save.story_flag(K_GORDON_DOT));
        w.save.set_story_flag(KEY_TAKEN);
        with_services(Path::new("/nonexistent"), |s| event(&mut w, s, 7));
        assert!(w.save.story_flag(K_GORDON_DOT));
    }

    /// The church bell's last step: the church marked, his own paper map back, Harry free.
    #[test]
    fn the_church_marked() {
        let mut w = school_world();
        st(&mut w).paper_map_before = 3;
        w.save.paper_map = 1;
        w.states.play_steps[0] = 15;
        with_services(Path::new("/nonexistent"), |s| event(&mut w, s, 6));
        assert!(w.save.story_flag(CHURCH_MARKED) && w.save.story_flag(CHURCH_CIRCLE));
        assert_eq!((w.save.paper_map, w.states.play_state), (3, PlayState::Gameplay));
    }

    /// The waking's end: the waking over, the game given back.
    #[test]
    fn the_waking_ends() {
        let mut w = school_world();
        w.states.play_steps[0] = 16;
        with_services(Path::new("/nonexistent"), |s| event(&mut w, s, 4));
        assert!(w.save.story_flag(WAKING_OVER));
        assert_eq!(w.states.play_state, PlayState::Gameplay);
    }
}
