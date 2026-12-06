// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! map1_s04, a stub place of the school (its events name a missing stage): its file's facts.

use super::playback::{B, O};
use super::{AnimTable, Place};

/// Harry's table: statuses 76-79, the entry after its 4 naming no playback.
const HARRY: AnimTable = AnimTable {
    character: "harry",
    at: 0x3938,
    entries: 4,
    playback: &[B, O, B, O],
    speeds: &[],
};

pub(super) const PLACE: Place = Place {
    name: "map1_s04",
    path: "VIN/MAP1_S04.BIN",
    size: 19_200,
    crc32: 0x38DC_4D4E,
    kind: 2,
    points: (0x3A48, 1),
    events: 0x3A9C,
    event_functions: 2,
    messages: &[
        0x13E0, 0x13DC, 0x135C, 0x1320, 0x12F4, 0x12BC, 0x1288, 0x1258, 0x121C, 0x11E4, 0x11A8, 0x1170, 0x1160, 0x114C,
        0x1138, 0x1128,
    ],
    music_limits: None,
    music_flags: None,
    music_limit_tables: &[],
    music_room_layers: &[],
    rooms: Some(0x39A4),
    room_bounds: (-160, 160, -80, 200),
    rooms_padding: 0,
    named_rooms: None,
    anim_tables: &[],
    harry_anims: Some(HARRY),
    harry_special_anims: Some((0x3988, 1)),
    stalker_shapes: None,
    fire: None,
    smoke: None,
    water_drops: None,
    spawn_sets: None,
    air_screamer: None,
    groaner: None,
};
