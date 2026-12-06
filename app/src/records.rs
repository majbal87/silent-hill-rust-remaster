// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The converted records: found by their stamp, or made once from the player's disc. The one place the app calls the
//! disc reader (convert/): it identifies the disc in layers, builds the records beside the folder and moves them into
//! place whole, stamped with its version. After that the app starts without the disc.
//!
//! Two ways in: `ready`, for a disc given on the command line (or none: the records must be there), and `prepare`, for
//! the first open's window (first_open.rs), which tells how far along it is and hands a refusal back whole, so the
//! window can say it in the player's words and ask again.

use std::path::Path;

/// What preparing is doing now, and how far along it is (what of it is done, how much there is).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Now {
    /// Identifying the disc (reading every file of the game's to check it).
    Checking,
    /// Converting the disc into the records, step by step.
    Reading(usize, usize),
    /// The grounding the app carries, put in file by file (no tracing).
    Carried(usize, usize),
    /// The rooms' grounding, room by room.
    Rooms(usize, usize),
    /// The still objects' grounding, placement by placement.
    Objects(usize, usize),
}

/// How preparing ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    /// The game is prepared.
    Ready,
    /// The disc reader refused the disc: nothing was written.
    Refused(convert::Refusal),
    /// The records were not made (the reason): the folder is as it was.
    Failed(String),
    /// The records are made but the grounding was not baked (the reason): the game plays without it.
    Unbaked(String),
}

/// The game under `data` prepared: the records converted from `disc` when one is given (the player chose it: the
/// records are not current, or the game prepared does not read) or when they are not current (identified first, a
/// refusal handed back whole), then the grounding baked (put in from what the app carries where it is these records'),
/// each part telling `tell` how far along it is. An error from `tell` stops it there (each part leaves the folder as it
/// was before that part).
pub fn prepare(disc: Option<&Path>, data: &Path, tell: &dyn Fn(Now) -> Result<(), String>) -> Ended {
    if disc.is_some() || !convert::is_current(data) {
        let Some(disc) = disc else {
            return Ended::Failed("no disc chosen".into());
        };
        if let Err(e) = tell(Now::Checking) {
            return Ended::Failed(e);
        }
        let d = match convert::Disc::identify(disc) {
            Ok(d) => d,
            Err(refusal) => return Ended::Refused(refusal),
        };
        eprintln!("[app] converting {} into {} (once)", disc.display(), data.display());
        let started = std::time::Instant::now();
        if let Err(e) = convert::convert_told(&d, data, &|done, of| tell(Now::Reading(done, of))) {
            return Ended::Failed(e);
        }
        eprintln!("[app] converted in {:.1} s", started.elapsed().as_secs_f64());
    }
    let told = |part, done, of| {
        tell(match part {
            crate::grounding::Part::Carried => Now::Carried(done, of),
            crate::grounding::Part::Rooms => Now::Rooms(done, of),
            crate::grounding::Part::Objects => Now::Objects(done, of),
        })
    };
    match crate::grounding::ready_told(data, &told) {
        Ok(()) => Ended::Ready,
        Err(e) => Ended::Unbaked(e),
    }
}

/// Whether the game under `data` is prepared: its records current and the rooms' and still objects' grounding baked
/// with them. A game not prepared, with no disc given, gets the first open's window (first_open.rs).
pub fn prepared(data: &Path) -> bool {
    convert::is_current(data) && crate::grounding::is_baked(data) && crate::grounding::objects_baked(data)
}

/// The records under `data` ready: current by their stamp alone (no disc needed), else converted once from `disc`.
pub fn ready(disc: Option<&Path>, data: &Path) -> Result<(), String> {
    if convert::is_current(data) {
        return Ok(());
    }
    let Some(disc) = disc else {
        return Err(format!(
            "no converted records in {}: point the app at your Silent Hill disc (--disc <the .cue>, or SH_DISC)",
            data.display()
        ));
    };
    eprintln!("[app] converting {} into {} (once)", disc.display(), data.display());
    let started = std::time::Instant::now();
    convert::convert(disc, data)?;
    eprintln!("[app] converted in {:.1} s", started.elapsed().as_secs_f64());
    // The rooms' grounding traced once with them, or put in from what the app carries (the looks; nothing traced while
    // playing).
    if let Err(e) = crate::grounding::ready(data) {
        eprintln!("[app] the rooms' grounding: {e}");
    }
    if convert::is_current(data) { Ok(()) } else { Err(format!("{}: converted, but its stamp does not read back", data.display())) }
}

/// What opens cut hard (force quit, crash, power cut) left in the app folder `app_dir` and its records `data`: the
/// disc reader's folders beside the records (convert `sweep`), the grounding's folders being made in them (grounding.rs
/// `sweep`), the saves chosen being gathered (first_open.rs `sweep`). Only folders named by this app with the number of
/// a process no longer running (`running`): a running copy's are left to it. What was found, said.
pub fn sweep(app_dir: &Path, data: &Path, running: &dyn Fn(u32) -> bool) -> Vec<String> {
    let mut said = convert::sweep(data, running);
    said.extend(crate::grounding::sweep(data, running));
    said.extend(crate::first_open::sweep(app_dir, running));
    said
}

/// Whether the process numbered `pid` runs now: the system asked with a signal of none (nothing sent), a process
/// there, or one of another user's (not ours to signal), is running.
#[cfg(target_os = "macos")]
pub fn running(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else { return true };
    // SAFETY: kill with signal 0 sends nothing; it only asks whether the process is there.
    unsafe { libc::kill(pid, 0) == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH) }
}

/// Elsewhere every process is taken as running: nothing is swept.
#[cfg(not(target_os = "macos"))]
pub fn running(_pid: u32) -> bool {
    true
}
