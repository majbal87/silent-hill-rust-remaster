// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Controller Config screen (the owner's "Controller and list", Nov 27; docs/notes/controller-config.md): the fifth
//! screen of his try-it page (work/controller-screen/app/index.html, its `layout3`), the original game's controller
//! screen (options.rs before c5c0f096) with his controller beside its list. On the left Exit and the game's three Types;
//! on the right the game's 14 actions, 11 at a time (the list scrolls), each with its buttons' icons; beside the list
//! his controller's picture (the page's "side" placement, made by tools/controller-pictures.py), the chosen action's
//! buttons lit gold on it. Drawn on a canvas of 320 x 240 while it is open (the page's square pixels on the 4:3) at the
//! page's places; the game's font, bullets, underline and button icons by the game's own drawing, the arrows the game's
//! shape in the page's steady blue (nothing on the screen moves at rest, so a still screen is not drawn again).
//!
//! Its rules are the page's, its binding the original screen's (`bind`). Up and down choose a row (round), left and
//! right change side. Cross on an action begins a change: left and right, or that button pressed, choose a button
//! (it blinks among the action's icons and lights on the controller); Cross gives it to the action or takes it from
//! it, Circle drops the change. Cross on a Type restores it, and while the cursor is on a Type the list shows that
//! Type's buttons (the owner, Nov 26: "I have to see it before I just press X"); Cross on Exit, or Circle there,
//! leaves; Circle elsewhere goes to Exit. The touch pad's press is one of the buttons (settings.rs keeps it in a line
//! of its own); the D-pad and the left stick move Harry and the menus, never given.

use engine::Services;
use engine::controller::Buttons;
use engine::draw2d::{Blend, Corners, DrawKind, Picture, Point, Rect, Rgb, Screen, Shape, TexId, Tint};
use engine::loads::LoadId;

use super::{
    ARROW, ARROW_LAYER, ICON, ICON_X, ICONS_FILE, LEAVE_CONTROLLER, Links, SOUND_CANCEL, SOUND_CONFIRM, SOUND_ERROR,
    SOUND_MOVE, WHITE, brightness_rows, draw_bullet, draw_highlight, needs_a_button, pad, set_step,
};
use crate::fade::{self, PICTURE_LAYER, corners, overlay};
use crate::{World, settings, sound, text};

/// The canvas while the screen is open: the page's 320 x 240, and its centre (the game's places count from it).
const SCREEN: Screen = Screen { width: 320, height: 240 };
const CENTRE: Point = Point { x: 160, y: 120 };

/// The game's tag for the controller's pictures (texels of full colour: engine::draw2d `Canvas::full_colour`).
pub(crate) const PICTURE: DrawKind = DrawKind(34);

/// The controller's pictures, zstd (tools/controller-pictures.py; its file's rules in `parts`).
const PICTURES: &[u8] = include_bytes!("controller_config.pictures");
const MOST_BYTES: usize = 1 << 20;

// ---- The buttons and the actions ----

/// The buttons in the game's order of their icons (the original's `draw_button_icons`, with the controller's own Create,
/// touch pad and Options in Select's and Start's places): each one's name in the pictures and its button.
const CONTROLS: usize = 13;
const CONTROL: [(&[u8], Buttons); CONTROLS] = [
    (b"triangle", Buttons::NORTH),
    (b"circle", Buttons::EAST),
    (b"cross", Buttons::SOUTH),
    (b"square", Buttons::WEST),
    (b"create", Buttons::SELECT),
    (b"pad", Buttons::TOUCH_PAD),
    (b"lstick", Buttons::L3),
    (b"rstick", Buttons::R3),
    (b"options", Buttons::START),
    (b"l2", Buttons::L2),
    (b"r2", Buttons::R2),
    (b"l1", Buttons::L1),
    (b"r1", Buttons::R1),
];
const TRIANGLE: usize = 0;
const SQUARE: usize = 3;
const CREATE: usize = 4;
const PAD: usize = 5;
const LEFT_STICK: usize = 6;
const RIGHT_STICK: usize = 7;
const OPTIONS: usize = 8;
const L2: usize = 9;
const R2: usize = 10;
const L1: usize = 11;
const R1: usize = 12;
/// The buttons that, pressed while a button is being chosen, choose themselves (Cross keeps, Circle drops, the D-pad
/// moves, the left stick is never given), in the order looked at.
const JUMPS: [usize; 10] = [TRIANGLE, SQUARE, L1, R1, L2, R2, CREATE, OPTIONS, RIGHT_STICK, PAD];

/// The buttons an action can be given, in their order: all but the left stick.
fn givable() -> impl Iterator<Item = usize> {
    (0..CONTROLS).filter(|&c| c != LEFT_STICK)
}

/// The 14 actions' names, the original's (Enter, Cancel and Skip are the menus', the rest play's).
const ACTIONS: usize = 14;
const ACTION_NAMES: [&[u8]; ACTIONS] =
    [b"Enter", b"Cancel", b"Skip", b"Action", b"Aim", b"Light", b"Run", b"View", b"Step_L", b"Step_R", b"Pause", b"Item", b"Map", b"Option"];
const ENTER: usize = 0;
const CANCEL: usize = 1;
const SKIP: usize = 2;
const FIRST_PLAY: usize = 3;
/// The left side's rows: Exit, then the Types.
const LEFT_NAMES: [&[u8]; 4] = [b"Exit", b"Type_1", b"Type_2", b"Type_3"];

// ---- The screen's places ----

const TITLE: &[u8] = b"CONTROLLER_CONFIG";
const TITLE_Y: i32 = 8;
/// Exit and the Types: their bullets' left, the first one's top, 16 apart; a name 24 right of its bullet.
const LEFT_X: i32 = 10;
const LEFT_Y: i32 = 158;
const ROW_STEP: i32 = 16;
const LEFT_NAME: i32 = 24;
/// The list: its bullets' left, its first row's top, a name 22 right of its bullet, 11 rows shown, 6 more after Skip
/// (the original's space parting the menus' buttons from play's); the icons from 266, 14 apart, 2 under a row's top.
const LIST_X: i32 = 170;
const LIST_Y: i32 = 36;
const LIST_NAME: i32 = 22;
const ROWS: usize = 11;
const SKIP_GAP: i32 = 6;
const ICONS_X: i32 = 266;
const ICON_STEP: i32 = 14;
const ICON_Y: i32 = 2;
/// A row being changed whose icons and arrows would run off the screen: its icons close up to 10 apart, then move left
/// (14 clear of its name); the right arrow reaches 11 past the last icon.
const CLOSEST_STEP: i32 = 10;
const ARROW_REACH: i32 = 11;
/// The icons: 12 x 11, at x 116 of the game's picture of them, one a row of 16 (`ICON_ROW`).
const ICON_W: i32 = 12;
const ICON_H: i32 = 11;
/// The scroll arrows: centred between the list's bullets and the screen's right, the upper one 9 over the list.
const SCROLL_X: i32 = (LIST_X + 316) / 2;
const SCROLL_UP_Y: i32 = LIST_Y - 9;
/// A refusal: the refused action's icons blink for 24 frames, 4 off and 4 on; the button being chosen shows 20 frames of
/// every 30.
const REFUSAL: u32 = 24;
const BLINK: u32 = 4;
const CHOSEN_CYCLE: u32 = 30;
const CHOSEN_SHOWN: u32 = 20;

// ---- The screen's state ----

/// The screen while it is open: the side the cursor is on (the list, or Exit and the Types), the row chosen on each
/// side, the list's first row shown, the button being chosen for the chosen action, a refusal (the action and the
/// frame it ends), the frames since it opened, whether it is leaving; the controller's pictures and the icons on the
/// GPU (the icons' load while it is asked), the canvas's screen before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    on_list: bool,
    left: usize,
    action: usize,
    first: usize,
    choosing: Option<usize>,
    refused: Option<(usize, u32)>,
    tick: u32,
    leaving: bool,
    pictures: Option<Pictures>,
    icons: Option<TexId>,
    icons_load: Option<LoadId>,
    screen_before: Option<Screen>,
}

/// As the page opens: the cursor on the list's Enter, Type 1 the left side's row.
impl Default for Config {
    fn default() -> Config {
        Config {
            on_list: true,
            left: 1,
            action: ENTER,
            first: 0,
            choosing: None,
            refused: None,
            tick: 0,
            leaving: false,
            pictures: None,
            icons: None,
            icons_load: None,
            screen_before: None,
        }
    }
}

/// The controller's pictures as one picture on the GPU: the base's place in it and on the screen, then each piece's
/// with the buttons it is drawn for (each a bit of `CONTROL`'s order), in the file's order.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pictures {
    tex: TexId,
    base: Piece,
    pieces: Vec<(Piece, u16)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece {
    src: Rect,
    at: Point,
}

// ---- Opening, a frame, leaving ----

/// The screen opens (the Options faded out): the pictures read and put on the GPU, the icons' picture asked aside (in
/// at the next frame), the canvas to 320 x 240, the fade-in.
pub(super) fn open(w: &mut World, services: &mut Services<'_>) {
    let pictures = make_pictures(services);
    if pictures.is_none() {
        eprintln!("[options] the controller's pictures did not read: the screen without them");
    }
    let name = w.data.record_name(ICONS_FILE);
    let icons_load = Some(crate::files::request_picture_aside(services.loads, &name));
    w.options_screen.controller = Config { pictures, icons_load, screen_before: Some(services.canvas.screen()), ..Config::default() };
    services.canvas.set_screen(SCREEN);
    fade::continue_fade(w, true, false);
}

/// A frame of the screen: the icons once in, its buttons (none while it fades out), then drawn; faded out after
/// leaving, the pictures and icons let go, the canvas back, and back to the Options.
pub(super) fn frame(w: &mut World, services: &mut Services<'_>, links: &mut Links) {
    take_icons(w, services);
    w.options_screen.controller.tick += 1;
    if !w.options_screen.controller.leaving {
        control(w, services);
    } else if fade::faded_out(w) {
        let s = &mut w.options_screen.controller;
        for tex in [s.pictures.take().map(|p| p.tex), s.icons.take()].into_iter().flatten() {
            services.textures.remove(tex);
        }
        if let Some(id) = s.icons_load.take() {
            services.loads.let_go(id);
        }
        if let Some(screen) = s.screen_before.take() {
            services.canvas.set_screen(screen);
        }
        fade::start_fade_in(w);
        set_step(w, LEAVE_CONTROLLER);
        return;
    }
    let s = &mut w.options_screen.controller;
    if s.refused.is_some_and(|(_, until)| s.tick >= until) {
        s.refused = None;
    }
    draw(w, services, links);
}

/// The icons' picture once in: the screen's icons made of it and put on the GPU (none if it came with nothing).
fn take_icons(w: &mut World, services: &mut Services<'_>) {
    let Some(id) = w.options_screen.controller.icons_load else { return };
    let Some(picture) = crate::files::take_picture_aside(services.loads, id) else { return };
    w.options_screen.controller.icons_load = None;
    match picture {
        Some(picture) => w.options_screen.controller.icons = Some(services.textures.add(make_icons(&picture))),
        None => eprintln!("[options] the button icons' picture {}: none (the list without its icons)", w.data.record_name(ICONS_FILE)),
    }
}

/// The frame's buttons, the first that acts: Cross, Circle, the menus' four directions, a button choosing itself. Each
/// sounds as the game's controller screen did: a move, a confirm, a cancel, an error for a refusal.
fn control(w: &mut World, services: &mut Services<'_>) {
    let (_, pressed, _, menu) = pad(w);
    let sound = if pressed.any(Buttons::SOUTH) {
        confirm(w)
    } else if pressed.any(Buttons::EAST) {
        cancel(w)
    } else if menu.any(Buttons::MOVE_UP) {
        step(w, 0, -1)
    } else if menu.any(Buttons::MOVE_DOWN) {
        step(w, 0, 1)
    } else if menu.any(Buttons::MOVE_LEFT) {
        step(w, -1, 0)
    } else if menu.any(Buttons::MOVE_RIGHT) {
        step(w, 1, 0)
    } else {
        JUMPS.into_iter().find(|&c| pressed.any(CONTROL[c].1)).and_then(|c| jump(w, c))
    };
    if let Some(number) = sound {
        sound::request(w, services, number);
    }
}

/// Cross: the button being chosen given to the action or taken from it (refused: that action's icons blink); on an
/// action, a change begun with its first button (or Triangle); on a Type, the Type restored; on Exit, leaving.
fn confirm(w: &mut World) -> Option<i32> {
    let s = &mut w.options_screen.controller;
    if let Some(c) = s.choosing {
        if let Err(action) = bind(&mut w.options.controls, s.action, CONTROL[c].1) {
            s.refused = Some((action, s.tick + REFUSAL));
            return Some(SOUND_ERROR);
        }
        s.choosing = None;
    } else if s.on_list {
        let own = mask(w.options.controls[s.action]);
        s.choosing = givable().find(|&c| own & 1 << c != 0).or(givable().next());
    } else if s.left == 0 {
        return Some(leave(w));
    } else {
        let data = w.data.clone();
        settings::restore_controls(&mut w.options, &data, s.left - 1);
    }
    Some(SOUND_CONFIRM)
}

/// Circle: the change dropped; else to Exit; on Exit, leaving.
fn cancel(w: &mut World) -> Option<i32> {
    let s = &mut w.options_screen.controller;
    if s.choosing.take().is_none() {
        if s.on_list || s.left != 0 {
            (s.on_list, s.left) = (false, 0);
        } else {
            return Some(leave(w));
        }
    }
    Some(SOUND_CANCEL)
}

/// The screen left: it fades out (the original's cancel sound).
fn leave(w: &mut World) -> i32 {
    w.options_screen.controller.leaving = true;
    fade::continue_fade_out(w);
    SOUND_CANCEL
}

/// A direction: while a button is chosen, left and right go through the buttons; else up and down choose a row (round),
/// left and right change side.
fn step(w: &mut World, dx: i32, dy: i32) -> Option<i32> {
    let s = &mut w.options_screen.controller;
    match s.choosing {
        Some(_) if dx == 0 => return None,
        Some(c) => {
            let list: Vec<usize> = givable().collect();
            s.choosing = Some(cycle(&list, c, dx));
        }
        None if dx != 0 => s.on_list = !s.on_list,
        None if s.on_list => {
            s.action = (s.action as i32 + dy).rem_euclid(ACTIONS as i32) as usize;
            s.first = s.first.min(s.action).max((s.action + 1).saturating_sub(ROWS));
        }
        None => s.left = (s.left as i32 + dy).rem_euclid(LEFT_NAMES.len() as i32) as usize,
    }
    Some(SOUND_MOVE)
}

/// A button pressed while a button is chosen chooses itself.
fn jump(w: &mut World, control: usize) -> Option<i32> {
    let s = &mut w.options_screen.controller;
    if s.choosing.is_none_or(|c| c == control) {
        return None;
    }
    s.choosing = Some(control);
    Some(SOUND_MOVE)
}

/// The one after `value` in `list` going `d` (round; a value not in it counts as the first).
fn cycle<T: Copy + PartialEq>(list: &[T], value: T, d: i32) -> T {
    let n = list.len() as i32;
    let i = list.iter().position(|&v| v == value).unwrap_or(0) as i32;
    list[(i + d).rem_euclid(n) as usize]
}

/// `button` bound to `action` or unbound from it, as the original's screen did a button pressed on an action: one it
/// has is taken from it; one it has not is given to it, moving from the play action that has it (Enter and Cancel only
/// trade with each other, Skip takes any). An action that must keep a button won't lose its last: the action refused.
fn bind(controls: &mut [Buttons; ACTIONS], action: usize, button: Buttons) -> Result<(), usize> {
    let keeps_last = |controls: &[Buttons; ACTIONS], a: usize| needs_a_button(a as i32) && controls[a].without(button).is_empty();
    let owner = if controls[action].any(button) {
        if keeps_last(controls, action) {
            return Err(action);
        }
        controls[action] = controls[action].without(button);
        return Ok(());
    } else if action == ENTER || action == CANCEL {
        Some(ENTER + CANCEL - action).filter(|&other| controls[other].any(button))
    } else if action == SKIP {
        None
    } else {
        (FIRST_PLAY..ACTIONS).find(|&a| controls[a].any(button))
    };
    if let Some(owner) = owner {
        if keeps_last(controls, owner) {
            return Err(owner);
        }
        controls[owner] = controls[owner].without(button);
    }
    controls[action] = controls[action] | button;
    Ok(())
}

/// `buttons` as bits of `CONTROL`'s order (the D-pad has none: it is never given).
fn mask(buttons: Buttons) -> u16 {
    CONTROL.iter().enumerate().filter(|(_, (_, b))| buttons.any(*b)).fold(0, |m, (c, _)| m | 1 << c)
}

/// Whether a blink shows this frame: a refusal's on half; the button being chosen's 20 of 30.
fn refusal_shown(tick: u32) -> bool {
    tick / BLINK % 2 == 1
}

fn chosen_shown(tick: u32) -> bool {
    tick % CHOSEN_CYCLE < CHOSEN_SHOWN
}

// ---- The drawing ----

/// The frame's draws: the title, Exit and the Types, the list, the controller with its lit buttons.
fn draw(w: &mut World, services: &mut Services<'_>, links: &mut Links) {
    let s = w.options_screen.controller.clone();
    // The buttons as the list shows them: his, or (the cursor on a Type) that Type's before Cross keeps it.
    let shown = match (s.on_list, s.left) {
        (false, n @ 1..) => settings::layout_controls(&w.data, n - 1).unwrap_or(w.options.controls),
        _ => w.options.controls,
    };
    let title_x = CENTRE.x - brightness_rows::width(w, TITLE) / 2;
    write(w, services, title_x, TITLE_Y, TITLE);
    for (i, name) in LEFT_NAMES.into_iter().enumerate() {
        row(w, services, links, (LEFT_X, LEFT_Y + ROW_STEP * i as i32), LEFT_NAME, name, !s.on_list && s.left == i);
    }
    let mut y = LIST_Y;
    for a in s.first..(s.first + ROWS).min(ACTIONS) {
        let chosen = s.on_list && s.action == a;
        let end = row(w, services, links, (LIST_X, y), LIST_NAME, ACTION_NAMES[a], chosen);
        let mut set = mask(shown[a]);
        let mut hidden = 0;
        let choosing = s.choosing.filter(|_| chosen);
        if let Some(c) = choosing {
            set |= 1 << c;
            if !chosen_shown(s.tick) {
                hidden = 1 << c;
            }
        }
        if s.refused.is_some_and(|(r, _)| r == a) && !refusal_shown(s.tick) {
            hidden = set;
        }
        // Being changed, the icons and the arrows round them keep on the screen.
        let n = set.count_ones() as i32;
        let width = |step: i32| if n > 0 { step * (n - 1) + ICON_W } else { 0 };
        let (mut x, mut step) = (ICONS_X, ICON_STEP);
        let right = SCREEN.width as i32 - 1;
        if choosing.is_some() {
            while x + width(step) + ARROW_REACH > right && step > CLOSEST_STEP {
                step -= 1;
            }
            if x + width(step) + ARROW_REACH > right {
                x = (end + 14).max(right + 1 - ICON_W - width(step));
            }
        }
        let x0 = x;
        for c in (0..CONTROLS).filter(|c| set & 1 << c != 0) {
            if hidden & 1 << c == 0 {
                icon(w, links, c, x, y + ICON_Y);
            }
            x += step;
        }
        if choosing.is_some() {
            let x1 = x0 + width(step);
            arrow(links, [at(x0 - 12, y + 7), at(x0 - 5, y - 1), at(x0 - 5, y + 14)]);
            arrow(links, [at(x1 + 12, y + 7), at(x1 + 5, y - 1), at(x1 + 5, y + 14)]);
        }
        y += ROW_STEP + if a == SKIP { SKIP_GAP } else { 0 };
    }
    // The list goes on above, below: the game's arrow turned.
    let cx = SCROLL_X;
    if s.first > 0 {
        let y = SCROLL_UP_Y;
        arrow(links, [at(cx + 1, y), at(cx - 7, y + 7), at(cx + 8, y + 7)]);
    }
    if s.first + ROWS < ACTIONS {
        let y = y + 1;
        arrow(links, [at(cx + 1, y + 7), at(cx - 7, y), at(cx + 8, y)]);
    }
    if let Some(p) = &s.pictures {
        // On the list: the chosen action's buttons, or the button being chosen.
        let lit = match (s.on_list, s.choosing) {
            (false, _) => 0,
            (true, Some(c)) => 1 << c,
            (true, None) => mask(shown[s.action]),
        };
        draw_controller(links, p, lit);
    }
    text::set_string_colour(w, WHITE);
}

/// A row as the Options pages draw one: its bullet at (`x`, `y`), lit when chosen, its name `name_x` right of it, and
/// when chosen the underline from the bullet to the name's end; that end.
fn row(w: &mut World, services: &mut Services<'_>, links: &mut Links, (x, y): (i32, i32), name_x: i32, name: &[u8], chosen: bool) -> i32 {
    // The game's order of a bullet's corners: top left, bottom left, top right, bottom right.
    let quad = |a: i32, b: i32| [at(x + a, y + a), at(x + a, y + b), at(x + b, y + a), at(x + b, y + b)];
    draw_bullet(links, quad(1, 13), false, !chosen);
    draw_bullet(links, quad(0, 14), true, !chosen);
    write(w, services, x + name_x, y, name);
    let end = x + name_x + brightness_rows::width(w, name);
    if chosen {
        draw_highlight(links, [at(x, y + 15), at(end, y + 15)]);
    }
    end
}

/// An arrow with its tip and base's corners at `corners`: the game's arrow, steady in the page's blue.
fn arrow(links: &mut Links, corners: [Point; 3]) {
    const BLUE: Rgb = Rgb { r: 0, g: 40, b: 255 };
    links.link(overlay(ARROW_LAYER), Blend::Opaque, false, ARROW, Shape::Flat { corners: Corners::Three(corners), rgb: BLUE });
}

/// Button `c`'s icon, its top left at (`x`, `y`) of the screen (none before the icons are in).
fn icon(w: &World, links: &mut Links, c: usize, x: i32, y: i32) {
    let Some(tex) = w.options_screen.controller.icons else { return };
    let src = Rect { x: c as i32 * ICON_W, y: 0, width: ICON_W, height: ICON_H };
    let dst = [(0, 0), (ICON_W, 0), (0, ICON_H), (ICON_W, ICON_H)].map(|(dx, dy)| at(x + dx, y + dy));
    links.link(PICTURE_LAYER, Blend::Opaque, false, ICON, Shape::Picture { tex, src, dst, tint: Tint::NONE });
}

/// The base picture, then each piece whose buttons are all lit, in the file's order.
fn draw_controller(links: &mut Links, p: &Pictures, lit: u16) {
    // The first linked is drawn last.
    let pieces = p.pieces.iter().rev().filter(|(_, controls)| controls & !lit == 0).map(|(piece, _)| piece);
    for piece in pieces.chain([&p.base]) {
        let dst = corners(piece.at.x - CENTRE.x, piece.at.y - CENTRE.y, piece.src.width, piece.src.height);
        links.link(PICTURE_LAYER, Blend::Opaque, true, PICTURE, Shape::Picture { tex: p.tex, src: piece.src, dst, tint: Tint::NONE });
    }
}

/// The game's place (from the screen's centre) of the screen's pixel (`x`, `y`).
fn at(x: i32, y: i32) -> Point {
    Point { x: x - CENTRE.x, y: y - CENTRE.y }
}

/// `s` in the game's font in white, its top left at (`x`, `y`) of the screen: the game's strings are placed from the
/// top left of a 224-line screen (text.rs `CENTRE_Y`), this one's centre is 8 lower.
fn write(w: &mut World, services: &mut Services<'_>, x: i32, y: i32, s: &[u8]) {
    text::set_string_colour(w, WHITE);
    text::set_string_position(w, x, y + text::CENTRE_Y - CENTRE.y);
    text::draw_text(w, services.canvas, s);
}

// ---- The icons ----

/// Each button's row in the game's picture of the icons (the original's `draw_button_icons`: L2, R2, L1, R1, the face
/// buttons, Select, L3, R3, Start); none for the controller's own Create, Options and touch pad.
const ICON_ROW: [Option<i32>; CONTROLS] = [Some(4), Some(5), Some(6), Some(7), None, None, Some(9), Some(10), None, Some(0), Some(1), Some(2), Some(3)];
const TRIANGLE_ROW: i32 = 4;
/// Create and Options as the page draws them: Triangle's icon with its colour taken out (grey 74 over the face, below it
/// each texel's red), and their own marks in light grey 173 (Create's spark of three rays, Options' three lines).
const FACE_GREY: u8 = 74;
const FACE_ROWS: i32 = 5;
const MARK: u8 = 173;
const CREATE_MARK: [(i32, i32); 8] = [(3, 0), (4, 1), (5, 2), (6, 2), (7, 1), (8, 0), (5, 0), (6, 0)];
const OPTIONS_MARK: [(i32, i32); 12] = [(4, 0), (5, 0), (6, 0), (7, 0), (4, 2), (5, 2), (6, 2), (7, 2), (4, 4), (5, 4), (6, 4), (7, 4)];
/// The touch pad's icon as the page draws it, from its second row: the marks' greys (`pad_texel`; alpha 128, the game's
/// icons').
const PAD_ICON: [&[u8; 12]; 8] =
    [b".##########.", b"#hfffffffff#", b"#hfffffffff#", b"#hfffffffff#", b"#hfffffffff#", b".#Hhhhhhhh#.", b"..########..", b"..dddddddd.."];
const ICON_ALPHA: u8 = 128;

/// The screen's 13 icons in a row, in `CONTROL`'s order: the game's (`ICON_ROW`), Create and Options made of
/// Triangle's, the touch pad's own.
fn make_icons(picture: &Picture) -> Picture {
    let texel = |x: i32, y: i32| {
        let at = y as usize * picture.width as usize + x as usize;
        picture.texels.get(at).copied().unwrap_or_default()
    };
    let (width, height) = (CONTROLS as u32 * ICON_W as u32, ICON_H as u32);
    let mut texels = vec![[0u8; 4]; (width * height) as usize];
    for c in 0..CONTROLS {
        for y in 0..ICON_H {
            for x in 0..ICON_W {
                let t = match (ICON_ROW[c], c) {
                    (Some(row), _) => texel(ICON_X + x, row * 16 + y),
                    (None, PAD) => pad_texel(x, y),
                    (None, _) => {
                        let marks: &[(i32, i32)] = if c == CREATE { &CREATE_MARK } else { &OPTIONS_MARK };
                        face_texel(texel(ICON_X + x, TRIANGLE_ROW * 16 + y), x, y, marks)
                    }
                };
                texels[(y as u32 * width + c as u32 * ICON_W as u32 + x as u32) as usize] = t;
            }
        }
    }
    Picture { width, height, texels }
}

/// Create's or Options' texel (`x`, `y`) made of Triangle's `t`: a coloured texel grey (74 over the face, below it
/// its red), a mark's light grey; one Triangle does not draw stays undrawn.
fn face_texel(t: [u8; 4], x: i32, y: i32, marks: &[(i32, i32)]) -> [u8; 4] {
    if t[3] == 0 {
        return t;
    }
    let g = if marks.contains(&(x, y)) {
        MARK
    } else if t[0] == t[1] && t[1] == t[2] {
        return t;
    } else if y < FACE_ROWS {
        FACE_GREY
    } else {
        t[0]
    };
    [g, g, g, t[3]]
}

/// The touch pad's texel (`x`, `y`): its mark's grey, or undrawn.
fn pad_texel(x: i32, y: i32) -> [u8; 4] {
    let mark = usize::try_from(y - 1).ok().and_then(|r| PAD_ICON.get(r)).map_or(b'.', |r| r[x as usize]);
    match mark {
        b'#' => [41, 41, 41, ICON_ALPHA],
        b'f' => [74, 74, 74, ICON_ALPHA],
        b'h' => [132, 132, 132, ICON_ALPHA],
        b'H' => [173, 173, 173, ICON_ALPHA],
        b'd' => [16, 16, 16, ICON_ALPHA],
        _ => [0; 4],
    }
}

// ---- The controller's pictures ----

/// A picture of the file: its name, its top left on the screen, its size, its texels.
struct Part {
    name: Vec<u8>,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    texels: Vec<[u8; 4]>,
}

/// The file's pictures: "CCP2", their count, then each one's name (its length first), its place and size (16 bits
/// each, little-endian: x, y, width, height) and its texels (RGBA, a texel drawn where its alpha is not 0). The first is
/// the base; each other's name is the buttons it is drawn for, joined by "+".
fn parts() -> Option<Vec<Part>> {
    let raw = zstd::bulk::decompress(PICTURES, MOST_BYTES).ok()?;
    let (&count, mut rest) = raw.strip_prefix(b"CCP2")?.split_first()?;
    let mut parts = Vec::new();
    for _ in 0..count {
        let (&n, r) = rest.split_first()?;
        let (name, r) = r.split_at_checked(n as usize)?;
        let (head, r) = r.split_at_checked(8)?;
        let field = |i: usize| i16::from_le_bytes([head[2 * i], head[2 * i + 1]]);
        let (width, height) = (field(2) as u16 as u32, field(3) as u16 as u32);
        let (texels, r) = r.split_at_checked(width as usize * height as usize * 4)?;
        let texels = texels.chunks_exact(4).map(|t| [t[0], t[1], t[2], t[3]]).collect();
        parts.push(Part { name: name.to_vec(), x: field(0).into(), y: field(1).into(), width, height, texels });
        rest = r;
    }
    Some(parts)
}

/// The buttons a piece's name gives, as bits of `CONTROL`'s order (none for a name not of them).
fn buttons_named(name: &[u8]) -> Option<u16> {
    name.split(|&b| b == b'+').try_fold(0, |m, part| Some(m | 1 << CONTROL.iter().position(|(n, _)| *n == part)?))
}

/// The pictures read and put on the GPU as one: the base on top, the pieces in a row under it (none if the file does
/// not read, or its first is not the base or another's name not buttons).
fn make_pictures(services: &mut Services<'_>) -> Option<Pictures> {
    let parts = parts()?;
    let (base, rest) = parts.split_first()?;
    if base.name != b"base" {
        return None;
    }
    let controls = rest.iter().map(|p| buttons_named(&p.name)).collect::<Option<Vec<_>>>()?;
    let width = base.width.max(rest.iter().map(|p| p.width).sum());
    let height = base.height + rest.iter().map(|p| p.height).max().unwrap_or(0);
    let mut texels = vec![[0u8; 4]; width as usize * height as usize];
    let mut put = |part: &Part, x: u32, y: u32| {
        for row in 0..part.height {
            let from = (row * part.width) as usize;
            let to = ((y + row) * width + x) as usize;
            texels[to..to + part.width as usize].copy_from_slice(&part.texels[from..from + part.width as usize]);
        }
        Piece { src: Rect { x: x as i32, y: y as i32, width: part.width as i32, height: part.height as i32 }, at: Point { x: part.x, y: part.y } }
    };
    let base_piece = put(base, 0, 0);
    let mut x = 0;
    let pieces = rest
        .iter()
        .zip(controls)
        .map(|(p, controls)| {
            let piece = put(p, x, base.height);
            x += p.width;
            (piece, controls)
        })
        .collect();
    let tex = services.textures.add(Picture { width, height, texels });
    Some(Pictures { tex, base: base_piece, pieces })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pictures read: the base first, then each button's own piece, then pieces for sets of buttons, every name of
    /// the buttons and every piece inside the screen.
    #[test]
    fn the_pictures() {
        let parts = parts().expect("the pictures read");
        assert_eq!(parts[0].name, b"base");
        let controls: Vec<u16> = parts[1..].iter().map(|p| buttons_named(&p.name).expect("buttons")).collect();
        assert_eq!(controls[..CONTROLS], (0..CONTROLS).map(|c| 1 << c).collect::<Vec<u16>>()[..], "each button's own, in order");
        assert!(controls[CONTROLS..].iter().all(|m| m.count_ones() > 1), "then sets");
        for p in &parts {
            assert!(p.x >= 0 && p.y >= 0 && p.x + p.width as i32 <= 320 && p.y + p.height as i32 <= 240, "{}", String::from_utf8_lossy(&p.name));
        }
        assert_eq!(buttons_named(b"l2+l1"), Some(1 << L2 | 1 << L1));
        assert_eq!(buttons_named(b"dpad"), None);
    }

    /// The original's binding: a play action given a button another has takes it (but not an action's last when it
    /// must keep one); Enter and Cancel only trade with each other; Skip takes any; a button an action has is taken
    /// from it, but not its last when it must keep one.
    #[test]
    fn a_button_bound() {
        const ACTION: usize = 3;
        const AIM: usize = 4;
        const RUN: usize = 6;
        let mut c = [Buttons::NONE; ACTIONS];
        (c[ENTER], c[CANCEL], c[ACTION], c[AIM], c[RUN]) = (Buttons::SOUTH, Buttons::EAST, Buttons::SOUTH, Buttons::R2, Buttons::WEST);
        assert_eq!(bind(&mut c, RUN, Buttons::SOUTH), Err(ACTION), "Action's last button");
        assert_eq!(bind(&mut c, RUN, Buttons::R1), Ok(()));
        assert_eq!(c[RUN], Buttons::WEST | Buttons::R1);
        assert_eq!(bind(&mut c, AIM, Buttons::WEST), Ok(()));
        assert_eq!((c[AIM], c[RUN]), (Buttons::R2 | Buttons::WEST, Buttons::R1), "taken from Run");
        assert_eq!(bind(&mut c, ENTER, Buttons::EAST), Err(CANCEL), "Cancel's last button");
        assert_eq!(bind(&mut c, ENTER, Buttons::WEST), Ok(()));
        assert_eq!((c[ENTER], c[AIM]), (Buttons::SOUTH | Buttons::WEST, Buttons::R2 | Buttons::WEST), "the menus' own: play keeps it");
        assert_eq!(bind(&mut c, SKIP, Buttons::SOUTH), Ok(()));
        assert_eq!((c[SKIP], c[ENTER]), (Buttons::SOUTH, Buttons::SOUTH | Buttons::WEST), "Skip takes any, from none");
        assert_eq!(bind(&mut c, AIM, Buttons::R2), Ok(()));
        assert_eq!(bind(&mut c, AIM, Buttons::WEST), Err(AIM), "Aim's last");
        assert_eq!(bind(&mut c, RUN, Buttons::R1), Ok(()));
        assert_eq!(c[RUN], Buttons::NONE, "Run may have none");
        assert_eq!(cycle(&[1, 2, 3], 3, 1), 1);
        assert_eq!(mask(Buttons::SOUTH | Buttons::TOUCH_PAD | Buttons::UP), 1 << 2 | 1 << PAD, "the D-pad has no bit");
    }

    /// The icons: Triangle's from the game's picture, Create made of it (its colour out, its marks in), the touch pad's
    /// own.
    #[test]
    fn the_icons() {
        let mut picture = Picture { width: 128, height: 192, texels: vec![[0; 4]; 128 * 192] };
        let put = |p: &mut Picture, x: i32, y: i32, t: [u8; 4]| p.texels[(y * 128 + x) as usize] = t;
        put(&mut picture, ICON_X + 3, 4 * 16, [24, 160, 80, 128]);
        put(&mut picture, ICON_X + 1, 4 * 16 + 6, [96, 32, 32, 128]);
        put(&mut picture, ICON_X + 5, 4 * 16 + 9, [60, 60, 60, 128]);
        let icons = make_icons(&picture);
        let at = |c: usize, x: i32, y: i32| icons.texels[(y * CONTROLS as i32 * ICON_W + c as i32 * ICON_W + x) as usize];
        assert_eq!(at(TRIANGLE, 3, 0), [24, 160, 80, 128]);
        assert_eq!(at(CREATE, 3, 0), [MARK, MARK, MARK, 128], "a mark");
        assert_eq!(at(CREATE, 1, 6), [96, 96, 96, 128], "below the face: its red");
        assert_eq!(at(OPTIONS, 5, 9), [60, 60, 60, 128], "grey kept");
        assert_eq!(at(OPTIONS, 4, 0), [0; 4], "a mark where Triangle has nothing: none");
        assert_eq!((at(PAD, 0, 0), at(PAD, 1, 1), at(PAD, 1, 2)), ([0; 4], [41, 41, 41, 128], [132, 132, 132, 128]));
    }
}
