// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The app's own things on the Mac beyond its windows: an item of its own in the app menu, the Mac's alert to ask the
//! player one thing, Finder showing a folder, another running copy brought to the front, and what the Mac keeps for the
//! app by its bundle (the bundle's place and id, the user's cache folder), and the app's quit. For the app's Uninstall (app/src/uninstall.rs) and Bring Saves…
//! (app/src/first_open.rs); the app gives the
//! words, nothing here knows the game. AppKit on the main thread; run only by the app: no test calls it.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::{Path, PathBuf};

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString};

fn class(name: &CStr) -> Result<&'static AnyClass, String> {
    AnyClass::get(name).ok_or_else(|| format!("AppKit has no {}", name.to_string_lossy()))
}

fn text(s: &str) -> Retained<NSString> {
    NSString::from_str(s)
}

/// The app's one application object.
fn app() -> Result<Retained<AnyObject>, String> {
    // SAFETY: NSApplication's shared object, asked on the main thread.
    Ok(unsafe { msg_send![class(c"NSApplication")?, sharedApplication] })
}

/// The app's name as the app menu shows it ("About", "Hide" and "Quit" followed by it: winit names them after the
/// process), instead of its program file's name. Before the app's event loop starts.
pub fn name_app(name: &str) {
    // SAFETY: NSProcessInfo's documented setter, before AppKit reads the name for the menu.
    unsafe {
        if let Ok(info) = class(c"NSProcessInfo") {
            let info: Retained<AnyObject> = msg_send![info, processInfo];
            let _: () = msg_send![&*info, setProcessName: &*text(name)];
        }
    }
}

/// What an item does when chosen.
struct Chosen {
    action: Box<dyn Fn()>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this class has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SilentHillRemasterMenuItemTarget"]
    #[ivars = Chosen]
    struct ItemTarget;

    unsafe impl NSObjectProtocol for ItemTarget {}

    impl ItemTarget {
        #[unsafe(method(chosen:))]
        fn chosen(&self, _sender: &AnyObject) {
            (self.ivars().action)();
        }

        /// The item answers while one of the app's own windows waits (the first open's panel).
        #[unsafe(method(worksWhenModal))]
        fn works_when_modal(&self) -> bool {
            true
        }
    }
);

/// The mark on the app's own items in the app menu (the item's tag): how a later one finds them.
const OURS: isize = 0x5348;

/// An item titled `title` in the app menu (the menu named after the app), just above its Quit with a line between them;
/// the app's own items stand together there in the order added, one line under them all. `action` runs when the player
/// chooses it. Kept for as long as the app runs. Main thread only, once the app has
/// started (its menu made).
pub fn add_app_item(title: &str, action: impl Fn() + 'static) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("the app menu is changed on the main thread")?;
    let target = ItemTarget::alloc(mtm).set_ivars(Chosen { action: Box::new(action) });
    // SAFETY: NSObject's init.
    let target: Retained<ItemTarget> = unsafe { msg_send![super(target), init] };
    // SAFETY: the app's main menu, its first item's menu (the app menu) and AppKit's documented makers and setters, on
    // the main thread. A menu item holds its target weakly: the target is kept below for the app's life.
    unsafe {
        let bar: Option<Retained<AnyObject>> = msg_send![&*app()?, mainMenu];
        let bar = bar.ok_or("the app has no menu")?;
        let count: isize = msg_send![&*bar, numberOfItems];
        if count == 0 {
            return Err("the app menu is empty".into());
        }
        let first: Retained<AnyObject> = msg_send![&*bar, itemAtIndex: 0isize];
        let menu: Option<Retained<AnyObject>> = msg_send![&*first, submenu];
        let menu = menu.ok_or("the app menu has no items")?;
        let quit: isize = msg_send![&*menu, indexOfItemWithTarget: None::<&AnyObject>, andAction: sel!(terminate:)];
        let at: isize = if quit >= 0 { quit } else { msg_send![&*menu, numberOfItems] };
        let item: Allocated<AnyObject> = msg_send![class(c"NSMenuItem")?, alloc];
        let item: Retained<AnyObject> = msg_send![item, initWithTitle: &*text(title), action: sel!(chosen:), keyEquivalent: &*text("")];
        let _: () = msg_send![&*item, setTarget: &*target];
        let _: () = msg_send![&*item, setTag: OURS];
        // An item of the app's already there, with its line under it: this one goes under it, above that line.
        let grouped = at >= 2 && {
            let line: Retained<AnyObject> = msg_send![&*menu, itemAtIndex: at - 1];
            let above: Retained<AnyObject> = msg_send![&*menu, itemAtIndex: at - 2];
            let is_line: bool = msg_send![&*line, isSeparatorItem];
            let tag: isize = msg_send![&*above, tag];
            is_line && tag == OURS
        };
        if grouped {
            let _: () = msg_send![&*menu, insertItem: &*item, atIndex: at - 1];
        } else {
            let _: () = msg_send![&*menu, insertItem: &*item, atIndex: at];
            let line: Retained<AnyObject> = msg_send![class(c"NSMenuItem")?, separatorItem];
            let _: () = msg_send![&*menu, insertItem: &*line, atIndex: at + 1];
        }
    }
    std::mem::forget(target);
    Ok(())
}

/// The Mac's alert, in front, with `headline` over `words` and `buttons` (the first on the right, taken by Return; one
/// titled Cancel also by Escape), the one at `destructive` marked so (red); a caution sign on the app's icon. The
/// place of the button pressed. Main thread only.
pub fn ask(headline: &str, words: &str, buttons: &[&str], destructive: Option<usize>) -> Result<usize, String> {
    // SAFETY: AppKit's NSAlert and its documented setters, on the main thread; the alert is held until it is answered.
    unsafe {
        let alert: Retained<AnyObject> = msg_send![class(c"NSAlert")?, new];
        let _: () = msg_send![&*alert, setMessageText: &*text(headline)];
        let _: () = msg_send![&*alert, setInformativeText: &*text(words)];
        // NSAlertStyleCritical: the app's icon with the caution sign.
        let _: () = msg_send![&*alert, setAlertStyle: 2usize];
        for (i, b) in buttons.iter().enumerate() {
            let button: Retained<AnyObject> = msg_send![&*alert, addButtonWithTitle: &*text(b)];
            let marks: bool = msg_send![&*button, respondsToSelector: sel!(setHasDestructiveAction:)];
            if destructive == Some(i) && marks {
                let _: () = msg_send![&*button, setHasDestructiveAction: true];
            }
        }
        let _: () = msg_send![&*app()?, activateIgnoringOtherApps: true];
        // NSAlertFirstButtonReturn, then one up for each button after it.
        let code: isize = msg_send![&*alert, runModal];
        Ok(usize::try_from(code - 1000).unwrap_or(0))
    }
}

/// The app quits, as by its menu's Quit. Main thread only.
pub fn quit() {
    // SAFETY: NSApplication's own terminate, the action of the app menu's Quit, on the main thread.
    unsafe {
        if let Ok(app) = app() {
            let _: () = msg_send![&*app, terminate: None::<&AnyObject>];
        }
    }
}

/// The running app of process `pid` brought to the front with its windows. False: no such app, or it was not.
pub fn bring_to_front(pid: i32) -> bool {
    // SAFETY: NSRunningApplication's documented maker and activation, on the main thread.
    unsafe {
        let Ok(class) = class(c"NSRunningApplication") else { return false };
        let running: Option<Retained<AnyObject>> = msg_send![class, runningApplicationWithProcessIdentifier: pid];
        let Some(running) = running else { return false };
        // NSApplicationActivateAllWindows.
        msg_send![&*running, activateWithOptions: 1usize]
    }
}

fn url(path: &Path) -> Result<Retained<AnyObject>, String> {
    let p = path.to_str().ok_or("a path that is not text")?;
    // SAFETY: NSURL's documented maker.
    Ok(unsafe { msg_send![class(c"NSURL")?, fileURLWithPath: &*text(p)] })
}

/// Finder in front with `path` selected in its folder's window.
pub fn show_in_finder(path: &Path) -> Result<(), String> {
    let u = url(path)?;
    // SAFETY: NSArray's and NSWorkspace's documented makers and calls, on the main thread.
    unsafe {
        let list: Retained<AnyObject> = msg_send![class(c"NSArray")?, arrayWithObject: &*u];
        let ws: Retained<AnyObject> = msg_send![class(c"NSWorkspace")?, sharedWorkspace];
        let _: () = msg_send![&*ws, activateFileViewerSelectingURLs: &*list];
    }
    Ok(())
}

/// The running app's bundle: its folder (where the player put it, also when the Mac runs it from a hidden copy of that
/// place: Gatekeeper's translocation of a downloaded app opened where it was saved) and its id. None when the program
/// is not inside an app bundle (a build run from its folder).
pub fn bundle() -> Option<(PathBuf, String)> {
    // SAFETY: NSBundle's main bundle and its documented properties, read on any thread.
    let (path, id) = unsafe {
        let main: Retained<AnyObject> = msg_send![class(c"NSBundle").ok()?, mainBundle];
        let id: Option<Retained<NSString>> = msg_send![&*main, bundleIdentifier];
        let path: Option<Retained<NSString>> = msg_send![&*main, bundlePath];
        (PathBuf::from(path?.to_string()), id?.to_string())
    };
    if path.extension().is_none_or(|e| e != "app") {
        return None;
    }
    Some((original(&path).unwrap_or(path), id))
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    fn SecTranslocateIsTranslocatedURL(path: *const c_void, translocated: *mut bool, error: *mut *const c_void) -> u8;
    fn SecTranslocateCreateOriginalPathForURL(translocated: *const c_void, error: *mut *const c_void) -> *const c_void;
}

/// Where a translocated bundle really is (none: not translocated).
fn original(path: &Path) -> Option<PathBuf> {
    let u = url(path).ok()?;
    // SAFETY: the Security framework's two documented calls on a file URL (NSURL is toll-free bridged to CFURL); the
    // URL it makes is owned here, taken over by `Retained` and released with it.
    unsafe {
        let mut translocated = false;
        let p = Retained::as_ptr(&u) as *const c_void;
        if SecTranslocateIsTranslocatedURL(p, &mut translocated, std::ptr::null_mut()) == 0 || !translocated {
            return None;
        }
        let made = SecTranslocateCreateOriginalPathForURL(p, std::ptr::null_mut());
        let made: Retained<AnyObject> = Retained::from_raw(made as *mut AnyObject)?;
        let s: Option<Retained<NSString>> = msg_send![&*made, path];
        Some(PathBuf::from(s?.to_string()))
    }
}

unsafe extern "C" {
    fn confstr(name: c_int, buf: *mut c_char, len: usize) -> usize;
}

/// The user's own cache folder (the system's, where it keeps each app's compiled graphics programs under the app's
/// bundle id). None when the system tells none.
pub fn user_cache_folder() -> Option<PathBuf> {
    // _CS_DARWIN_USER_CACHE_DIR, from <unistd.h>.
    const CACHE: c_int = 65538;
    let mut buf = vec![0 as c_char; 1024];
    // SAFETY: confstr writes at most `len` bytes, ending with a NUL, into the buffer given.
    let n = unsafe { confstr(CACHE, buf.as_mut_ptr(), buf.len()) };
    if n == 0 || n > buf.len() {
        return None;
    }
    // SAFETY: the string confstr wrote, NUL ended within the buffer.
    let s = unsafe { CStr::from_ptr(buf.as_ptr()) };
    Some(PathBuf::from(s.to_str().ok()?))
}
