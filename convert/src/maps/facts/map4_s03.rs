// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map4_s03, the fence that gives way and the Twinfeeler's pit below it: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place};

/// Twinfeeler: entry 1 names no playback.
const TWINFEELER: AnimTable = AnimTable {
    character: "twinfeeler",
    at: 0x1_1918,
    entries: 48,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, O, B, O, B, L, B, L, B, L, B, L, B, L, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-105, the entry after its 30 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x1_1224,
    entries: 30,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map4_s03",
    path: "VIN/MAP4_S03.BIN",
    size: 95_488,
    crc32: 0x4480_99E7,
    kind: 4,
    points: (0x1_1EFC, 30),
    events: 0x1_20DC,
    event_functions: 9,
    messages: &[
        0x166C, 0x1668, 0x15E8, 0x15AC, 0x1580, 0x1548, 0x1514, 0x14E4, 0x14A8, 0x1470, 0x1434, 0x13FC, 0x13EC, 0x13D8,
        0x13C4, 0x13A8, 0x1390, 0x1358, 0x1340, 0x1314, 0x12EC,
    ],
    // The other streets' music, shared with map4_s02 and map4_s05: three limit tables (by song), the layers by room
    // from its table.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0x1_1EA4, 0x1_1EB0, 0x1_1EE4],
    music_room_layers: &[(0x1_1EB8, 22)],
    rooms: Some(0x1_1E2C),
    room_bounds: (-240, 240, -120, 240),
    rooms_padding: 0,
    named_rooms: Some((0x1_1E98, 4, 3)),
    anim_tables: &[TWINFEELER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x1_1414, 15)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
