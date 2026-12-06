// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map's rooms and the room Harry is in (decision MOVE): each frame the room at Harry's place is kept in the save
//! (it picks the room's music). The room at a place is the one the map names there by its own places (the town's
//! streets: a grid of 5 columns by x and 5 rows by z within their bounds), else the one its room grid names (40-metre
//! cells over its bounds, 0 off the grid), the town's streets naming room 26 where their grid names none; a map with
//! no room grid is all room 0. On map6_s00 and map6_s02 some rooms are told apart by the ground's height there, asked
//! of the collision (decision ROOMGROUND). The maths, branches, order and values are the translation's
//! (port/v2/native/src/world/rooms.rs, maps/mod.rs); the tables are the map's converted record.

use std::sync::Arc;

use crate::records::maps::Map;
use crate::{GameData, World, chars};

/// The maps of the town's streets.
const TOWN: [&str; 4] = ["map0_s00", "map0_s01", "map2_s00", "map2_s03"];

/// The maps of the hospital and the resort area sharing one table of named rooms of 4 columns and 3 rows.
const SECOND_TABLE: [&str; 6] = ["map2_s02", "map4_s00", "map4_s02", "map4_s03", "map4_s05", "map4_s06"];

/// The room the town's streets name where their grid names none.
const STREETS: u8 = 26;

/// Metres in 1/4096 metre.
const fn q(metres: i32) -> i32 {
    metres * 4096
}

/// Metres in 1/4096 metre, truncated, for the places given in fractions of a metre.
fn qf(metres: f32) -> i32 {
    (metres * 4096.0) as i32
}

/// Keeps the room Harry is in, by his place. Where the room hangs on the ground's height, the collision's ground
/// probe gives it on the frame's space (decisions ROOMGROUND, CHARSIN).
pub(crate) fn update_room(w: &mut World) {
    let [x, _, z] = w.harry.position;
    let data = Arc::clone(&w.data);
    let name = w.map.name.clone();
    let map = w.save.map;
    let mut ground = |gx: i32, gz: i32| chars::with_space(w, |physics, space, _| physics.ground_height(space, gx, gz, map));
    let room = room_at(&data, &name, x, z, &mut ground);
    w.save.room = room as i8 as i32;
}

/// The room at (`x`, `z`) (1/4096 metre) on map `name`. The park (map6_s04, map6_s05) by circles: room 5 beyond z 80
/// m, 3, 2 and 4 within their circles, else 1; map6_s03 by x alone (rooms 15-20). Elsewhere the room the map names by
/// places of its own, else the one its grid names. `ground` gives the ground's height at a point (1/4096 metre); it
/// is asked once, only where map6_s00's and map6_s02's rooms hang on it.
pub fn room_at(data: &GameData, name: &str, x: i32, z: i32, ground: &mut dyn FnMut(i32, i32) -> i32) -> u8 {
    match name {
        "map6_s04" | "map6_s05" => {
            let square = |v: i32| ((v as i64 * v as i64) >> 12) as i32;
            let within = |cx: i32, cz: i32, radius: i32| {
                square(x.wrapping_add(q(cx))).wrapping_add(square(z.wrapping_add(q(cz)))) < q(radius * radius)
            };
            return if z > q(80) {
                5
            } else if within(16, 64, 18) {
                3
            } else if within(-14, 28, 18) {
                2
            } else if within(14, 28, 5) {
                4
            } else {
                1
            };
        }
        "map6_s03" => {
            return if x < q(27) {
                if x <= q(13) {
                    if x > q(-13) { 16 } else { 15 }
                } else {
                    17
                }
            } else if x < q(56) {
                18
            } else if x < q(72) {
                19
            } else {
                20
            };
        }
        _ => {}
    }
    let Some(map) = data.maps.map(name) else { return 0 };
    let named = named_room_at(map, x, z, ground);
    if named != 0 {
        return named;
    }
    if map.rooms.rows <= 0 {
        return 0;
    }
    let g = &map.rooms;
    if x < q(g.min_x) || x >= q(g.max_x) || z < q(g.min_z) || z >= q(g.max_z) {
        return 0;
    }
    let column = (x - q(g.min_x)) / q(40);
    let row = (z - q(g.min_z)) / q(40);
    let room = g.room(column, row);
    if room == 0 && TOWN.contains(&map.name.as_str()) {
        return STREETS;
    }
    room
}

/// The room the map names by places of its own at (`x`, `z`), 0 where it names none (then its grid names it). The
/// town's streets: within x -320..240 m and z -240..200 m, a column by x and a row by z, the room their 5 x 5 table
/// names there. The hospital and resort maps: 4 columns by x and 3 rows by z, their shared table; map5_s01 the same
/// table shape with its own columns and rows. map5_s00: by ranges. map6_s00 and map6_s02: rooms 3 and 16 by ranges;
/// south of z 0 and west of x -80 m rooms 17, 18 or 19 by x and whether the ground there (`ground`) is above 1 m.
fn named_room_at(map: &Map, x: i32, z: i32, ground: &mut dyn FnMut(i32, i32) -> i32) -> u8 {
    let name = map.name.as_str();
    let within = |v: i32, low: i32, high: i32| low <= v && v <= high;
    if TOWN.contains(&name) {
        if x < q(-320) || x >= q(240) || z < q(-240) || z >= q(200) {
            return 0;
        }
        let column = if within(x.wrapping_add(q(240)), q(-24), q(24)) {
            1
        } else if within(x.wrapping_add(q(120)), q(-24), q(24)) {
            2
        } else if within(x.wrapping_add(q(16)), 0, q(40)) {
            3
        } else if within(x.wrapping_sub(q(120)), q(-24), q(24)) {
            4
        } else {
            0
        };
        let row = if within(z.wrapping_add(q(202)), q(-18), q(18)) {
            1
        } else if within(z.wrapping_add(q(79)), q(-15), q(15)) && x < q(160) {
            2
        } else if within(z.wrapping_add(q(16)), 0, q(32)) {
            3
        } else if within(z.wrapping_sub(q(124)), q(-20), q(20)) {
            4
        } else {
            0
        };
        return map.named_rooms.room(column, row);
    }
    if SECOND_TABLE.contains(&name) || name == "map5_s01" {
        let (column, row) = if name == "map5_s01" {
            let column = if within(x.wrapping_add(qf(38.5)), qf(-16.5), qf(16.5))
                && z > q(-160)
                && (z < q(-120) || (z < q(-24) && x < q(-32)) || within(x.wrapping_add(q(40)), q(-12), q(12)))
            {
                1
            } else if within(x.wrapping_sub(q(38)), q(-6), q(6)) && z < q(-40) {
                2
            } else {
                0
            };
            let row = if within(z.wrapping_add(q(163)), q(-18), q(18)) {
                1
            } else if x > q(-40)
                && (if x > q(40) {
                    within(z.wrapping_add(q(36)), q(-16), q(16))
                } else {
                    within(z.wrapping_add(qf(43.5)), q(-12), q(12))
                })
            {
                2
            } else {
                0
            };
            (column, row)
        } else {
            let column = if within(x.wrapping_add(q(120)), q(-14), q(14)) && z < q(40) {
                1
            } else if within(x.wrapping_add(q(60)), q(-9), q(9)) && within(z.wrapping_add(q(40)), q(-34), q(34)) {
                2
            } else if within(x, q(-14), q(14)) && z > q(-80) {
                3
            } else {
                0
            };
            let row = if !within(x.wrapping_add(q(40)), q(-120), q(120)) {
                0
            } else if within(z.wrapping_add(q(80)), q(-14), q(14)) {
                1
            } else if within(z, q(-14), q(14)) {
                2
            } else {
                0
            };
            (column, row)
        };
        return map.named_rooms.room(column, row);
    }
    if name == "map5_s00" {
        return if x >= q(-40) {
            if within(x, q(16), q(24)) && z > q(-8) {
                if z < q(48) { 2 } else { 1 }
            } else if within(z.wrapping_add(q(12)), q(-4), q(4)) && within(x.wrapping_sub(q(40)), q(-8), q(8)) {
                3
            } else if within(x, q(48), q(56)) && within(z.wrapping_add(q(40)), q(-8), q(8)) {
                4
            } else {
                0
            }
        } else if within(x, q(-64), q(-56)) {
            if z > q(-8) {
                9
            } else if within(z.wrapping_add(q(52)), q(-36), q(36)) {
                8
            } else {
                0
            }
        } else if x > q(-64) && z < q(-88) {
            10
        } else if within(z, q(-94), q(-90)) && x > q(-89) {
            11
        } else if within(x, q(-96), q(-88)) && within(z.wrapping_add(q(46)), q(-30), q(30)) {
            13
        } else {
            0
        };
    }
    if name == "map6_s00" || name == "map6_s02" {
        return if within(z.wrapping_sub(q(127)), q(-17), q(17))
            && (x.wrapping_add(q(192)) as u32 > q(8) as u32 - 1 || z < q(130))
            && (x < q(-166) || z > q(112))
        {
            3
        } else if within(z.wrapping_sub(qf(8.5)), qf(-31.5), qf(31.5)) && x < qf(-159.5) {
            16
        } else if z < 0 && x < q(-80) {
            let high = ground(x, z) > q(1);
            if x < q(-160) {
                if high { 17 } else { 18 }
            } else if x >= q(-148) {
                if high { 18 } else { 19 }
            } else {
                18
            }
        } else {
            0
        };
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::maps::{NamedRooms, RoomGrid};

    /// A town map with a 2 x 2 room grid over x -320..-240, z -240..-160 and a named-rooms table of 5 rows naming room
    /// 7 at column 1, row 1 (x -240 m, z -202 m).
    fn data(name: &str) -> GameData {
        let mut named = vec![0; 25];
        named[5 + 1] = 7;
        let map = Map {
            name: name.into(),
            rooms: RoomGrid { min_x: -320, max_x: -240, min_z: -240, max_z: -160, rows: 2, cells: vec![1, 0, 3, 4] },
            named_rooms: NamedRooms { rows: 5, cells: named },
            ..Map::default()
        };
        let mut data = GameData::default();
        data.maps.maps = vec![map];
        data
    }

    /// The room at (`x`, `z`) where the ground is never asked.
    fn at(data: &GameData, name: &str, x: i32, z: i32) -> u8 {
        room_at(data, name, x, z, &mut |_, _| panic!("the ground asked outside map6_s00's and map6_s02's arm"))
    }

    /// The room at (`x`, `z`) with the ground `height` there, and each point the ground was asked at.
    fn at_ground(data: &GameData, name: &str, x: i32, z: i32, height: i32) -> (u8, Vec<(i32, i32)>) {
        let mut asked = Vec::new();
        let room = room_at(data, name, x, z, &mut |gx, gz| {
            asked.push((gx, gz));
            height
        });
        (room, asked)
    }

    /// map6_s00's and map6_s02's rooms (maps/mod.rs:350-372): 3 and 16 by place, the ground not asked; south of z 0
    /// and west of x -80 m, the ground asked once at Harry's point: above 1 m rooms 17 (x < -160 m) or 18 (x >= -148
    /// m), else 18 or 19; between them 18 either way; elsewhere none named and the ground not asked.
    #[test]
    fn rooms_by_ground() {
        for name in ["map6_s00", "map6_s02"] {
            let mut d = GameData::default();
            d.maps.maps = vec![Map { name: name.into(), ..Map::default() }];
            let (high, low) = (q(1) + 1, q(1));
            assert_eq!(at(&d, name, q(-170), q(127)), 3);
            assert_eq!(at(&d, name, q(-160), qf(8.5)), 16);
            assert_eq!(at(&d, name, q(-170), q(-10)), 16);
            assert_eq!(at(&d, name, q(-161), q(-1)), 16);
            for (x, z, room_high, room_low) in [
                (q(-170), q(-30), 17, 18),
                (q(-161), q(-24), 17, 18),
                (q(-150), q(-30), 18, 18),
                (q(-148), q(-30), 18, 19),
                (q(-100), q(-30), 18, 19),
                (q(-81), q(-50), 18, 19),
            ] {
                assert_eq!(at_ground(&d, name, x, z, high), (room_high, vec![(x, z)]));
                assert_eq!(at_ground(&d, name, x, z, low), (room_low, vec![(x, z)]));
            }
            // Not south of z 0 or not west of x -80 m: no room named, the grid's (none here) gives 0.
            assert_eq!(at(&d, name, q(-100), 0), 0);
            assert_eq!(at(&d, name, q(-80), q(-30)), 0);
        }
        // Another map's same point: the ground not asked.
        let mut d = GameData::default();
        d.maps.maps = vec![Map { name: "map6_s01".into(), ..Map::default() }];
        assert_eq!(at(&d, "map6_s01", q(-170), q(-30)), 0);
    }

    /// update_room asks the ground through the frame's collision space: on map6_s00 with no chunk read the probe
    /// gives 4 m (collide.rs:403-406), above 1 m, so room 17 at x -170 m, z -30 m.
    #[test]
    fn update_room_asks_the_collision() {
        let mut d = GameData::default();
        d.maps.maps = vec![Map { name: "map6_s00".into(), ..Map::default() }];
        let mut w = World::new(Arc::new(d));
        w.map.name = "map6_s00".into();
        w.save.map = 33;
        w.harry.position = [q(-170), 0, q(-30)];
        update_room(&mut w);
        assert_eq!(w.save.room, 17);
    }

    #[test]
    fn rooms_by_place() {
        let d = data("map0_s00");
        // Named first: x -240 m, z -202 m is column 1, row 1.
        assert_eq!(at(&d, "map0_s00", q(-240), q(-202)), 7);
        // The grid: column 0 row 0 is room 1; column 1 row 1 (x -260 m, z -170 m) room 4; column 0 row 1 names
        // none, so the streets' room 26.
        assert_eq!(at(&d, "map0_s00", q(-300), q(-230)), 1);
        assert_eq!(at(&d, "map0_s00", q(-260), q(-170)), 4);
        assert_eq!(at(&d, "map0_s00", q(-300), q(-170)), STREETS);
        // Off the grid: 0; a map not converted: 0.
        assert_eq!(at(&d, "map0_s00", q(0), q(0)), 0);
        assert_eq!(at(&d, "map1_s00", q(-300), q(-230)), 0);
        // Not a town map: no named rooms, and no room 26.
        let other = data("map3_s00");
        assert_eq!(at(&other, "map3_s00", q(-240), q(-202)), 0);
        assert_eq!(at(&other, "map3_s00", q(-300), q(-170)), 0);
        // The park by circles, map6_s03 by x, with no record needed.
        assert_eq!(at(&d, "map6_s04", 0, q(81)), 5);
        assert_eq!(at(&d, "map6_s05", q(-16), q(-64)), 3);
        assert_eq!(at(&d, "map6_s04", q(14), q(-28)), 2);
        assert_eq!(at(&d, "map6_s04", q(-14), q(-28)), 4);
        assert_eq!(at(&d, "map6_s04", 0, 0), 1);
        assert_eq!(at(&d, "map6_s03", q(-13), 0), 15);
        assert_eq!(at(&d, "map6_s03", q(13), 0), 16);
        assert_eq!(at(&d, "map6_s03", q(26), 0), 17);
        assert_eq!(at(&d, "map6_s03", q(55), 0), 18);
        assert_eq!(at(&d, "map6_s03", q(71), 0), 19);
        assert_eq!(at(&d, "map6_s03", q(72), 0), 20);
        // The hospital's shared table (4 columns, 3 rows): x -120 m, z -80 m is column 1, row 1.
        let mut second = vec![0; 12];
        second[3 + 1] = 9;
        let hospital = Map { name: "map2_s02".into(), named_rooms: NamedRooms { rows: 3, cells: second }, ..Map::default() };
        let mut h = GameData::default();
        h.maps.maps = vec![hospital];
        assert_eq!(at(&h, "map2_s02", q(-120), q(-80)), 9);
        // map5_s00 by ranges.
        let mut f = GameData::default();
        f.maps.maps = vec![Map { name: "map5_s00".into(), ..Map::default() }];
        assert_eq!(at(&f, "map5_s00", q(20), 0), 2);
        assert_eq!(at(&f, "map5_s00", q(-60), 0), 9);

        let mut w = World::new(Arc::new(d));
        w.map.name = "map0_s00".into();
        w.harry.position = [q(-260), 0, q(-170)];
        update_room(&mut w);
        assert_eq!(w.save.room, 4);
    }
}
