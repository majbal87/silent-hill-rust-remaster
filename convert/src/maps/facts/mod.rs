// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Each place file's facts, one file per place: the file's size and hash, and each table's byte offset in that file
//! (a fact of the file's layout, named per table and per message text) with its count where the file does not end it.
//! What every place file holds at the same place (its header's song, light, spawn points, camera roads, counts) is
//! named once in the reader (`super::header_at`). `PLACES` lists the places converted: adding a place is its facts
//! file and its line here.

mod map0_s00;
mod map0_s01;
mod map0_s02;
mod map1_s00;
mod map1_s01;
mod map1_s02;
mod map1_s03;
mod map1_s04;
mod map1_s05;
mod map1_s06;
mod map2_s00;
mod map2_s01;
mod map2_s02;
mod map2_s03;
mod map2_s04;
mod map3_s00;
mod map3_s01;
mod map3_s02;
mod map3_s03;
mod map3_s04;
mod map3_s05;
mod map3_s06;
mod map4_s00;
mod map4_s01;
mod map4_s02;
mod map4_s03;
mod map4_s04;
mod map4_s05;
mod map4_s06;
mod map5_s00;
mod map5_s01;
mod map5_s02;
mod map5_s03;
mod map6_s00;
mod map6_s01;
mod map6_s02;
mod map6_s03;
mod map6_s04;
mod map6_s05;
mod map7_s00;
mod map7_s01;
mod map7_s02;
mod map7_s03;

/// The places converted, in the game's order of its place files.
pub(super) const PLACES: &[&Place] = &[
    &map0_s00::PLACE, &map0_s01::PLACE, &map0_s02::PLACE, &map1_s00::PLACE,
    &map1_s01::PLACE, &map1_s02::PLACE, &map1_s03::PLACE, &map1_s04::PLACE,
    &map1_s05::PLACE, &map1_s06::PLACE, &map2_s00::PLACE, &map2_s01::PLACE,
    &map2_s02::PLACE, &map2_s03::PLACE, &map2_s04::PLACE, &map3_s00::PLACE,
    &map3_s01::PLACE, &map3_s02::PLACE, &map3_s03::PLACE, &map3_s04::PLACE,
    &map3_s05::PLACE, &map3_s06::PLACE, &map4_s00::PLACE, &map4_s01::PLACE,
    &map4_s02::PLACE, &map4_s03::PLACE, &map4_s04::PLACE, &map4_s05::PLACE,
    &map4_s06::PLACE, &map5_s00::PLACE, &map5_s01::PLACE, &map5_s02::PLACE,
    &map5_s03::PLACE, &map6_s00::PLACE, &map6_s01::PLACE, &map6_s02::PLACE,
    &map6_s03::PLACE, &map6_s04::PLACE, &map6_s05::PLACE, &map7_s00::PLACE,
    &map7_s01::PLACE, &map7_s02::PLACE, &map7_s03::PLACE,
];

/// A place file and its tables, by byte offset in that file.
pub(super) struct Place {
    pub(super) name: &'static str,
    pub(super) path: &'static str,
    pub(super) size: usize,
    pub(super) crc32: u32,
    /// The place's map kind (its info's number).
    pub(super) kind: i32,
    /// The points (12 bytes each: x, a word of fields, z) and their count, the events (12 bytes each; the table ends
    /// with trigger -1), the event functions' count.
    pub(super) points: (usize, usize),
    pub(super) events: usize,
    pub(super) event_functions: i32,
    /// Each message text, by the message's number (two messages may share one text).
    pub(super) messages: &'static [usize],
    /// The music layers' volume limits (8 bytes) and their story flags (7 halfwords); none: the place's code names
    /// none.
    pub(super) music_limits: Option<usize>,
    pub(super) music_flags: Option<usize>,
    /// The music limit tables (8 bytes each) the room music picks from by room.
    pub(super) music_limit_tables: &'static [usize],
    /// The tables of the layers each room plays (each a table of halfwords by room: the layers' bits): each its byte
    /// offset and its count of halfwords.
    pub(super) music_room_layers: &'static [(usize, usize)],
    /// The room grid's cells (one byte each, by column then row), its bounds in metres (the place's code names them:
    /// min x, max x, min z, max z) and how many zero bytes follow its cells before the next table; none: the place has
    /// no room grid (its code tells its rooms by places alone: map6_s03, map6_s04, map6_s05).
    pub(super) rooms: Option<usize>,
    pub(super) room_bounds: (i32, i32, i32, i32),
    pub(super) rooms_padding: usize,
    /// The named-rooms table the place's room hook reads before the room grid (one byte each, by column then row), its
    /// columns and rows; none: the place has no such table.
    pub(super) named_rooms: Option<(usize, i32, i32)>,
    /// Each anim table the place's characters play from the file, in the order its facts name them.
    pub(super) anim_tables: &'static [AnimTable],
    /// The place's own Harry table (his statuses from 76 on), its entries before the first with no playback; none: the
    /// place names none.
    pub(super) harry_anims: Option<AnimTable>,
    /// Harry's special animations (8 bytes each: the status he plays, the status it stands for, the start and end
    /// keyframes, 16 bits each): their byte offset and their count, the entry after them all zero; none: the place
    /// names none.
    pub(super) harry_special_anims: Option<(usize, usize)>,
    /// The stalkers' collision-shape keyframe tables; none: the place names none.
    pub(super) stalker_shapes: Option<&'static StalkerShapeTables>,
    /// The place's own fire (40 bytes), smoke (32 bytes) and water drops (124 bytes): the values its code works in,
    /// all zero in the file; none: the place has none (its header's word for it zero).
    pub(super) fire: Option<usize>,
    pub(super) smoke: Option<usize>,
    pub(super) water_drops: Option<usize>,
    /// The spawn sets (each 32 spawn points of 12 bytes) and their count; none: the place has none.
    /// With them, the table of which save word each set keeps its enemies in (a byte a set).
    pub(super) spawn_sets: Option<(usize, usize, usize)>,
    /// The Air Screamer's tables; none: the place holds no copy of its code.
    pub(super) air_screamer: Option<&'static ScreamerTables>,
    /// The Groaner's tables and what the place's copy of its code asks for differently; none: the place holds no copy.
    pub(super) groaner: Option<&'static GroanerFacts>,
}

/// The Air Screamer's tables in a place file that holds a copy of its code, by byte offset in that file: its kind's
/// tables (which begin with its anim table: its moves, keyframe flags, sounds, sight, reaches, drawing-reach choices,
/// the words naming its point lists, its shapes by posture, each at its place after the table's start), its five
/// point lists (the words the tables hold for them are this file's addresses of these, never followed), and its
/// model's scale for the large and the small variant (16 bytes each: x, y, z, a zero word); on the maps after the café,
/// its table of forward moves (48 bytes).
pub(super) struct ScreamerTables {
    pub(super) at: usize,
    pub(super) point_lists: [usize; 5],
    pub(super) large_scale: usize,
    pub(super) small_scale: usize,
    pub(super) forward_moves: Option<usize>,
}

/// The Groaner's tables in a place file that holds a copy of its code, by byte offset in that file: its sight table (the
/// keyframe tables follow it at the same places in every copy, the reader's `groaner_at`); how strongly the copy notices Harry
/// (4096ths); and how much it cuts its pace below hard, before and after the story flag that eases it (none: not cut).
pub(super) struct GroanerFacts {
    pub(super) sight: usize,
    pub(super) notice: i32,
    pub(super) pace_cuts: Option<[i32; 2]>,
}

/// An anim table a place's characters play from the place's file: whose (the character's name, the record's key), its
/// byte offset, its entries (16 bytes each: the playback word, the status, whether the duration is variable, the link
/// status, a zero byte, the duration, the start and end keyframes), each entry's playback (`CharacterAnim::ONCE`,
/// `LOOP`, `BLEND_LINEAR`, or `NONE` where the playback word is zero) and each entry whose duration a speed function
/// gives, with which of the character's speed functions (1 its first, 2 its second; Harry's: 1, his own speed), all
/// found once from the file.
pub(super) struct AnimTable {
    pub(super) character: &'static str,
    pub(super) at: usize,
    pub(super) entries: usize,
    pub(super) playback: &'static [u8],
    pub(super) speeds: &'static [(usize, u8)],
}

/// A collision-shape keyframe table in a place's file: its byte offset and its keyframes (20 bytes each: the box's
/// top, bottom, height, offset_y, the cylinder's radius and extent, the box's x and z offsets, the cylinder's x and z
/// offsets, 16 bits each).
#[derive(Clone, Copy)]
pub(super) struct ShapeTable {
    pub(super) at: usize,
    pub(super) count: usize,
}

/// The stalker's collision-shape keyframe tables in a place's file, each by the name the game's code reads it through.
pub(super) struct StalkerShapeTables {
    pub(super) base: ShapeTable,
    pub(super) from_353: ShapeTable,
    pub(super) from_339: ShapeTable,
    pub(super) from_346: ShapeTable,
    pub(super) from_362: ShapeTable,
    pub(super) from_378: ShapeTable,
    pub(super) from_96: ShapeTable,
    pub(super) from_394: ShapeTable,
    pub(super) from_407: ShapeTable,
    pub(super) pose_52: ShapeTable,
    pub(super) pose_34: ShapeTable,
    pub(super) pose_36: ShapeTable,
    pub(super) from_427: ShapeTable,
    pub(super) from_461: ShapeTable,
    pub(super) from_50: ShapeTable,
    pub(super) from_129: ShapeTable,
    pub(super) from_158: ShapeTable,
    pub(super) from_0: ShapeTable,
    pub(super) from_4: ShapeTable,
    pub(super) from_20: ShapeTable,
    pub(super) from_477: ShapeTable,
}

/// The stalker's shape tables in a file that holds a copy of its code, at their places after its anim table at `at`
/// (the same in every copy).
pub(super) const fn stalker_shapes(at: usize) -> StalkerShapeTables {
    const fn t(at: usize, count: usize) -> ShapeTable {
        ShapeTable { at, count }
    }
    StalkerShapeTables {
        base: t(at + 0x600, 1),
        from_353: t(at + 0x614, 9),
        from_339: t(at + 0x6C8, 7),
        from_346: t(at + 0x754, 7),
        from_362: t(at + 0x7E0, 16),
        from_378: t(at + 0x920, 16),
        from_96: t(at + 0xA60, 11),
        from_394: t(at + 0xB3C, 13),
        from_407: t(at + 0xC40, 11),
        pose_52: t(at + 0xD1C, 1),
        pose_34: t(at + 0xD30, 1),
        pose_36: t(at + 0xD44, 1),
        from_427: t(at + 0xD58, 16),
        from_461: t(at + 0xE98, 16),
        from_50: t(at + 0xFD8, 42),
        from_129: t(at + 0x1320, 29),
        from_158: t(at + 0x1564, 18),
        from_0: t(at + 0x16CC, 15),
        from_4: t(at + 0x17F8, 5),
        from_20: t(at + 0x185C, 14),
        from_477: t(at + 0x1974, 30),
    }
}

/// The Air Screamer's anim table at `at` in a place file that holds a copy of its code: the same in every copy (its
/// first 56 entries of its kind's tables, each copy's speed functions its own copies of the same two: 1 its blends'
/// and take-offs' speed, 2 its moving speed).
pub(super) const fn air_screamer(at: usize) -> AnimTable {
    use playback::{B, L, O};
    AnimTable {
        character: "air_screamer",
        at,
        entries: 56,
        playback: &[
            B, L, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, O, //
            B, O, B, L, B, O, B, L, B, O, B, L, B, O, B, L, B, O, B, L, B, L, B, L,
        ],
        speeds: &[
            (21, 2),
            (23, 2),
            (30, 1),
            (31, 1),
            (33, 2),
            (34, 1),
            (35, 2),
            (38, 1),
            (39, 2),
            (43, 2),
            (47, 1),
            (48, 1),
            (49, 1),
            (51, 2),
            (53, 2),
            (55, 2),
        ],
    }
}

/// The playbacks, short, for the facts' lists.
pub(super) mod playback {
    use game::records::maps::CharacterAnim;

    pub(crate) const B: u8 = CharacterAnim::BLEND_LINEAR;
    pub(crate) const L: u8 = CharacterAnim::LOOP;
    pub(crate) const O: u8 = CharacterAnim::ONCE;
    pub(crate) const N: u8 = CharacterAnim::NONE;
}
