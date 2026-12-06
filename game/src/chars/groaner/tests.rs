// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Groaner's rules on a made-up street, each with values taken from the translation (actor/enemy/groaner.rs), counting
//! frames; one test reads the converted streets, when they are there, and walks every keyframe of every animation.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::*;
use crate::chars::testing::{data, with_services, world};
use crate::chars::{Update, load_map_anims, run_update};
use crate::physics::STATE_NPC;
use crate::records::maps::{CharacterAnim, GroanerShapes, GroanerSight, Map};
use crate::records::tables3d::AttackKind;

const GROANER_KIND: i32 = 4;

/// Its anim table made up: 48 entries, each a loop over its own keyframe (the leap's and the walk's over theirs).
fn anim_table() -> Vec<CharacterAnim> {
    (0..48u8)
        .map(|status| CharacterAnim {
            playback: if status % 2 == 0 { CharacterAnim::BLEND_LINEAR } else { CharacterAnim::LOOP },
            status,
            link_status: status | 1,
            variable: false,
            duration: 40_960,
            start_keyframe: status as i16,
            end_keyframe: status as i16,
        })
        .collect()
}

/// A keyframe table of `n` rows, each with its row's number as its top.
fn rows(n: usize) -> Vec<ShapeKeyframe> {
    (0..n).map(|i| ShapeKeyframe { top: i as i16 * 16, radius: 1024, ..ShapeKeyframe::default() }).collect()
}

/// Its tables made up: map2_s00's numbers (0.6 to notice, cut to 0.8 and 0.9), rows as the record's counts.
fn tables() -> GroanerTables {
    GroanerTables {
        sight: vec![GroanerSight { range: 4096, range_ahead: 2457 }, GroanerSight { range: 24576, range_ahead: 12288 }, GroanerSight { range: 12288, range_ahead: 16384 }],
        shapes: GroanerShapes {
            leap: rows(30),
            crouch: rows(12),
            to_leap: rows(1),
            run: rows(8),
            idle: rows(3),
            walk: rows(11),
            recoil_front: rows(18),
            recoil_right: rows(18),
            recoil_left: rows(19),
            to_stun_jump: rows(36),
            to_stun_right: rows(30),
            to_stun_left: rows(31),
            stun_jump: rows(12),
            stun_right: rows(9),
            stun_left: rows(19),
            death_jump: rows(16),
            death_right: rows(14),
            death_left: rows(14),
        },
        notice: 2457,
        pace_cuts: Some([3276, 3686]),
    }
}

/// A world on map2_s00 with the Groaner's tables, in play, one walking Groaner at the origin (facing +z), Harry 30 metres off,
/// alive and with a shape, colliding.
fn with_groaner() -> World {
    let mut d = data();
    let map = Map { name: "map2_s00".into(), anim_tables: vec![anim_table()], anim_characters: vec!["groaner".into()], groaner: Some(tables()), ..Map::default() };
    d.maps.maps.push(map);
    let mut kinds = vec![AttackKind::default(); 70];
    kinds[BITE as usize] = AttackKind {
        reach: 3686,
        near_reach: 2867,
        damage: 15,
        least_size: [819, 819, 0],
        shot_interval: 819,
        shots: 51,
        rays_per_shot: 3,
        hit_start: 0,
        hit_length: 3,
        hurt_kind: 1,
        hurt_sound: 2,
        sound_group: 2,
        ..AttackKind::default()
    };
    d.tables3d.attack_kinds = kinds;
    d.tables3d.blood_pools.starts = vec![0; 18];
    d.tables3d.blood_pools.spots = vec![[2048, 0, 2048, 0]; 3];
    d.tables3d.blood_pools.sizes = vec![32; 16];
    d.tables3d.blood_pools.starts[5] = 0;
    d.tables3d.blood_pools.starts[6] = 3;
    d.tables3d.blood_pools.starts[7] = 3;
    let mut w = world(d);
    w.map.name = "map2_s00".into();
    w.states.play_state = PlayState::Gameplay;
    load_map_anims(&mut w);
    w.effects.reset_to(32, 8);
    let mut c = Character { id: 7, kind: GROANER_KIND, used: true, health: 200 << 12, control_state: WALK, ..Character::default() };
    c.shape.state = STATE_NPC;
    set_animation(&mut c, anim(WALKING, true), 371);
    c.gr_mut().pace = 4096;
    w.chars.list = vec![c];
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

fn g(w: &World) -> Groaner {
    *w.chars.list[0].gr()
}

/// Set up: spawned at state step 3 it walks from keyframe 371, hunting, its own place its target. Below hard this place's pace is
/// cut to 0.8 (0.9 once the story flag is set); on hard it is an eighth up and not cut; on easy a sixteenth down and cut.
#[test]
fn set_up_walking_and_cut() {
    let new = |w: &mut World| {
        let c = &mut w.chars.list[0];
        c.control_state = NONE;
        c.state_step = 3;
        c.position = [1024, 0, 2048];
        c.health = 0;
        init(w, 0);
    };
    let mut w = with_groaner();
    w.save.difficulty = NORMAL;
    new(&mut w);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.state_step, c.anim.status as i32, c.anim.time), (WALK, 0, anim(WALKING, true), 371 << 12));
    assert!(c.gr().has(HUNTS));
    assert_eq!((c.gr().target_x, c.gr().target_z), (1024, 2048));
    assert!((q12(210.0)..q12(280.0)).contains(&(c.health)) || (q12(420.0)..q12(560.0)).contains(&(c.health)));
    let cut = c.gr().pace as i32;
    assert!((3072..=3480).contains(&cut), "0.9375..1.0625 x 0.8: {cut}");

    let mut w = with_groaner();
    w.save.difficulty = HARD;
    new(&mut w);
    let pace = g(&w).pace as i32;
    assert!((4320..4896).contains(&pace), "an eighth up, not cut: {pace}");

    let mut w = with_groaner();
    w.save.difficulty = NORMAL;
    w.save.story_flags = vec![false; 200];
    w.save.story_flags[EASES_THE_CUT] = true;
    new(&mut w);
    let eased = g(&w).pace as i32;
    assert!((3456..3918).contains(&eased), "0.9 of it once eased: {eased}");
}

/// Hits, over 100 health: it recoils from the side the hit came from (its target Harry's place, it sees him, knocked along the push
/// over 1.2, turned at a quarter of the push, at least 90 degrees a second); not while it chases him.
#[test]
fn a_hit_recoils_by_side() {
    let mut w = with_groaner();
    w.chars.list[0].damage = 10 << 12;
    w.chars.list[0].push = [0, 0, -4096];
    take_damage(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32), (RECOIL, anim(RECOIL_FRONT, false)));
    assert_eq!((c.gr().target_x, c.gr().target_z), (w.harry.position[0], w.harry.position[2]));
    assert!(c.gr().has(SEES_HARRY) && c.gr().has(KNOCKED));
    assert_eq!((c.move_speed, c.gr().spin), (4096 * 4096 / 4915, deg(90.0) as i16));
    assert_eq!((c.gr().sound_cue, c.damage, c.push), (SOUND_CRY, 0, [0; 3]));

    for (push, expected) in [([-4096, 0, 0], RECOIL_RIGHT), ([4096, 0, 0], RECOIL_LEFT)] {
        let mut w = with_groaner();
        w.chars.list[0].damage = 1 << 12;
        w.chars.list[0].push = push;
        take_damage(&mut w, 0);
        assert_eq!(w.chars.list[0].anim.status as i32, anim(expected, false));
    }

    let mut w = with_groaner();
    w.chars.list[0].control_state = RUN;
    w.chars.list[0].gr_mut().raise(CHASING);
    w.chars.list[0].damage = 1 << 12;
    take_damage(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, RUN, "not while it chases him");
}

/// At 100 health or less it falls stunned by the side it was hit from, counted killed, on the floor; a leap cut short lets another
/// Groaner leap.
#[test]
fn a_hit_stuns_and_frees_the_leap() {
    let mut w = with_groaner();

    let c = &mut w.chars.list[0];
    c.control_state = LEAP;
    c.health = 50 << 12;
    c.damage = 10 << 12;
    c.push = [-4096, 0, 0];
    w.chars.stalkers.group_flags |= LEAPING_AT_HARRY;
    take_damage(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32), (STUN_RIGHT, anim(TO_STUN_RIGHT, false)));
    assert!(c.gr().has(DOWN | FRESH_KILL));
    assert_eq!(c.flags & ON_FLOOR, ON_FLOOR);
    assert_eq!(w.chars.stalkers.group_flags & LEAPING_AT_HARRY, 0);
}

/// A hunter that sees Harry while it walks breaks into a run at him, chasing.
#[test]
fn a_hunter_runs_at_harry() {
    let mut w = with_groaner();
    let c = &mut w.chars.list[0];
    c.gr_mut().raise(HUNTS | SEES_HARRY);
    c.move_speed = 0;
    walk(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32), (RUN, anim(RUNNING, false)));
    assert!(c.gr().has(CHASING) && !c.gr().has(TURNING));
    assert_eq!(c.move_speed, this_frame(136, q12(6.0)), "speeding up at 6 a second toward half its pace");
}

/// It runs at Harry: within 1.5 of him, level and facing him, it leaps (crouching, one at a time); with another leaping, it does
/// not; within 1.2 and unable to leap, it prowls; lost and far off, it walks again.
#[test]
fn run_leaps_prowls_or_walks() {
    let at_harry = |w: &mut World, z: i32| {
        w.harry.position = [0, 0, z];
        w.chars.list[0].control_state = RUN;
    };
    let mut w = with_groaner();
    at_harry(&mut w, 4096);
    run(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32), (LEAP, anim(CROUCH, false)));
    assert_ne!(w.chars.stalkers.group_flags & LEAPING_AT_HARRY, 0);

    let mut w = with_groaner();
    at_harry(&mut w, 4096);
    w.chars.stalkers.group_flags |= LEAPING_AT_HARRY;
    run(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, PROWL, "another is leaping: within 1.2 it prowls");

    let mut w = with_groaner();
    at_harry(&mut w, 20 * 4096);
    w.chars.list[0].gr_mut().lower(SEES_HARRY);
    run(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.gr().from_keyframe), (WALK, anim(WALKING, false), 100));
    assert!(!c.gr().has(CHASING));
}

/// Its leap: crouching it faces Harry and stops; leaping it springs at twice its distance past his reach (at most 4.5), up by his
/// height less 1.4 times 2.35, a snarl asked; keyframes 222 and 223 bite him from 0.8 up (his attack received the bite); landed
/// (running) it prowls 45 degrees off and lets another leap.
#[test]
fn leap_springs_bites_and_lands() {
    let mut w = with_groaner();
    w.harry.position = [0, 0, 2 * 4096];
    let c = &mut w.chars.list[0];
    c.control_state = LEAP;
    c.anim.status = anim(LEAPING, true) as u8;
    c.anim.time = 214 << 12;
    w.chars.stalkers.group_flags |= LEAPING_AT_HARRY;
    leap(&mut w, 0);
    let c = &w.chars.list[0];
    assert!(c.gr().has(JUMPING));
    assert_eq!(c.move_speed, ((2 * 4096 - (942 + q12(0.14))) << 1).min(q12(4.5)));
    assert_eq!(c.fall_speed, mul(-q12(1.4), q12(2.35)));
    assert_eq!((c.attack.phase, c.gr().sound_cue), (combat::STARTED, SOUND_SNARL));

    let mut w = with_groaner();
    w.harry.position = [0, 0, 3000];
    w.harry.shape.state = STATE_NPC;
    let c = &mut w.chars.list[0];
    c.control_state = LEAP;
    c.anim.status = anim(LEAPING, true) as u8;
    c.anim.time = 222 << 12;
    c.gr_mut().raise(JUMPING);
    c.position = [0, q12(0.8), 0];
    c.shape.state = STATE_NPC;
    leap(&mut w, 0);
    assert_eq!(w.chars.list[0].attack.kind, BITE as u8);
    assert_eq!(w.chars.list[0].attack.heading, 0);
    assert_eq!(w.chars.list[0].attack.position, [0, 0, 0], "from 0.8 up (down positive)");

    let mut w = with_groaner();
    let c = &mut w.chars.list[0];
    c.control_state = LEAP;
    c.anim.status = anim(RUNNING, true) as u8;
    c.anim.time = 300 << 12;
    c.gr_mut().raise(JUMPING);
    w.chars.stalkers.group_flags |= LEAPING_AT_HARRY;
    leap(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.rotation[1], c.anim.status as i32, c.anim.keyframe), (PROWL, deg(45.0) as i16, anim(RUNNING, true), 363));
    assert!(!c.gr().has(JUMPING));
    assert_eq!(w.chars.stalkers.group_flags & LEAPING_AT_HARRY, 0);
}

/// Stunned with no health left, lying still, it starts to die; dead and not Harry's target it is laid to rest; dead on the ground
/// and still, its blood is spilt once.
#[test]
fn stun_death_and_blood() {
    let mut w = with_groaner();

    let c = &mut w.chars.list[0];
    c.control_state = STUN_RIGHT;
    c.anim.status = anim(STUNNED_RIGHT, true) as u8;
    c.health = 0;
    c.gr_mut().raise(DOWN);
    stun(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status as i32, c.gr().from_keyframe), (DEATH, anim(STUN_RIGHT_DEATH, false), 0));

    let mut w = with_groaner();
    w.options.blood_colour = 0;
    let c = &mut w.chars.list[0];
    c.control_state = DEATH;
    c.anim.status = anim(STUN_RIGHT_DEAD, true) as u8;
    c.health = 0;
    death(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.shape.state), (-1, STATE_IGNORE));
    assert!(c.gr().has(BLED), "its blood spilt once");
    let random = w.random.clone();
    death(&mut w, 0);
    assert_eq!(w.random, random, "not spilt again");
}

/// It sees Harry when he is noticed near it (map2_s00's 0.6 of his step's loudness) and a hunter keeps track of him; its leap's bite
/// stops unless it is leaping.
#[test]
fn control_tracks_and_ends_the_bite() {
    let mut w = with_groaner();
    w.harry.position = [0, 0, 4096];
    w.harry.step_loudness = 40;
    let c = &mut w.chars.list[0];
    c.gr_mut().raise(HUNTS);
    c.attack.phase = combat::STARTED;
    c.control_state = RECOIL;
    control(&mut w, 0);
    let c = &w.chars.list[0];
    assert!(c.gr().has(SEES_HARRY));
    assert_eq!((c.gr().target_x, c.gr().target_z), (0, 4096));
    assert_eq!(c.attack.phase, combat::NO_ATTACK);
}

/// A frame takes no time: nothing but its animation; through the characters' update, a new one is set up.
#[test]
fn update_runs_for_its_kind() {
    let mut w = with_groaner();
    w.chars.list[0].control_state = NONE;
    w.chars.list[0].state_step = 3;
    with_services(Path::new("/nonexistent"), |s| run_update(&mut w, s, 0, Update::Groaner));
    let c = &w.chars.list[0];
    assert_eq!(c.control_state, WALK);
    let mut w = with_groaner();
    w.clock.delta_time = 0;
    w.chars.list[0].damage = 10 << 12;
    with_services(Path::new("/nonexistent"), |s| update(&mut w, s, 0));
    assert_eq!(w.chars.list[0].damage, 10 << 12, "no time: its hits wait");
}

/// Every keyframe of every animation of the converted streets stays inside its shape table (run with `SH_CONVERTED` set to a folder
/// the disc reader converted).
#[test]
fn every_keyframe_reads_a_row() {
    let Some(dir) = std::env::var_os("SH_CONVERTED").map(PathBuf::from) else {
        eprintln!("skipped: no converted data (set SH_CONVERTED to a folder the disc reader converted)");
        return;
    };
    let maps: crate::records::maps::Maps = engine::named::read_record(&dir, crate::records::maps::Maps::NAME).unwrap();
    let streets = maps.map("map2_s00").unwrap();
    let t = streets.groaner.clone().unwrap();
    let table = streets.anim_table("groaner").unwrap().to_vec();
    let mut d = data();
    d.maps.maps.push(Map { name: "map2_s00".into(), anim_tables: vec![table.clone()], anim_characters: vec!["groaner".into()], groaner: Some(t), ..Map::default() });
    let mut w = world(d);
    w.map.name = "map2_s00".into();
    load_map_anims(&mut w);
    w.chars.list = vec![Character { kind: GROANER_KIND, used: true, ..Character::default() }];
    for entry in &table {
        if entry.playback == CharacterAnim::NONE {
            continue;
        }
        let first = entry.start_keyframe as i32;
        let last = entry.end_keyframe as i32;
        // The keyframes a state keeps for the next animation to blend from: the idle's (its recoil's end), the stun's it left.
        let of_stun = |s: usize| 0..=(table[s].end_keyframe - table[s].start_keyframe) as u16;
        let froms: Vec<u16> = match entry.status {
            2 | 42 => of_stun(9).collect(),
            10 | 44 => of_stun(17).collect(),
            22 | 46 => of_stun(29).collect(),
            18 => vec![5, 13, 25],
            34 => (0..16).chain([100]).collect(),
            _ => vec![0],
        };
        for from in froms {
            for k in first.min(last)..=first.max(last) {
                let c = &mut w.chars.list[0];
                c.anim.status = entry.status;
                c.anim.time = k << 12;
                c.gr_mut().from_keyframe = from;
                update_shape(&mut w, 0);
            }
        }
    }
    let _ = Arc::strong_count(&w.data);
}

/// A Romper attacking holds the leap's bit (the group flags' 1 and 2): no Groaner leaps meanwhile, and a Groaner's leap
/// cut short lets it go for both.
#[test]
fn a_romper_attacking_holds_the_leap_back() {
    let mut w = World::default();
    w.states.play_state = PlayState::Gameplay;
    w.harry.health = 100;
    assert!(can_leap(&w));
    w.chars.stalkers.group_flags = 1 | 2;
    assert!(!can_leap(&w));
    let_go_of_leap(&mut w);
    assert_eq!(w.chars.stalkers.group_flags, 1);
    assert!(can_leap(&w));
}
