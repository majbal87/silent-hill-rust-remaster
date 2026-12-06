// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map3_s05, Alchemilla Hospital, the vines over the grate: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place};

/// Creeper: entry 1 names no playback.
const CREEPER: AnimTable = AnimTable {
    character: "creeper",
    at: 0xFDB0,
    entries: 36,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, B, L, //
        B, O, B, O,
    ],
    speeds: &[],
};

/// Puppet nurse: entry 1 names no playback.
const PUPPET_NURSE: AnimTable = AnimTable {
    character: "puppet_nurse",
    at: 0x1_0248,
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
    at: 0x1_0528,
    entries: 46,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, L, B, L, //
        B, L, B, L, B, L, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-113, the entry after its 38 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0xFA68,
    entries: 38,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, L, B, O, //
        B, O, B, O, B, O,
    ],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map3_s05",
    path: "VIN/MAP3_S05.BIN",
    size: 81_920,
    crc32: 0x8F1D_B964,
    kind: 14,
    points: (0x1_0C84, 100),
    events: 0x1_1218,
    event_functions: 17,
    messages: &[
        0x1DB0, 0x1DAC, 0x1D2C, 0x1CF0, 0x1CC4, 0x1C8C, 0x1C58, 0x1C28, 0x1BEC, 0x1BB4, 0x1B78, 0x1B40, 0x1B30, 0x1B1C,
        0x1B08, 0x1AD4, 0x1AC4, 0x1AB4, 0x1A98, 0x1A68, 0x1A58, 0x1A18, 0x19EC, 0x19AC, 0x1964, 0x1924, 0x18FC, 0x18CC,
        0x18A0, 0x1884, 0x1848, 0x1818, 0x17E4, 0x1798, 0x1780, 0x175C, 0x170C, 0x16E8, 0x16A8, 0x1690,
    ],
    // The hospital's music, shared with map3_s02 to map3_s04 and map4_s04: its limits table, the second table room 3
    // copies from its own bytes (track 31), the layers by room from its table.
    music_limits: Some(0x1_0BF4),
    music_flags: None,
    music_limit_tables: &[0x15A4],
    music_room_layers: &[(0x1_0BFC, 60)],
    rooms: Some(0x1_0BB4),
    room_bounds: (-160, 160, -160, 160),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[CREEPER, PUPPET_NURSE, PUPPET_DOCTOR],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0xFCD8, 19)),
    stalker_shapes: None,
    fire: Some(0x1_3C08),
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
