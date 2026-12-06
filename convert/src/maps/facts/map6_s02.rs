// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map6_s02, the lighthouse on the lake: its file's facts.

use super::playback::{B, L, O};
use super::{AnimTable, Place};

/// Alessa.
const ALESSA: AnimTable = AnimTable {
    character: "alessa",
    at: 0xA230,
    entries: 22,
    playback: &[B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L],
    speeds: &[],
};

/// Harry's table: statuses 76-117, the entry after its 42 naming no playback; entries 19 (status 95) and 23 (status
/// 99) play at his own speed.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x9EA4,
    entries: 42,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, L, B, O, B, O, B, O, B, O, //
        B, O, B, O, B, O, B, L, B, O,
    ],
    speeds: &[(19, 1), (23, 1)],
};

pub(super) const PLACE: Place = Place {
    name: "map6_s02",
    path: "VIN/MAP6_S02.BIN",
    size: 47_360,
    crc32: 0xE2AF_03FF,
    kind: 6,
    points: (0xA44C, 9),
    events: 0xA538,
    event_functions: 7,
    messages: &[
        0x14C0, 0x14BC, 0x143C, 0x1400, 0x13D4, 0x139C, 0x1368, 0x1338, 0x12FC, 0x12C4, 0x1288, 0x1250, 0x1240, 0x122C,
        0x1218, 0x1204, 0x11F0, 0x11C4, 0x11B0, 0x11A0, 0x1194, 0x1148, 0x1124, 0x1110, 0x10F4,
    ],
    // The lighthouse's music, shared with map6_s00: one limits table, two tables of layers by room (the second by the
    // story).
    music_limits: Some(0xA3D8),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[(0xA3E4, 22), (0xA410, 22)],
    rooms: Some(0xA398),
    room_bounds: (-200, 80, -80, 280),
    rooms_padding: 1,
    named_rooms: None,
    anim_tables: &[ALESSA],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0xA154, 21)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
