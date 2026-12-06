// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map7_s00, the hospital's last visit, Lisa and the elevator down: its file's facts.

use super::playback::{B, L, O};
use super::{AnimTable, Place};

/// Lisa.
const LISA: AnimTable = AnimTable {
    character: "lisa",
    at: 0x9730,
    entries: 36,
    playback: &[
        B, L, B, L, B, L, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, O, B, L,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-91, the entry after its 16 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x959C,
    entries: 16,
    playback: &[B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map7_s00",
    path: "VIN/MAP7_S00.BIN",
    size: 44_800,
    crc32: 0x6197_95BB,
    kind: 10,
    points: (0x9A24, 11),
    events: 0x9B80,
    event_functions: 5,
    messages: &[
        0x1F84, 0x1F80, 0x1F00, 0x1EC4, 0x1E98, 0x1E60, 0x1E2C, 0x1DFC, 0x1DC0, 0x1D88, 0x1D4C, 0x1D14, 0x1D04, 0x1CF0,
        0x1CDC, 0x1CCC, 0x1CBC, 0x1C80, 0x1C64, 0x1C20, 0x1BF0, 0x1BD4, 0x1BA0, 0x1B6C, 0x1B2C, 0x1AF4, 0x1AAC, 0x1A84,
        0x1A28, 0x1A0C, 0x19EC, 0x19B8, 0x1990, 0x1950, 0x1904, 0x18F4, 0x18CC, 0x188C, 0x1878, 0x1854, 0x1838, 0x17F0,
        0x17CC, 0x17A4, 0x176C, 0x171C, 0x170C, 0x16F4, 0x16DC,
    ],
    // Nowhere's music, shared with map7_s01 to map7_s03: five limit tables (by song), the layers by room from its
    // table.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0x99A0, 0x99A8, 0x99FC, 0x9A04, 0x9A0C],
    music_room_layers: &[(0x99B0, 38)],
    rooms: Some(0x9978),
    room_bounds: (-200, 200, -160, 0),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[LISA],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x96AC, 8)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
