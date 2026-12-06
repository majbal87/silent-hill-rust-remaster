// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What the story characters' code shares (decisions MOVE, CHARDATA): a script sets a story character's control state
//! (`Npc`), its code plays that state's animation from its own anim table (set on the state's first step), moves it at
//! the speed the state gives along its heading, plays its footsteps and sounds at the animation's keyframes, and turns
//! it by its turn for the frame. Also the running map's switch of whose anim table a story character's scripts read
//! (`anim_table`: its start keyframe and where its animation is, for the scripts' waits).
//!
//! The helpers Cheryl's code first needed stay beside the update (`super::start`, `reset_if_asked`, `slow_to_stop`,
//! `reset_collision`); the ones the later story characters add are here.
//!
//! Facts: the translation's actor/npc/mod.rs (the helpers), actor/common.rs:957-1046 (the maps' switch, the start
//! keyframe and the playback state), and their Version 2 copies.
//!
//! Fixed numbers here, who decided them (the game's own, all): the walking speed 1.25 m/s and its easing (down 0.5,
//! up 0.4 a second); the story characters' kind numbers; each map's switch.

use super::footsteps::footstep_sound;
use super::{Character, pace, with_space};
use crate::World;
use crate::anim::{self, AnimInfo, PLAYBACK_INVALID, Pose};
use crate::chars::enemy;
use crate::maths::{self, Order};

/// The story characters' kinds the maps' switch names (Cheryl's is `super::CHERYL`).
pub const SPLIT_HEAD: i32 = 14;
pub const MONSTER_CYBIL: i32 = 24;
pub const CYBIL: i32 = 26;
pub const ENDING_CYBIL: i32 = 27;
pub const DAHLIA: i32 = 30;
pub const ENDING_DAHLIA: i32 = 31;
pub const LISA: i32 = 32;
pub const BLOODY_LISA: i32 = 33;
pub const ALESSA: i32 = 34;
pub const GHOST_CHILD_ALESSA: i32 = 35;
pub const INCUBATOR: i32 = 36;
pub const BLOODY_INCUBATOR: i32 = 37;
pub const KAUFMANN: i32 = 38;
pub const ENDING_KAUFMANN: i32 = 39;
pub const GHOST_DOCTOR: i32 = 42;

/// The walking speed most story characters keep while a script walks them (1.25 m/s), and how fast they ease to it:
/// down by 0.5 a second, up by 0.4 (4.12, the decimal values rounded down).
const WALK_SPEED: i32 = 5120;
const WALK_SLOWING: i32 = 2048;
const WALK_SPEEDING: i32 = 1638;

/// The running map's anim table named `character` (`records::maps::Map::anim_characters`): its place among the map's
/// tables (`w.chars.map_anims`); none where the map has none.
pub fn table_named(w: &World, character: &str) -> Option<usize> {
    w.data.maps.map(&w.map.name)?.anim_characters.iter().position(|c| c == character)
}

/// Whose anim table a story character of kind `kind` reads on place `place` (each place's copy of the game's switch:
/// one place's only story character takes every kind); `for_start`: the switch of the start keyframe, which differs
/// from the playback state's on map5_s02 and map5_s03 (none), map7_s02 (Lisa and Lisa in blood, no ghost doctor) and
/// map7_s03 (Lisa's kind reads Lisa in blood's table, the start keyframe asks for Lisa in blood's kind). None where the
/// place's switch has no case (map3_s02 and map6_s02 have none at all): the original then reads the anim info at
/// address 0; here there is none (common.rs:972-1025).
pub fn story_table(place: &str, kind: i32, for_start: bool) -> Option<&'static str> {
    let table = match place {
        "map0_s00" => "cheryl",
        "map0_s01" | "map4_s01" => "cybil",
        "map2_s01" | "map3_s06" => "dahlia",
        "map3_s00" => "kaufmann",
        "map5_s02" | "map5_s03" if !for_start => "kaufmann",
        "map3_s04" | "map4_s04" | "map7_s00" => "lisa",
        "map6_s01" if kind == CYBIL => "cybil",
        "map6_s01" => "dahlia",
        "map6_s04" => match kind {
            MONSTER_CYBIL => "monster_cybil",
            DAHLIA => "dahlia",
            ALESSA => "alessa",
            _ => return None,
        },
        "map7_s01" => match kind {
            GHOST_CHILD_ALESSA => "ghost_child_alessa",
            LISA => "lisa",
            BLOODY_LISA => "bloody_lisa",
            _ => return None,
        },
        "map7_s02" => match kind {
            DAHLIA => "dahlia",
            GHOST_CHILD_ALESSA => "ghost_child_alessa",
            KAUFMANN => "kaufmann",
            GHOST_DOCTOR if !for_start => "ghost_doctor",
            LISA if for_start => "lisa",
            BLOODY_LISA if for_start => "bloody_lisa",
            _ => return None,
        },
        "map7_s03" => match kind {
            CYBIL | ENDING_CYBIL => "cybil",
            DAHLIA | ENDING_DAHLIA => "dahlia",
            ALESSA => "alessa",
            KAUFMANN | ENDING_KAUFMANN => "kaufmann",
            LISA if !for_start => "bloody_lisa",
            BLOODY_LISA if for_start => "bloody_lisa",
            INCUBATOR => "incubator_cutscene",
            BLOODY_INCUBATOR => "bloody_incubator",
            _ => return None,
        },
        _ => return None,
    };
    Some(table)
}

/// Which of the running map's anim tables (`w.chars.map_anims`) a story character of kind `kind` reads its statuses
/// from by the running map's switch (`story_table`), found by its character's name; none where the switch or the map
/// has none.
pub fn anim_table(w: &World, kind: i32, for_start: bool) -> Option<usize> {
    story_table(&w.map.name, kind, for_start).and_then(|name| table_named(w, name))
}

/// The anim info of the character at `who`'s anim status by the running map's switch.
fn switched_info(w: &World, who: usize, for_start: bool) -> Option<&AnimInfo> {
    let c = w.chars.list.get(who)?;
    let table = anim_table(w, c.kind, for_start)?;
    w.chars.map_anims.get(table)?.get(c.anim.status as usize)
}

/// The start keyframe of the character at `who`'s animation, by its map's switch (common.rs:1040-1045);
/// none where the switch has none.
pub fn anim_start(w: &World, who: usize) -> Option<i32> {
    switched_info(w, who, true).map(|info| info.start_keyframe as i32)
}

/// Where the character at `who`'s animation is, by its map's switch (common.rs:1047-1066):
/// `anim::playback_state`'s; neither where the switch has none.
pub fn anim_state(w: &World, who: usize) -> i32 {
    match switched_info(w, who, false) {
        Some(info) => anim::playback_state(&w.chars.list[who].anim, info, &mut || 0),
        None => PLAYBACK_INVALID,
    }
}

/// Anim status `status` set on its control state's first step, which moves on, its time and keyframe `from`'s start
/// keyframe (none: left as they are). The game reads the status's own entry; Cybil's run reads the
/// entry after a blend's (npc/mod.rs:50-62, cybil.rs:130-140).
pub(super) fn start_from(c: &mut Character, status: i32, from: Option<&AnimInfo>) {
    if c.state_step == 0 {
        c.anim.status = status as u8;
        c.state_step = c.state_step.wrapping_add(1);
        if let Some(info) = from {
            let first = info.start_keyframe;
            c.anim.time = (first as i32).wrapping_mul(4096);
            c.anim.keyframe = first;
        }
    }
}

/// Animation `index` played from its first keyframe (its playing entry in `table`) on its control state's first step,
/// which moves on (npc/mod.rs:50-62).
pub(super) fn start_at_first_keyframe(c: &mut Character, index: i32, table: Option<&[AnimInfo]>) {
    let status = enemy::anim(index, true);
    start_from(c, status, table.and_then(|t| t.get(status as usize)));
}

/// Its scripted speed eased toward `target` (4.12 m/s): down by `slowing` a second to no less than it, or up by
/// `speeding` a second, kept within 0 and it (npc/mod.rs:154-166, cybil.rs:113-126).
pub(super) fn toward_speed(c: &mut Character, delta_time: i32, target: i32, slowing: i32, speeding: i32) {
    let speed = &mut c.npc.move_speed;
    if *speed as i32 > target {
        *speed = speed.wrapping_sub(pace(slowing, delta_time) as i16);
        if (*speed as i32) < target {
            *speed = target as i16;
        }
    } else if (*speed as i32) < target {
        *speed = speed.wrapping_add(pace(speeding, delta_time) as i16);
        *speed = (*speed as i32).clamp(0, target) as i16;
    }
}

/// Its scripted speed eased toward walking speed (npc/mod.rs:154-166).
pub(super) fn toward_walk_speed(c: &mut Character, delta_time: i32) {
    toward_speed(c, delta_time, WALK_SPEED, WALK_SLOWING, WALK_SPEEDING);
}

/// Its move this frame: along its heading at its speed and its fall, a long move scaled down by 2 bits for the
/// products and back up by 4 after, as the game does (npc/mod.rs:84-97).
fn this_frames_move(w: &World, who: usize) -> [i32; 3] {
    let c = &w.chars.list[who];
    let this_frame = |rate: i32| enemy::this_frame(w.clock.delta_time, rate);
    let distance = this_frame(c.move_speed);
    let heading = c.heading as i32;
    let restore = if distance.wrapping_add(32767) as u32 >= 65535 { 4 } else { 0 };
    let reduce = restore >> 1;
    let along = |trig: i32| (((((distance >> reduce) as i64 * (trig >> reduce) as i64) >> 12) as u32) << restore) as i32;
    [along(maths::sin(&w.data, heading)), this_frame(c.fall_speed), along(maths::cos(&w.data, heading))]
}

/// Its kind's root bone placed at its place (4.12 world units to the bone's 1/256 metre; npc/mod.rs:100-105).
pub(super) fn place_root(w: &mut World, who: usize) {
    let c = &w.chars.list[who];
    let (kind, position) = (c.kind, c.position);
    if let Some(model) = w.chars.models.kind_mut(kind) {
        model.bones.fit(1);
        model.bones.list[0].local.translation = position.map(|p| p >> 4);
    }
}

/// Its move this frame along its heading on the ground plane (its height 0, its fall left out), its root bone placed
/// there: the move of the story characters that walk through their scenes without collision (npc/mod.rs:107-117).
pub(super) fn walk_flat(w: &mut World, who: usize) {
    let offset = this_frames_move(w, who);
    let c = &mut w.chars.list[who];
    c.position[0] = c.position[0].wrapping_add(offset[0]);
    c.position[1] = 0;
    c.position[2] = c.position[2].wrapping_add(offset[2]);
    place_root(w, who);
}

/// Its move this frame against the map's walls and the other characters, its height staying 0 but not below the ground
/// it reaches (its fall stops there), its root bone placed there: Dahlia's move (npc/mod.rs:118-140).
pub(super) fn walk_colliding(w: &mut World, who: usize) {
    let offset = this_frames_move(w, who);
    let (_, result) = with_space(w, |physics, space, _| physics.collide_character(space, who, offset));
    let c = &mut w.chars.list[who];
    c.position[0] = c.position[0].wrapping_add(offset[0]);
    c.position[1] = 0;
    c.position[2] = c.position[2].wrapping_add(offset[2]);
    if c.position[1] > result.ground.height {
        c.position[1] = result.ground.height;
        c.fall_speed = 0;
    }
    place_root(w, who);
}

/// The footstep sound of the ground under it and its two pitches, both drawn from the random numbers whoever asks
/// (npc/mod.rs:168-178).
pub(super) fn ground_footsteps(w: &mut World, who: usize) -> (i32, i8, i8) {
    let [x, _, z] = w.chars.list[who].position;
    let ground = with_space(w, |physics, space, _| physics.ground_at(space, x, z).kind);
    footstep_sound(w, ground)
}

/// The end of its control step: turned by `turn` (256ths a frame, to 16ths), its heading along, its speed `speed`,
/// falling faster, its kind's root bone turned and marked out of date (npc/mod.rs:180-190).
pub(super) fn finish_step(w: &mut World, who: usize, turn: i32, speed: i32) {
    let gravity = w.clock.gravity;
    let c = &mut w.chars.list[who];
    c.rotation[1] = ((c.rotation[1] as i32).wrapping_add(turn >> 4).wrapping_add(4096) & 0xFFF) as i16;
    c.heading = c.rotation[1];
    c.move_speed = speed;
    c.fall_speed = c.fall_speed.wrapping_add(gravity);
    turn_root(w, who);
}

/// Its kind's root bone turned by its rotation and marked out of date (npc/mod.rs:188-189).
pub(super) fn turn_root(w: &mut World, who: usize) {
    let c = &w.chars.list[who];
    let (kind, rotation) = (c.kind, c.rotation.map(|r| r as i32));
    let matrix = maths::rotation(&w.data, rotation, Order::ZxyInverse);
    if let Some(model) = w.chars.models.kind_mut(kind) {
        model.bones.fit(1);
        let root = &mut model.bones.list[0];
        root.fresh = 0;
        root.local.rotation = matrix;
    }
}

/// Its animation played by the running map's anim table `table` on its kind's bones, unless a script froze it
/// (npc/mod.rs:71-78).
pub(super) fn play(w: &mut World, who: usize, table: Option<usize>) {
    let World { chars, clock, .. } = w;
    let super::Chars { list, models, map_anims, .. } = chars;
    let c = &mut list[who];
    if c.npc.frozen != 0 {
        return;
    }
    let Some(info) = table.and_then(|t| map_anims.get(t)).and_then(|t| t.get(c.anim.status as usize)) else { return };
    let Some(model) = models.kind_mut(c.kind) else { return };
    let Some(file) = model.anim_file.as_deref() else { return };
    anim::play(&mut c.anim, info, &Pose::of(file), &mut model.bones, clock.delta_time, &mut || 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::{Duration, PLAYBACK_ACTIVE, PLAYBACK_END, Playback};
    use crate::chars::testing::{data, world};

    /// The places' switch: one story character's place gives its table for every kind; map6_s01 Cybil's for her kind,
    /// Dahlia's for any other; the start keyframe and the playback state differ on map5_s02, map7_s02 and map7_s03; a
    /// place whose switch has no case gives none.
    #[test]
    fn the_places_switch() {
        assert_eq!(story_table("map0_s00", 7, false), Some("cheryl"));
        assert_eq!(story_table("map0_s01", 2, true), Some("cybil"));
        assert_eq!(story_table("map6_s01", CYBIL, false), Some("cybil"));
        assert_eq!(story_table("map6_s01", ENDING_CYBIL, false), Some("dahlia"));
        assert_eq!((story_table("map5_s02", KAUFMANN, false), story_table("map5_s02", KAUFMANN, true)), (Some("kaufmann"), None));
        assert_eq!((story_table("map7_s02", GHOST_DOCTOR, false), story_table("map7_s02", GHOST_DOCTOR, true)), (Some("ghost_doctor"), None));
        assert_eq!((story_table("map7_s02", LISA, false), story_table("map7_s02", LISA, true)), (None, Some("lisa")));
        assert_eq!((story_table("map7_s03", LISA, false), story_table("map7_s03", LISA, true)), (Some("bloody_lisa"), None));
        assert_eq!((story_table("map7_s03", BLOODY_LISA, false), story_table("map7_s03", BLOODY_LISA, true)), (None, Some("bloody_lisa")));
        assert_eq!(story_table("map6_s04", CYBIL, false), None);
        for place in ["map3_s02", "map6_s02", "map1_s00"] {
            assert_eq!(story_table(place, CYBIL, false), None, "{place}");
        }
    }

    /// The switch's table found by its character's name among the map's tables: the café's Cybil's is its second
    /// (after the Air Screamer's); where the start keyframe and the playback state are read from it.
    #[test]
    fn tables_by_name_and_the_scripts_reads() {
        let mut d = data();
        let entry = |playback, start_keyframe, end_keyframe| crate::records::maps::CharacterAnim {
            playback,
            status: 0,
            link_status: 0,
            variable: false,
            duration: 4096,
            start_keyframe,
            end_keyframe,
        };
        let once = crate::records::maps::CharacterAnim::ONCE;
        d.maps.maps.push(crate::records::maps::Map {
            name: "map0_s01".into(),
            anim_tables: vec![vec![], vec![entry(once, 0, 0), entry(once, 0, 0), entry(once, 5, 9)]],
            anim_characters: vec!["air_screamer".into(), "cybil".into()],
            ..Default::default()
        });
        let mut w = world(d);
        w.map.name = "map0_s01".into();
        crate::chars::load_map_anims(&mut w);
        assert_eq!(anim_table(&w, CYBIL, false), Some(1));
        assert_eq!(table_named(&w, "air_screamer"), Some(0));
        assert_eq!(table_named(&w, "dahlia"), None);
        w.chars.list = vec![Character { kind: CYBIL, used: true, ..Character::default() }];
        w.chars.list[0].anim.status = 2;
        assert_eq!(w.chars.map_anims[1][2].playback, Playback::Once);
        assert_eq!(w.chars.map_anims[1][2].duration, Duration::Constant(4096));
        assert_eq!(anim_start(&w, 0), Some(5));
        assert_eq!(anim_state(&w, 0), PLAYBACK_ACTIVE);
        w.chars.list[0].anim.keyframe = 9;
        assert_eq!(anim_state(&w, 0), PLAYBACK_END);
        w.map.name = "map3_s02".into();
        assert_eq!((anim_start(&w, 0), anim_state(&w, 0)), (None, PLAYBACK_INVALID));
    }

    /// A status started from its entry's first keyframe only on the control state's first step; the step moves on.
    #[test]
    fn started_from_the_first_keyframe_once() {
        let info = |start_keyframe| AnimInfo {
            playback: Playback::Once,
            status: 0,
            link_status: 0,
            duration: Duration::Constant(0),
            start_keyframe,
            end_keyframe: 0,
        };
        let table = [info(0), info(0), info(0), info(42)];
        let mut c = Character::default();
        start_at_first_keyframe(&mut c, 1, Some(&table));
        assert_eq!((c.anim.status, c.state_step, c.anim.keyframe, c.anim.time), (3, 1, 42, 42 * 4096));
        c.anim.keyframe = 50;
        start_at_first_keyframe(&mut c, 1, Some(&table));
        assert_eq!((c.state_step, c.anim.keyframe), (1, 50));
    }

    /// The scripted speed eases to the walking speed: up by 0.4 a second (1638 * 136 / 136 at 30 a second) to no more
    /// than it, down by 0.5 to no less, held there.
    #[test]
    fn toward_the_walking_speed() {
        let mut c = Character::default();
        toward_walk_speed(&mut c, 136);
        assert_eq!(c.npc.move_speed, 1638);
        c.npc.move_speed = 5000;
        toward_walk_speed(&mut c, 136);
        assert_eq!(c.npc.move_speed, WALK_SPEED as i16);
        c.npc.move_speed = 6000;
        toward_walk_speed(&mut c, 136);
        assert_eq!(c.npc.move_speed, WALK_SPEED as i16);
        c.npc.move_speed = 9000;
        toward_walk_speed(&mut c, 136);
        assert_eq!(c.npc.move_speed, 9000 - 2048);
    }
}
