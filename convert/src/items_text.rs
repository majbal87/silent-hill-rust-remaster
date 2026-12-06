// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the items' texts and the inventory screen's (the record `item_texts/item_texts`, game/src/records/items.rs):
//! each item's name and description and its tilt as shown, by item from 32 to the gasoline tank (226), and the
//! inventory screen's strings, read from BODYPROG once the file is checked by its size and hash.
//!
//! BODYPROG, a fact of its layout: the names and the descriptions are two lists of 195 places, one word each (0: the
//! item has no text), the descriptions' straight after the names'; each place is where its string lies when the file
//! is loaded. No place is kept: a place less the health drink's name's (the first word of the names) is a distance
//! within the file, and the health drink's name lies at byte 0x1F88, so a string's byte is that distance plus 0x1F88.
//! Every string is checked to lie inside the file and end with its zero. The tilts: 195 pairs of 16 bits (pitch, roll).
//! The screen's strings each at its own byte.

use std::path::Path;

use engine::named::write_record;
use game::records::items::{ItemTexts, ITEMS, NAME, ScreenTexts, command_name, label};

use crate::Disc;
use crate::disc::program_file;

const BODYPROG: &str = "1ST/BODYPROG.BIN";

/// BODYPROG's bytes for the items' texts.
mod at {
    /// The names' list (195 words), the descriptions' after it.
    pub const NAMES: usize = 0x8_9000;
    pub const DESCRIPTIONS: usize = 0x8_930C;
    /// The health drink's name, the string the names' first word names.
    pub const FIRST_NAME: usize = 0x1F88;
    /// The tilts: 195 pairs of 16 bits.
    pub const TILTS: usize = 0x179C;
    /// The labels in their places' order: "Equipment", "Exit", "Option", "Map", "Command", "Status", "No.", "Name:".
    pub const LABELS: [usize; super::label::COUNT] = [0x3298, 0x32A4, 0x32AC, 0x32B4, 0x32B8, 0x32C0, 0x32C8, 0x32CC];
    /// The commands: "Use", "Equip", "Unequip", "Reload", "On", "Off", "Look".
    pub const COMMANDS: [usize; super::command_name::COUNT] = [0x1680, 0x1684, 0x168C, 0x1694, 0x16A4, 0x16A8, 0x16AC];
    /// "Stock:", "==On==", "==Off==", "==Use_OK==", "==Use_OK?==", "==Use_NG==".
    pub const STOCK: usize = 0x33F0;
    pub const ON: usize = 0x33F8;
    pub const OFF: usize = 0x3400;
    pub const USE_OK: usize = 0x3408;
    pub const USE_OK_MAYBE: usize = 0x3414;
    pub const USE_NG: usize = 0x3420;
    /// "Can't use it here.", "Too dark to look at the item here.", "... the map here.", "I don't have the map ...".
    pub const CANT_USE: usize = 0x33B4;
    pub const TOO_DARK_ITEM: usize = 0x33C8;
    pub const TOO_DARK_MAP: usize = 0x174C;
    pub const NO_MAP: usize = 0x1770;
}

/// The file's bytes, read by byte offset.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn get(&self, at: usize, len: usize) -> Result<&[u8], String> {
        self.0.get(at..at + len).ok_or_else(|| format!("{BODYPROG} is too short for the items' texts at byte {at}"))
    }

    fn word(&self, at: usize) -> Result<u32, String> {
        let b = self.get(at, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// The string at `at`, to its closing zero.
    fn string(&self, at: usize) -> Result<Vec<u8>, String> {
        let rest = self.0.get(at..).ok_or_else(|| format!("{BODYPROG} has no string at byte {at}"))?;
        let end = rest.iter().position(|&b| b == 0).ok_or_else(|| format!("{BODYPROG}: the string at {at} has no end"))?;
        Ok(rest[..end].to_vec())
    }

    /// A list of 195 strings by their places (`first` the place of the string at `at::FIRST_NAME`); a 0 place, none.
    fn strings(&self, list: usize, first: u32) -> Result<Vec<Vec<u8>>, String> {
        (0..ITEMS)
            .map(|i| match self.word(list + 4 * i)? {
                0 => Ok(Vec::new()),
                place => {
                    let at = (at::FIRST_NAME as i64) + (place as i64 - first as i64);
                    let at = usize::try_from(at).map_err(|_| format!("{BODYPROG}: item {}'s text lies before the file", i + 32))?;
                    self.string(at)
                }
            })
            .collect()
    }
}

/// The items' texts and the screen's, from the disc's checked BODYPROG.
pub(crate) fn item_texts(disc: &Disc) -> Result<ItemTexts, String> {
    let body = program_file(&disc.state, BODYPROG)?;
    let b = Bytes(&body);
    let first = b.word(at::NAMES)?;
    let names = b.strings(at::NAMES, first)?;
    let descriptions = b.strings(at::DESCRIPTIONS, first)?;
    let tilts = b
        .get(at::TILTS, ITEMS * 4)?
        .chunks_exact(4)
        .map(|t| [i16::from_le_bytes([t[0], t[1]]), i16::from_le_bytes([t[2], t[3]])])
        .collect();
    let strings = |places: &[usize]| places.iter().map(|&at| b.string(at)).collect::<Result<Vec<_>, _>>();
    let screen = ScreenTexts {
        labels: strings(&at::LABELS)?,
        commands: strings(&at::COMMANDS)?,
        stock: b.string(at::STOCK)?,
        on: b.string(at::ON)?,
        off: b.string(at::OFF)?,
        use_ok: b.string(at::USE_OK)?,
        use_ok_maybe: b.string(at::USE_OK_MAYBE)?,
        use_ng: b.string(at::USE_NG)?,
        cant_use: b.string(at::CANT_USE)?,
        too_dark_item: b.string(at::TOO_DARK_ITEM)?,
        too_dark_map: b.string(at::TOO_DARK_MAP)?,
        no_map: b.string(at::NO_MAP)?,
    };
    Ok(ItemTexts { names, descriptions, tilts, screen })
}

pub(crate) fn convert(disc: &Disc, data: &Path) -> Result<(), String> {
    let mut t = item_texts(disc)?;
    write_record(data, NAME, &mut t).map_err(|e| format!("the items' texts' record: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::test_disc;

    /// The texts against the translation's (items/screen.rs, overlays.rs: the labels, the commands, the messages; the
    /// items' names and descriptions as the inventory writes them).
    #[test]
    fn texts_by_name() {
        let t = item_texts(test_disc()).unwrap();
        assert_eq!((t.names.len(), t.descriptions.len(), t.tilts.len()), (ITEMS, ITEMS, ITEMS));
        assert_eq!(t.name(32), b"Health_drink(s)");
        assert_eq!(t.name(64), b"Lobby_key");
        assert_eq!(t.name(160), b"Handgun");
        assert_eq!(t.name(226), b"Gasoline_tank");
        assert_eq!(t.name(35), b"", "no item 35");
        assert_eq!(t.name(86), b" ", "the game's blank name");
        assert_eq!(t.description(32), b"Supplies_nutrition_to\n\t\t\t\t\trecover_a_small_amount_of\n\t\t\t\t\tstamina.");
        assert_eq!(t.description(192), b"Ammo_for_the_handgun.");
        assert_eq!(t.description(226), b"Fuel_for_chainsaws_and\n\t\t\t\t\trock_drills.");
        assert_eq!((t.tilt(32), t.tilt(96), t.tilt(119), t.tilt(133), t.tilt(225), t.tilt(35)), ([512, 0], [-512, 0], [512, 2048], [512, 512], [2560, 2048], [0, 0]));
        let s = &t.screen;
        let labels: Vec<&[u8]> = s.labels.iter().map(|l| l.as_slice()).collect();
        assert_eq!(labels, [&b"Equipment"[..], b"Exit", b"Option", b"Map", b"Command", b"Status", b"No.", b"Name:"]);
        let commands: Vec<&[u8]> = s.commands.iter().map(|l| l.as_slice()).collect();
        assert_eq!(commands, [&b"Use"[..], b"Equip", b"Unequip", b"Reload", b"On", b"Off", b"Look"]);
        assert_eq!((s.stock.as_slice(), s.on.as_slice(), s.off.as_slice()), (&b"Stock:"[..], &b"==On=="[..], &b"==Off=="[..]));
        assert_eq!((s.use_ok.as_slice(), s.use_ok_maybe.as_slice(), s.use_ng.as_slice()), (&b"==Use_OK=="[..], &b"==Use_OK?=="[..], &b"==Use_NG=="[..]));
        assert_eq!(s.cant_use, b"Can't_use_it_here.");
        assert_eq!(s.too_dark_item, b"Too_dark_to_look_at\n\t\tthe_item_here.");
        assert_eq!(s.too_dark_map, b"Too_dark_to_look_at\n\t\tthe_map_here.");
        assert_eq!(s.no_map, b"I_don't_have_the_map\n\t\tfor_this_place.");
    }
}
