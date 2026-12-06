// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The staff roll's data and the results screen's strings (the record `credits/credits`), converted once from the
//! player's disc (convert/src/credits.rs) and read once with the game's tables. Every string is the game's own bytes
//! (the fonts' codes), never ended by its zero. Only values are kept; what they do is screens/credits.rs's and
//! screens/results.rs's.

use std::path::Path;

use engine::named::{Field, Named, Record, Visitor, read_record};

/// The record's name.
pub const NAME: &str = "credits";

/// The rolls (none, the four endings 1-4 and the UFO ending 5), the lines of the roll, the glyphs' widths, and the
/// strings on the results screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Credits {
    /// By ending (the first is none's).
    pub rolls: Vec<Roll>,
    /// The roll's lines, in order (an empty one is a gap).
    pub lines: Vec<Vec<u8>>,
    /// The last line (the KCET logo's letters).
    pub kcet_line: Vec<u8>,
    /// Each byte's width on the roll (the 24-pixel font's glyphs, the logo's letters, the controls).
    pub widths: Vec<i16>,
    /// The logo's letters (160-175) and marks (184-190) as the font's own glyphs, for the tilted roll.
    pub letters: Vec<u8>,
    pub marks: Vec<u8>,
    pub results: ResultsTexts,
}

/// An ending's roll: its song (a voice line), the roll's time when the song starts (negative: a wait before the first
/// line), its length (half lines of the screen).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Roll {
    pub song: i16,
    pub start_time: i16,
    pub length: i16,
}

/// The results screen's strings and the save prompt's. `labels` by `label`'s numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultsTexts {
    pub labels: Vec<Vec<u8>>,
    /// The special items' brackets.
    pub open: Vec<u8>,
    pub close: Vec<u8>,
    /// The save prompt: "Is it OK to save?", "Yes   No", "NEXT GAME MODE".
    pub save_question: Vec<u8>,
    pub yes_no: Vec<u8>,
    pub next_game_mode: Vec<u8>,
}

/// The results screen's labels, in the record's order.
pub mod label {
    pub const TITLE: usize = 0;
    pub const MODE: usize = 1;
    pub const EASY: usize = 2;
    pub const NORMAL: usize = 3;
    pub const HARD: usize = 4;
    pub const SAVES: usize = 5;
    pub const CONTINUES: usize = 6;
    pub const TOTAL_TIME: usize = 7;
    pub const HOURS: usize = 8;
    pub const MINUTES: usize = 9;
    pub const SECONDS: usize = 10;
    pub const POINT: usize = 11;
    pub const KM: usize = 12;
    pub const WALKED: usize = 13;
    pub const RUN: usize = 14;
    pub const ITEMS: usize = 15;
    pub const OF: usize = 16;
    pub const PLUS: usize = 17;
    pub const GAME_CLEAR: usize = 18;
    pub const ENDING: usize = 19;
    pub const GOOD_PLUS: usize = 20;
    pub const GOOD: usize = 21;
    pub const BAD_PLUS: usize = 22;
    pub const BAD: usize = 23;
    pub const UFO: usize = 24;
    pub const YOUR_RANK: usize = 25;
    pub const STAR: usize = 26;
    pub const SHOT_KILLS: usize = 27;
    pub const FIGHT_KILLS: usize = 28;
    pub const STYLE: usize = 29;
    /// The four shares' names, from the short range's.
    pub const SHARES: usize = 30;
    pub const COUNT: usize = 34;
}

impl Credits {
    /// Read from the records under `data`.
    pub fn read(data: &Path) -> std::io::Result<Credits> {
        read_record(data, NAME)
    }
}

impl Named for Credits {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.rolls.visit_field("rolls", v);
        self.lines.visit_field("lines", v);
        self.kcet_line.visit_field("kcet_line", v);
        self.widths.visit_field("widths", v);
        self.letters.visit_field("letters", v);
        self.marks.visit_field("marks", v);
        self.results.visit_field("results", v);
    }
}

impl Named for Roll {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.song.visit_field("song", v);
        self.start_time.visit_field("start_time", v);
        self.length.visit_field("length", v);
    }
}

impl Named for ResultsTexts {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.labels.visit_field("labels", v);
        self.open.visit_field("open", v);
        self.close.visit_field("close", v);
        self.save_question.visit_field("save_question", v);
        self.yes_no.visit_field("yes_no", v);
        self.next_game_mode.visit_field("next_game_mode", v);
    }
}

impl Record for Credits {
    const KIND: &'static str = "credits";
}
