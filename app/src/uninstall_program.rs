// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Uninstall's last part on Windows: the app's own files. A running program's file cannot be removed there, so a copy of
//! the program does it once this one has ended (`leave`, then `finish` in the copy), and the copy has itself deleted a
//! moment after it ends (`copy_goes`). The copy is alone in a new folder of its own in the player's temporary folder: a
//! program takes the libraries beside it first, and any program may have left some in the temporary folder. For the same
//! reason Windows' own programs are started by their whole paths.
//!
//! What is the app's own is said by the list it comes with, `app-files.txt` beside the program: one file a line, its
//! path from there (`#` lines are notes). Only what it names goes, then each folder that is empty after: the player may
//! have put the app among files of their own (Downloads, the Desktop), so its folder is never removed whole. With no
//! list (a build run from its folder) nothing goes and the player is told where it is.
//!
//! An app put there by an installer is taken away by that installer's own remover, which knows its shortcuts and its
//! line in Windows' Settings > Apps: `uninstaller.txt` beside the program names it (a line with its path from there, then
//! one with what it is told, if anything), and the copy starts it in place of the above. Windows' own line in Settings > Apps starts the
//! program with `--uninstall`, which asks the app's one question (main.rs).

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// The app's own files, by their paths from the program's folder.
const FILES: &str = "app-files.txt";
/// The installer's own remover, where one put the app there.
const REMOVER: &str = "uninstaller.txt";
/// What the name of the copy's folder starts with, and the copy's own name in it.
const COPY: &str = "silent-hill-uninstall-";
const COPY_NAME: &str = "uninstall.exe";
/// How long the copy waits for the app to end.
const ENDS: Duration = Duration::from_secs(60);
/// How long all the files together may take to be let go.
const LET_GO: Duration = Duration::from_secs(20);

/// `line` as a path inside the app's folder: names alone, nothing that leads out of it (none: it is not).
fn inside(line: &str) -> Option<PathBuf> {
    let path = PathBuf::from(line);
    let plain = !line.is_empty() && !line.contains(':') && path.components().all(|c| matches!(c, Component::Normal(_)));
    plain.then_some(path)
}

/// The files the list in `folder` names. An error: no list, or a line of it that leads out of the folder (then none).
fn listed(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let list = folder.join(FILES);
    let text = std::fs::read_to_string(&list).map_err(|e| format!("the list of its files does not read ({}: {e})", list.display()))?;
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    lines.map(|l| inside(l).ok_or_else(|| format!("the list of its files names one outside its folder: {l}"))).collect()
}

/// The listed files gone from `folder`, the list after them, then every folder of theirs left empty. What could not be
/// removed, with why.
fn remove_listed(folder: &Path) -> Vec<(PathBuf, String)> {
    let files = match listed(folder) {
        Ok(files) => files,
        Err(e) => return vec![(folder.to_path_buf(), e)],
    };
    let mut left = Vec::new();
    let until = std::time::Instant::now() + LET_GO;
    let mut folders = BTreeSet::from([folder.to_path_buf()]);
    for file in &files {
        let path = folder.join(file);
        folders.extend(path.ancestors().skip(1).take_while(|p| *p != folder).map(Path::to_path_buf));
        // (Windows holds a file of a program just ended, or one the antivirus reads, a moment longer.)
        let gone = loop {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break Ok(()),
                Err(_) if std::time::Instant::now() < until => {}
                done => break done,
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        if let Err(e) = gone {
            left.push((path, super::uninstall::plain(&e)));
        }
    }
    if left.is_empty() {
        let _ = std::fs::remove_file(folder.join(FILES));
    }
    // (The deepest first; one with anything else in it does not go, and is the player's.)
    for f in folders.iter().rev() {
        let _ = std::fs::remove_dir(f);
    }
    left
}

/// The app's own files on their way out: the copy started, which waits for this program to end. An error: the app's
/// folder and why it stays.
pub fn leave() -> Result<(), (PathBuf, String)> {
    let program = std::env::current_exe().map_err(|e| (PathBuf::new(), e.to_string()))?;
    let folder = program.parent().unwrap_or(Path::new("")).to_path_buf();
    let stays = |why: String| (folder.clone(), why);
    if !folder.join(REMOVER).is_file() {
        let files = listed(&folder).map_err(stays)?;
        if !files.iter().any(|f| Some(f.as_os_str()) == program.file_name()) {
            return Err(stays("the list of its files does not name this program".into()));
        }
        super::uninstall::writable(&folder).map_err(|e| stays(super::uninstall::plain(&e)))?;
    }
    start(&program, &folder).map_err(|e| stays(e.to_string()))
}

/// The copy of `program` made and started for `folder`.
fn start(program: &Path, folder: &Path) -> std::io::Result<()> {
    let own = own_folder(&std::env::temp_dir())?;
    let copy = own.join(COPY_NAME);
    let started = std::fs::copy(program, &copy).and_then(|_| {
        let mut finish = Command::new(&copy);
        finish.arg("--finish-uninstall").arg(folder).arg("--after").arg(std::process::id().to_string());
        finish.current_dir(platform::system::windows_folder()?).spawn()
    });
    if started.is_err() {
        let _ = std::fs::remove_file(&copy);
        let _ = std::fs::remove_dir(&own);
    }
    started.map(drop)
}

/// A new folder in `temp` for the copy: never one that is there already, whoever made it.
fn own_folder(temp: &Path) -> std::io::Result<PathBuf> {
    let mut n = 0;
    loop {
        let folder = temp.join(format!("{COPY}{}-{n}", std::process::id()));
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 100 => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// The copy's own file and folder deleted by Windows' command program a few seconds from now, once the copy has ended
/// (it cannot delete itself). Only a copy this module made, by its name and its folder's (`COPY`); the folder only empty.
fn copy_goes() -> std::io::Result<()> {
    let own = std::env::current_exe()?;
    let named = |p: &Path, is: &dyn Fn(&str) -> bool| p.file_name().is_some_and(|n| is(&n.to_string_lossy()));
    match own.parent() {
        Some(folder) if named(&own, &|n| n == COPY_NAME) && named(folder, &|n| n.starts_with(COPY)) => goes(&own, folder)?.spawn().map(drop),
        _ => Ok(()),
    }
}

/// Windows' command program told to delete `copy`, then its `folder`.
fn goes(copy: &Path, folder: &Path) -> std::io::Result<Command> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let windows = platform::system::windows_folder()?;
    // (The paths are told beside the command: nothing in them can be read as one. `ping` is its way to wait. The command
    // stands in quotes of its own, which cmd takes off.)
    let mut last = Command::new(windows.join("cmd.exe"));
    last.raw_arg(r#"/d /c ""%SH_PING%" -n 4 127.0.0.1 >nul & del "%SH_COPY%" & rmdir "%SH_FOLDER%"""#);
    last.env("SH_PING", windows.join("PING.EXE")).env("SH_COPY", copy).env("SH_FOLDER", folder);
    last.current_dir(&windows).creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    Ok(last)
}

/// The copy's work: the app's program `after` ended, then its files gone from `folder` (or the installer's remover
/// started). What stays is told to the player.
pub fn finish(folder: &Path, after: u32) -> Result<(), String> {
    let done = finished(folder, after);
    if let Err(e) = copy_goes() {
        eprintln!("[uninstall] this copy stays in the temporary folder: {e}");
    }
    done
}

fn finished(folder: &Path, after: u32) -> Result<(), String> {
    let until = std::time::Instant::now() + ENDS;
    while platform::system::running(after) {
        if std::time::Instant::now() > until {
            return Err(format!("the app (process {after}) still runs"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let remover = std::fs::read_to_string(folder.join(REMOVER)).ok();
    let left = match remover.as_deref().map(|text| text.lines().map(str::trim).collect::<Vec<_>>()) {
        Some(lines) => {
            let named = lines.first().and_then(|l| inside(l)).map(|p| folder.join(p));
            let started = named.ok_or_else(|| format!("{REMOVER} names no program of its folder")).and_then(|p| {
                Command::new(&p).args(lines.get(1).into_iter().flat_map(|l| l.split_whitespace())).spawn().map(drop).map_err(|e| format!("{}: {e}", p.display()))
            });
            started.err().map(|e| (folder.to_path_buf(), e)).into_iter().collect()
        }
        None => remove_listed(folder),
    };
    if left.is_empty() {
        return Ok(());
    }
    let lines: Vec<String> = left.iter().map(|(p, why)| format!("{}: {why}", p.display())).collect();
    platform::menu::name_app(crate::APP_NAME);
    super::uninstall::almost(&lines);
    Err(lines.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sh-program-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(folder: &Path, files: &[&str]) {
        for f in files {
            std::fs::create_dir_all(folder.join(f).parent().unwrap()).unwrap();
            std::fs::write(folder.join(f), f).unwrap();
        }
    }

    /// The app among the player's own files: only what its list names goes; a folder with anything else in it stays.
    #[test]
    fn only_the_listed_files_go() {
        let dir = temp("listed");
        put(&dir, &["Game.exe", "inside/settings.txt", "inside/on-harry/lamp/item.txt", "their photo.jpg", "inside/their note.txt"]);
        std::fs::write(dir.join(FILES), "# the app's files\nGame.exe\ninside/settings.txt\r\ninside\\on-harry\\lamp\\item.txt\nnot there.dll\n").unwrap();
        assert!(remove_listed(&dir).is_empty());
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["inside", "their photo.jpg"]);
        assert!(dir.join("inside/their note.txt").exists() && !dir.join("inside/on-harry").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Alone in its folder, the app goes with it.
    #[test]
    fn a_folder_of_its_own_goes_too() {
        let dir = temp("own");
        let app = dir.join("Silent Hill Rust Remaster");
        put(&app, &["Game.exe", "inside/settings.txt"]);
        std::fs::write(app.join(FILES), "Game.exe\ninside/settings.txt\n").unwrap();
        assert!(remove_listed(&app).is_empty());
        assert!(!app.exists() && dir.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The copy's folder is a new one each time, and goes with the copy; one with anything else in it stays.
    #[test]
    fn the_copy_goes_with_its_folder() {
        let dir = temp("copy & its 100% folder");
        let (one, other) = (own_folder(&dir).unwrap(), own_folder(&dir).unwrap());
        assert!(one != other && std::fs::read_dir(&other).unwrap().next().is_none());
        put(&one, &[COPY_NAME]);
        put(&other, &[COPY_NAME, "theirs.txt"]);
        let mut commands = [&one, &other].map(|f| goes(&f.join(COPY_NAME), f).unwrap().spawn().unwrap());
        for c in &mut commands {
            c.wait().unwrap();
        }
        assert!(!one.exists() && !other.join(COPY_NAME).exists() && other.join("theirs.txt").exists());
        // (The tests' own program is no copy: nothing is started for it.)
        copy_goes().unwrap();
        assert!(std::env::current_exe().unwrap().exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A list with a line that leads out of the folder, or no list: nothing goes.
    #[test]
    fn nothing_outside_the_folder_goes() {
        let dir = temp("outside");
        put(&dir, &["theirs.txt", "app/Game.exe"]);
        let app = dir.join("app");
        assert_eq!(remove_listed(&app).len(), 1, "no list");
        for line in ["../theirs.txt", "C:/Windows/win.ini", "\\Windows\\win.ini", "inside/../../theirs.txt", "Game.exe:stream", "C:theirs.txt", "\\\\pc\\share\\x"] {
            std::fs::write(app.join(FILES), format!("Game.exe\n{line}\n")).unwrap();
            assert_eq!(remove_listed(&app).len(), 1, "{line}");
            assert!(app.join("Game.exe").exists() && dir.join("theirs.txt").exists(), "{line}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
