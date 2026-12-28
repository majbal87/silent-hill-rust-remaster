// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The Mac's side (mod.rs).

use std::path::{Path, PathBuf};

pub const DISK_FULL: i32 = libc::ENOSPC;

pub fn carried() -> Option<PathBuf> {
    // (`Contents/MacOS/` -> `Contents/Resources`.)
    Some(std::env::current_exe().ok()?.parent()?.join("../Resources"))
}

pub fn players() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").ok_or("no home folder (HOME)")?;
    Ok(PathBuf::from(home).join("Library").join("Application Support"))
}

pub fn keep_log(_folder: &Path) {}

pub fn ask(headline: &str, words: &str, buttons: &[&str], destructive: Option<usize>) -> Result<usize, String> {
    crate::menu::ask(headline, words, buttons, destructive)
}

/// The system asked with a signal of none (nothing sent): a process there, or one of another user's (not ours to
/// signal), is running.
pub fn running(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else { return true };
    // SAFETY: kill with signal 0 sends nothing; it only asks whether the process is there.
    unsafe { libc::kill(pid, 0) == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH) }
}

pub fn bring_to_front(pid: u32) -> bool {
    i32::try_from(pid).is_ok_and(|pid| pid > 0 && crate::menu::bring_to_front(pid))
}

pub fn semibold_fonts() -> Vec<PathBuf> {
    ["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/HelveticaNeue.ttc"].map(PathBuf::from).to_vec()
}

pub fn give_way() {
    // SAFETY: sets this thread's own quality of service; no other effect.
    unsafe {
        pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
    }
}

const QOS_CLASS_UTILITY: u32 = 0x11;

unsafe extern "C" {
    fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
}
