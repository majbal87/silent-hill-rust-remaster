// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The readout (the owner, Dec 2: "it could be on one of the black bars, just how much CPU, how much GPU ... like a
//! terminal"; "Just package macmon, it's already good, so use it"; "how Macmon is doing it. I just want you to copy its
//! behavior"): the pictures a second, and at its fuller level macmon's own boxes, in the black bar beside the game's
//! picture. Off unless the Graphics & Music page's row turns it on (engine::window::Readout, the settings' `readout`).
//!
//! macmon (github.com/vladkens/macmon, MIT) is built into the app as a library: its `Sampler` reads the whole Mac's
//! counters without a password, at macmon's own pace (one reading a second). What is shown is what macmon's terminal
//! screen shows, by its rules (its src/app/tui: store.rs, boxes.rs, widgets.rs, theme.rs): a box for each kind of
//! processor core and one for the graphics card (the share of the second, by macmon's frequency-scaled ratio, in its
//! load colour, with the speed in MHz), one for the memory (the share in use, graphed by the memory pressure in its
//! level's colour), and the watts of the processor, the graphics card, the neural engine and the whole Mac (each the
//! mean of the last two readings, as macmon smooths them; the temperatures and the fans where the Mac tells them),
//! each over macmon's moving graph: a bar a reading, the newest on the right, in eighths of a row, green to a third,
//! yellow to two thirds, red above; the watts all green, scaled to the largest bar in sight but at least 2 W (5 W for
//! the whole Mac).
//!
//! Where the game cannot do as macmon does: macmon draws into a terminal, its boxes side by side across a wide
//! screen; the bar is a narrow strip, so the same boxes stand one under another in macmon's order, each as wide as the
//! bar. A box's title there has room for the name and its value alone (macmon's own short title), so what macmon
//! puts after it on a wide box (the MHz, the temperature, the GB in use) goes on the box's bottom border, where
//! macmon puts the fans. The averages and maxima in brackets and the SWAP are left out, as macmon leaves them out of a
//! narrow box. The colours are those of macmon's own published picture (macmon takes the terminal's). The pictures a
//! second are the game's own count (macmon has none), on a line above the boxes.
//!
//! Off, nothing of it exists: no thread, no reading, no picture, and the drawing is today's. On, a thread of its own
//! (`readout`, at the system's utility priority: never ahead of the game's threads) does everything once a second:
//! reads the pictures a second from the pictures' own times (`Rate`: those shown since its last look over the time
//! from the last one then to the last one now, so a steady 120 reads 120 whenever this thread wakes), takes macmon's
//! reading (the fuller level only), draws the small
//! picture at the window's own pixels and puts its texels on the card (gpu::Strip: a buffer of the card's it fills, the
//! texture they go to). The picture's thread only counts its pictures (one add), looks whether a new small picture is
//! there (never waiting for it) and hands it to the renderer, which copies it into its texture with one command and
//! lays it with one draw in the pass that already writes the output (gpu::overlay): nothing of it is drawn, written or
//! let go on the picture's thread. Nothing of it is in the game's picture. Where macmon cannot read this
//! Mac (its sampler is not made, or a reading fails) the fuller level shows the pictures a second alone; one line is
//! logged.
//!
//! Where it sits (the owner, Dec 2: "on the side, so it doesn't interfere with the game"; "in the right not left"): in
//! the black bar right of the picture, from the window's top, the letters sized so the boxes fit the bar. Full screen
//! on a screen wider than 4:3 has the bar. A window has none of its own (the owner: "in windowed mode ... you can put
//! black bars on the sides"), so while the readout is on the app asks its window for the bars its screen's full
//! screen has (platform `WindowAsks::set_side_bars`): the window grows wider into that screen's shape, the picture
//! staying the size and at the place it has, so the bars and the readout are the same share of the picture in a window
//! as in full screen; it goes back when the readout is switched off. The bar is what is beside the picture as it is
//! really laid with the settings in force (gpu::picture `columns`: Screen Scale Sharpest below Native lays it wider
//! than the 4:3), and the window's bars never move or resize the picture (gpu::picture `placed`). Never over the
//! picture (the owner: "it will look wierd"): where no bar holds letters that can be read (a screen no wider than
//! 4:3, a very small window) nothing is drawn, and the rows' help line says so. The letters are sized in points of
//! the screen the window is on now (its pixels a point followed as it moves to another screen).
//!
//! Fixed numbers, ours, in points of the window (the owner sees them before they go in): boxes 16 letters wide (the
//! longest of macmon's short titles, the whole Mac's watts); the letters as large as the bar's width gives 16 of them
//! and the window's height the boxes with 3 rows of graph each, 7 points at least (smaller: nothing drawn); the
//! graphs' rows as many as the height then leaves, 8 at most; 2 points kept to the window's edge and to the picture, 4
//! to the top, 10 to the bottom (a screen's round corners).

//!
//! On Windows the numbers are engine_machine's, not macmon's, and what differs is in readout/windows.rs: the reading taken
//! in, the boxes shown (none for a number the PC does not tell), the letters. The rest is one code for both.

#[cfg(windows)]
mod windows;

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use engine::window::Readout as Level;
use engine::window::Side;
#[cfg(target_os = "macos")]
use ab_glyph::VariableFont;
#[cfg(target_os = "macos")]
use macmon::Sampler;
#[cfg(windows)]
use windows::{Sampler, below_the_game, load_faces, sampler};

/// macmon's pace: one reading a second.
const EVERY: Duration = Duration::from_secs(1);
/// A box's width in letters; its rows of graph, the fewest the letters are sized for and the most it is given.
const COLUMNS: usize = 16;
const GRAPH_ROWS: usize = 3;
const GRAPH_ROWS_MOST: usize = 8;
/// The rows the fuller level stands on with macmon's eight boxes at their fewest rows of graph: its own line, and each
/// box's two borders and graph.
const ROWS_LEAST: usize = 1 + 8 * (2 + GRAPH_ROWS);
/// A row's height, of the letters' size.
const ROW: f32 = 1.3;
/// In points: the letters' size at least (a bar with room for less holds no readout), the room kept to the window's
/// side and top and bottom edges and to the picture.
const LETTERS_LEAST: f32 = 7.0;
const EDGE: f32 = 2.0;
const TOP: f32 = 4.0;
const BOTTOM: f32 = 10.0;
const CLEAR: f32 = 2.0;
/// The readings kept for the graphs (more than a box shows), macmon's count behind a temperature's trend, and its
/// least full height of a watts graph and of the whole Mac's, in mW.
const KEPT: usize = 64;
const TEMPS: usize = 8;
const POWER_FLOOR: u64 = 2000;
const TOTAL_FLOOR: u64 = 5000;

/// macmon's colours (its theme.rs: the terminal's default text, its bright black for borders and lesser text, its
/// green, yellow and red for load), as in macmon's own published picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    Text,
    Dim,
    Green,
    Yellow,
    Red,
}

impl Colour {
    fn rgb(self) -> [f32; 3] {
        let [r, g, b]: [u8; 3] = match self {
            Colour::Text => [205, 214, 244],
            Colour::Dim => [98, 104, 128],
            Colour::Green => [166, 218, 149],
            Colour::Yellow => [238, 212, 159],
            Colour::Red => [237, 135, 150],
        };
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
    }

    /// macmon's load colour for `t` of 0 to 1: green to a third, yellow to two thirds, red above (its `gradient`).
    fn load(t: f64) -> Colour {
        if t.is_nan() || t <= 1.0 / 3.0 {
            Colour::Green
        } else if t <= 2.0 / 3.0 {
            Colour::Yellow
        } else {
            Colour::Red
        }
    }
}

/// One of macmon's boxes as the bar shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// The title: the name (bold) and its value in its colour.
    name: String,
    value: String,
    value_colour: Colour,
    /// On the bottom border, to the right (none: a plain border).
    foot: Option<(String, Colour)>,
    /// The graph: the readings, newest first; the value drawn at full height; every bar in one colour (none: each in
    /// its own load colour).
    bars: Vec<u64>,
    full: u64,
    colour: Option<Colour>,
}

/// A share's history as macmon keeps it (its `RatioSeries`): whole percents, newest first, and the latest ratio.
#[derive(Clone, Debug, Default)]
struct Shares {
    items: Vec<u64>,
    ratio: f64,
    mhz: u32,
}

impl Shares {
    fn push(&mut self, ratio: f32, mhz: u32) {
        self.items.insert(0, (f64::from(ratio) * 100.0).round() as u64);
        self.items.truncate(KEPT);
        self.ratio = f64::from(ratio);
        self.mhz = mhz;
    }

    /// macmon's `freq_box`: `E-CPU 42%` in its load colour over the shares scaled to 100; the MHz where one was read.
    fn panel(&self, name: String) -> Panel {
        Panel {
            name,
            value: format!("{:.0}%", self.ratio * 100.0),
            value_colour: Colour::load(self.ratio),
            foot: (self.mhz > 0).then(|| (format!("@ {} MHz", self.mhz), Colour::Text)),
            bars: self.items.clone(),
            full: 100,
            colour: None,
        }
    }
}

/// Watts as macmon keeps them (its `PowerStore`): mW, newest first, and the value shown, the mean of the last two.
#[derive(Clone, Debug, Default)]
struct Watts {
    items: Vec<u64>,
    shown: f64,
}

impl Watts {
    fn push(&mut self, watts: f32) {
        let value = f64::from(watts);
        let before = self.items.first().map_or(0.0, |&mw| mw as f64 / 1000.0);
        self.items.insert(0, (value * 1000.0) as u64);
        self.items.truncate(KEPT);
        self.shown = if before == 0.0 { value } else { (before + value) / 2.0 };
    }

    /// macmon's `power_box`: `CPU 4.50W` over the watts in the low load colour, scaled to the largest bar in sight but
    /// at least `floor`.
    fn panel(&self, name: &str, floor: u64, foot: Option<(String, Colour)>, columns: usize) -> Panel {
        let top = self.items.iter().take(columns).copied().max().unwrap_or(0).max(floor);
        Panel { name: name.into(), value: format!("{:.2}W", self.shown), value_colour: Colour::Text, foot, bars: self.items.clone(), full: top.max(1), colour: Some(Colour::Green) }
    }
}

/// A temperature as macmon keeps it (its `TempStore`): where the sensor tells none, the trend of the last ones.
#[derive(Clone, Debug, Default)]
struct Degrees {
    items: Vec<f32>,
}

impl Degrees {
    fn push(&mut self, value: Option<f32>) {
        let trend = || {
            if self.items.len() < 2 {
                return None;
            }
            let mut oldest_first = self.items.iter().rev();
            let mut ema = *oldest_first.next()?;
            for &item in oldest_first {
                ema = 0.8 * item + 0.2 * ema;
            }
            Some(ema)
        };
        let Some(value) = value.or_else(trend) else { return };
        self.items.insert(0, value);
        self.items.truncate(TEMPS);
    }

    /// `45°C` in macmon's colour for it (30 °C cool, 100 °C hot).
    fn foot(&self) -> Option<(String, Colour)> {
        let t = *self.items.first()?;
        Some((format!("{t:.0}°C"), Colour::load((f64::from(t) - 30.0) / 70.0)))
    }
}

/// What macmon's screen keeps between readings (its tui's stores).
// (The neural engine's and the chip's watts are the Mac's alone.)
#[cfg_attr(windows, allow(dead_code))]
#[derive(Clone, Debug, Default)]
pub struct Kept {
    /// Each kind of processor core, lowest first, by macmon's label (E, P, S).
    tiers: Vec<(String, Shares)>,
    card: Shares,
    /// The memory: the graph's values (the pressure in percent, else the bytes in use), the bytes in use and in all,
    /// the pressure and its level.
    memory: Vec<u64>,
    used: u64,
    total: u64,
    pressure: Option<(u8, u8)>,
    processor_watts: Watts,
    card_watts: Watts,
    engine_watts: Watts,
    mac_watts: Watts,
    chip_watts: Watts,
    processor_degrees: Degrees,
    card_degrees: Degrees,
    fans: String,
    /// A reading was taken in (`take_reading`).
    taken: bool,
}

impl Kept {
    /// A reading taken in, as macmon's screen takes it.
    #[cfg(target_os = "macos")]
    fn push(&mut self, m: &macmon::Metrics) {
        if self.tiers.len() != m.cpu_tiers.len() {
            self.tiers = m.cpu_tiers.iter().map(|t| (t.label.clone(), Shares::default())).collect();
        }
        for ((_, shares), tier) in self.tiers.iter_mut().zip(&m.cpu_tiers) {
            shares.push(tier.scaled_ratio, tier.freq_mhz);
        }
        self.card.push(m.gpu_scaled_ratio, m.gpu_freq_mhz);
        let mem = &m.memory;
        self.memory.insert(0, mem.pressure_percent.map_or(mem.ram_usage, u64::from));
        self.memory.truncate(KEPT);
        (self.used, self.total) = (mem.ram_usage, mem.ram_total);
        self.pressure = mem.pressure_percent.map(|p| (p, mem.pressure_level.unwrap_or(0)));
        self.processor_watts.push(m.cpu_power);
        self.card_watts.push(m.gpu_power);
        self.engine_watts.push(m.ane_power);
        self.mac_watts.push(m.sys_power);
        self.chip_watts.push(m.chip_power);
        self.processor_degrees.push(m.temp.cpu_temp_avg);
        self.card_degrees.push(m.temp.gpu_temp_avg);
        // macmon's fans' line: `1200 rpm`, `1200/1300 rpm`, `fans off`; nothing on a Mac without fans.
        self.fans = if m.fans.is_empty() {
            String::new()
        } else if m.fans.iter().all(|f| f.rpm == 0) {
            "fans off".into()
        } else {
            format!("{} rpm", m.fans.iter().map(|f| f.rpm.to_string()).collect::<Vec<_>>().join("/"))
        };
    }

    /// macmon's boxes in its order: each kind of core, the graphics card, the memory; then the watts of the processor,
    /// the graphics card, the neural engine and the whole Mac. `columns`: the bars a box shows.
    #[cfg(target_os = "macos")]
    fn panels(&self, columns: usize) -> Vec<Panel> {
        let mut panels: Vec<Panel> = self
            .tiers
            .iter()
            .map(|(label, shares)| shares.panel(if self.tiers.len() == 1 { "CPU".into() } else { format!("{label}-CPU") }))
            .collect();
        panels.push(self.card.panel("GPU".into()));
        // macmon's `ram_box`: the share in use in its load colour; the graph the pressure in its level's colour, or
        // with no pressure told the bytes in use scaled to the Mac's memory.
        let load = if self.total == 0 { 0.0 } else { self.used as f64 / self.total as f64 };
        let (full, colour) = match self.pressure {
            Some((_, level)) => (100, Some(Colour::load(f64::from(level) / 2.0))),
            None => (self.total.max(1), None),
        };
        panels.push(Panel {
            name: "RAM".into(),
            value: format!("{:.0}%", load * 100.0),
            value_colour: Colour::load(load),
            foot: Some((format!("{:.2} GB", self.used as f64 / (1u64 << 30) as f64), Colour::Text)),
            bars: self.memory.clone(),
            full,
            colour,
        });
        panels.push(self.processor_watts.panel("CPU", POWER_FLOOR, self.processor_degrees.foot(), columns));
        panels.push(self.card_watts.panel("GPU", POWER_FLOOR, self.card_degrees.foot(), columns));
        panels.push(self.engine_watts.panel("ANE", POWER_FLOOR, None, columns));
        // macmon's `total_power_box`: the whole Mac where it tells its watts (the newest reading), else the chip's.
        let fans = (!self.fans.is_empty()).then(|| (self.fans.clone(), Colour::Text));
        panels.push(if self.mac_watts.items.first().is_some_and(|&mw| mw > 0) {
            self.mac_watts.panel("Total", TOTAL_FLOOR, fans, columns)
        } else {
            self.chip_watts.panel("Power", TOTAL_FLOOR, fans, columns)
        });
        panels
    }
}

/// The bar's width in pixels on `side` of the picture in a window `size` pixels (`beside`: the columns the game's
/// picture is ever laid on with the settings in force, gpu::picture `columns`).
fn bar(size: [u32; 2], side: Side, beside: [u32; 2]) -> f32 {
    (match side {
        Side::Right => size[0].saturating_sub(beside[1]),
        Side::Left => beside[0].min(size[0]),
    }) as f32
}

/// How the readout stands in a window of `size` pixels, `unit` pixels a point, in the bar on its side of the picture
/// (`beside` as `bar`; `advance`: a letter's width in pixels at a size): the letters' size and a letter's cell in
/// pixels. None where the bar has no room for letters that can be read (`LETTERS_LEAST`): nothing is drawn there,
/// never over the picture.
fn place(size: [u32; 2], unit: f32, side: Side, beside: [u32; 2], advance: impl Fn(f32) -> f32) -> Option<(f32, usize)> {
    // As large as the bar allows (the owner, Dec 2: "in full screen it's a little bit small"): the bar's whole width
    // for the boxes' columns, the window's height for their rows at their fewest rows of graph.
    let room = bar(size, side, beside) - (EDGE + CLEAR) * unit;
    let down = (size[1] as f32 - (TOP + BOTTOM) * unit) / ROWS_LEAST as f32 / ROW;
    let mut letters = (room / COLUMNS as f32 / advance(1.0).max(0.001)).min(down).floor();
    // (A cell is whole pixels: where its rounding takes the boxes past the bar's room, the next size down.)
    loop {
        if !(letters >= LETTERS_LEAST * unit) {
            return None;
        }
        let column = advance(letters).round().max(1.0) as usize;
        if (COLUMNS * column) as f32 <= room {
            return Some((letters, column));
        }
        letters -= 1.0;
    }
}

/// The top left of the readout in a window of `size` pixels, its boxes `w` pixels wide: from the window's top, in the
/// middle of the bar on its side of the picture.
fn top_left(size: [u32; 2], unit: f32, w: usize, side: Side, beside: [u32; 2]) -> [u32; 2] {
    let bar = bar(size, side, beside);
    let from = match side {
        Side::Right => size[0] as f32 - bar,
        Side::Left => 0.0,
    };
    [(from + ((bar - w as f32) / 2.0).round()).max(0.0) as u32, (TOP * unit) as u32]
}

/// The small picture being drawn: premultiplied RGBA in the screen's values, on a grid of letters' cells.
struct Sheet {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
    /// A cell's width and a row's height in pixels, the letters' size and their line in a row, a line's thickness.
    column: usize,
    row: usize,
    letters: f32,
    ascent: f32,
    thick: f32,
}

impl Sheet {
    /// `colour` laid over the pixel at `cover` (0 to 1).
    fn lay(&mut self, x: i32, y: i32, colour: Colour, cover: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h || cover <= 0.0 {
            return;
        }
        let c = cover.min(1.0);
        let [r, g, b] = colour.rgb();
        let p = &mut self.px[y as usize * self.w + x as usize];
        *p = [r * c + p[0] * (1.0 - c), g * c + p[1] * (1.0 - c), b * c + p[2] * (1.0 - c), c + p[3] * (1.0 - c)];
    }

    /// The pixels from (x0, y0) to (x1, y1), in part pixels at the edges.
    fn fill(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, colour: Colour) {
        for y in y0.floor() as i32..y1.ceil() as i32 {
            for x in x0.floor() as i32..x1.ceil() as i32 {
                let across = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).clamp(0.0, 1.0);
                let down = (y1.min(y as f32 + 1.0) - y0.max(y as f32)).clamp(0.0, 1.0);
                self.lay(x, y, colour, across * down);
            }
        }
    }

    /// `text` from cell `cell` of row `row`, each letter in its own cell; the cells written.
    fn text(&mut self, font: &FontVec, text: &str, cell: usize, row: usize, colour: Colour) -> usize {
        let mut cells = 0;
        for (i, ch) in text.chars().enumerate() {
            cells = i + 1;
            let at = point(((cell + i) * self.column) as f32, (row * self.row) as f32 + self.ascent);
            let Some(outline) = font.outline_glyph(font.glyph_id(ch).with_scale_and_position(self.letters, at)) else { continue };
            let min = outline.px_bounds().min;
            let mut dots = Vec::new();
            outline.draw(|gx, gy, c| dots.push((min.x as i32 + gx as i32, min.y as i32 + gy as i32, c)));
            for (x, y, c) in dots {
                self.lay(x, y, colour, c);
            }
        }
        cells
    }

    /// The middle of cell `cell` across, of row `row` down.
    fn middle(&self, cell: usize, row: usize) -> (f32, f32) {
        ((cell * self.column) as f32 + self.column as f32 / 2.0, (row * self.row) as f32 + self.row as f32 / 2.0)
    }

    /// A border's line along row `row` through the middles of cells `from` to `to` (not past either end's middle).
    fn across(&mut self, from: f32, to: f32, row: usize) {
        let y = self.middle(0, row).1;
        self.fill(from, y - self.thick / 2.0, to, y + self.thick / 2.0, Colour::Dim);
    }

    /// A box's border round cells 0 to `COLUMNS` - 1 of rows `top` to `bottom`: macmon's rounded one, its lines through
    /// the cells' middles, left open on the top row over cells `title` and on the bottom row over cells `foot`.
    fn border(&mut self, top: usize, bottom: usize, title: std::ops::Range<usize>, foot: std::ops::Range<usize>) {
        let (left, up) = self.middle(0, top);
        let (right, down) = self.middle(COLUMNS - 1, bottom);
        let round = (self.column as f32 / 2.0).min(self.row as f32 / 2.0);
        let half = self.thick / 2.0;
        // The corners: a quarter ring each, about a centre `round` in from the corner.
        for (cx, cy, sx, sy) in [(left + round, up + round, -1.0, -1.0), (right - round, up + round, 1.0, -1.0), (left + round, down - round, -1.0, 1.0), (right - round, down - round, 1.0, 1.0f32)] {
            let (x0, x1) = if sx < 0.0 { (cx - round - 1.0, cx) } else { (cx, cx + round + 1.0) };
            let (y0, y1) = if sy < 0.0 { (cy - round - 1.0, cy) } else { (cy, cy + round + 1.0) };
            for y in y0.floor() as i32..y1.ceil() as i32 {
                for x in x0.floor() as i32..x1.ceil() as i32 {
                    let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                    if dx * sx < 0.0 || dy * sy < 0.0 {
                        continue;
                    }
                    let off = ((dx * dx + dy * dy).sqrt() - round).abs();
                    self.lay(x, y, Colour::Dim, (half + 0.5 - off).clamp(0.0, 1.0));
                }
            }
        }
        self.fill(left - half, up + round, left + half, down - round, Colour::Dim);
        self.fill(right - half, up + round, right + half, down - round, Colour::Dim);
        // The top and bottom lines, open where the title and the foot stand.
        for (row, open) in [(top, title), (bottom, foot)] {
            let (a, b) = ((open.start * self.column) as f32, (open.end * self.column) as f32);
            if open.is_empty() {
                self.across(left + round, right - round, row);
            } else {
                self.across(left + round, a.max(left + round), row);
                self.across(b.min(right - round), right - round, row);
            }
        }
    }

    /// macmon's graph (its widgets.rs `Graph`) in cells `from` on of rows `top` on, `rows` rows of `columns` cells: a
    /// bar a reading, the newest on the right, each its cell wide, growing from the bottom in eighths of a row; a
    /// reading above nothing shows an eighth at least; each in its own load colour, or all in `colour`.
    fn graph(&mut self, panel: &Panel, from: usize, top: usize, columns: usize, rows: usize) {
        let levels = (rows * 8) as u128;
        let full = panel.full.max(1);
        let bottom = ((top + rows) * self.row) as f32;
        for (i, &value) in panel.bars.iter().take(columns).enumerate() {
            if value == 0 {
                continue;
            }
            let level = (u128::from(value) * levels).div_ceil(u128::from(full)).min(levels) as f32;
            let colour = panel.colour.unwrap_or_else(|| Colour::load(value as f64 / full as f64));
            let x = ((from + columns - 1 - i) * self.column) as f32;
            self.fill(x, bottom - level * self.row as f32 / 8.0, x + self.column as f32, bottom, colour);
        }
    }
}

/// The two faces of the readout's letters: plain, and bold for the names.
pub struct Faces {
    plain: FontVec,
    bold: FontVec,
}

/// A system font of even columns (SF Mono on a Mac, else Menlo or Monaco); none: no readout.
#[cfg(target_os = "macos")]
fn load_faces() -> Option<Faces> {
    let face = |weight: f32| {
        ["/System/Library/Fonts/SFNSMono.ttf", "/System/Library/Fonts/Menlo.ttc", "/System/Library/Fonts/Monaco.ttf"].iter().find_map(|path| {
            let mut font = FontVec::try_from_vec_and_index(std::fs::read(path).ok()?, 0).ok()?;
            font.set_variation(b"wght", weight);
            Some(font)
        })
    };
    Some(Faces { plain: face(450.0)?, bold: face(700.0)? })
}

/// The readout's small picture for `level` in a window of `size` pixels (`unit` a point), in the bar on `side` of the
/// picture laid on the columns `beside` (`bar`): the pictures a second on its line, and under it at the fuller level
/// macmon's boxes as kept (none: macmon reads nothing here). None where the bar has no room for it (`place`).
#[allow(clippy::too_many_arguments)]
fn picture(faces: &Faces, level: Level, side: Side, size: [u32; 2], unit: f32, beside: [u32; 2], pictures: Option<u32>, kept: Option<&Kept>) -> Option<gpu::Overlay> {
    let zero = faces.plain.glyph_id('0');
    let (letters, column) = place(size, unit, side, beside, |letters| faces.plain.as_scaled(PxScale::from(letters)).h_advance(zero))?;
    let top = (TOP * unit) as u32;
    let scaled = faces.plain.as_scaled(PxScale::from(letters));
    let row = (letters * ROW).round().max(1.0) as usize;
    let panels = kept.filter(|_| level == Level::Full).map(|k| k.panels(COLUMNS - 2)).unwrap_or_default();
    // The graph's rows: as many as the window's height leaves each box (macmon's boxes share their screen's height).
    let rows_fit = (size[1].saturating_sub(top + (BOTTOM * unit) as u32) as usize / row).saturating_sub(1);
    let graph_rows = if panels.is_empty() { 0 } else { (rows_fit / panels.len()).saturating_sub(2).clamp(1, GRAPH_ROWS_MOST) };
    let frame_rate = format!(" {}", pictures.map_or("--".into(), |p| p.to_string()));
    let cells = if panels.is_empty() { 3 + frame_rate.len().max(4) } else { COLUMNS };
    let (w, h) = (cells * column, row + panels.len() * (graph_rows + 2) * row);
    let thick = (unit / 2.0).round().max(1.0);
    let mut sheet = Sheet { w, h, px: vec![[0.0; 4]; w * h], column, row, letters, ascent: ((row as f32 - letters) / 2.0 + scaled.ascent()).round(), thick };
    let name = sheet.text(&faces.bold, "FPS", 0, 0, Colour::Text);
    sheet.text(&faces.plain, &frame_rate, name, 0, Colour::Text);
    for (i, panel) in panels.iter().enumerate() {
        let top = 1 + i * (graph_rows + 2);
        let bottom = top + graph_rows + 1;
        // The title from the second cell, a blank each side; a name too long is cut, as macmon cuts it.
        let room = COLUMNS - 4;
        let name: String = panel.name.chars().take(room).collect();
        let value: String = format!(" {}", panel.value).chars().take(room - name.len().min(room)).collect();
        let title = 1..1 + name.len() + value.len() + 2;
        // (What does not fit the bottom border is left out whole, never cut, as macmon leaves out a hint.)
        let foot_text = panel.foot.as_ref().filter(|(text, _)| text.chars().count() <= room);
        let foot_cells = foot_text.map_or(0, |(text, _)| text.chars().count() + 2);
        let foot = COLUMNS - 1 - foot_cells..if foot_cells == 0 { COLUMNS - 1 - foot_cells } else { COLUMNS - 1 };
        sheet.border(top, bottom, title.clone(), foot.clone());
        let after = sheet.text(&faces.bold, &name, title.start + 1, top, Colour::Text);
        sheet.text(&faces.plain, &value, title.start + 1 + after, top, panel.value_colour);
        if let Some((text, colour)) = foot_text {
            sheet.text(&faces.plain, text, foot.start + 1, bottom, *colour);
        }
        sheet.graph(panel, 1, top + 1, COLUMNS - 2, graph_rows);
    }
    let rgba = sheet.px.iter().flat_map(|p| p.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)).collect();
    // (The frame rate alone stands where the boxes' left edge would.)
    let at = top_left(size, unit, COLUMNS * column, side, beside);
    Some(gpu::Overlay { x: at[0], y: at[1], w: w as u32, h: h as u32, rgba: Arc::new(rgba) })
}

/// Readings to look at the readout with (a check's picture of it, the same every run): a Mac of two kinds of cores
/// in the middle of a game, its last 14 seconds.
pub fn example() -> (u32, Kept) {
    let mut kept = Kept { tiers: vec![("E".into(), Shares::default()), ("P".into(), Shares::default())], ..Kept::default() };
    for i in 0..14u32 {
        // (A made-up wave, whole numbers only.)
        let wave = |base: u32, swing: u32, pace: u32| base + (i * pace + i * i % 7) % swing;
        kept.tiers[0].1.push(wave(20, 30, 5) as f32 / 100.0, 1300 + wave(0, 400, 37));
        kept.tiers[1].1.push(wave(8, 14, 3) as f32 / 100.0, 2400 + wave(0, 900, 61));
        kept.card.push(wave(28, 16, 4) as f32 / 100.0, 520 + wave(0, 280, 23));
        kept.memory.insert(0, u64::from(wave(38, 6, 1)));
        (kept.used, kept.total) = (158 << 26, 24 << 30);
        kept.pressure = Some((40, 0));
        kept.processor_watts.push(wave(180, 90, 13) as f32 / 100.0);
        kept.card_watts.push(wave(260, 140, 17) as f32 / 100.0);
        kept.engine_watts.push(0.0);
        kept.mac_watts.push(wave(1150, 300, 29) as f32 / 100.0);
        kept.chip_watts.push(wave(520, 200, 19) as f32 / 100.0);
        kept.processor_degrees.push(Some(52.0 + wave(0, 4, 1) as f32));
        kept.card_degrees.push(Some(48.0 + wave(0, 3, 1) as f32));
    }
    kept.fans = "fans off".into();
    (120, kept)
}

/// A readout with readings given, not taken (a check's picture of it: the same every run), on the card of `device`,
/// beside a picture laid on the columns `beside` (`bar`).
#[allow(clippy::too_many_arguments)]
pub fn still(level: Level, side: Side, size: [u32; 2], unit: f32, beside: [u32; 2], pictures: u32, kept: &Kept, device: &wgpu::Device) -> Option<gpu::Strip> {
    if level == Level::Off {
        return None;
    }
    let faces = load_faces()?;
    let p = picture(&faces, level, side, size, unit, beside, Some(pictures), Some(kept))?;
    gpu::Strip::new(device, [p.x, p.y, p.w, p.h], &p.rgba, None)
}

/// The bits of the pictures' count in the number the two threads share (`word`); the time stands above them.
const COUNT_BITS: u32 = 24;

/// The pictures counted so far and the time the last one is shown at (the window's own time for it), as one number:
/// the picture's thread writes it whole and the readout's reads it whole (two numbers read apart could be of two
/// pictures). The count's low bits, the time in microseconds above them (both go round; only differences are read).
fn word(count: u64, at: Duration) -> u64 {
    (at.as_micros() as u64) << COUNT_BITS | count & ((1 << COUNT_BITS) - 1)
}

/// The pictures a second by the pictures' own times: those shown since the last look, over the time from the last one
/// shown then to the last one shown now. A steady 120 reads 120 whenever the readout's thread wakes (counted over that
/// thread's own wakings, a second a little short or long read 119 and 121).
#[derive(Clone, Copy, Debug)]
struct Rate {
    /// The pictures' `word` at the last look.
    word: u64,
}

impl Rate {
    /// A look at the pictures' `word` now, `since` after the last look by this thread's own clock: the pictures a
    /// second since then. No picture since: 0, and the next count starts from this look.
    fn look(&mut self, word: u64, since: Duration) -> u32 {
        let pictures = word.wrapping_sub(self.word) & ((1 << COUNT_BITS) - 1);
        let times = u64::MAX >> COUNT_BITS;
        if pictures == 0 {
            let now = (self.word >> COUNT_BITS).wrapping_add(since.as_micros() as u64) & times;
            self.word = now << COUNT_BITS | self.word & ((1 << COUNT_BITS) - 1);
            return 0;
        }
        let shown = (word >> COUNT_BITS).wrapping_sub(self.word >> COUNT_BITS) & times;
        self.word = word;
        // (Pictures whose times stand still: over this thread's own time.)
        let micros = if shown == 0 { since.as_micros() as u64 } else { shown };
        if micros == 0 { 0 } else { (pictures as f64 * 1e6 / micros as f64).round() as u32 }
    }
}

/// What the readout's thread is told: the level with its side (`place_of`), the window's pixels, its pixels a point
/// (the bits), the columns the picture is laid on.
type Told = (u8, u64, u32, u64);

/// Two numbers of pixels as one.
fn pair(v: [u32; 2]) -> u64 {
    u64::from(v[0]) << 32 | u64::from(v[1])
}

/// What the picture's thread and the readout's thread share.
struct Shared {
    /// The pictures shown so far and the last one's time (`word`: the picture's thread writes; the readout's reads).
    pictures: AtomicU64,
    /// The level asked (`Level`'s place in its row; 0: off, the thread ends) with its side (16 more: left), the
    /// window's pixels and pixels a point, the columns the picture is laid on.
    level: AtomicU8,
    size: AtomicU64,
    unit: AtomicU32,
    beside: AtomicU64,
    /// The thread has ended (its level went off, or it has no font).
    ended: AtomicBool,
    /// What the newest small picture was made for, and it on the card (none: the bar has no room for it).
    made: Mutex<Option<(Told, Option<gpu::Strip>)>>,
}

/// The window's readout: the picture's thread's side.
pub struct Readout {
    /// The card the small pictures are put on (its thread's).
    device: wgpu::Device,
    shared: Option<(Arc<Shared>, std::thread::Thread)>,
    /// What the thread was last told, and the small picture last taken with what it was made for (none: no room).
    told: Told,
    shown: Option<(Told, Option<gpu::Strip>)>,
    /// The pictures counted since the thread started, and whether it last found room beside the picture.
    count: u64,
    room: bool,
}

/// A level and its side as one number (`Shared::level`): the level's place in its row, 16 more on the left.
fn place_of(level: Level, side: Side) -> u8 {
    let level = Level::ALL.iter().position(|&l| l == level).unwrap_or(0) as u8;
    if level != 0 && side == Side::Left { level + 16 } else { level }
}

/// The level and side of `place_of`'s number.
fn asked_of(told: u8) -> (Level, Side) {
    (Level::ALL[usize::from(told % 16).min(Level::ALL.len() - 1)], if told >= 16 { Side::Left } else { Side::Right })
}

impl Readout {
    /// Its small pictures put on the card of `device`. Nothing is started.
    pub fn new(device: wgpu::Device) -> Readout {
        Readout { device, shared: None, told: (0, 0, 0, 0), shown: None, count: 0, room: true }
    }

    /// Once for each picture shown, on the picture's thread: the readout to lay over a picture of `size` pixels at
    /// `level`, in the bar on `side` of the picture, which is laid on the columns `beside` (`bar`), on a screen of
    /// `unit` pixels a point now, the picture shown at `at` (the window's time for it). None: off, none drawn yet, or
    /// no room beside the picture. Off with no thread: one comparison. Never waits.
    pub fn shown(&mut self, level: Level, side: Side, size: [u32; 2], unit: f32, beside: [u32; 2], at: Duration) -> Option<gpu::Strip> {
        if level == Level::Off {
            if let Some((shared, thread)) = self.shared.take() {
                shared.level.store(0, Ordering::Release);
                thread.unpark();
                self.told = (0, 0, 0, 0);
                self.shown = None;
                self.room = true;
            }
            return None;
        }
        let told: Told = (place_of(level, side), pair(size), unit.max(1.0).to_bits(), pair(beside));
        if self.shared.as_ref().is_some_and(|(s, _)| s.ended.load(Ordering::Acquire)) {
            // (Ended on its own: no font on this Mac. Not started again until the row is switched.)
            return None;
        }
        if self.shared.is_none() {
            self.count = 0;
            let shared = Arc::new(Shared {
                pictures: AtomicU64::new(word(0, at)),
                level: AtomicU8::new(told.0),
                size: AtomicU64::new(told.1),
                unit: AtomicU32::new(told.2),
                beside: AtomicU64::new(told.3),
                ended: AtomicBool::new(false),
                made: Mutex::new(None),
            });
            let (theirs, device) = (shared.clone(), self.device.clone());
            match std::thread::Builder::new().name("readout".into()).spawn(move || run(&theirs, &device)) {
                Ok(handle) => self.shared = Some((shared, handle.thread().clone())),
                Err(e) => {
                    eprintln!("[readout] no thread ({e}): no readout");
                    shared.ended.store(true, Ordering::Release);
                    self.shared = Some((shared, std::thread::current()));
                    return None;
                }
            }
            self.told = told;
        }
        let (shared, thread) = self.shared.as_ref().expect("just started");
        self.count += 1;
        shared.pictures.store(word(self.count, at), Ordering::Release);
        if self.told != told {
            self.told = told;
            shared.level.store(told.0, Ordering::Release);
            shared.size.store(told.1, Ordering::Release);
            shared.unit.store(told.2, Ordering::Release);
            shared.beside.store(told.3, Ordering::Release);
            thread.unpark();
        }
        // The small picture made for what is told now taken; one made for what was told before is left there, for when
        // that is told again (a picture of the size before coming between two of the new one): the thread draws again
        // only when what it reads changes.
        if let Ok(mut made) = shared.made.try_lock()
            && made.as_ref().is_some_and(|(made_for, _)| *made_for == told)
            && let Some(taken) = made.take()
        {
            self.room = taken.1.is_some();
            self.shown = Some(taken);
        }
        // (The readout for another level, size, screen or place of the picture is never shown.)
        self.shown.as_ref().filter(|(made_for, _)| *made_for == told).and_then(|(_, picture)| picture.clone())
    }

    /// Whether the readout is on and its thread found no room for it beside the picture (nothing of it is drawn; the
    /// rows' help line says so).
    pub fn no_room(&self) -> bool {
        self.shared.is_some() && !self.room
    }
}

impl Drop for Readout {
    fn drop(&mut self) {
        if let Some((shared, thread)) = self.shared.take() {
            shared.level.store(0, Ordering::Release);
            thread.unpark();
        }
    }
}

/// macmon's sampler made, or none where it cannot read this Mac (said once). Its own panics are kept in.
#[cfg(target_os = "macos")]
fn sampler() -> Option<macmon::Sampler> {
    match std::panic::catch_unwind(macmon::Sampler::new) {
        Ok(Ok(sampler)) => Some(sampler),
        Ok(Err(e)) => {
            eprintln!("[readout] macmon reads nothing on this Mac ({e}): the pictures a second alone");
            None
        }
        Err(_) => {
            eprintln!("[readout] macmon reads nothing on this Mac: the pictures a second alone");
            None
        }
    }
}

/// The readout's thread: until its level goes off, once a second the pictures counted and (the fuller level) macmon's
/// reading taken, and the small picture drawn again when any of it or the window changed, and put on the card of
/// `device`.
fn run(shared: &Shared, device: &wgpu::Device) {
    below_the_game();
    let Some(faces) = load_faces() else {
        eprintln!("[readout] no system font of even columns found: no readout");
        shared.ended.store(true, Ordering::Release);
        return;
    };
    // macmon's sampler and what its screen keeps: made when the fuller level is first asked, let go when it is left;
    // none after it failed.
    let mut reads: Option<Option<(Sampler, Kept)>> = None;
    let mut readings = 0u64;
    let mut pictures = None;
    let mut rate = Rate { word: shared.pictures.load(Ordering::Acquire) };
    let mut looked = Instant::now();
    let mut next = Instant::now() + EVERY;
    let mut drawn = None;
    // Where it stands, said when it changes (none: no room beside the picture).
    let mut said: Option<Option<[u32; 3]>> = None;
    // The last two small pictures handed over: the picture's thread lets go of one when the next comes, and the last of
    // it is let go here, a second later, never on the picture's thread.
    let mut sent: std::collections::VecDeque<gpu::Strip> = std::collections::VecDeque::with_capacity(3);
    loop {
        let (level, side) = asked_of(shared.level.load(Ordering::Acquire));
        if level == Level::Off {
            break;
        }
        let size = shared.size.load(Ordering::Acquire);
        let unit = shared.unit.load(Ordering::Acquire);
        let beside = shared.beside.load(Ordering::Acquire);
        if level != Level::Full {
            reads = None;
        }
        let now = Instant::now();
        if now >= next {
            pictures = Some(rate.look(shared.pictures.load(Ordering::Acquire), now.duration_since(looked)));
            looked = now;
            if let Some(Some(_)) = &reads {
                take_reading(&mut reads, |sampler| sampler.get_metrics_now(), Kept::push);
                readings += 1;
            }
            next = (next + EVERY).max(now);
        }
        let key = (level, side, size, unit, beside, pictures, readings);
        if drawn != Some(key) {
            drawn = Some(key);
            let kept = reads.as_ref().and_then(|r| r.as_ref()).map(|(_, kept)| kept);
            let pixels = |v: u64| [(v >> 32) as u32, v as u32];
            // (None: the bar has no room for it. Said too, so the picture's thread shows none and the rows say so.)
            let strip = picture(&faces, level, side, pixels(size), f32::from_bits(unit), pixels(beside), pictures, kept)
                .and_then(|p| gpu::Strip::new(device, [p.x, p.y, p.w, p.h], &p.rgba, sent.back()));
            let stands = strip.as_ref().map(|s| [s.x, s.x + s.w, unit]);
            if said != Some(stands) {
                said = Some(stands);
                let [w, h] = pixels(size);
                let [left, right] = pixels(beside);
                match stands {
                    Some([from, to, _]) => eprintln!("[readout] on columns {from}..{to} of the window's {w}x{h} pixels, {} pixels a point; the picture on {left}..{right}", f32::from_bits(unit)),
                    None => eprintln!("[readout] no room beside the picture (on columns {left}..{right} of the window's {w}x{h} pixels, {} pixels a point): nothing drawn", f32::from_bits(unit)),
                }
            }
            if let Ok(mut made) = shared.made.lock() {
                *made = Some(((place_of(level, side), size, unit, beside), strip.clone()));
            }
            if let Some(strip) = strip {
                sent.push_back(strip);
                if sent.len() > 2 {
                    sent.pop_front();
                }
            }
        }
        if level == Level::Full && reads.is_none() {
            // (After the first picture of the level: making it takes its time. The first second starts once it is
            // made, as macmon's first interval; its boxes stand empty until then, as macmon's.)
            reads = Some(sampler().map(|s| (s, Kept::default())));
            readings += 1;
            next = Instant::now() + EVERY;
            rate = Rate { word: shared.pictures.load(Ordering::Acquire) };
            looked = Instant::now();
            continue;
        }
        std::thread::park_timeout(next.saturating_duration_since(Instant::now()));
    }
    shared.ended.store(true, Ordering::Release);
}

/// A second's reading of macmon (`read`, from its sampler) taken into what its screen keeps (`push`), `reads` as `run`
/// holds it. A reading macmon cannot take is none this second once one was taken; with none taken yet, macmon cannot
/// read this Mac: the sampler let go and the fuller level the pictures a second alone, said once (the module's rule).
/// A panic of its own: no more readings.
fn take_reading<S, M, E: std::fmt::Display>(reads: &mut Option<Option<(S, Kept)>>, read: impl FnOnce(&mut S) -> Result<M, E>, push: impl FnOnce(&mut Kept, &M)) {
    let Some(Some((sampler, kept))) = reads else { return };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read(sampler))) {
        Ok(Ok(m)) => {
            push(kept, &m);
            kept.taken = true;
        }
        Ok(Err(e)) if !kept.taken => {
            eprintln!("[readout] macmon reads nothing on this Mac ({e}): the pictures a second alone");
            *reads = Some(None);
        }
        Ok(Err(_)) => {}
        Err(_) => *reads = Some(None),
    }
}

/// This thread at the system's utility priority: its work never runs ahead of the game's threads.
#[cfg(target_os = "macos")]
fn below_the_game() {
    // SAFETY: sets this thread's own class; no pointers.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where macmon cannot read this Mac (its readings fail from the first), the fuller level shows the pictures a second
    /// alone, not boxes of zeros; a reading that fails once readings were taken is none that second, the boxes kept.
    #[test]
    fn a_mac_macmon_never_reads_shows_the_pictures_a_second_alone() {
        let fails = |_: &mut ()| Err::<(), _>("Invalid energy unit");
        let mut reads = Some(Some(((), Kept::default())));
        take_reading(&mut reads, fails, |_, _| {});
        assert!(matches!(reads, Some(None)), "no reading ever taken: macmon reads nothing here, the pictures a second alone");
        let mut reads = Some(Some(((), Kept::default())));
        take_reading(&mut reads, |_| Ok::<(), String>(()), |_, _| {});
        take_reading(&mut reads, fails, |_, _| {});
        assert!(matches!(reads, Some(Some(_))), "a reading taken before: none this second, the boxes kept");
        let mut reads = Some(Some(((), Kept::default())));
        take_reading(&mut reads, |_| -> Result<(), String> { panic!("macmon's own") }, |_, _| {});
        assert!(matches!(reads, Some(None)), "a panic of its own: no more readings");
    }

    #[test]
    fn the_load_colours_step_in_thirds_as_macmons() {
        let steps = [(f64::NAN, Colour::Green), (-1.0, Colour::Green), (1.0 / 3.0, Colour::Green), (0.34, Colour::Yellow), (2.0 / 3.0, Colour::Yellow), (0.67, Colour::Red), (2.0, Colour::Red)];
        for (t, colour) in steps {
            assert_eq!(Colour::load(t), colour, "{t}");
        }
    }

    #[test]
    fn a_share_is_shown_with_its_speed_over_its_whole_percents() {
        let mut s = Shares::default();
        s.push(0.25, 0);
        s.push(0.356, 800);
        let p = s.panel("GPU".into());
        assert_eq!((p.name.as_str(), p.value.as_str(), p.value_colour), ("GPU", "36%", Colour::Yellow));
        assert_eq!(p.foot, Some(("@ 800 MHz".into(), Colour::Text)));
        assert_eq!((p.bars, p.full, p.colour), (vec![36, 25], 100, None), "newest first, each bar in its own load colour");
        let mut none = Shares::default();
        none.push(0.1, 0);
        assert_eq!(none.panel("GPU".into()).foot, None, "no speed read: none shown");
    }

    #[test]
    fn the_watts_are_the_mean_of_the_last_two_over_a_graph_with_a_floor() {
        let mut w = Watts::default();
        w.push(2.0);
        assert_eq!(w.shown, 2.0, "the first reading as it is");
        w.push(4.0);
        assert_eq!(w.shown, 3.0);
        let p = w.panel("CPU", POWER_FLOOR, None, 14);
        assert_eq!((p.value.as_str(), p.value_colour, p.bars.clone(), p.full, p.colour), ("3.00W", Colour::Text, vec![4000, 2000], 4000, Some(Colour::Green)));
        let mut idle = Watts::default();
        idle.push(0.05);
        assert_eq!(idle.panel("ANE", POWER_FLOOR, None, 14).full, 2000, "an idle 0.05 W never fills its box");
        // A peak out of sight no longer scales the graph.
        let mut peak = Watts::default();
        peak.push(50.0);
        for _ in 0..14 {
            peak.push(3.0);
        }
        assert_eq!(peak.panel("CPU", POWER_FLOOR, None, 14).full, 3000);
    }

    #[test]
    fn a_missing_temperature_follows_the_trend() {
        let mut d = Degrees::default();
        d.push(None);
        assert_eq!(d.foot(), None, "no sensor: none shown");
        d.push(Some(50.0));
        d.push(Some(52.0));
        d.push(None);
        let last = d.items[0];
        assert!((last - 51.6).abs() < 1e-4, "{last}");
        assert_eq!(d.foot(), Some(("52°C".into(), Colour::Green)));
        let mut hot = Degrees::default();
        hot.push(Some(95.0));
        assert_eq!(hot.foot().unwrap().1, Colour::Red);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn macmons_boxes_in_macmons_order() {
        let (_, kept) = example();
        let panels = kept.panels(14);
        let names: Vec<String> = panels.iter().map(|p| format!("{} {}", p.name, p.value)).collect();
        assert_eq!(names.len(), 8);
        assert!(names[0].starts_with("E-CPU ") && names[1].starts_with("P-CPU ") && names[2].starts_with("GPU ") && names[3] == "RAM 41%", "{names:?}");
        assert!(names[4].starts_with("CPU ") && names[5].starts_with("GPU ") && names[6] == "ANE 0.00W" && names[7].starts_with("Total "), "{names:?}");
        assert!(names.iter().all(|n| n.len() + 2 <= COLUMNS - 2), "every title fits its border: {names:?}");
        assert_eq!(panels[3].foot, Some(("9.88 GB".into(), Colour::Text)));
        assert_eq!((panels[3].full, panels[3].colour), (100, Some(Colour::Green)), "the memory's graph: the pressure, in its level's colour");
        assert_eq!(panels[7].foot, Some(("fans off".into(), Colour::Text)));
        assert!(panels.iter().all(|p| p.foot.as_ref().is_none_or(|(t, _)| t.chars().count() + 2 <= COLUMNS - 2)), "every foot fits its border");
        // A Mac that does not tell its whole watts: the chip's, under macmon's other name; one kind of core: CPU.
        let mut chip = kept.clone();
        chip.mac_watts = Watts::default();
        chip.mac_watts.push(0.0);
        chip.tiers.truncate(1);
        let panels = chip.panels(14);
        assert!(panels[0].name == "CPU" && panels.last().unwrap().name == "Power");
        // Nothing read yet: the boxes stand empty, as macmon's before its first reading.
        assert!(Kept::default().panels(14).iter().all(|p| p.bars.is_empty()));
    }

    /// The columns a picture at Native is laid on (the 4:3 in the window's middle).
    fn plain(size: [u32; 2]) -> [u32; 2] {
        gpu::picture::columns(&gpu::picture::Picture::PLAIN, size, None)
    }

    #[test]
    fn in_the_bar_or_not_at_all() {
        let advance = |letters: f32| letters * 0.6;
        // The owner's full screen (2704 x 1696, 2 pixels a point): bars of 221 pixels; letters 0.6 of their size wide.
        let full = [2704, 1696];
        let (letters, column) = place(full, 2.0, Side::Right, plain(full), advance).expect("in the bar");
        assert_eq!((letters, column), (22.0, 13), "letters of 11 points: the bar's whole width");
        let strip = COLUMNS * column;
        let at = top_left(full, 2.0, strip, Side::Right, plain(full));
        assert_eq!(at[1], 8);
        assert!(at[0] >= 2704 - 222 + 4 && at[0] + strip as u32 <= 2704 - 4, "in the middle of the right bar, clear of the picture and the edge: {}", at[0]);
        // A screen at its panel's own pixels (3024 x 1964): bars of 203, smaller letters, still in the bar.
        let (smaller, _) = place([3024, 1964], 2.0, Side::Right, plain([3024, 1964]), advance).expect("in the bar");
        assert!(smaller < letters && smaller >= 17.0, "{smaller}");
        // A wide screen: its height holds the letters (the boxes whole, three rows of graph each).
        let (wide, _) = place([3840, 2160], 2.0, Side::Right, plain([3840, 2160]), advance).expect("in the bar");
        assert_eq!(wide, ((2160.0 - 28.0) / ROWS_LEAST as f32 / ROW).floor());
        // The window as it opens (896 x 672 points) with the bars of his full screen: the same share of its picture.
        let window = [2144, 1344];
        let beside = gpu::picture::columns(&gpu::picture::Picture::PLAIN, window, Some((window, 1792)));
        assert_eq!(beside, [176, 1968]);
        let (small, _) = place(window, 2.0, Side::Right, beside, advance).expect("in the bar");
        assert!((small / letters - 1344.0 / 1696.0).abs() < 0.03, "the letters by the picture's size: {small}");
        // No bar (a screen no wider than 4:3 gives the window none), or one too narrow for letters to read: nothing.
        assert_eq!(place([1792, 1344], 2.0, Side::Right, plain([1792, 1344]), advance), None);
        assert_eq!(place([1892, 1344], 2.0, Side::Right, plain([1892, 1344]), advance), None, "a bar of 50 pixels");
        assert_eq!(place([1080, 1920], 1.0, Side::Left, plain([1080, 1920]), advance), None, "an upright screen");
        // A cell's rounding never takes the boxes past the bar's room: the next size down.
        for bar in 120..400u32 {
            let size = [1792 + 2 * bar, 1344];
            for unit in [1.0, 2.0] {
                for advance in [0.55, 0.6, 0.602, 0.65f32] {
                    if let Some((letters, column)) = place(size, unit, Side::Left, plain(size), |l| l * advance) {
                        assert!((COLUMNS * column) as f32 <= bar as f32 - 4.0 * unit && letters >= 7.0 * unit, "bar {bar}, unit {unit}: {letters} px, cells of {column}");
                        let at = top_left(size, unit, COLUMNS * column, Side::Left, plain(size));
                        assert!(at[0] as f32 >= 2.0 * unit - 0.5 && (at[0] as usize + COLUMNS * column) as f32 <= bar as f32 - 2.0 * unit + 0.5, "bar {bar}: {} + {}", at[0], COLUMNS * column);
                    }
                }
            }
        }
    }

    /// The readout before this rule, to show what changed (the review's finding): its bar by the plain 4:3 of the
    /// window, and with no bar that fits a plate over the picture's edge. Its left edge, width, and whether on a plate.
    fn before(size: [u32; 2], unit: f32, side: Side, advance: &dyn Fn(f32) -> f32) -> (u32, u32, bool) {
        let area = gpu::camera::fitted(size[0], size[1]);
        let bar = match side {
            Side::Right => size[0] as f32 - (area.x + area.width),
            Side::Left => area.x,
        };
        let fits = ((bar - 4.0 * unit) / COLUMNS as f32 / advance(1.0)).min((size[1] as f32 - 14.0 * unit) / ROWS_LEAST as f32 / ROW);
        let (letters, over) = if fits >= 7.0 * unit { (fits.floor(), false) } else { ((9.0 * unit).floor(), true) };
        let w = (COLUMNS as f32 * advance(letters).round().max(1.0)) as u32;
        let left = match (side, over) {
            (Side::Right, true) => size[0] as f32 - 2.0 * unit - w as f32,
            (Side::Left, true) => 2.0 * unit,
            (Side::Right, false) => area.x + area.width + ((size[0] as f32 - (area.x + area.width) - w as f32) / 2.0).round(),
            (Side::Left, false) => ((area.x - w as f32) / 2.0).round(),
        };
        (left.max(0.0) as u32, w, over)
    }

    /// Never over the picture (the owner: "no no no you dont do that"): on the review's screens and windows, at every
    /// Resolution, Screen Scale and Size, each side, the readout stands clear of every screen of the game's as it is
    /// really laid, or is not drawn at all. Printed: what the rule before this one did there.
    #[test]
    fn never_over_the_picture_at_any_setting() {
        use gpu::picture::{GAME_SCREENS, Picture, Resolution, Scale, columns, placed};
        let faces = load_faces();
        let advance = |letters: f32| match &faces {
            Some(f) => f.plain.as_scaled(PxScale::from(letters)).h_advance(f.plain.glyph_id('0')),
            None => letters * 0.6,
        };
        // (Pixels, pixels a point, the window's own width where it holds bars.)
        let cases: [(&str, [u32; 2], f32, Option<u32>); 14] = [
            ("his full screen, 1352 x 848 points", [2704, 1696], 2.0, None),
            ("his window with its bars, 1072 x 672 points", [2144, 1344], 2.0, Some(1792)),
            ("his window dragged back to 896 x 672 points, its bars held", [1792, 1344], 2.0, Some(1440)),
            ("a 4:3 window with no bars", [1792, 1344], 2.0, None),
            ("MacBook Air 13 full screen", [2940, 1848], 2.0, None),
            ("MacBook Pro 14 full screen", [3024, 1890], 2.0, None),
            ("MacBook Air 15 full screen", [3420, 2140], 2.0, None),
            ("a window with bars on a 16:9 screen of 1 pixel a point", [1196, 672], 1.0, Some(896)),
            ("the same with the pixels a point said 2", [1196, 672], 2.0, Some(896)),
            ("a window 640 x 480 points with bars", [1532, 960], 2.0, Some(1280)),
            ("a window 320 x 240 points with bars", [766, 480], 2.0, Some(640)),
            ("a 4:3 screen in full screen", [2048, 1536], 2.0, None),
            ("an upright screen in full screen", [1080, 1920], 1.0, None),
            ("a tall window with bars", [1436, 1800], 2.0, Some(1200)),
        ];
        for (name, size, unit, own) in cases {
            let bars = own.map(|own| (size, own));
            let (mut settings, mut drawn, mut before_into, mut before_most, mut before_plate) = (0, 0, 0, 0u32, 0);
            for resolution in std::iter::once(Resolution::Native).chain((1..=8).map(Resolution::Times)) {
                for scale in [Scale::Original, Scale::Sharpest, Scale::Fill, Scale::FillHard] {
                    for size_row in 0..=8u8 {
                        let picture = Picture { resolution, scale, size: size_row, ..Picture::PLAIN };
                        let beside = columns(&picture, size, bars);
                        // Every screen of the game's as it is laid (before: by the window with its bars itself).
                        let laid = |bars| GAME_SCREENS.map(|screen| {
                            let (area, placing) = placed(&picture, size, bars, screen);
                            placing.laid.map_or([area.x as u32, area.x as u32 + area.width as u32], |l| [l[0], l[0] + l[2]])
                        });
                        for side in [Side::Right, Side::Left] {
                            settings += 1;
                            let (x, w, plate) = before(size, unit, side, &advance);
                            let into = laid(None).iter().map(|&[l, r]| (x + w).min(r).saturating_sub(x.max(l))).max().unwrap_or(0);
                            before_into += u32::from(into > 0);
                            before_most = before_most.max(into);
                            before_plate += u32::from(plate);
                            let Some((letters, column)) = place(size, unit, side, beside, advance) else { continue };
                            drawn += 1;
                            let w = (COLUMNS * column) as u32;
                            let at = top_left(size, unit, w as usize, side, beside);
                            let clear = (CLEAR * unit - 0.5).floor() as u32;
                            assert!(letters >= LETTERS_LEAST * unit && at[0] + w <= size[0], "{name}: in the window, letters to read");
                            for [l, r] in laid(bars) {
                                assert!(at[0] + w + clear <= l || at[0] >= r + clear, "{name}, {picture:?}, {side:?}: the readout {}..{} against the picture {l}..{r}", at[0], at[0] + w);
                            }
                        }
                    }
                }
            }
            println!("{name} ({} x {}): of {settings} settings and sides the readout is drawn in {drawn}, never on the picture; before: {before_into} stood on the picture (by {before_most} pixels at most), {before_plate} on a plate", size[0], size[1]);
            // His screens: drawn at every setting.
            if name.starts_with("his full screen") || name.starts_with("his window with") {
                assert_eq!(drawn, settings, "{name}");
            }
        }
    }

    /// The frame rate from the pictures' own times: a steady rate reads itself at every look, however late the readout's
    /// thread wakes; counted over the thread's own wakings (the way before) it reads one off again and again.
    #[test]
    fn a_steady_rate_reads_itself() {
        for (hz, wobble) in [(120.0f64, 0u64), (120.0, 1500), (60.0, 0), (30.0, 0), (240.0, 0), (59.94, 0), (144.0, 800)] {
            let mut noise = 0x2545_F491_4F6C_DD1Du64;
            let mut next = || {
                noise ^= noise << 13;
                noise ^= noise >> 7;
                noise ^= noise << 17;
                noise
            };
            // The pictures shown by `now`, and the last one's time (each up to `wobble` microseconds late).
            let word_at = |now: f64, late: u64| {
                let count = (now * hz).floor() as u64;
                word(count, Duration::from_secs_f64(count as f64 / hz) + Duration::from_micros(late))
            };
            let mut rate = Rate { word: word_at(0.25, 0) };
            let (mut looked, mut due, mut counted) = (0.25f64, 1.25f64, ((0.25 * hz).floor() as u64, 0.25f64));
            let (mut wrong, mut wrong_before, mut looks) = (Vec::new(), 0, 0);
            for _ in 0..600 {
                // (The thread wakes up to 40 ms late, as a thread at the utility priority under a game does.)
                let now = due + (next() % 40_000) as f64 / 1e6;
                let late = if wobble > 0 { next() % wobble } else { 0 };
                let shown = rate.look(word_at(now, late), Duration::from_secs_f64(now - looked));
                let count = (now * hz).floor() as u64;
                let before = ((count - counted.0) as f64 / (now - counted.1)).round() as u32;
                counted = (count, now);
                looked = now;
                due = (due + 1.0).max(now);
                looks += 1;
                if shown != hz.round() as u32 {
                    wrong.push(shown);
                }
                wrong_before += u32::from(before != hz.round() as u32);
            }
            println!("a steady {hz} pictures a second (each up to {wobble} us late), {looks} looks: by the pictures' own times {} read another number; by the thread's own wakings (before) {wrong_before} did", wrong.len());
            assert!(wrong.is_empty(), "{hz}: {wrong:?}");
            if hz == 120.0 {
                assert!(wrong_before > 0, "the way before read a steady 120 as it is: nothing to fix?");
            }
        }
        // No picture for a while (the window hidden): 0, and the count starts again at the stream's return.
        let at = |n: u64| word(n, Duration::from_micros(n * 1_000_000 / 120));
        let mut rate = Rate { word: at(0) };
        assert_eq!(rate.look(at(120), Duration::from_secs(1)), 120);
        assert_eq!((rate.look(at(120), Duration::from_secs(1)), rate.look(at(120), Duration::from_secs(1))), (0, 0));
        // (Back half a second before the next look: the 60 pictures of that second, then 120 again.)
        let back = |n: u64| word(120 + n, Duration::from_micros(3_500_000 + n * 1_000_000 / 120));
        assert_eq!(rate.look(back(60), Duration::from_secs(1)), 60);
        assert_eq!(rate.look(back(180), Duration::from_secs(1)), 120);
        // The count and the time go round: only differences are read.
        let round = |n: u64| word((1 << COUNT_BITS) - 50 + n, Duration::from_micros((1u64 << 40) - 400_000 + n * 1_000_000 / 120));
        let mut rate = Rate { word: round(0) };
        assert_eq!((rate.look(round(120), Duration::from_secs(1)), rate.look(round(241), Duration::from_secs(1))), (120, 120));
    }

    /// The same on real threads, printed and checked (30 s; the processor only, no graphics card): a thread shows a
    /// picture every 1/120 s, each up to 1.5 ms late, at the game's priority; the readout's loop looks once a second at
    /// the utility priority, its lines as `run`'s. cargo test -p app a_steady_120_on_real_threads -- --ignored --nocapture
    #[test]
    #[ignore]
    fn a_steady_120_on_real_threads() {
        let pictures = Arc::new(AtomicU64::new(word(0, Duration::ZERO)));
        let theirs = pictures.clone();
        let start = Instant::now();
        std::thread::spawn(move || {
            // SAFETY: sets this thread's own class; no pointers.
            #[cfg(target_os = "macos")]
            unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0) };
            let mut wobble = 0x2545_F491_4F6C_DD1Du64;
            for n in 1u64.. {
                wobble ^= wobble << 13;
                wobble ^= wobble >> 7;
                wobble ^= wobble << 17;
                let due = start + Duration::from_secs_f64(n as f64 / 120.0) + Duration::from_micros(wobble % 1500);
                let now = Instant::now();
                if due > now + Duration::from_micros(300) {
                    std::thread::sleep(due - now - Duration::from_micros(300));
                }
                while Instant::now() < due {
                    std::hint::spin_loop();
                }
                theirs.store(word(n, start.elapsed()), Ordering::Release);
            }
        });
        below_the_game();
        let mut rate = Rate { word: pictures.load(Ordering::Acquire) };
        let count = |word: u64| word & ((1 << COUNT_BITS) - 1);
        let (mut looked, mut next) = (Instant::now(), Instant::now() + EVERY);
        let mut counted = (count(pictures.load(Ordering::Acquire)), Instant::now());
        let (mut shown, mut before) = (Vec::new(), Vec::new());
        while shown.len() < 30 {
            let now = Instant::now();
            if now >= next {
                let word = pictures.load(Ordering::Acquire);
                shown.push(rate.look(word, now.duration_since(looked)));
                before.push(((count(word) - counted.0) as f64 / now.duration_since(counted.1).as_secs_f64()).round() as u32);
                counted = (count(word), now);
                looked = now;
                next = (next + EVERY).max(now);
            }
            std::thread::park_timeout(next.saturating_duration_since(Instant::now()));
        }
        println!("by the pictures' own times: {shown:?}\n  seconds not reading 120: {} of {}", shown.iter().filter(|&&s| s != 120).count(), shown.len());
        println!("by the thread's own wakings (before): {before:?}\n  seconds not reading 120: {} of {}", before.iter().filter(|&&s| s != 120).count(), before.len());
        assert!(shown.iter().all(|&s| s == 120), "{shown:?}");
    }

    #[test]
    fn the_picture_drawn_is_the_same_every_time_and_stays_in_the_bar() {
        let Some(faces) = load_faces() else { return };
        let (pictures, kept) = example();
        let full = [2704, 1696];
        let a = picture(&faces, Level::Full, Side::Right, full, 2.0, plain(full), Some(pictures), Some(&kept)).expect("in the bar");
        let b = picture(&faces, Level::Full, Side::Right, full, 2.0, plain(full), Some(pictures), Some(&kept)).expect("in the bar");
        assert_eq!((a.x, a.y, a.w, a.h, &*a.rgba), (b.x, b.y, b.w, b.h, &*b.rgba));
        assert_eq!(a.rgba.len(), (a.w * a.h * 4) as usize);
        assert!(a.x >= 2704 - 222 + 4 && a.x + a.w <= 2704 - 4, "inside the right bar, clear of the picture: {} + {}", a.x, a.w);
        assert!(a.y + a.h <= 1696 - 20 && a.y + a.h >= 1696 - 20 - 8 * 29, "down the bar's whole height: {}", a.h);
        assert!(a.rgba.chunks(4).any(|p| p[3] > 200) && a.rgba.chunks(4).any(|p| p[3] == 0), "on nothing: the bar's black shows between");
        // A green bar of the watts and a red or yellow or green one of the shares are there.
        let has = |c: Colour| {
            let want = c.rgb().map(|v| (v * 255.0).round() as u8);
            a.rgba.chunks(4).any(|p| p[3] == 255 && p[..3] == want)
        };
        assert!(has(Colour::Green) && has(Colour::Dim) && has(Colour::Text));
        // On the left: the same picture, in the middle of the left bar.
        let left = picture(&faces, Level::Full, Side::Left, full, 2.0, plain(full), Some(pictures), Some(&kept)).expect("in the bar");
        assert_eq!((left.w, left.h, &*left.rgba), (a.w, a.h, &*a.rgba));
        assert!(left.x >= 4 && left.x + left.w <= 221 - 4, "inside the left bar, clear of the picture: {} + {}", left.x, left.w);
        // The simple level: the pictures a second alone, a small picture.
        let simple = picture(&faces, Level::FrameRate, Side::Right, full, 2.0, plain(full), Some(120), Some(&kept)).expect("in the bar");
        assert!(simple.h < 40 && simple.w < a.w && simple.x == a.x, "{} x {} at {}", simple.w, simple.h, simple.x);
        // macmon reads nothing on this Mac: the fuller level is the pictures a second alone.
        let none = picture(&faces, Level::Full, Side::Right, full, 2.0, plain(full), Some(120), None).expect("in the bar");
        assert_eq!((none.w, none.h, &*none.rgba), (simple.w, simple.h, &*simple.rgba));
        // No bar beside the picture: nothing, at either level (never over the picture).
        for level in [Level::Full, Level::FrameRate] {
            assert!(picture(&faces, level, Side::Right, [1792, 1344], 2.0, plain([1792, 1344]), Some(120), Some(&kept)).is_none());
        }
        // Sharpest below Native on a full screen where it lays the picture wider than the 4:3 (2940 x 1848: 2560 wide,
        // the 4:3 2464): in the bar that is really there, smaller letters.
        let sharp = gpu::picture::Picture { resolution: gpu::picture::Resolution::Times(2), scale: gpu::picture::Scale::Sharpest, ..gpu::picture::Picture::PLAIN };
        let beside = gpu::picture::columns(&sharp, [2940, 1848], None);
        assert_eq!((beside, plain([2940, 1848])), ([190, 2750], [238, 2702]));
        let s = picture(&faces, Level::Full, Side::Right, [2940, 1848], 2.0, beside, Some(120), Some(&kept)).expect("in the bar");
        let n = picture(&faces, Level::Full, Side::Right, [2940, 1848], 2.0, plain([2940, 1848]), Some(120), Some(&kept)).expect("in the bar");
        assert!(s.x >= 2750 + 3 && s.x + s.w <= 2940 && s.w < n.w, "{} + {} (at Native {} + {})", s.x, s.w, n.x, n.w);
        // The screen's pixels a point followed: a window with bars on a screen of 1 pixel a point (896 x 672 points
        // and bars of 150) holds the readout in its bar; told 2 pixels a point there (the screen it opened on), the
        // same pixels would be letters half as many points tall, under the least: none drawn, where before they
        // stood on a plate over the picture.
        let window = [1196, 672];
        let beside = gpu::picture::columns(&gpu::picture::Picture::PLAIN, window, Some((window, 896)));
        let one = picture(&faces, Level::Full, Side::Right, window, 1.0, beside, Some(120), Some(&kept)).expect("in the bar");
        assert!(one.x >= beside[1] + 2 && one.x + one.w <= 1196 - 2 && one.y == 4, "{} + {}", one.x, one.w);
        assert!(picture(&faces, Level::Full, Side::Right, window, 2.0, beside, Some(120), Some(&kept)).is_none());
        // A low window: fewer rows of graph, still inside.
        let low = [2144, 1000];
        let beside = gpu::picture::columns(&gpu::picture::Picture::PLAIN, low, Some((low, 1792)));
        if let Some(o) = picture(&faces, Level::Full, Side::Right, low, 2.0, beside, Some(120), Some(&kept)) {
            assert!(o.y + o.h <= 1000, "{}", o.h);
        }
    }

    /// What macmon reads on this Mac, printed to look at (not a check: its numbers are the Mac's of the moment).
    /// cargo test -p app macmon_reads_this_mac -- --ignored --nocapture
    #[test]
    #[ignore]
    #[cfg(target_os = "macos")]
    fn macmon_reads_this_mac() {
        let started = Instant::now();
        let Some(mut sampler) = sampler() else { return };
        println!("macmon's sampler made in {:?}", started.elapsed());
        let mut kept = Kept::default();
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(1000));
            let started = Instant::now();
            let read = sampler.get_metrics_now();
            let took = started.elapsed();
            match read {
                Ok(m) => {
                    kept.push(&m);
                    let shown: Vec<String> = kept.panels(14).iter().map(|p| format!("{} {} {}", p.name, p.value, p.foot.as_ref().map_or("", |f| f.0.as_str()))).collect();
                    println!("a reading in {took:?}: {shown:?}");
                }
                Err(e) => println!("no reading ({e}) in {took:?}"),
            }
        }
    }

    /// The readout's small pictures saved to look at, on the bar's black (READOUT_PICTURES=<folder>; else nothing).
    #[test]
    fn its_pictures_to_look_at() {
        let (Some(dir), Some(faces)) = (std::env::var_os("READOUT_PICTURES"), load_faces()) else { return };
        let (pictures, kept) = example();
        let side = Side::Right;
        // (The full screen's own bars; the window with the bars it is given, 176 points.)
        for (name, level, size, own) in [("full-screen-full", Level::Full, [2704, 1696], None), ("full-screen-simple", Level::FrameRate, [2704, 1696], None), ("window-full", Level::Full, [2144, 1344], Some(1792)), ("window-simple", Level::FrameRate, [2144, 1344], Some(1792))] {
            let beside = gpu::picture::columns(&gpu::picture::Picture::PLAIN, size, own.map(|own| (size, own)));
            let Some(o) = picture(&faces, level, side, size, 2.0, beside, Some(pictures), Some(&kept)) else { continue };
            // Over black, as in the bar.
            let rgb: Vec<u8> = o.rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            let file = std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), o.w, o.h);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().unwrap().write_image_data(&rgb).unwrap();
        }
    }

    /// What the readout costs on the processor, printed (not a check: the Mac's of the moment): this process's
    /// processor time over 20 s at each level, with a thread asking for the readout 120 times a second as the picture's
    /// thread does. cargo test --release -p app its_cost_on_the_processor -- --ignored --nocapture
    #[test]
    #[ignore]
    #[cfg(target_os = "macos")]
    fn its_cost_on_the_processor() {
        fn used() -> f64 {
            // SAFETY: fills the struct given; no pointers kept.
            let mut u: libc::rusage = unsafe { std::mem::zeroed() };
            unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) };
            let s = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
            s(u.ru_utime) + s(u.ru_stime)
        }
        let card = card();
        let mut r = Readout::new(card.device.clone());
        let (full, run) = ([2704, 1696], Instant::now());
        for level in [Level::Off, Level::FrameRate, Level::Full, Level::Off] {
            // (The level's start left out: macmon's sampler made, the first picture drawn.)
            let warm = Instant::now();
            while warm.elapsed() < Duration::from_secs(3) {
                r.shown(level, Side::Right, full, 2.0, plain(full), run.elapsed());
                std::thread::sleep(Duration::from_micros(8333));
            }
            let (before, started, mut taken) = (used(), Instant::now(), 0);
            let mut last: Option<gpu::Strip> = None;
            while started.elapsed() < Duration::from_secs(20) {
                let now = r.shown(level, Side::Right, full, 2.0, plain(full), run.elapsed());
                if now != last {
                    taken += 1;
                    last = now;
                }
                std::thread::sleep(Duration::from_micros(8333));
            }
            let share = (used() - before) / started.elapsed().as_secs_f64() * 100.0;
            println!("{level:?}: {share:.2} % of one core, {taken} new pictures of the readout in 20 s");
        }
    }

    /// A graphics card for the small pictures (the tests that need one fail and say so without one).
    fn card() -> gpu::Gpu {
        gpu::Gpu::headless().unwrap_or_else(|e| panic!("NO GRAPHICS CARD: {e}. The readout's pictures go on a graphics card: nothing checked here."))
    }

    /// Off: nothing started; on: a thread that draws the picture; off again: it ends.
    #[test]
    fn nothing_runs_while_it_is_off() {
        let card = card();
        let mut r = Readout::new(card.device.clone());
        let (full, run) = ([2704, 1696], Instant::now());
        for _ in 0..3 {
            assert!(r.shown(Level::Off, Side::Right, full, 2.0, plain(full), run.elapsed()).is_none());
        }
        assert!(r.shared.is_none() && !r.no_room(), "off: no thread, nothing shared");
        if load_faces().is_none() {
            return;
        }
        let mut shown = None;
        for _ in 0..200 {
            shown = r.shown(Level::FrameRate, Side::Right, full, 2.0, plain(full), run.elapsed());
            if shown.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(shown.is_some() && !r.no_room(), "the simple level's line, drawn off this thread");
        // The window on a screen of other pixels a point now: another picture of it, sized by them (none shown
        // until it is drawn).
        let (other, at) = ([1196, 672], gpu::picture::columns(&gpu::picture::Picture::PLAIN, [1196, 672], Some(([1196, 672], 896))));
        let mut one = None;
        for _ in 0..200 {
            one = r.shown(Level::FrameRate, Side::Right, other, 1.0, at, run.elapsed());
            if one.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(one.as_ref().is_some_and(|s| s.x >= at[1] && s.x + s.w <= 1196), "in the bar of the window it is in now");
        // No room beside the picture (the same window told 2 pixels a point: letters under the least): none shown, said.
        for _ in 0..200 {
            if r.shown(Level::FrameRate, Side::Right, other, 2.0, at, run.elapsed()).is_none() && r.no_room() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(r.shown(Level::FrameRate, Side::Right, other, 2.0, at, run.elapsed()).is_none() && r.no_room(), "no room: nothing drawn, and said");
        let shared = r.shared.as_ref().unwrap().0.clone();
        assert!(r.shown(Level::Off, Side::Right, full, 2.0, plain(full), run.elapsed()).is_none() && r.shared.is_none());
        for _ in 0..200 {
            if shared.ended.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(shared.ended.load(Ordering::Acquire), "switched off: its thread ends");
    }

    /// The simple level's line stays shown through a size told and told back before its thread looks (a window's edge
    /// dragged, a picture of the size before coming between two of the new one), while the rate holds a steady 120 and
    /// nothing else would draw it again.
    #[test]
    fn the_simple_line_stays_through_a_size_told_and_told_back() {
        if load_faces().is_none() {
            return;
        }
        let card = card();
        let mut r = Readout::new(card.device.clone());
        let (one, other) = ([2704, 1696], [2144, 1344]);
        let mut n = 0u32;
        // A picture every 1/120 s on the picture's clock, about as often in real time.
        let mut picture = |r: &mut Readout, size: [u32; 2]| {
            n += 1;
            r.shown(Level::FrameRate, Side::Right, size, 2.0, plain(size), Duration::from_secs_f64(f64::from(n) / 120.0))
        };
        // Two and a half seconds at one size: the line drawn, its rate read as 120.
        let started = Instant::now();
        let mut shown = None;
        while started.elapsed() < Duration::from_millis(2500) {
            shown = picture(&mut r, one);
            std::thread::sleep(Duration::from_micros(8333));
        }
        assert!(shown.is_some(), "the simple level's line");
        // The other size told, and the first told back at once.
        picture(&mut r, other);
        picture(&mut r, one);
        let back = Instant::now();
        let mut again = None;
        while back.elapsed() < Duration::from_secs(3) && again.is_none() {
            std::thread::sleep(Duration::from_micros(8333));
            again = picture(&mut r, one);
        }
        assert!(again.is_some(), "the line shown again at the size told back, the rate steady");
    }
}
