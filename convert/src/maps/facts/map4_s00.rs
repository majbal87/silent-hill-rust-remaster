// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map4_s00, a stub place of Central Silent Hill (its one event names a missing stage): its file's facts.

use super::playback::{B, O};
use super::{AnimTable, Place};

/// Harry's table: statuses 76-79, the entry after its 4 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x3528,
    entries: 4,
    playback: &[B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map4_s00",
    path: "VIN/MAP4_S00.BIN",
    size: 16_384,
    crc32: 0x66AD_1866,
    kind: 3,
    points: (0x364C, 1),
    events: 0x369C,
    event_functions: 1,
    messages: &[
        0x1358, 0x1354, 0x12D4, 0x1298, 0x126C, 0x1234, 0x1200, 0x11D0, 0x1194, 0x115C, 0x1120, 0x10E8, 0x10D8, 0x10C4,
        0x10B0, 0x10A0,
    ],
    // The streets' music, shared with map2_s02 and map4_s06: one limits table.
    music_limits: Some(0x3634),
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[],
    rooms: Some(0x35BC),
    room_bounds: (-240, 240, -120, 240),
    rooms_padding: 0,
    named_rooms: Some((0x3628, 4, 3)),
    anim_tables: &[],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x3578, 2)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
