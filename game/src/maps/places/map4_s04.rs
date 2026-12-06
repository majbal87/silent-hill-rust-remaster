// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map map4_s04's own code: Alchemilla Hospital in the other world, where Lisa is.
//!
//! Harry wakes with Lisa ("Where am I?"): they talk along a track while the picture is drawn blurred; later he comes back
//! to her ("Harry!"): they talk along another, the light following one too, and he leaves through the door. The objects:
//! the save point and the chair while he is in the first scene.
//!
//! Facts: Version 2's maps/map4_s04.rs and Version 1's. The first scene's blurred picture is the game's own (the 3D
//! picture laid back over itself a pixel each way, the same call as map3_s02's vision): asked on every step the scene's
//! function runs, through the game's one blurred picture (`effects::draw_blurred`); the screen memory it was drawn to
//! and cleared is the console's, removed.

use engine::Services;

use crate::chars;
use crate::events::{self, AnimCommand, BORDERS_SHOWN, FADE_AUTO, FADE_START, Walker};
use crate::maps::doors;
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::script::{self, animate, back_to_play, flag, next_step, q12, set_flag, step};
use crate::maps::MapState;
use crate::environment::Attachment;
use crate::maths::Vector;
use crate::play::SESSION_CUTSCENE;
use crate::sound::requests;
use crate::{World, environment, harry, map};

const FIRST_SCENE_ROOM: i32 = 337;
const FIRST_SCENE_OVER: i32 = 338;
const SECOND_SCENE_OVER: i32 = 340;
const ENTRANCE_BROKEN_MARK: i32 = 1471;

const LISA: i32 = 32;
const FIRST_TRACK: &str = "cutscenes/HSPTL4";
const SECOND_TRACK: &str = "cutscenes/HSPTL5";
const LISA_NAME: &[u8] = b"LISA";
const LIGHT: &[u8] = b"LIGHT";
const LIGHT_TARGET: &[u8] = b"L_INT";

const FIRST_LINES: [i32; 6] = [15, 16, 25, 30, 37, 44];
const SECOND_LINES: [i32; 8] = [48, 49, 50, 53, 59, 65, 70, 79];

const DOOR_OPENS: i32 = 1309;
const DOOR_CLOSES: i32 = 1310;
const STOP_VOICE: i32 = 19;
const DOOR_PLACE: Vector = [223641, -4915, 579584];

const FIRST_VOICES: [u16; 33] = [
    4411, 4438, 4442, 4426, 4405, 4441, 4360, 4434, 4404, 4392, 4359, 4390, 4403, 4370, 4353, 4356, 4397, 4374, 4407, 4389, 4380, 4363,
    4358, 4354, 4365, 4372, 4369, 4364, 4420, 4355, 4357, 4414, 4362,
];
const SECOND_VOICES: [u16; 32] = [
    4461, 4450, 4375, 4421, 4449, 4401, 4406, 4452, 4433, 4459, 4447, 4416, 4471, 4413, 4427, 4383, 4409, 4466, 4428, 4402, 4419, 4432,
    4451, 4381, 4453, 4418, 4393, 4378, 4388, 4398, 4417, 4463,
];

const THEN_FIRST_TRACK: u32 = 0;
const THEN_SECOND_TRACK: u32 = 1;

#[derive(Clone, Debug, Default)]
pub struct State {
    /// Lisa follows the first track; Harry's turn in the second scene done.
    lisa_on_track: bool,
    harry_turned: bool,
    /// The chair's z.
    chair_z: i32,
    save_point_model: usize,
    chair_model: usize,
}

pub const NAME: &str = "map4_s04";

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

const CHARACTERS: &[(i32, chars::Update)] = &[(LISA, chars::Update::Lisa)];

fn start_map_state() -> MapState {
    MapState::Map4S04(Box::default())
}

fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map4S04(_)) {
        w.maps = MapState::Map4S04(Box::default());
    }
    match &mut w.maps {
        MapState::Map4S04(state) => state,
        _ => unreachable!(),
    }
}

fn fade(w: &mut World, command: u32, out: bool, kind: i32, speed: i32) {
    events::screen_fade(w, command, out, kind, speed, false);
}

fn time(w: &World) -> i32 {
    w.track.time
}

fn set_time(w: &mut World, at: i32) {
    w.track.time = at;
}

fn follow_track(w: &mut World, lisa: bool) {
    if time(w) < 0 {
        return;
    }
    let t = time(w);
    script::harry_on_track(w, t);
    if lisa {
        script::character_on_track(w, 0, LISA_NAME, t);
    }
    script::camera_on_track(w, t);
}

/// Lisa's model loaded and she placed at (`x`, `z`), at step 3.
fn bring_lisa(w: &mut World, s: &mut Services<'_>, x: i32, z: i32) {
    chars::free_models(w, s);
    chars::load_model(w, s, LISA);
    chars::finish_loads(w, s);
    chars::spawn(w, LISA, 0, x, z, 0, 3);
}

fn light_free(w: &mut World) {
    let light = &mut w.environment.attachment;
    light.bone = None;
    light.turn_bone = None;
}

fn strength(w: &mut World, s: f32) {
    w.environment.attachment.strength = q12(s) as i16;
}

fn say_first(w: &mut World, s: &mut Services<'_>, message: i32) {
    script::say_spoken(w, s, message, &FIRST_VOICES);
}

fn say_second(w: &mut World, s: &mut Services<'_>, message: i32) {
    script::say_spoken(w, s, message, &SECOND_VOICES);
}

fn advance(w: &mut World, rate: f32, start: i32, end: i32, clamp: bool, then_next: bool) {
    script::advance_track(w, q12(rate), q12(start as f32), q12(end as f32), clamp, then_next);
}

/// The place's event function `index`.
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        3 => wake_up_with_lisa(w, s),
        4 => back_to_lisa(w, s),
        _ => {}
    }
}

/// The event's wait for the file queue is over: the step goes on.
pub fn resume(w: &mut World, s: &mut Services<'_>) -> bool {
    let Some(then) = script::resume_wait(w, s) else { return false };
    match then {
        THEN_FIRST_TRACK => {
            first_start(w, s);
            first_tail(w);
        }
        THEN_SECOND_TRACK => {
            second_start(w, s);
            second_tail(w);
        }
        _ => {}
    }
    true
}

// ---- Waking up with Lisa ----------------------------------------------------------------------------------------------

fn first_start(w: &mut World, s: &mut Services<'_>) {
    script::take_track(w, s);
    set_time(w, 0);
    bring_lisa(w, s, q12(70.0), q12(150.0));
    w.items.held.hidden = true;
    harry::empty_hand(w);
    w.track.voice_line = 0;
    light_free(w);
    strength(w, 1.0);
    w.environment.attachment.place = [q12(57.0), q12(-3.0), q12(141.8)];
    w.environment.attachment.angles = [0xFC00u16 as i16, 0, 0];
    w.environment.flare_off = true;
    w.events.borders.step = BORDERS_SHOWN;
    crate::fade::fade_in_default_speed(w);
    w.play.session_flags |= SESSION_CUTSCENE;
    animate(w, Walker::Harry, 117);
    st(w).lisa_on_track = false;
    environment::set_presets(w, 15, 15);
    next_step(w);
    st(w).chair_z = q12(141.0);
}

fn first_tail(w: &mut World) {
    if let Some(c) = w.chars.list.first_mut() {
        c.position[1] = 0;
    }
    let lisa = st(w).lisa_on_track;
    follow_track(w, lisa);
}

/// Waking up with Lisa, the picture blurred all along: see Version 2's `wake_up_with_lisa`.
pub fn wake_up_with_lisa(w: &mut World, s: &mut Services<'_>) {
    // The picture drawn blurred, asked every time the scene's function runs (Version 1's maps/map4_s04.rs:150).
    crate::effects::draw_blurred(w);
    if step(w) > 0 && step(w) < 14 && script::skip_pressed(w) {
        script::set_step(w, 14);
    }
    let lisa = Walker::Character(0);
    let at_step = step(w);
    match at_step {
        0 => {
            harry::freeze(w, s);
            w.track.voice_line = 0;
            script::read_track(w, s, FIRST_TRACK);
            if !script::begin_wait(w, s, THEN_FIRST_TRACK) {
                return;
            }
            first_start(w, s);
        }
        1 | 2 => {
            if at_step == 1 {
                events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
                animate(w, lisa, 9);
                st(w).lisa_on_track = true;
                next_step(w);
            }
            fade(w, FADE_AUTO, false, 0, q12(1.0));
        }
        3 => {
            events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
            next_step(w);
        }
        4 => {
            events::wait(w, q12(1.2), false);
            advance(w, 8.0, 0, 23, true, false);
        }
        5 => {
            say_first(w, s, FIRST_LINES[0]);
            advance(w, 8.0, 0, 23, true, false);
        }
        6 | 7 => {
            if at_step == 6 {
                set_time(w, q12(24.0));
                st(w).chair_z = q12(140.8);
                animate(w, Walker::Harry, 135);
                next_step(w);
            }
            say_first(w, s, FIRST_LINES[1]);
        }
        8..=10 => say_first(w, s, FIRST_LINES[(at_step - 6) as usize]),
        11 => {
            say_first(w, s, FIRST_LINES[5]);
            advance(w, 10.0, 25, 46, true, false);
            st(w).chair_z = q12(140.95);
        }
        12 => {
            events::play_to_end(w, lisa, 10);
            advance(w, 10.0, 25, 46, true, false);
        }
        13 => {
            fade(w, FADE_AUTO, true, 0, q12(0.8));
            advance(w, 10.0, 25, 46, true, false);
        }
        14 => fade(w, FADE_AUTO, true, 0, 0),
        _ => {
            events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
            back_to_play(w, s, 0);
            chars::despawn(w, 0);
            set_flag(w, FIRST_SCENE_OVER);
            requests::request(w, s, STOP_VOICE);
            w.items.held.hidden = false;
            harry::restore_weapon(w);
        }
    }
    first_tail(w);
}

// ---- Back to Lisa -----------------------------------------------------------------------------------------------------

fn second_start(w: &mut World, s: &mut Services<'_>) {
    script::take_track(w, s);
    set_time(w, 0);
    bring_lisa(w, s, q12(60.0), q12(140.0));
    w.items.held.hidden = true;
    harry::empty_hand(w);
    w.track.voice_line = 0;
    light_free(w);
    strength(w, 1.2);
    w.environment.flare_off = true;
    w.events.borders.step = BORDERS_SHOWN;
    crate::fade::fade_in_default_speed(w);
    st(w).harry_turned = false;
    w.play.session_flags |= SESSION_CUTSCENE;
    requests::play_at(w, s, DOOR_CLOSES, DOOR_PLACE, 128, 0);
    next_step(w);
}

fn second_tail(w: &mut World) {
    if time(w) >= 0 {
        follow_track(w, true);
        let t = time(w);
        script::light_on_track(w, LIGHT, LIGHT_TARGET, t);
    }
}

/// Harry comes back to Lisa: see Version 2's `back_to_lisa`.
pub fn back_to_lisa(w: &mut World, s: &mut Services<'_>) {
    if step(w) > 0 && step(w) < 22 && script::skip_pressed(w) {
        script::set_step(w, 26);
    }
    let lisa = Walker::Character(0);
    let turn_at_32 = |w: &mut World| {
        if time(w) >= q12(32.0) && !st(w).harry_turned {
            animate(w, Walker::Harry, 134);
            st(w).harry_turned = true;
        }
    };
    let at_step = step(w);
    match at_step {
        0 => {
            harry::freeze(w, s);
            w.environment.flashlight_on(&mut w.save.item_toggles);
            w.track.voice_line = 0;
            script::read_track(w, s, SECOND_TRACK);
            if !script::begin_wait(w, s, THEN_SECOND_TRACK) {
                return;
            }
            second_start(w, s);
        }
        1 => {
            animate(w, lisa, 11);
            animate(w, Walker::Harry, 51);
            next_step(w);
        }
        2 => {
            events::animate(w, AnimCommand::Lock, lisa, 0, false);
            fade(w, FADE_AUTO, false, 0, 0);
        }
        3 | 4 => {
            if at_step == 3 {
                events::animate(w, AnimCommand::Unlock, lisa, 0, false);
                next_step(w);
            }
            say_second(w, s, SECOND_LINES[0]);
            advance(w, 6.5, 0, 20, true, false);
        }
        5 => advance(w, 6.5, 0, 20, true, true),
        6 | 7 => {
            if at_step == 6 {
                animate(w, lisa, 12);
                strength(w, 1.0);
                next_step(w);
            }
            say_second(w, s, SECOND_LINES[1]);
            advance(w, 8.0, 21, 54, true, false);
            turn_at_32(w);
        }
        8 => {
            advance(w, 8.0, 21, 54, true, true);
            turn_at_32(w);
        }
        9 | 10 => {
            if at_step == 9 {
                animate(w, Walker::Harry, 51);
                animate(w, lisa, 5);
                strength(w, 1.2);
                set_time(w, q12(55.0));
                next_step(w);
            }
            say_second(w, s, SECOND_LINES[2]);
        }
        11 | 12 => {
            if at_step == 11 {
                set_time(w, q12(56.0));
                next_step(w);
            }
            say_second(w, s, SECOND_LINES[3]);
        }
        13 => events::wait(w, q12(2.0), false),
        14 => say_second(w, s, SECOND_LINES[4]),
        15 => say_second(w, s, SECOND_LINES[5]),
        16 => {
            set_time(w, q12(57.0));
            strength(w, 1.0);
            say_second(w, s, SECOND_LINES[6]);
        }
        17 | 18 => {
            if at_step == 17 {
                animate(w, lisa, 13);
                strength(w, 1.2);
                next_step(w);
            }
            say_second(w, s, SECOND_LINES[7]);
            advance(w, 10.0, 58, 126, true, false);
        }
        19 => advance(w, 10.0, 58, 126, true, true),
        20 | 21 => {
            if at_step == 20 {
                w.harry.anim.visible = false;
                animate(w, Walker::Harry, 53);
                animate(w, lisa, 21);
                next_step(w);
            }
            advance(w, 10.0, 127, 151, false, true);
        }
        22 | 23 => {
            if at_step == 22 {
                requests::play_at(w, s, DOOR_OPENS, DOOR_PLACE, 128, 0);
                animate(w, Walker::Harry, 51);
                next_step(w);
            }
            advance(w, 10.0, 127, 160, false, true);
        }
        24 | 25 => {
            if at_step == 24 {
                requests::play_at(w, s, DOOR_CLOSES, DOOR_PLACE, 128, 0);
                next_step(w);
            }
            advance(w, 10.0, 127, 200, true, true);
        }
        26 => fade(w, FADE_AUTO, true, 0, 0),
        _ => {
            back_to_play(w, s, 0);
            requests::request(w, s, STOP_VOICE);
            w.harry.anim.visible = true;
            w.items.held.hidden = false;
            chars::despawn(w, 0);
            set_flag(w, ENTRANCE_BROKEN_MARK);
            set_flag(w, SECOND_SCENE_OVER);
            fade(w, FADE_START, false, 2, 0);
            fade(w, FADE_START, false, 0, 0);
            w.environment.flare_off = false;
            w.environment.attachment = Attachment::on_chest();
            strength(w, 1.0);
            set_time(w, -1);
            script::back_to_auto(w, false);
            w.items.held.hidden = false;
            harry::restore_weapon(w);
        }
    }
    second_tail(w);
}

// ---- World objects ----------------------------------------------------------------------------------------------------

const SAVE_POINT_AT: (Vector, [i16; 3]) = ([0x6_AAFD, -4177, 0x9_099D], [0, 0x73E, 0]);
const CHAIR_XY: [i32; 2] = [0x3_9CCC, 0];

pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let save_point_model = map::set_model_name(w, "PAD_NEAR");
    let chair_model = map::set_model_name(w, "ISU_HIDE");
    let state = st(w);
    state.save_point_model = save_point_model;
    state.chair_model = chair_model;
    state.chair_z = 0;
}

pub fn update_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    if crate::maps::harry_in_chunk(x, 3) && crate::maps::harry_in_chunk(z, 4) {
        let model = st(w).save_point_model;
        map::add_object(w, model, SAVE_POINT_AT.0, SAVE_POINT_AT.1);
    }
    if crate::maps::harry_in_chunk(x, 2) && crate::maps::harry_in_chunk(z, 4) && flag(w, FIRST_SCENE_ROOM) && !flag(w, FIRST_SCENE_OVER) {
        let state = st(w);
        let (model, chair_z) = (state.chair_model, state.chair_z);
        map::add_object(w, model, [CHAIR_XY[0], CHAIR_XY[1], chair_z], [0, 0, 0]);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::records::maps::Map;

    fn hospital_world() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w
    }

    /// The chair shows only while the first scene's room is active and not over.
    #[test]
    fn chair_by_flags() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = hospital_world();
            init_world_objects(&mut w, s);
            w.harry.position = [q12(60.0), 0, q12(141.0)];
            update_world_objects(&mut w, s);
            assert!(!flag(&w, FIRST_SCENE_OVER));
        });
    }

    /// The picture blurred on every step the first scene's function runs.
    #[test]
    fn blurred_while_the_first_scene_runs() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = hospital_world();
            w.clock.ticks = 7;
            wake_up_with_lisa(&mut w, s);
            assert_eq!(w.effects.blurred, Some(7));
        });
    }
}
