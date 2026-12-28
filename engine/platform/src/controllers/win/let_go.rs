// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The DualSense given back when the game dies. A DualSense keeps what it was last told: after the game was ended from
//! outside, the motors went on for some 4 seconds and R2 stayed stiff (measured on the owner's, Dec 26, 2026), the light
//! with it. A close, a Rust panic and another program in front are let go by the game itself (`Rumble::end`, `front`);
//! a crash in Windows or the card's driver, or the game ended by Task Manager, leave it no moment to.
//!
//! So a second, windowless process of the game's own program waits at the end of a pipe from the game. The game tells it
//! which controller it holds, and when it let it go. The pipe ends with the game, however that ends: a controller still
//! held is then given back by the same guarded report as at the game's own end. It is started with the first
//! DualSense that is rumbled, does nothing until then, and ends with the game.

use std::io::{BufRead, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use super::super::dualsense::windows_side::Place;
use super::super::dualsense::{Extras, Reports};
use super::super::feel::{DIM_BLUE, TRIGGER_OFF};

/// The word the second process is started with.
const WORD: &str = "--give-the-controller-back";
/// Windows' CREATE_NO_WINDOW.
const NO_WINDOW: u32 = 0x0800_0000;

/// This program calls `served` at its start (another, a check, is never started a second time).
static SERVES: AtomicBool = AtomicBool::new(false);

/// The program's first act: true when it was started as the second process, and has done its work.
pub fn served() -> bool {
    if std::env::args_os().nth(1).is_some_and(|a| a == WORD) {
        if let Some(place) = held_at_the_end(std::io::stdin().lock()) {
            give_back(&place);
        }
        return true;
    }
    SERVES.store(true, Ordering::Release);
    false
}

/// What the game still held when its words ended.
fn held_at_the_end(words: impl BufRead) -> Option<Place> {
    let mut held = None;
    for line in words.lines().map_while(Result::ok) {
        let mut w = line.splitn(3, ' ');
        held = match (w.next(), w.next(), w.next()) {
            (Some("hold"), Some(link), Some(path)) => std::ffi::CString::new(path).ok().map(|path| Place { path, bluetooth: link == "bluetooth", container: None }),
            _ => None,
        };
    }
    held
}

fn give_back(place: &Place) {
    if let Ok(mut r) = Reports::open_at(place) {
        r.stop(Extras { light_bar: Some(DIM_BLUE), r2: Some(TRIGGER_OFF), ..Extras::default() });
    }
}

fn words(place: Option<&Place>) -> Option<String> {
    match place {
        Some(p) => Some(format!("hold {} {}\n", if p.bluetooth { "bluetooth" } else { "cable" }, p.path.to_str().ok()?)),
        None => Some("free\n".into()),
    }
}

/// The game's end of the pipe, on a thread of its own: Windows can take a second to start a program (its virus check
/// looks at a new one first), and the first rumble waited for it.
#[derive(Default)]
pub struct LetGo {
    to: Option<Sender<Option<Place>>>,
}

impl LetGo {
    /// The game holds `place` from now on, or nothing. (Word of the end that does not come through in time costs only
    /// a second giving back.)
    pub fn holds(&mut self, place: Option<&Place>) {
        if self.to.is_none() {
            if place.is_none() || !SERVES.load(Ordering::Acquire) {
                return;
            }
            let (to, from) = mpsc::channel();
            if std::thread::Builder::new().name("let go".into()).spawn(move || pass_on(&from)).is_ok() {
                self.to = Some(to);
            }
        }
        if let Some(to) = &self.to {
            let _ = to.send(place.cloned());
        }
    }
}

/// Every word to the second process, started at the first (and again should it have been ended from outside).
fn pass_on(from: &Receiver<Option<Place>>) {
    let mut process: Option<(Child, ChildStdin)> = None;
    for held in from {
        let Some(w) = words(held.as_ref()) else { continue };
        for _ in 0..2 {
            if process.is_none() {
                match start() {
                    Ok(p) => process = Some(p),
                    Err(e) => {
                        eprintln!("[rumble] no second process ({e}): a DualSense keeps its light and R2's effect should the game be ended from outside");
                        return;
                    }
                }
            }
            if process.as_mut().is_some_and(|(_, to)| to.write_all(w.as_bytes()).is_ok()) {
                break;
            }
            process = None;
        }
    }
}

fn start() -> std::io::Result<(Child, ChildStdin)> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg(WORD)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(NO_WINDOW)
        .spawn()?;
    let to = child.stdin.take().ok_or_else(|| std::io::Error::other("no pipe"))?;
    Ok((child, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The controller held when the words end is given back, one let go is not.
    #[test]
    fn what_is_held_at_the_end() {
        let place = |b| Place { path: c"\\\\?\\hid#vid_054c&pid_0ce6&mi_03#8&1 a#{4d1e55b2}".into(), bluetooth: b, container: Some(1) };
        for b in [false, true] {
            let hold = words(Some(&place(b))).unwrap();
            let held = held_at_the_end(hold.as_bytes()).unwrap();
            assert_eq!((&held.path, held.bluetooth), (&place(b).path, b));
            let freed = hold.clone() + &words(None).unwrap();
            assert!(held_at_the_end(freed.as_bytes()).is_none());
            assert!(held_at_the_end((freed + &hold).as_bytes()).is_some());
        }
        assert!(held_at_the_end(&b""[..]).is_none());
        // (A check's program is not started a second time.)
        let mut l = LetGo::default();
        l.holds(Some(&place(false)));
        assert!(l.to.is_none());
    }
}
