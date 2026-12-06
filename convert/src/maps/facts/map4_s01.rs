// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map4_s01, the antique shop, Cybil there, and the altar behind its cabinet: its file's facts.

use super::playback::{B, L, O};
use super::{AnimTable, Place};

/// Cybil.
const CYBIL: AnimTable = AnimTable {
    character: "cybil",
    at: 0xBBD8,
    entries: 64,
    playback: &[
        B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, //
        B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-105, the entry after its 30 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0xB93C,
    entries: 30,
    playback: &[B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map4_s01",
    path: "VIN/MAP4_S01.BIN",
    size: 60_416,
    crc32: 0x4F6E_3409,
    kind: 9,
    points: (0xC058, 24),
    events: 0xC378,
    event_functions: 10,
    // Message 60 shares the text of 40.
    messages: &[
        0x29EC, 0x29E8, 0x2968, 0x292C, 0x2900, 0x28C8, 0x2894, 0x2864, 0x2828, 0x27F0, 0x27B4, 0x277C, 0x276C, 0x2758,
        0x2744, 0x2728, 0x2714, 0x2700, 0x26E0, 0x2694, 0x267C, 0x2638, 0x25FC, 0x25DC, 0x25A4, 0x256C, 0x252C, 0x24F0,
        0x24D4, 0x24B8, 0x2478, 0x2444, 0x2408, 0x23D0, 0x238C, 0x2368, 0x2334, 0x22E0, 0x22B4, 0x2278, 0x2268, 0x2240,
        0x220C, 0x21CC, 0x21B0, 0x21A0, 0x218C, 0x2138, 0x2118, 0x20F0, 0x20C8, 0x20AC, 0x2080, 0x203C, 0x2008, 0x1FDC,
        0x1F94, 0x1F74, 0x1F2C, 0x1F04, 0x2268, 0x1EEC, 0x1ECC, 0x1E98, 0x1E78, 0x1E68, 0x1E18, 0x1DF4, 0x1DD8, 0x1DC4,
        0x1DA0, 0x1D88, 0x1D3C, 0x1D24, 0x1D10, 0x1CFC, 0x1CD4, 0x1C7C, 0x1C54, 0x1C34, 0x1BEC, 0x1BA0, 0x1B7C, 0x1B44,
        0x1AF0, 0x1AAC, 0x1A9C, 0x1A68, 0x1A54,
    ],
    // The room music shared with map0_s02 and the others of its form: nine tables it picks from by room.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0xC000, 0xC008, 0xC010, 0xC018, 0xC020, 0xC028, 0xC030, 0xC038, 0xC040],
    music_room_layers: &[],
    rooms: Some(0xBFE0),
    room_bounds: (-200, 200, 0, 120),
    rooms_padding: 2,
    named_rooms: None,
    anim_tables: &[CYBIL],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0xBB2C, 15)),
    stalker_shapes: None,
    fire: Some(0xE9A8),
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
