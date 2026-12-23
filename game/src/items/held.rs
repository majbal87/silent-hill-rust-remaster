// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The item in Harry's hand (facts: the translation's items/held.rs, Version 2's copy): which it is, and its model and
//! picture files, chosen when it changes. The knife, the hammer, the axe and the guns are drawn with Harry's own
//! picture; the other weapons and the cutscene props with their own (the disc's model file names its picture by its
//! material, so its mesh carries it). Harry's drawing draws the model on his hand by its file (chars/models.rs
//! `draw_held`), every one of them read with Harry's own (`read_models`): no model buffer, no picture place.

use super::{FIRST_WEAPON, Items};
use crate::{Services, World};

/// No item in hand.
pub const NOTHING: i32 = -1;

/// The held items with their picture's file (-1: Harry's own) and their model's file, by the game's file numbers.
pub(crate) const HELD_ITEMS: [(i32, i32, i32); 17] = [
    (128, -1, 1498),   // the kitchen knife
    (129, 1502, 1501), // the steel pipe
    (130, 1478, 1477), // the rock drill
    (132, -1, 1483),   // the hammer
    (133, 1476, 1475), // the chainsaw
    (134, 1497, 1496), // the katana
    (135, -1, 1468),   // the axe
    (160, -1, 1484),   // the handgun
    (161, -1, 1503),   // the hunting rifle
    (162, -1, 1504),   // the shotgun
    (163, 1487, 1486), // the hyper blaster
    (164, 1500, 1499), // the phone of a cutscene
    (165, 1480, 1479), // the Flauros
    (166, 1467, 1466), // the Aglaophotis
    (167, 1474, 1473), // the plastic bottle
    (168, 1470, 1469), // the baby
    (169, 1472, 1471), // the blood pack
];

/// The item in Harry's hand: the item (`NOTHING` none), its picture's file (-1: Harry's own) and its model's file (-1:
/// none), and whether a script hid it (the café's handgun until Cybil hands it over, Harry's scripted states).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    pub item: i32,
    pub picture_file: i32,
    pub model_file: i32,
    pub hidden: bool,
}

impl Default for Held {
    /// Nothing in hand, as the map's drawing starts.
    fn default() -> Held {
        Held { item: NOTHING, picture_file: -1, model_file: -1, hidden: false }
    }
}

/// The item in hand shown, or hidden.
pub fn show(w: &mut World, shown: bool) {
    w.items.held.hidden = !shown;
}

/// Nothing in hand (the model freed: the map's drawing starting).
pub fn free(w: &mut World) {
    w.items.held = Held::default();
}

/// Every held item's model (with its picture) read for the drawing, asked with Harry's own model as a session starts
/// (`map::init_world`), before anything can be in his hand: on the card at the next step boundary, and kept. The game
/// shows an item in the step its script puts it in hand, its model read by then (Version 1's scenes wait for the read
/// that `hold` starts, then show it: map1_s02.rs step 12, map3_s03.rs step 2). It reads one at a change because its one
/// buffer holds one; ours holds them all, so no change of the item in hand waits for a read or leaves the hand empty.
pub fn read_models(w: &World, s: &mut Services<'_>) {
    for (_, _, model) in HELD_ITEMS {
        s.loads.ask_drawing(super::view::model_of_file(w, model, 0).as_str());
    }
}

/// Puts `item` (`NOTHING`: none) in Harry's hand unless it is there: its picture and model files chosen (nothing in
/// hand, and an item that is not held, keep Harry's own picture; an item that is not held keeps the last model).
/// Whether a model is to be drawn in hand from now (the original's load of it, 0 when none).
pub fn hold(items: &mut Items, item: i32) -> bool {
    let held = &mut items.held;
    if held.item == item {
        return false;
    }
    held.item = item;
    let entry = HELD_ITEMS.iter().find(|e| e.0 == item);
    held.picture_file = entry.map_or(-1, |e| e.1);
    match entry {
        Some(&(_, _, model)) => {
            held.model_file = model;
            true
        }
        None => false,
    }
}

/// The hand meshes for the weapon of attack `attack` (the game's mesh swap, a byte: the part in its high half, the
/// variant in its low): a melee weapon in the left hand (0x22), a gun in the right (0x13), else the empty right hand
/// (0x01). The character's drawing applies it.
pub fn hand_meshes(attack: i32) -> u8 {
    match attack {
        0 | 1 | 2 | 4 | 5 | 6 | 7 => 0x22,
        32 | 33 | 34 => 0x13,
        _ => 0x01,
    }
}

/// Puts the weapon of Harry's last attack back in his hand (nothing if he had none): the attack is the weapon's item
/// less 128.
pub fn hold_last_weapon(items: &mut Items) -> bool {
    let attack = items.weapon.attack as i32;
    hold(items, if attack != -1 { attack + FIRST_WEAPON as i32 } else { NOTHING })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A weapon's model and picture chosen once; the same item again changes nothing; nothing in hand keeps Harry's
    /// picture and no model is asked.
    #[test]
    fn holding() {
        let mut items = Items::default();
        assert_eq!(items.held.item, NOTHING);
        assert!(hold(&mut items, 129));
        assert_eq!(items.held, Held { item: 129, picture_file: 1502, model_file: 1501, hidden: false });
        assert!(!hold(&mut items, 129));
        assert!(hold(&mut items, 160));
        assert_eq!(items.held, Held { item: 160, picture_file: -1, model_file: 1484, hidden: false });
        assert!(!hold(&mut items, NOTHING));
        assert_eq!(items.held, Held { item: NOTHING, picture_file: -1, model_file: 1484, hidden: false });
    }

    /// The last attack's weapon back in hand: the handgun's attack (32) is item 160; none (-1) is nothing.
    #[test]
    fn last_weapon() {
        let mut items = Items::default();
        items.weapon.attack = 32;
        assert!(hold_last_weapon(&mut items));
        assert_eq!(items.held.item, 160);
        items.weapon.attack = -1;
        hold_last_weapon(&mut items);
        assert_eq!(items.held.item, NOTHING);
        assert_eq!((hand_meshes(0), hand_meshes(33), hand_meshes(-1), hand_meshes(3)), (0x22, 0x13, 0x01, 0x01));
    }
}
