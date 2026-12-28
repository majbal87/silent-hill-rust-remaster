// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Whether the game's window can be seen, as far as Windows lets a program know: it tells no program that its window is
//! covered, so the windows over it are looked at. Minimised is the window's own size (win.rs).

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgnIndirect, DeleteObject, NULLREGION, RGN_DIFF};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_HWNDPREV, GWL_EXSTYLE, GetForegroundWindow, GetWindow, GetWindowLongW, IsIconic, IsWindowVisible, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TRANSPARENT,
};

/// Why nothing of the window `window` is seen now; none: it is seen, or Windows does not tell.
pub(crate) fn unseen(window: HWND) -> Option<&'static str> {
    if crate::menu::locked() {
        return Some("the PC is locked");
    }
    if cloaked(window) {
        return Some("on another desktop");
    }
    // SAFETY: only asked.
    if unsafe { GetForegroundWindow() } != window && covered(window) {
        return Some("covered by other windows");
    }
    None
}

/// Windows shows nothing of it though it is open (another virtual desktop).
fn cloaked(window: HWND) -> bool {
    let mut told = 0u32;
    // SAFETY: a number of its own size asked for.
    unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut told).cast::<c_void>(), 4) }.is_ok() && told != 0
}

/// Its frame as it is seen (without the invisible edge Windows gives a window to be dragged by).
fn frame(window: HWND) -> Option<RECT> {
    let mut told = RECT::default();
    // SAFETY: a rectangle of its own size asked for.
    unsafe { DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut told).cast::<c_void>(), size_of::<RECT>() as u32) }.ok()?;
    (told.right > told.left && told.bottom > told.top).then_some(told)
}

/// The windows above it, together, leave nothing of it to be seen. One that may let what is under it through (a layer,
/// an overlay) covers nothing here: the game then plays on.
fn covered(window: HWND) -> bool {
    let through = (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP).0;
    let Some(own) = frame(window) else { return false };
    // SAFETY: windows only asked, areas of our own made and let go here.
    unsafe {
        let left = CreateRectRgnIndirect(&own);
        let (mut above, mut hidden, mut seen) = (window, false, 0);
        while !hidden && seen < 1000 {
            let Ok(next) = GetWindow(above, GW_HWNDPREV) else { break };
            (above, seen) = (next, seen + 1);
            let shown = IsWindowVisible(above).as_bool() && !IsIconic(above).as_bool() && GetWindowLongW(above, GWL_EXSTYLE) as u32 & through == 0;
            if shown
                && !cloaked(above)
                && let Some(over) = frame(above)
            {
                let over = CreateRectRgnIndirect(&over);
                hidden = CombineRgn(left, left, over, RGN_DIFF) == NULLREGION;
                let _ = DeleteObject(over);
            }
        }
        let _ = DeleteObject(left);
        hidden
    }
}
