// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The game's first state (Init): the screen set, the base sound banks, the font and the Konami logo asked for.

use engine::Services;
use engine::draw2d::Screen;

use super::wait_for_loads;
use crate::{GameState, LoadWait, World, sound, states};

/// The game's files the first state loads, by its file numbers: the 16-pixel font, the Konami logo.
const FONT16: i32 = 6;
const KONAMI_LOGO: i32 = 8;
/// The boot picture's request: the game's first (the boot's).
const BOOT_PICTURE_REQUEST: u32 = 0;
/// The first state's screen.
const BOOT_SCREEN: Screen = Screen { width: 320, height: 224 };

/// The fade's steps that tell it has faded out: its low three bits at 5.
const FADE_STEP_BITS: i32 = 7;
pub(super) const FADED_OUT: i32 = 5;

/// The fade has ended faded out.
fn faded_out(w: &World) -> bool {
    w.fade.status & FADE_STEP_BITS == FADED_OUT
}

/// The game's first state: the screen set, the base sound banks asked one at a time (each once the sound is idle),
/// then the 16-pixel font and the Konami logo asked for while the boot picture fades out; once faded out, the wait for
/// the loads inside the tick, then the Konami logo. Every frame the save list is looked at (a change restarts the
/// banks from the first) and the boot picture (the boot's, in already) is drawn.
pub(super) fn run(w: &mut World, services: &mut Services<'_>) {
    match w.states.steps[0] {
        0 => {
            crate::init_screen(w, services.canvas, BOOT_SCREEN);
            states::next_game_step(w);
        }
        1 => {
            // Each base bank asked once the sound is idle; a bank is read at once (decision F), so a later look finds
            // the sound idle again.
            if sound::idle(w) {
                let step = w.states.steps[1];
                let task = usize::try_from(step).ok().and_then(|i| w.data.base_sound_tasks.get(i).copied()).unwrap_or(0);
                if task != 0 {
                    sound::request(w, services, task as i32);
                    w.states.steps[1] = w.states.steps[1].wrapping_add(1);
                } else {
                    states::next_game_step(w);
                }
            }
        }
        2 => {
            // The Konami logo's picture is found later by the number its request returns.
            let font = w.data.record_name(FONT16);
            w.files.request_picture(services.loads, &font);
            let logo = w.data.record_name(KONAMI_LOGO);
            w.logos.konami_picture = Some(w.files.request_picture(services.loads, &logo));
            let speed = w.fade.speed;
            crate::start_fade(w, true, speed);
            w.states.steps[0] = w.states.steps[0].wrapping_add(1);
        }
        3 => {
            // Once faded out, the wait for the loads runs inside this tick, then the Konami logo.
            if (w.clock.load_wait != LoadWait::None || faded_out(w)) && wait_for_loads(w, services) {
                states::set_game_state(w, GameState::KonamiLogo);
            }
        }
        _ => {}
    }
    crate::saves::update_list(w, services.saves);
    let tex = w.files.picture(BOOT_PICTURE_REQUEST);
    crate::fade::draw_screen_picture(w, services.canvas, tex);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_ended_out() {
        let mut w = World::default();
        for (status, out) in [(0, false), (1, false), (2, false), (3, false), (5, true), (13, true), (6, false)] {
            w.fade.status = status;
            assert_eq!(faded_out(&w), out, "{status}");
        }
    }
}
