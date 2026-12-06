// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map2_s01, the Balkan Church, in Old Silent Hill: its file's facts.

use super::playback::{B, L, O};
use super::{AnimTable, Place};

/// Dahlia.
const DAHLIA: AnimTable = AnimTable {
    character: "dahlia",
    at: 0x6874,
    entries: 52,
    playback: &[
        B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, L, B, O, B, O, B, O, //
        B, O, B, O, B, L, B, O, B, L, B, O, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-85, the entry after its 10 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x6768,
    entries: 10,
    playback: &[B, O, B, O, B, O, B, L, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map2_s01",
    path: "VIN/MAP2_S01.BIN",
    size: 33_536,
    crc32: 0x4E63_2445,
    kind: 9,
    points: (0x6C34, 26),
    events: 0x6E34,
    event_functions: 6,
    messages: &[
        0x19D4, 0x19D0, 0x1950, 0x1914, 0x18E8, 0x18B0, 0x187C, 0x184C, 0x1810, 0x17D8, 0x179C, 0x1764, 0x1754, 0x1740,
        0x172C, 0x1704, 0x16BC, 0x1690, 0x1670, 0x164C, 0x1638, 0x1610, 0x15F0, 0x15BC, 0x15A4, 0x1558, 0x1534, 0x14F4,
        0x14BC, 0x1488, 0x144C, 0x1410, 0x13EC, 0x13A8, 0x1380, 0x134C, 0x1314, 0x1308, 0x12F4, 0x12C4, 0x1290, 0x1260,
        0x1224, 0x11F0,
    ],
    // The room music shared with map0_s02 and the others of its form: nine tables it picks from by room.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0x6BDC, 0x6BE4, 0x6BEC, 0x6BF4, 0x6BFC, 0x6C04, 0x6C0C, 0x6C14, 0x6C1C],
    music_room_layers: &[],
    rooms: Some(0x6BBC),
    room_bounds: (-200, 200, 0, 120),
    rooms_padding: 2,
    named_rooms: None,
    anim_tables: &[DAHLIA],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x6818, 5)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
