// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The story characters' rules that turn on a keyframe or a place (Dahlia, Lisa, the ghost child, Kaufmann).

use std::path::Path;
use std::sync::Arc;

use super::npc::{DAHLIA, GHOST_CHILD_ALESSA, KAUFMANN, LISA};
use super::testing::{anim as test_anim, data, with_services, world};
use super::{Character, KindModel, bloody_lisa, dahlia, ghost_child_alessa, kaufmann, lisa, load_map_anims};
use crate::World;
use crate::records::maps::{CharacterAnim, Map};

/// A table every status has an entry in: each from keyframe `status` to the next.
fn table() -> Vec<CharacterAnim> {
    (0..64u8)
        .map(|status| CharacterAnim {
            playback: CharacterAnim::LOOP,
            status,
            link_status: status | 1,
            variable: false,
            duration: 40_960,
            start_keyframe: status as i16,
            end_keyframe: status as i16 + 1,
        })
        .collect()
}

/// A world on `place` with `name`'s table, `kind`'s model, and that character (set up) in place 0 in control state `state`.
fn scene(place: &str, name: &str, kind: i32, state: i32) -> World {
    let mut d = data();
    d.maps.maps.push(Map { name: place.into(), anim_tables: vec![table()], anim_characters: vec![name.into()], ..Map::default() });
    let mut w = world(d);
    w.map.name = place.into();
    load_map_anims(&mut w);
    let file = Arc::new(test_anim());
    let mut m = KindModel::default();
    (m.kind, m.anim_file) = (kind, Some(Arc::clone(&file)));
    crate::anim::init_bones(&file, &mut m.bones);
    m.skeleton.init(24);
    w.chars.models.kinds.push(m);
    w.chars.list = vec![Character { kind, used: true, control_state: 1, ..Character::default() }];
    let c = &mut w.chars.list[0];
    (c.anim.unlocked, c.anim.visible, c.npc.control_state) = (true, true, state);
    w.harry.position = [0, 0, 30 * 4096];
    w
}

/// At `keyframe`, not playing on (the keyframe stays where it is put).
fn at_keyframe(w: &mut World, keyframe: i16) {
    let c = &mut w.chars.list[0];
    (c.state_step, c.anim.keyframe) = (1, keyframe);
    c.npc.frozen = 1;
}

/// Lisa's state 7 leads on to standing at keyframe 72, at its first step.
#[test]
fn lisa_leads_on() {
    let mut w = scene("map3_s04", "lisa", LISA, 7);
    at_keyframe(&mut w, 72);
    with_services(Path::new("/nonexistent"), |s| lisa::update(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.npc.control_state, c.state_step), (20, 0));
}

/// The ghost child's state 6 leads on to 7 at keyframe 63; a walk takes the scripted speed.
#[test]
fn ghost_child() {
    let mut w = scene("map7_s01", "ghost_child_alessa", GHOST_CHILD_ALESSA, 6);
    at_keyframe(&mut w, 63);
    ghost_child_alessa::update(&mut w, 0);
    assert_eq!(w.chars.list[0].npc.control_state, 7);
    let mut w = scene("map7_s01", "ghost_child_alessa", GHOST_CHILD_ALESSA, 2);
    w.chars.list[0].npc.script_speed = 4096;
    w.chars.list[0].npc.frozen = 1;
    ghost_child_alessa::update(&mut w, 0);
    let c = &w.chars.list[0];
    assert_eq!((c.anim.status, c.npc.move_speed, c.move_speed), (4, 4096, 4096));
}

/// Lisa in blood walks only in state 6; her first frame sets her up.
#[test]
fn bloody_lisa_walks_in_state_6() {
    let mut w = scene("map7_s01", "bloody_lisa", super::npc::BLOODY_LISA, 6);
    w.chars.list[0].control_state = 0;
    w.chars.list[0].npc.frozen = 1;
    with_services(Path::new("/nonexistent"), |s| bloody_lisa::update(&mut w, s, 0));
    let c = &w.chars.list[0];
    assert_eq!((c.control_state, c.npc.control_state), (1, 0), "set up: its control state cleared");
}

/// Kaufmann's state 7: the shot once from keyframe 95, its sound once; state 9 sets flag 198 only from keyframe 139 while
/// its animation plays.
#[test]
fn kaufmann_shot_and_flag() {
    let mut w = scene("map3_s00", "kaufmann", KAUFMANN, 7);
    w.sound.requests.recording = true;
    at_keyframe(&mut w, 94);
    with_services(Path::new("/nonexistent"), |s| kaufmann::update(&mut w, s, 0));
    assert!(!w.chars.kaufmann_shot);
    at_keyframe(&mut w, 95);
    with_services(Path::new("/nonexistent"), |s| kaufmann::update(&mut w, s, 0));
    assert!(w.chars.kaufmann_shot);

    let mut w = scene("map3_s00", "kaufmann", KAUFMANN, 9);
    at_keyframe(&mut w, 139);
    w.chars.list[0].anim.status = 15;
    with_services(Path::new("/nonexistent"), |s| kaufmann::update(&mut w, s, 0));
    assert!(w.save.story_flag(198));

    let mut w = scene("map3_s00", "kaufmann", KAUFMANN, 9);
    at_keyframe(&mut w, 139);
    w.chars.list[0].anim.status = 14;
    with_services(Path::new("/nonexistent"), |s| kaufmann::update(&mut w, s, 0));
    assert!(!w.save.story_flag(198), "not while blending");
}

/// Dahlia's state 16 leads to standing at keyframe 103; state 19 spills its blood once from keyframe 40.
#[test]
fn dahlia_states() {
    let mut w = scene("map2_s01", "dahlia", DAHLIA, 16);
    at_keyframe(&mut w, 103);
    with_services(Path::new("/nonexistent"), |s| dahlia::update(&mut w, s, 0));
    assert_eq!(w.chars.list[0].npc.control_state, 5);

    let mut w = scene("map2_s01", "dahlia", DAHLIA, 19);
    w.chars.list.push(Character { kind: DAHLIA, used: true, ..Character::default() });
    at_keyframe(&mut w, 39);
    with_services(Path::new("/nonexistent"), |s| dahlia::update(&mut w, s, 0));
    assert!(!w.chars.dahlia_blood_spilt);
    at_keyframe(&mut w, 40);
    with_services(Path::new("/nonexistent"), |s| dahlia::update(&mut w, s, 0));
    assert!(w.chars.dahlia_blood_spilt);
}
