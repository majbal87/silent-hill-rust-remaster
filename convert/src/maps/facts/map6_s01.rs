// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map6_s01, the resort area's bar, where Harry meets Cybil again and Dahlia: its file's facts.

use super::playback::{B, L, O};
use super::{AnimTable, Place};

/// Cybil.
const CYBIL: AnimTable = AnimTable {
    character: "cybil",
    at: 0xA028,
    entries: 64,
    playback: &[
        B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, //
        B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L,
    ],
    speeds: &[],
};

/// Dahlia.
const DAHLIA: AnimTable = AnimTable {
    character: "dahlia",
    at: 0xA428,
    entries: 52,
    playback: &[
        B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, L, B, O, B, O, B, O, //
        B, O, B, O, B, L, B, O, B, L, B, O, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-87, the entry after its 12 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x9EF4,
    entries: 12,
    playback: &[B, O, B, O, B, O, B, O, B, L, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map6_s01",
    path: "VIN/MAP6_S01.BIN",
    size: 49_408,
    crc32: 0xF83B_4761,
    kind: 9,
    points: (0xA7E8, 16),
    events: 0xAA2C,
    event_functions: 6,
    messages: &[
        0x240C, 0x2408, 0x2388, 0x234C, 0x2320, 0x22E8, 0x22B4, 0x2284, 0x2248, 0x2210, 0x21D4, 0x219C, 0x218C, 0x2178,
        0x2164, 0x2150, 0x213C, 0x2114, 0x20F4, 0x20C0, 0x20B0, 0x206C, 0x202C, 0x2014, 0x1FDC, 0x1FB4, 0x1F6C, 0x1F48,
        0x1F00, 0x1EC4, 0x1EA0, 0x1E70, 0x1E38, 0x1DE4, 0x1DA4, 0x1D64, 0x1CFC, 0x1CBC, 0x1C84, 0x1C5C, 0x1C28, 0x1C04,
        0x1BD0, 0x1BB8, 0x1B80, 0x1B40, 0x1B2C, 0x1AEC, 0x1AD0, 0x1AB4, 0x1A74, 0x1A50, 0x1A30, 0x19FC, 0x19AC, 0x1984,
        0x1944, 0x1920, 0x18DC, 0x18AC, 0x186C, 0x1814, 0x17F4, 0x17AC, 0x177C, 0x1734, 0x16F0, 0x16CC, 0x16B0, 0x1698,
        0x1664, 0x1628, 0x15F0, 0x15D8, 0x15A4, 0x1550, 0x151C, 0x14F4, 0x14D4, 0x14AC, 0x1498, 0x1480, 0x144C, 0x142C,
        0x1404, 0x13AC, 0x138C, 0x1340, 0x1310, 0x12FC, 0x12E0,
    ],
    // The room music shared with map0_s02 and the others of its form: nine tables it picks from by room.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0xA790, 0xA798, 0xA7A0, 0xA7A8, 0xA7B0, 0xA7B8, 0xA7C0, 0xA7C8, 0xA7D0],
    music_room_layers: &[],
    rooms: Some(0xA770),
    room_bounds: (-200, 200, 0, 120),
    rooms_padding: 2,
    named_rooms: None,
    anim_tables: &[CYBIL, DAHLIA],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x9FC4, 6)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
