// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map2_s00, Old Silent Hill's streets: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, GroanerFacts, Place, ScreamerTables, air_screamer};

/// The Groaner: entry 1 names no playback.
const GROANER: AnimTable = AnimTable {
    character: "groaner",
    at: 0x2_559C,
    entries: 48,
    playback: &[
        B, N, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, L, B, O, //
        B, L, B, L, B, L, B, L, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-113, the entry after its 38 naming no playback; entries 19 and 23 (statuses 95 and 99)
/// play at his own speed.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x2_5134,
    entries: 38,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, L, B, O, B, O, B, O, B, O, //
        B, O, B, O, B, O,
    ],
    speeds: &[(19, 1), (23, 1)],
};

/// The Air Screamer's tables (its anim table's place), point lists and model scales.
const SCREAMER: ScreamerTables = ScreamerTables {
    at: 0x1390,
    point_lists: [0x12E8, 0x12F8, 0x1310, 0x1328, 0x1340],
    large_scale: 0x2_557C,
    small_scale: 0x2_558C,
    forward_moves: Some(0x2_554C),
};

/// The Groaner's tables after its sight table and what this copy of its code asks for of its own: it notices Harry at 0.6
/// (the others 1.0), and below hard its pace is cut to 0.8, or 0.9 once the story flag that eases it is set.
const GROANER_FACTS: GroanerFacts = GroanerFacts { sight: 0x2_58C4, notice: 2457, pace_cuts: Some([3276, 3686]) };

pub(super) const PLACE: Place = Place {
    name: "map2_s00",
    path: "VIN/MAP2_S00.BIN",
    size: 181_248,
    crc32: 0xB1AD_0CC0,
    kind: 0,
    points: (0x2_7174, 171),
    events: 0x2_7B2C,
    event_functions: 30,
    // Messages 48, 66 and 75 share the texts of 42, 61 and 72.
    messages: &[
        0x3BE0, 0x3BDC, 0x3B5C, 0x3B20, 0x3AF4, 0x3ABC, 0x3A88, 0x3A58, 0x3A1C, 0x39E4, 0x39A8, 0x3970, 0x3960, 0x394C,
        0x3938, 0x3904, 0x38E4, 0x38B4, 0x38A0, 0x3870, 0x3840, 0x380C, 0x37A8, 0x3784, 0x376C, 0x371C, 0x36F8, 0x36B4,
        0x367C, 0x3640, 0x3604, 0x35E0, 0x35B8, 0x358C, 0x3560, 0x354C, 0x3530, 0x3518, 0x3500, 0x34D8, 0x34B4, 0x3480,
        0x345C, 0x3428, 0x33E0, 0x339C, 0x3374, 0x3348, 0x345C, 0x3314, 0x32F4, 0x32BC, 0x3280, 0x3264, 0x3224, 0x3220,
        0x3204, 0x31E8, 0x31D0, 0x31BC, 0x3178, 0x3160, 0x313C, 0x311C, 0x30D4, 0x30BC, 0x3160, 0x309C, 0x306C, 0x3058,
        0x3040, 0x301C, 0x2FEC, 0x2FB8, 0x2F94, 0x2FEC, 0x2F60, 0x2F48, 0x2F08,
    ],
    // The town's music: one limits table, its layers by the place's own code.
    music_limits: Some(0x2_715C),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[],
    rooms: Some(0x2_7060),
    room_bounds: (-320, 240, -240, 400),
    rooms_padding: 0,
    named_rooms: Some((0x2_7140, 5, 5)),
    anim_tables: &[air_screamer(SCREAMER.at), GROANER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x2_53A4, 19)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: Some((0x2_8734, 3, 0x2_8730)),
    air_screamer: Some(&SCREAMER),
    groaner: Some(&GROANER_FACTS),
};
