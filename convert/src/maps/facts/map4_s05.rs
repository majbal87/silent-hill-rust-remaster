// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map4_s05, the other world's streets by the Floatstinger: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place};

/// Floatstinger: entry 1 names no playback.
const FLOATSTINGER: AnimTable = AnimTable {
    character: "floatstinger",
    at: 0xE2EC,
    entries: 26,
    playback: &[B, N, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, L, B, L, B, L, B, O],
    speeds: &[],
};

/// Harry's table: statuses 76-99, the entry after its 24 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0xE05C,
    entries: 24,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map4_s05",
    path: "VIN/MAP4_S05.BIN",
    size: 75_008,
    crc32: 0xF347_75D5,
    kind: 4,
    points: (0xE5CC, 19),
    events: 0xE714,
    event_functions: 6,
    messages: &[
        0x1668, 0x1664, 0x15E4, 0x15A8, 0x157C, 0x1544, 0x1510, 0x14E0, 0x14A4, 0x146C, 0x1430, 0x13F8, 0x13E8, 0x13D4,
        0x13C0, 0x13AC, 0x1390, 0x1370, 0x1354,
    ],
    // The other streets' music, shared with map4_s02 and map4_s03: three limit tables (by song), the layers by room
    // from its table.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0xE574, 0xE580, 0xE5B4],
    music_room_layers: &[(0xE588, 22)],
    rooms: Some(0xE4FC),
    room_bounds: (-240, 240, -120, 240),
    rooms_padding: 0,
    named_rooms: Some((0xE568, 4, 3)),
    anim_tables: &[FLOATSTINGER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0xE1EC, 12)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
