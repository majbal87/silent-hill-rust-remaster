// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The title (U9a, the facts of screens/title.rs): the menu (load, continue, start, option) over the title picture
//! with a rolling mist at its foot, the difficulty choice for a new game, and the attract mode's idle count.
//!
//! Left idle (no button held) for 29 seconds when no demo is due, the title plays the intro once the file queue is
//! empty (looked at from the next frame); when a demo is due it runs the map's own start-up, which after 20 seconds
//! idle brings the demo's map in and starts the demo (`input::demo`): two demos, the intro, two demos, the intro. Any
//! button held keeps the title.
//!
//! The mist is 21 x 21 heights and a row past its foot: every fifth frame the foot gets new heights (a low wave and
//! random cells high or clear) and every cell becomes the mean of itself, its two neighbours (the left one already
//! risen) and the cell below, less one, so it rises and thins. Its lower rows are drawn as shaded quads added over
//! what is under them, the heights picking colours from the game's ramp; the upper ten rows are clear.

use engine::Services;
use engine::controller::Buttons;
use engine::draw2d::{Blend, Corners, Draw, Rect, Rgb, Screen, Shape};

use crate::fade::{self, at, kinds, overlay};
use crate::{GameState, LoadWait, PlayState, ProgramsMade, World, maths, sound, states, text};

use super::logos::read_picture;
use super::options;

/// The menu's states: starting, the main menu, loading a game, the difficulty choice, starting a new game.
const STARTING: i32 = 0;
const MAIN: i32 = 1;
const LOADING: i32 = 2;
const DIFFICULTY: i32 = 3;
const NEW_GAME: i32 = 4;

/// The entries: load, continue, start, option, and an unused fifth; where each leads.
const LOAD: i32 = 0;
const CONTINUE: i32 = 1;
const START: i32 = 2;
const OPTION: i32 = 3;
const ENTRIES: i32 = 5;
/// Version 1's EXIT (the owner's menus, Nov 15): in the slot of the game's unused fifth entry, under the others, always
/// shown; choosing it ends the app. Its name and where it is centred are Version 1's.
const EXIT_SLOT: i32 = 4;
const EXIT_NAME: &[u8] = b"EXIT";
const EXIT_OFFSET: i32 = 26;
const NEXT_STATES: [GameState; ENTRIES as usize] = [
    GameState::LoadSavegameScreen,
    GameState::AutoLoadSavegame,
    GameState::MovieOpening,
    GameState::Options,
    GameState::MovieIntro,
];
/// The difficulties: easy, normal, hard.
const HARDEST: i32 = 2;
/// The title's values as the game starts: the cursor on START, START and OPTION shown, NORMAL chosen.
pub(super) const FIRST_SELECTED: i32 = START;
pub(super) const FIRST_SHOWN: i32 = 1 << START | 1 << OPTION;
pub(super) const FIRST_DIFFICULTY: i32 = 1;

/// Sounds: starting a game, the cursor, cancel, confirm.
const SOUND_START: i32 = 1281;
const SOUND_MOVE: i32 = 1305;
const SOUND_CANCEL: i32 = 1306;
const SOUND_CONFIRM: i32 = 1307;

/// The actions: enter, cancel.
const ENTER: usize = 0;
const CANCEL: usize = 1;

/// The attract mode: a demo is due unless the count + 1 is a multiple of 3; the 29 seconds idle before the intro.
const ATTRACT_TURN: i32 = 3;
const IDLE_FRAMES: i32 = 29 * 60;

/// The coordinate spaces of the 2D draws: the title's, 320 x 448; the one it leaves to, 320 x 224.
const TITLE_SCREEN: Screen = Screen { width: 320, height: 448 };
const LEAVING_SCREEN: Screen = Screen { width: 320, height: 224 };
/// The title's fade-in speed (Q12 a second) and its least frames a step.
const FADE_IN_SPEED: i32 = 2 * 4096;
const LEAST_FRAMES: i32 = 1;

/// Files: the title picture; the Options' picture (the save screen's is the saves' own). The screens' code files are
/// never asked for: the app has no code files, and the title's fade-out covers the read of what is asked.
const TITLE_PICTURE_FILE: i32 = 1980;
const OPTIONS_PICTURE_FILE: i32 = 1919;

/// Text: an entry's name centred on x 158; the menu's lines from y 184 and the difficulties' from 204, 20 apart;
/// white.
const CENTRE_X: i32 = 158;
const MENU_Y: i32 = 184;
const DIFFICULTIES_Y: i32 = 204;
const LINE_GAP: i32 = 20;
const WHITE: i32 = 7;

/// The mist: its side, its cells (the 21 x 21 and the row past its foot), its clear upper rows; it rises every fifth
/// frame, and 30 times when it starts; its quads 16 x 24 from (-176 + 16, -208) at overlay layer 6.
const SIDE: i32 = 21;
const CELLS: usize = (SIDE * SIDE + SIDE) as usize;
const CLEAR_ROWS: i32 = 10;
const RISE_EVERY: i32 = 5;
const START_RISES: i32 = 30;
const QUAD_WIDTH: i32 = 16;
const QUAD_HEIGHT: i32 = 24;
const MIST_LEFT: i32 = -176;
const MIST_TOP: i32 = -208;
const MIST_LAYER: i32 = 6;
/// The wave fed in at the foot: its angle on by 4-11 each time, its height 10 about 122 below the full (as a byte).
const WAVE_STEP: u32 = 8;
const WAVE_MIN_STEP: i32 = 4;
const WAVE_HEIGHT: i32 = 10;
const WAVE_BASE: i32 = 122;
/// The cells the foot gets high and clear each time.
const HIGH_CELLS: i32 = 16;
const CLEAR_CELLS: i32 = 9;
const HIGH: u8 = 0xFF;

/// The title's mist: its heights by cell, row by row (the 21 x 21 and the row past its foot).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mist {
    pub heights: Vec<u8>,
}

/// The title picture asked for from the file queue (not again while its picture is still held).
pub(crate) fn load_title_image(w: &mut World, services: &mut Services<'_>) {
    if w.title.picture.and_then(|n| w.files.picture(n)).is_none() {
        w.title.picture = Some(read_picture(w, services, TITLE_PICTURE_FILE));
    }
}

/// The Options asked for: its picture.
pub(super) fn load_options_screen(w: &mut World, services: &mut Services<'_>) {
    w.options_screen.background = Some(read_picture(w, services, OPTIONS_PICTURE_FILE));
}

/// The save screen asked for: its picture (kept for the screen).
fn load_save_screen(w: &mut World, services: &mut Services<'_>) {
    crate::saves::screen::load_picture(w, services);
}

/// The cursor on "continue" (for the title shown again).
pub(crate) fn select_continue(w: &mut World) {
    w.title.selected = CONTINUE;
}

/// The player's controller: held, pressed, repeated.
fn pad(w: &World) -> (Buttons, Buttons, Buttons) {
    w.input.pads.first().map_or((Buttons::NONE, Buttons::NONE, Buttons::NONE), |p| (p.held, p.pressed, p.repeated))
}

/// The attract count as the game keeps it (a byte).
fn attract_count(w: &World) -> i32 {
    w.title.attract_count as i8 as i32
}

fn count_attract(w: &mut World) {
    w.title.attract_count = (w.title.attract_count as i8).wrapping_add(1) as i32;
}

/// Keeps the title showing: back to the menu's state, and the idle count from its start (what the queue has asked
/// for dropped).
fn stay(w: &mut World, services: &mut Services<'_>) {
    w.states.game_state = GameState::MainMenu;
    if w.states.steps[0] != 1 {
        w.states.steps[0] = 1;
        w.files.reset(services.loads);
    }
}

/// While a demo is due: the map's own start-up, a step a frame, with the title still shown (the area change a demo:
/// it waits for the title to be left alone, then brings the demo's map in and goes on to the loading state, which
/// starts the demo); the turn counted once it starts, or once no demo of the list could be played (the start-up's
/// wait step with its time back at 0).
fn run_demo(w: &mut World, services: &mut Services<'_>, demo: bool) {
    if !demo {
        return;
    }
    crate::map::start_up(w, services);
    if w.states.steps[0] == 1 && w.states.step_time == 0 {
        count_attract(w);
    }
    if w.states.game_state == GameState::LoadScreen {
        count_attract(w);
    }
}

/// Each frame on the title: the menu, the attract mode's idle count, then the picture, the menu's text and the mist
/// (or, once leaving, the screen cleared).
pub(super) fn update(w: &mut World, services: &mut Services<'_>) {
    crate::saves::update_list(w, services.saves);
    text::keep_font(w, services);
    let demo = (attract_count(w) + 1) % ATTRACT_TURN != 0;
    if w.states.steps[0] == 0 {
        w.title.state = STARTING;
        if demo {
            w.play.process_flags = crate::play::DEMO;
        } else {
            w.states.steps[0] = 1;
        }
    }
    let state = w.title.state;
    let preparing = preparing(w);
    match state {
        STARTING | MAIN => {
            if state == STARTING {
                // The screen is cleared after a frame's wait inside this tick: the frame passes (the pass held, no
                // time step, the same picture presented), then this tick goes on from here.
                if !w.title.start_waited {
                    w.title.start_waited = true;
                    w.clock.wait_frames = 1;
                    return;
                }
                w.title.start_waited = false;
                fade::init_screen(w, services.canvas, TITLE_SCREEN);
                fade::clear_screen(w, services.canvas);
                w.clock.min_frames = LEAST_FRAMES;
                fade::start_fade_in(w);
                w.fade.speed = FADE_IN_SPEED;
                w.title.state += 1;
            }
            // (On a first start, while the programs are made: the title's start-up as always, but no menu, so no
            // choice; and the idle count held, so no attract mode yet.)
            if preparing.is_none() {
                main_menu(w, services, demo);
            } else {
                run_demo(w, services, demo);
            }
        }
        DIFFICULTY => choose_difficulty(w, services, demo),
        LOADING | NEW_GAME => {
            if fade::faded_out(w) || w.clock.load_wait != LoadWait::None {
                // The screen clear waits one frame inside this tick (translation screens/title.rs:205, refresh_screen,
                // gfx/display.rs:493, :503), held as STARTING holds it; the wait for the loads follows.
                if w.clock.load_wait == LoadWait::None && !w.title.leave_waited {
                    w.title.leave_waited = true;
                    w.clock.wait_frames = 1;
                    return;
                }
                fade::refresh_screen(w, services.canvas, LEAVING_SCREEN);
                // The wait for the loads runs inside this tick (its frames held; the step after counts them).
                if !crate::frame::wait_for_loads(w, services) {
                    return;
                }
                w.title.leave_waited = false;
                // Continue's autosave and the saves stopped: the saves' (part 3).
                // A new game puts Harry at the map's point 0 (Version 1 the same:
                // reference/v1/native/src/screens/title.rs:172-173 and event/places.rs:19-43): on map0_s00 the street,
                // facing 2048, its loading screen, paper map, camera heading and room.
                let selected = w.title.selected.rem_euclid(ENTRIES);
                if selected == START {
                    let point = crate::events::map_point(w, 0);
                    crate::events::place_harry(w, services, &point);
                }
                // Continue with an autosave goes straight to the loading screen.
                let mut next = NEXT_STATES[selected as usize];
                if selected == CONTINUE && crate::saves::has_autosave(w) {
                    next = GameState::LoadScreen;
                }
                states::set_game_state(w, next);
            }
        }
        _ => {}
    }
    let (held, _, _) = pad(w);
    if !held.is_empty() || preparing.is_some() {
        w.states.step_time = 0;
    }
    if !demo {
        match w.states.steps[0] {
            1 => {
                if w.states.step_time > IDLE_FRAMES {
                    w.states.steps[0] += 1;
                }
            }
            2 => {
                if w.files.length() == 0 {
                    count_attract(w);
                    states::set_game_state(w, GameState::MovieIntro);
                }
            }
            _ => {}
        }
    }
    if w.states.game_state == GameState::MainMenu {
        draw_background(w, services);
        if let Some(share) = preparing {
            let first = w.preparing_first;
            draw_preparing(w, services, Some(share), PREPARING_Y, first);
            draw_line_under_bar(w, services, PREPARING_Y);
        } else if w.title.state < DIFFICULTY {
            draw_menu(w, services);
        } else {
            let chosen = w.title.difficulty_chosen;
            draw_difficulties(w, services, chosen);
        }
        // While the bar shows, the line is under it and the corner stays empty (never said twice).
        if preparing.is_none() {
            draw_corner(w, services);
        }
        // The mist is linked in front of the text in the same layer, so it is drawn after it.
        draw_fog(w, services);
    } else {
        fade::clear_screen(w, services.canvas);
        fade::init_screen(w, services.canvas, LEAVING_SCREEN);
    }
}

/// The main menu: the entries shown (start and option: no autosave or saves in part 1), the cursor moving over them
/// with wrap, and the choice.
fn main_menu(w: &mut World, services: &mut Services<'_>, demo: bool) {
    run_demo(w, services, demo);
    let saves_listed = crate::saves::listed(services.saves);
    let autosave = crate::saves::has_autosave(w);
    let t = &mut w.title;
    t.shown = 1 << START | 1 << OPTION;
    if autosave {
        t.shown = 1 << CONTINUE | 1 << START | 1 << OPTION;
    }
    if saves_listed > 0 {
        t.shown |= 1 << LOAD | 1 << CONTINUE;
        if t.saves_before < saves_listed && t.selected != LOAD {
            t.selected = CONTINUE;
        }
    } else if t.saves_before > 0 {
        // The saves are gone: on to an entry still shown.
        while t.shown & 1i32.wrapping_shl(t.selected as u32) == 0 {
            t.selected += 1;
        }
    }
    t.shown |= t.shown << ENTRIES;
    // The cursor goes over the entries shown and EXIT, which is no part of what the game shows.
    let go = t.shown | 1 << EXIT_SLOT | 1 << (EXIT_SLOT + ENTRIES);

    let (_, pressed, repeated) = pad(w);
    let moved_from = w.title.selected;
    // EXIT is reached and left by a new press only (Version 1's EXIT takes `pressed`): a held direction's repeats are the
    // game's own, which wrap past EXIT, and stand still on it.
    let (go_by_repeat, on_exit) = (go & !(1 << EXIT_SLOT | 1 << (EXIT_SLOT + ENTRIES)), moved_from == EXIT_SLOT);
    let up = repeated.any(Buttons::MOVE_UP) && (pressed.any(Buttons::MOVE_UP) || !on_exit);
    let down = repeated.any(Buttons::MOVE_DOWN) && (pressed.any(Buttons::MOVE_DOWN) || !on_exit);
    if repeated.any(Buttons::MOVE_UP | Buttons::MOVE_DOWN) {
        stay(w, services);
    }
    let t = &mut w.title;
    if up {
        let go = if pressed.any(Buttons::MOVE_UP) { go } else { go_by_repeat };
        t.selected += ENTRIES;
        loop {
            t.selected -= 1;
            if go & 1i32.wrapping_shl(t.selected as u32) != 0 {
                break;
            }
        }
    }
    if down {
        let go = if pressed.any(Buttons::MOVE_DOWN) { go } else { go_by_repeat };
        loop {
            t.selected += 1;
            if go & 1i32.wrapping_shl(t.selected as u32) != 0 {
                break;
            }
        }
    }
    t.selected %= ENTRIES;
    if up || down {
        // The cursor's sound: the game's own, but for the moves EXIT adds (Version 1 plays the Options' Move there: onto
        // EXIT, and up off it to the entry the game's cursor still stands on; down off it the game wraps itself).
        let to = w.title.selected;
        if to == EXIT_SLOT || (moved_from == EXIT_SLOT && up) {
            options::menu_sound(w, services, SOUND_MOVE);
        } else {
            sound::request(w, services, SOUND_MOVE);
        }
    }

    if pressed.any(w.options.controls[ENTER]) && w.title.selected == EXIT_SLOT {
        // EXIT: the app ends (the settings are kept as they change); no fade, the title stays as it is. The Options'
        // Confirm, as Version 1's.
        options::menu_sound(w, services, SOUND_CONFIRM);
        w.window.ask_quit();
        w.title.saves_before = saves_listed;
        return;
    }
    if pressed.any(w.options.controls[ENTER]) {
        stay(w, services);
        fade::start_fade_out(w);
        w.title.state += 1;
        // Load and continue start a game (compared unsigned).
        let sound = if (w.title.selected as u32) < START as u32 { SOUND_START } else { SOUND_CONFIRM };
        sound::request(w, services, sound);
        match w.title.selected {
            // Continue: the autosave played when there is one (else the newest save, by the autoload), the world set
            // up, the area change a continue, its map read.
            CONTINUE => {
                if crate::saves::has_autosave(w) {
                    w.save = w.save_list.autosave.clone();
                    w.chars.on_harry.switched_off_in_item_screen = false;
                } else {
                    load_save_screen(w, services);
                }
                crate::map::init_world(w, services);
                w.play.process_flags = crate::play::CONTINUE;
                let map = w.save.map;
                crate::map::load_map(w, services, map);
            }
            LOAD => load_save_screen(w, services),
            START => {
                fade::reset_fade(w);
                w.title.state = DIFFICULTY;
            }
            OPTION => load_options_screen(w, services),
            _ => {}
        }
    }
    w.title.saves_before = saves_listed;
}

/// The difficulty choice: the cursor over easy, normal and hard with wrap; enter starts a new game on map 0 (its save,
/// the world for a session, the process a new game, the map's file read); cancel goes back to the menu.
fn choose_difficulty(w: &mut World, services: &mut Services<'_>, demo: bool) {
    run_demo(w, services, demo);
    let (_, pressed, repeated) = pad(w);
    let (enter, cancel) = (w.options.controls[ENTER], w.options.controls[CANCEL]);
    let moved = repeated.any(Buttons::MOVE_UP | Buttons::MOVE_DOWN);
    if moved || pressed.any(enter | cancel) {
        stay(w, services);
    }
    let t = &mut w.title;
    if repeated.any(Buttons::MOVE_UP) {
        t.difficulty_chosen = if t.difficulty_chosen > 0 { t.difficulty_chosen - 1 } else { HARDEST };
    }
    if repeated.any(Buttons::MOVE_DOWN) {
        t.difficulty_chosen = if t.difficulty_chosen < HARDEST { t.difficulty_chosen + 1 } else { 0 };
    }
    if moved {
        sound::request(w, services, SOUND_MOVE);
    }
    if pressed.any(enter) {
        let chosen = w.title.difficulty_chosen;
        crate::map::start_new_game(w, services, chosen);
        sound::request(w, services, SOUND_START);
        fade::start_fade_out(w);
        w.title.state = NEW_GAME;
    } else if pressed.any(cancel) {
        sound::request(w, services, SOUND_CANCEL);
        w.title.state = MAIN;
    }
}

/// One line of a list: the name centred on x 158 on line `y`, in brackets when chosen.
fn draw_entry(w: &mut World, services: &mut Services<'_>, name: &[u8], offset: i32, y: i32, chosen: bool) {
    let data = w.data.clone();
    let t = &data.title;
    text::set_string_position(w, CENTRE_X - offset, y);
    text::set_string_colour(w, WHITE);
    text::draw_text(w, services.canvas, if chosen { &t.open } else { &t.blank });
    text::draw_text(w, services.canvas, name);
    if chosen {
        text::draw_text(w, services.canvas, &t.close);
    }
    text::draw_text(w, services.canvas, &t.new_line);
}

/// The menu's entries shown, 20 apart from y 184, the chosen one in brackets.
fn draw_menu(w: &mut World, services: &mut Services<'_>) {
    let data = w.data.clone();
    for i in 0..ENTRIES {
        if w.title.shown & 1 << i == 0 && i != EXIT_SLOT {
            continue;
        }
        let name = if i == EXIT_SLOT { EXIT_NAME } else { data.title.entries.get(i as usize).map_or(&[][..], |n| n.as_slice()) };
        let offset = if i == EXIT_SLOT { EXIT_OFFSET } else { data.title.entry_offsets.get(i as usize).map_or(0, |&o| o as i32) };
        let chosen = i == w.title.selected;
        draw_entry(w, services, name, offset, MENU_Y + i * LINE_GAP, chosen);
    }
}

/// The preparing words where the menu is, in its lettering and white: "Preparing the game", under it on a first start
/// a smaller "First start only" in a grey of the string colours, and a bar under them, the share of the programs made
/// (the mist in front of all three, as of the menu).
const PREPARING: &str = "Preparing_the_game";
const FIRST_START: &str = "First_start_only";
const PREPARING_Y: i32 = MENU_Y + LINE_GAP;
/// The second line and the bar, from the words' top.
const FIRST_START_DOWN: i32 = LINE_GAP + 2;
const BAR_DOWN: i32 = 2 * LINE_GAP + 4;
const BAR: Rect = Rect { x: CENTRE_X - 80, y: 0, width: 160, height: 4 };
const SMALL: i32 = 6;
const BAR_RGB: Rgb = Rgb { r: 0x80, g: 0x80, b: 0x80 };
const TRACK_RGB: Rgb = Rgb { r: 0x20, g: 0x20, b: 0x20 };

/// While the window's programs play waits for are being made (`World::preparing`), the share of them made (0 to 1 as
/// made of asked; 0 when not known yet); none once all are made, and on every start that reads them back.
fn preparing(w: &World) -> Option<(u32, u32)> {
    w.preparing.filter(|&(made, asked)| asked == 0 || made < asked)
}

/// The title's menu is up, nothing chosen yet (its start, the menu, the difficulties): not on its way to play.
pub(crate) fn at_rest(w: &World) -> bool {
    matches!(w.title.state, STARTING | MAIN | DIFFICULTY)
}

/// A start that goes past the title (the autoload from the boot, AUTO LOAD on) while the window's programs play waits
/// for are being made: the preparing words alone, on black, on the title's screen; whether they show (the caller
/// waits). Once the programs are made, and on every start that reads them back, nothing is drawn: the screen the
/// title leaves to, if the words had it.
pub(super) fn preparing_alone(w: &mut World, services: &mut Services<'_>) -> bool {
    let Some(share) = preparing(w) else {
        if services.canvas.screen() == TITLE_SCREEN {
            fade::refresh_screen(w, services.canvas, LEAVING_SCREEN);
        }
        return false;
    };
    text::keep_font(w, services);
    fade::refresh_screen(w, services.canvas, TITLE_SCREEN);
    let first = w.preparing_first;
    draw_preparing(w, services, Some(share), PREPARING_Y, first);
    draw_line_under_bar(w, services, PREPARING_Y);
    true
}

/// The preparing words (`PREPARING`) with their top at `y`, the second line on a first start (`first`), and the bar
/// at `made` of `asked` (the window's share, never going back; empty when not known yet; no bar with no share).
pub(crate) fn draw_preparing(w: &mut World, services: &mut Services<'_>, share: Option<(u32, u32)>, y: i32, first: bool) {
    if w.text.font.is_none() {
        return;
    }
    let width = text::string_width(w, PREPARING);
    text::set_string_position(w, CENTRE_X - width / 2, y);
    text::set_string_colour(w, WHITE);
    text::draw_string(w, services.canvas, PREPARING);
    if first {
        text::draw_small_centred(w, services.canvas, CENTRE_X, y + FIRST_START_DOWN, SMALL, FIRST_START);
    }
    let Some((made, asked)) = share else { return };
    let bar = Rect { y: y + BAR_DOWN, ..BAR };
    let filled = if asked == 0 { 0 } else { (i64::from(BAR.width) * i64::from(made) / i64::from(asked)) as i32 };
    let layer = overlay(w.text.layer);
    for (rect, rgb) in [(bar, TRACK_RGB), (Rect { width: filled, ..bar }, BAR_RGB)] {
        let rect = text::screen_rect(services.canvas, rect);
        services.canvas.add(Draw { layer, blend: Blend::Opaque, dither: false, kind: kinds::TEXT, shape: Shape::Fill { rect, rgb } });
    }
}

/// The title's bottom-left corner (the owner, Dec 3: "in the title screen ... version December, prepared on this Mac or
/// carried forward or whatever it is ... On the bottom left"): the app's version and how this Mac's programs were made,
/// one line at half the font's size in white at half, its left at x `CORNER_LEFT` and its top at y `CORNER_TOP`: under
/// the title picture's copyright line (which spans x 30 to 290, its foot near y 302) and clear of it, behind the mist
/// as the menu is. While the preparing bar shows, the corner is empty: the same line is under the bar (the owner, Dec 3,
/// 9:10 pm, after missing the small corner line on a first start: "Version 1, then whatever compilation method, so we
/// know."). The version is a number (the owner, Dec 3, 7:20 pm: "Just call it version, not December. Version, this, 1
/// point whatever."), e.g. "Version 1.0 · Carried compilation".
const CORNER_LEFT: i32 = 6;
const CORNER_TOP: i32 = 320;
const CORNER_SIZE: (i32, i32) = (1, 2);
/// The line under the preparing bar (the version and how this Mac's programs are made, the corner's own words): its top
/// this far below the words' top (the bar's foot and a gap), at three quarters of the font's size, in white at half.
const MADE_DOWN: i32 = BAR_DOWN + 4 + 6;
const DIM: i32 = text::HALF_WHITE;

/// How this Mac's programs were made, in words (`_` a space); the owner's words (Dec 3, 7:15 pm: "I think we should
/// call it compiled on Mac or carried compilation"; 7:20 pm: "Mixed compilation" for some of each).
fn made_words(made: ProgramsMade) -> &'static str {
    match made {
        ProgramsMade::Carried => "Carried_compilation",
        ProgramsMade::Partly => "Mixed_compilation",
        ProgramsMade::OnThisMac => if cfg!(windows) { "Compiled_on_PC" } else { "Compiled_on_Mac" },
    }
}

/// The app's version in words ("Version 1.5", "Version 1.5.1"; `_` a space); none when not known.
fn version_words(w: &World) -> Option<String> {
    Some(format!("Version_{}", w.version?))
}

/// The version and how this Mac's programs were made, in one line (`_` a space): the version, a dot, the words
/// ("Version 1.0 · Carried compilation"); either alone when the other is not known; none when neither is. One rule
/// for the words, used in the title's corner and under the preparing bar.
fn version_line(w: &World) -> Option<String> {
    match (version_words(w), w.programs_made.map(made_words)) {
        (Some(version), Some(made)) => Some(format!("{version}__{}__{made}", text::MIDDLE_DOT as char)),
        (Some(version), None) => Some(version),
        (None, Some(made)) => Some(made.to_string()),
        (None, None) => None,
    }
}

/// The corner's line (`CORNER_LEFT`): `version_line`; nothing when neither part is known. Not drawn while the
/// preparing bar shows (the line is under the bar then).
fn draw_corner(w: &mut World, services: &mut Services<'_>) {
    if let Some(line) = version_line(w) {
        text::draw_scaled(w, services.canvas, CORNER_LEFT, CORNER_TOP, CORNER_SIZE, DIM, &line);
    }
}

/// Under the preparing bar whose words' top is at `y`: `version_line`, the corner's own words, centred.
fn draw_line_under_bar(w: &mut World, services: &mut Services<'_>, y: i32) {
    if let Some(line) = version_line(w) {
        text::draw_small_centred(w, services.canvas, CENTRE_X, y + MADE_DOWN, DIM, &line);
    }
}

/// The difficulties, 20 apart from y 204, `chosen` in brackets.
fn draw_difficulties(w: &mut World, services: &mut Services<'_>, chosen: i32) {
    let data = w.data.clone();
    for i in 0..=HARDEST {
        let name = data.title.difficulties.get(i as usize).map_or(&[][..], |n| n.as_slice());
        let offset = data.title.difficulty_offsets.get(i as usize).map_or(0, |&o| o as i32);
        draw_entry(w, services, name, offset, DIFFICULTIES_Y + i * LINE_GAP, i == chosen);
    }
}

/// The title picture and the mist's rise; on first showing (the title's play state not set yet), the options-menu
/// play state and the mist started.
fn draw_background(w: &mut World, services: &mut Services<'_>) {
    if w.states.play_state == PlayState::Gameplay {
        states::set_play_state(w, PlayState::OptionsMenu);
        start_fog(w);
    }
    let tex = w.title.picture.and_then(|n| w.files.picture(n));
    fade::draw_screen_picture(w, services.canvas, tex);
    update_fog(w);
}

// ---- The mist ----

/// The mist's heights cleared.
fn clear_fog(m: &mut Mist) {
    m.heights.clear();
    m.heights.resize(CELLS, 0);
}

/// The height of cell `i`; before the first cell, none.
fn height(m: &Mist, i: i32) -> i32 {
    usize::try_from(i).ok().and_then(|i| m.heights.get(i)).map_or(0, |&h| h as i32)
}

/// The colour of cell `i` (row by 21): clear in the upper ten rows, else by its height.
fn fog_colour(w: &World, i: i32) -> Rgb {
    let h = height(&w.title.mist, i) as usize;
    let [r, g, b] = w.data.mist_colours.get(h).copied().unwrap_or([0; 3]);
    if i < CLEAR_ROWS * SIDE { Rgb::default() } else { Rgb { r, g, b } }
}

/// New heights past the mist's foot: the low wave (its angle on by 4-11), then 16 random cells high and 9 clear.
fn stir_fog(w: &mut World) {
    let step = (w.random.next_15_bits() as u32 % WAVE_STEP) as i32 + WAVE_MIN_STEP;
    w.title.wave = w.title.wave.wrapping_add(step);
    let h = (maths::sin(&w.data, w.title.wave).wrapping_mul(WAVE_HEIGHT) >> 12) - WAVE_BASE;
    let foot = (SIDE * SIDE) as usize;
    for i in (0..SIDE as usize).rev() {
        w.title.mist.heights[foot + i] = h as u8;
    }
    for _ in 0..HIGH_CELLS {
        let i = (w.random.next_15_bits() % SIDE) as usize;
        w.title.mist.heights[foot + i] = HIGH;
    }
    for _ in 0..CLEAR_CELLS {
        let i = (w.random.next_15_bits() % SIDE) as usize;
        w.title.mist.heights[foot + i] = 0;
    }
}

/// The mist rises: new heights at its foot, then each cell, row by row from the top, the mean of the cell below, its
/// two neighbours and itself, less one.
fn spread_fog(w: &mut World) {
    if w.title.mist.heights.len() != CELLS {
        clear_fog(&mut w.title.mist);
    }
    stir_fog(w);
    let m = &mut w.title.mist;
    for i in 0..SIDE * SIDE {
        let sum = height(m, i + SIDE) + height(m, i - 1) + height(m, i) + height(m, i + 1);
        let h = (sum >> 2) - 1;
        m.heights[i as usize] = if h <= 0 { 0 } else { h as u8 };
    }
}

/// Each frame of the title: the mist rises every fifth frame.
fn update_fog(w: &mut World) {
    if w.title.frames % RISE_EVERY == 0 {
        spread_fog(w);
    }
    w.title.frames = w.title.frames.wrapping_add(1);
}

/// Starts the mist: cleared, then risen 30 times.
fn start_fog(w: &mut World) {
    clear_fog(&mut w.title.mist);
    for _ in 0..START_RISES {
        spread_fog(w);
    }
}

/// The mist's quads: rows 10-20 of the grid, 20 quads a row, each shaded by its four corners' cells, added over what
/// is under them, at overlay layer 6; the last quad drawn first, as the game links them.
fn draw_fog(w: &World, services: &mut Services<'_>) {
    let canvas = &mut *services.canvas;
    let mut quads = Vec::new();
    for i in CLEAR_ROWS..SIDE {
        let mut upper = fog_colour(w, SIDE * (i - 1));
        let mut lower = fog_colour(w, SIDE * i);
        for j in 1..SIDE {
            let (upper_left, lower_left) = (upper, lower);
            upper = fog_colour(w, j + SIDE * (i - 1));
            lower = fog_colour(w, j + SIDE * i);
            let p = at(canvas, MIST_LEFT + QUAD_WIDTH * j, (i - 1) * QUAD_HEIGHT + MIST_TOP);
            let corners = fade::corners(p.x, p.y, QUAD_WIDTH, QUAD_HEIGHT);
            quads.push(Draw {
                layer: overlay(MIST_LAYER),
                blend: Blend::Add,
                dither: true,
                kind: kinds::MIST,
                shape: Shape::Shaded { corners: Corners::Four(corners), rgb: [upper_left, upper, lower_left, lower] },
            });
        }
    }
    for quad in quads.into_iter().rev() {
        canvas.add(quad);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::controller::PadFrame;
    use std::sync::Arc;

    fn services_and<R>(f: impl FnOnce(&mut Services<'_>) -> R) -> R {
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
        f(&mut services)
    }

    fn world(attract_count: i32) -> World {
        let mut data = crate::GameData::default();
        data.sine = (0..4096).map(|a| ((a as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0) as i16).collect();
        data.mist_colours = (0..256).map(|h| [h as u8, h as u8, h as u8]).collect();
        let mut w = World::new(Arc::new(data));
        w.states.game_state = GameState::MainMenu;
        w.title.attract_count = attract_count;
        w.options.controls[ENTER] = Buttons::SOUTH;
        w.options.controls[CANCEL] = Buttons::EAST;
        w.sound.requests.recording = true;
        w
    }

    /// A frame of the title with the controller read from `buttons` (the states' times counted as the frame does).
    fn frame(w: &mut World, services: &mut Services<'_>, buttons: Buttons) {
        services.loads.settle();
        w.states.state_time += 1;
        w.states.step_time += 1;
        w.files.new_frame();
        crate::input::read(w, &[PadFrame { buttons, ..PadFrame::default() }]);
        services.canvas.begin();
        update(w, services);
        // A wait inside the tick (the title's start): the frame passes, then the same tick goes on (as the main pass
        // holds it).
        while w.clock.wait_frames > 0 {
            w.clock.wait_frames -= 1;
            services.canvas.begin();
            update(w, services);
        }
    }

    /// The title's corner (the owner, Dec 3): one line at half the font's size in the bottom-left, under the picture's
    /// copyright line (its foot near y 414 of the title's 448) and above the screen's foot: the version and how this
    /// Mac's programs were made with a dot between, either alone when the other is not known, nothing when neither is
    /// (a headless run). The line under the preparing bar: the same words (the owner, Dec 3, 9:10 pm: "Version 1, then
    /// whatever compilation method, so we know."), centred at three quarters of the font's size; and while the bar
    /// shows the corner is empty, so it is never said twice.
    #[test]
    fn the_corner_and_the_line_under_the_bar() {
        services_and(|services| {
            let mut w = world(2);
            w.text.font = Some(services.textures.add(engine::draw2d::Picture { width: 252, height: 64, texels: vec![[255; 4]; 252 * 64] }));
            w.text.widths = vec![10; 84];
            services.canvas.set_screen(TITLE_SCREEN);
            let pictures = |services: &mut Services<'_>| services.canvas.draws().iter().filter_map(|d| if let Shape::Picture { dst, .. } = d.shape { Some(dst) } else { None }).collect::<Vec<_>>();
            let glyphs = |w: &mut World, services: &mut Services<'_>| {
                services.canvas.begin();
                draw_corner(w, services);
                pictures(services)
            };
            let under_bar = |w: &mut World, services: &mut Services<'_>| {
                services.canvas.begin();
                draw_line_under_bar(w, services, PREPARING_Y);
                pictures(services)
            };
            assert!(glyphs(&mut w, services).is_empty() && under_bar(&mut w, services).is_empty(), "neither known: nothing, in either place");
            w.programs_made = Some(ProgramsMade::OnThisMac);
            assert_eq!(glyphs(&mut w, services).len(), "Compiledon".len() + engine::window::COMPUTER.len(), "the words alone");
            assert_eq!(under_bar(&mut w, services).len(), "Compiledon".len() + engine::window::COMPUTER.len(), "the words alone under the bar");
            w.version = "1.0".parse().ok();
            w.programs_made = None;
            assert_eq!(glyphs(&mut w, services).len(), "Version1.0".len(), "the version alone");
            assert_eq!(under_bar(&mut w, services).len(), "Version1.0".len(), "the version alone under the bar");
            w.programs_made = Some(ProgramsMade::Carried);
            let line = glyphs(&mut w, services);
            assert_eq!(line.len(), "Version1.0.Carriedcompilation".len(), "the version, the dot, the words");
            for g in &line {
                assert!(g[0].x >= CORNER_LEFT && g[3].x <= 320 && g[0].y >= 414 + 10 && g[3].y <= 448, "{g:?} in the corner, clear of the copyright line");
                assert_eq!((g[3].x - g[0].x, g[3].y - g[0].y), (6, 8), "half the font's size");
            }
            assert!(line[10][0].y < line[9][0].y, "the dot raised");
            // Under the bar: the same words, the version and the dot with them, across the screen's middle.
            w.programs_made = Some(ProgramsMade::Partly);
            let under = under_bar(&mut w, services);
            assert_eq!(under.len(), "Version1.0.Mixedcompilation".len(), "under the bar: the version, the dot, the words");
            let (left, right) = (under.iter().map(|g| g[0].x).min().unwrap_or(0), under.iter().map(|g| g[3].x).max().unwrap_or(0));
            assert!(left >= 0 && right <= 320 && (left + right - 2 * CENTRE_X).abs() <= 12, "the line across the middle, inside the screen: {left}..{right}");
            assert!(under.iter().all(|g| (g[3].x - g[0].x, g[3].y - g[0].y) == (9, 12)), "three quarters of the font's size");
            assert!(under.iter().filter(|g| g[0].y != PREPARING_Y + MADE_DOWN - text::CENTRE_Y + 224).count() == 1, "one glyph raised, the dot; the others on the line's top");
            assert!(under.iter().all(|g| g[3].y < 414 - 10), "under the bar, clear of the copyright line");
            // The title itself: while the bar shows, the line is under it and the corner is empty; the bar gone, the
            // corner has the line and nothing is left under where the bar was.
            let sized = |services: &mut Services<'_>, size: (i32, i32)| pictures(services).iter().filter(|g| (g[3].x - g[0].x, g[3].y - g[0].y) == size).count();
            w.programs_made = Some(ProgramsMade::Carried);
            w.preparing = Some((1, 2));
            frame(&mut w, services, Buttons::NONE);
            assert_eq!((sized(services, (6, 8)), sized(services, (9, 12))), (0, "Version1.0.Carriedcompilation".len()), "the bar showing: the line under it, the corner empty");
            w.preparing = None;
            frame(&mut w, services, Buttons::NONE);
            assert_eq!((sized(services, (6, 8)), sized(services, (9, 12))), ("Version1.0.Carriedcompilation".len(), 0), "the bar gone: the line in the corner only");
            // A version of three parts: its two more glyphs in the line, which still fits, in both places.
            w.version = "1.5.1".parse().ok();
            assert_eq!(version_line(&w).as_deref(), Some(format!("Version_1.5.1__{}__Carried_compilation", text::MIDDLE_DOT as char).as_str()));
            for (line, place) in [(glyphs(&mut w, services), "the corner"), (under_bar(&mut w, services), "under the bar")] {
                assert_eq!(line.len(), "Version1.5.1.Carriedcompilation".len(), "{place}");
                assert!(line.iter().all(|g| g[0].x >= 0 && g[3].x <= 320), "{place}: inside the screen");
            }
        });
    }

    /// Leaving the title, the screen clear waits a frame inside the tick before the wait for the loads (translation
    /// screens/title.rs:205, gfx/display.rs:493): with the loads already in, the leaving tick takes 1 + 2 frames held,
    /// the title's last tick 4 frames in all as the references count it.
    #[test]
    fn leaving_waits_a_frame() {
        services_and(|services| {
            let mut w = world(2);
            w.title.state = LOADING;
            w.states.steps[0] = 1;
            w.fade.status = 5; // faded out (fade.rs OUT_DONE)
            services.canvas.begin();
            update(&mut w, services);
            assert_eq!((w.clock.wait_frames, w.title.leave_waited), (1, true), "the clear's frame held first");
            w.clock.wait_frames = 0;
            services.canvas.begin();
            update(&mut w, services);
            assert!(w.clock.wait_frames == 0 || w.clock.load_wait != LoadWait::None, "then the loads' wait, not held again");
        });
    }

    /// Leaving the title for a new game (START chosen, faded out, the loads in) puts Harry at the running map's point
    /// 0 (Version 1 the same: reference/v1/native/src/screens/title.rs:172-173; the point's numbers are map0_s00's,
    /// read from its point table, and Version 1's new game has Harry at the same x and z:
    /// tools/check-v1/runs/nov7-newgame-walk-report.txt:75): map0_s00's street at x -25395, z 657408, on the ground at
    /// 0, facing 128 << 4 = 2048, the point's loading screen the area's and the camera's heading the same.
    #[test]
    fn a_new_game_places_harry() {
        services_and(|services| {
            let mut w = world(2);
            let mut data = (*w.data).clone();
            data.maps.maps = vec![crate::events::testing::map0_s00()];
            w.data = Arc::new(data);
            w.map.name = "map0_s00".into();
            w.title.state = NEW_GAME;
            w.title.selected = START;
            w.states.steps[0] = 1;
            w.fade.status = 5; // faded out (fade.rs OUT_DONE)
            for _ in 0..10 {
                if w.states.game_state != GameState::MainMenu {
                    break;
                }
                w.clock.wait_frames = 0;
                services.loads.settle();
                services.canvas.begin();
                update(&mut w, services);
            }
            assert_ne!(w.states.game_state, GameState::MainMenu, "the title left");
            assert_eq!((w.harry.position, w.harry.rotation), ([-25395, 0, 657408], [0, 2048, 0]));
            assert_eq!((w.play.loading_screen, w.camera.orbit_heading), (1, 2048));
        });
    }

    /// The title's start waits a frame inside its tick before the screen is cleared: the first call leaves the title
    /// starting with one frame to wait; the next goes on to the menu.
    #[test]
    fn the_start_waits_a_frame() {
        services_and(|services| {
            let mut w = world(2);
            w.title.state = MAIN;
            w.states.steps[0] = 0;
            services.canvas.begin();
            update(&mut w, services);
            assert_eq!((w.title.state, w.clock.wait_frames, w.title.start_waited), (STARTING, 1, true));
            w.clock.wait_frames = 0;
            services.canvas.begin();
            update(&mut w, services);
            assert_eq!((w.title.state, w.title.start_waited), (MAIN, false));
        });
    }

    /// The cursor goes over the entries shown (start and option) and EXIT under them, round: down from start to option
    /// to EXIT, up again; each move a cursor sound (the Options' for those EXIT adds).
    #[test]
    fn the_cursor_wraps() {
        services_and(|services| {
            let mut w = world(2);
            frame(&mut w, services, Buttons::NONE);
            assert_eq!((w.title.state, w.title.shown), (MAIN, (1 << START | 1 << OPTION) * 33));
            w.title.selected = START;
            let mut seen = Vec::new();
            for buttons in [Buttons::DOWN, Buttons::NONE, Buttons::DOWN, Buttons::NONE, Buttons::UP, Buttons::NONE, Buttons::UP] {
                frame(&mut w, services, buttons);
                if !buttons.is_empty() {
                    seen.push(w.title.selected);
                }
            }
            assert_eq!(seen, [OPTION, EXIT_SLOT, OPTION, START]);
            // Four moves: the game's own for the two between its entries, the Options' Move for the two EXIT adds.
            let sounds = crate::sound::requests::take_made(&mut w);
            assert_eq!(sounds.iter().filter(|&&s| s == SOUND_MOVE).count(), 2, "{sounds:?}");
            assert_eq!(w.sound.requests.played, [SOUND_MOVE, SOUND_MOVE]);
        });
    }

    /// EXIT: the cursor wraps over it both ways; enter on it asks the window to end the app, plays the Confirm sound and
    /// leaves the title as it is (no fade, no new state).
    #[test]
    fn exit_ends_the_app() {
        services_and(|services| {
            let mut w = world(2);
            frame(&mut w, services, Buttons::NONE);
            w.title.selected = OPTION;
            for buttons in [Buttons::DOWN, Buttons::NONE] {
                frame(&mut w, services, buttons);
            }
            assert_eq!(w.title.selected, EXIT_SLOT);
            for buttons in [Buttons::DOWN, Buttons::NONE] {
                frame(&mut w, services, buttons);
            }
            assert_eq!(w.title.selected, START, "down from EXIT wraps to the first shown");
            for buttons in [Buttons::UP, Buttons::NONE] {
                frame(&mut w, services, buttons);
            }
            assert_eq!(w.title.selected, EXIT_SLOT, "up from the first shown goes to EXIT");
            let _ = crate::sound::requests::take_made(&mut w);
            assert_eq!(w.window.take(), (false, None));
            frame(&mut w, services, Buttons::SOUTH);
            assert_eq!(w.window.take(), (true, None), "the app is asked to end");
            assert_eq!((w.title.state, w.states.game_state), (MAIN, GameState::MainMenu), "the title stays as it is");
            assert!(crate::sound::requests::take_made(&mut w).is_empty());
            assert_eq!(w.sound.requests.played.last(), Some(&SOUND_CONFIRM), "the Options' Confirm");
        });
    }

    /// Idle with no demo due: after 29 x 60 frames with no button, the intro once the queue is empty (no code file
    /// asked for), the attract count up by one; a button held starts the count again.
    #[test]
    fn the_idle_count() {
        services_and(|services| {
            let mut w = world(2);
            frame(&mut w, services, Buttons::NONE);
            assert_eq!(w.states.steps[0], 1);
            w.states.step_time = 0;
            for _ in 0..1000 {
                frame(&mut w, services, Buttons::NONE);
            }
            frame(&mut w, services, Buttons::WEST);
            assert_eq!(w.states.step_time, 0, "a button held starts the count again");
            let mut frames = 0;
            while w.states.steps[0] == 1 {
                frame(&mut w, services, Buttons::NONE);
                frames += 1;
                assert!(frames < 5000);
            }
            assert_eq!(frames, IDLE_FRAMES + 1);
            assert_eq!(w.files.asked, 0, "no code file asked for");
            let start = std::time::Instant::now();
            while w.states.game_state == GameState::MainMenu && start.elapsed().as_secs() < 10 {
                w.files.update(services.loads, services.textures);
                frame(&mut w, services, Buttons::NONE);
            }
            assert_eq!((w.states.game_state, attract_count(&w)), (GameState::MovieIntro, 3));
        });
    }

    /// A demo due (the attract count + 1 not a multiple of 3): the area change a demo and the map's own start-up from
    /// the first frame (the sounds stopped, its wait step with its time at 1), and no idle count toward the intro. A
    /// button held starts the wait again. With no demo of the list to play, the turn is counted after 1,200 frames
    /// left alone and the game's five tries, the title still shown.
    #[test]
    fn a_demo_due_runs_the_maps_start_up() {
        services_and(|services| {
            let mut w = world(0);
            frame(&mut w, services, Buttons::NONE);
            assert_eq!((w.states.steps, w.states.step_time, w.clock.min_frames), ([1, 0, 0], 1, LEAST_FRAMES));
            assert_eq!(w.play.process_flags, crate::play::DEMO);
            assert_eq!(crate::sound::requests::take_made(&mut w), [19]);
            for _ in 0..1000 {
                frame(&mut w, services, Buttons::NONE);
                // The pass's rest: the sound's tasks (the stop asked by the start-up's first step done).
                crate::sound::run_tasks(&mut w, services);
            }
            assert!(crate::sound::idle(&w));
            frame(&mut w, services, Buttons::WEST);
            assert_eq!((w.states.step_time, attract_count(&w)), (0, 0), "a button held starts the wait again");
            let mut frames = 0;
            while attract_count(&w) == 0 {
                frame(&mut w, services, Buttons::NONE);
                frames += 1;
                assert!(frames < 5000);
            }
            assert_eq!(frames, 1200 + 5, "the wait, then a try a frame");
            assert_eq!((w.states.steps[0], w.states.game_state, w.files.asked), (1, GameState::MainMenu, 0));
            assert!(crate::sound::requests::take_made(&mut w).is_empty(), "the start-up's first step runs once");
        });
    }

    /// The title as the game starts it: the cursor on START, START and OPTION shown, NORMAL chosen.
    #[test]
    fn the_games_first_values() {
        let t = super::super::Title::default();
        assert_eq!((t.selected, t.shown, t.difficulty_chosen), (START, 12, 1));
    }

    /// The difficulty choice wraps both ways; cancel goes back to the menu.
    #[test]
    fn difficulties() {
        services_and(|services| {
            let mut w = world(2);
            frame(&mut w, services, Buttons::NONE);
            w.title.selected = START;
            frame(&mut w, services, Buttons::SOUTH);
            assert_eq!((w.title.state, w.title.difficulty_chosen), (DIFFICULTY, 1));
            frame(&mut w, services, Buttons::UP);
            assert_eq!(w.title.difficulty_chosen, 0);
            frame(&mut w, services, Buttons::NONE);
            frame(&mut w, services, Buttons::UP);
            assert_eq!(w.title.difficulty_chosen, HARDEST);
            frame(&mut w, services, Buttons::NONE);
            frame(&mut w, services, Buttons::DOWN);
            assert_eq!(w.title.difficulty_chosen, 0);
            frame(&mut w, services, Buttons::EAST);
            assert_eq!(w.title.state, MAIN);
        });
    }

    /// The mist: the foot's wave and random cells, and every cell the mean of the four less one, held at 0.
    #[test]
    fn the_mist_rises() {
        let mut w = world(2);
        start_fog(&mut w);
        assert_eq!(w.title.mist.heights.len(), CELLS);
        assert_eq!(fog_colour(&w, CLEAR_ROWS * SIDE - 1), Rgb::default(), "the upper rows drawn clear");
        let before = w.title.mist.clone();
        let mut x = w.clone_random();
        spread_fog(&mut w);
        // Worked again by hand from the same random numbers.
        let mut m = before;
        let step = (x.next_15_bits() as u32 % 8) as i32 + 4;
        let wave = w.title.wave;
        let h = (maths::sin(&w.data, wave).wrapping_mul(10) >> 12) - 122;
        assert_eq!(wave, w.title.wave);
        let foot = 441;
        for i in 0..21 {
            m.heights[foot + i] = h as u8;
        }
        for _ in 0..16 {
            m.heights[foot + (x.next_15_bits() % 21) as usize] = 255;
        }
        for _ in 0..9 {
            m.heights[foot + (x.next_15_bits() % 21) as usize] = 0;
        }
        for i in 0..441i32 {
            let at = |k: i32| if k < 0 { 0 } else { m.heights[k as usize] as i32 };
            let v = (at(i + 21) + at(i - 1) + at(i) + at(i + 1)) / 4 - 1;
            m.heights[i as usize] = v.max(0) as u8;
        }
        assert!(step >= 4 && step < 12);
        assert_eq!(m, w.title.mist);
    }

    impl World {
        fn clone_random(&self) -> maths::Random {
            self.random.clone()
        }
    }
}
