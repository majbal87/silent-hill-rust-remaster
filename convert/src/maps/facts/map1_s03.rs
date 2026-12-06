// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map1_s03, the school in the other world, its second floor and the roof: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place, StalkerShapeTables, stalker_shapes};

/// Stalker: entries 1, 13 and 33 name no playback.
const STALKER: AnimTable = AnimTable {
    character: "stalker",
    at: 0x1_5E34,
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
    at: 0x1_7A00,
    entries: 36,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, B, L, //
        B, O, B, O,
    ],
    speeds: &[],
};

/// Locker dead body: entry 1 names no playback.
const LOCKER_DEAD_BODY: AnimTable = AnimTable {
    character: "locker_dead_body",
    at: 0x1_7E98,
    entries: 8,
    playback: &[B, N, B, O, B, L, B, L],
    speeds: &[],
};

/// Harry's table: statuses 76-125, the entry after its 50 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x1_5A00,
    entries: 50,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, //
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// The stalker's collision shapes, at their places after its anim table.
const STALKER_SHAPES: StalkerShapeTables = stalker_shapes(0x1_5E34);

pub(super) const PLACE: Place = Place {
    name: "map1_s03",
    path: "VIN/MAP1_S03.BIN",
    size: 118_528,
    crc32: 0xEB0A_6A5A,
    kind: 2,
    points: (0x1_7FBC, 94),
    events: 0x1_8528,
    event_functions: 17,
    messages: &[
        0x24BC, 0x24B8, 0x2438, 0x23FC, 0x23D0, 0x2398, 0x2364, 0x2334, 0x22F8, 0x22C0, 0x2284, 0x224C, 0x223C, 0x2228,
        0x2214, 0x2200, 0x21CC, 0x2198, 0x214C, 0x20F8, 0x20B0, 0x2064, 0x1FF4, 0x1F90, 0x1F2C, 0x1ED0, 0x1E90, 0x1E20,
        0x1DD8, 0x1DB0, 0x1D64, 0x1D30, 0x1CF8, 0x1CD4, 0x1CA4, 0x1C8C, 0x1C64, 0x1C34, 0x1C0C, 0x1BF4, 0x1BB4, 0x1B64,
        0x1B40, 0x1B28, 0x1AE8, 0x1AC8, 0x1AB4, 0x1A98,
    ],
    // The other school's music, shared with map1_s02: one limits table, the layers by room from its table.
    music_limits: Some(0x1_7F50),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[(0x1_7F58, 42)],
    rooms: Some(0x1_7F18),
    room_bounds: (-160, 160, -80, 200),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[STALKER, CREEPER, LOCKER_DEAD_BODY],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x1_5D30, 25)),
    stalker_shapes: Some(&STALKER_SHAPES),
    fire: None,
    smoke: None,
    water_drops: Some(0x1_A448),
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
