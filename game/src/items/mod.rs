// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Items: Harry's inventory (kept in the save, `w.save.items`), his weapon's ammo and slot, the item in his hand, and
//! the item he picks up turning in front of the camera (facts: the translation's items/inventory.rs, held.rs, mod.rs
//! and display.rs, Version 2's copies).
//!
//! The inventory is the save's 40 slots, each an item and its count (an empty slot holds `EMPTY`), kept sorted and
//! packed (`inventory::pack`) with the slots shown beside it (`w.save.slots_used`). Item numbers are the game's own
//! (Version 2's items/mod.rs): 32 on are items, 128 on weapons (melee from 128, guns from 160, ammo after; a gun's
//! ammo is its number + 32), 164-169 the props Harry holds in cutscenes. An item's group is its number's top 3 bits
//! (the translation's items/inventory.rs and Version 2's items/menu.rs name groups 1, 4, 5 and 6).
//!
//! Fixed numbers here, who decided them (GUARD.md's four questions):
//! - The 40 slots, 8 shown at the least, the empty slot's 255: the game's own inventory (the save record keeps them).
//! - The item numbers and groups, the special items and the items counted once (`inventory::add`), the common
//!   pick-ups' counts (15 handgun bullets, 6 shells): the game's own data and code.
//! - Ammo merged up to 200, health items up to 100: the game's own rule (its counts are bytes, and these are its caps,
//!   below the byte's 255: the game's, not the console's).
//! - The items' sort keys and the guns' magazines: the game's own tables, read from the player's disc
//!   (`w.data.item_sort_keys`, `w.data.magazines`).
//! - The picked-up item's growth (a quarter of a second) and turn (half a turn a second): the game's own.
//!
//! Removed: the original's 10 shown items' slots, models, coordinate systems and lights in fixed places (the drawing's;
//! the hand-over names what is shown), the 5 item-trigger slots (events keep a list), the model buffers.

pub mod files;
pub mod held;
pub mod inventory;
pub mod picked_up;
pub mod view;

use engine::named::Value;

use crate::World;

/// An empty slot's item.
pub const EMPTY: u8 = 0xFF;

/// The item groups (an item's number >> 5): the health items, the melee weapons, the guns, their ammo (the
/// translation's items/inventory.rs `HEALTH_ITEMS`, `GUNS`, `AMMO`; Version 2's items/menu.rs `MELEE`).
pub const HEALTH_ITEMS: u8 = 1;
pub const MELEE_WEAPONS: u8 = 4;
pub const GUNS: u8 = 5;
pub const AMMO: u8 = 6;

/// The items the rules name, by the game's numbers: the translation's event/items.rs (the health drink, the first aid
/// kit, the ampoule), items/inventory.rs (the channeling stone, the guns and their ammo, the special items), items/held.rs
/// (the kitchen knife) and Version 2's items/mod.rs (the hyper blaster, the flashlight, the radio).
pub const HEALTH_DRINK: u8 = 32;
pub const FIRST_AID_KIT: u8 = 33;
pub const AMPOULE: u8 = 34;
pub const CHANNELING_STONE: u8 = 88;
pub const KITCHEN_KNIFE: u8 = 128;
pub const HANDGUN: u8 = 160;
pub const HUNTING_RIFLE: u8 = 161;
pub const SHOTGUN: u8 = 162;
pub const HYPER_BLASTER: u8 = 163;
pub const HANDGUN_BULLETS: u8 = 192;
pub const RIFLE_SHELLS: u8 = 193;
pub const SHOTGUN_SHELLS: u8 = 194;
pub const FLASHLIGHT: u8 = 224;
pub const POCKET_RADIO: u8 = 225;
pub const GASOLINE_TANK: u8 = 226;

/// The first weapon (a weapon's attack is its item less this) and the first gun.
pub const FIRST_WEAPON: u8 = KITCHEN_KNIFE;
pub const FIRST_GUN: u8 = HANDGUN;

/// The items' state the save does not keep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Items {
    /// Harry's weapon: its attack, the ammo in it and in his pockets, its slot.
    pub weapon: Weapon,
    /// The inventory screen's slot chosen (the pack keeps it within the slots shown).
    pub selected: u8,
    /// The item picked up, turning in front of the camera.
    pub picked_up: picked_up::PickedUp,
    /// The item in Harry's hand.
    pub held: held::Held,
    /// The paper map shown while it is picked up (none when none is).
    pub paper_map: Option<PaperMapShown>,
    /// The items' picture files read (files.rs): bit 0 the common one, bit 7 the second, a set's texture n bit n.
    pub files_read: u8,
}

/// A paper map shown while it is picked up: its number and the picture's brightness (128 its own).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaperMapShown {
    pub map: i32,
    pub level: u8,
}

/// Harry's weapon (the game's combat values for it, kept here once: the combat, Harry's states and the inventory
/// all read and write these): the weapon's attack (its item less 128, plus 10 for a hold and 20 for several taps; -1
/// none), the ammo in the gun and his spare ammo for it, the gun's slot in the inventory (-1 none). Where his attack
/// comes from and whether he aims are Harry's own (`w.harry.aim`, `w.harry.aiming`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weapon {
    pub attack: i8,
    pub loaded: u8,
    pub spare: u8,
    pub slot: i8,
}

impl Default for Weapon {
    /// No weapon: no attack, no ammo, no slot.
    fn default() -> Weapon {
        Weapon { attack: -1, loaded: 0, spare: 0, slot: -1 }
    }
}

/// An item's group (its number's top 3 bits).
pub fn group(item: u8) -> u8 {
    item >> 5
}

/// The items' values for the named line: `items.slots` (every slot's item, count, command and sort key, in the save's
/// order: 160 numbers), `items.slots_used`, `items.equipped` (the save's equipped weapon), `items.weapon` (its attack,
/// its slot) and `items.ammo` (loaded, spare); the picked-up item's (`items.picked_up`: the item, its step, half its
/// scale) and the held item's (`items.held`).
pub fn named(w: &World, put: &mut dyn FnMut(&str, Value)) {
    let int = |n: i64| Value::Int(n);
    let list = |v: &[i64]| Value::List(v.iter().map(|&n| Value::Int(n)).collect());
    let slots: Vec<i64> =
        w.save.items.iter().flat_map(|s| [s.item, s.count, s.command, s.sort_key]).map(|b| b as i64).collect();
    put("items.slots", list(&slots));
    put("items.slots_used", int(w.save.slots_used as i64));
    put("items.equipped", int(w.save.equipped_weapon as i64));
    let weapon = &w.items.weapon;
    put("items.weapon", list(&[weapon.attack as i64, weapon.slot as i64]));
    put("items.ammo", list(&[weapon.loaded as i64, weapon.spare as i64]));
    let p = &w.items.picked_up;
    put("items.picked_up", list(&[p.item as i64, p.step as i64, p.half_scale as i64]));
    put("items.held", int(w.items.held.item as i64));
}

#[cfg(test)]
pub(crate) mod testing {
    use std::sync::Arc;

    use crate::saves::ItemSlot;
    use crate::saves::record::{INVENTORY_SLOTS, NEW_GAME_SLOTS};
    use crate::{GameData, World};

    /// The tests' own sort keys (from item 32; the disc's are the converter's test's): an item's key is its number less
    /// 32, so the slots sort by item number, the empty slot's item (255) last.
    pub fn sort_keys() -> Vec<i8> {
        (32..=255u8).map(|item| (item - 32) as i8).collect()
    }

    /// The tests' own magazines by attack (the disc's are the converter's test's): none for the first 32 attacks, then
    /// 15, 6, 6 and 255.
    pub fn magazines() -> Vec<u8> {
        let mut m = vec![0; 32];
        m.extend([15, 6, 6, 255]);
        m
    }

    /// A world with the tests' item tables and a new game's inventory (40 empty slots, 8 shown).
    pub fn world() -> World {
        let d = GameData { item_sort_keys: sort_keys(), magazines: magazines(), ..GameData::default() };
        let mut w = World::new(Arc::new(d));
        w.save.items = vec![ItemSlot::default(); INVENTORY_SLOTS];
        w.save.slots_used = NEW_GAME_SLOTS;
        w
    }

    /// The inventory's (item, count) pairs up to the first empty slot.
    pub fn held(w: &World) -> Vec<(u8, u8)> {
        w.save.items.iter().take_while(|s| s.item != super::EMPTY).map(|s| (s.item, s.count)).collect()
    }
}
