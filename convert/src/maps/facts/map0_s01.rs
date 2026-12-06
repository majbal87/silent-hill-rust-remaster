// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map0_s01, the café: its file's facts.

use super::playback::{B, L, O};
use super::{AnimTable, Place, ScreamerTables, air_screamer};

/// Cybil.
const CYBIL: AnimTable = AnimTable {
    character: "cybil",
    at: 0x1_4318,
    entries: 64,
    playback: &[
        B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, //
        B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-115, the entry after its 40 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x1_3EB8,
    entries: 40,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, O, B, L, B, L, B, O,
    ],
    speeds: &[],
};

/// The Air Screamer's tables (its anim table's place), point lists and model scales.
const SCREAMER: ScreamerTables = ScreamerTables {
    at: 0x1520,
    point_lists: [0x1478, 0x1488, 0x14A0, 0x14B8, 0x14D0],
    large_scale: 0x1_42F8,
    small_scale: 0x1_4308,
    forward_moves: None,
};

pub(super) const PLACE: Place = Place {
    name: "map0_s01",
    path: "VIN/MAP0_S01.BIN",
    size: 102_656,
    crc32: 0x159A_DDE1,
    kind: 0,
    points: (0x1_482C, 15),
    events: 0x1_4A40,
    event_functions: 12,
    messages: &[
        0x3380, 0x337C, 0x32FC, 0x32C0, 0x3294, 0x325C, 0x3228, 0x31F8, 0x31BC, 0x3184, 0x3148, 0x3110, 0x3100, 0x30EC,
        0x30D8, 0x30B8, 0x3098, 0x303C, 0x3020, 0x2FCC, 0x2F98, 0x2F58, 0x2F30, 0x2F08, 0x2EF0, 0x2EC8, 0x2E80, 0x2E68,
        0x2E54, 0x2E14, 0x2DF4, 0x2DC0, 0x2D74, 0x2D54, 0x2D3C, 0x2D20, 0x2D0C, 0x2CF4, 0x2CD8, 0x2C8C, 0x2C4C, 0x2C0C,
        0x2BF8, 0x2BB0, 0x2B78, 0x2B60, 0x2B3C, 0x2AE4, 0x2AA4, 0x2A84, 0x2A68, 0x2A24, 0x2A08, 0x29C0, 0x2988, 0x2950,
        0x2938, 0x291C, 0x28B8, 0x2878, 0x2840, 0x280C, 0x27F0, 0x27B0, 0x2778, 0x2740, 0x273C, 0x26F8, 0x26B0, 0x265C,
        0x2638, 0x2608, 0x25E8, 0x25BC, 0x2590, 0x2568,
    ],
    // The café's music: its layers by its own code, with no table.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[],
    rooms: Some(0x1_4720),
    room_bounds: (-320, 240, -240, 400),
    rooms_padding: 0,
    named_rooms: Some((0x1_4800, 5, 5)),
    anim_tables: &[air_screamer(SCREAMER.at), CYBIL],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x1_4148, 20)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: Some(&SCREAMER),
    groaner: None,
};
