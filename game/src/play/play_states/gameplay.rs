// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The gameplay play state (the translation's play_states.rs:90-135).

use engine::Services;

use super::super::SESSION_MENU;
use super::super::in_game::called;
use crate::environment::FLASHLIGHT_ALLOWED;
use crate::{PlayState, World, events, fade, harry, input, map, states};

/// The actions among the options' 14 controls: the flashlight, pause, the items, the map, the options.
const LIGHT: usize = 5;
const PAUSE: usize = 10;
const ITEM: usize = 11;
const MAP: usize = 12;
const OPTION: usize = 13;

/// Whether the button of action `action` was pressed this frame.
fn pressed(w: &World, action: usize) -> bool {
    let buttons = w.options.controls[action];
    w.input.pads.first().is_some_and(|p| p.pressed.any(buttons))
}

/// Gameplay (play_states.rs:90-135): the map's events, the room, the controller's vibration by Harry's health; then
/// the flashlight button, and what the buttons open (pause, the items, the map, the options), unless an event asks
/// for a play state or Harry is attacking. A menu open sets the menu switch; it goes once no fade is running.
pub(super) fn run(w: &mut World, s: &mut Services<'_>) {
    let no_button = w.harry.attack_received != -1;
    called(if no_button { "events::run_triggers no_button" } else { "events::run_triggers" });
    events::run_triggers(w, s, no_button);
    map::update_room(w, s);
    // Health in tenths, rounded up: a stronger heartbeat the weaker Harry is.
    let pattern = match w.harry.health.wrapping_add(40959) / 40960 {
        0 => 17,
        1 | 2 => 16,
        3 => 15,
        4 => 14,
        5 => 13,
        6 => 12,
        _ => 0,
    };
    if pattern != 0 {
        input::start_pattern(w, pattern);
    }
    if w.harry.health <= 0 {
        return;
    }
    if pressed(w, LIGHT) && w.environment.current.preset.flags & FLASHLIGHT_ALLOWED != 0 {
        w.environment.toggle_flashlight(&mut w.save.item_toggles);
    }
    if let Some(state) = w.play.event_play_state {
        states::set_play_state(w, state);
    } else if pressed(w, PAUSE) {
        states::set_play_state(w, PlayState::Paused);
    } else if harry::attacking(w) {
        return;
    } else if pressed(w, ITEM) {
        states::set_play_state(w, PlayState::StatusMenu);
    } else if pressed(w, MAP) {
        states::set_play_state(w, PlayState::MapScreen);
        w.play.message_set = 0;
    } else if pressed(w, OPTION) {
        states::set_play_state(w, PlayState::OptionsMenu);
    }
    let state = w.states.play_state;
    if matches!(state, PlayState::OptionsMenu | PlayState::StatusMenu | PlayState::MapScreen) {
        w.play.session_flags |= SESSION_MENU;
    } else if fade::fade_idle(w) {
        w.play.session_flags &= !SESSION_MENU;
    }
}

#[cfg(test)]
mod tests {
    use engine::controller::{Buttons, PadFrame};

    use super::super::testing::{run_state, world};
    use super::*;

    fn press(w: &mut World, action: usize) {
        w.options.controls[action] = Buttons::NORTH;
        crate::input::read(w, &[PadFrame { buttons: Buttons::NORTH, ..PadFrame::default() }]);
    }

    /// Gameplay goes to the play state the event picked by the triggers asks for: map0_s00's first event (every
    /// frame, flag 1 not set) asks for an event function with parameter 2.
    #[test]
    fn gameplay_moves_to_the_events_play_state() {
        let mut w = crate::events::testing::world(crate::events::testing::map0_s00());
        (w.harry.health, w.harry.attack_received) = (100 << 12, -1);
        run_state(&mut w, PlayState::Gameplay);
        assert_eq!((w.states.play_state, w.play.event_parameter), (PlayState::EventCall, 2));
    }

    /// The menus' buttons open their play states with the menu switch set; with no menu and no fade the switch goes.
    /// Pause opens even while Harry attacks; the vibration follows Harry's health in tenths, and with no health
    /// nothing is opened.
    #[test]
    fn gameplay_buttons_and_the_menu_switch() {
        for (action, state) in [(OPTION, PlayState::OptionsMenu), (ITEM, PlayState::StatusMenu), (MAP, PlayState::MapScreen)] {
            let mut w = world();
            w.play.message_set = 3;
            press(&mut w, action);
            run_state(&mut w, PlayState::Gameplay);
            assert_eq!(w.states.play_state, state);
            assert_eq!(w.play.session_flags & SESSION_MENU, SESSION_MENU);
            assert_eq!(w.play.message_set, if state == PlayState::MapScreen { 0 } else { 3 });
            w.states.play_state = PlayState::Gameplay;
            crate::input::read(&mut w, &[PadFrame::default()]);
            // No fade running (the fade's idle status).
            w.fade.status = 1;
            run_state(&mut w, PlayState::Gameplay);
            assert_eq!(w.play.session_flags & SESSION_MENU, 0, "the switch goes with no fade running");
        }
        let mut w = world();
        press(&mut w, PAUSE);
        run_state(&mut w, PlayState::Gameplay);
        assert_eq!(w.states.play_state, PlayState::Paused);
        // A tenth of health or less: pattern 16; none: 17, and the buttons open nothing.
        let mut w = world();
        w.harry.health = 4096;
        run_state(&mut w, PlayState::Gameplay);
        let mut want = World::default();
        crate::input::start_pattern(&mut want, 16);
        assert_eq!(w.vibration, want.vibration);
        let mut w = world();
        w.harry.health = 0;
        press(&mut w, PAUSE);
        run_state(&mut w, PlayState::Gameplay);
        let mut want = World::default();
        crate::input::start_pattern(&mut want, 17);
        assert_eq!((w.vibration.clone(), w.states.play_state), (want.vibration, PlayState::Gameplay));
    }
}
