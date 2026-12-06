// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the paper maps' tables (P8): the record `paper_maps/paper_maps` (game/src/records/paper_maps.rs), read
//! from BODYPROG once the file is checked, each table found by its byte offset in the file (a fact of its layout). The
//! paper maps' pictures and their markings' pictures are converted whole by the pictures' list (pictures/paper_maps.rs).
//!
//! The markings' sets hold where their pictures and marks are as the game reached them; they are read only as distances
//! from the first set's pictures, which sit at the start of the markings' pool (`at::MARKINGS_POOL`), so no address
//! exists. A set's marks are (its last flag less its first) / 2; its pictures are as many as its marks name (a mark's
//! picture 0 is none, and the table's first picture is never drawn).

use std::path::Path;

use engine::named::write_record;
use game::records::paper_maps::{CHUNK_PLACES, MarkPicture, Mark, MarkingSet, PAPER_MAPS, PaperMaps};

use crate::Disc;
use crate::disc::program_file;

const BODYPROG: &str = "1ST/BODYPROG.BIN";

/// BODYPROG's tables, by byte offset in the file.
mod at {
    /// By paper map, its picture's file and its markings' file past the first of each (signed bytes, -1 none).
    pub const FILES: usize = 0x8_4E54;
    pub const MARKING_FILES: usize = 0x8_4E6C;
    /// By paper map, the paper maps of the floor above and below (two bytes, 0 none).
    pub const FLOORS: usize = 0x8_9BE0;
    /// The places by chunk: the school's (8 x 7), the fog world's hospital's (5 x 6) and the other world's (8 x 8)
    /// one after the other, two signed bytes each.
    pub const CHUNK_PLACES: usize = 0x8_9C14;
    /// The markings' pool: the first set's pictures, then the rest of the sets' pictures and marks.
    pub const MARKINGS_POOL: usize = 0x8_9D40;
    /// By paper map, its markings' set: where its pictures and its marks are (words), its first and last flags (16
    /// bits each).
    pub const MARKING_SETS: usize = 0x8_A25C;
}

/// A markings' set's size in the table, and a picture's and a mark's in the pool.
const SET_BYTES: usize = 12;
const ENTRY_BYTES: usize = 4;

pub(crate) fn convert(disc: &Disc, data: &Path) -> Result<(), String> {
    let mut maps = tables(&program_file(&disc.state, BODYPROG)?)?;
    write_record(data, PaperMaps::NAME, &mut maps).map_err(|e| format!("paper_maps/{}: {e}", PaperMaps::NAME))
}

/// The tables from BODYPROG's bytes.
fn tables(b: &[u8]) -> Result<PaperMaps, String> {
    let bytes = |at: usize, n: usize| b.get(at..at + n).ok_or_else(|| format!("BODYPROG ends before byte {}", at + n));
    let word = |at: usize| bytes(at, 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
    let half = |at: usize| bytes(at, 2).map(|w| i16::from_le_bytes([w[0], w[1]]));
    let signed = |at: usize, n: usize| bytes(at, n).map(|s| s.iter().map(|&v| v as i8).collect::<Vec<_>>());
    let pair = |s: &[u8]| [s[0] as i8, s[1] as i8];

    let files = signed(at::FILES, PAPER_MAPS)?;
    let marking_files = signed(at::MARKING_FILES, PAPER_MAPS)?;
    let floors = bytes(at::FLOORS, PAPER_MAPS * 2)?.chunks_exact(2).map(|f| [f[0], f[1]]).collect();
    let chunk_places = bytes(at::CHUNK_PLACES, CHUNK_PLACES * 2)?.chunks_exact(2).map(pair).collect();

    // Every set's places as distances from the first set's pictures (the pool's start).
    let mut first = None;
    for map in 0..PAPER_MAPS {
        let pictures = word(at::MARKING_SETS + map * SET_BYTES)?;
        if pictures != 0 {
            first = Some(pictures);
            break;
        }
    }
    let first = first.ok_or("no paper map has markings")?;
    let in_pool = |place: u32| -> Result<usize, String> {
        let distance = place.checked_sub(first).ok_or_else(|| format!("a markings' place {place:#x} before the pool"))?;
        Ok(at::MARKINGS_POOL + distance as usize)
    };
    let mut marking_sets = Vec::with_capacity(PAPER_MAPS);
    for map in 0..PAPER_MAPS {
        let set = at::MARKING_SETS + map * SET_BYTES;
        let (pictures_at, marks_at) = (word(set)?, word(set + 4)?);
        let (first_flag, last_flag) = (half(set + 8)?, half(set + 10)?);
        if pictures_at == 0 || marks_at == 0 {
            marking_sets.push(MarkingSet { first_flag, last_flag, ..MarkingSet::default() });
            continue;
        }
        let count = usize::try_from((last_flag as i32 - first_flag as i32) >> 1)
            .map_err(|_| format!("paper map {map}'s markings run from flag {first_flag} back to {last_flag}"))?;
        let marks: Vec<Mark> = bytes(in_pool(marks_at)?, count * ENTRY_BYTES)?
            .chunks_exact(ENTRY_BYTES)
            .map(|m| Mark { x: m[0] as i8, y: m[1] as i8, pictures: [m[2], m[3]] })
            .collect();
        let used = marks.iter().flat_map(|m| m.pictures).max().unwrap_or(0) as usize + 1;
        let pictures = bytes(in_pool(pictures_at)?, used * ENTRY_BYTES)?
            .chunks_exact(ENTRY_BYTES)
            .map(|p| MarkPicture { u: p[0], v: p[1], width: p[2], height: p[3] })
            .collect();
        marking_sets.push(MarkingSet { pictures, marks, first_flag, last_flag });
    }
    Ok(PaperMaps { files, marking_files, floors, chunk_places, marking_sets })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::test_disc;

    /// The tables as the player's disc holds them: the files of each paper map and its markings, the floors, the
    /// first places by chunk, and the markings' sets (their flags, and every mark's picture inside its markings'
    /// picture, 128 x 256 texels).
    #[test]
    fn the_discs_tables() {
        let maps = tables(&program_file(&test_disc().state, BODYPROG).unwrap()).unwrap();
        assert_eq!(maps.files, [0, 0, 1, 1, 9, 12, 10, 11, 13, 12, 10, 11, 13, 2, 3, 4, 8, 5, 6, 7, 8, 5, 6, 7]);
        assert_eq!(maps.marking_files, [-1, 0, 1, 1, 1, 4, 4, 4, 4, 4, 4, 4, 4, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3]);
        assert_eq!(&maps.floors[5..8], [[6, 0], [7, 5], [8, 6]]);
        assert_eq!(maps.floors[23], [0, 22]);
        assert_eq!(maps.chunk_places.len(), CHUNK_PLACES);
        assert_eq!(&maps.chunk_places[2..4], [[-43, 90], [-48, 72]]);
        let flags: Vec<_> = maps.marking_sets.iter().map(|s| (s.first_flag, s.last_flag)).collect();
        assert_eq!(flags[..3], [(0, 0), (867, 936), (943, 958)]);
        assert_eq!(flags[23], (1609, 1644));
        assert!(maps.marking_sets[0].marks.is_empty());
        for (map, set) in maps.marking_sets.iter().enumerate().skip(1) {
            assert_eq!(set.marks.len(), (set.last_flag - set.first_flag) as usize / 2, "paper map {map}");
            for p in &set.pictures[1..] {
                assert!(p.u as u32 + p.width as u32 <= 128 && p.v as u32 + p.height as u32 <= 256, "paper map {map}: {p:?}");
            }
        }
        // The fog world's and the other world's school share their marks' pictures (both the school's markings).
        assert_eq!(maps.marking_sets[5].pictures[1], maps.marking_sets[10].pictures[1]);
    }

    /// The pictures as they are converted whole: each paper map 320 x 480, see-through but for a few clear texels;
    /// each markings' picture 128 x 256, its marks see-through (drawn with the marks' blend) on clear.
    #[test]
    fn the_discs_pictures() {
        let disc = test_disc();
        let files = disc.files();
        let first = game::records::paper_maps::FIRST_PAPER_MAP_FILE as usize;
        for path in &files[first..first + 19] {
            let pictures = crate::pictures::from_tim(&disc.file(path).unwrap()).unwrap();
            assert_eq!(pictures.len(), 1, "{path}");
            let p = &pictures[0];
            let mut kinds = [0usize; 3];
            for at in (0..p.texels.len()).step_by(4) {
                kinds[match p.texels[at + 3] {
                    crate::pictures::CLEAR => 0,
                    crate::pictures::SEE_THROUGH => 1,
                    _ => 2,
                }] += 1;
            }
            // No solid texel: the map is drawn opaque (its see-through texels as they are), the marks blended.
            assert_eq!(kinds[2], 0, "{path}: {kinds:?}");
            if path.contains("/MP_") {
                assert_eq!((p.width, p.height), (320, 480), "{path}");
                assert!(kinds[1] > kinds[0] * 100, "{path}: {kinds:?}");
            } else {
                assert_eq!((p.width, p.height), (128, 256), "{path}");
                assert!(kinds[1] > 0 && kinds[0] > kinds[1], "{path}: {kinds:?}");
            }
        }
    }
}
