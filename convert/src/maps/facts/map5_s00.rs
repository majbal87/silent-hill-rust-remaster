// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map5_s00, the sewer: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place};

/// Hanged scratcher: entry 1 names no playback.
const HANGED_SCRATCHER: AnimTable = AnimTable {
    character: "hanged_scratcher",
    at: 0xFC28,
    entries: 54,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, L, //
        B, O, B, L, B, L, B, L, B, L, B, O, B, O, B, O, B, L, B, L, B, L,
    ],
    speeds: &[],
};

/// Creeper: entry 1 names no playback.
const CREEPER: AnimTable = AnimTable {
    character: "creeper",
    at: 0x1_0744,
    entries: 36,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, B, L, //
        B, O, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-105, the entry after its 30 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0xF980,
    entries: 30,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map5_s00",
    path: "VIN/MAP5_S00.BIN",
    size: 85_760,
    crc32: 0x0715_89B5,
    kind: 11,
    points: (0x1_103C, 46),
    events: 0x1_12E8,
    event_functions: 12,
    messages: &[
        0x1A68, 0x1A64, 0x19E4, 0x19A8, 0x197C, 0x1944, 0x1910, 0x18E0, 0x18A4, 0x186C, 0x1830, 0x17F8, 0x17E8, 0x17D4,
        0x17C0, 0x179C, 0x1774, 0x1740, 0x16FC, 0x16C8, 0x1670,
    ],
    // The sewer's music: one limits table, the layers by room from its table.
    music_limits: Some(0x1_0FF8),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[(0x1_1000, 22)],
    rooms: Some(0x1_0FDC),
    room_bounds: (-120, 80, -120, 80),
    rooms_padding: 3,
    named_rooms: None,
    anim_tables: &[HANGED_SCRATCHER, CREEPER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0xFB70, 15)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
