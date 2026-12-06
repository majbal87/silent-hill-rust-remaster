// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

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
    /// The side bars the window holds now, as it last said (`set_bars_held`; none: none held).
    bars_held: Cell<Option<([u32; 2], u32)>>,
    /// The pixels to a point of the screen the window is on, as it last said (0: not said).
    scale: Cell<f64>,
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

/// How long a change of the window's width asked for its bars is waited for before the window is looked at again as
/// it is (the Mac makes it at once; a window it does not let grow keeps its size, and its bars are then taken from
/// its own width).
pub const BARS_WITHIN: Duration = Duration::from_millis(500);

/// What a window holding side bars is when they are looked at (`SideBars`): its inside's pixels, its pixels a point,
/// and where it stands (its corner, in pixels). They are looked at again whenever one of these changed: the player
/// dragged its edge, or moved it (perhaps onto a screen of another shape at the same pixels a point), or it came onto
/// a screen of other pixels a point, or it left full screen elsewhere.
pub type BarsSeen = ([u32; 2], f64, [i32; 2]);

/// The Mac's side of a window that follows the side bars (`SideBars`): what it is now, what it is on, and its width
/// changed. Everything the bars decide is `SideBars`'s; this only reads the window and resizes it.
pub trait BarsWindow {
    /// What it is now.
    fn seen(&self) -> BarsSeen;
    /// Its frame (x, y, width, height), in the Mac's points as its screens' are; none before it has one.
    fn frame(&self) -> Option<[f64; 4]>;
    /// Each screen there is: its frame, and the bar each side of a 4:3 picture in its full screen (`bar_share`; 0:
    /// none).
    fn screens(&self, each: &mut dyn FnMut([f64; 4], f64));
    /// Whether the player is dragging its edge now.
    fn edge_dragged(&self) -> bool;
    /// Whether the mouse's button is held now (the player may be dragging it onto another screen).
    fn mouse_held(&self) -> bool;
    /// Made `by` points wider (narrower below 0) than its `width` x `height` points, its left edge moved half of that
    /// the other way, so the picture stays where it is on the screen.
    fn widen(&self, by: f64, width: f64, height: f64);
}

/// The bar share of the screen whose bars a window takes (`BarsWindow::screens`): the one under the window's middle,
/// else the one nearest to it (the first of equals); none before the window has a frame, or with no screen. Its middle
/// never moves when its bars change (they change on both sides alike), so neither does that screen: a window left
/// across the edge of two screens of other shapes keeps one screen's bars. (The screen holding the most of it, the
/// Mac's own choice for a window, could change with the bars and change them back, again and again: one screen set
/// higher than the other, the window hanging below it.)
pub fn share_under(window: &impl BarsWindow) -> Option<f64> {
    let [x, y, w, h] = window.frame()?;
    let (mx, my) = (x + w / 2.0, y + h / 2.0);
    let mut under: Option<(f64, f64)> = None;
    window.screens(&mut |[sx, sy, sw, sh], share| {
        let (dx, dy) = ((sx - mx).max(mx - (sx + sw)).max(0.0), (sy - my).max(my - (sy + sh)).max(0.0));
        let off = dx * dx + dy * dy;
        if under.is_none_or(|(nearest, _)| off < nearest) {
            under = Some((off, share));
        }
    });
    under.map(|(_, share)| share)
}

/// The side bars a window holds, followed as the app asks them and as the window changes (`SideBars::follow`).
#[derive(Debug, Default)]
pub struct SideBars {
    /// The points of side bars it holds and the bar share of the screen they were asked on (none: none asked).
    held: Option<(f64, f64)>,
    /// What the window was when they were last looked at and nothing was left to do (`BarsSeen`).
    seen: Option<BarsSeen>,
    /// A change of its width asked for the bars and not yet seen: what it was, and when it was asked (`BARS_WITHIN`).
    wait: Option<(BarsSeen, Instant)>,
}

impl SideBars {
    /// Nothing to follow: none asked, none held.
    pub fn idle(&self, asked: bool) -> bool {
        !asked && self.held.is_none()
    }

    /// The side bars asked now (`asked`) followed at `now`, at each turn of the window's loop while it is a window (not
    /// in full screen, nor while the Mac changes it): looked at where the asking changed, and while they are held
    /// whenever the window changed (`BarsSeen`: its size, its pixels a point, where it stands), so they stay beside its
    /// picture at any size and are its screen's; not again while a change of its width just asked has yet to show.
    pub fn follow(&mut self, asked: bool, window: &impl BarsWindow, asks: &WindowAsks, now: Instant) {
        let seen = window.seen();
        if asked && self.held.is_some() && self.seen == Some(seen) {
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
        self.seen = (asked && settled).then_some(seen);
        if asked && !settled && self.held != before {
            self.wait = Some((seen, now));
        }
    }

    /// Looked at once, now (the window just made, before it is shown): whether nothing is left to do.
    pub fn look(&mut self, asked: bool, window: &impl BarsWindow, asks: &WindowAsks) -> bool {
        self.look_at(asked, window.seen(), window, asks)
    }

    /// The window, seen as `seen`, made to follow the side bars asked (`asked`). Asked, it holds bars beside its own
    /// width (`with_bars`): newly asked it grows wider by what its own bars lack of its screen's full screen's (the
    /// screen under its middle, `share_under`); asked again after its size changed, the bars it holds stay and it grows only where they
    /// lack; on a screen of another shape now (`with_bars_on`), what the first screen asked is given back and this
    /// screen's asked, narrower or wider, once the player has let go of the window. Asked no more, it gives the bars
    /// back: its own width again. Its left edge moves half the change the other way, so the picture stays where it is
    /// on the screen. The app is told what it holds (`WindowAsks::set_bars_held`): its picture is laid by its own width,
    /// so the bars never move or resize it. Whether nothing is left to do for this size (a change waits while the
    /// player drags the window's edge, or the window onto another screen).
    fn look_at(&mut self, asked: bool, seen: BarsSeen, window: &impl BarsWindow, asks: &WindowAsks) -> bool {
        if !asked && self.held.is_none() {
            return true;
        }
        let ([pixels_wide, pixels_high], scale, _) = seen;
        let (width, height) = (f64::from(pixels_wide) / scale, f64::from(pixels_high) / scale);
        // The width the bars take in pixels, half each side in whole pixels (the picture in the window's middle).
        let held = |given: f64, with: f64| {
            let with = (with * scale).round() as u32;
            Some(([with, pixels_high], with.saturating_sub(2 * (given * scale / 2.0).round() as u32).max(1)))
        };
        let (by, settled) = if asked {
            // (Before the window has a screen its full screen is not known: looked at again at the next turn.)
            let Some(share) = share_under(window) else { return false };
            let (own, with) = with_bars_on(width, height, self.held, share);
            let moved = self.held.is_some_and(|(_, was)| was != share);
            if (with - width).abs() >= 0.5 && (window.edge_dragged() || (moved && window.mouse_held())) {
                // (The player is dragging its edge, or the window onto another screen: the bars it holds stay, what
                // they lack is added, or what this screen asks less given back, when the drag ends.)
                let (given, was) = self.held.unwrap_or((0.0, share));
                self.held = Some((given, was));
                asks.set_bars_held(held(given, width));
                return false;
            }
            // (Under half a point to change: as it is.)
            let change = if (with - width).abs() >= 0.5 { with - width } else { 0.0 };
            let with = width + change;
            self.held = Some((with - own, share));
            asks.set_bars_held(held(with - own, with));
            (change, true)
        } else {
            let given = self.held.take().map_or(0.0, |(given, _)| given).min(width - 1.0).max(0.0);
            asks.set_bars_held(None);
            (-given, true)
        };
        if by == 0.0 {
            return settled;
        }
        window.widen(by, width, height);
        // (Looked at once more at its new size: what it holds said in the pixels it really has.)
        false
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
    /// inside), 2 pixels a point, the screens there are (their frames and their full screens' bar shares), the mouse's
    /// button and its edge held or not, and how many times its width was changed.
    struct Fake {
        frame: Cell<[f64; 4]>,
        screens: Vec<([f64; 4], f64)>,
        mouse: Cell<bool>,
        edge: Cell<bool>,
        changes: Cell<u32>,
    }

    impl Fake {
        fn new(frame: [f64; 4], screens: Vec<([f64; 4], f64)>) -> Fake {
            Fake { frame: Cell::new(frame), screens, mouse: Cell::new(false), edge: Cell::new(false), changes: Cell::new(0) }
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
        fn screens(&self, each: &mut dyn FnMut([f64; 4], f64)) {
            for &(frame, share) in &self.screens {
                each(frame, share);
            }
        }
        fn edge_dragged(&self) -> bool {
            self.edge.get()
        }
        fn mouse_held(&self) -> bool {
            self.mouse.get()
        }
        fn widen(&self, by: f64, width: f64, height: f64) {
            let [x, y, _, _] = self.frame.get();
            self.frame.set([x - by / 2.0, y, width + by, height]);
            self.changes.set(self.changes.get() + 1);
        }
    }

    /// `n` turns of the window's loop at 120 a second, from `now` on.
    fn turns(bars: &mut SideBars, window: &Fake, asks: &WindowAsks, now: &mut Instant, n: u32) {
        for _ in 0..n {
            bars.follow(true, window, asks, *now);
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
        bars.look(true, &window, &asks);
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
        bars.follow(false, &window, &asks, now);
        assert_eq!((window.width(), asks.bars_held(), bars.idle(false)), (own, None, true));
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
        bars.look(true, &window, &asks);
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
