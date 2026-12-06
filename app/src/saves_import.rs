// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The player's saves brought into the Remaster's saves, once, on the player's say (`--import-saves`), and the Remaster's
//! saves listed (`--list-saves`).
//!
//! The import reads the files and folders the player points at, read only (nothing there is written, moved or
//! deleted): each file given, and each folder's own files (not the folders inside it). Three kinds of saves come in:
//! - the Remaster's own (`save-<number>.save`, the record's own named bytes), copied as they are;
//! - Version 1's (`*.shsave`), read into the game's save record by the disc reader's `v1_saves`;
//! - the console's memory card as people have it: card images from emulators and card tools, and single saves taken
//!   off a card (the disc reader's `card_saves` names the formats; their contents decide, never a name's ending), each
//!   save in the game's card files read by the same rule as Version 1's (a Version 1 save holds the card's bytes).
//! A folder's other files are left without a word (another game's card or save among them: an emulator keeps a card for
//! each game in one folder); a file given that is none of these is named.
//!
//! A save is its record, never its number: every distinct save found comes in, as the console shows every save on
//! every card (Version 1 the same: each save its own file, reference/v1/saves/src/file.rs). Copies of one save (the
//! same record) in several files or kinds are one save, dated by its oldest copy. A save's date is Version 1's own,
//! else its file's (the console's card keeps none: a card image's last write dates its saves).
//!
//! A save's number is the count of every save made when it was made (the newest the highest; a card's and Version
//! 1's are the same number, a Remaster save's is its file's). The game numbers a save one above the highest on the
//! cards present (reference/v1/native/src/save/files.rs `number_as_newest`), so two cards never in the console
//! together, or a card and a Remaster played without it, hold different saves under the same numbers. The Remaster
//! keeps one save a number (`save-<number>.save`), in the count's order, the newest the highest. So the Remaster's
//! saves and the saves brought are put in one list by their count, two different saves of one count side by side, the
//! older by its date saved first; each keeps its number where that still stands above the save before it, else takes
//! the next one (`numbered`). With no number shared, every number is as it was. The newest stays the save with the
//! highest count, each card's saves stay in their order, and every save given another number is named in the report
//! (the game shows no save's number). A Remaster save that takes another number is its own file renamed, highest
//! first, never rewritten.
//! Each save brought is written through the engine's saves service and keeps the date it was saved as its file's date:
//! all of them first, into a folder of their own beside the Remaster's saves, and only then are the Remaster's saves
//! renamed and the saves brought moved in, so a save that cannot be written leaves the Remaster's saves as they were.
//!
//! A Remaster save already there is never replaced or lost: the same save (the same record, under whatever number) is
//! left as it is, so a second import changes nothing. Every file not taken is named with its reason. Every run ends on
//! its own: the files are read once and the saves service waits for its writes up to its own deadline.
//!
//! The extras the player unlocked come with the saves. The game keeps them in its options, beside the saves, not in any
//! save: each ending reached sets its bit there (`extras_unlocked |= bit`). The import adds every bit the sources hold
//! to the Remaster's (its settings file's `game.extras_unlocked`) by the same rule, so nothing unlocked is lost and a
//! second import changes nothing. The sources: Version 1's settings file (`settings.shsettings`, in a folder given or
//! given itself), the options a card keeps beside its saves, and a Remaster's own settings file beside its saves (the
//! app folder's layout: `settings.txt` in the folder holding `saves/`). Nothing else of the options is taken. With none
//! of them, nothing changes.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use convert::{card_saves, v1_saves};
use engine::save_files::{self, Saves};
use engine::settings::Settings;
use game::saves::Save;
use game::saves::places::{map_name, place_name};

/// A Version 1 save file's name ends so.
const V1_SUFFIX: &str = ".shsave";
/// The game's extras unlocked in the Remaster's settings file (the game's options as kept: game::settings).
const EXTRAS_KEY: &str = "game.extras_unlocked";
/// A Remaster's app folder: its saves folder's name and its settings file (main.rs).
const SAVES_FOLDER: &str = "saves";
const SETTINGS_FILE: &str = "settings.txt";

/// One save found: its date saved, the record, the bytes to write (a Remaster save's own, else the record's) and where
/// it was found.
struct Found {
    number: u32,
    saved_at: i64,
    save: Save,
    bytes: Vec<u8>,
    from: String,
}

/// What an import did, by save number.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Save files read (a card image is one), and the distinct saves among them.
    pub files: usize,
    pub saves: usize,
    /// Written now.
    pub written: Vec<u32>,
    /// Already in the Remaster's saves, the same record: left as they are.
    pub already_there: Vec<u32>,
    /// Saves given another number than their own, a different save having theirs: each named, with its number now.
    pub renumbered: Vec<String>,
    /// Files and saves not taken (none of the kinds, failing the game's own check, ...), and why.
    pub refused: Vec<String>,
    /// The extras unlocked: none when no source of them was read.
    pub extras: Option<Extras>,
}

/// The extras unlocked (a bit each ending reached): the sources' (`version_1`: every Version 1 settings file's, card's and
/// Remaster settings file's read, added), the Remaster's before and after the import.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Extras {
    pub version_1: u8,
    pub before: u8,
    pub after: u8,
}

/// Imports the saves in `paths` (files and folders, mixed) into the Remaster's saves in `saves_folder`, and the extras
/// unlocked into the Remaster's settings file `settings`.
pub fn import(paths: &[PathBuf], saves_folder: &Path, settings: &Path) -> Result<Report, String> {
    let mut report = Report::default();
    let mut sources = Sources::default();
    for path in paths {
        sources.path(path, &mut report);
    }
    sources.remaster_extras(&mut report);
    let found = sources.found;
    report.saves = found.len();

    // The Remaster's saves as they are (read, then the service let go: a save that takes another number is renamed
    // before anything is written).
    let there: Vec<(u32, i64, Vec<u8>)> = {
        let mut saves = Saves::open(saves_folder);
        saves.settle();
        if !saves.read_done() {
            return Err(format!("{}: the Remaster's saves were not read", saves_folder.display()));
        }
        saves.list().iter().map(|s| (s.number, file_date(&save_files::path(saves_folder, s.number)), s.bytes.clone())).collect()
    };
    let records: Vec<Option<Save>> = there.iter().map(|(_, _, bytes)| Save::from_bytes(bytes).ok()).collect();

    // The one list: the Remaster's saves, then each save brought that is not one of them (the same record).
    let mut list: Vec<(u32, i64, Who)> = there.iter().enumerate().map(|(i, t)| (t.0, t.1, Who::There(i))).collect();
    let mut same = Vec::new();
    for (i, f) in found.iter().enumerate() {
        match (0..there.len()).find(|&t| there[t].2 == f.bytes || records[t].as_ref() == Some(&f.save)) {
            Some(t) => same.push(t),
            None => list.push((f.number, f.saved_at, Who::Brought(i))),
        }
    }
    let numbers = numbered(&mut list)?;

    let mut now = vec![0; there.len()];
    let mut renamed = Vec::new();
    let mut brought = Vec::new();
    for (&(number, _, who), &n) in list.iter().zip(&numbers) {
        match who {
            Who::There(t) => {
                now[t] = n;
                if n != number {
                    report.renumbered.push(format!("the Remaster's save {number}: now save {n} (a save brought in stands before it)"));
                    renamed.push((number, n));
                }
            }
            Who::Brought(f) => {
                if n != number {
                    report.renumbered.push(format!("save {number} from {}: another save has the number: brought in as save {n}", found[f].from));
                }
                brought.push((n, &found[f]));
            }
        }
    }
    // The saves brought written first, whole and dated, in a folder of their own beside the Remaster's: nothing of the
    // Remaster's is renamed before every one of them is safely written (S130). Then the renames and the saves brought
    // moved in, each a rename on the same disk; a failure there puts every name back as it was. (With no save brought,
    // no save of the Remaster's takes another number.)
    if !brought.is_empty() {
        let staging = beside(saves_folder, "bringing");
        let _ = std::fs::remove_dir_all(&staging);
        let done = stage(&staging, &brought).and_then(|()| put_in(saves_folder, &staging, &renamed, &brought));
        let _ = std::fs::remove_dir_all(&staging);
        done?;
    }
    report.written = brought.iter().map(|&(n, _)| n).collect();
    report.already_there = same.into_iter().map(|t| now[t]).collect();
    report.already_there.sort_unstable();
    report.already_there.dedup();
    if let Some(found) = sources.extras {
        report.extras = Some(carry_extras(found, settings)?);
    }
    Ok(report)
}

/// A folder beside `folder`: its name, `.<what>-` and this process's number.
fn beside(folder: &Path, what: &str) -> PathBuf {
    let name = folder.file_name().map_or_else(|| SAVES_FOLDER.into(), |n| n.to_string_lossy().into_owned());
    folder.with_file_name(format!("{name}.{what}-{}", std::process::id()))
}

/// The saves brought written into `staging` (a new folder) through the engine's saves service, each under its number,
/// checked and given its date saved.
fn stage(staging: &Path, brought: &[(u32, &Found)]) -> Result<(), String> {
    let mut saves = Saves::open(staging);
    saves.settle();
    for (n, f) in brought {
        saves.write(*n, f.bytes.clone());
    }
    saves.settle();
    for (n, f) in brought {
        if !saves.list().iter().any(|s| s.number == *n && s.bytes == f.bytes) {
            return Err(format!("save {n} (from {}) was not written", f.from));
        }
        let date = UNIX_EPOCH + Duration::from_secs(f.saved_at.max(0) as u64);
        let path = save_files::path(staging, *n);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_modified(date))
            .map_err(|e| format!("{}: its date saved: {e}", path.display()))?;
    }
    Ok(())
}

/// The Remaster's saves that take another number renamed (`renamed`: old and new numbers, in the count's order; done
/// the highest first, so each new number is free by then), then the saves brought moved in from `staging`, never over
/// a file there. Any failure puts every name back as it was (the saves moved in taken out again) and says why.
fn put_in(saves_folder: &Path, staging: &Path, renamed: &[(u32, u32)], brought: &[(u32, &Found)]) -> Result<(), String> {
    let mut names: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut moved: Vec<PathBuf> = Vec::new();
    let mut step = || -> Result<(), String> {
        std::fs::create_dir_all(saves_folder).map_err(|e| format!("{}: {e}", saves_folder.display()))?;
        for &(old, new) in renamed.iter().rev() {
            let (from, to) = (save_files::path(saves_folder, old), save_files::path(saves_folder, new));
            if to.exists() {
                return Err(format!("{}: in the way of save {old}'s new number: nothing brought in", to.display()));
            }
            std::fs::rename(&from, &to).map_err(|e| format!("{}: to save {new}: {e}", from.display()))?;
            names.push((from, to));
        }
        for (n, f) in brought {
            let (from, to) = (save_files::path(staging, *n), save_files::path(saves_folder, *n));
            if to.exists() {
                return Err(format!("save {n} is there already: {} not written over it", f.from));
            }
            std::fs::rename(&from, &to).map_err(|e| format!("save {n} (from {}): {e}", f.from))?;
            moved.push(to);
        }
        Ok(())
    };
    let done = step();
    if done.is_err() {
        for p in moved.iter().rev() {
            let _ = std::fs::remove_file(p);
        }
        for (from, to) in names.iter().rev() {
            let _ = std::fs::rename(to, from);
        }
    }
    if let Ok(dir) = std::fs::File::open(saves_folder) {
        let _ = dir.sync_all();
    }
    done
}

/// A save in the one list: the Remaster's own (its place among them), or one brought (its place among those found).
#[derive(Clone, Copy)]
enum Who {
    There(usize),
    Brought(usize),
}

/// The list (each save's number, date saved and which it is) put in the count's order, two saves of one number side by
/// side, the older by its date saved first (then the Remaster's own, then as found); and each save's number in that
/// order: its own where that stands above the save before it, else the next one. With no number shared, every number
/// is its own.
fn numbered(list: &mut [(u32, i64, Who)]) -> Result<Vec<u32>, String> {
    list.sort_by_key(|&(number, saved_at, _)| (number, saved_at));
    let mut numbers = Vec::with_capacity(list.len());
    let mut before: Option<u32> = None;
    for &(number, _, _) in list.iter() {
        let n = match before {
            None => number,
            Some(b) => number.max(b.checked_add(1).ok_or("no save number left above the highest")?),
        };
        numbers.push(n);
        before = Some(n);
    }
    Ok(numbers)
}

/// The date the file at `path` was last written, in seconds (0: not known).
fn file_date(path: &Path) -> i64 {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

/// The sources' extras added to the Remaster's by the game's rule (each bit set stays set): written into its settings
/// file, that key alone, when it adds any.
fn carry_extras(found: u8, settings: &Path) -> Result<Extras, String> {
    let mut s = Settings::open(settings);
    let before = s.get(EXTRAS_KEY).and_then(|v| v.parse().ok()).unwrap_or(0);
    let after = before | found;
    if after != before {
        s.keep_all(&[(EXTRAS_KEY, &after.to_string())]).map_err(|e| format!("{}: the extras unlocked: {e}", settings.display()))?;
    }
    Ok(Extras { version_1: found, before, after })
}

/// What the sources hold so far: every distinct save, as found (copies of one save are one, the oldest copy's date
/// kept), the extras unlocked, and the folders Remaster saves were found in.
#[derive(Default)]
struct Sources {
    found: Vec<Found>,
    extras: Option<u8>,
    remaster_folders: BTreeSet<PathBuf>,
}

/// What a file is, by its name and length (its contents decide among the card's formats).
enum Kind {
    V1Options,
    V1,
    Remaster(u32),
    Card,
}

impl Sources {
    /// A path given: a folder's own files, in name order (hidden ones and other kinds left), or the file itself.
    fn path(&mut self, path: &Path, report: &mut Report) {
        let meta = match std::fs::metadata(path) {
            Ok(m) => m,
            Err(e) => return report.refused.push(format!("{}: {e}", path.display())),
        };
        if !meta.is_dir() {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            return self.file(path, &name, meta.len(), true, report);
        }
        let entries = match std::fs::read_dir(path) {
            Ok(entries) => entries,
            Err(e) => return report.refused.push(format!("{}: {e}", path.display())),
        };
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .filter(|n| !n.starts_with('.'))
            .collect();
        names.sort();
        for name in names {
            let file = path.join(&name);
            if let Some(m) = std::fs::metadata(&file).ok().filter(|m| m.is_file()) {
                self.file(&file, &name, m.len(), false, report);
            }
        }
    }

    /// One file: read when its name or length says it may hold saves (one given that may not is named).
    fn file(&mut self, path: &Path, name: &str, len: u64, given: bool, report: &mut Report) {
        let kind = if name == v1_saves::SETTINGS_FILE {
            Kind::V1Options
        } else if name.ends_with(V1_SUFFIX) {
            Kind::V1
        } else if let Some(number) = remaster_number(name) {
            Kind::Remaster(number)
        } else if card_saves::could_be(len) {
            Kind::Card
        } else {
            if given {
                report.refused.push(format!("{}: not a save the import knows ({len} bytes)", path.display()));
            }
            return;
        };
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => return report.refused.push(format!("{}: {e}", path.display())),
        };
        let shown = path.display().to_string();
        match kind {
            Kind::V1Options => match v1_saves::read_options(&bytes) {
                Ok(o) => *self.extras.get_or_insert(0) |= o.extras_unlocked,
                Err(e) => report.refused.push(format!("{shown}: {e}")),
            },
            Kind::V1 => {
                report.files += 1;
                match v1_saves::read(&bytes) {
                    Ok(v) => self.record(v.number, v.saved_at, v.save, shown, report),
                    Err(e) => report.refused.push(format!("{shown}: {e}")),
                }
            }
            Kind::Remaster(number) => {
                report.files += 1;
                match Save::from_bytes(&bytes) {
                    Ok(save) => {
                        self.add(Found { number, saved_at: file_date(path), save, bytes, from: shown });
                        if let Some(folder) = path.parent() {
                            self.remaster_folders.insert(folder.to_path_buf());
                        }
                    }
                    Err(e) => report.refused.push(format!("{shown}: not a Remaster save the game can load: {e}")),
                }
            }
            Kind::Card => match card_saves::read(name, &bytes) {
                None if given => report.refused.push(format!("{shown}: not a save the import knows ({len} bytes)")),
                None => {}
                // (Another game's card or save in a folder: one of the folder's other files.)
                Some(card) if card.none_of_the_game && !given => {}
                Some(card) => {
                    report.files += 1;
                    if let Some(bits) = card.extras_unlocked {
                        *self.extras.get_or_insert(0) |= bits;
                    }
                    report.refused.extend(card.refused.iter().map(|e| format!("{shown} ({}): {e}", card.kind)));
                    let date = file_date(path);
                    for s in card.saves {
                        self.record(s.number, date, s.save, format!("{shown} ({}, {})", card.kind, s.at), report);
                    }
                }
            },
        }
    }

    /// A save read from Version 1's file or a card: its number a count of saves made, the record's bytes to write.
    fn record(&mut self, number: i32, saved_at: i64, save: Save, from: String, report: &mut Report) {
        let Some(number) = u32::try_from(number).ok().filter(|&n| n > 0) else {
            return report.refused.push(format!("{from}: save number {number}, not a count of saves made"));
        };
        let bytes = match save.to_bytes() {
            Ok(bytes) => bytes,
            Err(e) => return report.refused.push(format!("{from}: the record to its bytes: {e}")),
        };
        self.add(Found { number, saved_at, save, bytes, from });
    }

    /// One save found: copies of one save (the same record) are one, the oldest copy's date kept (every date a file
    /// gives is the save's own or later: a card image's last write, a copied file's; the oldest is nearest the
    /// save's); a different save is its own, whatever its number.
    fn add(&mut self, this: Found) {
        match self.found.iter_mut().find(|had| had.save == this.save) {
            Some(had) => had.saved_at = had.saved_at.min(this.saved_at),
            None => self.found.push(this),
        }
    }

    /// The extras unlocked in the settings file of each Remaster app folder whose saves were found (the folder holding
    /// a `saves` folder, the app folder's layout).
    fn remaster_extras(&mut self, report: &mut Report) {
        for folder in &self.remaster_folders {
            let Some(app) = folder.parent().filter(|_| folder.file_name().is_some_and(|n| n == SAVES_FOLDER)) else { continue };
            let path = app.join(SETTINGS_FILE);
            let Some(text) = Settings::open(&path).get(EXTRAS_KEY).map(str::to_string) else { continue };
            match text.parse::<u8>() {
                Ok(bits) => *self.extras.get_or_insert(0) |= bits,
                Err(_) => report.refused.push(format!("{}: {EXTRAS_KEY}={text}: not the game's extras", path.display())),
            }
        }
    }
}

/// A Remaster save's number from its file's name (`save-<number>.save`, as the saves service names it).
pub(crate) fn remaster_number(name: &str) -> Option<u32> {
    let digits = name.strip_prefix("save-")?.strip_suffix(".save")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// One line for each save in the Remaster's saves, in number order: its number, where it was saved (the save
/// screen's place and the map), the story's progress (the story flags set), the play time, the saves made, the
/// difficulty and the date saved.
pub fn list(saves_folder: &Path) -> Result<Vec<String>, String> {
    let mut saves = Saves::open(saves_folder);
    saves.settle();
    if !saves.read_done() {
        return Err(format!("{}: the Remaster's saves were not read", saves_folder.display()));
    }
    Ok(saves.list().iter().map(|s| line(saves_folder, s.number, &s.bytes)).collect())
}

fn line(saves_folder: &Path, number: u32, bytes: &[u8]) -> String {
    let save = match Save::from_bytes(bytes) {
        Ok(save) => save,
        Err(e) => return format!("save {number:>3}  not readable: {e}"),
    };
    let seconds = (save.play_time >> 12) as u64 + 290 * 3600 * save.play_time_laps as u64;
    let time = format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60);
    let difficulty = match save.difficulty {
        -1 => "easy".to_string(),
        0 => "normal".to_string(),
        1 => "hard".to_string(),
        d => format!("difficulty {d}"),
    };
    let flags = save.story_flags.iter().filter(|&&set| set).count();
    let date = std::fs::metadata(save_files::path(saves_folder, number))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or_else(|| "date unknown".to_string(), |d| date_text(d.as_secs() as i64));
    let next_fear = if save.next_fear { "  Next Fear" } else { "" };
    format!(
        "save {number:>3}  {:<13} {}  story flags {flags:>3}  play time {time:>9}  saves made {:>3}  {difficulty}  saved {date}{next_fear}",
        place_name(save.location),
        map_name(save.map),
        save.stats.saves_made,
    )
}

/// A date as `2026-10-31 18:51 UTC`.
fn date_text(seconds: i64) -> String {
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Days since 1970-01-01 to the civil date (the proleptic Gregorian calendar, eras of 400 years).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}-{day:02} {:02}:{:02} UTC", rest / 3600, rest / 60 % 60)
}

/// The report as lines for the player.
pub fn report_lines(r: &Report, saves_folder: &Path) -> Vec<String> {
    let mut lines = vec![format!(
        "{} save files read, {} distinct saves: {} written to {}, {} already there",
        r.files,
        r.saves,
        r.written.len(),
        saves_folder.display(),
        r.already_there.len()
    )];
    lines.extend(r.renumbered.iter().cloned());
    lines.extend(r.refused.iter().map(|e| format!("not imported: {e}")));
    lines.push(match &r.extras {
        None => format!(
            "the extras unlocked: none read (no Version 1 {}, card options or Remaster {SETTINGS_FILE} with the saves): nothing changed",
            v1_saves::SETTINGS_FILE
        ),
        Some(e) if e.after == e.before => {
            format!("the extras unlocked: the saves' {:#07b}, the Remaster's {:#07b} already holds them", e.version_1, e.before)
        }
        Some(e) => format!("the extras unlocked: the saves' {:#07b} added: the Remaster's {:#07b} now {:#07b}", e.version_1, e.before, e.after),
    });
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use convert::v1_saves::V1Save;

    fn temp(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("app-saves-import-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A game's save at place `location` on map `map`, with `flags` story flags set and `seconds` played.
    fn save(location: i8, map: i32, flags: usize, seconds: u32) -> Save {
        let mut s = Save {
            map,
            room: 2,
            location,
            items: vec![Default::default(); 40],
            enemy_states: vec![u32::MAX; 45],
            play_time: seconds << 12,
            // As a Version 1 save holds them: 52 words of story flags.
            story_flags: vec![false; 52 * 32],
            ..Default::default()
        };
        for f in 0..flags {
            s.set_story_flag(f as i32 * 3);
        }
        s.stats.saves_made = location as i16;
        s
    }

    fn put(dir: &Path, name: &str, number: i32, saved_at: i64, s: &Save) {
        let v = V1Save { number, saved_at, save: s.clone() };
        std::fs::write(dir.join(name), v1_saves::file_bytes(&v).unwrap()).unwrap();
    }

    /// Two folders as the owner's: the newer holds all the older's saves and more, one save also copied under another
    /// name, and one file that is not a save.
    fn owners_folders(root: &Path) -> (Vec<PathBuf>, Vec<(u32, Save, i64)>) {
        let (old, new) = (root.join("old"), root.join("new"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        let saves = vec![
            (1, save(1, 1, 5, 600), 1_761_000_000),
            (2, save(4, 15, 40, 7_200), 1_761_100_000),
            (3, save(20, 35, 300, 40_000), 1_762_000_000),
        ];
        for (n, s, at) in &saves[..2] {
            put(&old, &format!("save-{n:04}.shsave"), *n as i32, *at, s);
        }
        for (n, s, at) in &saves {
            put(&new, &format!("save-{n:04}.shsave"), *n as i32, *at, s);
        }
        put(&new, "copy of save-0002.shsave", 2, 1_761_100_000, &saves[1].1);
        std::fs::write(new.join("broken.shsave"), b"not a save").unwrap();
        (vec![old, new], saves)
    }

    /// The import: the distinct saves written in the player's order, as the game's save list shows them (the
    /// newest the highest), each the same record as read, with its date saved; a second import changes nothing.
    #[test]
    fn imported_saves_are_in_the_save_list_and_a_second_import_changes_nothing() {
        let root = temp("import");
        let (folders, saves) = owners_folders(&root);
        let dest = root.join("app").join("saves");

        let r = import(&folders, &dest, &root.join("settings.txt")).unwrap();
        assert_eq!((r.files, r.saves), (7, 3), "{r:?}");
        assert_eq!(r.written, vec![1, 2, 3]);
        assert!(r.already_there.is_empty() && r.renumbered.is_empty());
        assert_eq!(r.refused.len(), 1);

        let mut service = Saves::open(&dest);
        service.settle();
        let numbers: Vec<u32> = service.list().iter().map(|s| s.number).collect();
        assert_eq!(numbers, vec![1, 2, 3]);
        for ((n, s, at), file) in saves.iter().zip(service.list()) {
            assert!(Save::from_bytes(&file.bytes).unwrap() == *s, "save {n}: the same record");
            let date = std::fs::metadata(save_files::path(&dest, *n)).unwrap().modified().unwrap();
            assert_eq!(date, UNIX_EPOCH + Duration::from_secs(*at as u64), "save {n}: its date saved");
        }
        drop(service);

        let before: Vec<_> = (1..=3).map(|n| std::fs::read(save_files::path(&dest, n)).unwrap()).collect();
        let again = import(&folders, &dest, &root.join("settings.txt")).unwrap();
        assert!(again.written.is_empty(), "{again:?}");
        assert_eq!(again.already_there, vec![1, 2, 3]);
        let after: Vec<_> = (1..=3).map(|n| std::fs::read(save_files::path(&dest, n)).unwrap()).collect();
        assert_eq!(before, after);
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 3, "nothing else written");

        let lines = list(&dest).unwrap();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("Cafe") && lines[0].contains("map0_s01") && lines[0].contains("0:10:00"), "{}", lines[0]);
        assert!(lines[1].contains("Infirmary") && lines[1].contains("map3_s00") && lines[1].contains("story flags  40"));
        assert!(lines[2].contains("Lighthouse") && lines[2].contains("map6_s02") && lines[2].contains("2025-11-01"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The sources are read only: every file there is as it was.
    #[test]
    fn the_sources_are_left_as_they_were() {
        let root = temp("sources");
        let (folders, _) = owners_folders(&root);
        let snapshot = |dir: &Path| {
            let mut all: Vec<_> = std::fs::read_dir(dir)
                .unwrap()
                .map(|e| {
                    let e = e.unwrap();
                    (e.file_name(), std::fs::read(e.path()).unwrap(), e.metadata().unwrap().modified().unwrap())
                })
                .collect();
            all.sort();
            all
        };
        let before: Vec<_> = folders.iter().map(|d| snapshot(d)).collect();
        import(&folders, &root.join("saves"), &root.join("settings.txt")).unwrap();
        let after: Vec<_> = folders.iter().map(|d| snapshot(d)).collect();
        assert_eq!(before, after);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Nothing is replaced or left out: a different Remaster save under a number brought, and two different saves under
    /// one number in the folders, all stay, in the count's order, the older by its date saved first, each one given
    /// another number named.
    #[test]
    fn two_saves_of_one_number_both_stay_and_are_named() {
        let root = temp("both-stay");
        let (folders, _) = owners_folders(&root);
        let dest = root.join("saves");
        let mut own = Saves::open(&dest);
        own.settle();
        own.write(2, save(9, 14, 1, 1).to_bytes().unwrap());
        own.settle();
        drop(own);
        let own_bytes = std::fs::read(save_files::path(&dest, 2)).unwrap();
        let newer = root.join("newer");
        std::fs::create_dir_all(&newer).unwrap();
        put(&newer, "save-0003.shsave", 3, 1_763_000_000, &save(21, 36, 301, 40_100));
        let mut all = folders.clone();
        all.insert(0, newer);

        let r = import(&all, &dest, &root.join("settings.txt")).unwrap();
        assert_eq!(r.written, vec![1, 2, 4, 5], "{r:?}");
        assert_eq!(places(&dest), [(1, 1), (2, 4), (3, 9), (4, 20), (5, 21)], "the Remaster's own save after the older save 2, the newer save 3 last");
        assert_eq!(std::fs::read(save_files::path(&dest, 3)).unwrap(), own_bytes, "the Remaster's own save, byte for byte");
        assert_eq!(r.renumbered.len(), 3, "{r:?}");
        assert!(r.renumbered[0].contains("the Remaster's save 2: now save 3"), "{}", r.renumbered[0]);
        assert!(r.renumbered[1].contains("save 3 from") && r.renumbered[1].contains("brought in as save 4"), "{}", r.renumbered[1]);
        assert!(r.renumbered[2].contains("newer") && r.renumbered[2].contains("brought in as save 5"), "{}", r.renumbered[2]);
        assert!(report_lines(&r, &dest).iter().any(|l| l.contains("now save 3")));
        let again = import(&all, &dest, &root.join("settings.txt")).unwrap();
        assert!(again.written.is_empty() && again.renumbered.is_empty(), "{again:?}");
        assert_eq!(again.already_there, vec![1, 2, 4, 5]);
        assert_eq!(places(&dest), [(1, 1), (2, 4), (3, 9), (4, 20), (5, 21)]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The count's order and the numbers it gives: with no number shared every number is its own (gaps stay); two
    /// saves of one number stand side by side, the older first, and only the saves after them that would not stand
    /// above move up.
    #[test]
    fn the_counts_order() {
        let numbers = |saves: &[(u32, i64)]| {
            let mut list: Vec<(u32, i64, Who)> = saves.iter().enumerate().map(|(i, &(n, at))| (n, at, Who::Brought(i))).collect();
            let numbers = numbered(&mut list).unwrap();
            list.iter().zip(numbers).map(|(&(n, at, _), now)| (n, at, now)).collect::<Vec<_>>()
        };
        assert_eq!(numbers(&[(7, 0), (2, 9), (40, 5)]), [(2, 9, 2), (7, 0, 7), (40, 5, 40)], "none shared: as they were");
        assert_eq!(numbers(&[(1, 50), (1, 10), (2, 50), (5, 50), (2, 10)]), [(1, 10, 1), (1, 50, 2), (2, 10, 3), (2, 50, 4), (5, 50, 5)]);
        assert_eq!(numbers(&[(0, 1)]), [(0, 1, 0)]);
        assert!(numbered(&mut [(u32::MAX, 0, Who::There(0)), (u32::MAX, 1, Who::There(1))]).is_err());
    }

    /// Version 1's settings file with `extras` unlocked (the brightness 5), its footer as the game writes it.
    fn put_settings(dir: &Path, extras: u8) {
        let mut c = [0u8; 128];
        c[0x22] = 5;
        c[0x27] = extras;
        c[126..].copy_from_slice(&[0xDC, 0xDC]);
        let x = c.iter().fold(0, |x, b| x ^ b);
        c[124] = x;
        c[125] = x;
        let mut f = b"SH1-CONF".to_vec();
        f.extend_from_slice(&1u16.to_le_bytes());
        f.extend_from_slice(&[0; 6]);
        f.extend_from_slice(&c);
        std::fs::write(dir.join(v1_saves::SETTINGS_FILE), f).unwrap();
    }

    /// The extras: every Version 1 settings file's bits added to the Remaster's, that key alone written (the other
    /// lines and options as they were); a second import changes nothing; with no Version 1 settings file, nothing.
    #[test]
    fn the_extras_unlocked_come_with_the_saves() {
        let root = temp("extras");
        let (folders, _) = owners_folders(&root);
        let settings = root.join("settings.txt");
        let none = import(&folders, &root.join("saves"), &settings).unwrap();
        assert_eq!(none.extras, None);
        assert!(!settings.exists(), "nothing written");
        assert!(report_lines(&none, &root).last().unwrap().contains("nothing changed"));

        put_settings(&folders[0], 0b0100);
        put_settings(&folders[1], 0b1000);
        let text = "fullscreen=on\ngame.brightness=3\ngame.extras_unlocked=1\ngame.tips_seen=0\n";
        std::fs::write(&settings, text).unwrap();
        let r = import(&folders, &root.join("saves"), &settings).unwrap();
        assert_eq!(r.extras, Some(Extras { version_1: 0b1100, before: 1, after: 0b1101 }));
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), text.replace("extras_unlocked=1", "extras_unlocked=13"));
        let again = import(&folders, &root.join("saves"), &settings).unwrap();
        assert_eq!(again.extras, Some(Extras { version_1: 0b1100, before: 0b1101, after: 0b1101 }));
        assert!(report_lines(&again, &root).last().unwrap().contains("already holds"));

        std::fs::write(folders[1].join(v1_saves::SETTINGS_FILE), b"damaged").unwrap();
        let fresh = root.join("fresh.txt");
        let r = import(&folders, &root.join("saves"), &fresh).unwrap();
        assert_eq!(r.extras, Some(Extras { version_1: 0b0100, before: 0, after: 0b0100 }));
        assert!(r.refused.iter().any(|e| e.contains("settings.shsettings")), "{r:?}");
        assert_eq!(std::fs::read_to_string(&fresh).unwrap(), "game.extras_unlocked=4\n");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn dated(path: &Path, seconds: u64) {
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds)).unwrap();
    }

    /// Every kind at once, files and folders mixed: Version 1's folder, a card image given itself, an emulator's folder
    /// (a card's single save with its directory frame, another game's card, files of other kinds), a Remaster app
    /// folder's saves, a file of no kind and a path that is not there. Every save comes in once (a card's copy of a
    /// Version 1 save is that save), a Remaster save byte for byte, a card's dated by its file; what is not taken is
    /// named (the folder's other files, another game's card among them, left without a word); every source's extras
    /// added; a second import changes nothing and the sources are as they were.
    #[test]
    fn every_kind_of_save_comes_in() {
        let root = temp("kinds");
        let (folders, saves) = owners_folders(&root);
        let v1 = |n: i32, s: &Save| V1Save { number: n, saved_at: 0, save: s.clone() };

        let first = card_saves::game_file_bytes(&[v1(2, &saves[1].1), v1(3, &saves[2].1), v1(5, &save(5, 16, 50, 9_000))], 0b0001).unwrap();
        let second = card_saves::game_file_bytes(&[v1(6, &save(6, 17, 60, 9_500))], 0b0010).unwrap();
        let card = root.join("Silent Hill (USA).srm");
        let image = card_saves::card_image_bytes(&[(&card_saves::game_file_name(0), &first), (&card_saves::game_file_name(1), &second)]);
        std::fs::write(&card, image.unwrap()).unwrap();
        dated(&card, 1_763_500_000);

        let emulator = root.join("emulator");
        std::fs::create_dir_all(&emulator).unwrap();
        let mut single = vec![0u8; 128];
        single[0] = 0x51;
        single[4..8].copy_from_slice(&8192u32.to_le_bytes());
        single[10..30].copy_from_slice(card_saves::game_file_name(4).as_bytes());
        single.extend_from_slice(&card_saves::game_file_bytes(&[v1(8, &save(8, 18, 70, 10_000))], 0).unwrap());
        std::fs::write(emulator.join("save8.mcs"), single).unwrap();
        let other_game = card_saves::card_image_bytes(&[("another game", &[1u8; 8192])]).unwrap();
        std::fs::write(emulator.join("other.mcd"), other_game).unwrap();
        std::fs::write(emulator.join("notes.txt"), "not a save").unwrap();
        std::fs::write(emulator.join(".DS_Store"), [0u8; 8192]).unwrap();

        let app = root.join("Remaster");
        let theirs = app.join("saves");
        std::fs::create_dir_all(&theirs).unwrap();
        let remaster = [(9, save(9, 19, 80, 11_000)), (10, save(10, 20, 90, 12_000))];
        for (n, s) in &remaster {
            let path = save_files::path(&theirs, *n);
            std::fs::write(&path, s.to_bytes().unwrap()).unwrap();
            dated(&path, 1_764_000_000 + *n as u64);
        }
        std::fs::write(app.join("settings.txt"), "fullscreen=on\ngame.extras_unlocked=4\n").unwrap();
        std::fs::write(root.join("readme.txt"), "hello").unwrap();

        let paths = vec![folders[1].clone(), card.clone(), emulator.clone(), theirs.clone(), root.join("readme.txt"), root.join("missing")];
        let snapshot = || {
            let mut all = Vec::new();
            for dir in [&folders[1], &emulator, &theirs, &app, &root] {
                for e in std::fs::read_dir(dir).unwrap() {
                    let e = e.unwrap();
                    if e.metadata().unwrap().is_file() {
                        all.push((e.path(), std::fs::read(e.path()).unwrap(), e.metadata().unwrap().modified().unwrap()));
                    }
                }
            }
            all.sort();
            all
        };
        let before = snapshot();
        let dest = root.join("dest").join("saves");
        let settings = root.join("dest").join("settings.txt");

        let r = import(&paths, &dest, &settings).unwrap();
        assert_eq!(r.written, vec![1, 2, 3, 5, 6, 8, 9, 10], "{r:?}");
        assert_eq!((r.files, r.saves), (9, 8), "{r:?}");
        assert!(r.renumbered.is_empty(), "{r:?}");
        assert_eq!(r.refused.len(), 3, "{:#?}", r.refused);
        for (refused, says) in r.refused.iter().zip(["broken.shsave", "readme.txt", "missing"]) {
            assert!(refused.contains(says), "{refused}");
        }
        assert_eq!(r.extras, Some(Extras { version_1: 0b0111, before: 0, after: 0b0111 }));
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "game.extras_unlocked=7\n");

        let path = |n| save_files::path(&dest, n);
        let date = |n| std::fs::metadata(path(n)).unwrap().modified().unwrap();
        assert_eq!(std::fs::read(path(9)).unwrap(), std::fs::read(save_files::path(&theirs, 9)).unwrap(), "a Remaster save as it was");
        assert_eq!(date(9), UNIX_EPOCH + Duration::from_secs(1_764_000_009));
        assert_eq!(date(5), UNIX_EPOCH + Duration::from_secs(1_763_500_000), "a card's save: the card's date");
        assert_eq!(date(1), UNIX_EPOCH + Duration::from_secs(1_761_000_000), "a Version 1 save: its own date");
        assert_eq!(date(2), UNIX_EPOCH + Duration::from_secs(1_761_100_000), "a save on the card too: its oldest copy's date");
        assert_eq!(Save::from_bytes(&std::fs::read(path(8)).unwrap()).unwrap().location, 8, "the single save's");
        assert!(Save::from_bytes(&std::fs::read(path(3)).unwrap()).unwrap() == saves[2].1);

        let files: Vec<_> = r.written.iter().map(|&n| std::fs::read(path(n)).unwrap()).collect();
        let again = import(&paths, &dest, &settings).unwrap();
        assert!(again.written.is_empty(), "{again:?}");
        assert_eq!(again.already_there, r.written);
        assert_eq!(again.extras, Some(Extras { version_1: 0b0111, before: 0b0111, after: 0b0111 }));
        assert_eq!(files, r.written.iter().map(|&n| std::fs::read(path(n)).unwrap()).collect::<Vec<_>>());
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 8, "nothing else written");
        assert_eq!(before, snapshot(), "the sources as they were");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A memory card's image at `path` holding `saves` under the numbers 1, 2, ... (a card used alone counts its saves
    /// from 1), last written at `seconds`.
    fn put_card(path: &Path, saves: &[Save], seconds: u64) {
        let kept: Vec<V1Save> = saves.iter().enumerate().map(|(i, s)| V1Save { number: i as i32 + 1, saved_at: 0, save: s.clone() }).collect();
        let file = card_saves::game_file_bytes(&kept, 0).unwrap();
        std::fs::write(path, card_saves::card_image_bytes(&[(&card_saves::game_file_name(0), &file)]).unwrap()).unwrap();
        dated(path, seconds);
    }

    /// The records in the Remaster's saves, in the list's order, each by the place it was saved at.
    fn places(dest: &Path) -> Vec<(u32, i8)> {
        let mut service = Saves::open(dest);
        service.settle();
        service.list().iter().map(|s| (s.number, Save::from_bytes(&s.bytes).unwrap().location)).collect()
    }

    /// Two memory cards never in the console together both count their saves from 1. Every save of both comes in (the
    /// console shows every save on both cards): each card's saves in their order, two saves of one number side by side,
    /// the older card's first, the newest still the save with the highest count; a second import changes nothing.
    #[test]
    fn cards_that_share_save_numbers_both_come_in() {
        let root = temp("two-cards");
        let (older, newer) = (root.join("older.mcd"), root.join("newer.mcr"));
        put_card(&older, &[save(1, 15, 1, 100), save(2, 15, 2, 200), save(3, 15, 3, 300), save(4, 15, 4, 400)], 1_700_000_000);
        put_card(&newer, &[save(11, 15, 5, 150), save(12, 15, 6, 250)], 1_760_000_000);
        let dest = root.join("app").join("saves");
        let settings = root.join("app").join("settings.txt");

        let r = import(&[newer.clone(), older.clone()], &dest, &settings).unwrap();
        for l in report_lines(&r, &dest) {
            eprintln!("{l}");
        }
        assert_eq!((r.files, r.saves), (2, 6), "{r:?}");
        assert_eq!(r.written.len(), 6, "every save of both cards comes in: {r:?}");
        assert_eq!(places(&dest), [(1, 1), (2, 11), (3, 2), (4, 12), (5, 3), (6, 4)]);
        let date = |n| std::fs::metadata(save_files::path(&dest, n)).unwrap().modified().unwrap();
        assert_eq!(date(1), UNIX_EPOCH + Duration::from_secs(1_700_000_000), "the older card's date");
        assert_eq!(date(2), UNIX_EPOCH + Duration::from_secs(1_760_000_000), "the newer card's date");
        let (_, words, any) = crate::first_open::saves_words(&r, false);
        assert!(any && words.starts_with("6 saves brought in."), "{words}");

        let before: Vec<_> = (1..=6).map(|n| (std::fs::read(save_files::path(&dest, n)).unwrap(), date(n))).collect();
        for again in [vec![older.clone(), newer.clone()], vec![older.clone()], vec![newer.clone()]] {
            let again = import(&again, &dest, &settings).unwrap();
            assert!(again.written.is_empty(), "{again:?}");
            assert_eq!(places(&dest), [(1, 1), (2, 11), (3, 2), (4, 12), (5, 3), (6, 4)]);
        }
        assert_eq!(before, (1..=6).map(|n| (std::fs::read(save_files::path(&dest, n)).unwrap(), date(n))).collect::<Vec<_>>());
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 6, "nothing else written");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Files picked one by one at the first open's saves question come in as the command line brings the same files:
    /// two cards of one name from two folders both come in (O51, S75, F83), each save dated by its own card (S125), the
    /// words name the player's own file, and a Remaster's save files bring the extras of the settings.txt beside their
    /// saves folder (O52).
    #[test]
    fn files_picked_one_by_one_come_in_as_the_command_line_brings_them() {
        let root = temp("picked");
        let (a, b) = (root.join("Beetle").join("card.mcd"), root.join("SwanStation").join("card.mcd"));
        std::fs::create_dir_all(a.parent().unwrap()).unwrap();
        std::fs::create_dir_all(b.parent().unwrap()).unwrap();
        put_card(&a, &[save(1, 15, 1, 100), save(2, 15, 2, 200)], 1_700_000_000);
        put_card(&b, &[save(11, 15, 5, 150)], 1_760_000_000);
        let app = root.join("app");
        let r = crate::first_open::bring_in(&[a.clone(), b.clone()], &app).unwrap();
        assert_eq!((r.files, r.written.len()), (2, 3), "both cards' saves: {r:?}");
        assert_eq!(places(&app.join("saves")), [(1, 1), (2, 11), (3, 2)]);
        let date = |n| std::fs::metadata(save_files::path(&app.join("saves"), n)).unwrap().modified().unwrap();
        assert_eq!(date(1), UNIX_EPOCH + Duration::from_secs(1_700_000_000), "the card's own date");
        assert_eq!(date(2), UNIX_EPOCH + Duration::from_secs(1_760_000_000), "the other card's own date");
        assert!(r.renumbered.iter().all(|l| l.contains("SwanStation") || l.contains("Beetle")), "the player's own files named: {r:?}");

        let old = root.join("old Remaster");
        std::fs::create_dir_all(old.join("saves")).unwrap();
        let file = save_files::path(&old.join("saves"), 1);
        std::fs::write(&file, save(30, 20, 9, 900).to_bytes().unwrap()).unwrap();
        std::fs::write(old.join("settings.txt"), "fullscreen=on\ngame.extras_unlocked=4\n").unwrap();
        let fresh = root.join("fresh app");
        let r = crate::first_open::bring_in(&[file], &fresh).unwrap();
        assert_eq!(r.written, vec![1], "{r:?}");
        assert_eq!(r.extras, Some(Extras { version_1: 4, before: 0, after: 4 }), "the extras beside the saves folder");
        assert_eq!(std::fs::read_to_string(fresh.join("settings.txt")).unwrap(), "game.extras_unlocked=4\n");
        let left: Vec<_> = std::fs::read_dir(&fresh).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left.len(), 2, "the saves and settings.txt alone: {left:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A card brought to a Remaster that has saves of its own under the card's numbers (the player skipped the saves
    /// question, played, then brought the card): every save of the card comes in, none of the Remaster's is replaced or
    /// lost, and the newest is still the save with the highest count (the Remaster's own here, not the card's last).
    #[test]
    fn a_card_brought_later_comes_in_whole() {
        let root = temp("card-later");
        let dest = root.join("saves");
        let mut own = Saves::open(&dest);
        own.settle();
        for n in 1..=3u32 {
            own.write(n, save(20 + n as i8, 15, 1, n).to_bytes().unwrap());
        }
        own.settle();
        drop(own);
        for n in 1..=3u32 {
            dated(&save_files::path(&dest, n), 1_760_000_000 + n as u64);
        }
        let own_bytes: Vec<_> = (1..=3).map(|n| std::fs::read(save_files::path(&dest, n)).unwrap()).collect();
        let card = root.join("card.mcd");
        put_card(&card, &[save(1, 15, 1, 100), save(2, 15, 2, 200)], 1_700_000_000);

        let r = import(&[card.clone()], &dest, &root.join("settings.txt")).unwrap();
        for l in report_lines(&r, &dest) {
            eprintln!("{l}");
        }
        assert_eq!(r.written.len(), 2, "both of the card's saves come in: {r:?}");
        assert_eq!(places(&dest), [(1, 1), (2, 21), (3, 2), (4, 22), (5, 23)]);
        for (n, bytes) in [2, 4, 5].into_iter().zip(&own_bytes) {
            assert_eq!(std::fs::read(save_files::path(&dest, n)).unwrap(), *bytes, "the Remaster's own save, byte for byte");
        }
        let date = |n| std::fs::metadata(save_files::path(&dest, n)).unwrap().modified().unwrap();
        assert_eq!(date(5), UNIX_EPOCH + Duration::from_secs(1_760_000_003), "its date saved kept");
        let again = import(&[card], &dest, &root.join("settings.txt")).unwrap();
        assert!(again.written.is_empty(), "{again:?}");
        assert_eq!(places(&dest), [(1, 1), (2, 21), (3, 2), (4, 22), (5, 23)]);
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 5, "nothing else written");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A Remaster save already there under a card save's number is never replaced: it keeps its number, and the card's
    /// save comes in after it, named.
    #[test]
    fn a_card_never_replaces_a_remaster_save() {
        let root = temp("card-kept");
        let dest = root.join("saves");
        let mut own = Saves::open(&dest);
        own.settle();
        own.write(2, save(9, 14, 1, 1).to_bytes().unwrap());
        own.settle();
        drop(own);
        dated(&save_files::path(&dest, 2), 1_760_000_000);
        let v1 = V1Save { number: 2, saved_at: 0, save: save(4, 15, 40, 7_200) };
        let file = card_saves::game_file_bytes(&[v1], 0).unwrap();
        let card = root.join("card.mcr");
        std::fs::write(&card, card_saves::card_image_bytes(&[(&card_saves::game_file_name(0), &file)]).unwrap()).unwrap();
        dated(&card, 1_760_000_001);
        let r = import(&[card], &dest, &root.join("settings.txt")).unwrap();
        assert_eq!(r.written, vec![3], "{r:?}");
        assert_eq!(r.renumbered.len(), 1, "{r:?}");
        assert!(r.renumbered[0].contains("card.mcr") && r.renumbered[0].contains("brought in as save 3"), "{}", r.renumbered[0]);
        assert_eq!(places(&dest), [(2, 9), (3, 4)]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A save brought that cannot be written never leaves the Remaster's own saves under new numbers (S130): the import
    /// either brings everything in, the Remaster's save moved after the older save brought, or leaves the Remaster's
    /// saves as they were.
    #[test]
    fn a_failed_write_leaves_the_remasters_saves_as_they_were() {
        let root = temp("failed-write");
        let dest = root.join("saves");
        let mut own = Saves::open(&dest);
        own.settle();
        own.write(2, save(9, 14, 1, 1).to_bytes().unwrap());
        own.settle();
        drop(own);
        dated(&save_files::path(&dest, 2), 1_760_000_000);
        let card = root.join("card.mcr");
        put_card(&card, &[save(3, 15, 1, 100), save(4, 15, 40, 7_200)], 1_700_000_000);
        // (In the way of the saves service's write of save 2 in the Remaster's folder.)
        std::fs::create_dir_all(dest.join("save-2.save.part")).unwrap();
        match import(&[card], &dest, &root.join("settings.txt")) {
            Ok(r) => {
                assert_eq!(r.written, vec![1, 2], "{r:?}");
                assert_eq!(places(&dest), [(1, 3), (2, 4), (3, 9)], "everything brought in");
            }
            Err(e) => assert_eq!(places(&dest), [(2, 9)], "not brought in ({e}): the Remaster's save keeps its number"),
        }

        // The saves brought cannot be written at all (their folder beside the Remaster's cannot be made): an error, and
        // the Remaster's saves as they were.
        let dest = root.join("again").join("saves");
        let mut own = Saves::open(&dest);
        own.settle();
        own.write(2, save(9, 14, 1, 1).to_bytes().unwrap());
        own.settle();
        drop(own);
        dated(&save_files::path(&dest, 2), 1_760_000_000);
        std::fs::write(beside(&dest, "bringing"), "in the way").unwrap();
        let card = root.join("card.mcr");
        let r = import(&[card], &dest, &root.join("settings.txt"));
        assert!(r.is_err(), "{r:?}");
        assert_eq!(places(&dest), [(2, 9)], "the Remaster's save keeps its number");
        assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 1, "nothing brought in");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A folder of memory cards as an emulator keeps them (a card for each game): the other games' cards are left
    /// without a word, as a folder's other files are; one chosen itself is named (O43).
    #[test]
    fn other_games_cards_in_a_folder_are_left_without_a_word() {
        let root = temp("memcards");
        let memcards = root.join("memcards");
        std::fs::create_dir_all(&memcards).unwrap();
        put_card(&memcards.join("Silent Hill (USA)_1.mcd"), &[save(1, 15, 1, 100)], 1_700_000_000);
        let other = memcards.join("Crash Bandicoot (USA)_1.mcd");
        std::fs::write(&other, card_saves::card_image_bytes(&[("another game", &[1u8; 8192])]).unwrap()).unwrap();
        std::fs::write(memcards.join("shared_card_1.mcd"), card_saves::card_image_bytes(&[]).unwrap()).unwrap();
        let r = import(&[memcards.clone()], &root.join("app").join("saves"), &root.join("app").join("settings.txt")).unwrap();
        assert_eq!((r.files, r.written.len()), (1, 1), "{r:?}");
        assert!(r.refused.is_empty(), "nothing went wrong: {:?}", r.refused);
        let r = import(&[other], &root.join("app").join("saves"), &root.join("app").join("settings.txt")).unwrap();
        assert!(r.refused.len() == 1 && r.refused[0].contains("no Silent Hill save"), "one chosen itself is named: {r:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dates() {
        assert_eq!(date_text(0), "1970-01-01 00:00 UTC");
        assert_eq!(date_text(1_761_947_460), "2025-10-31 21:51 UTC");
        assert_eq!(date_text(951_782_400), "2000-02-29 00:00 UTC");
    }

    /// The owner's saves (read only): `V1_SAVES` lists their folders and files, of any kind (his Version 1 saves, his
    /// Remaster's saves folder, card images). Imported into a temporary folder, each distinct save is in the save list
    /// as the same record, and a second import changes nothing.
    #[test]
    #[ignore = "reads the owner's saves: V1_SAVES=<folder or file>[:<folder or file>...]"]
    fn the_owners_saves() {
        let dirs = std::env::var_os("V1_SAVES").expect("V1_SAVES names the folders and files");
        let folders: Vec<PathBuf> = std::env::split_paths(&dirs).collect();
        let root = temp("owners");
        let dest = root.join("saves");
        let r = import(&folders, &dest, &root.join("settings.txt")).unwrap();
        for l in report_lines(&r, &dest) {
            eprintln!("{l}");
        }
        assert!(r.refused.is_empty() && r.renumbered.is_empty());
        assert_eq!(r.written.len(), r.saves);
        for l in list(&dest).unwrap() {
            eprintln!("{l}");
        }
        let again = import(&folders, &dest, &root.join("settings.txt")).unwrap();
        assert!(again.written.is_empty());
        assert_eq!(again.already_there.len(), r.saves);
        if let Some(e) = &again.extras {
            assert_eq!(e.before, e.after, "a second import adds no extras");
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
