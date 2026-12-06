// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map2_s04, the police station in the fog: its file's facts.

use super::playback::{B, O};
use super::{AnimTable, Place};

/// Harry's table: statuses 76-91, the entry after its 16 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x4564,
    entries: 16,
    playback: &[B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map2_s04",
    path: "VIN/MAP2_S04.BIN",
    size: 24_320,
    crc32: 0x7AB1_D77E,
    kind: 9,
    points: (0x4760, 31),
    events: 0x495C,
    event_functions: 7,
    messages: &[
        0x161C, 0x1618, 0x1598, 0x155C, 0x1530, 0x14F8, 0x14C4, 0x1494, 0x1458, 0x1420, 0x13E4, 0x13AC, 0x139C, 0x1388,
        0x1374, 0x1354, 0x1338, 0x12E0, 0x127C, 0x1260, 0x121C, 0x11D0, 0x1198, 0x1154, 0x113C, 0x1124, 0x10F0,
    ],
    // The room music shared with map0_s02 and the others of its form: nine tables it picks from by room.
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[0x4708, 0x4710, 0x4718, 0x4720, 0x4728, 0x4730, 0x4738, 0x4740, 0x4748],
    music_room_layers: &[],
    rooms: Some(0x46E8),
    room_bounds: (-200, 200, 0, 120),
    rooms_padding: 2,
    named_rooms: None,
    anim_tables: &[],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x4674, 8)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
