// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The disc's index (U1a): the game's file table, read from the main program file by its byte offset in that file (a
//! fact of that file's layout). The game finds every file by its start sector from this table, never by the ISO 9660
//! directory, and numbers its files in the table's order.
//!
//! An entry is three little-endian words of bit fields: the start sector (19 bits) and the size in 256-byte blocks
//! (12 bits); the folder (4 bits) and the first four characters of the name (6 bits each, character - 32, the first in
//! the low bits); the other four characters and the type (4 bits: an index into the types, 15 for none).

use crate::disc::State;

/// The file table's byte offset in the main program file, and its length in entries.
const TABLE_OFFSET: usize = 0xB91C;
const TABLE_ENTRIES: usize = 2074;
/// Bytes in one entry.
const ENTRY_LEN: usize = 12;

/// Files are measured in 256-byte blocks.
const BLOCK: u32 = 256;

/// The folders by number.
const FOLDERS: [&str; 11] = ["1ST", "ANIM", "BG", "CHARA", "ITEM", "MISC", "SND", "TEST", "TIM", "VIN", "XA"];

/// The folder whose files are 2336-byte sectors (sound streams and movies), whose block count is not their size.
pub(crate) const STREAM_FOLDER: u8 = 10;

/// The types by number.
const TYPES: [&str; 12] = ["TIM", "VAB", "BIN", "DMS", "ANM", "PLM", "IPD", "ILM", "TMD", "DAT", "KDT", "CMP"];

/// The type of a file without one.
const NO_TYPE: u8 = 15;

/// One file of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Its first sector on the disc.
    pub(crate) sector: u32,
    /// Its size in 256-byte blocks (for a stream-folder file: 0, or another number the game uses).
    pub(crate) blocks: u16,
    /// Its folder (an index into `FOLDERS`).
    pub(crate) folder: u8,
    /// Its name (up to 8 characters).
    pub(crate) name: String,
    /// Its type (an index into `TYPES`, or `NO_TYPE`).
    pub(crate) kind: u8,
}

impl Entry {
    fn decode(words: [u32; 3]) -> Entry {
        let mut name = String::new();
        let chars = (0..4).map(|i| words[1] >> (4 + 6 * i)).chain((0..4).map(|i| words[2] >> (6 * i)));
        for c in chars {
            let c = (c & 0x3F) as u8;
            if c == 0 {
                break;
            }
            name.push((c + 32) as char);
        }
        Entry {
            sector: words[0] & 0x7_FFFF,
            blocks: (words[0] >> 19 & 0xFFF) as u16,
            folder: (words[1] & 0xF) as u8,
            name: name.trim_end().to_string(),
            kind: (words[2] >> 24 & 0xF) as u8,
        }
    }

    /// Its path: `FOLDER/NAME.TYPE` (`FOLDER/NAME` without a type).
    pub(crate) fn path(&self) -> String {
        let folder = FOLDERS.get(self.folder as usize).copied().unwrap_or("?");
        match TYPES.get(self.kind as usize) {
            Some(t) => format!("{folder}/{}.{t}", self.name),
            None => format!("{folder}/{}", self.name),
        }
    }

    /// Its size in bytes as the table gives it (whole blocks).
    pub(crate) fn bytes(&self) -> u32 {
        self.blocks as u32 * BLOCK
    }
}

/// The file table read from the main program file's bytes (already checked by size and hash).
pub(crate) fn read(main: &[u8]) -> Result<Vec<Entry>, String> {
    let Some(bytes) = main.get(TABLE_OFFSET..TABLE_OFFSET + TABLE_ENTRIES * ENTRY_LEN) else {
        return Err("the main program file is too short for its file table".into());
    };
    let entries: Vec<Entry> = bytes
        .chunks_exact(ENTRY_LEN)
        .map(|e| {
            let w = |i: usize| u32::from_le_bytes([e[i * 4], e[i * 4 + 1], e[i * 4 + 2], e[i * 4 + 3]]);
            Entry::decode([w(0), w(1), w(2)])
        })
        .collect();
    for (n, e) in entries.iter().enumerate() {
        if e.folder as usize >= FOLDERS.len() || (e.kind as usize >= TYPES.len() && e.kind != NO_TYPE) {
            return Err(format!("file {n} of the table has folder {} and type {}", e.folder, e.kind));
        }
    }
    Ok(entries)
}

/// The disc's files by their paths, in the game's order (file number 0 first).
pub(crate) fn files(s: &State) -> Vec<String> {
    s.table.iter().map(Entry::path).collect()
}

/// The file at `path` and its number.
pub(crate) fn find<'a>(s: &'a State, path: &str) -> Option<(usize, &'a Entry)> {
    s.table.iter().enumerate().find(|(_, e)| e.path() == path)
}
