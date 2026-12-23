// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The place map1_s05: the other school's courtyard, where Split Head is fought.
//!
//! A light hangs over the middle (19.7, -19.1), under a wheel turning at 15 degrees a second and a sphere turning the other
//! way at 90; the fire effect shines under it and hums. The first time, a cutscene shows the light coming on: from dark it
//! brightens past full and settles; from then on it flickers. Once Split Head is beaten the light flares and goes out, the
//! picture smearing, and the map moves on.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The place's
//! values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map1_s05.rs and Version 1's (their maths, branches, order and values), the place's file on the
//! player's disc (its event table's functions, the character kinds). The music is `maps::music`'s, Split Head its own
//! package's.
//!
//! The file's table of event functions, by their place in it: 0 and 1 none, 2 the light comes on, 3 the light goes out.

use engine::Services;

use crate::effects::fire::{self, EMBERS, ROUND, WAITING};
use crate::effects::shine;
use crate::effects::slots::Slot;
use crate::events::{self, BORDERS_SHOWN, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_auto, back_to_play, deg, flag, next_step, q12, step};
use crate::maps::{MapState, clear_story_flag};
use crate::maths::{self, Vector};
use crate::sound::{self, requests};
use crate::{World, chars, harry, map};

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[(14, chars::Update::SplitHead)];

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The light came on (flickering from then on); its cutscene over; the light went out, after Split Head is beaten (the map
/// moves on to map1_s06).
const LIGHT_ON: i32 = 129;
const LIGHT_SCENE_OVER: i32 = 130;
const LIGHT_OUT: i32 = 132;

// ---- The code's own values ------------------------------------------------------------------------------------------

/// The sphere and the wheel, where they stand.
const SPHERE_NAME: &str = "SPHERE_H";
const WHEEL_NAME: &str = "WHEEL_HI";
const SPHERE_AT: Vector = [q12(19.7), q12(1.58), q12(-19.1)];
const WHEEL_AT: Vector = [q12(19.7), q12(-0.06), q12(-19.1)];
/// Where the hum plays.
const HUM_PLACE: Vector = [80691, -6144, -78233];
/// The light's place.
const LIGHT_AT: Vector = [q12(19.7), q12(-3.0), q12(-19.1)];
/// The light's strength: at its brightest in the cutscene, and settled.
const BRIGHTEST: i32 = q12(2.25);
const SETTLED: i32 = q12(1.3843);
/// The hum; the drone as the light goes out.
const HUM: i32 = 1478;
const DRONE: i32 = 1359;
/// The fire effect's states: waiting, coming on, settled.
const FIRE_WAITING: u8 = 2;
const FIRE_COMING_ON: u8 = 3;
const FIRE_SETTLED: u8 = 0;
const FIRE_GOING_OUT: u8 = 1;

// ---- The place's state ----------------------------------------------------------------------------------------------

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The light's flicker: two timers, their speeds, and the depth.
    pub flicker_times: [i16; 2],
    pub flicker_speeds: [u8; 2],
    pub flicker_depth: u8,
    /// How far the light's going out has come: odd when the drone is to start (again).
    pub out_steps: u8,
    /// The sphere's and the wheel's headings, their models.
    pub sphere_heading: i16,
    pub wheel_heading: i16,
    pub sphere_model: usize,
    pub wheel_model: usize,
}

/// The place's name.
pub const NAME: &str = "map1_s05";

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
    MapState::Map1S05(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map1S05(_)) {
        w.maps = MapState::Map1S05(Box::default());
    }
    match &mut w.maps {
        MapState::Map1S05(state) => state,
        _ => unreachable!(),
    }
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        2 => light_comes_on(w, s),
        3 => light_goes_out(w, s),
        _ => {}
    }
}

// ---- The light comes on ---------------------------------------------------------------------------------------------

/// The light coming on, the first time: in the dark with the borders up, the camera looks up at it from the south; after
/// 1.5 s the effect starts, 0.2 s later the light brightens (0.225 a second) to 2.25, then dims (0.45 a second) to 1.3843
/// and flickers from then on. Skippable from the third step: the effect settles, the effect slots of its coming on end, and
/// the light flickers from then on as after the whole scene (the original's skip left the light's flag unset: it burned
/// steady through the fight). At the end Harry is free, the light settled, the screen fades in, the camera is automatic
/// again, and the game saves itself.
fn light_comes_on(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 3 && shared::skip_pressed(w) {
        let fire = &mut w.effects.map_fx.fire;
        fire.mode = FIRE_SETTLED;
        fire.strength = 0;
        for slot in &mut w.effects.slots.list {
            if let Slot::Flake(p) = slot {
                if (fire::FLAKE..WAITING).contains(&p.kind) {
                    p.kind = WAITING;
                }
            }
        }
        back_to_auto(w, true);
        // The light is on: step 5's flag, which the skip jumps past.
        events::set_story_flag(w, LIGHT_ON);
        crate::end_play_steps(w);
    }
    let s0 = step(w);
    let dt = w.clock.delta_time;
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
                w.events.borders.step = BORDERS_SHOWN;
                w.environment.attachment.strength = 0;
                events::move_camera(w, None, q12(19.72), q12(-5.2), q12(-27.6), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(19.72), q12(-3.3), q12(-24.0), 0, 0, 0, 0, true);
                next_step(w);
            }
            events::wait(w, q12(1.5), false);
        }
        2 | 3 => {
            if s0 == 2 {
                w.effects.map_fx.fire.mode = FIRE_COMING_ON;
                next_step(w);
            }
            events::wait(w, q12(0.2), false);
        }
        4 => {
            let a = &mut w.environment.attachment;
            a.strength = a.strength.wrapping_add(maths::mul_fixed(dt, q12(0.225)) as i16);
            if a.strength as i32 > BRIGHTEST {
                a.strength = BRIGHTEST as i16;
                next_step(w);
            }
        }
        5 => {
            let a = &mut w.environment.attachment;
            a.strength = a.strength.wrapping_sub(maths::mul_fixed(dt, q12(0.45)) as i16);
            if (a.strength as i32) < SETTLED {
                events::set_story_flag(w, LIGHT_ON);
                crate::end_play_steps(w);
            }
        }
        _ => {
            back_to_play(w, s, 0);
            w.environment.attachment.strength = SETTLED as i16;
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            back_to_auto(w, false);
            events::set_story_flag(w, LIGHT_SCENE_OVER);
            crate::saves::autosave(w);
        }
    }
}

/// The light goes out, once Split Head is beaten: the last frame drawn over the picture from the second step on. The light
/// stops flickering and brightens (0.2 a second, at most 3) for 1.5 s; then the effect under it ends (state 1) and the
/// light dims at 0.15 a second, the drone starting again each time it falls past another half step from 2.5 down, as loud
/// as the light's fraction less 8 a step. Once it is out the picture fades out (2.5); Harry is free and the map moves on.
fn light_goes_out(w: &mut World, s: &mut Services<'_>) {
    if step(w) < 5 && step(w) > 0 {
        shine::light_picture(w);
    }
    let s0 = step(w);
    let dt = w.clock.delta_time;
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                clear_story_flag(w, LIGHT_ON);
                st(w).out_steps = 1;
                next_step(w);
            }
            events::wait(w, q12(1.5), false);
            let a = &mut w.environment.attachment;
            a.strength = a.strength.wrapping_add(maths::mul_fixed(dt, q12(0.2)) as i16);
            if a.strength as i32 > q12(3.0) {
                a.strength = q12(3.0) as i16;
            }
        }
        2 | 3 => {
            if s0 == 2 {
                let fire = &mut w.effects.map_fx.fire;
                fire.mode = FIRE_GOING_OUT;
                fire.growth = 3;
                next_step(w);
            }
            if st(w).out_steps & 1 != 0 {
                sound::request(w, s, DRONE);
                let state = st(w);
                state.out_steps = state.out_steps.wrapping_add(1);
            }
            let strength = w.environment.attachment.strength as i32;
            let loudness = ((strength & 0xFFF) >> 4) - st(w).out_steps as i32 * 8;
            requests::update_playing(w, s, DRONE as u16, 0, loudness.max(0) as u8, 0);
            let a = &mut w.environment.attachment;
            a.strength = a.strength.wrapping_sub(maths::mul_fixed(dt, q12(0.15)) as i16);
            let strength = a.strength;
            if (strength as i32) < (6 - st(w).out_steps as i32) * q12(0.5) {
                let state = st(w);
                state.out_steps = state.out_steps.wrapping_add(1);
            }
            if strength < 0 {
                w.environment.attachment.strength = 0;
                next_step(w);
            }
        }
        4 => events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, q12(2.5), false),
        _ => {
            back_to_play(w, s, 0);
            events::set_story_flag(w, LIGHT_OUT);
        }
    }
}

// ---- The map's objects ----------------------------------------------------------------------------------------------

/// The map's objects: the flicker's timers at 0, speeds 64, depth 48; the effect under the light set up (waiting) and
/// started, settled once the cutscene is over (with the light); the sphere and the wheel placed; the light at (19.7, -3.0,
/// -19.1) on no bone, pointing down; the hum starts.
fn init_world_objects(w: &mut World, s: &mut Services<'_>) {
    let state = st(w);
    state.flicker_times = [0; 2];
    state.flicker_speeds = [64; 2];
    state.flicker_depth = 48;
    state.sphere_heading = 0;
    state.wheel_heading = 0;
    let settled = flag(w, LIGHT_SCENE_OVER);
    if settled {
        w.environment.attachment.strength = SETTLED as i16;
    }
    let fire = &mut w.effects.map_fx.fire;
    *fire = fire::Fire::default();
    fire.name = fire::COURTYARD;
    fire.flags = EMBERS | ROUND;
    fire.mode = if settled { FIRE_SETTLED } else { FIRE_WAITING };
    fire.growth = 8;
    fire.spread = 0x40;
    fire.narrow_height = 0x80;
    fire.narrow_share = 0xC4;
    fire.flake_size = 0x3C;
    fire.swirl_radius = 0x200;
    fire.swirl_speed = 0x400;
    fire.slots = 300;
    fire.rise = -0x1000;
    fire.top = -0x2CCC;
    fire.bottom = -0x800;
    fire.radius = 0xA00;
    fire.middle_x = q12(19.7);
    fire.middle_z = q12(-19.1);
    fire::start(w);
    let sphere = map::set_model_name(w, SPHERE_NAME);
    let wheel = map::set_model_name(w, WHEEL_NAME);
    let state = st(w);
    state.sphere_model = sphere;
    state.wheel_model = wheel;
    let a = &mut w.environment.attachment;
    a.bone = None;
    a.turn_bone = None;
    a.place = LIGHT_AT;
    a.angles = [deg(-90.0), 0, 0];
    sound::request(w, s, HUM);
}

/// A random number in `low..=high`.
#[cfg_attr(feature = "compare", track_caller)]
fn random(w: &mut World, low: i32, high: i32) -> i32 {
    (w.random.next_15_bits() as u32 % (high - low + 1) as u32) as i32 + low
}

/// Each frame: once the light is on it flickers: 1.35 + (0.9 + 0.6 * depth * sin(t)) * sin(turn) / 8; the turn runs at
/// speed/64 turns a second over timer t, which starts over each turn with a new speed (32-95); the depth (32-63) is picked
/// anew whenever the first timer times its own speed passes 64 s (a new speed for it too). The sphere turns 90 degrees a
/// second, the wheel 15 the other way; both are drawn. The hum plays softer as the effect fades in.
fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let dt = w.clock.delta_time;
    if flag(w, LIGHT_ON) {
        let state = st(w);
        state.flicker_times[0] = state.flicker_times[0].wrapping_add(dt as i16);
        if (state.flicker_times[0] as i32).wrapping_mul(state.flicker_speeds[0] as i32) >= q12(64.0) {
            state.flicker_times[0] = 0;
            let (speed, depth) = (random(w, 32, 95) as u8, random(w, 32, 63) as u8);
            let state = st(w);
            state.flicker_speeds[0] = speed;
            state.flicker_depth = depth;
        }
        let data = std::sync::Arc::clone(&w.data);
        let state = st(w);
        let depth = (state.flicker_depth as i32).wrapping_mul(maths::sin(&data, state.flicker_times[1] as i32)) >> 12;
        state.flicker_times[1] = state.flicker_times[1].wrapping_add(dt as i16);
        let mut turn = (state.flicker_times[1] as i32).wrapping_mul(state.flicker_speeds[1] as i32) >> 6;
        if turn >= q12(1.0) {
            state.flicker_times[1] = 0;
            let speed = random(w, 32, 95) as u8;
            st(w).flicker_speeds[1] = speed;
            turn &= 0xFFF;
        }
        let swing = q12(0.9).wrapping_add(maths::mul_fixed(depth, q12(0.6)));
        let strength = q12(1.35).wrapping_add(swing.wrapping_mul(maths::sin(&data, turn)) >> 15);
        w.environment.attachment.strength = strength as i16;
    }
    let state = st(w);
    state.sphere_heading = state.sphere_heading.wrapping_add(maths::mul_fixed(dt, deg(-90.0) as i32) as i16);
    state.wheel_heading = state.wheel_heading.wrapping_add(maths::mul_fixed(dt, deg(15.0) as i32) as i16);
    let (sphere, wheel, sphere_heading, wheel_heading) = (state.sphere_model, state.wheel_model, state.sphere_heading, state.wheel_heading);
    map::add_object(w, sphere, SPHERE_AT, [0, sphere_heading, 0]);
    map::add_object(w, wheel, WHEEL_AT, [0, wheel_heading, 0]);
    let fade = w.effects.map_fx.fire.strength as i32;
    requests::update_with_falloff(w, s, HUM, HUM_PLACE, 128 - maths::mul_fixed(fade, 128), q12(16.0), 0);
}

#[cfg(test)]
mod tests {
    use engine::controller::Buttons;

    use super::*;
    use crate::chars::testing::{data, with_services, world};

    /// The light as the scene leaves it, over the two seconds after it: the scene run from the light brightening (step 4)
    /// to its end, the skip button pressed there or not.
    fn after_the_scene(skipped: bool) -> (World, Vec<i16>) {
        let mut w = world(data());
        w.map.name = NAME.into();
        with_services(std::path::Path::new("/nonexistent"), |s| {
            init_world_objects(&mut w, s);
            w.input.pads = vec![crate::input::Pad::default()];
            w.options.controls[2] = Buttons::NORTH;
            crate::set_play_step(&mut w, 4);
            if skipped {
                w.input.pads[0].pressed = Buttons::NORTH;
            }
            for _ in 0..600 {
                light_comes_on(&mut w, s);
                update_world_objects(&mut w, s);
                w.input.pads[0].pressed = Buttons::NONE;
                if flag(&w, LIGHT_SCENE_OVER) {
                    break;
                }
            }
            assert!(flag(&w, LIGHT_SCENE_OVER), "the scene ended");
            let strengths = (0..60)
                .map(|_| {
                    update_world_objects(&mut w, s);
                    w.environment.attachment.strength
                })
                .collect();
            (w, strengths)
        })
    }

    /// The light flickers through the fight however its scene ended, seen whole or skipped, and the autosave the scene
    /// makes keeps it so.
    #[test]
    fn the_light_flickers_after_the_scene_is_skipped() {
        for skipped in [false, true] {
            let (w, strengths) = after_the_scene(skipped);
            assert!(flag(&w, LIGHT_ON) && w.save_list.autosave.story_flag(LIGHT_ON), "skipped: {skipped}: the light is on");
            let (low, high) = (strengths.iter().min().unwrap(), strengths.iter().max().unwrap());
            assert!(high - low > 400, "skipped: {skipped}: it flickers ({low} to {high})");
        }
    }
}
