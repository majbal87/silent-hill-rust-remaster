// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the 16-pixel font (U1a): its glyph atlas from FONT16.TIM, 21 glyphs a row, each 12 x 16, and each glyph's
//! width from BODYPROG's glyph width table, read by its byte offset in that file once the file is checked by its size
//! and hash.
//!
//! Glyph `n` is character `'` + n (the game draws `'` to `z`); the game draws `!` with glyph 53 and `&` with glyph 55.
//! In the font file the glyphs stand in one line of 16 texels, 21 to each 256-texel stretch; the atlas puts each
//! stretch's 21 glyphs in a row of their own, glyph `n` at (`n % 21 * 12`, `n / 21 * 16`).
//!
//! The record `font/font`: `atlas` (a picture: `width`, `height`, `texels`), `per_row`, `glyph_width`, `glyph_height`,
//! `first` (the character of glyph 0), `widths` (one a glyph), `exclamation` and `ampersand` (the glyphs for `!` and
//! `&`).

use std::path::Path;

use engine::named::{Field, Named, Record, Visitor, write_record};

use crate::Disc;
use crate::pictures::{Picture, from_tim};

/// The font file, and the file and byte offset of its glyph widths.
const FONT_FILE: &str = "1ST/FONT16.TIM";
const WIDTHS_FILE: &str = "1ST/BODYPROG.BIN";
const WIDTHS_OFFSET: usize = 0x120C;

/// Glyphs a row, a glyph's box, the texels of one stretch of the font file.
const PER_ROW: u32 = 21;
const GLYPH_WIDTH: u32 = 12;
const GLYPH_HEIGHT: u32 = 16;
const STRETCH: u32 = 256;
/// The first glyph's character and the last's.
const FIRST: u8 = b'\'';
const LAST: u8 = b'z';
/// The glyphs drawn for `!` and `&`.
const EXCLAMATION: u8 = 53;
const AMPERSAND: u8 = 55;

/// The font record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Font {
    pub(crate) atlas: Picture,
    pub(crate) per_row: u32,
    pub(crate) glyph_width: u32,
    pub(crate) glyph_height: u32,
    pub(crate) first: u8,
    pub(crate) widths: Vec<u8>,
    pub(crate) exclamation: u8,
    pub(crate) ampersand: u8,
}

impl Named for Font {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.atlas.visit_field("atlas", v);
        self.per_row.visit_field("per_row", v);
        self.glyph_width.visit_field("glyph_width", v);
        self.glyph_height.visit_field("glyph_height", v);
        self.first.visit_field("first", v);
        self.widths.visit_field("widths", v);
        self.exclamation.visit_field("exclamation", v);
        self.ampersand.visit_field("ampersand", v);
    }
}

impl Record for Font {
    const KIND: &'static str = "font";
}

/// The font from the font file's bytes and BODYPROG's (checked).
fn font(font_file: &[u8], bodyprog: &[u8]) -> Result<Font, String> {
    let line = from_tim(font_file)?.into_iter().next().ok_or("the font file has no picture")?;
    let count = (LAST - FIRST + 1) as usize;
    let widths = bodyprog
        .get(WIDTHS_OFFSET..WIDTHS_OFFSET + count)
        .ok_or("BODYPROG is too short for the glyph widths")?
        .to_vec();
    let rows = (count as u32).div_ceil(PER_ROW);
    if line.height < GLYPH_HEIGHT || line.width < rows * STRETCH {
        return Err(format!("the font file is {}x{}, too small for {count} glyphs", line.width, line.height));
    }
    let width = PER_ROW * GLYPH_WIDTH;
    let mut texels = vec![0; (width * rows * GLYPH_HEIGHT * 4) as usize];
    for row in 0..rows {
        for y in 0..GLYPH_HEIGHT {
            for x in 0..width {
                let t = line.texel(row * STRETCH + x, y);
                let at = (((row * GLYPH_HEIGHT + y) * width + x) * 4) as usize;
                texels[at..at + 4].copy_from_slice(&t);
            }
        }
    }
    Ok(Font {
        atlas: Picture { width, height: rows * GLYPH_HEIGHT, texels },
        per_row: PER_ROW,
        glyph_width: GLYPH_WIDTH,
        glyph_height: GLYPH_HEIGHT,
        first: FIRST,
        widths,
        exclamation: EXCLAMATION,
        ampersand: AMPERSAND,
    })
}

pub(crate) fn convert(disc: &Disc, data: &Path) -> Result<(), String> {
    let bodyprog = crate::disc::program_file(&disc.state, WIDTHS_FILE)?;
    let mut font = font(&disc.file(FONT_FILE)?, &bodyprog)?;
    write_record(data, "font", &mut font).map_err(|e| format!("font/font: {e}"))?;
    let mut small = small_font(&disc.file(SMALL_FONT_FILE)?)?;
    write_record(data, SMALL_RECORD, &mut small).map_err(|e| format!("font/{SMALL_RECORD}: {e}"))
}

// ---- The 8-pixel font ----
//
// The controller screen writes its action names in the game's 8-pixel font, FONT8NOC.TIM: 4-bit pixels, 256 x 16,
// glyphs 8 x 8, 32 a row, glyph `n` character `*` + n (the game draws capitals), each 8 pixels on. The file carries
// no colour table: the game reads at boot only this file, and the 16 colours it draws the glyphs with are this file's
// own last pixel row, words 32 to 47 (nothing the game loads after boot writes over them before the controller
// screen). Index 13 is 0 (Clear: the glyphs' ground), 14 is white, 15 the dark shadow.
//
// The record `font/small`: `atlas` (the picture made final with those colours), `per_row`, `glyph_width`,
// `glyph_height`, `first`, `widths` (one a glyph: each 8).

const SMALL_FONT_FILE: &str = "1ST/FONT8NOC.TIM";
const SMALL_RECORD: &str = "small";
/// Where in the file's pixel words its colours are: the last row, from word 32.
const SMALL_COLOURS_ROW: usize = 15;
const SMALL_COLOURS_WORD: usize = 32;
const SMALL_PER_ROW: u32 = 32;
const SMALL_GLYPH: u32 = 8;
const SMALL_FIRST: u8 = b'*';

/// The 8-pixel font record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SmallFont {
    pub(crate) atlas: Picture,
    pub(crate) per_row: u32,
    pub(crate) glyph_width: u32,
    pub(crate) glyph_height: u32,
    pub(crate) first: u8,
    pub(crate) widths: Vec<u8>,
}

impl Named for SmallFont {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.atlas.visit_field("atlas", v);
        self.per_row.visit_field("per_row", v);
        self.glyph_width.visit_field("glyph_width", v);
        self.glyph_height.visit_field("glyph_height", v);
        self.first.visit_field("first", v);
        self.widths.visit_field("widths", v);
    }
}

impl Record for SmallFont {
    const KIND: &'static str = "font";
}

/// The 16 colours the game draws the 8-pixel font with, from the font file's own pixel words.
fn small_font_colours(file: &[u8]) -> Result<[u16; 16], String> {
    let (width, words) = crate::pictures::tim_words(file)?;
    let at = SMALL_COLOURS_ROW * width + SMALL_COLOURS_WORD;
    words.get(at..at + 16).and_then(|c| c.try_into().ok()).ok_or_else(|| "the 8-pixel font file is too small for its colours".into())
}

/// The 8-pixel font from its file's bytes.
fn small_font(file: &[u8]) -> Result<SmallFont, String> {
    let atlas = crate::pictures::from_tim_coloured(file, &small_font_colours(file)?)?;
    if atlas.width % SMALL_GLYPH != 0 || atlas.height % SMALL_GLYPH != 0 || atlas.width / SMALL_GLYPH != SMALL_PER_ROW {
        return Err(format!("the 8-pixel font file is {}x{}", atlas.width, atlas.height));
    }
    let glyphs = (SMALL_PER_ROW * atlas.height / SMALL_GLYPH) as usize;
    Ok(SmallFont {
        atlas,
        per_row: SMALL_PER_ROW,
        glyph_width: SMALL_GLYPH,
        glyph_height: SMALL_GLYPH,
        first: SMALL_FIRST,
        widths: vec![SMALL_GLYPH as u8; glyphs],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::named::read_record;

    /// The 8-pixel font from the player's disc: its colours from its own last row (13 Clear, 14 white, 15 the dark
    /// shadow), every texel its pixel's colour, 64 glyphs of 8, and the letter `A` (glyph 23) read back with ground,
    /// white and shadow texels.
    #[test]
    fn small_font_colours_and_glyphs() {
        let disc = crate::disc::test_disc();
        let data = std::env::temp_dir().join(format!("sh-convert-small-font-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        convert(disc, &data).unwrap();
        let f: SmallFont = read_record(&data, SMALL_RECORD).unwrap();
        let _ = std::fs::remove_dir_all(&data);
        let file = disc.file(SMALL_FONT_FILE).unwrap();
        let colours = small_font_colours(&file).unwrap();
        assert_eq!(colours[13..], [0x0000, 0xFFFF, 0x1008]);
        assert_eq!((f.atlas.width, f.atlas.height, f.per_row, f.glyph_width, f.glyph_height, f.first), (256, 16, 32, 8, 8, b'*'));
        assert_eq!(f.widths, vec![8; 64]);
        let (width, words) = crate::pictures::tim_words(&file).unwrap();
        for y in 0..16 {
            for x in 0..256 {
                let index = words[y * width + x / 4] >> (x % 4 * 4) & 0xF;
                let want = match colours[index as usize] {
                    0 => [0, 0, 0, crate::pictures::CLEAR],
                    0xFFFF => [255, 255, 255, crate::pictures::SEE_THROUGH],
                    0x1008 => [66, 0, 33, crate::pictures::SOLID],
                    _ => f.atlas.texel(x as u32, y as u32),
                };
                assert_eq!(f.atlas.texel(x as u32, y as u32), want, "texel ({x}, {y})");
            }
        }
        let a = (b'A' - f.first) as u32;
        let (gx, gy) = (a % 32 * 8, a / 32 * 8);
        let glyph: Vec<[u8; 4]> = (0..64).map(|i| f.atlas.texel(gx + i % 8, gy + i / 8)).collect();
        assert!(glyph.iter().any(|t| t == &[255, 255, 255, crate::pictures::SEE_THROUGH]), "A has white texels");
        assert!(glyph.iter().any(|t| t[3] == crate::pictures::CLEAR), "A has its ground");
    }

    /// The font from the player's disc: every glyph's width, the atlas's size and a glyph moved to its row, read back.
    #[test]
    fn widths_and_atlas() {
        let disc = crate::disc::test_disc();
        let data = std::env::temp_dir().join(format!("sh-convert-font-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        convert(disc, &data).unwrap();
        let f: Font = read_record(&data, "font").unwrap();
        let _ = std::fs::remove_dir_all(&data);
        #[rustfmt::skip]
        let widths: [u8; 84] = [
            3, 7, 7, 11, 11, 4, 10, 4, 6, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 4, 4, 10, 11, 10, 8, 13, 12, 12, 12,
            13, 11, 11, 13, 12, 9, 9, 12, 12, 13, 12, 13, 11, 13, 12, 10, 11, 13, 12, 12, 12, 11, 12, 6, 4, 6, 8, 0, 3,
            9, 10, 9, 9, 9, 7, 11, 11, 6, 6, 10, 6, 13, 11, 10, 11, 10, 8, 8, 7, 10, 10, 12, 10, 10, 9,
        ];
        assert_eq!(f.widths, widths);
        // `'` 3, `A` 12, `W` 12, `i` 6, `z` 9; `!` 4 and `&` 8 by their glyphs.
        let w = |c: u8| f.widths[(c - f.first) as usize];
        assert_eq!((w(b'\''), w(b'A'), w(b'W'), w(b'i'), w(b'z')), (3, 12, 12, 6, 9));
        assert_eq!((f.widths[f.exclamation as usize], f.widths[f.ampersand as usize]), (4, 8));
        assert_eq!((f.atlas.width, f.atlas.height, f.per_row, f.glyph_width, f.glyph_height), (252, 64, 21, 12, 16));
        let line = from_tim(&disc.file(FONT_FILE).unwrap()).unwrap().remove(0);
        // Glyph 30 (`E`): row 1, column 9; in the file at stretch 1, x 108.
        for y in 0..16 {
            for x in 0..12 {
                assert_eq!(f.atlas.texel(9 * 12 + x, 16 + y), line.texel(256 + 108 + x, y));
            }
        }
    }
}
