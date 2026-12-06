// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map1_s00, the school in the fog, its first floor, courtyard and basement: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place, StalkerShapeTables, stalker_shapes};

/// Larval stalker: entry 1 names no playback.
const LARVAL_STALKER: AnimTable = AnimTable {
    character: "larval_stalker",
    at: 0x1_1150,
    entries: 38,
    playback: &[
        B, N, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, L, B, L, B, L, B, O, //
        B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Stalker: entries 1, 13 and 33 name no playback.
const STALKER: AnimTable = AnimTable {
    character: "stalker",
    at: 0x1_1AD0,
    entries: 96,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, N, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, N, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, //
        B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-103, the entry after its 28 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x1_0ED4,
    entries: 28,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, L, B, L, B, O],
    speeds: &[],
};

/// The stalker's collision shapes, at their places after its anim table.
const STALKER_SHAPES: StalkerShapeTables = stalker_shapes(0x1_1AD0);

pub(super) const PLACE: Place = Place {
    name: "map1_s00",
    path: "VIN/MAP1_S00.BIN",
    size: 97_536,
    crc32: 0xF4C0_FDEA,
    kind: 1,
    points: (0x1_3740, 99),
    events: 0x1_3CE4,
    event_functions: 24,
    messages: &[
        0x2008, 0x2004, 0x1F84, 0x1F48, 0x1F1C, 0x1EE4, 0x1EB0, 0x1E80, 0x1E44, 0x1E0C, 0x1DD0, 0x1D98, 0x1D88, 0x1D74,
        0x1D60, 0x1D40, 0x1D18, 0x1CF0, 0x1CCC, 0x1CB4, 0x1C9C, 0x1C80, 0x1BEC, 0x1B50, 0x1AA4, 0x1A88, 0x1A50, 0x1A38,
        0x19F0, 0x19B0, 0x1990, 0x1974, 0x1954, 0x1924, 0x18E8, 0x18C4, 0x1898, 0x1860, 0x1818, 0x1800,
    ],
    // The school's music: one limits table, the layers by room from its table.
    music_limits: Some(0x1_36D4),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[(0x1_36DC, 42)],
    rooms: Some(0x1_369C),
    room_bounds: (-160, 160, -80, 200),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[LARVAL_STALKER, STALKER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x1_10A4, 14)),
    stalker_shapes: Some(&STALKER_SHAPES),
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
