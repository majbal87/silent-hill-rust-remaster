// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Text (U9a, the facts of gfx/text.rs): strings in the game's 12 x 16 font, each glyph a sprite from the font's
//! atlas tinted by the string's colour.
//!
//! A string is the game's own bytes: glyphs from `'` to `z` (`!` and `&` drawn as `\` and `^`), `_` a space, `\v` a
//! wide space, `\x01` one pixel back, `\n` a new line, 2-7 a colour, 0 its end. Places count from the screen's
//! centre, set from 160 and 112 to the right of and below its top left; a new line starts where the string's place
//! was set. The font (its atlas and each glyph's width) is the converted `font` record, asked for once.

use engine::Services;
use engine::draw2d::{Blend, Canvas, Draw, Picture, Rect, Shape, Tint};
use engine::named::{Field, Named, Record, Visitor};

use std::sync::Arc;

use crate::fade::{at, corners, kinds, overlay};
use crate::{GameData, World};

/// The font's record.
const FONT_RECORD: &str = "font/font";

/// The glyphs: the first's character and the last's; the atlas's glyphs a row; a glyph's box; a line's height.
const FIRST_GLYPH: u8 = b'\'';
const LAST_GLYPH: u8 = b'z';
const PER_ROW: i32 = 21;
const GLYPH_WIDTH: i32 = 12;
const GLYPH_HEIGHT: i32 = 16;
const LINE_HEIGHT: i32 = 16;
/// A half-height glyph: the rows of its picture drawn, and its height on the screen.
const HALF_ROWS: i32 = 15;
const HALF_HEIGHT: i32 = 30;

/// The widths of `_` and of `\v`.
const SPACE: i32 = 6;
const WIDE_SPACE: i32 = 10;

/// The characters drawn with another's glyph: `!` as `\`, `&` as `^`.
const EXCLAMATION: (u8, u8) = (b'!', b'\\');
const AMPERSAND: (u8, u8) = (b'&', b'^');
/// What the `&` advances past its glyph's width.
const AMPERSAND_EXTRA: i32 = 6;

/// The codes: a pixel back, a wide space, a new line, the end.
const BACK: u8 = 1;
const WIDE: u8 = 0x0B;
const NEW_LINE: u8 = b'\n';
const END: u8 = 0;
/// The colour codes' last.
const LAST_COLOUR: u8 = 7;

/// Where places count from: the screen's centre is 160 right of and 112 below the place given.
const CENTRE_X: i32 = 160;
pub(crate) const CENTRE_Y: i32 = 112;
/// The overlay layer strings go to unless set.
const DEFAULT_LAYER: i32 = 6;
/// A place left as it is.
const KEEP: i32 = -1;

/// The most glyphs a string or a number draws.
const STRING_GLYPHS: i32 = 99;
const NUMBER_GLYPHS: i32 = 5;

/// The string colours by number (red, green, blue; 128 the glyph as it is): 7 white; the game's eight, then ours: 8
/// white at half (Version 1's colour for a settings row that does not act now; never a colour code in a string).
pub(crate) const HALF_WHITE: i32 = 8;
const STRING_COLOURS: [[u8; 3]; 9] = [
    [0xA0, 0x80, 0x40],
    [0x20, 0x20, 0x20],
    [0x18, 0x80, 0x28],
    [0x08, 0xB8, 0x60],
    [0x80, 0x00, 0x00],
    [0x18, 0x80, 0x28],
    [0x64, 0x64, 0x64],
    [0x80, 0x80, 0x80],
    [0x40, 0x40, 0x40],
];
const WHITE: usize = 7;
/// A colour value that leaves the glyph as it is.
const UNCHANGED: f32 = 128.0;

/// The font record as the converter writes it.
#[derive(Default)]
struct FontRecord {
    atlas: Atlas,
    per_row: u32,
    glyph_width: u32,
    glyph_height: u32,
    first: u8,
    widths: Vec<u8>,
    exclamation: u8,
    ampersand: u8,
}

/// The font's glyph atlas: texels RGBA8, row by row.
#[derive(Default)]
struct Atlas {
    width: u32,
    height: u32,
    texels: Vec<u8>,
}

impl Named for Atlas {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.width.visit_field("width", v);
        self.height.visit_field("height", v);
        self.texels.visit_field("texels", v);
    }
}

impl Named for FontRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.atlas.visit_field("atlas", v);
        self.per_row.visit_field("per_row", v);
        self.glyph_width.visit_field("glyph_width", v);
        self.glyph_height.visit_field("glyph_height", v);
        self.first.visit_field("first", v);
        self.widths.visit_field("widths", v);
        self.exclamation.visit_field("exclamation", v);
        self.ampersand.visit_field("ampersand", v);
    }
}

impl Record for FontRecord {
    const KIND: &'static str = "font";
}

/// The font's record asked for once; once in, its atlas put on the GPU once and its widths kept.
pub(crate) fn keep_font(w: &mut World, services: &mut Services<'_>) {
    if w.text.font.is_some() {
        return;
    }
    let Some(id) = w.text.font_load else {
        w.text.font_load = Some(services.loads.request::<FontRecord>(FONT_RECORD));
        return;
    };
    if !services.loads.is_done(id) {
        return;
    }
    let Some(record) = services.loads.take::<FontRecord>(id) else {
        return;
    };
    let a = record.atlas;
    if a.texels.len() != a.width as usize * a.height as usize * 4 {
        eprintln!("[text] a font atlas of {} x {} with {} bytes of texels: not used", a.width, a.height, a.texels.len());
        return;
    }
    let texels = a.texels.chunks_exact(4).map(|t| [t[0], t[1], t[2], t[3]]).collect();
    w.text.font = Some(services.textures.add(Picture { width: a.width, height: a.height, texels }));
    w.text.widths = record.widths;
}

/// Sets where strings go, from the screen's top left as the game gives it (-1 keeps that coordinate), and the layer
/// back to the default.
pub(crate) fn set_string_position(w: &mut World, x: i32, y: i32) {
    if x != KEEP {
        w.text.x = x.wrapping_sub(CENTRE_X) as i16 as i32;
        w.text.line_start = w.text.x;
    }
    if y != KEEP {
        w.text.y = y.wrapping_sub(CENTRE_Y) as i16 as i32;
    }
    w.text.layer = DEFAULT_LAYER;
}

/// Sets the overlay layer strings go to.
#[allow(dead_code)]
pub(crate) fn set_string_layer(w: &mut World, layer: i32) {
    w.text.layer = layer;
}

/// Sets the string colour (0-7).
pub(crate) fn set_string_colour(w: &mut World, colour: i32) {
    w.text.colour = colour as i16 as i32;
}

/// The drawn width of glyph `glyph`, from the font record (0 for a glyph it has none for).
pub(crate) fn glyph_width_of(w: &World, glyph: u8) -> i32 {
    w.text.widths.get(glyph as usize).map_or(0, |&n| n as i32)
}

/// The width `text` is drawn at (`draw_glyphs`' advance: `_` a space).
pub(crate) fn string_width(w: &World, text: &str) -> i32 {
    text.bytes()
        .map(|raw| match drawn_as(raw) {
            b'_' => SPACE,
            c if (FIRST_GLYPH..=LAST_GLYPH).contains(&c) => glyph_width_of(w, c - FIRST_GLYPH) + if raw == AMPERSAND.0 { AMPERSAND_EXTRA } else { 0 },
            _ => 0,
        })
        .sum()
}

/// `text` (letters, `_` a space) at three quarters of the font's size (each 12 x 16 glyph over 9 x 12, its advance
/// three quarters), centred on `centre` across, its top at `top`, placed as `set_string_position` places a string, in
/// string colour `colour`: a line smaller than the menus' under them (the title's preparing words). A `MIDDLE_DOT` in
/// it is drawn as `draw_scaled` draws it and counts the full stop's width.
pub(crate) fn draw_small_centred(w: &World, canvas: &mut Canvas, centre: i32, top: i32, colour: i32, text: &str) {
    const SIZE: (i32, i32) = (3, 4);
    let width: i32 = text.split(MIDDLE_DOT as char).map(|part| string_width(w, part)).sum::<i32>() + string_width(w, ".") * text.bytes().filter(|&b| b == MIDDLE_DOT).count() as i32;
    let left = centre - width * SIZE.0 / SIZE.1 / 2;
    draw_scaled(w, canvas, left, top, SIZE, colour, text);
}

/// The character `draw_scaled` draws as a dot between two words: the full stop's glyph raised by this share of the
/// glyph's height (a middle dot; the font has none).
pub(crate) const MIDDLE_DOT: u8 = b'|';
const MIDDLE_DOT_RAISE: (i32, i32) = (1, 3);

/// `text` (letters, `_` a space, `MIDDLE_DOT` a dot at the letters' middle) at `num` / `den` of the font's size (each
/// 12 x 16 glyph over that share of it, its advance that share), its left at `left` and its top at `top`, placed as
/// `set_string_position` places a string, in string colour `colour`.
pub(crate) fn draw_scaled(w: &World, canvas: &mut Canvas, left: i32, top: i32, (num, den): (i32, i32), colour: i32, text: &str) {
    let Some(font) = w.text.font else { return };
    let layer = overlay(w.text.layer);
    let tint = tint(colour);
    let mut advance = 0;
    for raw in text.bytes() {
        let (c, raise) = if raw == MIDDLE_DOT { (b'.', GLYPH_HEIGHT * num / den * MIDDLE_DOT_RAISE.0 / MIDDLE_DOT_RAISE.1) } else { (drawn_as(raw), 0) };
        if c == b'_' {
            advance += SPACE;
        } else if (FIRST_GLYPH..=LAST_GLYPH).contains(&c) {
            let n = (c - FIRST_GLYPH) as i32;
            let src = Rect { x: n % PER_ROW * GLYPH_WIDTH, y: n / PER_ROW * GLYPH_HEIGHT, width: GLYPH_WIDTH, height: GLYPH_HEIGHT };
            let p = at(canvas, left + advance * num / den - CENTRE_X, top - raise - CENTRE_Y);
            canvas.add(Draw {
                layer,
                blend: Blend::Opaque,
                dither: false,
                kind: kinds::TEXT,
                shape: Shape::Picture { tex: font, src, dst: corners(p.x, p.y, GLYPH_WIDTH * num / den, GLYPH_HEIGHT * num / den), tint },
            });
            advance += glyph_width_of(w, c - FIRST_GLYPH) + if raw == AMPERSAND.0 { AMPERSAND_EXTRA } else { 0 };
        }
    }
}

/// The canvas rectangle of `rect` placed as `set_string_position` places a string (from the top left of the game's
/// 320 x 224 screen, whatever the canvas's height).
pub(crate) fn screen_rect(canvas: &Canvas, rect: Rect) -> Rect {
    crate::fade::rect_at(canvas, Rect { x: rect.x - CENTRE_X, y: rect.y - CENTRE_Y, ..rect })
}

/// Draws up to 99 glyphs of `text` where the last string ended.
pub(crate) fn draw_string(w: &mut World, canvas: &mut Canvas, text: &str) {
    draw_glyphs(w, canvas, text.as_bytes(), STRING_GLYPHS);
}

/// `draw_string` of the game's own bytes.
pub(crate) fn draw_text(w: &mut World, canvas: &mut Canvas, text: &[u8]) -> bool {
    draw_glyphs(w, canvas, text, STRING_GLYPHS)
}

/// `draw_text` of up to `length` glyphs.
pub(crate) fn draw_text_up_to(w: &mut World, canvas: &mut Canvas, text: &[u8], length: i32) -> bool {
    draw_glyphs(w, canvas, text, length)
}

/// Draws the number `value` as a string of at most 5 glyphs, a `-` before it when below 0.
pub(crate) fn draw_number(w: &mut World, canvas: &mut Canvas, value: i32) {
    let negative = value < 0;
    let mut value = if negative { value.wrapping_neg() } else { value };
    let mut text = Vec::new();
    while value >= 10 {
        let quotient = value / 10;
        text.push((value - quotient * 10 + b'0' as i32) as u8);
        value = quotient;
    }
    text.push(value.wrapping_add(b'0' as i32) as u8);
    if negative {
        text.push(b'-');
    }
    text.reverse();
    draw_glyphs(w, canvas, &text, NUMBER_GLYPHS);
}

/// The string colour `colour` as a tint (past the table: as it is).
fn tint(colour: i32) -> Tint {
    let [r, g, b] = usize::try_from(colour).ok().and_then(|c| STRING_COLOURS.get(c)).unwrap_or(&STRING_COLOURS[WHITE]);
    Tint { r: *r as f32 / UNCHANGED, g: *g as f32 / UNCHANGED, b: *b as f32 / UNCHANGED }
}

/// A glyph to draw: the glyph, its place from the screen's centre, its tint, and whether in half height.
struct Glyph {
    glyph: u8,
    x: i32,
    y: i32,
    tint: Tint,
    half: bool,
}

/// Draws up to `length` glyphs of `text` (past its bytes: its end) where the last string ended; true if it ended
/// within them. The glyphs are drawn last first, as the game's draws of one layer are; in half height while
/// `w.text.half_height` is on (text.rs:133-134).
fn draw_glyphs(w: &mut World, canvas: &mut Canvas, text: &[u8], length: i32) -> bool {
    let mut x = w.text.x;
    let mut y = w.text.y;
    let mut colour = tint(w.text.colour);
    let layer = overlay(w.text.layer);
    let mut glyphs = Vec::new();
    let mut left = length;
    let mut ended = false;
    let mut s = 0;
    while left > 0 {
        let raw = text.get(s).copied().unwrap_or(END);
        let c = drawn_as(raw);
        if c == b'_' {
            x = x.wrapping_add(SPACE);
        } else if c == WIDE {
            x = x.wrapping_add(WIDE_SPACE);
        } else if c == BACK {
            x = x.wrapping_sub(1);
        } else if (FIRST_GLYPH..=LAST_GLYPH).contains(&c) {
            left -= 1;
            let glyph = c - FIRST_GLYPH;
            glyphs.push(Glyph { glyph, x, y, tint: colour, half: w.text.half_height });
            // The `&` (the font has none; the `^` glyph stands for it, which the game never draws) advances a space
            // more: its ink is 11 wide, its width 8 (Version 1's menus' rule).
            let more = if raw == AMPERSAND.0 { AMPERSAND_EXTRA } else { 0 };
            x = x.wrapping_add(glyph_width_of(w, glyph) + more);
        } else if c == NEW_LINE {
            x = w.text.line_start;
            y = y.wrapping_add(LINE_HEIGHT);
        } else if c > END && c <= LAST_COLOUR {
            colour = tint(c as i32);
            w.text.colour = c as i32;
        } else if c == END {
            ended = true;
            break;
        }
        s += 1;
    }
    emit(w, canvas, layer, &glyphs);
    w.text.x = x as i16 as i32;
    w.text.y = y as i16 as i32;
    ended
}

/// The character `c` is drawn as: `!` as `\`, `&` as `^`.
fn drawn_as(c: u8) -> u8 {
    match c {
        c if c == EXCLAMATION.0 => EXCLAMATION.1,
        c if c == AMPERSAND.0 => AMPERSAND.1,
        c => c,
    }
}

/// Adds `glyphs` to the canvas at `layer`, the last first: each a 12 x 16 sprite of the font's atlas, or in half
/// height its 15 top rows over 12 x 30 at twice its height from the centre (text.rs:150-175).
fn emit(w: &World, canvas: &mut Canvas, layer: u16, glyphs: &[Glyph]) {
    let Some(font) = w.text.font else { return };
    for g in glyphs.iter().rev() {
        let n = g.glyph as i32;
        let (src_height, y, height) =
            if g.half { (HALF_ROWS, g.y.wrapping_mul(2), HALF_HEIGHT) } else { (GLYPH_HEIGHT, g.y, GLYPH_HEIGHT) };
        let src = Rect { x: n % PER_ROW * GLYPH_WIDTH, y: n / PER_ROW * GLYPH_HEIGHT, width: GLYPH_WIDTH, height: src_height };
        let p = at(canvas, g.x, y);
        canvas.add(Draw {
            layer,
            blend: Blend::Opaque,
            dither: false,
            kind: kinds::TEXT,
            shape: Shape::Picture { tex: font, src, dst: corners(p.x, p.y, GLYPH_WIDTH, height), tint: g.tint },
        });
    }
}

// ---- The map messages laid out and drawn (the facts of text.rs:325-650) ----

/// The most lines a map message has.
const MAX_LINES: i32 = 9;
/// The voice kinds: none, streamed (`~J2`).
const NO_VOICE: u8 = 0;
const STREAMED_VOICE: u8 = 3;
/// The overlay layer map messages go to.
const MESSAGE_LAYER: i32 = 6;
/// Where tabbed lines start.
const TABBED_START: i32 = -120;

/// The map messages' codes after `~`.
const MARKER: u8 = b'~';
const CODE_COLOUR: u8 = b'C';
const CODE_ALL: u8 = b'D';
const CODE_END: u8 = b'E';
const CODE_HALF_HEIGHT: u8 = b'H';
const CODE_TIMER: u8 = b'J';
const CODE_PLACE: u8 = b'L';
const CODE_CENTRED: u8 = b'M';
const CODE_NEW_LINE: u8 = b'N';
const CODE_CHOICE: u8 = b'S';
const CODE_TABBED: u8 = b'T';

/// What drawing a map message returns: nothing yet, the string's end, centred or tabbed lines going on, all of it at
/// once; -1 its `~E` end and a choice's count (2, 3, 4 yes or no) where it ends on one.
pub(crate) const NO_CODE: i32 = 0;
const TERMINATED: i32 = 1;
const CENTRED: i32 = 99;
const TABBED: i32 = 88;
pub(crate) const ALL_AT_ONCE: i32 = 400;

/// The disc's misspellings in the map messages, each with its correction: Dahlia's "talisman of Metraton" (meant:
/// Metatron) and the stray apostrophe of "Gotta'_go_find_Cybil!" (the two resort roads' turning-back line).
const MISSPELLINGS: [(&[u8], &[u8]); 2] = [(b"Metraton", b"Metatron"), (b"Gotta'", b"Gotta")];

/// Corrects the disc's misspellings in every map message as the messages are read (a bug of the original fixed; the
/// player's disc and the converted files keep them as written).
pub(crate) fn correct_misspellings(maps: &mut crate::records::maps::Maps) {
    for message in maps.maps.iter_mut().flat_map(|m| m.messages.iter_mut()) {
        for (wrong, right) in MISSPELLINGS {
            while let Some(at) = message.text.windows(wrong.len()).position(|w| w == wrong) {
                message.text.splice(at..at + wrong.len(), right.iter().copied());
            }
        }
    }
}

/// Map message `message` of the running map: the game's bytes (none past the map's messages).
pub(crate) fn message_text<'a>(data: &'a GameData, map: &str, message: i32) -> &'a [u8] {
    usize::try_from(message)
        .ok()
        .and_then(|m| data.maps.map(map).and_then(|record| record.messages.get(m)))
        .map_or(&[], |m| m.text.as_slice())
}

/// Lays out map message `message`: its lines and their widths, its place, whether it has a streamed voice or
/// half-height glyphs (text.rs:410-468).
pub(crate) fn lay_out_message(w: &mut World, message: i32) {
    let data = Arc::clone(&w.data);
    let text = message_text(&data, &w.map.name, message);
    let byte = |i: usize| text.get(i).copied().unwrap_or(END);
    let m = &mut w.events.message;
    m.lines = 1;
    m.voice = NO_VOICE;
    for i in (0..MAX_LINES).rev() {
        *m.width_mut(i) = 0;
    }
    let mut s = 0;
    let mut line = 0;
    while line < MAX_LINES {
        let c = byte(s);
        match c {
            b'\t' | b'\n' | b' ' => s += 1,
            b'_' => {
                s += 1;
                let width = m.width_mut(m.lines.wrapping_sub(1));
                *width = width.wrapping_add(SPACE);
            }
            MARKER => {
                s += 1;
                let code = byte(s);
                s += 1;
                let mut arg = byte(s) as i32 - b'0' as i32;
                match code {
                    CODE_NEW_LINE => {
                        line += 1;
                        m.lines = m.lines.wrapping_add(1);
                    }
                    CODE_END => line = MAX_LINES,
                    CODE_PLACE => m.place = arg as u8,
                    CODE_TIMER => {
                        if arg == 2 {
                            m.voice = STREAMED_VOICE;
                        }
                        while arg != b' ' as i32 && arg != b'\t' as i32 {
                            s += 1;
                            arg = byte(s) as i32;
                        }
                    }
                    CODE_HALF_HEIGHT => w.text.half_height = true,
                    _ => {}
                }
                s += 1;
            }
            END => line = MAX_LINES,
            _ => {
                let glyph = drawn_as(c).wrapping_sub(FIRST_GLYPH);
                let glyph_width = w.text.widths.get(glyph as usize).map_or(0, |&n| n as i32);
                let width = m.width_mut(m.lines.wrapping_sub(1));
                *width = width.wrapping_add(glyph_width);
                s += 1;
            }
        }
    }
}

/// Draws up to `length` glyphs of map message `message` laid out by `lay_out_message`, centred on its longest line
/// at its place, at overlay layer 6; returns the code it ended on (text.rs:486-632).
pub(crate) fn draw_message_text(w: &mut World, canvas: &mut Canvas, message: i32, length: i32) -> i32 {
    let data = Arc::clone(&w.data);
    let text = message_text(&data, &w.map.name, message);
    let byte = |i: usize| text.get(i).copied().unwrap_or(END);
    let mut s = 0;
    let mut length = length;
    let mut code = NO_CODE;
    let layer = overlay(MESSAGE_LAYER);
    let mut colour = tint(w.text.colour);
    let mut glyphs = Vec::new();
    w.text.x = (w.events.message.width(0) >> 1).wrapping_neg() as i16 as i32;
    let lines = w.events.message.lines;
    match w.events.message.place {
        0 => w.text.y = -92,
        1 => w.text.y = (76 - lines.wrapping_sub(1).wrapping_mul(16)) as i16 as i32,
        2 => w.text.y = -60,
        3 => w.text.y = (44 - lines.wrapping_sub(1).wrapping_mul(16)) as i16 as i32,
        4 => w.text.y = (MAX_LINES.wrapping_sub(lines).wrapping_mul(8) - 76) as i16 as i32,
        _ => {}
    }
    let mut longest = w.events.message.width(0);
    let mut i = 0;
    while i < w.events.message.lines {
        longest = longest.max(w.events.message.width(i));
        i += 1;
    }
    w.text.x = (longest >> 1).wrapping_neg() as i16 as i32;
    w.text.line_start = w.text.x;
    let mut x = w.text.line_start;
    let mut y = w.text.y;
    let mut line = 0;
    while line < MAX_LINES {
        let c = drawn_as(byte(s));
        match c {
            b'_' => {
                x = x.wrapping_add(SPACE);
                s += 1;
            }
            b' ' | b'\t' => s += 1,
            MARKER => {
                s += 1;
                let marker = byte(s);
                s += 1;
                let mut arg = byte(s) as i32 - b'0' as i32;
                match marker {
                    CODE_NEW_LINE => {
                        line += 1;
                        x = match code {
                            CENTRED => (w.events.message.width(line) >> 1).wrapping_neg(),
                            TABBED => w.text.line_start,
                            _ => (longest >> 1).wrapping_neg(),
                        };
                        y = y.wrapping_add(LINE_HEIGHT);
                    }
                    CODE_TIMER => {
                        if w.events.message.timer == -1 {
                            s += 2;
                            let mut c = byte(s) as i32;
                            w.events.message.voice = arg.wrapping_add(1) as u8;
                            let (mut value, mut decimals, mut fraction) = (0i32, 0, false);
                            while c != b')' as i32 {
                                if c == b'.' as i32 {
                                    fraction = true;
                                } else {
                                    if fraction {
                                        decimals += 1;
                                    }
                                    value = value.wrapping_mul(10);
                                    value = value.wrapping_sub(b'0' as i32 - c);
                                }
                                s += 1;
                                c = byte(s) as i32;
                            }
                            value = value.wrapping_mul(4096);
                            for _ in 0..decimals {
                                value /= 10;
                            }
                            w.events.message.timer = value;
                            s += 1;
                        } else {
                            while arg != b' ' as i32 && arg != b'\t' as i32 {
                                s += 1;
                                arg = byte(s) as i32;
                            }
                        }
                    }
                    CODE_CENTRED => {
                        code = CENTRED;
                        x = (w.events.message.width(line) >> 1).wrapping_neg();
                    }
                    CODE_TABBED => {
                        code = TABBED;
                        w.text.line_start = TABBED_START;
                        x = TABBED_START;
                    }
                    CODE_COLOUR => {
                        colour = tint(arg);
                        w.text.colour = arg as i16 as i32;
                    }
                    CODE_ALL => length = ALL_AT_ONCE,
                    CODE_END => {
                        code = -1;
                        line = MAX_LINES;
                    }
                    CODE_CHOICE => {
                        code = arg;
                        line = MAX_LINES;
                    }
                    CODE_HALF_HEIGHT => w.text.half_height = true,
                    _ => {}
                }
                s += 1;
            }
            END => {
                code = TERMINATED;
                line = MAX_LINES;
            }
            _ => {
                length -= 1;
                let glyph = c.wrapping_sub(FIRST_GLYPH);
                glyphs.push(Glyph { glyph, x, y, tint: colour, half: w.text.half_height });
                x = x.wrapping_add(w.text.widths.get(glyph as usize).map_or(0, |&n| n as i32));
                s += 1;
                if length <= 0 {
                    emit(w, canvas, layer, &glyphs);
                    return code;
                }
            }
        }
    }
    emit(w, canvas, layer, &glyphs);
    w.text.x = x as i16 as i32;
    w.text.y = y as i16 as i32;
    code
}

/// Back to a one-line message at place 1, tabbed lines from -120, white, full-height glyphs (text.rs:637-646).
pub(crate) fn reset_message(w: &mut World) {
    w.events.message.lines = 1;
    w.events.message.place = 1;
    w.text.line_start = TABBED_START;
    w.text.colour = WHITE as i32;
    w.text.half_height = false;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The disc's two misspellings corrected in every map message as read; the rest of each line kept as written.
    #[test]
    fn the_misspellings_corrected() {
        use crate::records::maps::{Map, Maps, Message};
        let message = |t: &[u8]| Message { text: t.to_vec() };
        let mut maps = Maps {
            kinds: vec![],
            maps: vec![
                Map { messages: vec![message(b"\tGotta'_go_find_Cybil! ~N\n\tNo_time_to_go_back. ~E ")], ..Map::default() },
                Map {
                    messages: vec![
                        message(b"~J1(4.9)\tI_was_shocked_to_realize ~N\n\t\t\tthe_talisman_of_Metraton ~N\n\t\t\twas_being_used. "),
                        message(b"\tGotta_blame_it_on_something. "),
                    ],
                    ..Map::default()
                },
            ],
        };
        correct_misspellings(&mut maps);
        assert_eq!(maps.maps[0].messages[0].text, b"\tGotta_go_find_Cybil! ~N\n\tNo_time_to_go_back. ~E ");
        assert_eq!(
            maps.maps[1].messages[0].text,
            b"~J1(4.9)\tI_was_shocked_to_realize ~N\n\t\t\tthe_talisman_of_Metatron ~N\n\t\t\twas_being_used. "
        );
        assert_eq!(maps.maps[1].messages[1].text, b"\tGotta_blame_it_on_something. ");
    }

    /// The 12 x 16 font's glyph widths from `'` (BODYPROG's table).
    pub(crate) const WIDTHS: [u8; 84] = [
        3, 7, 7, 11, 11, 4, 10, 4, 6, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 4, 4, 10, 11, 10, 8, 13, 12, 12, 12, 13,
        11, 11, 13, 12, 9, 9, 12, 12, 13, 12, 13, 11, 13, 12, 10, 11, 13, 12, 12, 12, 11, 12, 6, 4, 6, 8, 0, 3, 9, 10,
        9, 9, 9, 7, 11, 11, 6, 6, 10, 6, 13, 11, 10, 11, 10, 8, 8, 7, 10, 10, 12, 10, 10, 9,
    ];


    fn world() -> World {
        let mut w = World::default();
        w.text.widths = (0..=(LAST_GLYPH - FIRST_GLYPH)).map(|g| 4 + g % 9).collect();
        w.text.font = Some(engine::draw2d::TexId(1));
        w
    }

    /// Places, codes and the end: a glyph moves on by its width, `_` 6, `\v` 10, `\x01` one back, a new line to the
    /// line's start 16 lower, a colour code kept; the string ends on its 0 or its last byte, or after its glyphs.
    #[test]
    fn places_and_codes() {
        let mut w = world();
        let mut canvas = Canvas::new(crate::FIRST_SCREEN);
        set_string_position(&mut w, 158, 184);
        assert_eq!((w.text.x, w.text.y, w.text.line_start, w.text.layer), (-2, 72, -2, 6));
        let a = glyph_width_of(&w, b'A' - FIRST_GLYPH);
        assert!(draw_text(&mut w, &mut canvas, b"A_\x0bA\x01\x03\nA"));
        assert_eq!((w.text.x, w.text.y, w.text.colour), (-2 + a, 72 + 16, 3));
        set_string_position(&mut w, KEEP, 10);
        assert_eq!((w.text.x, w.text.y), (-2 + a, -102));
        let before = w.text.x;
        assert!(!draw_glyphs(&mut w, &mut canvas, b"AAA", 2), "two glyphs drawn, not ended");
        assert_eq!(w.text.x, before + 2 * a);
        // `!` is drawn with `\`'s glyph.
        let x = w.text.x;
        draw_text(&mut w, &mut canvas, b"!");
        assert_eq!(w.text.x, x + glyph_width_of(&w, b'\\' - FIRST_GLYPH));
    }

    #[test]
    fn numbers() {
        let mut w = world();
        let mut canvas = Canvas::new(crate::FIRST_SCREEN);
        set_string_position(&mut w, 160, 112);
        draw_number(&mut w, &mut canvas, -305);
        let width = |c: u8| glyph_width_of(&w, c - FIRST_GLYPH);
        assert_eq!(w.text.x, width(b'-') + width(b'3') + width(b'0') + width(b'5'));
    }

    #[test]
    fn colours() {
        assert_eq!(tint(7), Tint::NONE);
        assert_eq!(tint(4), Tint { r: 1.0, g: 0.0, b: 0.0 });
        assert_eq!(tint(12), Tint::NONE);
    }

    /// A map message's `~H` sets the half-height switch as it is laid out; its glyphs are drawn 30 high at twice their
    /// place from the centre; the message's reset (and its end) clears the switch.
    #[test]
    fn half_height_code() {
        use crate::events::testing::{map0_s00, world};
        let mut map = map0_s00();
        map.messages = vec![crate::records::maps::Message { text: b"~H AB ~E ".to_vec() }];
        let mut w = world(map);
        w.text.widths = (0..=(LAST_GLYPH - FIRST_GLYPH)).map(|g| 4 + g % 9).collect();
        w.text.font = Some(engine::draw2d::TexId(1));
        reset_message(&mut w);
        lay_out_message(&mut w, 0);
        assert!(w.text.half_height);
        let mut canvas = Canvas::new(crate::FIRST_SCREEN);
        assert_eq!(draw_message_text(&mut w, &mut canvas, 0, ALL_AT_ONCE), -1);
        let draws = canvas.draws();
        assert_eq!(draws.len(), 2);
        // Place 1, one line: y 76 from the centre, drawn at 152 (twice) from the centre, 30 high, the glyph's 15 top rows.
        let Shape::Picture { src, dst, .. } = draws[1].shape else { panic!("a glyph") };
        assert_eq!((src.height, dst[0].y, dst[2].y - dst[0].y), (15, 112 + 152, 30));
        reset_message(&mut w);
        assert!(!w.text.half_height);
        // A string drawn while it is on is in half height too.
        w.text.half_height = true;
        let mut canvas = Canvas::new(crate::FIRST_SCREEN);
        set_string_position(&mut w, 160, 112);
        draw_text(&mut w, &mut canvas, b"A");
        let Shape::Picture { dst, .. } = canvas.draws()[0].shape else { panic!("a glyph") };
        assert_eq!(dst[2].y - dst[0].y, 30);
    }

    /// A message's layout (message 21 of map0_s00): two lines, their widths from the font's, place 1 (from 76 less a
    /// line's 16), centred on the longer line; its timer read on the first frame drawn (2.8 s).
    #[test]
    fn message_layout() {
        use crate::events::testing::{map0_s00, world};
        let mut map = map0_s00();
        map.messages = vec![crate::records::maps::Message { text: b"~J0(2.8)\tCheryl? ~N\n\t\t\tIs_that_Cheryl!? ~E ".to_vec() }];
        let mut w = world(map);
        w.text.widths = WIDTHS.to_vec();
        reset_message(&mut w);
        w.events.message.timer = -1;
        lay_out_message(&mut w, 0);
        let width = |s: &[u8]| {
            s.iter().map(|&c| WIDTHS[(drawn_as(c) - FIRST_GLYPH) as usize] as i32).sum::<i32>()
        };
        let first = width(b"Cheryl?");
        let second = width(b"IsthatCheryl!?") + 2 * SPACE;
        assert_eq!((w.events.message.lines, w.events.message.width(0), w.events.message.width(1)), (2, first, second));
        let mut canvas = Canvas::new(crate::FIRST_SCREEN);
        assert_eq!(draw_message_text(&mut w, &mut canvas, 0, ALL_AT_ONCE), -1);
        assert_eq!((w.events.message.timer, w.events.message.voice), (11468, 1));
        assert_eq!(w.text.line_start, -(second.max(first) >> 1));
        assert_eq!(w.text.y, 76 - 16 + 16, "the second line's y");
    }

}
