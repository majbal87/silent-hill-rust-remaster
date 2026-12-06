// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map6_s05, a stub place of the amusement park (no events): its file's facts.

use super::playback::{B, O};
use super::{AnimTable, Place};

/// Harry's table: statuses 76-79, the entry after its 4 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x368C,
    entries: 4,
    playback: &[B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map6_s05",
    path: "VIN/MAP6_S05.BIN",
    size: 16_640,
    crc32: 0xE033_68AC,
    kind: 8,
    points: (0x3734, 1),
    events: 0x3784,
    event_functions: 1,
    messages: &[
        0x136C, 0x1368, 0x12E8, 0x12AC, 0x1280, 0x1248, 0x1214, 0x11E4, 0x11A8, 0x1170, 0x1134, 0x10FC, 0x10EC, 0x10D8,
        0x10C4, 0x10B4,
    ],
    // The park's music, shared with map6_s04: three limit tables (by song).
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0x3700, 0x3708, 0x3710],
    music_room_layers: &[],
    // No room grid: its code tells its rooms by places alone.
    rooms: None,
    room_bounds: (0, 0, 0, 0),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x36DC, 2)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
