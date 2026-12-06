// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map map5_s02's own code: Annie's Bar and the Indian Runner, in the resort area.
//!
//! In the bar Harry fights a creature until Kaufmann comes in and shoots it ("Are you OK?"); they talk ("Do you know a
//! girl called Alessa?" "No.") and Kaufmann leaves, dropping his wallet: the Kaufmann key and a receipt. In the Indian
//! Runner a drawer holds the Safe key; the safe holds drugs ("What is this? Drugs?"); a diary, a picture of Norman's grand
//! opening and a delivery memo (the rear entrance's code). The objects: the save point, the drawer (shut, then open),
//! the key, the safe's door, the diary, the drugs, a bag in the bar during the fight, the wallet, and the common
//! pick-ups.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The music
//! is the rule the town's shared rooms use (`maps/music.rs`).
//!
//! Facts: Version 2's maps/map5_s02.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the pick-ups' places, the voice commands).

use engine::Services;

use crate::effects::blood;
use crate::events::{self, AnimCommand, CommonPickup, ItemCommand, Walker};
use crate::maps::doors;
use crate::maps::inspect;
use crate::maps::objects::in_chunk;
use crate::maps::pickups::{self, Pickup};
use crate::maps::places::resort::{self, in_x, in_z, put_harry};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::script::{self, deg, flag, next_step, q12, set_flag, set_step, step};
use crate::maps::MapState;
use crate::maths::Vector;
use crate::physics::FLAG_OBJECTS;
use crate::play::SESSION_CUTSCENE;
use crate::sound::requests;
use crate::{World, chars, harry, items, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The drawer opened, the Safe key taken, the safe opened, the fight in the bar over, the wallet taken, the creature
/// fighting, the Safe key used, the diary read; the pick-ups taken.
const DRAWER_OPENED: i32 = 375;
const SAFE_KEY_TAKEN: i32 = 376;
const SAFE_OPENED: i32 = 377;
const FIGHT_OVER: i32 = 379;
const WALLET_TAKEN: i32 = 380;
const CREATURE_FIGHTING: i32 = 381;
const SAFE_KEY_USED: i32 = 396;
const DIARY_READ: i32 = 397;
const DRINK_0_TAKEN: i32 = 712;
const DRINK_1_TAKEN: i32 = 713;
const SHELLS_TAKEN: i32 = 714;
const DRINK_2_TAKEN: i32 = 715;

// ---- Names ----------------------------------------------------------------------------------------------------------

/// Kaufmann, the creature.
const KAUFMANN: i32 = 38;
const CREATURE: i32 = 9;
/// Items: the Kaufmann key, the receipt, the Safe key, the handgun.
const KAUFMANN_KEY: u8 = 112;
const RECEIPT: u8 = 113;
const SAFE_KEY: u8 = 114;
const HANDGUN: i32 = 160;

/// The fight's track; the pictures of the diary, the grand opening and the memo.
const FIGHT_TRACK: &str = "cutscenes/POOL1";
const DIARY_PICTURE: i32 = 1818;
const OPENING_PICTURE: i32 = 1928;
const MEMO_PICTURE: i32 = 1893;

/// Map messages.
const WALLET_LINE: i32 = 32;
const DRUGS_LINE: i32 = 34;
const DIARY_LINE: i32 = 35;
const MEMO_LINE: i32 = 42;
const OPENING_LINE: i32 = 44;
const DRAWER_LINE: i32 = 45;
const SAFE_KEY_USED_LINE: i32 = 46;
const SAFE_KEY_LINE: i32 = 47;
const RECEIPT_LINE: i32 = 49;
const KAUFMANN_KEY_LINE: i32 = 50;

/// The fight's spoken lines' voice commands.
const VOICES: [u16; 16] = [4462, 4456, 4408, 4412, 4435, 4465, 4470, 4443, 4425, 4395, 4415, 4455, 4448, 4394, 4437, 4467];

/// Sounds: the safe's door, the key turning, the drawer, the confirmation, a door opening and closing; the command that
/// stops the voice.
const SAFE_DOOR_SOUND: i32 = 1591;
const KEY_TURNS: i32 = 1592;
const DRAWER_SOUND: i32 = 1593;
const MENU_CONFIRM: i32 = 1307;
const DOOR_OPENS: i32 = 1309;
const DOOR_CLOSES: i32 = 1310;
const STOP_VOICE: i32 = 19;

/// Where sounds play and the blood pools.
const DRAWER_PLACE: Vector = [q12(134.6), q12(-1.5), q12(62.45)];
const KEY_PLACE: Vector = [q12(134.9), q12(-0.5), q12(59.5)];
const SAFE_DOOR_PLACE: Vector = [q12(134.7), q12(-0.5), q12(59.5)];
const BLOOD_PLACE: Vector = [q12(139.3), 0, q12(23.6)];
const BAR_DOOR_PLACE: Vector = [q12(134.5), q12(-1.2), q12(17.9)];

/// The scene's track names.
const KAUFMANN_TRACK: &[u8] = b"KAU";
const CREATURE_TRACK: &[u8] = b"CLD4";
const LIGHT_TRACK: &[u8] = b"LIGHT";
const LIGHT_TARGET_TRACK: &[u8] = b"L_INT";

/// How far the fight got: nobody spawned, Kaufmann and the creature spawned, the creature shot.
const NOBODY: u8 = 0;
const SPAWNED: u8 = 1;
const SHOT: u8 = 2;

/// The objects' names and places.
const SAVE_POINT_AT: (Vector, [i16; 3]) = ([q12(135.5022), q12(-1.3), q12(21.71)], [0, deg(11.4), 0]);
const SAFE_DOOR_NAME: &str = "BDOOR1_H";
const SAFE_DOOR_AT: Vector = [q12(134.5318), 0, q12(59.471)];
const DRAWER_NAMES: [&str; 4] = ["BOX091_H", "BOX191_H", "BOX092_H", "BOX192_H"];
const DRAWER_AT: [Vector; 2] = [[q12(134.3162), q12(-0.504), q12(62.472)], [q12(134.5752), 0, q12(62.4656)]];
const KEY_NAME: &str = "KEY_HIDE";
const KEY_AT: (Vector, [i16; 3]) = ([q12(134.5752), q12(-0.1067), q12(62.4656)], [0, deg(-27.51), 0]);
const DIARY_NAME: &str = "DALY_HID";
const DIARY_AT: (Vector, [i16; 3]) = ([q12(135.9241), q12(-1.1517), q12(60.315)], [0, deg(9.8), 0]);
const DRUGS_NAME: &str = "DRUG_HID";
const DRUG_PLACES: [(Vector, [i16; 3]); 3] = [
    ([q12(134.6792), q12(-0.1561), q12(59.1995)], [0, deg(-6.4), 0]),
    ([q12(134.8038), q12(-0.1561), q12(59.29)], [0, deg(170.7), 0]),
    ([q12(134.8704), q12(-0.2054), q12(59.25)], [0, deg(-3.0), deg(20.4)]),
];
const BAG_NAME: &str = "06LBAG_H";
const BAG_AT: (Vector, [i16; 3]) = ([q12(138.8426), 0, q12(20.2635)], [0, deg(180.0), 0]);
const WALLET_NAME: &str = "OBJ00_HI";
const WALLET_AT: (Vector, [i16; 3]) = ([q12(139.2938), 0, q12(25.4083)], [0, deg(33.5), 0]);
/// The common pick-ups' places (the file's).
const COMMON_PLACES: [(Vector, [i16; 3]); 4] = [
    ([539033, -5324, 88473], [0, 648, 0]),
    ([539852, -5324, 88719], [0, 898, 0]),
    ([556687, -4587, 257597], [0, 0, 0]),
    ([555827, -4587, 244736], [0, 0, 0]),
];
/// The pick-ups' map points.
const PICKUPS: [Pickup; 4] = [
    Pickup { point: 15, kind: CommonPickup::HealthDrink, flag: DRINK_0_TAKEN },
    Pickup { point: 16, kind: CommonPickup::HealthDrink, flag: DRINK_1_TAKEN },
    Pickup { point: 17, kind: CommonPickup::RifleShells, flag: SHELLS_TAKEN },
    Pickup { point: 18, kind: CommonPickup::HealthDrink, flag: DRINK_2_TAKEN },
];

/// The characters on this place: the grey children's kinds (7, 8, 9), Kaufmann (38, 39).
const CHARACTERS: &[(i32, chars::Update)] = &[
    (7, chars::Update::Stalker),
    (8, chars::Update::Stalker),
    (CREATURE, chars::Update::Stalker),
    (KAUFMANN, chars::Update::Kaufmann),
    (39, chars::Update::Kaufmann),
];

// ---- The place's state ----------------------------------------------------------------------------------------------

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The fight's timeline (4096ths of a keyframe), or -1: none; how far it got; its spoken line.
    pub fight_time: i32,
    pub fight_stage: u8,
    pub voice_line: u8,
    /// The safe door's turn.
    pub safe_door_turn: i16,
    pub save_point_model: usize,
    pub safe_door_model: usize,
    pub drawer_models: [usize; 4],
    pub key_model: usize,
    pub diary_model: usize,
    pub drugs_model: usize,
    pub bag_model: usize,
    pub wallet_model: usize,
    pub common_models: [usize; 6],
}

/// The place's name.
pub const NAME: &str = "map5_s02";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    event: Some(event),
    waits_for_loads: Some(script::waits_for_loads),
    resume: Some(resume),
    characters: CHARACTERS,
    ..NONE
};

crate::place_state!(Map5S02);

// ---- Waits for the file queue -----------------------------------------------------------------------------------

/// The fight's track in (step 0's wait), the skip's wait.
const WAIT_TRACK: u32 = 1;
const WAIT_SKIP: u32 = 2;

fn resume(w: &mut World, s: &mut Services<'_>) -> bool {
    let Some(then) = script::resume_wait(w, s) else { return false };
    match then {
        WAIT_TRACK => {
            fight_after_track(w, s);
            fight_tail(w);
        }
        _ => {
            next_step(w);
            fight_tail(w);
        }
    }
    true
}

// ---- The event functions ---------------------------------------------------------------------------------------------

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => pickups::take_pickup(w, s, &PICKUPS),
        3 => open_drawer(w, s),
        4 => events::take_item(w, s, SAFE_KEY, 1, SAFE_KEY_TAKEN, SAFE_KEY_LINE),
        5 => {
            set_flag(w, DIARY_READ);
            inspect::show_message_over_picture(w, s, DIARY_PICTURE, 0, 0, DIARY_LINE);
        }
        6 => use_safe_key(w, s),
        7 => open_safe(w, s),
        8 => inspect::show_message_over_picture(w, s, OPENING_PICTURE, 0, 0, OPENING_LINE),
        9 => inspect::show_message_over_picture(w, s, MEMO_PICTURE, 0, 0, MEMO_LINE),
        10 => bar_fight(w, s),
        11 => take_wallet(w, s),
        _ => {}
    }
}

/// The drawer: Harry stops, the question; yes: Harry reaches out, the borders up, the camera at the drawer; 1.5 s, the
/// screen fades out, the drawer's sound, 1 s; then the camera back, the screen faded in at once, the drawer open, Harry
/// a little aside. Harry free. No (step -1): Harry free at once.
fn open_drawer(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => script::ask(w, s, DRAWER_LINE, 3, -1),
        3 | 4 => {
            if s0 == 3 {
                script::animate(w, Walker::Harry, 66);
                w.events.borders.step = events::BORDERS_SHOWN;
                resort::cut_to(w, [q12(135.17), q12(-3.3), q12(61.09)], [q12(134.29), q12(-0.21), q12(63.18)]);
                put_harry(w, q12(134.9), q12(62.45), deg(-90.0));
                next_step(w);
            }
            events::wait(w, q12(1.5), false);
        }
        5 => script::fade_auto(w, true),
        6 | 7 => {
            if s0 == 6 {
                resort::sound_at(w, s, DRAWER_SOUND, DRAWER_PLACE);
                next_step(w);
            }
            events::wait(w, q12(1.0), false);
        }
        _ => {
            if s0 == 8 {
                script::back_to_auto(w, true);
                script::fade(w, events::FADE_START, false, events::FADE_SCREEN_BORDERS);
                script::fade(w, events::FADE_START, false, events::FADE_BLACK);
                set_flag(w, DRAWER_OPENED);
                w.harry.position[0] = q12(135.15);
                next_step(w);
            }
            script::back_to_play(w, s, 0);
        }
    }
}

/// The safe's inside shown, from step `first`: the safe opened, its door's sound, the camera in, the door swung open
/// (and with `harry_too` Harry put before it); 0.5 s, the screen fades in, the drugs' line, it fades out; the camera
/// back and the door shut again; 0.5 s, the screen faded in at once and Harry stands up. False past the last step.
fn show_drugs(w: &mut World, s: &mut Services<'_>, s0: i32, first: i32, harry_too: bool) -> bool {
    match s0 - first {
        0 | 1 => {
            if s0 == first {
                set_flag(w, SAFE_OPENED);
                resort::sound_at(w, s, SAFE_DOOR_SOUND, SAFE_DOOR_PLACE);
                resort::cut_to(w, [q12(135.26), q12(-1.61), q12(60.22)], [q12(133.36), q12(1.12), q12(58.01)]);
                st(w).safe_door_turn = deg(-142.21);
                if harry_too {
                    put_harry(w, q12(135.05), q12(59.75), deg(180.0));
                }
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        2 => script::fade_auto(w, false),
        3 => script::say(w, s, DRUGS_LINE),
        4 => script::fade_auto(w, true),
        5 | 6 => {
            if s0 == first + 5 {
                script::back_to_auto(w, true);
                st(w).safe_door_turn = deg(-7.5);
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        7 | 8 => {
            if s0 == first + 7 {
                script::fade(w, events::FADE_START, false, events::FADE_BLACK);
                next_step(w);
            }
            events::play_to_end(w, Walker::Harry, pickups::STAND_UP);
        }
        _ => return false,
    }
    true
}

/// Harry free again after the safe, the screen faded in at once and the camera back.
fn leave_safe(w: &mut World, s: &mut Services<'_>) {
    script::back_to_play(w, s, 0);
    script::fade(w, events::FADE_START, false, events::FADE_SCREEN_BORDERS);
    script::back_to_auto(w, true);
}

/// The Safe key used: Harry before the safe, the key used, the screen faded out at once; when he stops he bends down, the
/// key turns and its line; the screen fades out; the safe's inside shown.
fn use_safe_key(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                set_flag(w, SAFE_KEY_USED);
                put_harry(w, q12(135.05), q12(59.75), deg(180.0));
                script::fade(w, events::FADE_START, true, events::FADE_SCREEN_BORDERS);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, pickups::BEND_DOWN),
        3 | 4 => {
            if s0 == 3 {
                resort::sound_at(w, s, KEY_TURNS, KEY_PLACE);
                next_step(w);
            }
            script::say(w, s, SAFE_KEY_USED_LINE);
        }
        5 => script::fade_auto(w, true),
        _ => {
            if !show_drugs(w, s, s0, 6, false) {
                leave_safe(w, s);
            }
        }
    }
}

/// The safe opened again: the screen faded out at once; when Harry stops he bends down, the screen fades out, and the
/// safe's inside is shown with Harry put in front of it.
fn open_safe(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                script::fade(w, events::FADE_START, true, events::FADE_SCREEN_BORDERS);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, pickups::BEND_DOWN),
        3 => script::fade_auto(w, true),
        _ => {
            if !show_drugs(w, s, s0, 4, true) {
                leave_safe(w, s);
            }
        }
    }
}

/// An item shown turning with its line; the confirmation once the message closes.
fn show_item(w: &mut World, s: &mut Services<'_>, line: i32, at_step: i32) {
    if items::picked_up::animate(w) {
        script::say(w, s, line);
        if step(w) != at_step {
            requests::request(w, s, MENU_CONFIRM);
        }
    }
}

/// Kaufmann's wallet: Harry stops and bends down; the Kaufmann key's model loads during the line; the wallet taken, the
/// key turns on screen with its line; the receipt the same way; Harry stands up and is free, both items added.
fn take_wallet(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, pickups::BEND_DOWN),
        3 | 4 => {
            if s0 == 3 {
                events::item_command(w, s, ItemCommand::ReadModel, KAUFMANN_KEY, 0, false);
                next_step(w);
            }
            script::say(w, s, WALLET_LINE);
        }
        5 => events::item_command(w, s, ItemCommand::AwaitModel, KAUFMANN_KEY, 0, false),
        6 => {
            set_flag(w, WALLET_TAKEN);
            show_item(w, s, KAUFMANN_KEY_LINE, 6);
        }
        7 | 8 => {
            if s0 == 7 {
                events::item_command(w, s, ItemCommand::ReadModel, RECEIPT, 0, false);
                next_step(w);
            }
            events::item_command(w, s, ItemCommand::AwaitModel, RECEIPT, 0, false);
        }
        9 => show_item(w, s, RECEIPT_LINE, 9),
        10 => events::play_to_end(w, Walker::Harry, pickups::STAND_UP),
        _ => {
            script::back_to_play(w, s, 0);
            set_flag(w, WALLET_TAKEN);
            events::item_command(w, s, ItemCommand::Add, KAUFMANN_KEY, 1, false);
            events::item_command(w, s, ItemCommand::Add, RECEIPT, 1, false);
        }
    }
}

// ---- The fight in Annie's Bar ---------------------------------------------------------------------------------------

/// A spoken line of the fight.
fn speak(w: &mut World, s: &mut Services<'_>, line: i32) {
    let voice = st(w).voice_line;
    let after = events::show_spoken_message(w, s, line, &VOICES, voice);
    st(w).voice_line = after;
}

/// The timeline moved on at `rate` keyframes a second from `start` to `end`.
fn advance(w: &mut World, rate: i32, start: i32, end: i32, stop_at_end: bool, then_next: bool) {
    let time = st(w).fight_time;
    let time = events::advance_cutscene_timer(w, time, rate * 4096, q12(start as f32), q12(end as f32), stop_at_end, then_next);
    st(w).fight_time = time;
}

/// The last two characters' model hide/show and Harry's: shown or hidden.
fn show_harry(w: &mut World, shown: bool) {
    w.harry.anim.visible = shown;
}

/// Effect slots of kind 1 (the drops of blood) freed.
fn clear_kind_1(w: &mut World) {
    for slot in &mut w.effects.slots.list {
        if slot.kind() == 1 {
            *slot = crate::effects::slots::Slot::Free;
        }
    }
}

/// Step 0 after the fight's track is in: the models, the weapon's sounds, Harry's hand emptied and the handgun held, solid,
/// in state 153.
fn fight_after_track(w: &mut World, s: &mut Services<'_>) {
    script::take_track(w, s);
    st(w).fight_time = 0;
    w.harry.position[1] = 0;
    chars::free_models(w, s);
    chars::load_model(w, s, KAUFMANN);
    chars::load_model(w, s, CREATURE);
    harry::load_weapon_sounds(w, s, 32);
    resort::show_held_item(w, false);
    harry::empty_hand(w);
    resort::hold(w, HANDGUN);
    w.harry.shape.state = crate::physics::STATE_NO_MAP;
    script::animate(w, Walker::Harry, 153);
    st(w).fight_stage = NOBODY;
    next_step(w);
}

/// The fight in Annie's Bar (the steps as the game's): see the file's header. The skip button from steps 3 to 40 fades
/// out and jumps to its end.
fn bar_fight(w: &mut World, s: &mut Services<'_>) {
    if step(w) >= 3 && step(w) < 41 && script::skip_pressed(w) {
        set_step(w, 43);
    }
    let s0 = step(w);
    let h = Walker::Harry;
    let kaufmann = Walker::Character(0);
    match s0 {
        0 => {
            harry::freeze(w, s);
            st(w).voice_line = 0;
            crate::fade::fade_in_default_speed(w);
            w.events.borders.step = events::BORDERS_SHOWN;
            w.play.session_flags |= SESSION_CUTSCENE;
            w.environment.flare_off = true;
            resort::light_off_harry(w);
            script::read_track(w, s, FIGHT_TRACK);
            if !script::begin_wait(w, s, WAIT_TRACK) {
                return;
            }
            fight_after_track(w, s);
        }
        1 => {
            events::animate(w, AnimCommand::Lock, h, 0, false);
            script::fade_auto(w, false);
        }
        2 | 3 => {
            if s0 == 2 {
                events::animate(w, AnimCommand::Unlock, h, 0, false);
                next_step(w);
            }
            advance(w, 8, 0, 20, true, true);
        }
        4 | 5 => {
            if s0 == 4 {
                script::animate(w, h, 70);
                set_flag(w, CREATURE_FIGHTING);
                next_step(w);
            }
            advance(w, 8, 21, 31, true, true);
        }
        6 => {
            chars::finish_loads(w, s);
            chars::spawn(w, KAUFMANN, 0, q12(140.5), q12(23.0), 0, 3);
            next_step(w);
        }
        7 | 8 => {
            if s0 == 7 {
                chars::spawn(w, CREATURE, 0, q12(140.5), q12(23.0), 0, 17);
                st(w).fight_stage = SPAWNED;
                script::animate(w, kaufmann, 12);
                next_step(w);
            }
            advance(w, 10, 32, 43, true, true);
        }
        9 | 10 => {
            if s0 == 9 {
                script::animate(w, h, 186);
                next_step(w);
            }
            advance(w, 10, 44, 56, true, true);
        }
        11..=13 => {
            if s0 == 11 {
                resort::show_held_item(w, true);
                next_step(w);
            }
            if s0 <= 12 {
                script::animate(w, h, 164);
                script::animate(w, kaufmann, 11);
                if let Some(c) = w.chars.list.get_mut(1) {
                    c.anim.status = c.anim.status.wrapping_sub(1);
                }
                next_step(w);
            }
            advance(w, 10, 63, 93, true, true);
        }
        14 => {
            events::play_to_end(w, h, 165);
            advance(w, 10, 94, 150, false, false);
        }
        15 | 16 => {
            if s0 == 15 {
                script::animate(w, h, 166);
                next_step(w);
            }
            advance(w, 10, 94, 150, true, true);
        }
        17 | 18 => {
            if s0 == 17 {
                script::animate(w, kaufmann, 14);
                next_step(w);
            }
            advance(w, 10, 151, 175, true, true);
        }
        19 | 20 => {
            if s0 == 19 {
                script::animate(w, kaufmann, 13);
                resort::show_held_item(w, false);
                script::clear_flag(w, CREATURE_FIGHTING);
                if let Some(c) = w.chars.list.get_mut(1) {
                    c.state_step = c.state_step.wrapping_add(1);
                }
                next_step(w);
            }
            advance(w, 10, 176, 206, false, true);
        }
        21 | 22 => {
            if s0 == 21 {
                script::animate(w, h, 51);
                script::animate(w, kaufmann, 5);
                blood::pool_at(w, BLOOD_PLACE, 120, 3, 1);
                st(w).fight_stage = SHOT;
                st(w).fight_time = q12(207.0);
                next_step(w);
            }
            speak(w, s, 16);
        }
        23 | 24 => {
            if s0 == 23 {
                script::animate(w, kaufmann, 10);
                next_step(w);
            }
            speak(w, s, 17);
            advance(w, 10, 207, 227, true, false);
        }
        25 | 26 => {
            if s0 == 25 {
                script::animate(w, kaufmann, 5);
                st(w).fight_time = q12(228.0);
                next_step(w);
            }
            speak(w, s, 19);
        }
        27 | 28 => {
            if s0 == 27 {
                script::animate(w, kaufmann, 9);
                show_harry(w, false);
                next_step(w);
            }
            events::wait(w, q12(1.8), false);
            advance(w, 10, 229, 294, true, false);
        }
        29 => {
            speak(w, s, 30);
            advance(w, 10, 229, 294, true, false);
        }
        30 | 31 => {
            if s0 == 30 {
                next_step(w);
            }
            events::wait(w, q12(0.4), false);
        }
        32..=34 => {
            if s0 == 32 {
                script::animate(w, kaufmann, 1);
                script::animate(w, h, 73);
                show_harry(w, true);
                next_step(w);
            }
            if s0 <= 33 {
                speak(w, s, 31);
            }
            advance(w, 8, 295, 315, true, true);
        }
        35 | 36 => {
            if s0 == 35 {
                chars::despawn(w, 0);
                script::animate(w, h, 51);
                st(w).fight_time = q12(316.0);
                harry::restore_weapon(w);
                resort::hold_last_weapon(w);
                harry::empty_hand(w);
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        37 | 38 => {
            if s0 == 37 {
                resort::sound_at(w, s, DOOR_OPENS, BAR_DOOR_PLACE);
                next_step(w);
            }
            events::wait(w, q12(1.0), false);
        }
        39 | 40 => {
            if s0 == 39 {
                resort::sound_at(w, s, DOOR_CLOSES, BAR_DOOR_PLACE);
                next_step(w);
            }
            events::wait(w, q12(0.6), false);
        }
        41 => {
            if map::chunks_loaded(w, s) {
                next_step(w);
            }
        }
        42 => crate::end_play_steps(w),
        43 => script::fade_auto(w, true),
        44 => {
            if st(w).fight_stage == NOBODY {
                chars::finish_loads(w, s);
                // Kaufmann's place marked as his (the bar holds nobody yet), so the creature takes the next place.
                crate::maps::first_character(w).kind = KAUFMANN;
                chars::spawn(w, CREATURE, 0, q12(140.5), q12(23.0), 0, 17);
                st(w).fight_stage = SPAWNED;
            }
            chars::despawn(w, 0);
            harry::restore_weapon(w);
            resort::hold_last_weapon(w);
            st(w).fight_time = q12(316.0);
            next_step(w);
        }
        45 => {
            if st(w).fight_stage == SPAWNED {
                if let Some(c) = w.chars.list.get_mut(1) {
                    c.state_step = 3;
                }
                blood::pool_at(w, BLOOD_PLACE, 120, 3, 1);
            }
            if !script::begin_wait(w, s, WAIT_SKIP) {
                return;
            }
            next_step(w);
        }
        _ => {
            if s0 == 46 {
                clear_kind_1(w);
                script::fade(w, events::FADE_START, false, events::FADE_BLACK);
                next_step(w);
            }
            script::back_to_play(w, s, 1);
            w.harry.position[1] = 0;
            resort::show_held_item(w, true);
            harry::restore_weapon(w);
            let attack = w.items.weapon.attack as i32;
            harry::load_weapon_sounds(w, s, attack);
            show_harry(w, true);
            script::back_to_auto(w, true);
            st(w).fight_time = -1;
            set_flag(w, FIGHT_OVER);
            w.environment.flare_off = false;
            resort::light_on_chest(w);
            script::fade(w, events::FADE_START, false, events::FADE_SCREEN_BORDERS);
            w.harry.shape.state = crate::physics::STATE_NPC;
            requests::request(w, s, STOP_VOICE);
        }
    }
    fight_tail(w);
}

/// What runs after the fight's step, each frame: the bag until step 27; while the timeline runs Harry, Kaufmann, the
/// creature, the camera and the light follow the track.
fn fight_tail(w: &mut World) {
    if step(w) < 27 {
        let bag = st(w).bag_model;
        map::add_object(w, bag, BAG_AT.0, BAG_AT.1);
    }
    let time = st(w).fight_time;
    if time < 0 {
        return;
    }
    script::harry_on_track(w, time);
    script::character_on_track(w, 0, KAUFMANN_TRACK, time);
    script::character_on_track(w, 1, CREATURE_TRACK, time);
    script::camera_on_track(w, time);
    script::light_on_track(w, LIGHT_TRACK, LIGHT_TARGET_TRACK, time);
}

// ---- World objects ---------------------------------------------------------------------------------------------------

/// The place's objects named and placed; the safe's door open (-7.5 degrees) once the safe was opened.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let save_point_model = map::set_model_name(w, resort::SAVE_POINT);
    let safe_door_model = map::set_model_name(w, SAFE_DOOR_NAME);
    let drawer_models = DRAWER_NAMES.map(|name| map::set_model_name(w, name));
    let key_model = map::set_model_name(w, KEY_NAME);
    let diary_model = map::set_model_name(w, DIARY_NAME);
    let drugs_model = map::set_model_name(w, DRUGS_NAME);
    let bag_model = map::set_model_name(w, BAG_NAME);
    let wallet_model = map::set_model_name(w, WALLET_NAME);
    let common_models = resort::name_common(w);
    let opened = flag(w, SAFE_OPENED);
    let state = st(w);
    state.save_point_model = save_point_model;
    state.safe_door_model = safe_door_model;
    state.drawer_models = drawer_models;
    state.key_model = key_model;
    state.diary_model = diary_model;
    state.drugs_model = drugs_model;
    state.bag_model = bag_model;
    state.wallet_model = wallet_model;
    state.common_models = common_models;
    state.safe_door_turn = if opened { deg(-7.5) } else { 0 };
    state.fight_time = -1;
}

/// Each frame, every trigger cleared first, then by the 40 m chunk Harry is in: in the Indian Runner the drawer, the
/// drugs, the safe's door, the diary, two pick-ups; in the bar the save point, the wallet, two pick-ups.
pub fn update_world_objects(w: &mut World, _s: &mut Services<'_>) {
    w.map.physics.clear_flag_bits(0xFFFF);
    let in_store = in_x(w, 4) && in_z(w, 2);
    let in_bar = in_x(w, 4) && in_chunk(w.harry.position[2], 0, 0, -1, 1);
    let state = st(w).clone();
    let draw_common = |w: &mut World, model: usize, place: usize, taken: i32| {
        if !flag(w, taken) {
            map::add_one_of(w, state.common_models[model], place, COMMON_PLACES[place].0, COMMON_PLACES[place].1);
        }
    };
    if in_store {
        if !flag(w, DRAWER_OPENED) {
            map::add_object(w, state.drawer_models[0], DRAWER_AT[0], [0, 0, 0]);
            map::add_object(w, state.drawer_models[1], DRAWER_AT[0], [0, 0, 0]);
        } else {
            map::add_object(w, state.drawer_models[2], DRAWER_AT[1], [0, 0, 0]);
            map::add_object(w, state.drawer_models[3], DRAWER_AT[1], [0, 0, 0]);
            if !flag(w, SAFE_KEY_TAKEN) {
                map::add_object(w, state.key_model, KEY_AT.0, KEY_AT.1);
            }
            w.map.physics.set_flag_bits(FLAG_OBJECTS);
        }
        if flag(w, SAFE_OPENED) {
            for (at, turn) in DRUG_PLACES {
                map::add_object(w, state.drugs_model, at, turn);
            }
        }
        map::add_object(w, state.safe_door_model, SAFE_DOOR_AT, [0, state.safe_door_turn, 0]);
        map::add_object(w, state.diary_model, DIARY_AT.0, DIARY_AT.1);
    }
    if in_bar {
        map::add_object(w, state.save_point_model, SAVE_POINT_AT.0, SAVE_POINT_AT.1);
        if !flag(w, WALLET_TAKEN) {
            map::add_object(w, state.wallet_model, WALLET_AT.0, WALLET_AT.1);
        }
        draw_common(w, 1, 0, DRINK_0_TAKEN);
        draw_common(w, 1, 1, DRINK_1_TAKEN);
    }
    if in_store {
        draw_common(w, 4, 2, SHELLS_TAKEN);
        draw_common(w, 1, 3, DRINK_2_TAKEN);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::records::maps::Map;

    fn bar() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w
    }

    /// The safe's door stands open once the safe was opened.
    #[test]
    fn the_safe_door() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = bar();
            init_world_objects(&mut w, s);
            assert_eq!(st(&mut w).safe_door_turn, 0);
            set_flag(&mut w, SAFE_OPENED);
            init_world_objects(&mut w, s);
            assert_eq!(st(&mut w).safe_door_turn, deg(-7.5));
        });
    }

    /// The fight skipped in its first seconds, before Kaufmann comes in (the bar holds nobody yet): Kaufmann's place
    /// marked as the game's, so the creature takes the next place, Kaufmann's mark goes, and the creature is left lying
    /// dead (control step 3) on its blood (Version 1's bar_fight steps 44 and 45; O4, F34).
    #[test]
    fn an_early_skip_leaves_the_creature_dead() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = bar();
            w.chars.limit = 6;
            assert!(w.chars.list.is_empty(), "nobody in the bar before Kaufmann comes in");
            st(&mut w).fight_stage = NOBODY;
            set_step(&mut w, 44);
            bar_fight(&mut w, s);
            assert_eq!(step(&w), 45);
            bar_fight(&mut w, s);
            let kinds: Vec<i32> = w.chars.list.iter().map(|c| c.kind).collect();
            assert_eq!(kinds, [chars::NONE, CREATURE], "Kaufmann's mark gone, the creature in place 1");
            assert_eq!(w.chars.list[1].state_step, 3, "the creature lying dead");
        });
    }

    /// The event table of the file: functions past the last do nothing.
    #[test]
    fn functions_past_the_end() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = bar();
            event(&mut w, s, 12);
            assert!(!w.harry.control_disabled);
        });
    }
}
