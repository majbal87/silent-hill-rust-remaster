// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Air Screamer's rules on a made-up café: the channels' speeds, the café's hits, its start and its cutscene wait,
//! the bite's one draw, and whole frames of the fight (it flies at Harry, then bites).

use std::path::Path;
use std::sync::Arc;

use super::cafe::{HIT_KILL, HIT_RECOIL, HIT_STUN, start, take_damage};
use crate::chars::enemy::{anim, q12};
use super::flight::{approach, brake};
use super::*;
use crate::maths;
use crate::chars::testing::{anim as test_anim, data, with_services, world};
use crate::chars::{KindModel, load_map_anims};
use crate::records::maps::{
    AnimSpeed, BonePoint, BonePoints, CharacterAnim, Map, PostureShape, ReachChoices, ScreamerMove, ScreamerReach,
    ScreamerSight, ScreamerSound,
};

/// The Air Screamer's kind.
const KIND: i32 = 2;

/// The café's tables as its file holds them (moves, sounds, sight, reaches, choices, shapes, scales: the converter's
/// values), every keyframe saying it flies (posture 2), and a body of three points on bones 0 and 1.
fn tables() -> AirScreamerTables {
    let moves = [
        (4096, 16384), (-3276, 16384), (0, 16384), (8192, 16384), (4096, 8192), (8192, 20480), (-6144, 20480),
        (0, 20480), (24576, 16384), (16384, 20480), (8192, 24576), (81920, 40140), (40960, 819), (40960, 819),
        (16384, 24576), (0, 16384), (-10240, 16384), (-10240, 16384), (16384, 24576), (16384, 12288), (1228, 2048),
        (16384, 28672), (0, 22528), (-14336, 22528), (-8192, 16384), (16384, 28672), (16384, 12288), (1228, 2048),
        (796, 4778), (1024, 6144), (910, 5461), (682, 4096), (0, 4096), (1137, 6826), (1365, 8192), (1251, 7509),
        (841, 4778), (932, 5461), (1024, 6144),
    ];
    let sounds = [(1313, 128), (1316, 128), (1376, 128), (1377, 196), (1378, 128), (1379, 128), (1380, 196), (1381, 128), (1382, 128), (1383, 128), (1316, 196)];
    let reach = |r: [(u16, u16); 3]| r.iter().map(|&(radius, ahead)| ScreamerReach { radius, ahead }).collect();
    let shapes = |s: [(i16, i16); 5]| s.iter().map(|&(bottom, radius)| PostureShape { bottom, radius }).collect();
    let point = |x, bone| BonePoint { x, y: 0, z: 0, bone };
    AirScreamerTables {
        moves: moves.iter().map(|&(target, rate)| ScreamerMove { target, rate }).collect(),
        keyframe_flags: vec![0x02; 64],
        sounds: sounds.iter().map(|&(sound, loudness)| ScreamerSound { sound, loudness }).collect(),
        sight: [(32768, 853), (40960, 682), (8192, 1024), (61440, 1024)].iter().map(|&(range, half_arc)| ScreamerSight { range, half_arc }).collect(),
        hearing_reach: reach([(12288, 0), (12288, 4096), (8192, 6144)]),
        drawing_reach: reach([(4096, 3072), (6144, 4096), (8192, 5120)]),
        drawing_choices: vec![ReachChoices { entries: vec![1, 2, 0, 0, 2, 2] }, ReachChoices { entries: vec![1, 2, 2, 1, 2, 0] }],
        bone_points: vec![
            BonePoints { points: vec![point(0, 1)] },
            BonePoints { points: vec![point(0, 1), point(16, 1)] },
            BonePoints { points: vec![point(0, 1), point(4, 1)] },
            BonePoints { points: vec![point(0, 0), point(-4, 0)] },
            BonePoints { points: vec![point(0, 0), point(8, 1), point(-8, 1)] },
        ],
        moving_shapes: shapes([(0, 0), (0, 1966), (-327, 2293), (-1228, 2621), (0, 1433)]),
        resting_shapes: shapes([(0, 0), (0, 2457), (-327, 2662), (-1228, 2867), (0, 1433)]),
        large_scale: [4608; 3],
        small_scale: [3584; 3],
        forward_moves: vec![9, 9, 9, 10, 8, 8, 8, 9, 8, 8, 8, 9, 8, 8, 8, 9, 9, 9, 10, 10, 9, 9, 10, 10, 8, 8, 9, 9, 8, 8, 9, 9, 9, 10, 10, 10, 9, 10, 10, 10, 9, 10, 10, 10, 8, 9, 9, 9],
    }
}

/// The rows of the table of forward moves: the band of the way ahead, then its row and column, turning with that move + 28.
#[test]
fn forward_moves_by_table() {
    let t = tables();
    let mut w = with_screamer("map2_s00", states::GLIDE);
    w.chars.list[0].air_mut().waypoint = [0, -2 * 4096, 40 * 4096];
    w.chars.list[0].air_mut().ground_height = 0;
    let c = &mut w.chars.list[0];
    (c.position, c.rotation[1]) = ([0, -2 * 4096, 0], 0);
    moves::fly_by_table(&mut w, &t, 0, 1, 1);
    let m = |row: usize| t.moves[row];
    assert_eq!(w.chars.air_screamers.channels[FORWARD].target, m(8).target, "row 1, column 1 of band 0");
    assert_eq!(w.chars.air_screamers.channels[TURN].rate, 0, "no turn on the way");
    moves::fly_by_table(&mut w, &t, 0, 2, 0);
    assert_eq!(w.chars.air_screamers.channels[FORWARD].target, m(8).target, "row 2, column 0 of band 0");
}

/// Every control state of the copies after the café, from each of its steps, runs without trouble and stays among the game's
/// states, a hundred frames on, with Harry about.
#[test]
fn every_state_runs_for_a_while() {
    for state in 3..=45 {
        for step in [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 64, 65, 66, 67] {
            let mut w = with_screamer("map2_s00", state);
            let c = &mut w.chars.list[0];
            c.state_step = step;
            c.spawn_point = 2;
            (c.anim.status, c.air_mut().ground_height) = (39, 0);
            w.harry.position = [2 * 4096, 0, 3 * 4096];
            w.harry.shape.radius = 1228;
            w.harry.shape.top = -6963;
            w.harry.shape.eyes = -4096;
            for _ in 0..100 {
                frame(&mut w);
                let c = &w.chars.list[0];
                assert!(c.control_state <= 45, "state {state} step {step} went to {}", c.control_state);
            }
        }
    }
}

/// The chance it goes for Harry: by what it intends, 0.2 more with its first choice, plus an eighth of how much more than 1 he
/// draws it.
#[test]
fn chance_of_going_at_harry() {
    let mut w = with_screamer("map2_s00", states::EYEING_ON_FOOT);
    w.harry.aim.time = 0;
    let c = &mut w.chars.list[0];
    (c.air_mut().intent, c.air_mut().choice) = (3, 0);
    let draw = senses::harry_draw(&w, 0);
    assert_eq!(ground::chance_of_going_at(&w, 0, 0), q12(1.0) + (draw - q12(1.0)) / 8);
    w.chars.list[0].air_mut().intent = 5;
    w.chars.list[0].air_mut().choice = 1;
    assert_eq!(ground::chance_of_going_at(&w, 0, 0), q12(0.2) + q12(0.1) * 4 + (draw - q12(1.0)) / 8);
}

/// Its large variant calls another of its kind at a thirds' count under 5 (two thirds for one dying), each draw made.
#[test]
fn a_large_one_calls_another() {
    let mut w = with_screamer("map2_s00", states::HOVER_AT_HARRY);
    w.chars.limit = 8;
    w.chars.list[0].kind = KIND;
    appear::call_another(&mut w, 0, 3, 4096);
    assert_eq!(w.chars.list.iter().filter(|c| c.kind == KIND).count(), 2, "a second one comes");
    let c = &w.chars.list[1];
    assert_eq!((c.state_step, c.position[0], c.spawn_point), (10, 20 * 4096, 3));
}

/// Walking at Harry: its target at his edge, within 0.6 and facing it and Harry free it bites; held by another, it waits.
#[test]
fn walks_at_harry_and_bites() {
    let mut w = with_screamer("map2_s00", states::WALK_AT_HARRY);
    let c = &mut w.chars.list[0];
    c.state_step = 1;
    c.position = [0, 8 * 4096, 0];
    c.anim.status = anim(anims::STAND_IDLE, true) as u8;
    w.harry.position = [0, 8 * 4096, 1228];
    w.harry.shape.radius = 614;
    w.harry.shape.height = 1000;
    w.harry.shape.top = -6963;
    on_foot::control(&mut w, &tables(), 0, states::WALK_AT_HARRY);
    assert_eq!(w.chars.list[0].control_state, states::STAND_BITE);
    let mut w = with_screamer("map2_s00", states::WALK_AT_HARRY);
    let c = &mut w.chars.list[0];
    c.state_step = 1;
    c.position = [0, 8 * 4096, 0];
    c.anim.status = anim(anims::STAND_IDLE, true) as u8;
    w.harry.position = [0, 8 * 4096, 1228];
    w.harry.shape.radius = 614;
    w.harry.shape.height = 1000;
    w.harry.shape.top = -6963;
    w.harry.holders[0] = 3;
    on_foot::control(&mut w, &tables(), 0, states::WALK_AT_HARRY);
    assert_eq!(w.chars.list[0].control_state, states::WAIT_BY_HARRY);
}

/// Its anim table: 56 entries, each a loop over its own two keyframes (entry 5, its hovering bite, once through, linking
/// to 39, its hover); the variable entries timed by its speed functions as the café's record names them.
fn anim_table() -> (Vec<CharacterAnim>, Vec<AnimSpeed>) {
    let table = (0..56u8)
        .map(|status| CharacterAnim {
            playback: if status == 5 { CharacterAnim::ONCE } else if status % 2 == 0 { CharacterAnim::BLEND_LINEAR } else { CharacterAnim::LOOP },
            status,
            link_status: if status == 5 { 39 } else { status | 1 },
            variable: matches!(status, 21 | 23 | 30 | 31 | 33 | 34 | 35 | 38 | 39 | 43 | 47 | 48 | 49 | 51 | 53 | 55),
            duration: 40_960,
            start_keyframe: status as i16,
            end_keyframe: status as i16 + 1,
        })
        .collect();
    let speeds = [(21, 2), (23, 2), (30, 1), (31, 1), (33, 2), (34, 1), (35, 2), (38, 1), (39, 2), (43, 2), (47, 1), (48, 1), (49, 1), (51, 2), (53, 2), (55, 2)]
        .iter()
        .map(|&(entry, speed)| AnimSpeed { character: "air_screamer".into(), entry, speed })
        .collect();
    (table, speeds)
}

/// A world on `place` with the Air Screamer's tables and model (the test animation) and one in place 0 at x 0, z 0, 2
/// metres up, in control state `state`, unlocked and shown, 380 health; Harry 5 metres along z; the café's save.
fn with_screamer(place: &str, state: u8) -> World {
    let mut d = data();
    d.tables3d.attack_kinds = vec![Default::default(); 70];
    let (table, speeds) = anim_table();
    d.maps.maps.push(Map {
        name: place.into(),
        anim_tables: vec![table],
        anim_characters: vec!["air_screamer".into()],
        anim_speeds: speeds,
        air_screamer: Some(tables()),
        ..Map::default()
    });
    let mut w = world(d);
    w.map.name = place.into();
    w.save.map = CAFE_MAP;
    load_map_anims(&mut w);
    let anim = Arc::new(test_anim());
    let mut m = KindModel::default();
    (m.kind, m.anim_file) = (KIND, Some(Arc::clone(&anim)));
    crate::anim::init_bones(&anim, &mut m.bones);
    w.chars.models.kinds.push(m);
    w.chars.list = vec![Character { kind: KIND, used: true, health: 380 << 12, ..Character::default() }];
    let c = &mut w.chars.list[0];
    c.anim.unlocked = true;
    c.anim.visible = true;
    c.control_state = state;
    c.position = [0, -2 * 4096, 0];
    w.harry.position = [0, 0, 5 * 4096];
    w.harry.holders = [-1; 4];
    w
}

fn frame(w: &mut World) {
    with_services(Path::new("/nonexistent"), |s| update(w, s, 0));
}

/// A speed eases toward its target by its rate over the frame and stops there; braking, no faster than lets it stop
/// within the distance (at least 1).
#[test]
fn channel_speeds() {
    // 136 is a frame at 30 a second: 4.0 a second comes to 136 a frame.
    assert_eq!(approach(136, 0, 16384, 8192), 544);
    assert_eq!(approach(136, 8000, 16384, 8192), 8192);
    assert_eq!(approach(136, 0, -16384, 8192), 544, "the rate taken toward the target");
    assert_eq!(approach(136, 100, 0, 8192), 100, "no rate, no change");
    // 2.0 needs 0.5 to stop at 4.0 a second; within 0.1 it may go no faster than √(0.1 x 8) = 0.894.
    let braked = brake(136, 3600, 16384, 8192, 409);
    assert!((3601..=3700).contains(&braked), "held to about 0.894, not 3600 + 544: {braked}");
    assert_eq!(brake(136, 3600, 16384, 8192, 8192), 4144, "far enough: no cut");
    assert_eq!(brake(136, 0, 16384, 8192, 0), 1, "at least 1");
}

/// The café's copy: a hit only recoils it while it has health (20 damage or more), stuns it once its health is gone,
/// kills it with more than 5 damage then; elsewhere it is stunned at 120 health or less.
#[test]
fn cafe_hits() {
    let mut w = with_screamer("map0_s01", states::CAFE_FLY_AT_HARRY);
    let c = &mut w.chars.list[0];
    (c.health, c.damage, c.attack_received) = (100 << 12, 30 << 12, -1);
    assert_eq!(take_damage(&mut w, 0, 4096), HIT_RECOIL);
    assert_eq!((w.chars.list[0].health, w.chars.list[0].damage), (70 << 12, 0));
    w.chars.list[0].damage = 10 << 12;
    assert_eq!(take_damage(&mut w, 0, 4096), 0, "under 20 damage, with health: nothing");
    (w.chars.list[0].health, w.chars.list[0].damage) = (2 << 12, 4 << 12);
    assert_eq!(take_damage(&mut w, 0, 4096), HIT_STUN, "its health gone by no more than 5: stunned");
    assert_eq!(w.chars.list[0].health, 0);
    let mut w = with_screamer("map0_s01", states::CAFE_FLY_AT_HARRY);
    (w.chars.list[0].health, w.chars.list[0].damage) = (4 << 12, 10 << 12);
    assert_eq!(take_damage(&mut w, 0, 4096), HIT_KILL, "10 damage past its health: killed");
    let mut w = with_screamer("map2_s00", 18);
    (w.chars.list[0].health, w.chars.list[0].damage) = (130 << 12, 11 << 12);
    assert_eq!(take_damage(&mut w, 0, 4096), HIT_KILL, "elsewhere weak at 120: killed past 5");
}

/// Its start in the café: any step but 13 waits for the cutscene, sound off; step 13 on the café's save comes in biting
/// (its hovering bite from its first keyframe), choice 1, intent 2; on another save it hovers about.
#[test]
fn cafe_start() {
    let mut w = with_screamer("map0_s01", states::START);
    start(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.state_step, c.air().flags, c.air().variant, c.air().choice, c.air().intent), (1, 0, MUTE, 4, 1, 3));
    let mut w = with_screamer("map0_s01", states::START);
    w.chars.list[0].state_step = 13;
    start(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status, c.anim.keyframe, c.anim.time), (46, 5, 5, 5 << 12));
    assert_eq!((c.air().variant, c.air().choice, c.air().intent, c.air().flags), (2, 1, 2, 0));
    let mut w = with_screamer("map0_s01", states::START);
    w.chars.list[0].state_step = 13;
    w.save.map = 2;
    start(&mut w, 0);
    assert_eq!((w.chars.list[0].control_state, w.chars.list[0].anim.status), (states::HOVER_ABOUT, 39));
}

/// The cutscene's wait: standing idle with its sound off until the script moves it on, gliding, then hovering with its
/// sound on; once it hovers it comes in biting. It has no posture (no shape, no move) all along.
#[test]
fn cutscene_wait() {
    let mut w = with_screamer("map0_s01", states::START);
    frame(&mut w);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.state_step, c.anim.status), (1, 1, 47));
    assert_ne!(c.air().flags & MUTE, 0);
    assert_eq!(c.shape.state, crate::physics::STATE_IGNORE, "no posture: it collides with nothing");
    next_cutscene_step(&mut w, 0);
    frame(&mut w);
    assert_eq!((w.chars.list[0].state_step, w.chars.list[0].anim.status), (3, 49));
    next_cutscene_step(&mut w, 0);
    frame(&mut w);
    assert_eq!((w.chars.list[0].state_step, w.chars.list[0].anim.status), (5, 31));
    assert_eq!(w.chars.list[0].air().flags & MUTE, 0, "its sound on from step 4");
    hover_now(&mut w, 0);
    frame(&mut w);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status), (states::CAFE_COME_IN, 5), "hovering, it starts again: coming in");
}

/// The café's bite: once it has struck and is back in its hover, one random draw picks gliding by or flying at Harry;
/// cut short (its bite hit Harry), no draw.
#[test]
fn bite_draws_once() {
    for (hits, draws) in [(0, 1), (-1, 0)] {
        let mut w = with_screamer("map0_s01", states::CAFE_BITE);
        let c = &mut w.chars.list[0];
        (c.state_step, c.anim.status, c.attack.hits) = (3, 5, hits);
        let mut back = w.random.clone();
        frame(&mut w);
        let c = &w.chars.list[0];
        if hits == 0 {
            assert_eq!((c.control_state, c.state_step), (states::CAFE_BITE, 3), "still biting: not back yet");
            w.chars.list[0].anim.status = 39;
            back = w.random.clone();
            frame(&mut w);
        }
        let after = w.random.clone();
        let mut counted = back.clone();
        let mut n = 0;
        while counted != after && n < 64 {
            counted.next();
            n += 1;
        }
        assert!(matches!(w.chars.list[0].control_state, states::CAFE_GLIDE_BY | states::CAFE_FLY_AT_HARRY));
        if hits == -1 {
            assert_eq!(w.chars.list[0].control_state, states::CAFE_GLIDE_BY, "cut short: it glides by");
        }
        assert!(n >= draws, "draws {n}");
    }
}

/// Whole frames of the fight: flying at Harry it turns and closes on him (its channels driving its speed), and within
/// reach in front of it, it bites.
#[test]
fn flies_at_harry_and_bites() {
    let mut w = with_screamer("map0_s01", states::CAFE_FLY_AT_HARRY);
    let c = &mut w.chars.list[0];
    (c.anim.status, c.air_mut().ground_height) = (39, 0);
    w.harry.shape.radius = 1228;
    w.harry.shape.top = -6963;
    w.harry.shape.eyes = -4096;
    let start = maths::distance_xz(w.chars.list[0].position, w.harry.position);
    let mut bit = false;
    for _ in 0..150 {
        frame(&mut w);
        if w.chars.list[0].control_state == states::CAFE_BITE {
            bit = true;
            break;
        }
    }
    let c = &w.chars.list[0];
    assert!(maths::distance_xz(c.position, w.harry.position) < start, "it closed on Harry");
    assert!(c.move_speed != 0 || bit, "its forward channel drove its speed");
    assert!(bit, "within reach it bites (state {}, at {:?})", c.control_state, c.position);
}

/// A character spawned during another's update into a new place at the list's end gets its update in the same frame,
/// as the game reads each place's kind as it reaches it (common.rs:598-601): the large one alone, its recoil over, calls
/// another (at 70%), and the newcomer's start runs that frame (its control state moves on from the start).
#[test]
fn one_called_during_the_update_starts_that_frame() {
    let mut called = None;
    for draws in 0..40 {
        let mut w = with_screamer("map2_s02", states::HOVER_RECOIL);
        w.chars.limit = 4;
        let c = &mut w.chars.list[0];
        (c.state_step, c.anim.status, c.spawn_point) = (2, 39, 0);
        c.air_mut().variant = LARGE;
        for _ in 0..draws {
            w.random.next();
        }
        with_services(Path::new("/nonexistent"), |s| crate::chars::update(&mut w, s));
        if w.chars.list.len() == 2 && w.chars.list[1].kind == KIND {
            called = Some(w);
            break;
        }
    }
    let w = called.expect("no draw let it call another");
    assert_ne!(w.chars.list[1].control_state, states::START, "the newcomer waited a frame for its start");
}

/// Its bite is checked by the plain check, as the game's Air Screamer alone does (air_screamer.rs:2475, :2494), not the
/// attack's start, which waits for play: outside play (a pause, a message, an event) the check still runs and marks it
/// checked, so a bite over stays over, in a frame that takes no time and in an event's frame that takes time.
#[test]
fn its_bite_is_checked_outside_play() {
    for (play_state, delta_time) in [(crate::PlayState::Paused, 0), (crate::PlayState::EventCall, 136)] {
        let mut w = with_screamer("map2_s00", states::STAND_BITE);
        let c = &mut w.chars.list[0];
        c.anim.status = anim(anims::STAND_BITE, true) as u8;
        c.attack.phase = crate::combat::OVER;
        w.states.play_state = play_state;
        w.clock.delta_time = delta_time;
        crate::combat::clear_attack_checked(&mut w.chars.list[0]);
        body::update_attack(&mut w, &tables(), 0);
        assert_ne!(w.chars.list[0].flags & crate::combat::ATTACK_CHECKED, 0, "not checked in {play_state:?}");
        crate::combat::check_attack_unless_checked(&mut w, 0);
        assert_eq!(w.chars.list[0].attack.phase, crate::combat::OVER, "the bite over in {play_state:?}");
    }
}
