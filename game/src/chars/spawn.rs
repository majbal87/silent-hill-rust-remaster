// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Spawning (decisions NOCAP, CHARDATA): a character put in the first free place of the list (the list growing when
//! none is free), the room's characters at the running map's spawn points near Harry, a character gone, no characters.
//! An enemy killed is marked in the save, so its spawn point stays empty (`mark_enemy_killed`, read by `spawn_nearby`).
//! The maths, branches, order and values are the translation's (actor/common.rs:353-360 `set_spawn_flags`, :366-410
//! `spawn`, :416-424 `despawn`, :426-435 `mark_enemy_killed`, :475-540 `spawn_nearby`; world/enter.rs:288-297
//! `clear`).

use super::{Character, Chars, LAST_ENEMY, NONE, with_space};
use crate::World;
use crate::maths::farther_xz;
use crate::records::maps::SpawnPoint;

/// The spawn flags kept as the spawn point of an enemy spawned by a script.
const SCRIPT_SPAWN_FLAGS: i32 = 0x1F;

/// Whether spawn point `point`'s character is out.
pub(super) fn is_spawned(chars: &Chars, point: i32) -> bool {
    usize::try_from(point).ok().and_then(|p| chars.spawned.get(p)).copied().unwrap_or(false)
}

/// Spawn point `point`'s character marked out or not.
pub(super) fn set_spawned(chars: &mut Chars, point: i32, out: bool) {
    let Ok(p) = usize::try_from(point) else { return };
    if chars.spawned.len() <= p {
        chars.spawned.resize(p + 1, false);
    }
    chars.spawned[p] = out;
}

/// Place `at` made fresh for a new character (as the game clears its slot): every value cleared but whether the place
/// is taken, a new id given.
fn fresh(chars: &mut Chars, at: usize) -> &mut Character {
    if chars.list.len() <= at {
        chars.list.resize_with(at + 1, Character::default);
    }
    let used = chars.list[at].used;
    let id = super::new_id(chars);
    chars.list[at] = Character { id, used, ..Character::default() };
    &mut chars.list[at]
}

/// How many spawn points a spawn group has (the game's spawn table: group 0's points then group 1's).
const GROUP_POINTS: i32 = 16;

/// Spawn point `spawn` of kind `kind`'s group given the flags `flags` (0: the point is not used), as the running map's
/// code changes its spawn table; kept until the map's file is read again (common.rs:353-360). The kind's group is its
/// place among the map's spawn groups' kinds (the game's: its model's slot less one); a kind of no group changes
/// nothing.
pub fn set_spawn_flags(w: &mut World, kind: i32, spawn: i32, flags: i32) {
    let Some(map) = w.data.maps.map(&w.map.name) else { return };
    let first = w.chars.first_group_kind;
    let group_kind = |group: usize, k: i8| if group == 0 { first.unwrap_or(k) } else { k };
    let Some(group) = map.group_kinds.iter().enumerate().position(|(i, &k)| group_kind(i, k) != 0 && group_kind(i, k) as i32 == kind) else { return };
    let Ok(point) = usize::try_from((group as i32).wrapping_mul(GROUP_POINTS).wrapping_add(spawn)) else { return };
    let set = &mut w.chars.spawn_flags;
    if set.len() <= point {
        set.resize(point + 1, None);
    }
    set[point] = Some(flags as i8);
}

/// Spawn point `spawn` of kind `kind`'s group moved to (`x`, `z`), as the running map's code moves it; kept until the map's
/// file is read again.
pub fn move_spawn(w: &mut World, kind: i32, spawn: i32, x: i32, z: i32) {
    let Some(map) = w.data.maps.map(&w.map.name) else { return };
    let Some(group) = map.group_kinds.iter().position(|&k| k != 0 && k as i32 == kind) else { return };
    let Ok(point) = usize::try_from((group as i32).wrapping_mul(GROUP_POINTS).wrapping_add(spawn)) else { return };
    let moved = &mut w.chars.spawn_moves;
    if moved.len() <= point {
        moved.resize(point + 1, None);
    }
    moved[point] = Some((x, z));
}

/// The ground's height at (`x`, `z`) through the collision space.
pub(crate) fn ground_height(w: &mut World, x: i32, z: i32) -> i32 {
    with_space(w, |physics, space, _| physics.ground_at(space, x, z).height)
}

/// Spawn point `point` of the running map as it stands: of the set its code put in place of its spawn points, else its file's own.
pub(super) fn point_in_force(w: &World, point: usize) -> Option<SpawnPoint> {
    let map = w.data.maps.map(&w.map.name)?;
    w.chars.spawn_set.and_then(|set| map.spawn_sets.get(set)).map_or(&map.spawns, |set| &set.points).get(point).copied()
}

/// A character of kind `kind` put in the first free place, on the ground at (`x`, `z`) facing `heading`, at control
/// step `state_step`, shown; its place. An enemy spawned with `spawn_flags` below 64 keeps their low five bits as its
/// spawn point: if that point's character is out already, the place of the character with that point is given
/// instead (None if none has it), and none spawns once as many enemies are out as the map allows (place 0 given, as
/// the game gives it). An untracked enemy asks point 0's mark, as the game does (common.rs:366-410).
pub fn spawn(w: &mut World, kind: i32, spawn_flags: i32, x: i32, z: i32, heading: i16, state_step: u32) -> Option<usize> {
    let tracked = kind <= LAST_ENEMY && spawn_flags < 64;
    let point = if tracked { spawn_flags & SCRIPT_SPAWN_FLAGS } else { 0 };
    if kind <= LAST_ENEMY {
        if is_spawned(&w.chars, point) {
            return w.chars.list.iter().position(|c| c.spawn_point == point);
        }
        let out = w.chars.list.iter().filter(|c| c.kind != NONE).count();
        if out >= w.chars.limit {
            return Some(0);
        }
    }
    let at = w.chars.list.iter().position(|c| c.kind == NONE).unwrap_or(w.chars.list.len());
    let c = fresh(&mut w.chars, at);
    c.kind = kind;
    c.spawn_point = point;
    if tracked {
        set_spawned(&mut w.chars, point, true);
    }
    let c = &mut w.chars.list[at];
    c.used = true;
    c.control_state = 0;
    c.state_step = state_step as u8;
    c.position[0] = x;
    let y = ground_height(w, x, z);
    let c = &mut w.chars.list[at];
    c.position[1] = y;
    c.position[2] = z;
    c.rotation[1] = heading;
    c.anim.visible = true;
    Some(at)
}

/// The character in place `who` gone (its kind none; its place stays taken until the update frees it); an enemy's
/// spawn point no longer out (common.rs:416-424).
pub fn despawn(w: &mut World, who: usize) {
    let Some(c) = w.chars.list.get_mut(who) else { return };
    let (kind, point) = (c.kind, c.spawn_point);
    c.kind = NONE;
    if kind <= LAST_ENEMY {
        set_spawned(&mut w.chars, point, false);
    }
}

/// No characters: no spawn point out, every place free and cleared (world/enter.rs:288-297).
pub fn clear(w: &mut World) {
    w.chars.spawned.clear();
    w.chars.list.clear();
    w.chars.stalkers.group_flags = 0;
}

/// The room's characters at the running map's spawn points within 22 metres of Harry, while the frame is not late
/// (fewer than 4 frames passed) and until exactly the places the map allows are taken: points whose character is
/// alive in the save (the running map's word, read here on every call, entering a room and each frame alike, as the
/// game's one function reads it), not out, used, at the save's difficulty `difficulty` or above its least, none while
/// enemies may not spawn (`no_enemy_spawn`, the session's switch); with `edge_only` (each frame of play) only points
/// beyond 20 metres. Each takes the first free place from the one before on; its kind the point's, or its group's
/// where the point names none (common.rs:475-540). The difficulty and the session's switch are the caller's, read
/// where the game reads them; while an attract demo plays, only a point near the camera's chunks
/// (`input::demo::near_chunk_edge`; without a demo the test passes); and what the game does
/// first on entering a room (the radio's static reset, the map's spawn event) is the caller's.
pub fn spawn_nearby(w: &mut World, edge_only: bool, difficulty: i32, no_enemy_spawn: bool) {
    let alive = enemies_alive(w);
    let Some(map) = w.data.maps.map(&w.map.name) else { return };
    let spawns = w.chars.spawn_set.and_then(|set| map.spawn_sets.get(set)).map_or_else(|| map.spawns.clone(), |set| set.points.clone());
    let group_kinds = [w.chars.first_group_kind.unwrap_or_else(|| kind_of_group(&map.group_kinds, 0)), kind_of_group(&map.group_kinds, 1)];
    let mut slot = 0;
    for (i, point) in spawns.iter().enumerate() {
        let flags = w.chars.spawn_flags.get(i).copied().flatten().unwrap_or(point.flags);
        let (point_x, point_z) = w.chars.spawn_moves.get(i).copied().flatten().unwrap_or((point.x, point.z));
        if w.clock.uncapped_frames >= 4 {
            break;
        }
        if all_allowed_taken(&w.chars) {
            break;
        }
        let harry = w.harry.position;
        let at = [point_x, 0, point_z];
        if !no_enemy_spawn
            && is_alive(alive, i)
            && !is_spawned(&w.chars, i as i32)
            && flags != 0
            && difficulty >= point.min_difficulty as i32
            && crate::input::demo::near_chunk_edge(w, point_x, point_z)
            && !farther_xz(harry, at, 22 * 4096)
            && (!edge_only || farther_xz(harry, at, 20 * 4096))
        {
            while w.chars.list.get(slot).is_some_and(|c| c.used) {
                slot += 1;
            }
            let c = fresh(&mut w.chars, slot);
            c.kind = if point.kind as i32 > NONE { point.kind as i32 } else { group_kinds[(i >= 16) as usize] as i32 };
            c.spawn_point = i as i32;
            c.control_state = 0;
            c.state_step = flags as u8;
            c.position[0] = point_x;
            c.position[2] = point_z;
            let y = ground_height(w, point_x, point_z);
            let c = &mut w.chars.list[slot];
            c.position[1] = y;
            c.rotation[1] = ((point.heading as i32) << 4) as i16;
            c.used = true;
            c.anim.visible = true;
            set_spawned(&mut w.chars, i as i32, true);
        }
    }
}

/// The running map's enemies alive in the save, a bit a spawn point (every one when the save keeps no word for the
/// map).
fn enemies_alive(w: &World) -> u32 {
    usize::try_from(w.save.map).ok().and_then(|m| w.save.enemy_states.get(m)).copied().unwrap_or(u32::MAX)
}

/// Spawn point `point`'s enemy alive in the save's word `alive` (a point past the word's 32 bits is never marked
/// killed).
fn is_alive(alive: u32, point: usize) -> bool {
    u32::try_from(point).ok().and_then(|p| alive.checked_shr(p)).is_none_or(|a| a & 1 != 0)
}

/// The share of the time an enemy killed on hard stays killed: a random fraction from 0.3 (1228 of 4096) up.
const HARD_KEEPS_FROM: i32 = 1228;

/// The enemy at place `who` marked killed in the save, so its spawn point stays empty: always on easy and normal, 70%
/// of the time on hard (one random draw on hard only) (common.rs:426-435). A point past the save word's 32 bits (the
/// game's spawn points are 32) marks nothing.
pub fn mark_enemy_killed(w: &mut World, who: usize) {
    if w.save.difficulty <= 0 || w.random.next_fraction() >= HARD_KEEPS_FROM {
        let Some(point) = w.chars.list.get(who).map(|c| c.spawn_point) else { return };
        let Ok(map) = usize::try_from(w.save.map) else { return };
        if let (Some(word), Ok(point @ 0..32)) = (w.save.enemy_states.get_mut(map), u32::try_from(point)) {
            *word &= !(1u32 << point);
        }
    }
}

/// Group `group`'s kind (0: the map names none).
fn kind_of_group(kinds: &[i8], group: usize) -> i8 {
    kinds.get(group).copied().unwrap_or(0)
}

/// Exactly the places the map allows are taken (places 0 up to the limit, and no other).
fn all_allowed_taken(chars: &Chars) -> bool {
    let limit = chars.limit;
    chars.list.len() >= limit && chars.list.iter().enumerate().all(|(i, c)| c.used == (i < limit))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::{data, with_services, world};
    use crate::records::maps::SpawnPoint;

    /// Points 0, 16, 17 and 18 used as map0_s00's are (point 17 naming kind 8, the others none); group kinds 5 and 9.
    fn spawns_world() -> World {
        let mut d = data();
        let point = |x, z, kind, heading, flags| SpawnPoint { x, z, kind, heading, flags, min_difficulty: -1 };
        let map = &mut d.maps.maps[0];
        map.spawns = vec![SpawnPoint::default(); 32];
        map.spawns[0] = point(4096, 8192, 0, 0xB0, 1);
        map.spawns[16] = point(-4096, 0, 0, 0x80, 5);
        map.spawns[17] = point(0, -8192, 8, 0x60, 5);
        map.spawns[18] = point(30 * 4096, 0, 0, 0, 5);
        map.group_kinds = vec![5, 9, 0, 0];
        let mut w = world(d);
        w.chars.limit = 5;
        w
    }

    /// Entering the room: each used point within 22 metres of Harry spawns, in the first free place, its kind the
    /// point's or its group's, at its x and z (on the ground there: none read, 8 metres down), its heading 16 times the
    /// point's, its control step the point's flags; the point 30 metres away does not. Each frame of play only points
    /// beyond 20 metres spawn.
    #[test]
    fn spawn_nearby_kind_and_place() {
        let mut w = spawns_world();
        spawn_nearby(&mut w, false, 1, false);
        let got: Vec<_> = w.chars.list.iter().map(|c| (c.kind, c.spawn_point, c.position[0], c.position[2], c.rotation[1], c.state_step)).collect();
        assert_eq!(got, [(5, 0, 4096, 8192, 0xB00, 1), (9, 16, -4096, 0, 0x800, 5), (8, 17, 0, -8192, 0x600, 5)]);
        assert!(w.chars.list.iter().all(|c| c.used && c.anim.visible));
        assert_eq!(w.chars.spawned.iter().filter(|&&o| o).count(), 3);
        // Out already: not again; a killed one (not alive) not either; a frame of play spawns none within 20 metres.
        w.chars.list[1].kind = NONE;
        w.chars.list[1].used = false;
        set_spawned(&mut w.chars, 16, false);
        spawn_nearby(&mut w, true, 1, false);
        assert_eq!(w.chars.list[1].kind, NONE);
        w.save.enemy_states = vec![!(1 << 16)];
        spawn_nearby(&mut w, false, 1, false);
        assert_eq!(w.chars.list[1].kind, NONE);
        w.save.enemy_states.clear();
        spawn_nearby(&mut w, false, 1, true);
        assert_eq!(w.chars.list[1].kind, NONE);
        spawn_nearby(&mut w, false, 1, false);
        assert_eq!((w.chars.list[1].kind, w.chars.list[1].spawn_point), (9, 16));
    }

    /// A spawn point's flags set by the map's code: its group by the kind (group 1's point 0 is point 16); 0 leaves it
    /// unused, others are the spawned character's control step; a kind of no group changes nothing; the map's file
    /// read again brings the file's flags back.
    #[test]
    fn spawn_flags_set_by_the_map() {
        let mut w = spawns_world();
        set_spawn_flags(&mut w, 9, 0, 0);
        set_spawn_flags(&mut w, 5, 1, 7);
        set_spawn_flags(&mut w, 3, 0, 9);
        spawn_nearby(&mut w, false, 1, false);
        let got: Vec<_> = w.chars.list.iter().map(|c| (c.spawn_point, c.kind, c.state_step)).collect();
        assert_eq!(got, [(0, 5, 1), (1, 5, 7), (17, 8, 5)], "point 16 unused now, point 1 used now");
        assert_eq!(w.chars.spawn_flags.get(1), Some(&Some(7)));
        crate::chars::load_map_anims(&mut w);
        assert!(w.chars.spawn_flags.is_empty());
    }

    /// An enemy killed: its point's bit cleared in the running map's word; on hard only when the draw is 0.3 or more
    /// (one draw), on normal with no draw; the map's word read back as `enemies_alive`.
    #[test]
    fn killed_enemies_stay_killed() {
        let mut w = spawns_world();
        w.save.map = 2;
        w.save.enemy_states = vec![u32::MAX; 45];
        w.chars.list = vec![Character { spawn_point: 17, ..Character::default() }];
        let seed = w.random.seed;
        mark_enemy_killed(&mut w, 0);
        assert_eq!((w.save.enemy_states[2], w.random.seed), (!(1 << 17), seed));
        assert_eq!(enemies_alive(&w), !(1 << 17));
        w.save.difficulty = 1;
        w.chars.list[0].spawn_point = 3;
        let keeps = w.random.clone().next_fraction() >= 1228;
        mark_enemy_killed(&mut w, 0);
        assert_ne!(w.random.seed, seed);
        assert_eq!(w.save.enemy_states[2] & 1 << 3 == 0, keeps);
        w.save.map = 50;
        assert_eq!(enemies_alive(&w), u32::MAX);
    }

    /// A script's spawn takes the first place whose kind is none; an enemy keeps its point (its low five spawn flags)
    /// and is not spawned twice; none once as many enemies are out as the map allows.
    #[test]
    fn spawn_by_script() {
        let mut w = spawns_world();
        with_services(Path::new("/nonexistent"), |_| {
            assert_eq!(spawn(&mut w, 28, 0, 0, 0, 0, 1), Some(0));
            assert_eq!(spawn(&mut w, 8, 2, 4096, 0, 100, 5), Some(1));
            assert_eq!((w.chars.list[1].spawn_point, w.chars.list[1].rotation[1]), (2, 100));
            assert_eq!(spawn(&mut w, 8, 2, 0, 0, 0, 5), Some(1), "point 2's character is out");
            despawn(&mut w, 0);
            assert_eq!(spawn(&mut w, 8, 3, 0, 0, 0, 5), Some(0), "the freed place");
            assert_ne!(w.chars.list[0].id, w.chars.list[1].id);
            w.chars.limit = 2;
            assert_eq!(spawn(&mut w, 8, 4, 0, 0, 0, 5), Some(0), "the limit reached gives place 0");
            assert_eq!(w.chars.list.len(), 2);
        });
    }
}
