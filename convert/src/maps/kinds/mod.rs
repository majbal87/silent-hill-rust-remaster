// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The tables each kind's code reads beside its anim table (`Map::kind_tables`): for each anim table a place holds whose
//! kind has a layout here, each collision-shape keyframe table and each table of numbers the kind's code reads, by name.
//! A layout gives each table's place as bytes after the kind's anim table, the same in every copy of the kind's code;
//! each is read at that place in the file the size and hash check passed.
//!
//! Who decided each number here: the game's own data on the disc. The places are its file's layout, checked against
//! Version 2's span list (reference/v2/native/src/fs/map_spans.rs).

mod creeper;
mod flauros;
mod hanged_scratcher;
mod larval_stalker;
mod puppet;
mod romper;

use game::records::maps::{KindNumbers, KindShapes, KindTables};

use super::{AnimTable, Bytes, shape_table};
use crate::maps::facts::ShapeTable;

/// A table of collision-shape keyframes (20 bytes each): its name, its place, its keyframes.
pub(super) struct Shapes(pub(super) &'static str, pub(super) usize, pub(super) usize);

/// How wide a number is in the file.
#[derive(Clone, Copy)]
pub(super) enum Width {
    U8,
    I16,
    U16,
    I32,
}

/// A table of numbers: its name, its place (bytes after the anim table, or before it), how many numbers, their width, and the bytes from one
/// number to the next (a field of a table of records: the records' size; a plain list: the width's).
pub(super) struct Numbers(pub(super) &'static str, pub(super) usize, pub(super) usize, pub(super) Width, pub(super) usize);

/// A place `bytes` before the kind's anim table (wrapping: added to the table's place it comes out right).
const fn before(bytes: usize) -> usize {
    0usize.wrapping_sub(bytes)
}

/// A kind's tables beside its anim table.
pub(super) struct Layout {
    pub(super) character: &'static str,
    pub(super) shapes: &'static [Shapes],
    pub(super) numbers: &'static [Numbers],
}

/// Every kind with tables here.
const LAYOUTS: [&Layout; 9] = [
    &creeper::LAYOUT,
    &larval_stalker::LAYOUT,
    &romper::LAYOUT,
    &puppet::NURSE,
    &puppet::DOCTOR,
    &hanged_scratcher::LAYOUT,
    &flauros::LAYOUT,
    &TWINFEELER,
    &INCUBATOR,
];

/// The Twinfeeler's dust clouds' colours by heat (256 colour words: the file's table before its anim table).
const TWINFEELER: Layout = Layout { character: "twinfeeler", shapes: &[], numbers: &[Numbers("cloud_colours", before(0x438), 256, Width::I32, 4)] };

/// The Incubator's burst's colours by heat (256 colour words: the file's table before its anim table).
const INCUBATOR: Layout = Layout { character: "incubator", shapes: &[], numbers: &[Numbers("heat_colours", before(0x400), 256, Width::I32, 4)] };

/// The number at byte `at`, widened.
fn number(b: &Bytes, at: usize, width: Width) -> Result<i32, String> {
    Ok(match width {
        Width::U8 => b.u8(at)? as i32,
        Width::I16 => b.i16(at)? as i32,
        Width::U16 => b.u16(at)? as i32,
        Width::I32 => b.i32(at)?,
    })
}

/// The tables of `layout`, its kind's anim table at byte `at`.
fn read(b: &Bytes, layout: &Layout, at: usize) -> Result<KindTables, String> {
    Ok(KindTables {
        character: layout.character.into(),
        shapes: layout
            .shapes
            .iter()
            .map(|t| Ok(KindShapes { name: t.0.into(), keyframes: shape_table(b, ShapeTable { at: at + t.1, count: t.2 })? }))
            .collect::<Result<_, String>>()?,
        numbers: layout
            .numbers
            .iter()
            .map(|t| {
                let values = (0..t.2).map(|i| number(b, at.wrapping_add(t.1) + i * t.4, t.3)).collect::<Result<_, String>>()?;
                Ok(KindNumbers { name: t.0.into(), values })
            })
            .collect::<Result<_, String>>()?,
    })
}

/// The tables of each kind that has anim table in `tables` and a layout here.
pub(super) fn tables(b: &Bytes, tables: &[AnimTable]) -> Result<Vec<KindTables>, String> {
    tables
        .iter()
        .filter_map(|t| LAYOUTS.iter().find(|l| l.character == t.character).map(|l| read(b, l, t.at)))
        .collect()
}
