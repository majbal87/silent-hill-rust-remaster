// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map6_s03, the sewer between the resort town and the amusement park: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place, StalkerShapeTables, stalker_shapes};

/// Stalker: entries 1, 13 and 33 name no playback.
const STALKER: AnimTable = AnimTable {
    character: "stalker",
    at: 0x1_007C,
    entries: 96,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, N, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, N, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, //
        B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L,
    ],
    speeds: &[],
};

/// Hanged scratcher: entry 1 names no playback.
const HANGED_SCRATCHER: AnimTable = AnimTable {
    character: "hanged_scratcher",
    at: 0x1_1C48,
    entries: 54,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, L, //
        B, O, B, L, B, L, B, L, B, L, B, O, B, O, B, O, B, L, B, L, B, L,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-103, the entry after its 28 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0xFDFC,
    entries: 28,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, L, B, L, B, O],
    speeds: &[],
};

/// The stalker's collision shapes, at their places after its anim table.
const STALKER_SHAPES: StalkerShapeTables = stalker_shapes(0x1_007C);

pub(super) const PLACE: Place = Place {
    name: "map6_s03",
    path: "VIN/MAP6_S03.BIN",
    size: 92_928,
    crc32: 0x89C7_7EF0,
    kind: 12,
    points: (0x1_27B4, 13),
    events: 0x1_28AC,
    event_functions: 6,
    messages: &[
        0x1C7C, 0x1C78, 0x1BF8, 0x1BBC, 0x1B90, 0x1B58, 0x1B24, 0x1AF4, 0x1AB8, 0x1A80, 0x1A44, 0x1A0C, 0x19FC, 0x19E8,
        0x19D4, 0x197C, 0x1948,
    ],
    // The sewer's music: one limits table, the layers by room from its table.
    music_limits: Some(0x1_2764),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[(0x1_276C, 22)],
    // No room grid: its code tells its rooms by places alone.
    rooms: None,
    room_bounds: (0, 0, 0, 0),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[STALKER, HANGED_SCRATCHER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0xFFCC, 14)),
    stalker_shapes: Some(&STALKER_SHAPES),
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
