// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The paper maps' tables, converted once and read by name (P8): the record `paper_maps/paper_maps` holds, by paper
//! map, its picture's file and its markings' file, the paper maps of the floor above and below, the places on the maps
//! that go by chunk (the school's, the fog world's hospital's and the other world's), and each paper map's markings:
//! the marks' pictures and the marks, with the story flags they go by. Only values are kept; what they do is the
//! paper map screen's (game/src/screens/paper_map.rs).

use std::path::Path;

use engine::named::{Field, Named, Record, Visitor, read_record};

/// The paper maps (24 of them: 0 none, 1 the old town ... 23 the other world's hospital's last floor).
pub const PAPER_MAPS: usize = 24;

/// The first paper map's file and the first markings' file, by the game's file numbering: a paper map's file is its
/// `files` entry past the first, its markings' its `marking_files` entry past the first.
pub const FIRST_PAPER_MAP_FILE: i32 = 1896;
pub const FIRST_MARKINGS_FILE: i32 = 1910;

/// Where each table of places by chunk starts in `chunk_places`, and its chunks across z per x: the school's (8 x 7),
/// the fog world's hospital's (5 x 6), the other world's (8 x 8), one after the other as the game keeps them.
pub const SCHOOL_PLACES: i32 = 0;
pub const SCHOOL_COLUMNS: i32 = 7;
pub const HOSPITAL_PLACES: i32 = 56;
pub const HOSPITAL_COLUMNS: i32 = 6;
pub const OTHER_HOSPITAL_PLACES: i32 = 86;
pub const OTHER_HOSPITAL_COLUMNS: i32 = 8;
pub const CHUNK_PLACES: usize = 150;

/// The record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaperMaps {
    /// By paper map: its picture's file past the first paper map's, and its markings' file past the first markings'
    /// (-1: none).
    pub files: Vec<i8>,
    pub marking_files: Vec<i8>,
    /// By paper map: the paper map of the floor above and of the floor below (0: none).
    pub floors: Vec<[u8; 2]>,
    /// The place (x, y on the map, from its middle) of each chunk's middle, the three tables one after the other
    /// (`SCHOOL_PLACES`, `HOSPITAL_PLACES`, `OTHER_HOSPITAL_PLACES`).
    pub chunk_places: Vec<[i8; 2]>,
    /// By paper map, its markings (none for a paper map without).
    pub marking_sets: Vec<MarkingSet>,
}

/// A paper map's markings: the marks' pictures, the marks, and the story flags they go by (two a mark: the flag after
/// `first_flag` and the one after that, the marks counted from 0; `last_flag` past the last mark's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarkingSet {
    pub pictures: Vec<MarkPicture>,
    pub marks: Vec<Mark>,
    pub first_flag: i16,
    pub last_flag: i16,
}

/// A mark's picture in the markings' picture: its top left and its size, in texels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MarkPicture {
    pub u: u8,
    pub v: u8,
    pub width: u8,
    pub height: u8,
}

/// A mark: where it is on the map, from the map's middle (x in steps of two map pixels, y in map rows), and its
/// picture for each of its two story flags (0: none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    pub x: i8,
    pub y: i8,
    pub pictures: [u8; 2],
}

impl Named for PaperMaps {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.files.visit_field("files", v);
        self.marking_files.visit_field("marking_files", v);
        self.floors.visit_field("floors", v);
        self.chunk_places.visit_field("chunk_places", v);
        self.marking_sets.visit_field("marking_sets", v);
    }
}

impl Named for MarkingSet {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.pictures.visit_field("pictures", v);
        self.marks.visit_field("marks", v);
        self.first_flag.visit_field("first_flag", v);
        self.last_flag.visit_field("last_flag", v);
    }
}

impl Named for MarkPicture {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.u.visit_field("u", v);
        self.v.visit_field("v", v);
        self.width.visit_field("width", v);
        self.height.visit_field("height", v);
    }
}

impl Named for Mark {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.x.visit_field("x", v);
        self.y.visit_field("y", v);
        self.pictures.visit_field("pictures", v);
    }
}

impl Record for PaperMaps {
    const KIND: &'static str = "paper_maps";
}

impl PaperMaps {
    /// The record's name.
    pub const NAME: &'static str = "paper_maps";

    /// Reads the record from the records under `data`.
    pub fn read(data: &Path) -> std::io::Result<PaperMaps> {
        read_record(data, Self::NAME)
    }

    /// Paper map `map`'s picture file, by the game's file numbering (none for a paper map the table does not hold).
    pub fn picture_file(&self, map: i32) -> Option<i32> {
        let entry = *self.files.get(usize::try_from(map).ok()?)?;
        Some(FIRST_PAPER_MAP_FILE + entry as i32)
    }

    /// Paper map `map`'s markings' file entry past the first (-1: none; none too for a paper map the table does not
    /// hold).
    pub fn markings(&self, map: i32) -> i8 {
        usize::try_from(map).ok().and_then(|m| self.marking_files.get(m)).copied().unwrap_or(-1)
    }
}
