// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Dahlia: the church, the antique shop, the lighthouse, the park and the endings (map2_s01, map3_s06, map6_s01, map6_s04,
//! map7_s02, map7_s03). Each control state plays one animation (standing, walking at walking speed, her scenes'
//! gestures), some swap her head's mesh at a keyframe, state 19 spills blood from the second character at keyframe 40; her
//! footsteps and sounds at their keyframes; she moves against the map's walls on the ground plane.
//!
//! The copies differ by place: map7_s03's Dahlia is the ending's model, states 9 and 10 swap heads and animations by place,
//! map7_s02 draws her see-through, map6_s01 has its own footstep sound.
//!
//! Whether state 19 spilt its blood is the place's own value (one Dahlia at a time; `Chars`' `dahlia_blood_spilt`).
//!
//! Facts: the translation's actor/npc/dahlia.rs. Her turn is a value only her set-up writes (0): no value here.
//!
//! Fixed numbers, who decided them (the game's own, all): her control states, animations, keyframes, sounds, the place the
//! blood spills.

use engine::Services;

use super::enemy::{anim, play_anim_sound, q12};
use super::footsteps::npc_footsteps;
use super::npc::{self, DAHLIA, ENDING_DAHLIA, finish_step, ground_footsteps, start_at_first_keyframe, toward_walk_speed, walk_colliding};
use super::{models, reset_collision, reset_if_asked, slow_to_stop, start};
use crate::World;
use crate::effects::blood;

/// Her head's meshes (variants of the swap), and the ending model's first swap.
const HEAD_1: i32 = 0x01;
const HEAD_2: i32 = 0x02;
const HEAD_3: i32 = 0x03;
const ENDING_SWAP: i32 = 0x01;

/// Her control states: none (to be set up), walking, standing.
const NONE: i32 = 0;
const WALK: i32 = 1;
const STAND: i32 = 5;

/// Sounds: her footsteps, map6_s01's, her scenes'.
const FOOTSTEP: i32 = 1489;
const FOOTSTEP_6_S01: i32 = 1606;
const SOUND_1674: i32 = 1674;
const SOUND_1675: i32 = 1675;
const SOUND_1488: i32 = 1488;
const SOUND_1496: i32 = 1496;

/// Her frame: set up when new, her control state, her move, her animation (dahlia.rs:88-97).
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state as i32 == NONE {
        init(w, who);
    }
    control(w, s, who);
    walk_colliding(w, who);
    let table = npc::table_named(w, "dahlia");
    npc::play(w, who, table);
}

/// Set up: her collision shape cleared, no blood spilt, her first head (the ending model's swap on map7_s03); drawn
/// see-through on map7_s02 (dahlia.rs:286-301).
fn init(w: &mut World, who: usize) {
    reset_collision(&mut w.chars.list[who]);
    w.chars.dahlia_blood_spilt = false;
    if w.map.name == "map7_s03" {
        models::swap_meshes(w, ENDING_DAHLIA, ENDING_SWAP);
    } else {
        models::swap_meshes(w, DAHLIA, HEAD_1);
    }
    if w.map.name == "map7_s02" {
        models::set_see_through(w, DAHLIA, true);
    }
}

/// The head mesh states 9 and 10 swap to besides the first (map2_s01's 3, map3_s06's 2; none in the others).
fn second_head(map: &str) -> Option<i32> {
    match map {
        "map2_s01" => Some(HEAD_3),
        "map3_s06" => Some(HEAD_2),
        _ => None,
    }
}

/// Her control state's animation, its head swaps and blood, then her footsteps and sounds at their keyframes, her heading,
/// speed and fall (dahlia.rs:124-280).
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let table = npc::table_named(w, "dahlia");
    let map = w.map.name.clone();
    let second = second_head(&map);
    let mut swap = None;
    let mut spill = false;
    {
        let super::Chars { list, map_anims, dahlia_blood_spilt, .. } = &mut w.chars;
        let infos = table.and_then(|t| map_anims.get(t)).map(Vec::as_slice);
        let c = &mut list[who];
        let keyframe = c.anim.keyframe as i32;
        match c.npc.control_state {
            NONE | STAND => {
                slow_to_stop(c, delta_time);
                start(c, 1, false);
                reset_if_asked(c);
            }
            WALK => {
                toward_walk_speed(c, delta_time);
                start(c, 2, false);
                reset_if_asked(c);
            }
            6 => {
                start(c, 14, false);
                if map == "map7_s03" {
                    swap = Some((ENDING_DAHLIA, ENDING_SWAP));
                }
                reset_if_asked(c);
            }
            11 => {
                if map == "map2_s01" {
                    start(c, 7, false);
                } else {
                    start_at_first_keyframe(c, 7, infos);
                }
                reset_if_asked(c);
            }
            9 => {
                start(c, 5, false);
                reset_if_asked(c);
                if keyframe < 144 {
                    swap = Some((DAHLIA, HEAD_1));
                } else if let Some(head) = second {
                    swap = Some((DAHLIA, head));
                }
            }
            10 => {
                match map.as_str() {
                    "map2_s01" => start(c, 6, false),
                    "map3_s06" => start_at_first_keyframe(c, 6, infos),
                    _ => {}
                }
                reset_if_asked(c);
                if keyframe < 198 {
                    if let Some(head) = second {
                        swap = Some((DAHLIA, head));
                    }
                } else {
                    swap = Some((DAHLIA, HEAD_1));
                }
            }
            16 => {
                start(c, 16, false);
                reset_if_asked(c);
                if keyframe == 103 {
                    c.npc.control_state = STAND;
                    c.state_step = 0;
                }
            }
            19 => {
                if keyframe >= 40 && !*dahlia_blood_spilt {
                    spill = true;
                    *dahlia_blood_spilt = true;
                }
                start_at_first_keyframe(c, 19, infos);
                reset_if_asked(c);
                if c.npc.control_state != 19 {
                    *dahlia_blood_spilt = false;
                }
            }
            25 => {
                start(c, 11, false);
                swap = Some((DAHLIA, HEAD_1));
                if keyframe == 349 {
                    c.npc.control_state = 26;
                    c.state_step = 0;
                }
            }
            state => {
                // (animation, from its first keyframe)
                let animation = match state {
                    7 => Some((3, false)),
                    8 => Some((4, false)),
                    12 => Some((8, true)),
                    13 => Some((9, false)),
                    14 => Some((10, false)),
                    15 => Some((15, false)),
                    17 => Some((17, false)),
                    18 => Some((18, false)),
                    20 => Some((20, false)),
                    21 => Some((21, true)),
                    22 => Some((22, true)),
                    23 => Some((23, false)),
                    24 => Some((24, false)),
                    26 => Some((12, false)),
                    27 => Some((13, false)),
                    28 => Some((25, false)),
                    _ => None,
                };
                if let Some((animation, from_first)) = animation {
                    if from_first {
                        start_at_first_keyframe(c, animation, infos);
                    } else {
                        start(c, animation, false);
                    }
                    reset_if_asked(c);
                }
            }
        }
    }
    if spill {
        // The place the game spills it, in every copy.
        blood::spill(w, blood::Who::Character(1), [q12(138.3), q12(-1.1), q12(-100.8)], 3, 1);
    }
    if let Some((kind, status)) = swap {
        models::swap_meshes(w, kind, status);
    }
    sounds(w, s, who, &map);
    let speed = w.chars.list[who].npc.move_speed as i32;
    finish_step(w, who, 0, speed);
}

/// Her footsteps and her scenes' sounds by her control state, at their keyframes (the ground's sound and pitches asked every
/// frame, drawing from the random numbers).
fn sounds(w: &mut World, s: &mut Services<'_>, who: usize, map: &str) {
    let (_, pitch, _) = ground_footsteps(w, who);
    let pitch = pitch as i32;
    let sound = if map == "map6_s01" { FOOTSTEP_6_S01 } else { FOOTSTEP };
    let c = &w.chars.list[who];
    let (state, status, keyframe) = (c.npc.control_state, c.anim.status as i32, c.anim.keyframe as i32);
    let steps = |w: &mut World, s: &mut Services<'_>, status: i32, first: i32, second: i32| {
        npc_footsteps(w, s, who, status, first, second, sound, pitch);
    };
    match state {
        WALK => steps(w, s, anim(2, true), 24, 37),
        8 => steps(w, s, anim(4, true), 107, 98),
        11 => steps(w, s, anim(7, true), 235, 245),
        7 => {
            if keyframe < 47 {
                play_anim_sound(w, s, who, status, 46, SOUND_1674);
            } else {
                play_anim_sound(w, s, who, status, 47, SOUND_1675);
            }
        }
        17 => {
            if keyframe < 127 {
                play_anim_sound(w, s, who, anim(17, true), 120, SOUND_1674);
            } else {
                play_anim_sound(w, s, who, anim(17, true), 127, SOUND_1675);
            }
        }
        10 => {
            let sound = if map == "map2_s01" { SOUND_1488 } else { SOUND_1496 };
            play_anim_sound(w, s, who, status, 193, sound);
        }
        14 => {
            if keyframe < 310 {
                steps(w, s, status, 319, 309);
            } else {
                steps(w, s, status, 319, 329);
            }
        }
        19 => {
            if keyframe < 175 {
                play_anim_sound(w, s, who, anim(19, true), 170, SOUND_1674);
            } else {
                play_anim_sound(w, s, who, anim(19, true), 177, SOUND_1675);
            }
        }
        _ => {}
    }
}
