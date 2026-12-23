// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! Cybil woken, the Flauros scene, and Alessa at the park's end.

use engine::Services;
use engine::draw2d::{Blend, Draw, Rect, Rgb, Shape};

use super::fight::{CENTRE_X, CENTRE_Z, MOTOR, harry_and_cybil_on_track};
use super::glow;
use super::*;
use crate::effects::{blood, shine, steam};
use crate::events::{BORDERS_SHOWN, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START};
use crate::fade::fade_in_default_speed;
use crate::items;
use crate::play::{SESSION_CUTSCENE, SESSION_NO_ENEMY_SPAWN};
use crate::sound::requests;

/// The voice commands of the spoken messages: as Cybil is woken, and in the Flauros scene.
const WAKE_VOICES: [u16; 23] = [
    4567, 4652, 4614, 4652, 4576, 4586, 4575, 4629, 4631, 4585, 4622, 4611, 4591, 4618, 4617, 4635, 4607, 4630, 4621, 4580,
    4616, 4589, 4639,
];
const FLAUROS_VOICES: [u16; 34] = [
    4633, 4642, 4579, 4637, 4594, 4653, 4657, 4634, 4644, 4651, 4641, 4627, 4596, 4656, 4626, 4620, 4648, 4582, 4647, 4610,
    4574, 4632, 4590, 4581, 4578, 4613, 4573, 4602, 4568, 4606, 4638, 4572, 4625, 4650,
];

/// Items: the bottle Harry holds as he wakes Cybil, the Flauros.
const BOTTLE: i32 = 167;
const FLAUROS_ITEM: u8 = 100;
/// Sounds: the parasite's two; the Flauros's (as it falls, as the beam comes, as it strikes); the music of the scene.
const PARASITE_SOUND: i32 = 1625;
const PARASITE_LOOP: i32 = 1624;
const FLAUROS_FALLS: i32 = 1635;
const BEAM_COMES: i32 = 1634;
const BEAM_STRIKES: i32 = 1633;
const FLAUROS_MUSIC: i32 = 36;
/// The rumble as the Flauros opens.
const OPEN_RUMBLE: i32 = 8;
/// Where the glow's drawing sits among the 2D draws (the front entry of the 3D picture's table, drawn before the
/// world): behind every overlay and picture, over the Brightness Level's grey and the 3D.
pub(super) const BEHIND_THE_OVERLAYS: u16 = 17;

/// The Flauros's states.
const FLAUROS_HELD: u8 = 3;
const FLAUROS_DOWN: u8 = 1;
const BIG_FLAUROS: u8 = 2;

fn say(w: &mut World, s: &mut Services<'_>, message: i32, voices: &[u16]) {
    let line = st(w).voice_line;
    let after = events::show_spoken_message(w, s, message, voices, line);
    st(w).voice_line = after;
}

/// What drawing a map message returns (events::draw_map_message): its set-up or a new voiced page; finished on its first
/// choice.
const NEW_PAGE: i32 = -1;
const FIRST_CHOICE: i32 = 1;
/// The music's voice flag, as a spoken message sets it (events::show_spoken_message).
const MUSIC_VOICE: u32 = 32;

/// The throw's own rule (the owner's pick, Nov 28: the throw as Version 1 plays it): its step asks "What?" anew. The
/// scene asks the message in step 7 and again in steps 8 and 9, meaning it to be still up; in Version 1 it has ended by
/// then (its page runs out before the track's keyframe 39) and the message routine begins it again, so "What?" is back
/// for its own time while Harry is thrown, and the smear (`frame_over`, steps 8 to 10) lasts as long. Version 1's routine
/// decides that by nothing but the drive's wait before each line, which is not modelled: elsewhere a message asked again
/// after its end stays ended (events::show_spoken_message), and here the step shows it again itself. Its line was
/// spoken: no voice is asked or waited for, and the line is kept, so every later page keeps its own voice. Its end moves
/// the step on, as a spoken message's does. Still up from step 7, it simply goes on.
fn say_anew(w: &mut World, s: &mut Services<'_>, message: i32) {
    w.sound.requests.music_flags |= MUSIC_VOICE;
    match events::draw_map_message(w, s, message) {
        FIRST_CHOICE => crate::next_play_step_at(w, 0),
        NEW_PAGE => w.events.message.load_voice = false,
        _ => {}
    }
}

/// The parasite's sound kept up from where it is.
fn parasite_loop(w: &mut World, s: &mut Services<'_>) {
    let at = w.chars.list.get(1).map_or([0; 3], |c| c.position);
    requests::update_with_falloff(w, s, PARASITE_LOOP, at, 32, q12(16.0), 0);
}

// ---- Cybil woken -----------------------------------------------------------------------------------------------------

/// Harry wakes Cybil after the fight (the skip button ends it from step 2 to 26, not at 20 or 22): the merry-go-round
/// stopped, the parasite's model loads, Harry holds the bottle; along the first track Harry and Cybil, the blood at his
/// hand, the smoke rising from her, the parasite out at the centre, her waking; after a fade, four messages round the
/// merry-go-round in a tinted light. Then Harry is free with his weapon and his flashlight, shown again.
pub fn wake_cybil(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 2 && step(w) < 27 && step(w) != 20 && step(w) != 22 && skip_pressed(w) {
        crate::set_play_step(w, 28);
    }
    let s0 = step(w);
    if s0 == 0 {
        let state = st(w);
        state.turn_speed = 0;
        state.turn = 0;
        requests::stop(w, s, MOTOR);
        harry::freeze(w, s);
        let c = crate::maps::first_character(w);
        crate::maps::reset_movement(c);
        crate::maps::first_character(w).health = -1;
        flashlight_on(w);
        st(w).cutscene_time = 0;
        fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0);
        st(w).voice_line = 0;
        read_track(w, s, WAKE_TRACK);
        if !wait_for_loads(w, s, AfterLoads::WakeTrack) {
            return;
        }
    }
    wake_rest(w, s, s0);
}

/// Once the track is in: the light off Harry at half strength, the parasite's model asked, the borders, the bottle in his hand.
pub(super) fn wake_set_up(w: &mut World, s: &mut Services<'_>) {
    light_off_harry(w);
    light_strength(w, q12(0.5));
    chars::load_model(w, s, PARASITE);
    w.events.borders.step = BORDERS_SHOWN;
    w.play.session_flags |= SESSION_CUTSCENE;
    items::held::show(w, false);
    harry::empty_hand(w);
    items::held::hold(&mut w.items, BOTTLE);
}

pub(super) fn wake_rest(w: &mut World, s: &mut Services<'_>, s0: i32) {
    let voices: &[u16] = &WAKE_VOICES;
    let cybil = Walker::Character(0);
    match s0 {
        0..=2 => {
            if s0 <= 1 {
                animate(w, Walker::Harry, 170);
                animate(w, cybil, 8);
                next_step(w);
            }
            advance(w, q12(10.0), 0, q12(24.0), false, true);
            let time = st(w).cutscene_time;
            blood_at_harrys_hand(w, time);
        }
        3..=5 => {
            if s0 == 3 {
                next_step(w);
            }
            if s0 <= 4 {
                animate(w, Walker::Harry, 185);
                next_step(w);
            }
            advance(w, q12(10.0), q12(25.0), q12(58.0), false, true);
        }
        6 | 7 => {
            if s0 == 6 {
                if w.files.length() != 0 {
                    return;
                }
                st(w).cutscene_time = q12(59.0);
                chars::finish_loads(w, s);
                animate(w, Walker::Harry, 160);
                animate(w, cybil, 5);
                set_flag(w, FLAG_462);
                smoke(w, 0);
                say(w, s, 39, voices);
                next_step(w);
            }
            advance(w, q12(10.0), q12(59.0), q12(139.0), false, true);
            smoke(w, 2);
        }
        8 | 9 => {
            if s0 == 8 {
                chars::spawn(w, PARASITE, 0, CENTRE_X, CENTRE_Z, 0, 3);
                let at = w.chars.list.get(1).map_or([0; 3], |c| c.position);
                requests::play_at(w, s, PARASITE_SOUND, at, 32, 0);
                requests::play_at(w, s, PARASITE_LOOP, at, 32, 0);
                smoke(w, 1);
                next_step(w);
            }
            advance(w, q12(10.0), q12(140.0), q12(183.0), false, true);
            parasite_loop(w, s);
            smoke(w, 2);
        }
        10 | 11 => {
            if s0 == 10 {
                requests::request(w, s, CUTSCENE_SOUNDS_END);
                st(w).cutscene_time = q12(186.0);
                animate(w, Walker::Harry, 163);
                smoke(w, 3);
                next_step(w);
            }
            advance(w, q12(5.0), q12(186.0), q12(193.0), false, true);
            parasite_loop(w, s);
        }
        12 | 13 => {
            if s0 == 12 {
                st(w).cutscene_time = q12(195.0);
                if let Some(c) = w.chars.list.get_mut(1) {
                    c.anim.status = c.anim.status.wrapping_add(1);
                }
                animate(w, Walker::Harry, 151);
                next_step(w);
            }
            if st(w).cutscene_time < q12(202.0) {
                parasite_loop(w, s);
            } else {
                requests::stop(w, s, PARASITE_LOOP);
            }
            advance(w, q12(10.0), q12(195.0), q12(213.0), false, true);
        }
        14 | 15 => {
            if s0 == 14 {
                st(w).cutscene_time = q12(216.0);
                chars::despawn(w, 1);
                animate(w, Walker::Harry, 161);
                next_step(w);
            }
            advance(w, q12(10.0), q12(216.0), q12(243.0), false, true);
            if st(w).cutscene_time >= q12(219.0) {
                say(w, s, 17, voices);
            }
        }
        16 | 17 => {
            if s0 == 16 {
                next_step(w);
            }
            say(w, s, 18, voices);
        }
        18 => {
            say(w, s, 19, voices);
            if step(w) != 18 {
                animate(w, cybil, 6);
            }
        }
        19 => say(w, s, 20, voices),
        20 => fade(w, FADE_AUTO, true, FADE_BLACK, q12(1.0)),
        21 | 22 => {
            if s0 == 21 {
                st(w).drift = -0x7A;
                w.harry.anim.visible = false;
                chars::despawn(w, 0);
                st(w).cutscene_time = -1;
                w.environment.flare_off = true;
                light_strength(w, q12(0.3594));
                st(w).chair_gone = true;
                next_step(w);
            }
            fade(w, FADE_AUTO, false, FADE_BLACK, q12(1.0));
        }
        23 => say(w, s, 22, voices),
        24 => say(w, s, 28, voices),
        25 => say(w, s, 34, voices),
        26 => say(w, s, 36, voices),
        27 => {
            requests::request(w, s, CUTSCENE_SOUNDS_END);
            fade(w, FADE_AUTO, true, FADE_BLACK, q12(0.8));
        }
        28 => {
            requests::request(w, s, CUTSCENE_SOUNDS_END);
            fade(w, FADE_AUTO, true, FADE_BLACK, 0);
        }
        _ => {
            smoke(w, 3);
            st(w).cutscene_time = -1;
            harry::restore_weapon(w);
            items::held::hold_last_weapon(&mut w.items);
            back_to_play(w, s, 0);
            crate::maps::reset_animation(crate::maps::first_character(w), false);
            back_to_auto(w, true);
            flashlight_back(w);
            set_flag(w, CYBIL_SAVED);
            set_flag(w, FLAG_450);
            chars::despawn(w, 0);
            chars::despawn(w, 1);
            requests::stop(w, s, PARASITE_SOUND);
            requests::stop(w, s, PARASITE_LOOP);
            w.harry.anim.visible = true;
        }
    }
    if step(w) >= 22 && step(w) <= 27 {
        round_the_merry_go_round(w, s);
    }
    if st(w).cutscene_time > 0 {
        harry_and_cybil_on_track(w);
        let time = st(w).cutscene_time;
        place_on_track(w, 1, PARASITE_TRACK, time);
        camera_and_light_on_track(w);
    }
}

/// Round the merry-go-round's centre with its turn: the camera 5.2 m out at height -2, looking at a point 3.7 m out 704
/// behind; the light 4.8 m out 896 behind at height -1, 39.4 degrees down, facing past the centre; the screen tinted.
fn round_the_merry_go_round(w: &mut World, s: &mut Services<'_>) {
    let turn = st(w).turn as i32;
    let data = std::sync::Arc::clone(&w.data);
    let round = |angle: i32, reach: i32, centre: i32, cos: bool| {
        let side = if cos { maths::cos(&data, angle) } else { maths::sin(&data, angle) };
        (side.wrapping_mul(reach) >> 12).wrapping_add(centre)
    };
    let along = crate::camera::Along::Goes("round the merry-go-round");
    let (x, z) = (round(turn, q12(5.2), CENTRE_X, false), round(turn, q12(5.2), CENTRE_Z, true));
    events::move_camera_along(w, None, x, q12(-2.0), z, along);
    let back = turn - q12(0.172);
    let (x, z) = (round(back, q12(3.7), CENTRE_X, false), round(back, q12(3.7), CENTRE_Z, true));
    events::look_camera_along(w, None, x, q12(-1.0), z, along);
    let light = turn - q12(0.2188);
    let place = [round(light, q12(4.8), CENTRE_X, false), q12(-1.0), round(light, q12(4.8), CENTRE_Z, true)];
    w.environment.attachment.place = place;
    w.environment.attachment.angles = [deg(-39.4), turn.wrapping_add(deg(182.9) as i32) as i16, 0];
    // At entry 2 of the 3D picture's table: under the Brightness Level's grey (entry 0), over the 3D.
    let rect = crate::fade::rect_at(s.canvas, Rect { x: -160, y: -112, width: 320, height: 224 });
    s.canvas.add(Draw {
        layer: crate::fade::BEHIND_THE_GREY,
        blend: Blend::Subtract,
        dither: false,
        kind: engine::draw2d::DrawKind(0),
        shape: Shape::Fill { rect, rgb: Rgb { r: 0, g: 8, b: 48 } },
    });
}

/// Between keyframes 6 and 8 of `time`: blood (9 drops of kind 15) from Monster Cybil at a point in Harry's right hand.
fn blood_at_harrys_hand(w: &mut World, time: i32) {
    if time > q12(6.0) && time < q12(8.0) {
        const RIGHT_HAND: usize = 10;
        let hand = w.harry.bones.world(RIGHT_HAND);
        let moved = hand.apply([10, -17, 30]);
        blood::spill(w, blood::Who::Character(0), moved.map(|c| c << 4), 9, 15);
    }
}

/// The smoke over the character: `mode` 0 starts it from Cybil's second bone, 1 moves it to the parasite's (thinner), 3
/// stops it. Except when stopping, the source follows the bone's point, and the rising smoke is moved by half the change of
/// height.
fn smoke(w: &mut World, mode: u32) {
    if mode != 3 {
        let (y, z, kind) = if st(w).smoke_from_parasite { (-14, 20, PARASITE) } else { (-41, -21, MONSTER_CYBIL) };
        let Some(world) = w.chars.models.kind_mut(kind).map(|m| m.bones.world(1)) else { return };
        let at = world.apply([0, y, z]);
        let height = at[1].wrapping_mul(16);
        let steam_ = &mut w.effects.map_fx.steam;
        steam_.middle_x = at[0].wrapping_mul(16);
        steam_.middle_z = at[2].wrapping_mul(16);
        let drop = (steam_.base as i32).wrapping_sub(height) >> 1;
        steam::shift_heights(w, drop);
        let steam_ = &mut w.effects.map_fx.steam;
        steam_.base = height as i16;
        steam_.top = (steam_.base as i32 - q12(0.2)) as i16;
    }
    match mode {
        0 => {
            let steam_ = &mut w.effects.map_fx.steam;
            steam_.square = true;
            steam_.held = false;
            steam_.slots = 0x1C;
            steam_.radius = 0x266;
            steam_.puff_size = 0x1C;
            steam_.rise = -0x199;
            steam_.rate = 0x51;
            steam_.delay = 0x8000;
            steam_.depth_bias = -0x80;
            steam::start(w);
            st(w).smoke_from_parasite = false;
        }
        1 => {
            let steam_ = &mut w.effects.map_fx.steam;
            steam_.radius = 0x11E;
            steam_.puff_size = 0x10;
            steam_.depth_bias = 0;
            st(w).smoke_from_parasite = true;
        }
        3 => steam::stop(w),
        _ => {}
    }
}

// ---- The Flauros scene -----------------------------------------------------------------------------------------------

/// The Flauros scene (the skip button ends it from step 4 to 62, the glow skipped): see Version 2's account. Harry holds up
/// the Flauros; it glows along its track; it falls and opens over Alessa, its beam strikes her; Dahlia comes; the light
/// gathers at Alessa; Harry is free with his weapon, the Flauros gone from his items. Skipped, it ends as when seen whole:
/// its hum and the falling Flauros's sound stopped, no light begun to gather over the fade out (the original's skip jumped
/// past both stops, and began the light and its hum there).
pub fn flauros_scene(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 4 && step(w) < 63 && skip_pressed(w) {
        glow::skip(w);
        // The stops of steps 31 and 63, which the skip jumps past.
        requests::stop(w, s, glow::GATHERING_SOUND);
        requests::stop(w, s, FLAUROS_FALLS);
        crate::set_play_step(w, 65);
    }
    let s0 = step(w);
    if s0 == 0 {
        harry::freeze(w, s);
        let state = st(w);
        state.loop_mode = 1;
        state.voice_line = 0;
        read_track(w, s, FLAUROS_SCENE);
        if !wait_for_loads(w, s, AfterLoads::FlaurosTrack) {
            return;
        }
    }
    flauros_rest(w, s, s0);
}

/// Once the track is in: the Flauros's model named, everything at its start.
pub(super) fn flauros_set_up(w: &mut World, s: &mut Services<'_>) {
    let model = crate::map::set_model_name(w, "SFLAU_HI");
    let state = st(w);
    state.flauros_model = Some(model);
    state.cutscene_time = 0;
    state.dahlia_on_track = false;
    state.flauros_state = 0;
    w.events.borders.step = BORDERS_SHOWN;
    fade_in_default_speed(w);
    w.play.session_flags |= SESSION_CUTSCENE;
    w.environment.flare_off = true;
    light_off_harry(w);
    light_strength(w, q12(1.0));
    harry::empty_hand(w);
    items::held::show(w, false);
    let _ = s;
    next_step(w);
}

pub(super) fn flauros_rest(w: &mut World, s: &mut Services<'_>, s0: i32) {
    let voices: &[u16] = &FLAUROS_VOICES;
    let alessa = Walker::Character(0);
    let second = Walker::Character(1);
    match s0 {
        0 => {}
        1 => requests::crossfade_to(w, s, FLAUROS_MUSIC),
        2 | 3 => {
            if s0 == 2 {
                animate(w, Walker::Harry, 51);
                animate(w, alessa, 1);
                light_strength(w, q12(1.0));
                next_step(w);
            }
            fade(w, FADE_AUTO, false, FADE_BLACK, 0);
        }
        4 => say(w, s, 42, voices),
        5 | 6 => {
            if s0 == 5 {
                animate(w, alessa, 4);
                next_step(w);
            }
            advance(w, q12(10.0), q12(1.0), q12(24.0), false, true);
        }
        7 => {
            say(w, s, 47, voices);
            advance(w, q12(10.0), q12(1.0), q12(39.0), false, true);
        }
        8 | 9 => {
            if s0 == 8 {
                animate(w, Walker::Harry, 149);
                st(w).frame_over = true;
                crate::input::start_pattern(w, OPEN_RUMBLE);
                next_step(w);
                start_air_blast(w);
            }
            say_anew(w, s, 47);
            advance(w, q12(10.0), q12(1.0), q12(59.0), false, false);
        }
        10 | 11 => {
            if s0 == 10 {
                chars::load_model(w, s, FLAUROS_KIND);
                st(w).frame_over = false;
                next_step(w);
            }
            advance(w, q12(10.0), q12(1.0), q12(59.0), false, true);
        }
        12 | 13 => {
            if s0 == 12 {
                animate(w, alessa, 8);
                next_step(w);
            }
            advance(w, q12(10.0), q12(1.0), q12(79.0), true, true);
        }
        14 => {
            advance(w, q12(10.0), q12(80.0), q12(104.0), true, true);
            light_strength(w, q12(2.0));
            set_flag(w, FLAG_452);
        }
        15 | 16 => {
            if s0 == 15 {
                animate(w, Walker::Harry, 150);
                glow::start_flash(w);
                light_strength(w, q12(0.8));
                next_step(w);
            }
            advance(w, q12(10.0), q12(105.0), q12(114.0), false, true);
        }
        17 => {
            say(w, s, 48, voices);
            advance(w, q12(10.0), q12(105.0), q12(162.0), true, false);
        }
        18 => advance(w, q12(10.0), q12(105.0), q12(162.0), true, true),
        19 | 20 => {
            if s0 == 19 {
                animate(w, Walker::Harry, 152);
                glow::stop_flash(w);
                glow::start_flauros_glow(w);
                st(w).flauros_state = FLAUROS_HELD;
                set_flag(w, FLAG_464);
                light_strength(w, q12(0.7));
                next_step(w);
            }
            say(w, s, 49, voices);
            advance(w, q12(10.0), q12(163.0), q12(199.0), true, false);
        }
        21 => advance(w, q12(10.0), q12(163.0), q12(199.0), true, true),
        22 | 23 => {
            if s0 == 22 {
                animate(w, Walker::Harry, 188);
                light_strength(w, q12(0.6));
                st(w).flauros_state = FLAUROS_DOWN;
                requests::play_at(w, s, FLAUROS_FALLS, [0; 3], FULL_LOUDNESS, EVERYWHERE);
                next_step(w);
            }
            say(w, s, 50, voices);
            advance(w, q12(10.0), q12(200.0), q12(229.0), true, false);
        }
        24 => advance(w, q12(10.0), q12(200.0), q12(229.0), true, true),
        25 | 26 => {
            if s0 == 25 {
                if w.files.length() != 0 {
                    return;
                }
                chars::finish_loads(w, s);
                light_strength(w, q12(1.0));
                requests::play_at(w, s, glow::GATHERING_SOUND, [0; 3], FULL_LOUDNESS, EVERYWHERE);
                glow::stop_flauros_glow(w);
                let [x, _, z] = w.harry.position;
                glow::start_bone_glows(w);
                chars::spawn(w, FLAUROS_KIND, 0, x.wrapping_add(q12(1.0)), z, 128, 3);
                st(w).flauros_state = BIG_FLAUROS;
                next_step(w);
            }
            advance(w, q12(10.0), q12(230.0), q12(299.0), true, true);
        }
        27 | 28 => {
            if s0 == 27 {
                animate(w, alessa, 3);
                next_step(w);
            }
            advance(w, q12(10.0), q12(300.0), q12(310.0), true, true);
        }
        29 | 30 => {
            if s0 == 29 {
                animate(w, Walker::Harry, 51);
                chars::despawn(w, 1);
                st(w).flauros_state = FLAUROS_DOWN;
                next_step(w);
            }
            advance(w, q12(10.0), q12(311.0), q12(357.0), false, true);
        }
        31 | 32 => {
            if s0 == 31 {
                requests::stop(w, s, glow::GATHERING_SOUND);
                requests::stop(w, s, FLAUROS_FALLS);
                requests::play_at(w, s, BEAM_COMES, [0; 3], FULL_LOUDNESS, EVERYWHERE);
                next_step(w);
            }
            advance(w, q12(10.0), q12(311.0), q12(365.0), false, true);
        }
        33 | 34 => {
            if s0 == 33 {
                say(w, s, 51, voices);
                glow::stop_bone_glows(w);
                let at = w.chars.list.first().map_or([0; 3], |c| c.position);
                st(w).beam_target = [at[0], at[1].wrapping_sub(q12(1.0)), at[2]];
                glow::start_beam(w);
                next_step(w);
            }
            events::wait(w, q12(0.2), false);
        }
        35 | 36 => {
            if s0 == 35 {
                requests::play_at(w, s, BEAM_STRIKES, [0; 3], FULL_LOUDNESS, EVERYWHERE);
                next_step(w);
            }
            events::animate(w, AnimCommand::AwaitEnd, alessa, 0, false);
            advance(w, q12(10.0), q12(311.0), q12(386.0), true, false);
        }
        37 | 38 => {
            if s0 == 37 {
                next_step(w);
            }
            events::play_to_end(w, alessa, 5);
            advance(w, q12(10.0), q12(387.0), q12(431.0), true, false);
        }
        39 | 40 => {
            if s0 == 39 {
                animate(w, Walker::Harry, 53);
                glow::stop_beam(w);
                st(w).flauros_state = 0;
                next_step(w);
            }
            advance(w, q12(10.0), q12(432.0), q12(454.0), true, true);
        }
        41 | 42 => {
            if s0 == 41 {
                animate(w, Walker::Harry, 51);
                light_strength(w, q12(0.6));
                next_step(w);
            }
            say(w, s, 52, voices);
            advance(w, q12(10.0), q12(455.0), q12(455.0), true, false);
            if step(w) != 42 {
                requests::request(w, s, CUTSCENE_SOUNDS_END);
            }
        }
        43 | 44 => {
            // Step 43 waits for the voices to end before Dahlia loads.
            let waiting = s0 == 43 && !requests::idle(w);
            if !waiting {
                if s0 == 43 {
                    st(w).cutscene_time = -1;
                    chars::load_model(w, s, DAHLIA);
                    read_track(w, s, DAHLIA_SCENE);
                    next_step(w);
                }
                if w.files.length() == 0 {
                    next_step(w);
                }
            }
        }
        45 => {
            if w.files.length() != 0 {
                return;
            }
            take_track(w, s);
            chars::finish_loads(w, s);
            chars::spawn(w, DAHLIA, 0, q12(-40.0), q12(-40.0), 0, 3);
            clear_flag(w, FLAG_452);
            set_flag(w, FLAG_465);
            light_strength(w, q12(0.6));
            next_step(w);
        }
        46 | 47 => {
            if s0 == 46 {
                animate(w, second, 14);
                st(w).dahlia_on_track = true;
                next_step(w);
            }
            say(w, s, 54, voices);
            advance(w, q12(10.0), 0, q12(10.0), false, true);
        }
        48 | 49 => {
            if s0 == 48 {
                animate(w, alessa, 6);
                next_step(w);
            }
            say(w, s, 54, voices);
            advance(w, q12(10.0), 0, q12(30.0), true, false);
        }
        50 | 51 => {
            if s0 == 50 {
                animate(w, Walker::Harry, 51);
                animate(w, alessa, 9);
                animate(w, second, 12);
                st(w).cutscene_time = q12(31.0);
                next_step(w);
            }
            say(w, s, 56, voices);
        }
        52 => say(w, s, 58, voices),
        53 => say(w, s, 62, voices),
        54 | 55 => {
            if s0 == 54 {
                animate(w, second, 13);
                light_strength(w, q12(0.7));
                next_step(w);
            }
            say(w, s, 71, voices);
            advance(w, q12(10.0), q12(32.0), q12(80.0), false, true);
        }
        56 | 57 => {
            if s0 == 56 {
                animate(w, alessa, 7);
                next_step(w);
            }
            say(w, s, 71, voices);
            advance(w, q12(10.0), q12(32.0), q12(110.0), true, false);
        }
        58 => advance(w, q12(10.0), q12(32.0), q12(110.0), true, true),
        59 | 60 => {
            if s0 == 59 {
                animate(w, Walker::Harry, 123);
                light_strength(w, q12(1.0));
                next_step(w);
            }
            say(w, s, 74, voices);
            advance(w, q12(10.0), q12(111.0), q12(145.0), true, false);
        }
        61 | 62 => {
            if s0 == 61 {
                fade(w, FADE_START, true, FADE_BLACK, q12(0.5));
                fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
                next_step(w);
            }
            say(w, s, 75, voices);
            advance(w, q12(10.0), q12(111.0), q12(145.0), true, false);
        }
        63..=65 => {
            if s0 == 63 {
                next_step(w);
                requests::stop(w, s, glow::GATHERING_SOUND);
            }
            if s0 <= 64 {
                next_step(w);
            }
            fade(w, FADE_AUTO, true, FADE_BLACK, 0);
        }
        _ => {
            if s0 == 66 {
                if w.chars.list.get(1).is_some_and(|c| c.kind == FLAUROS_KIND) {
                    chars::despawn(w, 1);
                }
                next_step(w);
            }
            back_to_play(w, s, 0);
            fade_in_default_speed(w);
            chars::despawn(w, 0);
            chars::despawn(w, 1);
            set_flag(w, FLAUROS_SCENE_OVER);
            crate::items::inventory::remove(w, FLAUROS_ITEM, 1);
            items::held::show(w, true);
            harry::restore_weapon(w);
            requests::request(w, s, CUTSCENE_SOUNDS_END);
            flashlight_back(w);
            w.play.session_flags &= !SESSION_NO_ENEMY_SPAWN;
        }
    }
    if (8..=11).contains(&s0) {
        update_air_blast(w);
    }
    if (15..=18).contains(&s0) {
        hit_wall(w);
    }
    if st(w).frame_over {
        shine::light_picture(w);
    }
    let time = st(w).cutscene_time;
    if time >= 0 {
        place_harry(w, time);
        camera_and_light_on_track(w);
        place_on_track(w, 0, ALESSA_TRACK, time);
        if st(w).dahlia_on_track {
            place_on_track(w, 1, DAHLIA_TRACK, time);
        }
        let flauros = st(w).flauros_state;
        if flauros == FLAUROS_HELD || flauros == FLAUROS_DOWN {
            let (at, angles) = on_track(w, FLAUROS_TRACK, time);
            let state = st(w);
            state.flauros_at = at;
            state.flauros_angles = angles;
            if flauros == FLAUROS_DOWN {
                set_flag(w, FLAUROS_LYING);
            }
        } else {
            clear_flag(w, FLAUROS_LYING);
        }
        if st(w).flauros_state == BIG_FLAUROS {
            place_on_track(w, 1, BIG_FLAUROS_TRACK, time);
        }
    }
    // The light gathers from Dahlia's coming on; over the fade out it goes on, but does not begin (the skip lands there,
    // the track where it was).
    if step(w) >= 48 && (step(w) < 63 || glow::gathers(w)) {
        glow::update_gathering(w, s, time);
    }
}

// ---- The air blast at Alessa's throw ---------------------------------------------------------------------------------

// The owner's addition, not the original's (his pick in SH Studio, Nov 28: the smear and the air blast together): the blast Dahlia throws at Cybil in the last
// room (map7_s03 `heat::Blast`, Version 1's maps/map7_s03.rs `start_blast`, `update_blast`), by the same rule. There it
// starts as she strikes, from the striker's place to her victim's (a quarter of the way, 1 m up, turned toward the
// victim), and is updated each frame of the steps that follow until the scene's next part (her fall and the second after,
// steps 11 to 14). Here it starts as Alessa throws Harry (step 8: his thrown animation, the smear and the rumble start),
// from her place to his, and is updated each frame of the throw's steps until her next animation (8 to 11). Its random
// numbers come from a copy of the game's taken as it starts: the game's own draws, steps and state stay as they are.

/// The blast started from Alessa (character 0) toward Harry.
fn start_air_blast(w: &mut World) {
    let from = w.chars.list.first().map_or([0; 3], |c| c.position);
    let to = w.harry.position;
    let mut random = w.random.clone();
    let mut blast = crate::maps::places::map7_s03::heat::Blast::default();
    blast.start(w, &mut random, from, to);
    st(w).air_blast = Some(Box::new((blast, random)));
}

/// The blast's update for this frame.
fn update_air_blast(w: &mut World) {
    let Some(mut b) = st(w).air_blast.take() else { return };
    let (blast, random) = &mut *b;
    blast.update(w, random);
    st(w).air_blast = Some(b);
}

/// The blasts as this step drew them, handed over (the throw's, then the wall where Harry is struck).
pub(super) fn hand_over_air_blast(w: &World, scene: &mut engine::scene::Frame) {
    let MapState::Map6S04(state) = &w.maps else { return };
    for b in [&state.air_blast, &state.hit_wall].into_iter().flatten() {
        b.0.hand_over(w, scene);
    }
}

// ---- The wall of air where Harry is struck ---------------------------------------------------------------------------

// The owner's addition, not the original's (his pick in SH Studio, Nov 29: "He falls, then he moves and tries to go to
// her. And then he just [hits] a wall of air"; "I approved the whole design"): the same last-room blast where Harry, up
// again after the throw, runs at Alessa in the bright light (steps 15 to 18: his animation 150, the flash, "Damn!") and
// is stopped, by its rule (a quarter of the way from one to the other, 1 m up, turned along the line between them,
// updated each frame of the steps until the scene's next part: here the Flauros glowing, step 19). Its random numbers
// come from a copy of the game's taken as it starts, as the throw's: the game's own draws, steps and state stay as they are.
// - When: as his run is stopped: the keyframe of those steps' track (105 to 162, their own) where Harry is nearest
//   Alessa (119 on the park's track: he stands there a third of a second, then is thrown back).
// - Where: from Harry toward Alessa: the wall stands where the one stopped is, as in the last room it stands where the
//   shot is stopped, so here just in front of him (the ends swapped, the game's numbers kept: a quarter of the way,
//   about a metre).

/// The keyframe of Harry's track, of steps 15 to 18's (105 to 162), where he is nearest Alessa: where his run is stopped.
fn run_stopped(w: &mut World) -> i32 {
    (105..=162)
        .min_by_key(|&k| {
            let (h, a) = (on_track(w, HERO, q12(k as f32)).0, on_track(w, ALESSA_TRACK, q12(k as f32)).0);
            let (x, z) = ((h[0] - a[0]) as i64, (h[2] - a[2]) as i64);
            x * x + z * z
        })
        .unwrap_or(105)
}

/// The wall started as his run is stopped, from Harry toward Alessa (character 0), then updated each frame.
fn hit_wall(w: &mut World) {
    if st(w).hit_wall.is_none() {
        if st(w).cutscene_time < q12(run_stopped(w) as f32) {
            return;
        }
        let from = w.harry.position;
        let to = w.chars.list.first().map_or([0; 3], |c| c.position);
        let mut random = w.random.clone();
        let mut blast = crate::maps::places::map7_s03::heat::Blast::default();
        blast.start(w, &mut random, from, to);
        st(w).hit_wall = Some(Box::new((blast, random)));
    }
    let Some(mut b) = st(w).hit_wall.take() else { return };
    let (blast, random) = &mut *b;
    blast.update(w, random);
    st(w).hit_wall = Some(b);
}

// ---- Alessa seen -----------------------------------------------------------------------------------------------------

/// Harry sees Alessa: her track and Harry's animations load, his weapon put away, Alessa's model; the park's loop grows loud.
/// Harry (53) along the track to keyframe 22 at 0.65 speed; Alessa appears a metre east of him, Harry (70) to keyframe 33
/// slowly, a bright light, the last frame drawn over the picture from then on; a slow fade. The skip button fades out at
/// once (Alessa placed if she wasn't). Then Harry is free, his weapon back.
pub fn alessa_seen(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 2 && step(w) < 6 && skip_pressed(w) {
        crate::set_play_step(w, 6);
    }
    let dt = w.clock.delta_time;
    let state = st(w);
    state.loop_loudness = (state.loop_loudness as i32).wrapping_add(maths::mul_fixed(dt, 64)) as u8;
    if state.loop_loudness >= 128 {
        state.loop_loudness = 128;
    }
    let s0 = step(w);
    if s0 == 0 {
        harry::freeze(w, s);
        set_flag(w, ALESSA_SEEN);
        harry::ask_keyframes(w, s, HARRY_ALESSA_ANIMATIONS, false);
        read_track(w, s, ALESSA_SCENE);
        if !wait_for_loads(w, s, AfterLoads::AlessaTrack) {
            return;
        }
    }
    alessa_rest(w, s, s0);
}

/// Once the track is in: the borders, the weapon put away, Alessa's model, the park's loop centred.
pub(super) fn alessa_set_up(w: &mut World, s: &mut Services<'_>) {
    fade_in_default_speed(w);
    w.events.borders.step = BORDERS_SHOWN;
    st(w).cutscene_time = -1;
    w.play.session_flags |= SESSION_CUTSCENE;
    items::held::show(w, false);
    harry::empty_hand(w);
    load_alone(w, s, ALESSA);
    st(w).loop_mode = 2;
    next_step(w);
}

/// Alessa spawned a metre east of Harry, her model taken in.
fn spawn_alessa(w: &mut World, s: &mut Services<'_>) -> bool {
    if w.files.length() != 0 {
        return false;
    }
    chars::finish_loads(w, s);
    let [x, _, z] = w.harry.position;
    chars::spawn(w, ALESSA, 0, x.wrapping_add(q12(1.0)), z, deg(11.3), 3);
    true
}

pub(super) fn alessa_rest(w: &mut World, s: &mut Services<'_>, s0: i32) {
    match s0 {
        0 => {}
        1 | 2 => {
            if s0 == 1 {
                animate(w, Walker::Harry, 53);
                fade(w, FADE_START, false, FADE_BLACK, 0);
                next_step(w);
            }
            w.clock.delta_time = maths::mul_fixed(w.clock.delta_time, q12(0.65));
            advance(w, q12(10.0), 0, q12(22.0), true, true);
        }
        3 | 4 => {
            if s0 == 3 {
                if !spawn_alessa(w, s) {
                    return;
                }
                animate(w, Walker::Harry, 70);
                light_strength(w, q12(2.5));
                next_step(w);
            }
            advance(w, q12(3.5), q12(23.0), q12(33.0), true, true);
        }
        5 => fade(w, FADE_AUTO, true, FADE_BLACK, q12(1.0)),
        6 => fade(w, FADE_AUTO, true, FADE_BLACK, 0),
        _ => {
            if s0 == 7 {
                if w.chars.list.first().map(|c| c.kind) != Some(ALESSA) && !spawn_alessa(w, s) {
                    return;
                }
                next_step(w);
            }
            back_to_play(w, s, 0);
            set_flag(w, ALESSA_SCENE_OVER);
            items::held::show(w, true);
            harry::restore_weapon(w);
            st(w).loop_loudness = 0;
        }
    }
    if step(w) >= 4 {
        shine::light_picture(w);
    }
    let time = st(w).cutscene_time;
    if time >= 0 {
        camera_along_track(w, time);
        if step(w) >= 4 {
            place_on_track(w, 0, ALESSA_TRACK, time);
            place_harry(w, time);
            w.harry.rotation[1] = w.harry.rotation[1].wrapping_add(deg(22.5));
        } else {
            place_harry(w, time);
        }
    }
    light_above_her(w);
}

// ---- The light above Alessa ------------------------------------------------------------------------------------------

// The owner's addition, not the original's (his pick, Dec 2, of the lights tried here: "I like the one that is on top of
// her. So it will give her some kind of ethereal look"; "for this scene only ... The other scene will play normally").
// Under his Lighting, Real lamp, she stood in the dark in this scene: its one light is Harry's flashlight, raised to 2.5
// and thrown away from her (docs/plan/packaging.md, Dec 2, 2:26 am). A light of its own is set here as the game's scenes
// set theirs (the lighthouse's lamp: a place, pointing down, a strength): 2.4 m above her feet, straight down, at 0.3,
// while the scene shows her (from the step she appears, along her track, through the fade out), none once the scene is
// over. The park's other scenes with her (the Flauros's) have none. The game's rules, draws and light stay as they are;
// the renderer's lamp alone takes it (gpu looks.wgsl `second_shade`).

/// How high above her feet the light is, and how strong (4.12).
const LIGHT_ABOVE_HEIGHT: i32 = q12(2.4);
const LIGHT_ABOVE_STRENGTH: i16 = q12(0.3) as i16;

/// The light above Alessa (character 0) while the scene shows her (from step 4), pointing straight down; none otherwise.
fn light_above_her(w: &mut World) {
    let shown = step(w) >= 4;
    let her = w.chars.list.first().filter(|c| shown && c.used && c.kind == ALESSA).map(|c| c.position);
    st(w).light_above = her.map(|[x, y, z]| Attachment {
        strength: LIGHT_ABOVE_STRENGTH,
        bone: None,
        turn_bone: None,
        place: [x, y.wrapping_sub(LIGHT_ABOVE_HEIGHT), z],
        angles: [deg(-90.0), 0, 0],
    });
}

/// The light above Alessa as this step left it, handed over beside the step's own light.
pub(super) fn hand_over_light_above(w: &World, scene: &mut engine::scene::Frame) {
    let MapState::Map6S04(state) = &w.maps else { return };
    if let Some(light) = &state.light_above {
        crate::map::hand_over_second_light(w, light, scene);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The light above Alessa: 2.4 m above her feet, straight down, at 0.3, while the scene shows her (from step 4);
    /// none before she appears, nor once the scene is over (back to play: step 0). Handed over beside the step's own
    /// light alone, as the second, pointing down.
    #[test]
    fn the_light_above_her_is_her_scenes_alone() {
        let sine = (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect();
        let mut w = World { data: std::sync::Arc::new(crate::data::GameData { sine, ..Default::default() }), ..World::default() };
        let feet = [q12(10.0), q12(-1.0), q12(20.0)];
        w.chars.list.push(chars::Character { used: true, kind: ALESSA, position: feet, ..Default::default() });
        for (s0, on) in [(3, false), (4, true), (6, true), (0, false)] {
            w.states.play_steps[0] = s0;
            light_above_her(&mut w);
            assert_eq!(st(&mut w).light_above.is_some(), on, "step {s0}");
        }
        w.states.play_steps[0] = 5;
        light_above_her(&mut w);
        let light = st(&mut w).light_above.expect("shown");
        assert_eq!((light.place, light.angles, light.strength, light.bone), ([feet[0], feet[1] - q12(2.4), feet[2]], [deg(-90.0), 0, 0], 1228, None));
        let mut scene = engine::scene::Frame::default();
        hand_over_light_above(&w, &mut scene);
        assert!(scene.lights.is_empty());
        scene.lights.push(engine::scene::Light::default());
        hand_over_light_above(&w, &mut scene);
        let second = &scene.lights[1];
        assert_eq!((second.direction, second.strength, second.place[1]), ([0.0, 1.0, 0.0], 1228.0 / 4096.0, (q12(-1.0) - q12(2.4)) as f32 / 4096.0));
    }
}

#[cfg(test)]
mod flauros_tests {
    use engine::controller::Buttons;

    use super::*;
    use crate::chars::testing::{data, sine, with_services, world};
    use crate::data::SoundEffect;
    use crate::sound::notes::{Bank, Program, Tone};

    /// The hum's program in the test's bank; every other sound is program 0's.
    const HUM: u8 = 1;

    /// The park in the Flauros scene at `step`, its track at `time`, the skip button free to press; a bank whose
    /// program 1 is the hum's alone.
    fn scene_at(step: i32, time: i32) -> World {
        let mut d = data();
        d.sine = sine();
        d.pitches = (0..1536).map(|i| (4096.0 * 2f64.powf(i as f64 / 1536.0)) as u16).collect();
        d.exp2_neg = vec![4096; 32];
        d.sound_effects = vec![SoundEffect { tone: 0, bank: 1, program: 0, note: 60, volume_offset: 0 }; 400];
        d.sound_effects[(glow::GATHERING_SOUND - 1280) as usize].program = HUM;
        let mut w = world(d);
        w.map.name = NAME.into();
        w.clock.delta_time_raw = 136;
        let tone = Tone { volume: 127, pan: 64, centre: 60, lowest: 0, highest: 127, sample: 1, ..Tone::default() };
        let program = Program { volume: 127, pan: 64, tones: vec![tone] };
        w.sound.voices.open_bank(1, Bank { volume: 127, pan: 64, programs: vec![program.clone(), program], sounds: Vec::new() });
        w.sound.requests.effects_volume = 100;
        w.sound.requests.option_effects = 127;
        w.input.pads = vec![crate::input::Pad::default()];
        w.options.controls[2] = Buttons::NORTH;
        let state = st(&mut w);
        state.glow = glow::Glow::start();
        state.cutscene_time = time;
        crate::set_play_state(&mut w, PlayState::EventCall);
        crate::set_play_step(&mut w, step);
        w
    }

    fn hum_plays(w: &World) -> bool {
        w.sound.voices.voices.iter().any(|v| v.playing > 0 && v.program == HUM)
    }

    /// The scene to its end, the skip button pressed on its first frame; whether the hum played on any frame after that,
    /// and whether it still plays when Harry is free.
    fn skipped(w: &mut World, s: &mut Services<'_>) -> (bool, bool) {
        w.input.pads[0].pressed = Buttons::NORTH;
        let mut heard = false;
        for _ in 0..600 {
            flauros_scene(w, s);
            crate::fade::update_fade(w, s);
            w.input.pads[0].pressed = Buttons::NONE;
            heard |= hum_plays(w);
            if w.states.play_state == PlayState::Gameplay {
                break;
            }
        }
        assert!(flag(w, FLAUROS_SCENE_OVER), "the scene ended");
        (heard, hum_plays(w))
    }

    /// Skipped before the light has begun to gather, the light does not begin over the fade out, nor its hum: at step 39
    /// the first track stands past the gathering's time.
    #[test]
    fn a_skip_starts_no_hum() {
        with_services(std::path::Path::new("/nonexistent"), |s| {
            let mut w = scene_at(39, q12(440.0));
            assert_eq!(skipped(&mut w, s), (false, false));
        });
    }

    /// Skipped while the hum plays (the glow's, steps 25 to 30; the gathering light's, from step 56), it is stopped, as
    /// the scene seen whole stops it.
    #[test]
    fn a_skip_stops_the_hum_that_plays() {
        with_services(std::path::Path::new("/nonexistent"), |s| {
            let mut w = scene_at(26, q12(240.0));
            requests::play_at(&mut w, s, glow::GATHERING_SOUND, [0; 3], FULL_LOUDNESS, EVERYWHERE);
            assert!(hum_plays(&w));
            assert_eq!(skipped(&mut w, s), (false, false));

            let mut w = scene_at(57, q12(100.5));
            glow::update_gathering(&mut w, s, q12(100.5));
            assert!(hum_plays(&w));
            assert_eq!(skipped(&mut w, s), (false, false));
        });
    }
}
