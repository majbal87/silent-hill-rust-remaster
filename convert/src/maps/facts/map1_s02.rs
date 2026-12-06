// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map1_s02, the school in the other world, its first floor and courtyard: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place, StalkerShapeTables, stalker_shapes};

/// Stalker: entries 1, 13 and 33 name no playback.
const STALKER: AnimTable = AnimTable {
    character: "stalker",
    at: 0x1_5BF4,
    entries: 96,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, N, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, N, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, //
        B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L,
    ],
    speeds: &[],
};

/// Creeper: entry 1 names no playback.
const CREEPER: AnimTable = AnimTable {
    character: "creeper",
    at: 0x1_77C0,
    entries: 36,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, B, L, //
        B, O, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-123, the entry after its 48 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x1_57E0,
    entries: 48,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, //
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// The stalker's collision shapes, at their places after its anim table.
const STALKER_SHAPES: StalkerShapeTables = stalker_shapes(0x1_5BF4);

pub(super) const PLACE: Place = Place {
    name: "map1_s02",
    path: "VIN/MAP1_S02.BIN",
    size: 116_224,
    crc32: 0xBAD1_99B4,
    kind: 2,
    points: (0x1_7CFC, 118),
    events: 0x1_83B8,
    event_functions: 22,
    // Message 20 shares the text of 19.
    messages: &[
        0x21EC, 0x21E8, 0x2168, 0x212C, 0x2100, 0x20C8, 0x2094, 0x2064, 0x2028, 0x1FF0, 0x1FB4, 0x1F7C, 0x1F6C, 0x1F58,
        0x1F44, 0x1F28, 0x1F00, 0x1EC0, 0x1EA0, 0x1E9C, 0x1E9C, 0x1E80, 0x1E64, 0x1E48, 0x1E10, 0x1DCC, 0x1DB8, 0x1D80,
        0x1D68, 0x1D30, 0x1CF8, 0x1CEC, 0x1CCC, 0x1CA8, 0x1C8C, 0x1C58, 0x1C2C, 0x1BF4, 0x1BC4, 0x1B88, 0x1B54, 0x1B4C,
        0x1B34, 0x1B1C, 0x1B00, 0x1AE4, 0x1AB4, 0x1A9C, 0x1A80, 0x1A48, 0x1A2C, 0x19F4, 0x19C0, 0x19A0, 0x1970,
    ],
    // The other school's music, shared with map1_s03: one limits table, the layers by room from its table.
    music_limits: Some(0x1_7C90),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[(0x1_7C98, 42)],
    rooms: Some(0x1_7C58),
    room_bounds: (-160, 160, -80, 200),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[STALKER, CREEPER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x1_5AF0, 24)),
    stalker_shapes: Some(&STALKER_SHAPES),
    fire: None,
    smoke: None,
    water_drops: Some(0x1_9B50),
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
