// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Kaufmann: the doctor Harry meets in the hospital, the motel and the endings (map3_s00, map5_s02, map5_s03, map7_s02,
//! map7_s03). Each control state plays one animation (standing, walking at walking speed, his scenes' gestures), many
//! swap his meshes (a hand holding a gun, a bottle) by place and by keyframe, state 7 fires his gun at keyframe 95, state 9
//! sets a story flag at keyframe 139; his footsteps and sounds at their keyframes; he moves on the ground plane, without
//! collision. The copies differ by place: which swaps are made, and map7_s03's Kaufmann is the ending's model.
//!
//! Whether his shot has fired is the place's own value (the game keeps it in a word of its first story character's;
//! `Chars`' `kaufmann_shot`).
//!
//! Facts: the translation's actor/npc/kaufmann.rs. His turn is a value only his set-up writes (0): no value here.
//!
//! Fixed numbers, who decided them (the game's own, all): his control states, animations, keyframes, swaps, sounds, story
//! flag 198, the gun's attack 70.

use engine::Services;

use super::enemy::{anim, play_anim_sound};
use super::footsteps::npc_footsteps;
use super::npc::{self, ENDING_KAUFMANN, KAUFMANN, finish_step, ground_footsteps, start_at_first_keyframe, toward_walk_speed, walk_flat};
use super::{models, reset_collision, reset_if_asked, slow_to_stop, start};
use crate::World;
use crate::effects::gunfire::{self, Shooter};
use crate::events;

/// His control states: standing (also none, to be set up), walking.
const STAND: i32 = 0;
const WALK: i32 = 1;

/// The attack his gun's shot makes; the story flag state 9 sets.
const KAUFMANN_SHOT: i32 = 70;
const FLAG_198: i32 = 198;

/// His scenes' sounds.
const SOUND_1492: i32 = 1492;
const SOUND_1594: i32 = 1594;

/// A mesh swap's status: its swappable part (bits 4-7) and its variant (bits 0-3).
const fn mesh(part: i32, variant: i32) -> i32 {
    part << 4 | variant
}

/// How each of the other control states plays its animation: the animation, whether from its first keyframe, and the mesh
/// swap made after it in some place (the place, the kind and the swap).
fn state_animation(state: i32) -> Option<(i32, bool, Option<(&'static str, i32, i32)>)> {
    Some(match state {
        5 => (1, true, None),
        6 => (4, true, Some(("map3_s00", KAUFMANN, mesh(1, 3)))),
        8 => (6, false, Some(("map3_s00", KAUFMANN, mesh(1, 3)))),
        10 => (8, false, None),
        11 => (9, true, Some(("map5_s02", KAUFMANN, mesh(1, 1)))),
        12 => (22, true, Some(("map5_s02", KAUFMANN, mesh(1, 1)))),
        13 => (10, false, Some(("map5_s02", KAUFMANN, mesh(1, 1)))),
        14 => (11, false, Some(("map5_s02", KAUFMANN, mesh(1, 1)))),
        16 => (2, false, Some(("map5_s03", KAUFMANN, mesh(3, 1)))),
        17 => (13, false, None),
        19 => (17, false, Some(("map7_s03", ENDING_KAUFMANN, mesh(3, 4)))),
        21 => (15, false, Some(("map7_s03", ENDING_KAUFMANN, mesh(1, 1)))),
        22 => (19, true, Some(("map7_s03", ENDING_KAUFMANN, mesh(3, 1)))),
        23 => (14, false, None),
        _ => return None,
    })
}

/// His frame: set up when new, his control state, his move, his animation (kaufmann.rs:59-68).
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == 0 {
        init(w, who);
    }
    control(w, s, who);
    walk_flat(w, who);
    let table = npc::table_named(w, "kaufmann");
    npc::play(w, who, table);
}

/// Set up: his collision shape cleared, his shot not fired, his first meshes (the ending model's on map7_s03), drawn
/// see-through on map7_s02 (kaufmann.rs:254-269).
fn init(w: &mut World, who: usize) {
    reset_collision(&mut w.chars.list[who]);
    w.chars.kaufmann_shot = false;
    if w.map.name == "map7_s03" {
        models::swap_meshes(w, ENDING_KAUFMANN, mesh(1, 0));
    } else {
        models::swap_meshes(w, KAUFMANN, mesh(1, 0));
    }
    if w.map.name == "map7_s02" {
        models::set_see_through(w, KAUFMANN, true);
    }
}

/// His control state's animation, its mesh swaps, his gun's shot and the story flag; then his footsteps and sounds at their
/// keyframes, his heading, speed and fall (kaufmann.rs:113-250).
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let table = npc::table_named(w, "kaufmann");
    let map = w.map.name.clone();
    let mut swap = None;
    let mut fire = false;
    let mut set_flag = false;
    {
        let super::Chars { list, map_anims, kaufmann_shot, .. } = &mut w.chars;
        let infos = table.and_then(|t| map_anims.get(t)).map(Vec::as_slice);
        let c = &mut list[who];
        let keyframe = c.anim.keyframe as i32;
        let active = c.anim.status & 1 != 0;
        match c.npc.control_state {
            STAND => {
                slow_to_stop(c, delta_time);
                start(c, 1, false);
                reset_if_asked(c);
            }
            WALK => {
                toward_walk_speed(c, delta_time);
                start(c, 3, false);
                reset_if_asked(c);
                if map == "map5_s03" {
                    swap = Some((KAUFMANN, mesh(3, 4)));
                }
            }
            5 => {
                start_at_first_keyframe(c, 1, infos);
                reset_if_asked(c);
                swap = Some((KAUFMANN, mesh(0, 1)));
            }
            24 => {
                start_at_first_keyframe(c, 20, infos);
                reset_if_asked(c);
                swap = Some(if map == "map5_s03" { (KAUFMANN, mesh(3, 4)) } else { (ENDING_KAUFMANN, mesh(3, 1)) });
            }
            7 => {
                if keyframe >= 95 && !*kaufmann_shot {
                    *kaufmann_shot = true;
                    fire = true;
                }
                start(c, 5, false);
                reset_if_asked(c);
                if map == "map3_s00" {
                    swap = Some((KAUFMANN, mesh(1, 3)));
                }
            }
            9 => {
                start(c, 7, false);
                reset_if_asked(c);
                if keyframe < 139 || !active {
                    swap = Some((KAUFMANN, mesh(1, 1)));
                } else {
                    set_flag = true;
                    swap = Some((KAUFMANN, mesh(3, 1)));
                }
            }
            15 => {
                start(c, 12, false);
                reset_if_asked(c);
                if keyframe >= 364 && active {
                    swap = Some((KAUFMANN, mesh(0, 4)));
                }
            }
            25 => {
                start(c, 21, false);
                reset_if_asked(c);
                swap = Some((ENDING_KAUFMANN, mesh(3, 3)));
            }
            18 => {
                start(c, 16, false);
                reset_if_asked(c);
                if map == "map7_s03" {
                    swap = Some((ENDING_KAUFMANN, if keyframe < 78 || !active { mesh(3, 1) } else { mesh(3, 4) }));
                }
            }
            20 => {
                start_at_first_keyframe(c, 18, infos);
                reset_if_asked(c);
                if map == "map7_s03" {
                    swap = Some((ENDING_KAUFMANN, if keyframe < 141 { mesh(3, 4) } else { mesh(3, 1) }));
                }
            }
            state => {
                if let Some((animation, from_first, swaps)) = state_animation(state) {
                    if from_first {
                        start_at_first_keyframe(c, animation, infos);
                    } else {
                        start(c, animation, false);
                    }
                    reset_if_asked(c);
                    if let Some((place, kind, status)) = swaps
                        && map == place
                    {
                        swap = Some((kind, status));
                    }
                }
            }
        }
    }
    if fire {
        let kind = w.chars.list[who].kind;
        gunfire::shot(w, KAUFMANN_SHOT, 0, 0, Shooter::Kind(kind));
    }
    if set_flag {
        events::set_story_flag(w, FLAG_198);
    }
    if let Some((kind, status)) = swap {
        models::swap_meshes(w, kind, status);
    }
    sounds(w, s, who);
    let speed = w.chars.list[who].npc.move_speed as i32;
    finish_step(w, who, 0, speed);
}

/// His footsteps and his scenes' sounds by his control state, at their keyframes (the ground's sound and pitches asked every
/// frame, drawing from the random numbers).
fn sounds(w: &mut World, s: &mut Services<'_>, who: usize) {
    let (sound, pitch, _) = ground_footsteps(w, who);
    let pitch = pitch as i32;
    let c = &w.chars.list[who];
    let (state, status, keyframe) = (c.npc.control_state, c.anim.status as i32, c.anim.keyframe as i32);
    let steps = |w: &mut World, s: &mut Services<'_>, animation: i32, first: i32, second: i32| {
        npc_footsteps(w, s, who, anim(animation, true), first, second, sound, pitch);
    };
    // Two steps over an animation: the first pair up to keyframe `at`, then the second.
    let halves = |w: &mut World, s: &mut Services<'_>, animation: i32, at: i32, before: (i32, i32), after: (i32, i32)| {
        let (first, second) = if keyframe <= at { before } else { after };
        npc_footsteps(w, s, who, anim(animation, true), first, second, sound, pitch);
    };
    match state {
        WALK => steps(w, s, 3, 53, 41),
        6 => steps(w, s, 4, 80, 0),
        7 => {
            play_anim_sound(w, s, who, status, 95, SOUND_1492);
        }
        9 => steps(w, s, 7, 132, 174),
        10 => steps(w, s, 8, 191, 0),
        17 => steps(w, s, 13, 393, 0),
        13 => {
            play_anim_sound(w, s, who, anim(10, true), 307, SOUND_1594);
        }
        15 => halves(w, s, 12, 353, (357, 353), (357, 361)),
        16 => halves(w, s, 2, 21, (28, 21), (28, 34)),
        25 => halves(w, s, 21, 247, (254, 247), (254, 260)),
        22 => halves(w, s, 19, 211, (217, 211), (217, 221)),
        _ => {}
    }
}
