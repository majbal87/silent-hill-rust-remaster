// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map1_s01, the school in the fog, its second floor (the chemistry lab, the music room and the classrooms): its
//! file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place, StalkerShapeTables, stalker_shapes};

/// Larval stalker: entry 1 names no playback.
const LARVAL_STALKER: AnimTable = AnimTable {
    character: "larval_stalker",
    at: 0x1_0E60,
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
    at: 0x1_17E0,
    entries: 96,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, N, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, N, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, //
        B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L,
    ],
    speeds: &[],
};

/// Cat: entry 1 names no playback.
const CAT: AnimTable = AnimTable {
    character: "cat",
    at: 0x1_33AC,
    entries: 10,
    playback: &[B, N, B, O, B, L, B, L, B, L],
    speeds: &[],
};

/// Harry's table: statuses 76-109, the entry after its 34 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x1_0B78,
    entries: 34,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, O,
    ],
    speeds: &[],
};

/// The stalker's collision shapes, at their places after its anim table.
const STALKER_SHAPES: StalkerShapeTables = stalker_shapes(0x1_17E0);

pub(super) const PLACE: Place = Place {
    name: "map1_s01",
    path: "VIN/MAP1_S01.BIN",
    size: 89_344,
    crc32: 0xAC88_8A9E,
    kind: 1,
    points: (0x1_34F0, 101),
    events: 0x1_3AA4,
    event_functions: 14,
    // Message 43 shares the text of 36.
    messages: &[
        0x2010, 0x200C, 0x1F8C, 0x1F50, 0x1F24, 0x1EEC, 0x1EB8, 0x1E88, 0x1E4C, 0x1E14, 0x1DD8, 0x1DA0, 0x1D90, 0x1D7C,
        0x1D68, 0x1D48, 0x1D10, 0x1CD8, 0x1CA4, 0x1C8C, 0x1C54, 0x1C34, 0x1C30, 0x1B4C, 0x1A9C, 0x19D0, 0x1994, 0x1960,
        0x1940, 0x1928, 0x18EC, 0x18D0, 0x18B8, 0x189C, 0x186C, 0x1848, 0x181C, 0x1804, 0x17DC, 0x177C, 0x1728, 0x16E8,
        0x16C4, 0x181C, 0x16AC, 0x1690, 0x1660, 0x1628,
    ],
    // The school's music: one limits table, the layers by room from its table.
    music_limits: Some(0x1_3484),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[(0x1_348C, 42)],
    rooms: Some(0x1_344C),
    room_bounds: (-160, 160, -80, 200),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[LARVAL_STALKER, STALKER, CAT],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x1_0DA8, 17)),
    stalker_shapes: Some(&STALKER_SHAPES),
    fire: None,
    smoke: Some(0x1_58D8),
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
