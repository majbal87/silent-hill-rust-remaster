// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The keys by which Windows takes the player out of a full-screen game, held off while the game is in full screen with
//! the keyboard, as Microsoft describes for games ("Disabling Shortcut Keys in Games"):
//! - The question that Shift pressed five times brings (Sticky Keys; the game's keyboard has SELECT on right Shift), and
//!   the like of Toggle Keys and Filter Keys: only their shortcuts, and only of those the player does not use. The change
//!   is for the whole PC until it is put back (Windows itself forgets it when the player signs out), so what it was is
//!   kept in a file of the player's folder first: a run cut short is put right at the next start (`put_back_left`).
//! - The Windows key: a hook, gone with the program however it ends.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering::SeqCst};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LWIN, VK_RWIN};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HHOOK, KBDLLHOOKSTRUCT, SPI_GETFILTERKEYS, SPI_GETSTICKYKEYS, SPI_GETTOGGLEKEYS, SPI_SETFILTERKEYS, SPI_SETSTICKYKEYS, SPI_SETTOGGLEKEYS,
    SYSTEM_PARAMETERS_INFO_ACTION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetWindowsHookExW, SystemParametersInfoW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_SYSKEYDOWN,
};

/// Sticky Keys, Toggle Keys, Filter Keys: asked, told, and the size of what Windows keeps of each (its size, its flags,
/// and Filter Keys' four times).
const EACH: [(SYSTEM_PARAMETERS_INFO_ACTION, SYSTEM_PARAMETERS_INFO_ACTION, usize); 3] =
    [(SPI_GETSTICKYKEYS, SPI_SETSTICKYKEYS, 2), (SPI_GETTOGGLEKEYS, SPI_SETTOGGLEKEYS, 2), (SPI_GETFILTERKEYS, SPI_SETFILTERKEYS, 6)];
/// The same flags in all three: in use; its shortcut works; its shortcut asks.
const IN_USE: u32 = 1;
const SHORTCUT: u32 = 4 | 8;

/// The file of the player's folder that says which shortcuts were on, there only while they are held off.
const KEPT: &str = "keys-before.txt";
static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);

fn asked(which: usize) -> Option<[u32; 6]> {
    let (get, _, size) = EACH[which];
    let mut told = [0u32; 6];
    told[0] = (size * 4) as u32;
    // SAFETY: Windows writes at most the size named in the first number.
    unsafe { SystemParametersInfoW(get, told[0], Some(told.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.ok()?;
    Some(told)
}

/// Told to Windows for this sign-in alone, never kept as the player's setting.
fn tell(which: usize, mut to: [u32; 6]) {
    // SAFETY: Windows reads the size named in the first number.
    if let Err(e) = unsafe { SystemParametersInfoW(EACH[which].1, to[0], Some(to.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) } {
        eprintln!("[keys] a shortcut of Windows' not changed: {e}");
    }
}

/// The shortcuts `was` names (one number each) on again.
fn put_back(was: [u32; 3]) {
    for (which, was) in was.into_iter().enumerate() {
        if let Some(mut now) = asked(which)
            && now[1] | (was & SHORTCUT) != now[1]
        {
            now[1] |= was & SHORTCUT;
            tell(which, now);
        }
    }
}

/// The player's folder, where what the shortcuts were is kept; those a run cut short left off are put back now.
pub fn put_back_left(folder: &Path) {
    let path = folder.join(KEPT);
    *FOLDER.lock().unwrap_or_else(|e| e.into_inner()) = Some(folder.to_path_buf());
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    put_back(read(&text));
    eprintln!("[keys] the shortcuts of Windows' that a run cut short left off are back");
    let _ = std::fs::remove_file(&path);
}

fn read(text: &str) -> [u32; 3] {
    let mut was = [0; 3];
    for (w, line) in was.iter_mut().zip(text.lines()) {
        *w = line.trim().parse().unwrap_or(0);
    }
    was
}

/// The Windows key: 0 as always, 1 held off, 2 held off and pressed.
static WINDOWS_KEY: AtomicU8 = AtomicU8::new(0);

unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: what Windows hands a keyboard hook, read while it runs; everything else handed on.
    unsafe {
        if code == 0 {
            let vk = (*(l.0 as *const KBDLLHOOKSTRUCT)).vkCode;
            if vk == u32::from(VK_LWIN.0) || vk == u32::from(VK_RWIN.0) {
                let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                // (Its letting go is held off only when its press was: one pressed before ends as Windows began it.)
                if down || WINDOWS_KEY.load(SeqCst) == 2 {
                    WINDOWS_KEY.store(if down { 2 } else { 1 }, SeqCst);
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// The keys held off, or as always; put back when it is dropped. On the window's thread.
#[derive(Default)]
pub(crate) struct Keys {
    was: Option<[u32; 3]>,
    hook: Option<HHOOK>,
}

impl Keys {
    pub(crate) fn hold_off(&mut self, on: bool) {
        if on == self.was.is_some() {
            return;
        }
        let kept = FOLDER.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|f| f.join(KEPT));
        if let Some(was) = self.was.take() {
            put_back(was);
            if let Some(path) = &kept {
                let _ = std::fs::remove_file(path);
            }
            if let Some(hook) = self.hook.take() {
                // SAFETY: our own hook, set below.
                let _ = unsafe { UnhookWindowsHookEx(hook) };
            }
            WINDOWS_KEY.store(0, SeqCst);
            return;
        }
        let now = [0, 1, 2].map(asked);
        // (One the player uses keeps its shortcut: it is how they turn it off.)
        let was = now.map(|n| n.map_or(0, |n| if n[1] & IN_USE == 0 { n[1] & SHORTCUT } else { 0 }));
        let safe = kept.is_some_and(|path| std::fs::write(path, was.map(|w| format!("{w}\n")).concat()).is_ok());
        if safe {
            for (which, now) in now.into_iter().enumerate() {
                if let Some(mut to) = now
                    && was[which] != 0
                {
                    to[1] &= !SHORTCUT;
                    tell(which, to);
                }
            }
        } else {
            eprintln!("[keys] what Windows' shortcuts were could not be kept: they stay on");
        }
        self.was = Some(if safe { was } else { [0; 3] });
        // SAFETY: a hook of our own function, let go when the keys are, or by Windows as the program ends.
        self.hook = unsafe { GetModuleHandleW(None).and_then(|m| SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), m, 0)) }
            .inspect_err(|e| eprintln!("[keys] the Windows key is not held off: {e}"))
            .ok();
        if self.hook.is_some() {
            WINDOWS_KEY.store(1, SeqCst);
        }
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        self.hold_off(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_kept_is_read_back() {
        assert_eq!(read("12\n0\n8\n"), [12, 0, 8]);
        assert_eq!(read("12\nx"), [12, 0, 0], "a file cut short changes nothing it does not name");
    }
}
