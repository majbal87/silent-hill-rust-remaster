// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map1_s05, the other school's courtyard, where Split Head is fought: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place};

/// Split head: entry 1 names no playback.
const SPLIT_HEAD: AnimTable = AnimTable {
    character: "split_head",
    at: 0xC310,
    entries: 30,
    playback: &[B, N, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, L, B, L],
    speeds: &[],
};

/// Harry's table: statuses 76-97, the entry after its 22 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0xC10C,
    entries: 22,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map1_s05",
    path: "VIN/MAP1_S05.BIN",
    size: 61_952,
    crc32: 0xE34D_62C8,
    kind: 2,
    points: (0xC6DC, 2),
    events: 0xC704,
    event_functions: 4,
    messages: &[
        0x1504, 0x1500, 0x1480, 0x1444, 0x1418, 0x13E0, 0x13AC, 0x137C, 0x1340, 0x1308, 0x12CC, 0x1294, 0x1284, 0x1270,
        0x125C,
    ],
    // The Split Head fight's music: one limits table.
    music_limits: Some(0xC6C4),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[],
    rooms: Some(0xC68C),
    room_bounds: (-160, 160, -80, 200),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[SPLIT_HEAD],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0xC27C, 11)),
    stalker_shapes: None,
    fire: Some(0xEFF0),
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
