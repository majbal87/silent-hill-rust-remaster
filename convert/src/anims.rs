// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the animations and cutscene tracks, once (decision MOVE): every ANM file of the disc into `anims/<NAME>`
//! (a character's animation, with its own header) or `harry_keyframes/<NAME>` (one of Harry's keyframe sets, with no
//! header), and every DMS file the game loads into `cutscenes/<NAME>` (game::records::anims holds the records).
//!
//! An ANM file with a header: the keyframes' offset (404: the 20-byte header and room for 64 bind poses of 6 bytes), the
//! rotated bones, the translated bones, the keyframe's size (3 bytes a translation, 9 a rotation), the bone count, an
//! unused byte, the animated bones' bits, the file's size, the keyframe count, the translations' scale and the root's y
//! offset; the bind poses (parent, rotation index, translation index, initial translation); from 404 the keyframes.
//! A file not starting so is one of Harry's keyframe sets: keyframes alone in his base animation's layout (1
//! translation, 17 rotations, 156 bytes) from its first byte. Every whole keyframe a file holds is kept.
//!
//! A DMS file: a 44-byte header (a run-time byte, the character track count, the segment count, an unused byte, a word
//! nothing reads, the segments' offset, the origin as 3 words, the character tracks' offset, the camera's 16-byte
//! track entry); a track entry: the keyframe count (16 bits), the hold count (8 bits), an unused byte, 4 letters of
//! its name, the holds' offset, the keyframes' offset; a segment 2 x 16 bits, a hold 3 x 16 bits, a character keyframe
//! 6 x 16 bits, a camera keyframe 8 x 16 bits. Offsets are from the file's first byte. TEST/TEST2.DMS is in an older
//! layout the game never loads and is left out.

use std::path::Path;

use engine::named::{Record, write_record};
use game::records::anims::{
    Anim, Bone, CameraKey, CameraTrack, CharacterKey, CharacterTrack, Cutscene, HarryKeyframes, Hold, Keyframe, Segment,
};

use crate::Disc;

/// The keyframes' offset in an ANM file with a header, and its header's and a bind pose's sizes.
const KEYFRAMES_AT: usize = 404;
const HEADER_SIZE: usize = 20;
const BIND_POSE_SIZE: usize = 6;
/// The bind poses a header has room for.
const BIND_POSE_ROOM: usize = (KEYFRAMES_AT - HEADER_SIZE) / BIND_POSE_SIZE;

/// Harry's keyframe layout (his base animation's header): 1 translation, 17 rotations.
const HARRY_TRANSLATIONS: usize = 1;
const HARRY_ROTATIONS: usize = 17;

/// Harry's base animation; his weapon's keyframe sets (`HB_WEP*`), numbered on from the base's keyframe count (568);
/// the map's (every other keyframe set), numbered from 676 (translation core/game_states.rs:27, actor/combat.rs:811,
/// anim/files.rs:24: the anim infos' keyframe numbers).
const HARRY_BASE: &str = "HB_BASE";
const WEAPON_SETS: &str = "HB_WEP";
const MAP_SET_FIRST: u16 = 676;

/// The DMS file in an older layout, which the game never loads.
const OLD_LAYOUT: &str = "TEST/TEST2.DMS";
const DMS_HEADER_SIZE: usize = 44;
const CAMERA_ENTRY_AT: usize = 28;
const TRACK_ENTRY_SIZE: usize = 16;

/// The file's little-endian reads, each refused past its end.
struct Bytes<'a> {
    name: &'a str,
    bytes: &'a [u8],
}

impl Bytes<'_> {
    fn get(&self, at: usize, len: usize) -> Result<&[u8], String> {
        self.bytes.get(at..at + len).ok_or_else(|| format!("{}: ends before byte {}", self.name, at + len))
    }
    fn u8(&self, at: usize) -> Result<u8, String> {
        Ok(self.get(at, 1)?[0])
    }
    fn i16(&self, at: usize) -> Result<i16, String> {
        let b = self.get(at, 2)?;
        Ok(i16::from_le_bytes([b[0], b[1]]))
    }
    fn u16(&self, at: usize) -> Result<u16, String> {
        Ok(self.i16(at)? as u16)
    }
    fn u32(&self, at: usize) -> Result<u32, String> {
        let b = self.get(at, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i16s<const N: usize>(&self, at: usize) -> Result<[i16; N], String> {
        let mut out = [0; N];
        for (i, v) in out.iter_mut().enumerate() {
            *v = self.i16(at + i * 2)?;
        }
        Ok(out)
    }
}

/// Whether an ANM file starts with a header (else it is one of Harry's keyframe sets).
fn has_header(bytes: &[u8]) -> bool {
    if bytes.len() < HEADER_SIZE {
        return false;
    }
    let size = bytes[2] as usize * 9 + bytes[3] as usize * 3;
    u16::from_le_bytes([bytes[0], bytes[1]]) as usize == KEYFRAMES_AT
        && u16::from_le_bytes([bytes[4], bytes[5]]) as usize == size
        && size != 0
}

/// Every whole keyframe of `translations` and `rotations` in `bytes` from `at`.
fn keyframes(bytes: &[u8], at: usize, translations: usize, rotations: usize) -> Vec<Keyframe> {
    let (t, size) = (translations * 3, translations * 3 + rotations * 9);
    let whole = bytes.get(at..).unwrap_or(&[]).chunks_exact(size);
    whole.map(|k| Keyframe { translations: k[..t].to_vec(), rotations: k[t..].to_vec() }).collect()
}

/// The animation in an ANM file with a header.
pub(crate) fn anim(name: &str, bytes: &[u8]) -> Result<Anim, String> {
    let b = Bytes { name, bytes };
    let (rotated_bones, translated_bones, bone_count) = (b.u8(2)?, b.u8(3)?, b.u8(6)?);
    if bone_count as usize > BIND_POSE_ROOM {
        return Err(format!("{name}: {bone_count} bones, its header has room for {BIND_POSE_ROOM}"));
    }
    let bones = (0..bone_count as usize)
        .map(|i| {
            let p = b.get(HEADER_SIZE + i * BIND_POSE_SIZE, BIND_POSE_SIZE)?;
            Ok(Bone {
                parent: p[0] as i8,
                rotation: p[1] as i8,
                translation: p[2] as i8,
                initial_translation: [p[3] as i8, p[4] as i8, p[5] as i8],
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Anim {
        bone_count,
        translated_bones,
        rotated_bones,
        active_bones: b.u32(8)?,
        scale_log2: b.u8(18)?,
        root_y_offset: b.u8(19)?,
        bones,
        keyframes: keyframes(bytes, KEYFRAMES_AT, translated_bones as usize, rotated_bones as usize),
    })
}

/// One of Harry's keyframe sets, its first keyframe numbered `first` among his keyframes.
pub(crate) fn harry_keyframes(bytes: &[u8], first: u16) -> HarryKeyframes {
    HarryKeyframes { first, keyframes: keyframes(bytes, 0, HARRY_TRANSLATIONS, HARRY_ROTATIONS) }
}

/// A track's holds and keyframes from its entry at `at`, each keyframe `size` bytes read by `key`.
fn track<K>(
    b: &Bytes,
    at: usize,
    size: usize,
    key: impl Fn(&Bytes, usize) -> Result<K, String>,
) -> Result<(Vec<Hold>, Vec<K>), String> {
    let count = b.i16(at)?;
    if count < 0 {
        return Err(format!("{}: a track of {count} keyframes", b.name));
    }
    let (holds_at, keys_at) = (b.u32(at + 8)? as usize, b.u32(at + 12)? as usize);
    let holds = (0..b.u8(at + 2)? as usize)
        .map(|i| {
            let [start, end, keyframe] = b.i16s::<3>(holds_at + i * 6)?;
            Ok(Hold { start, end, keyframe })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let keys = (0..count as usize).map(|i| key(b, keys_at + i * size)).collect::<Result<Vec<_>, String>>()?;
    Ok((holds, keys))
}

/// The cutscene in a DMS file.
pub(crate) fn cutscene(name: &str, bytes: &[u8]) -> Result<Cutscene, String> {
    let b = Bytes { name, bytes };
    b.get(0, DMS_HEADER_SIZE)?;
    let (characters_at, segments_at) = (b.u32(24)? as usize, b.u32(8)? as usize);
    let segments = (0..b.u8(2)? as usize)
        .map(|i| {
            let [start, frames] = b.i16s::<2>(segments_at + i * 4)?;
            Ok(Segment { start, frames })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let characters = (0..b.u8(1)? as usize)
        .map(|i| {
            let at = characters_at + i * TRACK_ENTRY_SIZE;
            let (holds, keyframes) = track(&b, at, 12, |b, at| {
                Ok(CharacterKey { position: b.i16s::<3>(at)?, rotation: b.i16s::<3>(at + 6)? })
            })?;
            Ok(CharacterTrack { name: b.get(at + 4, 4)?.to_vec(), holds, keyframes })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let (holds, keyframes) = track(&b, CAMERA_ENTRY_AT, 16, |b, at| {
        Ok(CameraKey {
            position: b.i16s::<3>(at)?,
            look_at: b.i16s::<3>(at + 6)?,
            unused_angle: b.i16(at + 12)?,
            projection: b.i16(at + 14)?,
        })
    })?;
    let origin = [b.u32(12)? as i32, b.u32(16)? as i32, b.u32(20)? as i32];
    Ok(Cutscene { origin, segments, characters, camera: CameraTrack { holds, keyframes } })
}

/// A file's name without its folder and extension, and its extension.
fn name_of(path: &str) -> Option<(&str, &str)> {
    path.rsplit('/').next()?.split_once('.')
}

pub fn convert(d: &Disc, data: &Path) -> Result<(), String> {
    let files = d.files();
    let base = d.file(&format!("ANIM/{HARRY_BASE}.ANM"))?;
    let weapon_first = Bytes { name: HARRY_BASE, bytes: &base }.u16(16)?;
    for path in &files {
        let Some((name, ext)) = name_of(path) else { continue };
        match ext {
            "ANM" => {
                let bytes = d.file(path)?;
                if has_header(&bytes) {
                    d.source(format!("{}/{name}", Anim::KIND), path);
                    write_record(data, name, &mut anim(path, &bytes)?)
                } else {
                    let first = if name.starts_with(WEAPON_SETS) { weapon_first } else { MAP_SET_FIRST };
                    d.source(format!("{}/{name}", HarryKeyframes::KIND), path);
                    write_record(data, name, &mut harry_keyframes(&bytes, first))
                }
                .map_err(|e| format!("{path}: {e}"))?;
            }
            "DMS" if path != OLD_LAYOUT => {
                d.source(format!("{}/{name}", Cutscene::KIND), path);
                write_record(data, name, &mut cutscene(path, &d.file(path)?)?).map_err(|e| format!("{path}: {e}"))?;
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::test_disc;
    use engine::named::read_record;

    /// The animations and cutscenes convert from the player's disc and read back the same: Harry's walk (status 5,
    /// keyframes 1 to 23 of his base animation, translation actor/player/animation.rs:35) and the opening's track
    /// (OPEN.DMS, the opening's DMS file, translation maps/map0_s00.rs:131) with their first keys as the disc has them.
    #[test]
    fn disc_anims() {
        let disc = test_disc();
        let data = std::env::temp_dir().join(format!("sh-convert-anims-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        convert(disc, &data).unwrap();

        let base: Anim = read_record(&data, HARRY_BASE).unwrap();
        assert_eq!((base.bone_count, base.translated_bones, base.rotated_bones), (18, 1, 17));
        assert_eq!(base.bones.len(), 18);
        assert_eq!(base.keyframes.len(), 568);
        let walk = &base.keyframes[1..=23];
        assert!(walk.iter().all(|k| k.translations.len() == 3 && k.rotations.len() == 17 * 9));
        assert_eq!(walk[0].translation(0), [-1, -6, 0]);
        assert_eq!(walk[0].rotation(0), [127, -1, 5, 1, 127, 0, -5, 0, 127]);
        assert_eq!(walk[22].translation(0), [-1, -6, 0]);
        assert_eq!(walk[22].rotation(0), [127, -1, 2, 1, 127, 0, -2, 0, 127]);
        assert_eq!(walk[0].value(3), 127);

        let weapon: HarryKeyframes = read_record(&data, "HB_WEP1").unwrap();
        assert_eq!((weapon.first, weapon.keyframes.len()), (568, 10752 / 156));
        let map: HarryKeyframes = read_record(&data, "HB_M0S00").unwrap();
        assert_eq!((map.first, map.keyframes.len()), (MAP_SET_FIRST, 54784 / 156));

        let open: Cutscene = read_record(&data, "OPEN").unwrap();
        assert_eq!(open.origin, [-206, 0, 35950]);
        assert_eq!(open.segments, [Segment { start: 0, frames: 73 }]);
        let hero = &open.characters[open.character(b"HERO").unwrap()];
        assert_eq!((hero.keyframes.len(), hero.holds.len()), (67, 2));
        assert_eq!(hero.keyframes[0], CharacterKey { position: [-1352, 0, 3596], rotation: [0, 2048, 0] });
        assert_eq!(hero.holds[0], Hold { start: 36, end: 39, keyframe: 36 });
        assert_eq!(open.camera.keyframes.len(), 73);
        let first = CameraKey { position: [-1333, -207, 4347], look_at: [-1358, -229, 3654], unused_angle: 0, projection: 205 };
        assert_eq!(open.camera.keyframes[0], first);

        let (mut anims, mut cutscenes) = (0, 0);
        for path in disc.files() {
            let Some((name, ext)) = name_of(&path) else { continue };
            match ext {
                "ANM" if has_header(&disc.file(&path).unwrap()) => {
                    let a: Anim = read_record(&data, name).unwrap();
                    assert_eq!(a, anim(&path, &disc.file(&path).unwrap()).unwrap());
                    anims += 1;
                }
                "DMS" if path != OLD_LAYOUT => {
                    let c: Cutscene = read_record(&data, name).unwrap();
                    assert_eq!(c, cutscene(&path, &disc.file(&path).unwrap()).unwrap());
                    cutscenes += 1;
                }
                _ => {}
            }
        }
        assert!(anims > 40 && cutscenes > 40, "{anims} animations, {cutscenes} cutscenes");
        let _ = std::fs::remove_dir_all(&data);
    }
}
