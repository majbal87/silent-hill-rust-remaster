// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The doors to the menus (the facts of Version 1's core/play_states.rs:128-133 and :409-440, game_states.rs:176-200;
//! Version 2's copies): the item button's play state moves the game to the status screen's load; the load quiets the
//! weapons' and the map's loops, prepares the inventory and waits, under the motion blur of the last picture, for the
//! file queue and the chunks in view; then the inventory screen (screens/inventory/), which fades in from black.
//!
//! Fixed numbers here, who decided them: the least frames a step (1), the blur's darkening every second frame (2),
//! the sound task asked while the sound streams (19), the rock drill's attack (2), the maps whose loops stop (0: the
//! first street's 1358; 18: 1525 and 1527): the game's own.
//!
//! Removed: the map's item models read into the console's buffer (the item view takes each item's model by its number,
//! named by the hand-over: items/picked_up.rs `model_file`), and the wait for the drawing to finish (no such wait here).

use engine::Services;

use crate::combat::weapons::{self, attack};
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::{GameState, PlayState, World, effects, events, fade, map, screens, sound, states};

/// The least frames a step while the status screen loads.
const LEAST_FRAMES: i32 = 1;
/// The load's motion blur: darker every second frame.
const BLUR_EVERY: i32 = 2;
/// The sound task asked when the sound is streaming as the menu opens.
const STREAM_TASK: i32 = 19;
/// The looping weapon sounds' level at which they play (4.12: 256), and the maps whose own loops stop for a menu.
const LOOP_PLAYING: i32 = 256 << 12;
const FIRST_STREET: i32 = 0;
const FIRST_STREET_LOOP: i32 = 1358;
const MAP_18: i32 = 18;
const MAP_18_LOOPS: [i32; 2] = [1525, 1527];

/// The item button's play state: on to the status screen's load.
pub(crate) fn open_inventory(w: &mut World) {
    states::set_game_state(w, GameState::LoadStatusScreen);
}

/// The map messages the map button shows, and the controls' map action.
const NO_MAP: i32 = 3;
const TOO_DARK: i32 = 4;
const MAP_BUTTON: usize = 12;

/// Whether the map button was pressed this frame.
fn map_pressed(w: &World) -> bool {
    let buttons = w.options.controls[MAP_BUTTON];
    w.input.pads.first().is_some_and(|p| p.pressed.any(buttons))
}

/// The map button's play state: "no map" without this part's paper map, "too dark" in the dark without the flashlight
/// (the button or the message's end leads back to play); else the paper map's markings are read and the picture fades
/// out; once faded and the chunks in, the paper map screen.
pub(crate) fn open_map(w: &mut World, s: &mut Services<'_>) {
    let paper = w.save.paper_map as u32;
    let has_map = paper < u32::BITS && w.save.paper_maps >> paper & 1 != 0;
    let env = &w.environment;
    let dark = env.current.preset.flags & FLASHLIGHT_ALLOWED != 0
        && !env.flashlight_on
        && (env.blended[0].preset.flags & DARK != 0 || env.blended[1].preset.flags & DARK != 0);
    if !has_map || dark {
        if map_pressed(w) || events::draw_map_message(w, s, if !has_map { NO_MAP } else { TOO_DARK }) > 0 {
            states::set_play_state(w, PlayState::Gameplay);
        }
        return;
    }
    if w.states.play_steps[0] == 0 {
        screens::paper_map::read_markings(w, s, w.save.paper_map as i32);
        fade::start_fade_out(w);
        w.fade.speed = 0;
        states::next_play_step(w);
    }
    if w.play.loading_done {
        states::set_game_state(w, GameState::PaperMapScreen);
    }
}

/// The options button's play state: the picture fades out at the default speed; once the map's chunks are chosen and
/// their models in, the sound task 19 and the options screen's picture read; then the options screen.
pub(crate) fn open_options(w: &mut World, s: &mut Services<'_>) {
    if w.states.play_steps[0] == 0 {
        fade::start_fade_out(w);
        w.fade.speed = 0;
        w.states.play_steps[0] = 1;
    }
    if w.states.play_steps[0] == 1 && map::choose_chunks_and_check(w, s) {
        sound::request(w, s, STREAM_TASK);
        screens::load_options_screen(w, s);
        w.states.play_steps[0] = w.states.play_steps[0].wrapping_add(1);
    }
    if w.play.loading_done {
        states::set_game_state(w, GameState::Options);
    }
}

/// The status screen's load, once a step: on its first step the least frames a step, no fade, the menus' quiet, the
/// sound task asked while the sound streams, the inventory prepared, the map's item models read; every step the last
/// picture drawn back, darker every second frame; once the file queue is empty and the chunks in view are in, the
/// inventory screen.
pub(crate) fn load_status_screen(w: &mut World, s: &mut Services<'_>) {
    if w.states.steps[0] == 0 {
        w.clock.min_frames = LEAST_FRAMES;
        fade::reset_fade(w);
        quiet_for_menu(w, s);
        if !sound::idle(w) {
            sound::request(w, s, STREAM_TASK);
        }
        screens::inventory::prepare(w, s);
        let map = w.save.map;
        crate::items::files::read_map_item_models(w, s, map);
        states::next_game_step(w);
    }
    effects::motion_blur(w, s, BLUR_EVERY);
    if map::chunks_loaded(w, s) {
        states::set_game_state(w, GameState::InventoryScreen);
    }
}

/// Before a menu or the save screen: the cutting sound off, a motor weapon's loops down to half their level (rounded
/// to whole units toward zero) or off, and the map's own loops stopped (the first street's, map 18's).
pub(crate) fn quiet_for_menu(w: &mut World, s: &mut Services<'_>) {
    weapons::set_cut_sound(w, Some(s), 0);
    let drill = w.items.weapon.attack as i32 == attack::ROCK_DRILL;
    // A level above 256 (4.12) taken to whole units toward zero, then halved.
    let half = |v: i32| ((v >> 12).wrapping_add((v as u32 >> 31) as i32)) >> 1;
    let motor = w.combat.motor;
    if motor.level > LOOP_PLAYING {
        weapons::set_motor_sound(w, Some(s), !drill, half(motor.level.wrapping_sub(LOOP_PLAYING)), 0);
        if drill {
            weapons::set_drill_sound(w, Some(s), half(motor.drill_level.wrapping_sub(LOOP_PLAYING)), 0);
        }
    } else {
        weapons::set_motor_sound(w, Some(s), !drill, 0, 0);
        if drill {
            weapons::set_drill_sound(w, Some(s), 0, 0);
        }
    }
    match w.save.map {
        MAP_18 => {
            for sound in MAP_18_LOOPS {
                sound::requests::stop(w, s, sound);
            }
        }
        FIRST_STREET => sound::requests::stop(w, s, FIRST_STREET_LOOP),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::PlayState;
    use crate::chars::testing::with_services;

    fn world() -> World {
        let mut w = crate::items::testing::world();
        w.states.game_state = GameState::InGame;
        w.states.play_state = PlayState::StatusMenu;
        w
    }

    /// The item button: the status screen's load, the play state back to gameplay with it.
    #[test]
    fn the_item_button_opens_the_load() {
        let mut w = world();
        open_inventory(&mut w);
        assert_eq!((w.states.game_state, w.states.previous), (GameState::LoadStatusScreen, GameState::InGame));
        assert_eq!((w.states.play_state, w.states.steps[0]), (PlayState::Gameplay, 0));
    }

    /// The load's first step: one frame a step, the fade reset, the inventory prepared (Harry's health picture asked
    /// for), the blur asked; with the queue then empty and no chunks to wait for, the inventory screen at once,
    /// coming from the load (its ring selected as it opens).
    #[test]
    fn the_load_prepares_then_opens_the_inventory() {
        let mut w = world();
        w.clock.min_frames = 2;
        open_inventory(&mut w);
        with_services(Path::new("/nonexistent"), |s| {
            load_status_screen(&mut w, s);
            assert_eq!(w.clock.min_frames, 1);
            assert!(w.inventory.portrait_request.is_some(), "the inventory prepared");
            assert!(w.effects.blur.is_some(), "the last picture drawn back");
            // Each step until the queue is empty: the blur again, the step not repeated.
            let portrait = w.inventory.portrait_request;
            for _ in 0..600 {
                if w.states.game_state != GameState::LoadStatusScreen {
                    break;
                }
                s.loads.settle();
                crate::files::update(&mut w, s);
                load_status_screen(&mut w, s);
            }
            assert_eq!(w.inventory.portrait_request, portrait, "prepared once");
        });
        assert_eq!((w.states.game_state, w.states.previous), (GameState::InventoryScreen, GameState::LoadStatusScreen));
    }

    /// The map button without this part's map: its message, and the button or the message's end back to gameplay; with
    /// it, the fade out, then the screen once faded and in.
    #[test]
    fn the_map_door() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = world();
            w.states.play_state = PlayState::MapScreen;
            w.save.paper_map = 2;
            w.save.paper_maps = 0;
            open_map(&mut w, s);
            assert_eq!((w.states.play_state, w.states.play_steps[0]), (PlayState::MapScreen, 0), "the message starts");
            let mut w = world();
            w.states.play_state = PlayState::MapScreen;
            w.save.paper_map = 2;
            w.save.paper_maps = 1 << 2;
            open_map(&mut w, s);
            assert_eq!((w.states.play_steps[0], w.fade.status), (1, 2));
            assert_eq!(w.fade.speed, 0);
            assert_eq!(w.states.game_state, GameState::InGame, "not faded yet");
            w.play.loading_done = true;
            open_map(&mut w, s);
            assert_eq!(w.states.game_state, GameState::PaperMapScreen);
        });
    }

    /// The options button: the fade out at the default speed, the sound task and the picture once the chunks are in,
    /// then the screen once faded.
    #[test]
    fn the_options_door() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = world();
            w.states.play_state = PlayState::OptionsMenu;
            open_options(&mut w, s);
            assert_eq!((w.states.play_steps[0], w.fade.status), (2, 2), "no chunks to wait for: on to the last step");
            assert_eq!(w.fade.speed, 0);
            assert!(w.options_screen.background.is_some());
            assert_eq!(w.states.game_state, GameState::InGame);
            w.play.loading_done = true;
            open_options(&mut w, s);
            assert_eq!(w.states.game_state, GameState::Options);
        });
    }

    /// The menus' quiet: a running chainsaw's motor to half its level in whole units, rounded toward zero; nothing
    /// running, its loops set off.
    #[test]
    fn the_motor_halved() {
        let mut w = world();
        w.clock.delta_time = 136;
        w.items.weapon.attack = 5;
        w.combat.motor.level = LOOP_PLAYING + (31 << 12) + 100;
        with_services(Path::new("/nonexistent"), |s| quiet_for_menu(&mut w, s));
        assert_eq!(w.combat.motor.level, LOOP_PLAYING + (15 << 12));
        assert_eq!(w.combat.motor.cut_level, 0);
        w.combat.motor.level = 0;
        with_services(Path::new("/nonexistent"), |s| quiet_for_menu(&mut w, s));
        assert_eq!(w.combat.motor.level, 0);
    }
}
