// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's scripted states while a script holds him (decisions HARRYFRAME, MAPNAME; translation
//! actor/player/map_states.rs, the map hook B8): each scripted state plays a walk, run, turn or one of the map's special
//! animations on both his bodies, with the keyframe its sounds are timed by, its footsteps and sounds, and the held item
//! shown or put away. Every map's code holds the same state machine; only the states a map has (and its keyframe
//! overrides) differ, listed by the running map's name; a few states differ in one map (map0_s01, map1_s03, map5_s02,
//! map7_s03), asked by name.
//!
//! The whole of Version 1's function, every map's states: its poses first, then its sounds, each half in Version 1's
//! order so the two read side by side. A state a map lists and no arm plays would stop the event that waits for its
//! animation: the test `every_state_of_every_map_has_its_pose` runs them all.

use engine::Services;

use super::logic::{blend_to_special, start_special};
use super::scripts::{PLAYBACK_END, map_animation_state, walk};
use super::sounds::play_animation_sound;
use super::{Harry, flag, set_state};
use crate::{World, chars, maths, sound};

/// The scripted states each map has (map_states.rs:21-66), by the running map's name, every map's.
const MAP_STATES: [(&str, &[i32]); 43] = [
    ("map0_s00", &[51, 52, 53, 54, 55, 56, 57, 74, 84, 131]),
    ("map0_s01", &[51, 52, 53, 70, 71, 76, 77, 78, 89, 90, 91, 92, 93, 110, 131, 132]),
    ("map0_s02", &[52]),
    ("map1_s00", &[52, 87, 88]),
    ("map1_s01", &[52, 59, 60, 83, 85, 122]),
    ("map1_s02", &[52, 53, 54, 55, 56, 57, 59, 60, 74, 94, 95, 97, 98, 106]),
    ("map1_s03", &[52, 59, 60, 85, 86, 99, 100, 107, 108, 122]),
    ("map1_s04", &[52]),
    ("map1_s05", &[52]),
    ("map1_s06", &[52, 59, 60]),
    ("map2_s00", &[52, 59, 60]),
    ("map2_s01", &[51, 52, 111, 113, 131]),
    ("map2_s02", &[52]),
    ("map2_s03", &[52]),
    ("map2_s04", &[52]),
    ("map3_s00", &[51, 52, 72, 115, 131]),
    ("map3_s01", &[52, 59, 60]),
    ("map3_s02", &[52]),
    ("map3_s03", &[52, 59, 60, 146, 147, 154]),
    ("map3_s04", &[51, 52, 59, 60, 125, 131]),
    ("map3_s05", &[52, 53, 54, 55, 56, 57, 59, 60, 69, 81, 105, 116, 141]),
    ("map3_s06", &[51, 52, 111, 117, 131]),
    ("map4_s00", &[52]),
    ("map4_s01", &[51, 52, 53, 69, 72, 105, 116, 118, 119, 120, 121, 124, 130, 131, 140, 142, 153, 186]),
    ("map4_s02", &[52]),
    ("map4_s03", &[52, 123, 128, 129]),
    ("map4_s04", &[51, 52, 53, 117, 131, 134, 135]),
    ("map4_s05", &[52, 53, 54, 55, 56, 57, 109]),
    ("map4_s06", &[52]),
    ("map5_s00", &[52, 59, 60, 87, 88, 114]),
    ("map5_s01", &[52]),
    ("map5_s02", &[51, 52, 59, 60, 66, 70, 73, 131, 153, 164, 165, 166, 186]),
    ("map5_s03", &[51, 52, 59, 60, 69, 105, 131, 159, 169, 187]),
    ("map6_s00", &[52, 53, 114, 126, 127, 133]),
    ("map6_s01", &[51, 52, 70, 71, 113, 131, 132]),
    ("map6_s02", &[51, 52, 53, 71, 111, 131, 132, 175]),
    ("map6_s03", &[52, 87, 88]),
    ("map6_s04", &[51, 52, 53, 70, 113, 123, 131, 149, 150, 151, 152, 160, 161, 162, 163, 167, 168, 170, 185, 188, 189]),
    ("map6_s05", &[52]),
    ("map7_s00", &[52, 53, 54, 55, 56, 57, 135, 136, 137, 138, 139]),
    ("map7_s01", &[51, 52, 53, 54, 55, 56, 57, 59, 60, 72, 131, 145, 148, 155, 156, 157, 158, 167]),
    ("map7_s02", &[51, 52, 59, 60, 72, 131, 143, 144, 146, 147, 148, 155, 156, 157, 158]),
    ("map7_s03", &[51, 52, 131, 153, 162, 171, 172, 173, 174, 176, 177, 178, 179, 180, 181, 182, 183, 184, 186]),
];

/// The keyframes the states' sounds are timed by that a map moves (map_states.rs:21-66): each map's own numbers by
/// state.
const MAP_KEYFRAMES: [(&str, i32, i32); 41] = [
    ("map1_s01", 59, 873),
    ("map1_s01", 60, 888),
    ("map1_s02", 59, 903),
    ("map1_s02", 60, 918),
    ("map1_s03", 59, 903),
    ("map1_s03", 60, 918),
    ("map1_s03", 122, 1093),
    ("map1_s06", 59, 678),
    ("map1_s06", 60, 693),
    ("map2_s00", 59, 946),
    ("map2_s00", 60, 961),
    ("map2_s01", 113, 723),
    ("map3_s01", 59, 957),
    ("map3_s01", 60, 972),
    ("map3_s03", 146, 954),
    ("map3_s03", 147, 988),
    ("map3_s04", 59, 957),
    ("map3_s04", 60, 972),
    ("map3_s05", 59, 957),
    ("map3_s05", 60, 972),
    ("map4_s01", 69, 678),
    ("map4_s03", 123, 877),
    ("map4_s04", 117, 678),
    ("map5_s00", 59, 831),
    ("map5_s00", 60, 846),
    ("map5_s00", 87, 857),
    ("map5_s00", 88, 894),
    ("map5_s02", 59, 801),
    ("map5_s02", 60, 816),
    ("map5_s02", 153, 889),
    ("map5_s03", 59, 801),
    ("map5_s03", 60, 816),
    ("map5_s03", 69, 828),
    ("map6_s00", 114, 956),
    ("map6_s01", 113, 700),
    ("map6_s02", 111, 915),
    ("map6_s04", 167, 1347),
    ("map7_s02", 59, 862),
    ("map7_s02", 60, 877),
    ("map7_s03", 153, 816),
    ("map7_s03", 162, 837),
];

/// The keyframes the states' sounds are timed by when the map does not move them (map_states.rs's header defaults).
const DEFAULT_KEYFRAMES: [(i32, i32); 16] = [
    (59, 927),
    (60, 942),
    (69, 984),
    (87, 873),
    (88, 910),
    (111, 678),
    (113, 1084),
    (114, 932),
    (117, 723),
    (122, 961),
    (123, 693),
    (146, 1074),
    (147, 1108),
    (153, 1036),
    (162, 1237),
    (167, 1070),
];

/// The keyframe state `state`'s sounds are timed by: the map's own, else the game's default (map_states.rs).
fn keyframe_of(map: &str, state: i32) -> i32 {
    MAP_KEYFRAMES
        .iter()
        .find(|&&(m, s, _)| m == map && s == state)
        .map(|&(.., k)| k)
        .or_else(|| DEFAULT_KEYFRAMES.iter().find(|&&(s, _)| s == state).map(|&(_, k)| k))
        .unwrap_or(0)
}

/// The states that only play one of the map's special animations (map_states.rs:968-1000): the state, blended (else
/// started at once), the animation, the keyframe its sounds are timed by (0 none, -1 the map's), and whether the held
/// item is shown or put away after.
const PLAIN_STATES: [(i32, bool, i32, i32, bool); 79] = [
    (72, true, 340, 0, false),
    (83, true, 355, 0, true),
    (86, true, 362, 0, true),
    (94, true, 356, 0, true),
    (95, true, 368, 0, true),
    (99, true, 373, 0, true),
    (100, true, 372, 0, true),
    (106, true, 382, 0, false),
    (107, true, 384, 0, true),
    (108, true, 383, 0, true),
    (109, true, 385, 0, false),
    (114, true, 390, -1, false),
    (115, true, 391, 699, false),
    (116, false, 392, 0, false),
    (118, true, 394, 750, false),
    (119, true, 395, 0, false),
    (120, true, 396, 779, false),
    (121, true, 397, 807, false),
    (124, false, 401, 846, false),
    (125, false, 402, 0, false),
    (126, false, 403, 980, false),
    (127, false, 404, 1002, false),
    (130, false, 407, 967, false),
    (132, true, 343, 0, false),
    (77, false, 352, 0, false),
    (78, false, 353, 0, false),
    (89, false, 363, 948, false),
    (91, true, 365, 1027, false),
    (92, true, 366, 0, false),
    (93, true, 367, 1055, false),
    (110, true, 386, 0, false),
    (111, true, 387, -1, false),
    (113, true, 389, -1, false),
    (117, false, 393, -1, false),
    (123, true, 399, -1, false),
    (128, false, 405, 0, false),
    (129, false, 406, 0, false),
    (133, true, 408, 1039, false),
    (135, false, 410, 0, true),
    (136, true, 411, 0, true),
    (137, true, 412, 0, true),
    (138, true, 413, 728, true),
    (139, false, 414, 0, true),
    (140, false, 415, 982, false),
    (141, true, 416, 1066, true),
    (142, true, 417, 1016, true),
    (143, true, 418, 0, true),
    (144, false, 419, 0, true),
    (145, false, 420, 0, true),
    (146, true, 421, -1, true),
    (147, false, 422, -1, false),
    (148, true, 423, 0, true),
    (149, true, 424, 728, false),
    (150, false, 425, 793, true),
    (152, false, 427, 0, true),
    (153, true, 428, -1, false),
    (155, true, 430, 678, true),
    (156, true, 431, 733, true),
    (157, true, 432, 793, true),
    (158, true, 433, 834, true),
    (159, false, 434, 170, false),
    (160, false, 435, 1126, false),
    (175, true, 450, 0, false),
    (164, false, 439, 0, false),
    (166, true, 441, 0, false),
    (187, true, 462, 0, true),
    (189, false, 464, 0, false),
    (162, true, 437, -1, true),
    (163, false, 438, 0, false),
    (167, true, 442, -1, false),
    (168, true, 443, 1363, false),
    (171, true, 446, 937, false),
    (172, false, 447, 961, false),
    (173, false, 448, 0, false),
    (174, false, 449, 0, false),
    (182, false, 457, 0, false),
    (183, false, 458, 1358, false),
    (185, false, 460, 1363, false),
    (188, true, 463, 0, true),
];

/// Whether map `map` has scripted state `state` (the reset, 52, every map has).
pub(super) fn map_has(map: &str, state: i32) -> bool {
    state == RESET || MAP_STATES.iter().any(|(m, states)| *m == map && states.contains(&state))
}

/// The states' sounds (map_states.rs:97-112).
const SOUND_1283: i32 = 1283;
const SOUND_1369: i32 = 1369;
const SOUND_1385: i32 = 1385;
const SOUND_1386: i32 = 1386;
const SOUND_1456: i32 = 1456;
const SOUND_1539: i32 = 1539;
const SOUND_1619: i32 = 1619;
const SOUND_1623: i32 = 1623;
const SOUND_1626: i32 = 1626;
const SOUND_1627: i32 = 1627;
const SOUND_1628: i32 = 1628;
const SOUND_1629: i32 = 1629;
const SOUND_1638: i32 = 1638;
const SOUND_1671: i32 = 1671;

/// The reset state, every map's (map_states.rs:14-15).
const RESET: i32 = 52;

/// The sound of the match lit, and its volume (map_states.rs:91, :334).
const MATCH_LIT: i32 = 1356;

/// The ladders' footstep (map_states.rs, states 87 and 88).
const LADDER_STEP: i32 = 1423;

/// The phone's story flag: set while Harry holds the phone to his ear (states 97 and 98 of map1_s02).
const PHONE_FLAG: i32 = 99;

/// A state's blow that spills the other character's blood (map_states.rs:91, :430-443, :478-490): done this swing (bit
/// 6 of Harry's flags), and where the blood spills, each place's own point (the game's data): the bar's shot (state 165
/// of map5_s02), the park's (state 151 of map6_s04).
const BLOW_DONE: i32 = flag::UNK_6;
const BAR_BLOOD: [i32; 3] = [575037, -2252, 93224];
const PARK_BLOOD: [i32; 3] = [61194, -204, 417792];

/// The controller's shake at the sound of states 149 and 150 (map6_s04): its pattern and strength.
const SHAKE: (i32, u8) = (8, 0x30);

/// The first keyframe of the running map's Harry animation at status `status` (0 where it has none).
fn map_anim_start(w: &World, status: i32) -> i32 {
    w.data.maps.map(&w.map.name).and_then(|m| m.harry_anims.get(usize::try_from(status - 76).ok()?)).map_or(0, |a| a.start_keyframe as i32)
}

/// The held item shown or hidden, and the hand's mesh, when a state starts (map_states.rs:125-143): the reset state
/// shows it and gives the hand of the weapon's kind; any other hides it and gives the empty hand (the late hand after
/// keyframe 958).
fn show_held_item(w: &mut World, late_hand: bool) {
    if w.harry.state == RESET {
        crate::items::held::show(w, true);
        let variant = match w.items.weapon.attack as i32 {
            0 | 1 | 2 | 4 | 5 | 6 | 7 | 10 | 11 | 12 | 14 | 15 | 16 | 17 | 20 | 21 | 22 | 24 | 25 | 26 | 27 => 2,
            32 | 34 | 35 => 3,
            33 => 4,
            _ => return,
        };
        super::anims::swap_meshes(w, super::anims::RIGHT_HAND | variant);
    } else {
        crate::items::held::show(w, false);
        let variant = if late_hand && w.harry.upper.anim.keyframe >= 958 { 5 } else { 1 };
        super::anims::swap_meshes(w, super::anims::RIGHT_HAND | variant);
    }
}

/// A footstep's frame: the walking body's status and keyframe, where he is, the ground's sound.
#[derive(Clone, Copy)]
struct Footstep {
    now: (i32, i32),
    at: [i32; 3],
    sound: i32,
}

/// Harry's scripted states while a script holds him (map_states.rs:144-965; see the module). Both halves keep
/// Version 1's order, arm for arm.
pub(super) fn script_states(w: &mut World, s: &mut Services<'_>) {
    let data = std::sync::Arc::clone(&w.data);
    let states = MAP_STATES.iter().find(|(m, _)| *m == w.map.name).map_or(&[][..], |(_, states)| *states);
    let has = |state: i32| state == RESET || states.contains(&state);
    let delta_time = w.clock.delta_time;
    let pace = |k: i32| k.wrapping_mul(delta_time) / 136;
    let mut heading = 0;
    let h = &mut w.harry;
    h.script_speed = 0;
    h.script_turn = 0;
    h.step_loudness >>= 1;
    h.gas_timer = 0;
    crate::combat::weapons::step_motor_sounds(w, Some(&mut *s), 0, -1);
    let h = &mut w.harry;
    h.idle_time = 0;
    h.exhaustion = 0;
    let slow = |h: &mut Harry| {
        if h.speed != 0 {
            h.speed = h.speed.wrapping_sub(pace(1638).wrapping_mul(2) as i16);
            if h.speed < 0 {
                h.speed = 0;
            }
        }
    };
    let both = |h: &mut Harry, anim: i32| {
        if h.upper.state_step == 0 {
            h.upper.anim.status = anim as u8;
            h.upper.state_step = h.upper.state_step.wrapping_add(1);
        }
        if h.state_step == 0 {
            h.anim.status = anim as u8;
            h.state_step = h.state_step.wrapping_add(1);
        }
    };
    let control_once = |h: &mut Harry| {
        if h.upper.control_state == 0 {
            h.upper.control_state = h.upper.control_state.wrapping_add(1);
        }
    };
    // The cutscene's walk asks for another walk state: each state lists the walks it follows.
    let follow_cutscene = |h: &mut Harry, run: bool, walking: bool, right: bool, left: bool| {
        let next = match h.cutscene_walk {
            walk::RUN_FORWARD if run => 54,
            walk::WALK_FORWARD if walking => 53,
            walk::TURN_RIGHT if right => 56,
            walk::TURN_LEFT if left => 57,
            _ => return,
        };
        set_state(h, next);
    };
    // A restart asked by a script.
    let restart_if_asked = |h: &mut Harry| {
        if h.restart_asked != 0 {
            set_state(h, RESET);
            h.restart_asked = 0;
        }
    };
    let show = |w: &mut World, shown: bool| crate::items::held::show(w, shown);
    let state = w.harry.state;
    // The lower body's keyframe as the state starts its frame.
    let kf = w.harry.anim.keyframe as i32;
    // The keyframe the state's sounds are timed by.
    let mut keyframe = 0;
    match state {
        51 | 131 if has(state) => {
            let h = &mut w.harry;
            slow(h);
            h.script_turn = 0;
            h.script_speed = h.speed as i32;
            if state == 51 {
                start_special(w, 400);
            } else {
                blend_to_special(w, 400);
            }
            let h = &mut w.harry;
            control_once(h);
            follow_cutscene(h, false, false, true, true);
            restart_if_asked(h);
            h.move_heading = 0;
        }
        RESET => {
            let h = &mut w.harry;
            slow(h);
            h.script_turn = 0;
            h.script_speed = h.speed as i32;
            both(h, 26 << 1);
            control_once(h);
            follow_cutscene(h, false, false, true, true);
            restart_if_asked(h);
            h.move_heading = 0;
        }
        53 if has(53) => {
            let h = &mut w.harry;
            if h.speed > 5734 {
                h.speed = h.speed.wrapping_sub(pace(1638).wrapping_mul(2) as i16);
                if h.speed < 5734 {
                    h.speed = 5734;
                }
            } else if h.speed < 5734 {
                if h.anim.keyframe >= 2 {
                    h.speed = h.speed.wrapping_add(pace(1638) as i16);
                }
                h.speed = h.speed.clamp(0, 5734);
            }
            h.script_speed = h.speed as i32;
            both(h, 2 << 1);
            control_once(h);
            follow_cutscene(h, true, false, true, true);
            restart_if_asked(h);
            h.move_heading = 0;
        }
        54 if has(54) => {
            let h = &mut w.harry;
            if h.speed > 16384 {
                h.speed = h.speed.wrapping_sub(pace(1638) as i16);
                if h.speed < 16384 {
                    h.speed = 16384;
                }
            } else if h.speed < 16384 {
                h.speed = h.speed.wrapping_add(pace(3072) as i16);
                h.speed = h.speed.clamp(0, 16384);
            }
            h.script_speed = h.speed as i32;
            both(h, 3 << 1);
            control_once(h);
            follow_cutscene(h, false, true, true, true);
            restart_if_asked(h);
            h.move_heading = 0;
        }
        55 if has(55) => {
            let h = &mut w.harry;
            h.script_speed = h.speed as i32;
            both(h, 4 << 1);
            control_once(h);
            restart_if_asked(h);
            h.move_heading = 2048;
            heading = 2048;
        }
        56 | 57 if has(state) => {
            let right = state == 56;
            let h = &mut w.harry;
            slow(h);
            h.script_speed = h.speed as i32;
            h.script_turn = delta_time.wrapping_mul(if right { 7 } else { -7 });
            both(h, if right { 13 << 1 } else { 12 << 1 });
            control_once(h);
            follow_cutscene(h, true, true, !right, right);
            restart_if_asked(h);
            h.move_heading = 0;
            h.flex_y = if right { -320 } else { 320 };
        }
        59 | 60 if has(state) => {
            blend_to_special(w, if state == 59 { 300 } else { 301 });
            keyframe = keyframe_of(&w.map.name, state);
            restart_if_asked(&mut w.harry);
        }
        66 if has(66) => {
            blend_to_special(w, 312);
            restart_if_asked(&mut w.harry);
            show_held_item(w, false);
        }
        70 if has(70) => {
            blend_to_special(w, 342);
            restart_if_asked(&mut w.harry);
            if w.map.name == "map0_s01" {
                show(w, false);
            }
        }
        71 if has(71) => {
            start_special(w, 343);
            restart_if_asked(&mut w.harry);
        }
        73 if has(73) => {
            blend_to_special(w, 341);
            restart_if_asked(&mut w.harry);
        }
        74 if has(74) => {
            blend_to_special(w, 350);
            restart_if_asked(&mut w.harry);
        }
        // The match lit as the animation ends; the held item put away from keyframe 983.
        84 if has(84) => {
            blend_to_special(w, 356);
            w.harry.speed = 0;
            if map_animation_state(w) == PLAYBACK_END && !w.harry.match_lit {
                w.harry.match_lit = true;
                let at = w.harry.position;
                sound::requests::play_at(w, s, MATCH_LIT, at, 128, 0);
            }
            if kf >= 983 {
                show(w, false);
            }
        }
        // The reach into a locker: map1_s03's with the empty hand, map1_s01's with the hand that changes late.
        85 if has(85) => {
            blend_to_special(w, 361);
            if w.map.name == "map1_s03" {
                show(w, false);
                super::weapon::show_empty_hand(w);
            } else {
                keyframe = 949;
                show_held_item(w, true);
            }
            restart_if_asked(&mut w.harry);
        }
        87 | 88 if has(state) => {
            start_special(w, if state == 87 { 358 } else { 359 });
            keyframe = keyframe_of(&w.map.name, state);
            restart_if_asked(&mut w.harry);
            show_held_item(w, false);
        }
        // The phone picked up: its story flag set from keyframe 1065, the phone in his hand from 1090.
        97 if has(97) => {
            if kf >= 1065 {
                w.save.set_story_flag(PHONE_FLAG);
            }
            show(w, kf >= 1090);
            blend_to_special(w, 370);
            keyframe = 1062;
            restart_if_asked(&mut w.harry);
        }
        // The phone put down: its story flag cleared from keyframe 1147.
        98 if has(98) => {
            blend_to_special(w, 371);
            keyframe = 1062;
            restart_if_asked(&mut w.harry);
            if kf >= 1147 {
                w.save.clear_story_flag(PHONE_FLAG);
            }
        }
        69 | 105 if has(69) || has(105) => {
            start_special(w, 331);
            keyframe = keyframe_of(&w.map.name, 69);
            restart_if_asked(&mut w.harry);
            show_held_item(w, false);
        }
        // The step back: his speed eased to 1177 between keyframes +3 and +24, then slowed to a stop; he moves backward.
        81 if has(81) => {
            keyframe = 998;
            const SLOW: i16 = 1177;
            let h = &mut w.harry;
            if kf >= keyframe + 3 {
                if kf <= keyframe + 24 {
                    if h.speed > SLOW {
                        h.speed = h.speed.wrapping_sub(pace(1638).wrapping_mul(2) as i16);
                        if h.speed < SLOW {
                            h.speed = SLOW;
                        }
                    } else if h.speed < SLOW {
                        if kf > 998 {
                            h.speed = h.speed.wrapping_add(pace(1638) as i16);
                        }
                        h.speed = h.speed.clamp(0, SLOW);
                    }
                } else {
                    slow(h);
                }
            }
            h.script_speed = h.speed as i32;
            start_special(w, 360);
            heading = 2048;
            restart_if_asked(&mut w.harry);
        }
        134 if has(134) => {
            blend_to_special(w, 409);
            restart_if_asked(&mut w.harry);
            show_held_item(w, false);
            if w.harry.anim.status & 1 != 0 {
                // Both bodies follow the first character's animation, 261 keyframes behind the map animation's start.
                let first = map_anim_start(w, w.harry.anim.status as i32);
                let npc_time = w.chars.list.first().map_or(0, |c| c.anim.time);
                let follow = (first << 12).wrapping_add(npc_time).wrapping_sub(261 << 12);
                w.harry.upper.anim.time = follow;
                w.harry.anim.time = follow;
                restart_if_asked(&mut w.harry);
                w.harry.anim.keyframe = (w.harry.anim.time >> 12) as i16;
                w.harry.upper.anim.keyframe = (w.harry.upper.anim.time >> 12) as i16;
            }
        }
        // The park's blow: the second character's blood at keyframes +7 and +11, once each.
        151 if has(151) => {
            keyframe = 1106;
            if (kf == keyframe + 11 || kf == keyframe + 7) && w.harry.flags & BLOW_DONE == 0 {
                crate::effects::blood::spill(w, crate::effects::blood::Who::Character(1), PARK_BLOOD, 3, 3);
                w.harry.flags |= BLOW_DONE;
            }
            if kf == keyframe + 8 || kf == keyframe + 19 {
                w.harry.flags &= !BLOW_DONE;
            }
            blend_to_special(w, 426);
            restart_if_asked(&mut w.harry);
        }
        154 if has(154) => {
            keyframe = 1006;
            show(w, kf <= keyframe + 72);
            blend_to_special(w, 429);
            restart_if_asked(&mut w.harry);
        }
        161 if has(161) => {
            start_special(w, 436);
            keyframe = 1207;
            restart_if_asked(&mut w.harry);
            if kf == 1236 {
                set_state(&mut w.harry, 189);
            }
        }
        169 if has(169) => {
            keyframe = 864;
            show(w, kf <= keyframe + 19);
            blend_to_special(w, 444);
            restart_if_asked(&mut w.harry);
        }
        186 if has(186) => {
            blend_to_special(w, 461);
            if w.map.name == "map5_s02" {
                keyframe = 889;
            }
            restart_if_asked(&mut w.harry);
        }
        // The bar's shot: fired at keyframe +5, the second character's blood with it.
        165 if has(165) => {
            keyframe = 953;
            if kf == keyframe + 5 && w.harry.flags & BLOW_DONE == 0 {
                let heading = w.harry.rotation[1];
                crate::effects::gunfire::shot(w, 32, 0x340, heading, crate::effects::gunfire::Shooter::Harry);
                crate::effects::blood::spill(w, crate::effects::blood::Who::Character(1), BAR_BLOOD, 3, 3);
                w.harry.flags |= BLOW_DONE;
            }
            if kf == keyframe + 22 {
                w.harry.flags &= !BLOW_DONE;
            }
            start_special(w, 440);
            restart_if_asked(&mut w.harry);
        }
        176 if has(176) => {
            keyframe = 1087;
            show(w, true);
            blend_to_special(w, 451);
            restart_if_asked(&mut w.harry);
        }
        179 if has(179) => {
            keyframe = 1198;
            show(w, kf >= keyframe + 23);
            blend_to_special(w, 454);
            restart_if_asked(&mut w.harry);
        }
        170 if has(170) => {
            blend_to_special(w, 445);
            restart_if_asked(&mut w.harry);
            keyframe = 1411;
            show(w, kf < 1417);
        }
        76 if has(76) => {
            start_special(w, 351);
            keyframe = 827;
            restart_if_asked(&mut w.harry);
            show(w, !(kf > keyframe + 33 && kf < keyframe + 46));
        }
        90 if has(90) => {
            start_special(w, 344);
            restart_if_asked(&mut w.harry);
            show(w, false);
        }
        122 if has(122) => {
            if w.map.name == "map1_s03" {
                blend_to_special(w, 398);
            } else {
                start_special(w, 398);
            }
            keyframe = keyframe_of(&w.map.name, 122);
            restart_if_asked(&mut w.harry);
        }
        177 | 178 | 180 | 184 if has(state) => {
            show(w, true);
            blend_to_special(
                w,
                match state {
                    177 => 452,
                    178 => 453,
                    180 => 455,
                    _ => 459,
                },
            );
            restart_if_asked(&mut w.harry);
        }
        181 if has(181) => {
            show(w, true);
            start_special(w, 456);
            restart_if_asked(&mut w.harry);
        }
        _ if has(state) => {
            // The plain states: an animation (blended or started at once), maybe the keyframe its sounds are timed by,
            // maybe the held item shown or put away.
            if let Some(&(_, blended, anim, at, item)) = PLAIN_STATES.iter().find(|p| p.0 == state) {
                if blended {
                    blend_to_special(w, anim);
                } else {
                    start_special(w, anim);
                }
                if at != 0 {
                    keyframe = if at < 0 { keyframe_of(&w.map.name, state) } else { at };
                }
                restart_if_asked(&mut w.harry);
                if item {
                    show_held_item(w, false);
                }
            }
        }
        _ => {}
    }

    let [x, _, z] = w.harry.position;
    let ground = chars::with_space(w, |physics, space, _| physics.ground_at(space, x, z)).kind;
    let (sound_id, pitch, pitch_2) = chars::footstep_sound(w, ground);
    let at = w.harry.position;
    let now = (w.harry.anim.status as i32, w.harry.anim.keyframe as i32);
    // His two footsteps of status `status` at keyframes `k1` and `k2`; whether one sounded.
    fn step(w: &mut World, s: &mut Services<'_>, footstep: Footstep, status: i32, k1: i32, k2: i32, pitch: i8) -> bool {
        match chars::play_footsteps(w, s, footstep.now, footstep.at, status, k1, k2, footstep.sound, pitch) {
            Some(loudness) => {
                w.harry.step_loudness = loudness;
                true
            }
            None => false,
        }
    }
    let footstep = Footstep { now, at, sound: sound_id };
    let moving = |h: &mut Harry, on: bool| {
        if on {
            h.flags |= flag::MOVING;
        } else {
            h.flags &= !flag::MOVING;
        }
    };
    let state = w.harry.state;
    let k = keyframe;
    let status = w.harry.anim.status;
    let kf = w.harry.anim.keyframe as i32;
    let active = status & 1 != 0;
    // His footsteps of the animation he plays, at the ground's pitch.
    let steps = |w: &mut World, s: &mut Services<'_>, k1: i32, k2: i32| step(w, s, footstep, status as i32, k1, k2, pitch);
    // Two footsteps whose first keyframe depends on where the animation is: `split` decides which pair.
    let pair = |w: &mut World, s: &mut Services<'_>, split: i32, near: (i32, i32), far: (i32, i32)| {
        let (k1, k2) = if k + split >= kf { near } else { far };
        steps(w, s, k + k1, k + k2)
    };
    let sounded = match state {
        RESET => {
            if w.harry.flags & flag::MOVING != 0 && w.harry.anim.status as i32 == 26 << 1 {
                sound::requests::play_pitched_at(w, s, sound_id, at, 64, pitch);
                w.harry.step_loudness = (pitch as i32 + 16) as u8;
                w.harry.flags &= !flag::MOVING;
            }
            true
        }
        53 if has(53) => {
            step(w, s, footstep, 5, 18, 6, pitch);
            moving(&mut w.harry, true);
            true
        }
        54 if has(54) => {
            if step(w, s, footstep, 7, 31, 41, pitch_2) {
                w.harry.run_steps = w.harry.run_steps.wrapping_add(1);
            }
            moving(&mut w.harry, true);
            true
        }
        56 if has(56) => {
            step(w, s, footstep, 27, 204, 200, pitch);
            moving(&mut w.harry, false);
            true
        }
        57 if has(57) => {
            step(w, s, footstep, 25, 187, 191, pitch);
            moving(&mut w.harry, false);
            true
        }
        59 if has(59) => {
            steps(w, s, k + 5, 0);
            true
        }
        60 if has(60) => {
            steps(w, s, k + 7, 0);
            true
        }
        76 if has(76) => {
            if active {
                if kf < k + 31 {
                    play_animation_sound(w, s, status, k + 1, SOUND_1386);
                } else {
                    play_animation_sound(w, s, status, k + 33, SOUND_1369);
                }
            }
            true
        }
        81 if has(81) => {
            pair(w, s, 19, (31, 19), (31, 40));
            moving(&mut w.harry, false);
            true
        }
        87 if has(87) => {
            step(w, s, Footstep { sound: LADDER_STEP, ..footstep }, status as i32, k + 35, k + 17, pitch);
            moving(&mut w.harry, false);
            true
        }
        88 if has(88) => {
            step(w, s, Footstep { sound: LADDER_STEP, ..footstep }, status as i32, k + 15, k + 31, pitch);
            moving(&mut w.harry, false);
            true
        }
        91 if has(91) => {
            steps(w, s, k + 6, k + 6);
            moving(&mut w.harry, false);
            true
        }
        92 if has(92) => {
            steps(w, s, k + 9, k + 9);
            moving(&mut w.harry, false);
            true
        }
        93 if has(93) => {
            if active {
                play_animation_sound(w, s, status, k + 6, SOUND_1385);
                steps(w, s, k + 18, 0);
                moving(&mut w.harry, false);
            }
            true
        }
        89 if has(89) => {
            pair(w, s, 5, (5, 16), (74, 77));
            moving(&mut w.harry, false);
            true
        }
        97 if has(97) => {
            pair(w, s, 4, (10, 4), (10, 13));
            play_animation_sound(w, s, status, k + 26, SOUND_1456);
            true
        }
        105 if has(105) => {
            steps(w, s, k + 5, k + 12);
            moving(&mut w.harry, false);
            true
        }
        113 if has(113) => {
            pair(w, s, 5, (14, 5), (14, 21));
            moving(&mut w.harry, false);
            true
        }
        111 if has(111) => {
            if active {
                steps(w, s, k + 11, k + 21);
            }
            moving(&mut w.harry, false);
            true
        }
        114 if has(114) => {
            pair(w, s, 8, (13, 8), (13, 18));
            moving(&mut w.harry, false);
            true
        }
        115 if has(115) => {
            if k + 9 >= kf {
                steps(w, s, k + 9, k + 33);
            } else if k + 39 >= kf {
                steps(w, s, k + 39, k + 33);
            } else {
                steps(w, s, k + 46, k + 42);
            }
            true
        }
        117 if has(117) => {
            steps(w, s, k + 34, 0);
            true
        }
        118 if has(118) => {
            pair(w, s, 8, (12, 8), (12, 16));
            if active {
                play_animation_sound(w, s, status, k + 9, SOUND_1539);
            }
            true
        }
        120 if has(120) => {
            pair(w, s, 5, (17, 5), (17, 25));
            true
        }
        121 if has(121) => {
            if k + 5 >= kf {
                steps(w, s, k + 5, k + 12);
            } else if k + 23 >= kf {
                steps(w, s, k + 23, k + 12);
            } else {
                steps(w, s, k + 5, k + 29);
            }
            true
        }
        122 | 123 if has(state) => {
            pair(w, s, 9, (14, 9), (14, 19));
            true
        }
        124 if has(124) => {
            if step(w, s, footstep, status as i32, 80, 87, pitch_2) {
                w.harry.run_steps = w.harry.run_steps.wrapping_add(1);
            }
            true
        }
        126 if has(126) => {
            pair(w, s, 9, (16, 9), (16, 22));
            true
        }
        127 if has(127) => {
            pair(w, s, 5, (17, 5), (17, 26));
            true
        }
        133 if has(133) => {
            steps(w, s, k + 5, k + 5);
            true
        }
        138 if has(138) => {
            if active {
                steps(w, s, k + 18, k + 14);
            }
            true
        }
        140 if has(140) => {
            steps(w, s, k + 25, k + 25);
            true
        }
        141 if has(141) => {
            steps(w, s, k + 46, k + 5);
            true
        }
        142 if has(142) => {
            steps(w, s, k + 10, k + 10);
            true
        }
        130 if has(130) => {
            steps(w, s, k + 14, k + 14);
            true
        }
        146 if has(146) => {
            steps(w, s, k + 16, k + 10);
            true
        }
        147 if has(147) => {
            steps(w, s, k + 11, k + 11);
            true
        }
        149 if has(149) => {
            if kf < k + 2 {
                play_animation_sound(w, s, status, k, SOUND_1626);
            } else if kf < k + 8 {
                if play_animation_sound(w, s, status, k + 6, SOUND_1638) {
                    crate::input::start_pattern_at(w, SHAKE.0, SHAKE.1);
                }
            } else if kf < k + 41 {
                play_animation_sound(w, s, status, k + 3, SOUND_1627);
            } else {
                play_animation_sound(w, s, status, k + 42, SOUND_1628);
            }
            pair(w, s, 43, (55, 43), (55, 59));
            true
        }
        150 if has(150) => {
            if play_animation_sound(w, s, status, k + 21, SOUND_1638) {
                crate::input::start_pattern_at(w, SHAKE.0, SHAKE.1);
            }
            if k + 8 >= kf {
                steps(w, s, k + 8, k + 11);
            } else if k + 14 >= kf {
                steps(w, s, k + 14, k + 11);
            } else {
                steps(w, s, k + 8, k + 16);
            }
            true
        }
        151 if has(151) => {
            if active {
                play_animation_sound(w, s, status, if k + 7 >= kf { k + 7 } else { k + 11 }, SOUND_1619);
                steps(w, s, k + 16, k + 16);
            }
            true
        }
        153 if has(153) => {
            steps(w, s, k + 5, k + 12);
            true
        }
        154 if has(154) => {
            steps(w, s, k + 7, k + 21);
            true
        }
        155 if has(155) => {
            if kf < 34 {
                if k + 10 >= kf {
                    steps(w, s, k + 10, k + 16);
                } else if k + 21 >= kf {
                    steps(w, s, k + 21, k + 16);
                } else {
                    steps(w, s, k + 28, k + 25);
                }
            } else if k + 16 >= kf {
                steps(w, s, k + 34, k + 38);
            } else {
                steps(w, s, k + 42, k + 46);
            }
            true
        }
        156 if has(156) => {
            if kf < 59 {
                if k + 9 >= kf {
                    steps(w, s, k + 9, k + 22);
                } else if k + 30 >= kf {
                    steps(w, s, k + 30, k + 22);
                } else {
                    steps(w, s, k + 52, k + 42);
                }
            } else {
                step(w, s, footstep, status as i32, k + 59, k + 59, pitch_2);
            }
            true
        }
        157 if has(157) => {
            step(w, s, footstep, status as i32, k + 33, k + 25, pitch_2);
            true
        }
        158 if has(158) => {
            step(w, s, footstep, status as i32, k + 12, k + 5, pitch_2);
            true
        }
        159 if has(159) => {
            step(w, s, footstep, status as i32, k + 11, 0, pitch_2);
            true
        }
        160 if has(160) => {
            pair(w, s, 33, (42, 33), (42, 55));
            true
        }
        161 if has(161) => {
            steps(w, s, k + 24, k + 22);
            true
        }
        175 if has(175) => {
            steps(w, s, 18, 6);
            true
        }
        186 if has(186) => {
            steps(w, s, 0, k + 12);
            moving(&mut w.harry, true);
            true
        }
        162 if has(162) => {
            if active {
                play_animation_sound(w, s, status, k + 60, if w.map.name == "map7_s03" { SOUND_1671 } else { SOUND_1623 });
            }
            true
        }
        163 if has(163) => {
            steps(w, s, k + 6, 0);
            true
        }
        165 if has(165) => {
            play_animation_sound(w, s, status, k + 5, SOUND_1283);
            true
        }
        167 if has(167) => {
            steps(w, s, k + 10, 0);
            true
        }
        168 | 185 if has(state) => {
            steps(w, s, k + 38, k + 22);
            true
        }
        172 if has(172) => {
            steps(w, s, k + 29, 0);
            true
        }
        176 if has(176) => {
            steps(w, s, k + 8, k + 19);
            true
        }
        179 if has(179) => {
            steps(w, s, k + 8, k + 44);
            true
        }
        183 if has(183) => {
            pair(w, s, 11, (28, 11), (28, 55));
            true
        }
        171 if has(171) => {
            steps(w, s, k + 9, k + 14);
            true
        }
        170 if has(170) => {
            play_animation_sound(w, s, status, k + 7, SOUND_1629);
            true
        }
        _ => false,
    };
    let h = &mut w.harry;
    if !sounded {
        h.flags &= !flag::MOVING;
    }
    h.rotation[1] = ((h.rotation[1] as i32).wrapping_add(h.script_turn >> 4).wrapping_add(4096) & 4095) as i16;
    h.heading = ((h.rotation[1] as i32).wrapping_add(heading) & 4095) as i16;
    h.move_speed = h.script_speed;
    h.fall_speed = h.fall_speed.wrapping_add(w.clock.gravity);
    let rotation = h.rotation.map(|r| r as i32);
    let matrix = maths::rotation(&data, rotation, maths::Order::ZxyInverse);
    if let Some(root) = w.harry.bones.list.first_mut() {
        root.fresh = 0;
        root.local.rotation = matrix;
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::{data, with_services, world};
    use crate::harry::scripts::set_script_state;
    use crate::records::maps::SpecialAnim;

    /// map0_s00's scripted walk forward (state 53, map_states.rs:243-261): both bodies start the walk (status 4), his
    /// speed eases up by 1638 at 30 frames a second from his third keyframe, held at 1.4 metres a second; his move speed
    /// and heading from it; the reset (52) follows the cutscene's run into state 54 on the next frame.
    #[test]
    fn scripted_walk_in_map0_s00() {
        let mut w = world(data());
        w.map.name = "map0_s00".into();
        w.clock.delta_time = 136;
        (w.harry.state, w.harry.anim.keyframe, w.harry.speed, w.harry.cutscene_walk) = (53, 2, 5000, walk::WALK_FORWARD);
        with_services(Path::new("/nonexistent"), |s| script_states(&mut w, s));
        let h = &w.harry;
        assert_eq!((h.anim.status, h.upper.anim.status, h.speed, h.move_speed), (4, 4, 5734, 5734));
        assert_eq!((h.state, h.upper.control_state), (53, 1));
        (w.harry.state, w.harry.cutscene_walk) = (RESET, walk::RUN_FORWARD);
        with_services(Path::new("/nonexistent"), |s| script_states(&mut w, s));
        assert_eq!(w.harry.state, RESET);
        w.harry.cutscene_walk = walk::TURN_RIGHT;
        with_services(Path::new("/nonexistent"), |s| script_states(&mut w, s));
        assert_eq!(w.harry.state, 56);
    }

    /// The turn right (state 56): the map's turn 7 a time unit, his upper body turned 320 the other way, his facing
    /// turned by the map's turn in 16ths; a state the map lacks (59) does nothing.
    #[test]
    fn scripted_turn_and_missing_state() {
        let mut w = world(data());
        w.map.name = "map0_s00".into();
        w.clock.delta_time = 136;
        w.harry.state = 56;
        with_services(Path::new("/nonexistent"), |s| script_states(&mut w, s));
        let h = &w.harry;
        assert_eq!((h.script_turn, h.flex_y, h.rotation[1], h.anim.status), (952, -320, 952 >> 4, 26));
        w.harry.state = 59;
        let before = w.harry.anim;
        with_services(Path::new("/nonexistent"), |s| script_states(&mut w, s));
        assert_eq!(w.harry.anim, before);
    }

    /// map0_s00's state 84 (map_states.rs:328-333): its special animation (stands for 356, the map's entry 15) blends in
    /// on both bodies; played once to its last keyframe (993) the match is lit, not before; the held item is put away
    /// from keyframe 983 (map_states.rs:333-335).
    #[test]
    fn match_lit_at_state_84() {
        let mut w = world(super::super::logic::testing::harry_data());
        super::super::enter_map_anims(&mut w);
        w.harry.state = 84;
        with_services(Path::new("/nonexistent"), |s| script_states(&mut w, s));
        assert_eq!((w.harry.special, w.harry.anim.status, w.harry.upper.anim.status), (15, 0x6A, 0x6A));
        assert!(!w.harry.match_lit);
        (w.harry.anim.status, w.harry.anim.keyframe) = (0x6B, 980);
        with_services(Path::new("/nonexistent"), |s| script_states(&mut w, s));
        assert!(!w.harry.match_lit);
        assert!(!w.items.held.hidden);
        w.harry.anim.keyframe = 993;
        with_services(Path::new("/nonexistent"), |s| script_states(&mut w, s));
        assert!(w.harry.match_lit && w.items.held.hidden);
    }

    /// The café's states (map_states.rs:24, :311-321, :518-530): 71 starts its special animation (stands for 343) at once
    /// on both bodies; 90 hides the item in hand; 76 hides it from 33 to 46 keyframes past 827 (Cybil's handgun changing
    /// hands) and shows it otherwise; a café state on map0_s00 does nothing.
    #[test]
    fn cafe_states() {
        let mut d = super::super::logic::testing::harry_data();
        d.maps.maps[0].name = "map0_s01".into();
        let mut w = world(d);
        w.map.name = "map0_s01".into();
        super::super::enter_map_anims(&mut w);
        w.harry.state = 71;
        with_services(Path::new("/nonexistent"), |s| script_states(&mut w, s));
        assert_eq!((w.harry.anim.status, w.harry.upper.anim.status, w.harry.anim.time), (0x67, 0x67, 915 << 12));
        w.harry.state = 90;
        with_services(Path::new("/nonexistent"), |s| script_states(&mut w, s));
        assert!(w.items.held.hidden);
        w.harry.state = 76;
        for (keyframe, hidden) in [(860, false), (861, true), (872, true), (873, false)] {
            w.harry.anim.keyframe = keyframe;
            with_services(Path::new("/nonexistent"), |s| script_states(&mut w, s));
            assert_eq!(w.items.held.hidden, hidden, "keyframe {keyframe}");
        }
        w.map.name = "map0_s00".into();
        w.harry.state = 90;
        w.items.held.hidden = false;
        with_services(Path::new("/nonexistent"), |s| script_states(&mut w, s));
        assert!(!w.items.held.hidden);
    }

    /// A world in map `map` whose special animations stand for `stands_for` (statuses 80, 82, ... in that order).
    fn world_with(map: &str, stands_for: &[i16]) -> World {
        let mut w = world(data());
        w.map.name = map.into();
        w.clock.delta_time = 136;
        w.harry.special_anims = Some(
            stands_for
                .iter()
                .zip(0i16..)
                .map(|(&stands_for, i)| SpecialAnim { status: 80 + 2 * i, stands_for, start_keyframe: 900, end_keyframe: 950 })
                .collect(),
        );
        w
    }

    /// Every scripted state of every map has its pose (map_states.rs:219-574): put in the state as a script does, one
    /// frame gives him an animation (a walk's, or one of the map's special animations, whichever it stands for). A state
    /// a map lists and no arm plays would leave him standing and stop the event that waits for his animation.
    #[test]
    fn every_state_of_every_map_has_its_pose() {
        let mut w = world_with("", &[0]);
        let mut found = std::collections::HashMap::new();
        with_services(Path::new("/nonexistent"), |s| {
            for (map, states) in MAP_STATES {
                w.map.name = map.into();
                for &state in states {
                    let mut posed = |w: &mut World, stands_for: i16| {
                        w.harry.special_anims = Some(vec![SpecialAnim { status: 80, stands_for, start_keyframe: 900, end_keyframe: 950 }]);
                        (w.harry.anim.keyframe, w.harry.cutscene_walk) = (0, walk::RUN_FORWARD);
                        set_script_state(w, state);
                        script_states(w, s);
                        w.harry.upper.control_state == 1
                    };
                    let known = found.get(&state).copied().filter(|&stands_for| posed(&mut w, stands_for));
                    let stands_for = known.or_else(|| (296..=470).find(|&stands_for| posed(&mut w, stands_for)));
                    assert!(stands_for.is_some(), "{map}: state {state} has no pose");
                    found.insert(state, stands_for.unwrap_or_default());
                }
            }
        });
    }

    /// The school's phone call (map1_s02's states 97 and 98, map_states.rs:358-381): picking it up sets the phone's story
    /// flag from keyframe 1065 and shows the phone in his hand from 1090; putting it down clears the flag from 1147. On a
    /// map without the states nothing happens.
    #[test]
    fn phone_call_states() {
        let mut w = world_with("map1_s02", &[370, 371]);
        with_services(Path::new("/nonexistent"), |s| {
            set_script_state(&mut w, 97);
            for (keyframe, flag, hidden) in [(1064, false, true), (1065, true, true), (1089, true, true), (1090, true, false)] {
                w.harry.anim.keyframe = keyframe;
                script_states(&mut w, s);
                assert_eq!((w.save.story_flag(PHONE_FLAG), w.items.held.hidden), (flag, hidden), "keyframe {keyframe}");
            }
            assert_eq!((w.harry.anim.status, w.harry.upper.anim.status), (80, 80));
            set_script_state(&mut w, 98);
            for (keyframe, flag) in [(1146, true), (1147, false)] {
                w.harry.anim.keyframe = keyframe;
                script_states(&mut w, s);
                assert_eq!(w.save.story_flag(PHONE_FLAG), flag, "keyframe {keyframe}");
            }
            assert_eq!(w.harry.anim.status, 82);
            w.map.name = "map1_s03".into();
            set_script_state(&mut w, 97);
            w.harry.anim.keyframe = 1090;
            script_states(&mut w, s);
            assert!(!w.save.story_flag(PHONE_FLAG) && w.harry.upper.control_state == 0);
        });
    }

    /// The lockers' reach and startle (states 85 and 122, map_states.rs:341-350, :533-541): map1_s03 blends into both and
    /// hides the held item; map1_s01 blends into the reach and starts the startle at once.
    #[test]
    fn locker_states() {
        with_services(Path::new("/nonexistent"), |s| {
            for (map, startle_status, startle_time) in [("map1_s03", 82, 0), ("map1_s01", 83, 900 << 12)] {
                let mut w = world_with(map, &[361, 398]);
                set_script_state(&mut w, 85);
                script_states(&mut w, s);
                assert_eq!((w.harry.anim.status, w.harry.upper.anim.status, w.items.held.hidden), (80, 80, true), "{map}");
                set_script_state(&mut w, 122);
                script_states(&mut w, s);
                assert_eq!((w.harry.anim.status, w.harry.anim.time), (startle_status, startle_time), "{map}");
            }
        });
    }

    /// The hospital's states 81 and 154 (map_states.rs:383-410, :444-453): the step back eases his speed up to 1177 from
    /// keyframe 1001 to 1022 and slows him after, moving backward; 154 shows the held item up to keyframe 1078.
    #[test]
    fn hospital_states() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = world_with("map3_s05", &[360]);
            set_script_state(&mut w, 81);
            for (keyframe, speed) in [(1000, 0), (1001, 1177), (1022, 1177), (1023, 0)] {
                w.harry.anim.keyframe = keyframe;
                script_states(&mut w, s);
                assert_eq!((w.harry.speed, w.harry.move_speed), (speed, speed as i32), "keyframe {keyframe}");
            }
            assert_eq!((w.harry.anim.status, w.harry.heading), (81, 2048));
            let mut w = world_with("map3_s03", &[429]);
            set_script_state(&mut w, 154);
            for (keyframe, hidden) in [(1078, false), (1079, true)] {
                w.harry.anim.keyframe = keyframe;
                script_states(&mut w, s);
                assert_eq!(w.items.held.hidden, hidden, "keyframe {keyframe}");
            }
        });
    }

    /// The park's states (map6_s04, map_states.rs:428-443, :454-461, :504-513, :942-945): 151's blow is done once at
    /// keyframes 1113 and 1117 and free again after each; 161 goes on to state 189 at keyframe 1236; 170 hides the held
    /// item from keyframe 1417 and sounds once at 1418.
    #[test]
    fn park_states() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = world_with("map6_s04", &[426, 436, 445]);
            set_script_state(&mut w, 151);
            for (keyframe, done) in [(1112, false), (1113, true), (1114, false), (1117, true), (1124, true), (1125, false)] {
                w.harry.anim.keyframe = keyframe;
                script_states(&mut w, s);
                assert_eq!(w.harry.flags & BLOW_DONE != 0, done, "keyframe {keyframe}");
            }
            set_script_state(&mut w, 161);
            w.harry.anim.keyframe = 1235;
            script_states(&mut w, s);
            assert_eq!((w.harry.state, w.harry.anim.status), (161, 83));
            w.harry.anim.keyframe = 1236;
            script_states(&mut w, s);
            assert_eq!(w.harry.state, 189);
            set_script_state(&mut w, 170);
            for (keyframe, hidden, sounded) in [(1416, false, false), (1417, true, false), (1418, true, true)] {
                (w.harry.anim.status, w.harry.anim.keyframe) = (84, keyframe);
                script_states(&mut w, s);
                assert_eq!((w.items.held.hidden, w.harry.flags & flag::SOUND_PLAYED != 0), (hidden, sounded), "keyframe {keyframe}");
            }
        });
    }
}
