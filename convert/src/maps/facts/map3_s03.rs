// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map3_s03, Alchemilla Hospital, the door with four indentations and the video tape: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place};

/// Puppet nurse: entry 1 names no playback.
const PUPPET_NURSE: AnimTable = AnimTable {
    character: "puppet_nurse",
    at: 0xBBD8,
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
    at: 0xBEB8,
    entries: 46,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, L, B, L, //
        B, L, B, L, B, L, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Bloodsucker: entry 1 names no playback.
const BLOODSUCKER: AnimTable = AnimTable {
    character: "bloodsucker",
    at: 0xC544,
    entries: 30,
    playback: &[B, N, B, O, B, O, B, O, B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, L],
    speeds: &[],
};

/// Harry's table: statuses 76-107, the entry after its 32 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0xB910,
    entries: 32,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map3_s03",
    path: "VIN/MAP3_S03.BIN",
    size: 61_440,
    crc32: 0x6307_4099,
    kind: 14,
    points: (0xC7F4, 131),
    events: 0xCF68,
    event_functions: 21,
    messages: &[
        0x1CA4, 0x1CA0, 0x1C20, 0x1BE4, 0x1BB8, 0x1B80, 0x1B4C, 0x1B1C, 0x1AE0, 0x1AA8, 0x1A6C, 0x1A34, 0x1A24, 0x1A10,
        0x19FC, 0x19C0, 0x1988, 0x194C, 0x1928, 0x190C, 0x18E8, 0x18C8, 0x18A8, 0x1884, 0x1860, 0x1828, 0x17F8, 0x17EC,
        0x17D8, 0x17A4, 0x1774, 0x1750, 0x1730, 0x1704, 0x16CC, 0x169C, 0x1674, 0x1648, 0x1630, 0x1620, 0x15EC, 0x15AC,
        0x1578, 0x1534, 0x152C, 0x1508, 0x14E0, 0x14B0, 0x1490, 0x1464, 0x1444, 0x140C, 0x1408, 0x13EC, 0x13CC, 0x139C,
        0x1384, 0x1358, 0x1340, 0x131C, 0x12CC, 0x12A8, 0x1268,
    ],
    // The hospital's music, shared with map3_s02, map3_s04, map3_s05 and map4_s04: its limits table, the second table
    // room 3 copies from its own bytes (track 31), the layers by room from its table.
    music_limits: Some(0xC764),
    music_flags: None,
    music_limit_tables: &[0x117C],
    music_room_layers: &[(0xC76C, 60)],
    rooms: Some(0xC724),
    room_bounds: (-160, 160, -160, 160),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[PUPPET_NURSE, PUPPET_DOCTOR, BLOODSUCKER],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0xBB20, 16)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
