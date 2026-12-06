// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What SH Studio saves taken while the game runs, as Version 1's game takes SH Studio's saves (its frontend's
//! hdr_settings.rs, lit_places.rs, feel_game.rs, note.rs, dualsense.rs): each file it reads looked at about once a
//! second (its modified time and length), a new save read and applied from the next step; a file that cannot be read
//! leaves what is in use, tried again a second later. The looking and reading run on a thread of their own, never the
//! game's or the window's, so no frame waits for a file.
//!
//! Followed: the app's settings file (SH Studio's HDR, Black Level, Jitter, Fire, Children, Cybil and On Harry pages
//! save into it), the designs' folder beside it (`on-harry/`, the On Harry page's Save copies the picked designs
//! there), and SH Studio's controller feel (its copy of the feel as it plays, feel-playing.txt; only read). The X note's file is followed by
//! the note itself (x_note.rs), the same way.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, SystemTime};

use engine::settings::Settings;
use game::chars::on_harry::DesignFiles;

/// The files looked at this often (Version 1's `EVERY`).
const EVERY: Duration = Duration::from_secs(1);

/// A file's change as a stat sees it: its modified time and length (none: not there).
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    std::fs::metadata(path).ok().map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
}

/// The designs' folder's stamp: each file in it and in its folders, with its stamp, in name order.
fn folder_stamp(dir: &Path) -> Vec<(PathBuf, Stamp)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            out.extend(folder_stamp(&path));
        } else {
            out.push((path.clone(), stamp(&path)));
        }
    }
    out
}

/// A new save, for the game's next step.
pub enum Saved {
    /// The settings file: as last read, and as now.
    Settings { before: Settings, now: Settings },
    /// SH Studio's feel file's text (none: there is none).
    Feel(Option<String>),
    /// Harry's designs, read again from the designs' folder by the settings' picks.
    Designs(Vec<DesignFiles>),
}

/// SH Studio's controller feel file: its copy of the feel as it plays, each moment from the profile picked in its
/// Controls page (SH_FEEL_FILE: another file, for tests); with no SH Studio's, the app's own copy (inside.rs). Only read.
pub fn feel_file() -> PathBuf {
    match std::env::var_os("SH_FEEL_FILE") {
        Some(p) => PathBuf::from(p),
        None => {
            let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
            crate::inside::or_carried(home.join("Library/Application Support/SH Studio").join("feel-playing.txt"), "feel-playing.txt")
        }
    }
}

/// SH Studio's feel file's text now (none: not there or not readable).
pub fn read_feel(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// What the looking thread follows and last saw.
struct Follow {
    settings: PathBuf,
    feel: PathBuf,
    designs: PathBuf,
    seen_settings: Stamp,
    seen_feel: Stamp,
    seen_designs: Vec<(PathBuf, Stamp)>,
    read: Settings,
}

impl Follow {
    /// One look: each file whose stamp changed read, its save sent. False when the game has gone (nothing to send to).
    fn look(&mut self, out: &Sender<Saved>) -> bool {
        let mut designs_again = false;
        let s = stamp(&self.settings);
        if s != self.seen_settings {
            self.seen_settings = s;
            let now = crate::inside::settings(&self.settings);
            if now != self.read {
                designs_again = now.under("on_harry.") != self.read.under("on_harry.");
                let before = std::mem::replace(&mut self.read, now.clone());
                if out.send(Saved::Settings { before, now }).is_err() {
                    return false;
                }
            }
        }
        let f = stamp(&self.feel);
        if f != self.seen_feel {
            self.seen_feel = f;
            if out.send(Saved::Feel(read_feel(&self.feel))).is_err() {
                return false;
            }
        }
        let d = folder_stamp(&self.designs);
        if d != self.seen_designs {
            self.seen_designs = d;
            designs_again = true;
        }
        if designs_again && out.send(Saved::Designs(crate::on_harry::read(&self.read, &self.designs))).is_err() {
            return false;
        }
        true
    }
}

/// The saves followed: the receiving end, for the game's thread.
pub struct Live {
    saves: Receiver<Saved>,
}

impl Live {
    /// Follows the settings file at `settings` (as the game read it at its start: `read`), the designs' folder
    /// `designs` and SH Studio's feel file `feel`, from their state now, on a thread of its own that ends with the app
    /// (or when the game no longer listens).
    pub fn start(settings: PathBuf, read: Settings, designs: PathBuf, feel: PathBuf) -> Live {
        let (tx, rx) = channel();
        let mut f = Follow {
            seen_settings: stamp(&settings),
            seen_feel: stamp(&feel),
            seen_designs: folder_stamp(&designs),
            settings,
            feel,
            designs,
            read,
        };
        let spawned = std::thread::Builder::new().name("settings saved".into()).spawn(move || {
            background();
            loop {
                std::thread::sleep(EVERY);
                if !f.look(&tx) {
                    return;
                }
            }
        });
        if let Err(e) = spawned {
            eprintln!("[settings] the thread that follows SH Studio's saves: {e}: a save shows at the next start");
        }
        Live { saves: rx }
    }

    /// The saves come since the last call (never waits).
    pub fn take(&self) -> Vec<Saved> {
        self.saves.try_iter().collect()
    }
}

/// The looking thread at the utility level (macOS): it never competes with the game, the sound or the window.
fn background() {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: sets this thread's own quality of service; no other effect.
        unsafe {
            pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
        }
    }
}

#[cfg(target_os = "macos")]
const QOS_CLASS_UTILITY: u32 = 0x11;

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("app-live-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Nothing changed: nothing sent. A settings save: sent with the file as before; a feel save: its text; a pick's
    /// line changed: the designs read again; the receiver gone: the thread's look ends.
    #[test]
    fn a_new_save_is_sent_once() {
        let d = folder("saves");
        let (settings, feel, designs) = (d.join("settings.txt"), d.join("feel.txt"), d.join("on-harry"));
        std::fs::write(&settings, "fire.size=100\n").unwrap();
        let read = Settings::open(&settings);
        let (tx, rx) = channel();
        let mut f = Follow {
            seen_settings: stamp(&settings),
            seen_feel: stamp(&feel),
            seen_designs: folder_stamp(&designs),
            settings: settings.clone(),
            feel: feel.clone(),
            designs: designs.clone(),
            read,
        };
        assert!(f.look(&tx));
        assert_eq!(rx.try_iter().count(), 0, "nothing changed");
        std::fs::write(&settings, "fire.size=140\non_harry.radio=radio-1-game | Back pocket, right | 100%\n").unwrap();
        std::fs::write(&feel, "handgun: strength 90\n").unwrap();
        assert!(f.look(&tx));
        let got: Vec<Saved> = rx.try_iter().collect();
        assert_eq!(got.len(), 3);
        match &got[0] {
            Saved::Settings { before, now } => {
                assert_eq!(before.get("fire.size"), Some("100"));
                assert_eq!(now.get("fire.size"), Some("140"));
            }
            _ => panic!("the settings first"),
        }
        assert!(matches!(&got[1], Saved::Feel(Some(t)) if t.contains("strength 90")));
        assert!(matches!(&got[2], Saved::Designs(files) if files.is_empty()), "the pick's design is not in the folder");
        assert!(f.look(&tx));
        assert_eq!(rx.try_iter().count(), 0, "the same files: nothing again");
        std::fs::remove_file(&feel).unwrap();
        assert!(f.look(&tx));
        assert!(matches!(rx.try_iter().next(), Some(Saved::Feel(None))), "the feel file gone");
        drop(rx);
        std::fs::write(&feel, "x").unwrap();
        assert!(!f.look(&tx), "no game to send to");
        let _ = std::fs::remove_dir_all(&d);
    }
}
