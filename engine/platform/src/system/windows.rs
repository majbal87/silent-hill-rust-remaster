// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Windows' side (mod.rs).

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{BOOL, CloseHandle, ERROR_INVALID_PARAMETER, HANDLE, HWND, LPARAM, STILL_ACTIVE, TRUE};
use windows::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetLastActivePopup, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindow,
};

/// ERROR_DISK_FULL.
pub const DISK_FULL: i32 = 112;

pub fn carried() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.to_path_buf())
}

pub fn players() -> Result<PathBuf, String> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).ok_or_else(|| "no folder for the player's own files (LOCALAPPDATA)".into())
}

/// The folder of Windows' own programs (`C:\Windows\System32`), as Windows tells it.
pub fn windows_folder() -> std::io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut told = [0u16; 260];
    // SAFETY: Windows writes at most the length given; it answers the length written (a longer one it would need).
    let len = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut told)) } as usize;
    match told.get(..len) {
        Some(path) if len > 0 => Ok(std::ffi::OsString::from_wide(path).into()),
        _ => Err(std::io::Error::last_os_error()),
    }
}

pub fn keep_log(folder: &Path) {
    // SAFETY: the program's own handle, only asked for.
    let read = unsafe { GetStdHandle(STD_ERROR_HANDLE) }.is_ok_and(|h| !h.is_invalid() && !h.0.is_null());
    if read {
        return;
    }
    let path = folder.join("log.txt");
    let _ = std::fs::rename(&path, folder.join("log-before.txt"));
    let _ = log_into(&path);
}

/// The program's words (its errors' too) into the file `path`: a windowed program has no console.
fn log_into(path: &Path) -> std::io::Result<()> {
    use std::os::windows::io::IntoRawHandle;
    let file = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    let other = file.try_clone()?;
    // SAFETY: two handles of our own file, kept open to the program's end.
    unsafe {
        SetStdHandle(STD_ERROR_HANDLE, HANDLE(file.into_raw_handle()))?;
        SetStdHandle(STD_OUTPUT_HANDLE, HANDLE(other.into_raw_handle()))?;
    }
    Ok(())
}

pub fn ask(headline: &str, words: &str, buttons: &[&str], destructive: Option<usize>) -> Result<usize, String> {
    crate::menu::ask(headline, words, buttons, destructive)
}

pub fn running(pid: u32) -> bool {
    // SAFETY: a process only opened to be asked, and let go.
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(process) => {
                // (One that ended can still be there while another program holds it.)
                let mut code = 0;
                let told = GetExitCodeProcess(process, &mut code);
                let _ = CloseHandle(process);
                told.is_err() || code == STILL_ACTIVE.0 as u32
            }
            Err(e) => e.code() != ERROR_INVALID_PARAMETER.to_hresult(),
        }
    }
}

/// The window of the app running as process `pid`, when it has one on the screen or minimised.
fn window_of(pid: u32) -> Option<HWND> {
    struct Look {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn each(window: HWND, look: LPARAM) -> BOOL {
        // SAFETY: `look` is the caller's, alive for the whole walk; the window only asked.
        unsafe {
            let look = &mut *(look.0 as *mut Look);
            let mut of = 0;
            GetWindowThreadProcessId(window, Some(&mut of));
            // (winit keeps a small one of its own open too, which has no title.)
            if of == look.pid && IsWindowVisible(window).as_bool() && GetWindow(window, GW_OWNER).is_err() && GetWindowTextLengthW(window) > 0 {
                look.found = Some(window);
                return BOOL(0);
            }
            TRUE
        }
    }
    let mut look = Look { pid, found: None };
    // SAFETY: a walk over the open windows, only asked.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(std::ptr::from_mut(&mut look) as isize));
    }
    look.found
}

pub fn has_window(pid: u32) -> bool {
    window_of(pid).is_some()
}

pub fn bring_to_front(pid: u32) -> bool {
    // SAFETY: the window found only shown and brought forward.
    unsafe {
        window_of(pid).is_some_and(|w| {
            if IsIconic(w).as_bool() {
                let _ = ShowWindow(w, SW_RESTORE);
            }
            // (A question open over it is what answers now.)
            SetForegroundWindow(GetLastActivePopup(w)).as_bool()
        })
    }
}

/// Segoe UI Semibold (every Windows 10 and 11), else the plain one.
pub fn semibold_fonts() -> Vec<PathBuf> {
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("C:/Windows"), PathBuf::from);
    ["seguisb.ttf", "segoeui.ttf"].map(|f| windows.join("Fonts").join(f)).to_vec()
}

pub fn give_way() {
    // SAFETY: this thread's own priority.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}
