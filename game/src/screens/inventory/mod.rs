// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The inventory screen (the facts of the translation's items/menu.rs, ring.rs, screen.rs, background.rs, overlays.rs,
//! display.rs and camera.rs, Version 2's copies): the ring of Harry's items turning, the equipped weapon above it,
//! the selection frame moving between the screen's parts, an item's commands (use, equip, unequip, reload, on and off,
//! look), a health item used, an item used up shrinking away, a key or note looked at, the way to the options and the
//! paper map, and the way back to the game with the weapon chosen in Harry's hands.
//!
//! The screen runs on the game state's sub-step (`w.states.steps[1]`): 0 opening, 1 the ring (the controller), the
//! commands' steps (5 equip, 6 unequip, 7 reload the equipped gun, 8 reload another, 9 a health item, 11 an item used,
//! 12 "can't use it here", 13-15 the picture looked at, 16 "too dark"), 17-20 leaving (by the equipped weapon, to the
//! options, to the paper map, to the game). Steps 21-25 are the results screen's (its own package's, sharing this
//! game state). The item's text runs on the play state's sub-step (`w.states.play_steps[1]`, the game's own reuse of
//! it here): 0 its name written out, 1 its description, 2 both written, 3 "can't use it here", 4 "too dark".
//!
//! Each step the rules run in the game's order (`flow::update`): the music under the menu, the play time, the
//! sub-step's work and the controller, then the ring's step, the item's text, Harry's health picture (its flicker takes
//! the game's random draws), the selection frame's trail. The 2D drawing reads the World at the original's places in
//! that order (`draw`); the ring and the equipped weapon are handed to the item view (`items_shown`: the engine's E3).
//!
//! Fixed numbers, who decided them (GUARD.md's four questions):
//! - The sub-steps, the parts, the commands, the 7 ring items and the equipped weapon, the frame's 8 steps, the shrink's
//!   9 frames, the ring's 8 frames a slot, the items' places and turns, the inspection's 32 and 64 frames, the health
//!   picture's 164-row sweep and its 64-step colour band: the game's own.
//! - Removed: the 10 shown items' models, coordinate systems, lights and the projection kept and put back (the item
//!   view draws by what the rules say); the map's loadable items copied (the item view takes each item's model by its
//!   number); the pictures' places in the console's picture memory (each picture is read by its name); the Japanese
//!   version's two counters (this is the USA disc's game).

mod draw;
mod flow;
mod health;
mod item_text;
mod leave;
mod ring;
#[cfg(test)]
mod tests;

use engine::Services;
use engine::named::Value;

use crate::World;

pub use flow::prepare;

/// The sub-steps (`w.states.steps[1]`).
pub mod step {
    pub const OPEN: i32 = 0;
    pub const RING: i32 = 1;
    pub const EQUIP: i32 = 5;
    pub const UNEQUIP: i32 = 6;
    pub const RELOAD_EQUIPPED: i32 = 7;
    pub const RELOAD_OTHER: i32 = 8;
    pub const HEALTH: i32 = 9;
    pub const USED: i32 = 11;
    pub const CANT_USE: i32 = 12;
    pub const INSPECT: i32 = 13;
    pub const INSPECT_SHOWN: i32 = 14;
    pub const INSPECT_CLOSE: i32 = 15;
    pub const TOO_DARK: i32 = 16;
    pub const LEAVE: i32 = 17;
    pub const TO_OPTIONS: i32 = 18;
    pub const TO_MAP: i32 = 19;
    pub const TO_GAME: i32 = 20;
    /// The results screen's sub-steps: set up, shown, the save prompt, to the save screen, to the title.
    pub const RESULTS: i32 = 21;
    pub const RESULTS_SHOWN: i32 = 22;
    pub const SAVE_PROMPT: i32 = 23;
    pub const TO_SAVE_SCREEN: i32 = 24;
    pub const TO_TITLE: i32 = 25;
}

/// The screen's parts: the ring, the equipped weapon, Exit, Option, Map, the selected item's commands, the equipped
/// weapon's commands, Harry's health picture (a health item used), the picture looked at.
pub mod part {
    pub const RING: u32 = 0;
    pub const EQUIPPED: u32 = 1;
    pub const EXIT: u32 = 2;
    pub const OPTIONS: u32 = 3;
    pub const MAP: u32 = 4;
    pub const ITEM_COMMANDS: u32 = 5;
    pub const EQUIPPED_COMMANDS: u32 = 6;
    pub const HEALTH: u32 = 7;
    pub const INSPECTION: u32 = 8;
    /// How many parts have a frame.
    pub const COUNT: usize = 9;
}

/// An item's commands (kept in its slot's command byte): use (a health item), use, equip, unequip, equip or reload,
/// unequip or reload, on or off, reload, look, use or look, none usable here, none.
pub mod command {
    pub const USE_HEALTH: u8 = 0;
    pub const USE: u8 = 1;
    pub const EQUIP: u8 = 2;
    pub const UNEQUIP: u8 = 3;
    pub const EQUIP_RELOAD: u8 = 4;
    pub const UNEQUIP_RELOAD: u8 = 5;
    pub const ON_OFF: u8 = 6;
    pub const RELOAD: u8 = 7;
    pub const LOOK: u8 = 8;
    pub const USE_LOOK: u8 = 9;
    pub const UNUSABLE: u8 = 10;
    pub const NONE: u8 = 11;
}

/// The ring's items shown (around the selected slot: three before it, three after) and the equipped weapon's place
/// among the items shown.
pub const RING_ITEMS: usize = 7;
pub const EQUIPPED: usize = 7;

/// The inventory screen's state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inventory {
    /// The part selected, and the command chosen in the commands' box (0 the first).
    pub selection: u32,
    pub command: i32,
    /// The ring keeps turning while a direction is held.
    pub scrolling: bool,
    /// How far the selection frame has moved to the part selected (8: there), and the part it comes from.
    pub frame_step: i32,
    pub previous_part: i32,
    /// The slot the ring shows selected (it follows the slot chosen, `w.items.selected`, a slot a turn), and the
    /// frames of a turn, a command's animation or the picture's opening (`scroll`).
    pub shown_selected: i32,
    pub scroll: i32,
    /// The ring's items and the equipped weapon as shown.
    pub shown: [Shown; 8],
    /// The ammo's slot of the gun reloaded (-1 none).
    pub ammo_slot: i32,
    /// How far the picture looked at has opened (0-64).
    pub opening: i32,
    /// The picture looked at: its file (none: the item has none).
    pub picture: Option<i32>,
    /// Its request in the file queue, and Harry's health picture's (the hand-over draws them once in).
    pub picture_request: Option<u32>,
    pub portrait_request: Option<u32>,
    /// The item last described (its group less 1 and its number in it, the game's bytes), and how far its name and
    /// description are written.
    pub described: [u8; 2],
    pub name_shown: i32,
    pub description_shown: i32,
    /// Harry's health picture.
    pub health: health::HealthPicture,
    /// The selection frame's trail: its last four places (the newest first), four corners each (from the screen's
    /// centre).
    pub trail: [[[i16; 2]; 4]; 4],
    /// Harry's attack as the screen opened (the way back settles him when it changed).
    pub opened_with_attack: i8,
    /// What the map part says this step: why the paper map can't be looked at (none: nothing).
    pub map_message: Option<MapMessage>,
}

/// One item shown in 3D: the slot it shows (-1 none), its scale (4.12, the three axes alike), its turn about the up
/// axis (4096 a turn) and its place before the item camera (256 units a metre).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub slot: i32,
    pub scale: i32,
    pub turn: i16,
    pub place: [i32; 3],
}

impl Default for Shown {
    /// None shown, at full size, unturned, at the camera.
    fn default() -> Shown {
        Shown { slot: -1, scale: FULL_SCALE, turn: 0, place: [0; 3] }
    }
}

/// Why the paper map can't be looked at: too dark, or no map of this place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapMessage {
    TooDark,
    NoMap,
}

/// Full size (4.12).
const FULL_SCALE: i32 = 4096;

/// The inventory screen's game state, once a step.
pub fn update(w: &mut World, s: &mut Services<'_>) {
    flow::update(w, s)
}

/// An item shown in the item view: the item, its slot and whether it is the equipped weapon (its name in the view),
/// its place before the item camera (256 units a metre), its tilt (pitch and roll) and turn (4096 a turn), its scale
/// (4.12), how much its view is squashed as it comes near (4.12 of itself taken off: the ring's items; the game takes it
/// off the light's matrix alone, so it dims the item's lights), whether it is drawn see-through (the game's choice per
/// item).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemShown {
    pub item: u8,
    pub slot: i32,
    pub equipped: bool,
    pub place: [i32; 3],
    pub angles: [i16; 3],
    pub scale: i32,
    pub squash: i32,
    pub see_through: bool,
}

/// The items the item view shows this step (the hand-over's to the engine's item view, E3): the ring's items whose
/// slot holds one, then the equipped weapon. The item camera stands 40 metres back from the middle, looking ahead; the
/// screen is the game's 1,000 units from the eye; each item is lit by two white lights (one from the camera toward the
/// item, one along x) and a quarter-bright ambient light, the ring's items squashed as they come near.
pub fn items_shown(w: &World) -> Vec<ItemShown> {
    draw::items_shown(w)
}

/// The items the item view shows when the screen opens: after an ending the results' (screens/results.rs), else
/// Harry's (the ring and the equipped weapon are among them).
pub fn items_ahead(w: &World) -> Vec<u8> {
    if flow::opens_on_results(w) {
        return crate::screens::results::ITEMS.to_vec();
    }
    w.save.items.iter().map(|slot| slot.item).filter(|&item| item != crate::saves::record::NO_ITEM).collect()
}

/// The inventory's values for the named line: `inventory.step` (the sub-step), `inventory.selection`,
/// `inventory.command`, `inventory.frame` (the frame's step and the part it comes from), `ring.selected` (the slot
/// chosen and the slot the ring shows selected), `ring.scroll`, `ring.slots` (the slots shown), `ring.scales`,
/// `inventory.opening`, `inventory.text` (the text's step, how far the name and description are written) and
/// `inventory.health` (the health picture's scan row, band step and row, flicker step and row).
pub fn named(w: &World, put: &mut dyn FnMut(&str, Value)) {
    let int = |n: i64| Value::Int(n);
    let list = |v: &[i64]| Value::List(v.iter().map(|&n| Value::Int(n)).collect());
    let i = &w.inventory;
    put("inventory.step", int(w.states.steps[1] as i64));
    put("inventory.selection", int(i.selection as i64));
    put("inventory.command", int(i.command as i64));
    put("inventory.frame", list(&[i.frame_step as i64, i.previous_part as i64]));
    put("ring.selected", list(&[w.items.selected as i64, i.shown_selected as i64]));
    put("ring.scroll", int(i.scroll as i64));
    put("ring.slots", list(&i.shown.iter().map(|s| s.slot as i64).collect::<Vec<_>>()));
    put("ring.scales", list(&i.shown.iter().map(|s| s.scale as i64).collect::<Vec<_>>()));
    put("inventory.opening", int(i.opening as i64));
    put("inventory.text", list(&[w.states.play_steps[1] as i64, i.name_shown as i64, i.description_shown as i64]));
    let h = &i.health;
    put("inventory.health", list(&[h.scan_row as i64, h.band_step as i64, h.band_row as i64, h.flicker_step as i64, h.flicker_row as i64]));
}
