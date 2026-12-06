// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map5_s03, Norman's Motel, in the resort area: its file's facts.

use super::playback::{B, L, O};
use super::{AnimTable, Place};

/// Kaufmann.
const KAUFMANN: AnimTable = AnimTable {
    character: "kaufmann",
    at: 0x9DC0,
    entries: 46,
    playback: &[
        B, L, B, L, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, //
        B, O, B, L, B, O, B, O, B, L, B, O, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-105, the entry after its 30 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x9B18,
    entries: 30,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map5_s03",
    path: "VIN/MAP5_S03.BIN",
    size: 56_320,
    crc32: 0x42DB_EA72,
    kind: 9,
    points: (0xA120, 40),
    events: 0xA43C,
    event_functions: 11,
    messages: &[
        0x2228, 0x2224, 0x21A4, 0x2168, 0x213C, 0x2104, 0x20D0, 0x20A0, 0x2064, 0x202C, 0x1FF0, 0x1FB8, 0x1FA8, 0x1F94,
        0x1F80, 0x1F54, 0x1F3C, 0x1F0C, 0x1EDC, 0x1EC4, 0x1E90, 0x1E84, 0x1E74, 0x1E34, 0x1E00, 0x1DEC, 0x1D90, 0x1D78,
        0x1D5C, 0x1D34, 0x1CCC, 0x1CB8, 0x1C74, 0x1C40, 0x1BFC, 0x1BD8, 0x1B94, 0x1B7C, 0x1B34, 0x1AF4, 0x1ABC, 0x1A54,
        0x1A30, 0x19F0, 0x19B0, 0x1994, 0x1984, 0x1948, 0x186C, 0x1858, 0x1824, 0x17E8, 0x17A0, 0x1770, 0x1748, 0x1708,
        0x16BC, 0x168C, 0x1658, 0x1614, 0x1600, 0x15CC, 0x1588, 0x1570, 0x1538, 0x1524, 0x14F8, 0x14E0,
    ],
    // The room music shared with map0_s02 and the others of its form: nine tables it picks from by room.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0xA0C8, 0xA0D0, 0xA0D8, 0xA0E0, 0xA0E8, 0xA0F0, 0xA0F8, 0xA100, 0xA108],
    music_room_layers: &[],
    rooms: Some(0xA0A8),
    room_bounds: (-200, 200, 0, 120),
    rooms_padding: 2,
    named_rooms: None,
    anim_tables: &[KAUFMANN],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x9D08, 15)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
