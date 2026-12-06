// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The inspect and read events the places share (facts: Version 1's event/messages.rs and event/screen.rs, each
//! place's own, Version 2's maps/map2_s00.rs): a note or a thing looked at as a still picture over the game, with its
//! message, the picture dimmed behind a second message, and the picture a bent-down Harry looks at on the ground. One
//! rule; each place's own picture, messages and flags are data (`Looked`).

use engine::Services;

use crate::events::{self, FADE_AUTO, FADE_BLACK, FADE_START, FADE_WAIT, PictureCommand};
use crate::maps::pickups::{BEND_DOWN, STAND_UP};
use crate::{PlayState, World, harry, next_play_step_at, set_play_state};

/// A still picture dimmed behind a message (6/32 of its own 256ths).
pub const DIMMED: u8 = 48;
/// No first message: the picture shows until a button.
const NO_MESSAGE: i32 = 0;

/// The enter or cancel button pressed this frame (the buttons in the options' controls).
fn confirm_pressed(w: &World) -> bool {
    let pressed = w.input.pads.first().map(|p| p.pressed).unwrap_or_default();
    pressed.any(w.options.controls[0] | w.options.controls[1])
}

/// Map message `message` over the still picture `file`: Harry stops, the screen fades to black at `speed_out` while
/// the picture is read, fades in on it at `speed_in`, the message, out again at `speed_in`, and back in on the game at
/// `speed_out` (on the sub-step).
pub fn show_message_over_picture(w: &mut World, s: &mut Services<'_>, file: i32, speed_out: i32, speed_in: i32, message: i32) {
    match w.states.play_steps[1] {
        step @ (0 | 1) => {
            if step == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, true, FADE_BLACK, speed_out, false);
                next_play_step_at(w, 1);
            }
            events::picture(w, s, PictureCommand::Auto, file, true);
        }
        2 => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, true),
        3 => {
            events::draw_picture(w, s);
            events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, speed_in, true);
        }
        4 => {
            events::draw_picture(w, s);
            events::show_message(w, s, false, message, 0, 0, 0, true);
        }
        5 => {
            events::draw_picture(w, s);
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, speed_in, true);
        }
        _ => {
            events::screen_fade(w, FADE_START, false, FADE_BLACK, speed_out, false);
            back_to_gameplay(w, s);
        }
    }
}

/// As `show_message_over_picture`, with two messages: the first over the picture (with none, until enter or cancel is
/// pressed), the second over the picture dimmed.
pub fn show_messages_over_dimmed_picture(w: &mut World, s: &mut Services<'_>, file: i32, speed_out: i32, speed_in: i32, first: i32, second: i32) {
    match w.states.play_steps[1] {
        step @ (0 | 1) => {
            if step == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, true, FADE_BLACK, speed_out, false);
                next_play_step_at(w, 1);
            }
            events::picture(w, s, PictureCommand::Auto, file, true);
        }
        2 => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, true),
        3 => {
            events::draw_picture(w, s);
            events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, speed_in, true);
        }
        4 => {
            events::draw_picture(w, s);
            if first != NO_MESSAGE {
                events::show_message(w, s, false, first, 0, 0, 0, true);
            } else if confirm_pressed(w) {
                next_play_step_at(w, 1);
            }
        }
        5 => {
            w.events.pictures.level = Some(DIMMED);
            events::draw_picture(w, s);
            events::show_message(w, s, false, second, 0, 0, 0, true);
        }
        6 => {
            w.events.pictures.level = Some(DIMMED);
            events::draw_picture(w, s);
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, speed_in, true);
        }
        _ => {
            events::screen_fade(w, FADE_START, false, FADE_BLACK, speed_out, false);
            back_to_gameplay(w, s);
        }
    }
}

/// Harry given his control back and play going on.
fn back_to_gameplay(w: &mut World, s: &mut Services<'_>) {
    harry::unfreeze(w, s, 0);
    set_play_state(w, PlayState::Gameplay);
}

/// A thing on the ground looked at: its picture's file, its message, the story flag set as the picture comes up (0:
/// none), the item it puts in Harry's items at the end (0: none), and whether the picture fades out before the game
/// comes back (else the game is back at once and fades in).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looked {
    pub picture: i32,
    pub message: i32,
    pub flag: i32,
    pub item: u8,
    pub fades_out: bool,
}

/// The steps every such look shares: Harry bends down, the picture read while he stops, the screen fades out, the
/// picture waited for (steps 0 to 4). True while they run.
pub fn bend_and_read(w: &mut World, s: &mut Services<'_>, file: i32) -> bool {
    let step = w.states.play_steps[0];
    match step {
        0 | 1 => {
            if step == 0 {
                harry::freeze(w, s);
                events::picture(w, s, PictureCommand::Read, file, false);
                crate::next_play_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, events::Walker::Harry, BEND_DOWN),
        3 => events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false),
        4 => events::picture(w, s, PictureCommand::AwaitRead, 0, false),
        _ => return false,
    }
    true
}

/// A thing on the ground looked at: the picture fades in, its message, the picture fades out (or the game comes back
/// at once), Harry stands up; the item given at the end.
pub fn look_at_picture(w: &mut World, s: &mut Services<'_>, look: &Looked) {
    if bend_and_read(w, s, look.picture) {
        return;
    }
    let step = w.states.play_steps[0];
    let fades = look.fades_out as i32;
    match step {
        5 => {
            events::draw_picture(w, s);
            if look.flag != 0 {
                w.save.set_story_flag(look.flag);
            }
            events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, 0, false);
        }
        6 => {
            events::draw_picture(w, s);
            events::show_message(w, s, false, look.message, 0, 0, 0, false);
        }
        7 if fades == 1 => {
            events::draw_picture(w, s);
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false);
        }
        7 | 8 if step == 7 + fades => events::screen_fade(w, FADE_AUTO, false, FADE_BLACK, 0, false),
        _ if step == 8 + fades => events::play_to_end(w, events::Walker::Harry, STAND_UP),
        _ => {
            back_to_gameplay(w, s);
            if look.item != 0 {
                events::item_command(w, s, events::ItemCommand::Add, look.item, 1, false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::states;

    /// The look's steps past the picture coming up: its flag at step 5; with `fades_out` one step more before the game
    /// comes back; the last step gives Harry back.
    #[test]
    fn a_picture_looked_at() {
        let look = Looked { picture: 1947, message: 23, flag: 148, item: 0, fades_out: true };
        let mut w = world(map0_s00());
        w.states.play_steps[0] = 5;
        with_services(Path::new("/nonexistent"), |s| look_at_picture(&mut w, s, &look));
        assert!(w.save.story_flag(148));
        w.states.play_steps[0] = 11;
        states::set_play_state(&mut w, PlayState::EventCall);
        w.states.play_steps[0] = 11;
        with_services(Path::new("/nonexistent"), |s| look_at_picture(&mut w, s, &look));
        assert_eq!(w.states.play_state, PlayState::Gameplay);
    }
}
