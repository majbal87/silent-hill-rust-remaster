// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Game over (the facts of Version 1's core/play_states.rs:506-644): Harry frozen, one more continue counted, the
//! title's cursor put on "continue", a tip not seen yet chosen with the game's random draw (those that fit the place
//! three times as likely) and read while the picture fades out. "GAME OVER" for four seconds (or until enter or
//! cancel), fading out; on hard straight back to the title, else the tip for eight seconds (or until enter or cancel),
//! marked seen, fading out; then back to the title by the warm boot.
//!
//! The world stops around it (the in-game frame's time step 0), and from its third step the music's pause flag leaves
//! the world undrawn: "GAME OVER" and the tip stand on black.
//!
//! Fixed numbers here, who decided them: 15 tips from the tips' first picture file (1949) on, the last two for dark places,
//! the weight 3, the 99 continues, the seconds and the fade speeds, the text's place (104, 104): the game's.
//!
//! Removed, the console's: the wait inside the frame for the file queue before the tip (the step waits here on the
//! file queue, the screen black meanwhile).
//!
//! Fixed, the original's bug (in the game's own rules, kept to the same effect): the tip's word was looked up as in
//! 32-bit flag words (`tip >> 5`), always word 0 for 15 tips; here one word, as the game in fact reads it.

use engine::Services;
use engine::controller::Buttons;

use crate::events::{FADE_AUTO, FADE_BLACK, FADE_START, screen_fade};
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::{GameState, PlayState, World, fade, harry, screens, sound, states, text};

use super::MUSIC_PAUSE;

/// The tips: how many, the first's file, the first of the two for dark places, all seen.
const TIPS: i32 = 15;
const FIRST_TIP_FILE: i32 = 1949;
const DARK_TIPS: i32 = 13;
const ALL_SEEN: u16 = 0x7FFF;
/// The most continues counted.
const MOST_CONTINUES: u8 = 99;
/// "GAME OVER" as the game's bytes, and where it is drawn.
const GAME_OVER: &[u8] = b"\x07GAME_OVER";
const TEXT_X: i32 = 104;
const TEXT_Y: i32 = 104;
/// The difficulty the tip is skipped on.
const HARD: i32 = 1;
/// The frames "GAME OVER" and the tip stay at most.
const TEXT_FRAMES: i32 = 4 * 60;
const TIP_FRAMES: i32 = 8 * 60;
/// The fades' speeds (4.12 a second).
const FADE_HALF: i32 = 0x800;
const FADE_TWO: i32 = 0x2000;
/// The controls' enter and cancel actions.
const ENTER: usize = 0;
const CANCEL: usize = 1;

/// Whether tip `tip` fits where Harry died: a dark-place tip in a dark place or one where the flashlight may be on,
/// any other tip elsewhere.
fn fits(w: &World, tip: i32) -> bool {
    let dark = w.environment.current.preset.flags & (DARK | FLASHLIGHT_ALLOWED) != 0;
    let dark_tip = (tip.wrapping_sub(DARK_TIPS) as u32) < 2;
    dark == dark_tip
}

/// Whether tip `tip` has not been seen.
fn unseen(seen: u16, tip: i32) -> bool {
    seen >> tip & 1 == 0
}

/// The tip chosen with the game's random draw: each tip not seen weighs 1, or 3 if it fits the place.
fn choose_tip(w: &mut World) -> u8 {
    let seen = w.options.tips_seen;
    let mut weight = 0;
    for tip in 0..TIPS {
        if unseen(seen, tip) {
            weight += if fits(w, tip) { 3 } else { 1 };
        }
    }
    let mut pick = w.random.next_15_bits() % weight;
    let mut tip = 0;
    while tip < TIPS {
        if unseen(seen, tip) {
            if fits(w, tip) {
                if pick < 3 {
                    break;
                }
                pick -= 3;
            } else {
                if pick <= 0 {
                    break;
                }
                pick -= 1;
            }
        }
        tip += 1;
    }
    tip as u8
}

/// Enter or cancel pressed this frame.
fn confirm_pressed(w: &World) -> bool {
    let controls = w.options.controls;
    w.input.pads.first().is_some_and(|p| p.pressed.any(Buttons(controls[ENTER].0 | controls[CANCEL].0)))
}

/// "GAME OVER" drawn at its place.
fn draw_game_over(w: &mut World, s: &mut Services<'_>) {
    text::keep_font(w, s);
    text::set_string_position(w, TEXT_X, TEXT_Y);
    text::draw_text(w, s.canvas, GAME_OVER);
}

/// The tip's picture drawn over the whole screen.
fn draw_tip(w: &mut World, s: &mut Services<'_>) {
    let tex = w.play.tip_picture.and_then(|n| w.files.picture(n));
    fade::draw_screen_picture(w, s.canvas, tex);
}

/// A frame of game over.
pub(super) fn run(w: &mut World, s: &mut Services<'_>) {
    let step = w.states.play_steps[0];
    match step {
        0 | 1 => {
            if step == 0 {
                begin(w, s);
                states::next_play_step(w);
            }
            screen_fade(w, FADE_AUTO, true, FADE_BLACK, FADE_HALF, false);
        }
        2 | 3 => {
            if step == 2 {
                screen_fade(w, FADE_START, false, FADE_BLACK, FADE_HALF, false);
                states::next_play_step(w);
            }
            draw_game_over(w, s);
            w.states.play_step_data[0] = w.states.play_step_data[0].wrapping_add(1);
            if confirm_pressed(w) || w.states.play_step_data[0] > TEXT_FRAMES {
                states::next_play_step(w);
            }
        }
        4 => {
            draw_game_over(w, s);
            screen_fade(w, FADE_AUTO, true, FADE_BLACK, FADE_TWO, false);
        }
        5 | 6 => {
            if step == 5 {
                if w.save.difficulty == HARD {
                    states::end_play_steps(w);
                    pause_music(w);
                    return;
                }
                // The file queue empty before the tip shows.
                if w.files.length() != 0 {
                    pause_music(w);
                    return;
                }
                sound::requests::stop_radio(w, s);
                states::next_play_step(w);
            }
            screen_fade(w, FADE_AUTO, false, FADE_BLACK, FADE_TWO, false);
            w.states.play_step_data[0] = 0;
            draw_tip(w, s);
        }
        7 => {
            w.states.play_step_data[0] = w.states.play_step_data[0].wrapping_add(1);
            draw_tip(w, s);
            if confirm_pressed(w) || w.states.play_step_data[0] > TIP_FRAMES {
                w.options.tips_seen |= 1 << w.play.tip_shown;
                crate::settings::keep_at_once(w);
                states::next_play_step(w);
            }
        }
        8 => {
            draw_tip(w, s);
            screen_fade(w, FADE_AUTO, true, FADE_BLACK, FADE_TWO, false);
        }
        _ => {
            harry::unfreeze(w, s, 0);
            states::set_play_state(w, PlayState::Gameplay);
            states::warm_boot(w, s);
            // The game state is no longer the game's: the original's warm boot ends inside this frame.
            w.sound.requests.music_flags |= MUSIC_PAUSE;
            return;
        }
    }
    pause_music(w);
}

/// The music's pause flag from the third step on, and whenever the game state is not the game's.
fn pause_music(w: &mut World) {
    if w.states.play_steps[0] >= 2 || w.states.game_state != GameState::InGame {
        w.sound.requests.music_flags |= MUSIC_PAUSE;
    }
}

/// The first frame: Harry frozen, one more continue, the title's cursor on "continue", the tip chosen and read.
fn begin(w: &mut World, s: &mut Services<'_>) {
    harry::freeze(w, s);
    w.states.play_step_data[0] = 0;
    let continues = &mut w.save_list.autosave.stats.continues;
    if *continues < MOST_CONTINUES {
        *continues += 1;
    }
    screens::select_continue(w);
    // Every tip seen starts them again: the tips' own bits judged (a stray bit above them, only from a settings file
    // edited by hand or damaged, would leave no tip to choose and divide by none).
    if w.options.tips_seen & ALL_SEEN == ALL_SEEN {
        w.options.tips_seen = 0;
        crate::settings::keep_at_once(w);
    }
    let tip = choose_tip(w);
    w.play.tip_shown = tip;
    let name = w.data.record_name(FIRST_TIP_FILE + tip as i32);
    w.play.tip_picture = Some(w.files.request_picture(s.loads, &name));
}

#[cfg(test)]
mod tests {
    use engine::controller::PadFrame;

    use super::super::play_states::testing::{run_state, world};
    use super::*;

    fn game_over_world() -> World {
        let mut w = world();
        w.states.play_state = PlayState::GameOver;
        w
    }

    fn press(w: &mut World, buttons: Buttons) {
        crate::input::read(w, &[PadFrame::default()]);
        crate::input::read(w, &[PadFrame { buttons, ..PadFrame::default() }]);
    }

    /// The fit: outdoors (no dark, no flashlight) the ordinary tips fit, in the dark the last two.
    #[test]
    fn tips_fit_their_places() {
        let mut w = game_over_world();
        w.environment.current.preset.flags = 0;
        assert!(fits(&w, 0) && fits(&w, 12) && !fits(&w, 13) && !fits(&w, 14));
        w.environment.current.preset.flags = DARK;
        assert!(!fits(&w, 0) && !fits(&w, 12) && fits(&w, 13) && fits(&w, 14));
        w.environment.current.preset.flags = FLASHLIGHT_ALLOWED;
        assert!(!fits(&w, 0) && fits(&w, 14));
    }

    /// The choice follows the weights: the first tip that fits holds the first three picks, the next the next three,
    /// the ones that don't fit one pick each; seen tips are passed.
    #[test]
    fn the_draw_is_the_games() {
        let mut w = game_over_world();
        w.environment.current.preset.flags = 0;
        // The random draw for a seed whose first 15-bit value picks tip 0, then tip 1 (4, 3) past tips 0 and 1 seen.
        let mut seed = 0;
        loop {
            let mut r = crate::maths::Random { seed };
            if r.next_15_bits() % 41 == 1 {
                break;
            }
            seed += 1;
        }
        w.random.seed = seed;
        assert_eq!(choose_tip(&mut w), 0, "pick 1 is within tip 0's three");
        // Tip 0 seen: 38 weight left, tip 1 first.
        w.options.tips_seen = 1;
        let mut seed = 0;
        loop {
            let mut r = crate::maths::Random { seed };
            if r.next_15_bits() % 38 == 3 {
                break;
            }
            seed += 1;
        }
        w.random.seed = seed;
        assert_eq!(choose_tip(&mut w), 2, "pick 3 is past tip 1's three, in tip 2's");
    }

    /// The first frame: Harry frozen, a continue counted (not past 99), the cursor on continue, all tips seen start
    /// again, the tip's picture asked, step 1; the fade to black started at half a second a second.
    #[test]
    fn the_first_frame() {
        let mut w = game_over_world();
        w.save_list.autosave.stats.continues = 98;
        w.options.tips_seen = ALL_SEEN;
        run_state(&mut w, PlayState::GameOver);
        assert_eq!(w.states.play_steps[0], 1);
        assert_eq!(w.save_list.autosave.stats.continues, 99);
        assert_eq!(w.options.tips_seen, 0);
        assert!(w.play.tip_picture.is_some());
        assert_eq!(w.fade.speed, FADE_HALF);
        assert!(w.harry.control_disabled);
        assert_eq!(w.title.selected, 1);
        let mut w = game_over_world();
        w.save_list.autosave.stats.continues = 99;
        run_state(&mut w, PlayState::GameOver);
        assert_eq!(w.save_list.autosave.stats.continues, 99);
    }

    /// Every tip seen with a bit past the 15 tips set (a settings file's `game.tips_seen` edited by hand or damaged:
    /// the game sets only the tips' own bits) starts the tips again as every tip seen does, never a division by none
    /// left to choose from (O17, O70, S40): the same tip, the same draws.
    #[test]
    fn every_tip_seen_with_a_stray_bit_starts_again() {
        let mut seen = game_over_world();
        seen.options.tips_seen = ALL_SEEN;
        run_state(&mut seen, PlayState::GameOver);
        for stray in [0xFFFF, 0x8000 | ALL_SEEN] {
            let mut w = game_over_world();
            w.options.tips_seen = stray;
            run_state(&mut w, PlayState::GameOver);
            assert_eq!(w.options.tips_seen, 0, "{stray:#X}: the tips start again");
            assert_eq!((w.play.tip_shown, w.random.seed), (seen.play.tip_shown, seen.random.seed), "{stray:#X}");
        }
    }

    /// "GAME OVER" stays 240 frames then moves on; enter moves on at once; the music is paused from the third step.
    #[test]
    fn game_over_lasts_four_seconds_or_a_button() {
        let mut w = game_over_world();
        w.states.play_steps[0] = 3;
        for _ in 0..240 {
            w.sound.requests.music_flags = 0;
            run_state(&mut w, PlayState::GameOver);
            assert_eq!(w.states.play_steps[0], 3);
            assert_ne!(w.sound.requests.music_flags & MUSIC_PAUSE, 0, "paused from the third step");
        }
        run_state(&mut w, PlayState::GameOver);
        assert_eq!(w.states.play_steps[0], 4);
        let mut w = game_over_world();
        w.options.controls[ENTER] = Buttons::SOUTH;
        w.states.play_steps[0] = 3;
        press(&mut w, Buttons::SOUTH);
        run_state(&mut w, PlayState::GameOver);
        assert_eq!(w.states.play_steps[0], 4);
    }

    /// On hard the tip is skipped: step 5 ends the steps, and the frame after unfreezes Harry and starts the warm boot.
    #[test]
    fn hard_skips_the_tip() {
        let mut w = game_over_world();
        w.save.difficulty = HARD;
        w.states.play_steps[0] = 5;
        run_state(&mut w, PlayState::GameOver);
        assert_eq!(w.states.play_steps[0], -1);
        run_state(&mut w, PlayState::GameOver);
        assert_eq!(w.states.play_state, PlayState::Gameplay);
        assert!(states::warm_booting(&w));
        assert!(!w.harry.control_disabled);
    }

    /// A whole game over, frame by frame with the fades and the file queue running: every step in order, ending in the
    /// warm boot.
    #[test]
    fn the_whole_game_over() {
        let mut w = game_over_world();
        w.clock.delta_time = 136;
        w.clock.delta_time_raw = 136;
        let mut seen = Vec::new();
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| {
            for _ in 0..5000 {
                let step = w.states.play_steps[0];
                if seen.last() != Some(&step) {
                    seen.push(step);
                }
                if states::warm_booting(&w) {
                    break;
                }
                run(&mut w, s);
                crate::update_fade(&mut w, s);
                s.loads.settle();
                crate::files::update(&mut w, s);
            }
        });
        assert_eq!(seen[..9], [0, 1, 2, 3, 4, 5, 6, 7, 8], "{seen:?}");
        assert!(states::warm_booting(&w), "{seen:?}");
    }

    /// The tip waits for the file queue, then stops the radio and fades in; shown 8 seconds at most, marked seen once
    /// over.
    #[test]
    fn the_tip_is_marked_seen() {
        let mut w = game_over_world();
        w.play.tip_shown = 7;
        w.states.play_steps[0] = 7;
        w.states.play_step_data[0] = TIP_FRAMES;
        run_state(&mut w, PlayState::GameOver);
        assert_eq!(w.states.play_steps[0], 8);
        assert_eq!(w.options.tips_seen, 1 << 7);
        // Kept in the settings file the moment it is seen, with no visit to the Options (S107: the tips seen as the
        // extras unlocked).
        let dir = std::env::temp_dir().join(format!("sh-tip-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut settings = engine::settings::Settings::open(&dir.join("settings.txt"));
        crate::settings::keep_options_from_now(&mut w);
        crate::settings::keep_options(&mut w, &mut settings);
        assert_eq!(settings.get("game.tips_seen"), Some("128"), "kept at once");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
