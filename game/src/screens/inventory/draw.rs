// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The inventory screen drawn (the facts of the translation's items/screen.rs, background.rs and overlays.rs drawing
//! halves, Version 2's copies): the labels, the item's number, stock and text, the commands and the bar on the one
//! chosen, the six bars, the selection frame and its trail, the selected part's corners, the picture looked at, Harry's
//! health picture, the ring's arrows, the paper map's messages. It reads the World (the text's place and colour are the
//! drawing's own); the selection frame's trail, a step of its own, is the only state it moves.
//!
//! The game links its 2D draws into numbered lists drawn last-linked first; here each step's draws are kept in the
//! order the game links them and added the other way round (`Links`). The game's places are from the screen's centre.
//! Layers: the overlay's 5 (the picture looked at) and 7 (bars, commands, arrows), 6 the text, 0 the top line; the
//! selection frame's trail and corners (its 3D picture's list, entry 7: in front of the item view, behind every overlay)
//! at the back overlay layer; the health picture (the 3D picture's back entries) at the picture's layer, behind the
//! item view.
//!
//! Who decided the numbers: every place, size and colour here is the game's own (its screen 320 x 448).

use engine::Services;
use engine::draw2d::{Blend, Canvas, Corners, Draw, DrawKind, Point, Rect, Rgb, Shape, Tint};

use super::flow::{count, item, selected, slots};
use super::health::Band;
use super::item_text::{self, text_slot};
use super::{EQUIPPED, ItemShown, MapMessage, RING_ITEMS, command, part, step};
use crate::fade::{PICTURE_LAYER, at};
use crate::items::{self, EMPTY, FLASHLIGHT, HYPER_BLASTER, POCKET_RADIO, inventory};
use crate::records::items::{command_name, label};
use crate::{World, maths, text};

/// The inventory's draws.
pub(crate) const BAR: DrawKind = DrawKind(40);
pub(crate) const COMMAND_BAR: DrawKind = DrawKind(41);
pub(crate) const FRAME: DrawKind = DrawKind(42);
pub(crate) const CORNERS: DrawKind = DrawKind(43);
pub(crate) const INSPECTION: DrawKind = DrawKind(44);
pub(crate) const HEALTH: DrawKind = DrawKind(45);
pub(crate) const ARROWS: DrawKind = DrawKind(46);
pub(crate) const TOP_LINE: DrawKind = DrawKind(47);

/// The overlay's entries and the layers.
const FRONT: u16 = 0;
const INSPECTION_ENTRY: u16 = 5;
const OVERLAY_ENTRY: u16 = 7;
const BACK_OVERLAY: u16 = 15;
/// The 3D picture's entries: the trail's, the health picture's (the band's, the portrait's, the scan line's, the
/// flicker's, the shade's).
const TRAIL_ENTRY: u16 = 7;
const BAND_ENTRY: u16 = 2040;
const PORTRAIT_ENTRY: u16 = 2039;
const SCAN_ENTRY: u16 = 2038;
const FLICKER_ENTRY: u16 = 2037;
const SHADE_ENTRY: u16 = 2036;

/// The string colours: white, dark grey; the most glyphs of a label or command, of a message.
const WHITE: i32 = 7;
const DARK_GREY: i32 = 1;
const SHORT: i32 = 10;
const LONG: i32 = 99;

/// The labels' places (from the screen's top left, as the game sets them), in the record's order.
const LABEL_PLACES: [(i32, i32); label::COUNT] = [(118, -80), (144, 304), (36, 304), (240, 304), (218, -80), (40, -80), (16, 184), (16, 200)];

/// Each part's frame (x, y, width, height) and its corners' lines (from x, y to x, y), from the screen's centre.
const FRAMES: [[i32; 4]; part::COUNT] = [
    [-32, -52, 64, 128],
    [-48, -200, 96, 144],
    [-48, 185, 96, 24],
    [-144, 185, 96, 24],
    [48, 185, 96, 24],
    [48, -200, 96, 128],
    [48, -200, 96, 128],
    [-144, -200, 96, 156],
    [-48, -200, 192, 256],
];
const FRAME_CORNERS: [[i32; 4]; part::COUNT] = [
    [-34, -56, 34, 80],
    [-50, -204, 50, -52],
    [-50, 181, 50, 213],
    [-146, 181, -46, 213],
    [46, 181, 146, 213],
    [46, -204, 146, -68],
    [45, -204, 146, -68],
    [-146, -204, -46, -40],
    [-50, -204, 146, 60],
];

/// The commands' bar: green fading to black up and down its two halves, 6 rows each; its top by the first of two
/// commands or the one in the middle; 16 rows a command.
const BAR_GREEN: Rgb = Rgb { r: 0, g: 192, b: 64 };
const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };
const TWO_COMMANDS_TOP: i32 = -154;
const ONE_COMMAND_TOP: i32 = -146;

/// The ring's two double arrows, left and right, each a triangle.
const ARROW_SHAPES: [[(i32, i32); 3]; 4] =
    [[(-60, 12), (-52, 4), (-52, 20)], [(-52, 12), (-44, 4), (-44, 20)], [(52, 12), (44, 4), (44, 20)], [(60, 12), (52, 4), (52, 20)]];

/// The health picture: the portrait's columns and rows in its picture (the game's texture places less the picture's own),
/// the colour band's red and green by health.
const PORTRAIT_COLUMNS: (i32, i32) = (16, 100);
const PORTRAIT_ROWS: (i32, i32) = (0, 134);
const BAND_COLOURS: [(i32, i32); 4] = [(0xFF, 0x00), (0xFF, 0xA0), (0xA0, 0xFF), (0x00, 0xFF)];
/// The picture looked at: its two halves' columns and its rows.
const PICTURE_HALVES: [(i32, i32); 2] = [(0, 160), (160, 320)];
const PICTURE_ROWS: (i32, i32) = (0, 239);

/// How far the ring's middle is behind the item camera's (its squash counts from there).
const RING_MIDDLE: i32 = 1024;

// ---- The frame's draws ----

/// The step's draws in the order the game links them, each with its layer and its list entry. All dithered: the item
/// screen draws with its draw mode's dither on (its mode word 0xE1000240), and its pictures (the portrait, the picture
/// looked at) are tinted quads, which the dither reaches (the canvas leaves a fill and a shape of one colour as they are).
#[derive(Default)]
pub(super) struct Links(Vec<(u16, Draw)>);

impl Links {
    fn link(&mut self, layer: u16, entry: u16, blend: Blend, kind: DrawKind, shape: Shape) {
        self.0.push((entry, Draw { layer, blend, dither: true, kind, shape }));
    }

    /// Added to the canvas last-linked first, the higher entries of a layer behind the lower, each moved from the
    /// screen's centre to the canvas's top left.
    pub(super) fn flush(self, canvas: &mut Canvas) {
        let d = at(canvas, 0, 0);
        let mut draws: Vec<(u16, Draw)> = self.0.into_iter().rev().collect();
        draws.sort_by_key(|(entry, _)| std::cmp::Reverse(*entry));
        for (_, draw) in draws {
            canvas.add(Draw { shape: moved(draw.shape, d), ..draw });
        }
    }
}

/// `shape` moved by `d`.
fn moved(shape: Shape, d: Point) -> Shape {
    let p = |q: Point| Point { x: q.x + d.x, y: q.y + d.y };
    let c = |corners: Corners| match corners {
        Corners::Three(c) => Corners::Three(c.map(p)),
        Corners::Four(c) => Corners::Four(c.map(p)),
    };
    match shape {
        Shape::Picture { tex, src, dst, tint } => Shape::Picture { tex, src, dst: dst.map(p), tint },
        Shape::Fill { rect, rgb } => Shape::Fill { rect: Rect { x: rect.x + d.x, y: rect.y + d.y, ..rect }, rgb },
        Shape::Flat { corners, rgb } => Shape::Flat { corners: c(corners), rgb },
        Shape::Shaded { corners, rgb } => Shape::Shaded { corners: c(corners), rgb },
        Shape::Line { from, to, rgb } => Shape::Line { from: p(from), to: p(to), rgb },
        // Only the staff roll draws on a plane.
        plane @ Shape::OnPlane { .. } => plane,
    }
}

fn pt(x: i32, y: i32) -> Point {
    Point { x, y }
}

fn rgb(r: i32, g: i32, b: i32) -> Rgb {
    Rgb { r: r as u8, g: g as u8, b: b as u8 }
}

/// A quad's corners as the game gives them (0 and 1 one side, 2 and 3 the other: two triangles, 0-1-2 and 1-2-3) as
/// the canvas takes them (top left, top right, bottom left, bottom right).
fn quad(c: [Point; 4]) -> [Point; 4] {
    [c[0], c[2], c[1], c[3]]
}

/// A line from `a` to `b` shaded from `from` to `to` (the frame's corners are level or upright): a band one unit wide.
fn shaded_line(a: Point, b: Point, from: Rgb, to: Rgb) -> Shape {
    let (dx, dy) = if a.y == b.y { (0, 1) } else { (1, 0) };
    let corners = [a, pt(a.x + dx, a.y + dy), b, pt(b.x + dx, b.y + dy)];
    Shape::Shaded { corners: Corners::Four(quad(corners)), rgb: quad_colours([from, from, to, to]) }
}

/// A quad's colours in the game's corner order as the canvas takes them.
fn quad_colours(c: [Rgb; 4]) -> [Rgb; 4] {
    [c[0], c[2], c[1], c[3]]
}

/// The game's strings: draws `text` (up to `length` glyphs) at the game's place (`x`, `y`).
fn write(w: &mut World, canvas: &mut Canvas, x: i32, y: i32, text: &[u8], length: i32) {
    text::set_string_position(w, x, y);
    text::draw_text_up_to(w, canvas, text, length);
}

fn write_number(w: &mut World, canvas: &mut Canvas, x: i32, y: i32, value: i32) {
    text::set_string_position(w, x, y);
    text::draw_number(w, canvas, value);
}

/// The pulse of the lit bar and the corners: up over 64 frames, down over 64.
fn pulse(w: &World) -> i32 {
    let phase = w.states.state_time & 0x7F;
    if phase < 0x40 { phase } else { 0x7F - phase }
}

// ---- The selection frame's trail (a step of its own) ----

/// The trail moves back a place; the newest is the frame between the part it comes from and the part selected, eased
/// by the square of the cosine of the frame's step.
pub(super) fn step_trail(w: &mut World) {
    let i = &mut w.inventory;
    for n in (1..4).rev() {
        i.trail[n] = i.trail[n - 1];
    }
    let c = maths::cos(&w.data, i.frame_step << 7);
    let ease = c.wrapping_mul(c).wrapping_mul(16) >> 16;
    let to = FRAMES.get(i.selection as usize).copied().unwrap_or_default();
    let from = usize::try_from(i.previous_part).ok().and_then(|p| FRAMES.get(p)).copied().unwrap_or_default();
    let between = |near: i32, far: i32| near.wrapping_add(far.wrapping_sub(near).wrapping_mul(ease) >> 12) as i16;
    let left = between(to[0], from[0]);
    let top = between(to[1], from[1]);
    let bottom = between(to[1] + to[3], from[1] + from[3]);
    let right = between(to[0] + to[2], from[0] + from[2]);
    i.trail[0] = [[left, top], [left, bottom], [right, bottom], [right, top]];
}

// ---- The commands ----

/// The selected item's commands (the equipped weapon's when it is selected), white when the commands are selected,
/// else dark grey: one in the middle, or two (the flashlight's on and off only where it can be used); with the
/// commands selected, a bar on the one chosen.
pub(super) fn commands(w: &mut World, s: &mut Services<'_>, links: &mut Links) {
    let selection = w.inventory.selection;
    let commands_selected = (part::ITEM_COMMANDS..=part::EQUIPPED_COMMANDS).contains(&selection);
    text::set_string_colour(w, if commands_selected { WHITE } else { DARK_GREY });
    let slot = if selection != part::EQUIPPED && selection != part::EQUIPPED_COMMANDS { selected(w) } else { w.items.weapon.slot as i32 };
    let data = std::sync::Arc::clone(&w.data);
    let names = &data.item_texts.screen.commands;
    let name = |n: usize| names.get(n).map_or(&[][..], |t| t.as_slice());
    let c = super::flow::command_of(w, slot);
    let shown: &[usize] = match c {
        command::ON_OFF if !w.environment.no_flashlight || item(w, slot) != FLASHLIGHT => &[command_name::ON, command_name::OFF],
        command::USE_HEALTH | command::USE => &[command_name::USE],
        command::EQUIP => &[command_name::EQUIP],
        command::UNEQUIP => &[command_name::UNEQUIP],
        command::RELOAD => &[command_name::RELOAD],
        command::USE_LOOK => &[command_name::USE, command_name::LOOK],
        command::EQUIP_RELOAD => &[command_name::EQUIP, command_name::RELOAD],
        command::UNEQUIP_RELOAD => &[command_name::UNEQUIP, command_name::RELOAD],
        command::LOOK => &[command_name::LOOK],
        _ => &[],
    };
    match shown {
        [one] => write(w, s.canvas, 222, -34, name(*one), SHORT),
        [first, second] => {
            write(w, s.canvas, 222, -42, name(*first), SHORT);
            write(w, s.canvas, 222, -26, name(*second), SHORT);
        }
        _ => {}
    }
    if !commands_selected {
        return;
    }
    let top = if super::flow::commands_in(c) == 2 { TWO_COMMANDS_TOP } else { ONE_COMMAND_TOP };
    let chosen = w.inventory.command as u16 as i32;
    for half in 0..2 {
        let (outer, inner) = if half != 0 { (BAR_GREEN, BLACK) } else { (BLACK, BAR_GREEN) };
        let y = |k: i32| top + k * 6 + chosen * 16;
        let corners = [pt(56, y(half)), pt(56, y(half + 1)), pt(136, y(half)), pt(136, y(half + 1))];
        let shape = Shape::Shaded { corners: Corners::Four(quad(corners)), rgb: quad_colours([outer, inner, outer, inner]) };
        links.link(OVERLAY_ENTRY, OVERLAY_ENTRY, Blend::Opaque, COMMAND_BAR, shape);
    }
}

// ---- The screen ----

/// The screen drawn after the step's rules: the labels, the item's text, the health picture, the bars, the trail,
/// the picture looked at, the selected part's corners, the black top line (and why the paper map can't be looked at).
pub(super) fn screen(w: &mut World, s: &mut Services<'_>, links: &mut Links) {
    let data = std::sync::Arc::clone(&w.data);
    let texts = &data.item_texts;
    if let Some(message) = w.inventory.map_message {
        text::set_string_colour(w, WHITE);
        let t = match message {
            MapMessage::TooDark => &texts.screen.too_dark_map,
            MapMessage::NoMap => &texts.screen.no_map,
        };
        write(w, s.canvas, 30, 232, t, LONG);
    }
    text::set_string_colour(w, WHITE);
    for (n, &(x, y)) in LABEL_PLACES.iter().enumerate() {
        let t = texts.screen.labels.get(n).map_or(&[][..], |t| t.as_slice());
        write(w, s.canvas, x, y, t, SHORT);
    }
    item_text(w, s.canvas);
    health(w, links);
    bars(w, links);
    if w.inventory.selection == part::INSPECTION || w.states.steps[1] == step::INSPECT_CLOSE {
        inspection(w, links);
    }
    trail(w, links);
    corners(w, links);
    let line = [pt(-160, -224), pt(-160, -222), pt(160, -224), pt(160, -222)];
    links.link(FRONT, FRONT, Blend::Opaque, TOP_LINE, Shape::Flat { corners: Corners::Four(quad(line)), rgb: BLACK });
}

/// The item's number and the equipped gun's stock; on the parts that describe an item, the flashlight's and radio's
/// state, the hyper blaster's use, a stock, and the name and description as far as written (or the message).
fn item_text(w: &mut World, canvas: &mut Canvas) {
    let selection = w.inventory.selection;
    let slot = text_slot(w);
    if !(part::EXIT..=part::MAP).contains(&selection) && (0..slots(w)).contains(&slot) {
        write_number(w, canvas, if slot + 1 >= 10 { 45 } else { 55 }, 184, slot + 1);
    }
    let data = std::sync::Arc::clone(&w.data);
    let texts = &data.item_texts;
    let equipped = w.save.equipped_weapon;
    if items::group(equipped) == items::GUNS && equipped != HYPER_BLASTER {
        write(w, canvas, 122, 30, &texts.screen.stock, SHORT);
        for n in 0..slots(w) {
            if item(w, n) == equipped {
                let stock = count(w, n) as i32;
                write_number(w, canvas, if stock >= 10 { 178 } else { 188 }, 30, stock);
            }
        }
    }
    let it = item(w, slot);
    if !item_text::shows(selection) || it == EMPTY {
        return;
    }
    let (x, y) = (208, 200);
    match it {
        FLASHLIGHT => {
            let t = if w.environment.flashlight_on { &texts.screen.on } else { &texts.screen.off };
            write(w, canvas, x, y, t, SHORT);
        }
        POCKET_RADIO => {
            let t = if w.save.item_toggles & 1 != 0 { &texts.screen.on } else { &texts.screen.off };
            write(w, canvas, x, y, t, SHORT);
        }
        HYPER_BLASTER => {
            let t = match inventory::hyper_blaster_mode(&w.save, false) {
                2 => &texts.screen.use_ok,
                1 => &texts.screen.use_ok_maybe,
                _ => &texts.screen.use_ng,
            };
            write(w, canvas, x - 16, y, t, SHORT);
        }
        32 | 33 | 34 | 160 | 161 | 162 | 192 | 193 | 194 => {
            write(w, canvas, x, y, &texts.screen.stock, SHORT);
            let stock = count(w, slot) as i32;
            write_number(w, canvas, if stock >= 100 { 260 } else if stock >= 10 { 270 } else { 280 }, 200, stock);
        }
        _ => {}
    }
    text::set_string_colour(w, WHITE);
    let name = texts.name(it as i32);
    let description = texts.description(it as i32);
    match w.states.play_steps[1] {
        item_text::NAME => write(w, canvas, 68, 200, name, w.inventory.name_shown),
        item_text::DESCRIPTION => {
            write(w, canvas, 68, 200, name, item_text::WHOLE);
            write(w, canvas, 30, 232, description, w.inventory.description_shown);
        }
        stage @ (item_text::BOTH | item_text::CANT_USE | item_text::TOO_DARK) => {
            write(w, canvas, 68, 200, name, item_text::WHOLE);
            let t = match stage {
                item_text::BOTH => description,
                item_text::CANT_USE => &texts.screen.cant_use,
                _ => &texts.screen.too_dark_item,
            };
            write(w, canvas, 30, 232, t, item_text::WHOLE);
        }
        _ => {}
    }
}

/// Harry's health picture (see health.rs): the band behind, the portrait, the scan line, the flickering row, the shade
/// under the scan line (subtracted).
fn health(w: &World, links: &mut Links) {
    let h = &w.inventory.health;
    let portrait = w.inventory.portrait_request.and_then(|n| w.files.picture(n));
    let row = h.scan_row as i32;
    let picture = |src_top: i32, src_bottom: i32, x0: i32, x1: i32, y0: i32, y1: i32| {
        portrait.map(|tex| {
            let src = Rect {
                x: PORTRAIT_COLUMNS.0,
                y: src_top,
                width: PORTRAIT_COLUMNS.1 - PORTRAIT_COLUMNS.0,
                height: src_bottom - src_top,
            };
            Shape::Picture { tex, src, dst: quad([pt(x0, y0), pt(x0, y1), pt(x1, y0), pt(x1, y1)]), tint: Tint::NONE }
        })
    };
    if let Some(shape) = picture(PORTRAIT_ROWS.0, PORTRAIT_ROWS.1, -138, -54, -184, -50) {
        links.link(PICTURE_LAYER, PORTRAIT_ENTRY, Blend::Opaque, HEALTH, shape);
    }
    if let Some(r) = h.drawn.scan {
        if let Some(shape) = picture(r - 30, r - 28, -136, -52, r - 214, r - 212) {
            links.link(PICTURE_LAYER, SCAN_ENTRY, Blend::Opaque, HEALTH, shape);
        }
    }
    if let Some((_, r)) = h.drawn.flicker {
        if let Some(shape) = picture(r, r + 2, -136, -52, r - 184, r - 182) {
            links.link(PICTURE_LAYER, FLICKER_ENTRY, Blend::Opaque, HEALTH, shape);
        }
    }
    let white = rgb(255, 255, 255);
    let shade = [pt(-136, row - 212), pt(-136, row - 182), pt(-54, row - 212), pt(-54, row - 182)];
    let shape = Shape::Shaded { corners: Corners::Four(quad(shade)), rgb: quad_colours([white, BLACK, white, BLACK]) };
    links.link(PICTURE_LAYER, SHADE_ENTRY, Blend::Subtract, HEALTH, shape);
    if let Some(Band { top, end, step, colour }) = h.drawn.band {
        let (red, green) = BAND_COLOURS[colour];
        let fade = |c: i32| c - ((c * step) >> 6);
        let c = rgb(fade(red), fade(green), 0);
        for bottom in [end, top - 16] {
            let corners = [pt(-136, top), pt(-136, bottom), pt(-56, top), pt(-56, bottom)];
            let shape = Shape::Shaded { corners: Corners::Four(quad(corners)), rgb: quad_colours([c, BLACK, c, BLACK]) };
            links.link(PICTURE_LAYER, BAND_ENTRY, Blend::Opaque, HEALTH, shape);
        }
    }
}

/// The six bars by the labels at the top and bottom, in the difficulty's colour, the selected label's pulsing once the
/// frame is there (not while the screen is left for the game).
fn bars(w: &World, links: &mut Links) {
    if w.states.steps[1] == step::TO_GAME {
        return;
    }
    let pulse = pulse(w);
    let lit = if w.inventory.frame_step == 8 {
        match w.inventory.selection {
            part::EQUIPPED => (0, 1),
            part::EXIT => (1, 1),
            part::OPTIONS => (1, 0),
            part::MAP => (1, 2),
            part::ITEM_COMMANDS | part::EQUIPPED_COMMANDS => (0, 2),
            part::HEALTH => (0, 0),
            _ => (-1, -1),
        }
    } else {
        (-1, -1)
    };
    for row in 0..2 {
        for column in 0..3 {
            for half in 0..2 {
                let on = (row, column) == lit;
                let colour = match w.save.difficulty {
                    -1 => if on { rgb(pulse - 128, 192, pulse * 3) } else { rgb(128, 192, 0) },
                    0 => if on { rgb(pulse * 3, pulse - 128, 192) } else { rgb(0, 128, 192) },
                    1 => if on { rgb(pulse - 128, pulse * 3, 192) } else { rgb(128, 0, 192) },
                    _ => BLACK,
                };
                // The lower half fades down from its top corners, the upper half up from its bottom ones.
                let colours = if half != 0 { [colour, BLACK, colour, BLACK] } else { [BLACK, colour, BLACK, colour] };
                let (left, right) = (-0x8C + 0x60 * column, -0x34 + 0x60 * column);
                let top = if row != 0 { 0xC0 } else { -0xC0 } + 6 * half;
                let corners = [pt(left, top), pt(left, top + 6), pt(right, top), pt(right, top + 6)];
                let shape = Shape::Shaded { corners: Corners::Four(quad(corners)), rgb: quad_colours(colours) };
                links.link(OVERLAY_ENTRY, OVERLAY_ENTRY, Blend::Opaque, BAR, shape);
            }
        }
    }
}

/// A trail corner as a point.
fn corner(t: [i16; 2]) -> Point {
    pt(t[0] as i32, t[1] as i32)
}

/// The trail's frames, from pale blue (the newest) to dark blue: each side, and the right and left sides once more a
/// row lower in front.
fn trail(w: &World, links: &mut Links) {
    let trail = &w.inventory.trail;
    for (n, frame) in trail.iter().enumerate() {
        let shade = 0x60 - 0x20 * n as i32;
        let colour = rgb(shade, shade, 0xFF);
        for k in 0..4 {
            let shape = Shape::Line { from: corner(frame[k]), to: corner(frame[(k + 1) & 3]), rgb: colour };
            links.link(BACK_OVERLAY, TRAIL_ENTRY, Blend::Opaque, FRAME, shape);
        }
        for k in [1, 3] {
            let (a, b) = (corner(frame[k]), corner(frame[(k + 1) & 3]));
            let shape = Shape::Line { from: pt(a.x, a.y + 1), to: pt(b.x, b.y + 1), rgb: colour };
            links.link(OVERLAY_ENTRY, OVERLAY_ENTRY, Blend::Opaque, FRAME, shape);
        }
    }
}

/// The selected part's corners once the frame is there: two lines from its top left (right and down) and two from
/// its bottom right (left and up), each corner's level line once more a row higher; pulsing blue to white.
fn corners(w: &World, links: &mut Links) {
    if w.inventory.frame_step != 8 {
        return;
    }
    let pulse = pulse(w);
    let from = rgb(-0x50 - pulse, -0x50 - pulse, 0xFF);
    let to = rgb(pulse + 0x70, pulse + 0x70, 0xFF);
    let p = w.inventory.selection as usize;
    let (Some(f), Some(c)) = (FRAMES.get(p), FRAME_CORNERS.get(p)) else { return };
    let (half_width, half_height) = (f[2] >> 1, f[3] >> 1);
    for n in 0..6 {
        let (a, b) = if n >= 3 {
            let (x, y) = (c[2], c[3]);
            let y0 = if n == 4 { y - 1 } else { y };
            let x1 = if n != 5 { x - half_width } else { x };
            let y1 = if n == 5 { y - half_height } else { y0 };
            (pt(x, y0), pt(x1, y1))
        } else {
            let (x, y) = (c[0], c[1]);
            let y0 = if n == 1 { y - 1 } else { y };
            let x1 = if n != 2 { x + half_width } else { x };
            let y1 = if n == 2 { y + half_height } else { y0 };
            (pt(x, y0), pt(x1, y1))
        };
        links.link(BACK_OVERLAY, TRAIL_ENTRY, Blend::Opaque, CORNERS, shaded_line(a, b, from, to));
    }
}

/// The picture looked at, in the frame's oldest place: the picture in its two halves while it shows, then a grey
/// shade subtracted over it (white while it opens, its corners at different speeds, then fading away).
fn inspection(w: &World, links: &mut Links) {
    let o = w.inventory.opening;
    let [t0, t1, _, t3] = w.inventory.trail[3].map(corner);
    let shows = (o >= 0x21 && w.inventory.selection == part::INSPECTION) || (o < 0x21 && w.states.steps[1] == step::INSPECT_CLOSE);
    let levels = if o < 0x21 {
        let up = |full: i32, scale: i32| if o >= full { 0xFE } else { o * scale };
        [up(16, 16), up(32, 8), up(8, 32), up(16, 16)]
    } else {
        let down = |end: i32, scale: i32| if o < end { (end - o) * scale } else { 0 };
        [down(0x30, 16), down(0x40, 8), down(0x28, 32), down(0x30, 16)]
    };
    let grey = levels.map(|v| rgb(v, v, v));
    let corners = [pt(t0.x + 1, t0.y + 2), pt(t1.x + 1, t1.y), pt(t3.x, t3.y + 2), pt(t3.x, t1.y)];
    let shade = Shape::Shaded { corners: Corners::Four(quad(corners)), rgb: quad_colours(grey) };
    links.link(INSPECTION_ENTRY, INSPECTION_ENTRY, Blend::Subtract, INSPECTION, shade);
    let tex = w.inventory.picture_request.and_then(|n| w.files.picture(n));
    let (Some(tex), true) = (tex, shows) else { return };
    // The middle of the frame: half way from a corner's x (+ 4) to the right side's.
    let middle = |t: Point, extra: i32| t.x + ((-(t.x + 4) + t3.x) >> 1) + extra;
    let ys = [t0.y + 2, t1.y, t3.y + 2, t1.y];
    for (half, &(from, to)) in PICTURE_HALVES.iter().enumerate() {
        let xs = if half != 0 {
            [middle(t0, 1), middle(t1, 1), t3.x, t3.x]
        } else {
            [t0.x + 1, t1.x + 1, middle(t0, 2), middle(t1, 2)]
        };
        let dst = [pt(xs[0], ys[0]), pt(xs[1], ys[1]), pt(xs[2], ys[2]), pt(xs[3], ys[3])];
        let src = Rect { x: from, y: PICTURE_ROWS.0, width: to - from, height: PICTURE_ROWS.1 - PICTURE_ROWS.0 };
        links.link(INSPECTION_ENTRY, INSPECTION_ENTRY, Blend::Opaque, INSPECTION, Shape::Picture { tex, src, dst: quad(dst), tint: Tint::NONE });
    }
}

/// The ring's arrows with the ring selected: two double arrows left and right, added on, flashing over 32 frames.
pub(super) fn scroll_arrows(w: &World, links: &mut Links) {
    if w.inventory.selection != part::RING {
        return;
    }
    let phase = (w.states.state_time as u8 % 32) as i32;
    let tip = 255 - phase * 8;
    let back = phase * 8;
    for shape in ARROW_SHAPES {
        let c = shape.map(|(x, y)| pt(x, y));
        let colours = [rgb(tip, tip, tip), rgb(back, back, back), rgb(back, back, back), rgb(back, back, back)];
        links.link(OVERLAY_ENTRY, OVERLAY_ENTRY, Blend::Add, ARROWS, Shape::Shaded { corners: Corners::Three(c), rgb: colours });
    }
}

// ---- The item view (E3) ----

/// The items the item view shows this step (see `super::items_shown`).
pub(super) fn items_shown(w: &World) -> Vec<ItemShown> {
    let texts = &w.data.item_texts;
    let mut out = Vec::new();
    let mut show = |n: usize| {
        let shown = w.inventory.shown[n];
        let it = item(w, shown.slot);
        if shown.slot == -1 || it == EMPTY {
            return;
        }
        let [pitch, roll] = texts.tilt(it as i32);
        // A ring item's view is squashed by the sine of a quarter of how near it comes (4.12 of itself).
        let squash = if n < RING_ITEMS { maths::sin(&w.data, (shown.place[2] + RING_MIDDLE) >> 2) } else { 0 };
        out.push(ItemShown {
            item: it,
            slot: shown.slot,
            equipped: n == EQUIPPED,
            place: shown.place,
            angles: [pitch, shown.turn, roll],
            scale: shown.scale,
            squash,
            see_through: items::view::see_through(it),
        });
    };
    for n in 0..RING_ITEMS {
        show(n);
    }
    show(EQUIPPED);
    out
}
