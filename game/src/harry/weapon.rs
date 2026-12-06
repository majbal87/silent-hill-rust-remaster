// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's weapon as his own parts take it (translation actor/combat.rs:1396-1450, actor/player/setup.rs:72-120,
//! sounds.rs:218-236, scripts.rs:150-170, gfx/chara_model.rs's held item; Version 2's copies): the weapon equipped
//! (its statuses 56-75, its attack's height, and for a weapon other than the last its sounds and its keyframe set
//! asked for), his weapon taken from the save as a game starts, the ammo a gun's reload moves, the weapon a map keeps
//! while his hand is empty, and the held item's part on his hand.
//!
//! His weapon itself (its attack, ammo and slot) is kept once, in `w.items.weapon`; the tables it takes are the
//! combat's (`combat::weapons`).
//!
//! The fixed numbers, and who decided them: the weapons' sound tasks, the phone held in the left hand: the game's.

use engine::Services;

use super::anims::{EMPTY, RIGHT_HAND, anim_info_of, ask_keyframes, swap_meshes};
use crate::World;
use crate::combat::weapons::{self, attack};
use crate::items::{self, inventory};

/// A gun's ammo's item: the gun's number plus 32.
const AMMO_AFTER_GUN: i32 = 32;

/// The sound task of weapon attack `attack`'s sounds (sounds.rs:222-236): the melee weapons share one, the chainsaw,
/// the rock drill and each gun have their own; other attacks have none.
fn sound_task(attack: i32) -> Option<i32> {
    Some(match attack {
        0 | 1 | 4 | 6 | 7 => 164,
        attack::CHAINSAW => 169,
        attack::ROCK_DRILL => 163,
        attack::HANDGUN => 166,
        attack::HUNTING_RIFLE => 167,
        attack::SHOTGUN => 168,
        attack::HYPER_BLASTER => 165,
        _ => return None,
    })
}

/// The sounds of weapon attack `attack` loaded (sounds.rs:222-236).
pub fn load_weapon_sounds(w: &mut World, s: &mut Services<'_>, attack: i32) {
    if let Some(task) = sound_task(attack) {
        crate::sound::request(w, s, task);
    }
}

/// Harry set up for the weapon he holds (combat.rs:1396-1450): the combat's tables for it taken (his target dropped);
/// its statuses 56-75 put in his anim table and the height its attack comes from kept; for a weapon other than the
/// one last loaded, its sounds loaded and its keyframe set asked for. With no weapon only the combat's empty info is
/// taken.
pub fn equip(w: &mut World, s: &mut Services<'_>) {
    let attack = w.items.weapon.attack as i32;
    let Some(e) = weapons::equip_weapon(w, attack) else { return };
    w.harry.anims.weapon = e.anims.iter().map(|a| a.as_ref().map(anim_info_of)).collect();
    w.harry.aim.attack_height = e.equip.attack_height;
    if e.changed {
        load_weapon_sounds(w, s, attack);
        w.harry.weapon_keyframes.held = Some(e.equip.animation_file);
        ask_keyframes(w, s, e.equip.animation_file, true);
    }
}

/// Harry's weapon taken from the save as a game starts or loads (setup.rs:86-103): the equipped weapon, a melee weapon
/// or a gun, gives his weapon's attack, its slot and its count as the ammo loaded, and a gun its ammo's count as the
/// spare; anything else, none. He is not aiming. A weapon not found in the inventory has no slot and no ammo (the
/// original read the count past the inventory's last slot: a bug, fixed).
pub fn take_weapon_from_save(w: &mut World) {
    let equipped = w.save.equipped_weapon;
    let group = items::group(equipped);
    let weapon = &mut w.items.weapon;
    if group == items::MELEE_WEAPONS || group == items::GUNS {
        let find = |item: i32| w.save.items.iter().position(|s| s.item as i32 == item);
        let slot = find(equipped as i32);
        weapon.attack = (equipped as i32 - items::FIRST_WEAPON as i32) as i8;
        weapon.loaded = slot.map_or(0, |i| w.save.items[i].count);
        weapon.slot = slot.map_or(-1, |i| i as i8);
        weapon.spare = if group == items::MELEE_WEAPONS {
            0
        } else {
            find(equipped as i32 + AMMO_AFTER_GUN).map_or(0, |i| w.save.items[i].count)
        };
    } else {
        *weapon = items::Weapon::default();
    }
    w.harry.aiming = 0;
}

/// A gun's reload: what its magazine lacks moved from the spare ammo into it (none without spare ammo).
pub(super) fn reload(w: &mut World) {
    let weapon = &mut w.items.weapon;
    if weapon.spare == 0 {
        return;
    }
    let (mut loaded, mut spare) = (weapon.loaded as i32, weapon.spare as i32);
    inventory::reload(&w.data.magazines, weapon.attack as u8, &mut loaded, &mut spare);
    (weapon.loaded, weapon.spare) = (loaded as u8, spare as u8);
}

/// The gun's ammo written back to the inventory: every slot of the gun its loaded ammo, every slot of its ammo the
/// spare.
pub(super) fn write_ammo(w: &mut World) {
    let weapon = w.items.weapon;
    let attack = weapon.attack as i32;
    for slot in w.save.items.iter_mut() {
        if slot.item as i32 == attack + items::FIRST_WEAPON as i32 {
            slot.count = weapon.loaded;
        }
        if slot.item as i32 == attack + items::FIRST_WEAPON as i32 + AMMO_AFTER_GUN {
            slot.count = weapon.spare;
        }
    }
}

/// Empties Harry's right hand for a moment (scripts.rs:156-163): his weapon's attack kept by the map, the hand's part
/// swapped for the empty hand.
pub fn empty_hand(w: &mut World) {
    w.harry.aim.kept_weapon_attack = w.items.weapon.attack;
    w.items.weapon.attack = attack::NONE as i8;
    swap_meshes(w, RIGHT_HAND | EMPTY);
}

/// The hand's part swapped for the empty hand, the weapon's attack as it is (a script state that puts the item away).
pub(super) fn show_empty_hand(w: &mut World) {
    swap_meshes(w, RIGHT_HAND | EMPTY);
}

/// Gives Harry back the weapon attack the map kept (scripts.rs:165-167).
pub fn restore_weapon(w: &mut World) {
    w.items.weapon.attack = w.harry.aim.kept_weapon_attack;
}

/// The phone, held in the left hand; Harry's hands' bones.
const PHONE: i32 = 164;
const LEFT_HAND_BONE: usize = 6;
const RIGHT_HAND_BONE: usize = 10;

/// The item in Harry's hand as one more part of him (gfx/chara_model.rs's held item): its model's and picture's files
/// (-1: Harry's own picture) and the bone it rides on (the phone the left hand's, the rest the right's). None with
/// nothing in hand. The hand-over draws it with his parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldPart {
    pub model_file: i32,
    pub picture_file: i32,
    pub bone: usize,
}

pub fn held_part(w: &World) -> Option<HeldPart> {
    let held = w.items.held;
    if held.item == items::held::NOTHING || held.model_file == -1 || held.hidden {
        return None;
    }
    let bone = if held.item == PHONE { LEFT_HAND_BONE } else { RIGHT_HAND_BONE };
    Some(HeldPart { model_file: held.model_file, picture_file: held.picture_file, bone })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saves::ItemSlot;

    fn world() -> World {
        let mut w = crate::items::testing::world();
        w.save.items[0] = ItemSlot { item: 32, count: 2, ..Default::default() };
        w.save.items[1] = ItemSlot { item: items::HANDGUN, count: 4, ..Default::default() };
        w.save.items[2] = ItemSlot { item: items::HANDGUN_BULLETS, count: 30, ..Default::default() };
        w
    }

    /// The handgun equipped in the save: attack 32, slot 1, its 4 loaded, its 30 bullets spare; the knife: no spare;
    /// nothing: none.
    #[test]
    fn weapon_from_save() {
        let mut w = world();
        w.save.equipped_weapon = items::HANDGUN;
        w.harry.aiming = 1;
        take_weapon_from_save(&mut w);
        assert_eq!(w.items.weapon, items::Weapon { attack: 32, loaded: 4, spare: 30, slot: 1 });
        assert_eq!(w.harry.aiming, 0);
        w.save.items[3] = ItemSlot { item: items::KITCHEN_KNIFE, count: 1, ..Default::default() };
        w.save.equipped_weapon = items::KITCHEN_KNIFE;
        take_weapon_from_save(&mut w);
        assert_eq!(w.items.weapon, items::Weapon { attack: 0, loaded: 1, spare: 0, slot: 3 });
        w.save.equipped_weapon = 0;
        take_weapon_from_save(&mut w);
        assert_eq!(w.items.weapon, items::Weapon::default());
    }

    /// The reload tops the handgun's 15 up from the spare, and the ammo is written back to both slots.
    #[test]
    fn reload_and_write_back() {
        let mut w = world();
        w.items.weapon = items::Weapon { attack: 32, loaded: 4, spare: 30, slot: 1 };
        reload(&mut w);
        assert_eq!((w.items.weapon.loaded, w.items.weapon.spare), (15, 19));
        write_ammo(&mut w);
        assert_eq!((w.save.items[1].count, w.save.items[2].count), (15, 19));
    }

    /// Equipping the handgun: its 20 anim entries from the table's 78th as statuses 56-75, its attack's height, its
    /// keyframe set (file 108) asked for once; with no weapon nothing of Harry's changes.
    #[test]
    fn equipping_the_handgun() {
        use crate::records::maps::CharacterAnim;
        let mut d = crate::chars::testing::data();
        d.tables3d.weapon_infos = vec![Default::default(); 11];
        d.tables3d.weapon_keyframes = vec![Default::default(); 76];
        d.tables3d.weapon_anims = (0..150).map(|i| CharacterAnim { start_keyframe: 568 + i, ..Default::default() }).collect();
        let mut w = crate::chars::testing::world(d);
        w.items.weapon.attack = 32;
        let dir = std::path::Path::new("/nonexistent");
        crate::chars::testing::with_services(dir, |s| equip(&mut w, s));
        assert_eq!(super::super::anim_info(&w.harry, 56).map(|i| i.start_keyframe), Some(568 + 78));
        assert_eq!(super::super::anim_info(&w.harry, 75).map(|i| i.start_keyframe), Some(568 + 97));
        assert_eq!((w.harry.aim.attack_height, w.harry.weapon_keyframes.held), (-0x1600, Some(108)));
        w.items.weapon.attack = -1;
        crate::chars::testing::with_services(dir, |s| equip(&mut w, s));
        assert!(super::super::anim_info(&w.harry, 56).is_some(), "kept with no weapon");
    }

    /// The hand emptied keeps the attack; given back.
    #[test]
    fn empty_hand_and_back() {
        let mut w = world();
        w.items.weapon.attack = 32;
        empty_hand(&mut w);
        assert_eq!((w.items.weapon.attack, w.harry.aim.kept_weapon_attack), (-1, 32));
        restore_weapon(&mut w);
        assert_eq!(w.items.weapon.attack, 32);
    }

    /// The handgun in hand rides on the right hand with Harry's picture; the phone on the left; nothing, none.
    #[test]
    fn held_parts() {
        let mut w = world();
        assert_eq!(held_part(&w), None);
        crate::items::held::hold(&mut w.items, 160);
        assert_eq!(held_part(&w), Some(HeldPart { model_file: 1484, picture_file: -1, bone: 10 }));
        crate::items::held::hold(&mut w.items, 164);
        assert_eq!(held_part(&w).map(|p| p.bone), Some(6));
    }
}

/// Puts the weapon of attack kind `attack` in Harry's hand (the inventory's equip, `screens::inventory`).
pub fn attach_weapon(w: &mut World, attack: i32) {
    super::anims::swap_meshes(w, items::held::hand_meshes(attack) as i32);
}
