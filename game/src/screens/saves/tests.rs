// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

use std::path::Path;

use engine::controller::Buttons;
use engine::save_files::Saves;

use super::*;
use crate::input::Pad;
use crate::play::{ItemSlot, Save};

/// The services with `saves` as the saves service; the step boundary (`settle`) between frames is the caller's.
fn with<R>(saves: &mut Saves, f: impl FnOnce(&mut Services<'_>) -> R) -> R {
    let mut pace = engine::pace::Pace::new();
    let mut loads = engine::loads::Loads::new(Path::new("/nonexistent"));
    let mut canvas = engine::draw2d::Canvas::new(crate::FIRST_SCREEN);
    let mut textures = engine::draw2d::Textures::new();
    let mut settings = engine::settings::Settings::open(Path::new("/nonexistent/settings.txt"));
    let mut scene = engine::scene::Frame::default();
    let mut s = Services {
        pace: &mut pace,
        loads: &mut loads,
        canvas: &mut canvas,
        textures: &mut textures,
        scene: &mut scene,
        mixer: None,
        settings: &mut settings,
        saves,
    };
    f(&mut s)
}

/// A game's save at place `location` on map `map`.
fn save_at(location: i8, map: i32) -> Save {
    let mut save = Save { location, map, health: 80 << 12, items: vec![ItemSlot::default(); 40], ..Save::default() };
    // The café's window already broken: its glass isn't asked (a fresh file loader each frame here).
    save.set_story_flag(47);
    save
}

/// Saves 2 (the café), 8 (the doghouse) and 12 (the bus), in the service's memory, read.
fn three_saves() -> Saves {
    let mut saves = Saves::none();
    for (n, location, map) in [(2, 1, 1), (8, 5, 10), (12, 2, 2)] {
        saves.write(n, save_at(location, map).to_bytes().unwrap());
    }
    saves.settle();
    saves
}

/// A world on game state `state` from `previous`, the controls as the game's defaults (enter cross, cancel
/// triangle), the list seen.
fn world(state: GameState, previous: GameState, saves: &Saves) -> World {
    let mut w = World::default();
    w.options.controls[ENTER] = Buttons::SOUTH;
    w.options.controls[CANCEL] = Buttons::NORTH;
    w.states.game_state = state;
    w.states.previous = previous;
    saves::update_list(&mut w, saves);
    w
}

/// One frame of the state with `pressed` (also repeated) on the player's controller: the step boundary first, the file
/// queue moved on after. The frame's draws of `kind`, counted.
fn frame_drawing(w: &mut World, saves: &mut Saves, pressed: Buttons, kind: engine::draw2d::DrawKind) -> usize {
    saves.settle();
    w.input.pads = vec![Pad { held: pressed, pressed, repeated: pressed, ..Pad::default() }];
    w.states.state_time += 1;
    w.states.step_time += 1;
    let drawn = with(saves, |s| {
        match w.states.game_state {
            GameState::AutoLoadSavegame => autoload(w, s),
            _ => update(w, s),
        }
        // The main pass's rest: the file queue moved on (a missing record is done at once).
        s.loads.settle();
        w.files.update(s.loads, s.textures);
        s.canvas.draws().iter().filter(|d| d.kind == kind).count()
    });
    if w.clock.wait_frames > 0 {
        w.clock.wait_frames = 0;
    }
    drawn
}

fn frame(w: &mut World, saves: &mut Saves, pressed: Buttons) {
    frame_drawing(w, saves, pressed, crate::fade::kinds::TEXT);
}

/// The fade run to its end (a frame of the fade's own update each).
fn fade_out(w: &mut World) {
    w.fade.status = 5;
}

/// The save rows: "New save" first, then the saves newest first; on the load screen the saves alone.
#[test]
fn the_rows() {
    let mut saves = three_saves();
    let w = world(GameState::SaveScreen, GameState::InGame, &saves);
    let saving = with(&mut saves, |s| rows(&w, s));
    assert_eq!(saving, vec![Row::NewSave, Row::Save(2), Row::Save(1), Row::Save(0)]);
    let w = world(GameState::LoadSavegameScreen, GameState::MainMenu, &saves);
    let loading = with(&mut saves, |s| rows(&w, s));
    assert_eq!(loading, vec![Row::Save(2), Row::Save(1), Row::Save(0)]);
}

/// The load screen from the title: it starts on the newest save (with the 8 frames' wait after the title); Down moves
/// to the next older save, never past the last; Enter loads the chosen save (step 4, then 5 in the
/// same frame's next step), the game's save becomes it, then the continue sets the world up and fades out; faded out,
/// the loading screen. The choice is kept through the screen and let go as it continues.
#[test]
fn a_save_loaded_from_the_load_screen() {
    let mut saves = three_saves();
    let mut w = world(GameState::LoadSavegameScreen, GameState::MainMenu, &saves);
    saves.settle();
    w.states.state_time += 1;
    with(&mut saves, |s| update(&mut w, s));
    assert_eq!((w.states.steps[0], w.clock.wait_frames), (CHOOSE, START_WAIT), "started, 8 frames waited after the title");
    assert!(w.save_list.keep_choice);
    assert_eq!(saves::chosen(&w, &saves).map(|f| f.number), Some(12), "the newest first");
    frame(&mut w, &mut saves, Buttons::MOVE_DOWN);
    assert_eq!(saves::chosen(&w, &saves).map(|f| f.number), Some(8));
    frame(&mut w, &mut saves, Buttons::MOVE_DOWN);
    frame(&mut w, &mut saves, Buttons::MOVE_DOWN);
    assert_eq!(saves::chosen(&w, &saves).map(|f| f.number), Some(2), "never past the last row");
    frame(&mut w, &mut saves, Buttons::SOUTH);
    assert_eq!(w.states.steps[0], LOAD, "enter: choose + 3");
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!((w.save.location, w.save.map), (1, 1), "the café's save played");
    assert_eq!((w.states.steps[0], w.save_list.screen.outcome, w.save_list.screen.message_time), (CONTINUE, Outcome::Done, LOADED_FRAMES - 1), "shown once");
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!(w.play.process_flags, crate::play::LOAD_SAVE);
    assert_eq!((w.states.steps[1], w.save_list.autosave.map, w.save_list.keep_choice), (1, 1, false));
    fade_out(&mut w);
    for _ in 0..8 {
        frame(&mut w, &mut saves, Buttons::NONE);
        if w.states.game_state == GameState::LoadScreen {
            break;
        }
    }
    assert_eq!(w.states.game_state, GameState::LoadScreen);
}

/// The save screen: it starts on "New save"; Enter saves at once (step 3), the saves made counted; the write is seen at
/// the next step's start: written under the next number, the autosave a copy of the save, back to the list on the save
/// just made, its row flashing.
#[test]
fn a_new_save() {
    let mut saves = three_saves();
    let mut w = world(GameState::SaveScreen, GameState::InGame, &saves);
    w.save = save_at(1, 1);
    w.save.stats.saves_made = 3;
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!((w.states.steps[0], w.save_list.screen.new_save, w.clock.wait_frames), (CHOOSE, true, 0));
    frame(&mut w, &mut saves, Buttons::SOUTH);
    assert_eq!(w.states.steps[0], SAVE, "enter: choose + 2");
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!((w.states.steps[1], w.save.stats.saves_made), (1, 4));
    assert_eq!((w.save_list.screen.outcome, w.save_list.screen.message_time), (Outcome::Working, MESSAGE_FRAMES - 1));
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!((w.states.steps[0], w.save_list.screen.outcome), (CHOOSE, Outcome::Done));
    let written = saves.list().last().unwrap();
    assert_eq!(written.number, 13);
    assert_eq!(Save::from_bytes(&written.bytes).unwrap(), w.save);
    assert_eq!(w.save_list.autosave, w.save);
    assert_eq!(saves::chosen(&w, &saves).map(|f| f.number), Some(13));
    assert!(!w.save_list.screen.new_save);
    assert!(w.save_list.screen.saved && w.save_list.screen.flash == 1, "the flash on the row just saved");
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!(w.states.steps[0], CHOOSE, "stays on the list");
}

/// Overwriting: on a save Enter asks first (No chosen); Right keeps no, Enter on no goes back to the list; Left yes,
/// Enter saves over it under the next number, the save it replaces gone; Next Fear's saves are not counted.
#[test]
fn a_save_written_over() {
    let mut saves = three_saves();
    let mut w = world(GameState::SaveScreen, GameState::InGame, &saves);
    w.save = save_at(NEXT_FEAR_PLACE, 1);
    frame(&mut w, &mut saves, Buttons::NONE);
    frame(&mut w, &mut saves, Buttons::MOVE_DOWN);
    assert_eq!(saves::chosen(&w, &saves).map(|f| f.number), Some(12));
    frame(&mut w, &mut saves, Buttons::SOUTH);
    assert_eq!((w.states.steps[0], w.states.steps[1], w.save_list.screen.yes), (CHOOSE, QUESTION, false));
    frame(&mut w, &mut saves, Buttons::MOVE_RIGHT);
    frame(&mut w, &mut saves, Buttons::SOUTH);
    assert_eq!((w.states.steps[0], w.states.steps[1]), (CHOOSE, LIST), "no: back to the list");
    frame(&mut w, &mut saves, Buttons::SOUTH);
    frame(&mut w, &mut saves, Buttons::MOVE_LEFT);
    assert!(w.save_list.screen.yes);
    frame(&mut w, &mut saves, Buttons::SOUTH);
    assert_eq!(w.states.steps[0], SAVE);
    frame(&mut w, &mut saves, Buttons::NONE);
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!(w.save_list.screen.outcome, Outcome::Done);
    let numbers: Vec<u32> = saves.list().iter().map(|f| f.number).collect();
    assert_eq!(numbers, [2, 8, 13], "written over, not added: the next number, save 12 gone");
    let over = saves.list().last().unwrap();
    assert_eq!(Save::from_bytes(&over.bytes).unwrap().location, NEXT_FEAR_PLACE);
    assert_eq!(w.save.stats.saves_made, 0, "Next Fear's saves are not counted");
}

/// A save written over an older save is the newest (Version 1's rule: every save written takes the next number, a
/// save written over included): it is the list's first save and the one chosen and flashing, the save it replaced is
/// gone, and when the app starts again (the folder read afresh) it is the save the title's CONTINUE and the autoload
/// load.
#[test]
fn a_save_written_over_is_the_newest() {
    let dir = std::env::temp_dir().join(format!("game-save-over-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut saves = Saves::open(&dir);
    saves.settle();
    for (n, location, map) in [(2, 1, 1), (8, 5, 10), (12, 2, 2)] {
        saves.write(n, save_at(location, map).to_bytes().unwrap());
    }
    saves.settle();
    let mut w = world(GameState::SaveScreen, GameState::InGame, &saves);
    w.save = save_at(7, 1);
    frame(&mut w, &mut saves, Buttons::NONE);
    for _ in 0..3 {
        frame(&mut w, &mut saves, Buttons::MOVE_DOWN);
    }
    assert_eq!(saves::chosen(&w, &saves).map(|f| f.number), Some(2), "the oldest save, the last row");
    frame(&mut w, &mut saves, Buttons::SOUTH);
    frame(&mut w, &mut saves, Buttons::MOVE_LEFT);
    frame(&mut w, &mut saves, Buttons::SOUTH);
    frame(&mut w, &mut saves, Buttons::NONE);
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!(w.save_list.screen.outcome, Outcome::Done);
    let place = |f: &engine::save_files::SaveFile| Save::from_bytes(&f.bytes).unwrap().location;
    let places = |w: &World, saves: &mut Saves| -> Vec<i8> {
        let rows = with(saves, |s| rows(w, s));
        rows.iter().filter_map(|r| if let Row::Save(i) = r { Some(place(&saves.list()[*i])) } else { None }).collect()
    };
    assert_eq!(places(&w, &mut saves), [7, 2, 5], "written over, not added: first in the list, the café's save gone");
    assert_eq!(saves::chosen(&w, &saves).map(place), Some(7), "chosen");
    assert!(w.save_list.screen.saved && w.save_list.screen.flash == 1, "the flash on the row just saved");
    let rows_now = with(&mut saves, |s| rows(&w, s));
    assert_eq!(chosen_row(&w, &rows_now), 1, "the row under New save");
    drop(saves);

    // The app started again: the folder read afresh.
    let mut again = Saves::open(&dir);
    again.settle();
    let mut w = World::default();
    w.states.game_state = GameState::AutoLoadSavegame;
    w.states.previous = GameState::MainMenu;
    saves::update_list(&mut w, &again);
    assert_eq!(places(&w, &mut again), [7, 2, 5], "the same list");
    assert_eq!(saves::chosen(&w, &again).map(place), Some(7), "the first choice");
    frame(&mut w, &mut again, Buttons::NONE);
    frame(&mut w, &mut again, Buttons::NONE);
    assert_eq!((w.save.location, w.states.steps[0]), (7, AUTO_CONTINUE), "CONTINUE and the autoload load it");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A write that is not seen at the next step's start: the failure shown, back to the list, the notice up until a
/// button is pressed; no autosave.
#[test]
fn a_save_not_written() {
    let mut saves = three_saves();
    let mut w = world(GameState::SaveScreen, GameState::InGame, &saves);
    w.save = save_at(1, 1);
    frame(&mut w, &mut saves, Buttons::NONE);
    frame(&mut w, &mut saves, Buttons::SOUTH);
    frame(&mut w, &mut saves, Buttons::NONE);
    // The write lost: the bytes kept to see it are not what the list will have.
    w.save_list.screen.writing.as_mut().unwrap().1.push(0);
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!((w.states.steps[0], w.save_list.screen.outcome, w.save_list.screen.failed), (CHOOSE, Outcome::Failed, true));
    assert!(!saves::has_autosave(&w));
    frame(&mut w, &mut saves, Buttons::NONE);
    assert!(w.save_list.screen.failed && w.save_list.screen.saved);
    frame(&mut w, &mut saves, Buttons::MOVE_UP);
    assert!(!w.save_list.screen.failed, "a button takes the notice down");
}

/// Cancel leaves with a fade; faded out and the queue empty: the save screen back to the game,
/// the load screen to the title.
#[test]
fn cancel_leaves() {
    for (state, previous, to) in [
        (GameState::SaveScreen, GameState::InGame, GameState::InGame),
        (GameState::LoadSavegameScreen, GameState::MainMenu, GameState::MainMenu),
    ] {
        let mut saves = three_saves();
        let mut w = world(state, previous, &saves);
        frame(&mut w, &mut saves, Buttons::NONE);
        frame(&mut w, &mut saves, Buttons::NORTH);
        assert_eq!((w.states.steps[0], w.states.steps[1]), (CHOOSE, LEAVING));
        fade_out(&mut w);
        for _ in 0..8 {
            frame(&mut w, &mut saves, Buttons::NONE);
            if w.states.game_state != state {
                break;
            }
        }
        assert_eq!(w.states.game_state, to, "{state:?}");
        assert!(!w.save_list.keep_choice);
    }
}

/// The end of the game's save screen (entered from the results) cancelled: the music fades out fast at once, as
/// Version 1's request of the fast fade (save_screen.rs:1131; S133).
#[test]
fn cancelling_the_end_save_fades_the_music_fast() {
    let mut saves = three_saves();
    let mut w = world(GameState::SaveScreen, GameState::InventoryScreen, &saves);
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!(w.sound.requests.music_fade, 0);
    frame(&mut w, &mut saves, Buttons::NORTH);
    assert_eq!(w.states.steps[1], LEAVING);
    assert_eq!(w.sound.requests.music_fade, 2, "the fast fade begun");
}

/// Enter and Cancel pressed on the same frame: Enter alone acts (the question asked, the screen not left; on the
/// question, yes saves with the confirm sound alone).
#[test]
fn enter_and_cancel_together() {
    let mut saves = three_saves();
    let mut w = world(GameState::SaveScreen, GameState::InGame, &saves);
    w.save = save_at(1, 1);
    frame(&mut w, &mut saves, Buttons::NONE);
    frame(&mut w, &mut saves, Buttons::MOVE_DOWN);
    w.sound.requests.recording = true;
    frame(&mut w, &mut saves, Buttons::SOUTH | Buttons::NORTH);
    assert_eq!((w.states.steps[0], w.states.steps[1]), (CHOOSE, QUESTION), "asked, not leaving");
    assert_eq!(crate::sound::requests::take_made(&mut w), [SOUND_CONFIRM]);
    frame(&mut w, &mut saves, Buttons::MOVE_LEFT);
    crate::sound::requests::take_made(&mut w);
    frame(&mut w, &mut saves, Buttons::SOUTH | Buttons::NORTH);
    assert_eq!(w.states.steps[0], SAVE);
    assert_eq!(crate::sound::requests::take_made(&mut w), [SOUND_CONFIRM]);
}

/// The autoload from the boot: the chosen save (a check run's start) loaded at once and continued; with no save it
/// becomes the load screen fading out to the title; a damaged save, the load screen after the failed load.
#[test]
fn the_autoload() {
    let mut saves = three_saves();
    let mut w = World::default();
    saves::start_from(&mut w, 8);
    w.states.game_state = GameState::AutoLoadSavegame;
    w.states.previous = GameState::KcetLogo;
    saves::update_list(&mut w, &saves);
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!(w.states.steps[0], AUTO_LOAD, "started and the save chosen in one frame");
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!((w.save.location, w.save.map, w.states.steps[0]), (5, 10, AUTO_CONTINUE), "the doghouse's save");
    frame(&mut w, &mut saves, Buttons::NONE);
    assert_eq!(w.play.process_flags, crate::play::LOAD_SAVE);

    let mut none = Saves::none();
    let mut w = World::default();
    w.states.game_state = GameState::AutoLoadSavegame;
    w.states.previous = GameState::KcetLogo;
    frame(&mut w, &mut none, Buttons::NONE);
    assert_eq!(w.states.game_state, GameState::LoadSavegameScreen);
    assert_eq!((w.states.steps[0], w.states.steps[1]), (CHOOSE, LEAVING), "from the boot: fading out to the title");

    let mut damaged = Saves::none();
    damaged.write(4, vec![9, 9, 9]);
    damaged.settle();
    let mut w = World::default();
    w.states.game_state = GameState::AutoLoadSavegame;
    w.states.previous = GameState::MainMenu;
    saves::update_list(&mut w, &damaged);
    frame(&mut w, &mut damaged, Buttons::NONE);
    frame(&mut w, &mut damaged, Buttons::NONE);
    assert_eq!((w.save_list.screen.load_failed, w.save_list.screen.outcome), (true, Outcome::Damaged));
    frame(&mut w, &mut damaged, Buttons::NONE);
    assert_eq!((w.states.game_state, w.states.steps[0], w.states.steps[1]), (GameState::LoadSavegameScreen, CHOOSE, 0));
}

/// The autoload while the window's programs are being made (AUTO LOAD on at a first start: the title, which says so,
/// is skipped): the save is not chosen yet, and the title's preparing words are drawn on the title's screen, so play's
/// first scene is never held on a black picture with nothing said; once they are made, the game's screen again and the
/// autoload as ever. With nothing being made (every later start, a check run) no frame is spent on it.
#[test]
fn the_autoload_says_the_game_is_being_prepared() {
    let mut saves = three_saves();
    let mut w = World::default();
    w.text.widths = crate::text::tests::WIDTHS.to_vec();
    w.text.font = Some(engine::draw2d::TexId(99));
    saves::start_from(&mut w, 8);
    w.states.game_state = GameState::AutoLoadSavegame;
    w.states.previous = GameState::KcetLogo;
    saves::update_list(&mut w, &saves);
    w.preparing = Some((300, 1000));
    saves.settle();
    with(&mut saves, |s| {
        for _ in 0..3 {
            s.canvas.begin();
            autoload(&mut w, s);
            let words = s.canvas.draws().iter().filter(|d| d.kind == crate::fade::kinds::TEXT).count();
            assert_eq!((w.states.steps[0], s.canvas.screen().height), (AUTO_CHOOSE, 448), "held at the choice, on the title's screen");
            assert!(words > 10, "the preparing words and their bar: {words} draws");
        }
        w.preparing = None;
        s.canvas.begin();
        autoload(&mut w, s);
        let words = s.canvas.draws().iter().filter(|d| d.kind == crate::fade::kinds::TEXT).count();
        assert_eq!((w.states.steps[0], s.canvas.screen().height, words), (AUTO_LOAD, 224, 0), "made: the save chosen, the game's screen, no words");
    });
}

/// A save's date is shown only: with the saves' files dated, the rows and the chosen save's details draw more glyphs
/// (the dates), and the game's state after each frame is the same as with the same saves undated (in memory).
#[test]
fn the_dates_are_shown_only() {
    let dir = std::env::temp_dir().join(format!("game-save-dates-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut dated = Saves::open(&dir);
    dated.settle();
    for (n, location, map) in [(2, 1, 1), (8, 5, 10), (12, 2, 2)] {
        dated.write(n, save_at(location, map).to_bytes().unwrap());
    }
    dated.settle();
    assert!(dated.list().iter().all(|f| f.saved_on.is_some()), "a file's date");
    let mut undated = three_saves();
    assert!(undated.list().iter().all(|f| f.saved_on.is_none()), "in memory: none");
    let run = |saves: &mut Saves| {
        let mut w = world(GameState::SaveScreen, GameState::InGame, saves);
        w.text.font = Some(engine::draw2d::TexId(1));
        w.text.widths = vec![10; 84];
        // "New save" chosen, then the newest save (its details), then the next.
        [Buttons::NONE, Buttons::MOVE_DOWN, Buttons::MOVE_DOWN]
            .map(|pressed| {
                let glyphs = frame_drawing(&mut w, saves, pressed, crate::fade::kinds::TEXT);
                (engine::named::encode(&mut w).unwrap(), glyphs)
            })
            .to_vec()
    };
    let (with_dates, without) = (run(&mut dated), run(&mut undated));
    let _ = std::fs::remove_dir_all(&dir);
    for (i, ((state, glyphs), (state_undated, glyphs_undated))) in with_dates.iter().zip(&without).enumerate() {
        assert!(state == state_undated, "frame {i}: the game's state the same");
        assert!(glyphs > glyphs_undated, "frame {i}: the dates drawn ({glyphs} glyphs, {glyphs_undated} without)");
    }
}

/// The Hyper Blaster's power-up under a chosen save that has its colours: its lit line (yellow, green with the second
/// colour) and, once the 8-pixel font is in, its two lines of small text; none for a save without them.
#[test]
fn the_power_up() {
    for (specials, lit) in [(0, None), (0b01000, Some(255)), (0b10000, Some(0)), (0b11000, Some(0))] {
        let mut saves = Saves::none();
        let mut save = save_at(1, 1);
        save.special_items = specials;
        saves.write(2, save.to_bytes().unwrap());
        saves.settle();
        let mut w = world(GameState::LoadSavegameScreen, GameState::MainMenu, &saves);
        w.options_screen.small_font = Some(engine::draw2d::TexId(3));
        let lines = frame_drawing(&mut w, &mut saves, Buttons::NONE, draw::POWER_UP_LINE);
        assert_eq!(lines, if lit.is_some() { 2 } else { 0 }, "{specials:#b}");
        let small = frame_drawing(&mut w, &mut saves, Buttons::NONE, crate::screens::options::SMALL_TEXT);
        assert_eq!(small, if lit.is_some() { "hyperblaster".len() + "powerup".len() } else { 0 }, "{specials:#b}");
        if let Some(red) = lit {
            let rgb = with(&mut saves, |s| {
                draw::draw(&mut w, s);
                s.canvas.draws().iter().find_map(|d| match d.shape {
                    engine::draw2d::Shape::Shaded { rgb, .. } if d.kind == draw::POWER_UP_LINE => Some(rgb[2]),
                    _ => None,
                })
            });
            assert_eq!(rgb.map(|c| (c.r, c.g, c.b)), Some((red, 255, 0)), "{specials:#b}");
        }
    }
}

/// The named values: on the screens only; the step, the sub-step, the chosen save or "new_save".
#[test]
fn named_values() {
    let mut saves = three_saves();
    let mut w = world(GameState::SaveScreen, GameState::InGame, &saves);
    frame(&mut w, &mut saves, Buttons::NONE);
    let mut names = Vec::new();
    named(&w, &mut |n, v| names.push((n.to_string(), v)));
    assert_eq!(names[0], ("save_screen.step".to_string(), Value::Int(1)));
    assert_eq!(names[2], ("save_screen.chosen".to_string(), Value::Text("new_save".into())));
    w.states.game_state = GameState::InGame;
    let mut none = 0;
    named(&w, &mut |_, _| none += 1);
    assert_eq!(none, 0);
}
