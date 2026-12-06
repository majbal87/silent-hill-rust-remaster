// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The save menu play state, both of its numbers (the facts of Version 1's
//! and Version 2's core/play_states.rs `save_menu`): a save point such as the café's notebook. Harry kept in the save
//! first; the first time (unless in Next Fear, or a save asked with no place) the game asks "save the game?" with its
//! map message; once answered yes, or at once, the save screen's picture is read while the screen fades out; once the
//! fade-out is done and the chunks in view are in, the save screen fades in.
//!
//! Fixed numbers here, who decided them: the story flag of the prompt seen (186), the map message (2) and its first
//! choice (1), the place of Next Fear (24): the game's.

use engine::Services;

use crate::saves::{self, NEXT_FEAR_PLACE};
use crate::{GameState, World, events, fade, states};

/// The story flag set once the save prompt has been answered.
const SEEN_SAVE_PROMPT: i32 = 186;
/// The map message that asks to save, and what drawing it returns once its first choice (yes) is made.
const SAVE_GAME: i32 = 2;
const CHOSE_FIRST: i32 = 1;

/// The save menu's frame: its step 0 asks (or not) and fades out; its step 1 waits for the fade and the chunks, then
/// the save screen, the motor sounds and the map's own loops quieted as for any menu (play/menus.rs).
pub(crate) fn run(w: &mut World, s: &mut Services<'_>) {
    saves::update_list(w, s.saves);
    match w.states.play_steps[0] {
        0 => {
            saves::store_harry(w);
            let seen = w.save.story_flag(SEEN_SAVE_PROMPT);
            if seen || w.save.location == NEXT_FEAR_PLACE || w.play.event_parameter == 0 {
                open_save_screen(w, s);
            } else if events::draw_map_message(w, s, SAVE_GAME) == CHOSE_FIRST {
                w.save.set_story_flag(SEEN_SAVE_PROMPT);
                open_save_screen(w, s);
            }
        }
        1 => {
            if w.play.loading_done {
                fade::start_fade_in(w);
                super::menus::quiet_for_menu(w, s);
                states::set_game_state(w, GameState::SaveScreen);
            }
        }
        _ => {}
    }
}

/// The save screen's picture asked for, a fade out begun, the next step.
fn open_save_screen(w: &mut World, s: &mut Services<'_>) {
    saves::screen::load_picture(w, s);
    fade::start_fade_out(w);
    states::next_play_step(w);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::PlayState;
    use crate::chars::testing::with_services;

    fn run_once(w: &mut World) {
        with_services(Path::new("/nonexistent"), |s| run(w, s));
    }

    /// A save point whose prompt was answered before: Harry kept in the save (the event's parameter its place), the
    /// save screen's picture asked for, a fade out, the next step; once the fade-out is done and the chunks are in, the
    /// save screen fading in.
    #[test]
    fn the_prompt_seen_before() {
        let mut w = World::default();
        w.states.play_state = PlayState::SaveMenu;
        w.play.event_parameter = 1;
        w.harry.position = [10, 0, 20];
        w.harry.health = 90 << 12;
        w.save.set_story_flag(SEEN_SAVE_PROMPT);
        run_once(&mut w);
        assert_eq!((w.save.location, w.save.harry.x, w.save.harry.z, w.save.health), (1, 10, 20, 90 << 12));
        assert_eq!((w.states.play_steps[0], w.fade.status), (1, 2));
        assert!(w.save_list.screen.picture.is_some());
        run_once(&mut w);
        assert_eq!(w.states.game_state, GameState::default(), "the fade and the chunks not done");
        w.play.loading_done = true;
        run_once(&mut w);
        assert_eq!((w.states.game_state, w.states.play_state, w.fade.status), (GameState::SaveScreen, PlayState::Gameplay, 6));
    }

    /// No prompt in Next Fear (the event's parameter its place) nor for a save asked with no place.
    #[test]
    fn no_prompt_in_next_fear_or_with_no_place() {
        for parameter in [NEXT_FEAR_PLACE as u32, 0] {
            let mut w = World::default();
            w.play.event_parameter = parameter;
            run_once(&mut w);
            assert_eq!(w.states.play_steps[0], 1, "parameter {parameter}");
            assert!(!w.save.story_flag(SEEN_SAVE_PROMPT));
        }
    }

    /// The first time: the prompt asked, the menu staying on it until it is answered yes.
    #[test]
    fn the_first_time_asks() {
        let mut w = World::default();
        w.play.event_parameter = 1;
        run_once(&mut w);
        assert_eq!(w.states.play_steps[0], 0);
        assert!(!w.save.story_flag(SEEN_SAVE_PROMPT));
    }
}
