// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Cybil, the police officer: in the café (map0_s01), the amusement park's other world (map4_s01, map6_s01) and the
//! ending (map7_s03, as the ending's kind). She does what the scripts say: each control state plays one animation
//! from her own anim table (the running map's `cybil` table), standing and turning slowing to a stop, walking eased
//! to walking speed, running eased to 4 m/s; some states swap her meshes; her footsteps and her scenes' sounds play at
//! their keyframes; state 22 fires her gun at keyframe 299 and its echo plays the frame after. She moves along her
//! heading on the ground plane, without collision. The copies differ by place: the café's walk starts from its first
//! keyframe, map6_s01's footsteps have their own sound, the ending's model takes her first meshes.
//!
//! Her turn for the frame and her shot's stage are the place's own values in the game (one Cybil at a time); here
//! they are hers (`KindState::Cybil`), set up when she is.
//!
//! Facts: the translation's actor/npc/cybil.rs and its Version 2 copy.
//!
//! Fixed numbers here, who decided them (the game's own, all): her control states, animations, keyframes, sounds,
//! speeds (4 m/s, eased down 0.4 and up 0.75 a second), the turn of 7 256ths a frame, the loudness 192, the rumble pattern 6, the mesh swaps,
//! her shot's attack 63 and its quarter-turn tilt.

use engine::Services;
use engine::named::Value;

use super::enemy::{anim, play_anim_sound};
use super::footsteps::npc_footsteps;
use super::npc::{
    self, CYBIL, ENDING_CYBIL, finish_step, ground_footsteps, start_at_first_keyframe, start_from, toward_speed, toward_walk_speed,
    walk_flat,
};
use super::{Character, KindState, models, reset_collision, reset_if_asked, slow_to_stop, start};
use crate::World;
use crate::effects::gunfire::{self, Shooter};
use crate::sound::requests::play_at;

/// Her control states: none (to be set up; standing), walking, running, turning left and right, then her scenes'.
const NONE: i32 = 0;
const WALK: i32 = 1;
const RUN: i32 = 2;
const TURN_LEFT: i32 = 3;
const TURN_RIGHT: i32 = 4;

/// Her running speed (4 m/s) and how fast she eases to it: down by 0.4 a second, up by 0.75 (4.12, rounded down).
const RUN_SPEED: i32 = 16384;
const RUN_SLOWING: i32 = 1638;
const RUN_SPEEDING: i32 = 3072;

/// How far she turns while turning on the spot (256ths of a step a frame at 30 frames a second).
const TURN_RATE: i32 = 7;

/// The flag of hers state 23 clears when a script moves her on (bit 13: her keyframe sound played).
const FLAG_13: i32 = 1 << 13;

/// The rumble pattern state 28's sound starts.
const SHOT_RUMBLE: i32 = 6;

/// Her gun's shot: the gunfire's attack 63 (her gun's flash and smoke), tilted a quarter turn.
const SHOT: i32 = 63;
const SHOT_TILT: i16 = 1024;

/// Sounds: map6_s01's footsteps; her scenes'.
const FOOTSTEP_6_S01: i32 = 1607;
const SOUND_1368: i32 = 1368;
const SOUND_1369: i32 = 1369;
const SOUND_1370: i32 = 1370;
const SOUND_1699: i32 = 1699;
const SOUND_1673: i32 = 1673;
const SOUND_1622: i32 = 1622;
const SOUND_1672: i32 = 1672;
const SOUND_1539: i32 = 1539;

/// Three quarters loudness (256ths).
const LOUDNESS: i32 = 192;

/// A mesh swap's status: its swappable part (bits 4-7) and its variant (bits 0-3).
const fn mesh(part: i32, variant: i32) -> i32 {
    part << 4 | variant
}

/// Her own values: her turn for the frame (256ths of a step), where her gun's shot is (0 not fired, 1 fired, 2 its
/// echo played).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cybil {
    pub turn: i32,
    pub shot: i32,
}

impl Character {
    /// Her values (all cleared while she has none yet).
    fn cybil(&self) -> Cybil {
        match &self.kind_state {
            KindState::Cybil(st) => *st,
            _ => Cybil::default(),
        }
    }

    /// Her values to change (made, cleared, when she has none yet).
    fn cybil_mut(&mut self) -> &mut Cybil {
        if !matches!(self.kind_state, KindState::Cybil(_)) {
            self.kind_state = KindState::Cybil(Cybil::default());
        }
        match &mut self.kind_state {
            KindState::Cybil(st) => st,
            _ => unreachable!("made just above"),
        }
    }
}

/// Her values on the named line (`chars.<place>.cybil.*`).
pub(super) fn named(st: &Cybil, put: &mut dyn FnMut(&str, Value)) {
    put("cybil.turn", Value::Int(st.turn as i64));
    put("cybil.shot", Value::Int(st.shot as i64));
}

/// The running map's `cybil` table among its anim tables.
fn table(w: &World) -> Option<usize> {
    npc::table_named(w, "cybil")
}

/// Her frame: set up when new (her model's control state none), her control state, her move, her animation
/// (cybil.rs:85-97).
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state as i32 == NONE {
        init(w, who);
    }
    control(w, s, who);
    walk_flat(w, who);
    let table = table(w);
    npc::play(w, who, table);
}

/// Set up: her collision shape cleared, not turning, no shot fired, her first meshes (the ending model's on map7_s03)
/// (cybil.rs:362-373).
fn init(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    reset_collision(c);
    *c.cybil_mut() = Cybil::default();
    let kind = if w.map.name == "map7_s03" { ENDING_CYBIL } else { CYBIL };
    models::swap_meshes(w, kind, mesh(1, 1));
}

/// Her control state's animation and speed (mesh swaps by keyframe in state 6, the ending model's in states 21-24 and
/// 30; state 21 leads on to 30 at keyframe 295), then her footsteps and sounds at their keyframes (state 22's shot
/// and its echo, state 28's rumble), her turn, heading, speed and fall (cybil.rs:141-360).
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let cafe = w.map.name == "map0_s01";
    let table = table(w);
    let super::Chars { list, map_anims, .. } = &mut w.chars;
    let infos = table.and_then(|t| map_anims.get(t)).map(Vec::as_slice);
    let mut swap = None;
    let c = &mut list[who];
    let state = c.npc.control_state;
    let first = |c: &mut Character, index| start_at_first_keyframe(c, index, infos);
    match state {
        NONE | 12 => {
            slow_to_stop(c, delta_time);
            start(c, 1, false);
            reset_if_asked(c);
        }
        WALK => {
            toward_walk_speed(c, delta_time);
            if cafe {
                first(c, 3);
            } else {
                start(c, 3, false);
            }
            reset_if_asked(c);
        }
        RUN => {
            toward_speed(c, delta_time, RUN_SPEED, RUN_SLOWING, RUN_SPEEDING);
            // The run blending in, its time and keyframe the run's own first keyframe (the entry after the blend's).
            start_from(c, anim(21, false), infos.and_then(|t| t.get(anim(21, true) as usize)));
            reset_if_asked(c);
        }
        TURN_LEFT | TURN_RIGHT => {
            slow_to_stop(c, delta_time);
            let rate = if state == TURN_LEFT { TURN_RATE } else { -TURN_RATE };
            c.cybil_mut().turn = delta_time.wrapping_mul(rate);
            start(c, if state == TURN_LEFT { 4 } else { 5 }, false);
            reset_if_asked(c);
        }
        5 => {
            slow_to_stop(c, delta_time);
            first(c, 1);
            reset_if_asked(c);
        }
        6 => {
            first(c, 7);
            reset_if_asked(c);
            let keyframe = c.anim.keyframe;
            let status = if keyframe < 91 {
                mesh(1, 1)
            } else if keyframe < 105 {
                mesh(1, 2)
            } else {
                mesh(2, 1)
            };
            swap = Some((CYBIL, status));
        }
        9 => {
            first(c, 10);
            reset_if_asked(c);
            swap = Some((CYBIL, mesh(1, 1)));
        }
        10 => {
            start(c, 11, true);
            reset_if_asked(c);
        }
        // States 21-24 set their animation twice in the game (blending in, then from its first keyframe): the first
        // takes the control state's first step, so the second does nothing.
        21 => {
            start(c, 26, false);
            reset_if_asked(c);
            swap = Some((ENDING_CYBIL, mesh(1, 2)));
            if c.anim.keyframe == 295 {
                c.npc.control_state = 30;
                c.state_step = 0;
            }
        }
        22 | 24 | 30 => {
            start(c, if state == 22 { 27 } else if state == 24 { 29 } else { 31 }, false);
            reset_if_asked(c);
            swap = Some((ENDING_CYBIL, mesh(1, 2)));
        }
        23 => {
            start(c, 28, false);
            reset_if_asked(c);
            swap = Some((ENDING_CYBIL, mesh(1, 2)));
            if c.npc.control_state != 23 {
                c.npc.flags &= !FLAG_13;
            }
        }
        _ => {
            // (state, animation, from its first keyframe)
            let animation = match state {
                7 => Some((8, true)),
                8 => Some((9, true)),
                11 => Some((12, true)),
                13..=20 => Some((state, false)),
                25 => Some((22, true)),
                26 => Some((23, true)),
                27 => Some((24, false)),
                28 => Some((25, true)),
                29 => Some((30, false)),
                _ => None,
            };
            if let Some((animation, from_first)) = animation {
                if from_first {
                    first(c, animation);
                } else {
                    start(c, animation, false);
                }
                reset_if_asked(c);
            }
        }
    }
    if let Some((kind, status)) = swap {
        models::swap_meshes(w, kind, status);
    }
    sounds(w, s, who);
    let c = &w.chars.list[who];
    let (turn, speed) = (c.cybil().turn, c.npc.move_speed as i32);
    finish_step(w, who, turn, speed);
}

/// Her footsteps and her scenes' sounds by her control state, at their keyframes (the ground's sound and pitches asked
/// every frame, drawing from the random numbers; map6_s01's footsteps its own sound).
fn sounds(w: &mut World, s: &mut Services<'_>, who: usize) {
    let (sound, pitch, pitch_2) = ground_footsteps(w, who);
    let sound = if w.map.name == "map6_s01" { FOOTSTEP_6_S01 } else { sound };
    let (pitch, pitch_2) = (pitch as i32, pitch_2 as i32);
    let c = &w.chars.list[who];
    let (state, status, keyframe) = (c.npc.control_state, c.anim.status as i32, c.anim.keyframe as i32);
    // Her two footsteps while she plays animation `animation`: at keyframes `first` and `second`, at pitch `pitch`.
    let steps = |w: &mut World, s: &mut Services<'_>, animation: i32, first: i32, second: i32, pitch: i32| {
        npc_footsteps(w, s, who, anim(animation, true), first, second, sound, pitch);
    };
    match state {
        WALK => steps(w, s, 3, 32, 45, pitch),
        RUN => steps(w, s, 21, 18, 7, pitch_2),
        TURN_LEFT => steps(w, s, 4, 61, 57, pitch),
        TURN_RIGHT => steps(w, s, 5, 70, 74, pitch_2),
        8 => {
            play_anim_sound(w, s, who, status, 128, SOUND_1368);
        }
        6 => {
            steps(w, s, 7, 83, 86, pitch);
            play_anim_sound(w, s, who, anim(7, true), 92, SOUND_1369);
        }
        13 => {
            let (first, second) = if keyframe <= 185 {
                (185, 189)
            } else if keyframe <= 192 {
                (192, 189)
            } else {
                (227, 222)
            };
            steps(w, s, 13, first, second, pitch);
        }
        15 => steps(w, s, 15, 260, 260, pitch),
        14 => steps(w, s, 14, 239, 239, pitch),
        19 => steps(w, s, 19, 362, 357, pitch),
        20 => {
            let (first, second) = if keyframe <= 373 {
                (373, 380)
            } else if keyframe <= 391 {
                (391, 380)
            } else {
                (403, 398)
            };
            steps(w, s, 20, first, second, pitch);
        }
        10 => {
            play_anim_sound(w, s, who, status, 167, SOUND_1370);
        }
        25 => {
            let (first, second) = match keyframe {
                ..=30 => (30, 39),
                31..=46 => (46, 39),
                47..=63 => (63, 56),
                64..=81 => (81, 74),
                _ => (97, 91),
            };
            steps(w, s, 22, first, second, pitch);
        }
        28 => {
            steps(w, s, 25, 201, 198, pitch);
            if play_anim_sound(w, s, who, status, 228, SOUND_1699) {
                crate::input::feel::because(w, crate::input::feel::Cause::Cybil); // the controller feel's note
                crate::input::start_pattern(w, SHOT_RUMBLE);
            }
        }
        22 => shoot(w, s, who, keyframe),
        24 => {
            play_anim_sound(w, s, who, anim(29, true), 327, SOUND_1672);
        }
        21 => {
            play_anim_sound(w, s, who, anim(26, true), 282, SOUND_1539);
        }
        _ => {}
    }
}

/// State 22's shot: its echo at the second character's place the frame after it was fired; fired at keyframe 299 once
/// (her gun's flash and smoke at her hand, tilted a quarter turn, along her heading; then the shot's sound at her place).
fn shoot(w: &mut World, s: &mut Services<'_>, who: usize, keyframe: i32) {
    if w.chars.list[who].cybil().shot == 1 {
        let at = w.chars.list.get(1).map_or([0; 3], |c| c.position);
        play_at(w, s, SOUND_1673, at, LOUDNESS, 0);
        w.chars.list[who].cybil_mut().shot = 2;
    }
    if keyframe == 299 && w.chars.list[who].cybil().shot == 0 {
        let c = &w.chars.list[who];
        let (kind, heading, at) = (c.kind, c.rotation[1], c.position);
        gunfire::shot(w, SHOT, SHOT_TILT, heading, Shooter::Kind(kind));
        play_at(w, s, SOUND_1622, at, LOUDNESS, 0);
        w.chars.list[who].cybil_mut().shot = 1;
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::chars::testing::{anim as test_anim, data, with_services, world};
    use crate::chars::{KindModel, load_map_anims};
    use crate::records::maps::{CharacterAnim, Map};

    /// Cybil's table on the café as its file holds it (64 entries: blends and loops, then plays once), each entry's
    /// keyframes its status and the next one (entry 7, the walk playing, from keyframe 7; entry 43, the run playing,
    /// from 43), after the Air Screamer's (empty here).
    fn cafe_table() -> Vec<CharacterAnim> {
        (0..64u8)
            .map(|status| CharacterAnim {
                playback: if status % 2 == 0 { CharacterAnim::BLEND_LINEAR } else { CharacterAnim::LOOP },
                status,
                link_status: status | 1,
                variable: false,
                duration: 40_960,
                start_keyframe: status as i16,
                end_keyframe: status as i16 + 1,
            })
            .collect()
    }

    /// A world on `place` with the café's tables, Cybil's model (the test animation, a skeleton of 24 nodes all shown)
    /// and Cybil in place 0 at the origin in control state `state`, not set up yet (her model's control state 0),
    /// unlocked and shown; Harry 30 metres away.
    fn with_cybil(place: &str, state: i32) -> World {
        let mut d = data();
        d.maps.maps.push(Map {
            name: place.into(),
            anim_tables: vec![vec![], cafe_table()],
            anim_characters: vec!["air_screamer".into(), "cybil".into()],
            ..Map::default()
        });
        let mut w = world(d);
        w.map.name = place.into();
        load_map_anims(&mut w);
        for kind in [CYBIL, ENDING_CYBIL] {
            let anim = Arc::new(test_anim());
            let mut m = KindModel::default();
            (m.kind, m.anim_file) = (kind, Some(Arc::clone(&anim)));
            crate::anim::init_bones(&anim, &mut m.bones);
            m.skeleton.init(24);
            w.chars.models.kinds.push(m);
        }
        w.chars.list = vec![Character { kind: CYBIL, used: true, ..Character::default() }];
        let c = &mut w.chars.list[0];
        c.anim.unlocked = true;
        c.anim.visible = true;
        c.npc.control_state = state;
        w.harry.position = [0, 0, 30 * 4096];
        w
    }

    fn frame(w: &mut World) {
        with_services(Path::new("/nonexistent"), |s| update(w, s, 0));
    }

    /// Which of `kind`'s nodes `nodes` are shown.
    fn shown(w: &World, kind: i32, nodes: &[usize]) -> Vec<bool> {
        let skeleton = &w.chars.models.kind(kind).unwrap().skeleton;
        nodes.iter().map(|&n| !skeleton.nodes[n].hidden).collect()
    }

    /// Her first frame sets her up (cybil.rs:362-373): her model's control state moved on, her own values cleared,
    /// her first meshes (variant 1: part 20 without 21; swappable 1: part 18 without 19), on map7_s03 the ending
    /// model's.
    #[test]
    fn set_up_on_her_first_frame() {
        let mut w = with_cybil("map0_s01", NONE);
        *w.chars.list[0].cybil_mut() = Cybil { turn: 5, shot: 2 };
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.cybil()), (1, Cybil::default()));
        assert_eq!(shown(&w, CYBIL, &[18, 19, 20, 21]), [true, false, true, false]);
        assert_eq!(shown(&w, ENDING_CYBIL, &[19, 21]), [true, true]);
        let mut w = with_cybil("map7_s03", NONE);
        frame(&mut w);
        assert_eq!(shown(&w, ENDING_CYBIL, &[18, 19, 20, 21]), [true, false, true, false]);
        assert_eq!(shown(&w, CYBIL, &[19, 21]), [true, true]);
    }

    /// Walking in the café: the walk played from its first keyframe (status 7, keyframe 7), her speed eased up by 0.4
    /// a second; elsewhere the walk's blend begun where she is. She moves at that speed in the same frame, along her
    /// heading (z) on the ground plane (her height 0 whatever her fall), 136 x 1638 >> 12 = 54; her root bone there.
    #[test]
    fn walking() {
        let mut w = with_cybil("map0_s01", WALK);
        w.chars.list[0].control_state = 1;
        w.chars.list[0].position[1] = -999;
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.anim.status, c.state_step, c.npc.move_speed, c.move_speed), (7, 1, 1638, 1638));
        assert_eq!(c.position, [0, 0, 54]);
        let root = w.chars.models.kind(CYBIL).unwrap().bones.list[0].local.translation;
        assert_eq!(root, c.position.map(|p| p >> 4));
        let mut w = with_cybil("map4_s01", WALK);
        w.chars.list[0].control_state = 1;
        frame(&mut w);
        assert_eq!(w.chars.list[0].anim.status, 6);
    }

    /// Running: the run's blend (status 42) begun from the run's own first keyframe (entry 43's, 43), her speed eased
    /// up by 0.75 a second toward 4 m/s (frozen by a script: her animation not played on).
    #[test]
    fn running() {
        let mut w = with_cybil("map0_s01", RUN);
        w.chars.list[0].control_state = 1;
        w.chars.list[0].npc.frozen = 1;
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.anim.status, c.npc.move_speed), (42, 3072));
        assert_eq!((c.anim.time, c.anim.keyframe), (43 << 12, 43));
    }

    /// Turning left she turns 7 256ths a frame (136 x 7 >> 4 = 59 of a turn's 4096); her turn is kept, so back
    /// standing she turns on (the game's own value, set only by the turns).
    #[test]
    fn turning_and_the_kept_turn() {
        let mut w = with_cybil("map0_s01", TURN_LEFT);
        w.chars.list[0].control_state = 1;
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.anim.status, c.rotation[1], c.heading, c.cybil().turn), (8, 59, 59, 952));
        w.chars.list[0].npc.control_state = NONE;
        w.chars.list[0].state_step = 0;
        frame(&mut w);
        assert_eq!((w.chars.list[0].anim.status, w.chars.list[0].rotation[1]), (2, 118));
    }

    /// State 6's mesh swaps by keyframe: before 91 swappable 1 and variant 1, from 91 variant 2 (parts 20 and 21),
    /// from 105 swappable 2 (parts 18 and 19).
    #[test]
    fn state_6_swaps_by_keyframe() {
        let mut w = with_cybil("map0_s01", 6);
        let c = &mut w.chars.list[0];
        (c.control_state, c.state_step, c.anim.keyframe) = (1, 1, 91);
        c.anim.unlocked = false;
        frame(&mut w);
        assert_eq!(shown(&w, CYBIL, &[18, 19, 20, 21]), [true, false, true, true]);
        w.chars.list[0].anim.keyframe = 105;
        frame(&mut w);
        assert_eq!(shown(&w, CYBIL, &[18, 19, 20, 21]), [true, true, true, false]);
    }

    /// State 21 goes on to 30 at keyframe 295, its control state at its first step; the ending model's meshes swapped.
    #[test]
    fn state_21_leads_to_30() {
        let mut w = with_cybil("map7_s03", 21);
        let c = &mut w.chars.list[0];
        (c.control_state, c.state_step, c.anim.keyframe, c.anim.status) = (1, 1, 295, 53);
        c.anim.unlocked = false;
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.npc.control_state, c.state_step), (30, 0));
        assert_eq!(shown(&w, ENDING_CYBIL, &[18, 19, 20, 21]), [true, false, true, true]);
    }

    /// State 22's shot: fired once at keyframe 299 (her gun's flash, kind 19, from her kind's hand, tilted a quarter
    /// turn along her heading, and three puffs of smoke, kind 20; its sound at her place), its echo the frame after (at
    /// the second character's place), then nothing more.
    #[test]
    fn state_22_fires_once() {
        use crate::effects::slots::Slot;
        let fired = |w: &World| {
            let flashes: Vec<_> = (w.effects.slots.list.iter())
                .filter_map(|s| if let Slot::Flash(f) = s { Some((f.kind, f.shooter, f.tilt, f.heading)) } else { None })
                .collect();
            let puffs = w.effects.slots.list.iter().filter(|s| matches!(s, Slot::Smoke(p) if p.kind == 20)).count();
            (flashes, puffs)
        };
        let mut w = with_cybil("map7_s03", 22);
        w.sound.requests.recording = true;
        let c = &mut w.chars.list[0];
        (c.control_state, c.state_step, c.anim.keyframe, c.anim.status) = (1, 1, 299, 55);
        c.rotation[1] = 3207;
        c.anim.unlocked = false;
        frame(&mut w);
        assert_eq!((w.chars.list[0].cybil().shot, w.sound.requests.played.clone()), (1, vec![SOUND_1622]));
        assert_eq!(fired(&w), (vec![(19, Shooter::Kind(CYBIL), 1024, 3207)], 3));
        frame(&mut w);
        assert_eq!((w.chars.list[0].cybil().shot, w.sound.requests.played.clone()), (2, vec![SOUND_1622, SOUND_1673]));
        frame(&mut w);
        assert_eq!(w.sound.requests.played.len(), 2);
    }

    /// A script's reset in state 23 sends her back to state 0 and clears her flag 13.
    #[test]
    fn state_23_reset_clears_flag_13() {
        let mut w = with_cybil("map7_s03", 23);
        let c = &mut w.chars.list[0];
        (c.control_state, c.state_step) = (1, 1);
        c.npc.flags = FLAG_13 | 1;
        c.npc.reset_control_state = 1;
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.npc.control_state, c.npc.flags), (NONE, 1));
    }
}
