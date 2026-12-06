// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map7_s01, Nowhere, its first part: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place};

/// Puppet nurse: entry 1 names no playback.
const PUPPET_NURSE: AnimTable = AnimTable {
    character: "puppet_nurse",
    at: 0x1_5D94,
    entries: 46,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, L, B, L, //
        B, L, B, L, B, L, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Puppet doctor: entry 1 names no playback.
const PUPPET_DOCTOR: AnimTable = AnimTable {
    character: "puppet_doctor",
    at: 0x1_6074,
    entries: 46,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, L, B, L, //
        B, L, B, L, B, L, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Ghost child alessa.
const GHOST_CHILD_ALESSA: AnimTable = AnimTable {
    character: "ghost_child_alessa",
    at: 0x1_6700,
    entries: 18,
    playback: &[B, L, B, L, B, L, B, O, B, L, B, O, B, L, B, L, B, L],
    speeds: &[],
};

/// Lisa.
const LISA: AnimTable = AnimTable {
    character: "lisa",
    at: 0x1_6820,
    entries: 36,
    playback: &[
        B, L, B, L, B, L, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, O, B, L,
    ],
    speeds: &[],
};

/// Bloody lisa.
const BLOODY_LISA: AnimTable = AnimTable {
    character: "bloody_lisa",
    at: 0x1_6A60,
    entries: 4,
    playback: &[B, L, B, O],
    speeds: &[],
};

/// Harry's table: statuses 76-119, the entry after its 44 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x1_59D0,
    entries: 44,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, //
        B, O, B, O, B, O, B, O, B, O, B, O,
    ],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map7_s01",
    path: "VIN/MAP7_S01.BIN",
    size: 106_240,
    crc32: 0x1E3D_6F3E,
    kind: 10,
    points: (0x1_6B54, 178),
    events: 0x1_75EC,
    event_functions: 47,
    // Messages 83, 85 share the texts of 81, 81.
    messages: &[
        0x2EA8, 0x2EA4, 0x2E24, 0x2DE8, 0x2DBC, 0x2D84, 0x2D50, 0x2D20, 0x2CE4, 0x2CAC, 0x2C70, 0x2C38, 0x2C28, 0x2C14,
        0x2C00, 0x2BF4, 0x2BCC, 0x2BB8, 0x2B84, 0x2B68, 0x2B20, 0x2ADC, 0x2ABC, 0x2A8C, 0x2A7C, 0x2A50, 0x2A20, 0x2A00,
        0x29DC, 0x29CC, 0x29B8, 0x28DC, 0x28AC, 0x27F0, 0x2758, 0x273C, 0x2710, 0x26E0, 0x2658, 0x25C0, 0x255C, 0x24C8,
        0x2488, 0x2414, 0x23B0, 0x2398, 0x2344, 0x232C, 0x2300, 0x22D4, 0x22A8, 0x226C, 0x2238, 0x2200, 0x21C8, 0x2198,
        0x2160, 0x2124, 0x20E8, 0x20AC, 0x2070, 0x2034, 0x2024, 0x2018, 0x2004, 0x1FBC, 0x1F90, 0x1F58, 0x1F38, 0x1EFC,
        0x1EE4, 0x1E9C, 0x1E48, 0x1DE4, 0x1DD0, 0x1D80, 0x1D5C, 0x1D28, 0x1D08, 0x1CE0, 0x1CC4, 0x1CB4, 0x1C80, 0x1CB4,
        0x1C4C, 0x1CB4, 0x1C18, 0x1BE8, 0x1BB4, 0x1B84, 0x1B5C, 0x1B48, 0x1B24, 0x1B0C, 0x1AD4, 0x1A88, 0x1A3C,
    ],
    // Nowhere's music, shared with map7_s00, map7_s02 and map7_s03: five limit tables (by song), the layers by room
    // from its table.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0x1_6AD0, 0x1_6AD8, 0x1_6B2C, 0x1_6B34, 0x1_6B3C],
    music_room_layers: &[(0x1_6AE0, 38)],
    rooms: Some(0x1_6AA8),
    room_bounds: (-200, 200, -160, 0),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[PUPPET_NURSE, PUPPET_DOCTOR, GHOST_CHILD_ALESSA, LISA, BLOODY_LISA],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x1_5CA0, 22)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
