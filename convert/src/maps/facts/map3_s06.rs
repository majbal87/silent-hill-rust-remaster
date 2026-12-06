// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map3_s06, Alchemilla Hospital's first floor, back from the other world: its file's facts.

use super::playback::{B, L, O};
use super::{AnimTable, Place};

/// Dahlia.
const DAHLIA: AnimTable = AnimTable {
    character: "dahlia",
    at: 0x8764,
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
    at: 0x8648,
    entries: 10,
    playback: &[B, O, B, O, B, O, B, L, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map3_s06",
    path: "VIN/MAP3_S06.BIN",
    size: 51_968,
    crc32: 0xF7FD_7261,
    kind: 13,
    points: (0x8B54, 60),
    events: 0x8F00,
    event_functions: 8,
    messages: &[
        0x1CA0, 0x1C9C, 0x1C1C, 0x1BE0, 0x1BB4, 0x1B7C, 0x1B48, 0x1B18, 0x1ADC, 0x1AA4, 0x1A68, 0x1A30, 0x1A20, 0x1A0C,
        0x19F8, 0x19D8, 0x19B8, 0x199C, 0x1974, 0x1934, 0x1920, 0x18E8, 0x1898, 0x1870, 0x181C, 0x17E8, 0x179C, 0x1750,
        0x16F8, 0x16C0, 0x16A0, 0x1678, 0x1650, 0x1634, 0x1600, 0x15C8, 0x158C, 0x1548, 0x1524, 0x14E4, 0x14AC, 0x1494,
        0x1468, 0x1450, 0x1410, 0x13F8, 0x13C4,
    ],
    // The hospital's music, shared with map3_s00 and map3_s01: no limits table, the layers by room from its table.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[(0x8ACC, 60)],
    rooms: Some(0x8AAC),
    room_bounds: (-40, 160, -80, 160),
    rooms_padding: 2,
    named_rooms: None,
    anim_tables: &[DAHLIA],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x86F8, 5)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
