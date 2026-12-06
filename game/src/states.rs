// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The game states and play states (U0): changing a state starts its steps and their times from 0; the steps move
//! on one at a time or jump; the warm reset's buttons and its 2-second hold, and the warm boot back to the title, a
//! step a frame.

use engine::Services;
use engine::controller::Buttons;

use crate::events::screen::BORDERS_GONE;
use crate::input::demo;
use crate::{GameState, PlayState, WarmBoot, World, files, input, screens, sound};

/// The exit movie's state: the retail game never reaches it (nothing switches to it); as the game's own, straight back
/// to play, logged.
pub(crate) fn exit_movie(w: &mut World) {
    eprintln!("[game] the exit movie's state: straight back to play");
    set_game_state(w, GameState::InGame);
}

/// Moves the game to `state`: its steps and their times from 0, and the play state back to gameplay.
pub(crate) fn set_game_state(w: &mut World, state: GameState) {
    let s = &mut w.states;
    s.previous = s.game_state;
    s.game_state = state;
    s.state_time = 0;
    s.steps = [0; 3];
    s.step_time = 0;
    set_play_state(w, PlayState::Gameplay);
}

/// The game state's next step: its time and the steps under it from 0.
pub(crate) fn next_game_step(w: &mut World) {
    let s = &mut w.states;
    s.step_time = 0;
    s.steps[1] = 0;
    s.steps[2] = 0;
    s.steps[0] = s.steps[0].wrapping_add(1);
}

/// Moves the play state to `state`, its time, steps and data from 0.
pub(crate) fn set_play_state(w: &mut World, state: PlayState) {
    let s = &mut w.states;
    s.play_state = state;
    s.play_state_time = 0;
    s.play_steps = [0; 3];
    s.play_step_data = [0; 2];
}

/// Ends the play state's steps: step -1 (no step a script has), the other steps and data from 0.
pub(crate) fn end_play_steps(w: &mut World) {
    set_play_step(w, -1);
}

/// Jumps the play state to step `step`, the other steps and data from 0.
pub(crate) fn set_play_step(w: &mut World, step: i32) {
    let s = &mut w.states;
    s.play_steps[0] = step;
    s.play_step_data[0] = 0;
    s.play_steps[1] = 0;
    s.play_step_data[1] = 0;
    s.play_steps[2] = 0;
}

/// Sets the play state's counter `index` (0 the step, 1 the sub-step, 2 the third) to `step`: the counters under it
/// and their data from 0.
pub(crate) fn set_play_step_at(w: &mut World, index: usize, step: i32) {
    let s = &mut w.states;
    match index {
        0 => set_play_step(w, step),
        1 => {
            s.play_steps[1] = step;
            s.play_step_data[1] = 0;
            s.play_steps[2] = 0;
        }
        _ => s.play_steps[2] = step,
    }
}

/// The play state's next step: the counters under it and their data from 0.
pub(crate) fn next_play_step(w: &mut World) {
    let s = &mut w.states;
    s.play_step_data[0] = 0;
    s.play_steps[1] = 0;
    s.play_step_data[1] = 0;
    s.play_steps[2] = 0;
    s.play_steps[0] = s.play_steps[0].wrapping_add(1);
}

/// The next step of the play state's counter `index`: the counters under it and their data from 0.
pub(crate) fn next_play_step_at(w: &mut World, index: usize) {
    let s = &mut w.states;
    match index {
        0 => next_play_step(w),
        1 => {
            s.play_step_data[1] = 0;
            s.play_steps[2] = 0;
            s.play_steps[1] = s.play_steps[1].wrapping_add(1);
        }
        _ => s.play_steps[2] = s.play_steps[2].wrapping_add(1),
    }
}

/// The reset's buttons: Select, Start, L1, L2, R1 and R2 all held with one of them pressed; or Start pressed with
/// the top and left face buttons held (and nothing else). Select and Start held together for over 2 seconds.
const ALL: Buttons = Buttons(
    Buttons::SELECT.0 | Buttons::START.0 | Buttons::L2.0 | Buttons::R2.0 | Buttons::L1.0 | Buttons::R1.0,
);
const ALT: Buttons = Buttons(Buttons::START.0 | Buttons::NORTH.0 | Buttons::WEST.0);
const HOLD: Buttons = Buttons(Buttons::SELECT.0 | Buttons::START.0);
const HOLD_FRAMES: i32 = 2 * 60;

/// No reset now: before the intro's second cut, while a save loads or writes.
fn reset_barred(w: &World) -> bool {
    let state = w.states.game_state;
    let step = w.states.steps[0];
    (state as i32) < (GameState::MovieIntroAlternate as i32)
        || (state == GameState::LoadSavegameScreen && step == 4)
        || (state == GameState::SaveScreen && (step == 2 || step == 3))
}

/// Whether to reset to the title now: never before the intro's second cut, while a save loads or writes, or in the
/// title menu; on the reset's buttons on the player's controller frame.
pub(crate) fn warm_reset_wanted(w: &World) -> bool {
    if reset_barred(w) || w.states.game_state == GameState::MainMenu {
        return false;
    }
    let Some(pad) = w.input.pads.first() else {
        return false;
    };
    warm_reset_on(w, pad.held, pad.pressed)
}

/// `warm_reset_wanted` on a read of the player's controller of the caller's own: `held` the buttons down at it,
/// `pressed` those newly down since the read before (the movie player reads the controller once a frame taken).
pub(crate) fn warm_reset_on(w: &World, held: Buttons, pressed: Buttons) -> bool {
    if reset_barred(w) || w.states.game_state == GameState::MainMenu {
        return false;
    }
    (held == ALL && pressed.any(ALL)) || (held == ALT && pressed.any(Buttons::START))
}

/// The main pass's reset check, in the original's order (Version 1 the same: reference/v1/native/src/core/
/// main_loop.rs:219-249): barred as `warm_reset_wanted` is (the hold kept as it is); a demo whose idle count has
/// passed 30 seconds resets (a demo that ended is given a full count: `input::demo`), and outside a demo the count
/// stays 0; never in the title menu; the hold cleared unless Select and Start are both held; a reset once held over 2
/// seconds, or on the reset's buttons. (A game over calls the warm boot itself.)
pub(crate) fn warm_reset_step(w: &mut World) -> bool {
    if reset_barred(w) {
        return false;
    }
    // The pause menu's Return to Title, answered Yes (Version 1 pressed the reset's buttons for it).
    if std::mem::take(&mut w.states.title_asked) {
        return true;
    }
    if demo::playing(w) {
        if w.demo.idle_frames > demo::IDLE_LIMIT {
            return true;
        }
    } else {
        w.demo.idle_frames = 0;
    }
    if w.states.game_state == GameState::MainMenu {
        return false;
    }
    let held = w.input.pads.first().map_or(Buttons::NONE, |p| p.held);
    if held.0 & HOLD.0 != HOLD.0 {
        w.states.reset_hold = 0;
    }
    w.states.reset_hold > HOLD_FRAMES || warm_reset_wanted(w)
}

/// The sound request that stops the sounds, the one that stops the music, and the ambience the title has.
const STOP_SOUNDS: i32 = 19;
const STOP_MUSIC: i32 = 20;
const TITLE_AMBIENCE: i32 = 1;
/// The vibration pattern that stops the motors.
const STOP_VIBRATION: i32 = 4;

/// Back to the title menu from anywhere, a step a call; called again each frame while `world.warm_boot` is not
/// `Off`. In the original's order: vibration stopped; the sounds stopped, then the music, each waited on until the
/// sound is idle; the file queue reset and waited on until empty; the sound reset and the title's ambience asked for
/// and waited on; the session cleared; the title picture asked for and waited on; then the title menu, fading in
/// from black at speed 0. Each wait checks once a frame and moves on in the same frame once it is over; while the
/// sound is busy its tasks run once a frame. The screen stays black (the canvas is begun empty every frame and the
/// warm boot draws nothing). The controller is read again as it ends: the frame's (`frame.rs`). A demo playing is
/// stopped before the session is cleared (the player's options and the game's random seed back), and the next demo
/// of the list is chosen and its start asked for with the title picture (Version 1 the same:
/// reference/v1/native/src/core/main_loop.rs:270-277).
pub(crate) fn warm_boot(w: &mut World, services: &mut Services<'_>) {
    loop {
        match w.warm_boot {
            WarmBoot::Off => {
                input::start_pattern(w, STOP_VIBRATION);
                input::update_vibration(w);
                sound::request(w, services, STOP_SOUNDS);
                w.warm_boot = WarmBoot::StoppingSounds;
            }
            WarmBoot::StoppingSounds => {
                if !sound_idle_or_run(w, services) {
                    return;
                }
                sound::request(w, services, STOP_MUSIC);
                w.warm_boot = WarmBoot::StoppingMusic;
            }
            WarmBoot::StoppingMusic => {
                if !sound_idle_or_run(w, services) {
                    return;
                }
                w.files.reset(services.loads);
                w.warm_boot = WarmBoot::EmptyingQueue;
            }
            WarmBoot::EmptyingQueue => {
                if !files::wait_until_empty(w, services) {
                    return;
                }
                sound::reset(w, services);
                sound::load_ambience(w, services, TITLE_AMBIENCE);
                w.warm_boot = WarmBoot::LoadingAmbience;
            }
            WarmBoot::LoadingAmbience => {
                if !sound_idle_or_run(w, services) {
                    return;
                }
                if demo::playing(w) {
                    demo::stop(w, services);
                }
                clear_session(w);
                demo::next_demo(w, 1);
                demo::load_state(w, services);
                screens::load_title_image(w, services);
                w.warm_boot = WarmBoot::LoadingTitle;
            }
            WarmBoot::LoadingTitle => {
                if !files::wait_until_empty(w, services) {
                    return;
                }
                // The game cleared and the results seen: on to the intro's movie, else the title.
                let next = if std::mem::take(&mut w.results.to_intro) { GameState::MovieIntro } else { GameState::MainMenu };
                set_game_state(w, next);
                crate::start_fade(w, false, 0);
                w.warm_boot = WarmBoot::Off;
                return;
            }
        }
    }
}

/// The warm boot runs (it has begun and not ended).
pub(crate) fn warm_booting(w: &World) -> bool {
    w.warm_boot != WarmBoot::Off
}

/// One frame of a wait for the sound: idle, true; else its tasks run once and false.
fn sound_idle_or_run(w: &mut World, services: &mut Services<'_>) -> bool {
    if sound::idle(w) {
        return true;
    }
    sound::run_tasks(w, services);
    false
}

/// The session cleared, as at every warm boot: the play state back to gameplay, its steps, data and the times from 0,
/// no area change under way and none of the session's switches on (the original clears the session whole: Version 1's
/// reference/v1/native/src/core/main_loop.rs:295-298; a demo ended in the middle of a menu or an event leaves the
/// title a clean session). The game state, its steps and the reset hold are not the session's.
///
/// With it the parts of the session that nothing sets again on every way back into a game (New Game, Continue, a save
/// loaded, the title's demo), each as the original's cleared session has it, which is as the game starts: the
/// cutscene's borders gone (a reset in the middle of a scene left them, the camera's tilt and its narrowed view in
/// play; their shade is taken away by the first frame of play, as Version 1's: reference/v1/native/src/gfx/
/// display.rs:598-603), no item used at its place, the inventory on its first slot, the camera starting from heading 0,
/// Harry upright (a scene's track tilts him; his heading is the save's), the flashlight's fade from 0 and whole-height
/// letters. (What a way into a game does set again, it sets: `map::enter`.)
fn clear_session(w: &mut World) {
    w.play.process_flags = 0;
    w.play.session_flags = 0;
    // No loading screen kept from the game played (Harry running after a Continue, a loaded save or a door): a New
    // Game after it asks for none, as the first New Game.
    w.play.loading_screen = 0;
    // A pause menu's trip to the Options cut short by the reset leaves nothing behind.
    w.options_screen.pause = Default::default();
    w.events.borders.step = BORDERS_GONE;
    w.events.used_item = 0;
    w.items.selected = 0;
    w.camera.orbit_heading = 0;
    w.harry.rotation = [0; 3];
    w.environment.flashlight_fade = 0;
    w.text.half_height = false;
    let s = &mut w.states;
    s.play_state = PlayState::Gameplay;
    s.play_steps = [0; 3];
    s.play_step_data = [0; 2];
    s.state_time = 0;
    s.step_time = 0;
    s.play_state_time = 0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Pad;

    fn world(state: GameState) -> World {
        let mut w = World::default();
        w.states.game_state = state;
        w
    }

    #[test]
    fn a_new_game_state() {
        let mut w = world(GameState::KonamiLogo);
        w.states.steps = [3, 2, 1];
        w.states.state_time = 50;
        w.states.step_time = 20;
        w.states.play_state = PlayState::Paused;
        w.states.play_steps = [1, 2, 3];
        w.states.play_step_data = [4, 5];
        w.states.play_state_time = 9;
        set_game_state(&mut w, GameState::KcetLogo);
        let s = &w.states;
        assert_eq!((s.game_state, s.previous), (GameState::KcetLogo, GameState::KonamiLogo));
        assert_eq!((s.steps, s.state_time, s.step_time), ([0; 3], 0, 0));
        assert_eq!((s.play_state, s.play_steps, s.play_step_data, s.play_state_time), (PlayState::Gameplay, [0; 3], [0; 2], 0));
    }

    #[test]
    fn steps() {
        let mut w = world(GameState::MainMenu);
        w.states.steps = [1, 5, 6];
        w.states.step_time = 7;
        next_game_step(&mut w);
        assert_eq!((w.states.steps, w.states.step_time), ([2, 0, 0], 0));

        w.states.play_steps = [3, 4, 5];
        w.states.play_step_data = [6, 7];
        w.states.play_state_time = 8;
        next_play_step(&mut w);
        assert_eq!((w.states.play_steps, w.states.play_step_data), ([4, 0, 0], [0, 0]));
        w.states.play_steps = [3, 4, 5];
        w.states.play_step_data = [6, 7];
        next_play_step_at(&mut w, 1);
        assert_eq!((w.states.play_steps, w.states.play_step_data), ([3, 5, 0], [6, 0]));
        next_play_step_at(&mut w, 2);
        assert_eq!(w.states.play_steps, [3, 5, 1]);
        set_play_step_at(&mut w, 1, 9);
        assert_eq!((w.states.play_steps, w.states.play_step_data), ([3, 9, 0], [6, 0]));
        set_play_step_at(&mut w, 2, 4);
        assert_eq!(w.states.play_steps, [3, 9, 4]);
        set_play_step(&mut w, 7);
        assert_eq!((w.states.play_steps, w.states.play_step_data), ([7, 0, 0], [0, 0]));
        w.states.play_step_data = [1, 1];
        end_play_steps(&mut w);
        assert_eq!((w.states.play_steps, w.states.play_step_data), ([-1, 0, 0], [0, 0]));
        set_play_state(&mut w, PlayState::OptionsMenu);
        assert_eq!((w.states.play_state, w.states.play_state_time), (PlayState::OptionsMenu, 0));
        // The play state's time is untouched by its steps.
        assert_eq!(w.states.step_time, 0);
    }

    fn pad(held: Buttons, pressed: Buttons) -> Pad {
        Pad { held, pressed, ..Pad::default() }
    }

    #[test]
    fn the_reset_buttons() {
        let mut w = world(GameState::Options);
        assert!(!warm_reset_wanted(&w), "no controller");
        w.input.pads = vec![pad(ALL, Buttons::L1)];
        assert!(warm_reset_wanted(&w));
        w.input.pads = vec![pad(ALL, Buttons::NONE)];
        assert!(!warm_reset_wanted(&w), "held, none pressed");
        w.input.pads = vec![pad(ALL | Buttons::SOUTH, Buttons::START)];
        assert!(!warm_reset_wanted(&w), "another button held");
        w.input.pads = vec![pad(ALT, Buttons::START)];
        assert!(warm_reset_wanted(&w));
        w.input.pads = vec![pad(ALT, Buttons::NORTH)];
        assert!(!warm_reset_wanted(&w), "start not pressed");
        // Never before the intro's second cut, nor in the title menu.
        w.input.pads = vec![pad(ALL, Buttons::L1)];
        for state in [GameState::Init, GameState::KonamiLogo, GameState::KcetLogo, GameState::AutoLoadSavegame, GameState::MainMenu] {
            w.states.game_state = state;
            assert!(!warm_reset_wanted(&w), "{state:?}");
        }
        for state in [GameState::MovieIntroAlternate, GameState::MovieIntro, GameState::Options] {
            w.states.game_state = state;
            assert!(warm_reset_wanted(&w), "{state:?}");
        }
        // Nor while a save loads or writes.
        w.states.game_state = GameState::LoadSavegameScreen;
        w.states.steps[0] = 4;
        assert!(!warm_reset_wanted(&w));
        w.states.steps[0] = 3;
        assert!(warm_reset_wanted(&w));
        w.states.game_state = GameState::SaveScreen;
        for (step, wanted) in [(1, true), (2, false), (3, false), (4, true)] {
            w.states.steps[0] = step;
            assert_eq!(warm_reset_wanted(&w), wanted, "save screen step {step}");
        }
    }

    /// Select and Start held over 2 seconds (120 frames counted) reset; the hold is cleared on any frame they are not
    /// both held, and kept as it is where a reset is barred or in the title menu.
    #[test]
    fn the_two_second_hold() {
        let mut w = world(GameState::Options);
        w.input.pads = vec![pad(HOLD, Buttons::NONE)];
        w.states.reset_hold = 120;
        assert!(!warm_reset_step(&mut w), "2 s is not over 2 s");
        w.states.reset_hold = 121;
        assert!(warm_reset_step(&mut w));
        // Other buttons held with them do not clear it.
        w.input.pads = vec![pad(HOLD | Buttons::SOUTH, Buttons::NONE)];
        assert!(warm_reset_step(&mut w));
        // Only Start held: cleared.
        w.input.pads = vec![pad(Buttons::START, Buttons::NONE)];
        assert!(!warm_reset_step(&mut w));
        assert_eq!(w.states.reset_hold, 0);
        // No controller: cleared.
        w.states.reset_hold = 500;
        w.input.pads.clear();
        assert!(!warm_reset_step(&mut w));
        assert_eq!(w.states.reset_hold, 0);
        // Barred, or in the title menu: kept, no reset.
        for state in [GameState::KonamiLogo, GameState::MainMenu] {
            w.states.game_state = state;
            w.states.reset_hold = 500;
            assert!(!warm_reset_step(&mut w), "{state:?}");
            assert_eq!(w.states.reset_hold, 500, "{state:?}");
        }
        // The reset's buttons as `warm_reset_wanted` has them.
        w.states.game_state = GameState::Options;
        w.states.reset_hold = 0;
        w.input.pads = vec![pad(ALL, Buttons::R2)];
        assert!(warm_reset_step(&mut w));
    }

    /// The warm boot, a step a frame as the game runs it, to the title. Its waits are checked once a frame, and each
    /// passes in the frame that checks it once what it waits for is in: the sound stops and the first ambience (the
    /// sound idle), the queue's reset (nothing loading), the title picture's load (a background load, let finish
    /// between frames, as it comes in between the game's frames). The reset's frame asks the voice line stopped and
    /// waits: the stop is a sound task, run once a frame until the sound is idle; then the music's stop the same way,
    /// the queue, the title picture (the frame that finds it in finishes it and sets the title). Then the title menu,
    /// fading in, the session cleared before the title picture was asked for.
    #[test]
    fn the_warm_boot_to_the_title() {
        let mut w = world(GameState::Options);
        w.states.steps = [2, 1, 0];
        w.states.play_state = PlayState::Paused;
        w.states.play_steps = [1, 2, 3];
        w.states.play_state_time = 40;
        w.states.reset_hold = 7;
        let mut pace = engine::pace::Pace::new();
        let mut loads = engine::loads::Loads::new(std::path::Path::new("/nonexistent"));
        let mut canvas = engine::draw2d::Canvas::new(crate::FIRST_SCREEN);
        let mut textures = engine::draw2d::Textures::new();
        let mut settings = engine::settings::Settings::open(std::path::Path::new("/nonexistent/settings.txt"));
        let mut saves = engine::save_files::Saves::none();
        let mut scene = engine::scene::Frame::default();
        let mut services = Services {
            pace: &mut pace,
            loads: &mut loads,
            canvas: &mut canvas,
            textures: &mut textures,
            scene: &mut scene,
            mixer: None,
            settings: &mut settings,
            saves: &mut saves,
        };
        assert!(!warm_booting(&w));
        // The reset's frame (the main pass's warm reset check): the voice line's stop asked, waited on (the sound busy
        // with its task), the state not yet the title.
        warm_boot(&mut w, &mut services);
        assert_eq!(w.warm_boot, WarmBoot::StoppingSounds, "the reset's frame ends waiting for the sound to stop");
        assert!(!crate::sound::idle(&w));
        assert_eq!(w.states.game_state, GameState::Options);
        // The game's next frames, the loads let finish between them (a deadline of its own: 2 s).
        const FRAMES: u32 = 60;
        let mut frames = 1;
        while warm_booting(&w) {
            assert!(frames < FRAMES, "the warm boot still runs after {frames} frames ({:?})", w.warm_boot);
            services.loads.settle();
            crate::frame::step(&mut w, &mut services, &[]);
            frames += 1;
        }
        let s = &w.states;
        assert_eq!((s.game_state, s.previous, s.steps), (GameState::MainMenu, GameState::Options, [0; 3]));
        assert_eq!((s.play_state, s.play_steps), (PlayState::Gameplay, [0; 3]));
        assert_eq!(w.files.length(), 0);
        let mut fading_in = World::default();
        crate::fade::start_fade(&mut fading_in, false, 0);
        assert_eq!((w.fade.status, w.fade.speed), (fading_in.fade.status, fading_in.fade.speed), "the title fading in");
        assert_eq!(s.reset_hold, 7 + frames as i32 - 1, "the hold is not the session's: only the frames count it");
    }

    /// The warm boot leaves no cutscene borders behind: their step is the session's, cleared with it (Version 1 clears the
    /// session whole, reference/v1/native/src/core/main_loop.rs:295-298; the borders' step is its field 48,
    /// reference/v1/native/src/state.rs:331). A reset in the middle of a scene with the borders all in ends at the title
    /// with them gone, and the first frame of play after it shows none and takes their shade away (the camera's view its
    /// own again), as Version 1's (reference/v1/native/src/gfx/display.rs:598-603).
    #[test]
    fn the_warm_boot_takes_the_borders_away() {
        use crate::events::screen::{self, Borders};
        let mut w = world(GameState::InGame);
        w.play.session_flags = crate::play::SESSION_CUTSCENE;
        w.events.borders = Borders { step: screen::BORDERS_ALL_IN, shade: 4095 };
        // The rest of the session nothing else puts back on every way into a game: an item used at its place, the
        // inventory's slot, the heading the camera starts from, Harry's tilt in a scene, the flashlight's fade, a
        // message's half-height letters.
        w.events.used_item = 64;
        w.items.selected = 5;
        w.camera.orbit_heading = 1024;
        w.harry.rotation = [100, 200, 300];
        w.environment.flashlight_fade = 4096;
        w.text.half_height = true;
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| {
            warm_boot(&mut w, s);
            let mut frames = 1;
            while warm_booting(&w) {
                assert!(frames < 60, "the warm boot still runs after {frames} frames ({:?})", w.warm_boot);
                s.loads.settle();
                crate::frame::step(&mut w, s, &[]);
                frames += 1;
            }
            assert_eq!(w.states.game_state, GameState::MainMenu);
            let left = (w.events.borders.step, w.events.used_item, w.items.selected, w.camera.orbit_heading, w.harry.rotation);
            let left = (left, w.environment.flashlight_fade, w.text.half_height);
            assert_eq!(left, ((screen::BORDERS_GONE, 0, 0, 0, [0; 3]), 0, false), "cleared with the session");
            // The first frame of play after it (a save loaded at the title, or its demo).
            screen::update_borders(&mut w, s);
            assert_eq!(w.events.borders, Borders { step: screen::BORDERS_NONE, shade: 0 }, "no borders in play");
        });
    }

    /// The loading screen a played game left (Harry running, after Continue, a loaded save or a door) goes with the
    /// session at the warm boot, so a New Game after it shows none, as a first New Game (Version 1 clears it with the
    /// whole session, reference/v1/native/src/core/main_loop.rs:295-298, and sets Harry running only for a load or a
    /// continue; F137).
    #[test]
    fn the_warm_boot_clears_the_loading_screen() {
        let mut w = world(GameState::InGame);
        w.play.loading_screen = 1;
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| {
            warm_boot(&mut w, s);
            let mut frames = 1;
            while warm_booting(&w) {
                assert!(frames < 60, "the warm boot still runs after {frames} frames ({:?})", w.warm_boot);
                s.loads.settle();
                crate::frame::step(&mut w, s, &[]);
                frames += 1;
            }
            assert_eq!(w.states.game_state, GameState::MainMenu);
            assert_eq!(w.play.loading_screen, 0, "cleared with the session");
            crate::map::start_new_game(&mut w, s, 1);
            assert_eq!(w.play.loading_screen, 0, "a New Game asks for none");
        });
    }
}
