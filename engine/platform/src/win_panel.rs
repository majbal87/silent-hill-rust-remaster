// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The app's own small window before the game's, on Windows, the twin of the Mac's panel.rs: a line of a few words over a
//! few more, a bar showing how far along something is, and buttons; and Windows' own file chooser over it. Windows' own
//! controls and letters, on the program's first thread, before the game's window opens. The app gives the words; nothing
//! here knows the game. Run only by the app: no test opens it.
//!
//! Each wait takes the thread's messages, asks the caller's `poll` each `BEAT` (or at once on a message) and ends at a
//! button, at the window's close button, when `poll` says the work is done, or at the panel's deadline (as closed).
//!
//! Fixed numbers, ours: the window's size and its controls' places (in points of 96 an inch, scaled to the screen's own;
//! the Mac's panel's), and `BEAT`. Words longer than their place make the window taller.

use std::cell::Cell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, ERROR_CANCELLED, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_3DFACE, CreateFontIndirectW, DT_CALCRECT, DT_NOPREFIX, DT_WORDBREAK, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC,
    GetMonitorInfoW, GetSysColorBrush, GetStockObject, HDC, HFONT, InvalidateRect, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow, PAINTSTRUCT,
    ReleaseDC, SelectObject, SetBkColor, SetTextColor, WHITE_BRUSH,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{PBM_SETMARQUEE, PBM_SETPOS, PBM_SETRANGE32, PBS_MARQUEE, PBS_SMOOTH};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, SystemParametersInfoForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::{
    FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HRESULT, HSTRING, Interface, PCWSTR, w};

use crate::menu::{Look, app_icon, attach, chosen, gone, name_app, order};

const BEAT: Duration = Duration::from_millis(100);
/// The window's inside, the margin round everything, and the words' left edge (right of the app's icon).
const WIDTH: i32 = 560;
const HEIGHT: i32 = 250;
const MARGIN: i32 = 20;
const TEXT_LEFT: i32 = 104;
/// The strip at the window's foot the buttons stand in, and a button.
const FOOT: i32 = 48;
const BUTTON: [i32; 2] = [100, 26];
/// The headline's height, the bar's, and the room over and under it.
const HEADLINE: i32 = 26;
const BAR: i32 = 16;
/// The buttons' numbers (this and their place).
const PRESSED: usize = 2000;
/// The headline's colour: Windows' alerts' own.
const HEADLINE_COLOUR: COLORREF = COLORREF(0x0099_3300);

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

/// What the window's procedure tells the panel (one a thread: the program's first).
struct Told {
    answer: Cell<Option<Answer>>,
    /// The screen's scale changed: laid out again.
    scale: Cell<bool>,
    /// The button Return presses (0: none).
    returns: Cell<usize>,
    headline: Cell<HWND>,
    /// Where the foot's strip begins, in pixels.
    foot: Cell<i32>,
}

thread_local! {
    static TOLD: Told = const { Told { answer: Cell::new(None), scale: Cell::new(false), returns: Cell::new(0), headline: Cell::new(HWND(std::ptr::null_mut())), foot: Cell::new(0) } };
    /// The chooser open now, for the timer that ends it at the deadline.
    static CHOOSER: std::cell::RefCell<Option<IFileDialog>> = const { std::cell::RefCell::new(None) };
}

/// The window, its controls and what they show now.
pub struct Panel {
    window: HWND,
    icon: HWND,
    headline: HWND,
    words: HWND,
    bar: HWND,
    buttons: Vec<HWND>,
    labels: Vec<String>,
    /// Whether Return presses the first of the buttons shown now.
    returns: bool,
    shown: (String, String, Bar),
    fonts: [HFONT; 2],
    /// When a test's run ends on its own; none for the player's own (it stays until the player answers or closes it).
    deadline: Option<Instant>,
}

fn instance() -> HINSTANCE {
    // SAFETY: the program's own module.
    unsafe { GetModuleHandleW(None) }.map(Into::into).unwrap_or_default()
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Windows' documented answers to a window's messages, on the panel's own window.
    unsafe {
        match message {
            WM_COMMAND if w.0 & 0xFFFF >= PRESSED => {
                TOLD.with(|t| t.answer.set(Some(Answer::Pressed((w.0 & 0xFFFF) - PRESSED))));
                LRESULT(0)
            }
            WM_CLOSE => {
                // (It stays until the panel goes.)
                crate::menu::cancel_alert();
                TOLD.with(|t| t.answer.set(Some(Answer::Closed)));
                LRESULT(0)
            }
            // What Return presses.
            DM_GETDEFID => match TOLD.with(|t| t.returns.get()) {
                0 => LRESULT(0),
                id => LRESULT((id | (DC_HASDEFID as usize) << 16) as isize),
            },
            WM_SYSCOMMAND if chosen(w) => LRESULT(0),
            WM_DPICHANGED => {
                let to = &*(l.0 as *const RECT);
                let _ = SetWindowPos(window, None, to.left, to.top, to.right - to.left, to.bottom - to.top, SWP_NOZORDER | SWP_NOACTIVATE);
                TOLD.with(|t| t.scale.set(true));
                LRESULT(0)
            }
            WM_CTLCOLORSTATIC => {
                let dc = HDC(w.0 as *mut c_void);
                SetBkColor(dc, COLORREF(0x00FF_FFFF));
                SetTextColor(dc, if TOLD.with(|t| t.headline.get()).0 as isize == l.0 { HEADLINE_COLOUR } else { COLORREF(0) });
                LRESULT(GetStockObject(WHITE_BRUSH).0 as isize)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut p);
                let mut inside = RECT::default();
                let _ = GetClientRect(window, &mut inside);
                let foot = TOLD.with(|t| t.foot.get());
                FillRect(dc, &RECT { bottom: foot, ..inside }, windows::Win32::Graphics::Gdi::HBRUSH(GetStockObject(WHITE_BRUSH).0));
                FillRect(dc, &RECT { top: foot, ..inside }, GetSysColorBrush(COLOR_3DFACE));
                let _ = EndPaint(window, &p);
                LRESULT(0)
            }
            WM_DESTROY => {
                gone(window);
                LRESULT(0)
            }
            _ => DefWindowProcW(window, message, w, l),
        }
    }
}

impl Panel {
    /// The window, titled `title`, in the middle of the screen and in front, empty; with a `deadline` (a test's run) every
    /// wait on it ends by then from now. On the program's first thread, no other window of the app open.
    pub fn new(title: &str, deadline: Option<Duration>) -> Result<Panel, String> {
        let _look = Look::on();
        name_app(title);
        TOLD.with(|t| {
            t.answer.set(None);
            t.scale.set(false);
        });
        let failed = |e: windows::core::Error| format!("the app's window did not open: {e}");
        const CLASS: PCWSTR = w!("SilentHillRustRemasterPanel");
        // SAFETY: Windows' documented makers of a window and its controls, on this thread; every string lives through
        // its call; the controls go with their window.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let class = WNDCLASSW { lpfnWndProc: Some(procedure), hInstance: instance(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: CLASS, ..Default::default() };
            // (Registered already by an earlier panel: refused, and as well.)
            RegisterClassW(&class);
            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
            let window = CreateWindowExW(WS_EX_CONTROLPARENT, CLASS, &HSTRING::from(title), style, CW_USEDEFAULT, CW_USEDEFAULT, 100, 100, None, None, instance(), None).map_err(failed)?;
            let child = |class: PCWSTR, style: u32| CreateWindowExW(WINDOW_EX_STYLE(0), class, None, WS_CHILD | WINDOW_STYLE(style), 0, 0, 0, 0, window, None, instance(), None).map_err(failed);
            // SS_ICON | SS_REALSIZEIMAGE's like: its picture in the middle; SS_NOPREFIX: an & is an &.
            let icon = child(w!("STATIC"), WS_VISIBLE.0 | 0x3 | 0x200)?;
            let headline = child(w!("STATIC"), WS_VISIBLE.0 | 0x80)?;
            let words = child(w!("STATIC"), WS_VISIBLE.0 | 0x80)?;
            let bar = child(w!("msctls_progress32"), PBS_SMOOTH)?;
            SendMessageW(bar, PBM_SETRANGE32, WPARAM(0), LPARAM(1000));
            TOLD.with(|t| t.headline.set(headline));
            attach(window);
            let mut panel = Panel {
                window,
                icon,
                headline,
                words,
                bar,
                buttons: Vec::new(),
                labels: Vec::new(),
                returns: true,
                shown: (String::new(), String::new(), Bar::None),
                fonts: [HFONT::default(); 2],
                deadline: deadline.map(|d| Instant::now() + d),
            };
            panel.dress();
            panel.lay();
            // In the middle of its screen.
            let (mut at, mut screen) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
            let _ = GetWindowRect(window, &mut at);
            if GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY), &mut screen).as_bool() {
                let r = screen.rcWork;
                let (x, y) = ((r.left + r.right - at.right + at.left) / 2, (r.top + r.bottom - at.bottom + at.top) * 2 / 5);
                let _ = SetWindowPos(window, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            }
            let _ = ShowWindow(window, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(window);
            Ok(panel)
        }
    }

    fn scaled(&self, points: i32) -> i32 {
        // SAFETY: the panel's own window, asked its screen's scale.
        points * unsafe { GetDpiForWindow(self.window) }.max(96) as i32 / 96
    }

    /// The letters and the icon at the screen's scale.
    fn dress(&mut self) {
        // SAFETY: Windows' own message letters asked for, made at this scale; the earlier ones let go once no control
        // has them.
        unsafe {
            let mut told = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
            let dpi = GetDpiForWindow(self.window).max(96);
            let _ = SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, told.cbSize, Some((&raw mut told).cast()), 0, dpi);
            let plain = told.lfMessageFont;
            // (Windows' alerts have their headline at 12 points over words of 9.)
            let large = windows::Win32::Graphics::Gdi::LOGFONTW { lfHeight: plain.lfHeight * 4 / 3, ..plain };
            let before = std::mem::replace(&mut self.fonts, [CreateFontIndirectW(&plain), CreateFontIndirectW(&large)]);
            for (control, font) in [(self.words, self.fonts[0]), (self.headline, self.fonts[1])].into_iter().chain(self.buttons.iter().map(|b| (*b, self.fonts[0]))) {
                SendMessageW(control, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
            }
            for font in before {
                let _ = DeleteObject(font);
            }
            // STM_SETICON
            SendMessageW(self.icon, 0x170, WPARAM(app_icon(self.scaled(64)).0 as usize), LPARAM(0));
        }
    }

    /// Every control in its place, the window as tall as its words need.
    fn lay(&mut self) {
        let s = |points| self.scaled(points);
        let width = s(WIDTH - TEXT_LEFT - MARGIN);
        let (left, top) = (s(TEXT_LEFT), s(MARGIN));
        let headline = self.tall(&self.shown.0, self.fonts[1], width).max(s(HEADLINE));
        let words = self.tall(&self.shown.1, self.fonts[0], width);
        let words_top = top + headline + s(8);
        let bar = if self.shown.2 == Bar::None { 0 } else { s(BAR) + s(16) };
        let foot = (words_top + words + bar + s(MARGIN)).max(s(HEIGHT - FOOT));
        // SAFETY: the panel's own window and controls, moved on their thread.
        unsafe {
            let place = |control, x, y, w, h| {
                let _ = MoveWindow(control, x, y, w, h, true);
            };
            place(self.icon, s(MARGIN), top, s(64), s(64));
            place(self.headline, left, top, width, headline);
            place(self.words, left, words_top, width, words);
            place(self.bar, left, foot - s(MARGIN) - s(BAR), width, s(BAR));
            // The buttons in Windows' order, ending at the right margin.
            let mut right = s(WIDTH - MARGIN);
            let labels: Vec<&str> = self.labels.iter().map(String::as_str).collect();
            for i in order(&labels).into_iter().rev() {
                let w = (self.wide(&self.labels[i]) + s(28)).max(s(BUTTON[0]));
                right -= w;
                place(self.buttons[i], right, foot + (s(FOOT) - s(BUTTON[1])) / 2, w, s(BUTTON[1]));
                right -= s(8);
            }
            TOLD.with(|t| t.foot.set(foot));
            let (mut had, mut whole) = (RECT::default(), RECT { left: 0, top: 0, right: s(WIDTH), bottom: foot + s(FOOT) });
            let _ = GetClientRect(self.window, &mut had);
            if (had.right, had.bottom) != (whole.right, whole.bottom) {
                let style = WINDOW_STYLE(GetWindowLongW(self.window, GWL_STYLE) as u32);
                let _ = AdjustWindowRectExForDpi(&mut whole, style, false, WS_EX_CONTROLPARENT, GetDpiForWindow(self.window));
                let _ = SetWindowPos(self.window, None, 0, 0, whole.right - whole.left, whole.bottom - whole.top, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            let _ = InvalidateRect(self.window, None, true);
        }
    }

    /// The room `text` takes in `font`, broken into lines `width` wide.
    fn room(&self, text: &str, font: HFONT, width: i32) -> RECT {
        let mut r = RECT { left: 0, top: 0, right: width, bottom: 0 };
        let mut text: Vec<u16> = text.encode_utf16().collect();
        if text.is_empty() {
            return RECT { right: 0, ..r };
        }
        // SAFETY: measured on the panel's own drawing, given back as it was.
        unsafe {
            let dc = GetDC(self.window);
            let before = SelectObject(dc, font);
            DrawTextW(dc, &mut text, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(dc, before);
            ReleaseDC(self.window, dc);
        }
        r
    }

    fn tall(&self, text: &str, font: HFONT, width: i32) -> i32 {
        self.room(text, font, width).bottom
    }

    fn wide(&self, label: &str) -> i32 {
        self.room(label, self.fonts[0], 10_000).right
    }

    /// The window shows `headline` over `words`, the bar as `bar` says, and `buttons` along its foot (the first is the one
    /// Return presses). Only what changed is set again.
    pub fn show(&mut self, headline: &str, words: &str, bar: Bar, buttons: &[&str]) {
        self.shown(headline, words, bar, buttons, true);
    }

    /// As `show`, while work runs: no button is pressed by Return (its buttons stop the work, so a stray Return never
    /// does).
    pub fn show_working(&mut self, headline: &str, words: &str, bar: Bar, buttons: &[&str]) {
        self.shown(headline, words, bar, buttons, false);
    }

    fn shown(&mut self, headline: &str, words: &str, bar: Bar, buttons: &[&str], returns: bool) {
        let _look = Look::on();
        let same = self.returns == returns && self.labels.iter().map(String::as_str).eq(buttons.iter().copied());
        let now = (headline.to_string(), words.to_string(), bar);
        if same && self.shown == now {
            return;
        }
        // SAFETY: the panel's own controls, changed on their thread with Windows' documented messages.
        unsafe {
            if self.shown.0 != now.0 {
                let _ = SetWindowTextW(self.headline, &HSTRING::from(headline));
            }
            if self.shown.1 != now.1 {
                let _ = SetWindowTextW(self.words, &HSTRING::from(words));
            }
            if self.shown.2 != bar {
                let waiting = bar == Bar::Waiting;
                if waiting != (self.shown.2 == Bar::Waiting) {
                    let style = GetWindowLongW(self.bar, GWL_STYLE) as u32;
                    SetWindowLongW(self.bar, GWL_STYLE, if waiting { style | PBS_MARQUEE } else { style & !PBS_MARQUEE } as i32);
                    SendMessageW(self.bar, PBM_SETMARQUEE, WPARAM(usize::from(waiting)), LPARAM(30));
                }
                if let Bar::Share(share) = bar {
                    SendMessageW(self.bar, PBM_SETPOS, WPARAM((share.clamp(0.0, 1.0) * 1000.0).round() as usize), LPARAM(0));
                }
                let _ = ShowWindow(self.bar, if bar == Bar::None { SW_HIDE } else { SW_SHOW });
            }
            if !same {
                // (Before the buttons go: the keyboard never stays with one that is gone.)
                let _ = SetFocus(self.window);
                for b in self.buttons.drain(..) {
                    let _ = DestroyWindow(b);
                }
                for (place, label) in buttons.iter().enumerate() {
                    let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(if place == 0 && returns { BS_DEFPUSHBUTTON } else { BS_PUSHBUTTON } as u32);
                    let made = CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        w!("BUTTON"),
                        &HSTRING::from(label.replace('&', "&&")),
                        style,
                        0,
                        0,
                        0,
                        0,
                        self.window,
                        HMENU((PRESSED + place) as *mut c_void),
                        instance(),
                        None,
                    );
                    match made {
                        Ok(b) => {
                            SendMessageW(b, WM_SETFONT, WPARAM(self.fonts[0].0 as usize), LPARAM(1));
                            self.buttons.push(b);
                        }
                        Err(e) => eprintln!("[panel] no {label} button: {e}"),
                    }
                }
                self.labels = buttons.iter().map(|s| s.to_string()).collect();
                self.returns = returns;
                TOLD.with(|t| t.returns.set(if returns && !buttons.is_empty() { PRESSED } else { 0 }));
                if returns && let Some(first) = self.buttons.first() {
                    let _ = SetFocus(*first);
                }
            }
        }
        // (A bar further along moves nothing else.)
        let moved = !same || self.shown.0 != now.0 || self.shown.1 != now.1 || (self.shown.2 == Bar::None) != (bar == Bar::None);
        self.shown = now;
        if moved {
            self.lay();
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
        TOLD.with(|t| t.answer.set(None));
        loop {
            // SAFETY: this thread's own messages, taken and handed to its windows.
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if !IsDialogMessageW(self.window, &m).as_bool() {
                        let _ = TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                }
            }
            if let Some(answer) = TOLD.with(|t| t.answer.take()) {
                return answer;
            }
            if TOLD.with(|t| t.scale.take()) {
                self.dress();
                self.lay();
            }
            if !poll(self) {
                return Answer::Done;
            }
            if self.past_deadline() {
                return Answer::Closed;
            }
            // SAFETY: waits for this thread's next message, a beat at the most.
            unsafe { MsgWaitForMultipleObjects(None, false, BEAT.as_millis() as u32, QS_ALLINPUT) };
        }
    }

    /// Windows' own file chooser, `message` its title and `prompt` on its button: files, or folders with `folders`
    /// (Windows' chooser takes one kind at a time), one or several (`many`). What was chosen; none when it was cancelled
    /// (or the deadline came).
    pub fn choose(&mut self, message: &str, prompt: &str, folders: bool, many: bool) -> Option<Vec<PathBuf>> {
        let _look = Look::on();
        match self.chosen(message, prompt, folders, many) {
            Ok(chosen) => Some(chosen),
            Err(e) => {
                if e.code() != ERROR_CANCELLED.to_hresult() {
                    eprintln!("[panel] the file chooser: {e}");
                }
                None
            }
        }
    }

    fn chosen(&self, message: &str, prompt: &str, folders: bool, many: bool) -> windows::core::Result<Vec<PathBuf>> {
        /// A test's run: the chooser ends at the deadline. The player's own has none and waits for the player.
        unsafe extern "system" fn end(_: HWND, _: u32, _: usize, _: u32) {
            CHOOSER.with_borrow(|c| {
                if let Some(c) = c {
                    // SAFETY: the chooser shown on this thread now.
                    let _ = unsafe { c.Close(ERROR_CANCELLED.to_hresult() as HRESULT) };
                }
            });
        }
        // SAFETY: Windows' own chooser and its documented setters, on this thread; the timer goes before this returns,
        // and each name Windows hands over is given back to it.
        unsafe {
            let chooser: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let mut o = chooser.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST;
            if folders {
                o |= FOS_PICKFOLDERS;
            }
            if many {
                o |= FOS_ALLOWMULTISELECT;
            }
            chooser.SetOptions(o)?;
            chooser.SetTitle(&HSTRING::from(message))?;
            chooser.SetOkButtonLabel(&HSTRING::from(prompt))?;
            let timer = self.deadline.map(|d| SetTimer(None, 0, d.saturating_duration_since(Instant::now()).as_millis().max(1) as u32, Some(end)));
            CHOOSER.set(Some(chooser.cast()?));
            let shown = chooser.Show(self.window);
            CHOOSER.set(None);
            if let Some(timer) = timer {
                let _ = KillTimer(None, timer);
            }
            shown?;
            let list = chooser.GetResults()?;
            let mut chosen = Vec::new();
            for i in 0..list.GetCount()? {
                let name = list.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                chosen.push(PathBuf::from(<std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(name.as_wide())));
                CoTaskMemFree(Some(name.0 as *const c_void));
            }
            Ok(chosen)
        }
    }
}

impl Drop for Panel {
    /// The window taken off the screen and let go, its letters after it.
    fn drop(&mut self) {
        // SAFETY: the panel's own, on its thread.
        unsafe {
            let _ = DestroyWindow(self.window);
            for font in self.fonts {
                let _ = DeleteObject(font);
            }
        }
    }
}

