// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map4_s04, Alchemilla Hospital in the other world, where Lisa is: its file's facts.

use super::playback::{B, L, O};
use super::{AnimTable, Place};

/// Lisa.
const LISA: AnimTable = AnimTable {
    character: "lisa",
    at: 0x9B5C,
    entries: 36,
    playback: &[
        B, L, B, L, B, L, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, O, B, L,
    ],
    speeds: &[],
};

/// Harry's table: statuses 76-87, the entry after its 12 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x9A18,
    entries: 12,
    playback: &[B, O, B, O, B, L, B, O, B, L, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map4_s04",
    path: "VIN/MAP4_S04.BIN",
    size: 55_808,
    crc32: 0x8C08_36AE,
    kind: 14,
    points: (0x9E74, 17),
    events: 0xA09C,
    event_functions: 5,
    messages: &[
        0x25FC, 0x25F8, 0x2578, 0x253C, 0x2510, 0x24D8, 0x24A4, 0x2474, 0x2438, 0x2400, 0x23C4, 0x238C, 0x237C, 0x2368,
        0x2354, 0x2338, 0x2324, 0x2310, 0x22EC, 0x22C4, 0x22B0, 0x2274, 0x2260, 0x222C, 0x2204, 0x21B8, 0x2184, 0x2158,
        0x2104, 0x209C, 0x2050, 0x2010, 0x1FD8, 0x1FB8, 0x1F7C, 0x1F3C, 0x1EF8, 0x1EB0, 0x1E48, 0x1DEC, 0x1D94, 0x1D48,
        0x1CEC, 0x1CD4, 0x1C88, 0x1C28, 0x1C00, 0x1BC4, 0x1BB0, 0x1B90, 0x1B44, 0x1B10, 0x1AE8, 0x1AA8, 0x1A74, 0x1A54,
        0x1A1C, 0x1A04, 0x19D8, 0x19A4, 0x1994, 0x194C, 0x1920, 0x18BC, 0x1874, 0x1860, 0x1824, 0x17D0, 0x178C, 0x1750,
        0x1734, 0x16E8, 0x16C4, 0x167C, 0x1624, 0x15D0, 0x1598, 0x1560, 0x1520, 0x1508, 0x14F0, 0x14D8,
    ],
    // The hospital's music, shared with map3_s02 to map3_s05: its limits table, the second table room 3 copies from
    // its own bytes (track 31), the layers by room from its table.
    music_limits: Some(0x9DE4),
    music_flags: None,
    music_limit_tables: &[0x13EC],
    music_room_layers: &[(0x9DEC, 60)],
    rooms: Some(0x9DA4),
    room_bounds: (-160, 160, -160, 160),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[LISA],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x9AE8, 6)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
