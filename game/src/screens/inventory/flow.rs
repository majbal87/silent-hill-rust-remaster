// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The inventory's flow (the facts of the translation's items/menu.rs and screen.rs `open`, `prepare`; Version 2's
//! copies): the screen opened, the controller moving the selection between the parts and turning the ring, an item's
//! commands chosen and run, the screen left for the game, the options or the paper map.

use engine::Services;
use engine::controller::Buttons;
use engine::draw2d::Screen;

use super::draw::{self, Links};
use super::{EQUIPPED, MapMessage, RING_ITEMS, Shown, command, part, step};
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::items::{self, EMPTY, FLASHLIGHT, POCKET_RADIO, inventory};
use crate::{GameState, LoadWait, World, fade, sound, states};

/// The menu sounds: an error, the cursor, cancel, confirm; their balance (left, middle, right) and loudness.
pub(super) const SOUND_ERROR: i32 = 1304;
pub(super) const SOUND_MOVE: i32 = 1305;
pub(super) const SOUND_CANCEL: i32 = 1306;
pub(super) const SOUND_CONFIRM: i32 = 1307;
pub(super) const LEFT: i32 = -64;
pub(super) const MIDDLE: i32 = 0;
pub(super) const RIGHT: i32 = 64;
const LOUDNESS: i32 = 64;

/// The actions in the options' controls: enter, cancel, action, item.
pub(super) const ENTER: usize = 0;
pub(super) const CANCEL: usize = 1;
pub(super) const ACTION: usize = 3;
const ITEM: usize = 11;

/// The screen: 320 wide, two fields (448 lines) while it shows; one field (224 lines) as it is left.
const SCREEN: Screen = Screen { width: 320, height: 448 };
const LEFT_SCREEN: Screen = Screen { width: 320, height: 224 };
/// The least frames a step while it shows; its fade-in's speed (a whole fade in a third of a second).
const LEAST_FRAMES: i32 = 1;
const FADE_SPEED: i32 = 3 * 4096;

/// The stick pushed past the dead zone (the game's 64 of its 128 a side) reads its own directions, else the D-pad's.
const DEAD_ZONE: i32 = 64;

/// Items with commands of their own: Flauros, the unknown liquid (the Aglaophotis); the antique shop key marks the
/// antique shop on the paper map when looked at after the map was picked up (story flags 171 and 944).
const FLAUROS: u8 = 100;
const UNKNOWN_LIQUID: u8 = 102;
const ANTIQUE_SHOP_KEY: u8 = 76;
const MAP_PICKED_UP: i32 = 171;
const ANTIQUE_SHOP_MARKED: i32 = 944;
/// The keys and notes looked at, each by its picture's file.
const KEY_PICTURES: [(u8, i32); 12] = [
    (66, 1881),
    (67, 1871),
    (68, 1868),
    (78, 1874),
    (79, 1875),
    (80, 1876),
    (81, 1877),
    (82, 1878),
    (71, 1872),
    (112, 1894),
    (76, 1796),
    (70, 1870),
];
const NOTE_PICTURES: [(u8, i32); 3] = [(83, 1981), (84, 1947), (113, 1933)];
/// The notes (look) and the keys with a picture (use or look).
const NOTES: [u8; 3] = [83, 84, 113];
const KEYS_LOOKED_AT: [u8; 12] = [66, 67, 68, 70, 71, 76, 78, 79, 80, 81, 82, 112];

/// Harry's health picture's file.
const PORTRAIT_FILE: i32 = 1485;
/// The Options' picture's file (asked for as the screen fades out to the options).
const OPTIONS_PICTURE_FILE: i32 = 1919;

/// The places: the radio is silent in the sewers (map 29) and in Alessa's dream (36); the Aglaophotis is used on Cybil
/// in map 37 (her place within 0.7 m on the ground and 0.3 m in height, Harry doing nothing), with story flag 448.
const SEWERS: i32 = 29;
const DREAM: i32 = 36;
const CYBIL_FIGHT: i32 = 37;
const CYBIL_REACH: i32 = 2867;
const CYBIL_HEIGHT: i32 = 1228;
const AGLAOPHOTIS_USED: i32 = 448;

/// The ending reached (bits 0-4 of the save's ending byte) and the results seen (bit 6): the results' way.
const ENDING_REACHED: i32 = 0x1F;

/// Whether the screen opens on the results (an ending reached: `open`).
pub(super) fn opens_on_results(w: &World) -> bool {
    w.save.stats.ending_reached as i32 & ENDING_REACHED != 0
}
const RESULTS_SEEN: i32 = 0x40;

/// The radio on, in the save's item toggles.
const RADIO_ON: u32 = 1;

/// A gun controller is never plugged in (no such controller here).
const GUN_CONTROLLER: bool = false;

/// The ring's items around the selected slot: from three before it.
const RING_BEFORE: i32 = 3;

// ---- The slots ----

/// Slot `slot` of the inventory (none past its slots: the original read and wrote the save's bytes there, which no
/// play reaches).
fn slot_at(w: &World, slot: i32) -> Option<&crate::saves::ItemSlot> {
    usize::try_from(slot).ok().and_then(|i| w.save.items.get(i))
}

/// Slot `slot`'s item (none: empty), count (none: 0) and command (none: none).
pub(super) fn item(w: &World, slot: i32) -> u8 {
    slot_at(w, slot).map_or(EMPTY, |s| s.item)
}
pub(super) fn count(w: &World, slot: i32) -> u8 {
    slot_at(w, slot).map_or(0, |s| s.count)
}
pub(super) fn command_of(w: &World, slot: i32) -> u8 {
    slot_at(w, slot).map_or(command::NONE, |s| s.command)
}

/// Slot `slot`'s item and count changed (nothing past the slots).
pub(super) fn set_item(w: &mut World, slot: i32, v: u8) {
    if let Some(s) = usize::try_from(slot).ok().and_then(|i| w.save.items.get_mut(i)) {
        s.item = v;
    }
}
pub(super) fn set_count(w: &mut World, slot: i32, v: u8) {
    if let Some(s) = usize::try_from(slot).ok().and_then(|i| w.save.items.get_mut(i)) {
        s.count = v;
    }
}

/// The slots shown.
pub(super) fn slots(w: &World) -> i32 {
    w.save.slots_used as i32
}

/// The slot chosen.
pub(super) fn selected(w: &World) -> i32 {
    w.items.selected as i32
}

/// `a` % `b` as the game takes it (the remainder's sign the dividend's; none for 0: a slot count is never 0).
pub(super) fn rem(a: i32, b: i32) -> i32 {
    a.checked_rem(b).unwrap_or(0)
}

// ---- Steps, sounds, buttons ----

/// The sub-step to `step`, the third counter from 0.
pub(super) fn set_sub_step(w: &mut World, step: i32) {
    w.states.steps[1] = step;
    w.states.steps[2] = 0;
}

/// A command's end: the sub-step back to `step`, the third counter kept.
pub(super) fn end_command(w: &mut World, step: i32) {
    w.states.steps[1] = step;
}

/// A menu sound at `balance`.
pub(super) fn sound(w: &mut World, s: &mut Services<'_>, sound: i32, balance: i32) {
    sound::requests::play(w, s, sound, balance, LOUDNESS);
}

/// Whether one of action `action`'s buttons was pressed this step.
pub(super) fn pressed(w: &World, action: usize) -> bool {
    let pressed = w.input.pads.first().map_or(Buttons::NONE, |p| p.pressed);
    pressed.any(w.options.controls[action])
}

/// The selection frame starts moving to part `to`.
fn select(w: &mut World, to: u32) {
    w.inventory.frame_step = 1;
    w.inventory.selection = to;
}

/// Too dark to look: the flashlight usable here, off, and either light dark.
pub(super) fn too_dark(w: &World) -> bool {
    let env = &w.environment;
    env.current.preset.flags & FLASHLIGHT_ALLOWED != 0
        && !env.flashlight_on
        && (env.blended[0].preset.flags & DARK != 0 || env.blended[1].preset.flags & DARK != 0)
}

/// Harry has the paper map of this part of the town.
pub(super) fn has_map(w: &World) -> bool {
    let paper = w.save.paper_map as u32;
    paper < u32::BITS && w.save.paper_maps >> paper & 1 != 0
}

/// The directions this step: pressed, repeated, and held (left and right).
#[derive(Clone, Copy, Debug, Default)]
struct Directions {
    up_pressed: bool,
    down_pressed: bool,
    left_pressed: bool,
    right_pressed: bool,
    up_repeated: bool,
    down_repeated: bool,
    right_repeated: bool,
    left_held: bool,
    right_held: bool,
}

/// A stick's value in the game's 128ths of its travel a side (-128 to 127).
fn stick_128ths(value: f32) -> i32 {
    ((value * 128.0).floor() as i32).clamp(-128, 127)
}

/// The directions from the player's controller: the left stick's own when it is pushed past the dead zone, else the
/// game's four directions (the D-pad's and the stick's).
fn read_directions(w: &World) -> Directions {
    let Some(pad) = w.input.pads.first() else { return Directions::default() };
    let (x, y) = (stick_128ths(pad.left.x), stick_128ths(pad.left.y));
    let pushed = !(-DEAD_ZONE..DEAD_ZONE).contains(&y) || !(-DEAD_ZONE..DEAD_ZONE).contains(&x);
    let [up, right, down, left] = if pushed {
        [Buttons::LEFT_STICK_UP, Buttons::LEFT_STICK_RIGHT, Buttons::LEFT_STICK_DOWN, Buttons::LEFT_STICK_LEFT]
    } else {
        [Buttons::MOVE_UP, Buttons::MOVE_RIGHT, Buttons::MOVE_DOWN, Buttons::MOVE_LEFT]
    };
    Directions {
        up_pressed: pad.pressed.any(up),
        down_pressed: pad.pressed.any(down),
        left_pressed: pad.pressed.any(left),
        right_pressed: pad.pressed.any(right),
        up_repeated: pad.repeated.any(up),
        down_repeated: pad.repeated.any(down),
        right_repeated: pad.repeated.any(right),
        left_held: pad.held.any(left),
        right_held: pad.held.any(right),
    }
}

// ---- Before the screen ----

/// Before the screen opens (the status screen's load calls it): the ammo in Harry's gun and in his pockets put back in
/// their slots (an emptied ammo slot packed away), the selection frame's trail cleared, Harry's health picture asked
/// for.
pub fn prepare(w: &mut World, s: &mut Services<'_>) {
    let weapon = w.items.weapon;
    if weapon.slot != -1 {
        set_count(w, weapon.slot as i32, weapon.loaded);
    }
    // A gun's ammo is its number + 32 (no gun in hand: no slot, so no ammo is his; the original read the byte before
    // the slots).
    let gun = item(w, weapon.slot as i32);
    for i in 0..slots(w) {
        let ammo = item(w, i);
        if items::group(ammo) == items::AMMO && ammo as i32 == gun as i32 + 32 {
            set_count(w, i, weapon.spare);
            if count(w, i) == 0 {
                set_item(w, i, EMPTY);
            }
            w.save.slots_used = inventory::pack(w) as u8;
            break;
        }
    }
    w.inventory.trail = Default::default();
    w.inventory.portrait_request = Some(crate::screens::logos::read_picture(w, s, PORTRAIT_FILE));
}

// ---- The screen, once a step ----

/// The screen's step: the music under the menu, the play time (but on the results), the sub-step's work (see the
/// module's note), then the ring's step, the item's text, the health picture and the frame's trail, and the drawing.
pub(super) fn update(w: &mut World, s: &mut Services<'_>) {
    crate::text::keep_font(w, s);
    let sub_step = w.states.steps[1];
    // A step held for the file queue goes on where it waited (the original waited inside the step).
    if w.clock.load_wait == LoadWait::None {
        w.inventory.map_message = None;
        sound::requests::update_under_menu(w, s);
        if sub_step < step::RESULTS {
            w.save.count_play_time(w.clock.delta_time_raw);
        }
    }
    let mut draw_commands = false;
    match sub_step {
        step::OPEN => {
            open(w, s);
            return;
        }
        step::RING
        | step::EQUIP
        | step::UNEQUIP
        | step::RELOAD_EQUIPPED
        | step::RELOAD_OTHER
        | step::HEALTH
        | step::USED
        | step::CANT_USE
        | step::INSPECT
        | step::TOO_DARK => {
            if selected(w) == w.inventory.shown_selected
                && w.states.game_state == GameState::InventoryScreen
                && fade::fade_idle(w)
            {
                let kept = w.states.steps[2];
                update_selection(w, s);
                w.states.steps[2] = kept;
            }
            draw_commands = true;
            // The item's text says why, on the play state's sub-step.
            match w.states.steps[1] {
                step::CANT_USE => {
                    set_sub_step(w, step::RING);
                    states::set_play_step_at(w, 1, super::item_text::CANT_USE);
                }
                step::TOO_DARK => {
                    set_sub_step(w, step::RING);
                    states::set_play_step_at(w, 1, super::item_text::TOO_DARK);
                }
                _ => {}
            }
        }
        step::LEAVE => leave(w, s),
        step::TO_OPTIONS => {
            if fade::faded_out(w) || w.clock.load_wait != LoadWait::None {
                if w.clock.load_wait == LoadWait::None {
                    fade::refresh_screen(w, s.canvas, LEFT_SCREEN);
                }
                if !crate::frame::wait_for_loads(w, s) {
                    return;
                }
                w.inventory.described = [0xFF; 2];
                states::set_game_state(w, GameState::Options);
                set_sub_step(w, 0);
                return;
            }
        }
        step::TO_MAP => {
            if fade::faded_out(w) {
                states::set_game_state(w, GameState::PaperMapScreen);
                return;
            }
        }
        step::TO_GAME => {
            if fade::faded_out(w) || w.clock.load_wait != LoadWait::None {
                if w.clock.load_wait == LoadWait::None {
                    fade::refresh_screen(w, s.canvas, LEFT_SCREEN);
                    super::leave::equip_chosen(w, s);
                    w.save.slots_used = inventory::pack(w) as u8;
                    items::held::hold_last_weapon(&mut w.items);
                    // A scripted state may have put the held item away: it is shown again (Version 1's menu.rs:385).
                    items::held::show(w, true);
                }
                if !crate::frame::wait_for_loads(w, s) {
                    return;
                }
                states::set_game_state(w, GameState::InGame);
                return;
            }
        }
        // The results screen's sub-steps.
        step::RESULTS..=step::TO_TITLE => {
            crate::screens::results::update(w, s);
            return;
        }
        _ => {}
    }
    let mut links = Links::default();
    if draw_commands {
        draw::commands(w, s, &mut links);
    }
    if w.states.steps[1] < step::RESULTS {
        super::ring::step(w, s);
        super::item_text::step(w);
        super::health::step(w);
        draw::step_trail(w);
        draw::screen(w, s, &mut links);
        draw::scroll_arrows(w, &mut links);
    }
    links.flush(s.canvas);
}

/// Opening: the results' way after an ending; the hyper blaster given when it is unlocked; the screen set up, the
/// radio stopped, the ring from the slot chosen, the part the screen comes back to (from the status load the ring, from
/// the options Option, from the paper map Map), the item used cleared (the original's, each time it opens), the items
/// shown and their commands; then the ring.
fn open(w: &mut World, s: &mut Services<'_>) {
    let ending = w.save.stats.ending_reached as i32;
    if opens_on_results(w) {
        set_sub_step(w, step::RESULTS);
        return;
    }
    if ending & RESULTS_SEEN != 0 && w.states.previous == GameState::SaveScreen {
        // Back to the title after the results' save.
        crate::screens::results::to_title(w, s);
        return;
    }
    if inventory::hyper_blaster_unlocked(&w.save, GUN_CONTROLLER) == 1 {
        inventory::add(w, items::HYPER_BLASTER, 1);
    }
    fade::init_screen(w, s.canvas, SCREEN);
    w.clock.min_frames = LEAST_FRAMES;
    fade::start_fade_in(w);
    w.fade.speed = FADE_SPEED;
    sound::requests::stop_radio(w, s);
    let i = &mut w.inventory;
    i.scrolling = true;
    i.frame_step = 0;
    i.command = 0;
    i.shown_selected = w.items.selected as i32;
    let back_to = match w.states.previous {
        GameState::LoadStatusScreen => Some(part::RING),
        GameState::Options => Some(part::OPTIONS),
        GameState::PaperMapScreen => Some(part::MAP),
        _ => None,
    };
    if let Some(to) = back_to {
        i.selection = to;
        i.previous_part = to as i32;
        // The held turning belongs to the ring: put on the Options or the Map, the cursor starts with none (the original
        // kept it set, so a direction held on the way back up turned the ring half way there).
        i.scrolling = to == part::RING;
    }
    w.events.used_item = 0;
    set_up(w);
    set_commands(w);
    set_sub_step(w, step::RING);
}

/// The screen's items set up: the health picture, the item's text and the ring's turn from the start; Harry's attack
/// noted; the items shown at full size, unturned: the seven slots around the one chosen (three before it, three after,
/// round the inventory) and Harry's equipped weapon (raised 2.5 m).
fn set_up(w: &mut World) {
    let first = rem(selected(w) - RING_BEFORE + slots(w), slots(w));
    let count = slots(w);
    let equipped = w.save.equipped_weapon;
    let equipped_slot = (0..count).find(|&i| item(w, i) == equipped).unwrap_or(-1);
    let i = &mut w.inventory;
    i.health.open();
    i.name_shown = 0;
    i.description_shown = 0;
    i.scroll = 0;
    i.opened_with_attack = w.items.weapon.attack;
    i.opening = 0;
    i.shown = [Shown::default(); 8];
    for (n, shown) in i.shown[..RING_ITEMS].iter_mut().enumerate() {
        shown.slot = rem(first + n as i32, count);
    }
    i.shown[EQUIPPED].slot = equipped_slot;
    i.shown[EQUIPPED].place = super::ring::EQUIPPED_PLACE;
}

/// The selection, once the frame has moved far enough (half way to the ring, all the way elsewhere), on the
/// controller: the ring turned, the selection moved between the parts, a part's commands or picture opened, the screen
/// left. The frame moves on a step each time (the part it came from kept once there).
fn update_selection(w: &mut World, s: &mut Services<'_>) {
    let d = read_directions(w);
    let i = &mut w.inventory;
    i.frame_step += 1;
    if i.frame_step >= 8 {
        i.previous_part = i.selection as i32;
    }
    i.frame_step = i.frame_step.clamp(0, 8);
    if w.states.steps[1] != step::RING {
        return;
    }
    let far_enough = if i.selection == part::RING { 3 } else { 7 };
    if i.frame_step <= far_enough {
        return;
    }
    let there = i.frame_step == 8;
    match i.selection {
        part::RING => ring_input(w, s, d, there),
        part::EQUIPPED => {
            if d.down_pressed {
                w.inventory.frame_step = 1;
                sound(w, s, SOUND_MOVE, MIDDLE);
                w.inventory.selection = part::RING;
            } else if pressed(w, ENTER) {
                w.inventory.frame_step = 1;
                w.inventory.command = 0;
                if command_of(w, w.items.weapon.slot as i32) != command::NONE {
                    w.inventory.selection = part::EQUIPPED_COMMANDS;
                    sound(w, s, SOUND_CONFIRM, MIDDLE);
                }
            } else if pressed(w, CANCEL) {
                select(w, part::EXIT);
                sound(w, s, SOUND_CANCEL, MIDDLE);
            } else if pressed(w, ITEM) {
                sound(w, s, SOUND_CANCEL, MIDDLE);
                leave(w, s);
            }
        }
        part::EXIT => {
            if d.up_pressed {
                w.inventory.frame_step = 1;
                sound(w, s, SOUND_MOVE, MIDDLE);
                w.inventory.selection = part::RING;
            } else if d.left_pressed {
                w.inventory.frame_step = 1;
                sound(w, s, SOUND_MOVE, LEFT);
                w.inventory.selection = part::OPTIONS;
            } else if d.right_pressed {
                w.inventory.frame_step = 1;
                sound(w, s, SOUND_MOVE, RIGHT);
                w.inventory.selection = part::MAP;
            } else if pressed(w, ITEM) || pressed(w, ENTER) || pressed(w, CANCEL) {
                sound(w, s, SOUND_CANCEL, MIDDLE);
                leave(w, s);
            }
        }
        part::OPTIONS => {
            if d.up_pressed {
                w.inventory.frame_step = 1;
                sound(w, s, SOUND_MOVE, MIDDLE);
                w.inventory.selection = part::RING;
            } else if d.right_pressed || pressed(w, CANCEL) {
                w.inventory.frame_step = 1;
                let moved = d.right_pressed && !pressed(w, CANCEL);
                sound(w, s, if moved { SOUND_MOVE } else { SOUND_CANCEL }, MIDDLE);
                w.inventory.selection = part::EXIT;
            } else if pressed(w, ENTER) {
                sound(w, s, SOUND_CONFIRM, LEFT);
                fade::start_fade_out(w);
                set_sub_step(w, step::TO_OPTIONS);
                w.options_screen.background = Some(crate::screens::logos::read_picture(w, s, OPTIONS_PICTURE_FILE));
            } else if pressed(w, ITEM) {
                sound(w, s, SOUND_CANCEL, MIDDLE);
                leave(w, s);
            }
        }
        part::MAP => {
            if d.up_pressed {
                w.inventory.frame_step = 1;
                sound(w, s, SOUND_MOVE, MIDDLE);
                w.inventory.selection = part::RING;
            } else if d.left_pressed || pressed(w, CANCEL) {
                w.inventory.frame_step = 1;
                let moved = d.left_pressed && !pressed(w, CANCEL);
                sound(w, s, if moved { SOUND_MOVE } else { SOUND_CANCEL }, MIDDLE);
                w.inventory.selection = part::EXIT;
            } else if pressed(w, ENTER) {
                if !too_dark(w) && has_map(w) {
                    // The paper map's markings read as the screen fades out (the paper map screen reads its own map as
                    // it opens, and only another floor's markings).
                    sound(w, s, SOUND_CONFIRM, RIGHT);
                    crate::screens::paper_map::read_markings(w, s, w.save.paper_map as i32);
                    fade::start_fade_out(w);
                    set_sub_step(w, step::TO_MAP);
                } else {
                    sound(w, s, SOUND_ERROR, RIGHT);
                }
            } else if pressed(w, ITEM) {
                sound(w, s, SOUND_CANCEL, MIDDLE);
                leave(w, s);
            }
            w.inventory.map_message = if !has_map(w) {
                Some(MapMessage::NoMap)
            } else if too_dark(w) {
                Some(MapMessage::TooDark)
            } else {
                None
            };
        }
        part::ITEM_COMMANDS | part::EQUIPPED_COMMANDS => {
            let slot = if w.inventory.selection == part::ITEM_COMMANDS { selected(w) } else { w.items.weapon.slot as i32 };
            let commands = commands_in(command_of(w, slot));
            if d.down_repeated {
                if w.inventory.command < commands - 1 {
                    w.inventory.frame_step = 1;
                    w.inventory.command += 1;
                    sound(w, s, SOUND_MOVE, RIGHT);
                }
            } else if d.up_repeated {
                if w.inventory.command > 0 {
                    w.inventory.frame_step = 1;
                    w.inventory.command -= 1;
                    sound(w, s, SOUND_MOVE, RIGHT);
                }
            } else if pressed(w, ENTER) {
                w.inventory.frame_step = 1;
                run_command(w, s, slot);
                let sound_made = if w.states.steps[1] == step::CANT_USE { SOUND_ERROR } else { SOUND_CONFIRM };
                sound(w, s, sound_made, RIGHT);
            } else if pressed(w, CANCEL) {
                w.inventory.frame_step = 1;
                w.inventory.command = 0;
                w.inventory.selection = part::RING;
                sound(w, s, SOUND_CANCEL, MIDDLE);
            }
        }
        part::INSPECTION => w.inventory.frame_step = 1,
        _ => {}
    }
}

/// How many commands a command byte offers: one, two (one above the other), or none.
pub(super) fn commands_in(c: u8) -> i32 {
    match c {
        command::USE_HEALTH | command::USE | command::EQUIP | command::UNEQUIP | command::RELOAD | command::LOOK => 1,
        command::EQUIP_RELOAD | command::UNEQUIP_RELOAD | command::ON_OFF | command::USE_LOOK => 2,
        _ => 0,
    }
}

/// The ring selected: left and right turn it a slot (held, it keeps turning; right also on the repeat), up to the
/// equipped weapon (when Harry has one), cancel or down to Exit, enter to the item's commands (Flauros, and the
/// flashlight where there is none, refuse; an item unusable here says so), the item button leaves; otherwise the
/// turning stops.
fn ring_input(w: &mut World, s: &mut Services<'_>, d: Directions, there: bool) {
    let scrolling = w.inventory.scrolling;
    if (d.left_pressed && there) || (d.left_held && (scrolling || there)) {
        w.inventory.scrolling = true;
        start_turning(w, s, LEFT);
        let count = slots(w);
        w.items.selected = rem(selected(w) + count - 1, count) as u8;
        let back = slots(w) - RING_BEFORE;
        let slot = rem(selected(w) + back, slots(w));
        super::ring::turn_ring(w, 7, slot);
    } else if ((d.right_pressed || d.right_repeated) && there) || (d.right_held && (scrolling || there)) {
        if d.right_pressed || d.right_held {
            w.inventory.scrolling = true;
        }
        start_turning(w, s, RIGHT);
        w.items.selected = rem(selected(w) + 1, slots(w)) as u8;
        let slot = rem(selected(w) + RING_BEFORE, slots(w));
        super::ring::turn_ring(w, -7, slot);
    } else if d.up_pressed && there {
        w.inventory.frame_step = 1;
        if w.items.weapon.attack >= 0 {
            w.inventory.selection = part::EQUIPPED;
            sound(w, s, SOUND_MOVE, MIDDLE);
        }
    } else if (pressed(w, CANCEL) || d.down_pressed) && there {
        w.inventory.frame_step = 1;
        sound(w, s, if d.down_pressed { SOUND_MOVE } else { SOUND_CANCEL }, MIDDLE);
        w.inventory.selection = part::EXIT;
    } else if pressed(w, ENTER) && w.inventory.frame_step >= 8 {
        let slot = selected(w);
        let it = item(w, slot);
        if it == FLAUROS || (w.environment.no_flashlight && it == FLASHLIGHT) {
            sound(w, s, SOUND_ERROR, RIGHT);
        } else if command_of(w, slot) == command::UNUSABLE {
            set_sub_step(w, step::CANT_USE);
            sound(w, s, SOUND_ERROR, RIGHT);
        } else {
            w.inventory.frame_step = 1;
            w.inventory.command = 0;
            if command_of(w, slot) != command::NONE {
                w.inventory.selection = part::ITEM_COMMANDS;
                sound(w, s, SOUND_CONFIRM, RIGHT);
            }
        }
    } else if !pressed(w, ITEM) {
        w.inventory.scrolling = false;
    } else {
        sound(w, s, SOUND_CANCEL, MIDDLE);
        leave(w, s);
    }
}

/// The ring starts turning a slot (`balance` the sound's side): the frame part way, the command from the first.
fn start_turning(w: &mut World, s: &mut Services<'_>, balance: i32) {
    w.inventory.frame_step = 2;
    w.inventory.command = 0;
    sound(w, s, SOUND_MOVE, balance);
}

/// Leaving for the game: the screen fades out, Harry set up for the weapon chosen (the third counter kept).
fn leave(w: &mut World, s: &mut Services<'_>) {
    let kept = w.states.steps[2];
    fade::start_fade_out(w);
    set_sub_step(w, step::TO_GAME);
    crate::harry::equip(w, s);
    w.states.steps[2] = kept;
}

/// The command chosen for slot `slot`: the flashlight or radio on or off, the picture looked at (unless too dark), an
/// item used, a weapon equipped or put away, a gun reloaded, a health item used; by the sub-step it moves to.
fn run_command(w: &mut World, s: &mut Services<'_>, slot: i32) {
    let it = item(w, slot);
    let chosen = w.inventory.command;
    match command_of(w, slot) {
        command::ON_OFF => {
            w.inventory.frame_step = 1;
            w.inventory.selection = part::RING;
            let on = chosen == 0;
            match it {
                FLASHLIGHT if on => w.environment.flashlight_on(&mut w.save.item_toggles),
                FLASHLIGHT => {
                    w.environment.flashlight_off(&mut w.save.item_toggles);
                    w.chars.on_harry.switched_off_in_item_screen = true;
                }
                POCKET_RADIO if on => w.save.item_toggles |= RADIO_ON,
                POCKET_RADIO => w.save.item_toggles &= !RADIO_ON,
                _ => {}
            }
            set_sub_step(w, step::RING);
        }
        command::USE_LOOK => {
            if chosen == 0 {
                use_item(w, slot);
            } else if too_dark(w) {
                set_sub_step(w, step::TOO_DARK);
            } else {
                inspect(w);
                if it == ANTIQUE_SHOP_KEY && w.save.story_flag(MAP_PICKED_UP) {
                    w.save.set_story_flag(ANTIQUE_SHOP_MARKED);
                }
                read_picture(w, s, it, &KEY_PICTURES);
            }
        }
        command::LOOK => {
            if too_dark(w) {
                set_sub_step(w, step::TOO_DARK);
            } else {
                inspect(w);
                read_picture(w, s, it, &NOTE_PICTURES);
            }
        }
        command::USE_HEALTH => {
            select(w, part::HEALTH);
            set_sub_step(w, step::HEALTH);
        }
        command::USE => use_item(w, slot),
        command::EQUIP => {
            select(w, part::EQUIPPED);
            set_sub_step(w, step::EQUIP);
        }
        command::UNEQUIP => {
            select(w, part::EQUIPPED);
            set_sub_step(w, step::UNEQUIP);
        }
        command::RELOAD => {
            w.inventory.frame_step = 1;
            reload(w, slot);
        }
        c @ (command::EQUIP_RELOAD | command::UNEQUIP_RELOAD) => {
            w.inventory.frame_step = 1;
            if chosen == 0 {
                w.inventory.selection = part::EQUIPPED;
                set_sub_step(w, if c == command::EQUIP_RELOAD { step::EQUIP } else { step::UNEQUIP });
            } else {
                reload(w, slot);
            }
        }
        _ => {}
    }
}

/// The selection moves to the picture looked at.
fn inspect(w: &mut World) {
    select(w, part::INSPECTION);
    set_sub_step(w, step::INSPECT);
}

/// The picture item `item` is looked at in, read, if `pictures` has one.
fn read_picture(w: &mut World, s: &mut Services<'_>, item: u8, pictures: &[(u8, i32)]) {
    if let Some(&(_, file)) = pictures.iter().find(|p| p.0 == item) {
        w.inventory.picture = Some(file);
        w.inventory.picture_request = Some(crate::screens::logos::read_picture(w, s, file));
    }
}

/// Reloading from slot `slot`: the equipped gun, or another.
fn reload(w: &mut World, slot: i32) {
    let other = slot != w.items.weapon.slot as i32;
    set_sub_step(w, if other { step::RELOAD_OTHER } else { step::RELOAD_EQUIPPED });
}

/// The item in slot `slot` used: in map 37 the Aglaophotis on Cybil (near enough, Harry doing nothing) frees her;
/// elsewhere an item an item event Harry stands in wants is kept for its event. Either way the flashlight goes on and
/// the item is used; otherwise "can't use it here".
///
/// An original bug fixed (the owner, Nov 15): the original checks only the first character's place, never that it is
/// Cybil, so near a Larval Stalker in that place the liquid played her cure and skipped her fight. Only Cybil now.
fn use_item(w: &mut World, slot: i32) {
    set_sub_step(w, step::CANT_USE);
    let it = item(w, slot);
    if w.save.map == CYBIL_FIGHT {
        let harry = w.harry.position;
        let first = w.chars.list.first().filter(|c| c.kind == crate::chars::npc::MONSTER_CYBIL);
        let Some(cybil) = first.map(|c| c.position) else { return };
        let near = !crate::maths::farther_xz(harry, cybil, CYBIL_REACH);
        if near
            && harry[1].wrapping_sub(cybil[1]).wrapping_abs() < CYBIL_HEIGHT
            && w.harry.state == 0
            && it == UNKNOWN_LIQUID
        {
            select(w, part::RING);
            set_sub_step(w, step::USED);
            w.environment.flashlight_on(&mut w.save.item_toggles);
            w.save.set_story_flag(AGLAOPHOTIS_USED);
        }
    } else if crate::events::use_item_here(w, it) {
        select(w, part::RING);
        set_sub_step(w, step::USED);
        w.environment.flashlight_on(&mut w.save.item_toggles);
    }
}

/// Every slot's command by its item: health items use; weapons equip (a gun also reloads, the equipped weapon
/// unequips), ammo reloads; the flashlight and the radio on or off (the radio unusable in the sewers and the dream);
/// the notes look, the keys with a picture use or look, Flauros unusable, the rest use; empty slots none.
pub(super) fn set_commands(w: &mut World) {
    let equipped = w.save.equipped_weapon as i32;
    let map = w.save.map;
    for slot in w.save.items.iter_mut() {
        let it = slot.item;
        let id = it as i32;
        slot.command = if it == EMPTY {
            command::NONE
        } else if (32..64).contains(&id) {
            command::USE_HEALTH
        } else if (128..FLASHLIGHT as i32).contains(&id) {
            if id == equipped {
                let melee = items::group(it) == items::MELEE_WEAPONS;
                if melee || it == items::HYPER_BLASTER { command::UNEQUIP } else { command::UNEQUIP_RELOAD }
            } else if items::group(it) == items::AMMO {
                command::RELOAD
            } else if items::group(it) == items::GUNS && it != items::HYPER_BLASTER {
                command::EQUIP_RELOAD
            } else {
                command::EQUIP
            }
        } else if it == FLASHLIGHT {
            command::ON_OFF
        } else if it == POCKET_RADIO {
            if map == SEWERS || map == DREAM { command::UNUSABLE } else { command::ON_OFF }
        } else if NOTES.contains(&it) {
            command::LOOK
        } else if KEYS_LOOKED_AT.contains(&it) {
            command::USE_LOOK
        } else if it == FLAUROS {
            command::UNUSABLE
        } else {
            command::USE
        };
    }
}
