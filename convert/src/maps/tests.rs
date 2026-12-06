// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The reader's checks, and each converted place's values from the player's disc.

use super::*;
use crate::disc::test_disc;

#[test]
fn map0_s00_events() {
    let m = maps(&test_disc()).unwrap();
    let map = m.map("map0_s00").unwrap();
    assert_eq!(map.events.len(), 71);
    assert_eq!(map.points.len(), 71);
    assert_eq!(map.event_functions, 17);
    // The first event: every frame, sets flag 1, an event function (play state 10), function 2.
    let first = &map.events[0];
    assert_eq!((first.trigger, first.done_flag, first.play_state, first.parameter), (0, 1, 10, 2));
    // Entry 33: the map change once flag 26 is set: play state 5 (a map's load), parameter 4, to map 1.
    let change = &map.events[33];
    assert_eq!((change.needed_flag, change.trigger, change.start), (26, 0, 0));
    assert_eq!((change.play_state, change.parameter, change.map), (5, 4, 1));
    // Entry 15: facing in a turned box on the button at point 18, play state 6, sound pair 4.
    let door = &map.events[15];
    assert_eq!((door.trigger, door.start, door.point, door.play_state, door.parameter), (3, 2, 18, 6, 19));
    assert_eq!(door.sound_pair, 4);
    assert_eq!(map.events[70].done_flag, 868);
    // Every event function's number is one of the map's functions.
    assert!(map.events.iter().filter(|e| e.play_state == 10).all(|e| (e.parameter as i32) < map.event_functions));
}

#[test]
fn map0_s00_points_messages_music_rooms() {
    let m = maps(&test_disc()).unwrap();
    let map = m.map("map0_s00").unwrap();
    let p = &map.points[0];
    assert_eq!((p.x, p.z, p.paper_map, p.room_music, p.loading_screen), (-25395, 657408, 1, 0, 1));
    assert_eq!((p.parameter_0, p.parameter_1), (128, 0));
    assert_eq!(map.messages.len(), 39);
    assert_eq!(map.messages[0].text, b"Yes");
    assert_eq!(map.messages[1].text, b"No");
    assert_eq!(map.messages[38].text, b"\tWhere's_Cheryl? ~N\n\tHope_she's_safe. ~E ");
    assert_eq!(map.music.limits, [128; 8]);
    let flags: Vec<i16> = map.music.layer_flags.iter().map(|f| f.flag).collect();
    assert_eq!(flags, [0, 3, 20, 22, 23, 21, 24]);
    assert_eq!((map.rooms.rows, map.rooms.cells.len()), (16, 224));
    assert_eq!(map.rooms.room(0, 1), 0x1B);
    assert_eq!(map.rooms.room(13, 15), 0);
    assert_eq!((map.named_rooms.rows, map.named_rooms.cells.len()), (5, 25));
    let named = [0, 5, 6, 7, 8, 1, 9, 10, 11, 12, 2, 13, 0, 14, 15, 3, 0, 16, 17, 18, 4, 0, 19, 20, 21];
    assert_eq!(map.named_rooms.cells, named);
    assert_eq!((map.named_rooms.room(1, 0), map.named_rooms.room(4, 4), map.named_rooms.room(5, 0)), (1, 21, 0));
    assert_eq!(map.kind, 0);
}

#[test]
fn map0_s00_song_ambience() {
    let m = maps(&test_disc()).unwrap();
    let map = m.map("map0_s00").unwrap();
    assert_eq!((map.song, map.ambience), (3, 2));
    // The record's other fields are as before: the 71 events and the music layers.
    assert_eq!(map.events.len(), 71);
    assert_eq!(map.music.limits, [128; 8]);
    let flags: Vec<i16> = map.music.layer_flags.iter().map(|f| f.flag).collect();
    assert_eq!(flags, [0, 3, 20, 22, 23, 21, 24]);
}

#[test]
fn map0_s00_light_kind_weather() {
    let m = maps(&test_disc()).unwrap();
    let map = m.map("map0_s00").unwrap();
    // The file's bytes 0x18-0x1B are 03 02 01 02: the song, the ambience, then the light kind 1 and the weather 2.
    assert_eq!((map.light_kind, map.weather), (1, 2));
    // The record's other fields are as before: the events, song, ambience, spawns, anim tables, stalker shapes,
    // Harry's map and special anims, the effect and pool slots.
    assert_eq!(map.events.len(), 71);
    assert_eq!((map.song, map.ambience), (3, 2));
    assert_eq!(map.spawns.len(), 32);
    assert_eq!((map.anim_tables.len(), map.anim_tables[0].len(), map.anim_tables[1].len()), (2, 8, 96));
    let sh = map.stalker_shapes.as_ref().unwrap();
    assert_eq!((sh.from_50.len(), sh.from_477.len(), sh.from_477[29].top), (42, 30, -4300));
    assert_eq!((map.harry_anims.len(), map.harry_special_anims.len()), (34, 17));
    assert_eq!((map.effect_slots, map.pool_slots), (200, 150));
}

#[test]
fn map0_s00_camera_roads() {
    let m = maps(&test_disc()).unwrap();
    let r = &m.map("map0_s00").unwrap().camera_roads;
    assert_eq!(r.len(), 98);
    let area = |min_x, max_x, min_z, max_z| game::records::maps::RoadArea { min_x, max_x, min_z, max_z };
    let first = CameraRoad {
        switch_area: area(-3840, 3200, 1736, 2096),
        area: area(-3840, 3200, 1792, 2048),
        flags: 144,
        size: 2,
        kind: 0,
        height_mode: 0,
        max_y: 96,
        min_y: -96,
        look_height: 8,
        lens_flare: 0,
        mode: 0,
        angle_x: 0,
        angle_y: 0,
    };
    assert_eq!(r[0], first);
    let last = CameraRoad {
        switch_area: area(3771, 3808, 5513, 5536),
        area: area(3756, 3756, 5520, 5520),
        flags: 6,
        size: 1,
        kind: 2,
        height_mode: 3,
        max_y: -37,
        min_y: -37,
        look_height: 0,
        lens_flare: 0,
        mode: 2,
        angle_x: -32,
        angle_y: 48,
    };
    assert_eq!(r[97], last);
    // No road kept is the list's end.
    assert!(r.iter().all(|road| road.flags & ROAD_END == 0));
}

#[test]
fn map0_s00_spawns_and_cheryl() {
    let m = maps(&test_disc()).unwrap();
    let map = m.map("map0_s00").unwrap();
    assert_eq!(map.spawns.len(), 32);
    let point = |x, z, heading, flags| SpawnPoint { x, z, kind: 0, heading, flags, min_difficulty: -1 };
    assert_eq!(map.spawns[0], point(-120_832, 527_155, 0xB0, 1));
    assert_eq!(map.spawns[16], point(-1_032_192, 913_408, 0x80, 5));
    assert_eq!(map.spawns[17], point(-1_040_384, 905_216, 0x60, 5));
    assert_eq!(map.spawns[18], point(-1_060_864, 950_272, 0x00, 5));
    // Every other point is unused (flags 0), all zero.
    let used = [0, 16, 17, 18];
    assert!((0..32).filter(|i| !used.contains(i)).all(|i| map.spawns[i] == SpawnPoint::default()));
    assert_eq!(map.group_kinds, [0, 0, 0, 0]);
    // Cheryl's table: 8 entries; entry 5 (her walk) loops, status 5, no link, 30 keyframes a second, keyframes
    // 6 to 32.
    assert_eq!(map.anim_tables.len(), 2);
    let cheryl = &map.anim_tables[0];
    assert_eq!(cheryl.len(), 8);
    let walk = CharacterAnim {
        playback: CharacterAnim::LOOP,
        status: 5,
        link_status: 255,
        variable: false,
        duration: 122_880,
        start_keyframe: 6,
        end_keyframe: 32,
    };
    assert_eq!(cheryl[5], walk);
    let first = (cheryl[0].playback, cheryl[0].link_status, cheryl[0].start_keyframe);
    assert_eq!(first, (CharacterAnim::BLEND_LINEAR, 0, -1));
    // The record's other fields are as before: the 71 events, the song and ambience.
    assert_eq!(map.events.len(), 71);
    assert_eq!((map.song, map.ambience), (3, 2));
}

#[test]
fn map0_s00_harry_anims() {
    let m = maps(&test_disc()).unwrap();
    let map = m.map("map0_s00").unwrap();
    let h = &map.harry_anims;
    assert_eq!(h.len(), 34);
    let first = CharacterAnim {
        playback: CharacterAnim::BLEND_LINEAR,
        status: 76,
        link_status: 77,
        variable: false,
        duration: 40_960,
        start_keyframe: -1,
        end_keyframe: 676,
    };
    assert_eq!(h[0], first);
    let last = CharacterAnim {
        playback: CharacterAnim::ONCE,
        status: 109,
        link_status: 109,
        variable: false,
        duration: 102_400,
        start_keyframe: 994,
        end_keyframe: 1026,
    };
    assert_eq!(h[33], last);
    assert!((0..34).all(|i| h[i].status as usize == 76 + i && !h[i].variable));
    // The record's other fields are as before: the events, song, ambience, spawns and Cheryl's table.
    assert_eq!(map.events.len(), 71);
    assert_eq!((map.song, map.ambience), (3, 2));
    assert_eq!(map.spawns.len(), 32);
    assert_eq!((map.anim_tables.len(), map.anim_tables[0].len()), (2, 8));
    assert_eq!(map.anim_tables[0][5].duration, 122_880);
}

#[test]
fn map0_s00_harry_special_anims() {
    let m = maps(&test_disc()).unwrap();
    let map = m.map("map0_s00").unwrap();
    let s = &map.harry_special_anims;
    assert_eq!(s.len(), 17);
    let anim = |status, stands_for, start_keyframe, end_keyframe| SpecialAnim {
        status,
        stands_for,
        start_keyframe,
        end_keyframe,
    };
    assert_eq!(s[0], anim(0x4D4C, 0, 676, 677));
    assert_eq!(s[1], anim(0x4F4E, 202, 678, 713));
    assert_eq!(s[16], anim(0x6D6C, 357, 994, 1026));
    // The record's other fields are as before: the events, song, ambience, spawns, Cheryl's table, Harry's anims.
    assert_eq!(map.events.len(), 71);
    assert_eq!((map.song, map.ambience), (3, 2));
    assert_eq!(map.spawns.len(), 32);
    assert_eq!((map.anim_tables.len(), map.anim_tables[0].len()), (2, 8));
    assert_eq!((map.harry_anims.len(), map.harry_anims[33].end_keyframe), (34, 1026));
}

#[test]
fn map0_s00_stalker_tables() {
    let m = maps(&test_disc()).unwrap();
    let map = m.map("map0_s00").unwrap();
    assert_eq!(map.anim_tables.len(), 2);
    // Cheryl's table unchanged.
    let cheryl = &map.anim_tables[0];
    assert_eq!((cheryl.len(), cheryl[5].duration, cheryl[5].playback), (8, 122_880, CharacterAnim::LOOP));
    let first = (cheryl[0].playback, cheryl[0].link_status, cheryl[0].start_keyframe);
    assert_eq!(first, (CharacterAnim::BLEND_LINEAR, 0, -1));
    // The stalker's: 96 entries, 1, 13 and 33 naming no playback.
    let s = &map.anim_tables[1];
    assert_eq!(s.len(), 96);
    let none: Vec<usize> = (0..96).filter(|&i| s[i].playback == CharacterAnim::NONE).collect();
    assert_eq!(none, [1, 13, 33]);
    let once = CharacterAnim {
        playback: CharacterAnim::ONCE,
        status: 29,
        link_status: 92,
        variable: false,
        duration: 40_960,
        start_keyframe: 176,
        end_keyframe: 263,
    };
    assert_eq!(s[29], once);
    assert!(s.iter().all(|e| !e.variable));
    // The shapes: 21 tables, 279 keyframes.
    let sh = map.stalker_shapes.as_ref().unwrap();
    let tables = [
        &sh.base, &sh.from_353, &sh.from_339, &sh.from_346, &sh.from_362, &sh.from_378, &sh.from_96,
        &sh.from_394, &sh.from_407, &sh.pose_52, &sh.pose_34, &sh.pose_36, &sh.from_427, &sh.from_461,
        &sh.from_50, &sh.from_129, &sh.from_158, &sh.from_0, &sh.from_4, &sh.from_20, &sh.from_477,
    ];
    let counts: Vec<usize> = tables.iter().map(|t| t.len()).collect();
    assert_eq!(counts, [1, 9, 7, 7, 16, 16, 11, 13, 11, 1, 1, 1, 16, 16, 42, 29, 18, 15, 5, 14, 30]);
    assert_eq!(counts.iter().sum::<usize>(), 279);
    let k = |v: [i16; 10]| ShapeKeyframe {
        top: v[0],
        bottom: v[1],
        height: v[2],
        offset_y: v[3],
        radius: v[4],
        extent: v[5],
        box_offset_x: v[6],
        box_offset_z: v[7],
        cylinder_offset_x: v[8],
        cylinder_offset_z: v[9],
    };
    assert_eq!(sh.from_378[0], k([-4341, 0, -3317, -4096, 655, 327, 204, 573, 81, 368]));
    assert_eq!(sh.from_378[5], k([-4055, 0, -3276, -3891, 655, 327, 40, 696, 0, 450]));
    assert_eq!(sh.from_20[0], k([-1310, 0, -573, -1105, 1024, 532, 204, 737, 0, 368]));
    assert_eq!(sh.from_20[3], k([-737, 0, 0, -573, 1146, 614, 204, 696, 163, 368]));
    assert_eq!(sh.from_20[5], k([-3522, 0, -2211, -3153, 737, 368, 245, 409, 81, 163]));
    assert_eq!(sh.from_477[29], k([-4300, 0, -3481, -4055, 655, 327, 204, 696, 40, 368]));
    // The record's other fields are as before: the events, song, ambience, spawns, Harry's anims and specials.
    assert_eq!(map.events.len(), 71);
    assert_eq!((map.song, map.ambience), (3, 2));
    assert_eq!(map.spawns.len(), 32);
    assert_eq!((map.harry_anims.len(), map.harry_anims[33].end_keyframe), (34, 1026));
    assert_eq!((map.harry_special_anims.len(), map.harry_special_anims[16].end_keyframe), (17, 1026));
}

#[test]
fn map0_s00_effect_and_pool_slots() {
    let m = maps(&test_disc()).unwrap();
    let map = m.map("map0_s00").unwrap();
    // The header's bytes 0x54-0x57 are c8 00 00 00 and 0x5C-0x5F are 96 00 00 00: 200 slots, 150 pools.
    assert_eq!((map.effect_slots, map.pool_slots), (200, 150));
    // The record's other fields are as before: the events, song, ambience, spawns, anim tables, stalker shapes,
    // Harry's map and special anims.
    assert_eq!(map.events.len(), 71);
    assert_eq!((map.song, map.ambience), (3, 2));
    assert_eq!(map.spawns.len(), 32);
    assert_eq!((map.anim_tables.len(), map.anim_tables[0].len(), map.anim_tables[1].len()), (2, 8, 96));
    assert_eq!(map.anim_tables[0][5].duration, 122_880);
    let sh = map.stalker_shapes.as_ref().unwrap();
    assert_eq!((sh.from_50.len(), sh.from_477.len(), sh.from_477[29].top), (42, 30, -4300));
    assert_eq!((map.harry_anims.len(), map.harry_anims[33].end_keyframe), (34, 1026));
    assert_eq!((map.harry_special_anims.len(), map.harry_special_anims[16].end_keyframe), (17, 1026));
}

#[test]
fn header_count_padding_checked() {
    let mut bytes = vec![0xC8, 0, 0, 0];
    let b = Bytes { name: "test", bytes: &bytes };
    assert_eq!(header_count(&b, 0, "padding").unwrap(), 200);
    bytes[3] = 1;
    let b = Bytes { name: "test", bytes: &bytes };
    assert!(header_count(&b, 0, "padding").is_err());
}

#[test]
fn no_playback_entry_checked() {
    let bytes = vec![0u8; 2 * ANIM_SIZE];
    let b = Bytes { name: "test", bytes: &bytes };
    let t = AnimTable { character: "the stalker", at: 0, entries: 1, playback: &[CharacterAnim::NONE], speeds: &[] };
    assert_eq!(anim_table(&b, "map0_s00", &t).unwrap()[0].playback, CharacterAnim::NONE);
    let mut bytes = bytes;
    bytes[0] = 1;
    let b = Bytes { name: "test", bytes: &bytes };
    let stop = anim_table(&b, "map0_s00", &t).unwrap_err();
    assert_eq!(stop, "map0_s00: the stalker's anim table entry 0 names a playback, not as its list names it");
}

#[test]
fn special_anims_end_entry_and_count_checked() {
    let mut bytes = vec![0u8; 3 * SPECIAL_ANIM_SIZE];
    bytes[0] = 1;
    let b = Bytes { name: "test", bytes: &bytes };
    assert_eq!(special_anims(&b, "map0_s00", (0, 1)).unwrap().len(), 1);
    let stop = special_anims(&b, "map0_s00", (0, 2)).unwrap_err();
    assert_eq!(stop, "map0_s00: Harry's special animations end at entry 1, before their 2");
    bytes[SPECIAL_ANIM_SIZE + 2] = 1;
    let b = Bytes { name: "test", bytes: &bytes };
    assert!(special_anims(&b, "map0_s00", (0, 1)).is_err());
    assert!(special_anims(&b, "map0_s00", (0, 41)).is_err());
}

#[test]
fn harry_table_past_its_entries_stops() {
    let mut bytes = vec![0u8; 3 * ANIM_SIZE];
    for i in 0..3 {
        bytes[i * ANIM_SIZE] = 1;
    }
    let b = Bytes { name: "test", bytes: &bytes };
    let t = AnimTable { character: "Harry", at: 0, entries: 2, playback: &[0, 1], speeds: &[] };
    let stop = harry_anims(&b, "map0_s00", &t).unwrap_err();
    assert_eq!(stop, "map0_s00: Harry's anim table goes on past its 2 entries");
}

#[test]
fn variable_entry_stops() {
    let mut bytes = vec![0u8; 2 * ANIM_SIZE];
    (bytes[0], bytes[ANIM_SIZE]) = (1, 1);
    bytes[ANIM_SIZE + 5] = 1;
    let b = Bytes { name: "test", bytes: &bytes };
    let t = AnimTable { character: "Cheryl", at: 0, entries: 2, playback: &[0, 1], speeds: &[] };
    let stop = anim_table(&b, "map0_s00", &t).unwrap_err();
    assert_eq!(stop, "map0_s00: Cheryl's anim table entry 1 has a variable duration");
}

#[test]
fn map_kinds() {
    let m = maps(&test_disc()).unwrap();
    assert_eq!(m.kinds.len(), 16);
    let town = &m.kinds[0];
    assert_eq!((town.chunk_models_file, town.tag.as_str(), town.flags), (0x55A, "THR", 0));
    assert_eq!(town.speed_zones.len(), 3);
    assert_eq!(town.speed_zones[0], SpeedZone { kind: 2, min_x: -5120, max_x: 4480, min_z: -3840, max_z: 3200 });
    assert!(town.water_zones.is_empty());
    assert_eq!((m.kinds[1].tag.as_str(), m.kinds[1].flags), ("SC", 6));
    assert_eq!(m.kinds[11].water_zones.len(), 2);
    assert_eq!(m.kinds[11].water_zones[0].surface, 8);
    assert_eq!(m.kinds[15].speed_zones.len(), 1);
}

#[test]
fn records_read_back() {
    let d = test_disc();
    let data = std::env::temp_dir().join(format!("sh-convert-maps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    convert(&d, &data).unwrap();
    crate::tables3d::convert(&d, &data).unwrap();
    assert_eq!(Maps::read(&data).unwrap(), maps(&d).unwrap());
    let t = game::records::tables3d::Tables3d::read(&data).unwrap();
    assert_eq!(t, crate::tables3d::tables3d(&d).unwrap());
    // GameData reads the maps and the 3D tables with the other records.
    crate::files::convert(d, &data).unwrap();
    crate::files::convert_sources(&data, Vec::new()).unwrap();
    crate::tables::convert(d, &data).unwrap();
    crate::paper_maps::convert(d, &data).unwrap();
    crate::items_text::convert(d, &data).unwrap();
    crate::credits::convert(d, &data).unwrap();
    let g = game::GameData::read(&data).unwrap();
    assert_eq!((g.maps, g.tables3d), (game::GameData::maps_as_read(maps(d).unwrap()), t));
    let _ = std::fs::remove_dir_all(&data);
}

/// The places converted, in the facts' order, each once.
#[test]
fn places_listed() {
    let m = maps(test_disc()).unwrap();
    let names: Vec<&str> = m.maps.iter().map(|p| p.name.as_str()).collect();
    let all = [
        "map0_s00", "map0_s01", "map0_s02", "map1_s00", "map1_s01", "map1_s02", "map1_s03", "map1_s04",
        "map1_s05", "map1_s06", "map2_s00", "map2_s01", "map2_s02", "map2_s03", "map2_s04", "map3_s00",
        "map3_s01", "map3_s02", "map3_s03", "map3_s04", "map3_s05", "map3_s06", "map4_s00", "map4_s01",
        "map4_s02", "map4_s03", "map4_s04", "map4_s05", "map4_s06", "map5_s00", "map5_s01", "map5_s02",
        "map5_s03", "map6_s00", "map6_s01", "map6_s02", "map6_s03", "map6_s04", "map6_s05", "map7_s00",
        "map7_s01", "map7_s02", "map7_s03",
    ];
    assert_eq!(names, all);
}

/// Each place's counts are Version 2's spans of its file (fs/map_spans.rs): the events (`MAP_EVENTS` less its end
/// entry), the messages (`MAP_MESSAGES`), the points (`MAP_POINTS`), the event functions, Harry's table
/// (`HARRY_*_ANIM_INFOS` less its end entry) and his special animations (less their end entry).
#[test]
fn every_place_counts_match_the_spans() {
    let m = maps(test_disc()).unwrap();
    // Place: events, messages, points, event functions, Harry's entries, his special animations.
    let want = [
        ("map0_s01", 22, 76, 15, 12, 40, 20),
        ("map0_s02", 28, 22, 36, 7, 14, 7),
        ("map2_s00", 200, 79, 171, 30, 38, 19),
        ("map1_s00", 100, 40, 99, 24, 28, 14),
        ("map1_s01", 103, 48, 101, 14, 34, 17),
        ("map1_s02", 120, 55, 118, 22, 48, 24),
        ("map1_s03", 102, 48, 94, 17, 50, 25),
        ("map1_s04", 2, 16, 1, 2, 4, 1),
        ("map1_s05", 3, 15, 2, 4, 22, 11),
        ("map1_s06", 48, 31, 52, 9, 8, 4),
        ("map2_s01", 27, 44, 26, 6, 10, 5),
        ("map2_s02", 41, 18, 46, 6, 32, 16),
        ("map2_s03", 1, 16, 1, 1, 4, 2),
        ("map2_s04", 27, 27, 31, 7, 16, 8),
        ("map3_s00", 16, 52, 17, 6, 10, 5),
        ("map3_s01", 110, 41, 102, 15, 30, 15),
        ("map3_s02", 20, 17, 16, 6, 26, 13),
        ("map3_s03", 135, 63, 131, 21, 32, 16),
        ("map3_s04", 52, 55, 57, 7, 34, 17),
        ("map3_s05", 103, 40, 100, 17, 38, 19),
        ("map3_s06", 49, 47, 60, 8, 10, 5),
        ("map4_s00", 1, 16, 1, 1, 4, 2),
        ("map4_s01", 24, 89, 24, 10, 30, 15),
        ("map4_s02", 34, 17, 49, 3, 34, 17),
        ("map4_s03", 30, 21, 30, 9, 30, 15),
        ("map4_s04", 20, 82, 17, 5, 12, 6),
        ("map4_s05", 17, 19, 19, 6, 24, 12),
        ("map4_s06", 0, 16, 1, 1, 4, 2),
        ("map5_s00", 51, 21, 46, 12, 30, 15),
        ("map5_s01", 43, 20, 45, 8, 34, 17),
        ("map5_s02", 20, 51, 19, 12, 38, 19),
        ("map5_s03", 45, 68, 40, 11, 30, 15),
        ("map6_s00", 23, 27, 25, 4, 42, 21),
        ("map6_s01", 16, 91, 16, 6, 12, 6),
        ("map6_s02", 11, 25, 9, 7, 42, 21),
        ("map6_s03", 15, 17, 13, 6, 28, 14),
        ("map6_s04", 18, 76, 11, 11, 76, 38),
        ("map6_s05", 0, 16, 1, 1, 4, 2),
        ("map7_s00", 12, 49, 11, 5, 16, 8),
        ("map7_s01", 202, 97, 178, 47, 44, 22),
        ("map7_s02", 250, 159, 220, 46, 48, 24),
        ("map7_s03", 12, 100, 1, 9, 50, 25),
    ];
    for (name, events, messages, points, functions, harry, special) in want {
        let p = m.map(name).unwrap();
        let got = (p.events.len(), p.messages.len(), p.points.len(), p.event_functions, p.harry_anims.len());
        // The table's messages run past the facts' list where the game has more (the game reads by number): at least the list's.
        assert_eq!((got.0, got.2, got.3, got.4), (events, points, functions, harry), "{name}");
        assert!(got.1 >= messages, "{name}");
        // Map4_s01's table holds messages the list does not (the antique shop's scenes speak them).
        if name == "map4_s01" {
            assert!(got.1 > 110, "{name}: {} messages", got.1);
        }
        assert_eq!(p.harry_special_anims.len(), special, "{name}");
        // Every event's function is one of the place's, every event's point one of its points.
        assert!(p.events.iter().filter(|e| e.play_state == 10).all(|e| (e.parameter as i32) < p.event_functions));
        assert!(p.events.iter().all(|e| (e.point as usize) < p.points.len()));
    }
}

/// The café: its header, its texts, Cybil's and the Air Screamer's tables (each found by name), Harry's table.
#[test]
fn map0_s01_values() {
    let m = maps(test_disc()).unwrap();
    let p = m.map("map0_s01").unwrap();
    assert_eq!((p.kind, p.song, p.ambience, p.light_kind, p.weather), (0, 1, 3, 1, 2));
    assert_eq!((p.effect_slots, p.pool_slots), (300, 150));
    assert_eq!((p.messages[0].text.as_slice(), p.messages[1].text.as_slice()), (&b"Yes"[..], &b"No"[..]));
    assert_eq!(p.messages[75].text, b"\tI_have_more_important_stuff_to_do. ~E ");
    let first = (p.points[0].x, p.points[0].z, p.points[0].paper_map);
    assert_eq!(first, (4096, 1_064_960, 0));
    // The town's room grid and named rooms, as the first street's.
    let street = m.map("map0_s00").unwrap();
    assert_eq!((&p.rooms, &p.named_rooms), (&street.rooms, &street.named_rooms));
    assert_eq!(p.camera_roads.len(), 98);
    assert!(p.music.limits.is_empty() && p.music.layer_flags.is_empty() && p.music_limit_tables.is_empty());
    // The tables by name, never by order.
    assert_eq!(p.anim_characters, ["air_screamer", "cybil"]);
    let cybil = p.anim_table("cybil").unwrap();
    assert_eq!(cybil.len(), 64);
    let walk = CharacterAnim {
        playback: CharacterAnim::LOOP,
        status: 1,
        link_status: 255,
        variable: false,
        duration: 122_880,
        start_keyframe: -1,
        end_keyframe: 1,
    };
    assert_eq!(cybil[1], walk);
    let screamer = p.anim_table("air_screamer").unwrap();
    assert_eq!(screamer.len(), 56);
    // Entry 21: once, its duration its moving speed (2); entry 30 its blends' speed (1); entry 0 its own.
    let bite = CharacterAnim {
        playback: CharacterAnim::ONCE,
        status: 21,
        link_status: 52,
        variable: true,
        duration: 0,
        start_keyframe: 172,
        end_keyframe: 189,
    };
    assert_eq!(screamer[21], bite);
    assert_eq!((p.anim_speed("air_screamer", 21), p.anim_speed("air_screamer", 30)), (Some(2), Some(1)));
    assert_eq!((p.anim_speed("air_screamer", 0), p.anim_speed("cybil", 21)), (None, None));
    assert_eq!(screamer.iter().filter(|a| a.variable).count(), 16);
    assert_eq!(p.anim_speeds.len(), 16);
    assert!(p.anim_table("stalker").is_none());
    // Harry's: statuses 76 to 115.
    assert!(p.harry_anims.iter().enumerate().all(|(i, a)| a.status as usize == 76 + i && !a.variable));
    assert_eq!((p.harry_anims[0].end_keyframe, p.harry_anims[39].start_keyframe), (676, 815));
    assert!(!p.fire && !p.smoke && !p.water_drops && p.spawn_sets.is_empty() && p.stalker_shapes.is_none());
}

/// The rooms off the old town's streets: their own kind and room grid (two bytes after it, zero), the nine music
/// limit tables, no characters' tables.
#[test]
fn map0_s02_values() {
    let m = maps(test_disc()).unwrap();
    let p = m.map("map0_s02").unwrap();
    assert_eq!((p.kind, p.song, p.ambience, p.light_kind, p.weather), (9, 6, 11, 1, 2));
    assert_eq!((p.effect_slots, p.pool_slots), (100, 50));
    assert_eq!(p.messages[21].text, b"\tThere_is_a_ ~C2 Channeling_stone ~C7 . ~N\n\tTake_it? ~S4 ");
    assert_eq!((p.rooms.min_x, p.rooms.max_x, p.rooms.min_z, p.rooms.max_z, p.rooms.rows), (-200, 200, 0, 120, 3));
    let cells = [4, 0, 0, 3, 5, 0, 2, 15, 0, 16, 20, 0, 14, 19, 0, 1, 11, 0, 6, 8, 0, 7, 9, 0, 18, 17, 0, 12, 10, 13];
    assert_eq!(p.rooms.cells, cells);
    assert!(p.named_rooms.cells.is_empty());
    let limits: Vec<&[u8]> = p.music_limit_tables.iter().map(|t| t.limits.as_slice()).collect();
    assert_eq!(limits.len(), 9);
    assert_eq!(limits[0], [128; 8]);
    assert_eq!(limits[2], [128, 96, 96, 96, 0, 0, 0, 0]);
    assert_eq!(limits[5], [96, 0, 0, 0, 0, 0, 0, 0]);
    assert!(p.anim_tables.is_empty() && p.anim_characters.is_empty());
    assert_eq!(p.camera_roads.len(), 48);
    assert_eq!(p.harry_special_anims[0], SpecialAnim { status: 0x4D4C, stands_for: 0, start_keyframe: 676, end_keyframe: 677 });
}

/// Old Silent Hill's streets: shared texts, the music's one table, the Groaner's and the Air Screamer's tables,
/// Harry's two entries at his own speed, the three spawn sets.
#[test]
fn map2_s00_values() {
    let m = maps(test_disc()).unwrap();
    let p = m.map("map2_s00").unwrap();
    assert_eq!((p.kind, p.song, p.ambience, p.light_kind, p.weather), (0, 6, 11, 1, 2));
    assert_eq!((p.effect_slots, p.pool_slots), (100, 50));
    // Messages 48, 66 and 75 are the texts of 42, 61 and 72.
    for (a, b) in [(48, 42), (66, 61), (75, 72)] {
        assert_eq!(p.messages[a], p.messages[b]);
    }
    assert_eq!(p.messages[42].text, b"~C3\tOrridge_Bridge_Control_Room ~E ");
    assert_eq!(p.music.limits, [128, 128, 128, 0, 128, 0, 0, 0]);
    assert!(p.music.layer_flags.is_empty());
    assert_eq!(p.group_kinds, [2, 4, 0, 0]);
    assert_eq!(p.anim_characters, ["air_screamer", "groaner"]);
    // The Air Screamer's table is the café's copy's.
    let cafe = m.map("map0_s01").unwrap();
    assert_eq!(p.anim_table("air_screamer"), cafe.anim_table("air_screamer"));
    let speeds = |p: &Map| p.anim_speeds.iter().map(|s| (s.entry, s.speed)).collect::<Vec<_>>();
    assert_eq!(speeds(p), speeds(cafe));
    let groaner = p.anim_table("groaner").unwrap();
    assert_eq!(groaner.len(), 48);
    assert_eq!(groaner[1].playback, CharacterAnim::NONE);
    let step = (groaner[2].playback, groaner[2].link_status, groaner[2].duration, groaner[2].end_keyframe);
    assert_eq!(step, (CharacterAnim::BLEND_LINEAR, 3, 8192, 0));
    // Harry's entries 19 and 23 (statuses 95 and 99) at his own speed.
    let variable: Vec<usize> = (0..p.harry_anims.len()).filter(|&i| p.harry_anims[i].variable).collect();
    assert_eq!(variable, [19, 23]);
    assert_eq!((p.harry_anims[19].status, p.harry_anims[19].duration, p.harry_anims[19].start_keyframe), (95, 0, 823));
    // The spawn sets: 31, 27 and 10 points used.
    assert_eq!(p.spawn_sets.len(), 3);
    let used: Vec<usize> = p.spawn_sets.iter().map(|s| s.points.iter().filter(|q| q.flags != 0).count()).collect();
    assert_eq!(used, [31, 27, 10]);
    assert!(p.spawn_sets.iter().all(|s| s.points.len() == 32));
    // Each set keeps its enemies in the save word its table names: the set's own number.
    assert_eq!(p.spawn_sets.iter().map(|s| s.save_word).collect::<Vec<_>>(), [0, 1, 2]);
    let first = SpawnPoint { x: -90_112, z: 479_232, kind: 0, heading: 128, flags: 5, min_difficulty: -1 };
    assert_eq!(p.spawn_sets[0].points[0], first);
    assert_eq!(p.spawn_sets[1].points[2].min_difficulty, 0);
    assert!(p.spawns.iter().all(|q| q.flags == 0), "the place's own points unused: a set takes their place");
    // The Air Screamer's other tables: the café's copy's values, its own places; its forward moves, the café's copy has none.
    let mut streets = p.air_screamer.clone().unwrap();
    assert_eq!(
        streets.forward_moves,
        [9, 9, 9, 10, 8, 8, 8, 9, 8, 8, 8, 9, 8, 8, 8, 9, 9, 9, 10, 10, 9, 9, 10, 10, 8, 8, 9, 9, 8, 8, 9, 9, 9, 10, 10, 10, 9, 10, 10, 10, 9, 10, 10, 10, 8, 9, 9, 9]
    );
    streets.forward_moves.clear();
    assert_eq!(Some(streets), cafe.air_screamer);
    // The Groaner: its sight by the light, the shapes' tables, this copy's two numbers.
    let g = p.groaner.as_ref().unwrap();
    let sight: Vec<(i32, i32)> = g.sight.iter().map(|s| (s.range, s.range_ahead)).collect();
    assert_eq!(sight, [(4096, 2457), (24576, 12288), (12288, 16384)]);
    let sizes = [
        g.shapes.leap.len(), g.shapes.crouch.len(), g.shapes.to_leap.len(), g.shapes.run.len(), g.shapes.idle.len(), g.shapes.walk.len(),
        g.shapes.recoil_front.len(), g.shapes.recoil_right.len(), g.shapes.recoil_left.len(),
        g.shapes.to_stun_jump.len(), g.shapes.to_stun_right.len(), g.shapes.to_stun_left.len(),
        g.shapes.stun_jump.len(), g.shapes.stun_right.len(), g.shapes.stun_left.len(),
        g.shapes.death_jump.len(), g.shapes.death_right.len(), g.shapes.death_left.len(),
    ];
    assert_eq!(sizes, [30, 12, 1, 8, 3, 11, 18, 18, 19, 36, 30, 31, 12, 9, 19, 16, 14, 14]);
    assert_eq!((g.notice, g.pace_cuts), (2457, Some([3276, 3686])));
}

/// The café's Air Screamer tables: every count, and values from each table.
#[test]
fn map0_s01_air_screamer() {
    let m = maps(test_disc()).unwrap();
    let t = m.map("map0_s01").unwrap().air_screamer.clone().unwrap();
    let lens = [t.moves.len(), t.keyframe_flags.len(), t.sounds.len(), t.sight.len(), t.hearing_reach.len()];
    assert_eq!(lens, [39, 524, 11, 4, 3]);
    assert_eq!((t.moves[7], t.moves[11]), (ScreamerMove { target: 0, rate: 20_480 }, ScreamerMove { target: 81_920, rate: 40_140 }));
    assert_eq!((t.keyframe_flags[0], t.keyframe_flags[115], t.keyframe_flags[523] != 0), (0x1C, 0x22, true));
    assert_eq!(t.sounds[3], ScreamerSound { sound: 1377, loudness: 196 });
    assert_eq!(t.sight[3], ScreamerSight { range: 61_440, half_arc: 1024 });
    assert_eq!((t.hearing_reach[2], t.drawing_reach[0]), (ScreamerReach { radius: 8192, ahead: 6144 }, ScreamerReach { radius: 4096, ahead: 3072 }));
    let choices: Vec<&[u8]> = t.drawing_choices.iter().map(|c| c.entries.as_slice()).collect();
    assert_eq!(choices, [&[1, 2, 0, 0, 2, 2][..], &[1, 2, 2, 1, 2, 0][..]]);
    let lengths: Vec<usize> = t.bone_points.iter().map(|l| l.points.len()).collect();
    assert_eq!(lengths, [1, 2, 2, 2, 9]);
    assert_eq!(t.bone_points[1].points[1], BonePoint { x: 0, y: 30, z: -76, bone: 11 });
    let bones: Vec<i16> = t.bone_points[4].points.iter().map(|q| q.bone).collect();
    assert_eq!(bones, [1, 3, 6, 4, 7, 9, 12, 14, 16]);
    assert_eq!((t.moving_shapes[3], t.resting_shapes[3]), (PostureShape { bottom: -1228, radius: 2621 }, PostureShape { bottom: -1228, radius: 2867 }));
    assert_eq!((t.large_scale, t.small_scale), ([4608; 3], [3584; 3]));
}

/// A speed named for an entry that is not variable stops the conversion, and a variable entry named with none.
#[test]
fn speed_entries_checked() {
    let mut bytes = vec![0u8; 2 * ANIM_SIZE];
    (bytes[0], bytes[ANIM_SIZE]) = (1, 1);
    bytes[ANIM_SIZE + 5] = 1;
    let b = Bytes { name: "test", bytes: &bytes };
    let named = AnimTable { character: "air_screamer", at: 0, entries: 2, playback: &[0, 0], speeds: &[(1, 2)] };
    let table = anim_table(&b, "map0_s01", &named).unwrap();
    assert_eq!((table[0].variable, table[1].variable, table[1].duration), (false, true, 0));
    let wrong = AnimTable { speeds: &[(0, 2)], ..named };
    let stop = anim_table(&b, "map0_s01", &wrong).unwrap_err();
    assert_eq!(stop, "map0_s01: air_screamer's anim table entry 0 is not variable");
    let past = AnimTable { speeds: &[(1, 2), (2, 1)], ..wrong };
    assert!(anim_table(&b, "map0_s01", &past).is_err());
    // Harry's names only his own speed.
    let harry = AnimTable { character: "harry", at: 0, entries: 1, playback: &[0], speeds: &[(0, 2)] };
    let bytes = vec![1u8, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let b = Bytes { name: "test", bytes: &bytes };
    assert_eq!(harry_anims(&b, "map2_s00", &harry).unwrap_err(), "map2_s00: Harry's anim table names a speed other than his own");
    let own = AnimTable { speeds: &[(0, HARRY_SPEED)], ..harry };
    assert!(harry_anims(&b, "map2_s00", &own).unwrap()[0].variable);
}

/// A place's fire, smoke or water drops: as its header's word says, its values all zero in the file.
#[test]
fn effect_systems_checked() {
    let mut bytes = vec![0u8; 16];
    let b = Bytes { name: "test", bytes: &bytes };
    assert_eq!(has_system(&b, "map1_s05", "fire", 0, None, 4), Ok(false));
    assert!(has_system(&b, "map1_s05", "fire", 0, Some(8), 4).is_err());
    bytes[0] = 1;
    let b = Bytes { name: "test", bytes: &bytes };
    assert_eq!(has_system(&b, "map1_s05", "fire", 0, Some(8), 4), Ok(true));
    assert!(has_system(&b, "map1_s05", "fire", 0, None, 4).is_err());
    bytes[9] = 1;
    let b = Bytes { name: "test", bytes: &bytes };
    assert!(has_system(&b, "map1_s05", "fire", 0, Some(8), 4).is_err(), "values in the file are not lost");
}

/// The school's data: the first floor in the fog (a stalker and a larval stalker's tables) and the fight's courtyard
/// (fire).
#[test]
fn school_values() {
    let m = maps(test_disc()).unwrap();
    let map = m.map("map1_s00").unwrap();
    assert_eq!((map.kind, map.song, map.ambience, map.light_kind, map.weather), (1, 18, 5, 2, 0));
    assert_eq!((map.effect_slots, map.pool_slots), (200, 150));
    assert_eq!(map.anim_characters, ["larval_stalker", "stalker"]);
    assert_eq!((map.anim_table("larval_stalker").unwrap().len(), map.anim_table("stalker").unwrap().len()), (38, 96));
    assert_eq!(map.stalker_shapes.as_ref().unwrap().from_50.len(), 42);
    assert_eq!((map.rooms.min_x, map.rooms.max_x, map.rooms.min_z, map.rooms.max_z), (-160, 160, -80, 200));
    assert_eq!((map.rooms.rows, map.rooms.cells.len()), (7, 56));
    assert_eq!(map.music.limits, [128; 8]);
    assert_eq!(map.music_room_layers.len(), 1);
    assert_eq!(map.music_room_layers[0].layers.len(), 42);
    let fight = m.map("map1_s05").unwrap();
    assert!(fight.fire && !fight.smoke && !fight.water_drops);
    assert_eq!(fight.anim_table("split_head").unwrap().len(), 30);
    assert_eq!(fight.music_room_layers, []);
    let water = m.map("map1_s02").unwrap();
    assert!(water.water_drops && !water.fire);
    assert_eq!(water.anim_table("creeper").unwrap().len(), 36);
}

/// The streets' and the hospital's: the named rooms, the air screamer's copy, the Puppet Nurse's tables and the
/// hospital's music.
#[test]
fn town_and_hospital_values() {
    let m = maps(test_disc()).unwrap();
    let streets = m.map("map2_s02").unwrap();
    assert_eq!(streets.kind, 3);
    assert_eq!((streets.named_rooms.rows, streets.named_rooms.cells.len()), (3, 12));
    assert_eq!(streets.named_rooms.cells, [0, 4, 5, 1, 6, 7, 2, 8, 9, 3, 10, 11]);
    assert_eq!(streets.anim_characters, ["air_screamer", "groaner", "romper"]);
    assert_eq!(streets.air_screamer.as_ref().unwrap().moves.len(), 39);
    assert_eq!(streets.anim_speed("air_screamer", 21), Some(2));
    assert_eq!((streets.anim_table("groaner").unwrap().len(), streets.anim_table("romper").unwrap().len()), (48, 44));
    // Harry at his own speed in two entries of his table, as in the old town.
    assert!(streets.harry_anims[17].variable && streets.harry_anims[21].variable);
    assert_eq!(streets.music.limits, [128, 128, 128, 0, 128, 0, 0, 0]);

    let shop = m.map("map4_s04").unwrap();
    assert_eq!(shop.kind, 14);
    assert_eq!(shop.music.limits, [128, 128, 128, 128, 128, 96, 96, 0]);
    assert_eq!(shop.music_limit_tables.len(), 1);
    assert_eq!(shop.music_limit_tables[0].limits, [128, 112, 128, 128, 0, 0, 0, 0]);
    let layers = &shop.music_room_layers[0].layers;
    assert_eq!((layers.len(), layers[4], layers[5]), (60, 14, 2));

    let hospital = m.map("map3_s03").unwrap();
    assert_eq!(hospital.anim_characters, ["puppet_nurse", "puppet_doctor", "bloodsucker"]);
    assert_eq!(hospital.anim_table("puppet_nurse").unwrap().len(), 46);
    assert_eq!(hospital.anim_table("puppet_doctor").unwrap().len(), 46);
    assert_eq!(hospital.anim_table("bloodsucker").unwrap().len(), 30);
}

/// The other world's town and the resort: the sewer's music and the resort area's named rooms.
#[test]
fn resort_values() {
    let m = maps(test_disc()).unwrap();
    let sewer = m.map("map5_s00").unwrap();
    assert_eq!(sewer.music.limits, [128, 128, 255, 128, 128, 128, 0, 0]);
    assert_eq!((sewer.music_room_layers[0].layers.len(), sewer.music_room_layers[0].layers[5]), (22, 36));
    let area = m.map("map5_s01").unwrap();
    assert_eq!((area.named_rooms.rows, area.named_rooms.cells.len()), (3, 12));
    assert!(area.air_screamer.is_some());
    let streets = m.map("map4_s02").unwrap();
    assert_eq!(streets.music_limit_tables.len(), 3);
    assert_eq!(streets.music_limit_tables[2].limits, [128, 128, 96, 80, 80, 112, 0, 0]);
    assert_eq!(streets.music_room_layers[0].layers.len(), 22);
}

/// The park and Nowhere: a place with no room grid, Monster Cybil's speed, the fight's anim table, Nowhere's music.
#[test]
fn park_and_nowhere_values() {
    let m = maps(test_disc()).unwrap();
    let sewer = m.map("map6_s03").unwrap();
    assert_eq!((sewer.rooms.rows, sewer.rooms.cells.len(), sewer.named_rooms.cells.len()), (0, 0, 0));
    assert_eq!(sewer.music.limits, [128, 128, 255, 96, 96, 80, 80, 80]);
    let park = m.map("map6_s04").unwrap();
    assert_eq!(park.rooms.rows, 0);
    assert_eq!(park.anim_speed("monster_cybil", 3), Some(1));
    assert_eq!(park.anim_table("harry_fight").unwrap().len(), 8);
    assert_eq!((park.harry_anims.len(), park.harry_special_anims.len()), (76, 38));
    assert!(park.smoke && !park.fire && !park.water_drops);
    assert_eq!(park.music_limit_tables.len(), 3);
    let lighthouse = m.map("map6_s02").unwrap();
    assert_eq!(lighthouse.music_room_layers.len(), 2);
    let last = m.map("map7_s03").unwrap();
    assert_eq!(last.points.len(), 1);
    assert_eq!(last.music_limit_tables.len(), 5);
    assert_eq!(last.music_limit_tables[0].limits, [112, 128, 128, 0, 0, 0, 0, 0]);
    assert_eq!(last.music_room_layers[0].layers.len(), 38);
    let names: Vec<&str> = last.anim_characters.iter().map(String::as_str).collect();
    let want = [
        "cybil",
        "dahlia",
        "alessa",
        "bloody_incubator",
        "incubator_cutscene",
        "kaufmann",
        "bloody_lisa",
        "little_incubus",
        "incubus",
        "incubator",
    ];
    assert_eq!(names, want);
    assert_eq!(last.anim_table("incubator").unwrap().len(), 12);
}

/// A kind's tables beside its anim table: the Creeper's, the same tables read in every place that holds its code; none
/// in a place that holds none of it.
#[test]
fn the_creepers_tables_in_every_copy() {
    let m = maps(test_disc()).unwrap();
    let table = |name: &str| m.map(name).unwrap().kind_tables("creeper").unwrap().clone();
    let first = table("map1_s02");
    assert_eq!(first.shapes.len(), 13);
    assert_eq!(first.shapes("stun").len(), 10);
    assert!(first.shapes("walking")[0].radius > 0);
    for place in ["map1_s03", "map3_s01", "map3_s02", "map3_s05", "map5_s00"] {
        assert_eq!(table(place), first, "{place}");
    }
    assert!(m.map("map0_s00").unwrap().kind_tables("creeper").is_none());
}

/// The Romper's tables in every copy of its code: the same in each, its walk's stride a cycle of 16 keyframes; none in a
/// place that holds none of it.
#[test]
fn the_rompers_tables_in_every_copy() {
    let m = maps(test_disc()).unwrap();
    let table = |name: &str| m.map(name).unwrap().kind_tables("romper").unwrap().clone();
    let first = table("map2_s02");
    assert_eq!(first.shapes.len(), 12);
    assert_eq!((first.shapes("run").len(), first.shapes("walk").len(), first.shapes("grab").len()), (22, 12, 9));
    assert!(first.shapes("standing")[0].radius > 0);
    assert_eq!(first.numbers("walk_stride_from").last(), Some(&(16 << 12)));
    assert_eq!((first.numbers("run_stride_pace").len(), first.numbers("run_stride_speed").len()), (22, 22));
    for place in ["map4_s02", "map5_s01", "map6_s00"] {
        assert_eq!(table(place), first, "{place}");
    }
    assert!(m.map("map0_s00").unwrap().kind_tables("romper").is_none());
}

/// The collision triggers (the boxes that lower the ceiling): Central Silent Hill's streets hold 83, among them the
/// police station's porch (x -108 to -94, z -11 to -10, the ceiling 2.5 metres: height 2); the hospital's none.
#[test]
fn map2_s02_triggers() {
    let m = maps(&test_disc()).unwrap();
    let t = &m.map("map2_s02").unwrap().triggers;
    assert_eq!(t.len(), 83);
    assert_eq!(t[8], Trigger { x: -108, z: -11, size_x: 14, size_z: 1, height: 2 });
    assert!(m.map("map3_s00").unwrap().triggers.is_empty());
}
