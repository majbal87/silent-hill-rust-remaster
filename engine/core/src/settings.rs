// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The settings: a plain text file of `key=value` lines in the app's folder. A missing or unreadable file is empty
//! settings (every key keeps its default). Blank lines and lines starting with `#` are notes; a line with no `=` is
//! skipped; keys and values are trimmed; a key given twice keeps its last value. Keys are kept in order, so `under`
//! answers the same every run.
//!
//! A write reaches the disk before it takes the file's name: written beside it, flushed, moved into place, then the
//! folder flushed (as a save is: save_files.rs), so a power cut just after a change leaves the file before it or this
//! one whole, never an empty file. The flush takes about 8 ms on the owner's Mac, so the window's game writes aside
//! (`write_aside`): on a thread of its own, in the order kept, the game's step only handing the change over. A change
//! a write could not get into the file stays waiting and is written with the next one, or by `write_again`.
//!
//! Another program saves into the same file (SH Studio: its own read, its lines, a file renamed into place), so a
//! write never takes another's save away (the final build's finding 7): the new file is swapped into place in one
//! step, and the file it replaced comes back to the writer; if that is not the file the write was made from, a save
//! landed while the write was under way, and the write is made again from it. A key the other program saved after the
//! game's change was made keeps its value (the later change wins); every other key of its save stays as it saved it.
//! Windows has no such swap: there the programs that save the file take turns (`turn`).

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant, SystemTime};

/// A key kept: its value (none: taken out), the value the settings held for it before the change (the file as the
/// game knew it), and when the change was made.
#[derive(Clone, Debug)]
struct Kept {
    key: String,
    value: Option<String>,
    before: Option<String>,
    at: SystemTime,
    /// The file in place when the change was made (`FileId`; none: no file).
    #[cfg(windows)]
    in_place: Option<FileId>,
}

/// Which write of a file this is, on Windows: the disk, the file's number on it, when it was written. Windows gives a
/// file's time by a clock that moves up to 16 ms at a time, too coarse to tell a save just after a change of the game's
/// from one just before it; the file that was in place at the change tells it exactly.
#[cfg(windows)]
type FileId = (u32, u64, u64);

#[cfg(windows)]
fn file_id(file: &std::fs::File) -> Option<FileId> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
    let mut told = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: an open file's own handle, only asked.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut told) }.ok()?;
    let both = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    Some((told.dwVolumeSerialNumber, both(told.nFileIndexHigh, told.nFileIndexLow), both(told.ftLastWriteTime.dwHighDateTime, told.ftLastWriteTime.dwLowDateTime)))
}

/// Keys kept, in the order kept.
type Pairs = Vec<Kept>;

/// The times a write is made again from another program's save that landed while it was under way, at the most (a
/// bound never met: a save takes milliseconds).
const TRIES: usize = 50;

/// The longest the app's end waits for the writes still under way aside: a bound for a stuck disk, never the pace.
const WRITTEN_DEADLINE: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
pub struct Settings {
    /// The file it was read from and is saved to.
    path: PathBuf,
    values: BTreeMap<String, String>,
    /// Kept keys a write did not get into the file (it failed): written with the next keep, or `write_again`.
    unwritten: Pairs,
    /// The file as this program's last write put it in place (none: not written yet).
    written: Option<String>,
    /// The file written aside, on a thread of its own (`write_aside`); none: at once, on the caller's thread.
    aside: Option<Aside>,
}

/// A copy is the settings' values (written at once, if ever: its own writes are its own).
impl Clone for Settings {
    fn clone(&self) -> Settings {
        Settings { path: self.path.clone(), values: self.values.clone(), unwritten: self.unwritten.clone(), written: None, aside: None }
    }
}

/// Two settings are the same when they are the same file's same values.
impl PartialEq for Settings {
    fn eq(&self, other: &Settings) -> bool {
        self.path == other.path && self.values == other.values
    }
}

impl Eq for Settings {}

/// The thread the file is written on: each change handed over in the order kept; how many it has finished, and
/// whether a change waits unwritten after its last try.
#[derive(Debug)]
struct Aside {
    jobs: Option<Sender<Pairs>>,
    thread: Option<std::thread::JoinHandle<()>>,
    sent: u64,
    done: Arc<AtomicU64>,
    unwritten: Arc<AtomicBool>,
}

impl Aside {
    fn start(path: PathBuf) -> io::Result<Aside> {
        let (jobs, inbox) = mpsc::channel::<Pairs>();
        let (done, unwritten) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
        let (done_there, unwritten_there) = (done.clone(), unwritten.clone());
        let thread = std::thread::Builder::new().name("settings written".into()).spawn(move || {
            let (mut waiting, mut written) = (Pairs::new(), None);
            for pairs in inbox {
                add(&mut waiting, pairs);
                if !waiting.is_empty() {
                    match keep_in_file(&path, &waiting, &mut written) {
                        Ok(()) => waiting.clear(),
                        Err(e) => eprintln!("[settings] {}: {e}: not written, tried again with the next change", path.display()),
                    }
                }
                unwritten_there.store(!waiting.is_empty(), Ordering::Release);
                done_there.fetch_add(1, Ordering::Release);
            }
        })?;
        Ok(Aside { jobs: Some(jobs), thread: Some(thread), sent: 0, done, unwritten })
    }

    fn send(&mut self, pairs: Pairs) {
        if self.jobs.as_ref().is_some_and(|jobs| jobs.send(pairs).is_ok()) {
            self.sent += 1;
        } else {
            eprintln!("[settings] the thread that writes the settings file stopped: a change not written");
        }
    }

    /// Every change handed over is written (or tried), waited for up to `within`; whether it is.
    fn wait(&self, within: Duration) -> bool {
        let until = Instant::now() + within;
        while self.done.load(Ordering::Acquire) < self.sent {
            if self.thread.as_ref().is_none_or(|t| t.is_finished()) || Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        true
    }
}

/// The app's end: the writes still under way finished first (up to a deadline), so a change kept just before the
/// window closes is in the file.
impl Drop for Aside {
    fn drop(&mut self) {
        drop(self.jobs.take());
        if !self.wait(WRITTEN_DEADLINE) {
            eprintln!("[settings] the settings file's last write not finished after {WRITTEN_DEADLINE:?}");
            return;
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// `pairs` added to the keys waiting: a key already there takes its new value and time in its place (the last change
/// wins), the value it had before the first of them kept.
fn add(waiting: &mut Pairs, pairs: Pairs) {
    for kept in pairs {
        match waiting.iter_mut().find(|w| w.key == kept.key) {
            Some(w) => {
                (w.value, w.at) = (kept.value, kept.at);
                #[cfg(windows)]
                (w.in_place = kept.in_place);
            }
            None => waiting.push(kept),
        }
    }
}

impl Settings {
    /// The settings in the file at `path` (empty when there is none).
    pub fn open(path: &Path) -> Settings {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                eprintln!("[settings] {}: {e}: the defaults kept", path.display());
                String::new()
            }
        };
        Settings { path: path.to_path_buf(), values: parse(&text), unwritten: Pairs::new(), written: None, aside: None }
    }

    /// From now on the file is written aside, on a thread of its own (the window's game: a write and its flush never
    /// hold a step): `keep_all` and `keep_or_drop` take the change at once and hand its write over, in the order kept.
    /// A change already waiting unwritten goes with it.
    pub fn write_aside(&mut self) {
        if self.aside.is_some() {
            return;
        }
        match Aside::start(self.path.clone()) {
            Ok(mut aside) => {
                let waiting = std::mem::take(&mut self.unwritten);
                if !waiting.is_empty() {
                    aside.send(waiting);
                }
                self.aside = Some(aside);
            }
            Err(e) => eprintln!("[settings] the thread that writes the settings file: {e}: written at once"),
        }
    }

    /// A kept change is not in the file yet: its write failed, and it waits for the next (aside: as the thread's last
    /// try left it).
    pub fn unwritten(&self) -> bool {
        match &self.aside {
            Some(aside) => aside.unwritten.load(Ordering::Acquire),
            None => !self.unwritten.is_empty(),
        }
    }

    /// The changes waiting unwritten tried again now (aside: handed over to be tried).
    pub fn write_again(&mut self) -> io::Result<()> {
        self.keep_or_drop(&[])
    }

    /// Every write handed over aside is finished, waited for up to `within` (at once: always); whether it is.
    pub fn wait_written(&self, within: Duration) -> bool {
        self.aside.as_ref().is_none_or(|aside| aside.wait(within))
    }

    /// The value of `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Every key starting with `prefix`, with its value, in key order.
    pub fn under(&self, prefix: &str) -> Vec<(&str, &str)> {
        self.values
            .range::<str, _>((std::ops::Bound::Included(prefix), std::ops::Bound::Unbounded))
            .take_while(|(k, _)| k.starts_with(prefix))
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect()
    }

    /// `key` set to `value` (kept until `save`).
    pub fn set(&mut self, key: &str, value: &str) {
        self.values.insert(key.trim().to_string(), value.trim().to_string());
    }

    /// `key` taken out (kept until `save`).
    pub fn remove(&mut self, key: &str) {
        self.values.remove(key.trim());
    }

    /// Written to its file whole, in key order, at once.
    pub fn save(&self) -> io::Result<()> {
        let text: String = self.values.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        write_whole(&self.path, &text)
    }

    /// Each `key` set to its `value` and written to the file at once, in one write (choices made in the game, kept
    /// for the next start). The file is read as it is now and only those keys change in it: each line giving one takes
    /// its new value, or a line is added at the end when none does. Every other line stays as it is: the notes, the
    /// other keys, and a change made by hand since the file was last read (the last change wins). A key named twice
    /// takes its last value.
    pub fn keep_all(&mut self, pairs: &[(&str, &str)]) -> io::Result<()> {
        let pairs: Vec<(&str, Option<&str>)> = pairs.iter().map(|&(k, v)| (k, Some(v))).collect();
        self.keep_or_drop(&pairs)
    }

    /// `keep_all`, where a key given no value (none) is taken out: each line giving it dropped. The keys waiting from a
    /// write that failed go with them (a key's newest value wins); a failed write leaves them all waiting. Aside
    /// (`write_aside`), the write is handed over and this answers at once.
    pub fn keep_or_drop(&mut self, pairs: &[(&str, Option<&str>)]) -> io::Result<()> {
        let at = SystemTime::now();
        #[cfg(windows)]
        let in_place = std::fs::File::open(&self.path).ok().and_then(|file| file_id(&file));
        let mut kept = Pairs::with_capacity(pairs.len());
        for &(key, value) in pairs {
            let (key, value) = (key.trim().to_string(), value.map(|v| v.trim().to_string()));
            let before = self.values.get(&key).cloned();
            match &value {
                Some(value) => self.set(&key, value),
                None => self.remove(&key),
            }
            kept.push(Kept {
                key,
                value,
                before,
                at,
                #[cfg(windows)]
                in_place,
            });
        }
        let pairs = kept;
        if let Some(aside) = &mut self.aside {
            aside.send(pairs);
            return Ok(());
        }
        add(&mut self.unwritten, pairs);
        if self.unwritten.is_empty() {
            return Ok(());
        }
        keep_in_file(&self.path, &self.unwritten, &mut self.written)?;
        self.unwritten.clear();
        Ok(())
    }
}

/// The file at `path` as found: its text, and when it was last written (none: the computer cannot tell).
struct Found {
    text: String,
    #[cfg_attr(windows, allow(dead_code))]
    at: Option<SystemTime>,
    #[cfg(windows)]
    id: Option<FileId>,
}

impl Found {
    /// Written after the change `p` was made (false where the computer cannot tell).
    #[cfg(not(windows))]
    fn after(&self, p: &Kept) -> bool {
        self.at.is_some_and(|at| at > p.at)
    }
    /// (Another than the file in place then.)
    #[cfg(windows)]
    fn after(&self, p: &Kept) -> bool {
        self.id.is_some() && self.id != p.in_place
    }
}

/// The file at `path` and when it was written, read from the one file (none: there is none).
fn read_found(path: &Path) -> io::Result<Option<Found>> {
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut text = String::new();
    io::Read::read_to_string(&mut file, &mut text)?;
    Ok(Some(Found {
        text,
        at: file.metadata().and_then(|m| m.modified()).ok(),
        #[cfg(windows)]
        id: file_id(&file),
    }))
}

/// `pairs` (each key once) written into the file at `path` as it is now: each line giving one of the keys takes its
/// value (or is dropped, for none), a key no line gives added at the end; every other line as it is. Never over
/// another program's save: the new file swapped into place with the one it replaces (`swap_in`); if that was not the
/// file this write was made from, a save landed meanwhile and the write is made again from that save. `written` is
/// the file as this program's last write put it (a file found so is ours: no other program's save in it).
fn keep_in_file(path: &Path, pairs: &[Kept], written: &mut Option<String>) -> io::Result<()> {
    let folder = path.parent().filter(|f| !f.as_os_str().is_empty());
    if let Some(folder) = folder {
        std::fs::create_dir_all(folder)?;
    }
    #[cfg(windows)]
    let _turn = turn(path);
    let mut part = path.to_path_buf().into_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    let mut found = read_found(path)?;
    // What the file is to hold when the new one takes its place: the file as found; and the file another program's
    // save found there is most likely made from: this program's last write.
    let mut in_place = found.as_ref().map(|f| f.text.clone());
    let mut made_from = written.clone();
    for _ in 0..TRIES {
        let out = merged(found.as_ref(), pairs, written.as_deref(), made_from.as_deref());
        let flushed = std::fs::File::create(&part).and_then(|mut file| file.write_all(out.as_bytes()).and_then(|_| file.sync_all()));
        let swapped = flushed.and_then(|_| swap_in(&part, path, in_place.as_deref()));
        match swapped {
            Ok(Swap::Moved(replaced)) => {
                *written = Some(out.clone());
                let _ = std::fs::remove_file(&part);
                if replaced.as_ref().map(|f| f.text.as_str()) == in_place.as_deref() {
                    flush_folder(folder);
                    return Ok(());
                }
                // Another program's save was in place: this write made again from it, over this write's own file.
                eprintln!("[settings] {}: another program saved while the game wrote: its save taken in", path.display());
                made_from = in_place;
                (found, in_place) = (replaced, Some(out));
            }
            Ok(Swap::NotMoved(now)) => {
                made_from = in_place;
                (in_place, found) = (now.as_ref().map(|f| f.text.clone()), now);
            }
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                return Err(e);
            }
        }
    }
    flush_folder(folder);
    Err(io::Error::other("the settings file kept changing while it was written"))
}

/// The file `found` (none: no file) with `pairs` written in. A key another program saved after the game's change was
/// made keeps that program's value: the file is not this program's last write (`written`), it was written after the
/// change, and the key's value in it is not the one in the file its save was made from (`made_from`: the file in place
/// before it; none: the value the game knew before its change).
fn merged(found: Option<&Found>, pairs: &[Kept], written: Option<&str>, made_from: Option<&str>) -> String {
    let text = found.map_or("", |f| f.text.as_str());
    let theirs = found.filter(|f| Some(f.text.as_str()) != written);
    let (values, from) = match theirs {
        Some(_) => (parse(text), made_from.map(parse)),
        None => (BTreeMap::new(), None),
    };
    let saved_by_them = |p: &Kept| {
        let was = match &from {
            Some(from) => from.get(&p.key),
            None => p.before.as_ref(),
        };
        values.get(&p.key) != was
    };
    let ours = |p: &&Kept| !theirs.is_some_and(|f| f.after(p) && saved_by_them(p));
    let pairs: Vec<&Kept> = pairs.iter().filter(ours).collect();
    let value_of = |key: &str| pairs.iter().find(|p| p.key == key).map(|p| p.value.as_deref());
    let mut found_keys: Vec<&str> = Vec::new();
    let mut out = String::new();
    for line in text.lines() {
        let t = line.trim();
        let given = if t.starts_with('#') { None } else { t.split_once('=').map(|(k, _)| k.trim()) };
        match given.and_then(|k| value_of(k).map(|v| (k, v))) {
            Some((key, value)) => {
                found_keys.push(key);
                if let Some(value) = value {
                    out.push_str(&format!("{key}={value}\n"));
                }
            }
            None => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    for p in &pairs {
        if !found_keys.contains(&p.key.as_str())
            && let Some(value) = &p.value
        {
            out.push_str(&format!("{}={value}\n", p.key));
        }
    }
    out
}

/// How the new file went into place: moved in, with the file it replaced (none: there was none); or not moved, the
/// file as it is now not the one expected (it changed since it was read).
enum Swap {
    Moved(Option<Found>),
    NotMoved(Option<Found>),
}

/// `part` put in place of `path` in one step, the file it replaced coming back as `part` (the Mac's swap of two
/// names): nothing in place is ever lost, whenever another program saves. No file in place yet (`expected` none):
/// moved in only if none has appeared meanwhile.
#[cfg(target_os = "macos")]
fn swap_in(part: &Path, path: &Path, expected: Option<&str>) -> io::Result<Swap> {
    use std::os::unix::ffi::OsStrExt;
    let name = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(io::Error::other);
    let (from, to) = (name(part)?, name(path)?);
    let flags = if expected.is_some() { libc::RENAME_SWAP } else { libc::RENAME_EXCL };
    // SAFETY: two NUL-terminated paths, alive through the call, which only reads them.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), flags) } == 0 {
        return Ok(Swap::Moved(if expected.is_some() { read_found(part)? } else { None }));
    }
    let e = io::Error::last_os_error();
    match e.raw_os_error() {
        // The file in place went (swap) or one appeared (excl): looked at again.
        Some(libc::ENOENT) | Some(libc::EEXIST) => Ok(Swap::NotMoved(read_found(path)?)),
        // A disk that cannot swap names: looked at again just before the move.
        Some(libc::ENOTSUP) | Some(libc::EINVAL) => moved_if_unchanged(part, path, expected),
        _ => Err(e),
    }
}

/// Windows cannot swap two names in one step: its own call for it (ReplaceFile) leaves an instant with no file in place,
/// in which another program reads empty settings and saves those. A move over the old file never does, and the programs
/// that save there take turns (`turn`).
#[cfg(not(target_os = "macos"))]
fn swap_in(part: &Path, path: &Path, expected: Option<&str>) -> io::Result<Swap> {
    moved_if_unchanged(part, path, expected)
}

/// Where names cannot be swapped: the file looked at again just before the move, moved in only if it is the one
/// expected (another program's save in the moment between is not caught there).
fn moved_if_unchanged(part: &Path, path: &Path, expected: Option<&str>) -> io::Result<Swap> {
    let now = read_found(path)?;
    if now.as_ref().map(|f| f.text.as_str()) != expected {
        return Ok(Swap::NotMoved(now));
    }
    std::fs::rename(part, path)?;
    Ok(Swap::Moved(now))
}

/// The longest a save waits for its turn: a bound for a program that stands still in its own, never the pace.
#[cfg(windows)]
const TURN: Duration = Duration::from_secs(2);

/// A program's turn at saving the settings file at `path`, from its reading of the file to its new one in place, on
/// Windows, where a save cannot see what it replaces (`swap_in`): every program that saves there takes it, so none
/// lands inside another's. A file beside it that one program at a time can hold and the system takes away when it is let
/// go, also by a crash. None: no turn to be had (a folder that takes no file, another's never let go): saved without.
#[cfg(windows)]
pub fn turn(path: &Path) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};
    use windows::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;
    let mut name = path.to_path_buf().into_os_string();
    name.push(".turn");
    let until = Instant::now() + TURN;
    loop {
        match std::fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0).open(&name) {
            Ok(held) => return Some(held),
            // (Held by another, or just let go and not gone yet.)
            Err(e) if Instant::now() < until && [ERROR_SHARING_VIOLATION, ERROR_ACCESS_DENIED].iter().any(|w| e.raw_os_error() == Some(w.0 as i32)) => {
                std::thread::sleep(Duration::from_micros(200));
            }
            Err(_) => return None,
        }
    }
}

/// The folder flushed: a new name on the disk (as far as the disk lets a folder be flushed).
fn flush_folder(folder: Option<&Path>) {
    if let Ok(dir) = std::fs::File::open(folder.unwrap_or(Path::new("."))) {
        let _ = dir.sync_all();
    }
}

/// `text` written to the file at `path` whole: a file beside it first, flushed to the disk, then moved into place,
/// then the folder flushed (as a save is: save_files.rs `write_save`). Not written: the file beside it removed.
fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    let folder = path.parent().filter(|f| !f.as_os_str().is_empty());
    if let Some(folder) = folder {
        std::fs::create_dir_all(folder)?;
    }
    #[cfg(windows)]
    let _turn = turn(path);
    let mut part = path.to_path_buf().into_os_string();
    part.push(".part");
    let written = std::fs::File::create(&part)
        .and_then(|mut file| file.write_all(text.as_bytes()).and_then(|_| file.sync_all()))
        .and_then(|_| std::fs::rename(&part, path));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    flush_folder(folder);
    Ok(())
}

fn parse(text: &str) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        if !key.is_empty() {
            values.insert(key.to_string(), value.trim().to_string());
        }
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("engine-settings-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_missing_file_is_empty() {
        let s = Settings::open(Path::new("/nonexistent/settings.txt"));
        assert_eq!(s.get("game.music_volume"), None);
        assert!(s.under("game.").is_empty());
    }

    #[test]
    fn keys_values_and_notes() {
        let dir = folder("read");
        let path = dir.join("settings.txt");
        let text = "# a note\n\ngame.music_volume=77\r\n game.controls.2 = 2048 \ngame.screen_x=3\nno equals\n\
                    =empty key\nwindow.width=1280\ngame.screen_x=4\n";
        std::fs::write(&path, text).unwrap();
        let s = Settings::open(&path);
        assert_eq!(s.get("game.music_volume"), Some("77"));
        assert_eq!(s.get("game.controls.2"), Some("2048"));
        assert_eq!(s.get("game.screen_x"), Some("4"), "the last value of a key given twice");
        assert_eq!(s.get("no equals"), None);
        assert_eq!(
            s.under("game."),
            vec![("game.controls.2", "2048"), ("game.music_volume", "77"), ("game.screen_x", "4")]
        );
        assert_eq!(s.under("window."), vec![("window.width", "1280")]);
        assert!(s.under("sound.").is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_save_and_read_back() {
        let dir = folder("save");
        let path = dir.join("more").join("settings.txt");
        let mut s = Settings::open(&path);
        s.set("game.brightness", "5");
        s.set("game.music_volume", " 12 ");
        s.save().unwrap();
        let back = Settings::open(&path);
        assert_eq!(back, s);
        assert_eq!(back.get("game.music_volume"), Some("12"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "game.brightness=5\ngame.music_volume=12\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_kept_choice_changes_only_its_own_line() {
        let dir = folder("keep");
        let path = dir.join("settings.txt");
        let text = "# The window.\nfullscreen=off\n\n# The rumble.\n rumble = on \nwindow.width=1280\n";
        std::fs::write(&path, text).unwrap();
        let mut s = Settings::open(&path);
        // A change by hand since the file was read stays.
        std::fs::write(&path, text.replace("window.width=1280", "window.width=1600")).unwrap();
        s.keep_all(&[("rumble", "off")]).unwrap();
        assert_eq!(s.get("rumble"), Some("off"));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# The window.\nfullscreen=off\n\n# The rumble.\nrumble=off\nwindow.width=1600\n"
        );
        s.keep_all(&[("game.brightness", "5")]).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().ends_with("window.width=1600\ngame.brightness=5\n"), "a new key at the end");
        assert_eq!(Settings::open(&path).get("game.brightness"), Some("5"));
        // No file yet: one is made.
        let mut fresh = Settings::open(&dir.join("new").join("settings.txt"));
        fresh.keep_all(&[("rumble", "off")]).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("new").join("settings.txt")).unwrap(), "rumble=off\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn choices_kept_together_change_only_their_own_lines_in_one_write() {
        let dir = folder("keep-all");
        let path = dir.join("settings.txt");
        std::fs::write(&path, "# The window.\nfullscreen=off\n\n# The rumble.\nrumble=on\nwindow.width=1280\n").unwrap();
        let mut s = Settings::open(&path);
        let pairs = [("rumble", "off"), ("rumble.big", "0.3"), ("fullscreen", "on"), ("fullscreen", "off")];
        s.keep_all(&pairs).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# The window.\nfullscreen=off\n\n# The rumble.\nrumble=off\nwindow.width=1280\nrumble.big=0.3\n",
            "a key named twice: its last value; a new key once, at the end"
        );
        assert_eq!((s.get("rumble"), s.get("fullscreen")), (Some("off"), Some("off")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A write that fails leaves its keys waiting: the next keep writes them with its own (a key's newest value), and
    /// `write_again` tries them alone; nothing waits once written. No file is left beside it.
    #[test]
    fn a_failed_write_waits_and_is_written_again() {
        let dir = folder("again");
        let blocked = dir.join("app");
        std::fs::write(&blocked, "a plain file where the folder goes").unwrap();
        let path = blocked.join("settings.txt");
        let mut s = Settings::open(&path);
        assert!(s.keep_all(&[("rumble", "off"), ("hdr", "lit")]).is_err());
        assert!(s.unwritten() && s.get("rumble") == Some("off"), "taken in memory, waiting for the file");
        assert!(s.write_again().is_err() && s.unwritten(), "still blocked");
        std::fs::remove_file(&blocked).unwrap();
        s.keep_all(&[("hdr", "dark")]).unwrap();
        assert!(!s.unwritten());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "rumble=off\nhdr=dark\n", "the waiting key with the new one");
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&blocked).unwrap();
        std::fs::write(&blocked, "blocked again").unwrap();
        assert!(s.keep_all(&[("fire.size", "130")]).is_err());
        std::fs::remove_file(&blocked).unwrap();
        s.write_again().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "fire.size=130\n");
        assert!(!s.unwritten());
        let names: Vec<String> = std::fs::read_dir(&blocked).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert_eq!(names, ["settings.txt"], "no file left beside it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// SH Studio's save into the settings file, its own way (sh-studio port/studio/src/apply.rs `set_lines`, as the
    /// final build's harness copies it): its own read, its line changed, a file beside it renamed into place. (On
    /// Windows in its turn, as every program that saves there: `turn`.)
    fn studio_save(path: &Path, key: &str, value: &str) {
        #[cfg(windows)]
        let _turn = turn(path).expect("its turn");
        let old = std::fs::read_to_string(path).unwrap_or_default();
        let mut done = false;
        let mut text = String::new();
        for line in old.lines() {
            if line.trim().split_once('=').map(|(k, _)| k) == Some(key) {
                text += &format!("{key}={value}\n");
                done = true;
            } else {
                text += &format!("{line}\n");
            }
        }
        if !done {
            text += &format!("{key}={value}\n");
        }
        let tmp = path.with_extension("txt.new");
        std::fs::write(&tmp, text).unwrap();
        std::fs::rename(&tmp, path).unwrap();
    }

    /// A Studio save that lands while the game's write is under way, between its read and its file taking the name,
    /// is never lost (the final build's finding 7): A, other keys: the Studio's save stays whole; B, the same key: the
    /// game's change made first never writes over the Studio's later save. The Studio's save 0.1 to 3.1 ms after the
    /// game's change, 60 rounds each (Version 1.3 lost 66 of the 120 there). A round of B is one only where the Studio's
    /// save did begin after the game's change was made: a busy Mac can hold the game's thread back past it, and then the
    /// game's change is the later one and wins, as the rule has it (it failed this test with nothing wrong, Dec 22). Then
    /// the game's later change wins over an older Studio save of the same key, also one the game's copy had not taken in
    /// yet.
    #[test]
    fn a_studio_save_during_the_games_write_is_kept() {
        let dir = folder("studio-race");
        let path = dir.join("settings.txt");
        let base: String = (0..300).map(|i| format!("looks.lit.place{i:03}.colour=0.250\n")).collect();
        std::fs::write(&path, format!("# his notes\n{base}game.n=0\nstudio.n=0\nshared=none\n")).unwrap();
        let mut game = Settings::open(&path);
        game.write_aside();
        let mut lost = Vec::new();
        for case in ["A", "B"] {
            let mut rounds = 0;
            for n in 0..2000u64 {
                if rounds == 60 {
                    break;
                }
                let d = Duration::from_micros(100 + n % 60 * 50);
                let start = Instant::now() + Duration::from_millis(2);
                let skey = if case == "A" { "studio.n" } else { "shared" };
                let (s, g) = (format!("s{case}{n}"), format!("g{case}{n}"));
                let studio = {
                    let (path, s) = (path.clone(), s.clone());
                    std::thread::spawn(move || {
                        while Instant::now() < start + d {
                            std::hint::spin_loop();
                        }
                        let begun = Instant::now();
                        studio_save(&path, skey, &s);
                        begun
                    })
                };
                while Instant::now() < start {
                    std::hint::spin_loop();
                }
                game.keep_all(&[(if case == "A" { "game.n" } else { "shared" }, &g)]).unwrap();
                let changed = Instant::now();
                let begun = studio.join().unwrap();
                assert!(game.wait_written(Duration::from_secs(5)));
                if case == "B" && begun < changed {
                    continue;
                }
                rounds += 1;
                let file = Settings::open(&path);
                if file.get(skey) != Some(s.as_str()) {
                    lost.push(format!("{case}{n}: {:?}", file.get(skey)));
                }
            }
            assert_eq!(rounds, 60, "{case}: the Studio's save came after the game's change in too few rounds");
        }
        assert!(lost.is_empty(), "{} lost: {lost:?}", lost.len());
        // The game's later change of the same key wins over the Studio's older save, though its copy still holds the
        // value before that save.
        studio_save(&path, "shared", "studio-older");
        std::thread::sleep(Duration::from_millis(5));
        game.keep_all(&[("shared", "game-later")]).unwrap();
        assert!(game.wait_written(Duration::from_secs(5)));
        assert_eq!(Settings::open(&path).get("shared"), Some("game-later"));
        assert!(std::fs::read_to_string(&path).unwrap().starts_with("# his notes\nlooks.lit.place000.colour=0.250\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The cost on the caller's thread of a keep into a settings file the owner's size (12.7 KB), at once (the write
    /// and its flushes) and aside (handed over), 30 of each a fifth of a second apart; printed, not judged (a run of
    /// its own: `cargo test -p engine --release written_cost -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn written_cost() {
        let dir = folder("cost");
        let path = dir.join("settings.txt");
        let text: String = (0..400).map(|i| format!("looks.lit.place{i:03}.colour=0.25\n")).collect();
        std::fs::write(&path, &text[..12_700.min(text.len())]).unwrap();
        let median = |s: &mut Settings| {
            let mut took: Vec<f64> = (0..30)
                .map(|i| {
                    std::thread::sleep(Duration::from_millis(200));
                    let start = Instant::now();
                    s.keep_all(&[("game.music_volume", &i.to_string())]).unwrap();
                    start.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            took.sort_by(f64::total_cmp);
            (took[15], took[29])
        };
        let mut s = Settings::open(&path);
        let at_once = median(&mut s);
        s.write_aside();
        let aside = median(&mut s);
        assert!(s.wait_written(Duration::from_secs(10)));
        println!("a keep on the caller's thread, median and worst of 30: at once {:.3} / {:.3} ms, aside {:.3} / {:.3} ms", at_once.0, at_once.1, aside.0, aside.1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Written aside (the window's game): a keep answers at once, in memory at once; the thread writes the changes in
    /// the order kept, each only its own lines; a failed write waits and goes with the next; the settings' end waits
    /// for the last write, so a change kept just before the app closes is in the file.
    #[test]
    fn written_aside() {
        let dir = folder("aside");
        let path = dir.join("settings.txt");
        std::fs::write(&path, "# his notes\nrumble=on\nwindow.width=1280\n").unwrap();
        let mut s = Settings::open(&path);
        s.write_aside();
        for size in 1..=20 {
            s.keep_all(&[("picture.size", &size.to_string())]).unwrap();
        }
        s.keep_all(&[("rumble", "off")]).unwrap();
        assert_eq!((s.get("picture.size"), s.get("rumble")), (Some("20"), Some("off")), "in memory at once");
        assert!(s.wait_written(Duration::from_secs(10)));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# his notes\nrumble=off\nwindow.width=1280\npicture.size=20\n");
        assert!(!s.unwritten());
        // A failed write waits and goes with the next.
        let blocked_dir = dir.join("blocked");
        std::fs::write(&blocked_dir, "a plain file").unwrap();
        let mut b = Settings::open(&blocked_dir.join("settings.txt"));
        b.write_aside();
        b.keep_all(&[("hdr", "lit")]).unwrap();
        assert!(b.wait_written(Duration::from_secs(10)) && b.unwritten());
        std::fs::remove_file(&blocked_dir).unwrap();
        b.write_again().unwrap();
        assert!(b.wait_written(Duration::from_secs(10)) && !b.unwritten());
        assert_eq!(std::fs::read_to_string(blocked_dir.join("settings.txt")).unwrap(), "hdr=lit\n");
        // The end waits for the last write.
        s.keep_all(&[("readout", "full")]).unwrap();
        drop(s);
        assert!(std::fs::read_to_string(&path).unwrap().ends_with("readout=full\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
