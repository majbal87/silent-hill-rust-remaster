// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Puppet Nurse's and Doctor's tests, with the numbers the player's disc holds (convert/src/maps/kinds/puppet.rs
//! checks them there) and the translation's rules (actor/enemy/puppet_nurse.rs), counting frames.

use std::path::Path;

use super::*;
use crate::anim::bones::IDENTITY;
use crate::chars::testing::{data as chars_data, with_services, world as chars_world};
use crate::chars::{KindModel, load_map_anims, named as chars_named};
use crate::records::maps::{CharacterAnim, KindNumbers, Map};
use crate::records::tables3d::AttackKind;

/// The disc's numbers for one copy of the code.
fn tables() -> KindTables {
    let table = |name: &str, values: &[i32]| KindNumbers { name: name.into(), values: values.to_vec() };
    let mut keyframe_sounds = vec![0; 580];
    keyframe_sounds[16] = 3;
    keyframe_sounds[369] = 2;
    let sounds = [1506, 1507, 1508, 1509, 1510, 1511, 1512, 1512, 1519, 1513, 1514, 1515, 1516, 1517, 1518, 1512, 1512, 1519];
    let loudness = [128, 128, 128, 128, 160, 255, 128, 128, 128, 128, 128, 128, 128, 168, 255, 128, 128, 128];
    KindTables {
        character: "puppet_nurse".into(),
        shapes: vec![],
        numbers: vec![
            table("health", &[0x2E_E000, 0x19_0000, 0x28_A000, 0x32_0000]),
            table("flinch_damage", &[0x12_C000, 0x15_E000, 0x9_6000, 0x15_E000]),
            table("range", &[0x1000, 0x1000, 0x1000, 0x1800]),
            table("walk_speed", &[0x1000; 4]),
            table("size", &[0x1185, 0x1000, 0x1000, 0x1000]),
            table("sound_set", &[1, 0, 0, 0]),
            table("swing_attack", &[58, 57, 57, 57]),
            table("push_taken", &[0x5000, 0x7800, 0x7800, 0x7800]),
            table("hurt_sounds", &[3, 3, 4, 5]),
            table("sounds", &sounds),
            table("sound_loudness", &loudness),
            table("keyframe_sounds", &keyframe_sounds),
            table("fall_pools", &[14, 15]),
            table("fall_statuses", &[8, 6]),
            table("sight", &[12288, 16384, 2048]),
            table("sight_ahead", &[12288, 20480, 0]),
            table("hearing", &[0x800, 0x800, 0x1333]),
            table("hunt_stances", &[22, 22, 24, 26]),
            table("hunt_twitches", &[14, 16]),
            table("pace_stances", &[22, 22, 24, 26]),
        ],
    }
}

/// An anim table of 46 entries, every one once on keyframe `first`.
fn anim_table_of(first: i16) -> Vec<CharacterAnim> {
    (0..46u8)
        .map(|i| CharacterAnim { playback: CharacterAnim::ONCE, status: i, link_status: i, variable: false, duration: 4096, start_keyframe: first, end_keyframe: first })
        .collect()
}

/// A puppet at `position` (index `i` in the list, spawn point `i`), facing +z, standing, a nurse's first stats row.
fn puppet(i: usize, position: [i32; 3]) -> Character {
    let mut c = Character { id: i as i32, kind: PUPPET_NURSE, used: true, spawn_point: i as i32, position, health: 0x19_0000, ..Character::default() };
    c.control_state = HUNT;
    c.state_step = 1;
    c.anim.status = plays(ANIM_STAND);
    c.shape.state = STATE_NPC;
    c.nurse_mut().stats = 1;
    c
}

/// A world on map3_s03 with the numbers, both anim tables (the doctor's first keyframe 200, the nurse's 100), attack
/// kinds 0 (hurt kind 2), 56 (the grab) and 57 (the swing), puppets at `places`, Harry 30 metres ahead, alive, not held.
fn world_with(places: &[[i32; 3]]) -> World {
    let mut d = chars_data();
    d.maps.maps.push(Map {
        name: "map3_s03".into(),
        kind: 0,
        anim_characters: vec!["puppet_nurse".into(), "puppet_doctor".into()],
        anim_tables: vec![anim_table_of(100), anim_table_of(200)],
        kind_tables: vec![tables()],
        ..Map::default()
    });
    let mut kinds = vec![AttackKind::default(); 70];
    kinds[0].hurt_kind = 2;
    kinds[56] = AttackKind { reach: 2457, near_reach: 1228, damage: 5, least_size: [1638, 1638, 0], shot_interval: 1638, shots: 102, rays_per_shot: 6, hit_start: 0, hit_length: 200, hurt_kind: 5, hurt_sound: 5, ..AttackKind::default() };
    kinds[57] = kinds[56].clone();
    d.tables3d.attack_kinds = kinds;
    let mut w = chars_world(d);
    w.map.name = "map3_s03".into();
    w.clock.frames = 2;
    w.sound.requests.recording = true;
    load_map_anims(&mut w);
    w.chars.list = places.iter().enumerate().map(|(i, &at)| puppet(i, at)).collect();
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

/// A model of the kind with 17 bones, each a child of the root by `offsets` (1/256 metre), the root at no turn and no
/// move.
fn give_bones(w: &mut World, kind: i32, offsets: &[(usize, [i32; 3])]) {
    let mut m = KindModel::default();
    m.kind = kind;
    m.bones.fit(17);
    for (i, b) in m.bones.list.iter_mut().enumerate() {
        b.parent = (i != 0).then_some(0);
        b.local = IDENTITY;
    }
    for &(bone, translation) in offsets {
        m.bones.list[bone].local.translation = translation;
    }
    w.chars.models.kinds.push(m);
}

fn run(f: impl FnOnce(&mut Services<'_>)) {
    with_services(Path::new("/nonexistent"), f);
}

/// The sounds it played since the last asking.
fn played(w: &mut World) -> Vec<i32> {
    std::mem::take(&mut w.sound.requests.played)
}

/// The spawn's state step picks palette, head and how it starts: step 1 pacing, head 1, palette 0, the first nurse
/// stats; step 14 waiting, head 2, palette 1, the second; step 27 roaming, head 3, palette 2, the third. Each from
/// keyframe 459, blending into the stand, 0.3 metres wide, home where it stands.
#[test]
fn set_up_from_the_spawn_step() {
    for (step, state, palette, head, stats, health) in
        [(1, PACE, 0, 1, 1, 0x19_0000), (14, WAIT, 1, 2, 2, 0x28_A000), (27, HUNT, 2, 3, 3, 0x32_0000)]
    {
        let mut w = world_with(&[[4096, 0, 8192]]);
        let c = &mut w.chars.list[0];
        c.control_state = NONE;
        c.state_step = step;
        c.kind_state = KindState::None;
        init(&mut w, 0, false);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.state_step), (state, 0), "step {step}");
        assert_eq!((c.palette, c.nurse().head, c.nurse().stats), (palette, head, stats), "step {step}");
        assert_eq!(c.health, health, "step {step}");
        assert_eq!((c.anim.status, c.anim.time, c.anim.keyframe, c.anim.alpha), (blend(ANIM_STAND), 459 << 12, 459, 0));
        assert_eq!((c.nurse().home_x, c.nurse().home_z, c.shape.radius, c.shape.state), (4096, 8192, 1228, STATE_NPC));
        assert_eq!(c.flags & HIT, HIT);
    }
}

/// The doctor: palette 0, head 1, the first stats row, 750 health, and the doctor's anim table.
#[test]
fn the_doctor_takes_the_first_stats() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.kind = PUPPET_DOCTOR;
    c.control_state = NONE;
    c.state_step = 14;
    init(&mut w, 0, true);
    let c = &w.chars.list[0];
    assert_eq!((c.palette, c.nurse().head, c.nurse().stats, c.health), (0, 1, DOCTOR_STATS, 0x2E_E000));
    assert_eq!(w.chars.map_anims[anim_table(&w, 0)][0].start_keyframe, 200);
    w.chars.list[0].nurse_mut().stats = 1;
    assert_eq!(w.chars.map_anims[anim_table(&w, 0)][0].start_keyframe, 100, "a nurse's row: the nurse's table");
}

/// A hit standing: the health lost, the push kept, the damage gathered; past its flinch threshold it flinches and starts
/// counting again; a blow over 320 always does; at 120 health or less it falls, pushed or not; fallen it dies on the next
/// hit; dead on the ground it does nothing more.
#[test]
fn the_damage_rules() {
    let hit = |w: &mut World, amount: i32, push: [i32; 3]| {
        let c = &mut w.chars.list[0];
        c.damage = amount;
        c.push = push;
        c.attack_received = 0;
        run(|s| take_damage(w, s, 0));
    };
    let mut w = world_with(&[[0, 0, 0]]);
    hit(&mut w, 100 << 12, [10, 20, 30]);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.nurse().push, c.nurse().damage_since_flinch), (0x19_0000 - (100 << 12), [10, 20, 30], 100 << 12));
    assert_eq!((c.control_state, c.damage, c.push), (HUNT, 0, [0; 3]), "under its threshold, no flinch; its hit cleared");
    assert_eq!(played(&mut w), [1510], "hurt kind 2's sound of the nurse's set");

    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].nurse_mut().damage_since_flinch = 0x15_E000 - 100;
    hit(&mut w, 101, [0; 3]);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.state_step, c.nurse().damage_since_flinch), (FLINCH, 0, 0));

    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].health = 0x32_0000;
    hit(&mut w, (320 << 12) + 1, [0; 3]);
    assert_eq!(w.chars.list[0].control_state, FLINCH, "one blow over 320");

    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].health = (120 << 12) + 100;
    hit(&mut w, 100, [0; 3]);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.nurse().fall, c.health), (FALL, 1, 120 << 12), "at 120 it falls, straight");

    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].health = 50;
    hit(&mut w, 100, [8192, 0, 0]);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.health), (FALL_PUSHED, 0), "a hard push aside");

    w.chars.list[0].health = 10;
    w.chars.list[0].anim.status = plays(ANIM_FALLEN_A);
    played(&mut w);
    hit(&mut w, 5, [0; 3]);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.nurse().fall, c.anim.status), (0, 2, blend(ANIM_DIES_LYING)), "fallen: dead on the next hit");
    assert_eq!(played(&mut w), [1510, 1507], "its hurt sound, then dying");

    hit(&mut w, 5, [0; 3]);
    assert_eq!(w.chars.list[0].nurse().fall, 2, "dead: no more");
}

/// The chainsaw's and the rock drill's attacks (tap, hold, multitap) make no hurt sound.
#[test]
fn power_tools_make_no_hurt_sound() {
    let mut w = world_with(&[[0, 0, 0]]);
    for attack in [5, 15, 25, 2, 12, 22] {
        w.chars.list[0].attack_received = attack;
        assert_eq!(hurt_sound(&w, 0), None, "attack {attack}");
    }
    w.chars.list[0].attack_received = 0;
    assert_eq!(hurt_sound(&w, 0), Some(4), "hurt kind 2");
}

/// The swing's first step: its first swing unless `swing` is set (below Hard), `swing` then whether Harry is held, a
/// second on the timer. Its blow landing past the second plays its sound once. Back to hunting after the swing; held Harry
/// no longer attacked, it backs off.
#[test]
fn a_swing() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 3112];
    w.chars.list[0].control_state = ATTACK;
    w.chars.list[0].state_step = 0;
    w.chars.list[0].nurse_mut().swing = 1;
    w.harry.holders[0] = 3;
    run(|s| attack(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.anim.status, c.nurse().swing, c.state_step, c.nurse().timer), (blend(ANIM_SWING_2), 1, 1, 4096));

    w.save.difficulty = HARD;
    let c = &mut w.chars.list[0];
    c.state_step = 0;
    c.nurse_mut().swing = 1;
    run(|s| attack(&mut w, s, 0));
    assert_eq!(w.chars.list[0].anim.status, blend(ANIM_SWING), "on Hard always the first");
    w.save.difficulty = 0;

    w.harry.attack_received = 57;
    let c = &mut w.chars.list[0];
    c.nurse_mut().timer = -1;
    c.nurse_mut().flags = HIT_HARRY;
    played(&mut w);
    run(|s| attack(&mut w, s, 0));
    assert_eq!(w.chars.list[0].nurse().timer, q12(100.0) - 136);
    assert_eq!(played(&mut w), [1506]);

    w.chars.list[0].anim.status = blend(ANIM_WALK);
    run(|s| attack(&mut w, s, 0));
    assert_eq!(w.chars.list[0].control_state, HUNT);

    w.chars.list[0].control_state = ATTACK;
    w.chars.list[0].state_step = 1;
    w.chars.list[0].anim.status = plays(ANIM_SWING);
    w.harry.attack_received = -1;
    run(|s| attack(&mut w, s, 0));
    assert_eq!(w.chars.list[0].control_state, BACK_OFF, "swing set and Harry no longer attacked");
}

/// Keeping its striking distance: toward 0 when too far or there, -0.02 when too close; turning when over 10 degrees off.
#[test]
fn keeping_the_striking_distance() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 2000];
    w.chars.list[0].move_speed = 100;
    keep_striking_distance(&mut w, 0);
    assert_eq!(w.chars.list[0].move_speed, q12(-0.02), "too close: backing, down 544 a frame, stopping at -0.02");
    w.harry.position = [0, 0, 8000];
    keep_striking_distance(&mut w, 0);
    assert_eq!(w.chars.list[0].move_speed, 0, "far: toward 0");
    w.harry.position = [4096, 0, 3112];
    keep_striking_distance(&mut w, 0);
    assert_ne!(w.chars.list[0].rotation[1], 0, "more than 10 degrees off: it turns");
}

/// The grab: reaching (no hold yet) it swings at Harry when someone else holds him, or lets go past 1.5 seconds; caught
/// he loses the grab's damage every 1.5 seconds; broken free it backs off. Its timer counts.
#[test]
fn the_grab() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 3194];
    let c = &mut w.chars.list[0];
    c.control_state = GRAB;
    c.state_step = 0;
    grab(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.anim.status, c.state_step, c.nurse().timer), (blend(ANIM_GRAB), 1, 136));
    w.harry.holders[1] = 9;
    grab(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.state_step, c.anim.status), (ATTACK, 0, blend(ANIM_WALK)), "someone else holds him");

    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 3194];
    let c = &mut w.chars.list[0];
    c.control_state = GRAB;
    c.state_step = 1;
    c.nurse_mut().timer = GRAB_INTERVAL + 1;
    grab(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, MISS, "past 1.5 seconds it lets go");

    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 3194];
    w.harry.attack_received = 56;
    let c = &mut w.chars.list[0];
    c.control_state = GRAB;
    c.state_step = 1;
    c.nurse_mut().flags = HIT_HARRY;
    grab(&mut w, 0);
    assert_eq!(w.chars.list[0].state_step, 2, "caught");
    w.chars.list[0].nurse_mut().timer = GRAB_INTERVAL;
    grab(&mut w, 0);
    assert_eq!((w.harry.damage, w.chars.list[0].nurse().timer), (5 << 12, 136), "the grab's damage, the timer again");
    w.harry.attack_received = -1;
    grab(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, BACK_OFF, "he broke free");
}

/// A grab's hold: 0.78 metres in front, 0.85 when he faces away; stepping 0.6 either way close in, 0.2 from farther;
/// turning to face him over 4 degrees.
#[test]
fn holding_a_grab() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, GRAB_REACH + q12(0.1)];
    w.chars.list[0].move_speed = q12(0.6) - 1;
    hold_grab(&mut w, 0);
    assert_eq!(w.chars.list[0].move_speed, q12(0.6), "0.1 too far: toward 0.6");
    w.harry.position = [0, 0, GRAB_REACH + q12(0.3)];
    w.chars.list[0].move_speed = q12(0.2) + 1;
    hold_grab(&mut w, 0);
    assert_eq!(w.chars.list[0].move_speed, q12(0.2), "0.3 too far: toward 0.2");
    w.harry.rotation[1] = 2048;
    w.harry.position = [0, 0, GRAB_REACH_BEHIND];
    w.chars.list[0].move_speed = 1;
    hold_grab(&mut w, 0);
    assert_eq!(w.chars.list[0].move_speed, 0, "there, he faces away: stopped");
    w.harry.position = [0, 0, GRAB_REACH_BEHIND + q12(0.55)];
    w.chars.list[0].move_speed = 7;
    hold_grab(&mut w, 0);
    assert_eq!(w.chars.list[0].move_speed, 7, "over 0.5 too far: left alone");
}

/// Closing in at its last step: alone (or Harry held) it swings within 0.15 metres; with another puppet near and nobody
/// holding Harry it grabs within 0.1, reading the list as it stands: a puppet of another kind, of its own spawn point,
/// down, dead or 4 metres off counts for nothing; one past the original's six places does.
#[test]
fn the_group_grab() {
    let close = |others: Vec<Character>| {
        let mut w = world_with(&[[0, 0, 0]]);
        w.harry.position = [0, 0, STRIKING_DISTANCE + q12(0.05)];
        w.harry.health = 100 << 12;
        w.chars.list.extend(others);
        let c = &mut w.chars.list[0];
        c.control_state = CLOSE_IN;
        c.state_step = 2;
        c.anim.status = plays(ANIM_STEP_IN);
        close_in(&mut w, 0);
        w.chars.list[0].control_state
    };
    assert_eq!(close(vec![]), ATTACK, "alone it swings");
    let near = [4096, 0, 0];
    assert_eq!(close(vec![puppet(1, near)]), GRAB, "another up and near: it grabs");
    assert_eq!(close(vec![Character { kind: 7, ..puppet(1, near) }]), ATTACK, "another kind");
    assert_eq!(close(vec![Character { spawn_point: 0, ..puppet(1, near) }]), ATTACK, "its own spawn point");
    assert_eq!(close(vec![Character { flags: DOWN, ..puppet(1, near) }]), ATTACK, "down");
    assert_eq!(close(vec![Character { health: 0, ..puppet(1, near) }]), ATTACK, "dead");
    assert_eq!(close(vec![puppet(1, [17_000, 0, 0])]), ATTACK, "over 4 metres off");
    assert_eq!(close(vec![Character { kind: PUPPET_DOCTOR, ..puppet(1, near) }]), GRAB, "a doctor counts");
    let mut many: Vec<Character> = (1..7).map(|i| Character { kind: 7, ..puppet(i, near) }).collect();
    many.push(puppet(7, near));
    assert_eq!(close(many), GRAB, "past six places");
    // Harry held: it swings instead, whoever is near.
    let mut w = world_with(&[[0, 0, 0], near]);
    w.harry.position = [0, 0, STRIKING_DISTANCE + q12(0.05)];
    w.harry.holders[0] = 5;
    w.chars.list[0].control_state = CLOSE_IN;
    w.chars.list[0].state_step = 2;
    w.chars.list[0].anim.status = plays(ANIM_STEP_IN);
    close_in(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, ATTACK);
}

/// Closing in to swing, the swing it will make is whether Harry is frozen.
#[test]
fn the_swing_chosen_by_harry_frozen() {
    for frozen in [false, true] {
        let mut w = world_with(&[[0, 0, 0]]);
        w.harry.position = [0, 0, STRIKING_DISTANCE + q12(0.05)];
        w.harry.frozen = frozen;
        let c = &mut w.chars.list[0];
        c.control_state = CLOSE_IN;
        c.state_step = 2;
        c.anim.status = plays(ANIM_STEP_IN);
        close_in(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.nurse().swing), (ATTACK, frozen as i16));
    }
}

/// List order: the first of two puppets down this frame is down for the second as it runs, which then swings alone; run
/// the other way round, the second's fall comes after and the first still finds it up.
#[test]
fn the_group_grab_reads_list_order() {
    let at_harry = |w: &mut World, who: usize| {
        let c = &mut w.chars.list[who];
        c.control_state = CLOSE_IN;
        c.state_step = 2;
        c.anim.status = plays(ANIM_STEP_IN);
    };
    let near = [4096, 0, 0];
    let mut w = world_with(&[near, [0, 0, 0]]);
    w.harry.position = [0, 0, STRIKING_DISTANCE + q12(0.05)];
    let c = &mut w.chars.list[0];
    c.control_state = FALL;
    c.state_step = 0;
    at_harry(&mut w, 1);
    run(|s| fall(&mut w, s, 0, 0));
    assert_eq!(w.chars.list[0].flags & DOWN, DOWN);
    close_in(&mut w, 1);
    assert_eq!(w.chars.list[1].control_state, ATTACK, "the first is already down");

    let mut w = world_with(&[[0, 0, 0], near]);
    w.harry.position = [0, 0, STRIKING_DISTANCE + q12(0.05)];
    at_harry(&mut w, 0);
    close_in(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, GRAB, "the second, later in the list, is still up");
}

/// Falling: not while a flinch plays; its sound, status by variant, out of the way of collisions. Lying dead and not
/// targeted it is laid to rest; lying alive at the end of the fall it stays down.
#[test]
fn falling() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = FALL;
    c.state_step = 0;
    c.anim.status = plays(ANIM_FLINCH);
    run(|s| fall(&mut w, s, 0, 0));
    assert_eq!(w.chars.list[0].state_step, 0, "waits for the flinch");
    w.chars.list[0].anim.status = blend(ANIM_STAND);
    played(&mut w);
    run(|s| fall(&mut w, s, 0, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.anim.status, c.shape.state, c.flags & DOWN, c.state_step), (8, STATE_4, DOWN, 1));
    assert_eq!(played(&mut w), [1508]);

    let c = &mut w.chars.list[0];
    c.anim.status = plays(ANIM_FALLEN_B);
    c.health = 100;
    run(|s| fall(&mut w, s, 0, 0));
    assert_eq!(w.chars.list[0].anim.status, blend(ANIM_LYING), "alive at a fall's end: stays down");

    let c = &mut w.chars.list[0];
    c.anim.status = plays(ANIM_FALLEN_A);
    c.health = 0;
    c.id = 9;
    w.harry.target = Some(9);
    run(|s| fall(&mut w, s, 0, 0));
    assert_eq!(w.chars.list[0].health, 0, "Harry's target: not yet");
    w.harry.target = None;
    run(|s| fall(&mut w, s, 0, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.shape.state, c.nurse().flags & LAID_TO_REST), (-1, STATE_IGNORE, LAID_TO_REST));
}

/// Twitches and a flinch: the sound and the status once, then back to hunting at the walk.
#[test]
fn a_twitch_and_a_flinch() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.control_state = TWITCH_B;
    c.state_step = 0;
    played(&mut w);
    run(|s| twitch(&mut w, s, 0, 1));
    assert_eq!(w.chars.list[0].anim.status, blend(ANIM_TWITCH_B));
    assert_eq!(played(&mut w), [1508], "variant 1: sound 2");
    w.chars.list[0].anim.status = blend(ANIM_WALK);
    run(|s| twitch(&mut w, s, 0, 1));
    assert_eq!((w.chars.list[0].control_state, w.chars.list[0].state_step), (HUNT, 0));

    let c = &mut w.chars.list[0];
    c.control_state = FLINCH;
    c.state_step = 0;
    run(|s| flinch(&mut w, s, 0));
    assert_eq!(w.chars.list[0].anim.status, blend(ANIM_FLINCH));
}

/// Backing off: it waits as long as Harry's heading is off a right angle to its own, then steps back; slowing at a random
/// 0.80-0.92; at the walk, on Hard it always hunts.
#[test]
fn backing_off() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.rotation[1] = 1024 + 300;
    let c = &mut w.chars.list[0];
    c.control_state = BACK_OFF;
    c.state_step = 0;
    back_off(&mut w, 0);
    assert_eq!((w.chars.list[0].nurse().timer, w.chars.list[0].state_step), (300, 1));
    w.chars.list[0].nurse_mut().timer = -1;
    back_off(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.move_speed, c.anim.status, c.state_step), (q12(-1.0), blend(ANIM_BACK_OFF), 2));
    let speed = c.move_speed;
    back_off(&mut w, 0);
    let moved = w.chars.list[0].move_speed - speed;
    assert!((q12(0.8) * 136 >> 12..=(q12(0.8) + 511) * 136 >> 12).contains(&moved), "slowing at a random rate: {moved}");
    w.chars.list[0].anim.status = blend(ANIM_WALK);
    w.save.difficulty = HARD;
    back_off(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, HUNT);
}

/// The light it senses Harry by: lit, dark with the flashlight, or otherwise dark.
#[test]
fn the_light_row() {
    let mut w = world_with(&[[0, 0, 0]]);
    for (flags, row) in [(0, 0), (2, 1), (1, 2), (3, 2)] {
        w.environment.current.preset.flags = flags;
        assert_eq!(light(&w), row, "flags {flags}");
    }
}

/// On Harry: he is seen ahead within its sight (lit: 3 metres plus 3 straight ahead), not behind at 5 metres; heard, it
/// keeps on him for a second.
#[test]
fn on_harry_by_sight_and_hearing() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 5 * 4096];
    assert!(on_harry(&mut w, 0, 5 * 4096), "ahead, within 6 metres");
    w.harry.position = [0, 0, -5 * 4096];
    assert!(!on_harry(&mut w, 0, 5 * 4096), "behind, past 3 metres");
    w.harry.step_loudness = 255;
    assert!(on_harry(&mut w, 0, 5 * 4096), "heard");
    assert_eq!(w.chars.list[0].nurse().heard_timer, 4096);
    w.harry.step_loudness = 0;
    let mut frames = 0;
    while on_harry(&mut w, 0, 5 * 4096) {
        frames += 1;
        assert!(frames < 100);
    }
    assert_eq!(frames, 30, "a second at 136 a frame: 4096 / 136 rounded up, less the last");
}

/// Hunting: at step 0 it picks a heading and moves on; with Harry near and ahead it closes in.
#[test]
fn hunting_closes_in() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 2 * 4096];
    w.chars.list[0].state_step = 0;
    hunt(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.state_step, c.attack.phase), (CLOSE_IN, 0, NO_ATTACK), "within 3 times its range, ahead");
    assert!(c.move_speed > 0, "it walked at its pace");

    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 5 * 4096];
    w.chars.list[0].state_step = 1;
    hunt(&mut w, 0);
    assert_eq!((w.chars.list[0].control_state, w.chars.list[0].state_step), (HUNT, 2), "seen but too far: chasing");
}

/// Waiting and pacing go to hunting once on Harry.
#[test]
fn waiting_and_pacing() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 2 * 4096];
    let c = &mut w.chars.list[0];
    c.control_state = WAIT;
    c.state_step = 0;
    c.anim.status = 0;
    wait(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!(c.control_state, HUNT);
    assert!(c.anim.status == blend(ANIM_TWITCH_A) || c.anim.status == blend(ANIM_TWITCH_B));

    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, 2 * 4096];
    let c = &mut w.chars.list[0];
    c.control_state = PACE;
    c.state_step = 0;
    pace(&mut w, 0);
    assert_eq!(w.chars.list[0].control_state, HUNT);

    let mut w = world_with(&[[0, 0, 0]]);
    w.harry.position = [0, 0, -15 * 4096];
    let c = &mut w.chars.list[0];
    c.control_state = PACE;
    c.state_step = 0;
    pace(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!(c.control_state, PACE);
    assert_eq!(c.move_speed, 190, "up by 1.4 a second, this frame, toward 0.27");
}

/// Moved by its own speed along its heading plus a share of the push; its own speed restored, the push dying away (its
/// square shifted down by the step's frames).
#[test]
fn moved_with_its_push() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.move_speed = 500;
    c.nurse_mut().push = [8192, 0, -8192];
    move_with_push(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!(c.move_speed, 500);
    assert_eq!(c.nurse().push, [4096, 0, -4096]);
}

/// Fitted to its bones while drawn: the box from its head down to its lower shin, its middle between head and torso, the
/// cylinder around the four bones. Unseen: a fixed box 1.7 metres tall.
#[test]
fn the_shape_fitted_to_the_bones() {
    let mut w = world_with(&[[0, 0, 0]]);
    give_bones(
        &mut w,
        PUPPET_NURSE,
        &[(TORSO_BONE, [0, -256, 0]), (HEAD_BONE, [0, -400, 0]), (RIGHT_SHIN_BONE, [64, -40, 0]), (LEFT_SHIN_BONE, [-64, -80, 64])],
    );
    let c = &mut w.chars.list[0];
    c.anim.visible = true;
    c.shape.radius = 1228;
    update_shape(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.shape.top, c.shape.bottom, c.shape.height, c.shape.eyes), (-6400 - 1024, 0, -1280, -5248));
    assert_eq!((c.shape.box_x, c.shape.box_z), (0, 512));
    let circle = maths::sqrt12(1280) as i32 / 2;
    assert_eq!((c.shape.radius as i32, c.shape.outer_radius as i32), (circle + 204, circle));
    assert_eq!((c.shape.cylinder_x, c.shape.cylinder_z), (0, 128), "1/32 metre toward its middle");

    w.chars.list[0].anim.visible = false;
    w.chars.list[0].position[1] = 100;
    update_shape(&mut w, 0);
    let s = &w.chars.list[0].shape;
    assert_eq!((s.bottom, s.height, s.top, s.eyes), (100, 100, 100 - 6963, 100 - 4096));
}

/// Its blow: from its hand at Harry, marking the hit; not outside the swing and the grab.
#[test]
fn its_blow() {
    let mut w = world_with(&[[0, 0, 0]]);
    give_bones(&mut w, PUPPET_NURSE, &[]);
    w.harry.position = [0, 0, 2048];
    let c = &mut w.chars.list[0];
    c.control_state = GRAB;
    c.anim.status = plays(ANIM_GRAB);
    c.anim.time = 101 << 12;
    check_blow(&mut w, 0);
    assert_eq!(w.chars.list[0].nurse().flags & HIT_HARRY, HIT_HARRY);
    assert_eq!((w.harry.attack_received, w.harry.attacker), (GRAB_ATTACK, 0));
    w.chars.list[0].control_state = HUNT;
    check_blow(&mut w, 0);
    assert_eq!(w.chars.list[0].nurse().flags & HIT_HARRY, 0, "cleared each frame");
}

/// Its animation: placed, its root scaled to its size (the doctor's 1.094); the keyframe's sound when it changed.
#[test]
fn animated() {
    let mut w = world_with(&[[0, 0, 0]]);
    give_bones(&mut w, PUPPET_NURSE, &[]);
    let c = &mut w.chars.list[0];
    c.nurse_mut().stats = DOCTOR_STATS;
    c.anim.status = 0;
    run(|s| animate(&mut w, s, 0));
    let root = w.chars.models.kind_mut(PUPPET_NURSE).unwrap().bones.list[0];
    assert_eq!((root.local.rotation[0][0], root.fresh), (0x1185, 0));

    // The keyframe moved onto keyframe 16 (a footstep sound): `animate` plays what it moved to; here no animation is
    // loaded, so the time is moved by hand between the readings.
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].anim.time = 16 << 12;
    assert_eq!(keyframe_sound(&w, 0), 8, "kind 3");
    w.chars.list[0].anim.time = 369 << 12;
    assert_eq!(keyframe_sound(&w, 0), 7, "kind 2");
    w.chars.list[0].anim.time = 0;
    assert_eq!(keyframe_sound(&w, 0), NO_SOUND);
    w.chars.list[0].anim.time = 1000 << 12;
    assert_eq!(keyframe_sound(&w, 0), NO_SOUND, "past the table: none");
}

/// Each frame runs its pieces when it takes time; a frame of no time only animates (no state change, no damage taken).
#[test]
fn the_frame() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].control_state = NONE;
    w.chars.list[0].state_step = 10;
    run(|s| update(&mut w, s, 0));
    assert_eq!(w.chars.list[0].nurse().head, 1 + 3 % 3, "set up first");

    let mut w = world_with(&[[0, 0, 0]]);
    w.clock.delta_time = 0;
    w.chars.list[0].damage = 50;
    run(|s| update(&mut w, s, 0));
    assert_eq!(w.chars.list[0].damage, 50, "no time: its hit waits");

    // The doctor's update names the doctor's stats.
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.kind = PUPPET_DOCTOR;
    c.control_state = NONE;
    c.state_step = 1;
    run(|s| update_doctor(&mut w, s, 0));
    assert_eq!(w.chars.list[0].nurse().stats, DOCTOR_STATS);
}

/// A state changed this frame runs again at once: flinched in `take_damage`, its flinch starts this very frame.
#[test]
fn a_new_state_starts_at_once() {
    let mut w = world_with(&[[0, 0, 0]]);
    let c = &mut w.chars.list[0];
    c.damage = (320 << 12) + 1;
    c.attack_received = 0;
    c.health = 0x32_0000;
    run(|s| update(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.state_step, c.anim.status), (FLINCH, 1, blend(ANIM_FLINCH)));
}

/// On the named line as the character's kind state.
#[test]
fn on_the_named_line() {
    let mut w = world_with(&[[0, 0, 0]]);
    w.chars.list[0].nurse_mut().timer = 77;
    let line = chars_named(&w);
    assert!(line.iter().any(|(name, value)| name == "chars.0.puppet_nurse.timer" && *value == Value::Int(77)));
}
