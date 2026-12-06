// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The player's saves as our own files in one folder: `save-<number>.save`, one file a save, as many as the player
//! makes (no fixed count, no places to fill). Each holds the game's save record as bytes; the game decides what is in
//! it. Reading the folder and writing a save run on a thread of their own, never on the game's. What they bring is
//! shown to the game only at `settle`, which the app calls at the start of each step and which waits for every read
//! and write asked before it: the step on which the list changes is the same every run.
//!
//! The list's `changes` counts what the game sees change: the folder's read finishing is the first change, each save
//! written one more. A save written over another (`write_over`) takes that save's place: the new file first, then the
//! old file removed, shown as the one change.
//!
//! A save is on the disk before it takes its name: its bytes are written beside its place and flushed to the disk, then
//! moved into place, then the folder flushed (Version 1 the same: reference/v1/saves/src/file.rs, its
//! `write_replacing`), so a power cut just after a save leaves the save before it or this one whole, never an empty
//! file under its name. The flush takes about 8 ms on the owner's Mac (0.4 ms without); it is the saves thread's, and
//! a window's step waits for it aside (`in_now`), the pictures going on.
//!
//! A save's date is its file's: the computer's local date and minute the file was last written (read with the folder,
//! or as the write finishes). It is for the save screens to show only; the game's rules never read it, and a save
//! kept in memory (`Saves::none`, a check's run) has none, so no run differs from one day to the next.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The longest `settle` waits for the saves thread: a bound for a stuck disk, never the pace (a save is a small file).
const SETTLE_DEADLINE: Duration = Duration::from_secs(20);

const PREFIX: &str = "save-";
const SUFFIX: &str = ".save";

/// One save: its number (the count of saves made when it was made: the highest is the newest, since a save written
/// over another takes a new number as any other; Version 1 the same: reference/v1/native/src/save/files.rs:97-108),
/// its bytes, and the
/// local date its file was written (none for a save in memory only, or a date the computer cannot tell).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveFile {
    pub number: u32,
    pub bytes: Vec<u8>,
    pub saved_on: Option<LocalDate>,
}

/// A date and minute on the computer's own clock, in its time zone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalDate {
    pub year: u16,
    /// 1 (January) to 12.
    pub month: u8,
    pub day: u8,
    /// 0 to 23.
    pub hour: u8,
    pub minute: u8,
}

/// The saves service.
#[derive(Debug)]
pub struct Saves {
    /// The saves in number order, as the game sees them.
    list: Vec<SaveFile>,
    changes: u32,
    read_done: bool,
    /// The highest number of a save file in the folder that its read could not read (0: none): left out of the list,
    /// its number still taken (`highest_number`).
    left_out: u32,
    /// The read's finish is held back (`hold_read`).
    held: bool,
    /// The read come back while held.
    read_back: Option<Read>,
    /// The thread of a folder; none for `Saves::none`, whose writes stay in memory.
    worker: Option<Worker>,
    /// `Saves::none`'s writes (each with the save it is written over), shown at the next `settle`.
    kept: Vec<(SaveFile, Option<u32>)>,
}

#[derive(Debug)]
struct Worker {
    jobs: Sender<Job>,
    answers: Receiver<Answer>,
    /// Jobs sent and answers taken: settled when equal.
    sent: u64,
    taken: u64,
    /// The answers taken between step boundaries (`in_now`), shown at the next `settle`.
    back: Vec<Answer>,
}

#[derive(Debug)]
enum Job {
    Read,
    /// A save to write, and the save it is written over.
    Write(SaveFile, Option<u32>),
}

/// A folder's read: the saves in number order, and the highest number of a save file it could not read (0: none).
type Read = (Vec<SaveFile>, u32);

#[derive(Debug)]
enum Answer {
    Read(Read),
    /// The save once written (none: not written), and the save it was written over once that one's file is gone.
    Wrote(Option<SaveFile>, Option<u32>),
}

impl Saves {
    /// No folder: the list read at once and empty (its finish already the first change); saves written are kept in
    /// memory only.
    pub fn none() -> Saves {
        Saves {
            list: Vec::new(),
            changes: 1,
            read_done: true,
            left_out: 0,
            held: false,
            read_back: None,
            worker: None,
            kept: Vec::new(),
        }
    }

    /// The saves in `folder` (a missing folder holds none; it is made by the first save written). Its read begins at
    /// once on the saves thread and is shown at the first `settle`.
    pub fn open(folder: &Path) -> Saves {
        let (jobs, inbox) = mpsc::channel();
        let (outbox, answers) = mpsc::channel();
        let folder = folder.to_path_buf();
        std::thread::Builder::new()
            .name("saves".into())
            .spawn(move || work(&folder, inbox, outbox))
            .expect("the saves thread starts");
        let mut worker = Worker { jobs, answers, sent: 0, taken: 0, back: Vec::new() };
        worker.send(Job::Read);
        Saves {
            list: Vec::new(),
            changes: 0,
            read_done: false,
            left_out: 0,
            held: false,
            read_back: None,
            worker: Some(worker),
            kept: Vec::new(),
        }
    }

    /// What the game has seen change (the read's finish, then each save written), counted.
    pub fn changes(&self) -> u32 {
        self.changes
    }

    /// The saves, in number order.
    pub fn list(&self) -> &[SaveFile] {
        &self.list
    }

    /// The list is read.
    pub fn read_done(&self) -> bool {
        self.read_done
    }

    /// The highest save number the folder holds, a save in the list or a save file its read could not read (left out
    /// of the list, its file still there under its number); 0 for none. A new save's number is past it, so it never
    /// takes the name of a file already there.
    pub fn highest_number(&self) -> u32 {
        self.list.iter().map(|s| s.number).max().unwrap_or(0).max(self.left_out)
    }

    /// Writes save `number` (replacing a save of the same number) on the saves thread; it shows in the list at the
    /// next `settle`.
    pub fn write(&mut self, number: u32, bytes: Vec<u8>) {
        self.ask_write(number, bytes, None);
    }

    /// Writes save `number` over save `over` on the saves thread: the new save's file first, then the old save's file
    /// removed (a stop between the two leaves both saves, never neither). At the next `settle` the list holds the new
    /// save and no longer the old one, as one change.
    pub fn write_over(&mut self, over: u32, number: u32, bytes: Vec<u8>) {
        self.ask_write(number, bytes, Some(over).filter(|&o| o != number));
    }

    fn ask_write(&mut self, number: u32, bytes: Vec<u8>, over: Option<u32>) {
        let save = SaveFile { number, bytes, saved_on: None };
        match &mut self.worker {
            Some(worker) => worker.send(Job::Write(save, over)),
            None => self.kept.push((save, over)),
        }
    }

    /// Whether every read and write asked so far is finished, looked at without waiting (the answers that came are
    /// taken in, and shown at the next `settle` only): a window's step waits for it aside (app play.rs `ready`), so
    /// its boundary finds them finished and a save's flush to the disk holds no picture.
    pub fn in_now(&mut self) -> bool {
        let Some(worker) = &mut self.worker else { return true };
        while worker.taken < worker.sent {
            match worker.answers.try_recv() {
                Ok(answer) => {
                    worker.taken += 1;
                    worker.back.push(answer);
                }
                Err(TryRecvError::Empty) => return false,
                // The thread stopped: `settle` says so.
                Err(TryRecvError::Disconnected) => return true,
            }
        }
        true
    }

    /// The step boundary: every read and write asked before it is finished (waited for, up to a deadline) and shown
    /// to the game, in the order asked.
    pub fn settle(&mut self) {
        for (save, over) in std::mem::take(&mut self.kept) {
            self.show_written(save, over);
        }
        for answer in self.worker.as_mut().map(|w| std::mem::take(&mut w.back)).unwrap_or_default() {
            self.show(answer);
        }
        let deadline = Instant::now() + SETTLE_DEADLINE;
        while let Some(worker) = &mut self.worker {
            if worker.taken == worker.sent {
                break;
            }
            let answer = match worker.answers.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(answer) => answer,
                Err(RecvTimeoutError::Timeout) => {
                    eprintln!("[saves] {} not finished after {SETTLE_DEADLINE:?}: shown later", worker.sent - worker.taken);
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => {
                    eprintln!("[saves] the saves thread stopped");
                    worker.taken = worker.sent;
                    break;
                }
            };
            worker.taken += 1;
            self.show(answer);
        }
    }

    fn show(&mut self, answer: Answer) {
        match answer {
            Answer::Read(list) => {
                self.read_back = Some(list);
                if !self.held {
                    self.show_read();
                }
            }
            Answer::Wrote(Some(save), over) => self.show_written(save, over),
            Answer::Wrote(None, _) => {}
        }
    }

    /// The read's finish held back: the list not read and no change seen until `release_read` (for a check that
    /// chooses the step the read finishes on). Called before the first `settle`.
    pub fn hold_read(&mut self) {
        self.held = true;
        if self.read_done {
            // `Saves::none`'s read, finished at once, is taken back.
            self.read_done = false;
            self.changes = self.changes.wrapping_sub(1);
            self.read_back = Some((std::mem::take(&mut self.list), std::mem::take(&mut self.left_out)));
        }
    }

    /// The read held back finishes now (a folder's, once it has come back at a `settle`).
    pub fn release_read(&mut self) {
        self.held = false;
        self.show_read();
    }

    fn show_read(&mut self) {
        if let Some((list, left_out)) = self.read_back.take() {
            self.list = list;
            self.left_out = left_out;
            self.read_done = true;
            self.changes = self.changes.wrapping_add(1);
        }
    }

    fn show_written(&mut self, save: SaveFile, over: Option<u32>) {
        if let Some(i) = over.and_then(|n| self.list.binary_search_by_key(&n, |s| s.number).ok()) {
            self.list.remove(i);
        }
        match self.list.binary_search_by_key(&save.number, |s| s.number) {
            Ok(i) => self.list[i] = save,
            Err(i) => self.list.insert(i, save),
        }
        self.changes = self.changes.wrapping_add(1);
    }
}

impl Worker {
    fn send(&mut self, job: Job) {
        if self.jobs.send(job).is_ok() {
            self.sent += 1;
        } else {
            eprintln!("[saves] the saves thread stopped: not asked");
        }
    }
}

/// The saves thread: each job in the order asked, until the service is dropped.
fn work(folder: &Path, inbox: Receiver<Job>, outbox: Sender<Answer>) {
    for job in inbox {
        let answer = match job {
            Job::Read => Answer::Read(read_folder(folder)),
            Job::Write(save, over) => {
                let written = write_save(folder, save);
                let over = over.filter(|&n| written.is_some() && remove_save(folder, n));
                if written.is_some() {
                    flush_folder(folder);
                }
                Answer::Wrote(written, over)
            }
        };
        if outbox.send(answer).is_err() {
            return;
        }
    }
}

/// Where save `number` is kept in `folder` (its date there is the date it was saved).
pub fn path(folder: &Path, number: u32) -> PathBuf {
    folder.join(file_name(number))
}

fn file_name(number: u32) -> String {
    format!("{PREFIX}{number}{SUFFIX}")
}

fn number_of(name: &str) -> Option<u32> {
    let digits = name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Every save in the folder, in number order (a missing folder holds none; another file is not a save), and the
/// highest number of a save file it could not read (0: none), left out of the list with its number still taken.
fn read_folder(folder: &Path) -> Read {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Vec::new(), 0),
        Err(e) => {
            eprintln!("[saves] {}: {e}: no saves", folder.display());
            return (Vec::new(), 0);
        }
    };
    let (mut list, mut left_out) = (Vec::new(), 0);
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(number) = name.to_str().and_then(number_of) else { continue };
        match std::fs::read(entry.path()) {
            Ok(bytes) => list.push(SaveFile { number, bytes, saved_on: written_on(&entry.path()) }),
            Err(e) => {
                eprintln!("[saves] {}: {e}: left out, its number kept taken", entry.path().display());
                left_out = left_out.max(number);
            }
        }
    }
    list.sort_by_key(|s| s.number);
    (list, left_out)
}

/// The save written beside its place and flushed to the disk, then moved into place (a crash or a power cut never
/// leaves half a save under its name; the folder's own flush is the caller's, `flush_folder`); the save once written,
/// with its file's date. Not written: the file beside it removed, the save's place as it was.
fn write_save(folder: &Path, save: SaveFile) -> Option<SaveFile> {
    let path = path(folder, save.number);
    let part = folder.join(format!("{}.part", file_name(save.number)));
    let written = std::fs::create_dir_all(folder)
        .and_then(|_| std::fs::File::create(&part))
        .and_then(|mut file| file.write_all(&save.bytes).and_then(|_| file.sync_all()))
        .and_then(|_| std::fs::rename(&part, &path));
    match written {
        Ok(()) => Some(SaveFile { saved_on: written_on(&path), ..save }),
        Err(e) => {
            eprintln!("[saves] {}: {e}: not saved", path.display());
            let _ = std::fs::remove_file(&part);
            None
        }
    }
}

/// The folder flushed to the disk: a save's new name, and a save removed, are on it (as far as the disk lets a folder
/// be flushed: not every one does).
fn flush_folder(folder: &Path) {
    if let Ok(dir) = std::fs::File::open(folder) {
        let _ = dir.sync_all();
    }
}

/// Save `number`'s file removed (a save written over: its place is the new save's now); whether it is gone.
fn remove_save(folder: &Path, number: u32) -> bool {
    let path = path(folder, number);
    match std::fs::remove_file(&path) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(e) => {
            eprintln!("[saves] {}: {e}: the save written over is still there", path.display());
            false
        }
    }
}

/// The local date the file at `path` was last written.
fn written_on(path: &Path) -> Option<LocalDate> {
    local_date(std::fs::metadata(path).and_then(|m| m.modified()).ok()?)
}

/// `t` as the computer's local date and minute (its time zone and summer time).
fn local_date(t: SystemTime) -> Option<LocalDate> {
    let secs = libc::time_t::try_from(t.duration_since(UNIX_EPOCH).ok()?.as_secs()).ok()?;
    // SAFETY: an all-zero `tm` is a valid value; the call only writes into it.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    #[cfg(unix)]
    let ok = !unsafe { libc::localtime_r(&secs, &mut tm) }.is_null();
    #[cfg(windows)]
    let ok = unsafe { libc::localtime_s(&mut tm, &secs) } == 0;
    #[cfg(not(any(unix, windows)))]
    let ok = false;
    if !ok {
        return None;
    }
    let part = |v: libc::c_int| u8::try_from(v).ok();
    Some(LocalDate {
        year: u16::try_from(tm.tm_year + 1900).ok()?,
        month: part(tm.tm_mon + 1)?,
        day: part(tm.tm_mday)?,
        hour: part(tm.tm_hour)?,
        minute: part(tm.tm_min)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("engine-saves-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn none_is_read_and_empty() {
        let mut saves = Saves::none();
        assert!(saves.read_done());
        assert_eq!((saves.changes(), saves.list().len()), (1, 0), "its read's finish is the first change");
        saves.write(3, vec![1, 2]);
        assert_eq!(saves.changes(), 1, "shown at the next settle only");
        saves.settle();
        assert_eq!(saves.changes(), 2);
        assert_eq!(saves.list(), &[SaveFile { number: 3, bytes: vec![1, 2], saved_on: None }], "in memory: no date");
    }

    /// A folder's read shows at the first settle, never before; writes show at the settle after them, in number
    /// order, a save of the same number replaced; they are there when the folder is opened again.
    #[test]
    fn a_folder_read_and_written() {
        let dir = folder("folder");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("save-7.save"), [7]).unwrap();
        std::fs::write(dir.join("save-2.save"), [2]).unwrap();
        std::fs::write(dir.join("notes.txt"), "not a save").unwrap();
        std::fs::write(dir.join("save-x.save"), "not a save").unwrap();

        let mut saves = Saves::open(&dir);
        std::thread::sleep(Duration::from_millis(20));
        assert!(!saves.read_done(), "not shown before the step boundary");
        assert_eq!(saves.changes(), 0);
        saves.settle();
        assert!(saves.read_done());
        assert_eq!(saves.changes(), 1);
        let numbers: Vec<u32> = saves.list().iter().map(|s| s.number).collect();
        assert_eq!(numbers, vec![2, 7]);

        saves.write(8, vec![8, 8]);
        saves.write(2, vec![22]);
        assert_eq!(saves.changes(), 1);
        saves.settle();
        assert_eq!(saves.changes(), 3);
        let saved: Vec<(u32, Vec<u8>)> = saves.list().iter().map(|s| (s.number, s.bytes.clone())).collect();
        assert_eq!(saved, vec![(2, vec![22]), (7, vec![7]), (8, vec![8, 8])]);
        for s in saves.list() {
            assert_eq!(s.saved_on, written_on(&path(&dir, s.number)), "save {}: its file's date", s.number);
            assert!(s.saved_on.is_some());
        }
        drop(saves);

        let mut again = Saves::open(&dir);
        again.settle();
        assert_eq!(again.list().len(), 3);
        assert_eq!(again.list()[0].bytes, vec![22]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A save written over another: the new save under its own number, the old save gone from the list and its file
    /// from the folder, one change; the same when the folder is opened again, and in memory. Over a save that is not
    /// there, a plain write.
    #[test]
    fn a_save_written_over_another() {
        let dir = folder("over");
        let mut saves = Saves::open(&dir);
        for n in [2u32, 7, 9] {
            saves.write(n, vec![n as u8]);
        }
        saves.settle();
        assert_eq!(saves.changes(), 4);
        saves.write_over(2, 10, vec![10]);
        assert_eq!(saves.list().len(), 3, "shown at the next settle only");
        saves.settle();
        assert_eq!(saves.changes(), 5, "one change");
        let numbers = |s: &Saves| s.list().iter().map(|f| (f.number, f.bytes.clone())).collect::<Vec<_>>();
        let after = vec![(7, vec![7]), (9, vec![9]), (10, vec![10])];
        assert_eq!(numbers(&saves), after);
        assert!(!path(&dir, 2).exists() && path(&dir, 10).is_file());
        assert!(saves.list()[2].saved_on.is_some());
        saves.write_over(4, 11, vec![11]);
        saves.settle();
        assert_eq!((saves.changes(), saves.list().len()), (6, 4), "over none: added");
        drop(saves);
        let mut again = Saves::open(&dir);
        again.settle();
        assert_eq!(numbers(&again)[..3], after[..]);
        let _ = std::fs::remove_dir_all(&dir);

        let mut memory = Saves::none();
        memory.write(2, vec![2]);
        memory.write(7, vec![7]);
        memory.settle();
        memory.write_over(2, 8, vec![8]);
        memory.settle();
        assert_eq!(numbers(&memory), vec![(7, vec![7]), (8, vec![8])]);
        assert_eq!(memory.changes(), 4);
    }

    /// Looked at without waiting: a folder's read and a save's write are in a moment after they are asked, never
    /// shown before the step boundary; then the boundary shows them at once. In memory, always in. No file is left
    /// beside a save's place.
    #[test]
    fn in_without_waiting() {
        let in_soon = |saves: &mut Saves| {
            let until = Instant::now() + Duration::from_secs(10);
            while !saves.in_now() {
                assert!(Instant::now() < until, "never in");
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let dir = folder("in-now");
        let mut saves = Saves::open(&dir);
        in_soon(&mut saves);
        assert!(!saves.read_done() && saves.changes() == 0, "in, not shown before the step boundary");
        saves.settle();
        assert_eq!((saves.read_done(), saves.changes()), (true, 1));
        saves.write(1, vec![1; 700]);
        saves.write_over(1, 2, vec![2; 700]);
        in_soon(&mut saves);
        assert!(saves.list().is_empty() && saves.changes() == 1);
        saves.settle();
        assert_eq!((saves.changes(), saves.list().len(), saves.list()[0].number), (3, 1, 2), "in the order asked");
        assert!(saves.in_now());
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert_eq!(names, ["save-2.save"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(Saves::none().in_now());
    }

    /// A save's date is its file's, as the folder is read: the local date and minute it was last written.
    #[test]
    fn a_saves_date_is_its_files() {
        let dir = folder("dates");
        std::fs::create_dir_all(&dir).unwrap();
        // 16 October 2026, 10:42:30 pm in Greenwich: that day, the day before or the day after anywhere.
        let at = UNIX_EPOCH + Duration::from_secs(1_792_190_550);
        let file = dir.join("save-3.save");
        std::fs::write(&file, [3]).unwrap();
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(at).unwrap();
        let mut saves = Saves::open(&dir);
        saves.settle();
        let d = saves.list()[0].saved_on.expect("a date");
        assert_eq!(Some(d), local_date(at));
        assert_eq!((d.year, d.month), (2026, 10));
        assert!((15..=17).contains(&d.day) && d.hour < 24 && d.minute < 60, "{d:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_folder_holds_none_and_is_made_by_a_save() {
        let dir = folder("missing").join("inner");
        let mut saves = Saves::open(&dir);
        saves.settle();
        assert!(saves.read_done() && saves.list().is_empty());
        assert_eq!(saves.changes(), 1);
        saves.write(1, vec![1]);
        saves.settle();
        assert_eq!(saves.changes(), 2);
        assert!(dir.join("save-1.save").is_file());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A held read: no change and not read while held; the change once released.
    #[test]
    fn a_held_read() {
        let mut saves = Saves::none();
        saves.hold_read();
        assert!(!saves.read_done());
        assert_eq!(saves.changes(), 0);
        saves.settle();
        assert!(!saves.read_done());
        saves.release_read();
        assert!(saves.read_done());
        assert_eq!(saves.changes(), 1);

        let dir = folder("held");
        let mut folder_saves = Saves::open(&dir);
        folder_saves.hold_read();
        folder_saves.settle();
        assert!(!folder_saves.read_done());
        assert_eq!(folder_saves.changes(), 0);
        folder_saves.release_read();
        assert!(folder_saves.read_done());
        assert_eq!(folder_saves.changes(), 1);
    }

    /// The same asks give the same list and changes on the same steps, run after run.
    #[test]
    fn the_same_every_run() {
        let run = |test: &str| {
            let dir = folder(test);
            let mut saves = Saves::open(&dir);
            let mut seen = Vec::new();
            for step in 0..6u32 {
                saves.settle();
                seen.push((saves.changes(), saves.list().len()));
                if step % 2 == 0 {
                    saves.write(step, vec![step as u8; 1000]);
                }
            }
            let _ = std::fs::remove_dir_all(&dir);
            seen
        };
        assert_eq!(run("same-a"), run("same-b"));
        assert_eq!(run("same-a"), vec![(1, 0), (2, 1), (2, 1), (3, 2), (3, 2), (4, 3)]);
    }

    #[test]
    fn names() {
        assert_eq!(file_name(12), "save-12.save");
        assert_eq!(number_of("save-12.save"), Some(12));
        assert_eq!(number_of("save-.save"), None);
        assert_eq!(number_of("save--1.save"), None);
        assert_eq!(number_of("save-1.save.part"), None);
    }
}
