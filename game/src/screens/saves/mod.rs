// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The save and load screens and the autoload (the facts of Version 1's
//! screens/save_screen.rs and Version 2's; the owner's one-list design, approved 2026-10-17, Version 1's
//! screens/save_screen_app.rs): one list on the notebook picture, "New save" first when saving, then the saves
//! newest first, each with its place and the date it was saved; the chosen save's count, play time and date at the
//! foot, and the Hyper Blaster's power-up when it has one; the game's overwrite question, messages, flash, fades and
//! sounds. No memory card: no card slots, no card states, no format, no file blocks.
//!
//! The game's steps are kept, numbered as the original numbers them so the warm reset's bars still hold (states.rs:
//! no reset on the load screen's step 4 or the save screen's steps 2 and 3):
//! - the save and load screens: 0 start, 1 choose, 2 (the card's format: none), 3 save, 4 load, 5 continue;
//! - the autoload: 0 start, 1 the save chosen, 2 load, 3 continue.
//!
//! Choose's own steps: 0 the list, 1 the overwrite question, 2 leaving once faded out (the save screen back to the
//! game, the load screen to the title). Enter on a row goes to the step its screen asks (choose + 2 saves, + 3 loads).
//!
//! A save is written by the saves service off the game's thread; the app's step boundary settles it, so the screen
//! sees it written (or not) at the next step's start, the same step every run. A load reads the save the service
//! already holds: it is done at once. The card's time (its reads and writes, the settings' own file) is gone; the
//! messages keep their frames.
//!
//! Fixed numbers here, who decided them: the steps and the modes' offsets (2 saving, 3 loading), the message's 30
//! frames and the loaded message's 300, the flash's 40 frames, the start's 8 frames after the title, the sounds
//! (1305 move, 1306 cancel, 1307 confirm) and the music's fast fade (task 23): the game's. The rows shown (6) and
//! the list's places: the owner's design. No count of saves.

mod draw;
#[cfg(test)]
mod tests;

use engine::Services;
use engine::controller::Buttons;
use engine::named::Value;

use crate::fade;
use crate::saves::screen::{Outcome, Task};
use crate::saves::{self, Loaded, NEXT_FEAR_PLACE};
use crate::{GameState, World, sound, states};

/// The screens' steps.
const START: i32 = 0;
const CHOOSE: i32 = 1;
const SAVE: i32 = 3;
const LOAD: i32 = 4;
const CONTINUE: i32 = 5;
/// The autoload's steps.
const AUTO_CHOOSE: i32 = 1;
const AUTO_LOAD: i32 = 2;
const AUTO_CONTINUE: i32 = 3;
/// Choose's steps: the list, the question, leaving.
const LIST: i32 = 0;
const QUESTION: i32 = 1;
const LEAVING: i32 = 2;
/// The modes: what enter adds to choose's step.
const SAVING: i32 = 2;
const LOADING: i32 = 3;

/// The frames a message stays, and the loaded message's.
const MESSAGE_FRAMES: i32 = 30;
const LOADED_FRAMES: i32 = 300;
/// The frames the start waits when the screen comes from the title.
const START_WAIT: i32 = 8;
/// The flash over the row just saved, in frames.
pub(super) const FLASH_FRAMES: u8 = 40;

/// Sounds, and the sound task that fades the music out fast.
const SOUND_MOVE: i32 = 1305;
const SOUND_CANCEL: i32 = 1306;
const SOUND_CONFIRM: i32 = 1307;
const FADE_MUSIC_FAST: i32 = 23;

/// The actions: enter, cancel.
const ENTER: usize = 0;
const CANCEL: usize = 1;

/// The save screen's mode: saving on the save screen, loading on the load screen and the autoload.
fn mode(w: &World) -> i32 {
    if w.states.game_state == GameState::SaveScreen { SAVING } else { LOADING }
}

fn saving(w: &World) -> bool {
    mode(w) == SAVING
}

/// The player's controller: pressed, repeated.
fn pad(w: &World) -> (Buttons, Buttons) {
    w.input.pads.first().map_or((Buttons::NONE, Buttons::NONE), |p| (p.pressed, p.repeated))
}

/// The game state's step counter `level` (0 or 1) to `step`, those under it from 0 and, at 0, the step's time
/// (Version 1 the same: reference/v1/native/src/screens/save_screen.rs:323-332).
fn set_step(w: &mut World, level: usize, step: i32) {
    let s = &mut w.states;
    if level == 0 {
        s.steps[0] = step;
        s.step_time = 0;
        s.steps[1] = 0;
    } else {
        s.steps[1] = step;
    }
    s.steps[2] = 0;
}

/// The next of choose's (or a step's) own steps.
fn next_sub_step(w: &mut World) {
    w.states.steps[1] = w.states.steps[1].wrapping_add(1);
    w.states.steps[2] = 0;
}

// ---- The rows ----

/// A row of the list: "New save", or a save by its place in the save list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    NewSave,
    Save(usize),
}

/// The list as it shows now: "New save" first when saving, then the saves newest first.
pub(super) fn rows(w: &World, s: &Services<'_>) -> Vec<Row> {
    let list = s.saves.list();
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by(|&a, &b| list[b].number.cmp(&list[a].number));
    let new = saving(w).then_some(Row::NewSave);
    new.into_iter().chain(order.into_iter().map(Row::Save)).collect()
}

/// The chosen row's place in `rows` (the newest save's when the choice is not among them).
pub(super) fn chosen_row(w: &World, rows: &[Row]) -> usize {
    let want = if w.save_list.screen.new_save { Row::NewSave } else { Row::Save(w.save_list.chosen) };
    rows.iter().position(|&r| r == want).unwrap_or_else(|| rows.iter().position(|r| *r != Row::NewSave).unwrap_or(0))
}

/// Row `row` chosen.
fn choose_row(w: &mut World, row: Row) {
    match row {
        Row::NewSave => w.save_list.screen.new_save = true,
        Row::Save(i) => {
            w.save_list.screen.new_save = false;
            w.save_list.chosen = i;
        }
    }
}

// ---- The game states ----

/// The save screen's and the load screen's game state, a frame a call: its step (the start, then this frame's step),
/// then the screen drawn; on the save screen the music under a menu.
pub(crate) fn update(w: &mut World, s: &mut Services<'_>) {
    w.save_list.screen.details = true;
    if w.states.steps[0] == START {
        start(w, s);
    }
    // The start always moves on: this frame's step is the one after it.
    match w.states.steps[0] {
        CHOOSE => choose(w, s),
        SAVE => save_game(w, s),
        LOAD => load_game(w, s),
        CONTINUE => continue_game(w, s),
        // Step 2, the card's format, has no way in.
        _ => {}
    }
    // The 8-pixel font, for the Hyper Blaster's power-up under a chosen save.
    crate::screens::options::keep_small_font(w, s);
    draw::draw(w, s);
    if w.states.game_state == GameState::SaveScreen {
        sound::requests::update_under_menu(w, s);
    }
}

/// The autoload's game state, a frame a call: its step (the start, then this frame's step). Nothing of the screen is
/// shown (the owner's design: the picture stays black). On a first start from the boot (AUTO LOAD on: the title, which
/// says the game is being prepared, is passed by) the save is chosen once the window's programs are made, the title's
/// preparing words shown until then: chosen at once, play's first scene was held behind this black picture for as long
/// as the programs took (minutes), with nothing said.
pub(crate) fn autoload(w: &mut World, s: &mut Services<'_>) {
    w.save_list.screen.details = true;
    if w.states.steps[0] == START {
        start(w, s);
    }
    if w.states.steps[0] == AUTO_CHOOSE && super::title::preparing_alone(w, s) {
        return;
    }
    match w.states.steps[0] {
        AUTO_CHOOSE => choose_newest(w, s),
        AUTO_LOAD => load_game(w, s),
        AUTO_CONTINUE => continue_game(w, s),
        _ => {}
    }
    fade::clear_screen(w, s.canvas);
    draw::message_time(w);
}

/// The start: after the title, 8 frames waited inside the tick; the least frames a step 1, a fade in from black, no
/// load failed, no message, the screen afresh (its choice kept from here on); the next step.
fn start(w: &mut World, s: &mut Services<'_>) {
    if w.states.previous == GameState::MainMenu {
        w.clock.wait_frames = START_WAIT;
    }
    w.clock.min_frames = 1;
    fade::start_fade_in(w);
    fade::clear_screen(w, s.canvas);
    let screen = &mut w.save_list.screen;
    screen.load_failed = false;
    screen.message_time = 0;
    screen.in_save_screen = w.states.game_state == GameState::SaveScreen;
    reset_screen(w, s);
    states::next_game_step(w);
}

/// The screen afresh: no message, question or flash; the first row chosen ("New save" when saving, else the newest
/// save; the autoload keeps the list's choice), kept through the list's changes while the screen runs.
fn reset_screen(w: &mut World, s: &mut Services<'_>) {
    saves::update_list(w, s.saves);
    w.save_list.keep_choice = true;
    if w.states.game_state != GameState::AutoLoadSavegame {
        if let Some(newest) = saves::newest(s.saves) {
            w.save_list.chosen = newest;
        }
    }
    let new_save = saving(w);
    let screen = &mut w.save_list.screen;
    screen.new_save = new_save;
    screen.task = Task::None;
    screen.flash = 0;
    screen.saved = false;
    screen.failed = false;
    screen.overwrite = false;
    screen.yes = false;
    screen.writing = None;
    screen.last_step = CHOOSE;
    screen.top = 0;
}

/// Choose: the list, then the question, then leaving.
fn choose(w: &mut World, s: &mut Services<'_>) {
    match w.states.steps[1] {
        LIST => choose_in_list(w, s),
        QUESTION => question(w, s),
        LEAVING => leave(w, s),
        _ => {}
    }
}

/// The list (the owner's one list): Up and Down move along it (no wrap; held, they repeat) with the move sound;
/// Enter on "New save" saves at once, on a save asks the overwrite question (No first) on the save screen and loads
/// it on the load screen, with the confirm sound; Cancel leaves with a fade and the cancel sound, on a frame Enter is
/// not pressed (the original acted on both pressed together: the save or the question, and the leaving's fade; fixed
/// as the Options rule it). A button pressed takes the notice down.
fn choose_in_list(w: &mut World, s: &mut Services<'_>) {
    if !saves::update_list(w, s.saves) {
        return;
    }
    let (pressed, repeated) = pad(w);
    if !pressed.is_empty() {
        w.save_list.screen.failed = false;
    }
    let rows = rows(w, s);
    if !rows.is_empty() {
        let mut row = chosen_row(w, &rows);
        if repeated.any(Buttons::MOVE_UP) && row > 0 {
            row -= 1;
            sound::request(w, s, SOUND_MOVE);
        }
        if repeated.any(Buttons::MOVE_DOWN) && row + 1 < rows.len() {
            row += 1;
            sound::request(w, s, SOUND_MOVE);
        }
        choose_row(w, rows[row]);
        w.save_list.screen.overwrite = false;
        if pressed.any(w.options.controls[ENTER]) {
            if saving(w) && rows[row] != Row::NewSave {
                w.save_list.screen.overwrite = true;
                w.save_list.screen.yes = false;
                next_sub_step(w);
            } else {
                let step = w.states.steps[0] + mode(w);
                set_step(w, 0, step);
            }
            sound::request(w, s, SOUND_CONFIRM);
        }
    }
    if pressed.any(w.options.controls[CANCEL]) && !pressed.any(w.options.controls[ENTER]) {
        fade::continue_fade_out(w);
        set_step(w, 1, LEAVING);
        sound::request(w, s, SOUND_CANCEL);
        if w.states.previous == GameState::InventoryScreen {
            sound::request(w, s, FADE_MUSIC_FAST);
            crate::screens::load_title_image(w, s);
        }
    }
}

/// The overwrite question: Left yes, Right no, each with the move sound; Enter on no back to the list, on yes the
/// save over it, with the confirm sound; Cancel back to the list with the cancel sound, on a frame Enter is not pressed.
fn question(w: &mut World, s: &mut Services<'_>) {
    if !saves::update_list(w, s.saves) {
        return;
    }
    w.save_list.screen.message_time = 0;
    let (pressed, _) = pad(w);
    if pressed.any(Buttons::MOVE_LEFT) {
        w.save_list.screen.yes = true;
        sound::request(w, s, SOUND_MOVE);
    }
    if pressed.any(Buttons::MOVE_RIGHT) {
        w.save_list.screen.yes = false;
        sound::request(w, s, SOUND_MOVE);
    }
    if pressed.any(w.options.controls[ENTER]) {
        if w.save_list.screen.yes {
            set_step(w, 0, SAVE);
        } else {
            set_step(w, 0, CHOOSE);
        }
        sound::request(w, s, SOUND_CONFIRM);
    }
    if pressed.any(w.options.controls[CANCEL]) && !pressed.any(w.options.controls[ENTER]) {
        set_step(w, 1, LIST);
        sound::request(w, s, SOUND_CANCEL);
    }
    w.save_list.screen.details = false;
}

/// Leaving once faded out: the screen black, the file queue waited on until empty; then back to the screen it came
/// from when that was the inventory, the save screen back to the game, the load screen to the title. The choice is no
/// longer kept.
fn leave(w: &mut World, s: &mut Services<'_>) {
    if !fade::faded_out(w) {
        return;
    }
    fade::clear_screen(w, s.canvas);
    if !crate::frame::wait_for_loads(w, s) {
        return;
    }
    w.save_list.keep_choice = false;
    let previous = w.states.previous;
    if previous == GameState::InventoryScreen {
        states::set_game_state(w, previous);
    } else if saving(w) {
        states::set_game_state(w, GameState::InGame);
    } else {
        states::set_game_state(w, GameState::MainMenu);
    }
}

/// The save: the saves made counted (not in Next Fear), the save played written under the next number, over the chosen
/// save when one is chosen (that save gone, this one the newest: first in the list, and the one CONTINUE and the
/// autoload load when the app starts again; Version 1 the same: reference/v1/native/src/save/process.rs:349-351 numbers
/// every save written as the newest, and its list is in that order, save/list.rs `app_rows`); at the next step's
/// start, written: the autosave a copy of it, back to the list on its row; not written: the failure shown, back to the
/// list.
fn save_game(w: &mut World, s: &mut Services<'_>) {
    match w.states.steps[1] {
        0 => {
            w.save_list.screen.task = Task::Saving;
            if w.save.location != NEXT_FEAR_PLACE {
                w.save.stats.saves_made = w.save.stats.saves_made.wrapping_add(1);
            }
            let over = (!w.save_list.screen.new_save).then(|| saves::chosen(w, s.saves).map(|f| f.number)).flatten();
            let number = saves::next_number(s.saves);
            w.save_list.screen.writing = saves::write(w, s.saves, number, over).map(|bytes| (number, bytes));
            w.save_list.screen.outcome = Outcome::Working;
            w.save_list.screen.message_time = MESSAGE_FRAMES;
            next_sub_step(w);
        }
        1 => {
            let written = w.save_list.screen.writing.take().filter(|(number, bytes)| saves::written(s.saves, *number, bytes));
            match written {
                Some((number, _)) => {
                    w.save_list.screen.outcome = Outcome::Done;
                    w.save_list.autosave = w.save.clone();
                    if let Some(i) = s.saves.list().iter().position(|f| f.number == number) {
                        choose_row(w, Row::Save(i));
                    }
                }
                None => {
                    w.save_list.screen.outcome = Outcome::Failed;
                    w.save_list.screen.failed = true;
                }
            }
            set_step(w, 0, CHOOSE);
        }
        _ => {}
    }
}

/// The load of the chosen save, read at once: done, the message stays 5 s and the next step continues; not done, the
/// load marked failed and back to the step that chooses.
fn load_game(w: &mut World, s: &mut Services<'_>) {
    w.save_list.screen.task = Task::Loading;
    w.save_list.screen.message_time = MESSAGE_FRAMES;
    match saves::load_chosen(w, s.saves) {
        Loaded::Done => {
            w.save_list.screen.outcome = Outcome::Done;
            w.save_list.screen.message_time = LOADED_FRAMES;
            states::next_game_step(w);
        }
        failed => {
            w.save_list.screen.outcome = if failed == Loaded::Damaged { Outcome::Damaged } else { Outcome::NothingSaved };
            w.save_list.screen.load_failed = true;
            set_step(w, 0, CHOOSE);
        }
    }
}

/// The game loaded continued: the autosave a copy of it, the world set up, the area change a load of a save, its map
/// read, a fade out; faded out, once the file queue is empty, the settings applied and on to the loading screen.
fn continue_game(w: &mut World, s: &mut Services<'_>) {
    match w.states.steps[1] {
        0 => {
            w.save_list.autosave = w.save.clone();
            w.save_list.keep_choice = false;
            crate::map::init_world(w, s);
            w.play.process_flags = crate::play::LOAD_SAVE;
            let map = w.save.map;
            crate::map::load_map(w, s, map);
            fade::start_fade_out(w);
            next_sub_step(w);
        }
        1 => {
            if fade::faded_out(w) && crate::frame::wait_for_loads(w, s) {
                crate::settings::apply(w, s);
                states::set_game_state(w, GameState::LoadScreen);
            }
        }
        _ => {}
    }
}

/// The autoload's choice, once the list is read: the chosen save (the newest, or a check run's start) to be loaded;
/// with no save or after a failed load, the load screen instead (from the boot it fades out to the title, its picture
/// asked for).
fn choose_newest(w: &mut World, s: &mut Services<'_>) {
    if !saves::update_list(w, s.saves) {
        return;
    }
    if saves::listed(s.saves) == 0 || w.save_list.screen.load_failed {
        w.states.game_state = GameState::LoadSavegameScreen;
        if w.states.previous == GameState::KcetLogo {
            w.states.steps[0] = CHOOSE;
            w.states.steps[1] = LEAVING;
            fade::continue_fade_out(w);
            crate::screens::load_title_image(w, s);
        }
        return;
    }
    let step = w.states.steps[0] + 1;
    set_step(w, 0, step);
}

/// The screens' values on the named line, on the save screen, the load screen and the autoload: the step, choose's own
/// step, the chosen row (`new_save` or the save's number), the question's answer and the message's work and outcome.
pub fn named(w: &World, put: &mut dyn FnMut(&str, Value)) {
    let state = w.states.game_state;
    if !matches!(state, GameState::SaveScreen | GameState::LoadSavegameScreen | GameState::AutoLoadSavegame) {
        return;
    }
    let screen = &w.save_list.screen;
    put("save_screen.step", Value::Int(w.states.steps[0] as i64));
    put("save_screen.sub_step", Value::Int(w.states.steps[1] as i64));
    let chosen = if screen.new_save { Value::Text("new_save".into()) } else { Value::Int(w.save_list.chosen as i64) };
    put("save_screen.chosen", chosen);
    put("save_screen.yes", Value::Int(screen.yes as i64));
    put("save_screen.message", Value::Text(format!("{:?}_{:?}", screen.task, screen.outcome).to_lowercase()));
    put("save_screen.message_time", Value::Int(screen.message_time as i64));
}
