// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's animations (decisions HARRYANIMS, CAMOUT; translation actor/player/update.rs:87-140, animation.rs:38-115,
//! setup.rs:149-167, anim/files.rs:178-188, actor/combat.rs:1396-1450): his one anim table (his base statuses 0-55,
//! filled once from the converted BODYPROG table; the held weapon's 56-75, taken from the weapons' table when he equips
//! it; his map's from status 76, copied as a map is entered), the weapon's and the map's keyframe sets read for them,
//! his variable entries' speed, his hands' parts by his weapon, and both his bodies played each frame on his base
//! animation file (HB_BASE) and the weapon's and the map's keyframe sets.
//!
//! With no weapon equipped since the game began, statuses 56-75 have no entry and `anim_info` gives none for them.

use std::sync::Arc;

use engine::Services;
use engine::loads::LoadId;

use super::control::{DEAD_ZONE, stick_y};
use super::{Harry, state, upper};
use crate::anim::skeleton::{END, RUN};
use crate::anim::{self, AnimInfo, Duration, Playback, Pose};
use crate::records::anims::{Anim, HarryKeyframes};
use crate::records::maps::CharacterAnim;
use crate::{World, chars};

/// His base statuses (0-55), the first of his weapon's (56-75) and of his map's.
const BASE_COUNT: usize = 56;
const FIRST_WEAPON_STATUS: usize = crate::combat::weapons::FIRST_WEAPON_STATUS;
const FIRST_MAP_STATUS: usize = 76;

/// His first map keyframe set's file (HB_M0S00); one per map, by the map's number.
const MAP_KEYFRAMES_FILE: i32 = 60;

/// The maps whose keyframe sets are read every time (files.rs:19-21).
const ALWAYS_READ: [i32; 3] = [0x25, 0x28, 0x29];

/// The bones of his upper body (root to right hand, 0-10) and of his lower body (hips to right foot, 11-17): each
/// body's animation leaves the other's bones still (update.rs:16-19).
const UPPER_BODY_BONES: u32 = 0x7FF;
const LOWER_BODY_BONES: u32 = 0x3_F800;

/// His states held down by an enemy and lying on the floor (animation.rs:12-18).
const PINNED_FRONT: i32 = 39;
const PINNED_BACK: i32 = 40;
const ON_FLOOR_FRONT: i32 = 47;
const ON_FLOOR_BEHIND: i32 = 48;

/// The maps whose enemies pin Harry down with their own animations, and the one where he lies on the floor in his own
/// (animation.rs:20-23).
const PINNING_MAPS: [i32; 6] = [10, 12, 24, 30, 33, 35];
const MAP6_S04: i32 = 37;

/// The special animations (by the status they stand for) of dying pinned (128 and 129, inactive) and on the floor in
/// map6_s04 (132 active, 133 inactive) (animation.rs:25-26).
const DYING_PINNED: [i32; 2] = [128 << 1, 129 << 1];
const DYING_ON_FLOOR: [i32; 2] = [132 << 1 | 1, 133 << 1];

/// The states in which his hands keep their parts (update.rs:36-40).
const HANDS_KEPT: [i32; 53] = [
    61, 62, 63, 64, 65, 66, 67, 68, 69, 76, 77, 78, 79, 80, 83, 84, 85, 86, 87, 88, 93, 94, 95, 97, 98, 99, 100, 102,
    103, 104, 105, 107, 108, 111, 112, 118, 119, 122, 134, 136, 137, 138, 139, 141, 142, 143, 144, 145, 146, 147, 148,
    152, 162,
];

/// His mesh swap's status (update.rs:41-48): its swappable hand (bits 4-7, the right or the left) and its variant
/// (bits 0-3: the right hand empty, a hand holding a melee weapon, a gun, the rifle).
pub(super) const RIGHT_HAND: i32 = 1 << 4;
pub(super) const LEFT_HAND: i32 = 2 << 4;
pub(super) const EMPTY: i32 = 1;
pub(super) const MELEE: i32 = 2;
const GUN: i32 = 3;
const RIFLE: i32 = 4;

/// His mesh swap's part lists (the game's data, read from the disc; Version 1 points at the same lists:
/// reference/v1/native/src/gfx/chara_model.rs:180-206): the variants' parts all hidden, then each variant's (the right
/// hand empty, a melee weapon, a gun, the rifle, variant 5's none); the swappable hands' parts hidden, then the right
/// hand's and the left hand's.
const VARIANTS: [i8; 4] = [19, RUN, 22, END];
const VARIANT_PARTS: [[i8; 2]; 5] = [[19, END], [20, END], [21, END], [22, END], [END, 0]];
const HANDS: [i8; 3] = [17, 18, END];
const HAND_PARTS: [[i8; 2]; 2] = [[17, END], [18, END]];

/// Harry's one anim table: his base statuses (0-55), his weapon's (56-75: none past the weapons' table, or with no
/// weapon equipped since the game began) and his map's (76 on).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Anims {
    pub base: Vec<AnimInfo>,
    pub weapon: Vec<Option<AnimInfo>>,
    pub map: Vec<AnimInfo>,
}

/// The map's keyframe set for his map animations: the map whose set is held (none: none held), its read while asked,
/// and the set once in.
#[derive(Clone, Debug, Default)]
pub struct MapKeyframes {
    pub held: Option<i32>,
    pub asked: Option<(u32, LoadId)>,
    /// The read asked lays its keyframes over the first of the set held, keeping the set's later ones (a cutscene's
    /// shorter file read over the place's: the game's own file layout plays this way).
    pub asked_over: bool,
    pub set: Option<Arc<HarryKeyframes>>,
    /// The set asked is read over the one held: it replaces the first keyframes, the old set's rest stays (`ask_keyframes_over`).
    pub over: bool,
}

/// The anim info of status `status`: below 56 his base table's, 56-75 his weapon's, from 76 his map's.
pub fn anim_info(h: &Harry, status: u8) -> Option<&AnimInfo> {
    let status = status as usize;
    if status < BASE_COUNT {
        h.anims.base.get(status)
    } else if status >= FIRST_MAP_STATUS {
        h.anims.map.get(status - FIRST_MAP_STATUS)
    } else {
        h.anims.weapon.get(status - FIRST_WEAPON_STATUS)?.as_ref()
    }
}

/// `anim_info`, to write.
pub fn anim_info_mut(h: &mut Harry, status: u8) -> Option<&mut AnimInfo> {
    let status = status as usize;
    if status < BASE_COUNT {
        h.anims.base.get_mut(status)
    } else if status >= FIRST_MAP_STATUS {
        h.anims.map.get_mut(status - FIRST_MAP_STATUS)
    } else {
        h.anims.weapon.get_mut(status - FIRST_WEAPON_STATUS)?.as_mut()
    }
}

/// A converted entry as the game plays it: a variable one at Harry's own speed.
pub(super) fn anim_info_of(a: &CharacterAnim) -> AnimInfo {
    let playback = match a.playback {
        CharacterAnim::LOOP => Playback::Loop,
        CharacterAnim::BLEND_LINEAR => Playback::BlendLinear,
        _ => Playback::Once,
    };
    let duration = if a.variable { Duration::Variable } else { Duration::Constant(a.duration) };
    AnimInfo { playback, status: a.status, link_status: a.link_status, duration, start_keyframe: a.start_keyframe, end_keyframe: a.end_keyframe }
}

/// Harry's map animations as a map is entered (setup.rs:149-167): his base table filled the first time (as the game
/// reads BODYPROG's at boot; its entry 0's writes stay after); the running map's table copied into his from status 76
/// on, entries past its count left as they were; no map keyframe set held.
pub fn enter_map_anims(w: &mut World) {
    let data = Arc::clone(&w.data);
    let h = &mut w.harry;
    if h.anims.base.is_empty() {
        h.anims.base = data.tables3d.harry_anims.iter().map(anim_info_of).collect();
    }
    let table = data.maps.map(&w.map.name).map(|m| m.harry_anims.as_slice()).unwrap_or_default();
    for (i, a) in table.iter().enumerate() {
        let info = anim_info_of(a);
        match h.anims.map.get_mut(i) {
            Some(entry) => *entry = info,
            None => h.anims.map.push(info),
        }
    }
    if w.map.name == "map0_s01" {
        h.match_lit = false;
    }
    h.keyframes.held = None;
    h.special_anims = None;
}

/// Entry `i` of his map animations replaced by `a` (the park's fight adds its own: map6_s04).
pub fn set_map_anim(h: &mut Harry, i: usize, a: &CharacterAnim) {
    let info = anim_info_of(a);
    match h.anims.map.get_mut(i) {
        Some(entry) => *entry = info,
        None => h.anims.map.push(info),
    }
}

/// Harry's mesh swap on his kind's skeleton (Version 1 the same: reference/v1/native/src/gfx/chara_model.rs:139-144,
/// 164, 180-206): a variant (bits 0-3) hides every variant's parts and shows its own; a swappable hand (bits 4-7)
/// hides both hands' parts and shows its own.
pub(super) fn swap_meshes(w: &mut World, status: i32) {
    let Some(skeleton) = w.chars.models.kind_mut(chars::HARRY).map(|m| &mut m.skeleton) else { return };
    let variant = status & 0xF;
    if variant != 0 {
        skeleton.show_parts(&VARIANTS, false);
        if let Some(list) = usize::try_from(variant - 1).ok().and_then(|i| VARIANT_PARTS.get(i)) {
            skeleton.show_parts(list, true);
        }
    }
    let hand = status & 0xF0;
    if hand != 0 {
        skeleton.show_parts(&HANDS, false);
        match hand {
            RIGHT_HAND => skeleton.show_parts(&HAND_PARTS[0], true),
            LEFT_HAND => skeleton.show_parts(&HAND_PARTS[1], true),
            _ => {}
        }
    }
}

/// His hands as his animations play (update.rs:93-102, :121-140): unless his state keeps them, his left hand while he
/// runs, else his right; holding his weapon's variant (a melee weapon, a gun, the rifle; the kick's, the stomp's and
/// the attacks with no part change nothing), or with no weapon the melee variant while he runs or holds the match up,
/// else the empty hand.
fn hands(w: &mut World) {
    let h = &w.harry;
    if HANDS_KEPT.contains(&h.state) {
        return;
    }
    let running = matches!(h.upper_state, upper::RUN_FORWARD | upper::RUN_RIGHT | upper::RUN_LEFT);
    let (hand, empty) = if h.state == state::RUN_FORWARD || h.state == state::NONE && running {
        (LEFT_HAND, MELEE)
    } else {
        (RIGHT_HAND, if h.match_lit { MELEE } else { EMPTY })
    };
    let variant = match w.items.weapon.attack as i32 {
        -1 => empty,
        0 | 1 | 2 | 4 | 5 | 6 | 7 | 10 | 11 | 12 | 14 | 15 | 16 | 17 | 20 | 21 | 22 | 24 | 25 | 26 | 27 => MELEE,
        32 | 34 | 35 => GUN,
        33 => RIFLE,
        _ => return,
    };
    swap_meshes(w, hand | variant);
}

/// Harry's keyframe set for map `map` asked for unless held already (three maps' are read every time; files.rs:182-187).
pub fn read_map_keyframes(w: &mut World, s: &mut Services<'_>, map: i32) {
    if w.harry.keyframes.held == Some(map) && !ALWAYS_READ.contains(&map) {
        return;
    }
    w.harry.keyframes.held = Some(map);
    ask_keyframes(w, s, MAP_KEYFRAMES_FILE.wrapping_add(map), false);
}

/// Keyframe set `file` (a file's number) laid over the map's set held: a cutscene's shorter file keeps the set's later
/// keyframes (its map's states' animations past its own length still play, as the game's do).
pub fn read_keyframes_over_map_set(w: &mut World, s: &mut Services<'_>, file: i32) {
    ask_keyframes(w, s, file, false);
    w.harry.keyframes.asked_over = true;
}

/// Keyframe set `file` (a file's number) asked for; what was asked kept in his weapon's keyframes (`weapon`) or the
/// map's.
pub fn ask_keyframes(w: &mut World, s: &mut Services<'_>, file: i32, weapon: bool) {
    let name = usize::try_from(file).ok().and_then(|n| w.data.files.get(n)).map(|f| format!("harry_keyframes/{}", f.name));
    let Some(name) = name else { return };
    let number = w.files.request::<HarryKeyframes>(s.loads, &name);
    let asked = match w.files.entries.back() {
        Some(e) if e.number == number => Some((number, e.load)),
        _ => None,
    };
    let keyframes = if weapon { &mut w.harry.weapon_keyframes } else { &mut w.harry.keyframes };
    keyframes.asked = asked;
    keyframes.over = false;
}

/// Keyframe set `file` read over the map's set: the game reads it where the map's set lies, so it replaces the first
/// keyframes and the old set's others stay (Lisa's scene on map7_s01 reads her animations this way, and goes on playing
/// map animations past their end).
pub fn ask_keyframes_over(w: &mut World, s: &mut Services<'_>, file: i32) {
    ask_keyframes(w, s, file, false);
    w.harry.keyframes.over = true;
}

/// The weapon's and the map's keyframe sets taken once each is in.
fn take_keyframes(w: &mut World, s: &mut Services<'_>) {
    for weapon in [true, false] {
        let keyframes = if weapon { &w.harry.weapon_keyframes } else { &w.harry.keyframes };
        let Some((number, load)) = keyframes.asked else { continue };
        if !w.files.is_done(number) {
            continue;
        }
        let set = s.loads.take::<HarryKeyframes>(load);
        if set.is_none() {
            eprintln!("[harry] {} keyframe set: no record", if weapon { "the weapon's" } else { "the map's" });
        }
        let keyframes = if weapon { &mut w.harry.weapon_keyframes } else { &mut w.harry.keyframes };
        keyframes.asked = None;
        let set = match (set, std::mem::take(&mut keyframes.over) | std::mem::take(&mut keyframes.asked_over), keyframes.set.as_deref()) {
            (Some(mut new), true, Some(old)) if new.keyframes.len() < old.keyframes.len() => {
                new.keyframes.extend_from_slice(&old.keyframes[new.keyframes.len()..]);
                Some(new)
            }
            (set, ..) => set,
        };
        keyframes.set = set.map(Arc::new);
    }
}

/// What Harry's variable speed reads, taken before his animation plays.
struct SpeedInputs {
    status: u8,
    keyframe: i16,
    stick_y: i32,
    move_stick: i32,
    state: i32,
    map: i32,
    health: i32,
    exhaustion: i32,
    delta_time: i32,
    /// The status his running special animation stands for (none: the map has no such entry).
    special: Option<i32>,
}

/// How fast his animation plays when its entry's speed varies (4.12 keyframes a second; animation.rs:38-115): held
/// down or lying on the floor in the maps where enemies do that, 15 or 10, else 0; walking (status 5), running (7)
/// and walking backward (9) by how far the stick is pushed (the left stick's y, or the move stick); 55 by his health
/// below 30, else by his exhaustion in whole seconds; others 0. Dying there (his special animation the pinned or the
/// floor death, his health gone), his idle time runs down by the time step twice (twice as fast on the floor) and the
/// speed is what is left, 0 once it ran out; game over waits for it (logic.rs:448).
fn variable_speed(i: &SpeedInputs, idle_time: &mut i32) -> i32 {
    let dying = |deaths: &[i32; 2]| i.special.is_some_and(|s| deaths.contains(&s)) && i.health <= 0;
    let mut run_down = |step: i32| {
        *idle_time = idle_time.wrapping_sub(step);
        if *idle_time >= 0 {
            *idle_time = idle_time.wrapping_sub(step);
            *idle_time
        } else {
            0
        }
    };
    match i.state {
        PINNED_FRONT | PINNED_BACK => {
            if !PINNING_MAPS.contains(&i.map) {
                return 0;
            }
            if dying(&DYING_PINNED) {
                return run_down(i.delta_time);
            }
            61440
        }
        ON_FLOOR_FRONT | ON_FLOOR_BEHIND => {
            if i.map != MAP6_S04 {
                return 0;
            }
            if dying(&DYING_ON_FLOOR) {
                return run_down(i.delta_time.wrapping_mul(2));
            }
            40960
        }
        _ => match i.status {
            5 => {
                if i.stick_y <= -DEAD_ZONE {
                    (i.stick_y + DEAD_ZONE).abs() * 2662 / DEAD_ZONE * 16 + 49152
                } else if i.move_stick != 0 {
                    (i.move_stick - DEAD_ZONE).abs() * 2662 / DEAD_ZONE * 16 + 49152
                } else {
                    0x16000
                }
            }
            7 => {
                if i.stick_y <= -DEAD_ZONE {
                    if (40..46).contains(&i.keyframe) || (30..36).contains(&i.keyframe) {
                        (i.stick_y + DEAD_ZONE).abs() * 1024 + 0x10000
                    } else {
                        0x20000
                    }
                } else if i.move_stick != 0 {
                    (i.move_stick - DEAD_ZONE).abs() * 1024 + 0x10000
                } else {
                    0x1E000
                }
            }
            9 => {
                if i.stick_y >= DEAD_ZONE {
                    (i.stick_y - DEAD_ZONE).abs() * 1638 / DEAD_ZONE * 4096 / 200 + 62914
                } else if i.move_stick != 0 {
                    (i.move_stick - DEAD_ZONE).abs() * 1638 / DEAD_ZONE * 4096 / 200 + 62914
                } else {
                    0x17000
                }
            }
            55 => {
                if i.health < 0x1E000 {
                    0x28000i32.wrapping_sub(i.health)
                } else {
                    i.exhaustion >> 12 << 12
                }
            }
            _ => 0,
        },
    }
}

/// Plays both Harry's animations (update.rs:87-119): first his hands; his lower body's with his upper body's bones still, then his
/// upper body's with his lower body's still; while he changes between a walk and a run his lower body holds his still
/// pose (status 0) until it links on. Nothing plays before his base animation file is in.
pub(super) fn animate(w: &mut World, s: &mut Services<'_>) {
    hands(w);
    take_keyframes(w, s);
    let Some(file) = w.chars.models.kind(chars::HARRY).and_then(|m| m.anim_file.clone()) else { return };
    let sets: Vec<Arc<HarryKeyframes>> = [&w.harry.weapon_keyframes.set, &w.harry.keyframes.set].into_iter().flatten().cloned().collect();
    let sets: Vec<&HarryKeyframes> = sets.iter().map(|s| s.as_ref()).collect();
    let stick_y = stick_y(w);
    let (delta_time, map) = (w.clock.delta_time, w.save.map);
    let changing = w.harry.walk_run_change;
    if changing {
        w.harry.anim.status = 0;
    }
    let special = super::logic::special(w).map(|s| s.stands_for as i32);
    play(&mut w.harry, &file, &sets, UPPER_BODY_BONES, false, stick_y, delta_time, map, special);
    play(&mut w.harry, &file, &sets, LOWER_BODY_BONES, true, stick_y, delta_time, map, special);
    if changing && anim_info(&w.harry, 0).is_some_and(|still| w.harry.anim.status == still.link_status) {
        w.harry.walk_run_change = false;
    }
}

/// One of his bodies (his upper body's when `upper`) played by its status's entry, `still` its bones held still.
#[allow(clippy::too_many_arguments)]
fn play(h: &mut Harry, file: &Anim, sets: &[&HarryKeyframes], still: u32, upper: bool, stick_y: i32, delta_time: i32, map: i32, special: Option<i32>) {
    let model = if upper { h.upper.anim } else { h.anim };
    let Some(info) = anim_info(h, model.status).copied() else { return };
    let inputs = SpeedInputs {
        status: model.status,
        keyframe: model.keyframe,
        stick_y,
        move_stick: h.move_stick as i32,
        state: h.state,
        map,
        health: h.health,
        exhaustion: h.exhaustion,
        delta_time,
        special,
    };
    let pose = Pose { file, more: sets, harry_still_bones: Some(still), only_bones: None };
    let Harry { anim: lower, upper: upper_body, bones, idle_time, .. } = h;
    let anim = if upper { &mut upper_body.anim } else { lower };
    anim::play(anim, &info, &pose, bones, delta_time, &mut || variable_speed(&inputs, idle_time));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::GameData;
    use crate::chars::testing::{anim as test_anim, with_services};
    use crate::records::maps::Map;

    fn entry(playback: u8, status: u8, link_status: u8, variable: bool, start_keyframe: i16, end_keyframe: i16) -> CharacterAnim {
        CharacterAnim { playback, status, link_status, variable, duration: if variable { 0 } else { 40960 }, start_keyframe, end_keyframe }
    }

    /// The base table as BODYPROG holds it for these tests: 56 entries, 5, 7, 9 and 55 variable; map0_s00's 34 (status
    /// 76 a blend to keyframe 676, 109 keyframes 994-1026); map "short" with 2.
    fn data() -> GameData {
        let mut d = GameData::default();
        d.tables3d.harry_anims = (0..56u8)
            .map(|s| entry(CharacterAnim::LOOP, s, s, matches!(s, 5 | 7 | 9 | 55), s as i16 * 10, s as i16 * 10 + 9))
            .collect();
        let mut table: Vec<CharacterAnim> = (76..110u8).map(|s| entry(CharacterAnim::ONCE, s, s + 1, false, 600, 700)).collect();
        table[0] = entry(CharacterAnim::BLEND_LINEAR, 76, 77, false, -1, 676);
        table[33] = entry(CharacterAnim::ONCE, 109, 110, false, 994, 1026);
        let short = vec![entry(CharacterAnim::LOOP, 200, 200, false, 1, 2), entry(CharacterAnim::LOOP, 201, 201, false, 3, 4)];
        d.maps.maps = vec![Map { name: "map0_s00".into(), harry_anims: table, ..Map::default() }, Map { name: "short".into(), harry_anims: short, ..Map::default() }];
        d.files = (0..100).map(|_| Default::default()).collect();
        d.files[60].name = "HB_M0S00".into();
        d.files[97].name = "HB_M6S04".into();
        d
    }

    fn world() -> World {
        let mut w = World::new(Arc::new(data()));
        w.map.name = "map0_s00".into();
        w
    }

    /// After entering map0_s00: statuses 0, 5 (variable), 55 from the base table, 76 and 109 from the map's, none for
    /// the weapon's 60.
    #[test]
    fn statuses_by_table() {
        let mut w = world();
        enter_map_anims(&mut w);
        let h = &w.harry;
        assert_eq!(anim_info(h, 0).map(|i| (i.status, i.start_keyframe)), Some((0, 0)));
        assert_eq!(anim_info(h, 5).map(|i| i.duration), Some(Duration::Variable));
        assert_eq!(anim_info(h, 55).map(|i| (i.status, i.duration)), Some((55, Duration::Variable)));
        assert_eq!(anim_info(h, 76).copied(), Some(AnimInfo { playback: Playback::BlendLinear, status: 76, link_status: 77, duration: Duration::Constant(40960), start_keyframe: -1, end_keyframe: 676 }));
        assert_eq!(anim_info(h, 109).map(|i| (i.start_keyframe, i.end_keyframe)), Some((994, 1026)));
        assert!(anim_info(h, 60).is_none());
        assert!(anim_info(h, 110).is_none());
    }

    /// Entry 0's end keyframe and link status, written as he changes between a walk and a run, stay after the next
    /// map's entry; a map with fewer entries leaves the ones past its count as they were.
    #[test]
    fn writes_kept_and_short_map() {
        let mut w = world();
        enter_map_anims(&mut w);
        let still = anim_info_mut(&mut w.harry, 0).unwrap();
        (still.end_keyframe, still.link_status) = (36, 7);
        enter_map_anims(&mut w);
        assert_eq!(anim_info(&w.harry, 0).map(|i| (i.end_keyframe, i.link_status)), Some((36, 7)));
        w.map.name = "short".into();
        enter_map_anims(&mut w);
        let h = &w.harry;
        assert_eq!(anim_info(h, 76).map(|i| i.status), Some(200));
        assert_eq!(anim_info(h, 77).map(|i| i.status), Some(201));
        assert_eq!(anim_info(h, 78).map(|i| i.status), Some(78));
        assert_eq!(anim_info(h, 109).map(|i| i.start_keyframe), Some(994));
    }

    /// Map 0's set (HB_M0S00) asked once while held, again after the next map entry; a map read every time asked each
    /// time.
    #[test]
    fn keyframes_asked_unless_held() {
        let mut w = world();
        with_services(Path::new("/nonexistent"), |s| {
            read_map_keyframes(&mut w, s, 0);
            assert_eq!(w.files.asked, 1);
            assert_eq!(w.harry.keyframes.held, Some(0));
            read_map_keyframes(&mut w, s, 0);
            assert_eq!(w.files.asked, 1);
            enter_map_anims(&mut w);
            read_map_keyframes(&mut w, s, 0);
            assert_eq!(w.files.asked, 2);
            let mut w2 = world();
            read_map_keyframes(&mut w2, s, 0x25);
            read_map_keyframes(&mut w2, s, 0x25);
            assert_eq!(w2.files.asked, 2);
        });
    }

    /// A keyframe of the map's set found through his pose by its number: the set numbered from 676, keyframe 677 its
    /// second; one past the base file and before the set: none.
    #[test]
    fn map_keyframe_through_pose() {
        let file = test_anim();
        let set = HarryKeyframes { first: 676, keyframes: vec![file.keyframes[5].clone(), file.keyframes[9].clone()] };
        let more = [&set];
        let pose = Pose { file: &file, more: &more, harry_still_bones: Some(UPPER_BODY_BONES), only_bones: None };
        assert_eq!(pose.keyframe(677), Some(&file.keyframes[9]));
        assert_eq!(pose.keyframe(10), Some(&file.keyframes[10]));
        assert_eq!(pose.keyframe(100), None);
    }

    /// His hands (update.rs:93-102, Version 1's mesh swap reference/v1/native/src/gfx/chara_model.rs:180-206) on a
    /// skeleton of 23 parts: standing, the right hand empty (19 and 17 shown, 20-22 and 18 hidden); running, the left hand's melee (20 and 18); the match held up, the
    /// right hand's melee (20 and 17); in state 61, which keeps its hands, left as they were.
    #[test]
    fn hands_by_state() {
        let mut w = world();
        let mut model = chars::KindModel::default();
        model.kind = chars::HARRY;
        model.skeleton.init(23);
        w.chars.models.kinds.push(model);
        let shown = |w: &World| -> Vec<usize> {
            let nodes = &w.chars.models.kind(chars::HARRY).unwrap().skeleton.nodes;
            (17..23).filter(|&n| !nodes[n].hidden).collect()
        };
        with_services(Path::new("/nonexistent"), |s| {
            animate(&mut w, s);
            assert_eq!(shown(&w), [17, 19]);
            w.harry.upper_state = upper::RUN_FORWARD;
            animate(&mut w, s);
            assert_eq!(shown(&w), [18, 20]);
            (w.harry.upper_state, w.harry.match_lit) = (upper::NONE, true);
            animate(&mut w, s);
            assert_eq!(shown(&w), [17, 20]);
            (w.harry.state, w.harry.match_lit) = (61, false);
            animate(&mut w, s);
            assert_eq!(shown(&w), [17, 20]);
        });
    }

    /// The match is put out as map0_s01 is entered, kept on another map.
    #[test]
    fn match_put_out_on_map0_s01() {
        let mut w = world();
        w.harry.match_lit = true;
        enter_map_anims(&mut w);
        assert!(w.harry.match_lit);
        w.map.name = "map0_s01".into();
        enter_map_anims(&mut w);
        assert!(!w.harry.match_lit);
    }

    /// The variable speeds (animation.rs:69-112): walking with the stick pushed fully up (-128): 64 * 2662 / 64 * 16
    /// + 49152; with none, 0x16000; running at keyframe 31 pushed to -100: 36 * 1024 + 0x10000, at keyframe 50
    /// 0x20000; walking backward by the move stick 100: 36 * 1638 / 64 * 4096 / 200 + 62914; status 55 by health below
    /// 30 or by whole seconds of exhaustion; held down in map0_s00: 0; held down in map2_s02, 61440, and dying there
    /// (the pinned death, health gone) the idle time run down twice by the time step, 0 once it ran out; on the floor
    /// in map6_s04 dying, twice as fast.
    #[test]
    fn variable_speeds() {
        let mut i = SpeedInputs { status: 5, keyframe: 0, stick_y: -128, move_stick: 0, state: 0, map: 0, health: 100 << 12, exhaustion: 0x2_7FFF, delta_time: 136, special: None };
        let mut idle = 15 << 12;
        let mut speed = |i: &SpeedInputs| variable_speed(i, &mut idle);
        assert_eq!(speed(&i), 64 * 2662 / 64 * 16 + 49152);
        i.stick_y = 0;
        assert_eq!(speed(&i), 0x16000);
        (i.status, i.keyframe, i.stick_y) = (7, 31, -100);
        assert_eq!(speed(&i), 36 * 1024 + 0x10000);
        i.keyframe = 50;
        assert_eq!(speed(&i), 0x20000);
        (i.status, i.stick_y, i.move_stick) = (9, 0, 100);
        assert_eq!(speed(&i), 36 * 1638 / 64 * 4096 / 200 + 62914);
        i.status = 55;
        assert_eq!(speed(&i), 0x2_7000);
        i.health = 10 << 12;
        assert_eq!(speed(&i), 0x28000 - (10 << 12));
        i.state = PINNED_FRONT;
        assert_eq!(speed(&i), 0);
        i.map = 12;
        assert_eq!(speed(&i), 61440);
        i.special = Some(128 << 1);
        assert_eq!(speed(&i), 61440, "alive");
        i.health = 0;
        assert_eq!(speed(&i), (15 << 12) - 2 * 136);
        drop(speed);
        assert_eq!(idle, (15 << 12) - 2 * 136);
        idle = 100;
        assert_eq!(variable_speed(&i, &mut idle), 0);
        assert_eq!(idle, 100 - 136);
        (i.state, i.map, i.special) = (ON_FLOOR_FRONT, MAP6_S04, Some(132 << 1 | 1));
        idle = 1000;
        assert_eq!(variable_speed(&i, &mut idle), 1000 - 4 * 136);
    }
}
