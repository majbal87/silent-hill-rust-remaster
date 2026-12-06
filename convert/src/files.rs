// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the file table (U1b): the record `files/files`, one entry per file in the game's own numbering (file 0
//! first), each with its folder, name, type (our own name for the console's picture, sound bank and model files, the
//! game's own for its files) and size in bytes as the table gives it (whole 256-byte blocks; for a
//! sound-stream or movie file, the table's own number, which the game uses for a movie's length): a file is found by
//! its number or its name. No place on the disc is kept (the game keeps no disc drive).

use std::path::Path;

use engine::named::{Field, Named, Record, Visitor, write_record};

use crate::Disc;

/// One file of the table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FileInfo {
    pub(crate) folder: String,
    pub(crate) name: String,
    /// Its type: our own name for the console's formats (`game::PICTURE` for a TIM, `bank` for a VAB, `model` for a
    /// TMD), else the game's own (`KDT`, `BIN`, ...); empty for a file without one.
    pub(crate) kind: String,
    pub(crate) size: u32,
}

impl Named for FileInfo {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.folder.visit_field("folder", v);
        self.name.visit_field("name", v);
        self.kind.visit_field("kind", v);
        self.size.visit_field("size", v);
    }
}

/// The record: every file, by number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Files {
    pub(crate) files: Vec<FileInfo>,
}

impl Named for Files {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.files.visit_field("files", v);
    }
}

impl Record for Files {
    const KIND: &'static str = "files";
}

/// The record's name.
pub(crate) const NAME: &str = "files";

/// The disc's types in the console's formats and our own names for them, which the record holds.
const OUR_KINDS: [(&str, &str); 3] = [("TIM", game::PICTURE), ("VAB", "bank"), ("TMD", "model")];

/// Our own name for the disc's type `disc_type` (the game's own types keep theirs).
fn our_kind(disc_type: &str) -> &str {
    OUR_KINDS.iter().find(|(d, _)| *d == disc_type).map_or(disc_type, |(_, ours)| ours)
}

/// The disc's type for the record's type `kind`.
pub(crate) fn disc_type(kind: &str) -> &str {
    OUR_KINDS.iter().find(|(_, ours)| *ours == kind).map_or(kind, |(d, _)| d)
}

/// The files of the disc's table.
pub(crate) fn files(disc: &Disc) -> Files {
    let files = disc
        .state
        .table
        .iter()
        .map(|e| {
            let path = e.path();
            let (folder, file) = path.split_once('/').unwrap_or(("", path.as_str()));
            let (name, kind) = file.split_once('.').unwrap_or((file, ""));
            FileInfo { folder: folder.into(), name: name.into(), kind: our_kind(kind).into(), size: e.bytes() }
        })
        .collect();
    Files { files }
}

/// The file `path` (`FOLDER/NAME.TYPE`)'s number.
pub(crate) fn number(files: &Files, path: &str) -> Option<usize> {
    files.files.iter().position(|f| {
        let full = if f.kind.is_empty() {
            format!("{}/{}", f.folder, f.name)
        } else {
            format!("{}/{}.{}", f.folder, f.name, disc_type(&f.kind))
        };
        full == path
    })
}

pub(crate) fn convert(disc: &Disc, data: &Path) -> Result<(), String> {
    write_record(data, NAME, &mut files(disc)).map_err(|e| format!("the file table's record: {e}"))
}

/// A record made from a file of the disc and that file (its number in the file table).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Source {
    pub(crate) record: String,
    pub(crate) file: u32,
}

impl Named for Source {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.record.visit_field("record", v);
        self.file.visit_field("file", v);
    }
}

/// The record `files/sources`: every record made from a file of the disc (`<kind>/<name>`) and its file, in the order
/// written. What times a read inside an event (the reader goes to the file), where the reader is after a read, and what
/// the drawing reads when the game reads a file (every mesh, skeleton and 3D picture made from it: game::files
/// `drawn_with_their_files`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sources {
    pub(crate) sources: Vec<Source>,
}

impl Named for Sources {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.sources.visit_field("sources", v);
    }
}

impl Record for Sources {
    const KIND: &'static str = "files";
}

/// The sources' record's name.
pub(crate) const SOURCES: &str = "sources";

/// Writes the sources' record.
pub(crate) fn convert_sources(data: &Path, sources: Vec<Source>) -> Result<(), String> {
    write_record(data, SOURCES, &mut Sources { sources }).map_err(|e| format!("the sources' record: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::test_disc;

    #[test]
    fn the_file_table_by_number_and_name() {
        let files = files(test_disc());
        assert_eq!(files.files.len(), 2074);
        let f = |n: usize| {
            let f = &files.files[n];
            (f.folder.as_str(), f.name.as_str(), f.kind.as_str(), f.size)
        };
        // The files the title and the menus load (fs/screens.rs, fmv.rs, boot), as the translation numbers them.
        assert_eq!(f(3), ("1ST", "BODYPROG", "BIN", 674_560));
        assert_eq!(f(1980), ("TIM", "TITLE_E", game::PICTURE, 154_368));
        assert_eq!(f(1919), ("TIM", "OPTION", game::PICTURE, 77_568));
        assert_eq!(f(1939), ("TIM", "SAVELOAD", game::PICTURE, 77_568));
        assert_eq!(f(1922), ("TIM", "OP_BRT_E", game::PICTURE, 38_656));
        assert_eq!(f(2040), ("VIN", "OPTION", "BIN", 19_968));
        assert_eq!(f(2041), ("VIN", "SAVELOAD", "BIN", 20_736));
        assert_eq!(f(2043), ("VIN", "STREAM", "BIN", 76_544));
        assert_eq!(f(2053), ("XA", "C1_20670", "", 529_152));
        assert_eq!(f(1625), ("SND", "A2", "KDT", 3_328));
        assert_eq!(number(&files, "TIM/TITLE_E.TIM"), Some(1980));
        assert_eq!(number(&files, "VIN/OPTION.BIN"), Some(2040));
        // A sound bank by our own type name, still found by its path on the disc.
        assert_eq!(number(&files, "1ST/BASE.VAB").map(|n| files.files[n].kind.as_str()), Some("bank"));

        // Written and read back by name.
        let dir = std::env::temp_dir().join(format!("sh-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        convert(test_disc(), &dir).unwrap();
        let back: Files = engine::named::read_record(&dir, NAME).unwrap();
        assert_eq!(back, files);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
