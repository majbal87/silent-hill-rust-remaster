// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map7_s02, Nowhere, its second part: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place, StalkerShapeTables, stalker_shapes};

/// Stalker: entries 1, 13 and 33 name no playback.
const STALKER: AnimTable = AnimTable {
    character: "stalker",
    at: 0x1_C5C4,
    entries: 96,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, N, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, N, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, //
        B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L,
    ],
    speeds: &[],
};

/// Lisa.
const LISA: AnimTable = AnimTable {
    character: "lisa",
    at: 0x1_E190,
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
    at: 0x1_E3D0,
    entries: 4,
    playback: &[B, L, B, O],
    speeds: &[],
};

/// Bloodsucker: entry 1 names no playback.
const BLOODSUCKER: AnimTable = AnimTable {
    character: "bloodsucker",
    at: 0x1_E410,
    entries: 30,
    playback: &[B, N, B, O, B, O, B, O, B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, L],
    speeds: &[],
};

/// Dahlia.
const DAHLIA: AnimTable = AnimTable {
    character: "dahlia",
    at: 0x1_E5F0,
    entries: 52,
    playback: &[
        B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, L, B, O, B, O, B, O, //
        B, O, B, O, B, L, B, O, B, L, B, O, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Ghost child alessa.
const GHOST_CHILD_ALESSA: AnimTable = AnimTable {
    character: "ghost_child_alessa",
    at: 0x1_E930,
    entries: 18,
    playback: &[B, L, B, L, B, L, B, O, B, L, B, O, B, L, B, L, B, L],
    speeds: &[],
};

/// Kaufmann.
const KAUFMANN: AnimTable = AnimTable {
    character: "kaufmann",
    at: 0x1_EA50,
    entries: 46,
    playback: &[
        B, L, B, L, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, //
        B, O, B, L, B, O, B, O, B, L, B, O, B, O,
    ],
    speeds: &[],
};

/// Ghost doctor.
const GHOST_DOCTOR: AnimTable = AnimTable {
    character: "ghost_doctor",
    at: 0x1_ED30,
    entries: 4,
    playback: &[B, L, B, L],
    speeds: &[],
};

/// Harry's table: statuses 76-123, the entry after its 48 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x1_C1B8,
    entries: 48,
    playback: &[
        B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, //
        B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// The stalker's collision shapes, at their places after its anim table.
const STALKER_SHAPES: StalkerShapeTables = stalker_shapes(0x1_C5C4);

pub(super) const PLACE: Place = Place {
    name: "map7_s02",
    path: "VIN/MAP7_S02.BIN",
    size: 143_104,
    crc32: 0x70BF_50CD,
    kind: 10,
    points: (0x1_EE24, 220),
    events: 0x1_FBA8,
    event_functions: 46,
    // Messages 88, 145 share the texts of 86, 135.
    messages: &[
        0x3EB0, 0x3EAC, 0x3E2C, 0x3DF0, 0x3DC4, 0x3D8C, 0x3D58, 0x3D28, 0x3CEC, 0x3CB4, 0x3C78, 0x3C40, 0x3C30, 0x3C1C,
        0x3C08, 0x3BF4, 0x3B20, 0x3AF0, 0x3A34, 0x399C, 0x3980, 0x3954, 0x3928, 0x38A0, 0x3808, 0x37A4, 0x3710, 0x36D0,
        0x365C, 0x35F8, 0x35E0, 0x358C, 0x3580, 0x3568, 0x3530, 0x34F8, 0x34D0, 0x34AC, 0x3478, 0x3438, 0x33FC, 0x33C8,
        0x3398, 0x3380, 0x3370, 0x3364, 0x3354, 0x3300, 0x32DC, 0x328C, 0x324C, 0x3210, 0x31D8, 0x31B0, 0x3174, 0x3130,
        0x30F0, 0x3094, 0x3058, 0x3030, 0x2FF0, 0x2FC8, 0x2FBC, 0x2F94, 0x2F6C, 0x2F14, 0x2F00, 0x2EDC, 0x2E8C, 0x2E50,
        0x2E18, 0x2DD8, 0x2DC4, 0x2D78, 0x2D1C, 0x2CF0, 0x2CDC, 0x2CB0, 0x2C84, 0x2C48, 0x2C0C, 0x2BDC, 0x2BA0, 0x2B64,
        0x2B1C, 0x2AD4, 0x2AC4, 0x2A90, 0x2AC4, 0x2A5C, 0x2A28, 0x2A04, 0x29D8, 0x299C, 0x2964, 0x2934, 0x28F8, 0x28BC,
        0x28AC, 0x28A0, 0x288C, 0x2884, 0x283C, 0x27EC, 0x278C, 0x2778, 0x2728, 0x2704, 0x26D0, 0x26B4, 0x2684, 0x2670,
        0x263C, 0x2620, 0x25D8, 0x2594, 0x2574, 0x2544, 0x2534, 0x2508, 0x24D8, 0x24B8, 0x2494, 0x2484, 0x2474, 0x2448,
        0x241C, 0x23FC, 0x23D0, 0x23A4, 0x2348, 0x2304, 0x22D0, 0x22A0, 0x2274, 0x224C, 0x2238, 0x21E8, 0x21BC, 0x2180,
        0x2154, 0x2130, 0x20F8, 0x20E0, 0x2084, 0x224C, 0x206C, 0x2048, 0x2030, 0x1FF8, 0x1FBC, 0x1F9C, 0x1F50, 0x1F00,
        0x1EDC, 0x1E9C, 0x1E84, 0x1E60, 0x1E14,
    ],
    // Nowhere's music, shared with map7_s00, map7_s01 and map7_s03: five limit tables (by song), the layers by room
    // from its table.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0x1_EDA0, 0x1_EDA8, 0x1_EDFC, 0x1_EE04, 0x1_EE0C],
    music_room_layers: &[(0x1_EDB0, 38)],
    rooms: Some(0x1_ED78),
    room_bounds: (-200, 200, -160, 0),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[STALKER, LISA, BLOODY_LISA, BLOODSUCKER, DAHLIA, GHOST_CHILD_ALESSA, KAUFMANN, GHOST_DOCTOR],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x1_C4C8, 24)),
    stalker_shapes: Some(&STALKER_SHAPES),
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
