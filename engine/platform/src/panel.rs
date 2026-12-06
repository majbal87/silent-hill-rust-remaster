// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The app's own small window before the game's, on the Mac: a line of a few words over a few more, a bar showing how
//! far along something is, and buttons; and the Mac's own file chooser over it. AppKit's own controls, on the main
//! thread, inside the app's event loop before the game's window opens (`mac::run_window_after`). The app gives the
//! words; nothing here knows the game. Run only by the app: no test opens it.
//!
//! Each wait is a modal session on the window (AppKit's way of keeping a window answering while work goes on): the
//! window's events are taken, the caller's `poll` is asked each `BEAT` (or at once on an event), and the wait ends at
//! a button, at the window's close button, when `poll` says the work is done, or at the panel's deadline (as closed).
//!
//! Fixed numbers, ours: the window's size and its controls' places (points, the Mac's usual margins), and `BEAT`, how
//! often the words and the bar follow the work (a tenth of a second: smooth to the eye, nothing to the processor).

use std::ffi::CStr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString};

/// How often a wait asks its `poll` when no event comes.
const BEAT: Duration = Duration::from_millis(100);
/// The window's inside (points).
const WIDTH: f64 = 560.0;
const HEIGHT: f64 = 250.0;
/// The margin round everything, and the words' left edge (right of the app's icon).
const MARGIN: f64 = 20.0;
const TEXT_LEFT: f64 = 104.0;
/// The modal codes: a button's (`BUTTON` + its place), the close button's.
const BUTTON: isize = 2000;
const CLOSED: isize = 1900;
/// AppKit's own codes: a session still running; the file chooser's OK.
const CONTINUE: isize = -1002;
const OK: isize = 1;

/// The bar under the words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bar {
    None,
    /// Working, how far along not known.
    Waiting,
    /// This share done (0 to 1).
    Share(f64),
}

/// How a wait ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The button at this place (the first given is 0).
    Pressed(usize),
    /// The window's close button, or the panel's deadline.
    Closed,
    /// The caller's `poll` said the work is done.
    Done,
}

/// The window, its controls and the buttons shown now.
pub struct Panel {
    window: Retained<AnyObject>,
    headline: Retained<AnyObject>,
    words: Retained<AnyObject>,
    bar: Retained<AnyObject>,
    buttons: Vec<Retained<AnyObject>>,
    labels: Vec<String>,
    /// Whether Return presses the first of the buttons shown now.
    returns: bool,
    target: Retained<Target>,
    /// When a test's run ends on its own; none for the player's own (it stays until the player answers or closes it).
    deadline: Option<Instant>,
    /// The app menu's Quit, taken by the panel while it is up (its target and action given back when it goes).
    quit: Option<(Retained<AnyObject>, Option<Retained<AnyObject>>)>,
}

fn class(name: &CStr) -> Result<&'static AnyClass, String> {
    AnyClass::get(name).ok_or_else(|| format!("AppKit has no {}", name.to_string_lossy()))
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

fn text(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

/// The app's one application object.
fn app() -> Retained<AnyObject> {
    // SAFETY: NSApplication's shared object, made by the event loop before this runs; asked on the main thread.
    unsafe { msg_send![class(c"NSApplication").expect("AppKit"), sharedApplication] }
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSModalPanelRunLoopMode: &'static NSString;
}

/// AppKit's modal session, as `beginModalSessionForWindow:` hands it out (opaque).
#[repr(C)]
struct ModalSession {
    _private: [u8; 0],
}

// SAFETY: `NSModalSession` is a pointer to the struct `_NSModalSession`.
unsafe impl objc2::encode::RefEncode for ModalSession {
    const ENCODING_REF: objc2::encode::Encoding = objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("_NSModalSession", &[]));
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this class has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SilentHillRemasterPanelTarget"]
    struct Target;

    unsafe impl NSObjectProtocol for Target {}

    impl Target {
        /// A button: the wait ends with its place.
        #[unsafe(method(pressed:))]
        fn pressed(&self, sender: &AnyObject) {
            // SAFETY: the button's tag, then AppKit's stop of the modal session running, on the main thread.
            unsafe {
                let tag: isize = msg_send![sender, tag];
                let _: () = msg_send![&*app(), stopModalWithCode: tag];
            }
        }

        /// The app menu's Quit (Cmd+Q) while the panel is up: the wait ends as closed (the event loop is not left from
        /// inside its own start; the app ends when the first part says so).
        #[unsafe(method(quit:))]
        fn quit(&self, _sender: &AnyObject) {
            // SAFETY: as above.
            unsafe {
                let _: () = msg_send![&*app(), stopModalWithCode: CLOSED];
            }
        }

        /// The panel's own items answer while its wait runs.
        #[unsafe(method(worksWhenModal))]
        fn works_when_modal(&self) -> bool {
            true
        }

        /// The window's close button: the wait ends as closed; the window stays until the panel goes.
        #[unsafe(method(windowShouldClose:))]
        fn should_close(&self, _sender: &AnyObject) -> bool {
            // SAFETY: as above.
            unsafe {
                let _: () = msg_send![&*app(), stopModalWithCode: CLOSED];
            }
            false
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker) -> Retained<Target> {
        let this = Target::alloc(mtm).set_ivars(());
        // SAFETY: NSObject's init.
        unsafe { msg_send![super(this), init] }
    }
}

/// The app menu's Quit: the item of the main menu's menus that sends `terminate:` (none: no such menu).
fn quit_item() -> Option<Retained<AnyObject>> {
    // SAFETY: the app's main menu and its items, read on the main thread.
    unsafe {
        let menu: Option<Retained<AnyObject>> = msg_send![&*app(), mainMenu];
        let menu = menu?;
        let count: isize = msg_send![&*menu, numberOfItems];
        for i in 0..count {
            let item: Retained<AnyObject> = msg_send![&*menu, itemAtIndex: i];
            let sub: Option<Retained<AnyObject>> = msg_send![&*item, submenu];
            let Some(sub) = sub else { continue };
            let found: isize = msg_send![&*sub, indexOfItemWithTarget: None::<&AnyObject>, andAction: sel!(terminate:)];
            if found >= 0 {
                return msg_send![&*sub, itemAtIndex: found];
            }
        }
        None
    }
}

impl Panel {
    /// The window, titled `title`, centred and in front, empty; with a `deadline` (a test's run) every wait on it ends by then from now. Main
    /// thread only, once the app's event loop runs.
    pub fn new(title: &str, deadline: Option<Duration>) -> Result<Panel, String> {
        let mtm = MainThreadMarker::new().ok_or("the panel opens on the main thread")?;
        // SAFETY: AppKit's classes and their documented setters and makers, on the main thread; every object made here
        // is held by the panel (the window not released when closed) or by its view.
        unsafe {
            let window: Allocated<AnyObject> = msg_send![class(c"NSWindow")?, alloc];
            // Titled, closable, minimisable; drawn into its own buffer.
            let window: Retained<AnyObject> =
                msg_send![window, initWithContentRect: rect(0.0, 0.0, WIDTH, HEIGHT), styleMask: 1usize | 2 | 4, backing: 2usize, defer: false];
            let _: () = msg_send![&*window, setReleasedWhenClosed: false];
            let _: () = msg_send![&*window, setTitle: &*text(title)];
            let content: Retained<AnyObject> = msg_send![&*window, contentView];
            let icon: Option<Retained<AnyObject>> = msg_send![&*app(), applicationIconImage];
            if let Some(icon) = icon {
                let view: Retained<AnyObject> = msg_send![class(c"NSImageView")?, imageViewWithImage: &*icon];
                let _: () = msg_send![&*view, setFrame: rect(MARGIN, HEIGHT - MARGIN - 64.0, 64.0, 64.0)];
                let _: () = msg_send![&*content, addSubview: &*view];
            }
            let width = WIDTH - TEXT_LEFT - MARGIN;
            let headline: Retained<AnyObject> = msg_send![class(c"NSTextField")?, labelWithString: &*text("")];
            let bold: Retained<AnyObject> = msg_send![class(c"NSFont")?, boldSystemFontOfSize: 15.0f64];
            let _: () = msg_send![&*headline, setFont: &*bold];
            let _: () = msg_send![&*headline, setFrame: rect(TEXT_LEFT, HEIGHT - MARGIN - 22.0, width, 22.0)];
            let _: () = msg_send![&*content, addSubview: &*headline];
            let words: Retained<AnyObject> = msg_send![class(c"NSTextField")?, wrappingLabelWithString: &*text("")];
            // The words from under the line down to above the buttons (the bar, when shown, lies over their foot: the
            // words shown with it are short).
            let _: () = msg_send![&*words, setFrame: rect(TEXT_LEFT, 56.0, width, HEIGHT - MARGIN - 22.0 - 8.0 - 56.0)];
            let _: () = msg_send![&*content, addSubview: &*words];
            let bar: Allocated<AnyObject> = msg_send![class(c"NSProgressIndicator")?, alloc];
            let bar: Retained<AnyObject> = msg_send![bar, initWithFrame: rect(TEXT_LEFT, 62.0, width, 20.0)];
            // The bar style (0), its share from 0 to 1.
            let _: () = msg_send![&*bar, setStyle: 0usize];
            let _: () = msg_send![&*bar, setMinValue: 0.0f64];
            let _: () = msg_send![&*bar, setMaxValue: 1.0f64];
            let _: () = msg_send![&*bar, setHidden: true];
            let _: () = msg_send![&*content, addSubview: &*bar];
            let target = Target::new(mtm);
            let _: () = msg_send![&*window, setDelegate: &*target];
            let _: () = msg_send![&*window, center];
            let _: () = msg_send![&*window, makeKeyAndOrderFront: None::<&AnyObject>];
            let app = app();
            let activate: bool = msg_send![&*app, respondsToSelector: sel!(activate)];
            if activate {
                let _: () = msg_send![&*app, activate];
            } else {
                let _: () = msg_send![&*app, activateIgnoringOtherApps: true];
            }
            let quit = quit_item().map(|item| {
                let had: Option<Retained<AnyObject>> = msg_send![&*item, target];
                let _: () = msg_send![&*item, setTarget: &*target];
                let _: () = msg_send![&*item, setAction: sel!(quit:)];
                (item, had)
            });
            Ok(Panel { window, headline, words, bar, buttons: Vec::new(), labels: Vec::new(), returns: true, target, deadline: deadline.map(|d| Instant::now() + d), quit })
        }
    }

    /// The window shows `headline` over `words`, the bar as `bar` says, and `buttons` along its foot (the first, the
    /// one Return presses, at the right). Only what changed is set again.
    pub fn show(&mut self, headline: &str, words: &str, bar: Bar, buttons: &[&str]) {
        self.shown(headline, words, bar, buttons, true);
    }

    /// As `show`, while work runs: no button is pressed by Return (its buttons stop the work, so a stray Return never
    /// does).
    pub fn show_working(&mut self, headline: &str, words: &str, bar: Bar, buttons: &[&str]) {
        self.shown(headline, words, bar, buttons, false);
    }

    fn shown(&mut self, headline: &str, words: &str, bar: Bar, buttons: &[&str], returns: bool) {
        // SAFETY: the panel's own controls and AppKit's documented setters and makers, on the main thread.
        unsafe {
            let _: () = msg_send![&*self.headline, setStringValue: &*text(headline)];
            let _: () = msg_send![&*self.words, setStringValue: &*text(words)];
            match bar {
                Bar::None => {
                    let _: () = msg_send![&*self.bar, stopAnimation: None::<&AnyObject>];
                    let _: () = msg_send![&*self.bar, setHidden: true];
                }
                Bar::Waiting => {
                    let _: () = msg_send![&*self.bar, setIndeterminate: true];
                    let _: () = msg_send![&*self.bar, setHidden: false];
                    let _: () = msg_send![&*self.bar, startAnimation: None::<&AnyObject>];
                }
                Bar::Share(share) => {
                    let _: () = msg_send![&*self.bar, stopAnimation: None::<&AnyObject>];
                    let _: () = msg_send![&*self.bar, setIndeterminate: false];
                    let _: () = msg_send![&*self.bar, setDoubleValue: share.clamp(0.0, 1.0)];
                    let _: () = msg_send![&*self.bar, setHidden: false];
                }
            }
            if self.returns == returns && self.labels.iter().map(String::as_str).eq(buttons.iter().copied()) {
                return;
            }
            for b in self.buttons.drain(..) {
                let _: () = msg_send![&*b, removeFromSuperview];
            }
            let Ok(button_class) = class(c"NSButton") else { return };
            let content: Retained<AnyObject> = msg_send![&*self.window, contentView];
            let mut right = WIDTH - MARGIN;
            for (place, label) in buttons.iter().enumerate() {
                let b: Retained<AnyObject> =
                    msg_send![button_class, buttonWithTitle: &*text(label), target: &*self.target, action: sel!(pressed:)];
                let _: () = msg_send![&*b, setTag: BUTTON + place as isize];
                if place == 0 && returns {
                    let _: () = msg_send![&*b, setKeyEquivalent: &*text("\r")];
                }
                let _: () = msg_send![&*b, sizeToFit];
                let fitted: CGRect = msg_send![&*b, frame];
                let width = (fitted.size.width + 16.0).max(100.0);
                right -= width;
                let _: () = msg_send![&*b, setFrame: rect(right, MARGIN - 6.0, width, 32.0)];
                right -= 4.0;
                let _: () = msg_send![&*content, addSubview: &*b];
                self.buttons.push(b);
            }
            self.labels = buttons.iter().map(|s| s.to_string()).collect();
            self.returns = returns;
        }
    }

    /// Whether the panel's deadline has passed (every wait then ends at once, as closed).
    pub fn past_deadline(&self) -> bool {
        self.deadline.is_some_and(|d| Instant::now() >= d)
    }

    /// Waits for a button or the close button (or the deadline: as closed).
    pub fn ask(&mut self) -> Answer {
        self.wait(|_| true)
    }

    /// Waits for a button or the close button (or the deadline: as closed), asking `poll` each beat meanwhile (it may
    /// show the work's progress); `poll` saying false (the work done) ends the wait as done.
    pub fn wait(&mut self, mut poll: impl FnMut(&mut Panel) -> bool) -> Answer {
        let app = app();
        // SAFETY: AppKit's modal session on the panel's own window, begun and ended here on the main thread; the event
        // asked for is left in the queue (not taken) so the session takes it.
        unsafe {
            let session: *mut ModalSession = msg_send![&*app, beginModalSessionForWindow: &*self.window];
            let answer = loop {
                let code: isize = autoreleasepool(|_| msg_send![&*app, runModalSession: session]);
                if code != CONTINUE {
                    break match code {
                        CLOSED => Answer::Closed,
                        c if c >= BUTTON => Answer::Pressed((c - BUTTON) as usize),
                        _ => Answer::Closed,
                    };
                }
                if !poll(self) {
                    break Answer::Done;
                }
                if self.past_deadline() {
                    break Answer::Closed;
                }
                autoreleasepool(|_| {
                    let until: Retained<AnyObject> = msg_send![class(c"NSDate").expect("Foundation"), dateWithTimeIntervalSinceNow: BEAT.as_secs_f64()];
                    let _: Option<Retained<AnyObject>> =
                        msg_send![&*app, nextEventMatchingMask: u64::MAX, untilDate: &*until, inMode: NSModalPanelRunLoopMode, dequeue: false];
                });
            };
            let _: () = msg_send![&*app, endModalSession: session];
            answer
        }
    }

    /// The Mac's own file chooser, `message` at its top and `prompt` on its button: files (and folders with
    /// `folders`), one or several (`many`). What was chosen; none when it was cancelled (or the deadline came).
    pub fn choose(&mut self, message: &str, prompt: &str, folders: bool, many: bool) -> Option<Vec<PathBuf>> {
        // SAFETY: AppKit's open panel and its documented setters, run modal on the main thread; the timer that ends it
        // at the deadline is taken off the run loop before this returns.
        unsafe {
            let chooser: Retained<AnyObject> = msg_send![class(c"NSOpenPanel").ok()?, openPanel];
            let _: () = msg_send![&*chooser, setMessage: &*text(message)];
            let _: () = msg_send![&*chooser, setPrompt: &*text(prompt)];
            let _: () = msg_send![&*chooser, setCanChooseFiles: true];
            let _: () = msg_send![&*chooser, setCanChooseDirectories: folders];
            let _: () = msg_send![&*chooser, setAllowsMultipleSelection: many];
            let _: () = msg_send![&*chooser, setResolvesAliases: true];
            // (A test's run: the chooser ends at the deadline. The player's own has none and waits for the player.)
            let end = RcBlock::new(|_timer: *mut AnyObject| {
                let _: () = msg_send![&*app(), abortModal];
            });
            let timer: Option<Retained<AnyObject>> = match self.deadline {
                Some(deadline) => {
                    let left = deadline.saturating_duration_since(Instant::now()).as_secs_f64();
                    let timer: Retained<AnyObject> = msg_send![class(c"NSTimer").ok()?, timerWithTimeInterval: left, repeats: false, block: &*end];
                    let run_loop: Retained<AnyObject> = msg_send![class(c"NSRunLoop").ok()?, currentRunLoop];
                    let _: () = msg_send![&*run_loop, addTimer: &*timer, forMode: NSModalPanelRunLoopMode];
                    Some(timer)
                }
                None => None,
            };
            let code: isize = msg_send![&*chooser, runModal];
            if let Some(timer) = &timer {
                let _: () = msg_send![&**timer, invalidate];
            }
            if code != OK {
                return None;
            }
            let urls: Retained<AnyObject> = msg_send![&*chooser, URLs];
            let count: usize = msg_send![&*urls, count];
            let mut chosen = Vec::with_capacity(count);
            for i in 0..count {
                let url: Retained<AnyObject> = msg_send![&*urls, objectAtIndex: i];
                let path: Option<Retained<NSString>> = msg_send![&*url, path];
                if let Some(path) = path {
                    chosen.push(PathBuf::from(path.to_string()));
                }
            }
            Some(chosen)
        }
    }
}

impl Drop for Panel {
    /// The window taken off the screen and let go (its delegate first).
    fn drop(&mut self) {
        // SAFETY: the panel's own window, on the main thread.
        unsafe {
            if let Some((item, had)) = self.quit.take() {
                let _: () = msg_send![&*item, setTarget: had.as_deref()];
                let _: () = msg_send![&*item, setAction: sel!(terminate:)];
            }
            let _: () = msg_send![&*self.window, setDelegate: None::<&AnyObject>];
            let _: () = msg_send![&*self.window, orderOut: None::<&AnyObject>];
            let _: () = msg_send![&*self.window, close];
        }
    }
}
