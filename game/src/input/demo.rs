// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The attract mode's demos: a demo is its start (the options, a save, a random seed, its length in steps) and its
//! play, one recorded frame a step (`records::demos`). While one plays, the controller the game reads is the recorded
//! frame's, the random seed is set from it each step, the step lasts the frames it was recorded with, and any button
//! on the player's controller ends it (a warm boot back to the title).
//!
//! Version 1 the same, function for function: reference/v1/native/src/input/demo.rs (the list :109-133, the files
//! :135-154, the save, options and seed :168-243, the step's frame :245-372, the controller :374-399, the step's
//! length and seed :401-428, the chunk test :430-439). Left out, as the console's: the test that the play file fits
//! in memory under the demo's start (:156-166; docs/notes/attract-demos.md), and the debug text for a frame recorded
//! in another game state, which the game never shows.

use engine::Services;
use engine::controller::{Buttons, PadFrame, Stick};

use super::pad::GAME_BUTTONS;
use crate::files::Asked;
use crate::play::SESSION_DEMO;
use crate::records::demos::{DemoFrame, DemoPlay, DemoStart};
use crate::{GameState, Options, PlayState, World, sound};

/// The idle count that ends a demo (the warm reset's check: over 30 seconds), and the count an ended demo is given.
pub(crate) const IDLE_LIMIT: i32 = 30 * 60;
const IDLE_FULL: i32 = 999 * 60;

/// How far the frame seed moves on at the end of a step of play.
const SEED_STEP: u32 = 0x3C6E_F35F;

/// The voice lines' volume outside a demo (full), and the stick's travel a side.
const FULL_VOLUME: u8 = 128;
const STICK_TRAVEL: f32 = 128.0;

/// A step's frames with no recorded frame.
const ONE_FRAME: i32 = 1;

/// The fade's statuses with their colour bit and their low bit aside: fading out and faded out, black and white.
const FADING_OUT: [i32; 4] = [2, 4, 10, 12];

/// The demo playing, from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct Demo {
    /// The demo of the game's list whose turn it is, and its two files by number (its start, its play; none before
    /// the first is chosen).
    pub number: i32,
    pub files: Option<[i32; 2]>,
    /// Its start and its play: asked from the file queue, then taken once in.
    start_asked: Option<Asked>,
    play_asked: Option<Asked>,
    pub start: Option<DemoStart>,
    pub play: Option<DemoPlay>,
    /// The recorded frame of the step to come (none: no frame this step), and the demo's steps so far.
    pub frame: Option<DemoFrame>,
    pub step: i32,
    /// The demo's seed, the game's from before the demo, and the step's, kept across a step of play.
    pub seed: u16,
    pub game_seed: u32,
    pub frame_seed: u32,
    /// The player's options, kept while the demo's are in place.
    pub options_before: Options,
    /// The game asked this step whether its chunks are in.
    pub loading_chunks: bool,
    /// The fade's status as the last step ended.
    pub last_fade: i32,
    /// Frames since the demo last read its controller.
    pub idle_frames: i32,
    /// The start-up's tries at a demo whose records are not there.
    pub tries: i32,
}

/// What the demo does in a game state.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Nothing,
    StepOn,
    Exit,
}

/// A demo plays (the session's switch).
pub(crate) fn playing(w: &World) -> bool {
    w.play.session_flags & SESSION_DEMO != 0
}

/// Moves `by` demos on round the game's list and takes its two files. (A demo whose check says no would be passed
/// over; no demo of the list has a check.)
pub(crate) fn next_demo(w: &mut World, by: i32) {
    let count = w.data.demos.len() as i32;
    w.demo.number = w.demo.number.wrapping_add(by);
    if count == 0 {
        w.demo.files = None;
        return;
    }
    w.demo.number = w.demo.number.rem_euclid(count);
    w.demo.files = w.data.demos.get(w.demo.number as usize).copied();
}

/// The demo's start asked from the file queue.
pub(crate) fn load_state(w: &mut World, s: &mut Services<'_>) {
    if let Some([start, _]) = w.demo.files {
        let name = w.data.record_name(start);
        w.demo.start_asked = Some(w.files.request_record::<DemoStart>(s.loads, &name));
    }
}

/// The demo's files taken again and its play asked from the file queue.
pub(crate) fn load_play(w: &mut World, s: &mut Services<'_>) {
    next_demo(w, 0);
    if let Some([_, play]) = w.demo.files {
        let name = w.data.record_name(play);
        w.demo.play_asked = Some(w.files.request_record::<DemoPlay>(s.loads, &name));
    }
}

/// What the file queue has finished of the demo's two files, taken (a record that is not there: none).
pub(crate) fn take_loaded(w: &mut World, s: &mut Services<'_>) {
    if let Some(asked) = w.demo.start_asked.filter(|a| w.files.is_done(a.number)) {
        w.demo.start_asked = None;
        w.demo.start = s.loads.take::<DemoStart>(asked.load);
    }
    if let Some(asked) = w.demo.play_asked.filter(|a| w.files.is_done(a.number)) {
        w.demo.play_asked = None;
        w.demo.play = s.loads.take::<DemoPlay>(asked.load);
    }
}

/// The game's save becomes the demo's. False when the demo's start is not there.
pub(crate) fn take_save(w: &mut World, s: &mut Services<'_>) -> bool {
    take_loaded(w, s);
    match &w.demo.start {
        Some(start) => {
            w.save = start.save.clone();
            w.chars.on_harry.switched_off_in_item_screen = false;
            true
        }
        None => false,
    }
}

/// The options for the demo: the demo's, with the player's screen position, sound mode, effects volume and brightness,
/// no music, no vibration (the player's kept to put back); the demo's seed taken; the volumes set, the voice lines
/// and the music silent.
fn take_options(w: &mut World, s: &mut Services<'_>) {
    let before = w.options.clone();
    if let Some(start) = &w.demo.start {
        w.demo.seed = start.random_seed;
        w.options = start.options.clone();
    }
    let o = &mut w.options;
    o.screen_x = before.screen_x;
    o.screen_y = before.screen_y;
    o.mono = before.mono;
    o.music_volume = 0;
    o.effects_volume = before.effects_volume;
    o.vibration = 0;
    o.brightness = before.brightness;
    let effects = o.effects_volume;
    w.demo.options_before = before;
    sound::requests::set_volumes_to(w, s, 0, 0, effects);
}

/// The player's options back, and the volumes from them.
fn restore_options(w: &mut World, s: &mut Services<'_>) {
    w.options = w.demo.options_before.clone();
    let (music, effects) = (w.options.music_volume as i16, w.options.effects_volume);
    sound::requests::set_volumes_to(w, s, FULL_VOLUME, music, effects);
}

/// The demo's random seed in place of the game's (kept).
fn take_seed(w: &mut World) {
    w.demo.game_seed = w.random.seed;
    w.random.seed = w.demo.seed as u32;
}

/// The game's random seed back.
fn restore_seed(w: &mut World) {
    w.random.seed = w.demo.game_seed;
}

/// Starts playing the demo: the session's switch, its options and its random seed.
pub(crate) fn start(w: &mut World, s: &mut Services<'_>) {
    w.play.session_flags |= SESSION_DEMO;
    take_options(w, s);
    take_seed(w);
}

/// Stops the demo: the player's options and the game's random seed back.
pub(crate) fn stop(w: &mut World, s: &mut Services<'_>) {
    w.play.session_flags &= !SESSION_DEMO;
    restore_options(w, s);
    restore_seed(w);
}

/// Whether the fade's status `status` is not fading out (its low bit and its colour aside).
fn not_fading_out(status: i32) -> bool {
    !FADING_OUT.contains(&(status & !1))
}

/// What the demo does in the game's state: step on (in a map, its events and menus, the movie at an exit), end (at a
/// game over, or back from the save screen), or nothing.
fn action(w: &World) -> Action {
    match w.states.game_state {
        GameState::InGame => {
            if w.states.play_state == PlayState::GameOver || w.states.previous == GameState::SaveScreen {
                Action::Exit
            } else {
                Action::StepOn
            }
        }
        GameState::MapEvent
        | GameState::ExitMovie
        | GameState::InventoryScreen
        | GameState::PaperMapScreen
        | GameState::Options => Action::StepOn,
        _ => Action::Nothing,
    }
}

/// Ends the demo: its idle count full (the warm reset's check then sends the game back to the title), no frame.
fn exit(w: &mut World) {
    w.demo.idle_frames = IDLE_FULL;
    w.demo.frame = None;
    w.demo.step = 0;
}

/// Keeps the random seed while a demo plays (`restore_frame_seed` puts it back).
pub(crate) fn keep_frame_seed(w: &mut World) {
    if playing(w) {
        w.demo.frame_seed = w.random.seed;
    }
}

/// Puts back the random seed kept, while a demo plays.
pub(crate) fn restore_frame_seed(w: &mut World) {
    if playing(w) {
        w.random.seed = w.demo.frame_seed;
    }
}

/// Moves the random seed kept on, while a demo plays.
pub(crate) fn advance_frame_seed(w: &mut World) {
    if playing(w) {
        w.random.seed = w.demo.frame_seed.wrapping_add(SEED_STEP);
    }
}

/// The demo's step, after the state's function: without a demo, no frame; the demo ends past its last step or in a
/// state it ends in; no frame while the screen fades out (this step or the last) or the game asked for its chunks;
/// else the next recorded frame, dropped when it was recorded in another game state than the game's.
pub(crate) fn update(w: &mut World, s: &mut Services<'_>) {
    take_loaded(w, s);
    let last_fade = w.demo.last_fade;
    let loading = std::mem::take(&mut w.demo.loading_chunks);
    w.demo.last_fade = w.fade.status;
    if !playing(w) {
        w.demo.frame = None;
        w.demo.step = 0;
        return;
    }
    let length = w.demo.start.as_ref().map_or(0, |start| start.length);
    // (A play whose record is not there has no step to give: the demo ends.)
    if w.demo.play.is_none() || length <= w.demo.step as u32 {
        exit(w);
        return;
    }
    if !not_fading_out(last_fade) || !not_fading_out(w.fade.status) || loading {
        w.demo.frame = None;
        return;
    }
    match action(w) {
        Action::StepOn => {
            let state = w.states.game_state as i32;
            let frame = w.demo.play.as_ref().and_then(|p| p.frames.get(w.demo.step as usize)).copied();
            w.demo.frame = frame.filter(|f| f.game_state == state);
            w.demo.step = w.demo.step.wrapping_add(1);
        }
        Action::Exit => exit(w),
        Action::Nothing => w.demo.frame = None,
    }
}

/// While a demo plays, the random seed is the recorded frame's (no frame: the demo's).
pub(crate) fn take_frame_seed(w: &mut World) {
    if !playing(w) {
        return;
    }
    w.random.seed = match &w.demo.frame {
        Some(frame) => frame.random_seed,
        None => w.demo.seed as u32,
    };
}

/// The step's frames while a demo plays: the recorded frame's, else 1.
pub(crate) fn step_frames(w: &World) -> i32 {
    w.demo.frame.as_ref().map_or(ONE_FRAME, |f| f.frames as i32)
}

/// A recorded frame as a controller's frame.
fn pad_frame(frame: &DemoFrame) -> PadFrame {
    if !frame.connected {
        return PadFrame::default();
    }
    let stick = |x: i8, y: i8| Stick { x: x as f32 / STICK_TRAVEL, y: y as f32 / STICK_TRAVEL };
    PadFrame {
        buttons: Buttons(frame.buttons),
        analog: frame.analog,
        left: stick(frame.left_x, frame.left_y),
        right: stick(frame.right_x, frame.right_y),
    }
}

/// The controllers the game reads this step while a demo plays (none: the player's own, `pads`): a button on the
/// player's controller ends the demo; else the first controller is the recorded frame's (no frame: an analog one with
/// nothing pressed and the sticks in the middle), and the idle count starts again.
pub(crate) fn read_controller(w: &mut World, pads: &[PadFrame]) -> Option<Vec<PadFrame>> {
    if !playing(w) {
        return None;
    }
    if pads.first().is_some_and(|p| p.buttons.any(GAME_BUTTONS)) {
        exit(w);
        return None;
    }
    w.demo.idle_frames = 0;
    let first = match &w.demo.frame {
        Some(frame) => pad_frame(frame),
        None => PadFrame { analog: true, ..PadFrame::default() },
    };
    let mut read = pads.to_vec();
    match read.first_mut() {
        Some(pad) => *pad = first,
        None => read.push(first),
    }
    Some(read)
}

/// While a demo plays, whether (`x`, `z`) is near the camera's chunks (the map's test); true without a demo.
pub(crate) fn near_chunk_edge(w: &World, x: i32, z: i32) -> bool {
    !playing(w) || crate::map::near_camera(w, x, z)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::chars::testing::with_services;

    fn frame(buttons: Buttons, frames: u8, seed: u32) -> DemoFrame {
        DemoFrame {
            connected: true,
            buttons: buttons.0,
            analog: true,
            game_state: GameState::InGame as i32,
            frames,
            random_seed: seed,
            ..DemoFrame::default()
        }
    }

    /// A world in play with a demo of three recorded steps started.
    fn world(s: &mut Services<'_>) -> World {
        let mut data = crate::GameData::default();
        data.demos = vec![[10, 20], [11, 21], [12, 22]];
        let mut w = World::new(Arc::new(data));
        w.states.game_state = GameState::InGame;
        w.options.brightness = 5;
        w.options.music_volume = 90;
        w.options.effects_volume = 70;
        w.options.vibration = 128;
        w.random.seed = 0x1111;
        let mut start = DemoStart { length: 3, random_seed: 9, ..DemoStart::default() };
        start.options.brightness = 1;
        start.options.music_volume = 128;
        start.options.controls[0] = Buttons::EAST;
        w.demo.start = Some(start);
        w.demo.play = Some(DemoPlay {
            frames: vec![frame(Buttons::UP, 3, 0xA), frame(Buttons::SOUTH, 4, 0xB), frame(Buttons::NONE, 2, 0xC)],
        });
        start_demo(&mut w, s);
        w
    }

    fn start_demo(w: &mut World, s: &mut Services<'_>) {
        start(w, s);
    }

    /// The list goes round both ways, each demo its two files.
    #[test]
    fn the_list_goes_round() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = world(s);
            next_demo(&mut w, 0);
            assert_eq!((w.demo.number, w.demo.files), (0, Some([10, 20])));
            next_demo(&mut w, 1);
            next_demo(&mut w, 1);
            assert_eq!((w.demo.number, w.demo.files), (2, Some([12, 22])));
            next_demo(&mut w, 1);
            assert_eq!((w.demo.number, w.demo.files), (0, Some([10, 20])));
            next_demo(&mut w, -1);
            assert_eq!(w.demo.number, 2);
        });
    }

    /// Started: the demo's options but the player's brightness and effects volume, no music, no vibration, the demo's
    /// seed; stopped: the player's options and the game's seed back.
    #[test]
    fn the_options_and_the_seed() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = world(s);
            assert!(playing(&w));
            let o = &w.options;
            assert_eq!((o.brightness, o.music_volume, o.effects_volume, o.vibration), (5, 0, 70, 0));
            assert_eq!((o.controls[0], w.random.seed), (Buttons::EAST, 9));
            assert_eq!((w.sound.requests.option_voice, w.sound.requests.option_music, w.sound.requests.option_effects), (0, 0, 70));
            w.random.seed = 0x7777;
            stop(&mut w, s);
            assert!(!playing(&w));
            let o = &w.options;
            assert_eq!((o.brightness, o.music_volume, o.effects_volume, o.vibration), (5, 90, 70, 128));
            assert_eq!((o.controls[0], w.random.seed), (Buttons::NONE, 0x1111));
            assert_eq!((w.sound.requests.option_voice, w.sound.requests.option_music), (128, 90));
        });
    }

    /// Each step in play takes the next recorded frame: the controller the game reads is its, the seed its, the
    /// step's frames its; past the last step the demo's idle count is full.
    #[test]
    fn the_recorded_frames_in_turn() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = world(s);
            // Before the first frame: an analog controller with nothing pressed, the demo's seed, one frame.
            let read = read_controller(&mut w, &[]).unwrap();
            assert_eq!(read, [PadFrame { analog: true, ..PadFrame::default() }]);
            update(&mut w, s);
            take_frame_seed(&mut w);
            assert_eq!((w.demo.step, w.random.seed, step_frames(&w)), (1, 0xA, 3));
            let read = read_controller(&mut w, &[PadFrame::default(), PadFrame { buttons: Buttons::WEST, ..PadFrame::default() }]).unwrap();
            assert_eq!((read[0].buttons, read[1].buttons), (Buttons::UP, Buttons::WEST), "the second controller the player's");
            update(&mut w, s);
            take_frame_seed(&mut w);
            assert_eq!((w.random.seed, step_frames(&w)), (0xB, 4));
            update(&mut w, s);
            update(&mut w, s);
            assert_eq!((w.demo.frame, w.demo.idle_frames > IDLE_LIMIT), (None, true), "ended past its last step");
        });
    }

    /// No frame while the screen fades out (this step or the last), when the game asked for its chunks, or in a game
    /// state the demo does not step in; a frame recorded in another state is dropped, its step counted.
    #[test]
    fn the_steps_with_no_frame() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = world(s);
            w.fade.status = 3;
            update(&mut w, s);
            assert_eq!((w.demo.frame, w.demo.step), (None, 0), "fading out");
            w.fade.status = 7;
            update(&mut w, s);
            assert_eq!((w.demo.frame, w.demo.step), (None, 0), "faded out the step before");
            w.demo.loading_chunks = true;
            update(&mut w, s);
            assert_eq!((w.demo.frame, w.demo.step, w.demo.loading_chunks), (None, 0, false), "the chunks asked for");
            w.states.game_state = GameState::LoadScreen;
            update(&mut w, s);
            take_frame_seed(&mut w);
            assert_eq!((w.demo.frame, w.demo.step, w.random.seed, step_frames(&w)), (None, 0, 9, 1), "the demo's seed with no frame");
            w.states.game_state = GameState::PaperMapScreen;
            update(&mut w, s);
            assert_eq!((w.demo.frame, w.demo.step), (None, 1), "recorded in play, met on the paper map: dropped");
        });
    }

    /// A button on the player's controller ends the demo and is the player's own; a game over ends it too.
    #[test]
    fn a_button_ends_it() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = world(s);
            update(&mut w, s);
            let pressed = [PadFrame { buttons: Buttons::START, ..PadFrame::default() }];
            assert_eq!(read_controller(&mut w, &pressed), None);
            assert!(w.demo.idle_frames > IDLE_LIMIT && w.demo.frame.is_none());
            let mut w = world(s);
            w.states.play_state = PlayState::GameOver;
            update(&mut w, s);
            assert!(w.demo.idle_frames > IDLE_LIMIT);
            // The player's own button outside a demo: nothing of the demo's.
            let mut w = World::default();
            assert_eq!(read_controller(&mut w, &pressed), None);
            assert_eq!(w.demo.idle_frames, 0);
        });
    }

    /// The seed kept, put back and moved on only while a demo plays.
    #[test]
    fn the_frame_seed() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = world(s);
            w.random.seed = 100;
            keep_frame_seed(&mut w);
            w.random.next();
            restore_frame_seed(&mut w);
            assert_eq!(w.random.seed, 100);
            advance_frame_seed(&mut w);
            assert_eq!(w.random.seed, 100 + 0x3C6E_F35F);
            let mut w = World::default();
            w.random.seed = 5;
            keep_frame_seed(&mut w);
            w.random.seed = 6;
            restore_frame_seed(&mut w);
            advance_frame_seed(&mut w);
            assert_eq!(w.random.seed, 6, "untouched without a demo");
        });
    }
}
