// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map3_s01, Alchemilla Hospital's other floors, the first time through: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place};

/// Creeper: entry 1 names no playback.
const CREEPER: AnimTable = AnimTable {
    character: "creeper",
    at: 0xA740,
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
    at: 0xA494,
    entries: 30,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map3_s01",
    path: "VIN/MAP3_S01.BIN",
    size: 62_208,
    crc32: 0xE7DD_E142,
    kind: 13,
    points: (0xAC80, 102),
    events: 0xB228,
    event_functions: 15,
    messages: &[
        0x1B0C, 0x1B08, 0x1A88, 0x1A4C, 0x1A20, 0x19E8, 0x19B4, 0x1984, 0x1948, 0x1910, 0x18D4, 0x189C, 0x188C, 0x1878,
        0x1864, 0x1830, 0x1810, 0x17D4, 0x1788, 0x176C, 0x1748, 0x1710, 0x16D8, 0x1694, 0x165C, 0x1604, 0x15DC, 0x15C0,
        0x1598, 0x1574, 0x1530, 0x14F8, 0x14C0, 0x1470, 0x143C, 0x13FC, 0x13E4, 0x13B8, 0x1398, 0x1380, 0x1368,
    ],
    // The hospital's music, shared with map3_s00 and map3_s06: no limits table, the layers by room from its table.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[(0xABF8, 60)],
    rooms: Some(0xABD8),
    room_bounds: (-40, 160, -80, 160),
    rooms_padding: 2,
    named_rooms: None,
    anim_tables: &[CREEPER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0xA684, 15)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
