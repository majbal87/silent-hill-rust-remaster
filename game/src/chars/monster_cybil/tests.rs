// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Monster Cybil's rules: her set-up, her hits, her two bodies apart on one bone set, her shots and the choke.

use std::path::Path;
use std::sync::Arc;

use super::*;
use crate::chars::testing::{anim as test_anim, data, with_services, world};
use crate::chars::{KindModel, load_map_anims};
use crate::records::maps::{CharacterAnim, Map};

/// A table of `n` entries, each status playing keyframes status..status+1 at a second each.
fn table(n: u8) -> Vec<CharacterAnim> {
    (0..n)
        .map(|status| CharacterAnim {
            playback: if status % 2 == 0 { CharacterAnim::BLEND_LINEAR } else { CharacterAnim::LOOP },
            status,
            link_status: status | 1,
            variable: false,
            duration: 4096,
            start_keyframe: status as i16,
            end_keyframe: status as i16 + 1,
        })
        .collect()
}

/// A world on map6_s04 with her table, her model (the test animation) and her in place 0, set up already (her model's control
/// state 1), at the origin; Harry `distance` metres ahead on z.
fn with_her(state: i32, distance: i32) -> World {
    let mut d = data();
    d.maps.maps.push(Map { name: "map6_s04".into(), anim_tables: vec![table(44)], anim_characters: vec!["monster_cybil".into()], ..Map::default() });
    let mut w = world(d);
    w.map.name = "map6_s04".into();
    load_map_anims(&mut w);
    let anim = Arc::new(test_anim());
    let mut m = KindModel::default();
    (m.kind, m.anim_file) = (MONSTER_CYBIL, Some(Arc::clone(&anim)));
    crate::anim::init_bones(&anim, &mut m.bones);
    m.skeleton.init(24);
    w.chars.models.kinds.push(m);
    w.chars.list = vec![Character { kind: MONSTER_CYBIL, used: true, control_state: 1, ..Character::default() }];
    let c = &mut w.chars.list[0];
    (c.anim.unlocked, c.anim.visible) = (true, true);
    c.npc.control_state = state;
    c.health = q12(4000.0);
    w.harry.position = [0, 0, distance * 4096];
    w.harry.health = q12(100.0);
    w.harry.attacker = -1;
    w.harry.attack_received = -1;
    w.clock.delta_time = 136;
    w
}

fn frame(w: &mut World) {
    with_services(Path::new("/nonexistent"), |s| update(w, s, 0));
}

fn put(w: &mut World, f: impl FnOnce(&mut MonsterCybil)) {
    let mut m = w.chars.list[0].mc();
    f(&mut m);
    w.chars.list[0].kind_state = KindState::MonsterCybil(m);
}

/// Her first frame: both bodies on, 4000 health, ten shots, arm level, colliding as an NPC.
#[test]
fn set_up_on_her_first_frame() {
    let mut w = with_her(ARMED, 30);
    w.chars.list[0].control_state = 0;
    w.chars.list[0].health = 7;
    frame(&mut w);
    let c = &w.chars.list[0];
    let m = c.mc();
    assert_eq!((c.control_state, m.upper.control_state, c.health, m.shots_left, m.aim_pitch as i32), (1, 1, q12(4000.0), 10, LEVEL));
    assert_eq!(c.shape.state, STATE_NPC);
    assert!(m.upper.anim.visible && m.upper.anim.unlocked);
    assert_eq!(c.flags & (NO_RADIO_STATIC | HIT), NO_RADIO_STATIC | HIT);
}

/// A hit: half its damage off her health, heading away from Harry, her recent damage counted; on a horse the whole damage and she
/// staggers; a scene's control state takes none.
#[test]
fn her_hits() {
    let mut w = with_her(ARMED, 30);
    w.chars.list[0].damage = 400;
    frame(&mut w);
    let c = &w.chars.list[0];
    assert_eq!((c.damage, c.health), (0, q12(4000.0) - 200));
    assert_eq!(c.mc().heading_offset, -2048);
    assert_eq!(c.npc.reset_control_state, 200);

    let mut w = with_her(ARMED, 30);
    put(&mut w, |m| m.upper_action = RIDE);
    w.chars.list[0].damage = 400;
    frame(&mut w);
    let c = &w.chars.list[0];
    assert_eq!((c.health, c.mc().upper_action), (q12(4000.0) - 400, STAGGER));

    let mut w = with_her(AWAIT_UNARMED, 30);
    w.chars.list[0].damage = 400;
    frame(&mut w);
    assert_eq!((w.chars.list[0].damage, w.chars.list[0].health), (400, q12(4000.0)));
}

/// Out of shots she is disarmed: control state 3 and the story flag.
#[test]
fn out_of_shots() {
    let mut w = with_her(ARMED, 30);
    put(&mut w, |m| {
        m.lower_action = WALK;
        m.upper_action = WALK;
        m.shots_left = 0;
    });
    frame(&mut w);
    assert_eq!(w.chars.list[0].npc.control_state, OUT_OF_SHOTS);
    assert!(w.save.story_flag(DISARMED));
}

/// The walk's rate: by the body's keyframe, circling or not; none while another status plays or she has no action.
#[test]
fn the_walks_rate() {
    let mut m = MonsterCybil { lower_action: WALK, ..MonsterCybil::default() };
    let at = |k: i16, status: u8| ModelAnim { status, keyframe: k, ..ModelAnim::default() };
    assert_eq!(walk_rate(&at(5, 3), &m), 98304);
    m.walk_mode = CIRCLING;
    assert_eq!(walk_rate(&at(5, 3), &m), 65536);
    assert_eq!(walk_rate(&at(5, 4), &m), 0);
    m.lower_action = 0;
    assert_eq!(walk_rate(&at(5, 3), &m), 0);
}

/// The two bodies play apart: the lower body from the hips down, the upper from the root to the right hand.
#[test]
fn two_bodies_one_bone_set() {
    let lower = LOWER_BODY_BONES;
    let upper = UPPER_BODY_BONES;
    assert_eq!(lower & upper, 0);
    assert_ne!(upper & (1 << RIGHT_HAND), 0);
    assert_eq!(lower & (1 << RIGHT_HAND), 0);
}

/// Choking Harry drains 4 health a second of his and lets go once he is free.
#[test]
fn the_choke() {
    let mut w = with_her(UNARMED, 1);
    put(&mut w, |m| {
        m.lower_action = CHOKE;
        m.upper_action = CHOKE;
        m.upper.state_step = 1;
    });
    w.chars.list[0].state_step = 1;
    (w.harry.attacker, w.harry.attack_received) = (0, 66);
    frame(&mut w);
    assert_eq!(w.harry.damage, 136 * 4);
    assert_eq!(w.chars.list[0].mc().upper_action, CHOKE);
    w.harry.attacker = -1;
    frame(&mut w);
    assert_eq!((w.harry.damage, w.chars.list[0].mc().upper_action, w.chars.list[0].mc().lower_action), (0, LET_GO, LET_GO));
}

/// The rings' counts; the outer horses face the other way.
#[test]
fn the_spots_tables() {
    assert_eq!((RING_OUTER.len(), RING_MIDDLE.len(), RING_INNER.len()), (12, 8, 4));
    assert_eq!(horse_heading(0), (HORSE_HEADINGS[0] as i32 - 2048) as i16);
    assert_eq!(horse_heading(6), HORSE_HEADINGS[6]);
}

/// Her model made and one part of it shown (on bone 1), so that she is drawn; the camera turned away from the park (every
/// place of it out of the picture).
fn drawn_and_out_of_sight(w: &mut World) {
    use crate::records::models::{Model, Models};
    let library = Models {
        models: vec![Model { name: "01BODY_T".into(), ..Model::default() }],
        draw_order: crate::records::chunks::Numbers(vec![0]),
        ..Models::default()
    };
    let parts = models::LibraryParts(&library);
    let her = &mut w.chars.models.kinds[0];
    her.made = true;
    her.skeleton.init(1);
    her.skeleton.assign_parts(&parts);
    her.skeleton.number_bones_by_name(&parts);
    her.skeleton.show_all(true);
    w.view.world_to_view.rotation = [[-4096, 0, 0], [0, 4096, 0], [0, 0, -4096]];
}

/// A game step of hers, drawn and handed over as the step's frame.
fn step_drawn(w: &mut World, frames: &mut engine::scene::Frames) {
    w.clock.ticks += 1;
    with_services(Path::new("/nonexistent"), |s| {
        update(w, s, 0);
        // (Her real animations move every bone each step; the test's moves none of her bodies': marked out of date.)
        for bone in &mut w.chars.models.kinds[0].bones.list {
            bone.fresh = 0;
        }
        models::draw(w, 0);
        models::hand_over(w, s);
        frames.hand_over(s.scene);
    });
}

/// Where a frame draws her (her part's bone; metres).
fn drawn_at(f: &engine::scene::Frame) -> [f32; 3] {
    f.characters[0].bones[1].translation
}

/// The pictures between the last two game steps show her where the last step has her, never on the way there.
fn not_walked(frames: &engine::scene::Frames) {
    let (before, after) = (drawn_at(frames.previous()), drawn_at(frames.current()));
    assert!((after[0] - before[0]).abs() + (after[2] - before[2]).abs() > 2.0, "drawn at the new place: {before:?} to {after:?}");
    for t in [0.25, 0.5, 0.75] {
        assert_eq!(drawn_at(&frames.blended(t)), after, "between the two steps she is where the game placed her (t = {t})");
    }
}

/// Kept out of the picture for 61 steps she is placed at a hidden spot (here the outer ring's by Harry, who stands on it):
/// placed, not walked. The pictures between the two game steps show her at the spot, never along the line to it (Version 1
/// draws one picture a step: at the old place, then at the new). The step after she walks again and is blended as ever.
#[test]
fn her_hidden_step_is_not_walked_in_the_picture() {
    let mut w = with_her(ARMED, 30);
    drawn_and_out_of_sight(&mut w);
    w.harry.position = [CENTRE_X + RING_OUTER[3][0], 0, CENTRE_Z + RING_OUTER[3][1]];
    w.chars.list[0].position = [CENTRE_X + q12(3.5), 0, CENTRE_Z];
    put(&mut w, |m| (m.lower_action, m.upper_action, m.walk_mode, m.shots_left) = (WALK, WALK, TOWARD_HARRY, 10));
    let mut frames = engine::scene::Frames::new();
    step_drawn(&mut w, &mut frames);
    let was = w.chars.list[0].position;
    put(&mut w, |m| m.count = 60);
    step_drawn(&mut w, &mut frames);
    let now = w.chars.list[0].position;
    assert!(length_q8(now[0] - was[0], now[2] - was[2]) > q12(2.0), "placed at the hidden spot: {was:?} to {now:?}");
    not_walked(&frames);
    step_drawn(&mut w, &mut frames);
    assert!(!frames.current().characters[0].cut, "walking again: blended");
}

/// Her first step on a horse puts her on it (the walk's rule chose a hidden one): placed, not walked, so the pictures between
/// the two game steps show her on the horse. Riding on she is blended as ever.
#[test]
fn her_mount_is_not_walked_in_the_picture() {
    let mut w = with_her(ARMED, 30);
    drawn_and_out_of_sight(&mut w);
    w.harry.position = [CENTRE_X, 0, CENTRE_Z + q12(9.0)];
    w.chars.list[0].position = [CENTRE_X - q12(7.0), 0, CENTRE_Z - q12(3.0)];
    put(&mut w, |m| (m.lower_action, m.upper_action, m.walk_mode, m.shots_left) = (WALK, WALK, TOWARD_HARRY, 10));
    let mut frames = engine::scene::Frames::new();
    step_drawn(&mut w, &mut frames);
    // As the walk's rule leaves her when it finds a hidden horse.
    let mut m = w.chars.list[0].mc();
    m.horse = 3;
    both_to(&mut w.chars.list[0], &mut m, RIDE);
    w.chars.list[0].kind_state = KindState::MonsterCybil(m);
    step_drawn(&mut w, &mut frames);
    let c = &w.chars.list[0];
    assert_eq!((c.position[0], c.position[2]), (HORSES_X[3] + CENTRE_X, HORSES_Z[3] + CENTRE_Z), "on the horse");
    not_walked(&frames);
    step_drawn(&mut w, &mut frames);
    assert!(!frames.current().characters[0].cut, "riding on: blended");
}
