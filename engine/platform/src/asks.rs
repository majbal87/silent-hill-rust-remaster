// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! What the app asks of its window between pictures, and what the window tells back. The app switches full screen
//! (the settings file's `fullscreen`) and closes the window (the app ends); the window says whether it is in full
//! screen now (the green button, Cmd+F and Cmd+Ctrl+F switch it too). The app also asks for the most pictures a second
//! (the game's Frame Rate row; none: the screen's own rate), and the window tells its screen's rate. Shared on the main thread: the Mac's window
//! (`mac::run_window`) hands it to the app's parts and looks at it after each picture. The window also says whether the
//! Mac shows it at all now (`off_screen`), a word the sound's thread reads too.

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub struct WindowAsks {
    /// Full screen in (true) or out, asked and not yet taken by the window.
    fullscreen: Cell<Option<bool>>,
    /// The window closed (the app ends).
    close: Cell<bool>,
    /// The window's full screen as it last said.
    in_fullscreen: Cell<bool>,
    /// The most pictures a second asked (none: the screen's own rate), and whether the window has yet to take it.
    most_pictures: Cell<Option<u32>>,
    pictures_asked: Cell<bool>,
    /// The refreshes a second of the screen the window is on, as it last said (0: not said).
    screen_rate: Cell<u32>,
    /// The Mac shows none of the window now (hidden, minimised, on another Space, wholly covered, the screen asleep),
    /// as the window last said. Shared with the sound, which holds with the game then (engine_sound `hold`).
    off_screen: Arc<AtomicBool>,
    /// Bars asked each side of the game's 4:3 picture in a window, as its screen's full screen has them.
    side_bars: Cell<bool>,
    /// A wide picture asked in a window: the window in its screen's own shape.
    wide: Cell<bool>,
    /// The side bars the window holds now, as it last said (`set_bars_held`; none: none held).
    bars_held: Cell<Option<([u32; 2], u32)>>,
    /// The pixels to a point of the screen the window is on, as it last said (0: not said).
    scale: Cell<f64>,
}

/// What the app asks its window to be beside the game's 4:3 picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sides {
    /// A wide picture's sides (`WindowAsks::set_wide`): the window in its screen's full screen's shape, all of it the
    /// picture's.
    pub wide: bool,
    /// Bars beside the picture (`WindowAsks::set_side_bars`).
    pub bars: bool,
}

impl Sides {
    pub fn any(self) -> bool {
        self.wide || self.bars
    }
}

/// The points a window `width` x `height` points grows wider by so that a bar `share` of its 4:3 picture's width
/// stands each side of the picture (each side whole points, so the picture stays on the screen's pixels it was on;
/// none where its own bars are that wide already).
pub fn widened_by(width: f64, height: f64, share: f64) -> f64 {
    let picture = (height * 4.0 / 3.0).min(width);
    let own = (width - picture) / 2.0;
    2.0 * (picture * share - own - 1e-6).ceil().max(0.0)
}

/// A window `width` x `height` points that holds `given` points of side bars already (0: none yet; the window is
/// asked again whenever its size changed), on a screen whose full screen's bar is `share` of its picture: its own
/// width (what it has without the bars and goes back to: the picture is laid by it), and its width with the bars.
/// The bars it holds stay its bars at any size the player gives it (the rest is its own); it grows only where they
/// lack what its own width asks (`widened_by`), and is never made narrower than the player made it.
pub fn with_bars(width: f64, height: f64, given: f64, share: f64) -> (f64, f64) {
    let own = (width - given.max(0.0)).max(1.0);
    (own, width.max(own + widened_by(own, height, share)))
}

/// As `with_bars`, for a window holding `held` side bars (their points, and the share of the screen they were asked on;
/// none: none held yet) that is now on a screen whose full screen's bar is `share`. On the screen they were asked on:
/// `with_bars`. On another (the window moved there): what that screen asked for its own width is given back and this
/// screen's is asked (`widened_by`), narrower or wider, so the bars are this screen's and a move back gives the first
/// screen's again; its own width (the picture is laid by it) is kept, and what the player made of the bars stays.
pub fn with_bars_on(width: f64, height: f64, held: Option<(f64, f64)>, share: f64) -> (f64, f64) {
    match held {
        Some((given, was)) if was != share => {
            let own = (width - given.max(0.0)).max(1.0);
            let given = (given + widened_by(own, height, share) - widened_by(own, height, was)).max(0.0);
            with_bars(own + given, height, given, share)
        }
        held => with_bars(width, height, held.map_or(0.0, |(given, _)| given), share),
    }
}

/// What a window holds beside its own size (`SideBars`), in points: a wide picture's sides and the bars beside the
/// picture as they were given, whatever the window's size lets be seen of them now; what was asked for them, and the
/// bar share of the screen they were asked on.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    asked: Sides,
    wide: f64,
    bars: f64,
    share: f64,
    /// The empty height taken off a window taller than its 4:3 picture as it went wide (above and below alike).
    bands: f64,
    /// The size it was made with them (none: they were asked at a size the player gave it).
    made: Option<[f64; 2]>,
}

impl Held {
    /// The window is `width` x `height` points as it was made with these: no one sized it since.
    fn untouched(&self, width: f64, height: f64) -> bool {
        self.made.is_some_and(|made| near(made, [width, height]))
    }
}

/// A window's parts at a size, in points: its own width, a wide picture's sides, the bars beside the picture, and its
/// height.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Parts {
    own: f64,
    wide: f64,
    bars: f64,
    height: f64,
}

impl Parts {
    fn width(self) -> f64 {
        self.own + self.wide + self.bars
    }
}

/// What a window `width` x `height` points that holds `held` is without it: its own size. As it was made with them, all
/// they are; sized by the player since, the bars, and of a wide picture's sides at most what stands beside the 4:3
/// picture, so giving them back never makes that picture smaller.
fn without(width: f64, height: f64, held: Option<Held>) -> Parts {
    let Some(h) = held else { return Parts { own: width, wide: 0.0, bars: 0.0, height } };
    let bars = h.bars.min(width - 1.0).max(0.0);
    let (wide, bands) = if h.untouched(width, height) { (h.wide, h.bands) } else { (h.wide.min(width - bars - height * 4.0 / 3.0).max(0.0), 0.0) };
    Parts { own: (width - bars - wide).max(1.0), wide, bars, height: height + bands }
}

/// A window `width` x `height` points that holds `held`, asked `asked` on a screen whose full screen's bar is `share`
/// and that has `room` points across for windows: the parts it is to have, and what it then holds. `whole`: it fills
/// its screen by the player's word (maximised), and keeps that size whatever is asked.
///
/// Bars alone: `with_bars_on`. A wide picture, newly asked: the 4:3 picture stays as it is, what the window's own width
/// lacks of its screen's shape is added beside it (`widened_by`: the shape full screen gives), and the empty height
/// above and below the picture of a window taller than 4:3 is taken off (left there, the wider window would make that
/// picture larger). On another screen, as it was made: that one's sides in place of the first's. Sized by the player,
/// the window is theirs: its sides change no more by themselves. Bars beside a wide picture are as wide as beside the
/// 4:3 one, where the screen has room for them; those it holds already stay where it has not, and none are added.
fn sides_for(width: f64, height: f64, held: Option<Held>, asked: Sides, share: f64, room: f64, whole: bool) -> (Parts, Held) {
    if !asked.wide && held.is_none_or(|h| h.asked.bars && !h.asked.wide) {
        let (mut own, with) = with_bars_on(width, height, held.map(|h| (h.bars, h.share)), share);
        let mut bars = with - own;
        if whole && with > width {
            // (No wider: they are taken from its own width.)
            bars = 2.0 * ((width - width / (1.0 + 2.0 * share)) / 2.0).ceil();
            own = width - bars;
        }
        let given = held.filter(|h| h.share == share).map_or(bars, |h| h.bars.max(bars));
        return (Parts { own, wide: 0.0, bars, height }, Held { asked, wide: 0.0, bars: given, share, bands: 0.0, made: None });
    }
    let back = without(width, height, held);
    if whole {
        // (It has its screen's shape already, and no room beside it.)
        let parts = Parts { own: width, wide: 0.0, bars: 0.0, height };
        return (parts, Held { asked, wide: 0.0, bars: 0.0, share, bands: 0.0, made: None });
    }
    if !asked.wide {
        let bars = widened_by(back.own, back.height, share);
        return (Parts { bars, wide: 0.0, ..back }, Held { asked, wide: 0.0, bars, share, bands: 0.0, made: None });
    }
    let was = held.filter(|h| h.asked.wide);
    let untouched = held.is_none_or(|h| !h.asked.wide || h.untouched(width, height));
    let (mut parts, given, bands) = match was {
        Some(h) if h.share != share && untouched => {
            let wide = widened_by(back.own, height, share);
            (Parts { wide, height, ..back }, wide, h.bands)
        }
        Some(h) => (Parts { height, ..back }, h.wide, h.bands),
        None => {
            let bands = if share > 0.0 { 2.0 * ((back.height - back.own * 3.0 / 4.0) / 2.0).round().max(0.0) } else { 0.0 };
            let height = back.height - bands;
            let wide = widened_by(back.own, height, share);
            (Parts { wide, height, ..back }, wide, bands)
        }
    };
    parts.bars = 0.0;
    let mut bars = 0.0;
    if asked.bars {
        let lacks = 2.0 * ((parts.height * 4.0 / 3.0).min(parts.own) * share - 1e-6).ceil().max(0.0);
        let holds = was.filter(|h| h.asked.bars && h.share == share).map_or(0.0, |h| h.bars);
        let fits = parts.width() + lacks.max(holds) <= room + 0.5;
        bars = if fits { lacks.max(holds) } else { holds };
        parts.bars = if fits { bars } else { back.bars.min(holds) };
    }
    let size = [parts.width(), parts.height];
    let changed = held.is_none_or(|h| h.asked != asked) || (size[0] - width).abs() >= 0.5 || (size[1] - height).abs() >= 0.5;
    let made = if !changed { was.and_then(|h| h.made) } else { untouched.then_some(size) };
    (parts, Held { asked, wide: given, bars, share, bands, made })
}

/// How long a change of the window's width asked for its bars is waited for before the window is looked at again as
/// it is (the Mac makes it at once; a window it does not let grow keeps its size, and its bars are then taken from
/// its own width).
pub const BARS_WITHIN: Duration = Duration::from_millis(500);

/// What a window holding side bars is when they are looked at (`SideBars`): its inside's pixels, its pixels a point,
/// and where it stands (its corner, in pixels). They are looked at again whenever one of these changed: the player
/// dragged its edge, or moved it (perhaps onto a screen of another shape at the same pixels a point), or it came onto
/// a screen of other pixels a point, or it left full screen elsewhere.
pub type BarsSeen = ([u32; 2], f64, [i32; 2]);

/// Whether a window's size is one it was put to and is let go of again (`BarsWindow::filled`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filled {
    /// Its own.
    #[default]
    No,
    /// A part of its screen (Windows' snap): the size it had comes back when it is let go of that.
    #[cfg_attr(not(windows), allow(dead_code))]
    Part,
    /// Its whole screen (maximised): the same, and it is never made another size meanwhile.
    Whole,
}

/// A screen, for a window's sides (`BarsWindow::screens`).
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    /// Its frame (x, y, width, height).
    pub frame: [f64; 4],
    /// What of it the system leaves to windows (no taskbar; no menu bar, no Dock).
    pub work: [f64; 4],
    /// The bar each side of a 4:3 picture in its full screen (`bar_share`; 0: none).
    pub share: f64,
}

/// The system's side of a window that follows the side bars (`SideBars`): what it is now, what it is on, and its size
/// changed. Everything the bars decide is `SideBars`'s; this only reads the window and resizes it. Places are in the
/// system's own units, across and downward.
pub trait BarsWindow {
    /// What it is now.
    fn seen(&self) -> BarsSeen;
    /// Its frame as it is seen (x, y, width, height), as wide as its inside; none before it has one.
    fn frame(&self) -> Option<[f64; 4]>;
    /// Each screen there is.
    fn screens(&self, each: &mut dyn FnMut(Screen));
    /// Its frame's units (and its screens') to a point.
    fn units(&self) -> f64 {
        1.0
    }
    fn filled(&self) -> Filled;
    /// Whether the player is dragging its edge now.
    fn edge_dragged(&self) -> bool;
    /// Whether the mouse's button is held now (the player may be dragging it onto another screen).
    fn mouse_held(&self) -> bool;
    /// Its inside made `width` x `height` points, its upper left corner moved by `by` units (across, down).
    fn place(&self, by: [f64; 2], width: f64, height: f64);
}

/// The screen whose bars a window takes (`BarsWindow::screens`): the one under the window's middle,
/// else the one nearest to it (the first of equals); none before the window has a frame, or with no screen. Its middle
/// never moves when its bars change (they change on both sides alike), so neither does that screen: a window left
/// across the edge of two screens of other shapes keeps one screen's bars. (The screen holding the most of it, the
/// Mac's own choice for a window, could change with the bars and change them back, again and again: one screen set
/// higher than the other, the window hanging below it.)
fn screen_under(window: &impl BarsWindow) -> Option<Screen> {
    let [x, y, w, h] = window.frame()?;
    let (mx, my) = (x + w / 2.0, y + h / 2.0);
    let mut under: Option<(f64, Screen)> = None;
    window.screens(&mut |screen| {
        let [sx, sy, sw, sh] = screen.frame;
        let (dx, dy) = ((sx - mx).max(mx - (sx + sw)).max(0.0), (sy - my).max(my - (sy + sh)).max(0.0));
        let off = dx * dx + dy * dy;
        if under.is_none_or(|(nearest, _)| off < nearest) {
            under = Some((off, screen));
        }
    });
    under.map(|(_, screen)| screen)
}

/// Where a window `long` long that would start at `at` starts to lie from `from` to `to` (at `from` where it is longer).
pub fn kept_in(at: f64, long: f64, from: f64, to: f64) -> f64 {
    at.min(to - long).max(from)
}

/// Where a window was put as its sides changed, and how far from there it would stand had its screen had the room: the
/// picture's own place, kept for when the sides are given back.
#[derive(Clone, Copy, Debug)]
struct Put {
    at: [f64; 2],
    off: [f64; 2],
}

/// What a window has at its own size while it is put to another (`Filled`): what it holds, where it was put, and that
/// size in points (none: not known).
#[derive(Clone, Copy, Debug, Default)]
struct Aside {
    held: Option<Held>,
    put: Option<Put>,
    size: Option<[f64; 2]>,
}

/// The side bars a window holds, and the sides of a wide picture, followed as the app asks them and as the window
/// changes (`SideBars::follow`).
#[derive(Debug, Default)]
pub struct SideBars {
    /// What it holds beside its own size (none: nothing asked).
    held: Option<Held>,
    /// Where it was put with it.
    put: Option<Put>,
    /// Its own size's, while it fills its screen or a part of it: that size comes back as it was, and what it holds
    /// with it.
    aside: Option<Aside>,
    /// What it has at its own size now, as last settled (`filled`).
    own: Aside,
    /// A size of its own it was just given for its sides, and one it has that is not settled yet, since when.
    placed: Option<[f64; 2]>,
    changed: Option<([f64; 2], Instant)>,
    /// What the window was when they were last looked at and nothing was left to do (`BarsSeen`).
    seen: Option<BarsSeen>,
    /// A change of its width asked for the bars and not yet seen: what it was, and when it was asked (`BARS_WITHIN`).
    wait: Option<(BarsSeen, Instant)>,
}

/// How long a window has a size before it is taken for its own (`SideBars::filled`).
const SETTLES: Duration = Duration::from_millis(250);

/// The same size, in points (a pixel's rounding left out).
fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1.5 && (a[1] - b[1]).abs() < 1.5
}

/// A window's inside in points.
fn points(([w, h], scale, _): BarsSeen) -> [f64; 2] {
    [f64::from(w) / scale, f64::from(h) / scale]
}

impl SideBars {
    /// Nothing to follow: none asked, none held.
    pub fn idle(&self, asked: Sides) -> bool {
        !asked.any() && self.held.is_none() && self.aside.is_none_or(|a| a.held.is_none())
    }

    /// The side bars asked now (`asked`) followed at `now`, at each turn of the window's loop while it is a window (not
    /// in full screen, nor while the Mac changes it): looked at where the asking changed, and while they are held
    /// whenever the window changed (`BarsSeen`: its size, its pixels a point, where it stands), so they stay beside its
    /// picture at any size and are its screen's; not again while a change of its width just asked has yet to show.
    pub fn follow(&mut self, asked: Sides, window: &impl BarsWindow, asks: &WindowAsks, now: Instant) {
        let seen = window.seen();
        self.filled(window, seen, now);
        if self.held.is_some_and(|h| h.asked == asked) && self.seen == Some(seen) {
            return;
        }
        // (A width just asked for: not looked at again until it shows, or `BARS_WITHIN` passed.)
        if let Some((before, when)) = self.wait {
            if before == seen && now.saturating_duration_since(when) < BARS_WITHIN {
                return;
            }
            self.wait = None;
        }
        // (A change owed while the player drags the window, or its edge, waits for the drag's end: looked at again then.)
        let before = self.held;
        let settled = self.look_at(asked, seen, window, asks);
        self.seen = (asked.any() && settled).then_some(seen);
        if asked.any() && !settled && self.held != before {
            self.wait = Some((seen, now));
        }
    }

    /// Looked at once, now (the window just made, before it is shown): whether nothing is left to do.
    pub fn look(&mut self, asked: Sides, window: &impl BarsWindow, asks: &WindowAsks) -> bool {
        self.look_at(asked, window.seen(), window, asks)
    }

    /// What the window holds at its own size laid aside as it comes to fill its screen or a part of it, and taken up
    /// again with that size: whatever was switched meanwhile is then made from there. (Let go by a drag that gives it
    /// yet another size, it goes on with what it holds.) The size and the word that the window fills something come one
    /// after the other, in either order: a size is the window's own once it stood for `SETTLES` with no such word.
    fn filled(&mut self, window: &impl BarsWindow, seen: BarsSeen, now: Instant) {
        let size = points(seen);
        let is = |own: Option<[f64; 2]>| own.is_some_and(|own| near(own, size));
        let filled = window.filled() != Filled::No;
        if let Some(aside) = self.aside {
            let back = is(aside.size) || (!filled && aside.size.is_none());
            if !back {
                if filled {
                    self.changed = None;
                    return;
                }
                let (_, since) = *self.changed.get_or_insert((size, now));
                if now.saturating_duration_since(since) < SETTLES {
                    return;
                }
            } else {
                (self.held, self.put) = (aside.held, aside.put);
            }
            self.aside = None;
            self.own = Aside::default();
            (self.seen, self.wait, self.changed) = (None, None, None);
        } else if filled && !is(self.own.size) {
            self.aside = Some(self.own);
            (self.seen, self.wait, self.changed) = (None, None, None);
            return;
        }
        if !is(self.own.size) && !is(self.placed) && self.own.size.is_some() {
            let (last, since) = *self.changed.get_or_insert((size, now));
            if !near(last, size) {
                self.changed = Some((size, now));
                return;
            }
            if now.saturating_duration_since(since) < SETTLES {
                return;
            }
        }
        self.own = Aside { held: self.held, put: self.put, size: Some(size) };
        (self.placed, self.changed) = (None, None);
    }

    /// The window, seen as `seen`, made to follow the side bars asked (`asked`). Asked, it holds bars beside its own
    /// width (`with_bars`): newly asked it grows wider by what its own bars lack of its screen's full screen's (the
    /// screen under its middle, `screen_under`); asked again after its size changed, the bars it holds stay and it grows only where they
    /// lack; on a screen of another shape now (`with_bars_on`), what the first screen asked is given back and this
    /// screen's asked, narrower or wider, once the player has let go of the window. Asked no more, it gives the bars
    /// back: its own width again. It changes on both sides alike, so the picture stays where it is on the screen, and
    /// where the screen has no room for that it is moved inside (`put_at`). The app is told what it holds (`WindowAsks::set_bars_held`): its picture is laid by its own width,
    /// so the bars never move or resize it. Whether nothing is left to do for this size (a change waits while the
    /// player drags the window's edge, or the window onto another screen). A wide picture's sides are held and given
    /// back beside them the same way (`sides_for`), but are the picture's own: laid by the window's whole width.
    fn look_at(&mut self, asked: Sides, seen: BarsSeen, window: &impl BarsWindow, asks: &WindowAsks) -> bool {
        if self.idle(asked) {
            return true;
        }
        let ([_, pixels_high], scale, _) = seen;
        let [width, height] = points(seen);
        // The width the bars take in pixels, half each side in whole pixels (the picture in the window's middle).
        let held = |given: f64, with: f64, high: u32| {
            let with = (with * scale).round() as u32;
            Some(([with, high], with.saturating_sub(2 * (given * scale / 2.0).round() as u32).max(1)))
        };
        let whole = self.aside.is_some() && window.filled() == Filled::Whole;
        let to = if asked.any() {
            // (Before the window has a screen its full screen is not known: looked at again at the next turn.)
            let Some(screen) = screen_under(window) else { return false };
            let (to, holds) = sides_for(width, height, self.held, asked, screen.share, screen.work[2] / window.units(), whole);
            let moved = self.held.is_some_and(|h| h.share != screen.share);
            let changes = (to.width() - width).abs() >= 0.5 || (to.height - height).abs() >= 0.5;
            if changes && (window.edge_dragged() || (moved && window.mouse_held())) {
                // (The player is dragging its edge, or the window onto another screen: the bars it holds stay, what
                // they lack is added, or what this screen asks less given back, when the drag ends.)
                let h = self.held.unwrap_or(Held { asked: Sides::default(), wide: 0.0, bars: 0.0, share: screen.share, bands: 0.0, made: None });
                self.held = Some(h);
                asks.set_bars_held(if asked.bars || h.asked.bars { held(h.bars, width, pixels_high) } else { None });
                return false;
            }
            self.held = Some(holds);
            let high = if changes { (to.height * scale).round() as u32 } else { pixels_high };
            asks.set_bars_held(if asked.bars { held(to.bars, if changes { to.width() } else { width }, high) } else { None });
            to
        } else {
            let own = without(width, height, self.held.take());
            asks.set_bars_held(None);
            // (Not looked at from here on, perhaps: its own size is no longer known.)
            if self.aside.is_none() {
                self.own = Aside::default();
            }
            Parts { wide: 0.0, bars: 0.0, ..own }
        };
        // (Under half a point to change: as it is.)
        if whole || ((to.width() - width).abs() < 0.5 && (to.height - height).abs() < 0.5) {
            return true;
        }
        self.put_at(asked, [width, height], [to.width(), to.height], window);
        // (Looked at once more at its new size: what it holds said in the pixels it really has.)
        false
    }

    /// The window made `to` points from `from`, the picture in its middle staying where it is on the screen; where the
    /// window would then leave what its screen has for windows, it is moved inside, and how far is kept: the next
    /// change counts from the picture's own place, and with nothing asked any more the window stands there again (unless the
    /// player moved it since).
    fn put_at(&mut self, asked: Sides, from: [f64; 2], to: [f64; 2], window: &impl BarsWindow) {
        let units = window.units();
        let (Some([x, y, w, h]), Some(screen)) = (window.frame(), screen_under(window)) else {
            return window.place([(from[0] - to[0]) / 2.0 * units, (from[1] - to[1]) / 2.0 * units], to[0], to[1]);
        };
        let (at, long, middle) = ([x, y], [w, h], [x + w / 2.0, y + h / 2.0]);
        let put = self.put.filter(|p| (p.at[0] - x).abs() < 1.5 && (p.at[1] - y).abs() < 1.5);
        let off = put.map_or([0.0; 2], |p| p.off);
        // Whether another screen shows the window's edge at `edge` on the axis `i`.
        let elsewhere = |i: usize, edge: f64| {
            let mut point = middle;
            point[i] = edge;
            let mut on = false;
            window.screens(&mut |s| on |= s.frame != screen.frame && (0..2).all(|k| (s.frame[k]..=s.frame[k] + s.frame[k + 2]).contains(&point[k])));
            on
        };
        let mut stands = [0.0; 2];
        let mut place = [0.0; 2];
        for i in 0..2 {
            let more = (to[i] - from[i]) * units;
            place[i] = at[i] + off[i] - more / 2.0;
            stands[i] = place[i];
            // (Smaller at its own place, or everything given back at the place it had: never moved for it.)
            if (more > 0.0 || off[i] != 0.0) && (asked.any() || put.is_none()) {
                let (from, to) = (screen.work[i], screen.work[i] + screen.work[i + 2]);
                let start = if elsewhere(i, at[i]) { from.min(at[i]) } else { from };
                let end = if elsewhere(i, at[i] + long[i]) { to.max(at[i] + long[i]) } else { to };
                stands[i] = kept_in(place[i], long[i] + more, start, end);
            }
        }
        window.place([stands[0] - x, stands[1] - y], to[0], to[1]);
        self.placed = self.own.size.filter(|&own| near(own, from)).map(|_| to);
        self.put = Some(Put { at: stands, off: [place[0] - stands[0], place[1] - stands[1]] });
        eprintln!("[window] {:.0} x {:.0} points for the picture's sides (was {:.0} x {:.0}), at {:.0},{:.0}", to[0], to[1], from[0], from[1], stands[0], stands[1]);
    }
}

/// The bar each side of a 4:3 picture on a screen `width` x `height` (its full screen's own room), as a share of the
/// picture's width; none on a screen no wider than 4:3.
pub fn bar_share(width: f64, height: f64) -> Option<f64> {
    let share = width / height.max(1.0) * 3.0 / 8.0 - 0.5;
    (share > 0.0).then_some(share)
}

impl WindowAsks {
    /// Full screen in (true) or out, at the window's next look.
    pub fn set_fullscreen(&self, on: bool) {
        self.fullscreen.set(Some(on));
    }

    /// The window closed at its next look: the app ends.
    pub fn close(&self) {
        self.close.set(true);
    }

    /// Whether the window is in full screen: as asked until the window takes it, then as the window says.
    pub fn fullscreen(&self) -> bool {
        self.fullscreen.get().unwrap_or(self.in_fullscreen.get())
    }

    /// At most `most` pictures a second (none: the screen's own rate), at the window's next look; asking for what
    /// already stands asks nothing.
    pub fn set_most_pictures(&self, most: Option<u32>) {
        if self.most_pictures.get() != most {
            self.most_pictures.set(most);
            self.pictures_asked.set(true);
        }
    }

    /// Bars each side of the game's picture while the window is a window, the same share of the picture as its
    /// screen's full screen has (the window in that screen's shape): the window grows wider by what its own bars lack,
    /// the picture staying its size and place, and goes back when they are asked no more (the app's readout stands in
    /// the right one). Full screen is left as it is; a change asked there is made when it is left.
    pub fn set_side_bars(&self, on: bool) {
        self.side_bars.set(on);
    }

    /// A wide picture while the window is a window: the window grows wider into its screen's full screen's shape, the
    /// 4:3 picture in its middle staying its size and place, and goes back when it is asked no more. Full screen is
    /// left as it is; a change asked there is made when it is left.
    pub fn set_wide(&self, on: bool) {
        self.wide.set(on);
    }

    /// Whether a wide picture is asked.
    pub fn wide(&self) -> bool {
        self.wide.get()
    }

    /// Everything asked beside the 4:3 picture.
    pub fn sides(&self) -> Sides {
        Sides { wide: self.wide(), bars: self.side_bars() }
    }

    /// Whether the side bars are asked.
    pub fn side_bars(&self) -> bool {
        self.side_bars.get()
    }

    /// The window's side: the side bars it holds now (its inside's size in pixels with them, and the width in pixels
    /// it has without them), or none.
    pub fn set_bars_held(&self, held: Option<([u32; 2], u32)>) {
        self.bars_held.set(held);
    }

    /// The side bars the window holds now, as it last said: the size of its inside in pixels with them, and its own
    /// width without them (the picture is laid by that one: the bars never move or resize it). None: none held.
    pub fn bars_held(&self) -> Option<([u32; 2], u32)> {
        self.bars_held.get()
    }

    /// The window's side: the pixels to a point of the screen it is on now.
    pub fn set_scale(&self, scale: f64) {
        self.scale.set(scale);
    }

    /// The pixels to a point of the screen the window is on now (0: not said yet): followed as the window moves to
    /// another screen.
    pub fn scale(&self) -> f64 {
        self.scale.get()
    }

    /// The most pictures a second as last asked.
    pub fn most_pictures(&self) -> Option<u32> {
        self.most_pictures.get()
    }

    /// The window's side: the most pictures a second, when newly asked (taken once).
    pub fn take_most_pictures(&self) -> Option<Option<u32>> {
        self.pictures_asked.take().then(|| self.most_pictures.get())
    }

    /// The window's side: its screen's refreshes a second.
    pub fn set_screen_rate(&self, hertz: u32) {
        self.screen_rate.set(hertz);
    }

    /// The refreshes a second of the window's screen (0: not said yet).
    pub fn screen_rate(&self) -> u32 {
        self.screen_rate.get()
    }

    /// Whether the Mac shows none of the window now, as the window keeps it: for a thread of the app's to read.
    pub fn off_screen(&self) -> Arc<AtomicBool> {
        self.off_screen.clone()
    }

    /// The window's side: the Mac shows none of it now (true), or some of it.
    pub fn set_off_screen(&self, off: bool) {
        if self.off_screen.load(Ordering::Relaxed) != off {
            self.off_screen.store(off, Ordering::Relaxed);
        }
    }

    /// The window's side: the full screen asked for (taken once).
    pub fn take_fullscreen(&self) -> Option<bool> {
        self.fullscreen.take()
    }

    /// The window's side: closing is asked.
    pub fn close_asked(&self) -> bool {
        self.close.get()
    }

    /// The window's side: its full screen as it is now.
    pub fn set_in_fullscreen(&self, on: bool) {
        self.in_fullscreen.set(on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BARS: Sides = Sides { wide: false, bars: true };
    const WIDE: Sides = Sides { wide: true, bars: false };
    const BOTH: Sides = Sides { wide: true, bars: true };

    #[test]
    fn a_window_grows_by_what_its_bars_lack() {
        // A screen 1352 x 848 points in full screen (a MacBook Pro's scaled mode, under its notch): its 4:3 picture is
        // 1130.7 wide, a bar of 110.7 each side.
        let share = bar_share(1352.0, 848.0).unwrap();
        assert!((share * 848.0 * 4.0 / 3.0 - 110.67).abs() < 0.01, "{share}");
        assert_eq!(bar_share(1024.0, 768.0), None, "a 4:3 screen has no bars");
        assert_eq!(widened_by(896.0, 672.0, share), 176.0, "a 4:3 window: both bars whole, the screen's shape");
        assert!(((896.0_f64 + 176.0) / 672.0 - 1352.0 / 848.0).abs() < 0.002, "the window in its screen's shape");
        assert_eq!(widened_by(996.0, 672.0, share), 76.0, "bars of 50 points of its own: the rest");
        assert_eq!(widened_by(1352.0, 848.0, share), 0.0, "wide enough already");
        assert_eq!(widened_by(600.0, 900.0, share), 118.0, "a tall window: its picture as wide as it");
        // Each bar whole points, whatever the screen: the picture stays on the pixels it was on.
        for (w, h, s) in [(896.0, 672.0, 0.0731), (1000.0, 700.0, 0.1), (640.0, 480.0, share), (901.0, 672.0, share)] {
            assert_eq!(widened_by(w, h, s) % 2.0, 0.0, "{w} x {h}");
        }
        let asks = WindowAsks::default();
        assert!(!asks.side_bars(), "none asked from the start");
        asks.set_side_bars(true);
        assert!(asks.side_bars());
        assert_eq!((asks.bars_held(), asks.scale()), (None, 0.0), "nothing said until the window says it");
        asks.set_bars_held(Some(([2144, 1344], 1792)));
        asks.set_scale(2.0);
        assert_eq!((asks.bars_held(), asks.scale()), (Some(([2144, 1344], 1792)), 2.0));
    }

    /// The window asked again for its bars after its size changed: the bars it holds stay its bars, the rest is its
    /// own width; it grows only where the bars lack; asked twice, nothing more changes.
    #[test]
    fn a_window_resized_keeps_its_bars() {
        let share = bar_share(1352.0, 848.0).unwrap();
        // Newly asked: its own width as it is, the bars added.
        assert_eq!(with_bars(896.0, 672.0, 0.0, share), (896.0, 1072.0));
        // Dragged back to 896 wide with the bars held: the bars stay (its own width 720: the picture smaller, as any
        // window made smaller), nothing lacks.
        assert_eq!(with_bars(896.0, 672.0, 176.0, share), (720.0, 896.0));
        // Made wider by the player: the bars its own, the size kept.
        assert_eq!(with_bars(1500.0, 672.0, 176.0, share), (1324.0, 1500.0));
        // Made taller: its picture larger, so the bars lack: it grows by what they lack.
        let (own, with) = with_bars(1072.0, 900.0, 176.0, share);
        assert_eq!((own, with), (896.0, 896.0 + widened_by(896.0, 900.0, share)));
        // Asked again at the size it was given: the same (for every case above).
        for (w, h, given) in [(896.0, 672.0, 0.0), (896.0, 672.0, 176.0), (1500.0, 672.0, 176.0), (1072.0, 900.0, 176.0), (600.0, 900.0, 0.0), (300.0, 200.0, 176.0)] {
            let (own, with) = with_bars(w, h, given, share);
            assert_eq!(with_bars(with, h, with - own, share), (own, with), "{w} x {h}, {given} held");
            assert!(with >= w && own >= 1.0 && with - own >= widened_by(own, h, share), "never narrower than given, the bars never less than asked");
        }
        // A screen no wider than 4:3 gives no bars: the window as it is.
        assert_eq!(with_bars(896.0, 672.0, 0.0, 0.0), (896.0, 896.0));
    }

    /// The window moved onto a screen of another shape at the same pixels a point (his built-in 16:10 screen, and a
    /// 16:9 television at "looks like 1920 x 1080", both 2 pixels a point): what the first screen asked is given back
    /// and the new screen's asked; a move back gives the first screen's bars again; its own width (the picture) never
    /// changes, and what the player made of the bars stays. (Before, the window kept the first screen's bars, and
    /// `with_bars` never made it narrower: back on the laptop with the television's bars, (896, 1196), not (896, 1072).)
    #[test]
    fn a_window_moved_to_another_screen_takes_its_bars() {
        let laptop = bar_share(1352.0, 848.0).unwrap();
        let tv = bar_share(1920.0, 1080.0).unwrap();
        // Opened on the laptop: newly asked, as `with_bars`.
        assert_eq!(with_bars_on(896.0, 672.0, None, laptop), (896.0, 1072.0));
        // Moved to the television: its bars of 300, the picture as it was; moved back: the laptop's 176 again.
        assert_eq!(with_bars_on(1072.0, 672.0, Some((176.0, laptop)), tv), (896.0, 1196.0));
        assert_eq!(with_bars_on(1196.0, 672.0, Some((300.0, tv)), laptop), (896.0, 1072.0));
        // Onto a 4:3 screen (no bars in its full screen): the bars given back; and back again.
        assert_eq!(with_bars_on(1072.0, 672.0, Some((176.0, laptop)), 0.0), (896.0, 896.0));
        assert_eq!(with_bars_on(896.0, 672.0, Some((0.0, 0.0)), laptop), (896.0, 1072.0));
        // Made wider by the player (its own bars wider than either screen asks): nothing changes on either screen.
        assert_eq!(with_bars_on(1500.0, 672.0, Some((176.0, laptop)), tv), (1324.0, 1500.0));
        // Made narrower by the player (its picture 720 wide): the bars change by what the two screens ask for it, and a
        // move back gives the size the player made.
        let (own, with) = with_bars_on(896.0, 672.0, Some((176.0, laptop)), tv);
        assert_eq!((own, with), (720.0, 994.0));
        assert_eq!(with_bars_on(with, 672.0, Some((with - own, tv)), laptop), (720.0, 896.0));
        // On the screen they were asked on it is `with_bars`, so after a move asked again nothing more changes, and the
        // bars are never less than the new screen asks.
        for (w, h, given) in [(1072.0, 672.0, 176.0), (896.0, 672.0, 176.0), (1500.0, 672.0, 176.0), (1072.0, 900.0, 176.0), (600.0, 900.0, 0.0), (300.0, 200.0, 176.0)] {
            assert_eq!(with_bars_on(w, h, Some((given, tv)), tv), with_bars(w, h, given, tv));
            assert_eq!(with_bars_on(w, h, None, tv), with_bars(w, h, 0.0, tv));
            let (own, with) = with_bars_on(w, h, Some((given, laptop)), tv);
            assert_eq!(own, (w - given).max(1.0), "{w} x {h}, {given} held: its own width kept");
            assert_eq!(with_bars_on(with, h, Some((with - own, tv)), tv), (own, with), "{w} x {h}, {given} held");
            assert!(with - own >= widened_by(own, h, tv), "{w} x {h}, {given} held: the bars never less than asked");
        }
    }

    /// A window on the Mac as its side bars see it, for the tests: its frame in points (x, y, width, height: its
    /// inside), 2 pixels a point, the screens there are (their frames, all of each for windows, and their full screens'
    /// bar shares), the mouse's button and its edge held or not, and how many times its width was changed.
    struct Fake {
        frame: Cell<[f64; 4]>,
        screens: Vec<([f64; 4], f64)>,
        mouse: Cell<bool>,
        edge: Cell<bool>,
        filled: Cell<Filled>,
        changes: Cell<u32>,
    }

    impl Fake {
        fn new(frame: [f64; 4], screens: Vec<([f64; 4], f64)>) -> Fake {
            Fake { frame: Cell::new(frame), screens, mouse: Cell::new(false), edge: Cell::new(false), filled: Cell::new(Filled::No), changes: Cell::new(0) }
        }
        fn width(&self) -> f64 {
            self.frame.get()[2]
        }
        /// Put at `x`, `y` (the player's drag, or the Mac's), its size as it is.
        fn put(&self, x: f64, y: f64) {
            let [_, _, w, h] = self.frame.get();
            self.frame.set([x, y, w, h]);
        }
    }

    impl BarsWindow for Fake {
        fn seen(&self) -> BarsSeen {
            let [x, y, w, h] = self.frame.get();
            ([(w * 2.0).round() as u32, (h * 2.0).round() as u32], 2.0, [(x * 2.0).round() as i32, (y * 2.0).round() as i32])
        }
        fn frame(&self) -> Option<[f64; 4]> {
            Some(self.frame.get())
        }
        fn screens(&self, each: &mut dyn FnMut(Screen)) {
            for &(frame, share) in &self.screens {
                each(Screen { frame, work: frame, share });
            }
        }
        fn filled(&self) -> Filled {
            self.filled.get()
        }
        fn edge_dragged(&self) -> bool {
            self.edge.get()
        }
        fn mouse_held(&self) -> bool {
            self.mouse.get()
        }
        fn place(&self, by: [f64; 2], width: f64, height: f64) {
            assert_ne!(self.filled.get(), Filled::Whole, "a window that fills its screen is never made another size");
            let [x, y, _, _] = self.frame.get();
            self.frame.set([x + by[0], y + by[1], width, height]);
            self.changes.set(self.changes.get() + 1);
        }
    }

    /// `n` turns of the window's loop at 120 a second, from `now` on.
    fn turns(bars: &mut SideBars, window: &Fake, asks: &WindowAsks, now: &mut Instant, n: u32) {
        for _ in 0..n {
            bars.follow(BARS, window, asks, *now);
            *now += Duration::from_micros(8_333);
        }
    }

    /// The window half of the side bars following the screen (review Dec 4, finding 10; the window's own test, S4, O7,
    /// F10): a window moved onto a screen of another shape at the same pixels a point is looked at again with no word
    /// from the Mac (it stands elsewhere now), takes that screen's bars once the player lets go of it (not while the
    /// mouse's button is held), and a move back makes it narrower again; so does a window that left full screen on
    /// another screen at the same size. A drag on the same screen changes nothing, and a growth waits while its edge is
    /// dragged.
    #[test]
    fn the_window_takes_its_screens_bars_when_let_go_there() {
        let laptop = ([0.0, 0.0, 1352.0, 848.0], bar_share(1352.0, 848.0).unwrap());
        let tv = ([1352.0, 0.0, 1920.0, 1080.0], bar_share(1920.0, 1080.0).unwrap());
        let window = Fake::new([200.0, 100.0, 896.0, 672.0], vec![laptop, tv]);
        let (asks, mut bars, mut now) = (WindowAsks::default(), SideBars::default(), Instant::now());
        // Opened on the laptop with the bars asked: 176 points wider, the picture where it was.
        bars.look(BARS, &window, &asks);
        turns(&mut bars, &window, &asks, &mut now, 10);
        assert_eq!((window.frame.get(), window.changes.get()), ([112.0, 100.0, 1072.0, 672.0], 1));
        assert_eq!(asks.bars_held(), Some(([2144, 1344], 1792)));
        // Dragged onto the television, the mouse's button still held: nothing changes under the pointer.
        window.mouse.set(true);
        for x in [600.0, 1200.0, 1700.0] {
            window.put(x, 100.0);
            turns(&mut bars, &window, &asks, &mut now, 10);
        }
        assert_eq!((window.width(), window.changes.get()), (1072.0, 1), "nothing while the window is dragged");
        // Let go there: the television's bars (300), the picture where it was; looked at again, nothing more.
        window.mouse.set(false);
        turns(&mut bars, &window, &asks, &mut now, 10);
        assert_eq!((window.frame.get(), window.changes.get()), ([1638.0, 100.0, 1196.0, 672.0], 2), "the television's bars once let go");
        assert_eq!(asks.bars_held(), Some(([2392, 1344], 1792)));
        // Dragged on the television itself: nothing changes, held or let go.
        window.mouse.set(true);
        window.put(1800.0, 150.0);
        turns(&mut bars, &window, &asks, &mut now, 10);
        window.mouse.set(false);
        turns(&mut bars, &window, &asks, &mut now, 10);
        assert_eq!((window.width(), window.changes.get()), (1196.0, 2), "a drag on the same screen changes nothing");
        // Dragged back onto the laptop and let go: narrower, the laptop's 176 again.
        window.mouse.set(true);
        window.put(100.0, 100.0);
        turns(&mut bars, &window, &asks, &mut now, 10);
        window.mouse.set(false);
        turns(&mut bars, &window, &asks, &mut now, 10);
        assert_eq!((window.frame.get(), window.changes.get()), ([162.0, 100.0, 1072.0, 672.0], 3), "back on the laptop: narrower");
        assert_eq!(asks.bars_held(), Some(([2144, 1344], 1792)));
        // Out of full screen on the television at the same size (no drag, no word from the Mac but where it stands):
        // the television's bars.
        window.put(1700.0, 100.0);
        turns(&mut bars, &window, &asks, &mut now, 10);
        assert_eq!((window.width(), window.changes.get()), (1196.0, 4), "left full screen on the television");
        // Its corner dragged larger there (its picture 1200 wide): the bars lack 100, but nothing grows until the drag
        // ends.
        window.edge.set(true);
        window.frame.set([1600.0, 100.0, 1500.0, 1000.0]);
        turns(&mut bars, &window, &asks, &mut now, 10);
        assert_eq!((window.width(), window.changes.get()), (1500.0, 4), "nothing while its edge is dragged");
        window.edge.set(false);
        turns(&mut bars, &window, &asks, &mut now, 10);
        let own = 1200.0;
        assert_eq!((window.width(), window.changes.get()), (own + widened_by(own, 1000.0, tv.1), 5), "what the bars lack, once let go");
        assert_eq!(window.width(), 1600.0);
        // The bars asked no more: its own width again.
        bars.follow(Sides::default(), &window, &asks, now);
        assert_eq!((window.width(), asks.bars_held(), bars.idle(Sides::default())), (own, None, true));
    }

    /// Turns asked `sides`, until it has settled.
    fn asked(bars: &mut SideBars, sides: Sides, window: &Fake, asks: &WindowAsks, now: &mut Instant) {
        turns_of(bars, sides, window, asks, now, 40);
    }

    fn turns_of(bars: &mut SideBars, sides: Sides, window: &Fake, asks: &WindowAsks, now: &mut Instant, n: u32) {
        for _ in 0..n {
            bars.follow(sides, window, asks, *now);
            *now += Duration::from_micros(8_333);
        }
    }

    /// Widescreen in a window (the owner, Dec 27): the window takes its screen's shape at its own height, the 4:3
    /// picture in its middle where it was, and goes back; with the readout's bars beside the wide picture where the
    /// screen has room, and none, never a narrower picture, where it has not. In every order of the two rows the window
    /// ends as those rows alone make it.
    #[test]
    fn a_window_goes_wide_and_back() {
        let tv = ([0.0, 0.0, 1920.0, 1080.0], bar_share(1920.0, 1080.0).unwrap());
        let own = [500.0, 100.0, 896.0, 672.0];
        let window = Fake::new(own, vec![tv]);
        let (asks, mut bars, mut now) = (WindowAsks::default(), SideBars::default(), Instant::now());
        let frame = |sides: Sides| match (sides.wide, sides.bars) {
            (false, false) => own,
            (true, true) => [200.0, 100.0, 1496.0, 672.0],
            _ => [350.0, 100.0, 1196.0, 672.0],
        };
        let all = [Sides::default(), WIDE, BARS, BOTH];
        for from in all {
            for to in all {
                for sides in [from, to] {
                    asked(&mut bars, sides, &window, &asks, &mut now);
                    assert_eq!(window.frame.get(), frame(sides), "{from:?} then {to:?}, at {sides:?}");
                    let held = match (sides.wide, sides.bars) {
                        (_, false) => None,
                        (false, true) => Some(([2392, 1344], 1792)),
                        (true, true) => Some(([2992, 1344], 2392)),
                    };
                    assert_eq!(asks.bars_held(), held, "the picture laid by all of the window but its bars: {sides:?}");
                }
            }
        }
        // A laptop's screen with no room for both: the wide picture stands, the bars do not.
        let small = Fake::new([100.0, 40.0, 896.0, 672.0], vec![([0.0, 0.0, 1280.0, 720.0], bar_share(1280.0, 720.0).unwrap())]);
        let (mut bars, asks) = (SideBars::default(), WindowAsks::default());
        asked(&mut bars, BOTH, &small, &asks, &mut now);
        assert_eq!((small.width(), asks.bars_held()), (1196.0, Some(([2392, 1344], 2392))), "no bars: all of it the picture's");
        asked(&mut bars, BARS, &small, &asks, &mut now);
        assert_eq!((small.width(), asks.bars_held()), (1196.0, Some(([2392, 1344], 1792))));
        // A 4:3 screen's full screen is no wider: nothing to add.
        let old = Fake::new([10.0, 10.0, 896.0, 672.0], vec![([0.0, 0.0, 1600.0, 1200.0], 0.0)]);
        let mut bars = SideBars::default();
        asked(&mut bars, WIDE, &old, &asks, &mut now);
        assert_eq!((old.width(), old.changes.get()), (896.0, 0));
    }

    /// A wide window the player sizes is theirs: it never changes by itself after, and Off gives back only what stands
    /// beside the 4:3 picture, which keeps its size. One already as wide as asked is left as it is. One that fills the
    /// screen (maximised) is left until it is let go of that.
    #[test]
    fn a_wide_window_the_player_sized_is_theirs() {
        let screens = vec![([0.0, 0.0, 1920.0, 1080.0], bar_share(1920.0, 1080.0).unwrap())];
        let (asks, mut now) = (WindowAsks::default(), Instant::now());
        for (size, back) in [([1000.0, 672.0], 896.0), ([800.0, 672.0], 800.0), ([1196.0, 800.0], 1066.666), ([1700.0, 672.0], 1400.0)] {
            let window = Fake::new([300.0, 100.0, 896.0, 672.0], screens.clone());
            let mut bars = SideBars::default();
            asked(&mut bars, WIDE, &window, &asks, &mut now);
            window.edge.set(true);
            window.frame.set([300.0, 100.0, size[0], size[1]]);
            asked(&mut bars, WIDE, &window, &asks, &mut now);
            window.edge.set(false);
            asked(&mut bars, WIDE, &window, &asks, &mut now);
            assert_eq!((window.width(), window.changes.get()), (size[0], 1), "{size:?}: as the player left it");
            asked(&mut bars, Sides::default(), &window, &asks, &mut now);
            assert!((window.width() - back).abs() < 0.01, "{size:?}: {} for {back}", window.width());
        }
        let window = Fake::new([100.0, 100.0, 1500.0, 672.0], screens.clone());
        let mut bars = SideBars::default();
        asked(&mut bars, WIDE, &window, &asks, &mut now);
        asked(&mut bars, Sides::default(), &window, &asks, &mut now);
        assert_eq!((window.width(), window.changes.get()), (1500.0, 0), "wide of itself: nothing added, nothing taken");
        // Switched while it fills the screen: made once it has its own size again; and the other way round.
        let window = Fake::new([300.0, 100.0, 896.0, 672.0], screens);
        let mut bars = SideBars::default();
        for (from, to, width) in [(896.0, WIDE, 1196.0), (1196.0, Sides::default(), 896.0)] {
            let small = window.frame.get();
            window.filled.set(Filled::Whole);
            window.frame.set([0.0, 0.0, 1920.0, 1050.0]);
            asked(&mut bars, to, &window, &asks, &mut now);
            assert_eq!(window.width(), 1920.0);
            window.filled.set(Filled::No);
            window.frame.set(small);
            assert_eq!(window.width(), from);
            asked(&mut bars, to, &window, &asks, &mut now);
            assert_eq!(window.width(), width, "{to:?}");
        }
    }

    /// The game's 4:3 picture as it stands on the screen: across, down, and its width.
    fn picture(window: &Fake, asks: &WindowAsks) -> [f64; 3] {
        let [x, y, w, h] = window.frame.get();
        let own = asks.bars_held().filter(|b| b.0 == [(w * 2.0).round() as u32, (h * 2.0).round() as u32]).map_or(w, |b| f64::from(b.1) / 2.0);
        let wide = (h * 4.0 / 3.0).min(own);
        [x + (w - wide) / 2.0, y + (h - wide * 0.75) / 2.0, wide]
    }

    fn stands(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1.5)
    }

    fn tv() -> Vec<([f64; 4], f64)> {
        vec![([0.0, 0.0, 1920.0, 1080.0], bar_share(1920.0, 1080.0).unwrap())]
    }

    const ALL: [Sides; 4] = [Sides { wide: false, bars: false }, WIDE, BARS, BOTH];

    /// The rule whole: from a window of any shape the two rows, switched in any order, never move or resize the 4:3
    /// picture where the screen has room, and with both off the window stands as it did.
    #[test]
    fn no_switch_moves_the_picture() {
        for own in [[500.0, 200.0, 896.0, 672.0], [480.0, 20.0, 960.0, 1010.0], [500.0, 200.0, 890.0, 672.0], [500.0, 200.0, 895.0, 672.0], [500.0, 200.0, 1000.0, 672.0], [700.0, 200.0, 500.0, 800.0], [360.0, 200.0, 1200.0, 672.0]] {
            let window = Fake::new(own, tv());
            let (asks, mut bars, mut now) = (WindowAsks::default(), SideBars::default(), Instant::now());
            let first = picture(&window, &asks);
            for from in ALL {
                for to in ALL {
                    for sides in [from, to, Sides::default()] {
                        asked(&mut bars, sides, &window, &asks, &mut now);
                        let [x, _, w, h] = window.frame.get();
                        assert!(stands(picture(&window, &asks), first), "{own:?}, {from:?} then {to:?}, at {sides:?}: {:?} for {first:?}", picture(&window, &asks));
                        assert!(x >= 0.0 && x + w <= 1920.0);
                        assert!(!sides.wide || w > h * 4.0 / 3.0 + 100.0, "{own:?}: wide");
                    }
                    assert_eq!(window.frame.get(), own, "{from:?} then {to:?}, then nothing");
                }
            }
        }
    }

    /// Maximised or snapped and let go, whatever was switched before and meanwhile, the window ends as the rows alone
    /// make it. (Before: 1496 points maximised and let go came back 1796, and 1532 with Widescreen Off.)
    #[test]
    fn a_window_filled_and_let_go_is_as_its_rows_make_it() {
        let own = [500.0, 100.0, 896.0, 672.0];
        let alone = |sides| {
            let window = Fake::new(own, tv());
            asked(&mut SideBars::default(), sides, &window, &WindowAsks::default(), &mut Instant::now());
            window.frame.get()
        };
        for before in ALL {
            for meanwhile in ALL {
                for after in ALL {
                    for (filled, at) in [(Filled::Whole, [0.0, 0.0, 1920.0, 1017.0]), (Filled::Part, [0.0, 0.0, 960.0, 1010.0])] {
                        let window = Fake::new(own, tv());
                        let (asks, mut bars, mut now) = (WindowAsks::default(), SideBars::default(), Instant::now());
                        asked(&mut bars, before, &window, &asks, &mut now);
                        let its = window.frame.get();
                        for late in [false, true] {
                            // (Windows says it a moment after the size, coming and going.)
                            window.frame.set(at);
                            if late {
                                turns_of(&mut bars, before, &window, &asks, &mut now, 5);
                            }
                            window.filled.set(filled);
                            asked(&mut bars, before, &window, &asks, &mut now);
                            assert_eq!(window.frame.get(), at, "left as the player put it");
                            asked(&mut bars, meanwhile, &window, &asks, &mut now);
                            window.frame.set(its);
                            if late && filled == Filled::Part {
                                turns_of(&mut bars, meanwhile, &window, &asks, &mut now, 5);
                            }
                            window.filled.set(Filled::No);
                            asked(&mut bars, meanwhile, &window, &asks, &mut now);
                            assert_eq!(window.frame.get(), alone(meanwhile), "{before:?}, then {meanwhile:?} while {filled:?}");
                            asked(&mut bars, before, &window, &asks, &mut now);
                            assert_eq!(window.frame.get(), its, "{before:?}, {meanwhile:?} meanwhile, {filled:?}");
                        }
                        window.filled.set(filled);
                        window.frame.set(at);
                        asked(&mut bars, after, &window, &asks, &mut now);
                        window.filled.set(Filled::No);
                        window.frame.set(its);
                        asked(&mut bars, after, &window, &asks, &mut now);
                        assert_eq!(window.frame.get(), alone(after), "{before:?}, then {after:?} while {filled:?}");
                    }
                }
            }
        }
    }

    /// A moment at another shape, made by hand (the Mac's own tiling says nothing either), forgets nothing: back at its
    /// size, Off gives the sides back.
    #[test]
    fn a_narrow_moment_forgets_nothing() {
        for (sides, wide) in [(WIDE, 1196.0), (BOTH, 1496.0), (BARS, 1196.0)] {
            for moment in [[0.0, 0.0, 960.0, 1010.0], [100.0, 100.0, 700.0, 672.0], [0.0, 0.0, 1920.0, 1017.0]] {
                let window = Fake::new([500.0, 100.0, 896.0, 672.0], tv());
                let (asks, mut bars, mut now) = (WindowAsks::default(), SideBars::default(), Instant::now());
                asked(&mut bars, sides, &window, &asks, &mut now);
                let its = window.frame.get();
                assert_eq!(its[2], wide);
                window.edge.set(true);
                window.frame.set(moment);
                asked(&mut bars, sides, &window, &asks, &mut now);
                window.frame.set(its);
                asked(&mut bars, sides, &window, &asks, &mut now);
                window.edge.set(false);
                asked(&mut bars, sides, &window, &asks, &mut now);
                assert_eq!(window.frame.get(), its, "{sides:?}, a moment at {moment:?}");
                asked(&mut bars, Sides::default(), &window, &asks, &mut now);
                assert_eq!(window.frame.get(), [500.0, 100.0, 896.0, 672.0], "{sides:?}, a moment at {moment:?}, then Off");
            }
        }
    }

    /// Near its screen's edge the window grows inside what the screen has for windows, never past it, and what that
    /// moved it is given back with the sides. One the player moved since stays where they moved it.
    #[test]
    fn a_window_stays_inside_its_screen() {
        for own in [[156.0, 156.0, 896.0, 672.0], [1000.0, 156.0, 896.0, 672.0], [0.0, 0.0, 896.0, 672.0], [156.0, 60.0, 960.0, 1010.0]] {
            let window = Fake::new(own, tv());
            let (asks, mut bars, mut now) = (WindowAsks::default(), SideBars::default(), Instant::now());
            for from in ALL {
                for to in ALL {
                    for sides in [from, to] {
                        asked(&mut bars, sides, &window, &asks, &mut now);
                        let [x, _, w, _] = window.frame.get();
                        assert!(x >= 0.0 && x + w <= 1920.0, "{own:?}, {sides:?}: {x}, {w} wide");
                    }
                    asked(&mut bars, Sides::default(), &window, &asks, &mut now);
                    assert_eq!(window.frame.get(), own, "{from:?}, {to:?}, then nothing");
                }
            }
            asked(&mut bars, BOTH, &window, &asks, &mut now);
            window.put(300.0, 200.0);
            let [_, _, w, _] = window.frame.get();
            asked(&mut bars, Sides::default(), &window, &asks, &mut now);
            assert_eq!(window.frame.get()[0], 300.0 + (w - own[2]) / 2.0, "from where the player put it");
        }
    }

    /// Made very large with both rows on, the window stays as it was made, its bars with it. (Before: 1784 x 1001
    /// became 1484 by itself, with no bars.)
    #[test]
    fn a_large_window_keeps_its_size_and_its_bars() {
        let window = Fake::new([500.0, 40.0, 896.0, 672.0], tv());
        let (asks, mut bars, mut now) = (WindowAsks::default(), SideBars::default(), Instant::now());
        asked(&mut bars, BOTH, &window, &asks, &mut now);
        window.frame.set([60.0, 10.0, 1784.0, 1001.0]);
        asked(&mut bars, BOTH, &window, &asks, &mut now);
        assert_eq!(window.frame.get(), [60.0, 10.0, 1784.0, 1001.0]);
        assert_eq!(asks.bars_held(), Some(([3568, 2002], 2968)), "300 points of bars");
    }

    /// The wide window on another screen takes that one's shape and comes back as it was; one the player sized keeps
    /// their size on both.
    #[test]
    fn a_wide_window_on_another_screen() {
        let laptop = ([1920.0, 0.0, 1352.0, 848.0], bar_share(1352.0, 848.0).unwrap());
        for (size, there) in [(None, 1072.0), (Some(1000.0), 1000.0)] {
            let window = Fake::new([500.0, 100.0, 896.0, 672.0], [tv(), vec![laptop]].concat());
            let (asks, mut bars, mut now) = (WindowAsks::default(), SideBars::default(), Instant::now());
            asked(&mut bars, WIDE, &window, &asks, &mut now);
            if let Some(w) = size {
                window.frame.set([350.0, 100.0, w, 672.0]);
                asked(&mut bars, WIDE, &window, &asks, &mut now);
            }
            let first = window.width();
            window.put(2000.0, 100.0);
            asked(&mut bars, WIDE, &window, &asks, &mut now);
            assert_eq!(window.width(), there);
            window.put(300.0, 100.0);
            asked(&mut bars, WIDE, &window, &asks, &mut now);
            assert_eq!(window.width(), first);
            asked(&mut bars, Sides::default(), &window, &asks, &mut now);
            assert_eq!(window.width(), 896.0);
        }
    }

    /// A window left across the edge of two screens of other shapes (review Dec 4, O8): the laptop, and beside it a
    /// television set higher, so the window hangs below the television's bottom edge; let go with a little more of it on
    /// the television. It takes the bars of the screen under its middle once and keeps them (the screen holding the most
    /// of it changes with the bars: there it changed its width at every turn, 120 times a second).
    #[test]
    fn a_window_left_across_two_screens_settles() {
        let laptop = ([0.0, 0.0, 1352.0, 848.0], bar_share(1352.0, 848.0).unwrap());
        let tv = ([1352.0, 200.0, 1920.0, 1080.0], bar_share(1920.0, 1080.0).unwrap());
        let window = Fake::new([200.0, 100.0, 896.0, 672.0], vec![laptop, tv]);
        let (asks, mut bars, mut now) = (WindowAsks::default(), SideBars::default(), Instant::now());
        bars.look(BARS, &window, &asks);
        turns(&mut bars, &window, &asks, &mut now, 10);
        assert_eq!(window.width(), 1072.0, "the laptop's bars");
        // Dragged and let go across the edge: 490 points on the laptop (all 672 of its height), 582 on the television
        // (572 of its height: the rest hangs below it).
        window.mouse.set(true);
        window.put(862.0, 100.0);
        turns(&mut bars, &window, &asks, &mut now, 10);
        window.mouse.set(false);
        let mut widths = Vec::new();
        for _ in 0..60 {
            turns(&mut bars, &window, &asks, &mut now, 1);
            widths.push(window.width());
        }
        let changes = widths.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(changes == 0, "it keeps changing its width ({changes} changes in half a second): {widths:?}");
        assert_eq!(window.width(), 1196.0, "the television's bars: its middle is on the television");
    }

    #[test]
    fn asked_until_the_window_takes_it_then_as_it_says() {
        let asks = WindowAsks::default();
        assert!(!asks.fullscreen() && !asks.close_asked());
        asks.set_fullscreen(true);
        assert!(asks.fullscreen(), "as asked before the window looks");
        assert_eq!(asks.take_fullscreen(), Some(true));
        assert_eq!(asks.take_fullscreen(), None, "taken once");
        assert!(!asks.fullscreen(), "the window has not said it is in full screen yet");
        asks.set_in_fullscreen(true);
        assert!(asks.fullscreen());
        asks.close();
        assert!(asks.close_asked());
        let off = asks.off_screen();
        assert!(!off.load(Ordering::Relaxed), "on the screen until the window says otherwise");
        asks.set_off_screen(true);
        assert!(off.load(Ordering::Relaxed));
    }

    #[test]
    fn the_most_pictures_are_taken_when_they_change() {
        let asks = WindowAsks::default();
        asks.set_most_pictures(None);
        assert_eq!(asks.take_most_pictures(), None, "the screen's own rate from the start: nothing asked");
        asks.set_most_pictures(Some(60));
        asks.set_most_pictures(Some(60));
        assert_eq!(asks.take_most_pictures(), Some(Some(60)));
        assert_eq!(asks.take_most_pictures(), None, "taken once");
        asks.set_most_pictures(None);
        assert_eq!((asks.take_most_pictures(), asks.most_pictures()), (Some(None), None));
    }
}
