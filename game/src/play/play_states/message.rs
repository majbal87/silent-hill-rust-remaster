// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The message play state (the translation's play_states.rs:325-346).

use engine::Services;

use super::super::SESSION_FLAG_5;
use crate::{PlayState, World, events, harry, states};

/// The area change's transition flag that keeps the world's time under a message.
const UNFREEZE_WORLD: u32 = 1;

/// What drawing a map message returns once the first choice is made.
const CHOSE_FIRST: i32 = 1;

/// The enemies' model kinds.
const ENEMY_KINDS: std::ops::RangeInclusive<i32> = 1..=24;

/// A message on screen (play_states.rs:325-346): the world's time comes back unless an enemy lives (unless the event
/// or the session's switch 5 keeps it); Harry is frozen; once the player answers with the first choice, the event is
/// done, gameplay goes on and Harry is let go.
pub(super) fn run(w: &mut World, s: &mut Services<'_>) {
    let event = w.play.event.unwrap_or_default();
    if event.transition_flags & UNFREEZE_WORLD == 0 && w.play.session_flags & SESSION_FLAG_5 == 0 {
        let enemy_alive = w.chars.list.iter().any(|c| ENEMY_KINDS.contains(&c.kind) && c.health > 0);
        if !enemy_alive {
            w.clock.delta_time = w.play.delta_time_kept;
        }
    } else {
        w.clock.delta_time = w.play.delta_time_kept;
    }
    if w.play.message_set == 0 {
        harry::freeze(w, s);
    }
    let message = w.play.event_parameter as i32;
    if events::draw_map_message(w, s, message) == CHOSE_FIRST {
        events::set_story_flag(w, event.done_flag);
        states::set_play_state(w, PlayState::Gameplay);
        harry::unfreeze(w, s, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{run_state, world};
    use super::*;
    use crate::play::RunningEvent;

    /// A message: the world's time comes back from the kept step unless an enemy (kinds 1-24) lives; with the event's
    /// unfreeze flag or the session's switch 5 it comes back anyway.
    #[test]
    fn a_message_gives_the_worlds_time_back() {
        let cases = [(0, 0, 0, 0, true), (5, 100, 0, 0, false), (5, 0, 0, 0, true), (25, 100, 0, 0, true), (5, 100, 1, 0, true), (5, 100, 0, SESSION_FLAG_5, true)];
        for (kind, health, unfreeze, session, back) in cases {
            let mut w = world();
            w.play.session_flags = session;
            w.play.delta_time_kept = 136;
            w.clock.delta_time = 0;
            w.chars.list.push(crate::chars::Character { kind, health, ..Default::default() });
            w.play.event = Some(RunningEvent { transition_flags: unfreeze, ..RunningEvent::default() });
            w.states.play_state = PlayState::ReadMessage;
            run_state(&mut w, PlayState::ReadMessage);
            assert_eq!(w.clock.delta_time, if back { 136 } else { 0 }, "kind {kind} health {health} unfreeze {unfreeze}");
        }
    }
}
