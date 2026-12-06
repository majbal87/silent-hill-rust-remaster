// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map6_s04, the amusement park, where Cybil fights Harry at the merry-go-round: its file's facts.

use super::playback::{B, L, N, O};
use super::{AnimTable, Place, StalkerShapeTables, stalker_shapes};

/// Harry's animations the fight adds to his table, by entry: 8, from his table's 16th.
const HARRY_FIGHT: AnimTable = AnimTable {
    character: "harry_fight",
    at: 0x2EAC,
    entries: 8,
    playback: &[B, O, B, O, B, O, B, O],
    speeds: &[],
};

/// Larval stalker: entry 1 names no playback.
const LARVAL_STALKER: AnimTable = AnimTable {
    character: "larval_stalker",
    at: 0x1_EC54,
    entries: 38,
    playback: &[
        B, N, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, L, B, L, B, L, B, O, //
        B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Stalker: entries 1, 13 and 33 name no playback.
const STALKER: AnimTable = AnimTable {
    character: "stalker",
    at: 0x1_F5D4,
    entries: 96,
    playback: &[
        B, N, B, O, B, O, B, O, B, O, B, O, B, N, B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, //
        B, N, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, L, B, O, B, L, B, L, //
        B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L,
    ],
    speeds: &[],
};

/// Monster cybil; entry 3 at its own speed.
const MONSTER_CYBIL: AnimTable = AnimTable {
    character: "monster_cybil",
    at: 0x2_11A0,
    entries: 44,
    playback: &[
        B, L, B, L, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, //
        B, O, B, O, B, O, B, O, B, L, B, L,
    ],
    speeds: &[(3, 1)],
};

/// Alessa.
const ALESSA: AnimTable = AnimTable {
    character: "alessa",
    at: 0x2_1460,
    entries: 22,
    playback: &[B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L],
    speeds: &[],
};

/// Dahlia.
const DAHLIA: AnimTable = AnimTable {
    character: "dahlia",
    at: 0x2_15C0,
    entries: 52,
    playback: &[
        B, L, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, L, B, O, B, O, B, O, B, L, B, O, B, O, B, O, //
        B, O, B, O, B, L, B, O, B, L, B, O, B, L, B, O, B, O, B, O,
    ],
    speeds: &[],
};

/// Flauros: entry 1 names no playback.
const FLAUROS: AnimTable = AnimTable {
    character: "flauros",
    at: 0x2_1908,
    entries: 4,
    playback: &[B, N, B, L],
    speeds: &[],
};

/// Parasite: entry 1 names no playback.
const PARASITE: AnimTable = AnimTable {
    character: "parasite",
    at: 0x2_1948,
    entries: 6,
    playback: &[B, N, B, L, B, L],
    speeds: &[],
};

/// Harry's table: statuses 76-151, the entry after its 76 naming no playback; entries 35 (status 111) and 37 (status
/// 113) play at his own speed.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x1_E620,
    entries: 76,
    playback: &[
        B, O, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, L, B, O, B, O, //
        B, O, B, L, B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, //
        B, O, B, O, B, O, B, O, B, O, B, O,
    ],
    speeds: &[(35, 1), (37, 1)],
};

/// The stalker's collision shapes, at their places after its anim table.
const STALKER_SHAPES: StalkerShapeTables = stalker_shapes(0x1_F5D4);

pub(super) const PLACE: Place = Place {
    name: "map6_s04",
    path: "VIN/MAP6_S04.BIN",
    size: 150_016,
    crc32: 0x72B0_2989,
    kind: 8,
    points: (0x2_21F4, 11),
    events: 0x2_23D4,
    event_functions: 11,
    messages: &[
        0x2EA8, 0x2EA4, 0x2E24, 0x2DE8, 0x2DBC, 0x2D84, 0x2D50, 0x2D20, 0x2CE4, 0x2CAC, 0x2C70, 0x2C38, 0x2C28, 0x2C14,
        0x2C00, 0x2BCC, 0x2BC0, 0x2BAC, 0x2B84, 0x2B70, 0x2B40, 0x2B08, 0x2ACC, 0x2AB8, 0x2A98, 0x2A54, 0x2A28, 0x29E8,
        0x29A4, 0x2970, 0x293C, 0x2920, 0x28DC, 0x28B8, 0x2898, 0x2848, 0x2824, 0x27EC, 0x27CC, 0x27BC, 0x27AC, 0x2764,
        0x2744, 0x2724, 0x26C4, 0x26A8, 0x2674, 0x2660, 0x264C, 0x2638, 0x261C, 0x260C, 0x25F0, 0x25C8, 0x25A4, 0x258C,
        0x2568, 0x2534, 0x2520, 0x24E8, 0x24D4, 0x24A8, 0x245C, 0x2440, 0x2400, 0x23C4, 0x2384, 0x2364, 0x2320, 0x22EC,
        0x2280, 0x2258, 0x2244, 0x2208, 0x21E4, 0x21D4,
    ],
    // The park's music, shared with map6_s05: three limit tables (by song).
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0x2_21C0, 0x2_21C8, 0x2_21D0],
    music_room_layers: &[],
    // No room grid: its code tells its rooms by places alone.
    rooms: None,
    room_bounds: (0, 0, 0, 0),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[HARRY_FIGHT, LARVAL_STALKER, STALKER, MONSTER_CYBIL, ALESSA, DAHLIA, FLAUROS, PARASITE],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x1_EAF0, 38)),
    stalker_shapes: Some(&STALKER_SHAPES),
    fire: None,
    smoke: Some(0x2_3EB8),
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
