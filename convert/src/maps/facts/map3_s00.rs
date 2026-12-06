// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map3_s00, Alchemilla Hospital's first floor, in the fog: its file's facts.

use super::playback::{B, L, O};
use super::{AnimTable, Place};

/// Kaufmann.
const KAUFMANN: AnimTable = AnimTable {
    character: "kaufmann",
    at: 0x8968,
    entries: 46,
    playback: &[
        B, L, B, L, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, //
        B, O, B, L, B, O, B, O, B, L, B, O, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-85, the entry after its 10 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x884C,
    entries: 10,
    playback: &[B, O, B, O, B, O, B, L, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map3_s00",
    path: "VIN/MAP3_S00.BIN",
    size: 51_456,
    crc32: 0x2B2C_94C5,
    kind: 13,
    points: (0x8CF8, 17),
    events: 0x8EAC,
    event_functions: 6,
    messages: &[
        0x1D68, 0x1D64, 0x1CE4, 0x1CA8, 0x1C7C, 0x1C44, 0x1C10, 0x1BE0, 0x1BA4, 0x1B6C, 0x1B30, 0x1AF8, 0x1AE8, 0x1AD4,
        0x1AC0, 0x1AA8, 0x1A98, 0x1A74, 0x1A48, 0x1A04, 0x19D4, 0x19B8, 0x1970, 0x1934, 0x1914, 0x18B4, 0x1880, 0x1844,
        0x1810, 0x17E8, 0x17B0, 0x1784, 0x173C, 0x1724, 0x16EC, 0x16C4, 0x168C, 0x1660, 0x1608, 0x15FC, 0x15C4, 0x1598,
        0x154C, 0x1524, 0x14FC, 0x14C0, 0x148C, 0x1468, 0x1430, 0x13EC, 0x13D4, 0x13BC,
    ],
    // The hospital's music, shared with map3_s01 and map3_s06: no limits table, the layers by room from its table.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[(0x8C70, 60)],
    rooms: Some(0x8C50),
    room_bounds: (-40, 160, -80, 160),
    rooms_padding: 2,
    named_rooms: None,
    anim_tables: &[KAUFMANN],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x88FC, 5)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
