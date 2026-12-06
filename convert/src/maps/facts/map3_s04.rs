// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map3_s04, Alchemilla Hospital's first floor, where Harry meets Lisa: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place};

/// Puppet nurse: entry 1 names no playback.
const PUPPET_NURSE: AnimTable = AnimTable {
    character: "puppet_nurse",
    at: 0xB180,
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
    at: 0xB460,
    entries: 46,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, L, B, L, //
        B, L, B, L, B, L, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Lisa.
const LISA: AnimTable = AnimTable {
    character: "lisa",
    at: 0xBAEC,
    entries: 36,
    playback: &[
        B, L, B, L, B, L, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, O, B, L,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-109, the entry after its 34 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0xAE90,
    entries: 34,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, L, B, O, //
        B, O,
    ],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map3_s04",
    path: "VIN/MAP3_S04.BIN",
    size: 55_552,
    crc32: 0x8CEC_EDBC,
    kind: 14,
    points: (0xBE04, 57),
    events: 0xC1A8,
    event_functions: 7,
    messages: &[
        0x1C64, 0x1C60, 0x1BE0, 0x1BA4, 0x1B78, 0x1B40, 0x1B0C, 0x1ADC, 0x1AA0, 0x1A68, 0x1A2C, 0x19F4, 0x19E4, 0x19D0,
        0x19BC, 0x198C, 0x1974, 0x193C, 0x1920, 0x18D0, 0x18A4, 0x1870, 0x1854, 0x1818, 0x17F4, 0x17B4, 0x1784, 0x1738,
        0x1704, 0x16C0, 0x16B0, 0x168C, 0x1640, 0x1628, 0x160C, 0x15B8, 0x157C, 0x1544, 0x14F0, 0x14C8, 0x149C, 0x1480,
        0x1470, 0x144C, 0x1420, 0x13F4, 0x13E4, 0x13A8, 0x1378, 0x134C, 0x1334, 0x1314, 0x12FC, 0x12D0, 0x12A0,
    ],
    // The hospital's music, shared with map3_s02, map3_s03, map3_s05 and map4_s04: its limits table, the second table
    // room 3 copies from its own bytes (track 31), the layers by room from its table.
    music_limits: Some(0xBD74),
    music_flags: None,
    music_limit_tables: &[0x11B4],
    music_room_layers: &[(0xBD7C, 60)],
    rooms: Some(0xBD34),
    room_bounds: (-160, 160, -160, 160),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[PUPPET_NURSE, PUPPET_DOCTOR, LISA],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0xB0C0, 17)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
