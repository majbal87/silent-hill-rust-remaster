// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The inventory (facts: the translation's items/inventory.rs, Version 2's copy): items taken out of it and added,
//! the slots sorted and packed, a gun reloaded from the spare ammo, whether Harry has a gun he can fire, and the hyper
//! blaster's tests. The game's own order is kept exactly: the slots compared and swapped in its order, the first item
//! moved up alone, equal items merged in its order, its byte counts wrapping as the game's do.

use super::{AMMO, EMPTY, FIRST_GUN, GUNS, HANDGUN, HANDGUN_BULLETS, HEALTH_ITEMS, HUNTING_RIFLE, HYPER_BLASTER, Items};
use super::{RIFLE_SHELLS, SHOTGUN, SHOTGUN_SHELLS, group};
use crate::World;
use crate::saves::record::{INVENTORY_SLOTS, NEW_GAME_SLOTS};
use crate::saves::{ItemSlot, Save};

/// The slots shown at the least (with fewer items, or none).
const LEAST_SHOWN: i32 = NEW_GAME_SLOTS as i32;

/// The most of one kind of ammo, and of one health item, merged into a slot.
const MOST_AMMO: i32 = 200;
const MOST_HEALTH: i32 = 100;

/// The first item with a sort key.
const FIRST_SORTED: i32 = 32;

/// The special items counted among the special ones picked up: the rock drill, the chainsaw, the katana, the hyper
/// blaster, the gasoline tank; the channeling stone the first time, with its bit of the inventory's flags. The items
/// counted among the items picked up only the first time, each with its bit: the four plates, the lighter, the video
/// tape, the camera.
const SPECIAL_ITEMS: [u8; 5] = [130, 133, 134, 163, 226];
const CHANNELING_STONE: (u8, u8) = (super::CHANNELING_STONE, 0x80);
const FIRST_TIME_ITEMS: [(u8, u8); 7] = [(103, 1), (104, 2), (105, 4), (106, 8), (109, 16), (110, 64), (120, 32)];

/// The special items' count: 5 bits.
const SPECIAL_COUNT_MASK: u8 = 0x1F;

/// The endings' bit of the UFO ending.
const UFO_ENDING: u8 = 1 << 4;

/// Takes one of `item` out of the inventory when `count` is 1 (any other count only looks for it): a slot left with
/// none is emptied and the inventory packed. Whether Harry has the item (among the slots shown).
pub fn remove(w: &mut World, item: u8, count: u8) -> bool {
    let World { save, items, data, .. } = w;
    remove_from(save, items, &data.item_sort_keys, item, count)
}

/// `remove` on the save and the items' state, with the items' sort keys.
pub fn remove_from(save: &mut Save, items: &mut Items, sort_keys: &[i8], item: u8, count: u8) -> bool {
    full_inventory(save);
    let mut i = 0;
    while i < save.slots_used as usize {
        if save.items[i].item != item {
            i += 1;
            continue;
        }
        if count == 1 {
            let slot = &mut save.items[i];
            slot.count = slot.count.wrapping_sub(1);
            if slot.count == 0 {
                slot.item = EMPTY;
                save.slots_used = pack_with(save, items, sort_keys) as u8;
            }
        }
        return true;
    }
    false
}

/// Sorts and packs the inventory: emptied slots (but guns) freed, the slots sorted by their items' sort keys, the
/// first item moved to the top, equal items merged (ammo up to 200, health items up to 100) and the gaps closed; then
/// Harry's weapon's slot and, for a gun, its spare ammo found again. The slots shown (8 to 40), the inventory screen's
/// choice kept within them.
pub fn pack(w: &mut World) -> i32 {
    let World { save, items, data, .. } = w;
    pack_with(save, items, &data.item_sort_keys)
}

/// `pack` on the save and the items' state, with the items' sort keys (from item 32).
pub fn pack_with(save: &mut Save, items: &mut Items, sort_keys: &[i8]) -> i32 {
    full_inventory(save);
    let slots = &mut save.items;
    for s in slots.iter_mut() {
        if s.count == 0 && group(s.item) != GUNS {
            s.item = EMPTY;
        }
    }
    // Every slot but the last gets its item's key (the last keeps the key it had: the game's own loop).
    for s in slots[..INVENTORY_SLOTS - 1].iter_mut() {
        s.sort_key = sort_key(sort_keys, s.item);
    }
    for i in 0..INVENTORY_SLOTS - 1 {
        for j in i + 1..INVENTORY_SLOTS {
            if slots[i].sort_key > slots[j].sort_key {
                slots.swap(i, j);
            }
        }
    }
    // The first item to the top slot (its item and count only); none at all: 8 slots shown, nothing else done.
    let Some(first) = slots.iter().position(|s| s.item != EMPTY) else { return LEAST_SHOWN };
    if first != 0 {
        slots[0].item = slots[first].item;
        slots[0].count = slots[first].count;
        slots[first].item = EMPTY;
        slots[first].count = 0;
    }
    for i in 1..INVENTORY_SLOTS {
        let mut j = 0;
        while j < i {
            if slots[i].item == EMPTY {
                j = i;
            } else {
                let item = slots[j].item;
                if item == slots[i].item {
                    let together = slots[j].count as i32 + slots[i].count as i32;
                    if group(item) == AMMO {
                        slots[j].count =
                            if together > MOST_AMMO { MOST_AMMO as u8 } else { slots[j].count.wrapping_add(slots[i].count) };
                    } else if group(item) == HEALTH_ITEMS {
                        slots[j].count =
                            if together <= MOST_HEALTH { slots[j].count.wrapping_add(slots[i].count) } else { MOST_HEALTH as u8 };
                    }
                    slots[i].item = EMPTY;
                    slots[i].count = 0;
                } else if item == EMPTY {
                    slots[j].item = slots[i].item;
                    slots[j].count = slots[i].count;
                    slots[i].item = EMPTY;
                    slots[i].count = 0;
                }
            }
            j += 1;
        }
    }
    let weapon = save.equipped_weapon;
    if weapon != 0 {
        if let Some(i) = slots.iter().position(|s| s.item == weapon) {
            items.weapon.slot = i as i8;
            if weapon >= FIRST_GUN {
                let ammo = slots[i].item as i32 + 32;
                items.weapon.spare = slots.iter().find(|s| s.item as i32 == ammo).map_or(0, |s| s.count);
            }
        }
    }
    let used = slots.iter().filter(|s| s.item != EMPTY).count() as i32;
    let shown = used.clamp(LEAST_SHOWN, INVENTORY_SLOTS as i32);
    if shown - 1 < items.selected as i32 {
        items.selected = (shown - 1) as u8;
    }
    shown
}

/// Item `item`'s sort key as the inventory keeps it (a byte). An item below the table's first (none the game puts in a
/// slot) or past it has key 0, and the log says so (the original read the bytes beside its table).
fn sort_key(sort_keys: &[i8], item: u8) -> u8 {
    match usize::try_from(item as i32 - FIRST_SORTED).ok().and_then(|i| sort_keys.get(i)) {
        Some(&key) => key as u8,
        None => {
            eprintln!("[items] item {item} has no sort key; 0");
            0
        }
    }
}

/// The save's inventory at its 40 slots (an empty record has none; a record's slots past 40 are not the game's).
fn full_inventory(save: &mut Save) {
    if save.items.len() != INVENTORY_SLOTS {
        save.items.resize(INVENTORY_SLOTS, ItemSlot::default());
    }
}

/// Adds `count` of `item` to the inventory, in the slot after the slots shown, then packs it; counted among the items
/// picked up, or the special items picked up (some only the first time).
pub fn add(w: &mut World, item: u8, count: u8) {
    let World { save, items, data, .. } = w;
    add_to(save, items, &data.item_sort_keys, item, count)
}

/// `add` on the save and the items' state, with the items' sort keys.
pub fn add_to(save: &mut Save, items: &mut Items, sort_keys: &[i8], item: u8, count: u8) {
    full_inventory(save);
    let count_special = |save: &mut Save| save.special_items = save.special_items.wrapping_add(1) & SPECIAL_COUNT_MASK;
    let count_item = |save: &mut Save| save.stats.items_picked_up = save.stats.items_picked_up.wrapping_add(1);
    if SPECIAL_ITEMS.contains(&item) {
        count_special(save);
    } else if item == CHANNELING_STONE.0 {
        if save.inventory_flags & CHANNELING_STONE.1 == 0 {
            count_special(save);
            save.inventory_flags |= CHANNELING_STONE.1;
        }
    } else if let Some(&(_, bit)) = FIRST_TIME_ITEMS.iter().find(|e| e.0 == item) {
        if save.inventory_flags & bit == 0 {
            count_item(save);
            save.inventory_flags |= bit;
        }
    } else {
        count_item(save);
    }
    // The slot after the slots shown is free: with the 40 shown, every slot holds an item (the game never gets there;
    // the original wrote past its slots), and the item is not added.
    match save.items.get_mut(save.slots_used as usize) {
        Some(slot) => {
            slot.item = item;
            slot.count = count;
        }
        None => eprintln!("[items] the inventory is full; item {item} not added"),
    }
    save.slots_used = pack_with(save, items, sort_keys) as u8;
}

/// Gun `gun`'s magazine (`gun`: its attack); 0 for an attack with none (the table holds every weapon's).
pub fn magazine(magazines: &[u8], gun: u8) -> u8 {
    magazines.get(gun as usize).copied().unwrap_or_else(|| {
        eprintln!("[items] attack {gun} has no magazine; 0");
        0
    })
}

/// Reloads gun `gun` (its attack): what its magazine lacks moves from `spare` into `loaded`, as much as there is.
pub fn reload(magazines: &[u8], gun: u8, loaded: &mut i32, spare: &mut i32) {
    let missing = (magazine(magazines, gun) as i32).wrapping_sub(*loaded);
    if missing == 0 {
        return;
    }
    if *spare >= missing {
        *loaded = loaded.wrapping_add(missing);
        *spare = spare.wrapping_sub(missing);
    } else {
        *loaded = loaded.wrapping_add(*spare);
        *spare = 0;
    }
}

/// Whether Harry has a gun he can fire: the gun in his hands loaded, a handgun or handgun bullets with a count, a rifle
/// or shotgun with a count, or their shells with the gun found in a slot before them. The slots are read up to the
/// first holding item 0 (the translation read on past its 40 slots onto the save's next byte, which a new game clears
/// and nothing known sets; here the slots end it, the same answer while that byte is 0).
pub fn has_usable_gun(w: &World) -> bool {
    let (mut has_rifle, mut has_shotgun) = (false, false);
    let weapon = w.items.weapon;
    for (i, slot) in w.save.items.iter().enumerate() {
        let (item, count) = (slot.item, slot.count);
        if item == 0 {
            return false;
        }
        if item == HUNTING_RIFLE {
            has_rifle = true;
        }
        if item == SHOTGUN {
            has_shotgun = true;
        }
        if weapon.slot != -1 && i == weapon.slot as usize {
            if (HANDGUN..=SHOTGUN).contains(&item) && weapon.loaded != 0 {
                return true;
            }
        } else if item == HANDGUN || item == HANDGUN_BULLETS {
            if count != 0 {
                return true;
            }
        } else {
            let usable = match item {
                HUNTING_RIFLE | SHOTGUN => true,
                RIFLE_SHELLS => has_rifle,
                SHOTGUN_SHELLS => has_shotgun,
                _ => false,
            };
            if usable && count != 0 {
                return true;
            }
        }
    }
    false
}

/// Whether the hyper blaster can be given: -1 if Harry has it, else 1 past the first map with a gun controller
/// (`gun_controller`) or after a game cleared with the UFO ending, else 0.
pub fn hyper_blaster_unlocked(save: &Save, gun_controller: bool) -> i32 {
    if save.items.iter().any(|s| s.item == HYPER_BLASTER) {
        return -1;
    }
    if save.map > 0 && (gun_controller || save.stats.games_cleared != 0 && save.stats.endings_cleared & UFO_ENDING != 0) {
        return 1;
    }
    0
}

/// How the hyper blaster works, past the first map: 2 after the UFO ending, 1 with a gun controller, else 0.
pub fn hyper_blaster_mode(save: &Save, gun_controller: bool) -> i32 {
    if save.map > 0 {
        if save.stats.endings_cleared & UFO_ENDING != 0 {
            return 2;
        }
        return gun_controller as i32;
    }
    0
}

/// The hyper blaster's beam colour (0-3: the top two bits of the special items' 5-bit count; Version 1 the same:
/// reference/v1/native/src/items/inventory.rs:200-206 and 348-353, the count kept in the save byte's top five bits and
/// the colour its top two). The one rule for it: the damage (combat) asks here.
pub fn hyper_blaster_colour(save: &Save) -> i32 {
    (save.special_items as i32 & SPECIAL_COUNT_MASK as i32) >> 3
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::testing::{held, magazines, sort_keys, world};
    use crate::items::{FIRST_AID_KIT, FLASHLIGHT, HEALTH_DRINK, KITCHEN_KNIFE, POCKET_RADIO};

    /// The café's items in the order Harry picks them up, each sorted into its place by its key (the tests' keys: by
    /// item number): the radio, the flashlight, the knife, the handgun with 15; a health drink goes first.
    #[test]
    fn adding_sorts_by_key() {
        let mut w = world();
        add(&mut w, POCKET_RADIO, 1);
        assert_eq!((held(&w), w.save.slots_used), (vec![(POCKET_RADIO, 1)], 8));
        add(&mut w, FLASHLIGHT, 1);
        add(&mut w, KITCHEN_KNIFE, 1);
        add(&mut w, HANDGUN, 15);
        add(&mut w, HEALTH_DRINK, 1);
        let want = vec![(HEALTH_DRINK, 1), (KITCHEN_KNIFE, 1), (HANDGUN, 15), (FLASHLIGHT, 1), (POCKET_RADIO, 1)];
        assert_eq!(held(&w), want);
        assert_eq!(w.save.items[2].sort_key, HANDGUN - 32);
        assert_eq!(w.save.stats.items_picked_up, 5);
        assert_eq!(w.save.slots_used, 8);
    }

    /// Equal items merge: health items up to 100, ammo up to 200 (a byte's wrap never reached); other equal items
    /// (two first aid kits are health items; two keys) keep the first slot's count.
    #[test]
    fn equal_items_merge() {
        let mut w = world();
        add(&mut w, HEALTH_DRINK, 60);
        add(&mut w, HEALTH_DRINK, 30);
        assert_eq!(held(&w), [(HEALTH_DRINK, 90)]);
        add(&mut w, HEALTH_DRINK, 30);
        assert_eq!(held(&w), [(HEALTH_DRINK, 100)]);
        add(&mut w, HANDGUN_BULLETS, 150);
        add(&mut w, HANDGUN_BULLETS, 45);
        assert_eq!(held(&w)[1], (HANDGUN_BULLETS, 195));
        add(&mut w, HANDGUN_BULLETS, 15);
        assert_eq!(held(&w)[1], (HANDGUN_BULLETS, 200));
        add(&mut w, 64, 1);
        add(&mut w, 64, 3);
        assert_eq!(held(&w), [(HEALTH_DRINK, 100), (64, 1), (HANDGUN_BULLETS, 200)]);
    }

    /// The pack's own order, worked by hand from the game's loops: a gun with no ammo keeps its slot, other emptied
    /// slots are freed; the slots are swapped whole by key in the game's order, the last slot with the key it had
    /// before (0 here: it sorts among the first and its empty slot comes forward); the first item moves up alone, the
    /// rest close the gaps by item and count only, leaving each slot's command where it was.
    #[test]
    fn pack_in_the_games_order() {
        let mut w = world();
        let put = |w: &mut World, i: usize, item: u8, count: u8| {
            w.save.items[i] = ItemSlot { item, count, command: i as u8, sort_key: 0 };
        };
        put(&mut w, 2, POCKET_RADIO, 1);
        put(&mut w, 5, HANDGUN, 0);
        put(&mut w, 6, FIRST_AID_KIT, 0);
        put(&mut w, 9, FIRST_AID_KIT, 2);
        put(&mut w, 12, HEALTH_DRINK, 1);
        put(&mut w, 20, FIRST_AID_KIT, 1);
        let shown = pack(&mut w);
        assert_eq!(shown, 8);
        assert_eq!(held(&w), [(HEALTH_DRINK, 1), (FIRST_AID_KIT, 3), (HANDGUN, 0), (POCKET_RADIO, 1)]);
        // The commands after the swaps: the drink's (12), the last slot's (0: its empty slot came to slot 1), the
        // later kit's (20), the earlier kit's (9).
        let commands: Vec<u8> = w.save.items[..4].iter().map(|s| s.command).collect();
        assert_eq!(commands, [12, 0, 20, 9]);
        // The last slot ends with an emptied slot's key.
        assert_eq!(w.save.items[39].sort_key, 255 - 32);
    }

    /// With nothing in the inventory the pack shows 8 and finds no weapon; with more than 8 items it shows them all
    /// and keeps the screen's choice within them.
    #[test]
    fn slots_shown() {
        let mut w = world();
        w.items.selected = 30;
        assert_eq!(pack(&mut w), 8);
        assert_eq!(w.items.selected, 30, "with no item the game returns before the choice is kept in");
        for (i, item) in [32, 33, 34, 64, 65, 66, 67, 68, 69, 70].into_iter().enumerate() {
            w.save.items[i] = ItemSlot { item, count: 1, ..ItemSlot::default() };
        }
        assert_eq!(pack(&mut w), 10);
        assert_eq!(w.items.selected, 9);
    }

    /// The equipped gun's slot and its spare ammo are found again after a pack; no ammo slot: none spare.
    #[test]
    fn pack_finds_the_weapon_again() {
        let mut w = world();
        w.save.equipped_weapon = HANDGUN;
        add(&mut w, POCKET_RADIO, 1);
        add(&mut w, HANDGUN, 10);
        assert_eq!((w.items.weapon.slot, w.items.weapon.spare), (0, 0));
        add(&mut w, HANDGUN_BULLETS, 30);
        add(&mut w, HEALTH_DRINK, 1);
        assert_eq!((w.items.weapon.slot, w.items.weapon.spare), (1, 30));
        // A melee weapon: its slot only (after the drink).
        w.save.equipped_weapon = KITCHEN_KNIFE;
        w.items.weapon.spare = 7;
        add(&mut w, KITCHEN_KNIFE, 1);
        assert_eq!((w.items.weapon.slot, w.items.weapon.spare), (1, 7));
    }

    /// Taking one out: the count goes down, a slot left with none is freed and packed; a count other than 1 only
    /// looks; an item not among the slots shown is not found.
    #[test]
    fn removing() {
        let mut w = world();
        add(&mut w, 64, 1);
        add(&mut w, HEALTH_DRINK, 2);
        assert!(remove(&mut w, HEALTH_DRINK, 1));
        assert_eq!(held(&w), [(HEALTH_DRINK, 1), (64, 1)]);
        assert!(remove(&mut w, 64, 0));
        assert_eq!(held(&w), [(HEALTH_DRINK, 1), (64, 1)]);
        assert!(remove(&mut w, 64, 1));
        assert_eq!(held(&w), [(HEALTH_DRINK, 1)]);
        assert!(!remove(&mut w, 64, 1));
        w.save.items[9] = ItemSlot { item: 65, count: 1, ..ItemSlot::default() };
        assert!(!remove(&mut w, 65, 1), "slot 9 is past the 8 shown");
    }

    /// The special items count in their 5 bits (wrapping), some only the first time; the plates count once among the
    /// items picked up.
    #[test]
    fn counting_picked_up_items() {
        let mut w = world();
        add(&mut w, 130, 1);
        add(&mut w, 88, 1);
        add(&mut w, 88, 1);
        assert_eq!((w.save.special_items, w.save.inventory_flags), (2, 0x80));
        add(&mut w, 103, 1);
        add(&mut w, 103, 1);
        assert_eq!((w.save.stats.items_picked_up, w.save.inventory_flags), (1, 0x81));
        w.save.special_items = 31;
        add(&mut w, 226, 1);
        assert_eq!(w.save.special_items, 0);
        w.save.special_items = 0b11000;
        assert_eq!(hyper_blaster_colour(&w.save), 3);
        // Only the count's five bits: a save byte holding more (a saved file's) still gives a colour of 0-3.
        w.save.special_items = 0b1110_1000;
        assert_eq!(hyper_blaster_colour(&w.save), 1);
    }

    /// A reload fills the magazine from the spare ammo, as much as there is.
    #[test]
    fn reloading() {
        let m = magazines();
        let (mut loaded, mut spare) = (3, 40);
        reload(&m, 32, &mut loaded, &mut spare);
        assert_eq!((loaded, spare), (15, 28));
        let (mut loaded, mut spare) = (1, 2);
        reload(&m, 34, &mut loaded, &mut spare);
        assert_eq!((loaded, spare), (3, 0));
        let (mut loaded, mut spare) = (6, 9);
        reload(&m, 33, &mut loaded, &mut spare);
        assert_eq!((loaded, spare), (6, 9));
    }

    /// A gun Harry can fire: the loaded gun in his hands, handgun bullets, shells only after their gun.
    #[test]
    fn usable_gun() {
        let mut w = world();
        // The slots end at the 40th: no item 0 among them, none usable.
        assert!(!has_usable_gun(&w));
        w.save.items[0] = ItemSlot { item: SHOTGUN_SHELLS, count: 6, ..ItemSlot::default() };
        w.save.items[1] = ItemSlot { item: SHOTGUN, count: 0, ..ItemSlot::default() };
        assert!(!has_usable_gun(&w), "the shells come before the shotgun");
        w.save.items.swap(0, 1);
        assert!(has_usable_gun(&w));
        let mut w = world();
        w.save.items[0] = ItemSlot { item: HANDGUN, count: 0, ..ItemSlot::default() };
        w.items.weapon = crate::items::Weapon { attack: 32, loaded: 0, spare: 0, slot: 0 };
        assert!(!has_usable_gun(&w));
        w.items.weapon.loaded = 1;
        assert!(has_usable_gun(&w));
        w.save.items[1] = ItemSlot { item: 0, count: 0, ..ItemSlot::default() };
        w.items.weapon.loaded = 0;
        w.save.items[2] = ItemSlot { item: HANDGUN_BULLETS, count: 9, ..ItemSlot::default() };
        assert!(!has_usable_gun(&w), "item 0 ends the search");
    }

    /// The hyper blaster: had, unlocked past the first map by a gun controller or the UFO ending after a game cleared.
    #[test]
    fn hyper_blaster() {
        let mut w = world();
        assert_eq!(hyper_blaster_unlocked(&w.save, true), 0, "the first map");
        w.save.map = 2;
        assert_eq!(hyper_blaster_unlocked(&w.save, false), 0);
        assert_eq!(hyper_blaster_unlocked(&w.save, true), 1);
        w.save.stats.endings_cleared = UFO_ENDING;
        assert_eq!(hyper_blaster_unlocked(&w.save, false), 0, "no game cleared");
        w.save.stats.games_cleared = 1;
        assert_eq!(hyper_blaster_unlocked(&w.save, false), 1);
        assert_eq!(hyper_blaster_mode(&w.save, true), 2);
        w.save.items[5].item = HYPER_BLASTER;
        assert_eq!(hyper_blaster_unlocked(&w.save, false), -1);
    }

    /// The tests' table: a key for every item from 32 to the empty slot's, the empty slot's the highest byte.
    #[test]
    fn the_tests_sort_keys() {
        let keys = sort_keys();
        assert_eq!((keys.len(), keys[255 - 32] as u8, keys[0]), (224, 223, 0));
    }
}
