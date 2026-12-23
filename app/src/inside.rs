// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! What the app carries inside itself (the owner, Dec 1: "it carries all of the things inside it... it should be inside
//! the game"): everything his Efficient game uses that does not come from the disc, so on a Mac with only the app and
//! the player's own game it looks, sounds and feels as his does. Nothing in it is the game's own: the models and
//! pictures of Harry's flashlight and radio and the paper maps' finer pictures are made from the player's prepared game
//! (on_harry_made.rs, made_maps.rs). In the app's bundle at `Contents/Resources/inside/`
//! (the tree's app/inside/, put there by tools/pack-app.sh):
//! - `settings.txt`: his look, effect and feel values (Black Level, the fires, HDR, jitter, grounding, lighting, the
//!   frame rate, the picture's rows, possessed Cybil's design, the picks of Harry's flashlight and radio) and his full
//!   screen at the start (the owner, Dec 1: "it should launch as a game": the Mac's Game Mode comes on only in full
//!   screen), none of a player's own (the game's Options, its `game.` keys; the window's size). A new player's settings.txt starts as it
//!   (`seed_settings`); from then on the player's file is the settings, as always.
//! - `on-harry/<design>/`: the designs his picks name (on_harry.rs; a design's folder in the app folder first): what each
//!   is, its places on Harry, and `made.txt`, what its model and picture are made from.
//! - `feel-playing.txt`, `note.txt`: the controller profile and X prompt.
//!   The public app uses these copies even on a Mac used for editing the game.
//! - `records/`: the finished grounding (grounding.rs): a prepared records folder's `grounding/` and
//!   `grounding-objects/`, stamps included, and its `converted.txt` (the records they were traced from). A new
//!   player's preparation puts them in instead of tracing them when they are exactly what this build would trace for the
//!   player's records. Large, so never in the tree: tools/pack-app.sh copies them from a prepared records folder it is
//!   given (none given: none carried, the preparation traces).
//!
//! Clear Maps' own part (app/maps: our lettering, compasses, signs, arrows and words, and his looks) is in the program
//! itself. A build run outside a bundle (the tree's target/release) carries nothing of this folder and uses the built-in
//! defaults.

use std::path::{Path, PathBuf};

use engine::settings::Settings;

/// The bundle's folder of carried things, beside the app's program (`Contents/MacOS/` -> `Contents/Resources/inside`);
/// none when the app is not run from a bundle that has one.
pub fn folder() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let macos = program.parent()?;
    if macos.file_name()? != "MacOS" {
        return None;
    }
    let dir = macos.parent()?.join("Resources").join("inside");
    dir.is_dir().then_some(dir)
}

/// The carried file or folder `name` (none: not carried).
pub fn file(name: &str) -> Option<PathBuf> {
    let path = folder()?.join(name);
    path.exists().then_some(path)
}

/// The same bundled text is used by the window and replays. A missing file leaves the built-in default.
pub fn text(name: &str) -> Option<String> {
    std::fs::read_to_string(file(name)?).ok()
}

/// `path` when there is something there, else the carried `name` when carried, else `path` (as before: none there).
pub fn or_carried(path: PathBuf, name: &str) -> PathBuf {
    if path.exists() {
        return path;
    }
    file(name).unwrap_or(path)
}

/// The settings in the file at `path`; with no file there, the carried settings (still saved to `path`, never to the
/// bundle).
pub fn settings(path: &Path) -> Settings {
    settings_over(path, file("settings.txt").as_deref())
}

fn settings_over(path: &Path, carried: Option<&Path>) -> Settings {
    let mut s = Settings::open(path);
    if !path.exists()
        && let Some(carried) = carried
    {
        for (key, value) in Settings::open(carried).under("") {
            s.set(key, value);
        }
    }
    s
}

/// A new player's settings: the app folder's settings.txt started as the carried one when there is none (said once).
pub fn seed_settings(app_dir: &Path) {
    if let Some(carried) = file("settings.txt") {
        seed_from(&carried, &app_dir.join("settings.txt"));
    }
}

fn seed_from(carried: &Path, settings: &Path) {
    if settings.exists() {
        return;
    }
    // Beside it first, then moved into place: a crash never leaves half a file.
    let mut part = settings.as_os_str().to_owned();
    part.push(".part");
    let made = std::fs::read(carried).and_then(|bytes| {
        if let Some(dir) = settings.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&part, bytes)?;
        std::fs::rename(&part, settings)
    });
    match made {
        Ok(()) => eprintln!("[settings] {}: started as the app's own (a new player)", settings.display()),
        Err(e) => eprintln!("[settings] {}: not started as the app's own: {e}", settings.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("app-inside-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// No settings file: the carried values, saved to the player's file; a player's file: only its own.
    #[test]
    fn the_carried_settings_stand_in_for_a_missing_file() {
        let d = folder("settings");
        let carried = d.join("carried.txt");
        std::fs::write(&carried, "# his\njitter=on\nfire.size=100\n").unwrap();
        let path = d.join("app").join("settings.txt");
        let s = settings_over(&path, Some(&carried));
        assert_eq!((s.get("jitter"), s.get("fire.size")), (Some("on"), Some("100")));
        assert!(!path.exists(), "only read");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "jitter=off\n").unwrap();
        let s = settings_over(&path, Some(&carried));
        assert_eq!((s.get("jitter"), s.get("fire.size")), (Some("off"), None), "the player's file alone");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A new player's file starts as the carried one, byte for byte; a player's file is never touched.
    #[test]
    fn a_new_players_settings_start_as_the_carried_ones() {
        let d = folder("seed");
        let carried = d.join("carried.txt");
        std::fs::write(&carried, "# his\njitter=on\n").unwrap();
        let path = d.join("new").join("settings.txt");
        seed_from(&carried, &path);
        assert_eq!(std::fs::read(&path).unwrap(), std::fs::read(&carried).unwrap());
        std::fs::write(&path, "jitter=off\n").unwrap();
        seed_from(&carried, &path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "jitter=off\n", "the player's own stays");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The carried settings' header, which every player's settings.txt starts with, never advises deleting the file
    /// without saying that the game's own Options and the extras unlocked go with it (O63, S101, F94).
    #[test]
    fn the_carried_header_says_what_deleting_loses() {
        let text = include_str!("../inside/settings.txt");
        let header: String = text.lines().take_while(|l| l.starts_with('#')).collect::<Vec<_>>().join(" ");
        if header.contains("delete settings.txt") {
            assert!(header.contains("extras") && header.contains("controls"), "{header}");
        }
    }

    /// The carried settings are his Efficient game's look, effect and feel values: every key of his but a player's own
    /// (the game's Options, the window, the set-aside children's unread keys), and nothing else.
    #[test]
    fn the_carried_settings_hold_no_players_own() {
        let text = include_str!("../inside/settings.txt");
        let path = std::env::temp_dir().join(format!("app-inside-carried-{}.txt", std::process::id()));
        std::fs::write(&path, text).unwrap();
        let s = Settings::open(&path);
        let _ = std::fs::remove_file(&path);
        let all = s.under("");
        assert!(all.len() > 100, "his values: {}", all.len());
        for (key, _) in &all {
            let own = key.starts_with("game.") || key.starts_with("window.") || key.starts_with("children.");
            assert!(!own, "a player's own: {key}");
        }
        assert_eq!(s.get("fullscreen"), Some("on"), "the game opens in full screen, as his");
        for key in ["black_level", "fire.size", "hdr", "jitter", "looks.grounding", "frame_rate", "cybil.size", "on_harry.flashlight", "on_harry.radio"] {
            assert!(s.get(key).is_some(), "{key}");
        }
    }
}
