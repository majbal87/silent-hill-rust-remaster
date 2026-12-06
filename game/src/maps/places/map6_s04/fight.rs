// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The merry-go-round's fight: Monster Cybil comes and attacks Harry, the fight's camera going round the merry-go-round,
//! her animation 4's scene, her death, the fight started again on loading.

use engine::Services;

use super::*;
use crate::camera::flag as camera_flag;
use crate::events::{BORDERS_SHOWN, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START};
use crate::play::{SESSION_CUTSCENE, SESSION_NO_ENEMY_SPAWN};
use crate::records::maps::SpecialAnim;
use crate::sound::requests;

/// The merry-go-round's centre, around which the fight's camera goes: (20, 100).
pub(super) const CENTRE_X: i32 = q12(20.0);
pub(super) const CENTRE_Z: i32 = q12(100.0);

/// The merry-go-round's motor, stopped when Cybil's fight ends.
pub(super) const MOTOR: i32 = 1617;

/// The fight's camera, going round the merry-go-round 5.5 m from its centre at height -2.4, looking 3 m out along its
/// heading, 20 degrees down. Where round: on Harry's side of the centre, ahead of him by 37.5 degrees (the way it went
/// last) with up to 22.5 degrees more by where he faces; while the view button is held, just behind him. The heading: at
/// a point by Harry, a little the way he faces, kept within the turn from the camera's place; while the view button is
/// held, at 8 m ahead of Harry. Both turn at a limited speed, or jump there (`warp`). With the view button held and the
/// view from Harry's eyes chosen, the game's camera takes over instead (warped when the button was not held last frame).
pub(super) fn fight_camera(w: &mut World, warp: bool) {
    let held = w.camera.flags & camera_flag::VIEW_HELD != 0;
    let view_pressed = held != w.options.view_reversed;
    let data = std::sync::Arc::clone(&w.data);
    let sin = |a: i32| maths::sin(&data, a);
    let cos = |a: i32| maths::cos(&data, a);
    let [hx, _, hz] = w.harry.position;
    let to_harry = maths::atan2(hx.wrapping_sub(CENTRE_X), hz.wrapping_sub(CENTRE_Z));
    let side = to_harry + deg(90.0) as i32;
    let facing = w.harry.rotation[1] as i32;
    let ahead = |orbit: i16| (orbit as i32).wrapping_sub(to_harry).wrapping_shl(20) > 0;
    let dt = w.clock.delta_time;
    let state = st(w);
    let orbit_target = if view_pressed {
        to_harry.wrapping_add(cos(facing - side).wrapping_mul(deg(-10.0) as i32) >> 12) as i16
    } else {
        let lead = (cos(facing - side).wrapping_mul(deg(22.5) as i32) >> 12)
            + if warp || ahead(state.orbit) { deg(37.5) as i32 } else { -(deg(37.5) as i32) };
        to_harry.wrapping_add(lead) as i16
    };
    if warp {
        state.orbit_speed = 0;
        state.orbit = orbit_target;
    } else {
        let speed = maths::approach_turn_speed(dt, state.orbit_speed as i32, state.orbit as i32, orbit_target as i32, q12(0.5), q12(0.7), q12(5.0));
        state.orbit_speed = speed as i16;
        state.orbit = state.orbit.wrapping_add(maths::mul_fixed(state.orbit_speed as i32, dt) as i16);
    }
    let orbit = state.orbit as i32;
    let at: Vector = [
        (sin(orbit).wrapping_mul(q12(5.5)) >> 12).wrapping_add(CENTRE_X),
        q12(-2.4),
        (cos(orbit).wrapping_mul(q12(5.5)) >> 12).wrapping_add(CENTRE_Z),
    ];
    let from_camera = w.camera.position;

    let mut heading;
    if view_pressed {
        let from = if warp { at } else { from_camera };
        let x = hx.wrapping_add(sin(facing).wrapping_mul(q12(8.0)) >> 12);
        let z = hz.wrapping_add(cos(facing).wrapping_mul(q12(8.0)) >> 12);
        heading = maths::atan2(x.wrapping_sub(from[0]), z.wrapping_sub(from[2]));
    } else {
        let from = at;
        let turned = cos(facing - to_harry);
        let out = maths::length(hx.wrapping_sub(CENTRE_X), 0, hz.wrapping_sub(CENTRE_Z));
        let reach = turned.wrapping_add(out.wrapping_sub(q12(0.4)));
        let around = to_harry.wrapping_add(cos(facing - side).wrapping_mul(deg(25.0) as i32) >> 12);
        let dx = (reach.wrapping_mul(sin(around)) >> 12).wrapping_add(CENTRE_X).wrapping_sub(from[0]);
        let z = (reach.wrapping_mul(cos(around)) >> 12).wrapping_add(CENTRE_Z);
        heading = maths::atan2(dx, z.wrapping_sub(from[2]));
        let from_centre = maths::atan2(from[0].wrapping_sub(CENTRE_X), from[2].wrapping_sub(CENTRE_Z));
        let off = heading.wrapping_sub(from_centre + deg(90.0) as i32) << 20 >> 20;
        if ahead(st(w).orbit) {
            if off.wrapping_sub(deg(135.0) as i32).wrapping_shl(20) < 0 {
                heading = from_centre + deg(225.0) as i32;
            }
        } else if off.wrapping_sub(deg(45.0) as i32).wrapping_shl(20) > 0 {
            heading = from_centre + deg(135.0) as i32;
        }
    }
    let state = st(w);
    if warp {
        state.heading_speed = 0;
        state.heading = heading as i16;
    } else {
        let speed = maths::approach_turn_speed(dt, state.heading_speed as i32, state.heading as i32, heading as i16 as i32, q12(2.0), q12(2.0), q12(8.0));
        state.heading_speed = speed as i16;
        state.heading = state.heading.wrapping_add(maths::mul_fixed(state.heading_speed as i32, dt) as i16);
    }
    let heading_now = state.heading as i32;
    let rise = sin(deg(-20.0) as i32).wrapping_neg().wrapping_mul(q12(3.0));
    let look: Vector = [
        at[0].wrapping_add(sin(heading_now).wrapping_mul(q12(3.0)) >> 12),
        super::glow::div(rise, cos(deg(-20.0) as i32)).wrapping_sub(q12(2.4)),
        at[2].wrapping_add(cos(heading_now).wrapping_mul(q12(3.0)) >> 12),
    ];

    if view_pressed && w.options.self_view {
        let reversed = w.options.view_reversed;
        let held_now = w.camera.flags & camera_flag::VIEW_HELD != 0;
        if (reversed && !held_now) || (!reversed && held_now) {
            let was_held = w.camera.flags & camera_flag::VIEW_WAS_HELD != 0;
            if (reversed && was_held) || (!reversed && !was_held) {
                back_to_auto(w, true);
                return;
            }
        }
        back_to_auto(w, false);
        return;
    }
    if warp {
        w.camera.move_to(at, None, true);
        w.camera.look_at(look, None, true);
    } else {
        // Put there again every step, going along with the fight (`Along`).
        let along = crate::camera::Along::Goes("the Cybil fight");
        w.camera.move_along(at, None, along);
        w.camera.look_along(look, None, along);
    }
}

/// The fight's four special animations of Harry (the file's bytes 0x2F2C on, written over his specials from the 8th: short
/// enough to be the script's own constants).
const FIGHT_SPECIALS: [SpecialAnim; 4] = [
    SpecialAnim { status: 0x5D5C, stands_for: 0x00D6, start_keyframe: 0x0325, end_keyframe: 0x0333 },
    SpecialAnim { status: 0x5F5E, stands_for: 0x00D7, start_keyframe: 0x0334, end_keyframe: 0x0342 },
    SpecialAnim { status: 0x6160, stands_for: 0x00F0, start_keyframe: 0x0343, end_keyframe: 0x0364 },
    SpecialAnim { status: 0x6362, stands_for: 0x00F4, start_keyframe: 0x0365, end_keyframe: 0x0386 },
];

/// Harry's animations for the fight added to the map's and copied into his table: 8 entries from the 16th (his statuses
/// from 92) and their 4 special animations from the 8th.
fn add_fight_animations(w: &mut World) {
    let map_name = w.map.name.clone();
    let data = std::sync::Arc::clone(&w.data);
    if let Some(table) = data.maps.map(&map_name).and_then(|m| m.anim_table("harry_fight")) {
        for (i, a) in table.iter().enumerate() {
            harry::set_map_anim(&mut w.harry, 16 + i, a);
        }
    }
    harry::replace_specials(w, 8, &FIGHT_SPECIALS);
}

/// Monster Cybil comes at Harry: the fight's animations and the park's track load, Monster Cybil's model, the light off
/// Harry; Harry plays his part of the track to keyframe 19 under the camera and the light along theirs. The skip button
/// fades out at once. Then Harry is free, Monster Cybil stands at (26.5, 108.5) and the fight's camera takes over.
pub fn cybil_comes(w: &mut World, s: &mut Services<'_>) {
    if step(w) > 0 && step(w) < 3 && skip_pressed(w) {
        crate::set_play_step(w, 3);
    }
    let s0 = step(w);
    if s0 == 0 {
        harry::freeze(w, s);
        let state = st(w);
        state.voice_line = 0;
        state.cutscene_time = 0;
        w.play.session_flags |= SESSION_NO_ENEMY_SPAWN;
        flashlight_on(w);
        add_fight_animations(w);
        harry::ask_keyframes(w, s, HARRY_FIGHT_ANIMATIONS, false);
        read_track(w, s, PARK_TRACK);
        if !wait_for_loads(w, s, AfterLoads::CybilComes) {
            return;
        }
    }
    cybil_comes_rest(w, s, s0);
}

/// Once the fight's files are in: the light off Harry, Monster Cybil's model asked, the borders, Harry's first animation.
pub(super) fn cybil_comes_set_up(w: &mut World, s: &mut Services<'_>) {
    light_off_harry(w);
    light_strength(w, q12(1.0));
    load_alone(w, s, MONSTER_CYBIL);
    w.events.borders.step = BORDERS_SHOWN;
    w.play.session_flags |= SESSION_CUTSCENE;
    fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0);
    animate(w, Walker::Harry, 51);
    next_step(w);
}

pub(super) fn cybil_comes_rest(w: &mut World, s: &mut Services<'_>, s0: i32) {
    match s0 {
        0 | 1 => {
            animate(w, Walker::Harry, 113);
            next_step(w);
        }
        2 => advance(w, q12(10.0), 0, q12(19.0), false, true),
        3 => fade(w, FADE_AUTO, true, FADE_BLACK, 0),
        _ => {
            if w.files.length() != 0 {
                return;
            }
            st(w).cutscene_time = -1;
            back_to_play(w, s, 0);
            back_to_auto(w, true);
            chars::finish_loads(w, s);
            chars::spawn(w, MONSTER_CYBIL, 0, q12(26.5), q12(108.5), deg(11.3), 3);
            fight_camera(w, true);
            set_flag(w, CYBIL_CAME);
        }
    }
    if st(w).cutscene_time >= 0 {
        let time = st(w).cutscene_time;
        place_harry(w, time);
        camera_and_light_on_track(w);
    }
}

/// Monster Cybil attacks: Harry (animations 168, then 167) and Monster Cybil (9, 10, 11) along the track from keyframe 21 to
/// 95, a 2-second pause after 80 (Harry hidden meanwhile). The skip button ends it from step 2 to 7. Then the two stand
/// where the fight starts, Monster Cybil's fight starts, Harry is free under the fight's camera with his flashlight, the
/// picture fades in and the game saves.
pub fn cybil_attacks(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 2 && step(w) < 8 && skip_pressed(w) {
        crate::end_play_steps(w);
    }
    let cybil = Walker::Character(0);
    let s0 = step(w);
    match s0 {
        0..=2 => {
            if s0 == 0 {
                harry::freeze(w, s);
                flashlight_on(w);
                st(w).voice_line = 0;
                set_flag(w, FLAG_461);
                st(w).cutscene_time = q12(21.0);
                next_step(w);
                fade(w, FADE_AUTO, false, FADE_BLACK, 0);
                light_off_harry(w);
            }
            if s0 <= 1 {
                animate(w, Walker::Harry, 168);
                animate(w, cybil, 9);
                next_step(w);
            }
            advance(w, q12(10.0), q12(21.0), q12(68.0), false, true);
        }
        3 | 4 => {
            if s0 == 3 {
                animate(w, cybil, 10);
                w.harry.anim.visible = false;
                next_step(w);
            }
            advance(w, q12(10.0), q12(69.0), q12(80.0), false, true);
        }
        5 => events::wait(w, q12(2.0), false),
        6 | 7 => {
            if s0 == 6 {
                w.harry.anim.visible = true;
                animate(w, Walker::Harry, 167);
                animate(w, cybil, 11);
                next_step(w);
            }
            advance(w, q12(10.0), q12(81.0), q12(95.0), true, true);
        }
        8 => fade(w, FADE_AUTO, true, FADE_BLACK, 0),
        _ => {
            st(w).cutscene_time = -1;
            place_for_fight(w);
            crate::maps::first_character(w).npc.control_state = 0;
            chars::monster_cybil::set_actions(w, 0, 1, 1);
            back_to_auto(w, true);
            fight_camera(w, true);
            back_to_play(w, s, 0);
            fade(w, FADE_AUTO, false, FADE_BLACK, 0);
            fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            flashlight_back(w);
            set_flag(w, FIGHT_BEGAN);
            w.harry.anim.visible = true;
            chars::monster_cybil::reset(w, 0);
            crate::saves::autosave(w);
            set_flag(w, FIGHT_ON);
        }
    }
    if st(w).cutscene_time >= 0 {
        harry_and_cybil_on_track(w);
        camera_and_light_on_track(w);
    }
}

/// Harry and Monster Cybil along their tracks at the cutscene's time.
pub(super) fn harry_and_cybil_on_track(w: &mut World) {
    let time = st(w).cutscene_time;
    place_harry(w, time);
    place_on_track(w, 0, CYBIL_TRACK, time);
}

/// The fight started again (on loading): the fight's animations, the park's track and Monster Cybil load, she stands where
/// the fight starts with Harry, the camera there; the next frame her fight starts and Harry is free under the fight's
/// camera, fading in.
pub fn restart_fight(w: &mut World, s: &mut Services<'_>) {
    match step(w) {
        0 => {
            harry::freeze(w, s);
            crate::fade::fade_in_default_speed(w);
            w.play.session_flags |= SESSION_NO_ENEMY_SPAWN;
            add_fight_animations(w);
            harry::ask_keyframes(w, s, HARRY_FIGHT_ANIMATIONS, false);
            // The park's track, for her death's scene: the original still had it in memory from her coming; the place's
            // state here starts empty at every load.
            read_track(w, s, PARK_TRACK);
            load_alone(w, s, MONSTER_CYBIL);
            let _ = wait_for_loads(w, s, AfterLoads::RestartFight);
        }
        1 => {
            let step_now = step(w) as i16;
            crate::maps::first_character(w).npc.control_state = 0;
            chars::monster_cybil::set_actions(w, 0, step_now, step_now);
            chars::monster_cybil::reset(w, 0);
            set_flag(w, FIGHT_ON);
            back_to_play(w, s, 0);
            back_to_auto(w, true);
            fight_camera(w, true);
            fade(w, FADE_START, false, FADE_BLACK, 0);
        }
        _ => {}
    }
}

/// Her model in: she stands where the fight starts, the camera there; the next frame goes on.
pub(super) fn restart_fight_set_up(w: &mut World) {
    chars::spawn(w, MONSTER_CYBIL, 0, q12(26.5), q12(108.5), deg(11.3), 3);
    events::move_camera(w, None, q12(25.27), q12(-2.4), q12(98.43), 0, 0, 0, 0, true);
    events::look_camera(w, None, q12(23.78), q12(-1.04), q12(101.88), 0, 0, 0, 0, true);
    place_for_fight(w);
    next_step(w);
}

/// Monster Cybil's animation 4 seen from (18, -1.5, 94.5) toward (18, -1.3, 96), the light there: Harry at (23, 103) and
/// Monster Cybil at (18, 96), both facing 135 degrees, the camera warped; her animation held a second, then played to its
/// end. Then Harry is free under the fight's camera with his flashlight.
pub fn cybil_animation_4(w: &mut World, s: &mut Services<'_>) {
    let cybil = Walker::Character(0);
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                harry::free_from_grab(&mut w.harry, true);
                crate::maps::reset_movement(crate::maps::first_character(w));
                w.events.borders.step = BORDERS_SHOWN;
                fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0);
                flashlight_on(w);
                w.harry.position[0] = q12(23.0);
                w.harry.position[2] = q12(103.0);
                w.harry.rotation[1] = deg(135.0);
                let c = crate::maps::first_character(w);
                c.position[0] = q12(18.0);
                c.position[2] = q12(96.0);
                c.rotation[1] = deg(135.0);
                let camera: Vector = [q12(18.0), q12(-1.5), q12(94.5)];
                let looking: Vector = [q12(18.0), q12(-1.3), q12(96.0)];
                events::move_camera(w, Some(camera), 0, 0, 0, 0, 0, 0, 0, true);
                events::look_camera(w, Some(looking), 0, 0, 0, 0, 0, 0, 0, true);
                w.environment.flare_off = true;
                aim_light(w, camera, looking);
                light_off_harry(w);
                w.environment.attachment.place = [camera[0], q12(-1.5).max(camera[1]), camera[2]];
                animate(w, cybil, 4);
                next_step(w);
            }
            events::animate(w, AnimCommand::Lock, cybil, 0, false);
            events::wait(w, q12(1.0), false);
        }
        2 => {
            events::animate(w, AnimCommand::Unlock, cybil, 0, false);
            next_step(w);
        }
        3 => events::animate(w, AnimCommand::AwaitEnd, cybil, 0, false),
        _ => {
            back_to_auto(w, true);
            fight_camera(w, true);
            back_to_play(w, s, 0);
            fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            flashlight_back(w);
            set_flag(w, FLAG_445);
        }
    }
}

/// Harry's animation held once past keyframe 1282.
fn hold_harry_late(w: &mut World) {
    if w.harry.anim.keyframe as i32 > 1282 {
        events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
    }
}

/// Cybil's death: the merry-go-round stopped, its motor silent, Monster Cybil's health gone; after a fade, Harry (162) and
/// Cybil (7) along the track from keyframe 96 to 195 with the message "What in the hell... How could this have happened?".
/// The skip button fades out during the message. Then Harry is free with his flashlight, the cutscene's sounds end and
/// Cybil is gone.
pub fn cybil_death(w: &mut World, s: &mut Services<'_>) {
    if step(w) == 7 && skip_pressed(w) {
        crate::set_play_step(w, 8);
    }
    let cybil = Walker::Character(0);
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                let state = st(w);
                state.turn_speed = 0;
                state.turn = 0;
                flashlight_on(w);
                crate::items::held::show(w, false);
                requests::stop(w, s, MOTOR);
                harry::freeze(w, s);
                crate::maps::first_character(w).health = -1;
                let state = st(w);
                state.voice_line = 0;
                state.cutscene_time = q12(96.0);
                light_off_harry(w);
                light_strength(w, q12(1.0));
                next_step(w);
            }
            fade(w, FADE_AUTO, true, FADE_BLACK, 0);
        }
        2 => {
            fade(w, FADE_AUTO, false, FADE_BLACK, 0);
            fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0);
            next_step(w);
        }
        3..=7 => {
            if s0 == 3 {
                requests::request(w, s, SOUND_TASK_16);
                requests::request(w, s, CUTSCENE_SOUNDS_END);
                animate(w, Walker::Harry, 162);
                animate(w, cybil, 7);
                next_step(w);
            }
            if s0 <= 4 {
                advance(w, q12(10.0), q12(96.0), q12(131.0), false, false);
                hold_harry_late(w);
                next_step(w);
            }
            if s0 <= 5 {
                hold_harry_late(w);
                next_step(w);
            }
            if s0 <= 6 {
                events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
                next_step(w);
            }
            advance(w, q12(10.0), q12(131.0), q12(195.0), false, false);
            events::show_message(w, s, false, 41, 0, 0, 0, false);
            if step(w) != 7 {
                set_flag(w, FLAG_463);
            }
        }
        8 => fade(w, FADE_AUTO, true, FADE_BLACK, q12(0.5)),
        _ => {
            st(w).cutscene_time = -1;
            back_to_play(w, s, 0);
            set_flag(w, CYBIL_DEAD);
            set_flag(w, FLAG_450);
            back_to_auto(w, true);
            flashlight_back(w);
            requests::request(w, s, CUTSCENE_SOUNDS_END);
            chars::despawn(w, 0);
        }
    }
    if st(w).cutscene_time > q12(96.0) {
        harry_and_cybil_on_track(w);
        camera_and_light_on_track(w);
    }
}
