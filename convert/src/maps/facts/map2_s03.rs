// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map2_s03, a stub place of the old town (its one event names a missing stage): its file's facts.

use super::playback::{B, O};
use super::{AnimTable, Place};

/// Harry's table: statuses 76-79, the entry after its 4 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x35C4,
    entries: 4,
    playback: &[B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map2_s03",
    path: "VIN/MAP2_S03.BIN",
    size: 18_944,
    crc32: 0x820F_EAAB,
    kind: 0,
    points: (0x374C, 1),
    events: 0x379C,
    event_functions: 1,
    messages: &[
        0x1388, 0x1384, 0x1304, 0x12C8, 0x129C, 0x1264, 0x1230, 0x1200, 0x11C4, 0x118C, 0x1150, 0x1118, 0x1108, 0x10F4,
        0x10E0, 0x10D0,
    ],
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[],
    rooms: Some(0x3638),
    room_bounds: (-320, 240, -240, 400),
    rooms_padding: 0,
    named_rooms: Some((0x3718, 5, 5)),
    anim_tables: &[],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x3614, 2)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
