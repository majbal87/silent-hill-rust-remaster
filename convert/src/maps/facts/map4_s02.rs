// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map4_s02, Central Silent Hill's streets in the other world: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, GroanerFacts, Place, ScreamerTables, air_screamer};

/// Groaner: entry 1 names no playback.
const GROANER: AnimTable = AnimTable {
    character: "groaner",
    at: 0x2_18F0,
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
    at: 0x2_33B8,
    entries: 44,
    playback: &[
        B, N, B, L, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, L, B, O, B, L, B, L, B, L, B, L, //
        B, L, B, O, B, O, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-109, the entry after its 34 naming no playback; entries 19 (status 95) and 23 (status
/// 99) play at his own speed.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x2_14D8,
    entries: 34,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, L, B, O, B, O, B, O, B, O, //
        B, O,
    ],
    speeds: &[(19, 1), (23, 1)],
};

/// The Air Screamer's tables (its anim table's place), point lists and model scales.
const SCREAMER: ScreamerTables = ScreamerTables {
    at: 0x12AC,
    point_lists: [0x1204, 0x1214, 0x122C, 0x1244, 0x125C],
    large_scale: 0x2_18D0,
    small_scale: 0x2_18E0,
    forward_moves: Some(0x2_18A0),
};

/// The Groaner's tables after its sight table; this copy of its code asks nothing of its own.
const GROANER_FACTS: GroanerFacts = GroanerFacts { sight: 0x2_1C18, notice: 4096, pace_cuts: None };

pub(super) const PLACE: Place = Place {
    name: "map4_s02",
    path: "VIN/MAP4_S02.BIN",
    size: 163_584,
    crc32: 0x0C71_C0A6,
    kind: 4,
    points: (0x2_3EF8, 49),
    events: 0x2_4194,
    event_functions: 3,
    messages: &[
        0x326C, 0x3268, 0x31E8, 0x31AC, 0x3180, 0x3148, 0x3114, 0x30E4, 0x30A8, 0x3070, 0x3034, 0x2FFC, 0x2FEC, 0x2FD8,
        0x2FC4, 0x2FB0, 0x2F94,
    ],
    // The other streets' music, shared with map4_s03 and map4_s05: three limit tables (by song), the layers by room
    // from its table.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0x2_3EA0, 0x2_3EAC, 0x2_3EE0],
    music_room_layers: &[(0x2_3EB4, 22)],
    rooms: Some(0x2_3E28),
    room_bounds: (-240, 240, -120, 240),
    rooms_padding: 0,
    named_rooms: Some((0x2_3E94, 4, 3)),
    anim_tables: &[air_screamer(SCREAMER.at), GROANER, ROMPER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x2_1708, 17)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: Some(&SCREAMER),
    groaner: Some(&GROANER_FACTS),
};
