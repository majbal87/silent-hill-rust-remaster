// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Bloodsucker's tests, by the translation's rules (actor/enemy/bloodsucker.rs).

use std::path::Path;

use super::*;
use crate::anim::bones::IDENTITY;
use crate::chars::testing::{data as chars_data, with_services, world as chars_world};
use crate::chars::{KindModel, load_map_anims, named as chars_named};
use crate::records::maps::{CharacterAnim, Map};
use crate::records::tables3d::AttackKind;

const BLOODSUCKER_KIND: i32 = 21;

/// A world on `place`, whose Bloodsucker's table (30 entries) starts every status `s` at keyframe 10 + `s`.
fn world_on(place: &str) -> World {
    let mut d = chars_data();
    let anim_table: Vec<CharacterAnim> = (0..30u8)
        .map(|i| CharacterAnim {
            playback: CharacterAnim::ONCE,
            status: i,
            link_status: i,
            variable: false,
            duration: 4096,
            start_keyframe: 10 + i as i16,
            end_keyframe: 10 + i as i16,
        })
        .collect();
    d.maps.maps.push(Map {
        name: place.into(),
        kind: 0,
        anim_characters: vec!["bloodsucker".into()],
        anim_tables: vec![anim_table],
        ..Map::default()
    });
    d.tables3d.attack_kinds = vec![AttackKind::default(); 70];
    let mut w = chars_world(d);
    w.map.name = place.into();
    load_map_anims(&mut w);
    w.chars.list = vec![Character { id: 0, kind: BLOODSUCKER_KIND, used: true, ..Character::default() }];
    w.harry.position = [0, 0, 30 * 4096];
    w.harry.health = 100 << 12;
    w.harry.attack_received = -1;
    w.harry.attacker = -1;
    w.sound.requests.recording = true;
    w
}

fn run(f: impl FnOnce(&mut Services<'_>)) {
    with_services(Path::new("/nonexistent"), f);
}

/// Spawned to drink, in either copy: drinking from keyframe 81, its step back to 0; its values cleared, colliding as state
/// 4, its damage cleared.
#[test]
fn spawned_to_drink() {
    for place in ["map3_s03", "map7_s02"] {
        let mut w = world_on(place);
        let c = &mut w.chars.list[0];
        c.state_step = SPAWN_DRINKING;
        c.rotation[1] = 500;
        c.damage = 9;
        c.push = [1, 2, 3];
        c.bloodsucker_mut().hum = 77;
        init(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.state_step), (DRINKING, 0), "{place}");
        assert_eq!((c.anim.status as i32, c.anim.time, c.anim.keyframe), (anim(ANIM_DRINKING, true), 81 << 12, 81));
        assert_eq!((c.shape.state, c.heading, c.damage, c.push, c.bloodsucker().hum), (STATE_4, 500, 0, [0; 3], 0));
    }
}

/// At the three spots of map3_s03: the first with 1 health, roused at its spot, drinking until Harry has seen it so, then
/// the other statuses, from the animation's first keyframe. map7_s02's copy knows no spots.
#[test]
fn spawned_at_its_spots() {
    for (step, spot, status, health) in [(18, 0, 23, 1), (19, 1, 25, 0), (20, 2, 27, 0)] {
        let mut w = world_on("map3_s03");
        w.chars.list[0].state_step = step;
        init(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.state_step, c.health), (ROUSED, spot, health), "step {step}");
        assert_eq!((c.anim.status, c.anim.time, c.anim.keyframe), (status, (10 + status as i32) << 12, 10 + status as i16));
    }
    let mut w = world_on("map3_s03");
    w.save.set_story_flag(SEEN_DRINKING);
    w.chars.list[0].state_step = 18;
    init(&mut w, 0);
    assert_eq!(w.chars.list[0].anim.status, 17, "seen: the other status");

    let mut w = world_on("map7_s02");
    w.chars.list[0].state_step = 18;
    init(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.state_step), (NONE, 18), "map7_s02's copy leaves it");
}

/// Drinking: held at its drinking time past keyframe 81.
#[test]
fn drinking_held_by_its_time() {
    let mut c = Character::default();
    c.bloodsucker_mut().drink_time = 8192 + 5;
    drink(&mut c);
    assert_eq!(c.anim.time, (81 << 12) + 8192 + 5);
}

/// Roused and calm by Harry's place in the room: west of -140.75 it calms, east of -140.5 it rouses again; the hum's
/// goal and the status turned by spot; in map7_s02 roused does nothing.
#[test]
fn rousing_and_calming() {
    let mut w = world_on("map3_s03");
    let c = &mut w.chars.list[0];
    c.control_state = ROUSED;
    c.state_step = 1;
    c.anim.status = 11;
    w.harry.position[0] = CALMS_WEST_OF - 1;
    roused(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.anim.status, c.control_state, c.bloodsucker().hum_goal), (24, CALM, HUM_ROUSED));

    let c = &mut w.chars.list[0];
    c.anim.status = 25;
    w.harry.position[0] = ROUSES_EAST_OF;
    calm(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.anim.status, c.control_state, c.bloodsucker().hum_goal), (10, CALM, FULL), "the line itself: still calm");
    w.harry.position[0] = ROUSES_EAST_OF + 1;
    calm(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, ROUSED);

    let mut w = world_on("map7_s02");
    let c = &mut w.chars.list[0];
    c.control_state = ROUSED;
    c.anim.status = 9;
    w.harry.position[0] = CALMS_WEST_OF - 1;
    roused(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.anim.status, c.control_state, c.bloodsucker().hum_goal), (9, ROUSED, 0), "nothing in map7_s02");
}

/// Hurt: its spot's hurt statuses go on, any other turns to the first; the hum's goal by whether one is playing. Nothing in
/// map7_s02.
#[test]
fn hurt_statuses() {
    let mut w = world_on("map3_s03");
    let c = &mut w.chars.list[0];
    c.control_state = HURT;
    c.state_step = 1;
    c.anim.status = 9;
    hurt(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.anim.status, c.bloodsucker().hum_goal), (4, HUM_HURT_OVER), "turned to the first; a blend in");
    w.chars.list[0].anim.status = 5;
    hurt(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.anim.status, c.bloodsucker().hum_goal), (5, HUM_ROUSED), "one playing goes on");

    let mut w = world_on("map7_s02");
    w.chars.list[0].anim.status = 9;
    hurt(&mut w, 0);
    assert_eq!(w.chars.list[0].anim.status, 9);
}

/// Its hum, at its first spot only: started once (again after a menu), its loudness eased to its goal; its slurp while it
/// drinks, risen, then falling and stopped quiet.
#[test]
fn the_hum_and_the_slurp() {
    let mut w = world_on("map3_s03");
    w.chars.list[0].anim.status = 5;
    w.chars.list[0].bloodsucker_mut().hum_goal = 100;
    run(|s| update_sounds(&mut w, s, 0));
    assert_eq!(crate::sound::requests::take_made(&mut w), [HUM], "started once");
    let b = *w.chars.list[0].bloodsucker();
    assert_eq!((b.hum, b.flags), (68, HUMMING), "0.5 a second, this frame");
    run(|s| update_sounds(&mut w, s, 0));
    assert_eq!(w.chars.list[0].bloodsucker().hum, 100, "stops at its goal");
    assert_eq!(crate::sound::requests::take_made(&mut w), [] as [i32; 0]);

    w.sound.requests.music_flags = RESTART_LOOPS;
    run(|s| update_sounds(&mut w, s, 0));
    assert_eq!(crate::sound::requests::take_made(&mut w), [HUM], "after a menu it starts again");
    w.sound.requests.music_flags = 0;

    w.chars.list[0].anim.status = DRINKING_SEEN as u8;
    run(|s| update_sounds(&mut w, s, 0));
    assert_eq!(crate::sound::requests::take_made(&mut w), [SLURP]);
    let b = *w.chars.list[0].bloodsucker();
    assert_eq!((b.slurp, b.flags & SLURPING), (272, SLURPING));

    w.chars.list[0].anim.status = 5;
    run(|s| update_sounds(&mut w, s, 0));
    assert_eq!(w.chars.list[0].bloodsucker().slurp, 0);
    let flags = w.chars.list[0].bloodsucker().flags;
    assert_eq!(flags & SLURPING, SLURPING, "just at 0 it plays on");
    run(|s| update_sounds(&mut w, s, 0));
    assert_eq!(w.chars.list[0].bloodsucker().flags & SLURPING, 0, "quiet: stopped");

    let mut w = world_on("map3_s03");
    w.chars.list[0].state_step = 1;
    run(|s| update_sounds(&mut w, s, 0));
    assert_eq!(crate::sound::requests::take_made(&mut w), [] as [i32; 0], "its other spots are silent");
}

/// Its shape and lash follow the tip of its tube: 0.05 metres round the tip's place, the lash from 22/256 metres along
/// the tube, its attack started.
#[test]
fn the_tip_of_its_tube() {
    let mut w = world_on("map3_s03");
    let mut m = KindModel::default();
    m.kind = BLOODSUCKER_KIND;
    m.bones.fit(TIP + 1);
    for (i, b) in m.bones.list.iter_mut().enumerate() {
        b.parent = (i != 0).then_some(0);
        b.local = IDENTITY;
    }
    m.bones.list[TIP].local.translation = [10, -64, 20];
    w.chars.models.kinds.push(m);
    w.chars.list[0].position = [992, 0, 2000];
    w.chars.list[0].anim.status = 5;
    animate(&mut w, 0);
    let s = &w.chars.list[0].shape;
    // The root is placed at the character's place (1/16 of 992 and 2000, the root's own 1/256-metre units).
    assert_eq!((s.top, s.bottom, s.height, s.eyes), (-64 * 16 - 204, -64 * 16 + 204, -64 * 16 + 204, -64 * 16));
    assert_eq!((s.radius, s.outer_radius), (204, 204));
    assert_eq!((s.box_x, s.box_z), (s.cylinder_x, s.cylinder_z));
    assert_eq!((s.box_x as i32, s.box_z as i32), (160, 320));
    let a = &w.chars.list[0].attack;
    assert_eq!((a.kind as i32, a.heading, a.tilt), (LASH, LASH_AIM, LASH_AIM));
    assert_eq!(a.position, [992 + 160, (-64 - 22) * 16, 2000 + 320]);
}

/// A frame: set up when new, its control run.
#[test]
fn the_frame() {
    let mut w = world_on("map3_s03");
    w.chars.list[0].state_step = SPAWN_DRINKING;
    run(|s| update(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.anim.time), (DRINKING, 81 << 12));
    assert_eq!(c.bloodsucker().flags, HUMMING);
}

/// On the named line as the character's kind state.
#[test]
fn on_the_named_line() {
    let mut w = world_on("map3_s03");
    w.chars.list[0].bloodsucker_mut().hum_goal = 33;
    let line = chars_named(&w);
    assert!(line.iter().any(|(name, value)| name == "chars.0.bloodsucker.hum_goal" && *value == Value::Int(33)));
}
