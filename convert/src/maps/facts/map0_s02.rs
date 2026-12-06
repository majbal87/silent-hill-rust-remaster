// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map0_s02, the rooms off the old town's streets: its file's facts.

use super::playback::{B, O};
use super::{AnimTable, Place};

/// Harry's table: statuses 76-89, the entry after its 14 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x6414,
    entries: 14,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map0_s02",
    path: "VIN/MAP0_S02.BIN",
    size: 40_960,
    crc32: 0xD0DA_9CFB,
    kind: 9,
    points: (0x65F4, 36),
    events: 0x6818,
    event_functions: 7,
    messages: &[
        0x16CC, 0x16C8, 0x1648, 0x160C, 0x15E0, 0x15A8, 0x1574, 0x1544, 0x1508, 0x14D0, 0x1494, 0x145C, 0x144C, 0x1438,
        0x1424, 0x13F0, 0x13C8, 0x139C, 0x136C, 0x1334, 0x1304, 0x12C8,
    ],
    // The room music shared with map2_s01, map2_s04, map4_s01, map5_s02, map5_s03 and map6_s01: nine tables it picks
    // from by room.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0x659C, 0x65A4, 0x65AC, 0x65B4, 0x65BC, 0x65C4, 0x65CC, 0x65D4, 0x65DC],
    music_room_layers: &[],
    rooms: Some(0x657C),
    room_bounds: (-200, 200, 0, 120),
    rooms_padding: 2,
    named_rooms: None,
    anim_tables: &[],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x6504, 7)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
