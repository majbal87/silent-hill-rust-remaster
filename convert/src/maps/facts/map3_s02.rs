// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map3_s02, Alchemilla Hospital, where Alessa goes down the stairs: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place};

/// Creeper: entry 1 names no playback.
const CREEPER: AnimTable = AnimTable {
    character: "creeper",
    at: 0x815C,
    entries: 36,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, B, L, //
        B, O, B, O,
    ],
    speeds: &[],
};

/// Alessa.
const ALESSA: AnimTable = AnimTable {
    character: "alessa",
    at: 0x85F4,
    entries: 22,
    playback: &[B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L],
    speeds: &[],
};

/// Harry's table: statuses 76-101, the entry after its 26 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x7F0C,
    entries: 26,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map3_s02",
    path: "VIN/MAP3_S02.BIN",
    size: 39_936,
    crc32: 0xD0EF_DB4D,
    kind: 14,
    points: (0x882C, 16),
    events: 0x8948,
    event_functions: 6,
    messages: &[
        0x157C, 0x1578, 0x14F8, 0x14BC, 0x1490, 0x1458, 0x1424, 0x13F4, 0x13B8, 0x1380, 0x1344, 0x130C, 0x12FC, 0x12E8,
        0x12D4, 0x1294, 0x1280,
    ],
    // The hospital's music, shared with map3_s03 to map3_s05 and map4_s04: its limits table, the second table room 3
    // copies from its own bytes (track 31), the layers by room from its table.
    music_limits: Some(0x879C),
    music_flags: None,
    music_limit_tables: &[0x1194],
    music_room_layers: &[(0x87A4, 60)],
    rooms: Some(0x875C),
    room_bounds: (-160, 160, -160, 160),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[CREEPER, ALESSA],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x80BC, 13)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
