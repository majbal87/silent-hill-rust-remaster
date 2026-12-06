// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The X note's picture: what the window shows over the finished picture while the game waits for X (the cross and
//! "Continue") or while X is held to skip (the cross inside a ring that fills, and "Skip"). Made from the owner's rules:
//! the size and place he saved on SH Studio's X Note page (note.txt), the cross the game's own picture of it, the word
//! in the system's font, everything at the window's own pixels.
//!
//! Sizes are in "units": the width of one texel of the game's button, a whole number of window pixels. A unit is a
//! 650th of the window's height (at least 1), times the note's size.

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, VariableFont, point};

/// Which note is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoteKind {
    /// The cross and "Continue".
    Continue,
    /// The cross in its ring and "Skip".
    Skip,
}

/// What the window is asked to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Note {
    pub kind: NoteKind,
    /// The button shown, by its place among the game's 16 (the cross is 14).
    pub button: u8,
    /// How much of the ring is lit, 0 to 255.
    pub fill: u8,
    /// How opaque the whole note is, 0 to 255.
    pub alpha: u8,
}

impl Note {
    pub const CONTINUE: Note = Note { kind: NoteKind::Continue, button: 14, fill: 0, alpha: 255 };

    fn word(self) -> &'static str {
        match self.kind {
            NoteKind::Continue => "Continue",
            NoteKind::Skip => "Skip",
        }
    }
}

// ------------------------------------------------------------------------------------------------- the art

/// A button's picture is this many texels square, and the game keeps its 16 buttons one under another, 16 lines apart,
/// from this column of its picture of them.
const SIDE: usize = 12;
const COLUMN: usize = 116;
const LINES_APART: usize = 16;

/// One button: a colour a texel (None: left clear).
struct Icon([Option<[u8; 3]>; SIDE * SIDE]);

/// The art the notes are made of: the 16 buttons and the word's font.
pub struct Art {
    icons: Vec<Icon>,
    font: Option<FontVec>,
}

impl Art {
    /// The buttons from the game's converted picture of them (`width` x `height` RGBA texels); the system's font.
    pub fn from_picture(width: usize, height: usize, texels: &[u8]) -> Result<Art, String> {
        if width < COLUMN + SIDE || height < LINES_APART * 16 || texels.len() < width * height * 4 {
            return Err("the picture of the buttons is too small".into());
        }
        let icons = (0..16)
            .map(|button| {
                // The game lists them from the shoulder buttons, so the picture's row is the button's place plus 8.
                let top = ((button + 8) % 16) * LINES_APART;
                let mut icon = Icon([None; SIDE * SIDE]);
                for (i, slot) in icon.0.iter_mut().enumerate() {
                    let at = ((top + i / SIDE) * width + COLUMN + i % SIDE) * 4;
                    let t = &texels[at..at + 4];
                    if t[3] != 0 {
                        *slot = Some([t[0], t[1], t[2]]);
                    }
                }
                icon
            })
            .collect();
        Ok(Art { icons, font: load_font() })
    }

    pub fn has_word(&self) -> bool {
        self.font.is_some()
    }
}

/// The system's font, semibold (SF Pro on a Mac); none: the notes are made without their word.
fn load_font() -> Option<FontVec> {
    ["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/HelveticaNeue.ttc"].iter().find_map(|path| {
        let mut font = FontVec::try_from_vec_and_index(std::fs::read(path).ok()?, 0).ok()?;
        font.set_variation(b"wght", 590.0);
        Some(font)
    })
}

// ------------------------------------------------------------------------------------------------- size and place

/// The owner's size and place for the note.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// The size in quarters of the original size (4: as first made, 7: one and three quarters).
    pub quarters: u8,
    /// Where the note sits in the room the window leaves it, across and down: 0 the left or top, 1 the right or bottom.
    pub x: f32,
    pub y: f32,
}

impl Layout {
    pub const TODAY: Layout = Layout { quarters: 4, x: 1.0, y: 1.0 };

    pub fn factor(self) -> f32 {
        self.quarters as f32 / 4.0
    }

    /// From note.txt's lines (`size = 1.75`, `x = 1.0`, `y = 1.0`; `#` lines are notes). What is missing or not a number
    /// stays as first made; what is out of range is brought inside it.
    pub fn parse(text: &str) -> Layout {
        let mut layout = Layout::TODAY;
        let lines = text.lines().filter(|l| !l.trim_start().starts_with('#'));
        for (key, value) in lines.filter_map(|l| l.split_once('=')) {
            let Some(v) = value.trim().parse::<f32>().ok().filter(|v| v.is_finite()) else { continue };
            let share = ((v.clamp(0.0, 1.0)) * 10_000.0).round() / 10_000.0;
            match key.trim() {
                "size" => layout.quarters = (v * 4.0).round().clamp(2.0, 16.0) as u8,
                "x" => layout.x = share,
                "y" => layout.y = share,
                _ => {}
            }
        }
        layout
    }

    /// The unit, in window pixels, for a window `height` lines tall.
    fn unit(self, height: usize) -> usize {
        ((height * self.quarters as usize + 1300) / 2600).max(1)
    }

    /// The note's top left for a window `win` pixels across and down, the note `size` large, a unit `n`: inside a margin
    /// of five units, at the layout's share of the room that leaves. The bottom right corner needs the margin only on
    /// those two sides. None: no room.
    fn corner(self, win: [usize; 2], size: [usize; 2], n: usize) -> Option<[usize; 2]> {
        let margin = 5 * n;
        let room = [0, 1].map(|i| win[i].checked_sub(size[i] + 2 * margin));
        if let [Some(rx), Some(ry)] = room {
            let at = |share: f32, room: usize| margin + (share as f64 * room as f64).round() as usize;
            return Some([at(self.x, rx), at(self.y, ry)]);
        }
        let corner_only = self.x >= 1.0 && self.y >= 1.0;
        let fits = [0, 1].map(|i| size[i] + margin <= win[i]);
        (corner_only && fits[0] && fits[1]).then(|| [win[0] - margin - size[0], win[1] - margin - size[1]])
    }
}

// ------------------------------------------------------------------------------------------------- drawing

/// The note as window pixels: its top left, its size and its texels (premultiplied RGBA bytes, the screen's values).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sprite {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub px: Vec<[u8; 4]>,
}

/// A float picture, premultiplied RGBA 0 to 1.
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Canvas {
        Canvas { w, h, px: vec![[0.0; 4]; w * h] }
    }

    /// `colour` (premultiplied) laid over the texel at (x, y).
    fn lay(&mut self, x: usize, y: usize, colour: [f32; 4]) {
        if x < self.w && y < self.h {
            let under = &mut self.px[y * self.w + x];
            let through = 1.0 - colour[3];
            for k in 0..4 {
                under[k] = colour[k] + under[k] * through;
            }
        }
    }

    /// The button's texels, each `n` pixels square, from (left, top).
    fn button(&mut self, icon: &Icon, n: usize, left: usize, top: usize) {
        for y in 0..SIDE * n {
            for x in 0..SIDE * n {
                if let Some([r, g, b]) = icon.0[(y / n) * SIDE + x / n] {
                    let at = (top + y) * self.w + left + x;
                    if let Some(d) = self.px.get_mut(at) {
                        *d = [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0];
                    }
                }
            }
        }
    }

    /// The ring about (cx, cy), `outer` and `inner` radii: a dark rim under it, the unlit part a dim grey, the lit part
    /// white, filling clockwise from the top.
    fn ring(&mut self, centre: [f32; 2], outer: f32, inner: f32, fill: f32, n: usize) {
        let rim = (n as f32 * 0.5).max(1.0);
        let lit_to = fill * std::f32::consts::TAU;
        // How much of a pixel at distance d lies between radii a and b.
        let between = |d: f32, a: f32, b: f32| (d - a + 0.5).clamp(0.0, 1.0) * (b - d + 0.5).clamp(0.0, 1.0);
        for y in 0..self.h {
            for x in 0..self.w {
                let (dx, dy) = (x as f32 + 0.5 - centre[0], y as f32 + 0.5 - centre[1]);
                let d = (dx * dx + dy * dy).sqrt();
                let shade = between(d, inner - rim, outer + rim);
                if shade <= 0.0 {
                    continue;
                }
                self.lay(x, y, [0.0, 0.0, 0.0, 0.55 * shade]);
                let band = between(d, inner, outer);
                if band <= 0.0 {
                    continue;
                }
                let mut angle = dx.atan2(-dy);
                if angle < 0.0 {
                    angle += std::f32::consts::TAU;
                }
                let (grey, opacity) = if fill > 0.0 && angle <= lit_to { (1.0, 1.0) } else { (0.42, 0.8) };
                let a = opacity * band;
                self.lay(x, y, [grey * a, grey * a, grey * a, a]);
            }
        }
    }
}

/// A word's coverage, 0 to 1 a pixel: its width, height and the line its letters stand on.
struct Word {
    cover: Vec<f32>,
    w: usize,
    h: usize,
    ascent: f32,
    /// How far the capitals rise above the line.
    cap: f32,
}

fn set_word(font: &FontVec, text: &str, size: f32) -> Word {
    let scaled = font.as_scaled(PxScale::from(size));
    let ascent = scaled.ascent();
    let mut pen = 0.0f32;
    let mut before = None;
    let mut glyphs = Vec::new();
    for ch in text.chars() {
        let id = font.glyph_id(ch);
        if let Some(b) = before {
            pen += scaled.kern(b, id);
        }
        glyphs.push(id.with_scale_and_position(size, point(pen, ascent)));
        pen += scaled.h_advance(id);
        before = Some(id);
    }
    let (w, h) = (pen.ceil() as usize + 2, (ascent - scaled.descent()).ceil() as usize + 2);
    let mut cover = vec![0.0f32; w * h];
    for g in glyphs {
        let Some(outline) = font.outline_glyph(g) else { continue };
        let at = outline.px_bounds().min;
        outline.draw(|gx, gy, c| {
            let (x, y) = (at.x as i32 + gx as i32, at.y as i32 + gy as i32);
            if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) {
                let v = &mut cover[y as usize * w + x as usize];
                *v = (*v + c).min(1.0);
            }
        });
    }
    let cap = font
        .outline_glyph(font.glyph_id('C').with_scale_and_position(size, point(0.0, ascent)))
        .map_or(size * 0.7, |o| ascent - o.px_bounds().min.y);
    Word { cover, w, h, ascent, cap }
}

/// The parts of a note that depend only on what it shows and its unit; the ring's fill and the opacity come after.
struct Parts {
    key: (NoteKind, u8, usize),
    base: Canvas,
    /// The ring's centre (the button's), when there is one.
    centre: [f32; 2],
}

/// Makes the notes, keeping what does not change from one to the next.
#[derive(Default)]
pub struct Drawer {
    parts: Option<Parts>,
    last: Option<((Note, usize, usize, Layout), Sprite)>,
}

impl Drawer {
    /// The note for a window `ww` x `wh` pixels at `layout` (None: no room for it).
    pub fn sprite_at(&mut self, note: &Note, ww: usize, wh: usize, layout: Layout, art: &Art) -> Option<&Sprite> {
        let key = (*note, ww, wh, layout);
        if self.last.as_ref().is_some_and(|(k, _)| *k == key) {
            return self.last.as_ref().map(|(_, s)| s);
        }
        let n = layout.unit(wh);
        let parts_key = (note.kind, note.button, n);
        if self.parts.as_ref().is_none_or(|p| p.key != parts_key) {
            self.parts = Some(make_parts(note, n, art));
        }
        let parts = self.parts.as_ref()?;
        let [x, y] = layout.corner([ww, wh], [parts.base.w, parts.base.h], n)?;
        let mut canvas = Canvas { w: parts.base.w, h: parts.base.h, px: parts.base.px.clone() };
        if note.kind == NoteKind::Skip {
            let outer = 7.5 * n as f32;
            canvas.ring(parts.centre, outer, outer - (1.25 * n as f32).max(1.25), note.fill as f32 / 255.0, n);
            put_button(&mut canvas, art, note.button, n, parts.centre);
        }
        let opacity = note.alpha as f32 / 255.0;
        let px = canvas.px.iter().map(|p| p.map(|c| (c * opacity * 255.0 + 0.5).clamp(0.0, 255.0) as u8)).collect();
        self.last = Some((key, Sprite { x, y, w: canvas.w, h: canvas.h, px }));
        self.last.as_ref().map(|(_, s)| s)
    }
}

fn put_button(canvas: &mut Canvas, art: &Art, button: u8, n: usize, centre: [f32; 2]) {
    let Some(icon) = art.icons.get(button as usize & 15) else { return };
    let half = (SIDE * n) as f32 / 2.0;
    canvas.button(icon, n, (centre[0] - half) as usize, (centre[1] - half) as usize);
}

/// The note's fixed parts at unit `n`: the button's box on the left, the word to its right (shadowed), the button itself
/// when there is no ring.
fn make_parts(note: &Note, n: usize, art: &Art) -> Parts {
    let side = 16 * n;
    let shadow = (n / 2).max(1);
    let gap = 3 * n;
    let size = 10.0 * n as f32;
    let word = art.font.as_ref().map(|f| set_word(f, note.word(), size));
    let (word_w, word_h) = word.as_ref().map_or((0, 0), |wd| (wd.w + shadow, wd.h + shadow));
    let w = side + if word_w > 0 { gap + word_w } else { 0 };
    let h = side.max(word_h);
    let centre = [side as f32 / 2.0, h as f32 / 2.0];
    let mut base = Canvas::new(w, h);
    if let Some(wd) = &word {
        // The capitals' middle level with the button's centre.
        let top = (centre[1] - (wd.ascent - wd.cap / 2.0)).round().max(0.0) as usize;
        let left = side + gap;
        // The shadow first, then the letters over it.
        for (offset, grey, opacity) in [(shadow, 0.0f32, 0.8f32), (0, 0.94, 1.0)] {
            for y in 0..wd.h {
                for x in 0..wd.w {
                    let c = wd.cover[y * wd.w + x] * opacity;
                    if c > 0.0 {
                        base.lay(left + x + offset, top + y + offset, [grey * c, grey * c, grey * c, c]);
                    }
                }
            }
        }
    }
    if note.kind == NoteKind::Continue {
        put_button(&mut base, art, note.button, n, centre);
    }
    Parts { key: (note.kind, note.button, n), base, centre }
}
