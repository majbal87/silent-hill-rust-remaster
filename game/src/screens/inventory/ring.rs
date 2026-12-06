// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The ring of items and what the commands do to them (the facts of the translation's items/ring.rs and display.rs
//! `scroll_ring`, Version 2's copies): the ring turned to the selected slot (eight steps a slot), a weapon equipped
//! or put away, a gun reloaded, a health item used, an item used up, the picture looked at opening and closing. An
//! item used up shrinks away over the shrink's frames and its slot is emptied. When a command is done the sub-step goes
//! back to the ring (an item used: to leaving) and the slots' commands are set again.

use engine::Services;

use super::flow::{count, end_command, item, selected, set_count, set_item, set_sub_step, slots};
use super::{EQUIPPED, RING_ITEMS, part, step};
use crate::items::{self, EMPTY, inventory};
use crate::{World, maths};

/// The frames an item takes to grow in or shrink away (the count reaches it on the last), and to turn the ring a slot.
const SHRINK_FRAMES: i32 = 9;
const TURN_FRAMES: i32 = 8;
/// The picture looked at: its frames opening, and how far it opens once shown; its frames closing.
const OPENING: i32 = 32;
const OPENED: i32 = 64;
const CLOSING: i32 = 9;

/// A scale step of a growing or shrinking item (an eighth of full size, 4.12).
const SCALE_STEP_SHIFT: i32 = 9;
const FULL_SCALE: i32 = 4096;

/// The selected item's place (a quarter of a metre down, 4 m before the camera's middle), a ring item's height, how
/// far back the ring's middle is, and where an item beyond three slots goes (40 m to the right: out of sight). The
/// equipped weapon's place: 2.5 m up.
const SELECTED_PLACE: [i32; 3] = [0, 64, -1024];
const RING_HEIGHT: i32 = 64;
const RING_BACK: i32 = -1024;
const OUT_OF_SIGHT: i32 = 40 << 8;
pub(super) const EQUIPPED_PLACE: [i32; 3] = [0, -640, 0];
/// The slots either side of the selected one the ring shows.
const RING_REACH: i32 = 3;

/// The selected item turns 16 a step one way, the equipped weapon 32 the other.
const SELECTED_TURN: i16 = 16;
const EQUIPPED_TURN: i16 = 32;

/// The health items and what each gives (4.12): the health drink 40, the first aid kit 80, the ampoule 100 and 300 of
/// saturation; the most health; its sound, at the left, at a quarter loudness.
const HEALTH_DRINK: u8 = items::HEALTH_DRINK;
const FIRST_AID_KIT: u8 = items::FIRST_AID_KIT;
const AMPOULE: u8 = items::AMPOULE;
const MOST_HEALTH: i32 = 100 << 12;
const HEALTH_SOUND: i32 = 1325;
const HEALTH_SOUND_BALANCE: i32 = -64;
const HEALTH_SOUND_LOUDNESS: i32 = 64;

/// Items used up: the story items (from the lobby key to the first weapon) and the gasoline tank.
const FIRST_STORY_ITEM: u8 = 64;
const GASOLINE_TANK: u8 = items::GASOLINE_TANK;

/// A gun's ammo is its number + 32; a weapon's attack its number less 128.
const AMMO_AFTER_GUN: i32 = 32;
const FIRST_WEAPON: i32 = items::FIRST_WEAPON as i32;

/// The ring's items shown turned by one slot (`step` 7 turning left, -7 right): the item that was `step` slots beyond
/// slot `slot` (round the inventory) shows `slot` now (the first shown, if none was).
pub(super) fn turn_ring(w: &mut World, step: i32, slot: i32) {
    let count = slots(w);
    let gone = super::flow::rem(slot + step + count, count);
    let shown = &mut w.inventory.shown;
    let at = shown[..RING_ITEMS].iter().position(|s| s.slot == gone).unwrap_or(0);
    shown[at].slot = slot;
}

/// Ring item `n`'s place for its offset from the selected slot (`angle`: the offset by 1024 a slot, plus the turn's
/// part), as the ring curves away: across by a third of the sine of a third of the angle, back by the sine of a
/// quarter of it.
fn ring_place(w: &World, angle: i32, back_angle: i32) -> [i32; 3] {
    let x = maths::sin(&w.data, angle / 3) / 3;
    let z = maths::sin(&w.data, back_angle).wrapping_abs() + RING_BACK;
    [x, RING_HEIGHT, z]
}

/// Slot `slot`'s offset from slot `from`, the shorter way round the inventory.
fn offset_from(w: &World, slot: i32, from: i32) -> i32 {
    let count = slots(w);
    if (slot - from).abs() >= count >> 1 {
        if slot == from {
            0
        } else if from < slot {
            slot - from - count
        } else {
            count - (from - slot)
        }
    } else {
        slot - from
    }
}

/// The ring's step and the command running, by the sub-step (see the module's note); then the selected item turns
/// and the equipped weapon turns the other way.
pub(super) fn step(w: &mut World, s: &mut Services<'_>) {
    match w.states.steps[1] {
        step::RING => turn(w),
        step::EQUIP => equip(w, s),
        step::UNEQUIP => unequip(w, s),
        step::RELOAD_EQUIPPED => reload_equipped(w),
        step::RELOAD_OTHER => reload_other(w),
        step::HEALTH => use_health(w, s),
        step::USED => used(w),
        step::INSPECT => {
            let i = &mut w.inventory;
            i.opening = (i.opening + 1).clamp(0, OPENING);
            i.scroll = (i.scroll + 1).clamp(0, OPENING);
            if i.scroll == OPENING && w.files.length() == 0 {
                set_sub_step(w, step::INSPECT_SHOWN);
            }
        }
        step::INSPECT_SHOWN => {
            w.inventory.opening = (w.inventory.opening + 1).clamp(0, OPENED);
            let close = super::flow::pressed(w, super::flow::ACTION) || super::flow::pressed(w, super::flow::CANCEL);
            if close && w.inventory.opening == OPENED {
                let i = &mut w.inventory;
                i.scroll = 0;
                i.frame_step = 0;
                i.opening = 0;
                set_sub_step(w, step::INSPECT_CLOSE);
            }
        }
        step::INSPECT_CLOSE => {
            let i = &mut w.inventory;
            i.opening += 2;
            i.scroll = (i.scroll + 1).clamp(0, CLOSING);
            if i.opening > OPENING {
                i.scroll = 0;
                i.selection = part::RING;
                i.opening = 0;
                i.frame_step = 0;
                w.states.steps[1] = step::RING;
                w.states.steps[2] = 0;
            }
        }
        _ => {}
    }
    let chosen = selected(w);
    let i = &mut w.inventory;
    for shown in i.shown[..RING_ITEMS].iter_mut().filter(|s| s.slot == chosen) {
        shown.turn = shown.turn.wrapping_sub(SELECTED_TURN);
    }
    i.shown[EQUIPPED].turn = i.shown[EQUIPPED].turn.wrapping_add(EQUIPPED_TURN);
}

/// The ring: settled on the slot chosen (every item at full size, each in its place on the curve), or turning to it
/// a step at a time (eight a slot; the way it turns by which side the chosen slot is on), items beyond three slots out
/// of sight.
fn turn(w: &mut World) {
    let chosen = selected(w);
    for shown in w.inventory.shown[..RING_ITEMS].iter_mut() {
        shown.scale = FULL_SCALE;
    }
    if chosen == w.inventory.shown_selected {
        for n in 0..RING_ITEMS {
            let slot = w.inventory.shown[n].slot;
            if slot == -1 {
                continue;
            }
            if slot == chosen {
                let shown = &mut w.inventory.shown[n];
                shown.scale = FULL_SCALE;
                shown.place = SELECTED_PLACE;
                continue;
            }
            let offset = offset_from(w, slot, chosen);
            let place = ring_place(w, offset << 10, (offset << 10) >> 2);
            let shown = &mut w.inventory.shown[n];
            shown.place = place;
            shown.turn = (-(offset << 10) / 3) as i16;
        }
        return;
    }
    let count = slots(w);
    let i = &mut w.inventory;
    i.scroll += 1;
    let current = i.shown_selected;
    if chosen == current + 1 || current - chosen == count - 1 {
        i.scroll = -i.scroll;
    }
    if i.scroll.abs() == TURN_FRAMES {
        i.scroll = 0;
        i.shown_selected = chosen;
    }
    for n in 0..RING_ITEMS {
        let slot = w.inventory.shown[n].slot;
        if slot == -1 {
            continue;
        }
        let current = w.inventory.shown_selected;
        let offset = offset_from(w, slot, current);
        let scroll = w.inventory.scroll;
        let (place, turn) = if scroll != 0 {
            let angle = (offset << 10) + (scroll << 7);
            let turn = (offset << 10) / 3 + (scroll << 7) / 3;
            (Some(ring_place(w, angle, angle >> 2)), Some((-turn) as i16))
        } else if slot == current {
            (Some(SELECTED_PLACE), None)
        } else {
            (Some(ring_place(w, offset << 10, (offset << 10) / 4)), Some((-(offset << 10) / 3) as i16))
        };
        let shown = &mut w.inventory.shown[n];
        if let Some(place) = place {
            shown.place = place;
        }
        if let Some(turn) = turn {
            shown.turn = turn;
        }
        if !(-RING_REACH..=RING_REACH).contains(&offset) {
            shown.place[0] = OUT_OF_SIGHT;
        }
    }
    w.inventory.scroll = w.inventory.scroll.abs();
}

/// Equipping the weapon chosen: on the first frame Harry's attack, slot and ammo are the weapon's (a gun's loaded the
/// slot's count, its spare the count of its ammo's slot; a melee weapon one), and it grows in over the shrink's frames;
/// then it is the save's equipped weapon, back to the ring, the commands set again, the motor weapons' sounds reset.
fn equip(w: &mut World, s: &mut Services<'_>) {
    let chosen = selected(w);
    if w.inventory.scroll == 0 {
        let weapon = item(w, chosen);
        w.items.weapon.attack = (weapon as i32 + FIRST_WEAPON) as i8;
        w.items.weapon.slot = (chosen & 0xFF) as i8;
        w.inventory.shown[EQUIPPED].slot = chosen;
        if items::group(weapon) == items::GUNS {
            w.items.weapon.loaded = count(w, chosen);
            w.items.weapon.spare = 0;
            for n in 0..slots(w) {
                if item(w, n) as i32 == weapon as i32 + AMMO_AFTER_GUN {
                    w.items.weapon.spare = count(w, n);
                }
            }
        } else {
            w.items.weapon.loaded = 1;
        }
    }
    w.inventory.scroll += 1;
    if w.inventory.scroll == SHRINK_FRAMES {
        let weapon = item(w, chosen);
        w.save.equipped_weapon = weapon;
        w.inventory.scroll = 0;
        w.items.weapon.attack = (weapon as i32 + FIRST_WEAPON) as i8;
        w.items.weapon.slot = chosen as i8;
        w.inventory.selection = part::RING;
        end_command(w, step::RING);
        super::flow::set_commands(w);
        crate::combat::weapons::step_motor_sounds(w, Some(s), 0, -1);
    } else {
        w.inventory.shown[EQUIPPED].scale = w.inventory.scroll << SCALE_STEP_SHIFT;
    }
    w.inventory.shown[EQUIPPED].place = EQUIPPED_PLACE;
}

/// Putting the weapon away: it shrinks away; then no weapon, back to the ring, the commands set again, the motor
/// weapons' sounds reset.
fn unequip(w: &mut World, s: &mut Services<'_>) {
    w.inventory.scroll += 1;
    if w.inventory.scroll == SHRINK_FRAMES {
        w.save.equipped_weapon = 0;
        w.items.weapon.attack = -1;
        w.items.weapon.slot = -1;
        w.inventory.scroll = 0;
        w.inventory.selection = part::RING;
        end_command(w, step::RING);
        super::flow::set_commands(w);
        crate::combat::weapons::step_motor_sounds(w, Some(s), 0, -1);
    } else {
        w.inventory.shown[EQUIPPED].scale = FULL_SCALE - (w.inventory.scroll << SCALE_STEP_SHIFT);
    }
    w.inventory.shown[EQUIPPED].place = EQUIPPED_PLACE;
}

/// Reloading the equipped gun from its spare ammo (on the first frame): the gun's and the ammo's slots take the new
/// counts. Ammo used up shrinks away (the ammo selected, or the ammo's slot after the gun).
fn reload_equipped(w: &mut World) {
    if w.inventory.scroll == 0 {
        w.inventory.ammo_slot = -1;
        let weapon = w.items.weapon;
        let (mut loaded, mut spare) = (weapon.loaded as i32, weapon.spare as i32);
        inventory::reload(&w.data.magazines, weapon.attack as u8, &mut loaded, &mut spare);
        w.items.weapon.spare = spare as u8;
        w.items.weapon.loaded = loaded as u8;
        set_count(w, weapon.slot as i32, loaded as u8);
        let ammo = item(w, weapon.slot as i32) as i32 + AMMO_AFTER_GUN;
        if let Some(n) = (0..slots(w)).find(|&n| item(w, n) as i32 == ammo) {
            set_count(w, n, w.items.weapon.spare);
            w.inventory.ammo_slot = n;
        }
    }
    let chosen = selected(w);
    let next = w.items.weapon.slot as i32 + 1;
    if count(w, chosen) == 0 && items::group(item(w, chosen)) == items::AMMO {
        use_up(w, chosen, chosen);
    } else if count(w, next) == 0 && w.inventory.ammo_slot != -1 {
        use_up_next(w, next);
    } else {
        finish(w);
    }
}

/// Reloading a gun not equipped (on the first frame): the ammo selected fills its gun (and the equipped gun's ammo
/// follows it), or the gun selected takes from its ammo. Ammo used up shrinks away: the ammo selected, or the gun's
/// ammo's slot (the slot after the gun).
fn reload_other(w: &mut World) {
    let chosen = selected(w);
    let mut emptied = -1;
    if w.inventory.scroll == 0 {
        w.inventory.ammo_slot = -1;
        let it = item(w, chosen) as i32;
        if items::group(it as u8) == items::AMMO {
            for n in 0..slots(w) {
                if item(w, n) as i32 != it - AMMO_AFTER_GUN {
                    continue;
                }
                let gun = (it - AMMO_AFTER_GUN - FIRST_WEAPON) as u8;
                let missing = inventory::magazine(&w.data.magazines, gun) as i32 - count(w, n) as i32;
                let (in_gun, in_box) = (count(w, n) as i32, count(w, chosen) as i32);
                if in_box >= missing {
                    set_count(w, n, (in_gun + missing) as u8);
                    set_count(w, chosen, (in_box - missing) as u8);
                } else {
                    set_count(w, n, (in_gun + in_box) as u8);
                    set_count(w, chosen, 0);
                }
                if item(w, n) as i32 == w.items.weapon.attack as i32 + FIRST_WEAPON {
                    w.items.weapon.loaded = count(w, n);
                    w.items.weapon.spare = count(w, chosen);
                }
            }
        } else {
            for n in 0..slots(w) {
                if item(w, n) as i32 != it + AMMO_AFTER_GUN {
                    continue;
                }
                w.inventory.ammo_slot = n;
                let gun = (it - FIRST_WEAPON) as u8;
                let missing = inventory::magazine(&w.data.magazines, gun) as i32 - count(w, chosen) as i32;
                let (in_gun, in_box) = (count(w, chosen) as i32, count(w, n) as i32);
                if in_box >= missing {
                    set_count(w, chosen, (in_gun + missing) as u8);
                    set_count(w, n, (in_box - missing) as u8);
                } else {
                    emptied = n;
                    set_count(w, chosen, (in_gun + in_box) as u8);
                    set_count(w, n, 0);
                }
            }
        }
    }
    if count(w, chosen) == 0 && items::group(item(w, chosen)) == items::AMMO {
        use_up(w, chosen, chosen);
    } else if emptied >= 0 && count(w, emptied) == 0 {
        // The gun's ammo used up: it shrinks from the first frame (the original shrank the gun on this one).
        use_up(w, chosen, emptied);
    } else if count(w, chosen + 1) == 0 && w.inventory.ammo_slot != -1 {
        use_up_next(w, chosen + 1);
    } else {
        finish(w);
    }
}

/// A health item used (on the first frame): Harry's health up by the item (an ampoule also fills his saturation), its
/// sound, one fewer. The last one shrinks away and its slot is emptied; then back to the ring.
fn use_health(w: &mut World, s: &mut Services<'_>) {
    let chosen = selected(w);
    if w.inventory.scroll == 0 {
        let it = item(w, chosen);
        if it == HEALTH_DRINK || it == FIRST_AID_KIT || it == AMPOULE {
            let health = &mut w.harry.health;
            match it {
                FIRST_AID_KIT => *health = health.wrapping_add(80 << 12),
                HEALTH_DRINK => *health = health.wrapping_add(40 << 12),
                _ => {
                    *health = health.wrapping_add(100 << 12);
                    w.save.health_saturation = 300 << 12;
                }
            }
            crate::sound::requests::play(w, s, HEALTH_SOUND, HEALTH_SOUND_BALANCE, HEALTH_SOUND_LOUDNESS);
            w.harry.health = w.harry.health.clamp(0, MOST_HEALTH);
            set_count(w, chosen, count(w, chosen).wrapping_sub(1));
        }
    }
    w.inventory.scroll += 1;
    if count(w, chosen) == 0 {
        if w.inventory.scroll == SHRINK_FRAMES {
            set_item(w, chosen, EMPTY);
            w.inventory.scroll = 0;
            w.inventory.selection = part::RING;
            end_command(w, step::RING);
            super::flow::set_commands(w);
        } else {
            shrink(w, chosen);
        }
    } else if w.inventory.scroll == SHRINK_FRAMES {
        w.inventory.scroll = 0;
        w.inventory.selection = part::RING;
        end_command(w, step::RING);
    }
}

/// An item used (on the first frame a story item or the gasoline tank is used up): it shrinks away, its slot is
/// emptied, and the screen is left (sub-step 17).
fn used(w: &mut World) {
    let chosen = selected(w);
    if w.inventory.scroll == 0 {
        let it = item(w, chosen);
        if (FIRST_STORY_ITEM..FIRST_WEAPON as u8).contains(&it) || it == GASOLINE_TANK {
            set_count(w, chosen, 0);
        }
    }
    w.inventory.scroll += 1;
    if count(w, chosen) == 0 {
        if w.inventory.scroll == SHRINK_FRAMES {
            set_item(w, chosen, EMPTY);
            w.inventory.scroll = 0;
            w.inventory.selection = part::RING;
            end_command(w, step::LEAVE);
        } else {
            shrink(w, chosen);
        }
    }
}

/// The ring's items showing slot `slot` shrunk by the frames passed.
fn shrink(w: &mut World, slot: i32) {
    let scale = FULL_SCALE - (w.inventory.scroll << SCALE_STEP_SHIFT);
    for shown in w.inventory.shown[..RING_ITEMS].iter_mut().filter(|s| s.slot == slot) {
        shown.scale = scale;
    }
}

/// Ammo used up: slot `shrinking` shrinks away; at the end the selected slot `slot` is emptied, back to the ring, the
/// commands set again.
fn use_up(w: &mut World, slot: i32, shrinking: i32) {
    w.inventory.scroll += 1;
    w.inventory.selection = part::RING;
    if w.inventory.scroll == SHRINK_FRAMES {
        set_item(w, slot, EMPTY);
        w.inventory.scroll = 0;
        end_command(w, step::RING);
        super::flow::set_commands(w);
    } else {
        shrink(w, shrinking);
    }
}

/// The slot after the gun (its ammo) used up: it shrinks away, then is emptied; the commands set again, back to the
/// ring.
fn use_up_next(w: &mut World, slot: i32) {
    w.inventory.selection = part::RING;
    w.inventory.scroll += 1;
    if w.inventory.scroll == SHRINK_FRAMES {
        set_item(w, slot, EMPTY);
        w.inventory.scroll = 0;
        super::flow::set_commands(w);
        w.inventory.selection = part::RING;
        end_command(w, step::RING);
    } else {
        shrink(w, slot);
    }
}

/// Nothing used up: the command's frames run out, then back to the ring.
fn finish(w: &mut World) {
    w.inventory.selection = part::RING;
    w.inventory.scroll += 1;
    if w.inventory.scroll == SHRINK_FRAMES {
        w.inventory.scroll = 0;
        end_command(w, step::RING);
    }
}
