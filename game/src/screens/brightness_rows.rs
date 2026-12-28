// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! Version 1's Black Level rows on the Brightness screen (the owner's Black Level, Nov 15; Version 1's
//! addons brightness_screen.rs, docs/notes/black-level.md). They set the World's `black_level` (engine::black_level),
//! which the picture takes at once and the settings file keeps (settings::keep_options).
//!
//! - The screen in two states (the owner, Dec 4, about 3:15 pm: "let's go with a simpler design ... the two
//!   designs"): the normal screen, with Black Level On or Off (below), and with HDR on the real pictures of the game in
//!   the place of the instruction, the bar and the small pictures, for every row (`real_picture`); HDR Off: the normal
//!   screen again.
//! - The strips-only screen (until Dec 4 Black Level Off's: the game's screen as it is, its full lines, its LEVEL text
//!   and arrows, with a BLACK LEVEL row under its LEVEL row, y 206) is hidden, its code kept ("we can just hide it,
//!   right? No need for us to drop it": `STRIPS_ONLY_SHOWN`).
//! - The normal screen: the rows LEVEL, BLACK LEVEL, LIT PLACES (indented) and COLOR (y 140 to 188; Black Level Off:
//!   LEVEL and BLACK LEVEL), the game's lines made a short bar (y 60 to 73) with the small pictures under it (with
//!   Black Level Off, drawn as play shows them then: without it), the game's own LEVEL text and arrows left out; with
//!   LIT PLACES chosen, its help in the instruction's place.
//! - Up and Down choose a row (round, the cursor's sound); on LEVEL, Left and Right are the game's; on BLACK LEVEL and
//!   LIT PLACES a press turns it on or off; on COLOR the game's repeat steps the level's COLOR by 1 (-50 to 100). What
//!   the rows take, the game does not get while it stays held. COLOR shows the level's own, else its base (37 while
//!   HDR is in use, else the table: engine::black_level, Version 1's rule); stepped back to its base it is unchanged.
//! - L1 (Default, on the hint line): the picture the game starts with (the owner, Dec 4: "Default brings back the
//!   picture the game starts with", `StartLook`): Black Level, LIT PLACES, every level's COLOR, HDR and HDR PEAK as a
//!   new player starts with them (Black Level's amount in lit places, not a row here, kept), and LEVEL 3 step by step
//!   through the game's own control (its Move sound at each step).
//!
//! - HDR's rows (Version 1's, the owner's HDR of Nov 15: engine::hdr): on a screen that can show light above white
//!   and with Black Level On, two more rows after COLOR: HDR (OFF, DARK ROOM, LIT ROOM: the look mastered for a dark
//!   or a lit room; a press steps it, round) and HDR PEAK (repeating as COLOR;
//!   dimmed in the game's dark grey and skipped by Up and Down while HDR is Off). With them (and AUTO ADJUST, below)
//!   the rows are at y 92 to 188 and the bar at y 44 to 51. Default sets HDR and HDR PEAK as the game starts with them. HDR PEAK's stored 1600 is
//!   the screen's own level on every screen, and the row shows the stored number's share of it in per cent, on every
//!   screen alike (engine::hdr `shown_peak`, `stepped_peak`): "100 %" at the default, in steps of 5 % (80 as stored)
//!   from 15 to 250; no nits (a game cannot know a screen's). A number off the steps (saved before) shows as the
//!   nearest whole per cent and moves onto them when the row is moved. The per cent sign (the game's font has none):
//!   a small o, the slash, a small o (`draw_per_cent`).
//! - AUTO ADJUST (the owner, Dec 4: "I need an explicit thing that I can click to automatically resize HDR in the
//!   game ... Press to automatically adjust ... Then it will give us, for example, the 100% is adjusted ... simple and
//!   understandable"): a seventh row under HDR PEAK, shown, dimmed and skipped as HDR PEAK is; its value "PRESS". A
//!   press on it (Left, Right, or the game's enter button, which the game then does not get) puts HDR PEAK on this
//!   screen's own level (the stored 1600, 100 %: the picture reads the window's screen each time it is drawn, so the
//!   lifts and the ceiling are that screen's at once) and nothing else, and the row answers for a moment
//!   (`ADJUSTED_FRAMES`) "ADJUSTED" with the level, "100 %". The screen had no room for a seventh row (the six rows
//!   end at y 204, the hint line starts at 206), so with HDR's rows everything above the hint line sits one row
//!   higher (16): the rows at y 92 to 188, the bar at 44 to 51, the small pictures at 55, and the game's picture
//!   with the instruction (`picture_up`: its lines at y 10 and 26); nothing is made smaller or closer.
//!
//! - Show the game (Version 1's, show_game.rs): from play, on the normal screen (Version 1's: with Black Level On), the
//!   hint line has the Select icon and "Show the game" (x 39, 55) left of Default; shown, the chosen row goes on the
//!   band's line (y 188), "n/N" in light grey ending at x 292 on that line, and the hint line keeps Default.
//!
//! - The five small pictures (Version 1's, on the normal screen: crate::previews): between the bar and the rows, 44 x 44
//!   at y 83, x 40 + 49 i; with HDR's rows the middle 32 x 32 of each at y 55; each a piece of a place the game was run
//!   to, laid by the app as play shows it at the screen's LEVEL (`draw_pictures`). With HDR on, two real pictures
//!   instead, side by side (the owner, Dec 4: "2 images ... adjacent to each other, so we can adjust them"): 158 x 84 of
//!   the game's pixels each of Nowhere's desk, the room with Harry's lamp and its flare, and Harry facing us with the
//!   whole flare (crate::previews `real`), from the screen's top to above the rows, laid the same way.

use engine::Services;
use engine::black_level::COLOUR_RANGE;
use engine::controller::Buttons;
use engine::draw2d::{Blend, DrawKind, Point, Rect, Rgb, Shape, Tint};

use super::{Links, SOUND_MOVE, WHITE, draw_arrow_at, menu_sound};
use crate::fade::{PICTURE_LAYER, overlay};
use crate::{World, text};

/// The rows: LEVEL, BLACK LEVEL, LIT PLACES, COLOR.
const LEVEL_ROW: usize = 0;
const BLACK_ROW: usize = 1;
const LIT_ROW: usize = 2;
const COLOUR_ROW: usize = 3;
const HDR_ROW: usize = 4;
const PEAK_ROW: usize = 5;
const ADJUST_ROW: usize = 6;

/// Black Level On: the labels' x, the values' centre, the rows' tops; LIT PLACES' label this far in.
const LABEL_X: i32 = 64;
const VALUE_X: i32 = 225;
const ROW_Y: [i32; 4] = [140, 156, 172, 188];
/// With HDR's rows: the seven rows' tops, and the bar; everything above the hint line one row (`UP7`) higher than the
/// six rows had it before AUTO ADJUST (the rows from 108, the bar at 60 to 67), the game's picture with it.
const ROW_Y7: [i32; 7] = [92, 108, 124, 140, 156, 172, 188];
const BAR_Y7: (i32, i32) = (44, 51);
const UP7: i32 = 16;
/// AUTO ADJUST's value, its answer after a press (in the label's place, the level in the value's), and for how many
/// frames the answer stays.
const ADJUST_VALUE: &[u8] = b"PRESS";
/// "PRESS" sits this far right of the other values' centre, so its left arrow clears the row's name (which ends where
/// BLACK LEVEL's does; "PRESS" is wider than ON or a number).
const ADJUST_VALUE_RIGHT: i32 = 8;
const ADJUSTED: &[u8] = b"ADJUSTED";
const ADJUSTED_FRAMES: u8 = 60;
const LIT_INDENT: i32 = 16;
const LABELS: [&[u8]; 7] = [b"LEVEL", b"BLACK_LEVEL", b"LIT_PLACES", b"COLOR", b"HDR", b"HDR_PEAK", b"AUTO_ADJUST"];
/// HDR's values as the row shows them.
const PROFILES: [&[u8]; 3] = [b"OFF", b"DARK_ROOM", b"LIT_ROOM"];
/// The game's dark grey (its string colour 1): HDR PEAK while HDR is Off.
const DARK_GREY: i32 = 1;
/// The arrows' inner edges at least this far out (the game's moved 28 to the right, so "BLACK LEVEL" fits).
const ARROW_IN: (i32, i32) = (204, 244);
/// An arrow's point this far out of its inner edge, its frame with it (`arrows`).
const ARROW_OUT: i32 = 9;
/// Show the game's band: a value's right arrow stays this far left of "n/N".
const COUNT_GAP: i32 = 3;
/// A wide value's arrows this far from it; where it has to make room for "n/N" the closer (AUTO ADJUST's PRESS fits so
/// between the row's name and the count).
const ARROW_NEAR: (i32, i32) = (5, 3);
/// LIT PLACES' help, two lines centred on the screen at these tops, over a black rectangle hiding the instruction (x, y,
/// width, height).
const LIT_HELP: [&[u8]; 2] = [b"Black_level_in_lit_places,_such_as", b"the_cafe_and_the_town_by_day"];
const LIT_HELP_Y: [i32; 2] = [26, 42];
const HELP_COVER: (i32, i32, i32, i32) = (16, 24, 288, 36);
/// Black Level Off: the BLACK LEVEL row under the game's LEVEL row; its label, value centre and arrows.
const OFF_ROW_Y: i32 = 206;
const OFF_LABEL_X: i32 = 80;
const OFF_VALUE_X: i32 = 240;
const OFF_ARROW_IN: (i32, i32) = (220, 260);
/// Black Level On: the game's lines as a bar, its top and bottom (`bar_y`).
const BAR_Y: (i32, i32) = (60, 73);
/// Places count from the screen's centre.
const CENTRE: (i32, i32) = (160, 112);

/// In front of the pictures, behind every other overlay.
const COVER_LAYER: i32 = 15;
const COVER: DrawKind = DrawKind(32);

/// The directions as the rows read them and keep them from the game: the game's own, the pad's and the stick's.
const UP_DOWN: Buttons = Buttons(
    Buttons::MOVE_UP.0 | Buttons::MOVE_DOWN.0 | Buttons::UP.0 | Buttons::DOWN.0 | Buttons::LEFT_STICK_UP.0 | Buttons::LEFT_STICK_DOWN.0,
);
const LEFT_RIGHT: Buttons = Buttons(
    Buttons::MOVE_LEFT.0
        | Buttons::MOVE_RIGHT.0
        | Buttons::LEFT.0
        | Buttons::RIGHT.0
        | Buttons::LEFT_STICK_LEFT.0
        | Buttons::LEFT_STICK_RIGHT.0,
);
/// The game's resets go through as they are.
const RESET_ALL: Buttons = Buttons(
    Buttons::SELECT.0 | Buttons::START.0 | Buttons::L2.0 | Buttons::R2.0 | Buttons::L1.0 | Buttons::R1.0,
);
const RESET_HOLD: Buttons = Buttons(Buttons::SELECT.0 | Buttons::START.0);

/// The rows' state: the chosen row, the buttons kept from the game until they are let go, Default's run; the game's
/// Controller screen picture of the buttons (asked aside: `keep_icon`) and where the visible part of its L1 and Select
/// icons starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rows {
    pub chosen: usize,
    pub kept: Buttons,
    pub default: Option<DefaultRun>,
    pub icon_load: Option<engine::loads::LoadId>,
    /// None: not in yet; Some(None): the picture came with nothing.
    pub icon: Option<Option<(engine::draw2d::TexId, [Point; 2])>>,
    /// AUTO ADJUST was pressed: the frames its answer still shows.
    pub adjusted: u8,
}

/// What Default (L1) brings back (the owner, Dec 4: "the picture the game starts with"): Black Level's and HDR's
/// settings as a new player starts with them, which the app gives at its start (`from_settings` of the settings a new
/// player starts with: the settings the app carries where it carries them, the packaged app's; else none, the game's
/// own defaults: Black Level On, every level's COLOR its base, HDR Off, HDR PEAK 1600).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartLook {
    pub black_level: engine::black_level::BlackLevel,
    pub hdr: engine::hdr::Hdr,
}

impl StartLook {
    pub fn from_settings(settings: &engine::settings::Settings) -> StartLook {
        StartLook {
            black_level: engine::black_level::BlackLevel::from_settings(settings),
            hdr: engine::hdr::Hdr::from_settings(settings),
        }
    }
}

/// Default setting LEVEL 3 through the game's own control: a step holds Left or Right (toward 3) until the game's level
/// changes, then nothing for `DEFAULT_GAP` frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultRun {
    Gap(u32),
    Press { toward: Buttons, from: u8, held_for: u32 },
}

/// Default: the frames of nothing between LEVEL's steps, and the most a step is held.
const DEFAULT_GAP: u32 = 2;
const DEFAULT_HOLD: u32 = 12;
/// The default Brightness Level.
const DEFAULT_LEVEL: u8 = 3;
/// The hint line (Black Level On): "Default" at y 206, 16 right of the L1 icon, whose visible part starts at y 210 and at
/// this x (from play: right of where Version 1's Show the game is; from the title: the line's middle).
const HINT_Y: i32 = 206;
const ICON_Y: i32 = 210;
const ICON_TEXT: i32 = 16;
const DEFAULT_X_PLAY: i32 = 203;
const DEFAULT_X_TITLE: i32 = 121;

/// The hint line's icons: their rows in the Controller screen's picture (`draw_button_icons`: L1's and Select's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Icon {
    L1,
    Select,
}

impl Icon {
    fn row(self) -> i32 {
        match self {
            Icon::L1 => 2,
            Icon::Select => 8,
        }
    }
}

/// The rows Up and Down step through: LEVEL and BLACK LEVEL with Black Level Off, all four with it On; with HDR's rows
/// HDR too, and HDR PEAK and AUTO ADJUST while HDR is on.
pub(super) fn count(w: &World) -> usize {
    match (w.black_level.on, hdr_rows(w), w.hdr.profile != engine::hdr::Profile::Off) {
        (false, _, _) => 2,
        (true, false, _) => 4,
        (true, true, false) => 5,
        (true, true, true) => 7,
    }
}

/// The strips-only screen is shown (Black Level Off's until Dec 4): hidden (the owner, Dec 4), its code kept.
const STRIPS_ONLY_SHOWN: bool = false;

/// The strips-only screen is up: never while it is hidden (`STRIPS_ONLY_SHOWN`), else with Black Level Off.
pub(super) fn strips_only(w: &World) -> bool {
    STRIPS_ONLY_SHOWN && !w.black_level.on
}

/// The real pictures of the game in the place of the instruction, the bar and the small pictures (the owner, Dec 4:
/// "when we invoke HDR, you will give me the HDR image"): while HDR is in use, whichever row is chosen.
pub(super) fn real_picture(w: &World) -> bool {
    hdr_in_use(w)
}

/// HDR's rows are shown: Black Level On, on a screen that can show light above white.
fn hdr_rows(w: &World) -> bool {
    w.black_level.on && w.hdr_screen
}

/// HDR is in use (Version 1's): on, with Black Level On, on a screen that can show light above white.
fn hdr_in_use(w: &World) -> bool {
    w.hdr.in_use(w.black_level.on) && w.hdr_screen
}

/// The bar's top and bottom (Black Level On).
pub(super) fn bar_y(w: &World) -> (i32, i32) {
    if hdr_rows(w) { BAR_Y7 } else { BAR_Y }
}

/// How far up the game's Brightness picture (its instruction) is drawn: with HDR's rows one row, with everything else
/// above the hint line (`UP7`).
pub(super) fn picture_up(w: &World) -> i32 {
    if hdr_rows(w) { UP7 } else { 0 }
}

/// Each time the screen comes up: LEVEL chosen, nothing kept, no Default running.
pub(super) fn begin(w: &mut World) {
    let r = &mut w.options_screen.black_level_rows;
    (r.chosen, r.kept, r.default, r.adjusted) = (0, Buttons::NONE, None, 0);
}

/// The game's Controller screen picture of the buttons, asked of the loads aside from the game's own reads (so the game's
/// file queue and its waits stay the game's), once; where the visible part of its L1 and Select icons starts in their
/// 12 x 12 places.
pub(super) fn keep_icon(w: &mut World, services: &mut Services<'_>) {
    let r = &w.options_screen.black_level_rows;
    if r.icon.is_some() {
        return;
    }
    let Some(id) = r.icon_load else {
        let name = w.data.record_name(super::ICONS_FILE);
        w.options_screen.black_level_rows.icon_load = Some(crate::files::request_picture_aside(services.loads, &name));
        return;
    };
    let Some(picture) = crate::files::take_picture_aside(services.loads, id) else { return };
    let Some(picture) = picture else {
        eprintln!("[brightness] the button icons' picture {}: none (the hint line without its icons)", w.data.record_name(super::ICONS_FILE));
        w.options_screen.black_level_rows.icon = Some(None);
        return;
    };
    let start = [Icon::L1, Icon::Select].map(|icon| {
        let (x0, y0) = (super::ICON_X, icon.row() * 16);
        let mut start = Point { x: super::ICON_SIZE, y: super::ICON_SIZE };
        for y in 0..super::ICON_SIZE {
            for x in 0..super::ICON_SIZE {
                let at = (y0 + y) as usize * picture.width as usize + (x0 + x) as usize;
                if picture.texels.get(at).is_some_and(|t| t[3] != 0) {
                    (start.x, start.y) = (start.x.min(x), start.y.min(y));
                }
            }
        }
        start
    });
    let tex = services.textures.add(picture);
    w.options_screen.black_level_rows.icon = Some(Some((tex, start)));
}

/// The icon `icon` on the hint line, its visible part's top left at (`x`, y 210); in front of the pictures, or (`front`)
/// of Show the game's band.
pub(super) fn draw_icon(w: &World, links: &mut Links, icon: Icon, x: i32, front: bool) {
    let Some(Some((tex, starts))) = w.options_screen.black_level_rows.icon else { return };
    let start = starts[icon as usize];
    let size = super::ICON_SIZE;
    let src = Rect { x: super::ICON_X, y: icon.row() * 16, width: size, height: size };
    let (left, top) = (x - start.x - CENTRE.0, ICON_Y - start.y - CENTRE.1);
    let dst = [(0, 0), (size, 0), (0, size), (size, size)].map(|(dx, dy)| Point { x: left + dx, y: top + dy });
    let layer = if front { overlay(super::show_game::ICON_LAYER) } else { PICTURE_LAYER };
    links.link(layer, Blend::Opaque, false, super::ICON, Shape::Picture { tex, src, dst, tint: Tint::NONE });
}

/// "Default" and its L1 icon on the hint line: right of Show the game from play (a game to show), in the line's middle
/// from the title.
fn draw_default(w: &mut World, services: &mut Services<'_>, links: &mut Links) {
    let x = if super::show_game::available(w) { DEFAULT_X_PLAY } else { DEFAULT_X_TITLE };
    write(w, services, x + ICON_TEXT, HINT_Y, b"Default");
    draw_icon(w, links, Icon::L1, x, super::show_game::shown(w));
}

/// A frame of the rows, before the game's: on the screen's step that takes the controller (`taking`), Up and Down
/// choose a row and the chosen row takes Left and Right; L1 (Default) sets Black Level, LIT PLACES, every level's
/// COLOR, HDR and HDR PEAK as the game starts with them (`StartLook`), and LEVEL 3. Returns the buttons the game does
/// not get this frame, and those it gets instead (Default's steps of LEVEL).
pub(super) fn control(w: &mut World, services: &mut Services<'_>, taking: bool) -> (Buttons, Buttons) {
    let (held, pressed, repeated, _) = super::pad(w);
    let (enter, cancel) = (super::enter(w), super::cancel(w));
    let level = w.options.brightness;
    let rows = count(w);
    let r = &mut w.options_screen.black_level_rows;
    r.kept &= held;
    r.chosen = r.chosen.min(rows - 1);
    r.adjusted = r.adjusted.saturating_sub(1);
    if !taking {
        r.default = None;
        return (r.kept, Buttons::NONE);
    }
    if held.contains(RESET_HOLD) || held.contains(RESET_ALL) {
        (r.kept, r.default) = (Buttons::NONE, None);
        return (r.kept, Buttons::NONE);
    }
    if let Some(run) = r.default {
        // The player's buttons are kept from the game while Default runs.
        r.kept = held;
        let (next, give) = match run {
            DefaultRun::Gap(t) if t + 1 < DEFAULT_GAP => (Some(DefaultRun::Gap(t + 1)), Buttons::NONE),
            DefaultRun::Gap(_) if level == DEFAULT_LEVEL => (None, Buttons::NONE),
            DefaultRun::Gap(_) => {
                let toward = if level > DEFAULT_LEVEL { Buttons::MOVE_LEFT } else { Buttons::MOVE_RIGHT };
                (Some(DefaultRun::Press { toward, from: level, held_for: 1 }), toward)
            }
            DefaultRun::Press { from, .. } if level != from => (Some(DefaultRun::Gap(0)), Buttons::NONE),
            DefaultRun::Press { held_for, .. } if held_for >= DEFAULT_HOLD => {
                eprintln!("[brightness] Default: the game's level stayed {level}");
                (None, Buttons::NONE)
            }
            DefaultRun::Press { toward, from, held_for } => {
                (Some(DefaultRun::Press { toward, from, held_for: held_for + 1 }), toward)
            }
        };
        r.default = next;
        return (r.kept, give);
    }
    if pressed.any(Buttons::L1) && !(enter | cancel).any(Buttons::L1) {
        r.kept |= Buttons::L1;
        r.adjusted = 0;
        let b = &mut w.black_level;
        let start = w.start_look;
        let defaults = engine::black_level::BlackLevel { lit_amount: b.lit_amount, ..start.black_level };
        let changed = *b != defaults || w.hdr != start.hdr;
        *b = defaults;
        w.hdr = start.hdr;
        let kept = r.kept;
        if level != DEFAULT_LEVEL {
            // The game plays its own Move at each step.
            r.default = Some(DefaultRun::Gap(0));
        } else if changed {
            menu_sound(w, services, SOUND_MOVE);
        }
        return (kept, Buttons::NONE);
    }
    let mut keep = Buttons::NONE;
    let mut moved = false;
    // Up and Down repeat while held, as the game's own lists (the owner, Nov 30).
    if repeated.any(Buttons::MOVE_UP | Buttons::MOVE_DOWN) {
        keep |= held & UP_DOWN;
        r.chosen = if repeated.any(Buttons::MOVE_UP) { (r.chosen + rows - 1) % rows } else { (r.chosen + 1) % rows };
        moved = true;
    } else if r.chosen != LEVEL_ROW {
        keep |= held & LEFT_RIGHT;
        let b = &mut w.black_level;
        match r.chosen {
            BLACK_ROW | LIT_ROW if pressed.any(Buttons::MOVE_LEFT | Buttons::MOVE_RIGHT) => {
                let setting = if r.chosen == BLACK_ROW { &mut b.on } else { &mut b.lit_places };
                *setting = !*setting;
                moved = true;
            }
            HDR_ROW if pressed.any(Buttons::MOVE_LEFT | Buttons::MOVE_RIGHT) => {
                let h = &mut w.hdr;
                h.profile = h.profile.stepped(if pressed.any(Buttons::MOVE_RIGHT) { 1 } else { -1 });
                moved = true;
            }
            // AUTO ADJUST: a press (Left, Right, or the game's enter, kept from the game while this row is chosen) puts
            // HDR PEAK on this screen's own level, and the row answers for a moment.
            ADJUST_ROW => {
                keep |= held & enter;
                if pressed.any(Buttons::MOVE_LEFT | Buttons::MOVE_RIGHT | enter) {
                    w.hdr.peak = engine::hdr::PEAK_DEFAULT;
                    r.adjusted = ADJUSTED_FRAMES;
                    moved = true;
                }
            }
            PEAK_ROW => {
                let step = match (repeated.any(Buttons::MOVE_LEFT), repeated.any(Buttons::MOVE_RIGHT)) {
                    (true, false) => -1,
                    (false, true) => 1,
                    _ => 0,
                };
                let new = engine::hdr::stepped_peak(w.hdr.peak, step);
                let h = &mut w.hdr;
                if new != h.peak {
                    h.peak = new;
                    // (AUTO ADJUST's answer states the level its press put: gone with it.)
                    r.adjusted = 0;
                    moved = true;
                }
            }
            COLOUR_ROW => {
                let step = match (repeated.any(Buttons::MOVE_LEFT), repeated.any(Buttons::MOVE_RIGHT)) {
                    (true, false) => -1,
                    (false, true) => 1,
                    _ => 0,
                };
                let level = w.options.brightness.min(7);
                let hdr = w.hdr.in_use(b.on) && w.hdr_screen;
                let old = b.colour(level, hdr);
                let new = (old + step).clamp(COLOUR_RANGE.0, COLOUR_RANGE.1);
                if new != old {
                    b.set_colour(level, new, hdr);
                    moved = true;
                }
            }
            _ => {}
        }
    }
    let rows = count(w);
    let r = &mut w.options_screen.black_level_rows;
    // (HDR Off: HDR PEAK can't stay chosen.)
    r.chosen = r.chosen.min(rows - 1);
    r.kept |= keep;
    let kept = r.kept;
    if moved {
        menu_sound(w, services, SOUND_MOVE);
    }
    (kept, Buttons::NONE)
}

/// The game's lines drawn as the bar (the normal screen).
pub(super) fn as_bar(w: &World) -> bool {
    !strips_only(w)
}

/// The game's own LEVEL text drawn (the strips-only screen).
pub(super) fn game_level_text(w: &World) -> bool {
    strips_only(w)
}

/// The game's own arrows drawn (the strips-only screen with LEVEL chosen).
pub(super) fn game_arrows(w: &World) -> bool {
    strips_only(w) && w.options_screen.black_level_rows.chosen == LEVEL_ROW
}

/// The width of `s` in the game's font.
pub(super) fn width(w: &World, s: &[u8]) -> i32 {
    s.iter()
        .map(|&c| match c {
            b'_' => 6,
            // The font draws `&` as its `^` and `!` as its `\`.
            b'&' => text::glyph_width_of(w, b'^' - b'\'') + 6,
            b'!' => text::glyph_width_of(w, b'\\' - b'\''),
            b'\''..=b'z' => text::glyph_width_of(w, c - b'\''),
            _ => 0,
        })
        .sum()
}

/// `s` in white with its top left at (`x`, `y`) on the screen.
fn write(w: &mut World, services: &mut Services<'_>, x: i32, y: i32, s: &[u8]) {
    write_in(w, services, x, y, s, WHITE);
}

/// `s` in the game's string colour `colour` with its top left at (`x`, `y`) on the screen.
fn write_in(w: &mut World, services: &mut Services<'_>, x: i32, y: i32, s: &[u8], colour: i32) {
    text::set_string_colour(w, colour);
    text::set_string_position(w, x, y);
    text::draw_text(w, services.canvas, s);
}

/// The rows' part of the frame: their names and values, the chosen one's arrows (the one held framed), LIT PLACES'
/// help.
pub(super) fn draw(w: &mut World, services: &mut Services<'_>, links: &mut Links) {
    let (held, _, _, _) = super::pad(w);
    let chosen = w.options_screen.black_level_rows.chosen;
    let b = w.black_level;
    if strips_only(w) {
        let value = b"OFF";
        let x = OFF_VALUE_X - width(w, value) / 2;
        write(w, services, OFF_LABEL_X, OFF_ROW_Y, b"BLACK_LEVEL");
        write(w, services, x, OFF_ROW_Y, value);
        if chosen == BLACK_ROW {
            let inner = (OFF_ARROW_IN.0.min(x - 5), OFF_ARROW_IN.1.max(x + width(w, value) + 5));
            arrows(w, links, held, inner, OFF_ROW_Y);
        }
        return;
    }
    let tops: &[i32] = if hdr_rows(w) { &ROW_Y7 } else { &ROW_Y };
    // (Black Level Off: LEVEL and BLACK LEVEL, the rows Up and Down step through.)
    let shown = if b.on { tops.len() } else { count(w) };
    for (row, &y) in tops.iter().enumerate().take(shown) {
        draw_row(w, services, links, row, y, row == chosen, None);
    }
    draw_pictures(w, services);
    // The hint line: Show the game (from play), Default.
    if super::show_game::available(w) {
        super::show_game::draw_hint(w, services, links, false);
    }
    draw_default(w, services, links);
    // (With the real pictures the help would lie under them: views are laid over the screen's 2D.)
    if chosen == LIT_ROW && !real_picture(w) {
        let up = picture_up(w);
        let (x, y, cw, ch) = HELP_COVER;
        let rect = Rect { x: x - CENTRE.0, y: y - up - CENTRE.1, width: cw, height: ch };
        links.link(overlay(COVER_LAYER), Blend::Opaque, false, COVER, Shape::Fill { rect, rgb: Rgb::default() });
        for (line, &y) in LIT_HELP.iter().zip(&LIT_HELP_Y) {
            let x = CENTRE.0 - width(w, line) / 2;
            write(w, services, x, y - up, line);
        }
    }
}

/// The five small pictures (the normal screen): their places, x 40 + 49 i at y 83, 44 x 44; with HDR's rows the middle
/// 32 x 32 of each (6 in), at y 55. The two real pictures (HDR on) from the screen's top, side by side across it with a
/// gap of 4 between them (their pieces' size: crate::previews::REAL), down to above the rows (y 92).
const PICTURES_X: i32 = 40;
const PICTURES_STEP: i32 = 49;
const PICTURES_Y: [i32; 2] = [83, 55];
const PICTURES_CROP: i32 = 32;
const REAL_Y: i32 = 0;
const REAL_GAP: i32 = 4;

/// The five small pictures, or the two real pictures with HDR on, as views of the places the game was run to
/// (crate::previews), at the screen's LEVEL; the screen's fade over them is set as it lies over the 2D (show_game.rs
/// `after_pass`).
fn draw_pictures(w: &World, services: &mut Services<'_>) {
    let level = w.options.brightness.min(7);
    if real_picture(w) {
        let pieces = crate::previews::real();
        let mut x = (320 - REAL_GAP - pieces.iter().map(|(_, src)| src.width).sum::<i32>()) / 2;
        for (place, src) in pieces {
            let dst = Rect { x, y: REAL_Y, width: src.width, height: src.height };
            services.canvas.views.push(engine::draw2d::View { scene: place as u8, src, dst, level, fade: (0, false) });
            x += src.width + REAL_GAP;
        }
        return;
    }
    let six = hdr_rows(w);
    let inset = if six { (crate::previews::PIECE - PICTURES_CROP) / 2 } else { 0 };
    let size = crate::previews::PIECE - 2 * inset;
    for i in 0..crate::previews::PIECES.len() {
        let (place, piece) = crate::previews::piece(i);
        let src = Rect { x: piece.x + inset, y: piece.y + inset, width: size, height: size };
        let dst = Rect { x: PICTURES_X + PICTURES_STEP * i as i32 + inset, y: PICTURES_Y[six as usize], width: size, height: size };
        let view = engine::draw2d::View { scene: place as u8, src, dst, level, fade: (0, false) };
        services.canvas.views.push(view);
    }
}

/// Row `row`'s name and value (HDR PEAK and AUTO ADJUST dimmed while HDR is Off) with its top at `y`, the arrows when it is the chosen
/// one (`arrows_on`). With something right of it that starts at `end`, a value whose right arrow would reach it stands as
/// far left as keeps it clear.
fn draw_row(w: &mut World, services: &mut Services<'_>, links: &mut Links, row: usize, y: i32, arrows_on: bool, end: Option<i32>) {
    let (held, _, _, _) = super::pad(w);
    let b = w.black_level;
    let on_off = |on: bool| if on { b"ON".to_vec() } else { b"OFF".to_vec() };
    let level = w.options.brightness.min(7);
    let h = w.hdr;
    // (AUTO ADJUST just pressed: its answer, "ADJUSTED" and the level.)
    let adjusted = row == ADJUST_ROW && w.options_screen.black_level_rows.adjusted > 0 && h.profile != engine::hdr::Profile::Off;
    let value = match row {
        LEVEL_ROW => level.to_string().into_bytes(),
        BLACK_ROW => on_off(b.on),
        LIT_ROW => on_off(b.lit_places),
        COLOUR_ROW => b.colour(level, hdr_in_use(w)).to_string().into_bytes(),
        HDR_ROW => PROFILES[h.profile as usize].to_vec(),
        PEAK_ROW => engine::hdr::shown_peak(h.peak).to_string().into_bytes(),
        _ if adjusted => engine::hdr::shown_peak(h.peak).to_string().into_bytes(),
        _ => ADJUST_VALUE.to_vec(),
    };
    let per_cent = row == PEAK_ROW || adjusted;
    // (A per cent sign after the number: the two centred together.)
    let sign = if per_cent { PER_CENT_GAP + per_cent_width(w) } else { 0 };
    let right = if row == ADJUST_ROW && !adjusted { ADJUST_VALUE_RIGHT } else { 0 };
    let x = VALUE_X + right - (width(w, &value) + sign) / 2;
    let wide = width(w, &value) + sign;
    let (x, near) = match end {
        Some(end) if x + wide + ARROW_NEAR.0 + ARROW_OUT > end => (end - ARROW_OUT - ARROW_NEAR.1 - wide, ARROW_NEAR.1),
        _ => (x, ARROW_NEAR.0),
    };
    let indent = if row == LIT_ROW { LIT_INDENT } else { 0 };
    let dimmed = (row == PEAK_ROW || row == ADJUST_ROW) && h.profile == engine::hdr::Profile::Off;
    write_in(w, services, LABEL_X + indent, y, if adjusted { ADJUSTED } else { LABELS[row] }, if dimmed { DARK_GREY } else { WHITE });
    write_in(w, services, x, y, &value, if dimmed { DARK_GREY } else { WHITE });
    if per_cent {
        draw_per_cent(w, services, x + width(w, &value) + PER_CENT_GAP, y, if dimmed { DARK_GREY } else { WHITE });
    }
    if arrows_on {
        let inner = (ARROW_IN.0.min(x - near), ARROW_IN.1.max(x + wide + near));
        arrows(w, links, held, inner, y);
    }
}

/// The per cent sign after HDR PEAK's number, this far right of the number. The game's
/// font has no such glyph: its slash at full size, a small o (half the font's size) at the slash's top left and
/// another at its bottom right, as text (the same draws, the same colour and lift as the number).
const PER_CENT_GAP: i32 = 3;
const PER_CENT_SMALL: (i32, i32) = (1, 2);
/// The small o's box is half a glyph's (6 x 8), its ink in the box's lower part: the upper one's top this far above
/// the row's top, the lower one's this far below it; the slash this far right of the sign's left, the lower o this
/// far right of the slash's left.
const PER_CENT_UPPER_UP: i32 = 1;
const PER_CENT_LOWER_DOWN: i32 = 6;
const PER_CENT_SLASH_IN: i32 = 3;
const PER_CENT_LOWER_IN: i32 = 4;

/// The sign's width: the slash's place, the slash, and the lower o's part past it.
fn per_cent_width(w: &World) -> i32 {
    PER_CENT_SLASH_IN + PER_CENT_LOWER_IN + width(w, b"o") * PER_CENT_SMALL.0 / PER_CENT_SMALL.1
}

/// The per cent sign with its left at `x` on the row whose top is `y`, in the game's string colour `colour`.
fn draw_per_cent(w: &mut World, services: &mut Services<'_>, x: i32, y: i32, colour: i32) {
    text::draw_scaled(w, services.canvas, x, y - PER_CENT_UPPER_UP, PER_CENT_SMALL, colour, "o");
    write_in(w, services, x + PER_CENT_SLASH_IN, y, b"/", colour);
    text::draw_scaled(w, services.canvas, x + PER_CENT_SLASH_IN + PER_CENT_LOWER_IN, y + PER_CENT_LOWER_DOWN, PER_CENT_SMALL, colour, "o");
}

/// Show the game's band (show_game.rs): the chosen row (of those Up and Down step through: Black Level Off, LEVEL and
/// BLACK LEVEL) at the band's line `y`, with Black Level On's places, and Default on the hint line. Returns which row
/// it is and of how many.
pub(super) fn draw_band_row(w: &mut World, services: &mut Services<'_>, links: &mut Links, y: i32) -> (usize, usize) {
    let rows = count(w);
    let chosen = w.options_screen.black_level_rows.chosen.min(rows - 1);
    let end = super::show_game::count_left(w, chosen, rows) - COUNT_GAP;
    draw_row(w, services, links, chosen, y, true, Some(end));
    draw_default(w, services, links);
    (chosen, rows)
}

/// The two flashing arrows either side of a row's value, their inner edges at `left` and `right`, the row's top `y`;
/// the one Left or Right holds framed in steady cyan, under it.
pub(super) fn arrows(w: &World, links: &mut Links, held: Buttons, (left, right): (i32, i32), y: i32) {
    let (l, r, y) = (left - CENTRE.0, right - CENTRE.0, y - CENTRE.1);
    let p = |x: i32, y: i32| Point { x, y };
    draw_arrow_at(w, links, [p(r + 8, y + 6), p(r, y - 2), p(r, y + 14)], true);
    draw_arrow_at(w, links, [p(l - 8, y + 6), p(l, y - 2), p(l, y + 14)], true);
    if held.any(Buttons::MOVE_RIGHT) {
        draw_arrow_at(w, links, [p(r + 9, y + 6), p(r - 1, y - 4), p(r - 1, y + 16)], false);
    }
    if held.any(Buttons::MOVE_LEFT) {
        draw_arrow_at(w, links, [p(l - 9, y + 6), p(l + 1, y - 4), p(l + 1, y + 16)], false);
    }
}
