// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map6_s00, the resort town's streets, where reality becomes the nightmare: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, GroanerFacts, Place, ScreamerTables, air_screamer};

/// Groaner: entry 1 names no playback.
const GROANER: AnimTable = AnimTable {
    character: "groaner",
    at: 0x2_420C,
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
    at: 0x2_5CD4,
    entries: 44,
    playback: &[
        B, N, B, L, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, L, B, O, B, L, B, L, B, L, B, L, //
        B, L, B, O, B, O, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-117, the entry after its 42 naming no playback; entries 19 (status 95) and 23 (status
/// 99) play at his own speed.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x2_3D54,
    entries: 42,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, L, B, O, B, O, B, O, B, O, //
        B, O, B, O, B, O, B, O, B, O,
    ],
    speeds: &[(19, 1), (23, 1)],
};

/// The Air Screamer's tables (its anim table's place), point lists and model scales.
const SCREAMER: ScreamerTables = ScreamerTables {
    at: 0x1384,
    point_lists: [0x12DC, 0x12EC, 0x1304, 0x131C, 0x1334],
    large_scale: 0x2_41EC,
    small_scale: 0x2_41FC,
    forward_moves: Some(0x2_41BC),
};

/// The Groaner's tables after its sight table; this copy of its code asks nothing of its own.
const GROANER_FACTS: GroanerFacts = GroanerFacts { sight: 0x2_4534, notice: 4096, pace_cuts: None };

pub(super) const PLACE: Place = Place {
    name: "map6_s00",
    path: "VIN/MAP6_S00.BIN",
    size: 175_104,
    crc32: 0x0347_AB8C,
    kind: 6,
    points: (0x2_67F8, 25),
    events: 0x2_69A0,
    event_functions: 4,
    // Messages 17, 18 share the texts of 16, 16.
    messages: &[
        0x3524, 0x3520, 0x34A0, 0x3464, 0x3438, 0x3400, 0x33CC, 0x339C, 0x3360, 0x3328, 0x32EC, 0x32B4, 0x32A4, 0x3290,
        0x327C, 0x3260, 0x3250, 0x3250, 0x3250, 0x320C, 0x31C8, 0x3188, 0x3134, 0x30F4, 0x30D4, 0x3090, 0x306C,
    ],
    // The lighthouse's music, shared with map6_s02: one limits table, two tables of layers by room (the second by the
    // story).
    music_limits: Some(0x2_6784),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[(0x2_6790, 22), (0x2_67BC, 22)],
    rooms: Some(0x2_6744),
    room_bounds: (-200, 80, -80, 280),
    rooms_padding: 1,
    named_rooms: None,
    anim_tables: &[air_screamer(SCREAMER.at), GROANER, ROMPER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x2_4004, 21)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: Some(&SCREAMER),
    groaner: Some(&GROANER_FACTS),
};
