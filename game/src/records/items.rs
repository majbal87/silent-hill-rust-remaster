// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The items' texts and the inventory screen's (the record `item_texts/item_texts`), converted once from the player's
//! disc (convert/src/items_text.rs): each item's name and description and the tilt it is shown at, by item from 32
//! (the game's numbers, up to the gasoline tank, 226), and the inventory screen's own strings. Every string is the
//! game's own bytes (the font's codes: `_` a space, `\n` a new line, `\t` a tab), never ended by its zero.
//!
//! Read once with the game's tables; the inventory screen (game/src/screens/inventory) reads it by name.

use std::path::Path;

use engine::named::{Field, Named, Record, Visitor, read_record};

/// The first item with a text, and how many have one (items 32 to 226).
pub const FIRST_ITEM: i32 = 32;
pub const ITEMS: usize = 195;

/// The record's name.
pub const NAME: &str = "item_texts";

/// The items' texts and the inventory screen's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemTexts {
    /// Each item's name and description, from item 32 (empty: the game has none for it).
    pub names: Vec<Vec<u8>>,
    pub descriptions: Vec<Vec<u8>>,
    /// Each item's tilt as the inventory and a pick-up show it, from item 32: its pitch and roll (4096 a turn).
    pub tilts: Vec<[i16; 2]>,
    /// The inventory screen's strings.
    pub screen: ScreenTexts,
}

/// The inventory screen's strings, the game's own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenTexts {
    /// The labels in their places' order: "Equipment", "Exit", "Option", "Map", "Command", "Status", "No.", "Name:".
    pub labels: Vec<Vec<u8>>,
    /// The commands' names: "Use", "Equip", "Unequip", "Reload", "On", "Off", "Look".
    pub commands: Vec<Vec<u8>>,
    /// "Stock:", and the flashlight's and radio's state: "==On==", "==Off==".
    pub stock: Vec<u8>,
    pub on: Vec<u8>,
    pub off: Vec<u8>,
    /// The hyper blaster's use: "==Use_OK==", "==Use_OK?==", "==Use_NG==".
    pub use_ok: Vec<u8>,
    pub use_ok_maybe: Vec<u8>,
    pub use_ng: Vec<u8>,
    /// The item can't be used here; too dark to look at the item; too dark to look at the map; no map of this place.
    pub cant_use: Vec<u8>,
    pub too_dark_item: Vec<u8>,
    pub too_dark_map: Vec<u8>,
    pub no_map: Vec<u8>,
}

/// The labels by place, and the commands by name.
pub mod label {
    pub const EQUIPMENT: usize = 0;
    pub const EXIT: usize = 1;
    pub const OPTION: usize = 2;
    pub const MAP: usize = 3;
    pub const COMMAND: usize = 4;
    pub const STATUS: usize = 5;
    pub const NUMBER: usize = 6;
    pub const NAME: usize = 7;
    pub const COUNT: usize = 8;
}
pub mod command_name {
    pub const USE: usize = 0;
    pub const EQUIP: usize = 1;
    pub const UNEQUIP: usize = 2;
    pub const RELOAD: usize = 3;
    pub const ON: usize = 4;
    pub const OFF: usize = 5;
    pub const LOOK: usize = 6;
    pub const COUNT: usize = 7;
}

impl Named for ItemTexts {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.names.visit_field("names", v);
        self.descriptions.visit_field("descriptions", v);
        self.tilts.visit_field("tilts", v);
        self.screen.visit_field("screen", v);
    }
}

impl Named for ScreenTexts {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.labels.visit_field("labels", v);
        self.commands.visit_field("commands", v);
        self.stock.visit_field("stock", v);
        self.on.visit_field("on", v);
        self.off.visit_field("off", v);
        self.use_ok.visit_field("use_ok", v);
        self.use_ok_maybe.visit_field("use_ok_maybe", v);
        self.use_ng.visit_field("use_ng", v);
        self.cant_use.visit_field("cant_use", v);
        self.too_dark_item.visit_field("too_dark_item", v);
        self.too_dark_map.visit_field("too_dark_map", v);
        self.no_map.visit_field("no_map", v);
    }
}

impl Record for ItemTexts {
    const KIND: &'static str = "item_texts";
}

impl ItemTexts {
    /// The record under `data` (`<app folder>/data`).
    pub fn read(data: &Path) -> std::io::Result<ItemTexts> {
        read_record(data, NAME)
    }

    /// Item `item`'s entry of `list` (none for an item without one).
    fn of(list: &[Vec<u8>], item: i32) -> &[u8] {
        usize::try_from(item - FIRST_ITEM).ok().and_then(|i| list.get(i)).map_or(&[], |t| t.as_slice())
    }

    /// Item `item`'s name (empty: none).
    pub fn name(&self, item: i32) -> &[u8] {
        Self::of(&self.names, item)
    }

    /// Item `item`'s description (empty: none).
    pub fn description(&self, item: i32) -> &[u8] {
        Self::of(&self.descriptions, item)
    }

    /// Item `item`'s tilt: pitch and roll (none past the table: untilted).
    pub fn tilt(&self, item: i32) -> [i16; 2] {
        usize::try_from(item - FIRST_ITEM).ok().and_then(|i| self.tilts.get(i)).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written and read back the same; an item's texts by its number, none past the table or before item 32.
    #[test]
    fn read_back() {
        let dir = std::env::temp_dir().join(format!("sh-item-texts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut t = ItemTexts {
            names: vec![b"Health_drink(s)".to_vec(), Vec::new()],
            descriptions: vec![b"Supplies".to_vec(), Vec::new()],
            tilts: vec![[512, 0], [0, 0]],
            screen: ScreenTexts { labels: vec![b"Equipment".to_vec()], stock: b"Stock:".to_vec(), ..Default::default() },
        };
        engine::named::write_record(&dir, NAME, &mut t).unwrap();
        let back = ItemTexts::read(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(back, t);
        assert_eq!((back.name(32), back.name(33), back.name(31), back.name(300)), (&b"Health_drink(s)"[..], &[][..], &[][..], &[][..]));
        assert_eq!((back.tilt(32), back.tilt(200)), ([512, 0], [0, 0]));
    }
}
