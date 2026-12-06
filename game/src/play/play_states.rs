// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The play states (the translation's play_states.rs): the in-game frame calls `run`, which calls one function per
//! play state, each in that state's own module.

mod area_change;
mod gameplay;
mod map_events;
mod message;
mod movie;

use engine::Services;

use crate::{PlayState, World};

/// The movie state's step that plays the movie (the in-game frame's tests set it).
#[cfg(test)]
pub(super) use movie::MOVIE_READY;

/// Play state `state`'s frame: one arm a play state, each its own module's function.
pub(super) fn run(w: &mut World, s: &mut Services<'_>, state: PlayState) {
    match state {
        PlayState::Gameplay => gameplay::run(w, s),
        // The doors to the options, the items and the map (play/menus.rs).
        PlayState::OptionsMenu => super::menus::open_options(w, s),
        PlayState::StatusMenu => super::menus::open_inventory(w),
        PlayState::MapScreen => super::menus::open_map(w, s),
        PlayState::Movie => movie::run(w, s),
        PlayState::LoadArea | PlayState::LoadAreaNext => area_change::run(w, s),
        PlayState::ReadMessage => message::run(w, s),
        PlayState::SaveMenuOpen | PlayState::SaveMenu => super::save_menu::run(w, s),
        PlayState::EventCall => map_events::call(w, s),
        PlayState::EventSetFlag => map_events::set_flag(w),
        PlayState::EventPlaySound => map_events::play_sound(w, s),
        // Game over (play/game_over.rs).
        PlayState::GameOver => super::game_over::run(w, s),
        // Pause (play/pause.rs).
        PlayState::Paused => super::pause::run(w, s),
    }
}

/// What the play states' tests share: a world in the game, a play state's frame run on it.
#[cfg(test)]
pub(super) mod testing {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;

    pub fn run_state(w: &mut World, state: PlayState) {
        with_services(Path::new("/nonexistent"), |s| run(w, s, state));
    }

    pub fn world() -> World {
        let mut w = super::super::in_game::tests::world();
        w.harry.attack_received = -1;
        w
    }
}
