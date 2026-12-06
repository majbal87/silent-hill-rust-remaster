// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Creeper's tests, each with values taken from the translation (actor/enemy/creeper.rs), counting frames.

use std::path::Path;

use super::*;
use crate::chars::testing::{data as chars_data, with_services, world as chars_world};
use crate::chars::load_map_anims;
use crate::maths::Random;
use crate::physics::STATE_NPC;
use crate::records::maps::{CharacterAnim, KindShapes};
use crate::records::tables3d::AttackKind;

const PLACE: &str = "map1_s02";

/// Its anim table, made up where the tests need it: the bite's entry (5: keyframes 4 to 14) and the stun's (15: 50 to 63,
/// 33 keyframes a second); every other entry plays once on keyframe 0.
fn creeper_table() -> Vec<CharacterAnim> {
    let once = |status, link_status, duration, start_keyframe, end_keyframe| CharacterAnim {
        playback: CharacterAnim::ONCE,
        status,
        link_status,
        variable: false,
        duration,
        start_keyframe,
        end_keyframe,
    };
    (0..36u8)
        .map(|i| match i {
            5 => once(5, 2, 110_592, 4, 14),
            15 => once(15, 18, 135_168, 50, 63),
            _ => once(i, i, 4096, 0, 0),
        })
        .collect()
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

/// The tables with their file's lengths, row `r` of table `t` (in this order) made from 1000 t + 10 r.
fn tables() -> KindTables {
    let names = [
        ("bite_to_walk", 4),
        ("biting", 1),
        ("dead", 1),
        ("dead_after_run", 1),
        ("stun", 10),
        ("stun_once_start", 1),
        ("to_run", 6),
        ("run_stun_start", 1),
        ("stunned", 1),
        ("running", 1),
        ("waiting", 1),
        ("bite_start", 1),
        ("walking", 1),
    ];
    let shapes = names
        .iter()
        .enumerate()
        .map(|(t, &(name, rows))| KindShapes { name: name.into(), keyframes: (0..rows).map(|r| shape_row(1000 * t as i16 + 10 * r)).collect() })
        .collect();
    KindTables { character: CHARACTER.into(), shapes, numbers: vec![] }
}

/// What a blend of rows `a` and `b` at `alpha` gives (top, eyes, radius, outer radius, box x).
fn blended(a: i16, b: i16, alpha: i32) -> [i16; 5] {
    let f = |a: i16, b: i16| ((a as i32 * (4096 - alpha) + b as i32 * alpha) >> 12) as i16;
    [f(a, b), f(a + 3, b + 3), f(a + 4, b + 4), f(a + 5, b + 5), f(a + 6, b + 6)]
}

fn row(v: i16) -> [i16; 5] {
    blended(v, v, 0)
}

fn shape_of(c: &Character) -> [i16; 5] {
    [c.shape.top, c.shape.eyes, c.shape.radius, c.shape.outer_radius, c.shape.box_x]
}

/// A world on a place holding Creepers, in play; Creepers (spawn points 0, 1, ...) at `places`, each waiting, facing +z;
/// Harry 30 metres off, alive, attack free; no light flags.
fn world_with(places: &[[i32; 3]]) -> World {
    let mut d = chars_data();
    let m = &mut d.maps.maps[0];
    m.name = PLACE.into();
    m.anim_characters = vec![CHARACTER.into()];
    m.anim_tables = vec![creeper_table()];
    m.kind_tables = vec![tables()];
    d.tables3d.attack_kinds = vec![AttackKind::default(); 70];
    let mut w = chars_world(d);
    w.map.name = PLACE.into();
    load_map_anims(&mut w);
    w.chars.list = places
        .iter()
        .enumerate()
        .map(|(i, &position)| {
            let mut c = Character { id: i as i32, kind: CREEPER, used: true, spawn_point: i as i32, position, health: 200 << 12, ..Character::default() };
            c.control_state = IDLE;
            c.anim.status = anim(WAITING, true) as u8;
            c.anim.time = 94 << 12;
            c.anim.keyframe = 94;
            c.shape.state = STATE_2;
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

/// Runs `f` with services and the place's frame.
fn with<R>(w: &mut World, f: impl FnOnce(&mut World, &mut Services<'_>) -> R) -> R {
    with_services(Path::new("/nonexistent"), |s| f(w, s))
}

/// A seed whose first 15-bit number `first` accepts.
fn seed_where(first: impl Fn(i32) -> bool) -> u32 {
    (0..100_000u32).find(|&seed| first(Random { seed }.next_15_bits())).expect("a seed")
}

// ---- Set up ------------------------------------------------------------------------------------------------------------

/// Spawned as 3 it chirps, as 12 it leads (home where it is), as 13 both: 200 health, still, waiting from keyframe 94, its
/// collision state 2, its own place its target. Any other step leaves it to be set up.
#[test]
fn set_up_by_its_spawn_step() {
    for (step, leader, chirps) in [(3, false, true), (12, true, false), (13, true, true)] {
        let mut w = world_with(&[[4096, 0, 8192]]);
        let c = &mut w.chars.list[0];
        (c.control_state, c.state_step, c.rotation[1], c.damage) = (NONE, step, 300, 77);
        init(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.health, c.move_speed, c.heading, c.shape.state, c.damage), (IDLE, 200 << 12, 0, 300, STATE_2, 0));
        assert_eq!((c.anim.status as i32, c.anim.time, c.anim.keyframe), (anim(WAITING, true), 94 << 12, 94));
        let st = c.cr();
        assert_eq!((st.has(LEADER), st.has(CHIRPS)), (leader, chirps));
        assert_eq!((st.target_x, st.target_z), (4096, 8192));
        assert_eq!((st.home_x, st.home_z), if leader { (4096, 8192) } else { (0, 0) });
    }
    let mut w = world_with(&[[0, 0, 0]]);
    (w.chars.list[0].control_state, w.chars.list[0].state_step) = (NONE, 2);
    init(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, NONE);
}

/// Its scuttling speed by the difficulty (doubled): 0.7 up to 0.9, 0.9 up to 1.1, 1.2 up to 1.6.
#[test]
fn speed_by_difficulty() {
    for (difficulty, base, spread) in [(-1, 2867, 819), (0, 3686, 819), (1, 4915, 1638), (2, 4915, 1638)] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.save.difficulty = difficulty;
        w.chars.list[0].state_step = 3;
        let mut r = w.random.clone();
        init(&mut w, 0);
        assert_eq!(w.chars.list[0].cr().speed as i32, (base + r.next_15_bits() % spread) * 2, "difficulty {difficulty}");
    }
}

/// The one flag the copies differ by: in map5_s00 it makes no radio static, elsewhere it does.
#[test]
fn no_radio_static_only_in_its_place() {
    let mut w = world_with(&[[0, 0, 0]]);
    init(&mut w, 0);
    assert_eq!(w.chars.list[0].flags & NO_RADIO_STATIC, 0);
    let mut w = world_with(&[[0, 0, 0]]);
    let mut d = (*w.data).clone();
    d.maps.maps[0].name = "map5_s00".into();
    w.data = std::sync::Arc::new(d);
    w.map.name = "map5_s00".into();
    init(&mut w, 0);
    assert_eq!(w.chars.list[0].flags & NO_RADIO_STATIC, NO_RADIO_STATIC);
}

/// A new Creeper with no other about: no chirp is left to answer; with another, what is owed stays.
#[test]
fn unanswered_cleared_when_alone() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.creepers.unanswered = 3;
    init(&mut w, 0);
    assert_eq!(w.chars.creepers.unanswered, 0);
    let mut w = world_with(&[[0, 0, 0], [4096, 0, 0]]);
    w.chars.creepers.unanswered = 3;
    init(&mut w, 0);
    assert_eq!(w.chars.creepers.unanswered, 3);
}

/// Its own values kept frame to frame, one frame's `update` from new; a frame that takes no time leaves all but its
/// animation and shape; what it keeps shows on the named line.
#[test]
fn its_frames() {
    let mut w = world_with(&[[0, 0, 0]]);
    (w.chars.list[0].control_state, w.chars.list[0].state_step) = (NONE, 13);
    w.chars.list[0].cr_mut().attack_height = -9;
    with(&mut w, |w, s| update(w, s, 0));
    assert_eq!(w.chars.list[0].control_state, IDLE);
    assert_eq!(w.chars.list[0].cr().attack_height, -9, "its height kept");
    assert_eq!(w.chars.list[0].cr().chirp_time, 136);
    let before = w.chars.list[0].cr();
    w.clock.delta_time = 0;
    with(&mut w, |w, s| update(w, s, 0));
    assert_eq!(w.chars.list[0].cr(), before);
    assert_eq!(shape_of(&w.chars.list[0]), row(10_000), "waiting's shape");
    let mut seen = vec![];
    named(&before, &mut |name, _| seen.push(name.to_string()));
    assert!(seen.contains(&"creeper.chirp_time".to_string()) && seen.len() == 13);
    let mut shared = vec![];
    named_shared(&Shared::default(), &mut |name, _| shared.push(name));
    assert_eq!(shared, ["creepers.unanswered"]);
}

// ---- Hits ----------------------------------------------------------------------------------------------------------------

/// A hit scuttling: its push carries it (speed the push over 0.8 seconds, along the push give or take 1/32 of a turn),
/// it is stunned with 20 health, on the floor; Harry ahead (under 60 degrees), on its back; else running on; a small hit
/// is cleared, its chirp timer too.
#[test]
fn a_hit_stuns_it() {
    for (harry, stun) in [([0, 0, 4096], STUN_LOOP), ([4096 * 4, 0, 1], TO_RUN)] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.harry.position = harry;
        let c = &mut w.chars.list[0];
        (c.control_state, c.anim.status, c.damage, c.push) = (WALK, anim(WALKING, true) as u8, 10 << 12, [4096, 0, 0]);
        c.cr_mut().chirp_time = 500;
        let mut r = w.random.clone();
        with(&mut w, |w, s| take_damage(w, s, 0));
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.health, c.flags & ON_FLOOR, c.anim.status as i32), (STUN, 20 << 12, ON_FLOOR, anim(stun, false)));
        assert_eq!((c.move_speed, c.cr().chirp_time, c.damage, c.push), ((64 << 18) / 3276, 0, 0, [0; 3]));
        assert_eq!(c.heading as i32, 1024 + r.next_15_bits() % 256 - 128);
        assert!(c.cr().has(KNOCKED));
    }
}

/// Hit where it is stunned: on its back or starting to run it dies there (its one-shot's animation, remembered for the
/// blend); stunned or running it dies (`DAMAGE`).
#[test]
fn a_stunned_one_dies() {
    let cases = [
        (anim(STUN_LOOP, true), anim(STUN_ONCE, true), anim(STUN_ONCE, true) as i16, WALK),
        (anim(STUN_LOOP, false), anim(STUN_ONCE, false), anim(STUN_ONCE, true) as i16, WALK),
        (anim(TO_RUN, true), anim(RUN_STUN_START, true), anim(RUN_STUN_START, true) as i16, WALK),
        (anim(STUNNED, true), anim(DEATH_START, false), 0, DAMAGE),
        (anim(RUNNING, false), anim(RUN_STUN_GOING, false), 0, DAMAGE),
    ];
    for (playing, then, from_status, control) in cases {
        let mut w = world_with(&[[0, 0, 0]]);
        w.harry.position = [0, 0, 4096];
        let c = &mut w.chars.list[0];
        (c.control_state, c.anim.status, c.damage, c.health) = (WALK, playing as u8, 1 << 12, 20 << 12);
        with(&mut w, |w, s| take_damage(w, s, 0));
        let c = &w.chars.list[0];
        assert_eq!((c.health, c.anim.status as i32, c.cr().from_status, c.control_state), (0, then, from_status, control), "status {playing}");
    }
}

/// A bite cut short lets another Creeper bite; the damage stays when 200 or more of it left it alive.
#[test]
fn a_bite_cut_short() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 4096];
    *group_flags(&mut w) = BITING_HARRY | 1;
    let c = &mut w.chars.list[0];
    (c.control_state, c.anim.status, c.damage) = (ATTACK, anim(BITE, true) as u8, 200 << 12);
    with(&mut w, |w, s| take_damage(w, s, 0));
    assert_eq!(*group_flags(&mut w), 1);
    assert_eq!(w.chars.list[0].damage, 200 << 12);
}

/// Nothing happens without damage, or to the dead.
#[test]
fn no_hit_nothing() {
    let mut w = world_with(&[[0, 0, 0]]);
    let before = w.chars.list[0].clone();
    with(&mut w, |w, s| take_damage(w, s, 0));
    assert_eq!((w.chars.list[0].health, w.chars.list[0].control_state), (before.health, before.control_state));
    w.chars.list[0].health = 0;
    w.chars.list[0].damage = 9;
    with(&mut w, |w, s| take_damage(w, s, 0));
    assert_eq!((w.chars.list[0].health, w.chars.list[0].damage), (0, 0));
}

// ---- Waiting -------------------------------------------------------------------------------------------------------------

/// Waiting: its speed falls (4 a second); seeing Harry it counts as hit, and starts scuttling one frame in 8 (its walk
/// timer at half a second); not otherwise.
#[test]
fn waiting_and_seeing() {
    let seed = seed_where(|n| n % 8 == 0);
    for (seed, walks) in [(seed, true), (seed_where(|n| n % 8 != 0), false)] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.random.seed = seed;
        w.harry.position = [0, 0, 8192];
        w.chars.list[0].move_speed = 1000;
        w.chars.list[0].cr_mut().chirp_time = 99;
        with(&mut w, |w, s| idle(w, s, 0));
        let c = &w.chars.list[0];
        assert_eq!((c.flags & HIT, c.move_speed), (HIT, 1000 - 544));
        if walks {
            assert_eq!((c.control_state, c.anim.status as i32, c.cr().walk_time, c.cr().chirp_time), (WALK, anim(WALKING, false), 2048, 0));
        } else {
            assert_eq!((c.control_state, c.cr().chirp_time), (IDLE, 99 + 136));
        }
    }
}

/// By the light it sees: 16 metres ahead with the flashlight allowed, 0.8 + 0.4 in the dark with it, 4 + 12 metres lit.
#[test]
fn sight_by_the_light() {
    for (flags, distance, sees) in [
        (FLASHLIGHT_ALLOWED, 19 * 4096, true),
        (FLASHLIGHT_ALLOWED, 21 * 4096, false),
        (DARK | FLASHLIGHT_ALLOWED, 2 * 4096, false),
        (0, 15 * 4096, true),
        (0, 17 * 4096, false),
    ] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.random.seed = seed_where(|n| n % 8 != 0);
        w.environment.current.preset.flags = flags;
        w.harry.position = [0, 0, distance];
        with(&mut w, |w, s| idle(w, s, 0));
        assert_eq!(w.chars.list[0].flags & HIT != 0, sees, "flags {flags} at {distance}");
    }
}

/// Alerted, it scuttles.
#[test]
fn alerted_it_scuttles() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].cr_mut().raise(ALERTED);
    with(&mut w, |w, s| control(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.cr().has(ALERTED)), (WALK, false));
}

/// Asked to answer, it answers one frame in 8 from 0.5 to 2.5 seconds after the last chirp.
#[test]
fn an_answer() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.random.seed = seed_where(|n| n % 8 == 0);
    w.chars.creepers.unanswered = 2;
    w.chars.list[0].cr_mut().raise(CHIRPS | ANSWERS);
    w.chars.list[0].cr_mut().chirp_time = 4096;
    with(&mut w, |w, s| idle(w, s, 0));
    let st = w.chars.list[0].cr();
    assert_eq!((st.chirp_time, st.has(ANSWERS), w.chars.creepers.unanswered), (0, false, 1));
}

/// A leader's chirp, one frame in 512 after 4 seconds, asks every other idle chirper within 16 metres; none else.
#[test]
fn a_leaders_chirp() {
    let mut w = world_with(&[[0, 0, 0], [4096, 0, 0], [0, 0, 16 * 4096], [4096, 0, 4096], [17 * 4096, 0, 0]]);
    w.random.seed = seed_where(|n| n % 512 == 0);
    w.chars.list[0].cr_mut().raise(CHIRPS);
    w.chars.list[0].cr_mut().chirp_time = 4 * 4096;
    w.chars.list[1].cr_mut().raise(CHIRPS);
    w.chars.list[2].cr_mut().raise(CHIRPS);
    w.chars.list[3].cr_mut().raise(CHIRPS);
    w.chars.list[3].control_state = WALK;
    w.chars.list[4].cr_mut().raise(CHIRPS);
    with(&mut w, |w, s| idle(w, s, 0));
    let answering: Vec<bool> = w.chars.list.iter().map(|c| c.cr().has(ANSWERS)).collect();
    assert_eq!(answering, [false, true, true, false, false]);
    assert_eq!(w.chars.creepers.unanswered, 2);
    assert_eq!((w.chars.list[0].cr().chirp_time, w.chars.list[1].cr().chirp_time), (0, 0));
}

/// A short chirp, one frame in 64 after 2 seconds, puts its timer 0.8 to 1.8 seconds on.
#[test]
fn a_short_chirp() {
    let mut w = world_with(&[[0, 0, 0]]);
    let seed = (0..200_000u32)
        .find(|&seed| {
            let mut r = Random { seed };
            r.next_15_bits() % 512 != 0 && r.next_15_bits() % 64 == 0
        })
        .unwrap();
    w.random.seed = seed;
    w.chars.list[0].cr_mut().raise(CHIRPS);
    w.chars.list[0].cr_mut().chirp_time = 2 * 4096;
    let mut r = w.random.clone();
    r.next_15_bits();
    r.next_15_bits();
    with(&mut w, |w, s| idle(w, s, 0));
    assert_eq!(w.chars.list[0].cr().chirp_time, r.next_15_bits() % 4096 + 3276);
}

// ---- Scuttling -----------------------------------------------------------------------------------------------------------

fn walking(places: &[[i32; 3]]) -> World {
    let mut w = world_with(places);
    for c in &mut w.chars.list {
        c.control_state = WALK;
        c.anim.status = anim(WALKING, true) as u8;
    }
    w
}

/// Seeing Harry his place becomes its target (a walk home ended).
#[test]
fn it_keeps_to_harry() {
    let mut w = walking(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 8 * 4096];
    w.chars.list[0].cr_mut().raise(GOING_HOME);
    walk(&mut w, 0);
    let st = w.chars.list[0].cr();
    assert_eq!((st.target_x, st.target_z, st.has(GOING_HOME)), (0, 8 * 4096, false));
}

/// At its target with Harry gone: a leader goes home, once; another waits.
#[test]
fn at_its_target_harry_gone() {
    let mut w = walking(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 2048 * 100];
    w.chars.list[0].cr_mut().raise(LEADER);
    (w.chars.list[0].cr_mut().home_x, w.chars.list[0].cr_mut().home_z) = (50, 60);
    walk(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.cr().has(GOING_HOME), c.cr().target_x, c.cr().target_z), (WALK, true, 50, 60));
    let mut w = walking(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 2048 * 100];
    w.chars.list[0].cr_mut().walk_time = 9;
    walk(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.cr().walk_time), (IDLE, anim(WAITING, false), 0));
}

/// Half a metre from Harry and facing him it bites, one Creeper at a time; held back it slows and turns to him.
#[test]
fn it_bites_one_at_a_time() {
    let mut w = walking(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 1200];
    w.chars.list[0].cr_mut().target_z = 1200;
    walk(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.cr().walk_time), (ATTACK, anim(BITE_STARTING, false), 0));
    assert_eq!(*group_flags(&mut w), BITING_HARRY);

    let mut w = walking(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 1200];
    w.chars.list[0].cr_mut().target_z = 1200;
    *group_flags(&mut w) = BITING_HARRY;
    w.chars.list[0].cr_mut().speed = 8192;
    w.chars.list[0].move_speed = 4096;
    walk(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!(c.control_state, WALK);
    assert_eq!(c.move_speed, 4096 + ((136 * q12(1.5)) >> 12), "easing to its speed at this angle");
}

/// Frozen, Harry is not bitten; nor dead, nor off to a side.
#[test]
fn it_does_not_bite_when() {
    let try_it = |setup: &dyn Fn(&mut World)| {
        let mut w = walking(&[[0, 0, 0]]);
        w.harry.position = [0, 0, 1200];
        w.chars.list[0].cr_mut().target_z = 1200;
        setup(&mut w);
        walk(&mut w, 0);
        assert_ne!(w.chars.list[0].control_state, ATTACK);
    };
    try_it(&|w| w.harry.frozen = true);
    try_it(&|w| w.harry.health = 0);
    try_it(&|w| w.chars.list[0].rotation[1] = 300);
}

/// With Harry behind it (over 90 degrees) it slows to a stop (4 a second); it turns to him seven frames in 8.
#[test]
fn harry_behind_it() {
    let mut w = walking(&[[0, 0, 0]]);
    w.harry.position = [0, 0, -2048];
    w.chars.list[0].move_speed = 4096;
    w.chars.list[0].cr_mut().target_z = -2048;
    w.random.seed = seed_where(|n| n % 8 != 0);
    walk(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.move_speed, c.rotation[1]), (4096 - 544, 68), "half a turn a second this frame");
}

/// Away from its target it speeds up, its walk timer runs; one frame in 8 after half a second it heads for its target
/// along a clear heading, the timer starting over and turning to that heading.
#[test]
fn scuttling_on() {
    let mut w = walking(&[[0, 0, 0]]);
    w.chars.list[0].cr_mut().target_z = 20 * 4096;
    w.chars.list[0].cr_mut().speed = 4096;
    w.chars.list[0].cr_mut().walk_time = 2048;
    w.random.seed = seed_where(|n| n % 8 == 0);
    walk(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!(c.move_speed, (136 * q12(1.5)) >> 12);
    assert_eq!(c.cr().walk_time, 0, "a clear heading found");
    assert!(c.cr().goal != 0 || c.rotation[1] == 0);
    // No draw allows it: the timer runs on.
    let mut w = walking(&[[0, 0, 0]]);
    w.chars.list[0].cr_mut().target_z = 20 * 4096;
    w.chars.list[0].cr_mut().walk_time = 2048;
    w.random.seed = seed_where(|n| n % 8 != 0);
    walk(&mut w, 0);
    assert_eq!(w.chars.list[0].cr().walk_time, 2048 + 136);
}

// ---- Biting --------------------------------------------------------------------------------------------------------------

fn biting_at(keyframe: i32, status: i32) -> World {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 2048];
    let c = &mut w.chars.list[0];
    c.control_state = ATTACK;
    c.anim.status = status as u8;
    c.anim.time = keyframe << 12;
    c.cr_mut().attack_height = -655;
    *group_flags(&mut w) = BITING_HARRY;
    w
}

/// Starting the bite beyond 0.4 metres it eases to half its speed (6 a second); it turns at once when nearly facing him,
/// and its attack is under way.
#[test]
fn starting_the_bite() {
    let mut w = biting_at(0, anim(BITE_STARTING, false));
    w.chars.list[0].cr_mut().speed = 4096;
    w.chars.list[0].move_speed = 4096;
    with(&mut w, |w, s| attack(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.move_speed, c.rotation[1], c.attack.phase), (4096 - ((136 * q12(6.0)) >> 12), 0, combat::STARTED));
    // Within 0.4 metres it stops harder (16 a second).
    let mut w = biting_at(0, anim(BITE, false));
    w.harry.position = [0, 0, 1000];
    w.chars.list[0].move_speed = 3000;
    with(&mut w, |w, s| attack(w, s, 0));
    assert_eq!(w.chars.list[0].move_speed, 3000 - ((136 * q12(16.0)) >> 12));
}

/// The bite at keyframes 9 and 10: its attack (kind 53) from its box's middle along its facing, aimed at Harry's feet; the
/// first bite's mark; every Creeper within 16 metres alerted (the Creeper that bites too, this frame), no other kind.
#[test]
fn the_bite() {
    let mut w = biting_at(9, anim(BITE, true));
    w.chars.list.push(Character { kind: CREEPER, used: true, position: [0, 0, 15 * 4096], ..Character::default() });
    w.chars.list.push(Character { kind: CREEPER, used: true, position: [0, 0, 17 * 4096], ..Character::default() });
    w.chars.list.push(Character { kind: 7, used: true, position: [0, 0, 4096], ..Character::default() });
    w.harry.shape.bottom = 100;
    w.chars.list[0].shape.bottom = 20;
    with(&mut w, |w, s| attack(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.attack.kind as i32, c.attack.heading, c.attack.position), (BITE_ATTACK, 0, [0, -655, 0]));
    assert_eq!(c.attack.tilt, maths::atan2(1638, 80) as i16);
    assert!(c.cr().has(HAS_ATTACKED));
    assert!(c.cr().has(ALERTED), "lowered only by its own control");
    assert!(w.chars.list[1].cr().has(ALERTED));
    assert!(!w.chars.list[2].cr().has(ALERTED));
    assert!(matches!(w.chars.list[3].kind_state, KindState::None), "another kind left alone");
}

/// Past the bite, back to scuttling (13), it lets another bite, heads away along a clear line (or none: a full turn), its
/// attack over.
#[test]
fn after_the_bite() {
    let mut w = biting_at(120, anim(WALKING, false));
    w.chars.list[0].attack.phase = combat::STARTED;
    with(&mut w, |w, s| attack(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.cr().walk_time, c.attack.phase), (WALK, 0, combat::NO_ATTACK));
    assert_eq!(*group_flags(&mut w), 0);
}

// ---- Stunned and dying ---------------------------------------------------------------------------------------------------

/// On its back it turns (a twelfth of a turn a second) to face away from the way it was heading and slides backward: its
/// animation's speed over 9 in keyframes 50 to 59, else a tenth of it over 4.
#[test]
fn stunned_on_its_back() {
    for (keyframe, distance) in [(52, ((135_168 * 136) >> 12) / 9), (61, (((135_168 * 136) >> 12) * 409) / 16384)] {
        let mut w = world_with(&[[0, 0, 0]]);
        let c = &mut w.chars.list[0];
        (c.control_state, c.anim.status, c.anim.time) = (STUN, anim(STUN_LOOP, true) as u8, keyframe << 12);
        stun(&mut w, 0);
        let data = w.data.clone();
        let c = &w.chars.list[0];
        assert_eq!(c.rotation[1], 11, "341 a second");
        let back = 11 + 2048;
        assert_eq!(
            (c.cr().step_x as i32, c.cr().step_z as i32),
            ((distance * maths::sin(&data, back)) >> 12, (distance * maths::cos(&data, back)) >> 12),
            "keyframe {keyframe}"
        );
    }
}

/// Once it plays a death or the running stun's end it is dying.
#[test]
fn stunned_into_dying() {
    for playing in [DEATH_START, RUN_STUN_GOING, DEATH_END, RUN_STUN_END] {
        let mut w = world_with(&[[0, 0, 0]]);
        let c = &mut w.chars.list[0];
        (c.control_state, c.anim.status) = (STUN, anim(playing, true) as u8);
        stun(&mut w, 0);
        assert_eq!(w.chars.list[0].control_state, DAMAGE, "animation {playing}");
    }
}

/// Dying: no longer on the floor; dead and not Harry's target it is laid to rest (health -1, no collision); his target
/// stays; still and on the ground, once, its kill counted (the save's bit for its spawn point) and its blood spilt.
#[test]
fn dying() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.save.map = 0;
    w.save.enemy_states = vec![u32::MAX];
    w.chars.list[0].spawn_point = 4;
    let c = &mut w.chars.list[0];
    (c.control_state, c.health, c.flags) = (DAMAGE, 0, ON_FLOOR);
    damage(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.shape.state, c.flags & ON_FLOOR), (-1, STATE_IGNORE, 0));
    assert!(c.cr().has(BLED));
    assert_eq!(w.save.enemy_states[0], !(1u32 << 4));
    w.save.enemy_states[0] = u32::MAX;
    damage(&mut w, 0);
    assert_eq!(w.save.enemy_states[0], u32::MAX, "once");

    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.target = Some(w.chars.list[0].id);
    w.chars.list[0].health = 0;
    w.chars.list[0].move_speed = 5;
    damage(&mut w, 0);
    assert_eq!((w.chars.list[0].health, w.chars.list[0].shape.state), (0, STATE_2));
    assert!(!w.chars.list[0].cr().has(BLED), "still moving");
}

// ---- Its move ------------------------------------------------------------------------------------------------------------

/// A quarter of gravity; knocked, it slows and keeps its heading, else its heading is its facing; its own step taken and
/// cleared; falling while its fall speed is not 0; its facing kept within a turn.
#[test]
fn its_move() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.clock.gravity = 400;
    let c = &mut w.chars.list[0];
    (c.heading, c.rotation[1]) = (5, 4096 + 7);
    (c.cr_mut().step_x, c.cr_mut().step_z) = (9, 8);
    let z = c.position[2];
    move_step(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.heading, c.rotation[1], c.cr().step_x, c.cr().step_z), (4096 + 7, 7, 0, 0));
    assert_ne!((c.position[0], c.position[2]), (0, z));

    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.heading, c.rotation[1], c.move_speed) = (5, 77, 1000);
    c.cr_mut().raise(KNOCKED);
    move_step(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.heading, c.move_speed), (5, 1000 - 544));
}

// ---- Its shape -----------------------------------------------------------------------------------------------------------

/// The shape set per status, by the anim status.
fn shape_at(status: i32, keyframe: i32, alpha: i32, from_status: i16) -> (World, [i16; 5]) {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time, c.anim.alpha) = (status as u8, (keyframe << 12) + if status & 1 != 0 { alpha } else { 0 }, alpha as i16);
    c.cr_mut().from_status = from_status;
    update_shape(&mut w, 0);
    let shape = shape_of(&w.chars.list[0]);
    (w, shape)
}

/// Blends, stills and rows: the bite back to the scuttle reads on past its table (row 4: the bite's) at its last keyframe;
/// the bite's still its attack's height; deaths and starts by the status it was in; the stun's keyframes 9-12 share rows,
/// and row 10 is the table after it; the run start reads on likewise; the scuttle by what it blended from.
#[test]
fn shapes_by_status() {
    let bite_to_walk = |r: i16| r * 10;
    assert_eq!(shape_at(2, 0, 2048, 0).1, blended(1000, bite_to_walk(0), 2048));
    let (w, shape) = shape_at(3, 1, 1024, 0);
    assert_eq!(shape, blended(bite_to_walk(1), bite_to_walk(2), 1024));
    assert_eq!(w.chars.list[0].cr().from_status as i32, anim(BITE_TO_WALK, true));
    assert_eq!(shape_at(3, 3, 512, 0).1, blended(bite_to_walk(3), 1000, 512), "past its table");
    assert_eq!(shape_at(4, 0, 1024, 0).1, blended(11_000, 1000, 1024));
    let (w, shape) = shape_at(5, 9, 0, 0);
    assert_eq!((shape, w.chars.list[0].cr().attack_height), (row(1000), -655));

    assert_eq!(shape_at(6, 0, 512, anim(STUN_ONCE, true) as i16).1, blended(5000, 2000, 512));
    assert_eq!(shape_at(6, 0, 512, 0).1, blended(8000, 2000, 512));
    assert_eq!(shape_at(28, 0, 0, 0).1, row(2000));
    assert_eq!(shape_at(8, 0, 512, anim(RUN_STUN_START, true) as i16).1, blended(7000, 3000, 512));
    assert_eq!(shape_at(8, 0, 512, 0).1, blended(9000, 3000, 512));
    assert_eq!(shape_at(31, 0, 0, 0).1, row(3000));

    assert_eq!(shape_at(14, 0, 0, 0).1, row(4000));
    assert_eq!(shape_at(15, 53, 2048, 0).1, blended(4030, 4040, 2048));
    assert_eq!(shape_at(15, 59, 2048, 0).1, blended(4090, 4090, 2048), "keyframe 9 holds");
    assert_eq!(shape_at(33, 61, 2048, 0).1, blended(4090, 4090, 2048));
    assert_eq!(shape_at(33, 62, 2048, 0).1, blended(4090, 5000, 2048), "keyframe 12 into the table after it");
    assert_eq!(shape_at(16, 0, 0, 0).1, row(6000));
    assert_eq!(shape_at(17, 66, 1024, 0).1, blended(6020, 6030, 1024));
    assert_eq!(shape_at(35, 69, 1024, 0).1, blended(6050, 7000, 1024), "reads on likewise");

    assert_eq!(shape_at(18, 0, 256, 0).1, blended(5000, 8000, 256));
    assert_eq!(shape_at(19, 0, 0, 0).1, row(8000));
    assert_eq!(shape_at(20, 0, 256, 0).1, blended(7000, 9000, 256));
    assert_eq!(shape_at(21, 0, 0, 0).1, row(9000));
    assert_eq!(shape_at(22, 0, 256, 0).1, blended(12_000, 10_000, 256));
    let (w, shape) = shape_at(23, 0, 0, 0);
    assert_eq!((shape, w.chars.list[0].cr().from_status as i32), (row(10_000), anim(WAITING, true)));
    assert_eq!(shape_at(24, 0, 256, 0).1, blended(12_000, 11_000, 256));
    assert_eq!(shape_at(25, 0, 0, 0).1, row(11_000));
    assert_eq!(shape_at(26, 0, 256, anim(WAITING, true) as i16).1, blended(10_000, 12_000, 256));
    assert_eq!(shape_at(26, 0, 256, anim(BITE_TO_WALK, true) as i16).1, blended(0, 12_000, 256));
    assert_eq!(shape_at(26, 0, 256, 0).1, row(12_000));
    assert_eq!(shape_at(27, 0, 0, 0).1, row(12_000));
}

/// Its shape's offsets turn with its facing.
#[test]
fn offsets_turn_with_it() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.anim.status = 27;
    c.rotation[1] = 1024;
    update_shape(&mut w, 0);
    let (x, z) = (12_006, 12_007);
    let s = &w.chars.list[0].shape;
    assert_eq!((s.box_x as i32, s.box_z as i32), (z, -x));
}

/// A row past a table's end (or before its start) is its neighbour's in the file's order; past them all stops, named.
#[test]
fn rows_read_on_into_the_next_table() {
    let t = tables();
    assert_eq!(keyframe_at(&t, "stun", 10).top, 5000);
    assert_eq!(keyframe_at(&t, "stun", 11).top, 6000);
    assert_eq!(keyframe_at(&t, "biting", -1).top, 30);
    assert_eq!(keyframe_at(&t, "walking", 0).top, 12_000);
    let past = std::panic::catch_unwind(|| keyframe_at(&tables(), "walking", 1).top);
    assert!(past.is_err());
}
