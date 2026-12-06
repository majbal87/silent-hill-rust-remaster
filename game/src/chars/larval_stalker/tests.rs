// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Larval Stalker's tests, each with values taken from the translation (actor/enemy/larval_stalker.rs), counting
//! frames.

use std::path::Path;

use super::*;
use crate::anim::Playback;
use crate::chars::load_map_anims;
use crate::chars::testing::{data as chars_data, with_services, world as chars_world};
use crate::maths::Random;
use crate::records::maps::{CharacterAnim, KindShapes, KindTables, ShapeKeyframe};
use crate::records::tables3d::AttackKind;

const PLACE: &str = "map1_s00";

/// Its anim table, made up where the tests need it: the stagger back's and forward's play (11: 41 to 85, 13: 86 to 120, at
/// 16 and 10 keyframes a second), the fall's (15: 121-142, 17: 143-153) and the run (25); every other entry once on
/// keyframe 0.
fn larva_table() -> Vec<CharacterAnim> {
    let once = |status, link_status, duration, start_keyframe, end_keyframe| CharacterAnim {
        playback: CharacterAnim::ONCE,
        status,
        link_status,
        variable: false,
        duration,
        start_keyframe,
        end_keyframe,
    };
    (0..38u8)
        .map(|i| match i {
            11 => once(11, 20, 65_536, 41, 85),
            13 => once(13, 20, 40_960, 86, 120),
            15 => once(15, 4, 40_960, 121, 142),
            17 => once(17, 18, 40_960, 143, 153),
            25 => once(25, 25, 0, 185, 200),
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
        ("lying_back", 1),
        ("back_end", 1),
        ("dead_front", 1),
        ("stagger_back", 36),
        ("stagger_front", 25),
        ("fall_back", 15),
        ("fall_back_end", 1),
        ("fall_front", 7),
        ("fall_front_end", 1),
        ("lying_front", 1),
        ("standing", 1),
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

/// A world on a place holding Larval Stalkers, in play; one (spawn point 0) at `at`, loitering, facing +z, standing; Harry
/// 30 metres off, alive; no light flags.
fn world_at(at: [i32; 3]) -> World {
    let mut d = chars_data();
    let m = &mut d.maps.maps[0];
    m.name = PLACE.into();
    m.anim_characters = vec![CHARACTER.into()];
    m.anim_tables = vec![larva_table()];
    m.kind_tables = vec![tables()];
    d.tables3d.attack_kinds = vec![AttackKind::default(); 70];
    d.tables3d.attack_kinds[52].damage = 12;
    let mut w = chars_world(d);
    w.map.name = PLACE.into();
    load_map_anims(&mut w);
    let mut c = Character { id: 0, kind: 3, used: true, position: at, health: 300 << 12, ..Character::default() };
    c.control_state = LOITER;
    c.anim.status = anim(IDLE, true) as u8;
    c.anim.time = 162 << 12;
    c.anim.keyframe = 162;
    w.chars.list = vec![c];
    w.harry.position = [0, 0, 30 * 4096];
    w.harry.health = 100 << 12;
    w.harry.attack_received = -1;
    w.harry.attacker = -1;
    w.harry.holders = [-1; 4];
    w.harry.shape.radius = 400;
    w
}

/// A seed whose first 15-bit number `first` accepts.
fn seed_where(first: impl Fn(i32) -> bool) -> u32 {
    (0..200_000u32).find(|&seed| first(Random { seed }.next_15_bits())).expect("a seed")
}

/// A seed whose successive 15-bit numbers are each accepted by the `each` in order.
fn seed_for(each: &[&dyn Fn(i32) -> bool]) -> u32 {
    (0..2_000_000u32)
        .find(|&seed| {
            let mut r = Random { seed };
            each.iter().all(|f| f(r.next_15_bits()))
        })
        .expect("a seed")
}

/// Runs `f` with services.
fn with<R>(w: &mut World, f: impl FnOnce(&mut World, &mut Services<'_>) -> R) -> R {
    with_services(Path::new("/nonexistent"), |s| f(w, s))
}

/// Puts it in control state `state`, playing `status` at `keyframe`.
fn set(w: &mut World, state: u8, status: i32, keyframe: i32) {
    let c = &mut w.chars.list[0];
    c.control_state = state;
    c.anim.status = status as u8;
    c.anim.time = keyframe << 12;
    c.anim.keyframe = keyframe as i16;
}

// ---- Set up and its frame ------------------------------------------------------------------------------------------------

/// New: loitering, standing (from keyframe 162), 300 health, still, no collision yet, its values cleared but its grab's
/// height, Harry's place its target.
#[test]
fn set_up_new() {
    let mut w = world_at([4096, 0, 8192]);
    w.harry.position = [11, 0, 22];
    let c = &mut w.chars.list[0];
    (c.control_state, c.state_step, c.move_speed, c.fall_speed, c.damage, c.rotation[1]) = (NONE, 7, 9, 9, 9, 300);
    c.larva_mut().attack_height = -5;
    c.larva_mut().boldness = 2;
    init(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.state_step, c.health, c.move_speed, c.fall_speed, c.damage), (LOITER, 0, 300 << 12, 0, 0, 0));
    assert_eq!((c.anim.status as i32, c.anim.time, c.anim.keyframe, c.shape.state, c.heading), (anim(IDLE, false), 162 << 12, 162, STATE_IGNORE, 300));
    let st = c.larva();
    assert_eq!((st.flags, st.boldness, st.attack_height, st.target_x, st.target_z), (0, 0, -5, 11, 22));
}

/// Its frame runs its values on (frames that take no time included: its control still runs); once it has run 3.5 seconds
/// it fades a quarter a second, and faded it goes.
#[test]
fn its_frame_and_fade() {
    let mut w = world_at([0, 0, 0]);
    with(&mut w, |w, s| update(w, s, 0));
    assert_eq!(w.chars.list[0].fade, 0);
    w.chars.list[0].larva_mut().run_time = q12(3.5) as u16;
    with(&mut w, |w, s| update(w, s, 0));
    assert_eq!(w.chars.list[0].fade, ((136 * 1024) >> 12) as i16);
    w.chars.list[0].fade = 4096;
    w.random.seed = seed_where(|n| n % 32 != 0);
    with(&mut w, |w, s| update(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.fade, c.control_state), (4096, VANISH));
    // Its shape at rest: the standing still's.
    assert_eq!(shape_of(c), row(10_000));
    let mut seen = vec![];
    named(&w.chars.list[0].larva(), &mut |name, _| seen.push(name.to_string()));
    assert!(seen.contains(&"larval_stalker.run_time".to_string()) && seen.len() == 14);
}

/// Faded, it is marked killed one time in four; always in the place that says so.
#[test]
fn faded_stays_dead() {
    let try_place = |place: &str, seed: u32, killed: bool| {
        let mut w = world_at([0, 0, 0]);
        let mut d = (*w.data).clone();
        d.maps.maps[0].name = place.into();
        w.data = std::sync::Arc::new(d);
        w.map.name = place.into();
        w.save.map = 0;
        w.save.enemy_states = vec![u32::MAX];
        w.chars.list[0].larva_mut().run_time = q12(3.5) as u16;
        w.chars.list[0].fade = 4096;
        w.random.seed = seed;
        with(&mut w, |w, s| update(w, s, 0));
        assert_eq!(w.save.enemy_states[0] != u32::MAX, killed, "{place} seed {seed}");
    };
    // The loiter's draws come first: its turning, its wander, none of them chosen; then the fade's.
    let misses: [&dyn Fn(i32) -> bool; 2] = [&|n| n % 32 != 0, &|n| n % 16 != 0];
    let then_hit: [&dyn Fn(i32) -> bool; 3] = [misses[0], misses[1], &|n| n % 4 == 0];
    let then_miss: [&dyn Fn(i32) -> bool; 3] = [misses[0], misses[1], &|n| n % 4 != 0];
    let hit = seed_for(&then_hit);
    let miss = seed_for(&then_miss);
    try_place("map1_s00", hit, true);
    try_place("map1_s00", miss, false);
    try_place("map6_s04", miss, true);
}

/// Its control: where Harry is kept within sight's double reach and its second; the frame's damage cleared; a frame's turn
/// wrapped; its attack cleared unless it plays the grab.
#[test]
fn control_keeps_track() {
    let mut w = world_at([0, 0, 0]);
    let c = &mut w.chars.list[0];
    (c.rotation[1], c.damage, c.push, c.attack.phase) = (4096 + 5, 9, [1, 2, 3], combat::STARTED);
    w.harry.position = [0, 0, q12(12.0)];
    with(&mut w, |w, s| control(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.rotation[1], c.damage, c.push, c.attack.phase), (5, 0, [0; 3], combat::NO_ATTACK));
    assert_eq!((c.larva().target_x, c.larva().target_z), (0, q12(12.0)));
    // Lit, 13 is within 2.5 * 2 + 8; beyond it the target stays.
    let mut w = world_at([0, 0, 0]);
    w.harry.position = [0, 0, q12(13.5)];
    with(&mut w, |w, s| control(w, s, 0));
    assert_eq!(w.chars.list[0].larva().target_z, 0);
    // In the dark: 0.5 * 2 + 1.5.
    let mut w = world_at([0, 0, 0]);
    w.environment.current.preset.flags = 1;
    w.harry.position = [0, 0, q12(3.0)];
    with(&mut w, |w, s| control(w, s, 0));
    assert_eq!(w.chars.list[0].larva().target_z, 0);
}

/// Fading out it stops, and one frame in 32 it is gone.
#[test]
fn vanishing() {
    let mut w = world_at([0, 0, 0]);
    set(&mut w, VANISH, anim(IDLE, true), 162);
    w.chars.list[0].move_speed = 9;
    w.random.seed = seed_where(|n| n % 32 == 0);
    with(&mut w, |w, s| control(w, s, 0));
    assert_eq!((w.chars.list[0].move_speed, w.chars.list[0].health), (0, -1));
}

// ---- Wandering and loitering ---------------------------------------------------------------------------------------------

/// Wandering it eases to 0.3 metres a second; one frame in 64 it stops to loiter; seeing Harry (ahead, near) it watches.
#[test]
fn wandering() {
    let mut w = world_at([0, 0, 0]);
    set(&mut w, WANDER, anim(WALK, true), 185);
    w.random.seed = seed_where(|n| n % 64 != 0);
    wander(&mut w, 0, q12(2.5), q12(8.0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.move_speed), (WANDER, (136 * q12(1.5)) >> 12));

    w.random.seed = seed_where(|n| n % 64 == 0);
    wander(&mut w, 0, q12(2.5), q12(8.0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32), (LOITER, anim(IDLE, false)));

    let mut w = world_at([0, 0, 0]);
    set(&mut w, WANDER, anim(WALK, true), 185);
    w.harry.position = [0, 0, q12(3.0)];
    w.random.seed = seed_where(|n| n % 64 != 0);
    wander(&mut w, 0, q12(2.5), q12(8.0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.larva().has(NOTICED)), (WATCH, anim(IDLE, false), true));
}

/// Standing, with no wall: one frame in 32 it turns on the spot by -90 to 90 degrees; one in 16 it wanders off. Turning, a
/// frame's 30-degree-a-second step comes off what is left; done, it stands.
#[test]
fn loitering() {
    let mut w = world_at([0, 0, 0]);
    let (a, angle) = (seed_where(|n| n % 32 == 0), |n: i32| n);
    w.random.seed = a;
    let mut r = w.random.clone();
    r.next_15_bits();
    let want = (angle(r.next_15_bits()) % 2048 - 1024) as i16;
    loiter(&mut w, 0, q12(2.5), q12(8.0));
    let c = &w.chars.list[0];
    assert_eq!((c.larva().heading, c.anim.status as i32), (want, anim(WALK, false)));

    let mut w = world_at([0, 0, 0]);
    w.random.seed = seed_for(&[&|n| n % 32 != 0, &|n| n % 16 == 0]);
    loiter(&mut w, 0, q12(2.5), q12(8.0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32), (WANDER, anim(WALK, false)));

    let mut w = world_at([0, 0, 0]);
    set(&mut w, LOITER, anim(WALK, true), 185);
    w.chars.list[0].larva_mut().heading = 20;
    loiter(&mut w, 0, q12(2.5), q12(8.0));
    let c = &w.chars.list[0];
    assert_eq!((c.rotation[1], c.larva().heading, c.anim.status as i32), (11, 9, anim(WALK, true)));
    let mut w = world_at([0, 0, 0]);
    set(&mut w, LOITER, anim(WALK, true), 185);
    w.chars.list[0].larva_mut().heading = 5;
    loiter(&mut w, 0, q12(2.5), q12(8.0));
    let c = &w.chars.list[0];
    assert_eq!((c.rotation[1], c.larva().heading, c.anim.status as i32), (11, 0, anim(IDLE, false)));
}

// ---- Harry, near ----------------------------------------------------------------------------------------------------------

/// Watching Harry: he far off, it goes back to loitering; standing it stops; after 5 seconds, unless one holds him, it
/// creeps toward him, bolder; when he rushes it, it flees.
#[test]
fn watching() {
    let mut w = world_at([0, 0, 0]);
    set(&mut w, WATCH, anim(WALK, true), 185);
    with(&mut w, |w, s| watch(w, s, 0, 17 * 4096, 0, 8 * 4096));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32), (LOITER, anim(IDLE, false)));

    let mut w = world_at([0, 0, 0]);
    set(&mut w, WATCH, anim(IDLE, true), 162);
    w.chars.list[0].larva_mut().timer = q12(5.0);
    with(&mut w, |w, s| watch(w, s, 0, 8192, 0, 8 * 4096));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.larva().timer, c.larva().boldness), (APPROACH, anim(WALK, false), 0, 1));

    let mut w = world_at([0, 0, 0]);
    set(&mut w, WATCH, anim(IDLE, true), 162);
    w.harry.position = [0, 0, 8192];
    w.harry.move_speed = q12(0.6);
    with(&mut w, |w, s| watch(w, s, 0, 8000, 0, 8 * 4096));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.larva().timer), (FLEE, anim(RUN, false), 0));

    // Walking, it slows and turns to him; 30 degrees a second.
    let mut w = world_at([0, 0, 0]);
    set(&mut w, WATCH, anim(WALK, true), 185);
    w.harry.position = [8192, 0, 0];
    w.chars.list[0].move_speed = 2000;
    with(&mut w, |w, s| watch(w, s, 0, 8192, 1024, 8 * 4096));
    let c = &w.chars.list[0];
    assert_eq!((c.move_speed, c.rotation[1]), (2000 - ((136 * q12(0.375)) >> 12), 11));
}

/// Creeping: near enough (3.5 metres less its boldness) having seen him it stops to watch; he rushes it, it flees; touching
/// and facing him it turns from him; far off it turns to a clear heading; else to him; one holds him, it watches.
#[test]
fn approaching() {
    let hold_off = |w: &mut World, s: u32| w.random.seed = s;
    let mut w = world_at([0, 0, 0]);
    set(&mut w, APPROACH, anim(WALK, true), 185);
    w.chars.list[0].larva_mut().raise(NOTICED);
    w.chars.list[0].larva_mut().raise(BLOCKED);
    with(&mut w, |w, s| approach(w, s, 0, q12(3.0), 0, q12(8.0)));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.larva().has(BLOCKED)), (WATCH, anim(IDLE, false), false));

    let mut w = world_at([0, 0, 0]);
    set(&mut w, APPROACH, anim(WALK, true), 185);
    w.harry.move_speed = q12(1.0);
    with(&mut w, |w, s| approach(w, s, 0, q12(1.0), 0, q12(8.0)));
    assert_eq!(w.chars.list[0].control_state, FLEE);

    // Touching and facing him (under 45 degrees), it turns from him seven frames in 8.
    let mut w = world_at([0, 0, 0]);
    set(&mut w, APPROACH, anim(WALK, true), 185);
    w.chars.list[0].shape.radius = 300;
    hold_off(&mut w, seed_where(|n| n % 8 != 0));
    with(&mut w, |w, s| approach(w, s, 0, 200, 100, q12(8.0)));
    assert_eq!(w.chars.list[0].rotation[1], -11);

    // Else it turns to him.
    let mut w = world_at([0, 0, 0]);
    set(&mut w, APPROACH, anim(WALK, true), 185);
    with(&mut w, |w, s| approach(w, s, 0, q12(3.0), 100, q12(8.0)));
    assert_eq!(w.chars.list[0].rotation[1], 11);

    // One holds him: it watches.
    let mut w = world_at([0, 0, 0]);
    set(&mut w, APPROACH, anim(WALK, true), 185);
    *group_flags(&mut w) = GROUP_HOLDING;
    with(&mut w, |w, s| approach(w, s, 0, q12(3.0), 100, q12(8.0)));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32), (WATCH, anim(IDLE, false)));
}

/// Fleeing: its run time grows by a random share of the frame (up to 3.5 seconds); a metre a second; a heading away is
/// chosen when the timer starts, every 0.8 seconds; one in 64 it trips at speed; unhurt for 5 seconds, one in 64 it
/// scatters.
#[test]
fn fleeing() {
    let mut w = world_at([0, 0, 0]);
    set(&mut w, FLEE, anim(RUN, true), 185);
    let mut r = w.random.clone();
    let share = r.next_15_bits() & 0xFFF;
    with(&mut w, |w, s| flee(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.larva().run_time as i32, c.move_speed), ((136 * share) >> 12, (136 * q12(1.5)) >> 12));
    assert_eq!(c.larva().timer, 136);

    let mut w = world_at([0, 0, 0]);
    set(&mut w, FLEE, anim(RUN, true), 185);
    w.chars.list[0].larva_mut().run_time = q12(3.5) as u16;
    with(&mut w, |w, s| flee(w, s, 0));
    assert_eq!(w.chars.list[0].larva().run_time as i32, q12(3.5));

    // Over 5 seconds unhurt, the scatter.
    let mut w = world_at([0, 0, 0]);
    set(&mut w, FLEE, anim(RUN, true), 185);
    w.chars.list[0].larva_mut().flee_timer = q12(5.0) as u32;
    w.chars.list[0].larva_mut().timer = 1;
    w.random.seed = seed_for(&[&|_| true, &|n| n % 64 == 0]);
    with(&mut w, |w, s| flee(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.larva().flee_timer, c.larva().timer, c.larva().heading), (SCATTER, 0, 0, 0));

    // At speed, one in 64 it trips.
    let mut w = world_at([0, 0, 0]);
    set(&mut w, FLEE, anim(RUN, true), 185);
    w.chars.list[0].move_speed = 4000;
    w.chars.list[0].larva_mut().timer = 1;
    w.chars.list[0].larva_mut().raise(HURT);
    w.random.seed = seed_for(&[&|_| true, &|n| n % 64 == 0]);
    with(&mut w, |w, s| flee(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32), (TRIP, anim(STUN_FRONT_TO_IDLE, false)));
}

/// Scattering: a metre a second; a heading away when the timer starts; far off, one in 32 it stops to watch.
#[test]
fn scattering() {
    let mut w = world_at([0, 0, 0]);
    set(&mut w, SCATTER, anim(RUN, true), 185);
    w.chars.list[0].larva_mut().timer = 1;
    w.random.seed = seed_where(|n| n % 32 == 0);
    with(&mut w, |w, s| scatter(w, s, 0, q12(5.0)));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.larva().timer, c.larva().heading), (WATCH, anim(IDLE, false), 0, 0));
    assert!(c.larva().has(NOTICED));
}

/// Tripped: its run time grows by half to a whole frame; it slows; slides forward in 86-92, stops in 95-105; idle again,
/// it flees on.
#[test]
fn tripping() {
    let mut w = world_at([0, 0, 0]);
    set(&mut w, TRIP, anim(STUN_FRONT_TO_IDLE, true), 90);
    let mut r = w.random.clone();
    let share = (r.next_15_bits() & 0x7FF) + 2048;
    trip(&mut w, 0);
    let data = w.data.clone();
    let c = &w.chars.list[0];
    assert_eq!(c.larva().run_time as i32, (136 * share) >> 12);
    let speed = (136 * 40_960) >> 12;
    let distance = speed * q12(0.15) / q12(6.0);
    assert_eq!(c.larva().step_z as i32, (distance * maths::cos(&data, 0)) >> 12);

    let mut w = world_at([0, 0, 0]);
    set(&mut w, TRIP, anim(STUN_FRONT_TO_IDLE, true), 100);
    w.chars.list[0].move_speed = 99;
    trip(&mut w, 0);
    assert_eq!(w.chars.list[0].move_speed, 0);

    let mut w = world_at([0, 0, 0]);
    set(&mut w, TRIP, anim(IDLE, true), 162);
    trip(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32), (FLEE, anim(RUN, false)));
}

/// Recovering: it slides forward in 86-92 and back in 41-49; moving at the stagger's end it plays the second version, back
/// to the first when it stops one frame in 8; standing, one in 8 it flees.
#[test]
fn recovering() {
    let mut w = world_at([0, 0, 0]);
    set(&mut w, RECOVER, anim(STUN_BACK_TO_IDLE, true), 45);
    recover(&mut w, 0);
    let data = w.data.clone();
    let c = &w.chars.list[0];
    let distance = ((136 * 65_536) >> 12) * q12(0.3) / q12(9.0);
    assert_eq!(c.larva().step_z as i32, (distance * maths::cos(&data, 2048)) >> 12);

    let mut w = world_at([0, 0, 0]);
    set(&mut w, RECOVER, anim(STUN_FRONT_TO_IDLE, true), 95);
    w.chars.list[0].move_speed = 5000;
    w.random.seed = seed_where(|n| n % 8 != 0);
    recover(&mut w, 0);
    assert_eq!(w.chars.list[0].anim.status as i32, anim(STUN_FRONT_TO_IDLE_ALT, true));
    let c = &mut w.chars.list[0];
    c.move_speed = 0;
    w.random.seed = seed_where(|n| n % 8 == 0);
    recover(&mut w, 0);
    assert_eq!(w.chars.list[0].anim.status as i32, anim(STUN_FRONT_TO_IDLE, true));

    let mut w = world_at([0, 0, 0]);
    set(&mut w, RECOVER, anim(STUN_BACK_TO_IDLE, true), 61);
    w.chars.list[0].move_speed = 5000;
    recover(&mut w, 0);
    assert_eq!(w.chars.list[0].anim.status as i32, anim(STUN_BACK_TO_IDLE_ALT, true));

    let mut w = world_at([0, 0, 0]);
    set(&mut w, RECOVER, anim(IDLE, true), 162);
    w.chars.list[0].larva_mut().raise(KNOCKED);
    w.random.seed = seed_where(|n| n % 8 == 0);
    recover(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.larva().has(KNOCKED)), (FLEE, anim(RUN, false), false));
}

// ---- Hits ----------------------------------------------------------------------------------------------------------------

/// A hit: squeak, hurt; the health taken; pushed by the hit plus its own move (over 2.4 seconds), along it; Harry's place
/// its target; over 100 health it staggers (from the front, on its back); its heading and timer start over.
#[test]
fn a_hit() {
    let mut w = world_at([0, 0, 0]);
    w.harry.position = [0, 0, 4096];
    let c = &mut w.chars.list[0];
    (c.damage, c.push, c.health) = (50 << 12, [4096, 0, 0], 300 << 12);
    c.larva_mut().heading = 9;
    c.larva_mut().timer = 9;
    with(&mut w, |w, s| take_damage(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.control_state, c.anim.status as i32), (250 << 12, RECOVER, anim(STUN_BACK_TO_IDLE, false)));
    assert_eq!((c.move_speed, c.heading), ((4096 << 12) / 9830, 1024));
    assert!(c.larva().has(HURT) && c.larva().has(KNOCKED));
    assert_eq!((c.larva().target_z, c.larva().heading, c.larva().timer), (4096, 0, 0));
}

/// Nothing for no damage, or the dead (the control clears the damage).
#[test]
fn no_hit_nothing() {
    let mut w = world_at([0, 0, 0]);
    with(&mut w, |w, s| take_damage(w, s, 0));
    assert_eq!((w.chars.list[0].larva().flags, w.chars.list[0].control_state), (0, LOITER));
}

/// At 100 health or less it falls: on its back from the front, on its front from behind, marked killed one time in 8.
#[test]
fn a_fall() {
    for (harry, control, status) in [([0, 0, 4096], DOWN_BACK, anim(STUN_BACK_START, false)), ([0, 0, -4096], DOWN_FRONT, anim(STUN_FRONT_START, false))] {
        let mut w = world_at([0, 0, 0]);
        w.harry.position = harry;
        w.save.map = 0;
        w.save.enemy_states = vec![u32::MAX];
        let c = &mut w.chars.list[0];
        (c.damage, c.health) = (50 << 12, 100 << 12);
        w.random.seed = seed_where(|n| n % 8 == 0);
        with(&mut w, |w, s| take_damage(w, s, 0));
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.anim.status as i32), (control, status));
        assert_eq!(w.save.enemy_states[0], !1u32);
    }
}

/// Down on the ground a hit plays the fall's next part (its target keyframe none).
#[test]
fn a_hit_on_the_ground() {
    for (control, lying, next) in [(DOWN_FRONT, STUN_FRONT_END, STUN_FRONT_CONT), (DOWN_BACK, STUN_BACK_END, STUN_BACK_RECOIL)] {
        let mut w = world_at([0, 0, 0]);
        set(&mut w, control, anim(lying, true), 10);
        (w.chars.list[0].damage, w.chars.list[0].health) = (9, 50 << 12);
        with(&mut w, |w, s| take_damage(w, s, 0));
        let c = &w.chars.list[0];
        assert_eq!((c.anim.status as i32, c.larva().to_keyframe, c.control_state), (anim(next, false), -1, control));
    }
}

/// A stagger picks up where its stagger has got to.
#[test]
fn staggers_by_keyframe() {
    let back = |k: i32| {
        let mut w = world_at([0, 0, 0]);
        set(&mut w, RECOVER, anim(STUN_BACK_TO_IDLE, true), k);
        w.chars.list[0].larva_mut().from_keyframe = 99;
        w.chars.list[0].larva_mut().to_keyframe = 99;
        stagger_back(&mut w.chars.list[0]);
        let c = &w.chars.list[0];
        (c.larva().from_keyframe, c.larva().to_keyframe, c.anim.time >> 12)
    };
    assert_eq!(back(50), (99, 99, 50), "under way: no change");
    assert_eq!(back(66), (10, 25, 66));
    assert_eq!(back(71), (6, 30, 70), "one back at 71");
    assert_eq!(back(73), (5, 32, 73));
    assert_eq!(back(77), (3, 36, 76), "one back at 77");
    assert_eq!(back(80), (0, 99, 80));

    let front = |k: i32| {
        let mut w = world_at([0, 0, 0]);
        set(&mut w, RECOVER, anim(STUN_FRONT_TO_IDLE, true), k);
        w.chars.list[0].larva_mut().from_keyframe = 99;
        w.chars.list[0].larva_mut().to_keyframe = 99;
        stagger_front(&mut w.chars.list[0]);
        let c = &w.chars.list[0];
        (c.larva().from_keyframe, c.larva().to_keyframe)
    };
    assert_eq!(front(90), (99, 99));
    assert_eq!(front(105), (7, 19));
    assert_eq!(front(118), (0, 32));
    assert_eq!(front(130), (0, 99));
}

/// The falls by keyframe: the blends' starts chosen likewise; keyframes 73-78 falling back go to the blend (the game's
/// slip wrote them to the animation's time, fixed).
#[test]
fn falls_by_keyframe() {
    let back = |k: i32, status: i32| {
        let mut w = world_at([0, 0, 0]);
        set(&mut w, RECOVER, status, k);
        w.chars.list[0].larva_mut().from_keyframe = 99;
        w.chars.list[0].larva_mut().to_keyframe = 99;
        fall_back(&mut w.chars.list[0]);
        let c = &w.chars.list[0];
        (c.anim.status as i32, c.larva().from_keyframe, c.larva().to_keyframe, c.anim.time >> 12)
    };
    let start = anim(STUN_BACK_START, false);
    assert_eq!(back(45, anim(STUN_BACK_TO_IDLE, true)), (start, 4, 4, 45));
    assert_eq!(back(60, anim(STUN_BACK_TO_IDLE, true)), (anim(STUN_BACK_END, false), 99, 19, 60));
    assert_eq!(back(71, anim(STUN_BACK_TO_IDLE, true)), (start, 6, 30, 70));
    assert_eq!(back(74, anim(STUN_BACK_TO_IDLE, true)), (start, 5, 33, 74));
    assert_eq!(back(76, anim(STUN_BACK_TO_IDLE, true)), (start, 3, 35, 76));
    assert_eq!(back(80, anim(STUN_BACK_TO_IDLE, true)), (start, 0, 99, 80));
    assert_eq!(back(80, anim(STUN_BACK_START, true)), (anim(STUN_BACK_START, true), 99, 99, 80), "falling already");

    let front = |k: i32, status: i32| {
        let mut w = world_at([0, 0, 0]);
        set(&mut w, RECOVER, status, k);
        w.chars.list[0].larva_mut().from_keyframe = 99;
        w.chars.list[0].larva_mut().to_keyframe = 99;
        fall_front(&mut w.chars.list[0]);
        let c = &w.chars.list[0];
        (c.anim.status as i32, c.larva().from_keyframe, c.larva().to_keyframe)
    };
    let start = anim(STUN_FRONT_START, false);
    assert_eq!(front(90, anim(STUN_FRONT_TO_IDLE, true)), (start, 4, 4));
    assert_eq!(front(100, anim(STUN_FRONT_TO_IDLE, true)), (anim(STUN_FRONT_END, false), 99, 14));
    assert_eq!(front(105, anim(STUN_FRONT_TO_IDLE, true)), (start, 7, 19));
    assert_eq!(front(130, anim(STUN_FRONT_TO_IDLE, true)), (start, 0, 99));
    assert_eq!(front(130, anim(STUN_FRONT_START, true)), (start, 99, 99), "falling already, the keyframe kept");
}

// ---- Down, dead, the grab --------------------------------------------------------------------------------------------------

/// Down on its front: out of health and lying it dies (marked killed); pushed it slows, then crawls on at 0.1.
#[test]
fn down_on_its_front() {
    let mut w = world_at([0, 0, 0]);
    set(&mut w, DOWN_FRONT, anim(STUN_FRONT_END, true), 154);
    w.save.map = 0;
    w.save.enemy_states = vec![u32::MAX];
    w.chars.list[0].health = 0;
    down_front(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32), (DEATH, anim(DEATH_FRONT_START, false)));
    assert_eq!(w.save.enemy_states[0], !1u32);

    let mut w = world_at([0, 0, 0]);
    set(&mut w, DOWN_FRONT, anim(STUN_FRONT_END, true), 154);
    w.chars.list[0].larva_mut().raise(KNOCKED);
    w.chars.list[0].move_speed = 100;
    down_front(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.move_speed, c.larva().has(KNOCKED)), (0, false));

    let mut w = world_at([0, 0, 0]);
    set(&mut w, DOWN_FRONT, anim(STUN_FRONT_END, true), 154);
    down_front(&mut w, 0);
    assert_eq!(w.chars.list[0].larva().timer, 136);
}

/// Down on its back: targeted after the others; out of health and lying it dies.
#[test]
fn down_on_its_back() {
    let mut w = world_at([0, 0, 0]);
    set(&mut w, DOWN_BACK, anim(STUN_BACK_START, true), 124);
    down_back(&mut w, 0);
    assert_eq!(w.chars.list[0].flags & TARGET_LAST, TARGET_LAST);

    let mut w = world_at([0, 0, 0]);
    set(&mut w, DOWN_BACK, anim(STUN_BACK_END, true), 12);
    w.save.map = 0;
    w.save.enemy_states = vec![u32::MAX];
    w.chars.list[0].health = 0;
    w.chars.list[0].flags = TARGET_LAST;
    down_back(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.flags & TARGET_LAST), (DEATH, anim(DEATH_BACK_START, false), 0));
    assert_eq!(w.save.enemy_states[0], !1u32);
}

/// Dead: unless Harry targets it, it is gone (health -1); still at the end of its death, its blood once.
#[test]
fn dead() {
    let mut w = world_at([0, 0, 0]);
    set(&mut w, DEATH, anim(DEATH_FRONT_END, true), 40);
    w.chars.list[0].flags = TARGET_LAST;
    die(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.flags), (300 << 12, 0));
    assert!(c.larva().has(BLED));

    let mut w = world_at([0, 0, 0]);
    set(&mut w, DEATH, anim(DEATH_BACK_CONT, true), 32);
    w.chars.list[0].health = 0;
    die(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.shape.state), (-1, STATE_IGNORE));
    assert!(c.larva().has(BLED));

    let mut w = world_at([0, 0, 0]);
    set(&mut w, DEATH, anim(DEATH_FRONT_START, true), 32);
    w.harry.target = Some(0);
    w.chars.list[0].health = 0;
    die(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.larva().has(BLED)), (0, false));
}

/// The grab, entered by hand: its attack from its middle 90 degrees down (it catches: holding, its timer at 0); holding, every
/// 1.8 seconds (one frame in 8) it hurts Harry by kind 52's damage at 85 to 116 hundredths; he breaks free, it lets go.
#[test]
fn the_grab_written_though_never_entered() {
    let mut w = world_at([0, 0, 0]);
    set(&mut w, GRAB, anim(GRAB_ATTACK, true), 5);
    w.chars.list[0].larva_mut().attack_height = -2416;
    w.harry.attack_received = 7;
    with(&mut w, |w, s| grab(w, s, 0, q12(1.0), 0));
    let c = &w.chars.list[0];
    assert_eq!((c.attack.kind as i32, c.attack.position, c.attack.tilt), (GRAB_HIT, [0, -2416, 0], DEG_90 as i16));
    assert!(c.larva().has(HOLDING));

    let mut w = world_at([0, 0, 0]);
    set(&mut w, GRAB, anim(GRAB_ATTACK, true), 5);
    w.chars.list[0].larva_mut().raise(HOLDING);
    w.chars.list[0].larva_mut().timer = q12(1.8);
    w.harry.attack_received = 7;
    w.random.seed = seed_where(|n| n % 8 == 0);
    let mut r = w.random.clone();
    r.next_15_bits();
    let share = (r.next_15_bits() & 0x1F) + 0x55;
    with(&mut w, |w, s| grab(w, s, 0, q12(1.0), 0));
    assert_eq!((w.harry.attack_received, w.harry.attacker, w.harry.damage), (52, 0, (12 << 12) * share / 100));
    assert_eq!((w.chars.list[0].larva().timer, w.chars.list[0].shape.state), (0, STATE_PLAYER));

    let mut w = world_at([0, 0, 0]);
    set(&mut w, GRAB, anim(GRAB_ATTACK, true), 5);
    w.chars.list[0].larva_mut().raise(HOLDING);
    *group_flags(&mut w) = GROUP_HOLDING;
    with(&mut w, |w, s| grab(w, s, 0, q12(1.0), 0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.larva().has(HOLDING), c.shape.state), (RECOVER, anim(STUN_BACK_TO_IDLE, false), false, STATE_NPC));
    assert_eq!(*group_flags(&mut w), 0);
}

// ---- Its move, animation and shape -----------------------------------------------------------------------------------------

/// Half gravity; moving but stopped dead by the map it turns to a clear heading (blocked); with no time in the frame it
/// did not move, so it is not stopped.
#[test]
fn its_move() {
    let mut w = world_at([0, 0, 0]);
    let c = &mut w.chars.list[0];
    (c.move_speed, c.rotation[1], c.heading) = (0, 9, 3);
    move_step(&mut w, 0);
    assert_eq!(w.chars.list[0].heading, 9);
    // No move this frame (its speed down to nothing): not blocked.
    assert!(!w.chars.list[0].larva().has(BLOCKED));

    let mut w = world_at([0, 0, 0]);
    w.clock.delta_time = 0;
    w.chars.list[0].move_speed = 4096;
    move_step(&mut w, 0);
    assert!(!w.chars.list[0].larva().has(BLOCKED), "a frame that takes no time");

    let mut w = world_at([0, 0, 0]);
    let c = &mut w.chars.list[0];
    c.larva_mut().raise(KNOCKED);
    (c.heading, c.rotation[1]) = (7, 9);
    move_step(&mut w, 0);
    assert_eq!(w.chars.list[0].heading, 7, "a hit's push keeps it");
}

/// The staggers' and falls' entries written in the shared table (from keyframe plus each one's first); the run at its
/// speed (32 keyframes a metre); fresh when the place's file is read again.
#[test]
fn entries_written_shared() {
    let mut w = world_at([0, 0, 0]);
    w.chars.list[0].larva_mut().from_keyframe = 5;
    let cases = [(10, 46, true), (11, 46, false), (14, 126, true), (15, 126, false), (12, 91, true), (13, 91, false), (16, 148, true), (17, 148, false)];
    for (status, keyframe, end) in cases {
        w.chars.list[0].anim.status = status;
        animate(&mut w, 0);
        let entry = w.chars.map_anims[0][status as usize];
        assert_eq!(if end { entry.end_keyframe } else { entry.start_keyframe }, keyframe as i16, "status {status}");
    }
    w.chars.list[0].anim.status = 25;
    w.chars.list[0].move_speed = 4096;
    animate(&mut w, 0);
    assert_eq!(w.chars.map_anims[0][25].duration, Duration::Constant(32 << 12));
    assert_eq!(w.chars.map_anims[0][25].playback, Playback::Once);
    load_map_anims(&mut w);
    assert_eq!(w.chars.map_anims[0][25].duration, Duration::Constant(0));
}

/// The shape set per status.
fn shape_at(status: i32, keyframe: i32, alpha: i32, from: i16, to: i16) -> (World, [i16; 5]) {
    let mut w = world_at([0, 0, 0]);
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time, c.anim.alpha) = (status as u8, (keyframe << 12) + if status & 1 != 0 { alpha } else { 0 }, alpha as i16);
    (c.larva_mut().from_keyframe, c.larva_mut().to_keyframe) = (from, to);
    update_shape(&mut w, 0);
    let shape = shape_of(&w.chars.list[0]);
    (w, shape)
}

/// Blends, stills and rows, the tables named as they lie in the file; rows past a table's end are its neighbours'.
#[test]
fn shapes_by_status() {
    // The first still's row 1 is the table after it.
    assert_eq!(shape_at(4, 0, 0, 0, -1).1, row(1000));
    assert_eq!(shape_at(4, 0, 2048, 0, -2).1, blended(6000, 1000, 2048));
    assert_eq!(shape_at(4, 0, 2048, 0, 12).1, blended(3110, 1000, 2048), "row 11 for keyframe 12");
    assert_eq!(shape_at(7, 26, 0, 0, 0).1, row(0));
    assert_eq!(shape_at(7, 35, 2048, 0, 0).1, row(1000));
    assert_eq!(shape_at(5, 0, 0, 0, 0).1, row(1000));
    assert_eq!(shape_at(36, 0, 0, 0, 0).1, row(1000));
    assert_eq!(shape_at(8, 0, 1024, 0, 0).1, blended(9000, 2000, 1024));
    assert_eq!(shape_at(26, 0, 0, 0, 0).1, row(2000));

    assert_eq!(shape_at(10, 0, 0, 0, 0).1, row(3000));
    assert_eq!(shape_at(10, 0, 1024, 3, 30).1, blended(3200, 3030, 1024));
    assert_eq!(shape_at(11, 45, 2048, 0, 0).1, blended(3040, 3050, 2048));
    assert_eq!(shape_at(11, 53, 2048, 0, 0).1, blended(3110, 3120, 2048), "keyframes 11-14 one row back");
    assert_eq!(shape_at(11, 60, 0, 0, 0).1, row(3140));
    assert_eq!(shape_at(31, 70, 0, 0, 0).1, row(3190));

    assert_eq!(shape_at(12, 0, 0, 0, 0).1, row(4000));
    assert_eq!(shape_at(12, 0, 1024, 3, 23).1, blended(4150, 4030, 1024));
    assert_eq!(shape_at(13, 90, 2048, 0, 0).1, blended(4040, 4050, 2048));
    assert_eq!(shape_at(13, 110, 2048, 0, 0).1, blended(4150, 4160, 2048));
    assert_eq!(shape_at(33, 119, 0, 0, 0).1, row(4240));

    assert_eq!(shape_at(14, 0, 0, 0, 0).1, row(5000));
    assert_eq!(shape_at(14, 0, 1024, 3, 4).1, blended(3040, 5030, 1024));
    let (w, shape) = shape_at(15, 125, 0, 0, 0);
    assert_eq!((shape, w.chars.list[0].larva().to_keyframe), (blended(5040, 5050, 0), -2));
    assert_eq!(shape_at(15, 140, 0, 0, 0).1, row(6000), "row 15: the table after it");

    assert_eq!(shape_at(16, 0, 0, 0, 0).1, row(7000));
    assert_eq!(shape_at(16, 0, 1024, 7, 4).1, blended(4040, 8000, 1024), "row 7: the table after it");
    assert_eq!(shape_at(16, 0, 1024, 9, 16).1, blended(4090, 10_000, 1024), "row 9 reads two tables on");
    assert_eq!(shape_at(17, 144, 2048, 0, 0).1, blended(7010, 7020, 2048));
    assert_eq!(shape_at(17, 152, 2048, 0, 0).1, row(8000));

    assert_eq!(shape_at(18, 0, 0, 0, -1).1, row(9000));
    assert_eq!(shape_at(18, 0, 2048, 0, -2).1, blended(8000, 9000, 2048));
    assert_eq!(shape_at(18, 0, 2048, 0, 20).1, blended(4130, 9000, 2048));
    assert_eq!(shape_at(19, 0, 0, 0, 0).1, row(9000));
    assert_eq!(shape_at(21, 0, 0, 0, 0).1, row(10_000));
    assert_eq!(shape_at(25, 0, 0, 0, 0).1, row(11_000));

    let (w, _) = shape_at(3, 0, 0, 0, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.shape.top, c.shape.bottom, c.shape.height, c.shape.eyes), (-2949, 0, -819, -2703));
    assert_eq!((c.shape.radius, c.shape.outer_radius, c.shape.box_z, c.larva().attack_height), (491, 450, 81, -2416));
}
