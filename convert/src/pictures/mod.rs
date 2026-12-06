// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the 2D pictures, made final (U1a): each TIM file's pixels through its colour table into texels RGBA8,
//! alpha 0 Clear, 255 Solid, 128 SeeThrough. A colour of 0 is Clear (never drawn); a colour with the table's
//! see-through bit (bit 15) is SeeThrough (blended by the draw's blend); any other is Solid. Each 5-bit channel `c`
//! becomes `c << 3 | c >> 2`. No colour table is kept: a picture the game draws with more than one table is written
//! once per table, `<name>` with the first and `<name>.<n>` with table `n`.
//!
//! A record's name is the file's folder and name from the game's file table, `FOLDER-NAME` (names alone are not
//! unique on the disc). Its fields: `width`, `height`, `texels` (4 bytes a texel, row by row).
//!
//! The TIM file, Sony's format as the disc stores it (a fact of the file): a word 0x10; a word of flags (bits 0-2 the
//! depth: 0 4-bit indices, 1 8-bit indices, 2 15-bit colour, 3 24-bit colour; bit 3 a colour table follows); then the
//! colour table's block (when bit 3) and the pixels' block, each a length in bytes (its 12-byte header included), an
//! x, y, width and height (u16, width in 16-bit words), and width x height 16-bit words. The x and y say where the
//! file was meant to go and are not used: every listed file has them at 0.
//!
//! Which files are converted is listed by their owner, one list file each (`start`, `saves`, `inventory`,
//! `paper_maps`, `game_over`, `results`, `credits`, `places`), so a screen's package adds its pictures to its own list
//! and no two packages share a list file. This module reads every list in turn.

mod credits;
mod game_over;
mod inventory;
mod paper_maps;
mod places;
mod results;
mod saves;
mod start;

use std::path::Path;

use engine::named::{Field, Named, Record, Visitor, write_record};

use crate::Disc;

/// Every list of pictures written whole (each of its colour tables), by its paths in the file table.
const LISTS: [&[&str]; 8] = [
    start::PICTURES,
    saves::PICTURES,
    inventory::PICTURES,
    paper_maps::PICTURES,
    game_over::PICTURES,
    results::PICTURES,
    credits::PICTURES,
    places::PICTURES,
];

pub(crate) use start::READ_BY_LOGOS;

/// A picture record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// RGBA8, row by row.
    pub(crate) texels: Vec<u8>,
}

impl Named for Picture {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.width.visit_field("width", v);
        self.height.visit_field("height", v);
        self.texels.visit_field("texels", v);
    }
}

impl Record for Picture {
    const KIND: &'static str = "pictures";
}

impl Picture {
    /// The texel at (`x`, `y`).
    pub(crate) fn texel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * self.width + x) * 4) as usize;
        [self.texels[at], self.texels[at + 1], self.texels[at + 2], self.texels[at + 3]]
    }
}

pub(crate) const CLEAR: u8 = 0;
pub(crate) const SEE_THROUGH: u8 = 128;
pub(crate) const SOLID: u8 = 255;

/// A 16-bit colour made final.
fn colour(word: u16) -> [u8; 4] {
    if word == 0 {
        return [0, 0, 0, CLEAR];
    }
    let c = |shift: u16| {
        let c = (word >> shift & 31) as u8;
        c << 3 | c >> 2
    };
    [c(0), c(5), c(10), if word & 0x8000 != 0 { SEE_THROUGH } else { SOLID }]
}

/// One block of a TIM file: its width in words, its height and its words.
struct Block {
    width: usize,
    height: usize,
    words: Vec<u16>,
}

fn block(bytes: &[u8], at: usize) -> Result<(Block, usize), String> {
    let u16_at = |a: usize| bytes.get(a..a + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let (Some(lo), Some(hi), Some(width), Some(height)) = (u16_at(at), u16_at(at + 2), u16_at(at + 8), u16_at(at + 10))
    else {
        return Err(format!("a picture's block at byte {at} runs past the file"));
    };
    let len = lo | hi << 16;
    if len != 12 + width * height * 2 {
        return Err(format!("a picture's block of {width}x{height} words says it is {len} bytes"));
    }
    let Some(data) = bytes.get(at + 12..at + len) else {
        return Err(format!("a picture's block at byte {at} runs past the file"));
    };
    let words = data.chunks_exact(2).map(|w| u16::from_le_bytes([w[0], w[1]])).collect();
    Ok((Block { width, height, words }, at + len))
}

/// A TIM file's pictures, one per colour table (one for a picture without a table).
pub(crate) fn from_tim(bytes: &[u8]) -> Result<Vec<Picture>, String> {
    let word = |a: usize| bytes.get(a..a + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if word(0) != Some(0x10) {
        return Err("not a TIM picture".into());
    }
    let flags = word(4).unwrap_or(!0);
    if flags & !0xF != 0 {
        return Err(format!("a TIM picture's flags are {flags:#x}"));
    }
    let depth = flags & 7;
    let (table, at) = if flags & 8 != 0 {
        let (t, at) = block(bytes, 8)?;
        (Some(t), at)
    } else {
        (None, 8)
    };
    let (pixels, _) = block(bytes, at)?;
    let height = pixels.height as u32;
    match (depth, table) {
        (0 | 1, Some(table)) => {
            let (per_word, bits, colours) = if depth == 0 { (4, 4, 16) } else { (2, 8, 256) };
            let width = (pixels.width * per_word) as u32;
            let tables = table.words.len() / colours;
            if tables == 0 {
                return Err(format!("a colour table of {} colours for {colours}-colour pixels", table.words.len()));
            }
            let mask = (1u16 << bits) - 1;
            Ok((0..tables)
                .map(|t| {
                    let table = &table.words[t * colours..(t + 1) * colours];
                    let mut texels = Vec::with_capacity((width * height * 4) as usize);
                    for y in 0..pixels.height {
                        for x in 0..width as usize {
                            let w = pixels.words[y * pixels.width + x / per_word];
                            let index = w >> (x % per_word * bits) & mask;
                            texels.extend_from_slice(&colour(table[index as usize]));
                        }
                    }
                    Picture { width, height, texels }
                })
                .collect())
        }
        (2, None) => {
            let texels = pixels.words.iter().flat_map(|&w| colour(w)).collect();
            Ok(vec![Picture { width: pixels.width as u32, height, texels }])
        }
        (3, None) => {
            // Three bytes a texel, red first, every one Solid.
            let width = (pixels.width * 2 / 3) as u32;
            let row_bytes = pixels.width * 2;
            let bytes: Vec<u8> = pixels.words.iter().flat_map(|w| w.to_le_bytes()).collect();
            let mut texels = Vec::with_capacity((width * height * 4) as usize);
            for row in bytes.chunks_exact(row_bytes) {
                for rgb in row.chunks_exact(3).take(width as usize) {
                    texels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], SOLID]);
                }
            }
            Ok(vec![Picture { width, height, texels }])
        }
        _ => Err(format!("a TIM picture of depth {depth} with{} a colour table", if flags & 8 != 0 { "" } else { "out" })),
    }
}

/// A TIM file of 4-bit pixels with no colour table, made final with the 16 colours `colours` (a picture the game
/// draws with colours its file does not carry as a table).
pub(crate) fn from_tim_coloured(bytes: &[u8], colours: &[u16; 16]) -> Result<Picture, String> {
    let word = |a: usize| bytes.get(a..a + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if word(0) != Some(0x10) {
        return Err("not a TIM picture".into());
    }
    if word(4) != Some(0) {
        return Err(format!("a TIM picture's flags are {:#x}, not 4-bit pixels without a colour table", word(4).unwrap_or(!0)));
    }
    let (pixels, _) = block(bytes, 8)?;
    let width = (pixels.width * 4) as u32;
    let mut texels = Vec::with_capacity((width * pixels.height as u32 * 4) as usize);
    for y in 0..pixels.height {
        for x in 0..width as usize {
            let index = pixels.words[y * pixels.width + x / 4] >> (x % 4 * 4) & 0xF;
            texels.extend_from_slice(&colour(colours[index as usize]));
        }
    }
    Ok(Picture { width, height: pixels.height as u32, texels })
}

/// A TIM file's pixel words, row by row, and its width in words (any depth).
/// A TIM picture's colour table: its words, 16 to a row for a 16-colour picture.
pub(crate) fn tim_colours(bytes: &[u8]) -> Result<Vec<u16>, String> {
    let flags = bytes.get(4..8).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or("not a TIM picture")?;
    if flags & 8 == 0 {
        return Err("a TIM picture without a colour table".into());
    }
    Ok(block(bytes, 8)?.0.words)
}

pub(crate) fn tim_words(bytes: &[u8]) -> Result<(usize, Vec<u16>), String> {
    let flags = bytes.get(4..8).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or("not a TIM picture")?;
    let at = if flags & 8 != 0 { block(bytes, 8)?.1 } else { 8 };
    let (pixels, _) = block(bytes, at)?;
    Ok((pixels.width, pixels.words))
}

/// A picture record's name: `FOLDER-NAME` from `FOLDER/NAME.TYPE`, and `.n` for table `n` past the first.
pub(crate) fn record_name(path: &str, table: usize) -> String {
    let base = path.split_once('.').map_or(path, |(b, _)| b).replace('/', "-");
    if table == 0 { base } else { format!("{base}.{table}") }
}

pub(crate) fn convert(disc: &Disc, data: &Path) -> Result<(), String> {
    for &path in LISTS.iter().flat_map(|list| list.iter()) {
        let pictures = from_tim(&disc.file(path)?).map_err(|e| format!("{path}: {e}"))?;
        for (n, mut picture) in pictures.into_iter().enumerate() {
            let name = record_name(path, n);
            disc.source(format!("{}/{name}", Picture::KIND), path);
            write_record(data, &name, &mut picture).map_err(|e| format!("pictures/{name}: {e}"))?;
        }
    }
    for path in READ_BY_LOGOS {
        let mut pictures = from_tim(&disc.file(path)?).map_err(|e| format!("{path}: {e}"))?;
        let name = record_name(path, 0);
        disc.source(format!("{}/{name}", Picture::KIND), path);
        write_record(data, &name, &mut pictures[0]).map_err(|e| format!("pictures/{name}: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::named::read_record;

    /// A TIM of 4-bit pixels, 4 x 1, with the table [0, 0x8000, 0x7FFF, 0x801F, ...] and pixels 0, 1, 2, 3.
    #[test]
    fn worked_texels() {
        let mut file = vec![];
        let mut put = |w: &[u32]| w.iter().for_each(|x| file.extend_from_slice(&x.to_le_bytes()));
        put(&[0x10, 8]);
        file.extend_from_slice(&(12u32 + 32).to_le_bytes());
        for v in [0u16, 0, 16, 1] {
            file.extend_from_slice(&v.to_le_bytes());
        }
        let mut table = [0x7C00u16; 16];
        table[..4].copy_from_slice(&[0, 0x8000, 0x7FFF, 0x801F]);
        table.iter().for_each(|w| file.extend_from_slice(&w.to_le_bytes()));
        file.extend_from_slice(&(12u32 + 2).to_le_bytes());
        for v in [0u16, 0, 1, 1, 0x3210] {
            file.extend_from_slice(&v.to_le_bytes());
        }
        let p = &from_tim(&file).unwrap()[0];
        assert_eq!((p.width, p.height), (4, 1));
        assert_eq!(p.texel(0, 0), [0, 0, 0, CLEAR]);
        assert_eq!(p.texel(1, 0), [0, 0, 0, SEE_THROUGH]);
        assert_eq!(p.texel(2, 0), [255, 255, 255, SOLID]);
        assert_eq!(p.texel(3, 0), [255, 0, 0, SEE_THROUGH]);
        assert_eq!(colour(0x7C00), [0, 0, 255, SOLID]);
        assert_eq!(colour(0x0021), [8, 8, 0, SOLID]);
    }

    fn counts(p: &Picture) -> (usize, usize) {
        let alpha = |a| p.texels.chunks_exact(4).filter(|t| t[3] == a).count();
        (alpha(CLEAR), alpha(SEE_THROUGH))
    }

    /// Each listed picture from the player's disc: its size, how many texels are Clear and SeeThrough, and its record
    /// read back the same. The later lists are empty until their screens' packages fill them; the inventory's and the
    /// places' lists have tests of their own.
    #[test]
    fn listed_pictures() {
        let disc = crate::disc::test_disc();
        let data = std::env::temp_dir().join(format!("sh-convert-pictures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        convert(disc, &data).unwrap();
        // Path: width, height, Clear texels, SeeThrough texels.
        let want: [(&str, u32, u32, usize, usize); 43] = [
            ("1ST/2ZANKO_E.TIM", 320, 240, 5849, 70951),
            ("1ST/FONT16.TIM", 1024, 16, 11763, 4621),
            ("1ST/KONAMI.TIM", 384, 384, 0, 147456),
            ("1ST/KONAMI2.TIM", 416, 160, 0, 66560),
            ("TIM/MP_0TOWN.TIM", 320, 480, 385, 153215),
            ("TIM/MP_BSTLN.TIM", 320, 480, 288, 153312),
            ("TIM/MP_DRN1F.TIM", 320, 480, 265, 153335),
            ("TIM/MP_DRN2F.TIM", 320, 480, 248, 153352),
            ("TIM/MP_DRNBK.TIM", 320, 480, 226, 153374),
            ("TIM/MP_HSP1F.TIM", 320, 480, 81, 153519),
            ("TIM/MP_HSP2F.TIM", 320, 480, 76, 153524),
            ("TIM/MP_HSP3F.TIM", 320, 480, 70, 153530),
            ("TIM/MP_HSPBF.TIM", 320, 480, 82, 153518),
            ("TIM/MP_RSORT.TIM", 320, 480, 351, 153249),
            ("TIM/MP_SCL1F.TIM", 320, 480, 152, 153448),
            ("TIM/MP_SCL2F.TIM", 320, 480, 176, 153424),
            ("TIM/MP_SCLBF.TIM", 320, 480, 54, 153546),
            ("TIM/MP_SCLRF.TIM", 320, 480, 71, 153529),
            ("TIM/MR_0TOWN.TIM", 128, 256, 26377, 6391),
            ("TIM/MR_BSTLN.TIM", 128, 256, 27410, 5358),
            ("TIM/MR_DRN.TIM", 128, 256, 31984, 784),
            ("TIM/MR_HSP.TIM", 128, 256, 31513, 1255),
            ("TIM/MR_SCL.TIM", 128, 256, 30741, 2027),
            ("TIM/OPTION.TIM", 320, 240, 0, 43452),
            ("TIM/OPTION2.TIM", 128, 256, 31492, 1276),
            ("TIM/OP_BRT_E.TIM", 320, 240, 74595, 2205),
            ("TIM/SAVELOAD.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E01.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E02.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E03.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E04.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E05.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E06.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E07.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E08.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E09.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E10.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E11.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E12.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E13.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E14.TIM", 320, 240, 0, 76800),
            ("TIM/TIPS_E15.TIM", 320, 240, 0, 76800),
            ("TIM/TITLE_E.TIM", 320, 480, 0, 0),
        ];
        let mut got = vec![];
        for (path, ..) in want {
            let made = from_tim(&disc.file(path).unwrap()).unwrap();
            assert_eq!(made.len(), 1, "{path}: one colour table");
            let p: Picture = read_record(&data, &record_name(path, 0)).unwrap();
            assert_eq!(p, made[0], "{path} read back");
            assert_eq!(p.texels.len() as u32, p.width * p.height * 4);
            let (clear, see) = counts(&p);
            got.push((path, p.width, p.height, clear, see));
        }
        // The logos' reads: each its one record, the file's picture through its first colour table.
        let mut logos = vec![];
        for path in READ_BY_LOGOS {
            let made = from_tim(&disc.file(path).unwrap()).unwrap();
            let p: Picture = read_record(&data, &record_name(path, 0)).unwrap();
            assert_eq!(p, made[0], "{path} read back");
            assert!(std::fs::metadata(data.join("pictures").join(format!("{}.rec", record_name(path, 1)))).is_err());
            logos.push((path, p.width, p.height, made.len()));
        }
        let _ = std::fs::remove_dir_all(&data);
        assert_eq!(got, want.to_vec());
        // Every listed picture is one of those, each once.
        let mut listed: Vec<&str> =
            LISTS.iter().filter(|l| **l != inventory::PICTURES && **l != places::PICTURES && **l != credits::PICTURES).flat_map(|list| list.iter().copied()).collect();
        listed.sort();
        assert_eq!(listed, want.map(|w| w.0));
        // Path: width, height, the file's colour tables (only the first made).
        assert_eq!(logos, [("TIM/BLD.TIM", 256, 256, 16), ("TIM/BG_ETC.TIM", 128, 256, 11)]);
    }

    #[test]
    fn names() {
        assert_eq!(record_name("1ST/FONT16.TIM", 0), "1ST-FONT16");
        assert_eq!(record_name("TIM/TITLE_E.TIM", 2), "TIM-TITLE_E.2");
    }
}
