// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Twinfeeler's rules on a made-up pit, with values from the translation (actor/enemy/twinfeeler.rs and effects.rs).

use std::path::Path;
use std::sync::Arc;

use super::*;
use crate::chars::testing::{anim as test_anim, data, with_services, world};
use crate::chars::{KindModel, load_map_anims};
use crate::records::maps::{CharacterAnim, Map};

const KIND: i32 = 20;

fn table() -> Vec<CharacterAnim> {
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

/// A world on map4_s03 with a Twinfeeler set up (its model loaded, 56 parts, control state `state`), Harry 2 metres in front of it.
fn with_twinfeeler(state: u8) -> World {
    let mut d = data();
    d.maps.maps.push(Map { name: "map4_s03".into(), anim_tables: vec![table()], anim_characters: vec!["twinfeeler".into()], ..Map::default() });
    let mut w = world(d);
    w.map.name = "map4_s03".into();
    load_map_anims(&mut w);
    let anim = Arc::new(test_anim());
    let mut m = KindModel::default();
    (m.kind, m.anim_file) = (KIND, Some(Arc::clone(&anim)));
    crate::anim::init_bones(&anim, &mut m.bones);
    m.bones.fit(56);
    m.skeleton.init(56);
    w.chars.models.kinds.push(m);
    w.chars.list = vec![Character { kind: KIND, used: true, control_state: state, ..Character::default() }];
    w.chars.list[0].anim.visible = true;
    w.chars.twinfeeler.awake = true;
    w.harry.position = [q12(118.0), 0, q12(139.0)];
    w.clock.delta_time = 136;
    w
}

fn frame(w: &mut World) {
    with_services(Path::new("/nonexistent"), |s| update(w, s, 0));
}

/// Set up and asked to rise for the fight before its first frame: state step 12 becomes its control state.
#[test]
fn a_rise_asked_before_it_is_set_up() {
    let mut c = Character::default();
    c.control_state = CRAWL;
    start_first_rise(&mut c);
    assert_eq!((c.control_state, c.state_step), (CRAWL, FIRST_RISE));
    c.control_state = IDLE;
    send_underground(&mut c);
    assert_eq!((c.control_state, c.state_step), (TUNNEL, 0));
}

/// Underground idle: health kept aside (-1), still, 10 metres down.
#[test]
fn waits_underground() {
    let mut w = with_twinfeeler(IDLE);
    w.chars.list[0].health = 500;
    frame(&mut w);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.twinfeeler().kept_health, c.position[1], c.move_speed, c.state_step), (-1, 500, q12(10.0), 0, 1));
    assert_ne!(c.twinfeeler().flags & UNDERGROUND, 0);
}

/// The first rise: its dirt starts and 0.7 s later it surfaces, rising at 1.8 metres a second.
#[test]
fn first_rise_surfaces_after_the_wait() {
    let mut w = with_twinfeeler(FIRST_RISE);
    frame(&mut w);
    assert_eq!(w.chars.list[0].position[0], q12(118.5));
    assert_eq!(w.chars.twinfeeler.dirt.slots[0].kind, Some(dirt::Kind::Resurface));
    w.chars.list[0].twinfeeler_mut().dig_timer = -1;
    frame(&mut w);
    let c = &w.chars.list[0];
    assert_eq!((c.state_step, c.anim.status as i32), (2, enemy::anim(RESURFACE, false)));
    assert_eq!(c.twinfeeler().flags & UNDERGROUND, 0);
}

/// Tunnelling out: the rise to spit next, facing Harry from a spot a metre back along the line to him.
#[test]
fn tunnel_comes_up_facing_harry() {
    let mut w = with_twinfeeler(TUNNEL);
    w.chars.list[0].state_step = 1;
    w.chars.list[0].twinfeeler_mut().dig_timer = -1;
    frame(&mut w);
    let c = &w.chars.list[0];
    assert_eq!(c.control_state, RISE_TO_SPIT);
    let to_harry = maths::atan2(w.harry.position[0] - c.position[0], w.harry.position[2] - c.position[2]);
    let off = wrap_signed(to_harry - c.rotation[1] as i32);
    assert!(off.abs() < 3, "{off}");
}

/// A hit at 20 health or less: beaten, health -1, Harry takes no damage from it from then, the stand-up first by the animation's table.
#[test]
fn beaten_at_twenty_health() {
    let mut w = with_twinfeeler(INCH_FORWARD);
    let c = &mut w.chars.list[0];
    c.health = q12(25.0);
    c.damage = q12(10.0);
    set_status(c, enemy::anim(INCHING, true));
    frame(&mut w);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.control_state, c.state_step), (-1, BEATEN, 1));
    assert_eq!(c.anim.status as i32, enemy::anim(IDLE_TO_STAND, false));
    assert!(w.harry.damage_disabled);
    assert_eq!(c.twinfeeler().stand_first, 0);
}

/// A hit with health above 20: the push kept, the health down, no state change.
#[test]
fn a_hit_above_twenty_goes_on() {
    let mut w = with_twinfeeler(INCH_FORWARD);
    let c = &mut w.chars.list[0];
    c.health = q12(100.0);
    c.damage = q12(10.0);
    c.push = [4096, 0, 0];
    c.state_step = 1;
    set_status(c, enemy::anim(INCHING, true));
    frame(&mut w);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.control_state), (q12(90.0), BURROW));
    assert_eq!(c.twinfeeler().hurt, q12(10.0));
}

/// Its parts under the ground by keyframe: rising at keyframe 0, the groups from the second on; burrowing at keyframe 32 + 4, one group.
#[test]
fn parts_under_the_ground() {
    let mut w = with_twinfeeler(IDLE);
    w.chars.list[0].anim.time = 0;
    hide_parts(&mut w, 0);
    let nodes = &w.chars.models.kind(KIND).unwrap().skeleton.nodes;
    assert!(!nodes[17].hidden, "group 0 is out");
    assert!(nodes[15].hidden, "group 1 is under");
    w.chars.list[0].anim.time = 36 << 12;
    hide_parts(&mut w, 0);
    let nodes = &w.chars.models.kind(KIND).unwrap().skeleton.nodes;
    assert!(nodes[17].hidden, "the first group has gone in");
    assert!(!nodes[15].hidden);
    w.chars.list[0].anim.time = 200 << 12;
    hide_parts(&mut w, 0);
    assert!(w.chars.models.kind(KIND).unwrap().skeleton.nodes.iter().all(|n| !n.hidden));
}

/// The patch it inches on: inside it, off it.
#[test]
fn the_patch() {
    assert!(!off_patch(PATCH[0] + 1, PATCH[1] + 1));
    assert!(off_patch(PATCH[0], PATCH[1] + 1));
    assert!(off_patch(PATCH[0] + PATCH[2], PATCH[1] + 1));
}

/// The cell grid: open, closed, off the edge.
#[test]
fn cells() {
    assert!(cell_open(0, 1));
    assert!(!cell_open(0, 0));
    assert!(!cell_open(9, 1));
    assert!(!cell_open(0, 5));
}

/// A leg that crossed its mark: changed, then the same reads no change.
#[test]
fn a_leg_crosses_its_mark() {
    let mut bits = 0xFFFFu16;
    assert!(crossed_mark(3, -40, -30, &mut bits));
    assert_eq!(bits & 8, 0);
    assert!(!crossed_mark(3, -40, -30, &mut bits));
    assert!(crossed_mark(3, -20, -30, &mut bits));
    assert_eq!(bits & 8, 8);
}

/// The larva: a kind of three by its spawn's step, its height from its own table on the first frame, its size scaled in; a hit starts its death.
#[test]
fn a_larva() {
    let mut w = with_twinfeeler(NONE);
    w.chars.twinfeeler.awake = false;
    w.chars.list[0].state_step = 19;
    frame(&mut w);
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.state_step, c.health, c.position[1], c.rotation[0], c.rotation[1]), (CRAWL, 1, 1, -409, -91, -1365));
    assert_eq!(c.shape.state, STATE_NPC);
    w.chars.list[0].damage = 1;
    frame(&mut w);
    assert_eq!(w.chars.list[0].health, 0);
}

/// A heat grid spread: each cell the mean of the one below it, the one before it, itself and the one after it.
#[test]
fn the_heat_spreads() {
    let mut w = with_twinfeeler(IDLE);
    let mut heat = w.chars.twinfeeler.dirt.clouds[0].heat;
    heat[1 + 12] = 200;
    w.chars.twinfeeler.dirt.clouds[0].heat = heat;
    w.chars.twinfeeler.dirt.clouds[0].life = q12(1.0);
    w.chars.twinfeeler.dirt.clouds[0].brightness = 0;
    frame(&mut w);
    // The cell above (row 0, column 0) took a quarter of it; life has aged.
    let c = &w.chars.twinfeeler.dirt.clouds[0];
    assert_eq!(c.heat[1], 50);
    assert_eq!(c.life, q12(1.0) - 136);
}

/// A burrow's dirt throws its clods and breaks the ground once.
#[test]
fn a_burrow_breaks_the_ground() {
    let mut w = with_twinfeeler(BURROW);
    w.chars.list[0].position = [q12(118.0), 0, q12(140.0)];
    w.chars.list[0].rotation[1] = 0;
    frame(&mut w);
    let d = &w.chars.twinfeeler.dirt;
    assert_eq!(d.slots[0].kind, Some(dirt::Kind::Burrow));
    assert_eq!(d.cracks[0].timer, q12(8.0) - 136);
    assert_eq!(d.rubble[0].timer, q12(4.5) - 136);
    assert_eq!(d.clouds.iter().filter(|c| c.clod).count(), 5);
}
