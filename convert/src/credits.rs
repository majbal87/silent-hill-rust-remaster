// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the staff roll's data and the results screen's strings (the record `credits/credits`,
//! game/src/records/credits.rs): the roll's table, lines and glyph widths from the roll's file (VIN/STF_ROLL.BIN), the
//! screen's strings from BODYPROG. No place is kept: the roll's list of lines holds where each line lies when the file
//! is loaded, so a line's byte is its place less the first line's place, plus `at::FIRST_LINE`.

use std::path::Path;

use engine::named::write_record;
use game::records::credits::{Credits, NAME, ResultsTexts, Roll, label};

use crate::Disc;
use crate::disc::program_file;

const ROLL_FILE: &str = "VIN/STF_ROLL.BIN";
const BODYPROG: &str = "1ST/BODYPROG.BIN";

/// The rolls (none, the five endings), the bytes' widths, the logo's letters and marks.
const ROLLS: usize = 6;
const WIDTHS: usize = 256;
const LETTERS: usize = 16;
const MARKS: usize = 7;

/// The roll's file, by byte; then BODYPROG's strings.
mod at {
    pub const ROLLS: usize = 0x2F58;
    pub const LINES: usize = 0x2F90;
    pub const FIRST_LINE: usize = 0x808;
    pub const KCET_LINE: usize = 0x35D0;
    pub const LINE_COUNT: usize = 0x3620;
    pub const WIDTHS: usize = 0x3624;
    pub const LETTERS: usize = 0x385C;
    pub const MARKS: usize = 0x386C;

    /// The results' labels, in the record's order.
    pub const LABELS: [usize; super::label::COUNT] = [
        0x67DC, 0x67E8, 0x9B4, 0x9AC, 0x9A4, 0x6808, 0x6810, 0x681C, 0x5CD0, 0x682C, 0x1C00, 0x5B8, 0x6838, 0x683C, 0x6850, 0x6864,
        0x686C, 0x6760, 0x6874, 0x6880, 0x6888, 0x6890, 0x6898, 0x68A0, 0x68A4, 0x68A8, 0x32F8, 0x68BC, 0x68E0, 0x6904, 0x6914,
        0x6928, 0x693C, 0x6950,
    ];
    pub const OPEN: usize = 0x328C;
    pub const CLOSE: usize = 0x69EC;
    pub const SAVE_QUESTION: usize = 0x14FC;
    pub const YES_NO: usize = 0x1510;
    pub const NEXT_GAME_MODE: usize = 0x1524;
}

/// A file's bytes (and its name, for what goes wrong), read by byte offset.
struct Bytes<'a>(&'a [u8], &'a str);

impl Bytes<'_> {
    fn get(&self, at: usize, len: usize) -> Result<&[u8], String> {
        self.0.get(at..at + len).ok_or_else(|| format!("{} is too short at byte {at}", self.1))
    }

    fn word(&self, at: usize) -> Result<u32, String> {
        let b = self.get(at, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn half(&self, at: usize) -> Result<i16, String> {
        let b = self.get(at, 2)?;
        Ok(i16::from_le_bytes([b[0], b[1]]))
    }

    /// The string at `at`, to its closing zero.
    fn string(&self, at: usize) -> Result<Vec<u8>, String> {
        let rest = self.0.get(at..).ok_or_else(|| format!("{} has no string at byte {at}", self.1))?;
        let end = rest.iter().position(|&b| b == 0).ok_or_else(|| format!("{}: the string at {at} has no end", self.1))?;
        Ok(rest[..end].to_vec())
    }
}

pub(crate) fn convert(disc: &Disc, data: &Path) -> Result<(), String> {
    let roll = disc.file(ROLL_FILE)?;
    let body = program_file(&disc.state, BODYPROG)?;
    let mut credits = read(&Bytes(&roll, ROLL_FILE), &Bytes(&body, BODYPROG))?;
    write_record(data, NAME, &mut credits).map_err(|e| format!("credits/{NAME}: {e}"))
}

fn read(r: &Bytes<'_>, b: &Bytes<'_>) -> Result<Credits, String> {
    let rolls = (0..ROLLS)
        .map(|i| {
            let at = at::ROLLS + 6 * i;
            Ok(Roll { song: r.half(at)?, start_time: r.half(at + 2)?, length: r.half(at + 4)? })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let count = r.word(at::LINE_COUNT)? as usize;
    let first = r.word(at::LINES)? as i64;
    let lines = (0..count)
        .map(|i| {
            let at = at::FIRST_LINE as i64 + r.word(at::LINES + 4 * i)? as i64 - first;
            // A place outside the file is the game's one empty string, in its main program: a gap.
            match usize::try_from(at) {
                Ok(at) if at < r.0.len() => r.string(at),
                _ => Ok(Vec::new()),
            }
        })
        .collect::<Result<Vec<_>, String>>()?;
    let widths = (0..WIDTHS).map(|i| r.half(at::WIDTHS + 2 * i)).collect::<Result<Vec<_>, String>>()?;
    let labels = at::LABELS.iter().map(|&at| b.string(at)).collect::<Result<Vec<_>, String>>()?;
    Ok(Credits {
        rolls,
        lines,
        kcet_line: r.string(at::KCET_LINE)?,
        widths,
        letters: r.get(at::LETTERS, LETTERS)?.to_vec(),
        marks: r.get(at::MARKS, MARKS)?.to_vec(),
        results: ResultsTexts {
            labels,
            open: b.string(at::OPEN)?,
            close: b.string(at::CLOSE)?,
            save_question: b.string(at::SAVE_QUESTION)?,
            yes_no: b.string(at::YES_NO)?,
            next_game_mode: b.string(at::NEXT_GAME_MODE)?,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::test_disc;

    /// The disc's roll: 400 lines, the UFO ending's song and length, the first name, the screen's strings, the widths.
    #[test]
    fn the_disc_roll() {
        let d = test_disc();
        let (roll, body) = (d.file(ROLL_FILE).unwrap(), program_file(&d.state, BODYPROG).unwrap());
        let c = read(&Bytes(&roll, ROLL_FILE), &Bytes(&body, BODYPROG)).unwrap();
        assert_eq!(c.lines.len(), 400);
        assert_eq!(c.rolls[5], Roll { song: 4822, start_time: -120, length: 8400 });
        assert_eq!(c.lines[0], b"\xD0\xF0Executive Producer\xD8");
        assert_eq!(c.results.labels[label::TITLE], b"GAME_RESULT");
        assert_eq!(c.results.labels[label::STAR], b"@");
        assert_eq!(c.results.next_game_mode, b"NEXT_GAME_MODE");
        assert_eq!((c.widths[32], c.widths[b'A' as usize]), (6, 18));
    }
}
