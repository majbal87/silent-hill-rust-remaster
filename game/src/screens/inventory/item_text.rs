// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The selected item's text (the facts of the translation's items/screen.rs `draw_item_text`, Version 2's copy): its
//! name written out a letter a step, then its description two letters a step, on the play state's sub-step (0 the
//! name, 1 the description, 2 both written, 3 "can't use it here", 4 "too dark"). A new item starts over. How far each
//! is written decides when the next starts, so it is a rule; the hand-over writes what it says.

use super::flow::{item, selected};
use super::part;
use crate::items::EMPTY;
use crate::{World, states};

/// The text's steps (the play state's sub-step).
pub(super) const NAME: i32 = 0;
pub(super) const DESCRIPTION: i32 = 1;
pub(super) const BOTH: i32 = 2;
pub(super) const CANT_USE: i32 = 3;
pub(super) const TOO_DARK: i32 = 4;

/// A text written whole.
pub(super) const WHOLE: i32 = 100;
/// The description's letters a step.
const DESCRIPTION_SPEED: i32 = 2;

/// The glyphs: from `'` to `z`, `_` a space, `!` and `&` drawn as others in the range (text.rs).
const FIRST_GLYPH: u8 = b'\'';
const LAST_GLYPH: u8 = b'z';
const SPACE: u8 = b'_';

/// The slot whose item is described: the slot chosen on the ring, its commands, the health picture and the picture
/// looked at; Harry's weapon's slot on the other parts.
pub(super) fn text_slot(w: &World) -> i32 {
    match w.inventory.selection {
        part::RING | part::ITEM_COMMANDS | part::HEALTH | part::INSPECTION => selected(w),
        _ => w.items.weapon.slot as i32,
    }
}

/// Whether the item's text shows on this part: the ring, the equipped weapon, the commands, the health picture, the
/// picture looked at.
pub(super) fn shows(selection: u32) -> bool {
    matches!(selection, part::RING | part::EQUIPPED | part::ITEM_COMMANDS..=part::INSPECTION)
}

/// Whether `text` ends within `length` glyphs (as the font writes it: its zero, or its bytes' end, reached before the
/// glyphs run out).
pub(super) fn ends_within(text: &[u8], length: i32) -> bool {
    let glyphs = text
        .iter()
        .take_while(|&&c| c != 0)
        .filter(|&&c| {
            let c = match c {
                b'!' => b'\\',
                b'&' => b'^',
                c => c,
            };
            c != SPACE && (FIRST_GLYPH..=LAST_GLYPH).contains(&c)
        })
        .count();
    (glyphs as i64) < length as i64
}

/// The item's text's step: a new item starts over (the text's step, both lengths); on a part where it shows, the name
/// is written a letter further (whole once it ends: on to the description), or the description two (whole once it
/// ends: both written). With both written, or a message, the name's count starts again for the ring's item.
pub(super) fn step(w: &mut World) {
    let slot = text_slot(w);
    let it = item(w, slot);
    let group = (it as i32 >> 5) - 1;
    let [described_group, described_index] = w.inventory.described;
    if described_group as i32 != group || described_index != it & 31 {
        states::set_play_step_at(w, 1, NAME);
        w.inventory.name_shown = 0;
        w.inventory.description_shown = 0;
    }
    if !shows(w.inventory.selection) || it == EMPTY {
        return;
    }
    w.inventory.described = [group as u8, it & 31];
    let ring_slot = slot == w.inventory.shown_selected;
    let texts = std::sync::Arc::clone(&w.data);
    let i = &mut w.inventory;
    match w.states.play_steps[1] {
        NAME => {
            i.name_shown = i.name_shown.wrapping_add(1);
            if ends_within(texts.item_texts.name(it as i32), i.name_shown) {
                i.name_shown = WHOLE;
                states::next_play_step_at(w, 1);
            }
        }
        DESCRIPTION => {
            i.description_shown = i.description_shown.wrapping_add(DESCRIPTION_SPEED);
            if ring_slot {
                i.name_shown = 0;
            }
            if ends_within(texts.item_texts.description(it as i32), i.description_shown) {
                i.description_shown = WHOLE;
                states::next_play_step_at(w, 1);
            }
        }
        BOTH | CANT_USE | TOO_DARK => {
            if ring_slot {
                i.name_shown = 0;
            }
        }
        _ => {}
    }
}
