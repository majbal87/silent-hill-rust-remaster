// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The movie play state: a map event's movie (Version 1 the same: reference/v1/native/src/core/play_states.rs:196-228).

use engine::Services;

use crate::{GameState, World, events, fade, input, map, screens, states};

/// The area change's transition flag for no fade-in after a movie.
const SKIP_FADE_IN: u32 = 2;

/// The movie state's steps: the fade-out begun, the chunks chosen and checked. The movie plays on the second step (the
/// original's player holds it there until the movie ends: no third step is ever seen; Version 1 the same, the state
/// left in the call that plays the movie, reference/v1/native/src/core/play_states.rs:205-228).
const MOVIE_FADING: i32 = 1;
pub(in crate::play) const MOVIE_READY: i32 = 2;

/// A movie event: the screen fades out and the chunks are chosen; once the loading
/// is done, vibration pattern 0 and its update, then the movie (the event's parameter says which), played by the one
/// movie player as its own loop; on the frame it ends, vibration pattern 1, the event done, back in the game (with no
/// fade-in when the event says so).
pub(super) fn run(w: &mut World, s: &mut Services<'_>) {
    if w.states.play_steps[0] == 0 {
        fade::continue_fade_out(w);
        w.play.loading_done = false;
        w.states.play_steps[0] = MOVIE_FADING;
    }
    if w.states.play_steps[0] == MOVIE_FADING && map::choose_chunks_and_check(w, s) {
        w.states.play_steps[0] = MOVIE_READY;
    }
    if !w.play.loading_done {
        return;
    }
    if !screens::movie_ended(w) {
        input::start_pattern(w, 0);
        input::update_vibration(w);
    }
    if !screens::play_numbered(w, s, w.play.event_parameter) {
        return;
    }
    input::start_pattern(w, 1);
    let event = w.play.event.unwrap_or_default();
    events::set_story_flag(w, event.done_flag);
    states::set_game_state(w, GameState::InGame);
    if event.transition_flags & SKIP_FADE_IN != 0 {
        w.states.steps[0] = 1;
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::run;
    use super::super::testing::world;
    use super::*;
    use crate::PlayState;
    use crate::chars::testing::with_services;
    use crate::play::RunningEvent;

    /// The movie state: the fade-out continued, the loading cleared; once the loading is done, vibration pattern 0 and the movie begun by the one player (it has the
    /// screen: the state is not called again until it ends); a movie not converted (no record) ends once its wait for the
    /// file queue is over and its record comes in; on the call after it ended, pattern 1, the event's flag, the game in again with no fade-in
    /// (its transition flags hold SKIP_FADE_IN).
    #[test]
    fn the_movie_state_begins_the_movie_and_goes_on_once_it_ends() {
        let mut w = world();
        w.clock.frames = 1;
        w.clock.counted_at = 70;
        w.play.event = Some(RunningEvent { done_flag: 43, transition_flags: SKIP_FADE_IN, ..RunningEvent::default() });
        w.play.event_parameter = 16;
        w.play.loading_done = true;
        w.states.steps[0] = 2;
        states::set_play_state(&mut w, PlayState::Movie);
        with_services(Path::new("/nonexistent"), |s| {
            run(&mut w, s, PlayState::Movie);
            assert!(!w.play.loading_done && !screens::movie_on(&w), "not begun before the loading is done");
            assert_eq!(w.states.play_steps[0], MOVIE_READY, "the chunks chosen and checked");
            let mut want = World::default();
            crate::input::start_pattern(&mut want, 1);
            w.vibration = want.vibration.clone();
            w.play.loading_done = true;
            s.loads.settle();
            run(&mut w, s, PlayState::Movie);
            assert!(screens::movie_on(&w), "the movie begun");
            assert_ne!(w.vibration, want.vibration, "pattern 0 as the movie begins");
            // Its wait for the file queue (the chunks asked), then its record in empty: it ends.
            let mut frames = 0;
            loop {
                w.clock.passed += 1;
                frames += 1;
                s.loads.settle();
                crate::files::new_frame(&mut w);
                if screens::movie_frame(&mut w, s, &[]) {
                    break;
                }
                assert!(frames < 20 && screens::movie_on(&w), "the movie has the screen until it ends");
                assert_eq!(w.states.play_state, PlayState::Movie);
            }
            assert!(!screens::movie_on(&w) && screens::movie_ended(&w));
            assert_eq!(w.states.play_state, PlayState::Movie);
            run(&mut w, s, PlayState::Movie);
            assert!(!screens::movie_ended(&w), "handed back");
        });
        assert_eq!(w.states.game_state, GameState::InGame);
        assert_eq!(w.states.steps[0], 1, "no fade-in");
        assert!(crate::events::story_flag(&w, 43));
    }
}
