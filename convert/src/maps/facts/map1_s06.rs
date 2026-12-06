// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map1_s06, the school in the fog again, after Split Head: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place};

/// Split head: entry 1 names no playback.
const SPLIT_HEAD: AnimTable = AnimTable {
    character: "split_head",
    at: 0xD8BC,
    entries: 30,
    playback: &[B, N, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, L, B, L],
    speeds: &[],
};

/// Harry's table: statuses 76-83, the entry after its 8 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0xD7C8,
    entries: 8,
    playback: &[B, O, B, O, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map1_s06",
    path: "VIN/MAP1_S06.BIN",
    size: 72_704,
    crc32: 0xF73F_FF1E,
    kind: 1,
    points: (0xDC88, 52),
    events: 0xDF98,
    event_functions: 9,
    messages: &[
        0x1970, 0x196C, 0x18EC, 0x18B0, 0x1884, 0x184C, 0x1818, 0x17E8, 0x17AC, 0x1774, 0x1738, 0x1700, 0x16F0, 0x16DC,
        0x16C8, 0x16BC, 0x169C, 0x1674, 0x163C, 0x1624, 0x1604, 0x15D0, 0x15B8, 0x1578, 0x1530, 0x151C, 0x14D0, 0x1498,
        0x1480, 0x1458, 0x1434,
    ],
    // The school's last music: one limits table.
    music_limits: Some(0xDC70),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[],
    rooms: Some(0xDC38),
    room_bounds: (-160, 160, -80, 200),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[SPLIT_HEAD],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0xD858, 4)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
