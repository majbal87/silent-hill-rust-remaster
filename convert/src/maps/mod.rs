// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Each place's data, converted once (decision MAPDATA): the record `maps/maps` (game::records::maps). The map kinds'
//! infos come from BODYPROG, checked by its size and hash; each place from its own file, checked the same way first,
//! then each table read at its byte offset in that file. This module is the one reader; each place's facts (its
//! file's size and hash, its tables' byte offsets and counts) are a file of their own under `facts/`, one for each of
//! the game's 43 places, and what every place file holds at the same place (its header) is named once here
//! (`header_at`). No pointer is followed: where the
//! game reached a list through a pointer (a kind's speed zones, a message's text, a place's tables), the list's own
//! byte offset is named in the facts. A place's event functions' list is read only for its count; the place's code is
//! our module of its name, which keeps its functions in that order. Bytes the game never reads as values are checked
//! to be zero, so nothing is lost.
//!
//! Each anim table a place's characters play from the file names each entry's playback by a function of the game's
//! code: the converter never reads that word as a value (it only checks that an entry named with no playback holds
//! zero there), each table's playbacks are a list named beside its offset, true of exactly the file the size and hash
//! check passed. An entry whose duration a speed function gives (its variable byte set) names the function by its
//! duration word, never read either: each such entry and which of its character's speed functions it is are named in
//! the facts, and an entry variable where none is named, or named where it is not, stops the conversion. The record
//! keys each table by its character's name. The place's own Harry table is read the same way, to its first entry with
//! no playback (the game's copy rule; decision HARRYANIMS), its variable entries all Harry's own speed. Harry's special
//! animations on the place are read to the table's all-zero end entry, their count named beside their offset, at most
//! the 40 the game looks through (decision HARRYTABLES). The stalker's collision-shape keyframes are read table by
//! table, each at its own byte offset with its own count, never as one block (decision STALKERDATA). The place's
//! short-effect slot count and blood pool count are read from its header, each a halfword, the two bytes after it
//! zero (decision BLOOD (3)). The place's light kind and weather are a signed byte each in its header (decision
//! LIGHTFRAME (1)). Whether the place runs its own fire, smoke and water drops is its header's word for each being
//! other than zero (only that is read: which of them the place has is named in its facts, with where the values the
//! code works in lie, all zero in the file). The Air Screamer's tables are read where a place holds a copy of its code,
//! each at its place after their start (which is its anim table's), its point lists and model scales each at its own
//! byte offset named in the facts (the words the game reaches them through are not read).

mod facts;
mod kinds;
#[cfg(test)]
mod tests;

use std::path::Path;

use engine::named::write_record;
use game::records::maps::{
    AirScreamerTables, AnimSpeed, BonePoint, BonePoints, CameraRoad, CharacterAnim, Event, GroanerShapes, GroanerSight,
    GroanerTables, LayerFlag, LimitTable, Map, MapKind, Maps, Message, Music, NamedRooms, Point, PostureShape, ReachChoices,
    RoomGrid, RoomLayers, ScreamerMove, ScreamerReach,
    ScreamerSight, ScreamerSound, ShapeKeyframe, SpawnPoint, SpawnSet, SpecialAnim, SpeedZone, StalkerShapes, Trigger, WaterZone,
};

use crate::Disc;
use crate::disc::{crc32, program_file};
use crate::tables3d::{ANIM_SIZE, Bytes, ROAD_END, ROAD_SIZE, anim_entry, camera_road, harry_played};
use facts::{AnimTable, GroanerFacts, PLACES, Place, ScreamerTables, ShapeTable, StalkerShapeTables};

const BODYPROG: &str = "1ST/BODYPROG.BIN";

/// BODYPROG's map kind tables, by byte offset in the file.
mod body_at {
    /// The map kinds' infos: 16 of 16 bytes (the chunks' shared models file, a 4-byte tag, the flags, a zero byte,
    /// a pointer word to the water zones, a pointer word to the speed zones).
    pub const KINDS: usize = 0x4AC;
    /// Each kind's speed zones (10 bytes each: the kind, a zero byte, the bounds; the list ends with kind -1) and
    /// water zones (12 bytes each: the kind, a zero byte, the surface, the bounds; the list ends with kind 0), by the
    /// kind's number (none: no list).
    pub const SPEED_ZONES: [Option<usize>; 16] = [
        Some(0x244),
        Some(0x314),
        Some(0x370),
        Some(0x26C),
        Some(0x26C),
        Some(0x2A0),
        Some(0x2C0),
        Some(0x2E0),
        Some(0x2E0),
        Some(0x45C),
        Some(0x45C),
        Some(0x300),
        Some(0x300),
        Some(0x3CC),
        Some(0x3EC),
        Some(0x498),
    ];
    pub const WATER_ZONES: [Option<usize>; 16] = {
        let mut w = [None; 16];
        w[11] = Some(0x1FC);
        w[12] = Some(0x220);
        w
    };
}

/// What every place file holds at the same place: its header's values, by byte offset in the file.
mod header_at {
    /// The place's song command (a signed byte: 0 keep, 1 the rooms pick, else the song) and its ambience (a byte).
    pub const SONG: usize = 0x18;
    pub const AMBIENCE: usize = 0x19;
    /// The place's light kind and its weather (a signed byte each; decision LIGHTFRAME (1)).
    pub const LIGHT_KIND: usize = 0x1A;
    pub const WEATHER: usize = 0x1B;
    /// The count of the place's short-effect slots (the size of its effect table) and of its blood pools (the size of
    /// its pool list): a halfword each, the two bytes after it zero.
    pub const EFFECT_SLOTS: usize = 0x54;
    pub const POOL_SLOTS: usize = 0x5C;
    /// The words that are other than zero where the place runs its own fire, smoke and water drops.
    pub const FIRE: usize = 0x60;
    pub const SMOKE: usize = 0x80;
    pub const WATER_DROPS: usize = 0x98;
    /// The spawn groups' kinds (4 signed bytes) and the spawn points (32 of 12 bytes: x, the kind, the heading, the
    /// flags, a byte whose low four bits are the lowest difficulty, signed, z).
    pub const GROUP_KINDS: usize = 0x24C;
    pub const SPAWNS: usize = 0x250;
    /// The camera roads (24 bytes each; the list ends with the road marked as its end).
    pub const CAMERA_ROADS: usize = 0x3D0;
    /// The collision triggers (a word each, room for 200; the list ends with the entry marked last).
    pub const TRIGGERS: usize = 0xD30;
}

const KIND_COUNT: usize = 16;
const KIND_SIZE: usize = 16;
const SPEED_ZONE_SIZE: usize = 10;
const WATER_ZONE_SIZE: usize = 12;

const MUSIC_LAYERS: usize = 8;
const MUSIC_FLAGS: usize = 7;
const EVENT_SIZE: usize = 12;
const POINT_SIZE: usize = 12;
const ROOM_CELL: i32 = 40;
const GROUP_KINDS: usize = 4;
const SPAWN_POINTS: usize = 32;
const SPAWN_SIZE: usize = 12;
const SPECIAL_ANIM_SIZE: usize = 8;
const SHAPE_KEYFRAME_SIZE: usize = 20;
/// The most special animations the game looks through.
const SPECIAL_ANIMS_SEARCHED: usize = 40;
/// The sizes of the values a place's own fire, smoke and water drops work in.
const FIRE_SIZE: usize = 40;
const SMOKE_SIZE: usize = 32;
const WATER_DROPS_SIZE: usize = 124;
/// Harry's own speed, the one speed function his tables name.
const HARRY_SPEED: u8 = 1;

/// The Air Screamer's tables, by byte offset after their start, with their counts: its moves (8 bytes: the target
/// and the rate, 32 bits each), its keyframe flags (a word per keyframe, every keyframe its anim table reaches), its
/// sounds (4 bytes: the sound, its loudness, a zero byte), its sight by the light (4 bytes: range, half arc), its two
/// reaches (4 bytes: radius, ahead), its drawing-reach choices (a byte each, a row per first choice), its shapes by
/// posture as it moves and at rest (4 bytes: bottom, radius; the last three at rest lie after the kind's tables, where
/// the game reads them). Its point lists are 8 bytes a point (x, y, z, the bone), each ending at bone -1; at most
/// `MOST_POINTS` before it (a list running on stops the conversion).
mod screamer_at {
    pub const MOVES: (usize, usize) = (0x380, 39);
    pub const KEYFRAME_FLAGS: (usize, usize) = (0x4B8, 524);
    pub const SOUNDS: (usize, usize) = (0xCE8, 11);
    pub const SIGHT: (usize, usize) = (0xD14, 4);
    pub const HEARING_REACH: (usize, usize) = (0xD24, 3);
    pub const DRAWING_REACH: (usize, usize) = (0xD30, 3);
    pub const DRAWING_CHOICES: (usize, usize, usize) = (0xD3C, 2, 6);
    pub const MOVING_SHAPES: (usize, usize) = (0xD5C, 5);
    pub const RESTING_SHAPES: (usize, usize) = (0xD70, 5);
    pub const MOST_POINTS: usize = 64;
}

/// The Groaner's tables after its sight table (the three lights' rows, 8 bytes each), by byte offset from it: each keyframe
/// table's offset and its rows, the same in every copy of its code.
mod groaner_at {
    pub const SIGHT_ROWS: usize = 3;
    pub const LEAP: (usize, usize) = (0x18, 30);
    pub const CROUCH: (usize, usize) = (0x270, 12);
    pub const TO_LEAP: (usize, usize) = (0x360, 1);
    pub const RUN: (usize, usize) = (0x374, 8);
    pub const IDLE: (usize, usize) = (0x414, 3);
    pub const WALK: (usize, usize) = (0x450, 11);
    pub const RECOIL_FRONT: (usize, usize) = (0x52C, 18);
    pub const RECOIL_RIGHT: (usize, usize) = (0x694, 18);
    pub const RECOIL_LEFT: (usize, usize) = (0x7FC, 19);
    pub const TO_STUN_JUMP: (usize, usize) = (0x978, 36);
    pub const TO_STUN_RIGHT: (usize, usize) = (0xC48, 30);
    pub const TO_STUN_LEFT: (usize, usize) = (0xEA0, 31);
    pub const STUN_JUMP: (usize, usize) = (0x110C, 12);
    pub const STUN_RIGHT: (usize, usize) = (0x11FC, 9);
    pub const STUN_LEFT: (usize, usize) = (0x12B0, 19);
    pub const DEATH_JUMP: (usize, usize) = (0x142C, 16);
    pub const DEATH_RIGHT: (usize, usize) = (0x156C, 14);
    pub const DEATH_LEFT: (usize, usize) = (0x1684, 14);
}

// ---- The map kinds ---------------------------------------------------------------------------------------------------

fn speed_zones(b: &Bytes, mut at: usize) -> Result<Vec<SpeedZone>, String> {
    let mut zones = Vec::new();
    while b.i8(at)? != -1 {
        b.zero(at + 1, 1, "a speed zone's padding")?;
        zones.push(SpeedZone {
            kind: b.i8(at)?,
            min_x: b.i16(at + 2)?,
            max_x: b.i16(at + 4)?,
            min_z: b.i16(at + 6)?,
            max_z: b.i16(at + 8)?,
        });
        at += SPEED_ZONE_SIZE;
    }
    Ok(zones)
}

fn water_zones(b: &Bytes, mut at: usize) -> Result<Vec<WaterZone>, String> {
    let mut zones = Vec::new();
    while b.u8(at)? != 0 {
        b.zero(at + 1, 1, "a water zone's padding")?;
        zones.push(WaterZone {
            kind: b.u8(at)?,
            surface: b.i16(at + 2)?,
            min_x: b.i16(at + 4)?,
            max_x: b.i16(at + 6)?,
            min_z: b.i16(at + 8)?,
            max_z: b.i16(at + 10)?,
        });
        at += WATER_ZONE_SIZE;
    }
    Ok(zones)
}

fn kinds(b: &Bytes) -> Result<Vec<MapKind>, String> {
    let mut out = Vec::new();
    for kind in 0..KIND_COUNT {
        let k = body_at::KINDS + kind * KIND_SIZE;
        b.zero(k + 7, 1, "a map kind's padding")?;
        // The pointer words only say whether the kind has a list; which list is named above.
        let (water, speed) = (body_at::WATER_ZONES[kind], body_at::SPEED_ZONES[kind]);
        if (b.u32(k + 8)? != 0) != water.is_some() || (b.u32(k + 12)? != 0) != speed.is_some() {
            return Err(format!("map kind {kind}'s zones are not the ones named for it"));
        }
        let tag = b.get(k + 2, 4)?.iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
        out.push(MapKind {
            chunk_models_file: b.i16(k)?,
            tag,
            flags: b.u8(k + 6)?,
            speed_zones: speed.map_or(Ok(Vec::new()), |at| speed_zones(b, at))?,
            water_zones: water.map_or(Ok(Vec::new()), |at| water_zones(b, at))?,
        });
    }
    Ok(out)
}

// ---- A map ----------------------------------------------------------------------------------------------------------

/// The place's file, checked by its size and hash.
fn place_file(d: &Disc, f: &Place) -> Result<Vec<u8>, String> {
    let bytes = d.file(f.path)?;
    let crc = crc32(&bytes);
    if bytes.len() != f.size || crc != f.crc32 {
        return Err(format!(
            "{} is {} bytes with hash {crc:08x}, not the US version 1.1's {} bytes with hash {:08x}",
            f.path,
            bytes.len(),
            f.size,
            f.crc32
        ));
    }
    Ok(bytes)
}

fn event(b: &Bytes, at: usize) -> Result<Event, String> {
    b.zero(at + 7, 1, "an event's padding")?;
    let fields = b.u32(at + 8)?;
    if fields >> 31 != 0 {
        return Err(format!("{}: the event at byte {at} has its top bit set", b.name));
    }
    let start = b.u8(at + 4)?;
    let bits = |from: u32, width: u32| (fields >> from & ((1 << width) - 1)) as u8;
    Ok(Event {
        needed_flag: b.i16(at)?,
        done_flag: b.i16(at + 2)?,
        // The low four bits, signed (-1 ends the table); the high four how it starts.
        trigger: ((start << 4) as i8) >> 4,
        start: start >> 4,
        point: b.u8(at + 5)?,
        needed_item: b.u8(at + 6)?,
        play_state: bits(0, 5),
        parameter: bits(5, 8),
        transition_flags: bits(13, 6),
        sound_pair: bits(19, 5),
        camera_rail: bits(24, 1) != 0,
        map: bits(25, 6),
    })
}

fn point(b: &Bytes, at: usize) -> Result<Point, String> {
    let fields = b.u32(at + 4)?;
    if fields & 0xF000 != 0 {
        return Err(format!("{}: the point at byte {at} has fields the game does not read", b.name));
    }
    Ok(Point {
        x: b.i32(at)?,
        z: b.i32(at + 8)?,
        paper_map: (fields & 0x1F) as u8,
        room_music: (fields >> 5 & 0xF) as u8,
        loading_screen: (fields >> 9 & 7) as u8,
        parameter_0: b.u8(at + 6)?,
        parameter_1: b.u8(at + 7)?,
    })
}

/// The text at `at`, to its closing zero.
/// The byte offset in the file of the word naming the place's table of messages (as a place in the game's memory, the
/// file's own distance from its bytes found by the table itself).
const MESSAGE_TABLE_POINTER: usize = 52;

/// The place's messages: the list the facts name, then the table's entries past them (the game reads a message by its
/// number with no count). The table is found in the file by what it holds: the facts' own offsets, each its text's, at the
/// file's own distance from them. Each entry past the list must point into the file at a text, else the list ends. A
/// place whose table is not found keeps the list.
fn place_messages(b: &Bytes, f: &Place) -> Result<Vec<Message>, String> {
    let word = |i: usize| b.get(i, 4).ok().map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
    let mut places: Vec<usize> = f.messages.to_vec();
    if let Some(table_word) = word(MESSAGE_TABLE_POINTER) {
        let holds_the_list = |at: usize, distance: u32| {
            f.messages.iter().enumerate().all(|(i, &m)| word(at + 4 * i) == Some(distance.wrapping_add(m as u32)))
        };
        let found = (0..b.bytes.len().saturating_sub(4)).step_by(4).find_map(|at| {
            let distance = table_word.wrapping_sub(at as u32);
            holds_the_list(at, distance).then_some((at, distance))
        });
        if let Some((table_at, distance)) = found {
            for i in f.messages.len().. {
                let Some(ptr) = word(table_at + 4 * i) else { break };
                let place = ptr.wrapping_sub(distance) as usize;
                if place >= b.bytes.len() {
                    break;
                }
                places.push(place);
            }
        }
    }
    places.into_iter().map(|at| Ok(Message { text: text(b, at)? })).collect()
}

fn text(b: &Bytes, at: usize) -> Result<Vec<u8>, String> {
    let rest = b.bytes.get(at..).ok_or_else(|| format!("{} has no text at byte {at}", b.name))?;
    let end = rest.iter().position(|&c| c == 0).ok_or_else(|| format!("{}: the text at {at} has no end", b.name))?;
    Ok(rest[..end].to_vec())
}

/// The camera roads from `at`, before the road marking the list's end.
fn camera_roads(b: &Bytes, mut at: usize) -> Result<Vec<CameraRoad>, String> {
    let mut roads = Vec::new();
    loop {
        let road = camera_road(b, at)?;
        if road.flags & ROAD_END != 0 {
            return Ok(roads);
        }
        roads.push(road);
        at += ROAD_SIZE;
    }
}

fn spawn(b: &Bytes, at: usize) -> Result<SpawnPoint, String> {
    let difficulty = b.u8(at + 7)?;
    if difficulty >> 4 != 0 {
        return Err(format!("{}: the spawn point at byte {at} has bits the game does not read", b.name));
    }
    Ok(SpawnPoint {
        x: b.i32(at)?,
        z: b.i32(at + 8)?,
        kind: b.i8(at + 4)?,
        heading: b.u8(at + 5)?,
        flags: b.i8(at + 6)?,
        // The low four bits, signed.
        min_difficulty: ((difficulty << 4) as i8) >> 4,
    })
}

/// The 32 spawn points from `at`.
/// Room for this many collision triggers in a place's header.
const TRIGGER_ROOM: usize = 200;

/// The collision triggers from `at`, before the one marked last: each a word, bit 0 the mark, then its corner's x and
/// z (10 bits each, signed, metres), its size along x and z (4 bits each, metres) and its height (3 bits, half
/// metres).
fn triggers(b: &Bytes, at: usize) -> Result<Vec<Trigger>, String> {
    let mut list = Vec::new();
    for i in 0..TRIGGER_ROOM {
        let at = at + 4 * i;
        let word = b.u32(at)?;
        if word & 1 != 0 {
            return Ok(list);
        }
        let signed = |v: u32| ((v << 22) as i32) >> 22;
        list.push(Trigger {
            x: signed(word >> 1 & 0x3FF),
            z: signed(word >> 11 & 0x3FF),
            size_x: word >> 21 & 0xF,
            size_z: word >> 25 & 0xF,
            height: word >> 29,
        });
    }
    Err(format!("{}: no collision trigger marked last in its {TRIGGER_ROOM}", b.name))
}

fn spawns(b: &Bytes, at: usize) -> Result<Vec<SpawnPoint>, String> {
    (0..SPAWN_POINTS).map(|i| spawn(b, at + i * SPAWN_SIZE)).collect()
}

/// Table `t` of place `place`: each entry's playback as named, and its duration its own, or a speed function's where
/// the table names one for it (and only there).
fn anim_table(b: &Bytes, place: &str, t: &AnimTable) -> Result<Vec<CharacterAnim>, String> {
    let who = t.character;
    if t.playback.len() != t.entries {
        let named = t.playback.len();
        return Err(format!("{place}: {who}'s anim table names {named} playbacks for its {} entries", t.entries));
    }
    if let Some(&(entry, _)) = t.speeds.iter().find(|&&(entry, _)| entry >= t.entries) {
        return Err(format!("{place}: {who}'s anim table names a speed for entry {entry}, past its entries"));
    }
    (0..t.entries)
        .map(|i| {
            let at = t.at + i * ANIM_SIZE;
            let named_speed = t.speeds.iter().any(|&(entry, _)| entry == i);
            match (b.u8(at + 5)? != 0, named_speed) {
                (true, false) => return Err(format!("{place}: {who}'s anim table entry {i} has a variable duration")),
                (false, true) => return Err(format!("{place}: {who}'s anim table entry {i} is not variable")),
                _ => {}
            }
            let (named, word) = (t.playback[i], b.u32(at)?);
            if (named == CharacterAnim::NONE) != (word == 0) {
                let says = if word == 0 { "no playback" } else { "a playback" };
                return Err(format!("{place}: {who}'s anim table entry {i} names {says}, not as its list names it"));
            }
            anim_entry(b, at, named)
        })
        .collect()
}

/// The place's own Harry table `t`: its entries, the next naming no playback; its variable entries his own speed.
fn harry_anims(b: &Bytes, place: &str, t: &AnimTable) -> Result<Vec<CharacterAnim>, String> {
    if b.u32(t.at + t.entries * ANIM_SIZE)? != 0 {
        return Err(format!("{place}: Harry's anim table goes on past its {} entries", t.entries));
    }
    if t.speeds.iter().any(|&(_, speed)| speed != HARRY_SPEED) {
        return Err(format!("{place}: Harry's anim table names a speed other than his own"));
    }
    for i in 0..t.entries {
        harry_played(b, t.at + i * ANIM_SIZE)?;
    }
    anim_table(b, place, t)
}

/// Harry's special animations on place `place`: `count` entries from `at`, none all zero, then the all-zero end
/// entry; at most the 40 the game looks through.
fn special_anims(b: &Bytes, place: &str, (at, count): (usize, usize)) -> Result<Vec<SpecialAnim>, String> {
    if count > SPECIAL_ANIMS_SEARCHED {
        let most = SPECIAL_ANIMS_SEARCHED;
        return Err(format!("{place}: Harry's {count} special animations are more than the {most} searched"));
    }
    b.zero(at + count * SPECIAL_ANIM_SIZE, SPECIAL_ANIM_SIZE, "Harry's special animations' end entry")?;
    (0..count)
        .map(|i| {
            let e = at + i * SPECIAL_ANIM_SIZE;
            let anim = SpecialAnim {
                status: b.i16(e)?,
                stands_for: b.i16(e + 2)?,
                start_keyframe: b.i16(e + 4)?,
                end_keyframe: b.i16(e + 6)?,
            };
            if anim == SpecialAnim::default() {
                return Err(format!("{place}: Harry's special animations end at entry {i}, before their {count}"));
            }
            Ok(anim)
        })
        .collect()
}

/// The header's count at `at`: a halfword, the two bytes after it zero.
fn header_count(b: &Bytes, at: usize, what: &str) -> Result<u16, String> {
    b.zero(at + 2, 2, what)?;
    b.u16(at)
}

/// Whether the place runs its own effect system `what`: the header's word at `word` other than zero, as its facts
/// name it (`values`: where the values its code works in lie, `size` bytes, all zero in the file).
fn has_system(b: &Bytes, place: &str, what: &str, word: usize, values: Option<usize>, size: usize) -> Result<bool, String> {
    if (b.u32(word)? != 0) != values.is_some() {
        return Err(format!("{place}: its {what} is not as its facts name it"));
    }
    if let Some(at) = values {
        b.zero(at, size, what)?;
    }
    Ok(values.is_some())
}

/// The keyframes of shape table `t`, each at its place in the table.
fn shape_table(b: &Bytes, t: ShapeTable) -> Result<Vec<ShapeKeyframe>, String> {
    (0..t.count)
        .map(|i| {
            let at = t.at + i * SHAPE_KEYFRAME_SIZE;
            Ok(ShapeKeyframe {
                top: b.i16(at)?,
                bottom: b.i16(at + 2)?,
                height: b.i16(at + 4)?,
                offset_y: b.i16(at + 6)?,
                radius: b.i16(at + 8)?,
                extent: b.i16(at + 10)?,
                box_offset_x: b.i16(at + 12)?,
                box_offset_z: b.i16(at + 14)?,
                cylinder_offset_x: b.i16(at + 16)?,
                cylinder_offset_z: b.i16(at + 18)?,
            })
        })
        .collect()
}

/// The stalker's shape tables `t`, each read by its name.
fn stalker_shapes(b: &Bytes, t: &StalkerShapeTables) -> Result<StalkerShapes, String> {
    Ok(StalkerShapes {
        base: shape_table(b, t.base)?,
        from_353: shape_table(b, t.from_353)?,
        from_339: shape_table(b, t.from_339)?,
        from_346: shape_table(b, t.from_346)?,
        from_362: shape_table(b, t.from_362)?,
        from_378: shape_table(b, t.from_378)?,
        from_96: shape_table(b, t.from_96)?,
        from_394: shape_table(b, t.from_394)?,
        from_407: shape_table(b, t.from_407)?,
        pose_52: shape_table(b, t.pose_52)?,
        pose_34: shape_table(b, t.pose_34)?,
        pose_36: shape_table(b, t.pose_36)?,
        from_427: shape_table(b, t.from_427)?,
        from_461: shape_table(b, t.from_461)?,
        from_50: shape_table(b, t.from_50)?,
        from_129: shape_table(b, t.from_129)?,
        from_158: shape_table(b, t.from_158)?,
        from_0: shape_table(b, t.from_0)?,
        from_4: shape_table(b, t.from_4)?,
        from_20: shape_table(b, t.from_20)?,
        from_477: shape_table(b, t.from_477)?,
    })
}

/// The Air Screamer's tables `t`, each read at its place.
fn screamer_tables(b: &Bytes, t: &ScreamerTables) -> Result<AirScreamerTables, String> {
    use screamer_at::*;
    type Read<T> = Result<T, String>;
    let rows = |(at, count): (usize, usize), size: usize| (0..count).map(move |i| t.at + at + i * size);
    let reach = |table| -> Read<Vec<ScreamerReach>> {
        rows(table, 4).map(|at| Ok(ScreamerReach { radius: b.u16(at)?, ahead: b.u16(at + 2)? })).collect()
    };
    let shapes = |table| -> Read<Vec<PostureShape>> {
        rows(table, 4).map(|at| Ok(PostureShape { bottom: b.i16(at)?, radius: b.i16(at + 2)? })).collect()
    };
    let sound = |at: usize| -> Read<ScreamerSound> {
        b.zero(at + 3, 1, "an Air Screamer sound's padding")?;
        Ok(ScreamerSound { sound: b.u16(at)?, loudness: b.u8(at + 2)? })
    };
    let (choices_at, choice_rows, choices) = DRAWING_CHOICES;
    let points = |at: usize| -> Result<BonePoints, String> {
        let mut points = Vec::new();
        loop {
            let at = at + points.len() * 8;
            let bone = b.i16(at + 6)?;
            if bone == -1 {
                return Ok(BonePoints { points });
            }
            if points.len() == MOST_POINTS {
                return Err(format!("{}: an Air Screamer point list at {at:#x} runs past {MOST_POINTS} points", b.name));
            }
            points.push(BonePoint { x: b.i16(at)?, y: b.i16(at + 2)?, z: b.i16(at + 4)?, bone });
        }
    };
    let scale = |at: usize| -> Result<[i32; 3], String> {
        b.zero(at + 12, 4, "an Air Screamer scale's fourth word")?;
        b.i32s::<3>(at)
    };
    Ok(AirScreamerTables {
        moves: rows(MOVES, 8).map(|at| Ok(ScreamerMove { target: b.i32(at)?, rate: b.i32(at + 4)? })).collect::<Result<_, String>>()?,
        keyframe_flags: rows(KEYFRAME_FLAGS, 4).map(|at| b.u32(at)).collect::<Result<_, _>>()?,
        sounds: rows(SOUNDS, 4).map(sound).collect::<Result<_, String>>()?,
        sight: rows(SIGHT, 4).map(|at| Ok(ScreamerSight { range: b.u16(at)?, half_arc: b.u16(at + 2)? })).collect::<Result<_, String>>()?,
        hearing_reach: reach(HEARING_REACH)?,
        drawing_reach: reach(DRAWING_REACH)?,
        drawing_choices: (0..choice_rows)
            .map(|row| Ok(ReachChoices { entries: b.get(t.at + choices_at + row * choices, choices)?.to_vec() }))
            .collect::<Result<_, String>>()?,
        bone_points: t.point_lists.iter().map(|&at| points(at)).collect::<Result<_, _>>()?,
        moving_shapes: shapes(MOVING_SHAPES)?,
        resting_shapes: shapes(RESTING_SHAPES)?,
        large_scale: scale(t.large_scale)?,
        small_scale: scale(t.small_scale)?,
        forward_moves: t.forward_moves.map_or(Ok(Vec::new()), |at| b.get(at, 48).map(<[u8]>::to_vec))?,
    })
}

/// The Groaner's tables `t`: its sight by the light, its keyframe tables by name, the copy's own numbers.
fn groaner_tables(b: &Bytes, t: &GroanerFacts) -> Result<GroanerTables, String> {
    use groaner_at::*;
    let table = |(offset, count): (usize, usize)| shape_table(b, ShapeTable { at: t.sight + offset, count });
    let sight = (0..SIGHT_ROWS)
        .map(|row| {
            let at = t.sight + row * 8;
            Ok(GroanerSight { range: b.i32(at)?, range_ahead: b.i32(at + 4)? })
        })
        .collect::<Result<_, String>>()?;
    Ok(GroanerTables {
        sight,
        shapes: GroanerShapes {
            leap: table(LEAP)?,
            crouch: table(CROUCH)?,
            to_leap: table(TO_LEAP)?,
            run: table(RUN)?,
            idle: table(IDLE)?,
            walk: table(WALK)?,
            recoil_front: table(RECOIL_FRONT)?,
            recoil_right: table(RECOIL_RIGHT)?,
            recoil_left: table(RECOIL_LEFT)?,
            to_stun_jump: table(TO_STUN_JUMP)?,
            to_stun_right: table(TO_STUN_RIGHT)?,
            to_stun_left: table(TO_STUN_LEFT)?,
            stun_jump: table(STUN_JUMP)?,
            stun_right: table(STUN_RIGHT)?,
            stun_left: table(STUN_LEFT)?,
            death_jump: table(DEATH_JUMP)?,
            death_right: table(DEATH_RIGHT)?,
            death_left: table(DEATH_LEFT)?,
        },
        notice: t.notice,
        pace_cuts: t.pace_cuts,
    })
}

/// The place's music: its one limits table and its layers' flags, where its facts name them.
fn music(b: &Bytes, f: &Place) -> Result<Music, String> {
    let limits = match f.music_limits {
        Some(at) => b.get(at, MUSIC_LAYERS)?.to_vec(),
        None => Vec::new(),
    };
    let layer_flags = match f.music_flags {
        Some(at) => (0..MUSIC_FLAGS).map(|i| Ok(LayerFlag { flag: b.i16(at + 2 * i)? })).collect::<Result<_, String>>()?,
        None => Vec::new(),
    };
    Ok(Music { limits, layer_flags })
}

fn place(d: &Disc, f: &Place) -> Result<Map, String> {
    let file = place_file(d, f)?;
    let b = Bytes { name: f.path, bytes: &file };

    let mut events = Vec::new();
    let mut at = f.events;
    loop {
        let e = event(&b, at)?;
        if e.trigger == -1 {
            break;
        }
        events.push(e);
        at += EVENT_SIZE;
    }
    let (points_at, point_count) = f.points;
    let points = (0..point_count).map(|i| point(&b, points_at + i * POINT_SIZE)).collect::<Result<Vec<_>, _>>()?;
    if let Some(e) = events.iter().find(|e| e.point as usize >= points.len()) {
        return Err(format!("{}: an event names point {}, past its {} points", f.name, e.point, points.len()));
    }

    let messages = place_messages(&b, f)?;
    let music_limit_tables = f
        .music_limit_tables
        .iter()
        .map(|&at| Ok(LimitTable { limits: b.get(at, MUSIC_LAYERS)?.to_vec() }))
        .collect::<Result<_, String>>()?;
    let rooms = match f.rooms {
        Some(at) => {
            let (min_x, max_x, min_z, max_z) = f.room_bounds;
            let (columns, rows) = ((max_x - min_x) / ROOM_CELL, (max_z - min_z) / ROOM_CELL);
            let cells = (columns * rows) as usize;
            b.zero(at + cells, f.rooms_padding, "the room grid's padding")?;
            RoomGrid { min_x, max_x, min_z, max_z, rows, cells: b.get(at, cells)?.to_vec() }
        }
        None => RoomGrid::default(),
    };
    let music_room_layers = f
        .music_room_layers
        .iter()
        .map(|&(at, count)| Ok(RoomLayers { layers: (0..count).map(|i| b.u16(at + 2 * i)).collect::<Result<_, _>>()? }))
        .collect::<Result<_, String>>()?;
    let named_rooms = match f.named_rooms {
        Some((at, columns, rows)) => NamedRooms { rows, cells: b.get(at, (columns * rows) as usize)?.to_vec() },
        None => NamedRooms::default(),
    };
    let speed = |t: &AnimTable, (entry, speed): (usize, u8)| AnimSpeed { character: t.character.into(), entry: entry as u8, speed };
    let anim_speeds = f.anim_tables.iter().flat_map(|t| t.speeds.iter().map(move |&s| speed(t, s))).collect();
    let spawn_sets = match f.spawn_sets {
        Some((at, count, words)) => (0..count)
            .map(|i| Ok(SpawnSet { points: spawns(&b, at + i * SPAWN_POINTS * SPAWN_SIZE)?, save_word: b.u8(words + i)? }))
            .collect::<Result<_, String>>()?,
        None => Vec::new(),
    };
    Ok(Map {
        name: f.name.into(),
        kind: f.kind,
        song: b.i8(header_at::SONG)?,
        ambience: b.u8(header_at::AMBIENCE)?,
        light_kind: b.i8(header_at::LIGHT_KIND)?,
        weather: b.i8(header_at::WEATHER)?,
        events,
        event_functions: f.event_functions,
        points,
        messages,
        music: music(&b, f)?,
        rooms,
        named_rooms,
        camera_roads: camera_roads(&b, header_at::CAMERA_ROADS)?,
        triggers: triggers(&b, header_at::TRIGGERS)?,
        spawns: spawns(&b, header_at::SPAWNS)?,
        group_kinds: (0..GROUP_KINDS).map(|i| b.i8(header_at::GROUP_KINDS + i)).collect::<Result<_, _>>()?,
        anim_tables: f.anim_tables.iter().map(|t| anim_table(&b, f.name, t)).collect::<Result<_, _>>()?,
        harry_anims: f.harry_anims.as_ref().map_or(Ok(Vec::new()), |t| harry_anims(&b, f.name, t))?,
        harry_special_anims: f.harry_special_anims.map_or(Ok(Vec::new()), |t| special_anims(&b, f.name, t))?,
        stalker_shapes: f.stalker_shapes.map(|t| stalker_shapes(&b, t)).transpose()?,
        effect_slots: header_count(&b, header_at::EFFECT_SLOTS, "the effect slot count's padding")?,
        pool_slots: header_count(&b, header_at::POOL_SLOTS, "the pool count's padding")?,
        anim_characters: f.anim_tables.iter().map(|t| t.character.into()).collect(),
        anim_speeds,
        music_limit_tables,
        music_room_layers,
        fire: has_system(&b, f.name, "fire", header_at::FIRE, f.fire, FIRE_SIZE)?,
        smoke: has_system(&b, f.name, "smoke", header_at::SMOKE, f.smoke, SMOKE_SIZE)?,
        water_drops: has_system(&b, f.name, "water drops", header_at::WATER_DROPS, f.water_drops, WATER_DROPS_SIZE)?,
        spawn_sets,
        air_screamer: f.air_screamer.map(|t| screamer_tables(&b, t)).transpose()?,
        groaner: f.groaner.map(|t| groaner_tables(&b, t)).transpose()?,
        kind_tables: kinds::tables(&b, f.anim_tables)?,
    })
}

/// The record, from the disc's checked BODYPROG and place files.
pub(crate) fn maps(d: &Disc) -> Result<Maps, String> {
    let body = program_file(&d.state, BODYPROG)?;
    let kinds = kinds(&Bytes { name: BODYPROG, bytes: &body })?;
    let maps = PLACES.iter().map(|f| place(d, f)).collect::<Result<_, _>>()?;
    Ok(Maps { kinds, maps })
}

pub fn convert(d: &Disc, data: &Path) -> Result<(), String> {
    let mut m = maps(d)?;
    write_record(data, Maps::NAME, &mut m).map_err(|e| format!("the maps' record: {e}"))
}
