// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map0_s00, the first street (the dream): its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place, StalkerShapeTables, stalker_shapes};

/// Cheryl.
const CHERYL: AnimTable =
    AnimTable { character: "cheryl", at: 0x1_5BFC, entries: 8, playback: &[B, L, B, L, B, L, B, L], speeds: &[] };

/// The stalker: entries 1, 13 and 33 name no playback.
const STALKER: AnimTable = AnimTable {
    character: "stalker",
    at: 0x1_4030,
    entries: 96,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, N, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, N, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, //
        B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L,
    ],
    speeds: &[],
};

/// The stalker's shapes: 279 keyframes in 21 tables, at their places after its anim table.
const STALKER_SHAPES: StalkerShapeTables = stalker_shapes(STALKER.at);

/// Harry's table: statuses 76-109, the entry after its 34 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x1_3D44,
    entries: 34,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O,
    ],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map0_s00",
    path: "VIN/MAP0_S00.BIN",
    size: 108_032,
    crc32: 0xB703_B74B,
    kind: 0,
    points: (0x1_5DA8, 71),
    events: 0x1_61DC,
    event_functions: 17,
    messages: &[
        0x1F30, 0x1F2C, 0x1EAC, 0x1E70, 0x1E44, 0x1E0C, 0x1DD8, 0x1DA8, 0x1D6C, 0x1D34, 0x1CF8, 0x1CC0, 0x1CB0, 0x1C9C,
        0x1C88, 0x1C5C, 0x1C40, 0x1C1C, 0x1BE8, 0x1BD0, 0x1BB8, 0x1B8C, 0x1B68, 0x1B48, 0x1B24, 0x1AF4, 0x1ACC, 0x1AB4,
        0x1A90, 0x1A7C, 0x1A4C, 0x1A24, 0x1A08, 0x19D0, 0x19AC, 0x1994, 0x1964, 0x193C, 0x1910,
    ],
    music_limits: Some(0x1_5D80),
    music_flags: Some(0x1_5D88),
    music_limit_tables: &[],
    music_room_layers: &[],
    rooms: Some(0x1_5C84),
    room_bounds: (-320, 240, -240, 400),
    rooms_padding: 0,
    named_rooms: Some((0x1_5D64, 5, 5)),
    anim_tables: &[CHERYL, STALKER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x1_3F74, 17)),
    stalker_shapes: Some(&STALKER_SHAPES),
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
