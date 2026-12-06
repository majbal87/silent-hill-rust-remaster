// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Mac's screen clock and window: a winit window whose view holds a `CAMetalLayer`, and a `CAMetalDisplayLink` on
//! that layer as the screen's clock. Built here, run only by the app (`run_window`; no test calls it, and the app asks
//! the owner before opening a window).
//!
//! How the app uses it:
//! - It calls `run_window` once on the main thread with the window's options and a `make` that builds its parts once
//!   the window and layer exist (handed the window's `WindowAsks`, for the app's full screen and close): the
//!   controllers (`controllers::mac::GameControllers`; the window hands them its keyboard's changes as they come), the
//!   game's step wrapped as a `Game` (the game's world and services, built around the `GameFrame` each step is
//!   handed), and the drawing (Part 8's renderer, which draws into the layer).
//! - Each display link callback, in order: **wait for the screen** (the link calls back when a picture is wanted, with
//!   the time it will be shown, `targetPresentationTimestamp`); **read the controllers**; **run the due game steps**;
//!   **draw** the blend for that show time; **show** it (the renderer presents the link's drawable, or its own, for
//!   that time). The link asks for one frame of delay (`preferredFrameLatency` 1) and the screen's full rate, or
//!   for fewer pictures a second when the app asks for at most so many (`WindowAsks::set_most_pictures`, the game's
//!   Frame Rate row; `pictures_on`). The rate follows the screen the window is on: asked again when it moves to one
//!   of another rate.
//! - Without a display link (it came in macOS 14), a steady beat at the screen's rate from the Mac's clock drives the
//!   same loop from winit's event loop (`Beat`).
//! - In the Mac's full screen the layer is not opaque, so the picture goes through the system's merging of windows and
//!   has a refresh to spare; in a window it is opaque (`Open::merged_in_full_screen`).
//! - After each picture the window looks at what the app asks (`WindowAsks`): full screen in or out, or closing; and
//!   tells back whether it is in full screen now.
//! - The game is the app in front (the owner, Nov 8): the window takes the keyboard as it opens and when clicked
//!   while another app has it. The controllers are told each time the app comes to the front or another app does
//!   (`Controllers::front`, when the window gains or loses the keyboard): the player's controller is the game's, its
//!   rumble included, only while it is in front, as macOS gives it the controller's presses only then (the owner,
//!   Nov 21: the vibration felt doubled in SH Studio with the game running behind it). The mouse pointer hides over the game once it has been still for `POINTER_HIDE`, in a
//!   window and in full screen, and shows again when the mouse moves (Version 1's rule); over the menu bar (the
//!   system's own, outside the game's view) it always shows.
//! - The window closes (or the app asks it to): the link stops and `run_window` returns. The player's game never ends
//!   on its own (no deadline: `WindowOptions::deadline` none). A test's run gives one and ends when it passes.
//! - Or the app calls `run_window_after` with a first part, run once on the main thread when the app has started and
//!   before the window opens (the first open's own window and work, panel.rs), which then gives the window's options
//!   and make; from there all is as above.
//!
//! Times: the display link's are the Mac's media clock (`CACurrentMediaTime`), turned into a `Duration` since the
//! window opened; the fallback's are `Instant`s since then. One run uses one of them throughout.

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::rc::Rc;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSObject, NSObjectProtocol, NSRunLoop, NSRunLoopCommonModes, NSString};
use objc2_core_foundation::CGSize;
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLPixelFormat};
use objc2_quartz_core::{
    CACurrentMediaTime, CAFrameRateRange, CAMetalDisplayLink, CAMetalDisplayLinkDelegate, CAMetalDisplayLinkUpdate,
    CAMetalDrawable, CAMetalLayer,
};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::keyboard::{KeyCode, ModifiersState};
use winit::window::{Fullscreen, Window, WindowId};

use crate::asks::{BarsSeen, BarsWindow, SideBars, WindowAsks};
use crate::controllers::KeyChange;
use crate::runner::{Callback, Controllers, Draw, Game, Runner};
use crate::timer::Beat;

/// A drawable the display link hands out with its callback.
pub type Drawable = Retained<ProtocolObject<dyn CAMetalDrawable>>;

/// The drawing on the Mac: draws each picture, and is handed the display link's drawable for it first (it presents
/// that drawable, or lets it go and presents its own).
pub trait LayerDraw: Draw {
    fn drawable(&mut self, _drawable: Drawable) {}
}

/// What the app builds once the window and its layer exist.
pub struct Parts {
    pub controllers: Box<dyn Controllers>,
    pub game: Box<dyn Game>,
    pub draw: Box<dyn LayerDraw>,
}

/// The window's options.
#[derive(Clone, Debug)]
pub struct WindowOptions {
    pub title: String,
    /// The window's inside, in points.
    pub width: f64,
    pub height: f64,
    /// The Mac's own full screen at the start (the green button and Cmd+Ctrl+F switch it at any time).
    pub fullscreen: bool,
    /// Frames of delay the display link may hold (1: the least; 2 only if measured frames are missed).
    pub frame_latency: f32,
    /// At most so many pictures a second from the start (none: the screen's own rate).
    pub most_pictures: Option<u32>,
    /// Bars each side of the game's picture from the start (`WindowAsks::set_side_bars`).
    pub side_bars: bool,
    /// A test's run ends on its own after this long. None, the player's own start: the window stays until the player
    /// closes it (or the game's own EXIT asks), however long that is.
    pub deadline: Option<Duration>,
}

/// Opens the window, runs the loop on the screen's clock until the window closes (or a test's deadline passes), then returns.
/// Main thread only. Never called by a test: it opens a window.
pub fn run_window(
    options: WindowOptions,
    make: impl FnOnce(&Window, &CAMetalLayer, Rc<WindowAsks>) -> Parts + 'static,
) -> Result<(), Box<dyn Error>> {
    run_app(options, Some(Box::new(make)), None)
}

/// As `run_window`, with `first` run once on the main thread when the app has started, before the window opens: the
/// app's own panels (`panel::Panel`) and its work before the game (the first open), which then give the window's
/// options and the make of its parts (none: the run ends there, no window opened). Main thread only. Never called by a
/// test: it opens windows.
pub fn run_window_after(first: impl FnOnce() -> Result<Option<(WindowOptions, Make)>, String> + 'static) -> Result<(), Box<dyn Error>> {
    // The window's options as `first` gives them, before the window opens.
    let unset = WindowOptions {
        title: String::new(),
        width: 0.0,
        height: 0.0,
        fullscreen: false,
        frame_latency: 1.0,
        most_pictures: None,
        side_bars: false,
        deadline: None,
    };
    run_app(unset, None, Some(Box::new(first)))
}

/// The make of the window's parts, boxed (for `run_window_after`'s first part to give).
pub fn make(make: impl FnOnce(&Window, &CAMetalLayer, Rc<WindowAsks>) -> Parts + 'static) -> Make {
    Box::new(make)
}

fn run_app(options: WindowOptions, make: Option<Make>, first: Option<First>) -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = WindowApp {
        make,
        first,
        open: None,
        error: None,
        modifiers: ModifiersState::empty(),
        asks: {
            let asks = Rc::<WindowAsks>::default();
            start_asks(&asks, &options);
            asks
        },
        focused: false,
        told_front: None,
        pointer_moved: Instant::now(),
        pointer_hidden: false,
        options,
    };
    event_loop.run_app(&mut app)?;
    match app.error {
        Some(e) => Err(e.into()),
        None => Ok(()),
    }
}

/// What the window's options ask from the start, told to the asks before the window opens: the most pictures a second
/// (already taken: the clock is set as the window opens) and the side bars. One rule for a plain start (`run_window`)
/// and for the window opened after the app's first part (`run_window_after`): a window opened wide for the side bars
/// keeps them at its first turn (`follow_side_bars`), with no narrowing and widening at the start.
fn start_asks(asks: &WindowAsks, options: &WindowOptions) {
    asks.set_most_pictures(options.most_pictures);
    asks.take_most_pictures();
    asks.set_side_bars(options.side_bars);
}

/// The make of the window's parts once the window and its layer exist.
pub type Make = Box<dyn FnOnce(&Window, &CAMetalLayer, Rc<WindowAsks>) -> Parts>;
/// The app's first part before the window (`run_window_after`).
type First = Box<dyn FnOnce() -> Result<Option<(WindowOptions, Make)>, String>>;

/// The loop and the app's parts, shared by the display link's callback and winit's events (main thread only).
struct Looping {
    runner: Runner,
    parts: Parts,
}

impl Looping {
    fn frame(&mut self, at: Callback, drawable: Option<Drawable>) {
        let Parts { controllers, game, draw } = &mut self.parts;
        if let Some(d) = drawable {
            draw.drawable(d);
        }
        self.runner.frame(at, controllers.as_mut(), game.as_mut(), draw.as_mut());
    }
}

/// The screen's clock this run.
enum ScreenClock {
    Link { link: Retained<CAMetalDisplayLink>, _delegate: Retained<LinkDelegate> },
    Beat(Beat),
}

struct Open {
    // The link is stopped before the layer and window go.
    clock: ScreenClock,
    /// The screen's refreshes a second the clock was last set by (none: the system told none).
    screen_hz: Option<f64>,
    looping: Rc<RefCell<Looping>>,
    started: Instant,
    /// When a test's run ends on its own (none: never, the player's game).
    deadline: Option<Instant>,
    layer: Retained<CAMetalLayer>,
    window: Window,
    /// What the layer was last told of full screen (`merged_in_full_screen`; none: nothing yet).
    merged: Option<bool>,
    /// The Mac's own change of full screen under way (`FullScreenChange`), and what tells it of the Mac's words.
    full_screen: Rc<FullScreenChange>,
    _full_screen_watch: Option<Retained<FullScreenWatch>>,
    /// The side bars the window holds, followed (`follow_side_bars`).
    bars: SideBars,
}

struct WindowApp {
    options: WindowOptions,
    make: Option<Make>,
    /// The app's part before the window, run once at the start (none: the window opens at once).
    first: Option<First>,
    open: Option<Open>,
    error: Option<String>,
    /// The keyboard's modifier keys held (for Cmd+Ctrl+F).
    modifiers: ModifiersState,
    /// What the app asks of the window, and its full screen told back.
    asks: Rc<WindowAsks>,
    /// The window has the keyboard (the app is in front).
    focused: bool,
    /// What the controllers were last told of it (`Controllers::front`; none: not yet).
    told_front: Option<bool>,
    /// The mouse pointer over the window: when it last moved, and whether it is hidden.
    pointer_moved: Instant,
    pointer_hidden: bool,
}

/// How long the mouse pointer stays still before it hides over the game (Version 1's `POINTER_HIDE`).
const POINTER_HIDE: Duration = Duration::from_secs(2);

impl WindowApp {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<Open, String> {
        let mtm = MainThreadMarker::new().ok_or("the window opens on the main thread")?;
        let o = &self.options;
        // Borderless full screen on the Mac is its own full screen (a space of its own, the green button's). In full
        // screen from the start, the window is never seen at its window size: made hidden, sent to full screen, then
        // shown (winit's own order for a window made in full screen), so the Mac's full screen opens straight from the
        // launch. The window keeps the settings' size for when it leaves full screen.
        // (With side bars asked from the start the window is first seen with them: made hidden, widened, then shown.)
        let hidden = o.fullscreen || o.side_bars;
        let attributes = Window::default_attributes()
            .with_title(o.title.clone())
            .with_inner_size(LogicalSize::new(o.width, o.height))
            .with_visible(!hidden);
        let window = event_loop.create_window(attributes).map_err(|e| e.to_string())?;
        let mut bars = SideBars::default();
        self.asks.set_scale(window.scale_factor());
        if o.fullscreen {
            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        } else {
            bars.look(o.side_bars, &BarsOn(&window), &self.asks);
        }
        if hidden {
            window.set_visible(true);
        }
        // The game in front from the start: the app made active, its window given the keyboard.
        window.focus_window();
        let layer = metal_layer(&window)?;
        let make = self.make.take().ok_or("the window opens once")?;
        self.asks.set_in_fullscreen(window.fullscreen().is_some());
        let parts = make(&window, &layer, self.asks.clone());
        let looping = Rc::new(RefCell::new(Looping { runner: Runner::new(), parts }));
        let started = Instant::now();
        let screen_hz = screen_rate(&window);
        self.asks.set_screen_rate(screen_hz.map_or(0, |hz| hz.round() as u32));
        let pictures = pictures_on(screen_hz, self.asks.most_pictures());
        let clock = if AnyClass::get(c"CAMetalDisplayLink").is_some() {
            let delegate = LinkDelegate::new(mtm, looping.clone(), CACurrentMediaTime());
            let link = CAMetalDisplayLink::initWithMetalLayer(CAMetalDisplayLink::alloc(), &layer);
            link.setPreferredFrameLatency(o.frame_latency);
            if let Some(hz) = pictures {
                let hz = hz as f32;
                link.setPreferredFrameRateRange(CAFrameRateRange { minimum: hz, maximum: hz, preferred: hz });
            }
            link.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            // SAFETY: the main thread's run loop, on the main thread; the link stays on it until `invalidate`.
            unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
            ScreenClock::Link { link, _delegate: delegate }
        } else {
            ScreenClock::Beat(Beat::at_rate(pictures))
        };
        let full_screen = Rc::new(FullScreenChange::default());
        let watch = FullScreenWatch::on(mtm, &window, full_screen.clone());
        let mut open = Open { clock, screen_hz, looping, started, deadline: o.deadline.map(|d| started + d), layer, window, merged: None, full_screen, _full_screen_watch: watch, bars };
        open.merged_in_full_screen();
        Ok(open)
    }

    /// The window moved or changed size: on a screen of another rate now, the clock is set by it.
    fn follow_screen(&mut self) {
        if let Some(open) = self.open.as_mut()
            && screen_rate(&open.window) != open.screen_hz
        {
            open.set_rate(&self.asks);
        }
    }

    fn close(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(open) = self.open.take()
            && let ScreenClock::Link { link, .. } = &open.clock
        {
            link.invalidate();
        }
        event_loop.exit();
    }
}

impl Open {
    /// In the Mac's full screen the picture goes through the Mac's own merging of windows, as a window's does: the
    /// layer says it is not opaque there (every picture's alpha is 1, so nothing behind it shows), and is opaque in a
    /// window as before. Why (docs/notes/full-direct.md): an opaque layer alone in full screen is handed straight to
    /// the display, and that way has no refresh to spare on any Mac: the system takes the picture at the last moment,
    /// so whenever the system itself is busy for an instant after the game's work is done, the picture before stands
    /// a refresh longer, and a run can settle at half the screen's rate. Merged, the system holds each picture one
    /// refresh before it shows (a window's pictures are held three), which takes those instants up. No number in it:
    /// the rule is the same on every screen and chip. `SH_FULL_DIRECT=1`: straight to the display, for comparing.
    fn merged_in_full_screen(&mut self) {
        let merged = self.window.fullscreen().is_some() && std::env::var_os("SH_FULL_DIRECT").is_none_or(|v| v != "1");
        if self.merged != Some(merged) {
            self.merged = Some(merged);
            // SAFETY: CALayer's plain setter, on the main thread.
            let _: () = unsafe { msg_send![&*self.layer, setOpaque: !merged] };
        }
    }

    /// The side bars the app asks for (`WindowAsks::set_side_bars`), followed (`SideBars::follow`: where the asking
    /// changed, and while they are held whenever the window's size, its screen's pixels a point or its place changed:
    /// the player dragged it, it came onto another screen). Only a window: in full screen, or while the Mac changes it,
    /// nothing is done, and the change is made once the window is a window again.
    fn follow_side_bars(&mut self, asks: &WindowAsks) {
        let asked = asks.side_bars();
        if self.bars.idle(asked) || self.window.fullscreen().is_some() || self.full_screen.word.get().is_some() {
            return;
        }
        self.bars.follow(asked, &BarsOn(&self.window), asks, Instant::now());
    }

    /// The clock set to the pictures a second for the screen the window is on now and the most the app asks
    /// (`pictures_on`): at a new ask, and when the window came onto a screen of another rate.
    fn set_rate(&mut self, asks: &WindowAsks) {
        self.screen_hz = screen_rate(&self.window);
        asks.set_screen_rate(self.screen_hz.map_or(0, |hz| hz.round() as u32));
        let Some(hz) = pictures_on(self.screen_hz, asks.most_pictures()) else { return };
        match &mut self.clock {
            ScreenClock::Link { link, .. } => {
                let hz = hz as f32;
                link.setPreferredFrameRateRange(CAFrameRateRange { minimum: hz, maximum: hz, preferred: hz });
            }
            ScreenClock::Beat(beat) => *beat = Beat::at_rate(Some(hz)),
        }
        eprintln!("[window] {hz} pictures a second ({})", asks.most_pictures().map_or("the screen's own rate".into(), |m| format!("at most {m} asked")));
    }
}

/// The refreshes a second of the screen the window is on (none: the system tells none).
fn screen_rate(window: &Window) -> Option<f64> {
    window.current_monitor().and_then(|m| m.refresh_rate_millihertz()).map(|mhz| f64::from(mhz) / 1000.0)
}

/// The pictures a second on a screen of `screen` refreshes a second when at most `most` are asked: the screen's own
/// rate, or `most` where the screen shows more (none: the screen's rate unknown and nothing asked; the clock is left
/// to the system).
fn pictures_on(screen: Option<f64>, most: Option<u32>) -> Option<f64> {
    match (screen, most.map(f64::from)) {
        (Some(screen), Some(most)) => Some(screen.min(most)),
        (screen, most) => screen.or(most),
    }
}

impl ApplicationHandler for WindowApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(first) = self.first.take() {
            match first() {
                Ok(Some((options, make))) => {
                    start_asks(&self.asks, &options);
                    self.options = options;
                    self.make = Some(make);
                }
                Ok(None) => {
                    event_loop.exit();
                    return;
                }
                Err(e) => {
                    self.error = Some(e);
                    event_loop.exit();
                    return;
                }
            }
        }
        if self.open.is_some() || self.make.is_none() {
            return;
        }
        match self.open(event_loop) {
            Ok(open) => self.open = Some(open),
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let change = match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => {
                self.close(event_loop);
                return;
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m.state();
                return;
            }
            // Cmd+F (Version 1's), Cmd+Ctrl+F (every Mac app's) or Alt+Enter (Version 1's on Windows): full screen in or
            // out (never a key for the game).
            WindowEvent::KeyboardInput { event, .. }
                if full_screen_press(event.physical_key, event.state, self.modifiers) =>
            {
                if !event.repeat
                    && let Some(open) = &self.open
                {
                    let window = &open.window;
                    window.set_fullscreen(window.fullscreen().is_none().then_some(Fullscreen::Borderless(None)));
                }
                return;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(key) = event.physical_key else { return };
                if event.state == ElementState::Pressed { KeyChange::Down(key) } else { KeyChange::Up(key) }
            }
            WindowEvent::Focused(true) => {
                self.focused = true;
                return;
            }
            WindowEvent::Focused(false) => {
                self.focused = false;
                KeyChange::AllUp
            }
            // The pointer moved: shown again, and still from now (the game reads none).
            WindowEvent::CursorMoved { .. } => {
                self.pointer_moved = Instant::now();
                if self.pointer_hidden
                    && let Some(open) = &self.open
                {
                    open.window.set_cursor_visible(true);
                    self.pointer_hidden = false;
                }
                return;
            }
            // A click on the game while another app is in front brings the game to the front, keyboard and all.
            WindowEvent::MouseInput { state, .. } => {
                if state == ElementState::Pressed
                    && !self.focused
                    && let Some(open) = &self.open
                {
                    open.window.focus_window();
                }
                return;
            }
            WindowEvent::Resized(size) => {
                // The pictures follow the window's size in pixels (the drawing reads each drawable's own size).
                if let Some(open) = &self.open {
                    open.layer.setDrawableSize(drawable_size(size.width, size.height));
                }
                self.follow_screen();
                return;
            }
            WindowEvent::Moved(_) => {
                self.follow_screen();
                return;
            }
            // On a screen of other pixels to a point now: said to the app (its readout's letters are sized in points).
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.asks.set_scale(scale_factor);
                return;
            }
            _ => return,
        };
        // The keyboard to the controllers, kept for their next read.
        if let Some(open) = &self.open
            && let Ok(mut looping) = open.looping.try_borrow_mut()
        {
            looping.parts.controllers.key(change);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(open) = self.open.as_mut() else { return };
        // The controllers told whether the app is in front, here rather than at the focus event: the loop may be in a
        // callback then, and while the window is hidden no callback may come at all.
        if self.told_front != Some(self.focused)
            && let Ok(mut looping) = open.looping.try_borrow_mut()
        {
            looping.parts.controllers.front(self.focused);
            self.told_front = Some(self.focused);
        }
        let now = Instant::now();
        if past(open.deadline, now) || self.asks.close_asked() {
            self.close(event_loop);
            return;
        }
        // The app's asks since the last picture, and the full screen as it is now.
        if let Some(on) = self.asks.take_fullscreen() {
            open.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        }
        self.asks.set_in_fullscreen(open.window.fullscreen().is_some());
        // Whether the Mac shows the window at all now, read at every turn of the loop (off the screen the display link
        // stops calling and the game stands still: the sound holds with it). Not during the Mac's own change of full
        // screen, when it calls the window off the screen though the player is at it (`FullScreenChange`).
        let shown = on_screen(&open.window);
        // (Asked at every turn, shown or not: shown again is how a change is known to be over, and said in the log.)
        let changing = open.full_screen.under_way(shown, now);
        self.asks.set_off_screen(!shown && !changing);
        open.merged_in_full_screen();
        open.follow_side_bars(&self.asks);
        if self.asks.take_most_pictures().is_some() {
            open.set_rate(&self.asks);
        }
        // The pointer hides over the game once it has been still for `POINTER_HIDE`.
        if !self.pointer_hidden && self.pointer_moved.elapsed() >= POINTER_HIDE {
            open.window.set_cursor_visible(false);
            self.pointer_hidden = true;
        }
        let mut beats = None;
        if let ScreenClock::Beat(beat) = &mut open.clock {
            if let Some(at) = beat.due(now - open.started)
                && let Ok(mut looping) = open.looping.try_borrow_mut()
            {
                looping.frame(at, None);
            }
            beats = beat.next().map(|next| open.started + next);
        }
        event_loop.set_control_flow(wake(open.deadline, beats).map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(Open { clock: ScreenClock::Link { link, .. }, .. }) = self.open.take() {
            link.invalidate();
        }
    }
}

/// A key the window takes for full screen in or out: Cmd+F or Alt+Enter going down (the system's repeat too). Only the
/// press, as Version 1 takes it: every letting go reaches the controllers, so Enter (START) pressed alone and let go
/// with Alt held is still let go.
fn full_screen_press(key: PhysicalKey, state: ElementState, modifiers: ModifiersState) -> bool {
    state == ElementState::Pressed
        && ((key == PhysicalKey::Code(KeyCode::KeyF) && modifiers.super_key())
            || (key == PhysicalKey::Code(KeyCode::Enter) && modifiers.alt_key()))
}

/// The window's view made to hold a `CAMetalLayer` (the renderer draws into it, and the display link runs on it), at
/// the window's scale and size in pixels. The layer gets the system's graphics card so the link hands out drawables,
/// in 8-bit sRGB (the renderer writes linear colour and the card encodes it, as in the headless run's pictures).
/// The display link owns the layer's drawables: nothing else may ask the layer for one while a link runs on it.
fn metal_layer(window: &Window) -> Result<Retained<CAMetalLayer>, String> {
    let handle = window.window_handle().map_err(|e| e.to_string())?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return Err("the window is not an AppKit window".into());
    };
    // SAFETY: winit's view, alive while the window is; used on the main thread.
    let view: &AnyObject = unsafe { appkit.ns_view.cast::<AnyObject>().as_ref() };
    let layer = CAMetalLayer::new();
    if let Some(device) = MTLCreateSystemDefaultDevice() {
        layer.setDevice(Some(&device));
    }
    // 16-bit floating point (the owner, Nov 8: no banding in Full Color): the picture in linear light, deeper than the
    // 8 bits a channel it had, so a smooth fog never steps. SDR as before: sRGB's colours in linear light, not the
    // extended space and no extended range asked for, so white is the screen's white and nothing is brighter than before.
    layer.setPixelFormat(MTLPixelFormat::RGBA16Float);
    // The pictures are sRGB's colours (as the headless run's PNGs): said so, so the system matches them to the display (a
    // wide-gamut screen would otherwise show them as its own colours, more saturated).
    // SAFETY: CoreGraphics' named colour space, made and released here; the layer retains what it is given.
    unsafe {
        let space = CGColorSpaceCreateWithName(kCGColorSpaceLinearSRGB);
        if !space.is_null() {
            let _: () = msg_send![&*layer, setColorspace: space];
            CGColorSpaceRelease(space);
        }
    }
    let size = window.inner_size();
    layer.setDrawableSize(drawable_size(size.width, size.height));
    // SAFETY: plain NSView and CALayer setters on the main thread: the layer first, then the view hosts it.
    unsafe {
        let _: () = msg_send![&*layer, setContentsScale: window.scale_factor()];
        let _: () = msg_send![view, setLayer: &*layer];
        let _: () = msg_send![view, setWantsLayer: true];
    }
    Ok(layer)
}

/// CoreGraphics' colour space, as the layer takes it (opaque).
#[repr(C)]
struct CGColorSpace {
    _private: [u8; 0],
}

// SAFETY: the layer's `colorspace` is a `CGColorSpaceRef`, encoded as a pointer to the struct `CGColorSpace`.
unsafe impl objc2::encode::RefEncode for CGColorSpace {
    const ENCODING_REF: objc2::encode::Encoding = objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("CGColorSpace", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceLinearSRGB: *const std::ffi::c_void;
    static kCGColorSpaceExtendedLinearSRGB: *const std::ffi::c_void;
    fn CGColorSpaceCreateWithName(name: *const std::ffi::c_void) -> *mut CGColorSpace;
    fn CGColorSpaceRelease(space: *mut CGColorSpace);
}

/// HDR on the window's layer (`layer`, the `CAMetalLayer` the window was made with), or off: on, the layer asks the
/// screen for its room above white (extended dynamic range) and its colours are sRGB's in linear light, extended: 0 to
/// 1 as before, above 1 brighter than white; off, as the window opened (sRGB in linear light, nothing above white).
/// On the main thread.
pub fn set_extended_range(layer: *mut std::ffi::c_void, on: bool) {
    if layer.is_null() {
        return;
    }
    // SAFETY: CoreGraphics' named colour space, made and released here; the layer retains what it is given; plain
    // CAMetalLayer setters on the main thread, on the window's own layer.
    unsafe {
        let layer: &AnyObject = &*layer.cast::<AnyObject>();
        let _: () = msg_send![layer, setWantsExtendedDynamicRangeContent: on];
        let name = if on { kCGColorSpaceExtendedLinearSRGB } else { kCGColorSpaceLinearSRGB };
        let space = CGColorSpaceCreateWithName(name);
        if !space.is_null() {
            let _: () = msg_send![layer, setColorspace: space];
            CGColorSpaceRelease(space);
        }
    }
}

/// The room above white of the screen the window `view` (its NSView) is on: now (1 while nothing on it asks for more)
/// and the most it can reach (1: a screen with no HDR). On the main thread.
pub fn headroom(view: *mut std::ffi::c_void) -> (f32, f32) {
    if view.is_null() {
        return (1.0, 1.0);
    }
    // SAFETY: the window's own NSView, alive while the window is; asked on the main thread.
    unsafe {
        let view: &AnyObject = &*view.cast::<AnyObject>();
        let window: Option<Retained<AnyObject>> = msg_send![view, window];
        let screen: Option<Retained<AnyObject>> = window.and_then(|w| msg_send![&*w, screen]);
        screen.map_or((1.0, 1.0), |s| {
            let now: f64 = msg_send![&*s, maximumExtendedDynamicRangeColorComponentValue];
            let most: f64 = msg_send![&*s, maximumPotentialExtendedDynamicRangeColorComponentValue];
            (now as f32, most as f32)
        })
    }
}

/// The window's NSView (for `headroom`), null where it is not an AppKit window.
pub fn view_of(window: &Window) -> *mut std::ffi::c_void {
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::AppKit(appkit)) => appkit.ns_view.as_ptr(),
        _ => std::ptr::null_mut(),
    }
}

/// Whether the Mac shows any of `window` now (its occlusion state's visible bit): not while it is hidden, minimised, on
/// another Space or wholly covered, nor while the screen sleeps. A window that cannot be asked counts as shown. On the
/// main thread.
fn on_screen(window: &Window) -> bool {
    /// `NSWindowOcclusionStateVisible`.
    const VISIBLE: usize = 1 << 1;
    let view = view_of(window);
    if view.is_null() {
        return true;
    }
    // SAFETY: the window's own NSView, alive while the window is; asked on the main thread.
    unsafe {
        let view: &AnyObject = &*view.cast::<AnyObject>();
        let window: Option<Retained<AnyObject>> = msg_send![view, window];
        window.is_none_or(|w| {
            let state: usize = msg_send![&*w, occlusionState];
            state & VISIBLE != 0
        })
    }
}

/// The Mac's window as its side bars see it (`SideBars`): what it is, the screen it is on, and its width changed.
struct BarsOn<'a>(&'a Window);

impl BarsWindow for BarsOn<'_> {
    fn seen(&self) -> BarsSeen {
        let size = self.0.inner_size();
        let at = self.0.outer_position().map_or([0, 0], |at| [at.x, at.y]);
        ([size.width, size.height], self.0.scale_factor(), at)
    }

    fn frame(&self) -> Option<[f64; 4]> {
        let view = view_of(self.0);
        if view.is_null() {
            return None;
        }
        // SAFETY: the window's own NSView, alive while the window is; asked on the main thread.
        unsafe {
            let view: &AnyObject = &*view.cast::<AnyObject>();
            let ns_window: Option<Retained<AnyObject>> = msg_send![view, window];
            let frame: objc2_core_foundation::CGRect = msg_send![&*ns_window?, frame];
            Some([frame.origin.x, frame.origin.y, frame.size.width, frame.size.height])
        }
    }

    /// Each screen by its size less what its top keeps from a full screen (a MacBook's camera housing).
    fn screens(&self, each: &mut dyn FnMut([f64; 4], f64)) {
        let Some(class) = AnyClass::get(c"NSScreen") else { return };
        // SAFETY: NSScreen's own class method and its screens' plain getters, on the main thread.
        unsafe {
            let screens: Option<Retained<AnyObject>> = msg_send![class, screens];
            let Some(screens) = screens else { return };
            let count: usize = msg_send![&*screens, count];
            for i in 0..count {
                let screen: Retained<AnyObject> = msg_send![&*screens, objectAtIndex: i];
                let frame: objc2_core_foundation::CGRect = msg_send![&*screen, frame];
                let tells: bool = msg_send![&*screen, respondsToSelector: sel!(safeAreaInsets)];
                let insets: EdgeInsets = if tells { msg_send![&*screen, safeAreaInsets] } else { EdgeInsets::default() };
                let share = crate::asks::bar_share(frame.size.width, frame.size.height - insets.top).unwrap_or(0.0);
                each([frame.origin.x, frame.origin.y, frame.size.width, frame.size.height], share);
            }
        }
    }

    fn edge_dragged(&self) -> bool {
        in_live_resize(self.0)
    }

    fn mouse_held(&self) -> bool {
        mouse_held()
    }

    fn widen(&self, by: f64, width: f64, height: f64) {
        let window = self.0;
        let _ = window.request_inner_size(LogicalSize::new(width + by, height));
        if let Ok(at) = window.outer_position() {
            let at = at.to_logical::<f64>(window.scale_factor());
            window.set_outer_position(winit::dpi::LogicalPosition::new(at.x - by / 2.0, at.y));
        }
        eprintln!("[window] {} points {} for the side bars: {} x {} points", by.abs(), if by > 0.0 { "wider" } else { "narrower" }, width + by, height);
    }
}

/// Whether the mouse's button is held now (the player may be dragging the window onto another screen). On the main
/// thread.
fn mouse_held() -> bool {
    let Some(event) = AnyClass::get(c"NSEvent") else { return false };
    // SAFETY: NSEvent's own class method (the buttons held now, whatever events are still to come), on the main thread.
    let buttons: usize = unsafe { msg_send![event, pressedMouseButtons] };
    buttons & 1 != 0
}

/// Whether the player is dragging an edge of `window` now (the Mac's live resize). On the main thread.
fn in_live_resize(window: &Window) -> bool {
    let view = view_of(window);
    if view.is_null() {
        return false;
    }
    // SAFETY: the window's own NSView, alive while the window is; asked on the main thread.
    unsafe {
        let view: &AnyObject = &*view.cast::<AnyObject>();
        let live: bool = msg_send![view, inLiveResize];
        live
    }
}

/// The Mac's edge insets (`NSEdgeInsets`), as a screen tells its safe area.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct EdgeInsets {
    top: f64,
    left: f64,
    bottom: f64,
    right: f64,
}

// SAFETY: four doubles in AppKit's order, as `NSEdgeInsets` is laid out.
unsafe impl objc2::Encode for EdgeInsets {
    const ENCODING: objc2::Encoding = objc2::Encoding::Struct("NSEdgeInsets", &[f64::ENCODING, f64::ENCODING, f64::ENCODING, f64::ENCODING]);
}

/// The Mac's own change of full screen, in or out (the green button, the keys, the game's Display row: one animation
/// of the Mac's). For its half second or so the Mac calls the window off the screen and the screen's clock is silent,
/// yet the player has not left: the window must not be said off the screen there, or the sound would hold with a game
/// that is only waiting for the Mac (engine-sound `hold`: a dip, and a spoken line's last half second twice). Under
/// way from the Mac's word that it starts (`will`) until the window reads shown again after its word that it ended
/// (`did`; at that word itself the Mac can still call the window off the screen for a moment). Never for long, so a
/// change that never ends, or a player who does leave in the middle of one, is off the screen as ever: `CHANGE_MOST`
/// after the start, `SHOWN_WITHIN` after the end.
#[derive(Default)]
struct FullScreenChange {
    /// The change under way: when the Mac said it starts, and when it said it ended (none: not yet).
    word: Cell<Option<(Instant, Option<Instant>)>>,
}

/// The longest a change of full screen is taken to last (the Mac's own animation: half a second to 0.8 s measured).
const CHANGE_MOST: Duration = Duration::from_secs(3);
/// The longest after a change's end the window is still taken as shown while the Mac says otherwise (measured: about
/// 10 ms).
const SHOWN_WITHIN: Duration = Duration::from_millis(250);

impl FullScreenChange {
    /// The Mac says a change starts.
    fn will(&self, now: Instant) {
        self.word.set(Some((now, None)));
    }

    /// The Mac says the change ended.
    fn did(&self, now: Instant) {
        if let Some((start, _)) = self.word.get() {
            self.word.set(Some((start, Some(now))));
        }
    }

    /// Whether a change is under way at `now`, the Mac showing the window (`shown`) or not. Said in the log as it
    /// ends (a window check reads it beside the sound's own line, `[sound] held with the game`).
    fn under_way(&self, shown: bool, now: Instant) -> bool {
        let Some((start, ended)) = self.word.get() else { return false };
        let over = match ended {
            Some(end) => shown || now.saturating_duration_since(end) >= SHOWN_WITHIN,
            None => now.saturating_duration_since(start) >= CHANGE_MOST,
        };
        if over {
            self.word.set(None);
            eprintln!(
                "[window] the Mac's change of full screen: {:.3} s, the window not said off the screen in it{}",
                now.saturating_duration_since(start).as_secs_f64(),
                if shown { "" } else { " (not shown at its end: off the screen from here)" }
            );
        }
        !over
    }
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSWindowWillEnterFullScreenNotification: &'static NSString;
    static NSWindowDidEnterFullScreenNotification: &'static NSString;
    static NSWindowWillExitFullScreenNotification: &'static NSString;
    static NSWindowDidExitFullScreenNotification: &'static NSString;
}

/// What the Mac tells of the window's changes of full screen (its notifications), for `FullScreenChange`.
struct WatchIvars {
    change: Rc<FullScreenChange>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this class has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SilentHillRemasterFullScreenWatch"]
    #[ivars = WatchIvars]
    struct FullScreenWatch;

    unsafe impl NSObjectProtocol for FullScreenWatch {}

    impl FullScreenWatch {
        #[unsafe(method(fullScreenWillChange:))]
        fn full_screen_will_change(&self, _notification: &AnyObject) {
            self.ivars().change.will(Instant::now());
        }

        #[unsafe(method(fullScreenDidChange:))]
        fn full_screen_did_change(&self, _notification: &AnyObject) {
            self.ivars().change.did(Instant::now());
        }
    }
);

impl FullScreenWatch {
    /// Told of `window`'s changes of full screen from here on, for as long as it is kept (none where the window is not
    /// an AppKit one: nothing is then ever under way).
    fn on(mtm: MainThreadMarker, window: &Window, change: Rc<FullScreenChange>) -> Option<Retained<FullScreenWatch>> {
        let view = view_of(window);
        if view.is_null() {
            return None;
        }
        let this = FullScreenWatch::alloc(mtm).set_ivars(WatchIvars { change });
        // SAFETY: NSObject's init.
        let this: Retained<FullScreenWatch> = unsafe { msg_send![super(this), init] };
        // SAFETY: the window's own NSView and its NSWindow, alive while the window is, on the main thread; AppKit's
        // own notification names; the centre keeps no hold on the watch and forgets it when it goes.
        unsafe {
            let view: &AnyObject = &*view.cast::<AnyObject>();
            let ns_window: Option<Retained<AnyObject>> = msg_send![view, window];
            let ns_window = ns_window?;
            let centre: Retained<AnyObject> = msg_send![AnyClass::get(c"NSNotificationCenter")?, defaultCenter];
            let words = [
                (NSWindowWillEnterFullScreenNotification, sel!(fullScreenWillChange:)),
                (NSWindowWillExitFullScreenNotification, sel!(fullScreenWillChange:)),
                (NSWindowDidEnterFullScreenNotification, sel!(fullScreenDidChange:)),
                (NSWindowDidExitFullScreenNotification, sel!(fullScreenDidChange:)),
            ];
            for (name, word) in words {
                let _: () = msg_send![&*centre, addObserver: &*this, selector: word, name: name, object: &*ns_window];
            }
        }
        Some(this)
    }
}

/// A drawable size in pixels (never zero: a minimised window keeps one pixel).
fn drawable_size(width: u32, height: u32) -> CGSize {
    CGSize { width: f64::from(width.max(1)), height: f64::from(height.max(1)) }
}

/// The display link's delegate: each callback turns the link's times into the loop's and runs one frame of it.
struct LinkIvars {
    looping: Rc<RefCell<Looping>>,
    /// The media clock when the window opened (the loop's times start there).
    start: f64,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this class has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SilentHillRemasterDisplayLinkDelegate"]
    #[ivars = LinkIvars]
    struct LinkDelegate;

    unsafe impl NSObjectProtocol for LinkDelegate {}

    unsafe impl CAMetalDisplayLinkDelegate for LinkDelegate {
        #[unsafe(method(metalDisplayLink:needsUpdate:))]
        fn metal_display_link_needs_update(&self, _link: &CAMetalDisplayLink, update: &CAMetalDisplayLinkUpdate) {
            let ivars = self.ivars();
            let now = since(ivars.start, CACurrentMediaTime());
            let show_at = since(ivars.start, update.targetPresentationTimestamp());
            // SAFETY: the update's drawable, possibly none (a layer without a device).
            let drawable: Option<Drawable> = unsafe { msg_send![update, drawable] };
            if let Ok(mut looping) = ivars.looping.try_borrow_mut() {
                looping.frame(Callback { now, show_at }, drawable);
            }
        }
    }
);

impl LinkDelegate {
    fn new(mtm: MainThreadMarker, looping: Rc<RefCell<Looping>>, start: f64) -> Retained<LinkDelegate> {
        let this = LinkDelegate::alloc(mtm).set_ivars(LinkIvars { looping, start });
        // SAFETY: NSObject's init.
        unsafe { msg_send![super(this), init] }
    }
}

/// Whether a run asked to end on its own has reached its end. With none asked (the player's own start) it never has:
/// the player's game does not end on its own.
fn past(deadline: Option<Instant>, now: Instant) -> bool {
    deadline.is_some_and(|end| now >= end)
}

/// When the loop next wakes by itself: at a test run's end or the beat's next picture, whichever is first. None of
/// them: it sleeps until the next event (the display link's pictures and the window's events wake it as before).
fn wake(deadline: Option<Instant>, beat: Option<Instant>) -> Option<Instant> {
    match (deadline, beat) {
        (Some(end), Some(beat)) => Some(end.min(beat)),
        (end, beat) => end.or(beat),
    }
}

/// A media clock time as the loop's: the time since `start` (never before it).
fn since(start: f64, t: f64) -> Duration {
    Duration::from_secs_f64((t - start).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The options' asks from the start reach the asks whole, whichever way the window is opened: the side bars too
    /// (left out for the window opened after the app's first part, a window opened wide for the readout gave its bars
    /// back at its first turn and took them again), and the most pictures a second already taken.
    #[test]
    fn the_options_asks_are_told_before_the_window_opens() {
        let options = |most_pictures, side_bars| WindowOptions {
            title: String::new(),
            width: 640.0,
            height: 480.0,
            fullscreen: false,
            frame_latency: 1.0,
            most_pictures,
            side_bars,
            deadline: None,
        };
        let asks = WindowAsks::default();
        start_asks(&asks, &options(Some(60), true));
        assert!(asks.side_bars(), "the side bars asked from the start are asked at the window's first turn");
        assert_eq!(asks.most_pictures(), Some(60));
        assert_eq!(asks.take_most_pictures(), None, "taken: the clock is set as the window opens");
        // The asks made unset before the app's first part (`run_window_after`), then told its options: the same.
        let asks = WindowAsks::default();
        start_asks(&asks, &options(None, false));
        assert!(!asks.side_bars());
        start_asks(&asks, &options(Some(30), true));
        assert!(asks.side_bars());
        assert_eq!(asks.most_pictures(), Some(30));
        assert_eq!(asks.take_most_pictures(), None);
    }

    /// The Mac's own change of full screen is not the player leaving: under way from its start until the window reads
    /// shown after its end, whatever the Mac calls the window meanwhile; then off the screen is off the screen again.
    /// Never for long: a change that never ends, and a window not shown after one, are off the screen as ever.
    #[test]
    fn a_change_of_full_screen_is_not_leaving() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let change = FullScreenChange::default();
        assert!(!change.under_way(false, at(0)), "no change: a window off the screen is off the screen");
        // The Mac's animation: called not shown from 120 ms, its end said at 520 ms, shown at 530 ms.
        change.will(at(0));
        for ms in [0, 120, 300, 519] {
            assert!(change.under_way(ms < 120, at(ms)), "{ms} ms into the change");
        }
        change.did(at(520));
        assert!(change.under_way(false, at(521)), "the end said, the window not shown yet");
        assert!(!change.under_way(true, at(530)), "shown again: over");
        assert!(!change.under_way(false, at(900)), "the player leaving after it is off the screen");
        // A change that never ends.
        change.will(at(1000));
        assert!(change.under_way(false, at(3999)));
        assert!(!change.under_way(false, at(4000)));
        // The player leaves in the middle of one: not shown after its end.
        change.will(at(5000));
        change.did(at(5600));
        assert!(change.under_way(false, at(5849)));
        assert!(!change.under_way(false, at(5850)));
        // An end without a start is nothing.
        change.did(at(6000));
        assert!(!change.under_way(false, at(6001)));
    }

    /// Only the presses with the modifier held are the window's; every letting go reaches the controllers.
    /// The screen's own rate, or the most asked where the screen shows more; never more than the screen shows.
    #[test]
    fn the_pictures_a_second() {
        assert_eq!(pictures_on(Some(120.0), None), Some(120.0));
        assert_eq!(pictures_on(Some(120.0), Some(60)), Some(60.0));
        assert_eq!(pictures_on(Some(120.0), Some(30)), Some(30.0));
        assert_eq!(pictures_on(Some(120.0), Some(240)), Some(120.0), "the screen shows no more than its own");
        assert_eq!(pictures_on(Some(59.94), Some(60)), Some(59.94));
        assert_eq!(pictures_on(None, Some(60)), Some(60.0));
        assert_eq!(pictures_on(None, None), None);
    }

    /// The player's game (no end asked) is never past its end, a day or a year on, and the loop sets no wake for one;
    /// a test's run is past its end from the moment it comes, and the loop wakes for it even with nothing happening.
    #[test]
    fn only_a_run_that_asked_ends_on_its_own() {
        let started = Instant::now();
        let hours = |h: u64| started + Duration::from_secs(h * 3600);
        for later in [hours(0), hours(8), hours(24), hours(24 * 365)] {
            assert!(!past(None, later), "the player's game never ends on its own");
        }
        assert_eq!(wake(None, None), None, "nothing to wake for: the loop sleeps until an event");
        assert_eq!(wake(None, Some(hours(1))), Some(hours(1)), "the beat's next picture alone");
        let end = Some(started + Duration::from_secs(60));
        assert!(!past(end, started + Duration::from_secs(59)));
        assert!(past(end, started + Duration::from_secs(60)) && past(end, hours(8)));
        assert_eq!(wake(end, None), end, "a test's run wakes at its end");
        assert_eq!(wake(end, Some(hours(1))), end);
        assert_eq!(wake(Some(hours(1)), end), end, "whichever is first");
    }

    #[test]
    fn full_screen_takes_only_the_press() {
        let enter = PhysicalKey::Code(KeyCode::Enter);
        let f = PhysicalKey::Code(KeyCode::KeyF);
        assert!(!full_screen_press(enter, ElementState::Pressed, ModifiersState::empty()));
        assert!(full_screen_press(enter, ElementState::Pressed, ModifiersState::ALT));
        assert!(!full_screen_press(enter, ElementState::Released, ModifiersState::ALT));
        assert!(full_screen_press(f, ElementState::Pressed, ModifiersState::SUPER));
        assert!(!full_screen_press(f, ElementState::Released, ModifiersState::SUPER));
    }
}
