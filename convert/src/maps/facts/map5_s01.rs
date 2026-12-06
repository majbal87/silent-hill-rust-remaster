// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map5_s01, the resort area: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, GroanerFacts, Place, ScreamerTables, air_screamer};

/// Groaner: entry 1 names no playback.
const GROANER: AnimTable = AnimTable {
    character: "groaner",
    at: 0x2_418C,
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
    at: 0x2_5C54,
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
    at: 0x2_3D6C,
    entries: 34,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, L, B, O, B, O, B, O, B, O, //
        B, O,
    ],
    speeds: &[(19, 1), (23, 1)],
};

/// The Air Screamer's tables (its anim table's place), point lists and model scales.
const SCREAMER: ScreamerTables = ScreamerTables {
    at: 0x1320,
    point_lists: [0x1278, 0x1288, 0x12A0, 0x12B8, 0x12D0],
    large_scale: 0x2_416C,
    small_scale: 0x2_417C,
    forward_moves: Some(0x2_413C),
};

/// The Groaner's tables after its sight table; this copy of its code asks nothing of its own.
const GROANER_FACTS: GroanerFacts = GroanerFacts { sight: 0x2_44B4, notice: 4096, pace_cuts: None };

pub(super) const PLACE: Place = Place {
    name: "map5_s01",
    path: "VIN/MAP5_S01.BIN",
    size: 174_592,
    crc32: 0x7A9F_D24A,
    kind: 5,
    points: (0x2_6744, 45),
    events: 0x2_69D0,
    event_functions: 8,
    messages: &[
        0x3360, 0x335C, 0x32DC, 0x32A0, 0x3274, 0x323C, 0x3208, 0x31D8, 0x319C, 0x3164, 0x3128, 0x30F0, 0x30E0, 0x30CC,
        0x30B8, 0x307C, 0x3064, 0x303C, 0x3028, 0x300C,
    ],
    // The resort's music: one limits table, the layers by room from its table.
    music_limits: Some(0x2_66FC),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[(0x2_6708, 22)],
    rooms: Some(0x2_66C4),
    room_bounds: (-200, 80, -200, 40),
    rooms_padding: 2,
    named_rooms: Some((0x2_66F0, 4, 3)),
    anim_tables: &[air_screamer(SCREAMER.at), GROANER, ROMPER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x2_3F9C, 17)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: Some(&SCREAMER),
    groaner: Some(&GROANER_FACTS),
};
