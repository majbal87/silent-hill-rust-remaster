// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The app's own things on Windows beyond its windows, the twin of the Mac's menu.rs: items of its own, Windows' own
//! alert to ask the player one thing, and the app's quit. For the app's Uninstall (app/src/uninstall.rs) and Bring
//! Saves… (app/src/first_open.rs); the app gives the words, nothing here knows the game.
//!
//! **Where the items live: `attach`, and nowhere else.** Windows has no menu bar for them, so each window of the app
//! gets them in its own system menu (the title bar's right-click, the icon at its left, Alt+Space), above Close; in full screen, where
//! the window has no such menu, Alt+Space opens one of the same items, with the ways to a window and to the taskbar above
//! them (`pop_up`).

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};

use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::ApplicationInstallationAndServicing::{ACTCTXW, ActivateActCtx, CreateActCtxW, DeactivateActCtx};
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOG_FLAGS, TASKDIALOG_NOTIFICATIONS, TASKDIALOGCONFIG, TD_WARNING_ICON, TDF_ALLOW_DIALOG_CANCELLATION,
    TDF_POSITION_RELATIVE_TO_WINDOW, TDF_SIZE_TO_CONTENT, TDM_CLICK_BUTTON, TDN_CREATED, TDN_DESTROYED,
};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallWindowProcW, CreatePopupMenu, DefWindowProcW, DestroyMenu, GWL_STYLE, GWLP_WNDPROC, GetSystemMenu, GetSystemMetrics,
    GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, HICON, ICON_BIG, ICON_SMALL, IDCANCEL, IDI_APPLICATION, InsertMenuW, IsWindow,
    LoadIconW, MF_BYCOMMAND, MF_SEPARATOR, MF_STRING, PostMessageW, PrivateExtractIconsW, SC_CLOSE, SC_MINIMIZE, SM_CXICON, SM_CXSMICON, SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, TPM_RETURNCMD, TrackPopupMenu, WM_CLOSE, WM_NCDESTROY, WM_SETICON, WM_SYSCHAR, WM_SYSCOMMAND, 
    WM_WTSSESSION_CHANGE, WNDPROC, WS_SYSMENU, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::core::{HRESULT, HSTRING, PCWSTR, s, w};

/// The app's name, the title of its alerts (`name_app`).
static NAME: OnceLock<String> = OnceLock::new();
/// The app's window now (its first open's, or the game's; 0: none): its alerts stand over it, its quit closes it.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// The PC is locked (nothing of the app is seen).
static LOCKED: AtomicBool = AtomicBool::new(false);

/// An item: its title and what it does.
type Item = (String, Rc<dyn Fn()>);

thread_local! {
    static ITEMS: RefCell<Vec<Item>> = const { RefCell::new(Vec::new()) };
    /// The game's window's own procedure, called after ours (`attach`).
    static BEFORE: Cell<WNDPROC> = const { Cell::new(None) };
    /// Asks the game's window out of full screen (`attach_over`).
    static TO_WINDOW: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
    /// The alert open now that can be cancelled (`ask`; empty: none).
    static ALERT: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

/// The items' numbers in the system menu: Windows keeps the low four bits for itself, and its own start at 0xF000.
const FIRST: usize = 0x1010;
const APART: usize = 0x10;
/// "Window" in full screen's menu (`pop_up`), below the items' numbers.
const WINDOWED: usize = FIRST - APART;

pub fn name_app(name: &str) {
    let _ = NAME.set(name.to_string());
}

/// The PC is locked now (known once the game's window is open).
pub fn locked() -> bool {
    LOCKED.load(SeqCst)
}

/// An item titled `title` in every window the app opens after this on this thread, in the order added; `action` runs
/// there when the player chooses it. One of the same title takes the earlier one's place.
pub fn add_app_item(title: &str, action: impl Fn() + 'static) -> Result<(), String> {
    ITEMS.with_borrow_mut(|items| {
        items.retain(|(t, _)| t != title);
        items.push((title.to_string(), Rc::new(action)));
    });
    Ok(())
}

/// The app's icon at `side` pixels: the first the program carries, else Windows' own for a program with none.
pub(crate) fn app_icon(side: i32) -> HICON {
    let mut path = [0u16; 260];
    let mut icon = [HICON::default()];
    // SAFETY: the program's own file asked for its icon; a failed one leaves the handle empty.
    unsafe {
        GetModuleFileNameW(None, &mut path[..259]);
        PrivateExtractIconsW(&path, 0, side, side, Some(&mut icon), None, 0);
        if icon[0].is_invalid() { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() } else { icon[0] }
    }
}

/// The app's icon on its window `window` and its items in that window's system menu; it is the app's window from now on.
pub(crate) fn attach(window: HWND) {
    WINDOW.store(window.0 as isize, SeqCst);
    for (which, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
        // SAFETY: our own window, given an icon kept to the program's end.
        unsafe { SendMessageW(window, WM_SETICON, WPARAM(which as usize), LPARAM(app_icon(GetSystemMetrics(metric)).0 as isize)) };
    }
    // SAFETY: our own window's own menu, changed on its thread; the strings live through each call.
    let put = ITEMS.with_borrow(|items| unsafe {
        let menu = GetSystemMenu(window, false);
        if items.is_empty() || menu.is_invalid() {
            return Ok(());
        }
        for (i, (title, _)) in items.iter().enumerate() {
            InsertMenuW(menu, SC_CLOSE, MF_BYCOMMAND | MF_STRING, FIRST + i * APART, &HSTRING::from(title.as_str()))?;
        }
        InsertMenuW(menu, SC_CLOSE, MF_BYCOMMAND | MF_SEPARATOR, 0, PCWSTR::null())
    });
    if let Err(e) = put {
        eprintln!("[menu] the window's menu is without the app's items: {e}");
    }
}

/// As `attach`, for a window whose procedure is another's (the game's, winit's): the items' choosing and the PC's
/// locking are read before it. `to_window` asks it out of full screen. On the window's thread.
pub(crate) fn attach_over(window: HWND, to_window: impl Fn() + 'static) {
    attach(window);
    TO_WINDOW.set(Some(Box::new(to_window)));
    // SAFETY: our own window, on its thread; the procedure before is called for every message, and ours is a function of
    // the program's, there as long as the window.
    unsafe {
        let before = SetWindowLongPtrW(window, GWLP_WNDPROC, over as *const () as isize);
        BEFORE.set(std::mem::transmute::<isize, WNDPROC>(before));
        if let Err(e) = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) {
            eprintln!("[window] the PC's locking is not told: {e}");
        }
    }
}

/// Whether Windows opens the window's own menu itself (in full screen the window has no title bar, and no menu).
fn has_menu(window: HWND) -> bool {
    // SAFETY: only asked.
    unsafe { GetWindowLongW(window, GWL_STYLE) as u32 & WS_SYSMENU.0 != 0 }
}

/// Window, Minimize, the app's items and Close at the top left of a window in full screen, for Alt+Space there as in a window.
fn pop_up(window: HWND) -> windows::core::Result<()> {
    let items: Vec<HSTRING> = ITEMS.with_borrow(|items| items.iter().map(|(title, _)| HSTRING::from(title.as_str())).collect());
    // SAFETY: a menu of our own over our own window, on its thread, let go here; the strings live through each call.
    unsafe {
        let menu = CreatePopupMenu()?;
        let made = (|| {
            AppendMenuW(menu, MF_STRING, WINDOWED, w!("&Window\tAlt+Enter"))?;
            AppendMenuW(menu, MF_STRING, SC_MINIMIZE as usize, w!("Mi&nimize"))?;
            AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
            for (i, title) in items.iter().enumerate() {
                AppendMenuW(menu, MF_STRING, FIRST + i * APART, title)?;
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
            AppendMenuW(menu, MF_STRING, SC_CLOSE as usize, w!("&Close\tAlt+F4"))
        })();
        let mut at = RECT::default();
        let shown = made.and_then(|()| GetWindowRect(window, &mut at));
        let picked = if shown.is_ok() { TrackPopupMenu(menu, TPM_RETURNCMD, at.left, at.top, 0, window, None).0 } else { 0 };
        let _ = DestroyMenu(menu);
        shown?;
        if picked as usize == WINDOWED {
            TO_WINDOW.with_borrow(|to| to.iter().for_each(|to| to()));
        } else if picked != 0 {
            PostMessageW(window, WM_SYSCOMMAND, WPARAM(picked as usize), LPARAM(0))?;
        }
        Ok(())
    }
}

unsafe extern "system" fn over(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_SYSCOMMAND if chosen(w) => return LRESULT(0),
        // (On the character, as Windows opens its own: opened on the key, the character would close it again.)
        WM_SYSCHAR if w.0 == ' ' as usize && !has_menu(window) => {
            if let Err(e) = pop_up(window) {
                eprintln!("[menu] no menu in full screen: {e}");
            }
            return LRESULT(0);
        }
        WM_WTSSESSION_CHANGE => match w.0 as u32 {
            WTS_SESSION_LOCK => LOCKED.store(true, SeqCst),
            WTS_SESSION_UNLOCK => LOCKED.store(false, SeqCst),
            _ => {}
        },
        WM_CLOSE => cancel_alert(),
        WM_NCDESTROY => gone(window),
        _ => {}
    }
    // SAFETY: the message handed on as it came.
    unsafe {
        match BEFORE.get() {
            None => DefWindowProcW(window, message, w, l),
            before => CallWindowProcW(before, window, message, w, l),
        }
    }
}

/// The window `window` goes: no longer the app's.
pub(crate) fn gone(window: HWND) {
    let _ = WINDOW.compare_exchange(window.0 as isize, 0, SeqCst, SeqCst);
}

/// A system menu's command `w`: one of the app's items (then done here), or not.
pub(crate) fn chosen(w: WPARAM) -> bool {
    let Some(at) = (w.0 & 0xFFF0).checked_sub(FIRST) else { return false };
    let action = ITEMS.with_borrow(|items| items.get(at / APART).map(|(_, action)| action.clone()));
    if let Some(action) = &action {
        action();
    }
    action.is_some()
}

/// The app's window, when it is this thread's (an alert over another thread's would hold both).
fn window_here() -> Option<HWND> {
    let window = HWND(WINDOW.load(SeqCst) as *mut c_void);
    // SAFETY: a window only asked.
    unsafe { (IsWindow(window).as_bool() && GetWindowThreadProcessId(window, None) == GetCurrentThreadId()).then_some(window) }
}

/// The app's window closes: an alert open over it is answered Cancel, so nothing waits behind it for an answer.
pub(crate) fn cancel_alert() {
    let alert = ALERT.get();
    if !alert.is_invalid() {
        // SAFETY: a message to the alert's own window: its Cancel button pressed.
        let _ = unsafe { PostMessageW(alert, TDM_CLICK_BUTTON.0 as u32, WPARAM(IDCANCEL.0 as usize), LPARAM(0)) };
    }
}

/// The app quits, as by its window's close button.
pub fn quit() {
    let window = HWND(WINDOW.load(SeqCst) as *mut c_void);
    if !window.is_invalid() {
        // SAFETY: a message to the app's own window.
        let _ = unsafe { PostMessageW(window, WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

/// Windows' present look for what is made while it is held (its buttons and bars, and its alerts, which only that look
/// has): a program gets the old one unless it says otherwise, and this one says it here. Also the program's say that it
/// draws at the screen's own scale.
pub(crate) struct Look(usize);

impl Look {
    pub(crate) fn on() -> Look {
        static CONTEXT: OnceLock<isize> = OnceLock::new();
        let context = *CONTEXT.get_or_init(|| {
            // SAFETY: the program's own say, before its first window (said already: refused, and as well); then a
            // context made from Windows' own shell32.dll, whose manifest names the controls, held to the program's end.
            unsafe {
                let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                let mut folder = [0u16; 260];
                let n = GetSystemDirectoryW(Some(&mut folder)) as usize;
                let folder = HSTRING::from_wide(&folder[..n.min(260)]).unwrap_or_default();
                // ACTCTX_FLAG_ASSEMBLY_DIRECTORY_VALID | ACTCTX_FLAG_RESOURCE_NAME_VALID
                let asked = ACTCTXW {
                    cbSize: size_of::<ACTCTXW>() as u32,
                    dwFlags: 0x4 | 0x8,
                    lpSource: w!("shell32.dll"),
                    lpAssemblyDirectory: PCWSTR(folder.as_ptr()),
                    lpResourceName: PCWSTR(124 as *const u16),
                    ..Default::default()
                };
                CreateActCtxW(&asked).map_or(-1, |c| c.0 as isize)
            }
        });
        let mut held = 0;
        if context != -1 {
            // SAFETY: the context made above.
            let _ = unsafe { ActivateActCtx(windows::Win32::Foundation::HANDLE(context as *mut c_void), &mut held) };
        }
        Look(held)
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: the one activated on this thread by `on`.
            let _ = unsafe { DeactivateActCtx(0, self.0) };
        }
    }
}

/// The order the buttons stand in, left to right: as given, Cancel last, as Windows has it.
pub(crate) fn order(buttons: &[&str]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..buttons.len()).collect();
    order.sort_by_key(|&i| buttons[i] == "Cancel");
    order
}

/// Windows' alert, in front (over the app's window when it has one), with `headline` over `words` and `buttons` (the
/// first taken by Return; one titled Cancel also by Escape and the close button, and a single one so too). Windows has no
/// mark for a button that destroys: a caution sign stands on every alert, as on the Mac. The place of the button pressed.
pub fn ask(headline: &str, words: &str, buttons: &[&str], _destructive: Option<usize>) -> Result<usize, String> {
    type Asks = unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;
    const OURS: i32 = 100;
    let _look = Look::on();
    let owner = window_here();
    let title = HSTRING::from(NAME.get().map_or("", String::as_str));
    let (headline, words) = (HSTRING::from(headline), HSTRING::from(words));
    let labels: Vec<HSTRING> = buttons.iter().map(|b| HSTRING::from(*b)).collect();
    let cancels = |i: usize| buttons[i] == "Cancel" || buttons.len() == 1;
    let id = |i: usize| if cancels(i) { IDCANCEL.0 } else { OURS + i as i32 };
    let row: Vec<TASKDIALOG_BUTTON> = order(buttons).into_iter().map(|i| TASKDIALOG_BUTTON { nButtonID: id(i), pszButtonText: PCWSTR(labels[i].as_ptr()) }).collect();
    let mut flags: TASKDIALOG_FLAGS = TDF_SIZE_TO_CONTENT;
    if (0..buttons.len()).any(cancels) {
        flags |= TDF_ALLOW_DIALOG_CANCELLATION;
    }
    if owner.is_some() {
        flags |= TDF_POSITION_RELATIVE_TO_WINDOW;
    }
    let mut asked = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        hwndParent: owner.unwrap_or_default(),
        dwFlags: flags,
        pszWindowTitle: PCWSTR(title.as_ptr()),
        pszMainInstruction: PCWSTR(headline.as_ptr()),
        pszContent: PCWSTR(words.as_ptr()),
        cButtons: row.len() as u32,
        pButtons: row.as_ptr(),
        nDefaultButton: id(0),
        pfCallback: Some(opened),
        lpCallbackData: flags.contains(TDF_ALLOW_DIALOG_CANCELLATION).into(),
        ..Default::default()
    };
    asked.Anonymous1.pszMainIcon = TD_WARNING_ICON;
    // SAFETY: Windows' own library and the documented function of it, taken while its present look is held (the old
    // look's has none, so it is not asked for at the program's start); everything the alert reads lives through the call.
    unsafe {
        let library = LoadLibraryW(w!("comctl32.dll")).map_err(|e| format!("no alert: {e}"))?;
        let asks = GetProcAddress(library, s!("TaskDialogIndirect")).ok_or("no alert: this Windows has none")?;
        let asks: Asks = std::mem::transmute(asks);
        let mut pressed = 0;
        asks(&asked, &mut pressed, std::ptr::null_mut(), std::ptr::null_mut()).ok().map_err(|e| format!("the alert did not open: {e}"))?;
        (0..buttons.len()).find(|&i| id(i) == pressed).ok_or_else(|| format!("the alert answered {pressed}"))
    }
}

/// The alert comes to the front as it opens (the player may be looking at another program), and is known while it is
/// open, where it can be cancelled (`cancels`).
unsafe extern "system" fn opened(window: HWND, told: TASKDIALOG_NOTIFICATIONS, _: WPARAM, _: LPARAM, cancels: isize) -> HRESULT {
    if told == TDN_CREATED {
        ALERT.set(if cancels != 0 { window } else { HWND::default() });
        // SAFETY: the alert's own window.
        let _ = unsafe { SetForegroundWindow(window) };
    } else if told == TDN_DESTROYED {
        ALERT.set(HWND::default());
    }
    HRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_stands_last() {
        assert_eq!(order(&["Cancel", "Remove Game, Keep Saves", "Remove Everything"]), [1, 2, 0]);
        assert_eq!(order(&["Play", "Choose My Game Again…"]), [0, 1]);
    }

    /// The items by their numbers, chosen with the low bits Windows sets of its own; nothing else is taken for one.
    #[test]
    fn an_item_is_chosen_by_its_number() {
        let said = Rc::new(RefCell::new(Vec::new()));
        for title in ["Bring Saves…", "Uninstall…", "Bring Saves…"] {
            let said = said.clone();
            add_app_item(title, move || said.borrow_mut().push(title)).unwrap();
        }
        assert!(chosen(WPARAM(FIRST)) && chosen(WPARAM(FIRST + APART + 2)));
        assert!(!chosen(WPARAM(FIRST + 2 * APART)) && !chosen(WPARAM(SC_CLOSE as usize)) && !chosen(WPARAM(0)));
        assert_eq!(*said.borrow(), ["Uninstall…", "Bring Saves…"]);
    }
}
