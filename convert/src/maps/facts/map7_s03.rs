// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map7_s03, Nowhere's last room, the last fight and the endings: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place};

/// Cybil.
const CYBIL: AnimTable = AnimTable {
    character: "cybil",
    at: 0x2_0C68,
    entries: 64,
    playback: &[
        B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, //
        B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L,
    ],
    speeds: &[],
};

/// Dahlia.
const DAHLIA: AnimTable = AnimTable {
    character: "dahlia",
    at: 0x2_1068,
    entries: 52,
    playback: &[
        B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, L, B, O, B, O, B, O, //
        B, O, B, O, B, L, B, O, B, L, B, O, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Alessa.
const ALESSA: AnimTable = AnimTable {
    character: "alessa",
    at: 0x2_13A8,
    entries: 22,
    playback: &[B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L],
    speeds: &[],
};

/// Bloody incubator.
const BLOODY_INCUBATOR: AnimTable = AnimTable {
    character: "bloody_incubator",
    at: 0x2_1508,
    entries: 24,
    playback: &[B, L, B, O, B, O, B, O, B, O, B, L, B, O, B, L, B, O, B, O, B, L, B, O],
    speeds: &[],
};

/// Incubator cutscene.
const INCUBATOR_CUTSCENE: AnimTable = AnimTable {
    character: "incubator_cutscene",
    at: 0x2_1688,
    entries: 8,
    playback: &[B, L, B, O, B, O, B, L],
    speeds: &[],
};

/// Kaufmann.
const KAUFMANN: AnimTable = AnimTable {
    character: "kaufmann",
    at: 0x2_1708,
    entries: 46,
    playback: &[
        B, L, B, L, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, //
        B, O, B, L, B, O, B, O, B, L, B, O, B, O,
    ],
    speeds: &[],
};

/// Bloody lisa.
const BLOODY_LISA: AnimTable = AnimTable {
    character: "bloody_lisa",
    at: 0x2_19E8,
    entries: 4,
    playback: &[B, L, B, O],
    speeds: &[],
};

/// Little incubus: entry 1 names no playback.
const LITTLE_INCUBUS: AnimTable = AnimTable {
    character: "little_incubus",
    at: 0x2_1A30,
    entries: 6,
    playback: &[B, N, B, O, B, L],
    speeds: &[],
};

/// Incubus: entry 1 names no playback.
const INCUBUS: AnimTable = AnimTable {
    character: "incubus",
    at: 0x2_3290,
    entries: 12,
    playback: &[B, N, B, O, B, O, B, L, B, L, B, L],
    speeds: &[],
};

/// Incubator: entry 1 names no playback.
const INCUBATOR: AnimTable = AnimTable {
    character: "incubator",
    at: 0x2_38D8,
    entries: 12,
    playback: &[B, N, B, O, B, O, B, L, B, L, B, L],
    speeds: &[],
};

/// Harry's table: statuses 76-125, the entry after its 50 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x2_0828,
    entries: 50,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, L, B, L, B, L, //
        B, O, B, O, B, O, B, L, B, O, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map7_s03",
    path: "VIN/MAP7_S03.BIN",
    size: 178_688,
    crc32: 0xFE18_6BF5,
    kind: 10,
    points: (0x2_3A44, 1),
    events: 0x2_3C04,
    event_functions: 9,
    // Messages 91, 96 share the texts of 23, 95.
    messages: &[
        0x2B00, 0x2AFC, 0x2A7C, 0x2A40, 0x2A14, 0x29DC, 0x29A8, 0x2978, 0x293C, 0x2904, 0x28C8, 0x2890, 0x2880, 0x286C,
        0x2858, 0x2800, 0x27C0, 0x2774, 0x2728, 0x26F0, 0x26AC, 0x2694, 0x2668, 0x2658, 0x2644, 0x2600, 0x25C0, 0x2598,
        0x254C, 0x2524, 0x24EC, 0x24D0, 0x249C, 0x248C, 0x2464, 0x2438, 0x23F8, 0x23D0, 0x239C, 0x2338, 0x2300, 0x22D0,
        0x22A8, 0x2288, 0x2244, 0x2220, 0x21F8, 0x21BC, 0x2180, 0x2144, 0x2134, 0x2114, 0x20DC, 0x20C8, 0x20A8, 0x208C,
        0x2058, 0x2018, 0x1FD0, 0x1FA8, 0x1F68, 0x1F2C, 0x1EE4, 0x1EB0, 0x1E98, 0x1E5C, 0x1E44, 0x1E34, 0x1E28, 0x1E10,
        0x1E00, 0x1DC4, 0x1DB4, 0x1DA4, 0x1D78, 0x1D50, 0x1D3C, 0x1D00, 0x1CE4, 0x1CA4, 0x1C94, 0x1C84, 0x1C78, 0x1C68,
        0x1C4C, 0x1C34, 0x1C1C, 0x1C08, 0x1BE0, 0x1BA8, 0x1B8C, 0x2658, 0x1B7C, 0x1B64, 0x1B54, 0x1B44, 0x1B44, 0x1B34,
        0x1B20, 0x1B0C,
    ],
    // Nowhere's music, shared with map7_s00 to map7_s02: five limit tables (by song), the layers by room from its
    // table.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0x2_39C0, 0x2_39C8, 0x2_3A1C, 0x2_3A24, 0x2_3A2C],
    music_room_layers: &[(0x2_39D0, 38)],
    rooms: Some(0x2_3998),
    room_bounds: (-200, 200, -160, 0),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[
        CYBIL,
        DAHLIA,
        ALESSA,
        BLOODY_INCUBATOR,
        INCUBATOR_CUTSCENE,
        KAUFMANN,
        BLOODY_LISA,
        LITTLE_INCUBUS,
        INCUBUS,
        INCUBATOR,
    ],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x2_0B58, 25)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
