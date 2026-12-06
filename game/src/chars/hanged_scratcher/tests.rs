// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Hanged Scratcher's tests, each with values from the translation (actor/enemy/hanged_scratcher.rs), counting frames
//! (136 is a frame's time at 30 frames a second).

use std::path::Path;

use super::*;
use crate::chars::testing::{collision, data as chars_data, folder, with_services, world as chars_world};
use crate::chars::load_map_anims;
use crate::environment::FLASHLIGHT_ALLOWED;
use crate::physics::STATE_NPC;
use crate::records::chunks::Chunk;
use crate::records::maps::{CharacterAnim, KindShapes, KindTables};
use crate::records::pictures3d::{self, Pictures3d};
use crate::records::tables3d::AttackKind;

const HARRY_FAR: [i32; 3] = [30 * 4096, 0, 30 * 4096];
const ALIVE: i32 = 100 << 12;

/// Row `r`'s ten values, all from `10 r` on (top `10r`, bottom `10r` + 1, ...).
fn row_of(r: i16) -> ShapeKeyframe {
    let v = 10 * r;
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

/// A world on place `place` with its anim table (the Hanged Scratcher's first of the place's), its 99 keyframes and
/// attack kinds 44 and 45; Hanged Scratchers of kind 10 at `places`, each standing facing +z with full health, Harry far
/// off, alive, colliding.
fn world_on(place: &str, places: &[[i32; 3]]) -> World {
    let mut d = chars_data();
    let m = &mut d.maps.maps[0];
    m.name = place.into();
    m.anim_characters = vec!["hanged_scratcher".into()];
    m.anim_tables = vec![
        (0..54u8)
            .map(|i| CharacterAnim {
                playback: CharacterAnim::ONCE,
                status: i,
                link_status: i,
                variable: false,
                duration: 4096,
                start_keyframe: if i == 9 { 98 } else if i == 11 { 116 } else { 0 },
                end_keyframe: if i == 9 { 115 } else if i == 11 { 135 } else { 0 },
            })
            .collect(),
    ];
    m.kind_tables = vec![KindTables {
        character: "hanged_scratcher".into(),
        shapes: vec![KindShapes { name: "keyframes".into(), keyframes: (0..99).map(row_of).collect() }],
        numbers: vec![],
    }];
    d.tables3d.attack_kinds = vec![AttackKind::default(); 70];
    let mut w = chars_world(d);
    w.map.name = place.into();
    load_map_anims(&mut w);
    w.chars.list = places
        .iter()
        .enumerate()
        .map(|(i, &position)| {
            let mut c = Character { id: i as i32, kind: 10, used: true, position, health: 350 << 12, ..Character::default() };
            c.control_state = IDLE;
            c.anim.status = anim(A_STANDING, true) as u8;
            c.anim.time = 232 << 12;
            c.anim.keyframe = 232;
            c.shape.state = STATE_NPC;
            c
        })
        .collect();
    w.harry.position = HARRY_FAR;
    w.harry.health = ALIVE;
    w.harry.attack_received = -1;
    w.harry.attacker = -1;
    w.harry.holders = [-1; 4];
    w.harry.shape.top = -6553;
    w.harry.shape.outer_radius = 942;
    w.harry.shape.state = STATE_NPC;
    w
}

fn world_with(places: &[[i32; 3]]) -> World {
    world_on("map5_s00", places)
}

/// What a frame's control state did, its services not needed by the test.
fn run(w: &mut World, f: impl FnOnce(&mut World, &mut Services<'_>)) {
    with_services(Path::new("/nonexistent"), |s| f(w, s));
}

fn a_status(i: i32, active: bool) -> u8 {
    anim(i, active) as u8
}

/// Each spawn state step sets up its stance, health and control state; the run and walk speeds are within a quarter below
/// the difficulty's.
#[test]
fn set_up_by_spawn_step() {
    for (step, state, status, keyframe, y, roll_z) in [
        (3, HANG_STILL, a_status(A_HANGING, true), 222, q12(-3.6), 2048),
        (9, HANG, a_status(A_HANGING, true), 222, q12(-3.6), 2048),
        (7, LIE_IN_WAIT, a_status(A_STANDING, true), 232, 0, 0),
        (14, LIE_IN_WAIT, a_status(A_STANDING, true), 232, 0, 0),
        (6, IDLE, a_status(A_STANDING, true), 232, 0, 0),
        (17, IDLE, a_status(A_STANDING, true), 232, 0, 0),
        (18, ENTER, anim(1, true) as u8, 0, 0, 0),
        (19, ENTER, anim(2, true) as u8, 51, 0, 0),
        (20, ENTER, anim(3, true) as u8, 87, 0, 0),
    ] {
        let mut w = world_with(&[[4096, 7, 8192]]);
        let c = &mut w.chars.list[0];
        (c.control_state, c.state_step, c.health) = (NONE, step, 0);
        (c.rotation[0], c.rotation[2], c.flags) = (9, 9, 1);
        init(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.anim.status, c.anim.time >> 12, c.position[1], c.rotation[2], c.rotation[0]), (state, status, keyframe, y, roll_z, 0), "step {step}");
        assert_eq!((c.flags & !1, st(c).home_x, st(c).home_z, st(c).timer), (0x104, 4096, 8192, if step == 17 { q12(1.2) as u16 } else { 0 }), "step {step}");
    }
}

/// Health and speeds by difficulty: easy and normal 350 health, hard 350 times 1.35 (as 4.12); speeds 3/4 to all of 2.7/2.4, 3.0/2.8, 3.8/3.6.
#[test]
fn health_and_speeds_by_difficulty() {
    for (difficulty, health, run, walk) in
        [(EASY, 1_433_600, q12(2.7), q12(2.4)), (NORMAL, 1_433_600, q12(3.0), q12(2.8)), (HARD, 1_935_150, q12(3.8), q12(3.6))]
    {
        let mut w = world_with(&[[0, 0, 0]]);
        w.save.difficulty = difficulty;
        w.chars.list[0].state_step = 6;
        init(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!(c.health, health, "{difficulty}");
        let quarter = |s: i32| (s * 3 >> 2)..(s * 3 >> 2) + (s >> 2);
        assert!(quarter(run).contains(&(st(c).run_speed as i32)), "{difficulty}");
        assert!(quarter(walk).contains(&(st(c).walk_speed as i32)), "{difficulty}");
    }
}

/// The game's own test, as each place's copy of its code branches (x and z in 4096ths).
fn ends_as_written(place: &str, x: i32, z: i32) -> bool {
    let m = 4096;
    if place == "map5_s00" {
        if x > -40 * m {
            z > -9 * m
        } else if x > -80 * m {
            x <= -57 * m && x >= -62 * m && (z > -10 * m || z < -14 * m)
        } else {
            z <= -89 * m && x >= -89 * m
        }
    } else if x < 0 {
        if z < 38 * m {
            true
        } else if z < 57 * m {
            false
        } else if z <= 63 * m {
            x < -22 * m || x > -18 * m
        } else {
            false
        }
    } else if z > 40 * m {
        z <= 63 * m && z >= 57 * m && (x < 18 * m || x > 22 * m)
    } else if z <= 23 * m {
        z >= 17 * m && (x < 18 * m || x > 22 * m)
    } else {
        false
    }
}

/// Each place's stretches say what its code's branches say, at and a shade each side of every bound it names, and on
/// a grid across both places.
#[test]
fn ceilings_as_each_copy_of_the_code_says() {
    let bounds = [-100, -89, -80, -62, -57, -40, -22, -18, -14, -10, -9, 0, 17, 18, 22, 23, 38, 40, 57, 63, 100];
    let mut xs: Vec<i32> = (-100..=100).map(|m| m * 4096).collect();
    for b in bounds {
        xs.extend([b * 4096 - 1, b * 4096, b * 4096 + 1]);
    }
    for place in ["map5_s00", "map6_s03"] {
        for &x in &xs {
            for &z in &xs {
                assert_eq!(ceiling_ends(place, x, z), ends_as_written(place, x, z), "{place} {x} {z}");
            }
        }
    }
}

/// Hanging, Harry a half metre ahead in the flashlight's light: it crawls at him; a metre and more away it waits; not
/// in sight it waits.
#[test]
fn hanging_waits_for_harry_underneath() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].control_state = HANG;
    w.environment.current.preset.flags = FLASHLIGHT_ALLOWED;
    w.harry.position = [0, 0, 5000];
    hang(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, HANG, "a metre or more away");
    w.harry.position = [0, 0, 2048];
    w.environment.current.preset.flags = 0;
    hang(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, HANG, "no light to see him by");
    w.environment.current.preset.flags = FLASHLIGHT_ALLOWED;
    hang(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status), (CRAWL, a_status(A_CRAWL, false)));
}

/// Standing about: its timer runs down first; once out, close by it starts toward Harry by the rolls.
#[test]
fn idle_starts_toward_harry() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 2 * 4096];
    st_mut(&mut w.chars.list[0]).timer = 136;
    idle(&mut w, 0);
    assert_eq!((w.chars.list[0].control_state, st(&w.chars.list[0]).timer), (IDLE, 0));
    let mut walked = false;
    for seed in 0..64u32 {
        let mut w = world_with(&[[0, 0, 0]]);
        w.random.seed = seed;
        w.harry.position = [0, 0, 2 * 4096];
        idle(&mut w, 0);
        walked |= w.chars.list[0].control_state == WALK_TO_HARRY;
    }
    assert!(walked, "one in 16 within 6 metres");
}

/// Walking: over 16 metres off it stops; straight on with a clear line it walks; off to the side it turns toward Harry.
#[test]
fn walking_toward_harry() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].control_state = WALK_TO_HARRY;
    w.harry.position = [0, 0, 17 * 4096];
    walk_to_harry(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, st(c).timer, c.anim.status, st(c).shape_from), (IDLE, 2048, a_status(A_STANDING, false), 37));

    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].control_state = WALK_TO_HARRY;
    st_mut(&mut w.chars.list[0]).walk_speed = 9000;
    w.harry.position = [0, 0, 8 * 4096];
    walk_to_harry(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.move_speed, st(c).timer), (this_frame(136, q12(2.0)), 0), "speeding up, facing him");

    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].control_state = WALK_TO_HARRY;
    st_mut(&mut w.chars.list[0]).walk_speed = 9000;
    st_mut(&mut w.chars.list[0]).target_heading = 1024;
    w.harry.position = [4096, 0, 5 * 4096];
    walk_to_harry(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!(c.rotation[1], this_frame(136, deg(90.0)) as i16, "90 degrees a second toward where it would go");
}

/// Close and facing Harry, it swipes, marking its group; while another swipes it walks on; Harry frozen or dead it walks on.
#[test]
fn close_enough_to_swipe() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].control_state = WALK_TO_HARRY;
    w.harry.position = [0, 0, 4096];
    walk_to_harry(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status, st(c).timer), (SWIPE, a_status(A_SWIPE, false), 0));
    assert_eq!(*enemy::group_flags(&mut w), SWIPING);
    for hold in 0..3 {
        let mut w = world_with(&[[0, 0, 0]]);
        w.chars.list[0].control_state = WALK_TO_HARRY;
        w.harry.position = [0, 0, 4096];
        match hold {
            0 => *enemy::group_flags(&mut w) = SWIPING,
            1 => w.harry.frozen = true,
            _ => w.harry.health = 0,
        }
        walk_to_harry(&mut w, 0);
        assert_eq!(w.chars.list[0].control_state, WALK_TO_HARRY, "{hold}");
    }
}

/// Crawling: facing Harry it speeds up (no ceiling's end here); where the ceiling ends it falls; right above Harry it
/// strikes, marking its group; over 20 metres off it hangs still by the roll.
#[test]
fn crawling_toward_harry() {
    let mut w = world_with(&[[-70 * 4096, -3 * 4096, 0]]);
    w.chars.list[0].control_state = CRAWL;
    st_mut(&mut w.chars.list[0]).run_speed = 9000;
    w.harry.position = [-70 * 4096, 0, 8 * 4096];
    let delta = this_frame(136, q12(4.0));
    crawl(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.move_speed), (CRAWL, delta), "x -70, z 0 in the sewer: its ceiling goes on");

    let mut w = world_with(&[[-30 * 4096, -3 * 4096, 0]]);
    w.chars.list[0].control_state = CRAWL;
    w.harry.position = [-30 * 4096, 0, 8 * 4096];
    crawl(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status, c.move_speed), (FALL, a_status(A_FALL, false), 0), "x over -40 and z over -9");
    assert!(st(c).has(WILL_FALL));

    let mut w = world_with(&[[-70 * 4096, -14_700, 0]]);
    w.chars.list[0].control_state = CRAWL;
    w.harry.position = [-70 * 4096, 0, 2048];
    crawl(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status), (STRIKE, a_status(A_STRIKE, false)));
    assert_eq!(*enemy::group_flags(&mut w), SWIPING);

    let mut hung = false;
    for seed in 0..64u32 {
        let mut w = world_with(&[[-70 * 4096, -3 * 4096, 0]]);
        w.random.seed = seed;
        w.chars.list[0].control_state = CRAWL;
        w.harry.position = [-70 * 4096, 0, 25 * 4096];
        crawl(&mut w, 0);
        hung |= w.chars.list[0].control_state == HANG_STILL;
    }
    assert!(hung, "one in 32, over 20 metres off");
}

/// The strike: at keyframes 98-103 it edges at Harry, hit checks running; at 104 it strikes down from 1.45 metres up with
/// its cry due; hanging again after 3 seconds it hangs still by the roll, freeing its group.
#[test]
fn the_strike_from_the_ceiling() {
    let mut w = world_with(&[[0, -3 * 4096, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = STRIKE;
    c.anim.status = a_status(A_STRIKE, true);
    c.anim.time = 100 << 12;
    w.harry.position = [0, 0, 4096];
    strike(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.move_speed, c.attack.phase), (q12(1.0), combat::STARTED));

    let c = &mut w.chars.list[0];
    c.anim.time = 104 << 12;
    c.attack.phase = combat::NO_ATTACK;
    strike(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.attack.kind as i32, c.attack.position, c.move_speed), (CEILING_STRIKE, [0, q12(-1.45), 0], 0));
    assert!(st(c).has(CRY_DUE));

    let mut freed = false;
    for seed in 0..64u32 {
        let mut w = world_with(&[[0, -3 * 4096, 0]]);
        w.random.seed = seed;
        let c = &mut w.chars.list[0];
        c.control_state = STRIKE;
        c.anim.status = a_status(A_HANGING, true);
        st_mut(c).timer = q12(3.0) as u16;
        *enemy::group_flags(&mut w) = SWIPING;
        w.harry.position = [0, 0, 2 * 4096];
        strike(&mut w, 0);
        if w.chars.list[0].control_state == HANG_STILL {
            freed = true;
            assert_eq!(*enemy::group_flags(&mut w), 0);
            assert_eq!(st(&w.chars.list[0]).timer, 0);
        }
    }
    assert!(freed, "one in 8 after 3 seconds");
}

/// The frame's hits: its health falls, the push is its move; hanging it is knocked down; on the floor it recoils, or weak
/// it collapses; a strike or swipe ended frees the group; every hit restarts its timer and marks it hit.
#[test]
fn hits_by_state() {
    let hit = |state: u8, health: i32, status: u8| {
        let mut w = world_with(&[[0, -3 * 4096, 0]]);
        w.harry.position = [4096, 0, 4096];
        *enemy::group_flags(&mut w) = SWIPING;
        let c = &mut w.chars.list[0];
        (c.control_state, c.anim.status, c.health) = (state, status, health);
        c.damage = 10 << 12;
        c.push = [4 << 12, 0, 0];
        st_mut(c).timer = 99;
        take_damage(&mut w, 0);
        let flags = *enemy::group_flags(&mut w);
        (w.chars.list[0].clone(), flags)
    };
    let (c, flags) = hit(HANG, 350 << 12, a_status(A_HANGING, true));
    assert_eq!((c.control_state, c.anim.status, c.health, c.damage, c.push, st(&c).timer), (HIT_HANGING, a_status(A_HIT_HANGING, false), 340 << 12, 0, [0; 3], 0));
    assert_eq!((c.move_speed, c.heading, flags), (4096, 1024, SWIPING));
    assert!(st(&c).has(HIT));

    assert_eq!(hit(STRIKE, 350 << 12, a_status(A_STRIKE, true)).1, 0, "a strike a hit ends frees its group");
    let (c, flags) = hit(SWIPE, 200 << 12, a_status(A_SWIPE, true));
    assert_eq!((c.control_state, c.anim.status, flags), (HIT_STANDING, a_status(A_RECOIL, false), 0), "over 100 health: a recoil");
    let (c, _) = hit(IDLE, 100 << 12, a_status(A_STANDING, true));
    assert_eq!((c.control_state, c.anim.status), (WOUNDED, a_status(A_HIT_TO_COLLAPSE, false)), "at 100 or less: collapse");
    let (c, _) = hit(WOUNDED, 50 << 12, a_status(A_LYING_WOUNDED, true));
    assert_eq!(c.anim.status, a_status(A_HIT_LYING_WOUNDED, false));
    let (c, _) = hit(DROP_WOUNDED, 50 << 12, a_status(A_LYING_DROPPED, true));
    assert_eq!(c.anim.status, a_status(A_HIT_LYING_DROPPED, false));
}

/// Falling: in the air at half gravity, its animation at 15 a second (held at 259); on the ground at 12; it rolls upright
/// at keyframes 245-256; standing, it stands about, or weak crawls off wounded.
#[test]
fn falling_from_the_ceiling() {
    let mut w = world_with(&[[0, -3 * 4096, 0]]);
    w.clock.gravity = 100;
    let c = &mut w.chars.list[0];
    c.control_state = FALL;
    st_mut(c).raise(AIRBORNE);
    c.anim.status = a_status(A_FALL, true);
    c.anim.time = 250 << 12;
    c.rotation[2] = 2048;
    fall(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.fall_speed, w.chars.hanged_scratchers.fall_anim_speed, c.rotation[2]), (50, q12(15.0), 2048 - 90));

    let c = &mut w.chars.list[0];
    c.anim.time = 259 << 12;
    fall(&mut w, 0);
    assert_eq!(w.chars.hanged_scratchers.fall_anim_speed, 0, "held at its last keyframe in the air");

    let c = &mut w.chars.list[0];
    st_mut(c).lower(AIRBORNE);
    c.anim.status = a_status(A_STANDING, true);
    fall(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, st(c).timer, w.chars.hanged_scratchers.fall_anim_speed), (IDLE, 2048, q12(12.0)));

    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.control_state, c.health) = (FALL, 100 << 12);
    c.anim.status = a_status(A_STANDING, true);
    fall(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status, st(c).shape_from), (WOUNDED, a_status(A_COLLAPSE, false), 31));
}

/// Hit while hanging: still strong and marked to fall it falls; weak it drops wounded.
#[test]
fn hit_while_hanging() {
    let mut w = world_with(&[[0, -3 * 4096, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = HIT_HANGING;
    c.anim.status = a_status(A_HANGING, true);
    st_mut(c).raise(WILL_FALL);
    hit_hanging(&mut w, 0);
    assert_eq!((w.chars.list[0].control_state, w.chars.list[0].anim.status), (FALL, a_status(A_FALL, false)));

    let mut w = world_with(&[[0, -3 * 4096, 0]]);
    let c = &mut w.chars.list[0];
    (c.control_state, c.health) = (HIT_HANGING, 100 << 12);
    c.anim.status = a_status(A_HANGING, true);
    hit_hanging(&mut w, 0);
    assert_eq!((w.chars.list[0].control_state, w.chars.list[0].anim.status), (DROP_WOUNDED, a_status(A_DROP, false)));
}

/// Dropping wounded: in the air the drop plays at 10 over keyframes 176-184; landed it skips to 186 at 8; at 191-193 it
/// lies on the floor upright; lying with no health it dies.
#[test]
fn dropping_wounded() {
    let mut w = world_with(&[[0, -3 * 4096, 0]]);
    w.clock.gravity = 100;
    let c = &mut w.chars.list[0];
    c.control_state = DROP_WOUNDED;
    st_mut(c).raise(AIRBORNE);
    c.anim.status = a_status(A_DROP, true);
    c.anim.time = 180 << 12;
    drop_wounded(&mut w, 0);
    assert_eq!((w.chars.list[0].fall_speed, w.chars.hanged_scratchers.fall_anim_speed), (50, q12(10.0)));

    let c = &mut w.chars.list[0];
    st_mut(c).lower(AIRBORNE);
    drop_wounded(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.anim.time, c.anim.keyframe, w.chars.hanged_scratchers.fall_anim_speed), (186 << 12, 186, q12(8.0)));

    let c = &mut w.chars.list[0];
    c.anim.time = 192 << 12;
    c.rotation[2] = 77;
    drop_wounded(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.anim.status, c.anim.time, c.rotation[2]), (a_status(A_LYING_DROPPED, true), 202 << 12, 0));

    let c = &mut w.chars.list[0];
    c.health = 0;
    drop_wounded(&mut w, 0);
    let c = &w.chars.list[0];
    assert_ne!(c.flags & combat::FALLEN, 0);
    assert_eq!((c.control_state, c.anim.status), (DYING, a_status(A_DIE_DROPPED, false)));
}

/// Wounded: it slows to a stop, drags itself a tenth of its animation's pace at keyframes 192-199; lying dead it dies.
#[test]
fn wounded_on_the_floor() {
    let mut w = world_with(&[[0, 0, 0]]);
    let t = table(&w);
    let status = a_status(A_COLLAPSE, true);
    w.chars.map_anims[t][status as usize].duration = Duration::Constant(q12(4.5));
    let c = &mut w.chars.list[0];
    c.control_state = WOUNDED;
    c.anim.status = status;
    c.anim.time = 195 << 12;
    wounded(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((st(c).step_x, st(c).step_z), (0, (mul(q12(4.5), 136).wrapping_mul(q12(0.7)) / q12(7.0) * 4096 >> 12) as i16));

    let c = &mut w.chars.list[0];
    c.health = 0;
    c.anim.status = a_status(A_LYING_WOUNDED, true);
    wounded(&mut w, 0);
    let c = &w.chars.list[0];
    assert_ne!(c.flags & combat::FALLEN, 0);
    assert_eq!((c.control_state, c.anim.status), (DYING, a_status(A_DIE_WOUNDED, false)));
}

/// Dying: dead and not Harry's target it is done, its collision left off; stopped on the ground its blood pools once and
/// the save marks it killed.
#[test]
fn dying_marks_it_killed() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.save.enemy_states = vec![u32::MAX];
    w.save.map = 0;
    let c = &mut w.chars.list[0];
    (c.control_state, c.health, c.flags, c.spawn_point) = (DYING, 0, combat::FALLEN, 5);
    w.harry.target = Some(0);
    die(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.flags & combat::FALLEN), (0, combat::FALLEN), "Harry targets it: not done");
    assert!(st(c).has(BLOOD_POOLED));
    assert_eq!(w.save.enemy_states[0], u32::MAX & !(1 << 5));

    w.harry.target = None;
    w.save.enemy_states[0] = u32::MAX;
    die(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.flags & combat::FALLEN, c.shape.state), (-1, 0, STATE_IGNORE));
    assert!(st(c).has(COLLISION_LEFT));
    assert_eq!(w.save.enemy_states[0], u32::MAX, "its blood pooled once");
}

/// The swipe: at keyframes 116-123 it steps at Harry beyond a metre; at 124-130 it hits from 0.8 metres up, a cry due;
/// standing it frees the group and walks on after 2.5 seconds; while it plays its timer is held at 0.
#[test]
fn the_swipe_on_the_floor() {
    let mut w = world_with(&[[0, -1000, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = SWIPE;
    c.anim.status = a_status(A_SWIPE, true);
    c.anim.time = 120 << 12;
    st_mut(c).timer = 500;
    w.harry.position = [0, 0, 2 * 4096];
    swipe(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.move_speed, st(c).timer), (q12(1.0), 0));

    let c = &mut w.chars.list[0];
    c.anim.time = 126 << 12;
    swipe(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.move_speed, c.attack.kind as i32, c.attack.tilt as i32), (0, FLOOR_SWIPE, deg(90.0)));
    assert_eq!(c.attack.position, [0, -1000 - q12(0.8), 0]);
    assert!(st(c).has(CRY_DUE));

    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = SWIPE;
    st_mut(c).timer = q12(2.5) as u16;
    *enemy::group_flags(&mut w) = SWIPING;
    w.harry.position = [0, 0, 2 * 4096];
    swipe(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.status), (WALK_TO_HARRY, a_status(A_WALK, false)));
    // Its timer was above zero: the group stays marked until it next starts from zero.
    assert_eq!(*enemy::group_flags(&mut w), SWIPING);

    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].control_state = SWIPE;
    *enemy::group_flags(&mut w) = SWIPING;
    swipe(&mut w, 0);
    assert_eq!(*enemy::group_flags(&mut w), 0, "its timer at zero: the group free");
}

/// The entrance: its animations wait until the script starts it, then play at 9.6 a second; hidden at keyframe 51, cried
/// once at 52-54.
#[test]
fn the_scripted_entrance() {
    let mut w = world_with(&[[0, 0, 0]]);
    let t = table(&w);
    let c = &mut w.chars.list[0];
    c.control_state = ENTER;
    c.anim.status = anim(2, true) as u8;
    c.anim.time = 51 << 12;
    run(&mut w, |w, s| enter(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((w.chars.map_anims[t][5].duration, c.anim.visible), (Duration::Constant(0), false), "waits; hidden");

    start_entrance(&mut w.chars.list[0]);
    w.chars.list[0].anim.time = 53 << 12;
    run(&mut w, |w, s| enter(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((w.chars.map_anims[t][5].duration, c.anim.visible), (Duration::Constant(q12(9.6)), true));
    assert!(st(c).has(ENTRANCE_CRIED));
}

/// A frame's update with its anim table written by its speed and difficulty: the swipe's duration by difficulty, the
/// walk's at 6 keyframes a metre, at least 9 while it turns, standing by its control state.
#[test]
fn the_durations_it_writes() {
    let duration_at = |difficulty: i32, status: u8, speed: i32, turning: bool, state: u8| {
        let mut w = world_with(&[[0, 0, 0]]);
        w.save.difficulty = difficulty;
        let c = &mut w.chars.list[0];
        (c.anim.status, c.move_speed, c.control_state) = (status, speed, state);
        st_mut(c).last_heading = if turning { 9 } else { 0 };
        animate(&mut w, 0);
        duration_of(&w, status)
    };
    assert_eq!(duration_at(EASY, 11, 0, false, IDLE), q12(15.0));
    assert_eq!(duration_at(NORMAL, 11, 0, false, IDLE), q12(23.0));
    assert_eq!(duration_at(HARD, 11, 0, false, IDLE), q12(34.0));
    assert_eq!(duration_at(NORMAL, 31, 0, false, LIE_IN_WAIT), q12(2.4));
    assert_eq!(duration_at(NORMAL, 31, 0, false, IDLE), q12(3.5));
    assert_eq!(duration_at(NORMAL, 29, 0, false, HANG), q12(1.2));
    assert_eq!(duration_at(NORMAL, 37, 4096, false, IDLE), q12(6.0));
    assert_eq!(duration_at(NORMAL, 37, 4096, true, IDLE), q12(9.0));
    assert_eq!(duration_at(NORMAL, 35, 1, false, IDLE), q12(2.0));
}

fn shape_top(status: i32, keyframe: i32, from: u8) -> i16 {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.anim.status = status as u8;
    c.anim.time = keyframe << 12;
    st_mut(c).shape_from = from;
    update_shape(&mut w, 0);
    w.chars.list[0].shape.top
}

/// The shape read from the rows each animation's keyframes name, across the stretches' ends as the game reads them: the
/// strike's last keyframe (row 17), the hit hanging's (row 19 + 7, reading into the drop's first), the drop's (row 26 + 13,
/// the hanging pose), the fall's (row 62), the recoil's and the collapse's (row 70 + 7, the standing pose), and each
/// pose's own.
#[test]
fn shape_rows() {
    let top = |row: i32| (10 * row) as i16;
    assert_eq!(shape_top(9, 115, 0), top(R_STRIKE_END));
    assert_eq!(shape_top(17, 165, 0), top(R_HIT_HANGING + 7));
    assert_eq!(shape_top(21, 191, 0), top(R_HANGING));
    assert_eq!(shape_top(33, 266, 0), top(R_FALL_END));
    assert_eq!(shape_top(19, 175, 0), top(R_RECOIL + 6));
    assert_eq!(shape_top(23, 201, 0), top(R_STANDING));
    assert_eq!(shape_top(11, 135, 0), top(R_LAST), "the swipe's last keyframe");
    assert_eq!(shape_top(29, 222, 0), top(R_HANGING));
    assert_eq!(shape_top(31, 232, 0), top(R_STANDING));
    assert_eq!(shape_top(3, 11, 0), top(R_ENTRANCE));
    assert_eq!(shape_top(27, 216, 0), top(R_LYING_WOUNDED));
    assert_eq!(shape_top(43, 136, 0), top(R_LYING_DROPPED));
    // Keyframes blending from the last animation's end.
    assert_eq!(shape_top(28, 0, 9), top(R_STRIKE_END));
    assert_eq!(shape_top(30, 0, 33), top(R_FALL_END));
    assert_eq!(shape_top(30, 0, 19), top(R_RECOIL_END));
    assert_eq!(shape_top(22, 0, 31), top(R_STANDING));
    assert_eq!(shape_top(26, 0, 23), top(R_COLLAPSE_END));
    assert_eq!(shape_top(24, 0, 21), top(R_DROP_END));
}

/// Its collision state: 4 while it falls off the ground, marked to fall, alive and not fallen; else 2; left alone once it
/// is done.
#[test]
fn collision_states() {
    let state_with = |flags: i16, chara_flags: i16, health: i32| {
        let mut w = world_with(&[[0, 0, 0]]);
        let c = &mut w.chars.list[0];
        st_mut(c).flags = flags;
        (c.flags, c.health) = (chara_flags, health);
        c.shape.state = STATE_NPC;
        update_shape(&mut w, 0);
        w.chars.list[0].shape.state
    };
    assert_eq!(state_with(WILL_FALL | AIRBORNE, 0, 1), STATE_4);
    assert_eq!(state_with(WILL_FALL, 0, 1), STATE_2);
    assert_eq!(state_with(WILL_FALL | AIRBORNE, combat::FALLEN, 1), STATE_2);
    assert_eq!(state_with(WILL_FALL | AIRBORNE, 0, 0), STATE_2);
    assert_eq!(state_with(COLLISION_LEFT, 0, 1), STATE_NPC);
}

/// Its cries: a hit waits 0.3 seconds, the cry of pain then quiet 0.75; a due cry quiets half a second; steps once per
/// stretch.
#[test]
fn cries_and_steps() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = DYING;
    st_mut(c).raise(HIT);
    run(&mut w, |w, s| play_sounds(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!(st(c).cry_timer, q12(-0.3) as i16);
    assert!(!st(c).has(HIT));

    let c = &mut w.chars.list[0];
    st_mut(c).cry_timer = -100;
    run(&mut w, |w, s| play_sounds(w, s, 0));
    assert_eq!(st(&w.chars.list[0]).cry_timer, q12(0.75) as i16);

    let c = &mut w.chars.list[0];
    st_mut(c).cry_timer = 0;
    st_mut(c).raise(CRY_DUE);
    run(&mut w, |w, s| play_sounds(w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!(st(c).cry_timer, q12(0.5) as i16);

    // The walk's first footfall stretch.
    let c = &mut w.chars.list[0];
    st_mut(c).cry_timer = 0;
    c.anim.status = 37;
    c.anim.time = 285 << 12;
    run(&mut w, |w, s| play_sounds(w, s, 0));
    assert_eq!(st(&w.chars.list[0]).step_1, 1);
    let c = &mut w.chars.list[0];
    c.anim.time = 300 << 12;
    run(&mut w, |w, s| play_sounds(w, s, 0));
    assert_eq!(st(&w.chars.list[0]).step_1, 0, "out of its keyframes it is free to sound again");

    // Its calls: only on the states that call, timers held down while one is waiting.
    let c = &mut w.chars.list[0];
    (c.anim.status, c.control_state) = (0, IDLE);
    st_mut(c).call_timer = 5000;
    run(&mut w, |w, s| play_sounds(w, s, 0));
    assert_eq!(st(&w.chars.list[0]).call_timer, 5000 - 136);
}

/// A Hanged Scratcher hanging over sparing ground (kind 7): a killing hit leaves it 1 health and three times in four
/// misses; it never falls from there, and the ceiling never ends over it.
#[test]
fn sparing_ground() {
    let dir = folder("hs-ground");
    with_services(&dir, |s| {
        let mut w = world_with(&[[-35 * 4096, -3 * 4096, 122 * 4096]]);
        let mut chunk_floor = collision();
        for surface in &mut chunk_floor.surfaces {
            surface.ground = GROUND_SPARING as u8;
        }
        let mut chunk = Chunk { file_x: -1, file_z: 3, cells: vec![Default::default(); 25], collision: chunk_floor, ..Chunk::default() };
        engine::named::write_record(&dir, "THRFF03", &mut chunk).unwrap();
        let mut index = Pictures3d::default();
        engine::named::write_record(&dir, pictures3d::INDEX, &mut index).unwrap();
        crate::map::set_map(&mut w, s, 0);
        w.harry.position = [-35 * 4096, 0, 122 * 4096];
        let camera = crate::maths::Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: w.harry.position.map(|p| p >> 4) };
        w.view.set_camera(camera);
        let mut frames = 0;
        while !crate::map::chunks_loaded(&mut w, s) {
            s.loads.settle();
            w.files.update(s.loads, s.textures);
            w.files.new_frame();
            frames += 1;
            assert!(frames < 100_000, "the chunk is not loaded");
        }
        assert_eq!(ground_kind(&mut w, -35 * 4096, 121 * 4096), GROUND_SPARING);
        assert!(ceiling_ends(&w.map.name, -35 * 4096, 121 * 4096), "x over -40, z over -9: open by its numbers");
        w.chars.list[0].position = [-35 * 4096, -3 * 4096, 121 * 4096];
        assert!(!no_ceiling(&mut w, 0), "never over sparing ground");

        let mut spared = (0, 0);
        for seed in 0..64u32 {
            w.random.seed = seed;
            let c = &mut w.chars.list[0];
            (c.control_state, c.health, c.damage, c.push) = (HANG, 1, 2, [0; 3]);
            c.anim.status = a_status(A_HANGING, true);
            c.kind_state = Default::default();
            take_damage(&mut w, 0);
            let c = &w.chars.list[0];
            assert_eq!(c.health, 1);
            assert!(!st(c).has(WILL_FALL));
            if c.control_state == HANG {
                spared.0 += 1;
            } else {
                spared.1 += 1;
                assert_eq!(c.control_state, HIT_HANGING);
            }
        }
        assert!(spared.0 > 0 && spared.1 > 0, "{spared:?}");
    });
}

/// Its values on the named line (none lost), and what they share.
#[test]
fn named_values() {
    let mut names = Vec::new();
    named(&HangedScratcher { flags: 3, run_speed: 7, ..HangedScratcher::default() }, &mut |name, value| names.push((name.to_string(), value)));
    assert_eq!(names.len(), 16);
    assert!(names.contains(&("hanged_scratcher.flags".to_string(), Value::Int(3))));
    assert!(names.contains(&("hanged_scratcher.run_speed".to_string(), Value::Int(7))));
    let mut shared = Vec::new();
    named_shared(&Shared { fall_anim_speed: 9 }, &mut |name, value| shared.push((name, value)));
    assert_eq!(shared, [("hanged_scratchers.fall_anim_speed".to_string(), Value::Int(9))]);
}

/// A new one through a whole `update`: it is set up, hanging 3.6 metres up, its values kept from frame to frame.
#[test]
fn the_whole_update_keeps_its_values() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    (c.control_state, c.state_step) = (NONE, 3);
    with_services(Path::new("/nonexistent"), |s| update(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.shape.state), (HANG_STILL, STATE_2));
    assert!(matches!(c.kind_state, KindState::HangedScratcher(_)));
    let first = st(c);
    with_services(Path::new("/nonexistent"), |s| update(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!(st(c).run_speed, first.run_speed);
}
