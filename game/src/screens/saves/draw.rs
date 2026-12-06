// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The save and load screens drawn (the owner's one-list design, Version 1's screens/save_screen_app.rs `draw`; the
//! game's panel at the foot,
//! Version 2's screens/save_screen.rs). In 2D only, read from the World: the picture, the panel at the foot, the
//! message while its time runs, the list (its heading, its panel, the scroll bar, each row's highlight, flash, frame,
//! name and date), the chosen save's details and the Hyper Blaster's power-up, the notice, the question.
//!
//! Places are from the screen's centre (320 x 224), as the game draws. Fixed numbers, who decided them: the panel at
//! the foot (-136, 60, 272 x 40, its cut corners 8), the question's places and its highlight, the message's line
//! (186), the details' columns and lines, the power-up's places, the flash's 40 frames, the highlight's pulse over 64
//! frames: the game's. The list's panel, rows (6, 20 apart from -80), scroll bar, the rows' date columns and the
//! details' date line: the owner's design.
//!
//! A save's date (when its file was written, the saves service's) is shown only: what draws it puts the text's place
//! back as it was, so it never reaches the game's state and no run differs from one day to the next.
//!
//! Words: the places' names are the game's list (`saves::places`); the question, the answers, the messages, "Save",
//! "Time" and the power-up's are the game's own (its save screen's program file; written here until the disc reader
//! brings them); "New save", the heading, "Date", the dates and the notice are the owner's design's.

use engine::Services;
use engine::draw2d::{Blend, Corners, Draw, DrawKind, Point, Rgb, Shape};
use engine::save_files::LocalDate;

use super::{CHOOSE, FLASH_FRAMES, LEAVING, LIST, QUESTION, Row, SAVE, chosen_row, rows, saving};
use crate::saves::screen::{Outcome, Task};
use crate::fade::{self, at, overlay};
use crate::saves::places::PLACES;
use crate::{World, text};

/// What each draw is (the game's tags for the screens' parts).
const PANEL: DrawKind = DrawKind(40);
const ROW_PARTS: DrawKind = DrawKind(41);
const HIGHLIGHT: DrawKind = DrawKind(42);
const SCROLL_BAR: DrawKind = DrawKind(43);
const FOOT_PANEL: DrawKind = DrawKind(44);
pub(super) const POWER_UP_LINE: DrawKind = DrawKind(45);

/// The overlay layers: the list and its panel; the text at the foot; the question's highlight; the foot panel's
/// lines, cut corners and fill.
const LIST_LAYER: i32 = 9;
const TEXT_LAYER: i32 = 6;
const QUESTION_LAYER: i32 = 7;
const POWER_UP_LAYER: i32 = 7;
const FOOT_LINES: i32 = 7;
const FOOT_CUTS: i32 = 8;
const FOOT_FILL: i32 = 9;

/// The panel at the foot: its place and size, its cut corners.
const FOOT: (i32, i32, i32, i32) = (-136, 60, 272, 40);
const CUT: i32 = 8;
/// The list's panel, its rows (shown, the first's top, apart), the scroll bar's left, the rows' left and right, the
/// names' left, the heading's line.
const LIST_PANEL: (i32, i32, i32, i32) = (-140, -81, 140, 41);
const ROWS_SHOWN: usize = 6;
const ROW_TOP: i32 = -80;
const ROW_STEP: i32 = 20;
const BAR_X: i32 = -140;
const LINE_X: (i32, i32) = (-131, 139);
const NAME_X: i32 = -124;
const HEADING_Y: i32 = -96;
/// A row's date in three columns (the owner's design): the time with am or pm ending at `TIME_RIGHT`, the day ending
/// two spaces left of the widest time, the month a space and two digits left of that, with room for the widest month.
const TIME_RIGHT: i32 = 134;
const WIDEST_TIME: &str = "__12:00_pm";
const DAY_DIGITS: &str = "_00";
/// The months' names, three letters each from January.
const MONTHS: &str = "JanFebMarAprMayJunJulAugSepOctNovDec";
/// The details' and the notice's lines, the message's line, the question's and the answers' (from the top left).
const INFO_Y: [i32; 2] = [178, 196];
/// The details' columns (from the left): the words, the saves made (or the date), "Time", its hours, minutes and
/// seconds; each number moved right by the digits it lacks, the saves made by half a digit.
const WORD_X: i32 = 40;
const SAVES_X: i32 = 92;
const TIME_X: i32 = 128;
const HOURS_X: i32 = 176;
const MINUTES_X: i32 = 220;
const SECONDS_X: i32 = 254;
const DIGIT: i32 = 10;
/// The Hyper Blaster's power-up: its two lines of small text (from the top left), and its lit line from the centre:
/// from x -30 to 120 at y 89, fading to black 4 above and below.
const POWER_UP_TEXT: [(i32, i32, &str); 2] = [(152, 194, "hyper blaster"), (172, 202, "power up")];
const POWER_UP_LINE_X: (i32, i32) = (-30, 120);
const POWER_UP_LINE_Y: i32 = 89;
const POWER_UP_FADE: i32 = 4;
const MESSAGE_Y: i32 = 186;
const QUESTION_Y: i32 = 178;
const ANSWERS: (i32, i32) = (104, 196);

/// String colours: gold (a Next Fear game's save), white.
const GOLD: i32 = 0;
const WHITE: i32 = 7;

/// The screen's centre from its top left (where the text's places count from).
const CENTRE: (i32, i32) = (160, 112);

/// The question, the answers, "New save", the notice (above).
const QUESTION_TEXT: &str = "Is_it_OK_to_overwrite?";
const ANSWERS_TEXT: &str = "Yes__________No";
const NEW_SAVE: &str = "New_save";
const NOTICE: &str = "Could_not_write_the_save.";

/// The message of the work `task` that ended as `outcome`; none for a save not written (the notice shows in its place).
fn message(task: Task, outcome: Outcome) -> Option<&'static str> {
    Some(match (task, outcome) {
        (Task::Saving, Outcome::Working) => "Now_saving...",
        (Task::Saving, Outcome::Done) => "Finished_saving.",
        (Task::Loading, Outcome::Working) => "Now_loading...",
        (Task::Loading, Outcome::Done) => "Finished_loading.",
        (Task::Loading, Outcome::Damaged) => "The_data_is_damaged!",
        (Task::Loading, _) => "Could_not_load_the_save.",
        (Task::Saving | Task::None, _) => return None,
    })
}

/// The screen drawn this frame.
pub(super) fn draw(w: &mut World, s: &mut Services<'_>) {
    foot_panel(s);
    let tex = w.save_list.screen.picture.and_then(|n| w.files.picture(n));
    fade::draw_screen_picture(w, s.canvas, tex);
    let shown_message = show_message(w, s);
    let rows = rows(w, s);
    follow(w, &rows);
    let (step, sub) = (w.states.steps[0], w.states.steps[1]);
    let notice = w.save_list.screen.saved && w.save_list.screen.failed && step == CHOOSE && (shown_message || sub == LIST);
    list(w, s, &rows);
    if notice && !shown_message {
        centred(w, s, NOTICE, INFO_Y[0], GOLD);
    }
    let details = w.save_list.screen.details && step == CHOOSE && (sub == LIST || sub == LEAVING) && !shown_message && !notice;
    if details {
        save_details(w, s, &rows);
    }
    if w.save_list.screen.details {
        power_up(w, s, &rows);
    }
    if step == CHOOSE && sub == QUESTION {
        question(w, s);
    }
}

/// The message's time runs (the autoload's, whose screen is not shown).
pub(super) fn message_time(w: &mut World) {
    if w.save_list.screen.message_time > 0 {
        w.save_list.screen.message_time -= 1;
    }
}

/// The message while its time runs, centred on its line (the details hidden); whether one shows.
fn show_message(w: &mut World, s: &mut Services<'_>) -> bool {
    if w.save_list.screen.message_time <= 0 {
        return false;
    }
    w.save_list.screen.details = false;
    w.save_list.screen.message_time -= 1;
    match message(w.save_list.screen.task, w.save_list.screen.outcome) {
        Some(text) => {
            centred(w, s, text, MESSAGE_Y, WHITE);
            true
        }
        None => false,
    }
}

/// The frame's state as the list shows it: a save just back at the list puts the flash on its row; the flash runs;
/// the chosen row stays on screen.
fn follow(w: &mut World, rows: &[Row]) {
    let step = w.states.steps[0];
    let screen = &mut w.save_list.screen;
    if screen.last_step == SAVE && step == CHOOSE {
        screen.flash = 1;
        screen.saved = true;
    } else if screen.flash != 0 {
        screen.flash = if screen.flash < FLASH_FRAMES { screen.flash + 1 } else { 0 };
    }
    screen.last_step = step;
    let chosen = chosen_row(w, rows);
    let top = &mut w.save_list.screen.top;
    if chosen < *top {
        *top = chosen;
    } else if chosen >= *top + ROWS_SHOWN {
        *top = chosen + 1 - ROWS_SHOWN;
    }
}

/// The heading, the list's panel, the scroll bar and the rows shown: the chosen row's highlight (pulsing over 64
/// frames of the state's time), the flash on the row just saved, each row's frame and its place or "New save".
fn list(w: &mut World, s: &mut Services<'_>, rows: &[Row]) {
    let heading = if saving(w) { "SAVE" } else { "LOAD" };
    centred_at_layer(w, s, heading, HEADING_Y + CENTRE.1, WHITE, LIST_LAYER);
    let (x0, y0, x1, y1) = LIST_PANEL;
    quad(s, LIST_LAYER, Blend::Add, PANEL, grey(0x30), x0, y0, x1, y1);
    let chosen = chosen_row(w, rows);
    scroll_bar(s, rows.len(), chosen);
    let top = w.save_list.screen.top;
    let saved_row = rows.iter().position(|&r| r == Row::Save(w.save_list.chosen));
    for (i, &row) in rows.iter().enumerate().skip(top).take(ROWS_SHOWN) {
        let y = ROW_TOP + (i - top) as i32 * ROW_STEP;
        if i == chosen {
            let t = (w.states.state_time as u32 & 0xFF) % 64;
            let v = (if t < 32 { t * 2 + 32 } else { 96 - (t - 32) * 2 }) as u8;
            quad(s, LIST_LAYER, Blend::Add, HIGHLIGHT, Rgb { r: v, g: v, b: 0x20 }, LINE_X.0 + 1, y, LINE_X.1, y + 19);
        }
        let flash = w.save_list.screen.flash;
        if flash != 0 && Some(i) == saved_row {
            // White fading out over 40 frames (the game's flash: one less the sine of its time's quarter turn).
            let angle = (i32::from(flash) << 10) / i32::from(FLASH_FRAMES);
            let sine = (angle as f64 / 4096.0 * std::f64::consts::TAU).sin();
            let v = 255 - (sine * 255.0) as i32;
            let v = v.clamp(0, 255) as u8;
            quad(s, LIST_LAYER, Blend::Add, HIGHLIGHT, grey(v), LINE_X.0 + 1, y, LINE_X.1, y + 19);
        }
        let green = Rgb { r: 0x20, g: 0xA0, b: 0x20 };
        let frame = [
            ((LINE_X.0, y), (LINE_X.1, y)),
            ((LINE_X.0, y + 19), (LINE_X.1, y + 19)),
            ((LINE_X.0, y), (LINE_X.0, y + 18)),
            ((LINE_X.1, y), (LINE_X.1, y + 18)),
        ];
        for (a, b) in frame {
            line(s, LIST_LAYER, ROW_PARTS, green, a, b);
        }
        let (name, colour, saved_on) = match row {
            Row::NewSave => (NEW_SAVE.to_string(), WHITE, None),
            Row::Save(n) => {
                let file = s.saves.list().get(n);
                let saved_on = file.and_then(|f| f.saved_on);
                match file.and_then(|f| crate::saves::Save::from_bytes(&f.bytes).ok()) {
                    Some(save) => (place(save.location), if save.next_fear { GOLD } else { WHITE }, saved_on),
                    None => ("Damaged".to_string(), WHITE, saved_on),
                }
            }
        };
        text::set_string_position(w, NAME_X + CENTRE.0, y + 3 + CENTRE.1);
        text::set_string_layer(w, LIST_LAYER);
        text::set_string_colour(w, colour);
        text::draw_string(w, s.canvas, &name);
        if let Some(d) = saved_on {
            row_date(w, s, d, y + 3, colour);
        }
    }
}

/// A row's date in its three columns ("Oct", "16", "10:42 pm"), in the row's colour, on line `y` (from the centre).
fn row_date(w: &mut World, s: &mut Services<'_>, d: LocalDate, y: i32, colour: i32) {
    let day_right = TIME_RIGHT - width(w, WIDEST_TIME);
    let widest_month = (1..=12).map(|m| width(w, month_name(m))).max().unwrap_or(0);
    let month_x = day_right - width(w, DAY_DIGITS) - widest_month;
    let (m, day, time) = (month(d), d.day.to_string(), clock(d));
    let columns = [(month_x, m), (day_right - width(w, &day), day), (TIME_RIGHT - width(w, &time), time)];
    shown_only(w, |w| {
        for (x, t) in columns {
            text::set_string_position(w, x + CENTRE.0, y + CENTRE.1);
            text::set_string_layer(w, LIST_LAYER);
            text::set_string_colour(w, colour);
            text::draw_string(w, s.canvas, &t);
        }
    });
}

/// The scroll bar at the list's left: its track, its arrows, and its thumb at the chosen row among all of them.
fn scroll_bar(s: &mut Services<'_>, n: usize, chosen: usize) {
    let (top, len) = (ROW_TOP + 2, ROWS_SHOWN as i32 * ROW_STEP - 3);
    for (x0, x1) in [(0, 4), (8, 4)] {
        let (a, b) = (grey(0x20), grey(0x80));
        let corners = [p(s, BAR_X + x0, top), p(s, BAR_X + x1, top), p(s, BAR_X + x0, top + len), p(s, BAR_X + x1, top + len)];
        add(s, LIST_LAYER, Blend::Opaque, SCROLL_BAR, Shape::Shaded { corners: Corners::Four(corners), rgb: [a, b, a, b] });
    }
    for v in [[(4, -1), (-1, 7), (8, 7)], [(4, len), (0, len - 8), (8, len - 8)]] {
        let corners = v.map(|(x, y)| p(s, BAR_X + x, top + y));
        add(s, LIST_LAYER, Blend::Opaque, SCROLL_BAR, Shape::Flat { corners: Corners::Three(corners), rgb: grey(0xA0) });
    }
    if n > 0 {
        let room = len - 17;
        let (y, h) = (chosen as i32 * room / n as i32 + 8, (room / n as i32).max(3));
        for (i, c) in [(0, 0x50), (1, 0x70)] {
            quad(s, LIST_LAYER, Blend::Opaque, SCROLL_BAR, grey(c), BAR_X + i, top + y + i, BAR_X + 8 - i, top + y + h - i);
        }
    }
}

/// The chosen save: its file's date and its record (none for "New save", or bytes that are not a save).
fn chosen_save(w: &World, s: &Services<'_>, rows: &[Row]) -> Option<(Option<LocalDate>, crate::saves::Save)> {
    let Some(&Row::Save(n)) = rows.get(chosen_row(w, rows)) else { return None };
    let file = s.saves.list().get(n)?;
    Some((file.saved_on, crate::saves::Save::from_bytes(&file.bytes).ok()?))
}

/// The chosen save's details at the foot, in the game's columns: "Save" and its saves made, "Time" and its play time
/// (hours with its 290-hour laps), each number moved right by the digits it lacks; under them "Date" and the date it
/// was saved, where the game writes "Save" (the owner's design). Nothing for "New save".
fn save_details(w: &mut World, s: &mut Services<'_>, rows: &[Row]) {
    let Some((saved_on, save)) = chosen_save(w, s, rows) else { return };
    if let Some(d) = saved_on {
        shown_only(w, |w| {
            put(w, s, WORD_X, INFO_Y[1], "Date");
            put(w, s, SAVES_X, INFO_Y[1], &long(d));
        });
    }
    let saves = i32::from(save.stats.saves_made.clamp(0, 999));
    let seconds = save.play_time >> 12;
    let hours = (seconds / 3600 + 290 * u32::from(save.play_time_laps)) as i32;
    let (minutes, seconds) = ((seconds / 60 % 60) as i32, (seconds % 60) as i32);
    let lacks = |n: i32, digits: i32| (digits - n.max(1).ilog10() as i32 - 1).max(0);
    put(w, s, WORD_X, INFO_Y[0], "Save");
    put(w, s, SAVES_X + lacks(saves, 2) * DIGIT / 2, INFO_Y[0], &saves.to_string());
    put(w, s, TIME_X, INFO_Y[0], "Time");
    put(w, s, HOURS_X + lacks(hours, 3) * DIGIT, INFO_Y[0], &hours.to_string());
    text::draw_string(w, s.canvas, "_:_");
    put(w, s, MINUTES_X + lacks(minutes, 2) * DIGIT, INFO_Y[0], &minutes.to_string());
    text::draw_string(w, s.canvas, "_:_");
    put(w, s, SECONDS_X + lacks(seconds, 2) * DIGIT, INFO_Y[0], &seconds.to_string());
}

/// The Hyper Blaster's power-up under the chosen save, when the save has the blaster's colours (the game's own detail):
/// "hyper blaster" and "power up" in the 8-pixel font over a line lit yellow (green with the second colour) that fades
/// to black above and below.
fn power_up(w: &mut World, s: &mut Services<'_>, rows: &[Row]) {
    let Some((_, save)) = chosen_save(w, s, rows) else { return };
    let colour = crate::items::inventory::hyper_blaster_colour(&save);
    if colour == 0 {
        return;
    }
    let lit = Rgb { r: if colour & 2 != 0 { 0 } else { 255 }, g: 255, b: 0 };
    let black = grey(0);
    let (x0, x1, y) = (POWER_UP_LINE_X.0, POWER_UP_LINE_X.1, POWER_UP_LINE_Y);
    for (top, rgb) in [(y - POWER_UP_FADE, [black, black, lit, lit]), (y, [lit, lit, black, black])] {
        let corners = [p(s, x0, top), p(s, x1, top), p(s, x0, top + POWER_UP_FADE), p(s, x1, top + POWER_UP_FADE)];
        add(s, POWER_UP_LAYER, Blend::Add, POWER_UP_LINE, Shape::Shaded { corners: Corners::Four(corners), rgb });
    }
    let origin = p(s, 0, 0);
    for (x, y, t) in POWER_UP_TEXT {
        crate::screens::options::small_text(w, origin, x, y, t.as_bytes(), |d| s.canvas.add(d));
    }
}

/// The overwrite question and the answers, the chosen answer under a pulsing highlight.
fn question(w: &mut World, s: &mut Services<'_>) {
    centred(w, s, QUESTION_TEXT, QUESTION_Y, WHITE);
    text::set_string_position(w, ANSWERS.0, ANSWERS.1);
    text::set_string_colour(w, WHITE);
    text::draw_string(w, s.canvas, ANSWERS_TEXT);
    let t = (w.states.state_time as u32 & 0xFF) % 64;
    let v = (if t < 32 { t * 2 + 32 } else { 96 - (t - 32) * 2 }) as u8;
    let (left, right) = if w.save_list.screen.yes { (-66, -18) } else { (18, 66) };
    quad(s, QUESTION_LAYER, Blend::Add, HIGHLIGHT, Rgb { r: v, g: v, b: 0x20 }, left, 82, right, 98);
}

/// The panel at the foot (`draw_info_panel`): its two cut corners darkened, its fill lightened, its outline in lines
/// shaded gold and silver in turn.
fn foot_panel(s: &mut Services<'_>) {
    let (x, y, w, h) = FOOT;
    let outline = [(x, y), (x + w - CUT, y), (x + w, y + CUT), (x + w, y + h), (x + CUT, y + h), (x, y + h - CUT)];
    let cuts = [[(x + w, y), (x + w - CUT, y), (x + w, y + CUT)], [(x, y + h), (x + CUT, y + h), (x, y + h - CUT)]];
    for cut in cuts {
        let corners = cut.map(|(a, b)| p(s, a, b));
        add(s, FOOT_CUTS, Blend::Subtract, FOOT_PANEL, Shape::Flat { corners: Corners::Three(corners), rgb: grey(48) });
    }
    quad(s, FOOT_FILL, Blend::Add, FOOT_PANEL, grey(48), x, y, x + w, y + h);
    let (gold, silver) = (Rgb { r: 160, g: 128, b: 64 }, grey(176));
    // The game shades each line from one colour to the other; a 2D line has one colour, its first end's.
    for i in 0..outline.len() {
        let rgb = if i & 1 != 0 { gold } else { silver };
        line(s, FOOT_LINES, FOOT_PANEL, rgb, outline[i], outline[(i + 1) % outline.len()]);
    }
}

/// `t` from (`x`, `y`) of the screen's top left, in white, at the text's own layer.
fn put(w: &mut World, s: &mut Services<'_>, x: i32, y: i32, t: &str) {
    text::set_string_position(w, x, y);
    text::set_string_colour(w, WHITE);
    text::draw_string(w, s.canvas, t);
}

/// Text that is shown only (a save's date) drawn by `draw`, then the text's place, colour and layer put back as they
/// were: nothing of it stays in the game's state.
fn shown_only(w: &mut World, draw: impl FnOnce(&mut World)) {
    let t = &w.text;
    let kept = (t.x, t.y, t.line_start, t.colour, t.layer);
    draw(w);
    (w.text.x, w.text.y, w.text.line_start, w.text.colour, w.text.layer) = kept;
}

/// A date's month: "Oct".
fn month(d: LocalDate) -> String {
    month_name(d.month).to_string()
}

/// Month `m`'s name (1 January).
fn month_name(m: u8) -> &'static str {
    let at = (usize::from(m.clamp(1, 12)) - 1) * 3;
    &MONTHS[at..at + 3]
}

/// A date's time on a 12-hour clock with am or pm: "1:14_am", "12:41_am", "11:29_pm".
fn clock(d: LocalDate) -> String {
    let hour = if d.hour % 12 == 0 { 12 } else { d.hour % 12 };
    format!("{hour}:{:02}_{}", d.minute, if d.hour < 12 { "am" } else { "pm" })
}

/// A date in the details: "Oct_16,_2026__10:42_pm".
fn long(d: LocalDate) -> String {
    format!("{}_{},_{}__{}", month(d), d.day, d.year, clock(d))
}

/// A place's name as the list writes it (the game's names, a space as `_`).
fn place(location: i8) -> String {
    usize::try_from(location).ok().and_then(|i| PLACES.get(i)).unwrap_or(&PLACES[0]).replace(' ', "_")
}

/// `text` centred on the screen on line `y` (from the top left), in colour `colour`, at the text's own layer.
fn centred(w: &mut World, s: &mut Services<'_>, text: &str, y: i32, colour: i32) {
    centred_at_layer(w, s, text, y, colour, TEXT_LAYER);
}

fn centred_at_layer(w: &mut World, s: &mut Services<'_>, t: &str, y: i32, colour: i32, layer: i32) {
    text::set_string_position(w, CENTRE.0 - width(w, t) / 2, y);
    text::set_string_layer(w, layer);
    text::set_string_colour(w, colour);
    text::draw_string(w, s.canvas, t);
}

/// A string's width in the game's font (`_` a 6-pixel space).
fn width(w: &World, t: &str) -> i32 {
    t.bytes()
        .map(|c| match c {
            b'_' => 6,
            b'\''..=b'z' => text::glyph_width_of(w, c - b'\''),
            _ => 0,
        })
        .sum()
}

fn grey(v: u8) -> Rgb {
    Rgb { r: v, g: v, b: v }
}

/// The canvas point of the game's point from the screen's centre.
fn p(s: &Services<'_>, x: i32, y: i32) -> Point {
    at(s.canvas, x, y)
}

/// A draw of the screen's, dithered as the game's draw mode has it (every mode word the game writes keeps the dither
/// on); of its shapes the shaded ones and the lines take it, a shape of one colour never (the canvas).
fn add(s: &mut Services<'_>, layer: i32, blend: Blend, kind: DrawKind, shape: Shape) {
    s.canvas.add(Draw { layer: overlay(layer), blend, dither: true, kind, shape });
}

/// A flat quad from (`x0`, `y0`) to (`x1`, `y1`).
#[allow(clippy::too_many_arguments)]
fn quad(s: &mut Services<'_>, layer: i32, blend: Blend, kind: DrawKind, rgb: Rgb, x0: i32, y0: i32, x1: i32, y1: i32) {
    let corners = [p(s, x0, y0), p(s, x1, y0), p(s, x0, y1), p(s, x1, y1)];
    add(s, layer, blend, kind, Shape::Flat { corners: Corners::Four(corners), rgb });
}

fn line(s: &mut Services<'_>, layer: i32, kind: DrawKind, rgb: Rgb, a: (i32, i32), b: (i32, i32)) {
    let (from, to) = (p(s, a.0, a.1), p(s, b.0, b.1));
    add(s, layer, Blend::Opaque, kind, Shape::Line { from, to, rgb });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A save's date as the rows and the details write it.
    #[test]
    fn dates_written() {
        let d = |hour, minute| LocalDate { year: 2026, month: 10, day: 16, hour, minute };
        assert_eq!((month(d(22, 50)), clock(d(22, 50))), ("Oct".to_string(), "10:50_pm".to_string()));
        assert_eq!(clock(d(0, 41)), "12:41_am");
        assert_eq!(clock(d(12, 5)), "12:05_pm");
        assert_eq!(clock(d(1, 14)), "1:14_am");
        assert_eq!(long(d(1, 14)), "Oct_16,_2026__1:14_am");
        assert_eq!(month(LocalDate { month: 1, ..d(0, 0) }), "Jan");
        assert_eq!(format!("{}{}", month_name(9), month_name(12)), "SepDec");
    }
}
