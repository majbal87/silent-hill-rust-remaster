// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The play states that run a map event's own step: its function, its flag, its sound (the translation's
//! play_states.rs:400-420, Version 2's core/play_states.rs:712-723).

use engine::Services;

use crate::{PlayState, World, events, maps};

/// An event function of the map (play_states.rs:400-410): the event's flag (when it has transition flags), the
/// world's time back, then the map's function the event's parameter names.
pub(super) fn call(w: &mut World, s: &mut Services<'_>) {
    let event = w.play.event.unwrap_or_default();
    if event.transition_flags != 0 {
        events::set_story_flag(w, event.done_flag);
    }
    w.clock.delta_time = w.play.delta_time_kept;
    let parameter = w.play.event_parameter as i32;
    maps::event(w, s, parameter);
}

/// An event that only sets its flag (play_states.rs:412-420): the world's time back, the flag set, back to gameplay
/// at once (the play state alone, not its steps).
pub(super) fn set_flag(w: &mut World) {
    w.clock.delta_time = w.play.delta_time_kept;
    let event = w.play.event.unwrap_or_default();
    events::set_story_flag(w, event.done_flag);
    w.states.play_state = PlayState::Gameplay;
}

/// The first sound a sound event's parameter counts from.
const FIRST_EVENT_SOUND: i32 = 1280;

/// An event that plays a sound: the world's time back, the sound its parameter names asked for, the event's flag set,
/// back to gameplay (the play state alone). No event of the maps' tables uses it; the table has it.
pub(super) fn play_sound(w: &mut World, s: &mut Services<'_>) {
    w.clock.delta_time = w.play.delta_time_kept;
    let sound = (w.play.event_parameter as u16 as i32).wrapping_add(FIRST_EVENT_SOUND) & 0xFFFF;
    crate::sound::request(w, s, sound);
    let event = w.play.event.unwrap_or_default();
    events::set_story_flag(w, event.done_flag);
    w.states.play_state = PlayState::Gameplay;
}

#[cfg(test)]
mod tests {
    use super::super::testing::{run_state, world};
    use super::*;
    use crate::play::RunningEvent;

    /// An event function: its flag when it has transition flags, the world's time back; an event that only sets its
    /// flag: the flag, the time, gameplay with the steps left as they are.
    #[test]
    fn event_function_and_set_flag() {
        let mut w = world();
        w.play.delta_time_kept = 136;
        w.clock.delta_time = 0;
        w.play.event = Some(RunningEvent { done_flag: 41, transition_flags: 1, ..RunningEvent::default() });
        run_state(&mut w, PlayState::EventCall);
        assert!(crate::events::story_flag(&w, 41));
        assert_eq!(w.clock.delta_time, 136);
        let mut w = world();
        w.play.delta_time_kept = 136;
        w.clock.delta_time = 0;
        w.play.event = Some(RunningEvent { done_flag: 42, ..RunningEvent::default() });
        w.states.play_state = PlayState::EventSetFlag;
        w.states.play_steps = [3, 1, 0];
        run_state(&mut w, PlayState::EventSetFlag);
        assert!(crate::events::story_flag(&w, 42));
        assert_eq!((w.clock.delta_time, w.states.play_state, w.states.play_steps), (136, PlayState::Gameplay, [3, 1, 0]));
    }
}
