// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! Show the game (Version 1's, its addons brightness_screen.rs and settings_page.rs; the owner's word, Nov 21: "I want
//! also to have a button to switch to the game while I'm removing or editing things... for all of the settings so we
//! can just compare them"; docs/notes/show-the-game.md): on every settings page reached from play, Select shows the
//! last picture of play behind a small band holding the row being changed, drawn with the settings as they are now;
//! Select again brings the page back. One rule for every page:
//!
//! - Kept (`after_pass`): at each step of play proper (in game, in gameplay, the world drawn; in the first moments after
//!   a door or a scene, before play has had one, the step the menu itself was opened in), the scene the step handed
//!   over, its 2D draws but the Brightness Level's grey and the screen's fade, and the place's share of that grey (its lighting's
//!   brightness). Not kept: the frame operations that lay an earlier picture again (blur, relit, trail, the kept
//!   picture) and the step's question to its picture (sight): nothing of the game's rules sees the picture shown.
//!   Kept whole, with what is for a wide picture's sides alone (`Frame::sides`): the step is drawn, in play and shown
//!   here, less what its picture does not reach at that moment (`Frame::fit`), so Widescreen switched on while the game
//!   is shown finds the sides as play has them. The one thing a kept step cannot hold for another width is the lens
//!   flare of a light beside the game's own screen (its strength is the picture's answer): `flare_again`.
//! - Shown, on the page Select turned it on: the kept scene handed over again each step, its grey laid at the game's
//!   Brightness Level by the game's own formula (`screen_brightness`), so every setting of the picture acts on it as in
//!   play. The page goes on as it is (its controls, its sounds, its state); its own draws are taken off (`band`) and
//!   the band drawn instead: x 24 to 295, y 184 to the bottom, the picture under it at a quarter (two black averages);
//!   the page's chosen row on its line (y 188), the hint line (y 206: the Select icon at x 39 and "Hide the game"), and
//!   "n/N" (which of the rows Up and Down step through) in light grey ending at x 292, on the hint line, or on the row's
//!   line where the hint line holds the page's own button (the Brightness screen's Default). The screen's fade lies
//!   over all of it, and HDR lifts it as play (frame.rs `shows`).
//! - The page up from play has the hint line (y 206, the Select icon and "Show the game"): the Brightness screen's and
//!   the Graphics page's (brightness_rows.rs, graphics_page.rs: everything above it 16 higher, Version 1's lift), and the
//!   game's lists' (`list_hint`: the Options list at the Graphics page's places, 16 higher as that page; Extra Options
//!   as they are).
//! - Each page comes up with the game hidden, and leaving the Options hides it.
//! - Available on the Options reached from play (in game, or from the item screen) once a picture is kept; never from
//!   the title. Select is the game's for nothing on these pages; where the player gave it to enter, cancel or the
//!   options button it stays theirs, and with Start held it is the game's reset.
//!
//! Left as the game has it: blood already spilt keeps its colour (the game chooses it as the blood falls), and View Mode
//! turns the camera only once play goes on.

use engine::Services;
use engine::controller::Buttons;
use engine::draw2d::{Blend, Draw, DrawKind, Point, Rect, Rgb, Screen, Shape};
use engine::scene::Frame;

use super::brightness_rows::{self, Icon};
use super::{Links, SOUND_CANCEL, SOUND_CONFIRM, WHITE, menu_sound, pad};
use crate::effects::flare;
use crate::fade::overlay;
use crate::{GameState, PlayState, World, text};

/// The settings pages Show the game is on: the Options' list, the extra options, the Brightness screen, the Graphics &
/// Music page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    List,
    Extra,
    Brightness,
    Graphics,
}

/// The last picture of play (`keep`), and the page it is shown on (none: hidden).
#[derive(Clone, Debug, Default)]
pub struct ShowGame {
    kept: Option<Kept>,
    on: Option<Page>,
}

/// A step of play as it was handed over: its scene, its 2D draws but the grey and the screen they are on, and the
/// place's share of the Brightness Level's grey (its lighting's brightness, 4096ths); the game's columns its picture
/// showed across, and whether its lens flare is of a light beside the game's own screen, so there or not by them.
#[derive(Clone, Debug)]
struct Kept {
    scene: Frame,
    draws: Vec<Draw>,
    screen: Screen,
    share: i16,
    columns: i32,
    flare_beside: bool,
}

/// The band (Version 1's): its left and right ends, its top (to the screen's bottom); the row's line and the hint line;
/// the Select icon's x and its text 16 to the right; where "n/N" ends.
pub(super) const BAND_X: (i32, i32) = (24, 296);
const BAND_Y: i32 = 184;
pub(super) const LINE_Y: i32 = 188;
pub(super) const HINT_Y: i32 = 206;
const SELECT_X: i32 = 39;
const ICON_TEXT: i32 = 16;
const COUNT_END: i32 = 292;
/// The game's light grey (its string colour 6): "n/N".
const LIGHT_GREY: i32 = 6;
/// The band's black, in front of the pictures and behind every other overlay; what it is among the draws.
const BAND_LAYER: i32 = 15;
/// The hint line's icons over the band.
pub(super) const ICON_LAYER: i32 = BAND_LAYER - 1;
const BAND: DrawKind = DrawKind(33);
/// The extra options' list: the first entry's top, the entries' step (the main list's rows stand at the Graphics page's
/// places: options.rs `main_row_y`); what of a list's row the band takes (its text, its setting's arrows, a volume bar)
/// within this far above and below its line.
const EXTRA_TOP: i32 = 64;
const LIST_STEP: i32 = 16;
const ROW_STRIP: (i32, i32) = (4, 18);
/// The lowest a list's underline may be with the hint line under it (Version 1's last row at 174 lifted from 190).
const LAST_UNDERLINE: i32 = 190;

/// The page the Options show now (its way in and out included), none on any other screen.
fn page_of(w: &World) -> Option<Page> {
    if w.states.game_state != GameState::Options {
        return None;
    }
    match w.states.steps[0] {
        super::MAIN
        | super::LEAVE
        | super::LEAVE_MAIN
        | super::ENTER_SCREEN_POSITION
        | super::ENTER_BRIGHTNESS
        | super::ENTER_CONTROLLER
        | super::ENTER_EXTRA
        | super::ENTER_GRAPHICS => Some(Page::List),
        super::EXTRA | super::LEAVE_EXTRA => Some(Page::Extra),
        super::BRIGHTNESS => Some(Page::Brightness),
        super::GRAPHICS | super::WAIT_GRAPHICS | super::LEAVE_GRAPHICS => Some(Page::Graphics),
        _ => None,
    }
}

/// A game to show: the Options reached from play (in game, or from the item screen), a picture of play kept.
pub(super) fn available(w: &World) -> bool {
    w.shown_game.kept.is_some() && matches!(w.states.previous, GameState::InGame | GameState::InventoryScreen)
}

/// The game is shown on the page up now.
pub(crate) fn shown(w: &World) -> bool {
    w.shown_game.on.is_some() && w.shown_game.on == page_of(w) && available(w)
}

/// Select on page `page` (in its own step, taking the controller): the game shown, or the page back.
pub(super) fn control(w: &mut World, services: &mut Services<'_>, page: Page) {
    let (held, pressed, _, _) = pad(w);
    let theirs = super::enter(w) | super::cancel(w) | super::option_button(w);
    if !pressed.any(Buttons::SELECT) || held.any(Buttons::START) || theirs.any(Buttons::SELECT) || !available(w) {
        return;
    }
    let showing = shown(w);
    w.shown_game.on = if showing { None } else { Some(page) };
    menu_sound(w, services, if showing { SOUND_CANCEL } else { SOUND_CONFIRM });
}

/// After a pass's hand-over (frame.rs): in play proper, the step kept; on a page showing the game, the kept step handed
/// over as this one's; the game hidden once its page is gone. A kept step is of the play it was taken in: whatever takes
/// the game on from there (a door, a scene, the title) lets it go, and a menu opened before play has had a step of its
/// own since has its own step kept, the world standing there as play left it.
pub(crate) fn after_pass(w: &mut World, services: &mut Services<'_>) {
    let world = services.scene.screen_effects;
    match (w.states.game_state, w.states.play_state) {
        (GameState::InGame, PlayState::Gameplay) if world => keep(w, services),
        (GameState::InGame, PlayState::Gameplay) => {}
        (GameState::InGame, PlayState::Paused | PlayState::OptionsMenu | PlayState::StatusMenu | PlayState::MapScreen) => {
            if world && w.shown_game.kept.is_none() {
                keep(w, services);
            }
        }
        (GameState::InGame | GameState::MainMenu, _) => w.shown_game.kept = None,
        _ if shown(w) => hand_over(w, services),
        _ => {}
    }
    if w.shown_game.on.is_some() && w.shown_game.on != page_of(w) {
        w.shown_game.on = None;
    }
    // The screen's fade over the views of other scenes (the Brightness screen's small pictures), as it lies over the 2D.
    let fade = services.canvas.draws().iter().find(|d| d.kind == crate::fade::kinds::FADE).and_then(|d| match d.shape {
        Shape::Fill { rgb, .. } => Some((rgb.r, d.blend == Blend::Add)),
        _ => None,
    });
    for v in &mut services.canvas.views {
        v.fade = fade.unwrap_or((0, false));
    }
    // What is handed for a wide picture's sides alone, kept with the step, left out where this picture has none of it.
    services.scene.fit(w.drawn_columns());
}

/// The step kept: its scene but what lays an earlier picture again and its question to the picture, its 2D draws but
/// the grey, the screen's fade (a pause in the first moments after a load kept a black picture) and, on a menu's own
/// step, the pause's text and rows, and the place's share of the grey.
fn keep(w: &mut World, services: &Services<'_>) {
    let share = w.environment.current.brightness;
    let (columns, flare_beside) = (w.drawn_columns(), flare::beside_the_screen(w));
    let k = w.shown_game.kept.get_or_insert_with(|| Kept { scene: Frame::default(), draws: Vec::new(), screen: Screen::default(), share: 0, columns: 0, flare_beside: false });
    k.scene.clone_from(services.scene);
    let scene = &mut k.scene;
    (scene.blur, scene.relit, scene.feedback, scene.kept, scene.sight) = (None, false, None, None, None);
    k.draws.clear();
    let menu = w.states.play_state != PlayState::Gameplay;
    let left_out = |kind: DrawKind| {
        kind == crate::map::GREY
            || kind == crate::fade::kinds::FADE
            || menu && [crate::fade::kinds::TEXT, super::HIGHLIGHT, super::BULLET].contains(&kind)
    };
    k.draws.extend(services.canvas.draws().iter().filter(|d| !left_out(d.kind)).copied());
    k.screen = services.canvas.screen();
    k.share = share;
    (k.columns, k.flare_beside) = (columns, flare_beside);
}

/// The kept step's lens flare is not what the picture shown now would have: its light lies beside the game's own screen,
/// and this picture is not as wide as play's was. The flare is then the game's own step's again, as in play (its light
/// asked of the picture shown, its strength a half step toward what the answer says), in place of the kept one.
fn flare_again(w: &World) -> bool {
    shown(w) && w.shown_game.kept.as_ref().is_some_and(|k| k.flare_beside && k.columns != w.drawn_columns())
}

/// The page's step has run: the lens flare placed again where the picture shown asks for it (`flare_again`), before the
/// pass steps it.
pub(crate) fn place_flare(w: &mut World) {
    if flare_again(w) {
        flare::place_again(w);
    }
}

/// The kept step handed over as this one's, its grey at the game's Brightness Level now; its 2D draws again (on the
/// screen they were drawn on).
fn hand_over(w: &World, services: &mut Services<'_>) {
    let Some(k) = &w.shown_game.kept else { return };
    let grey = crate::environment::screen_brightness(k.share, w.options.brightness);
    services.scene.clone_from(&k.scene);
    if flare_again(w) {
        let pieces = k.scene.items.iter().enumerate().filter(|(_, item)| flare::is_flares(item.id));
        services.scene.sides.extend(pieces.map(|(at, _)| (engine::scene::Handed::Item, at, i32::MAX)));
        flare::hand_over(w, services.scene);
    }
    services.scene.clock = engine::scene::Clock { step: u64::from(w.clock.ticks) };
    services.scene.environment.brightness = grey as f32 / 255.0;
    if k.screen == services.canvas.screen() {
        for d in &k.draws {
            services.canvas.add(*d);
        }
    }
    if k.scene.screen_effects {
        crate::map::lay_grey(grey, services.canvas);
    }
}

/// The hint line's Select part, "Show the game" (the page up) or "Hide the game" (the game shown).
pub(super) fn draw_hint(w: &mut World, services: &mut Services<'_>, links: &mut Links, showing: bool) {
    let s: &[u8] = if showing { b"Hide_the_game" } else { b"Show_the_game" };
    write(w, services, SELECT_X + ICON_TEXT, HINT_Y, s, WHITE);
    brightness_rows::draw_icon(w, links, Icon::Select, SELECT_X, showing);
}

/// The game's lists from play (a game to show): the hint line under them. The main list stands at the Graphics page's
/// places, already 16 higher over it (graphics_page.rs `places`); where the extra options' last row would reach it
/// (its underline below y 190), their own draws this step (from `page_draws` on: text, arrows, volume bars, underline
/// and bullets; not the picture and bands) 16 higher, as Version 1's page lifts everything above its hint line.
pub(super) fn list_hint(w: &mut World, services: &mut Services<'_>, page_draws: usize) {
    let lift = match page_of(w) {
        Some(Page::List) => false,
        Some(Page::Extra) => EXTRA_TOP + (w.options_screen.extra_entries - 1) * LIST_STEP + 14 > LAST_UNDERLINE,
        _ => return,
    };
    if !available(w) {
        return;
    }
    if lift {
        let lifted = [crate::fade::kinds::TEXT, super::ARROW, super::VOLUME_BAR, super::HIGHLIGHT, super::BULLET];
        let up = Point { x: 0, y: -super::graphics_page::HINT_LIFT };
        for d in services.canvas.take_from(page_draws) {
            let shape = if lifted.contains(&d.kind) { super::moved(d.shape, up) } else { d.shape };
            services.canvas.add(Draw { shape, ..d });
        }
    }
    let mut links = Links::default();
    draw_hint(w, services, &mut links, false);
    links.flush(services);
}

/// `s` in string colour `colour` with its top left at (`x`, `y`) on the screen, in the page's text layer.
fn write(w: &mut World, services: &mut Services<'_>, x: i32, y: i32, s: &[u8], colour: i32) {
    text::set_string_colour(w, colour);
    text::set_string_position(w, x, y);
    text::set_string_layer(w, super::TEXT_LAYER);
    text::draw_text(w, services.canvas, s);
}

/// The game shown: the page's own draws this step (`page`, on the canvas's places) are left out and the band drawn:
/// its black, the chosen row (the page's, on the band's line), the hint line and "n/N".
pub(super) fn band(w: &mut World, services: &mut Services<'_>, page: &[Draw]) {
    let Some(on) = w.shown_game.on else { return };
    services.canvas.views.clear();
    let mut links = Links::default();
    let rect = Rect { x: BAND_X.0 - 160, y: BAND_Y - 112, width: BAND_X.1 - BAND_X.0, height: 224 - BAND_Y };
    for _ in 0..2 {
        links.link(overlay(BAND_LAYER), Blend::Average, false, BAND, Shape::Fill { rect, rgb: Rgb::default() });
    }
    let ((chosen, count), count_y) = match on {
        Page::Brightness => (brightness_rows::draw_band_row(w, services, &mut links, LINE_Y), LINE_Y),
        Page::Graphics => (super::graphics_page::draw_band_row(w, services, &mut links, LINE_Y), HINT_Y),
        Page::List | Page::Extra => {
            let o = &w.options_screen;
            let (chosen, count, top) = match on {
                Page::List => (o.main_chosen, super::MAIN_ENTRIES, super::main_row_y(w, o.main_chosen).unwrap_or(0)),
                _ => (o.extra_chosen, o.extra_entries, EXTRA_TOP + o.extra_chosen * LIST_STEP),
            };
            moved_row(services, page, top);
            ((chosen.max(0) as usize, count.max(1) as usize), HINT_Y)
        }
    };
    draw_hint(w, services, &mut links, true);
    let x = count_left(w, chosen, count);
    write(w, services, x, count_y, &count_text(chosen, count), LIGHT_GREY);
    links.flush(services);
}

/// "n/N": the chosen row's number and how many there are.
fn count_text(chosen: usize, count: usize) -> Vec<u8> {
    format!("{}/{count}", chosen + 1).into_bytes()
}

/// Where "n/N" starts on the band: it ends at `COUNT_END`.
pub(super) fn count_left(w: &World, chosen: usize, count: usize) -> i32 {
    COUNT_END - brightness_rows::width(w, &count_text(chosen, count))
}

/// The row of a game's list whose text's top is `top`, as the list drew it this step (its text, its setting's arrows,
/// its volume bar: what lies within `ROW_STRIP` of it), moved down to the band's line.
fn moved_row(services: &mut Services<'_>, page: &[Draw], top: i32) {
    let kinds = [crate::fade::kinds::TEXT, super::ARROW, super::VOLUME_BAR];
    let dy = LINE_Y - top;
    for d in page.iter().filter(|d| kinds.contains(&d.kind)) {
        let Some((y0, y1)) = rows_of(&d.shape) else { continue };
        if y0 >= top - ROW_STRIP.0 && y1 <= top + ROW_STRIP.1 {
            services.canvas.add(Draw { shape: super::moved(d.shape, Point { x: 0, y: dy }), ..*d });
        }
    }
}

/// The top and bottom of a 2D shape (a plane's none).
fn rows_of(shape: &Shape) -> Option<(i32, i32)> {
    let span = |ys: &mut dyn Iterator<Item = i32>| ys.fold(None, |s: Option<(i32, i32)>, y| Some(s.map_or((y, y), |(a, b)| (a.min(y), b.max(y)))));
    match *shape {
        Shape::Fill { rect, .. } => Some((rect.y, rect.y + rect.height)),
        Shape::Picture { dst, .. } => span(&mut dst.iter().map(|p| p.y)),
        Shape::Flat { corners, .. } | Shape::Shaded { corners, .. } => match corners {
            engine::draw2d::Corners::Three(c) => span(&mut c.iter().map(|p| p.y)),
            engine::draw2d::Corners::Four(c) => span(&mut c.iter().map(|p| p.y)),
        },
        Shape::Line { from, to, .. } => Some((from.y.min(to.y), from.y.max(to.y))),
        Shape::OnPlane { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chars::testing::{data, with_services, world};
    use engine::picture::Widescreen;

    /// The lens flare of a light beside the game's own screen, the game shown: none with Widescreen off, as play had it; on,
    /// it comes up as in play, once the picture shown answers that its light is in sight; off again, the kept step's own. A light on the
    /// game's screen keeps its flare as it was.
    #[test]
    fn the_flare_of_a_light_in_the_sides() {
        with_services(std::path::Path::new("/nonexistent"), |s| {
            for (x, beside) in [(13_600, true), (4096, false)] {
                let mut w = world(data());
                (w.light.kind, w.light.lens_flare) = (crate::environment::POINT_LIGHT, 4096);
                (w.light.place, w.light.direction) = ([x, 0, 4 * 4096], [0, 0, -4096]);
                (w.screen_size, w.screen_lines) = ([1920, 1080], 1080);
                (w.camera.smooth, w.clock.ticks) = (crate::camera::mode::SETTLE, 10);
                // A step of the game: play's, or the page's with the game shown; its picture finds the light in sight
                // where it asks.
                let step = |w: &mut World, s: &mut Services<'_>, page: bool| {
                    let asked = s.scene.sight.is_some().then_some((u64::from(w.clock.ticks), true));
                    flare::answered(w, asked);
                    w.clock.ticks += 1;
                    s.scene.clear();
                    if page {
                        place_flare(w);
                    } else {
                        s.scene.screen_effects = true;
                        flare::place(w);
                    }
                    flare::update(w);
                    flare::hand_over(w, s.scene);
                    after_pass(w, s);
                    s.scene.items.clone()
                };
                (w.states.game_state, w.states.play_state) = (GameState::InGame, PlayState::Gameplay);
                let played = (0..12).map(|_| step(&mut w, s, false)).last().unwrap();
                let kept = w.shown_game.kept.as_ref().unwrap();
                let white_pixel = |items: &[engine::scene::Item]| items.iter().filter(|i| i.picture.as_str().is_empty()).count();
                let pieces = |items: &[engine::scene::Item]| items.iter().filter(|i| flare::is_flares(i.id)).count() - white_pixel(items);
                assert_eq!((kept.flare_beside, pieces(&played) > 3), (beside, !beside), "{x}: play with Widescreen off");
                (w.states.game_state, w.states.previous, w.states.steps[0]) = (GameState::Options, GameState::InGame, super::super::GRAPHICS);
                w.shown_game.on = Some(Page::Graphics);
                let kept = step(&mut w, s, true);
                assert_eq!(kept, played, "{x}: shown as it was played");
                w.picture.widescreen = Widescreen::On;
                let wide = (0..12).map(|_| step(&mut w, s, true)).last().unwrap();
                assert!(pieces(&wide) > 3, "{x}: the light in sight, its flare whole");
                assert_eq!(wide == played, !beside);
                w.picture.widescreen = Widescreen::Off;
                assert_eq!(step(&mut w, s, true), played, "{x}: off again");
            }
        });
    }
}
