// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Romper's tests, each with values from the translation (actor/enemy/romper.rs), counting frames.

use std::path::Path;

use super::*;
use crate::chars::testing::{cheryl_table, data as chars_data, with_services, world as chars_world};
use crate::chars::{Update, load_map_anims, run_update};
use crate::records::maps::{CharacterAnim, KindNumbers, KindShapes, SpecialAnim};
use crate::records::tables3d::AttackKind;

/// The attack kinds as the player's program holds them for its leap (54) and its bite (55); the others empty.
fn attack_kinds() -> Vec<AttackKind> {
    let mut kinds = vec![AttackKind::default(); 70];
    kinds[54] = AttackKind {
        reach: 3686,
        near_reach: 1638,
        least_size: [1638, 2457, 0],
        shot_interval: 1638,
        shots: 153,
        rays_per_shot: 9,
        hit_start: 3,
        hit_length: 2,
        hurt_kind: 5,
        hurt_sound: 1,
        ..AttackKind::default()
    };
    kinds[55] = AttackKind { damage: 10, hit_length: 99, hurt_kind: 4, hurt_sound: 2, ..AttackKind::default() };
    kinds
}

/// The Romper's anim table, its keyframes as a place's file holds them where the code reads them; the speeds made up.
fn romper_table() -> Vec<CharacterAnim> {
    let entry = |playback, status: u8, link_status: u8, duration, start_keyframe, end_keyframe| CharacterAnim {
        playback,
        status,
        link_status,
        variable: false,
        duration,
        start_keyframe,
        end_keyframe,
    };
    let (once, looped, blend) = (CharacterAnim::ONCE, CharacterAnim::LOOP, CharacterAnim::BLEND_LINEAR);
    let plays = [
        (4, 8, 2, 7, once),
        (6, 10, 8, 14, once),
        (10, 255, 20, 33, looped),
        (14, 26, 39, 49, once),
        (16, 26, 50, 60, once),
        (18, 42, 61, 87, once),
        (22, 20, 93, 99, once),
        (24, 255, 100, 108, looped),
        (26, 255, 109, 130, looped),
        (28, 255, 131, 146, looped),
        (30, 255, 147, 162, looped),
        (34, 14, 120, 127, once),
        (36, 16, 110, 116, once),
        (38, 26, 109, 130, once),
        (40, 26, 109, 130, once),
    ];
    let mut table: Vec<CharacterAnim> = (0..44u8).map(|i| entry(once, i, i, 4096, 0, 0)).collect();
    for (status, link, start, end, playback) in plays {
        table[status as usize] = entry(blend, status, status + 1, 40_960, -1, start);
        table[status as usize + 1] = entry(playback, status + 1, link, 32_768, start, end);
    }
    table[23].duration = 26_624;
    table
}

/// A keyframe whose ten values follow from `v` (top `v`, bottom `v` + 1, ... cylinder z `v` + 9).
fn shape_row(v: i16) -> ShapeKeyframe {
    ShapeKeyframe {
        top: v,
        bottom: v + 1,
        height: v + 2,
        offset_y: v + 3,
        radius: v + 4,
        extent: v + 5,
        box_offset_x: v + 6,
        box_offset_z: v + 7,
        cylinder_offset_x: v + 8,
        cylinder_offset_z: v + 9,
    }
}

/// The tables with their lengths on the disc, row `r` of the `t`th (in this order) made from 1000 t + 10 r; the strides'
/// numbers as a place's file holds them.
fn kind_tables() -> KindTables {
    let names = [
        ("standing", 1),
        ("run_up", 5),
        ("landing", 1),
        ("landing_running", 5),
        ("holding", 1),
        ("to_run_right", 11),
        ("to_run_left", 11),
        ("stun", 5),
        ("grab", 9),
        ("run", 22),
        ("walk", 12),
        ("creeping", 1),
    ];
    let shapes = names
        .iter()
        .enumerate()
        .map(|(t, &(name, rows))| KindShapes { name: name.into(), keyframes: (0..rows).map(|r| shape_row(1000 * t as i16 + 10 * r)).collect() })
        .collect();
    let numbers = [
        ("walk_stride_from", vec![0, 4096, 28672, 32768, 36864, 40960, 61440, 65536]),
        ("walk_stride_change", vec![152, -48, 120, 143, -52, -45, 154, 0]),
        ("run_stride_pace", vec![1548, -1244, -226, -12, 259, -301, 656, -92, -93, -31, 63, -71, -124, -105, 19, -215, 517, -76, -69, 350, -381, -367]),
        ("run_stride_speed", vec![0, 32768, 0, 0, 0, 0, -32768, 0, 0, 0, 0, 19660, 0, 0, 0, 0, 0, -19660, 0, 0, 0, 0]),
    ]
    .into_iter()
    .map(|(name, values)| KindNumbers { name: name.into(), values })
    .collect();
    KindTables { character: CHARACTER.into(), shapes, numbers }
}

/// A world on map0_s00 with the Romper's tables and the attack kinds, in play, its anim tables read; Rompers of kind 12 at
/// `places` (each walking from keyframe 147, facing +z, an NPC's collision), Harry 30 metres off, alive, colliding.
fn world_with(places: &[[i32; 3]]) -> World {
    let mut d = chars_data();
    let map = &mut d.maps.maps[0];
    map.anim_characters = vec!["cheryl".into(), CHARACTER.into()];
    map.anim_tables = vec![cheryl_table(), romper_table()];
    map.kind_tables = vec![kind_tables()];
    d.tables3d.attack_kinds = attack_kinds();
    let mut w = chars_world(d);
    load_map_anims(&mut w);
    w.chars.list = places
        .iter()
        .enumerate()
        .map(|(i, &position)| {
            let mut c = Character { id: i as i32, kind: 12, used: true, position, health: q12(450.0), ..Character::default() };
            c.control_state = WALK;
            set_animation(&mut c, anim(WALKING, true), 147);
            c.shape.state = STATE_NPC;
            c
        })
        .collect();
    w.harry.position = [0, 0, 30 * 4096];
    w.harry.health = 100 << 12;
    w.harry.attack_received = -1;
    w.harry.attacker = -1;
    w.harry.holders = [-1; 4];
    w.harry.shape.top = -6553;
    w.harry.shape.outer_radius = 942;
    w.harry.shape.state = STATE_NPC;
    w
}

/// Set up by difficulty: health from the first roll (easy, normal: 450 less or more 15 bits' worth; hard 675 and up);
/// walking from keyframe 147 at its slowest (89, a change of 6), its heading its goal, its own place its home and target.
#[test]
fn set_up_by_difficulty() {
    for (difficulty, health) in [
        (-1, Box::new(|r: i32| q12(450.0) - r % q12(112.5)) as Box<dyn Fn(i32) -> i32>),
        (0, Box::new(|r: i32| q12(450.0) + r % q12(112.5))),
        (1, Box::new(|r: i32| mul(r % q12(0.5) + q12(1.5), q12(450.0)))),
    ] {
        let mut w = world_with(&[[100, 0, 200]]);
        w.save.difficulty = difficulty;
        w.chars.list[0].control_state = NONE;
        w.chars.list[0].rotation[1] = 300;
        let mut r = w.random.clone();
        let want = health(r.next_15_bits());
        init(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!(c.health, want, "difficulty {difficulty}");
        assert_eq!((c.control_state, status(c), c.anim.time, c.move_speed), (WALK, anim(WALKING, true), q12(147.0), 89));
        let st = c.romper();
        assert_eq!((st.goal, c.heading, st.pace_change, st.home_x, st.home_z, st.target_x, st.target_z), (300, 300, 6, 100, 200, 100, 200));
    }
}

/// A walk's step: off its goal it turns 30 degrees a second (11 this frame); at the start of its stride its pace is its
/// change of 6 on 89; near its target (home here) it draws a new one up to 5 metres from home.
#[test]
fn a_walk_step() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.rotation[1] = 100;
    c.romper_mut().goal = 200;
    c.romper_mut().pace_change = 6;
    c.move_speed = 89;
    let mut r = w.random.clone();
    let distance = r.next_15_bits() % q12(5.0);
    let along = r.next_15_bits() % 4096;
    let data = w.data.clone();
    walk(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.rotation[1], c.move_speed, c.romper().pace_change), (111, 95, 6));
    assert_eq!(c.romper().target_x, (distance as i16 as i32).wrapping_mul(maths::sin(&data, along)) >> 12);
    assert_eq!(c.romper().target_z, (distance as i16 as i32).wrapping_mul(maths::cos(&data, along)) >> 12);
}

/// Its walk's stride: from the cycle's start past two steps' boundary (2 keyframes, step 0 at 152 and step 1 at -48: 104),
/// and back at the cycle's start its pace starts afresh.
#[test]
fn the_walks_stride() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].anim.time = q12(149.0);
    assert_eq!(stride(&mut w, 0), 104);
    assert_eq!(w.chars.list[0].romper().stride_time, q12(2.0));
    let c = &mut w.chars.list[0];
    c.anim.time = q12(147.0);
    c.romper_mut().stride_time = q12(2.0);
    c.romper_mut().pace_change = 77;
    c.move_speed = 500;
    assert_eq!(stride(&mut w, 0), 0);
    let c = &w.chars.list[0];
    assert_eq!((c.romper().pace_change, c.move_speed, c.romper().stride_time), (6, 89, 0));
    // Outside its keyframes nothing.
    w.chars.list[0].anim.time = q12(146.0);
    assert_eq!(stride(&mut w, 0), 0);
}

/// Seeing or noticing Harry mid-walk it starts its run from the foot it is on (keyframes 149 to 156: 7, else 18) and counts
/// as hit; on easy it does not notice him by ear.
#[test]
fn noticing_starts_the_run() {
    for (difficulty, keyframe, start) in [(0, 150, Some(7)), (0, 148, Some(18)), (-1, 150, None)] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.save.difficulty = difficulty;
        // Two metres behind it, where it cannot see him (its sight there is its 1.8 metres' base), and loud.
        w.harry.position = [0, 0, -8192];
        w.harry.step_loudness = 255;
        let c = &mut w.chars.list[0];
        c.anim.time = q12(keyframe as f32);
        c.romper_mut().goal = c.rotation[1];
        c.romper_mut().target_x = 40_000;
        walk(&mut w, 0);
        let c = &w.chars.list[0];
        match start {
            Some(start) => {
                assert_eq!((status(c), c.romper().start_keyframe, c.flags & HIT), (anim(RUN_START, false), start, HIT), "keyframe {keyframe}");
            }
            None => assert_eq!((status(c), c.flags & HIT), (anim(WALKING, true), 0), "easy"),
        }
    }
}

/// A hit on it tough, running: the turn from the foot it is on (by the keyframe past 109), a walk or a run start state where the
/// run stops; its health down, a cry asked for; its goal dropped; its target where Harry stood.
#[test]
fn a_hit_while_running_turns_by_the_foot() {
    for (keyframe, want, state) in [
        (109, anim(TO_RUN_RIGHT, false), TO_RUN),
        (113, anim(TO_RUN_LEFT_START, true), RUN),
        (118, anim(TO_RUN_LEFT, false), TO_RUN),
        (122, anim(TO_RUN_RIGHT_START, true), RUN),
        (128, anim(TO_RUN_RIGHT, false), TO_RUN),
    ] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.harry.position = [5, 0, 900];
        let c = &mut w.chars.list[0];
        c.control_state = RUN;
        c.anim.status = anim(RUN_LOOP, true) as u8;
        c.anim.time = keyframe << 12;
        c.damage = q12(10.0);
        take_damage(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!((status(c), c.control_state, c.health, c.damage), (want, state, q12(440.0), 0), "keyframe {keyframe}");
        assert_eq!((c.romper().target_x, c.romper().target_z, c.romper().goal), (5, 900, NO_HEADING));
        assert!(c.romper().has(HURT));
    }
}

/// A hit on it tough, walking (keyframe past 147: under 2 or from 10 from the right foot) or grabbing or creeping.
#[test]
fn a_hit_while_walking_or_lingering() {
    for (playing, keyframe, want) in [
        (anim(WALKING, true), 148, anim(TO_RUN_RIGHT, false)),
        (anim(WALKING, true), 152, anim(TO_RUN_LEFT, false)),
        (anim(WALKING, false), 90, anim(TO_RUN_RIGHT, false)),
        (anim(GRAB, true), 100, anim(TO_RUN_RIGHT, false)),
        (anim(CREEP_LOOP, false), 131, anim(TO_RUN_RIGHT, false)),
    ] {
        let mut w = world_with(&[[0, 0, 0]]);
        let c = &mut w.chars.list[0];
        (c.anim.status, c.anim.time, c.damage) = (playing as u8, keyframe << 12, q12(1.0));
        take_damage(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!((status(c), c.control_state), (want, TO_RUN), "status {playing}");
    }
}

/// Weak (200 health or less, 400 on hard), the first hit stuns it; later ones don't; a Romper attacking Harry lets the others
/// attack when its state changes.
#[test]
fn a_hit_when_weak_stuns_once() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.health, c.damage) = (q12(150.0), q12(10.0));
    c.control_state = LEAP;
    c.romper_mut().raise(ATTACKING);
    *enemy::group_flags(&mut w) = GROUP_ATTACK;
    take_damage(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, status(c), c.romper().has(STUNNED), c.romper().has(ATTACKING)), (STUN, anim(STUN_FALL, false), true, false));
    assert_eq!(*enemy::group_flags(&mut w), 0);
    let c = &mut w.chars.list[0];
    c.control_state = LINGER;
    c.damage = q12(10.0);
    take_damage(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, LINGER, "only once");
    // On hard 300 is already weak.
    let mut w = world_with(&[[0, 0, 0]]);
    w.save.difficulty = HARD;
    let c = &mut w.chars.list[0];
    (c.health, c.damage) = (q12(300.0), q12(1.0));
    take_damage(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, STUN);
}

/// Stunned: stepping ahead at 0.2 of the stun's pace over the frame while it falls in; down it holds still; dead and down it
/// dies, no longer still.
#[test]
fn stunned_then_dying() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = STUN;
    c.anim.status = anim(STUN_FALL, false) as u8;
    stunned(&mut w, 0);
    // 26624 a second * 136 / 4096 = 884; times 5734 over 28672: 176.
    assert_eq!(w.chars.list[0].romper().step_z, 176);
    let c = &mut w.chars.list[0];
    c.romper_mut().step_z = 0;
    c.anim.status = anim(STUN_DOWN, true) as u8;
    c.anim.time = q12(88.0);
    c.health = 0;
    stunned(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, status(c), c.flags & STILL), (DYING, anim(STUN_END, false), 0));
}

/// Dying: dead and not Harry's target it is gone (health -1, no collision); his target it stays. Stopped it bleeds once.
#[test]
fn dying_goes_when_not_targeted() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = DYING;
    c.health = 0;
    c.move_speed = 100;
    w.harry.target = Some(0);
    dying(&mut w, 0);
    assert_eq!((w.chars.list[0].health, w.chars.list[0].shape.state), (0, STATE_NPC));
    w.harry.target = None;
    dying(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.shape.state, c.romper().has(BLED)), (-1, STATE_IGNORE, false));
    w.chars.list[0].move_speed = 0;
    dying(&mut w, 0);
    assert!(w.chars.list[0].romper().has(BLED));
}

/// Its run's stride: the hop at keyframe 1 (off the ground only once on it), its pace 12 keyframes a second there; from keyframe 7
/// its pace starts afresh at 1.268 metres a second, 24 a second; back at the cycle's start from -0.256.
#[test]
fn the_runs_stride() {
    let mut w = world_with(&[[0, 0, 0]]);
    assert_eq!(w.chars.rompers.run_pace, q12(24.0));
    let c = &mut w.chars.list[0];
    c.anim.time = q12(110.0);
    c.romper_mut().stride_time = q12(1.0) - 1;
    assert_eq!(run_stride(&mut w, 0), 0);
    let c = &w.chars.list[0];
    assert_eq!((c.fall_speed, c.romper().stride_time, w.chars.rompers.run_pace), (-0x2A77, q12(1.0), q12(12.0)));
    let c = &mut w.chars.list[0];
    c.anim.time = q12(116.0);
    c.romper_mut().stride_time = q12(7.0) - 1;
    assert_eq!(run_stride(&mut w, 0), 0);
    let c = &w.chars.list[0];
    assert_eq!((c.romper().pace_change, c.move_speed, c.romper().stride_time, w.chars.rompers.run_pace), (0x112, 5193, q12(7.0), q12(24.0)));
    let c = &mut w.chars.list[0];
    c.anim.time = q12(109.0);
    c.romper_mut().stride_time = q12(21.0);
    run_stride(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.romper().pace_change, c.move_speed), (-404, -1048));
    // A stretch at one step's rates: from 2.5 keyframes to 3.5 (step 2 at -226, step 3 at -12).
    let c = &mut w.chars.list[0];
    c.anim.time = q12(112.5);
    c.romper_mut().stride_time = q12(2.5);
    c.move_speed = 0;
    let change = run_stride(&mut w, 0);
    assert_eq!(change, mul(q12(0.5), -226) + mul(q12(0.5), -12) + 1, "rounded toward 0");
}

/// A run about to leap: Harry 2 metres ahead, not its hop's keyframes.
fn running_at_harry() -> World {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 2 * 4096];
    let c = &mut w.chars.list[0];
    c.control_state = RUN;
    c.anim.status = anim(RUN_LOOP, true) as u8;
    c.anim.time = q12(115.0);
    let st = c.romper_mut();
    st.stride_time = q12(6.0);
    st.raise(RUNNING | HEADED);
    st.target_z = 2 * 4096;
    w
}

/// With Harry alive and in reach, no Romper attacking him, it leaps: the attack started, the Rompers' attack held.
#[test]
fn it_leaps_when_it_may() {
    let mut w = running_at_harry();
    run(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, status(c), c.attack.phase), (LEAP, anim(RUN_UP, false), combat::STARTED));
    assert!(c.romper().has(LEAPT) && c.romper().has(ATTACKING));
    assert_eq!(*enemy::group_flags(&mut w), GROUP_ATTACK);
}

/// It does not leap while Harry is frozen, dead or farther than 3.2 metres, while another Romper attacks him, within 1.8
/// seconds and 1.8 metres of a leap, or off him by 30 degrees or more.
#[test]
fn it_is_held_back_from_leaping() {
    let frozen = |w: &mut World| w.harry.frozen = true;
    let dead = |w: &mut World| w.harry.health = 0;
    let far = |w: &mut World| w.harry.position[2] = 4 * 4096;
    let held = |w: &mut World| *enemy::group_flags(w) = 1;
    let leapt = |w: &mut World| {
        w.harry.position[2] = 6000;
        w.chars.list[0].romper_mut().raise(LEAPT);
    };
    let aside = |w: &mut World| w.harry.position = [2 * 4096, 0, 0];
    for block in [&frozen as &dyn Fn(&mut World), &dead, &far, &held, &leapt, &aside] {
        let mut w = running_at_harry();
        block(&mut w);
        run(&mut w, 0);
        assert_eq!(w.chars.list[0].control_state, RUN);
    }
}

/// Blocked ahead with no clear heading it turns about; on its run's last keyframes it does not creep.
#[test]
fn its_run_picks_a_heading() {
    let mut w = running_at_harry();
    let data = w.data.clone();
    let c = &mut w.chars.list[0];
    c.romper_mut().lower(HEADED);
    pick_run_heading(&mut w, &data, 0, 2 * 4096, false);
    let c = &w.chars.list[0];
    assert!(c.romper().goal == 0, "straight at Harry");
    assert_eq!(c.control_state, RUN);
    // Lost for over a second, 1 frame in 16 it lingers.
    let (mut lingered, mut ran) = (false, false);
    for seed in 0..200u32 {
        let mut w = running_at_harry();
        w.random.seed = seed;
        w.chars.list[0].romper_mut().lost_time = 5000;
        let data = w.data.clone();
        pick_run_heading(&mut w, &data, 0, 2 * 4096, false);
        match w.chars.list[0].control_state {
            LINGER => {
                lingered = true;
                assert_eq!(status(&w.chars.list[0]), anim(GRAB, false));
            }
            _ => ran = true,
        }
    }
    assert!(lingered && ran);
}

/// On keyframe 2 of its run-up it springs: twice the distance to Harry, up off his ground.
#[test]
fn the_leap_springs() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 2 * 4096];
    let c = &mut w.chars.list[0];
    c.control_state = LEAP;
    set_animation(c, anim(RUN_UP, true), 2);
    with_services(Path::new("/nonexistent"), |s| leap(&mut w, s, 0));
    let height = with_space(&mut w, |physics, space, _| physics.ground_at(space, 0, 2 * 4096)).height;
    let c = &w.chars.list[0];
    assert_eq!(c.move_speed, 2 * 2 * 4096);
    assert_eq!(c.fall_speed, ((height - q12(0.8)) as i16 as i32) * 2 - q12(2.45));
}

/// On keyframes 5 and 6 its attack catches Harry half a metre ahead: he is hit by attack 54, it holds him, landing to stand,
/// on him; he stops, his pin point where it lands; its landing's brake and its target set.
#[test]
fn the_leap_catches_harry() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 2048];
    w.harry.rotation[1] = 2048;
    w.harry.speed = 900;
    let c = &mut w.chars.list[0];
    c.control_state = LEAP;
    set_animation(c, anim(RUN_UP, true), 5);
    c.move_speed = 8192;
    with_services(Path::new("/nonexistent"), |s| leap(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((w.harry.attack_received, w.harry.attacker), (LEAP_ATTACK, 0));
    assert_eq!((c.control_state, status(c)), (HOLD, anim(LAND_STAND, false)));
    assert!(c.romper().has(ON_HARRY) && c.romper().has(LEAP_SOUNDED));
    assert_eq!((w.harry.speed, w.harry.heading), (0, 0));
    assert!(c.romper().landing_brake > 0 && c.romper().landing_brake <= q12(32.0));
    assert_eq!(c.romper().goal, 0, "toward Harry");
}

/// Harry's half of the landing: the grip's offset taken out to the pin point (it leaps the way he faces, or toward him) and
/// put back after the walls have had their say (none here): leaping the way he faces, the landing given back is where it
/// aimed; leaping toward him, the pin moved back by the offset turned half a turn.
#[test]
fn the_landing_fitted() {
    for (facing, along, across) in [(0, -203, 966), (2048, -364, -1712)] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.harry.position = [100, 0, 3000];
        w.harry.rotation[1] = facing;
        let (x, z) = fit_landing_to_walls(&mut w, 100, 3000, 0);
        // Along its heading 0: x by the first offset, z by the second.
        assert_eq!(w.harry.pin_point, [100 + along, 3000 + across], "his facing {facing}");
        let want = if facing == 0 { (100, 3000) } else { (100 + along * 2, 3000 + across * 2) };
        assert_eq!((x, z), want, "his facing {facing}");
    }
}

/// The pin is frame-locked with its animation: while Harry's pinned start plays (his state 37, the enemy holding him in place
/// 0), his two bodies' time is his special animation's first keyframe plus the Romper's time, less 8 keyframes, whatever
/// keyframe the Romper's on.
#[test]
fn the_pin_is_frame_locked() {
    let mut d = chars_data();
    let map = &mut d.maps.maps[0];
    map.anim_characters = vec!["cheryl".into(), CHARACTER.into()];
    map.anim_tables = vec![cheryl_table(), romper_table()];
    map.kind_tables = vec![kind_tables()];
    // Harry's map table: the special animation standing for the pinned start (status 255): its blend (76) and play (77).
    map.harry_special_anims = vec![SpecialAnim { status: 0x4D4C, stands_for: 255, start_keyframe: 900, end_keyframe: 906 }];
    let entry = |playback, status, link_status, start_keyframe, end_keyframe| CharacterAnim {
        playback,
        status,
        link_status,
        variable: false,
        duration: 61_440,
        start_keyframe,
        end_keyframe,
    };
    map.harry_anims = vec![entry(CharacterAnim::BLEND_LINEAR, 76, 77, -1, 900), entry(CharacterAnim::ONCE, 77, 77, 900, 906)];
    d.tables3d.attack_kinds = attack_kinds();
    d.tables3d.harry_keyframes.pinned_shift = vec![0; 8];
    let mut w = chars_world(d);
    load_map_anims(&mut w);
    with_services(Path::new("/nonexistent"), |s| crate::harry::reset_state(&mut w, s));
    crate::harry::enter_map_anims(&mut w);
    w.harry.bones.fit(1);
    w.harry.health = 100 << 12;
    w.harry.rotation[1] = 2048;
    w.chars.list = vec![Character { kind: 12, used: true, position: [0, 0, 1000], health: q12(450.0), ..Character::default() }];
    let c = &mut w.chars.list[0];
    c.control_state = HOLD;
    c.anim.status = anim(LAND_STAND, true) as u8;
    // He is hit by the leap: pinned from the front, the Romper his holder.
    w.harry.attack_received = LEAP_ATTACK;
    w.harry.attacker = 0;
    with_services(Path::new("/nonexistent"), |s| crate::harry::update(&mut w, s));
    assert_eq!((w.harry.state, w.harry.holders[0]), (37, 0));
    // The blend done, both his bodies play his special animation from its first keyframe.
    (w.harry.anim.status, w.harry.upper.anim.status) = (77, 77);
    (w.harry.anim.keyframe, w.harry.upper.anim.keyframe) = (900, 900);
    for romper_time in [q12(8.0), q12(9.5), q12(12.0) + 7, q12(13.75)] {
        w.chars.list[0].anim.time = romper_time;
        with_services(Path::new("/nonexistent"), |s| crate::harry::update(&mut w, s));
        let want = (900 << 12) + romper_time - (8 << 12);
        assert_eq!((w.harry.anim.time, w.harry.upper.anim.time), (want, want), "the Romper at {romper_time}");
        assert_eq!(w.harry.anim.keyframe as i32, want >> 12);
    }
}

/// Holding Harry: no collision; it heads for its target; before keyframe 24 the bite is due; from there, once, Harry takes
/// attack 55's damage at 85 to 116 hundredths and its bite's sound is asked for.
#[test]
fn it_bites_once() {
    for seed in [1u32, 77, 9001] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.random.seed = seed;
        w.harry.attack_received = LEAP_ATTACK;
        let c = &mut w.chars.list[0];
        c.control_state = HOLD;
        set_animation(c, anim(ROARING, true), 22);
        c.romper_mut().target_z = 1000;
        c.romper_mut().landing_brake = q12(8.0);
        hold_harry(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!((c.shape.state, c.romper().bite_time, w.harry.damage), (STATE_IGNORE, q12(2.0), 0));
        assert!(c.romper().has(BITING));
        assert_eq!(c.romper().goal, 0, "toward its target");
        let c = &mut w.chars.list[0];
        c.anim.time = q12(24.0);
        let mut r = w.random.clone();
        let share = r.next_15_bits() % 32 + 85;
        hold_harry(&mut w, 0);
        assert_eq!(w.harry.damage, ((10 << 12) * share) / 100, "seed {seed}");
        assert_eq!(w.chars.list[0].romper().bite_cue, 1);
        assert!(!w.chars.list[0].romper().has(BITING));
        let damage = w.harry.damage;
        hold_harry(&mut w, 0);
        assert_eq!(w.harry.damage, damage, "once");
    }
}

/// Harry free of the hold (his attack received -1): it lets go, an NPC's collision again; once its grab plays, 1 time in 8,
/// the Rompers' attack is over and it lingers.
#[test]
fn it_lets_go() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = HOLD;
    set_animation(c, anim(ROARING, true), 22);
    hold_harry(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, status(c), c.shape.state), (LET_GO, anim(RELEASE, false), STATE_NPC));
    let (mut held, mut left) = (false, false);
    for seed in 0..64u32 {
        let mut w = world_with(&[[0, 0, 0]]);
        w.random.seed = seed;
        *enemy::group_flags(&mut w) = GROUP_ATTACK;
        let c = &mut w.chars.list[0];
        c.control_state = LET_GO;
        c.anim.status = anim(GRAB, true) as u8;
        c.romper_mut().raise(ATTACKING);
        let_go(&mut w, 0);
        let c = &w.chars.list[0];
        if c.control_state == LINGER {
            left = true;
            assert!(!c.romper().has(ATTACKING));
            assert_eq!(*enemy::group_flags(&mut w), 0);
        } else {
            held = true;
        }
    }
    assert!(held && left);
}

/// Lingering, once its grab plays, noticing Harry (he is near and loud) it walks again; slowing all the while.
#[test]
fn lingering_walks_again() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, -4096];
    w.harry.step_loudness = 255;
    let c = &mut w.chars.list[0];
    c.control_state = LINGER;
    c.anim.status = anim(GRAB, true) as u8;
    c.move_speed = q12(1.0);
    linger(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, status(c), c.move_speed), (WALK, anim(WALKING, false), q12(1.0) - this_frame(136, q12(15.0))));
}

/// Creeping: no time left on its heading, it picks one (clear ahead here) and 1 to 3 seconds on it; its turn goes three times
/// at 45 degrees a second; off keyframes 131-132 its speed goes toward its pace; on them it heads back to the run and stops.
#[test]
fn creeping() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = CREEP;
    c.anim.status = anim(CREEP_LOOP, true) as u8;
    c.anim.time = q12(140.0);
    creep(&mut w, 0);
    let c = &w.chars.list[0];
    assert!(c.romper().timer >= q12(1.0) - 136 && c.romper().timer <= q12(3.0));
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = CREEP;
    c.anim.status = anim(CREEP_LOOP, true) as u8;
    c.anim.time = q12(131.0);
    c.move_speed = 100;
    c.romper_mut().timer = 4096;
    creep(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((status(c), c.move_speed), (anim(CREEP_TO_RUN, false), 0));
}

/// Its move: on Harry, holding him, it keeps to his height; off him, sinks; else it lands on the ground it reaches.
#[test]
fn its_move() {
    let ground = |w: &mut World| with_space(w, |physics, space, _| physics.ground_at(space, 0, 0)).height;
    let mut w = world_with(&[[0, 0, 0]]);
    let g = ground(&mut w);
    w.harry.position[1] = g - 300;
    let c = &mut w.chars.list[0];
    c.control_state = HOLD;
    c.position[1] = g - 100;
    c.romper_mut().raise(ON_HARRY);
    move_step(&mut w, 0);
    assert_eq!((w.chars.list[0].position[1], w.chars.list[0].fall_speed), (g - 300, 0));
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = LET_GO;
    c.position[1] = g + 8192;
    c.romper_mut().raise(ON_HARRY);
    move_step(&mut w, 0);
    assert_eq!(w.chars.list[0].position[1], g + 8192 - this_frame(136, q12(0.15)));
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.position[1] = g + 100;
    c.fall_speed = 50;
    move_step(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.position[1], c.fall_speed, c.romper().has(FALLING)), (g, 0, false));
}

/// Landing (standing or roaring) it moves along its goal, else along its heading; its own step is added and cleared.
#[test]
fn its_move_heading() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.anim.status = anim(LAND_STAND, true) as u8;
    c.romper_mut().goal = 1024;
    c.rotation[1] = 0;
    c.romper_mut().step_x = 7;
    move_step(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.heading, c.romper().step_x), (1024, 0));
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.rotation[1] = 300;
    c.romper_mut().goal = 1024;
    move_step(&mut w, 0);
    assert_eq!(w.chars.list[0].heading, 300);
}

/// The entries its animation writes in the place's anim table as it plays: the run's and turns' pace; the creep's start, its
/// pace from its speed (at least 1.5 m/s), its start cleared; the run start's first keyframes.
#[test]
fn animate_writes_the_shared_table() {
    let t = 1;
    let duration = |w: &World, status: usize| match w.chars.map_anims[t][status].duration {
        Duration::Constant(d) => d,
        Duration::Variable => -1,
    };
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.anim.status = 35;
    w.chars.rompers.run_pace = q12(12.0);
    animate(&mut w, 0);
    assert_eq!(duration(&w, 35), q12(12.0));
    let c = &mut w.chars.list[0];
    (c.anim.status, c.move_speed) = (29, q12(2.0));
    c.romper_mut().start_keyframe = 3;
    animate(&mut w, 0);
    assert_eq!((w.chars.map_anims[t][29].start_keyframe, duration(&w, 29), w.chars.list[0].romper().start_keyframe), (134, mul(q12(2.0), q12(8.32)), 0));
    let c = &mut w.chars.list[0];
    c.anim.status = 28;
    c.romper_mut().start_keyframe = 4;
    animate(&mut w, 0);
    assert_eq!(w.chars.map_anims[t][28].end_keyframe, 135);
    let c = &mut w.chars.list[0];
    c.anim.status = 38;
    c.romper_mut().start_keyframe = 18;
    animate(&mut w, 0);
    assert_eq!(w.chars.map_anims[t][38].end_keyframe, 127);
}

/// After its animation plays: a turn into the run blended in plays from its first keyframe once its time is the start's last;
/// the run's loop blended in starts the run at its pace from a to-run's end; a leap over lets the others attack; a run start
/// ends in the run.
#[test]
fn animate_links() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (14, q12(127.0));
    animate(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((status(c), c.anim.time, c.control_state), (15, q12(39.0), TO_RUN));
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (16, q12(116.0));
    animate(&mut w, 0);
    assert_eq!((status(&w.chars.list[0]), w.chars.list[0].anim.time), (17, q12(50.0)));

    let mut w = world_with(&[[0, 0, 0]]);
    *enemy::group_flags(&mut w) = GROUP_ATTACK;
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time, c.control_state) = (26, q12(60.0), LEAP);
    c.romper_mut().raise(ATTACKING);
    animate(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((status(c), c.anim.time, c.control_state, c.move_speed), (27, q12(120.0), RUN, q12(1.2)));
    assert_eq!((c.romper().pace_change, c.romper().stride_time, c.romper().has(ATTACKING)), (121, q12(11.0) - 1, false));
    assert_eq!(*enemy::group_flags(&mut w), 0);

    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (26, q12(49.0));
    animate(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((status(c), c.anim.time, c.romper().pace_change, c.move_speed), (27, q12(110.0), 1143, 0));

    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (39, q12(116.0));
    animate(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((status(c), c.control_state, c.romper().stride_time), (27, RUN, q12(116.0) - q12(109.0) - 1));
}

/// Its body bends into its turn: 17.25 degrees' worth, 1/16 turn a second toward it; at rest back to straight.
#[test]
fn its_body_bends() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.romper_mut().last_heading = 50;
    c.rotation[1] = 0;
    animate(&mut w, 0);
    assert_eq!((w.chars.list[0].romper().bend, w.chars.list[0].romper().last_heading), (8, 0));
    let c = &mut w.chars.list[0];
    c.romper_mut().bend = 200;
    c.romper_mut().last_heading = 50;
    animate(&mut w, 0);
    assert_eq!(w.chars.list[0].romper().bend, 196);
    let c = &mut w.chars.list[0];
    c.romper_mut().bend = 5;
    c.romper_mut().last_heading = 0;
    animate(&mut w, 0);
    assert_eq!(w.chars.list[0].romper().bend, 0);
}

/// Shapes: the walk's 16 keyframes through its 12 rows (keyframe 148 between rows 0 and 1, by the time's fraction); the
/// run wraps to its first; the release grows its radius; the others by name; outside the run-up its attack is over.
#[test]
fn its_shapes() {
    let blended = |a: i16, b: i16, alpha: i32| ((a as i32 * (4096 - alpha) + b as i32 * alpha) >> 12) as i16;
    let t = |n: i16, r: i16| 1000 * n + 10 * r;
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].attack.phase = combat::CHECKING;
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (31, q12(148.0) + 2048);
    update_shape(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.shape.top, c.attack.phase), (blended(t(10, 0), t(10, 1), 2048), combat::NO_ATTACK));
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (27, q12(130.0) + 1024);
    update_shape(&mut w, 0);
    assert_eq!(w.chars.list[0].shape.top, blended(t(9, 21), t(9, 0), 1024), "the run wraps");
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (19, q12(61.0) + 4000);
    update_shape(&mut w, 0);
    assert_eq!((w.chars.list[0].shape.top, w.chars.list[0].shape.radius), (t(4, 0), 40));
    let c = &mut w.chars.list[0];
    c.anim.status = 22;
    update_shape(&mut w, 0);
    assert_eq!(w.chars.list[0].shape.top, t(7, 0));
    // The last keyframe's next row is the last: its weight is 0.
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (15, q12(49.0));
    update_shape(&mut w, 0);
    assert_eq!(w.chars.list[0].shape.top, t(5, 10));
}

/// A footfall once per its two keyframes; other animations ready both feet.
#[test]
fn footfalls() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (27, q12(116.0));
    with_services(Path::new("/nonexistent"), |s| sounds(&mut w, s, 0));
    assert_eq!((w.chars.list[0].romper().other_step_sounded, w.chars.list[0].romper().step_sounded), (1, 0));
    let seed = w.random.seed;
    with_services(Path::new("/nonexistent"), |s| footstep(&mut w, s, 0, 109, 7, true));
    assert_eq!(w.random.seed, seed, "once: no second draw");
    w.chars.list[0].anim.time = q12(118.0);
    with_services(Path::new("/nonexistent"), |s| sounds(&mut w, s, 0));
    assert_eq!(w.chars.list[0].romper().other_step_sounded, 0, "off its two keyframes");
    w.chars.list[0].anim.status = 31;
    w.chars.list[0].romper_mut().step_sounded = 1;
    with_services(Path::new("/nonexistent"), |s| sounds(&mut w, s, 0));
    assert_eq!(w.chars.list[0].romper().step_sounded, 0);
}

/// A cry when hurt, at most every 0.8 seconds; the roar's timer while it roars, cleared when it stops; a breath every 4.5 to
/// 6.5 seconds.
#[test]
fn its_cries() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.romper_mut().raise(HURT);
    with_services(Path::new("/nonexistent"), |s| sounds(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.romper().cry_timer, c.romper().has(HURT)), (q12(0.8) as i16, false));
    assert_eq!(c.romper().breath_timer, 0, "crying it does not breathe");
    let c = &mut w.chars.list[0];
    c.romper_mut().raise(HURT);
    c.romper_mut().cry_timer = 200;
    with_services(Path::new("/nonexistent"), |s| sounds(&mut w, s, 0));
    assert_eq!(w.chars.list[0].romper().cry_timer, 64, "cooling, no new cry");
    let c = &mut w.chars.list[0];
    c.anim.status = anim(ROARING, true) as u8;
    c.romper_mut().roar_timer = 0;
    with_services(Path::new("/nonexistent"), |s| sounds(&mut w, s, 0));
    assert_eq!(w.chars.list[0].romper().roar_timer, q12(3.2) as i16);
    w.chars.list[0].anim.status = 31;
    with_services(Path::new("/nonexistent"), |s| sounds(&mut w, s, 0));
    assert_eq!(w.chars.list[0].romper().roar_timer, 0);
    // Its breath, once the cry has cooled: the next due 4.5 to 6.5 seconds on.
    let c = &mut w.chars.list[0];
    (c.romper_mut().cry_timer, c.romper_mut().breath_timer) = (0, 0);
    with_services(Path::new("/nonexistent"), |s| sounds(&mut w, s, 0));
    let breath = w.chars.list[0].romper().breath_timer as i32;
    assert!((q12(4.5)..q12(6.5)).contains(&breath), "{breath}");
}

/// Through the update every kind goes by: a new one set up, its own values kept and on the named line.
#[test]
fn run_by_the_update() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].control_state = NONE;
    with_services(Path::new("/nonexistent"), |s| run_update(&mut w, s, 0, Update::Romper));
    assert_eq!(w.chars.list[0].control_state, WALK);
    with_services(Path::new("/nonexistent"), |s| run_update(&mut w, s, 0, Update::Romper));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.romper().pace_change), (WALK, 6));
    let line = crate::chars::named(&w);
    let get = |name: &str| line.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
    assert_eq!(get("chars.0.romper.pace_change"), Some(Value::Int(6)));
    assert_eq!(get("rompers.run_pace"), Some(Value::Int(q12(24.0) as i64)));
}
