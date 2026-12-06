// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The grey children's tests, each with values taken from the translation (actor/enemy/stalker.rs), counting frames.

use std::path::Path;

use super::*;
use crate::chars::testing::{cheryl_table, data as chars_data, with_services, world as chars_world};
use crate::chars::{Update, load_map_anims, run_update};
use crate::effects::blood::Slot;
use crate::records::maps::CharacterAnim;
use crate::records::tables3d::AttackKind;

/// The grey children's table in the test world.
const STALKER_TABLE: usize = 1;

/// The attack kinds as the player's program holds them for the claw (48), the grab (49) and the held grab (50); the
/// others empty.
pub(crate) fn attack_kinds() -> Vec<AttackKind> {
    let mut kinds = vec![AttackKind::default(); 70];
    kinds[48] = AttackKind {
        reach: 3686,
        near_reach: 2867,
        damage: 15,
        least_size: [819, 819, 0],
        shot_interval: 819,
        shots: 51,
        rays_per_shot: 3,
        hit_start: 12,
        hit_length: 3,
        hurt_kind: 1,
        hurt_sound: 2,
        sound_group: 2,
        ..AttackKind::default()
    };
    kinds[49] = AttackKind {
        reach: 2457,
        near_reach: 1228,
        least_size: [1638, 1638, 0],
        shot_interval: 1638,
        shots: 102,
        rays_per_shot: 6,
        hit_start: 11,
        hit_length: 5,
        hurt_kind: 5,
        hurt_sound: 5,
        ..AttackKind::default()
    };
    kinds[50] = AttackKind { damage: 12, hit_length: 99, hurt_kind: 4, sound_group: 2, ..AttackKind::default() };
    kinds
}

/// The grey children's anim table, made up where the tests need it: the lunge's blend (14, into keyframe 50) and play
/// (15, keyframes 50-65); the crawl's blend (60) and loop (61, keyframes 477-506); the grabs' blends (68, 70) and plays
/// (69, 71, keyframes 461-476); every other entry plays once on keyframe 0.
fn stalker_table() -> Vec<CharacterAnim> {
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
    (0..96u8)
        .map(|i| match i {
            14 => entry(blend, 14, 15, 40_960, -1, 50),
            15 => entry(once, 15, 60, 98_304, 50, 65),
            60 => entry(blend, 60, 61, 40_960, -1, 477),
            61 => entry(looped, 61, 255, 61_440, 477, 506),
            68 | 70 => entry(blend, i, i + 1, 40_960, -1, 461),
            69 | 71 => entry(once, i, 36, 61_440, 461, 476),
            _ => entry(once, i, i, 4096, 0, 0),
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

/// The 21 tables with their converted lengths, row `r` of table `t` (in this order) made from 1000 t + 10 r.
fn shapes() -> StalkerShapes {
    let t = |n: i16, rows: i16| (0..rows).map(|r| shape_row(1000 * n + 10 * r)).collect::<Vec<_>>();
    StalkerShapes {
        base: t(0, 1),
        from_353: t(1, 9),
        from_339: t(2, 7),
        from_346: t(3, 7),
        from_362: t(4, 16),
        from_378: t(5, 16),
        from_96: t(6, 11),
        from_394: t(7, 13),
        from_407: t(8, 11),
        pose_52: t(9, 1),
        pose_34: t(10, 1),
        pose_36: t(11, 1),
        from_427: t(12, 16),
        from_461: t(13, 16),
        from_50: t(14, 42),
        from_129: t(15, 29),
        from_158: t(16, 18),
        from_0: t(17, 15),
        from_4: t(18, 5),
        from_20: t(19, 14),
        from_477: t(20, 30),
    }
}

/// The shape a blend of rows `a` and `b` at `alpha` gives (top, eyes, radius, outer radius, box x).
fn blended(a: i16, b: i16, alpha: i32) -> [i16; 5] {
    let f = |a: i16, b: i16| ((a as i32 * (4096 - alpha) + b as i32 * alpha) >> 12) as i16;
    [f(a, b), f(a + 3, b + 3), f(a + 4, b + 4), f(a + 5, b + 5), f(a + 6, b + 6)]
}

fn shape_of(c: &Character) -> [i16; 5] {
    [c.shape.top, c.shape.eyes, c.shape.radius, c.shape.outer_radius, c.shape.box_x]
}

/// A world on map0_s00 with Cheryl's and the grey children's tables, their shapes and the attack kinds, in play, its
/// anim tables read; grey children of kind 7 at `places` (each crawling, facing +z, an NPC's collision), Harry 30
/// metres off, alive, with a box and an outer radius, colliding.
fn world_with(places: &[[i32; 3]]) -> World {
    let mut d = chars_data();
    d.maps.maps[0].anim_tables = vec![cheryl_table(), stalker_table()];
    d.maps.maps[0].anim_characters = vec!["cheryl".into(), "stalker".into()];
    d.maps.maps[0].stalker_shapes = Some(shapes());
    d.tables3d.attack_kinds = attack_kinds();
    let mut w = chars_world(d);
    load_map_anims(&mut w);
    w.chars.list = places
        .iter()
        .enumerate()
        .map(|(i, &position)| {
            let mut c = Character { id: i as i32, kind: STALKER_KIND, used: true, position, health: 1_433_600, ..Character::default() };
            c.control_state = PROWL;
            c.anim.status = anim(30, true) as u8;
            c.anim.time = 477 << 12;
            c.anim.keyframe = 477;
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

/// Its own values kept from frame to frame: set up once (alert prowl from its spawn's state step of 3, full health, its cry none, its target
/// where it was), two frames of its update keep them, its prowl's timer running on.
#[test]
fn values_kept_frame_to_frame() {
    let mut w = world_with(&[[4096, 0, 0]]);
    w.chars.list[0].control_state = NONE;
    w.chars.list[0].state_step = 3;
    with_services(Path::new("/nonexistent"), |s| update(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.health, c.st().sound, c.st().max_health), (PROWL, 1_433_600, -1, 1_433_600));
    assert_eq!((c.st().target_x, c.st().target_z), (4096, 0));
    assert!(c.st().has(ALERT));
    let first = *c.st();
    w.sound.requests.music_flags = 0;
    with_services(Path::new("/nonexistent"), |s| update(&mut w, s, 0));
    let c = w.chars.list[0].st();
    assert_eq!((c.sound, c.max_health, c.target_x, c.target_z, c.flags & ALERT), (first.sound, first.max_health, 4096, 0, ALERT));
    assert_eq!(c.timer, first.timer, "not hunting: its prowl's timer holds");
}

/// The difficulty picks its health at set-up: hard 600, easy and normal 350.
#[test]
fn health_by_difficulty() {
    for (difficulty, health) in [(-1, 1_433_600), (0, 1_433_600), (1, 2_457_600)] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.save.difficulty = difficulty;
        w.chars.list[0].control_state = NONE;
        with_services(Path::new("/nonexistent"), |s| update(&mut w, s, 0));
        assert_eq!(w.chars.list[0].health, health, "difficulty {difficulty}");
    }
}

/// A chase step (control state 2): crawling with Harry 4 metres ahead and a metre aside, it speeds up toward 0.5 m/s
/// (by 0.5 m/s a second: 68 this frame), turns once at 180 degrees a second (68) toward him and stops turning while he
/// is over two metres off; too far to lunge or grab, it chases on.
#[test]
fn a_chase_step() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [4096, 0, 4 * 4096];
    w.chars.stalkers.ahead = [4096, 4 * 4096];
    w.chars.list[0].control_state = STALK_FIRST;
    with_services(Path::new("/nonexistent"), |s| stalk_first(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.move_speed, c.rotation[1], c.control_state, c.st().timer), (68, 68, STALK_FIRST, 0));
    // Without a line to Harry it would have picked a heading; here the line is clear, so no heading was picked.
    assert_eq!(c.st().target_heading, 0);
}

/// Close and ahead, by the roll it grabs Harry (he faces it: more than 90 degrees from its heading, the grab 34),
/// holding and attacking, or lunges from the crawl's keyframe 480 (blended from row 3, to row 1), attacking and crying
/// out.
#[test]
fn chase_into_grab_or_lunge() {
    let mut grabbed = false;
    let mut lunged = false;
    for seed in 0..64u32 {
        let mut w = world_with(&[[0, 0, 0]]);
        w.random.seed = seed;
        w.harry.position = [0, 0, 3000];
        w.harry.rotation[1] = 2048;
        w.chars.stalkers.ahead = [0, 3000];
        w.chars.list[0].control_state = STALK_FIRST;
        w.chars.list[0].anim.time = 480 << 12;
        with_services(Path::new("/nonexistent"), |s| stalk_first(&mut w, s, 0));
        let c = &w.chars.list[0];
        match c.control_state {
            GRAB => {
                grabbed = true;
                assert_eq!((c.anim.status as i32, c.st().from_keyframe), (anim(34, false), 3));
                assert_eq!(w.chars.stalkers.group_flags, HOLDING | ATTACKING);
            }
            LUNGE => {
                lunged = true;
                assert_eq!((c.anim.status as i32, c.st().from_keyframe, c.st().to_keyframe), (anim(7, false), 3, 1));
                assert_eq!((w.chars.stalkers.group_flags, c.st().sound as i32), (ATTACKING, SFX_ATTACK));
            }
            _ => {}
        }
    }
    assert!(grabbed && lunged);
}

/// The grab reaching Harry: at its keyframes 472-476 its grab attack (49) goes from its middle along its heading,
/// level; Harry half a metre ahead is caught (his attack received 49, the attacker named); it holds him, no longer
/// attacks, queues its grab's cry, and its timer is a second.
#[test]
fn a_grab_reaching_harry() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 2048];
    let c = &mut w.chars.list[0];
    c.control_state = GRAB;
    c.anim.status = anim(35, true) as u8;
    c.anim.time = 473 << 12;
    w.chars.stalkers.group_flags = HOLDING | ATTACKING;
    with_services(Path::new("/nonexistent"), |s| grab(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((w.harry.attack_received, w.harry.attacker), (GRAB_ATTACK, 0));
    assert!(c.st().has(HOLDING_HARRY));
    assert_eq!((w.chars.stalkers.group_flags, c.st().sound as i32, c.st().timer), (HOLDING, SFX_GRAB, 4096));
    assert_eq!((c.attack.phase, c.attack.hits), (combat::OVER, -1), "a grab ends on its hit");
    // The grab's kind holds no damage and no push: Harry's damage and push stay, and no blood is spilled.
    assert_eq!((w.harry.damage, w.harry.hit_push), (0, [0; 3]));
    assert!(w.effects.slots.list.iter().all(|s| *s == Slot::Free));
}

/// The held grab's damage: holding Harry, past 1.5 seconds it adds attack kind 50's damage (12) at 85 to 116
/// hundredths, then waits a random under half a second.
#[test]
fn held_grab_damage() {
    for seed in [1u32, 77, 9001] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.random.seed = seed;
        w.harry.position = [0, 0, 1556];
        w.harry.attack_received = GRAB_ATTACK;
        let c = &mut w.chars.list[0];
        c.control_state = GRAB;
        c.anim.status = anim(35, true) as u8;
        c.st_mut().raise(HOLDING_HARRY);
        c.st_mut().timer = 6100;
        let mut r = w.random.clone();
        let share = r.next_15_bits() % 32 + 85;
        let wait = r.next_15_bits() % 2048;
        with_services(Path::new("/nonexistent"), |s| grab(&mut w, s, 0));
        assert!((85..=116).contains(&share));
        assert_eq!(w.harry.damage, (12 << 12) * share / 100, "seed {seed}");
        assert_eq!(w.chars.list[0].st().timer, wait);
    }
}

/// Harry breaking free (his attack received -1) while held: it lets go, falls back knocked down from the hold.
#[test]
fn harry_breaks_free() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 1556];
    let c = &mut w.chars.list[0];
    c.control_state = GRAB;
    c.anim.status = anim(8, true) as u8;
    c.st_mut().raise(HOLDING_HARRY);
    w.chars.stalkers.group_flags = HOLDING;
    with_services(Path::new("/nonexistent"), |s| grab(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.st().from_keyframe), (KNOCKED_DOWN, anim(10, false), anim(8, true) as i16));
    assert!(c.st().has(DOWN) && !c.st().has(HOLDING_HARRY));
    assert_eq!(w.chars.stalkers.group_flags, 0);
}

/// A hit's push read and cleared: its damage and push this frame (a metre along +x) knock it back (alert and hunting,
/// pushed: its speed the push over 1.5, its heading along the push); its damage and push cleared after.
#[test]
fn a_hits_push_read_and_cleared() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 4096];
    let c = &mut w.chars.list[0];
    c.damage = 10 << 12;
    c.push = [4096, 0, 0];
    c.st_mut().max_health = c.health;
    with_services(Path::new("/nonexistent"), |s| take_damage(&mut w, s, 0, Numbers::of(0)));
    let c = &w.chars.list[0];
    assert_eq!((c.damage, c.push), (0, [0; 3]));
    assert!(c.st().has(ALERT | HUNTING) && c.st().has(KNOCKED_BACK));
    assert_eq!((c.move_speed, c.heading), ((4096 << 12) / 6144, 1024));
    assert_eq!((c.health, c.st().max_health, c.st().recent_damage), (1_433_600 - (10 << 12), 1_433_600 - (10 << 10), 10 << 12));
    assert_eq!((c.st().sound as i32, c.st().sound_priority), (SFX_PAIN, 3));
}

/// The prediction measured once a frame for two grey children: the first sets music flag 16, the second finds it set;
/// cleared between frames as the main pass does. Before five frames are measured it is where Harry is; after, Harry
/// walking straight on at 0.1 metre a frame, his speed carried on half a second ahead.
#[test]
fn prediction_once_a_frame() {
    let mut w = world_with(&[[0, 0, 0], [8192, 0, 0]]);
    for c in &mut w.chars.list {
        c.control_state = POSE_11;
    }
    let numbers = Numbers::of(0);
    let start = [0, 0, 5 * 4096];
    for frame in 1..=6 {
        w.harry.position = [start[0], 0, start[2] + frame * 409];
        w.sound.requests.music_flags = 0;
        with_services(Path::new("/nonexistent"), |s| {
            control(&mut w, s, 0, numbers);
            assert_eq!(w.sound.requests.music_flags & PREDICTED, PREDICTED);
            control(&mut w, s, 1, numbers);
        });
        let p = w.chars.stalkers;
        assert_eq!(p.frames as i32, frame.min(5), "frame {frame}: measured once");
        if frame <= 5 {
            assert_eq!(p.ahead, [0, w.harry.position[2]]);
        }
    }
    let p = w.chars.stalkers;
    let moved = maths::sqrt(((409 >> 6) * (409 >> 6)) as u32) as i32;
    let speed = (moved << 18) / 136;
    assert_eq!(p.speeds, [speed; 5]);
    assert_eq!(p.headings, [0; 5]);
    assert_eq!(p.ahead, [0, w.harry.position[2] + ((speed * 4096) >> 14)]);
}

/// The pack fresh where the map's file is read; its group flags cleared with the characters.
#[test]
fn pack_fresh_and_cleared() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.stalkers = Pack { ahead: [1, 2], frames: 5, group_flags: HOLDING, ..Pack::default() };
    crate::chars::clear(&mut w);
    assert_eq!((w.chars.stalkers.group_flags, w.chars.stalkers.frames), (0, 5));
    load_map_anims(&mut w);
    assert_eq!(w.chars.stalkers, Pack::default());
}

/// Animate writes the lunge's entry 15 in the shared table 1: its start keyframe (to keyframe + 50) and its duration
/// by its keyframe (24 a second in 50-58, 32 in 59-65, else by its speed, at least 0.1 metre a second); a second grey
/// child reads what the first wrote; the map's file read again makes the table fresh.
#[test]
fn lunge_entry_written_shared() {
    let mut w = world_with(&[[0, 0, 0], [8192, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.anim.status = 15;
    c.st_mut().to_keyframe = 2;
    for (keyframe, duration) in [(52, 24 << 12), (60, 32 << 12), (70, (409 * 125_624) >> 12)] {
        w.chars.list[0].anim.time = keyframe << 12;
        animate(&mut w, 0);
        let entry = w.chars.map_anims[STALKER_TABLE][15];
        assert_eq!((entry.start_keyframe, entry.duration), (52, Duration::Constant(duration)), "keyframe {keyframe}");
    }
    // The second, playing the lunge too, reads its entry where the first wrote it.
    w.chars.list[1].anim.status = 15;
    w.chars.list[0].move_speed = 8192;
    animate(&mut w, 0);
    let seen = w.chars.map_anims[STALKER_TABLE][w.chars.list[1].anim.status as usize];
    assert_eq!(seen.duration, Duration::Constant((8192 * 125_624) >> 12));
    load_map_anims(&mut w);
    let fresh = w.chars.map_anims[STALKER_TABLE][15];
    assert_eq!((fresh.start_keyframe, fresh.duration), (50, Duration::Constant(98_304)));
}

/// The lunge's blend (status 14) from the crawl's row `from` to the lunge's row `to`, at its blend; while the lunge
/// plays (15) its rows by keyframe, its attack 0.7 metre up and its from keyframe 15; the crawl's loop (61) its rows by
/// keyframe, the last blending into the first.
#[test]
fn lunge_and_crawl_shapes() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.alpha) = (14, 1024);
    (c.st_mut().from_keyframe, c.st_mut().to_keyframe) = (3, 2);
    update_shape(&mut w, 0);
    assert_eq!(shape_of(&w.chars.list[0]), blended(20_030, 14_020, 1024));
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (15, (52 << 12) + 2048);
    update_shape(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!(shape_of(c), blended(14_020, 14_030, 2048));
    assert_eq!((c.st().attack_height, c.st().from_keyframe), (-2867, 15));
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (61, (490 << 12) + 1024);
    update_shape(&mut w, 0);
    assert_eq!(shape_of(&w.chars.list[0]), blended(20_130, 20_140, 1024));
    w.chars.list[0].anim.time = (506 << 12) + 1024;
    update_shape(&mut w, 0);
    assert_eq!(shape_of(&w.chars.list[0]), blended(20_290, 20_000, 1024));
}

/// The get-up's tables read past their own sizes: status 9 at keyframe 23 from from_20's rows 3 and 4; status
/// 10 with to 2 blending toward from_20's row 5, with to 1 set to row 5; status 77 at its last keyframe 361 at
/// from_353's row 8 (the next row past the table read as its last).
#[test]
fn rows_past_the_tables_sizes() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (9, (23 << 12) + 3072);
    update_shape(&mut w, 0);
    assert_eq!(shape_of(&w.chars.list[0]), blended(19_030, 19_040, 3072));
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.alpha) = (10, 2048);
    (c.st_mut().from_keyframe, c.st_mut().to_keyframe) = (4, 2);
    update_shape(&mut w, 0);
    assert_eq!(shape_of(&w.chars.list[0]), blended(15_040, 19_050, 2048));
    w.chars.list[0].st_mut().to_keyframe = 1;
    update_shape(&mut w, 0);
    assert_eq!(shape_of(&w.chars.list[0]), blended(19_050, 19_050, 0));
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (77, 361 << 12);
    update_shape(&mut w, 0);
    assert_eq!(shape_of(&w.chars.list[0]), blended(1080, 1080, 0));
}

/// Any other row outside its table stops, named.
#[test]
#[should_panic(expected = "status 9 reads row 15 of from_20, which has 14 rows")]
fn a_row_outside_stops() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.anim.status, c.anim.time) = (9, 35 << 12);
    update_shape(&mut w, 0);
}

/// Its shape's offsets turned by its heading: a quarter turn takes the box's x offset to -z.
#[test]
fn offsets_turned_by_heading() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.anim.status, c.rotation[1]) = (17, 1024);
    update_shape(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.shape.box_x, c.shape.box_z), (7, -6));
    assert_eq!((c.shape.cylinder_x, c.shape.cylinder_z), (9, -8));
}

/// The claw's attack across frames: the lunge playing, its claw's window (keyframes 62 to 65 of the lunge's 50 on)
/// started before it, checked through it and over at its end; Harry within the claw's reach is hit (every bit), his
/// damage the claw's by the share of the window each step covers, his blood spilled.
#[test]
fn claw_phase_and_hits_across_frames() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.effects.reset_to(32, 8);
    w.harry.position = [0, 0, 3267];
    w.chars.list[0].anim.status = 15;
    let attack_at = |w: &mut World, keyframe_time: i32| {
        w.chars.list[0].anim.time = keyframe_time;
        combat::start_attack(w, 0, STALKER_TABLE, 1, CLAW, [0, 0, 0], 0, 1024)
    };
    assert_eq!(attack_at(&mut w, 60 << 12), -1);
    let a = w.chars.list[0].attack.clone();
    assert_eq!((a.phase, a.hits, a.checked_until), (combat::STARTED, 0, 12 << 12));
    assert_eq!(attack_at(&mut w, (63 << 12) + 2048), 0);
    let a = w.chars.list[0].attack.clone();
    assert_eq!((a.phase, a.hits, a.checked_until), (3, -1, (13 << 12) + 2048));
    assert_eq!((w.harry.attack_received, w.harry.attacker), (CLAW, 0));
    assert!(w.harry.damage > 0);
    assert!(w.effects.slots.list.iter().any(|s| matches!(s, Slot::Drop(_))));
    attack_at(&mut w, 66 << 12);
    assert_eq!(w.chars.list[0].attack.phase, combat::OVER);
    attack_at(&mut w, 67 << 12);
    let a = w.chars.list[0].attack.clone();
    assert_eq!((a.phase, a.hits, a.checked_until), (combat::OVER, 0, 0));
}

/// The characters' update runs the grey child's update for its kind (set up on its first frame) and ends an attack
/// left unchecked.
#[test]
fn chars_update_runs_it_and_ends_unchecked() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].control_state = NONE;
    w.chars.list[0].state_step = 6;
    with_services(Path::new("/nonexistent"), |s| run_update(&mut w, s, 0, Update::Stalker));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.health), (STALK_FIRST, 1_433_600));
    assert!(c.st().has(ALERT | CHASES_IN_2));
    // Left unchecked this frame (the running map gives it no update here), its attack ends.
    let c = &mut w.chars.list[0];
    c.attack.phase = 3;
    c.attack.hits = -1;
    c.attack.checked_until = 5 << 12;
    with_services(Path::new("/nonexistent"), |s| crate::chars::update(&mut w, s));
    let c = &w.chars.list[0];
    assert_eq!((c.attack.phase, c.attack.hits, c.attack.checked_until), (combat::NO_ATTACK, 0, 0));
    assert_eq!(c.flags & combat::ATTACK_CHECKED, combat::ATTACK_CHECKED);
}

/// Getting up, its slide: its animation's speed (4096 here) over the frame (136) is 136 a frame; times 0.3 over 7
/// keyframes (110-116) or over 4 (117-120), then 0.1 over 4 (121-123), toward zero, along its heading (+z); outside
/// those keyframes its step stays.
#[test]
fn get_up_slide() {
    for (keyframe, step) in [(112, 5), (118, 10), (122, 3), (130, 77)] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.clock.delta_time = 136;
        let c = &mut w.chars.list[0];
        c.control_state = GET_UP;
        c.anim.status = anim(5, true) as u8;
        c.anim.time = keyframe << 12;
        (c.st_mut().step_x, c.st_mut().step_z) = (77, 77);
        get_up(&mut w, 0);
        let st = w.chars.list[0].st();
        if keyframe == 130 {
            assert_eq!((st.step_x, st.step_z), (77, 77), "keyframe {keyframe}");
        } else {
            assert_eq!((st.step_x, st.step_z), (0, step), "keyframe {keyframe}");
        }
    }
}

/// Knocked down, its slide: 136 a frame (as getting up) times a distance over keyframes, toward zero: the fall's
/// blend 0.15 over 1, backward; the looping fall's keyframes 395-402 a metre over 8 less its keyframe to (1: over 7),
/// backward; keyframes 407-412 half a metre over 5, forward (+z).
#[test]
fn knocked_down_slide() {
    for (status, keyframe, to, step) in [(anim(24, false), 0, 0, -20), (anim(24, true), 397, 1, -19), (anim(25, true), 408, 0, 13)] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.clock.delta_time = 136;
        let c = &mut w.chars.list[0];
        c.control_state = KNOCKED_DOWN;
        c.anim.status = status as u8;
        c.anim.time = keyframe << 12;
        c.st_mut().to_keyframe = to;
        knocked_down(&mut w, 0, Numbers::of(0));
        let st = w.chars.list[0].st();
        assert_eq!((st.step_x, st.step_z), (0, step), "status {status} keyframe {keyframe}");
    }
}

/// A world as `world_with`'s on the place `place`, the grey children's its only anim table.
fn world_on(place: &str, places: &[[i32; 3]]) -> World {
    let mut w = world_with(places);
    let mut d = (*w.data).clone();
    d.maps.maps[0].name = place.into();
    d.maps.maps[0].anim_tables = vec![stalker_table()];
    d.maps.maps[0].anim_characters = vec!["stalker".into()];
    w.data = std::sync::Arc::new(d);
    w.map.name = place.into();
    load_map_anims(&mut w);
    w
}

/// Each place's copy of the rules: map0_s00's chase is state 2; the fog's school sees less far; map6_s03 is tougher; two
/// places fade their dead; any other runs the plain rules.
#[test]
fn each_copy_by_its_place() {
    let of = PlaceRules::of;
    assert!(of("map0_s00").chase_in_2 && !of("map1_s02").chase_in_2);
    assert!(of("map1_s00").short_sighted && of("map1_s01").short_sighted && !of("map1_s02").short_sighted);
    assert!(of("map6_s03").tougher && of("map5_s02").fades && of("map7_s02").fades);
    assert_eq!(of("map6_s04"), PlaceRules::default());
}

/// The chase by place: state 3 is map1_s02's (it speeds up by 68 and turns at 90 degrees a second: 34 this frame; Harry is
/// over a quarter of its near radius off, so it turns once), state 2 does nothing there, and state 3 does nothing in
/// map0_s00.
#[test]
fn the_chase_by_its_place() {
    let run = |place: &str, state: u8| {
        let mut w = world_on(place, &[[0, 0, 0]]);
        w.harry.position = [4096, 0, 4 * 4096];
        w.chars.list[0].control_state = state;
        with_services(Path::new("/nonexistent"), |s| control(&mut w, s, 0, Numbers::of(0)));
        let c = &w.chars.list[0];
        (c.move_speed, c.rotation[1], c.control_state)
    };
    assert_eq!(run("map1_s02", STALK), (68, 34, STALK));
    assert_eq!(run("map1_s02", STALK_FIRST), (0, 0, STALK_FIRST));
    assert_eq!(run("map0_s00", STALK), (0, 0, STALK));
}

/// map6_s03's: half as much health again but on easy, and no radio static on any difficulty.
#[test]
fn tougher_in_the_sewer() {
    for (difficulty, health) in [(0, 2_150_400), (-1, 1_433_600), (1, 3_686_400)] {
        let mut w = world_on("map6_s03", &[[0, 0, 0]]);
        w.save.difficulty = difficulty;
        w.chars.list[0].control_state = NONE;
        w.chars.list[0].state_step = 3;
        with_services(Path::new("/nonexistent"), |s| update(&mut w, s, 0));
        let c = &w.chars.list[0];
        assert_eq!((c.health, c.st().max_health, c.flags & NO_RADIO_STATIC != 0), (health, health, true), "difficulty {difficulty}");
    }
    let mut w = world_on("map1_s02", &[[0, 0, 0]]);
    w.chars.list[0].control_state = NONE;
    w.chars.list[0].state_step = 3;
    with_services(Path::new("/nonexistent"), |s| update(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.flags & NO_RADIO_STATIC), (1_433_600, 0));
}

/// A dead grey child stopped in a death pose: most places bleed under it (the pool's draws made), and it stays; the two
/// fading places spill none and it fades out over four seconds, its place then free.
#[test]
fn dying_by_its_place() {
    let dead = |place: &str| {
        let mut w = world_on(place, &[[0, 0, 0]]);
        let mut d = (*w.data).clone();
        d.tables3d.blood_pools.starts = vec![0, 0, 1, 1];
        d.tables3d.blood_pools.spots = vec![[1024, 0, 1024, 0]];
        d.tables3d.blood_pools.sizes = vec![16; 4];
        w.data = std::sync::Arc::new(d);
        w.effects.reset_to(8, 8);
        let c = &mut w.chars.list[0];
        (c.control_state, c.health, c.move_speed) = (DYING, -1, 0);
        c.anim.status = anim(31, true) as u8;
        w
    };
    let mut w = dead("map1_s02");
    let seed = w.random.seed;
    dying(&mut w, 0);
    assert!(w.chars.list[0].st().has(FADING));
    assert_ne!(w.random.seed, seed, "the pool's draws");
    dying(&mut w, 0);
    assert_eq!((w.chars.list[0].fade, w.chars.list[0].kind), (0, STALKER_KIND));
    let mut w = dead("map5_s02");
    let seed = w.random.seed;
    dying(&mut w, 0);
    assert_eq!(w.random.seed, seed, "no pool");
    assert_eq!(w.chars.list[0].fade, 34);
    for _ in 0..119 {
        dying(&mut w, 0);
    }
    assert_eq!(w.chars.list[0].kind, STALKER_KIND);
    dying(&mut w, 0);
    assert_eq!((w.chars.list[0].fade, w.chars.list[0].kind), (4114, super::super::NONE));
}

/// Lying dead and stopped, it starts dying and is marked killed in the save.
#[test]
fn marked_killed_as_it_starts_dying() {
    let mut w = world_on("map1_s02", &[[0, 0, 0]]);
    (w.save.map, w.save.enemy_states) = (2, vec![u32::MAX; 45]);
    let c = &mut w.chars.list[0];
    (c.spawn_point, c.health, c.move_speed) = (3, 0, 0);
    (c.control_state, c.anim.status) = (KNOCKED_DOWN, anim(26, true) as u8);
    knocked_down(&mut w, 0, Numbers::of(0));
    assert_eq!((w.chars.list[0].control_state, w.chars.list[0].anim.status as i32), (DYING, anim(21, false)));
    assert_eq!(w.save.enemy_states[2], !(1 << 3));
}
