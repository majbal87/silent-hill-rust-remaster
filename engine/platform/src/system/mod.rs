// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! What the app asks of the computer it runs on besides its window: one face, with a side for each system (`mac.rs`,
//! `windows.rs`). A system with no side, or a side with a part missing, does not build: nothing falls through to a
//! stand-in.

use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod side;
#[cfg(windows)]
#[path = "windows.rs"]
mod side;
#[cfg(not(any(target_os = "macos", windows)))]
compile_error!("engine/platform/src/system has no side for this system: write one beside mac.rs and windows.rs");

/// Where the carried file or folder `name` is: what the app comes with, never written to. The Mac's app: its bundle's
/// `Contents/Resources`; Windows': the program's own folder. Not looked at: there may be nothing there.
pub fn carried(name: &str) -> Option<PathBuf> {
    Some(side::carried()?.join(name))
}

/// The player's folder of the app named `app` (its saves, settings and prepared game): the Mac's
/// `~/Library/Application Support/<app>`, Windows' `%LOCALAPPDATA%\\<app>`.
pub fn player_folder(app: &str) -> Result<PathBuf, String> {
    Ok(side::players()?.join(app))
}

/// From now on the app's words go to `log.txt` in `folder` (the run before's kept as `log-before.txt`), where the system
/// keeps none for a windowed app and nobody reads them otherwise (Windows, started by a double-click). On the Mac, and
/// for a run whose words are read already (a check's), nothing.
pub fn keep_log(folder: &Path) {
    side::keep_log(folder);
}

/// An alert in front, with `headline` over `words` and `buttons` (the first is Return's; one titled Cancel also Escape's),
/// the one at `destructive` marked so. The place of the button pressed; an error: it could not be shown, nothing was asked.
pub fn ask(headline: &str, words: &str, buttons: &[&str], destructive: Option<usize>) -> Result<usize, String> {
    side::ask(headline, words, buttons, destructive)
}

/// The folder of Windows' own programs, for one started by its whole path: by its name alone, one of that name beside the
/// app would be taken first.
#[cfg(windows)]
pub fn windows_folder() -> std::io::Result<PathBuf> {
    side::windows_folder()
}

/// Whether the process numbered `pid` runs now (true where it cannot be told).
pub fn running(pid: u32) -> bool {
    side::running(pid)
}

/// Whether the app running as process `pid` has its window open (Windows; none yet, or none any more: starting, or
/// ending).
#[cfg(windows)]
pub fn has_window(pid: u32) -> bool {
    side::has_window(pid)
}

/// The app running as process `pid` brought to the front with its windows. False: no such app, or it was not.
pub fn bring_to_front(pid: u32) -> bool {
    side::bring_to_front(pid)
}

/// The system's number for a full disk (`std::io::Error::raw_os_error`).
pub const DISK_FULL: i32 = side::DISK_FULL;

/// The system's own font, semibold: the files to try, the best first.
pub fn semibold_fonts() -> Vec<PathBuf> {
    side::semibold_fonts()
}

/// This thread's work gives way to the game's from now on.
pub fn give_way() {
    side::give_way();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_runs_and_one_that_ended_does_not() {
        assert!(running(std::process::id()));
        let mut child = std::process::Command::new(if cfg!(windows) { "whoami" } else { "true" }).stdout(std::process::Stdio::null()).spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        drop(child);
        assert!(!running(pid));
    }

    #[test]
    fn the_folders_are_told() {
        assert!(player_folder("An App").unwrap().ends_with("An App"));
        assert!(carried("inside").unwrap().ends_with("inside"));
        assert!(semibold_fonts().iter().any(|f| f.is_file()));
        #[cfg(windows)]
        assert!(["cmd.exe", "PING.EXE"].iter().all(|p| windows_folder().unwrap().join(p).is_file()));
    }
}
