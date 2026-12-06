// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The staff roll (the facts of the translation's screens/credits.rs, Version 2's copy): after an ending, the roll's
//! 400 lines scroll up the screen over the ending's song, then the KCET line comes to rest at its middle; the roll of
//! the UFO ending scrolls away on a tilted plane in perspective, the KCET line turning and zooming at its end.
//!
//! The roll's time counts the game's frames (`roll_time`, read and moved by the endings too); each frame the lines on
//! screen are worked out from it. An ending the player has reached before can be skipped with the skip button.
//!
//! The roll's text is a small font engine of its own: a line's bytes are glyphs (24 x 24 from the font's picture, or
//! 16 x 16 for the KCET logo's letters) and controls. A control's width is the pen's move: kerning, or for 208-215 a
//! measure that sets the widths of the controls 16, 24, 32 and 40 on from it to half, all, minus half and minus all of
//! the text up to its closing control, which is how a line centres itself. So the widths table changes as lines are
//! drawn, as the game's does.
//!
//! The tilted plane is handed to the engine as a plane (`draw2d::Plane`) and the graphics card does the perspective;
//! the game only places glyphs on it. Each glyph's corners are the plane's own, so a logo letter is a true two-thirds
//! glyph: the game's corners were the full glyph's left edge at the bottom, a shear of a few pixels on the turning logo.
//!
//! Removed (the console's): the picture memory kept and put back around the roll, the overlay's own load, the packets'
//! order table (the draws are added in the order they are painted). The controls no line of the roll uses (colours,
//! line down, back to the margin or the pen's start; the game's flames, never called) are not carried; the disc is
//! checked by its hash. Fixed numbers: every one here is the game's own.

use std::sync::Arc;

use engine::Services;
use engine::controller::Buttons;
use engine::draw2d::{Blend, Canvas, Draw, DrawKind, Plane, Rect, Screen, Shape, Tint};

use crate::fade::{self, at, corners};
use crate::{GameData, GameState, World, maths, sound, states};

/// The roll's text draw.
pub const ROLL_TEXT: DrawKind = DrawKind(29);

/// The screen while the roll shows (interlaced, 512 wide); the screen afterwards.
const ROLL_SCREEN: Screen = Screen { width: 512, height: 448 };
const AFTER_SCREEN: Screen = Screen { width: 320, height: 224 };
/// The least frames a step while the roll shows.
const LEAST_FRAMES: i32 = 1;

/// The screen height the lines scroll in from; the roll's first and last glyphs (a glyph's 24 pixels high).
const SCREEN_HEIGHT: i32 = 240;
const GLYPH: i32 = 24;
const LOGO_GLYPH: i32 = 16;

/// Sound tasks: stop the music, stop the sound effects, stop the voice line.
const STOP_MUSIC: i32 = 18;
const STOP_EFFECTS: i32 = 16;
const STOP_VOICE_LINE: i32 = 19;

/// The fade's steps; bit 3 for white.
const FADE_OUT_START: i32 = 2;
const FADE_OUT: i32 = 3;
const FADE_RESET_SPEED: i32 = 4;
const FADED_OUT: i32 = 5;
const FADE_IN_START: i32 = 6;
const WHITE: i32 = 8;
const ONE: i32 = 4096;

/// The font's picture.
const FONT_FILE: i32 = 1847;

/// The UFO ending's roll, the skip action, the new-line control.
const UFO_ENDING: usize = 5;
const SKIP: usize = 2;
const NEW_LINE: u8 = 10;

/// The text's tint at the game's 128 = 1.0; the three passes' levels of a flat line: its shadow (blended), and the line.
const TINT_ONE: f32 = 128.0;
const SHADOW_LEVEL: f32 = 48.0;
const LINE_LEVEL: f32 = 64.0;
/// The plane's glyphs: white.
const PLANE_LEVEL: f32 = 255.0;
/// Their list among the overlay's.
const ROLL_LAYER: i32 = 6;

/// The roll from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct Credits {
    /// The roll's time, in the game's frames (the endings add to it while the roll is theirs).
    pub roll_time: i32,
    /// The ending (1-4, or 5 the UFO's); the song's start (0 none, 1 to start, 2 started).
    ending: usize,
    pub(crate) song_step: i32,
    /// Frames before the roll starts, and to the fade-out after the song.
    start_wait: i32,
    end_wait: i32,
    /// The space between lines; lines per unit of the roll's time, 16.16; the roll's height.
    spacing: i32,
    lines_per_time: i32,
    height: i32,
    /// The font's picture: its request in the file queue.
    font: Option<u32>,
    /// The bytes' widths (the measure controls set some as lines are drawn).
    widths: Vec<i16>,
    /// The tilted plane.
    plane: PlaneSetUp,
}

/// The tilted plane, the game's numbers (4.12): the projection's distance, the origin and each step of x, y and depth.
#[derive(Clone, Copy, Debug, Default)]
struct PlaneSetUp {
    distance: i32,
    origin: [i32; 3],
    step: [i32; 3],
}

impl PlaneSetUp {
    /// The plane as the engine takes it.
    fn engine(&self) -> Plane {
        let q = |v: i32| v as f32 / ONE as f32;
        Plane {
            origin: self.origin.map(q),
            x_axis: [q(self.step[0]), 0.0, 0.0],
            y_axis: [0.0, q(self.step[1]), q(self.step[2])],
            distance: self.distance as f32,
        }
    }
}

// ---- Starting the roll from an ending ----

/// Reads the roll's font; the roll's own widths from the start (the file read afresh).
pub fn load_roll(w: &mut World, s: &mut Services<'_>) {
    w.credits.font = Some(super::logos::read_picture(w, s, FONT_FILE));
    w.credits.widths = w.data.credits.widths.clone();
}

/// Gets ending `ending`'s roll ready: its song sought, the line spacing for its length, the song to start.
pub fn prepare_roll(w: &mut World, _s: &mut Services<'_>, ending: i32) {
    let count = w.data.credits.lines.len() as i32;
    let roll = w.data.credits.rolls[ending as usize];
    sound::requests::seek_voice_line(w, roll.song as u16 as i32);
    let c = &mut w.credits;
    c.ending = ending as usize;
    c.song_step = 1;
    c.spacing = (roll.length as i32 * 2 - 504) / count;
    c.height = c.spacing * count + 480;
    c.lines_per_time = 0x10000 / c.spacing;
}

/// Starts the roll's song, then waits for it: true once it plays (the roll's time set to the roll's start).
pub fn start_song(w: &mut World, s: &mut Services<'_>) -> bool {
    let roll = w.data.credits.rolls[w.credits.ending];
    match w.credits.song_step {
        1 => {
            sound::request(w, s, roll.song as u16 as i32);
            w.credits.song_step += 1;
        }
        2 if sound::requests::voice_line_playing(w) => {
            w.credits.roll_time = roll.start_time as i32;
            return true;
        }
        _ => {}
    }
    false
}

/// Fades out to white, then (the file queue empty) goes to the roll's game state: true once it did.
pub fn fade_to_roll(w: &mut World, _s: &mut Services<'_>) -> bool {
    let status = w.fade.status;
    match status {
        FADE_RESET_SPEED | FADED_OUT | 12 | 13 => {
            if w.files.length() == 0 {
                states::set_game_state(w, GameState::Credits);
                return true;
            }
        }
        FADE_OUT_START | FADE_OUT | 10 | 11 => {}
        _ => {
            w.fade.status = FADE_OUT_START | WHITE;
            w.fade.speed = ONE;
        }
    }
    false
}

// ---- The roll's game state ----

/// The roll's game state: its time moved on by the frames, then its step (start, roll, back to play), the next step
/// once it says so.
pub fn update(w: &mut World, s: &mut Services<'_>) {
    w.credits.roll_time = w.credits.roll_time.wrapping_add(w.clock.frames);
    fade::clear_screen(w, s.canvas);
    let done = match w.states.steps[0] {
        0 => start_roll(w, s),
        1 => roll(w, s),
        2 => {
            end_roll(w, s);
            false
        }
        _ => false,
    };
    if done {
        states::next_game_step(w);
    }
}

/// The roll's start: the music and the effects stopped, the screen made 512 wide; one second on, once no other sound
/// is pending, true.
fn start_roll(w: &mut World, s: &mut Services<'_>) -> bool {
    match w.states.steps[1] {
        0 => {
            sound::request(w, s, STOP_MUSIC);
            sound::request(w, s, STOP_EFFECTS);
            w.states.steps[1] += 1;
        }
        1 => w.states.steps[1] += 1,
        2 => {
            fade::init_screen(w, s.canvas, ROLL_SCREEN);
            w.clock.min_frames = LEAST_FRAMES;
            w.credits.start_wait = 60;
            w.states.steps[1] += 1;
        }
        3 => {
            w.credits.start_wait -= 1;
            if w.credits.start_wait <= 0 && (sound::idle(w) || sound::requests::voice_line_playing(w)) {
                return true;
            }
        }
        _ => {}
    }
    false
}

/// Back to play after a roll shown from a map: the screen back to 320 wide and no fade; ten frames on, the game state
/// before the roll.
fn end_roll(w: &mut World, s: &mut Services<'_>) {
    if w.states.previous != GameState::InGame {
        return;
    }
    if w.states.steps[1] == 0 {
        fade::init_screen(w, s.canvas, AFTER_SCREEN);
        fade::reset_fade(w);
        w.states.steps[1] += 1;
    } else if w.states.steps[1] != 10 {
        w.states.steps[1] += 1;
    } else {
        let previous = w.states.previous;
        states::set_game_state(w, previous);
    }
}

/// The player may skip this ending's roll: an ending reached before (a bit each), and the skip button.
fn skip_wanted(w: &World) -> bool {
    let pressed = w.input.pads.first().map_or(Buttons::NONE, |p| p.pressed);
    crate::xnote::skippable((w.options.extras_unlocked as i32).wrapping_shr((w.credits.ending as u32).wrapping_sub(1)) & 1 != 0) && pressed.any(w.options.controls[SKIP])
}

/// The roll: skipped to its end on the skip button; the lines drawn; it fades in, rolls until the KCET line rests and
/// the song ends, waits three seconds from the line's rest, fades out; true once faded out.
fn roll(w: &mut World, s: &mut Services<'_>) -> bool {
    if skip_wanted(w) {
        let length = w.data.credits.rolls[w.credits.ending].length as i32;
        w.credits.roll_time = length + w.credits.height / 2;
        sound::request(w, s, STOP_VOICE_LINE);
    }
    let rests = draw_roll(w, s.canvas);
    match w.states.steps[1] {
        0 => {
            if w.fade.status == FADED_OUT | WHITE {
                w.fade.status = FADE_IN_START | WHITE;
            } else if w.fade.status == FADED_OUT {
                w.fade.status = FADE_IN_START;
            }
            w.fade.speed = ONE;
            w.states.steps[1] += 1;
            w.credits.end_wait = 180;
        }
        1 => {
            if rests {
                w.credits.end_wait -= 1;
                if sound::idle(w) {
                    w.states.steps[1] += 1;
                }
            }
        }
        2 => {
            w.credits.end_wait -= 1;
            if w.credits.end_wait <= 0 {
                w.fade.status = FADE_OUT_START;
                w.states.steps[1] = 3;
            }
        }
        3 => {
            if w.fade.status == FADED_OUT {
                w.states.steps[1] = 4;
                return true;
            }
        }
        _ => {}
    }
    false
}

// ---- The flat roll ----

/// A glyph drawn, in the game's link order.
struct Glyph {
    x: i32,
    y: i32,
    src: Rect,
    tint: f32,
    blended: bool,
}

/// Draws the lines on screen at the roll's time: each line twice blended a pixel above and below, then the line, the
/// KCET line coming last and stopping 24 pixels above the screen's middle. True once it rests there. The time here
/// is in half pixels' lines (the screen is two fields).
fn draw_roll(w: &mut World, canvas: &mut Canvas) -> bool {
    let data = w.data.clone();
    let c = &data.credits;
    let count = c.lines.len() as i32;
    let time = w.credits.roll_time.wrapping_mul(2);
    let (spacing, lines_per_time, height) = (w.credits.spacing, w.credits.lines_per_time, w.credits.height);
    let first = (time.wrapping_sub(504).wrapping_mul(lines_per_time) >> 16).max(0);
    let last = (time.wrapping_mul(lines_per_time) >> 16).min(count - 1);
    let first_y = first * spacing - time + SCREEN_HEIGHT;
    let shown = last - first + 1;
    let mut kcet_y = height - time + SCREEN_HEIGHT;
    let kcet_shown = kcet_y < SCREEN_HEIGHT;
    let mut rests = false;
    if kcet_shown {
        rests = kcet_y < -23;
        if rests {
            kcet_y = -24;
        }
    }
    let mut glyphs = Vec::new();
    let mut offset = -1;
    let (mut blended, mut level) = (true, SHADOW_LEVEL);
    for pass in (0..=2).rev() {
        if pass == 0 {
            offset = 0;
            blended = false;
            level = LINE_LEVEL;
        }
        let mut y = first_y + offset;
        for i in 0..shown.max(0) {
            lay_flat(&mut w.credits.widths, &c.lines[(first + i) as usize], y, level, blended, &mut glyphs);
            y += spacing;
        }
        if kcet_shown {
            lay_flat(&mut w.credits.widths, &c.kcet_line, kcet_y + offset, level, blended, &mut glyphs);
        }
        offset += 2;
    }
    if let Some(font) = w.credits.font.and_then(|n| w.files.picture(n)) {
        // The game draws what it linked last first.
        for g in glyphs.iter().rev() {
            let p = at(canvas, g.x, g.y);
            let t = g.tint / TINT_ONE;
            let shape = Shape::Picture { tex: font, src: g.src, dst: corners(p.x, p.y, g.src.width, g.src.height), tint: Tint { r: t, g: t, b: t } };
            let blend = if g.blended { Blend::Add } else { Blend::Opaque };
            canvas.add(Draw { layer: fade::overlay(ROLL_LAYER), blend, dither: false, kind: ROLL_TEXT, shape });
        }
    }
    rests
}

/// A centring control: the widths of the controls 16, 24, 32 and 40 on set to half, all, minus half and minus all of
/// `text`'s width up to the control's closing one (8 on), the same control again or the line's end; position controls
/// (224-255) count nothing.
fn measure(widths: &mut [i16], control: u8, text: &[u8], width: impl Fn(&[i16], u8) -> i32) {
    let mut total = 0;
    for &next in text {
        if next == control + 8 || next == control || next == NEW_LINE {
            break;
        }
        if !(224..=255).contains(&next) {
            total += width(widths, next);
        }
    }
    let c = control as usize;
    widths[c + 16] = (total / 2) as i16;
    widths[c + 32] = -widths[c + 16];
    widths[c + 24] = total as i16;
    widths[c + 40] = -widths[c + 24];
}

/// The cell of glyph `g` (from '!') in the font's picture: ten 24 x 24 glyphs a row.
fn glyph_cell(g: i32) -> (i32, i32) {
    (g % 10 * GLYPH, g / 10 * GLYPH)
}

/// Lays `text` flat from the middle of the line at `y`, in the game's order.
fn lay_flat(widths: &mut [i16], text: &[u8], y: i32, level: f32, blended: bool, out: &mut Vec<Glyph>) {
    let mut x = 0;
    let mut y = y;
    for (i, &c) in text.iter().enumerate() {
        let width = widths[c as usize] as i32;
        if (33..133).contains(&c) {
            let (u, v) = glyph_cell(c as i32 - 33);
            out.push(Glyph { x, y, src: Rect { x: u, y: v, width: GLYPH, height: GLYPH }, tint: level, blended });
        } else if (160..176).contains(&c) || (184..191).contains(&c) {
            let (u, v) = if c < 176 { (240, (c as i32 - 160) * LOGO_GLYPH) } else { (128 + (c as i32 - 184) * LOGO_GLYPH, 240) };
            out.push(Glyph { x, y: y + 4, src: Rect { x: u, y: v, width: LOGO_GLYPH, height: LOGO_GLYPH }, tint: level, blended });
        } else if (208..216).contains(&c) {
            measure(widths, c, &text[i + 1..], |w, n| w[n as usize] as i32);
        }
        if c == NEW_LINE {
            x = 0;
            y += GLYPH;
        } else {
            x += width;
        }
    }
}

// ---- The UFO ending's roll, on the tilted plane ----

/// A byte as the font's own on the tilted roll: the logo's letters and marks mapped to the font's glyphs, two thirds
/// their size (the mapped glyph, and true); else as it is.
fn logo_glyph(data: &GameData, c: u8) -> (u8, bool) {
    if (160..176).contains(&c) {
        (data.credits.letters[c as usize - 160], true)
    } else if (184..191).contains(&c) {
        (data.credits.marks[c as usize - 184], true)
    } else {
        (c, false)
    }
}

/// Sets the tilted plane up.
fn set_up_plane(w: &mut World, distance: i32, origin: [i32; 3], step: [i32; 3]) {
    w.credits.plane = PlaneSetUp { distance, origin, step };
}

/// The plane's sideways scale, and the first plane's pitch: the game's numbers (0.7 of the width, seen tipped back).
const STEP_X: i32 = 0xB33;
const ORIGIN_Y: i32 = 34 * ONE;
const DISTANCE: i32 = 240;

/// Gets the UFO ending's roll ready: the tilted plane it scrolls on, the line spacing for its length, the roll's time
/// at its start.
pub fn prepare_ufo_roll(w: &mut World, _s: &mut Services<'_>) {
    set_up_plane(w, DISTANCE, [0, ORIGIN_Y, 240 * ONE], [STEP_X, 899, -0xF9C]);
    let count = w.data.credits.lines.len() as i32;
    let roll = w.data.credits.rolls[UFO_ENDING];
    let c = &mut w.credits;
    c.ending = UFO_ENDING;
    c.roll_time = roll.start_time as i32;
    c.spacing = (roll.length as i32 - 264) / count;
    c.height = c.spacing * count + SCREEN_HEIGHT;
    c.lines_per_time = 0x10000 / c.spacing;
}

/// `(a * b) >> 12` in 64 bits.
fn mul_q12(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// The UFO ending's roll at the roll's time, on the tilted plane; the KCET line comes last and stops 48 pixels above
/// the plane's middle, then turns (2 s), zooms in (1 s), holds (3 s), zooms out (2 s) and goes. True once gone.
/// Skippable on the skip button (an ending reached before) until the line stops.
pub fn draw_ufo_roll(w: &mut World, s: &mut Services<'_>) -> bool {
    let data = w.data.clone();
    let c = &data.credits;
    let count = c.lines.len() as i32;
    let time = w.credits.roll_time;
    let (spacing, lines_per_time, height) = (w.credits.spacing, w.credits.lines_per_time, w.credits.height);
    let first = (time.wrapping_sub(408).wrapping_mul(lines_per_time) >> 16).max(0);
    let last = (time.wrapping_mul(lines_per_time) >> 16).min(count - 1);
    let moving_y = height - time + 120;
    let mut kcet_y = moving_y;
    let mut kcet_time = 0;
    let mut kcet_shown = kcet_y < 120;
    let first_y = first * spacing - time + 120;
    let shown = last - first + 1;
    let mut rests = false;
    if kcet_shown {
        rests = kcet_y < -47;
        if rests {
            kcet_y = -48;
            kcet_time = -48 - moving_y;
        }
    }
    let mut glyphs = Vec::new();
    let mut y = first_y;
    for i in 0..shown.max(0) {
        lay_plane(&data, &mut w.credits.widths, &c.lines[(first + i) as usize], y, &mut glyphs);
        y += spacing;
    }
    let mut finished = false;
    if rests {
        if kcet_time < 120 {
            let t = kcet_time * ONE / 120;
            let angle = mul_q12(ONE - t, 879);
            let (sin, cos) = (-maths::sin(&data, angle), maths::cos(&data, angle));
            set_up_plane(w, DISTANCE, [0, ORIGIN_Y, 240 * ONE], [STEP_X, cos, sin]);
        } else if kcet_time < 180 {
            let t = (kcet_time - 120) * ONE / 60;
            let depth = mul_q12(ONE - t, 30 * ONE) + 210 * ONE;
            set_up_plane(w, DISTANCE, [0, ORIGIN_Y, depth], [STEP_X, ONE, 0]);
        } else if kcet_time >= 360 {
            if kcet_time < 480 {
                let t = (kcet_time - 360) * ONE / 120;
                let depth = mul_q12(ONE - t, -3630 * ONE) + 3840 * ONE;
                set_up_plane(w, DISTANCE, [0, ORIGIN_Y, depth], [STEP_X, ONE, 0]);
            } else {
                finished = true;
                kcet_shown = false;
            }
        }
    } else if skip_wanted(w) {
        w.credits.roll_time = height + 168;
        sound::request(w, s, STOP_VOICE_LINE);
    }
    if kcet_shown {
        lay_plane(&data, &mut w.credits.widths, &c.kcet_line, kcet_y, &mut glyphs);
    }
    if let Some(font) = w.credits.font.and_then(|n| w.files.picture(n)) {
        let plane = w.credits.plane.engine();
        let t = PLANE_LEVEL / TINT_ONE;
        for (src, place) in glyphs.iter().rev() {
            let shape = Shape::OnPlane { tex: font, src: *src, plane, at: *place, tint: Tint { r: t, g: t, b: t } };
            s.canvas.add(Draw { layer: fade::overlay(ROLL_LAYER), blend: Blend::Opaque, dither: true, kind: ROLL_TEXT, shape });
        }
    }
    finished
}

/// Lays `text` on the plane from its middle at `y`: each glyph its picture's cell and its area on the plane.
fn lay_plane(data: &Arc<GameData>, widths: &mut [i16], text: &[u8], y: i32, out: &mut Vec<(Rect, [f32; 4])>) {
    let mut x = 0;
    let mut y = y;
    for (i, &byte) in text.iter().enumerate() {
        let (c, logo) = logo_glyph(data, byte);
        let mut width = widths[c as usize] as i32;
        let glyph_height = if logo { LOGO_GLYPH } else { GLYPH };
        if (33..133).contains(&c) {
            let (u, v) = glyph_cell(c as i32 - 33);
            let src = Rect { x: u, y: v, width, height: GLYPH };
            if logo {
                width = width * 2 / 3;
            }
            out.push((src, [x as f32, y as f32, width as f32, glyph_height as f32]));
        } else if (208..216).contains(&c) {
            let plane_width = |w: &[i16], n: u8| {
                let (mapped, logo) = logo_glyph(data, n);
                let width = w[mapped as usize] as i32;
                if logo { width * 2 / 3 } else { width }
            };
            measure(widths, c, &text[i + 1..], plane_width);
        }
        if c == NEW_LINE {
            x = 0;
            y += GLYPH;
        } else {
            x += width;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::credits::{Credits as Record, Roll};

    fn world() -> World {
        let mut widths = vec![0i16; 256];
        widths[b'A' as usize] = 18;
        widths[160] = 16;
        let credits = Record {
            rolls: vec![Roll::default(), Roll::default(), Roll { song: 4819, start_time: -2400, length: 8400 }],
            lines: vec![Vec::new(); 400],
            widths,
            letters: vec![b'A'; 16],
            marks: vec![b'A'; 7],
            ..Record::default()
        };
        let data = GameData { credits, ..GameData::default() };
        let mut w = World::new(Arc::new(data));
        w.credits.widths = w.data.credits.widths.clone();
        w
    }

    /// The line spacing for a length: (8400 * 2 - 504) / 400 = 40; the roll 40 * 400 + 480 high.
    #[test]
    fn the_roll_shape() {
        let mut w = world();
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| prepare_roll(&mut w, s, 2));
        assert_eq!((w.credits.spacing, w.credits.height, w.credits.lines_per_time), (40, 16480, 0x10000 / 40));
    }

    /// A line centres itself: the measure control sets the widths 32 on to minus half of what it closes.
    #[test]
    fn a_line_centres_itself() {
        let mut w = world();
        let mut glyphs = Vec::new();
        lay_flat(&mut w.credits.widths, b"\xD0\xF0AA\xD8", 0, 64.0, false, &mut glyphs);
        assert_eq!(glyphs.iter().map(|g| g.x).collect::<Vec<_>>(), [-18, 0]);
    }

    /// The roll's end: the fade-out waits, then the state after it, ten frames on, the game state before the roll.
    #[test]
    fn the_roll_goes_back_to_play() {
        let mut w = world();
        w.credits.ending = 2;
        w.states.game_state = GameState::Credits;
        w.states.previous = GameState::InGame;
        w.states.steps = [1, 2, 0];
        w.credits.end_wait = 1;
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| {
            update(&mut w, s);
            assert_eq!((w.states.steps[1], w.fade.status), (3, FADE_OUT_START));
            w.fade.status = FADED_OUT;
            update(&mut w, s);
            assert_eq!(w.states.steps, [2, 0, 0]);
            for _ in 0..11 {
                assert_eq!(w.states.game_state, GameState::Credits);
                update(&mut w, s);
            }
            assert_eq!(w.states.game_state, GameState::InGame);
        });
    }

    /// On the plane the logo's letters are the font's glyphs at two thirds, measured so.
    #[test]
    fn the_logo_on_the_plane() {
        let mut w = world();
        let data = w.data.clone();
        let mut glyphs = Vec::new();
        lay_plane(&data, &mut w.credits.widths, b"\xD0\xF0\xA0\xA0\xD8", 7, &mut glyphs);
        assert_eq!(glyphs[0].1, [-12.0, 7.0, 12.0, 16.0]);
        assert_eq!(glyphs[1].1[0], 0.0);
        assert_eq!(glyphs[0].0, Rect { x: 2 * 24, y: 3 * 24, width: 18, height: 24 });
    }
}
