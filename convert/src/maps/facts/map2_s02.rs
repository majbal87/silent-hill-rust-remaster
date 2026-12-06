// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map2_s02, Central Silent Hill's streets: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, GroanerFacts, Place, ScreamerTables, air_screamer};

/// Groaner: entry 1 names no playback.
const GROANER: AnimTable = AnimTable {
    character: "groaner",
    at: 0x2_1914,
    entries: 48,
    playback: &[
        B, N, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, L, B, O, //
        B, L, B, L, B, L, B, L, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Romper: entry 1 names no playback.
const ROMPER: AnimTable = AnimTable {
    character: "romper",
    at: 0x2_33DC,
    entries: 44,
    playback: &[
        B, N, B, L, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, L, B, O, B, L, B, L, B, L, B, L, //
        B, L, B, O, B, O, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-107, the entry after its 32 naming no playback; entries 17 (status 93) and 21 (status
/// 97) play at his own speed.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x2_1524,
    entries: 32,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, L, B, O, B, O, B, O, B, O, B, O],
    speeds: &[(17, 1), (21, 1)],
};

/// The Air Screamer's tables (its anim table's place), point lists and model scales.
const SCREAMER: ScreamerTables = ScreamerTables {
    at: 0x1320,
    point_lists: [0x1278, 0x1288, 0x12A0, 0x12B8, 0x12D0],
    large_scale: 0x2_18F4,
    small_scale: 0x2_1904,
    forward_moves: Some(0x2_18C4),
};

/// The Groaner's tables after its sight table; this copy of its code asks nothing of its own.
const GROANER_FACTS: GroanerFacts = GroanerFacts { sight: 0x2_1C3C, notice: 4096, pace_cuts: None };

pub(super) const PLACE: Place = Place {
    name: "map2_s02",
    path: "VIN/MAP2_S02.BIN",
    size: 161_536,
    crc32: 0x9A3C_F868,
    kind: 3,
    points: (0x2_3EDC, 46),
    events: 0x2_4164,
    event_functions: 6,
    messages: &[
        0x3310, 0x330C, 0x328C, 0x3250, 0x3224, 0x31EC, 0x31B8, 0x3188, 0x314C, 0x3114, 0x30D8, 0x30A0, 0x3090, 0x307C,
        0x3068, 0x303C, 0x3020, 0x300C,
    ],
    // The streets' music, shared with map4_s00 and map4_s06: one limits table.
    music_limits: Some(0x2_3EC4),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[],
    rooms: Some(0x2_3E4C),
    room_bounds: (-240, 240, -120, 240),
    rooms_padding: 0,
    named_rooms: Some((0x2_3EB8, 4, 3)),
    anim_tables: &[air_screamer(SCREAMER.at), GROANER, ROMPER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x2_1734, 16)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: Some(&SCREAMER),
    groaner: Some(&GROANER_FACTS),
};
