// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The 3D tables, converted once (decisions FEEL, LIGHT): the record `tables3d/tables3d` (game::records::tables3d),
//! the game's own values read from BODYPROG once the file is checked by its size and hash, each table at its byte
//! offset in the file (a fact of the file's layout, named per table below). Only values are kept: no pointer is
//! followed; where the game reached a list through a pointer (a character kind's bound points), the list's own byte
//! offset in the file is named here with the kinds that use it; where the game linked a record to a list's entry (a
//! glow kind's first quad), the entry is named here beside the table. Bytes the game never reads as values (padding, the
//! colours' fourth byte) are checked to be zero, so nothing is lost. Harry's base anim table names each entry's playback,
//! and its variable entries' speed, by a function of the game's code: the converter never reads those words; the
//! playbacks are a list named beside the table's offset and the variable entries a list of their own (decision
//! HARRYANIMS), true of exactly the file the size and hash check passed. Harry's keyframe tables are six tables one
//! after another, each kept apart at its own length; the attack kinds' word at byte 20 names the same place in every
//! entry and is never read as a value: it is checked equal across the entries and not kept (decision HARRYTABLES).
//!
//! The footsteps hold no table in the program files: their sounds, pitches, volumes and keyframes are the game's code
//! (game/src/harry/sounds.rs), as are Harry's speeds.

use std::path::Path;

use engine::named::write_record;
use game::records::maps::{CameraRoad, CharacterAnim, RoadArea};
use game::records::tables3d::{
    AttackKeyframes, AttackKind, BloodPools, BoundPoint, CameraTables, CharacterKind, GlowKind, GlowNormal, GlowQuad, GlowTables,
    HarryKeyframes, LightTables, Movement, NoNearRoad, Preset, PresetPair, Tables3d, Turning, WeaponInfo,
};

use crate::Disc;
use crate::disc::program_file;

const BODYPROG: &str = "1ST/BODYPROG.BIN";

/// BODYPROG's tables, by byte offset in the file.
mod at {
    /// The automatic camera's turning, the turning from the subject's eyes (each two words and two halfwords), the
    /// automatic camera's movement (four words).
    pub const AUTO_TURN: usize = 0x8_B158;
    pub const SELF_VIEW_TURN: usize = 0x8_B164;
    pub const AUTO_MOVE: usize = 0x8_B170;
    /// The radii kept clear (9 words) and the settling pitches (5 words).
    pub const CLEAR_RADII: usize = 0x8_B180;
    pub const SETTLE_PITCHES: usize = 0x5F80;
    /// The road list of a map with no roads: two roads of 24 bytes, the second the list's end.
    pub const NO_ROADS: usize = 0x8_43E4;
    /// The near road chosen when none is near (36 bytes: a pointer word to its road, the axis, the priority, two zero
    /// bytes, the distance, the way back x and z, the road box, the switch box).
    pub const NO_NEAR_ROAD: usize = 0x8_B134;
    /// The light presets: 21 of 44 bytes.
    pub const PRESETS: usize = 0x8_486C;
    /// The preset pairs: 10 of 4 bytes (off, on, two zero bytes).
    pub const PRESET_PAIRS: usize = 0x8_5420;
    /// The spotlight's view distances (5 words), the fall-off shape (3 words), the fog curve (17 words).
    pub const SPOT_DISTANCES: usize = 0x8_5454;
    pub const FALLOFF_SHAPE: usize = 0x8_9654;
    pub const FOG_CURVE: usize = 0x8_9660;
    /// The character kinds: 45 of 16 bytes (animation, model and texture files, scale and blend, a pointer word to
    /// the bound points, the camera's anchor and offset, two zero bytes).
    pub const CHARACTERS: usize = 0x8_459C;
    /// The bound points' two lists (each point x, y, z and bone, 16 bits each; a list ends at bone -1), with the
    /// character kinds whose pointer word names each.
    pub const BOUND_POINTS: [(usize, &[usize]); 2] = [(0x8_4544, &[12]), (0x8_4554, &[2, 3])];
    /// The glows' quads: 26 of 28 bytes (rise, distance, angle, half width, height; the rest zero, the game's own
    /// working space).
    pub const GLOW_QUADS: usize = 0x8_96A4;
    /// The glows' kinds: 3 of 12 bytes (a link word to the kind's first quad, the count, a zero byte, the light's rise,
    /// the texels left, top, right, bottom), and each kind's first quad, by kind (kinds 0, 1, 2: quads 1-3, 0-11 and
    /// 12-16). The link word is never read.
    pub const GLOW_KINDS: usize = 0x8_997C;
    pub const GLOW_FIRST_QUADS: [u8; 3] = [1, 0, 12];
    /// The glows' normals: 4 of 8 bytes (x, y, z, a zero halfword).
    pub const GLOW_NORMALS: usize = 0x8_99A0;
    /// Harry's base anim table: his statuses 0-55, 16 bytes each (see `ANIM_SIZE`), then an entry all zero ending it;
    /// each entry's playback (`CharacterAnim::ONCE`, `LOOP`, `BLEND_LINEAR`), found once from the file, its count the
    /// table's; and the entries whose duration is Harry's speed function.
    pub const HARRY_ANIMS: usize = 0x8_A6C8;
    pub const HARRY_ANIM_PLAYBACK: [u8; 56] = {
        use game::records::maps::CharacterAnim as A;
        const B: u8 = A::BLEND_LINEAR;
        const L: u8 = A::LOOP;
        const O: u8 = A::ONCE;
        [
            B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, L, B, O, B, O, B, O, B, L, B, L, B, O, B, O, B, O, B, L,
            B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, O, B, L, B, L,
        ]
    };
    pub const HARRY_SPEED_ENTRIES: [usize; 4] = [5, 7, 9, 55];
    /// Harry's keyframe tables: 408 halfwords, the six tables in this order, each its count of halfwords (the two fall
    /// boxes 39 rows of two: the box's top, its offset).
    pub const HARRY_KEYFRAMES: usize = 0x8_A37C;
    pub const HARRY_KEYFRAME_HALFWORDS: usize = 408;
    pub const FALL_BOX_ROWS: usize = 39;
    pub const KICK_REACH: usize = 28;
    pub const STOMP_REACH: usize = 18;
    pub const DYING_SHIFT: usize = 198;
    pub const PINNED_SHIFT: usize = 8;
    /// The attack kinds: 70 of 24 bytes (reach, near reach and damage, 16 bits each; two signed bytes; the shots, rays
    /// per shot, spread and sectors, a byte each; the push, 16 bits; the hit window's start and length, how it hurts,
    /// the hurt sound's pick, the sound group, a byte each; a zero byte; a word naming the same place in every entry).
    pub const ATTACK_KINDS: usize = 0x8_8968;
    pub const ATTACK_KIND_COUNT: usize = 70;
    /// The weapons' infos: 11 of 12 bytes (the attack's, the reload's and an empty weapon's sounds, 16 bits each; the
    /// lowering's, the attack's and the held attack's animations, the reload's sound keyframe, the keyframe entries, a
    /// byte each; a zero byte).
    pub const WEAPON_INFOS: usize = 0x8_B094;
    pub const WEAPON_INFO_COUNT: usize = 11;
    /// Every weapon's anim entries: 150 of `ANIM_SIZE` bytes, 20 a weapon (the Hyper Blaster's last two past the
    /// table). Their playback, found once from the file: the even entries `BLEND_LINEAR`, the odd ones `ONCE` but the
    /// two named here, `LOOP`. None is variable.
    pub const WEAPON_ANIMS: usize = 0x4034;
    pub const WEAPON_ANIM_COUNT: usize = 150;
    pub const WEAPON_ANIM_LOOPS: [usize; 2] = [63, 77];
    /// Every weapon's keyframe entries: 76 of 8 bytes (four bytes the game never reads, kept; the first and last
    /// keyframes, 16 bits each).
    pub const WEAPON_KEYFRAMES: usize = 0x4994;
    pub const WEAPON_KEYFRAME_COUNT: usize = 76;
    /// The sectors' angles: 16 halfwords.
    pub const SECTOR_ANGLES: usize = 0x8_B1BC;
    /// A dying character's blood pools: where each animation's spots begin (18), the spots (34, each 4 values of 16 bits), each
    /// animation's size (16 bytes).
    pub const BLOOD_POOL_STARTS: usize = 0x8_9A6C;
    pub const BLOOD_POOL_START_COUNT: usize = 18;
    pub const BLOOD_POOL_SPOTS: usize = 0x8_9A90;
    pub const BLOOD_POOL_SPOT_COUNT: usize = 34;
    pub const BLOOD_POOL_SIZES: usize = 0x8_9BA0;
    pub const BLOOD_POOL_SIZE_COUNT: usize = 16;
    pub const SECTOR_ANGLE_COUNT: usize = 16;
}

const PRESET_COUNT: usize = 21;
const PRESET_SIZE: usize = 44;
const PRESET_PAIR_COUNT: usize = 10;
const CHARACTER_COUNT: usize = 45;
const CHARACTER_SIZE: usize = 16;
const GLOW_QUAD_COUNT: usize = 26;
const GLOW_QUAD_SIZE: usize = 28;
const GLOW_KIND_SIZE: usize = 12;
const GLOW_NORMAL_COUNT: usize = 4;
const ATTACK_KIND_SIZE: usize = 24;
const WEAPON_INFO_SIZE: usize = 12;
const WEAPON_KEYFRAME_SIZE: usize = 8;
/// An anim table's entry: the playback word, the status, whether the duration is variable, the link status, a zero
/// byte, the duration (or, where variable, the speed function's word), the start and end keyframes.
pub(crate) const ANIM_SIZE: usize = 16;

// ---- Reading -------------------------------------------------------------------------------------------------------

/// A checked file's bytes, read by byte offset (little-endian).
pub(crate) struct Bytes<'a> {
    pub(crate) name: &'static str,
    pub(crate) bytes: &'a [u8],
}

impl Bytes<'_> {
    pub(crate) fn get(&self, at: usize, len: usize) -> Result<&[u8], String> {
        self.bytes.get(at..at + len).ok_or_else(|| format!("{} is too short for a table at byte {at}", self.name))
    }

    pub(crate) fn u8(&self, at: usize) -> Result<u8, String> {
        Ok(self.get(at, 1)?[0])
    }

    pub(crate) fn i8(&self, at: usize) -> Result<i8, String> {
        Ok(self.u8(at)? as i8)
    }

    pub(crate) fn u16(&self, at: usize) -> Result<u16, String> {
        let b = self.get(at, 2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub(crate) fn i16(&self, at: usize) -> Result<i16, String> {
        Ok(self.u16(at)? as i16)
    }

    pub(crate) fn u32(&self, at: usize) -> Result<u32, String> {
        let b = self.get(at, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub(crate) fn i32(&self, at: usize) -> Result<i32, String> {
        Ok(self.u32(at)? as i32)
    }

    pub(crate) fn i32s<const N: usize>(&self, at: usize) -> Result<[i32; N], String> {
        let mut out = [0; N];
        for (i, v) in out.iter_mut().enumerate() {
            *v = self.i32(at + 4 * i)?;
        }
        Ok(out)
    }

    /// Refuses a byte the game never reads as a value that is not zero (the conversion would lose it).
    pub(crate) fn zero(&self, at: usize, len: usize, what: &str) -> Result<(), String> {
        if self.get(at, len)?.iter().any(|&b| b != 0) {
            return Err(format!("{}: {what} at byte {at} is not zero", self.name));
        }
        Ok(())
    }
}

/// A colour's red, green and blue at `at`; its fourth byte must be zero.
fn colour(b: &Bytes, at: usize) -> Result<[u8; 3], String> {
    b.zero(at + 3, 1, "a colour's fourth byte")?;
    let c = b.get(at, 3)?;
    Ok([c[0], c[1], c[2]])
}

fn turning(b: &Bytes, at: usize) -> Result<Turning, String> {
    Ok(Turning { accel_x: b.i32(at)?, accel_y: b.i32(at + 4)?, max_speed_x: b.i16(at + 8)?, max_speed_y: b.i16(at + 10)? })
}

/// The size of a camera road, and the flag marking a road list's end.
pub(crate) const ROAD_SIZE: usize = 24;
pub(crate) const ROAD_END: u8 = 1;

/// A road's box at `at` (16ths of a metre).
fn road_area(b: &Bytes, at: usize) -> Result<RoadArea, String> {
    Ok(RoadArea { min_x: b.i16(at)?, max_x: b.i16(at + 2)?, min_z: b.i16(at + 4)?, max_z: b.i16(at + 6)? })
}

/// The camera road at `at`: its switch box and box, then its values unpacked from the file's two words (every bit of
/// both is a value).
pub(crate) fn camera_road(b: &Bytes, at: usize) -> Result<CameraRoad, String> {
    let (packed, look) = (b.u32(at + 16)?, b.u32(at + 20)?);
    Ok(CameraRoad {
        switch_area: road_area(b, at)?,
        area: road_area(b, at + 8)?,
        flags: packed as u8,
        size: (packed >> 8 & 3) as u8,
        kind: (packed >> 10 & 7) as u8,
        height_mode: (packed >> 13 & 7) as u8,
        max_y: (packed >> 16) as i8,
        min_y: (packed >> 24) as i8,
        look_height: look as i8,
        lens_flare: (look >> 8 & 0xF) as u8,
        // Bits 12 to 15, signed.
        mode: ((look >> 8) as u8 as i8) >> 4,
        angle_x: (look >> 16) as i8,
        angle_y: (look >> 24) as i8,
    })
}

fn no_roads(b: &Bytes) -> Result<CameraRoad, String> {
    let road = camera_road(b, at::NO_ROADS)?;
    if road.flags & ROAD_END != 0 || camera_road(b, at::NO_ROADS + ROAD_SIZE)?.flags & ROAD_END == 0 {
        return Err(format!("{}: the road list of a map with no roads is not one road and the end", b.name));
    }
    Ok(road)
}

fn no_near_road(b: &Bytes) -> Result<NoNearRoad, String> {
    let n = at::NO_NEAR_ROAD;
    // The pointer word names its road, the no-roads road, which the camera knows by meaning.
    if b.u32(n)? == 0 {
        return Err(format!("{}: the near road chosen when none is near names no road", b.name));
    }
    b.zero(n + 6, 2, "the no-near road's padding")?;
    Ok(NoNearRoad {
        axis: b.u8(n + 4)?,
        priority: b.u8(n + 5)?,
        distance: b.i32(n + 8)?,
        back_x: b.i32(n + 12)?,
        back_z: b.i32(n + 16)?,
        area: road_area(b, n + 20)?,
        switch_area: road_area(b, n + 28)?,
    })
}

fn camera(b: &Bytes) -> Result<CameraTables, String> {
    let m = at::AUTO_MOVE;
    Ok(CameraTables {
        auto_move: Movement {
            accel_xz: b.i32(m)?,
            accel_y: b.i32(m + 4)?,
            max_speed_xz: b.i32(m + 8)?,
            max_speed_y: b.i32(m + 12)?,
        },
        auto_turn: turning(b, at::AUTO_TURN)?,
        self_view_turn: turning(b, at::SELF_VIEW_TURN)?,
        clear_radii: b.i32s(at::CLEAR_RADII)?,
        settle_pitches: b.i32s(at::SETTLE_PITCHES)?,
        no_roads: no_roads(b)?,
        no_near_road: no_near_road(b)?,
    })
}

fn preset(b: &Bytes, at: usize) -> Result<Preset, String> {
    b.zero(at + 3, 1, "a preset's fourth byte")?;
    b.zero(at + 15, 1, "a preset's padding")?;
    b.zero(at + 41, 3, "a preset's padding")?;
    Ok(Preset {
        flags: b.u8(at)?,
        darkness: b.u8(at + 1)?,
        light_kind: b.u8(at + 2)?,
        spotlight: b.i16(at + 4)?,
        world_light: b.i16(at + 6)?,
        world_tint: [b.i16(at + 8)?, b.i16(at + 10)?, b.i16(at + 12)?],
        fog_mode: b.u8(at + 14)?,
        fog_distance: b.i32(at + 16)?,
        fog_colour: colour(b, at + 20)?,
        tint_overlap: b.u8(at + 24)?,
        light_tint: colour(b, at + 25)?,
        tint: colour(b, at + 29)?,
        particle_colours: [colour(b, at + 33)?, colour(b, at + 37)?],
    })
}

fn light(b: &Bytes) -> Result<LightTables, String> {
    let presets = (0..PRESET_COUNT).map(|i| preset(b, at::PRESETS + i * PRESET_SIZE)).collect::<Result<_, _>>()?;
    let mut preset_pairs = Vec::new();
    for i in 0..PRESET_PAIR_COUNT {
        let p = at::PRESET_PAIRS + 4 * i;
        b.zero(p + 2, 2, "a preset pair's padding")?;
        preset_pairs.push(PresetPair { off: b.u8(p)?, on: b.u8(p + 1)? });
    }
    Ok(LightTables {
        presets,
        preset_pairs,
        spot_distances: b.i32s(at::SPOT_DISTANCES)?,
        falloff_shape: b.i32s(at::FALLOFF_SHAPE)?,
        fog_curve: b.i32s(at::FOG_CURVE)?,
    })
}

/// The bound points of the list at `at`, to its end (bone -1).
fn bound_points(b: &Bytes, mut at: usize) -> Result<Vec<BoundPoint>, String> {
    let mut points = Vec::new();
    loop {
        let point = BoundPoint { x: b.i16(at)?, y: b.i16(at + 2)?, z: b.i16(at + 4)?, bone: b.i16(at + 6)? };
        if point.bone == -1 {
            return Ok(points);
        }
        points.push(point);
        at += 8;
    }
}

fn characters(b: &Bytes) -> Result<Vec<CharacterKind>, String> {
    let mut out = Vec::new();
    for kind in 0..CHARACTER_COUNT {
        let c = at::CHARACTERS + kind * CHARACTER_SIZE;
        b.zero(c + 14, 2, "a character kind's padding")?;
        let list = at::BOUND_POINTS.iter().find(|(_, kinds)| kinds.contains(&kind));
        // The pointer word only says whether the kind has bound points; which list is named above.
        if (b.u32(c + 8)? != 0) != list.is_some() {
            return Err(format!("character kind {kind}'s bound points are not the ones named for it"));
        }
        let (scale_blend, camera) = (b.u16(c + 6)?, b.u16(c + 12)?);
        out.push(CharacterKind {
            animation_file: b.i16(c)?,
            model_file: b.i16(c + 2)?,
            texture_file: b.i16(c + 4)?,
            scale: scale_blend & 0x3FF,
            blend: (scale_blend >> 10) as u8,
            camera_anchor: (camera & 3) as u8,
            camera_offset_y: camera as i16 >> 2,
            bound_points: match list {
                Some(&(at, _)) => bound_points(b, at)?,
                None => Vec::new(),
            },
        });
    }
    Ok(out)
}

fn glows(b: &Bytes) -> Result<GlowTables, String> {
    let mut quads = Vec::new();
    for i in 0..GLOW_QUAD_COUNT {
        let q = at::GLOW_QUADS + i * GLOW_QUAD_SIZE;
        b.zero(q + 10, GLOW_QUAD_SIZE - 10, "a glow quad's working space")?;
        quads.push(GlowQuad {
            rise: b.i16(q)?,
            distance: b.i16(q + 2)?,
            angle: b.i16(q + 4)?,
            half_width: b.i16(q + 6)?,
            height: b.i16(q + 8)?,
        });
    }
    let mut kinds = Vec::new();
    for (kind, &first_quad) in at::GLOW_FIRST_QUADS.iter().enumerate() {
        let k = at::GLOW_KINDS + kind * GLOW_KIND_SIZE;
        b.zero(k + 5, 1, "a glow kind's padding")?;
        let count = b.u8(k + 4)?;
        if first_quad as usize + count as usize > GLOW_QUAD_COUNT {
            return Err(format!("{}: glow kind {kind}'s quads run past the quads' table", b.name));
        }
        kinds.push(GlowKind {
            first_quad,
            count,
            light_rise: b.i16(k + 6)?,
            left: b.u8(k + 8)?,
            top: b.u8(k + 9)?,
            right: b.u8(k + 10)?,
            bottom: b.u8(k + 11)?,
        });
    }
    let mut normals = Vec::new();
    for i in 0..GLOW_NORMAL_COUNT {
        let n = at::GLOW_NORMALS + 8 * i;
        b.zero(n + 6, 2, "a glow normal's padding")?;
        normals.push(GlowNormal { x: b.i16(n)?, y: b.i16(n + 2)?, z: b.i16(n + 4)? });
    }
    Ok(GlowTables { quads, kinds, normals })
}

/// Harry's anim entry at `at` names a playback function (his tables end at the first that names none): the word is
/// never read as a value, only checked not to be zero.
pub(crate) fn harry_played(b: &Bytes, at: usize) -> Result<(), String> {
    if b.u32(at)? == 0 {
        return Err(format!("{}: Harry's anim entry at byte {at} names no playback", b.name));
    }
    Ok(())
}

/// The anim entry at `at` played by `playback`: the playback word is never read; where variable (byte 5), the
/// duration word names the speed function and is not read: duration 0.
pub(crate) fn anim_entry(b: &Bytes, at: usize, playback: u8) -> Result<CharacterAnim, String> {
    b.zero(at + 7, 1, "an anim entry's padding")?;
    let variable = b.u8(at + 5)? != 0;
    Ok(CharacterAnim {
        playback,
        status: b.u8(at + 4)?,
        link_status: b.u8(at + 6)?,
        variable,
        duration: if variable { 0 } else { b.i32(at + 8)? },
        start_keyframe: b.i16(at + 12)?,
        end_keyframe: b.i16(at + 14)?,
    })
}

/// Harry's base table: its named entries, the end entry zero; a variable entry other than those named for Harry's
/// speed stops the conversion.
fn harry_anims(b: &Bytes) -> Result<Vec<CharacterAnim>, String> {
    let count = at::HARRY_ANIM_PLAYBACK.len();
    b.zero(at::HARRY_ANIMS + count * ANIM_SIZE, ANIM_SIZE, "Harry's anim table's end entry")?;
    (0..count)
        .map(|i| {
            let at = at::HARRY_ANIMS + i * ANIM_SIZE;
            harry_played(b, at)?;
            let entry = anim_entry(b, at, at::HARRY_ANIM_PLAYBACK[i])?;
            match (entry.variable, at::HARRY_SPEED_ENTRIES.contains(&i)) {
                (true, false) => Err(format!("{}: Harry's anim table entry {i} has a variable duration", b.name)),
                (false, true) => Err(format!("{}: Harry's anim table entry {i} is not variable", b.name)),
                _ => Ok(entry),
            }
        })
        .collect()
}

/// Harry's keyframe tables: the six tables' counts are checked to make the 408 halfwords, then each is read at its
/// place in the run.
fn harry_keyframes(b: &Bytes) -> Result<HarryKeyframes, String> {
    let boxes = 2 * at::FALL_BOX_ROWS;
    let counts = [boxes, boxes, at::KICK_REACH, at::STOMP_REACH, at::DYING_SHIFT, at::PINNED_SHIFT];
    if counts.iter().sum::<usize>() != at::HARRY_KEYFRAME_HALFWORDS {
        let all = at::HARRY_KEYFRAME_HALFWORDS;
        return Err(format!("{}: Harry's keyframe tables are not its {all} halfwords", b.name));
    }
    let mut next = at::HARRY_KEYFRAMES;
    let mut table = |count: usize| -> Result<Vec<i16>, String> {
        let list = (0..count).map(|i| b.i16(next + 2 * i)).collect::<Result<Vec<_>, _>>()?;
        next += 2 * count;
        Ok(list)
    };
    let mut fall_box = || -> Result<Vec<(i16, i16)>, String> {
        Ok(table(boxes)?.chunks(2).map(|row| (row[0], row[1])).collect())
    };
    let fall_forward_box = fall_box()?;
    let fall_backward_box = fall_box()?;
    Ok(HarryKeyframes {
        fall_forward_box,
        fall_backward_box,
        kick_reach: table(at::KICK_REACH)?,
        stomp_reach: table(at::STOMP_REACH)?,
        dying_shift: table(at::DYING_SHIFT)?,
        pinned_shift: table(at::PINNED_SHIFT)?,
    })
}

/// The attack kinds: each field by what it is; the word at byte 20 is checked the same in every entry and not kept. A
/// blow's three sizes (the disc's 16-bit values at bytes 6, 8 and 10) share their bytes with a gun's interval (6) and
/// its counts (8-11); each meaning is kept as its own value.
fn attack_kinds(b: &Bytes) -> Result<Vec<AttackKind>, String> {
    let same = b.u32(at::ATTACK_KINDS + 20)?;
    (0..at::ATTACK_KIND_COUNT)
        .map(|i| {
            let k = at::ATTACK_KINDS + i * ATTACK_KIND_SIZE;
            b.zero(k + 19, 1, "an attack kind's padding")?;
            if b.u32(k + 20)? != same {
                return Err(format!("{}: attack kind {i}'s word at byte 20 is not the same as the others'", b.name));
            }
            Ok(AttackKind {
                reach: b.u16(k)?,
                near_reach: b.i16(k + 2)?,
                damage: b.u16(k + 4)?,
                least_size: [b.u16(k + 6)?, b.u16(k + 8)?, b.u16(k + 10)?],
                shot_interval: b.u16(k + 6)?,
                shots: b.u8(k + 8)?,
                rays_per_shot: b.u8(k + 9)?,
                spread: b.u8(k + 10)?,
                sectors: b.u8(k + 11)?,
                push: b.u16(k + 12)?,
                hit_start: b.u8(k + 14)?,
                hit_length: b.u8(k + 15)?,
                hurt_kind: b.u8(k + 16)?,
                hurt_sound: b.u8(k + 17)?,
                sound_group: b.u8(k + 18)?,
            })
        })
        .collect()
}

/// The weapons' infos; each one's last byte must be zero.
fn weapon_infos(b: &Bytes) -> Result<Vec<WeaponInfo>, String> {
    (0..at::WEAPON_INFO_COUNT)
        .map(|i| {
            let w = at::WEAPON_INFOS + i * WEAPON_INFO_SIZE;
            b.zero(w + 11, 1, "a weapon info's padding")?;
            Ok(WeaponInfo {
                attack_sound: b.i16(w)?,
                reload_sound: b.i16(w + 2)?,
                empty_sound: b.i16(w + 4)?,
                anim_stop_aiming: b.u8(w + 6)?,
                anim_attack: b.u8(w + 7)?,
                anim_attack_hold: b.u8(w + 8)?,
                reload_keyframe: b.u8(w + 9)?,
                entries: b.u8(w + 10)?,
            })
        })
        .collect()
}

/// The playback of weapon anim entry `i` (see `at::WEAPON_ANIMS`).
fn weapon_playback(i: usize) -> u8 {
    if at::WEAPON_ANIM_LOOPS.contains(&i) {
        CharacterAnim::LOOP
    } else if i % 2 == 0 {
        CharacterAnim::BLEND_LINEAR
    } else {
        CharacterAnim::ONCE
    }
}

/// Every weapon's anim entries, each naming a playback; a variable one stops the conversion.
fn weapon_anims(b: &Bytes) -> Result<Vec<CharacterAnim>, String> {
    (0..at::WEAPON_ANIM_COUNT)
        .map(|i| {
            let at = at::WEAPON_ANIMS + i * ANIM_SIZE;
            harry_played(b, at)?;
            let entry = anim_entry(b, at, weapon_playback(i))?;
            if entry.variable {
                return Err(format!("{}: weapon anim entry {i} has a variable duration", b.name));
            }
            Ok(entry)
        })
        .collect()
}

/// Every weapon's keyframe entries.
fn weapon_keyframes(b: &Bytes) -> Result<Vec<AttackKeyframes>, String> {
    (0..at::WEAPON_KEYFRAME_COUNT)
        .map(|i| {
            let k = at::WEAPON_KEYFRAMES + i * WEAPON_KEYFRAME_SIZE;
            let u = b.get(k, 4)?;
            Ok(AttackKeyframes { unread: [u[0], u[1], u[2], u[3]], first: b.i16(k + 4)?, last: b.i16(k + 6)? })
        })
        .collect()
}

/// The record, from the disc's checked BODYPROG.
pub(crate) fn tables3d(d: &Disc) -> Result<Tables3d, String> {
    let body = program_file(&d.state, BODYPROG)?;
    let b = Bytes { name: BODYPROG, bytes: &body };
    Ok(Tables3d {
        camera: camera(&b)?,
        light: light(&b)?,
        characters: characters(&b)?,
        glows: glows(&b)?,
        harry_anims: harry_anims(&b)?,
        harry_keyframes: harry_keyframes(&b)?,
        attack_kinds: attack_kinds(&b)?,
        weapon_infos: weapon_infos(&b)?,
        weapon_anims: weapon_anims(&b)?,
        weapon_keyframes: weapon_keyframes(&b)?,
        sector_angles: (0..at::SECTOR_ANGLE_COUNT).map(|i| b.i16(at::SECTOR_ANGLES + 2 * i)).collect::<Result<_, _>>()?,
        blood_pools: BloodPools {
            starts: (0..at::BLOOD_POOL_START_COUNT).map(|i| b.i16(at::BLOOD_POOL_STARTS + 2 * i)).collect::<Result<_, _>>()?,
            spots: (0..at::BLOOD_POOL_SPOT_COUNT)
                .map(|i| {
                    let at = at::BLOOD_POOL_SPOTS + 8 * i;
                    Ok([b.i16(at)?, b.i16(at + 2)?, b.i16(at + 4)?, b.i16(at + 6)?])
                })
                .collect::<Result<_, String>>()?,
            sizes: (0..at::BLOOD_POOL_SIZE_COUNT).map(|i| b.u8(at::BLOOD_POOL_SIZES + i)).collect::<Result<_, _>>()?,
        },
    })
}

pub fn convert(d: &Disc, data: &Path) -> Result<(), String> {
    let mut t = tables3d(d)?;
    write_record(data, Tables3d::NAME, &mut t).map_err(|e| format!("the 3D tables' record: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::test_disc;

    #[test]
    fn camera_constants() {
        let t = tables3d(&test_disc()).unwrap();
        let c = &t.camera;
        assert_eq!(c.auto_move, Movement { accel_xz: 40960, accel_y: 12288, max_speed_xz: 24576, max_speed_y: 8192 });
        assert_eq!(c.auto_turn, Turning { accel_x: 4915, accel_y: 9011, max_speed_x: 901, max_speed_y: 2867 });
        assert_eq!(c.self_view_turn, Turning { accel_x: 6881, accel_y: 12615, max_speed_x: 1802, max_speed_y: 5734 });
        assert_eq!(c.clear_radii[..8], [16384, 16384, 15155, 13107, 11059, 9420, 7782, 6144]);
        assert_eq!(c.settle_pitches, [0, 170, 682, 1251, 1251]);
    }

    #[test]
    fn fallback_roads() {
        let c = tables3d(&test_disc()).unwrap().camera;
        // Both boxes 7680 sixteenths of a metre each way (480 metres), wide, a road, chase.
        let all = RoadArea { min_x: -7680, max_x: 7680, min_z: -7680, max_z: 7680 };
        let r = &c.no_roads;
        assert_eq!((r.switch_area, r.area), (all, all));
        assert_eq!((r.flags, r.size, r.kind, r.height_mode), (0, 2, 0, 3));
        assert_eq!((r.max_y, r.min_y, r.look_height, r.lens_flare), (96, -96, 8, 1));
        assert_eq!((r.mode, r.angle_x, r.angle_y), (0, 0, 0));
        let n = &c.no_near_road;
        assert_eq!((n.axis, n.priority, n.distance, n.back_x, n.back_z), (0, 0, 0, 0, 0));
        assert_eq!((n.area, n.switch_area), (all, all));
    }

    #[test]
    fn light_and_fog() {
        let l = tables3d(&test_disc()).unwrap().light;
        assert_eq!(l.fog_curve, [0, 0, 38, 76, 94, 112, 133, 153, 176, 189, 209, 220, 230, 240, 245, 250, 255]);
        assert_eq!(l.spot_distances, [7168, 24576, 38912, 51200, 61440]);
        assert_eq!(l.falloff_shape, [0, 204, -311]);
        assert_eq!(l.presets.len(), 21);
        assert_eq!(l.presets[0].fog_distance, 0x6_4000);
        assert_eq!(l.presets[0].fog_colour, [60, 60, 68]);
        assert_eq!(l.presets[5].tint_overlap, 1);
        assert_eq!(l.presets[5].light_tint, [24, 16, 32]);
        assert_eq!(l.presets[5].tint, [85, 75, 75]);
        let pairs: Vec<(u8, u8)> = l.preset_pairs.iter().map(|p| (p.off, p.on)).collect();
        assert_eq!(pairs, [(1, 1), (2, 2), (6, 3), (7, 4), (6, 10), (6, 5), (9, 9), (6, 6), (3, 3), (5, 5)]);
    }

    #[test]
    fn character_kinds() {
        let c = tables3d(&test_disc()).unwrap().characters;
        assert_eq!(c.len(), 45);
        // Harry: animations 58, model 1422, texture 1423, scale 64.
        let harry = &c[1];
        assert_eq!((harry.animation_file, harry.model_file, harry.texture_file), (58, 1422, 1423));
        assert_eq!((harry.scale, harry.blend), (64, 1));
        assert!(harry.bound_points.is_empty());
        assert_eq!(c[12].bound_points, [BoundPoint { x: 0, y: 35, z: 35, bone: 3 }]);
        assert_eq!(c[2].bound_points, c[3].bound_points);
        assert_eq!(c[2].bound_points.len(), 8);
        assert_eq!(c[17].texture_file, -1);
    }

    #[test]
    fn glow_tables() {
        let g = tables3d(&test_disc()).unwrap().glows;
        assert_eq!(g.quads.len(), 26);
        assert_eq!(g.quads[0], GlowQuad { rise: 89, distance: 102, angle: 1820, half_width: 542, height: 387 });
        assert!(g.quads[17..].iter().all(|q| *q == GlowQuad::default()));
        assert!(g.quads[..17].iter().all(|q| q.half_width != 0 && q.height != 0));
        let runs: Vec<(u8, u8)> = g.kinds.iter().map(|k| (k.first_quad, k.count)).collect();
        assert_eq!(runs, [(1, 3), (0, 12), (12, 5)]);
        let k = &g.kinds[1];
        assert_eq!((k.light_rise, k.left, k.top, k.right, k.bottom), (0, 0, 128, 63, 191));
        assert_eq!(g.kinds[2].light_rise, -153);
        assert_eq!(g.normals.len(), 4);
        assert_eq!(g.normals[0], GlowNormal { x: 0, y: 2908, z: 2908 });
    }

    #[test]
    fn harry_base_anims() {
        let t = tables3d(&test_disc()).unwrap();
        let h = &t.harry_anims;
        assert_eq!(h.len(), 56);
        let anim = |playback, status, link_status, variable, duration, start_keyframe, end_keyframe| CharacterAnim {
            playback,
            status,
            link_status,
            variable,
            duration,
            start_keyframe,
            end_keyframe,
        };
        assert_eq!(h[0], anim(CharacterAnim::BLEND_LINEAR, 0, 1, false, 40_960, -1, 0));
        assert_eq!(h[5], anim(CharacterAnim::LOOP, 5, 255, true, 0, 1, 23));
        assert_eq!(h[55], anim(CharacterAnim::LOOP, 55, 255, true, 0, 543, 567));
        assert_eq!(h[19], anim(CharacterAnim::ONCE, 19, 19, false, 61_440, 150, 159));
        let variable: Vec<usize> = (0..56).filter(|&i| h[i].variable).collect();
        assert_eq!(variable, [5, 7, 9, 55]);
        assert!((0..56).all(|i| h[i].status as usize == i));
        // The record's other tables are as before: the camera, the light, the characters and the glows.
        assert_eq!(t.camera.settle_pitches, [0, 170, 682, 1251, 1251]);
        assert_eq!(t.light.presets.len(), 21);
        assert_eq!((t.characters.len(), t.characters[1].animation_file), (45, 58));
        assert_eq!((t.glows.quads.len(), t.glows.kinds.len()), (26, 3));
    }

    #[test]
    fn harry_keyframe_tables() {
        let t = tables3d(&test_disc()).unwrap();
        let k = &t.harry_keyframes;
        let counts = [
            k.fall_forward_box.len(),
            k.fall_backward_box.len(),
            k.kick_reach.len(),
            k.stomp_reach.len(),
            k.dying_shift.len(),
            k.pinned_shift.len(),
        ];
        assert_eq!(counts, [39, 39, 28, 18, 198, 8]);
        assert_eq!(k.fall_forward_box[0], (-6553, -4505));
        assert_eq!(k.pinned_shift[7], 0);
        // The record's other tables are as before: the camera, the light, the characters, the glows, Harry's anims.
        assert_eq!(t.camera.settle_pitches, [0, 170, 682, 1251, 1251]);
        assert_eq!(t.light.presets.len(), 21);
        assert_eq!((t.characters.len(), t.characters[1].animation_file), (45, 58));
        assert_eq!((t.glows.quads.len(), t.glows.kinds.len()), (26, 3));
        assert_eq!((t.harry_anims.len(), t.harry_anims[55].end_keyframe), (56, 567));
    }

    #[test]
    fn attack_kind_table() {
        let a = tables3d(&test_disc()).unwrap().attack_kinds;
        assert_eq!(a.len(), 70);
        assert_eq!((a[48].reach, a[48].near_reach, a[48].damage), (3686, 2867, 15));
        assert_eq!((a[49].reach, a[49].near_reach), (2457, 1228));
        assert_eq!(a[50].damage, 12);
        assert_eq!((a[48].least_size, a[48].shot_interval, a[48].shots, a[48].rays_per_shot), ([819, 819, 0], 819, 51, 3));
    }

    #[test]
    fn attack_kind_other_word_stops() {
        let mut bytes = program_file(&test_disc().state, BODYPROG).unwrap();
        bytes[at::ATTACK_KINDS + 3 * ATTACK_KIND_SIZE + 20] ^= 1;
        let stop = attack_kinds(&Bytes { name: BODYPROG, bytes: &bytes }).unwrap_err();
        assert_eq!(stop, "1ST/BODYPROG.BIN: attack kind 3's word at byte 20 is not the same as the others'");
    }

    #[test]
    fn harry_other_variable_entry_stops() {
        let body = program_file(&test_disc().state, BODYPROG).unwrap();
        let mut bytes = body.clone();
        bytes[at::HARRY_ANIMS + 6 * ANIM_SIZE + 5] = 1;
        let stop = harry_anims(&Bytes { name: BODYPROG, bytes: &bytes }).unwrap_err();
        assert_eq!(stop, "1ST/BODYPROG.BIN: Harry's anim table entry 6 has a variable duration");
        let mut bytes = body;
        bytes[at::HARRY_ANIMS + 56 * ANIM_SIZE + 4] = 1;
        assert!(harry_anims(&Bytes { name: BODYPROG, bytes: &bytes }).is_err());
    }

    /// The weapons' tables: the knife's and the handgun's infos, the sectors' angles, the knife's first keyframe
    /// entry, the handgun's first two anim entries and a looping one; each named playback is the one whose function
    /// word Harry's base entries of that playback name (the words read here only, never by the converter).
    #[test]
    fn weapon_tables() {
        let t = tables3d(&test_disc()).unwrap();
        assert_eq!(t.weapon_infos.len(), 11);
        assert_eq!(t.weapon_infos[0], WeaponInfo::default());
        let knife = WeaponInfo {
            attack_sound: 1293,
            anim_stop_aiming: 64,
            anim_attack: 62,
            anim_attack_hold: 63,
            entries: 0x34,
            ..WeaponInfo::default()
        };
        assert_eq!(t.weapon_infos[1], knife);
        let handgun = WeaponInfo {
            attack_sound: 1283,
            reload_sound: 1284,
            empty_sound: 1285,
            anim_stop_aiming: 66,
            anim_attack: 72,
            anim_attack_hold: 61,
            reload_keyframe: 37,
            entries: 0x25,
        };
        assert_eq!(t.weapon_infos[6], handgun);
        assert_eq!(t.sector_angles, [4096, 4096, 2048, 1365, 1024, 819, 682, 585, 512, 455, 409, 372, 341, 315, 292, 273]);
        assert_eq!(t.weapon_keyframes.len(), 76);
        assert_eq!(t.weapon_keyframes[15], AttackKeyframes { unread: [0x38, 0x39, 0x78, 0], first: 568, last: 575 });
        assert_eq!(t.weapon_anims.len(), 150);
        let entry = |playback, status, link_status, duration, start_keyframe, end_keyframe| CharacterAnim {
            playback,
            status,
            link_status,
            variable: false,
            duration,
            start_keyframe,
            end_keyframe,
        };
        assert_eq!(t.weapon_anims[78], entry(CharacterAnim::BLEND_LINEAR, 56, 57, 409600, -1, 570));
        assert_eq!(t.weapon_anims[79], entry(CharacterAnim::ONCE, 57, 57, 143360, 570, 579));
        assert_eq!(t.weapon_anims[63], entry(CharacterAnim::LOOP, 69, 255, 81920, 650, 655));
        let body = program_file(&test_disc().state, BODYPROG).unwrap();
        let b = Bytes { name: BODYPROG, bytes: &body };
        let word_of = |playback: u8| {
            let i = at::HARRY_ANIM_PLAYBACK.iter().position(|&p| p == playback).unwrap();
            b.u32(at::HARRY_ANIMS + i * ANIM_SIZE).unwrap()
        };
        for i in 0..at::WEAPON_ANIM_COUNT {
            let word = b.u32(at::WEAPON_ANIMS + i * ANIM_SIZE).unwrap();
            assert_eq!(word, word_of(weapon_playback(i)), "weapon anim entry {i}");
        }
    }
}
