// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map5_s02, Annie's Bar and the Indian Runner, in the resort area: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place, StalkerShapeTables, stalker_shapes};

/// Stalker: entries 1, 13 and 33 name no playback.
const STALKER: AnimTable = AnimTable {
    character: "stalker",
    at: 0xDCFC,
    entries: 96,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, N, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, N, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, //
        B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L,
    ],
    speeds: &[],
};

/// Kaufmann.
const KAUFMANN: AnimTable = AnimTable {
    character: "kaufmann",
    at: 0xF8C8,
    entries: 46,
    playback: &[
        B, L, B, L, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, //
        B, O, B, L, B, O, B, O, B, L, B, O, B, O,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-113, the entry after its 38 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0xD9C0,
    entries: 38,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, //
        B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// The stalker's collision shapes, at their places after its anim table.
const STALKER_SHAPES: StalkerShapeTables = stalker_shapes(0xDCFC);

pub(super) const PLACE: Place = Place {
    name: "map5_s02",
    path: "VIN/MAP5_S02.BIN",
    size: 70_912,
    crc32: 0xB74F_1E56,
    kind: 9,
    points: (0xFC28, 19),
    events: 0xFE08,
    event_functions: 12,
    messages: &[
        0x1EE8, 0x1EE4, 0x1E64, 0x1E28, 0x1DFC, 0x1DC4, 0x1D90, 0x1D60, 0x1D24, 0x1CEC, 0x1CB0, 0x1C78, 0x1C68, 0x1C54,
        0x1C40, 0x1C30, 0x1C14, 0x1BF8, 0x1BB8, 0x1B7C, 0x1B64, 0x1B48, 0x1B38, 0x1B10, 0x1ADC, 0x1A94, 0x1A54, 0x1A3C,
        0x1A1C, 0x19D0, 0x1998, 0x1984, 0x195C, 0x1934, 0x1914, 0x1904, 0x18B8, 0x18A4, 0x1880, 0x1834, 0x17F8, 0x17A0,
        0x175C, 0x16E8, 0x16C8, 0x1690, 0x166C, 0x1638, 0x1624, 0x1600, 0x15D8,
    ],
    // The room music shared with map0_s02 and the others of its form: nine tables it picks from by room.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0xFBD0, 0xFBD8, 0xFBE0, 0xFBE8, 0xFBF0, 0xFBF8, 0xFC00, 0xFC08, 0xFC10],
    music_room_layers: &[],
    rooms: Some(0xFBB0),
    room_bounds: (-200, 200, 0, 120),
    rooms_padding: 2,
    named_rooms: None,
    anim_tables: &[STALKER, KAUFMANN],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0xDC30, 19)),
    stalker_shapes: Some(&STALKER_SHAPES),
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
