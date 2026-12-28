// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Clear Maps' finer pictures of the paper maps, made once from the player's own prepared game at the app's first start
//! and kept in the app's folder (`clear-maps/`): 23 papers and 23 marks, named as SH Studio names its own
//! (clear_maps.rs), the same bytes as the owner's (map_looks.rs: the rule; app/maps: our own part, carried in the
//! program). A later start only looks at their stamp.
//!
//! The stamp: which finished pictures these are (a sum of app/maps/sums.txt, the list of theirs: another look or a new
//! map makes them again, nothing to step by hand) and the prepared game they were made from (its converted.txt beside
//! it: the same disc and converter). They have nothing to do with the converter's own number: making them asks for no
//! disc. All of them are written into a folder beside and moved in whole with the stamp, so a start cut short leaves
//! nothing half made (`sweep` removes what it left).
//!
//! A kept picture that is later gone or does not read (damaged, cut short) is made for that moment as the game reads it
//! (clear_maps.rs), and the reader leaves a mark beside the stamp (`make_again`): the next start makes them all again the
//! same way, the mark gone with the old folder. The stamp stays: where they cannot be made again (the disk full), the
//! others kept are still read.
//!
//! Not kept (the disk full, a folder that cannot be written): each map's pictures are made as the game reads it
//! (clear_maps.rs), the game's own map shown for the moment that takes (0.2 to 1.1 s measured); the next start tries again. A
//! picture of the prepared game that does not read (`Unmade::Game`) is said to the player (window.rs), as that map has
//! nothing to draw from.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use game::GameData;

use crate::clear_maps::{Kind, MAPS, file, map_key};
use crate::map_looks::{Finished, Own, marks, papers};

/// The made pictures' folder in the app's.
pub const FOLDER: &str = "clear-maps";
const STAMP: &str = "made";
const RECORDS: &str = "converted.txt";
/// The mark (an empty file) that one of the kept pictures did not read.
const AGAIN: &str = "make-again";

macro_rules! own_files {
    ($($name:literal),*) => { [$(($name, include_bytes!(concat!("../maps/", $name, ".zst")) as &[u8])),*] };
}
/// Our own part (app/maps).
const MAPS_TEXT: &str = include_str!("../maps/maps.txt");
const FILES: [(&str, &[u8]); 18] = own_files!(
    "0TOWN", "BSTLN", "RSORT", "SCLBF", "SCL1F", "SCL2F", "SCLRF", "DRN1F", "DRN2F", "DRNBK", "HSPBF", "HSP1F", "HSP2F", "HSP3F",
    "words-0TOWN", "words-BSTLN", "words-SCL", "words-HSP"
);
/// The finished pictures' sums (sha256, as `shasum` writes them).
const SUMS: &str = include_str!("../maps/sums.txt");

/// How many work at once: each holds about 120 MB while it works.
const HANDS: usize = 4;

/// Why the pictures were not made and kept.
#[derive(Debug, PartialEq, Eq)]
pub enum Unmade {
    /// The prepared game's own pictures did not read.
    Game(String),
    /// Its tables did not: no game opens from it (the first open's window prepares it again).
    Tables(String),
    /// They could not be written.
    Folder(String),
}

fn own() -> Result<Own<'static>, String> {
    Own::read(MAPS_TEXT, FILES)
}

/// The stamp's line: a sum (FNV-1a, 64 bits) of the finished pictures' list.
fn stamp() -> String {
    let sum = SUMS.bytes().fold(0xCBF2_9CE4_8422_2325u64, |sum, b| (sum ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    format!("clear maps {sum:016x}")
}

/// Whether `dir` holds the finished pictures of this app, made from the game prepared under `data`.
pub fn is_current(dir: &Path, data: &Path) -> bool {
    std::fs::read_to_string(dir.join(STAMP)).is_ok_and(|s| s.trim() == stamp()) && convert::same_records(dir, data)
}

/// One of the pictures kept in `dir` is gone or does not read: the next start makes them again.
pub fn make_again(dir: &Path) {
    match std::fs::write(dir.join(AGAIN), "") {
        Ok(()) => eprintln!("[clear maps] a kept picture did not read: the next start makes them again"),
        Err(e) => eprintln!("[clear maps] a kept picture did not read, and the next start cannot be told: {}: {e}", dir.display()),
    }
}

/// Whether `ready` has them to make (it takes seconds).
#[cfg(windows)]
pub fn wanted(dir: &Path, data: &Path) -> bool {
    !is_current(dir, data) || dir.join(AGAIN).exists()
}

/// The finished pictures in `dir`, made from the game prepared under `data` unless they are there and none is known not
/// to read.
pub fn ready(dir: &Path, data: &Path) -> Result<(), Unmade> {
    if is_current(dir, data) && !dir.join(AGAIN).exists() {
        return Ok(());
    }
    let started = std::time::Instant::now();
    let shown = |p: &Path, e: std::io::Error| Unmade::Folder(format!("{}: {e}", p.display()));
    let making = dir.with_file_name(format!("{FOLDER}{MAKING}{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&making);
    std::fs::create_dir_all(&making).map_err(|e| shown(&making, e))?;
    let made = make(&making, data).and_then(|()| {
        std::fs::copy(data.join(RECORDS), making.join(RECORDS)).map_err(|e| shown(&data.join(RECORDS), e))?;
        std::fs::write(making.join(STAMP), stamp()).map_err(|e| shown(&making, e))?;
        match std::fs::remove_dir_all(dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(shown(dir, e)),
            _ => {}
        }
        convert::move_folder(&making, dir).map_err(|e| shown(dir, e))
    });
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&making);
    } else {
        eprintln!("[clear maps] the paper maps' finer pictures made from the prepared game in {:.1} s: {}", started.elapsed().as_secs_f64(), dir.display());
    }
    made
}

/// The name of a folder of pictures being made, between `FOLDER` and the process's number.
const MAKING: &str = ".making-";

/// The folders of pictures being made that starts cut hard left in the app folder `app_dir`: those of a process that runs
/// no longer (`running`), removed. What was found, said.
pub fn sweep(app_dir: &Path, running: &dyn Fn(u32) -> bool) -> Vec<String> {
    convert::left_by_ended_runs(app_dir, &format!("{FOLDER}{MAKING}"), running)
        .into_iter()
        .map(|made| match std::fs::remove_dir_all(&made) {
            Ok(()) => format!("removed {}, left by a start cut short", made.display()),
            Err(e) => format!("{}, left by a start cut short, not removed: {e}", made.display()),
        })
        .collect()
}

/// Every map's pictures written into `dir`: the maps of one picture (or one marks' sheet) are one piece of work, `HANDS`
/// of them at once; the first that fails stops the rest.
fn make(dir: &Path, data: &Path) -> Result<(), Unmade> {
    let own = own().map_err(Unmade::Game)?;
    let game = GameData::read(data).map_err(|e| Unmade::Tables(e.to_string()))?;
    let mut work: Vec<(Kind, i32, Vec<(i32, String)>)> = Vec::new();
    for map in MAPS {
        let sources = [(Kind::Paper, game.paper_maps.picture_file(map).unwrap_or(-1)), (Kind::Marks, i32::from(game.paper_maps.markings(map)))];
        for (kind, from) in sources {
            let one = (map, map_key(map).unwrap_or_default());
            match work.iter_mut().find(|w| (w.0, w.1) == (kind, from)) {
                Some(w) => w.2.push(one),
                None => work.push((kind, from, vec![one])),
            }
        }
    }
    let (next, failed) = (AtomicUsize::new(0), Mutex::new(None));
    std::thread::scope(|s| {
        for _ in 0..HANDS.min(std::thread::available_parallelism().map_or(1, |n| n.get())) {
            s.spawn(|| {
                while let Some((kind, _, maps)) = work.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(e) = piece(dir, data, &own, &game, *kind, maps) {
                        failed.lock().unwrap().get_or_insert(e);
                        next.store(work.len(), Ordering::Relaxed);
                    }
                }
            });
        }
    });
    failed.into_inner().unwrap().map_or(Ok(()), Err)
}

/// One piece of `make`'s work, written.
fn piece(dir: &Path, data: &Path, own: &Own, game: &GameData, kind: Kind, maps: &[(i32, String)]) -> Result<(), Unmade> {
    let write = |map: i32, bytes: &[u8]| {
        let path = file(dir, map, kind).ok_or_else(|| Unmade::Game(format!("no paper map {map}")))?;
        std::fs::write(&path, bytes).map_err(|e| Unmade::Folder(format!("{}: {e}", path.display())))
    };
    match kind {
        Kind::Paper => {
            let made = papers(own, data, game, maps).map_err(Unmade::Game)?;
            let mut last = None;
            for ((map, _), paper) in maps.iter().zip(&made) {
                let bytes = match last.take() {
                    Some((same, bytes)) if std::sync::Arc::ptr_eq(same, paper) => bytes,
                    _ => paper.file().map_err(Unmade::Game)?,
                };
                write(*map, &bytes)?;
                last = Some((paper, bytes));
            }
        }
        Kind::Marks => {
            for ((map, _), marks) in maps.iter().zip(marks(own, data, game, maps).map_err(Unmade::Game)?) {
                if let Some(marks) = marks {
                    write(*map, &marks.file().map_err(Unmade::Game)?)?;
                }
            }
        }
    }
    Ok(())
}

/// Map `map`'s picture of `kind` made on its own from the game prepared under `data` (none: a map without marks), where
/// the made ones are not kept.
pub fn one(data: &Path, map: i32, kind: Kind) -> Result<Option<Finished>, String> {
    let own = own()?;
    let game = GameData::read(data).map_err(|e| e.to_string())?;
    let maps = [(map, map_key(map).ok_or_else(|| format!("no paper map {map}"))?)];
    match kind {
        Kind::Paper => Ok(papers(&own, data, &game, &maps)?.pop().and_then(std::sync::Arc::into_inner)),
        Kind::Marks => Ok(marks(&own, data, &game, &maps)?.pop().flatten()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("app-made-maps-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The prepared game the checks on purpose read (`REMASTER_DATA`).
    fn prepared() -> PathBuf {
        PathBuf::from(std::env::var_os("REMASTER_DATA").expect("REMASTER_DATA names a prepared game"))
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    /// Our own part reads, and the list of the finished pictures is every map's paper and marks.
    #[test]
    fn our_own_part_is_whole() {
        own().unwrap();
        for (name, packed) in FILES {
            assert!(zstd::decode_all(packed).is_ok_and(|b| !b.is_empty()), "{name}");
        }
        let mut listed: Vec<&str> = SUMS.lines().map(|l| l.split_whitespace().nth(1).unwrap()).collect();
        listed.sort_unstable();
        let mut wanted: Vec<String> = MAPS
            .flat_map(|m| [Kind::Paper, Kind::Marks].map(|k| file(Path::new(""), m, k).unwrap().to_string_lossy().into_owned()))
            .collect();
        wanted.sort_unstable();
        assert_eq!(listed, wanted);
    }

    /// A prepared game that does not read: said as that, with nothing left in the app's folder, and what was there kept.
    #[test]
    fn a_game_that_does_not_read_leaves_nothing_half_made() {
        let app = temp("no-game");
        let dir = app.join(FOLDER);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old"), "o").unwrap();
        assert!(matches!(ready(&dir, &app.join("data")), Err(Unmade::Tables(_))));
        assert_eq!((names(&app), names(&dir)), (vec![FOLDER.to_string()], vec!["old".to_string()]));
        std::fs::remove_dir_all(&app).unwrap();
    }

    /// What a start cut short left goes; a running copy's and the pictures in use stay.
    #[test]
    fn the_sweep_takes_only_what_ended_starts_left() {
        let app = temp("sweep");
        for folder in ["clear-maps", "clear-maps.making-11", "clear-maps.making-12", "clear-maps.making-x"] {
            std::fs::create_dir_all(app.join(folder)).unwrap();
        }
        let said = sweep(&app, &|pid| pid == 12);
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(names(&app), ["clear-maps", "clear-maps.making-12", "clear-maps.making-x"]);
        std::fs::remove_dir_all(&app).unwrap();
    }

    /// From a prepared game: every finished picture is, byte for byte, the owner's (sums.txt, checked by the
    /// system's own shasum); a second start makes none again; another prepared game, or another list, does; and each made on its own
    /// is the same picture.
    #[test]
    #[ignore = "reads a prepared game: REMASTER_DATA=<folder>"]
    fn every_picture_is_the_owners_byte_for_byte() {
        let (data, app) = (prepared(), temp("all"));
        let dir = app.join(FOLDER);
        ready(&dir, &data).unwrap();
        assert_eq!(names(&app), [FOLDER], "nothing else left");
        assert_eq!(names(&dir).len(), 48, "46 pictures, the stamp and the game's");
        std::fs::write(app.join("sums.txt"), SUMS).unwrap();
        let (program, args) = crate::on_harry_made::SHA256;
        let shasum = std::process::Command::new(program).args(args).args(["-c", "../sums.txt"]).current_dir(&dir).output().unwrap();
        let said = String::from_utf8_lossy(&shasum.stdout);
        assert!(shasum.status.success(), "{said}");
        assert_eq!(said.lines().filter(|l| l.ends_with(": OK")).count(), 46, "{said}");
        let made_at = || std::fs::metadata(dir.join(STAMP)).unwrap().modified().unwrap();
        let first = made_at();
        ready(&dir, &data).unwrap();
        assert_eq!(made_at(), first, "made once");
        for (name, other) in [(RECORDS, "disc=1:00000000\nconverter=1\n"), (STAMP, "clear maps of another list")] {
            std::fs::write(dir.join(name), other).unwrap();
            assert!(!is_current(&dir, &data));
        }
        ready(&dir, &data).unwrap();
        assert!(is_current(&dir, &data) && made_at() != first, "made again");
        for map in MAPS {
            for kind in [Kind::Paper, Kind::Marks] {
                let alone = one(&data, map, kind).unwrap().unwrap().file().unwrap();
                assert!(alone == std::fs::read(file(&dir, map, kind).unwrap()).unwrap(), "{map} {kind:?}");
            }
        }
        std::fs::remove_dir_all(&app).unwrap();
    }

    /// A damaged map of the prepared game: said as the game's, with its name, and nothing kept.
    #[cfg(unix)]
    #[test]
    #[ignore = "reads a prepared game: REMASTER_DATA=<folder>"]
    fn a_damaged_map_is_said() {
        let app = temp("damaged");
        let data = app.join("data");
        std::fs::create_dir_all(data.join("pictures")).unwrap();
        for e in std::fs::read_dir(prepared()).unwrap().flatten().filter(|e| e.file_name() != "pictures") {
            std::os::unix::fs::symlink(e.path(), data.join(e.file_name())).unwrap();
        }
        for e in std::fs::read_dir(prepared().join("pictures")).unwrap().flatten() {
            let (from, to) = (e.path(), data.join("pictures").join(e.file_name()));
            if e.file_name().to_string_lossy().ends_with("_SCL1F.rec") {
                let mut bytes = std::fs::read(from).unwrap();
                let middle = bytes.len() / 2;
                bytes[middle] ^= 1;
                std::fs::write(to, bytes).unwrap();
            } else {
                std::os::unix::fs::symlink(from, to).unwrap();
            }
        }
        let made = ready(&app.join(FOLDER), &data);
        assert!(matches!(&made, Err(Unmade::Game(e)) if e.contains("SCL1F")), "{made:?}");
        assert_eq!(names(&app), ["data"]);
        assert!(one(&data, 6, Kind::Paper).is_err() && one(&data, 1, Kind::Paper).is_ok(), "the others still made as they are read");
        std::fs::remove_dir_all(&app).unwrap();
    }

    /// The first start's making as the window's start does it, timed, into the app folder `FIRST_START` (left there: what a
    /// picture run of the kept ones reads), then the later start's look at the stamp.
    #[test]
    #[ignore = "makes them into FIRST_START=<app folder>: REMASTER_DATA=<folder>"]
    fn the_first_start_timed() {
        let app = PathBuf::from(std::env::var_os("FIRST_START").expect("FIRST_START names an app folder"));
        let _ = std::fs::remove_dir_all(app.join(FOLDER));
        std::fs::create_dir_all(&app).unwrap();
        for start in ["the first start", "the next"] {
            let started = std::time::Instant::now();
            ready(&app.join(FOLDER), &prepared()).unwrap();
            println!("{start}: {:.1} ms", started.elapsed().as_secs_f64() * 1e3);
        }
    }

    /// A folder on a disk with no room for them (`SMALL_DISK`: a folder on a small disk image): said as the folder's, and
    /// nothing kept on it.
    #[test]
    #[ignore = "writes on a small disk: SMALL_DISK=<folder>, REMASTER_DATA=<folder>"]
    fn a_full_disk_is_said() {
        let app = PathBuf::from(std::env::var_os("SMALL_DISK").expect("SMALL_DISK names a folder on a small disk"));
        let before = names(&app);
        let made = ready(&app.join(FOLDER), &prepared());
        assert!(matches!(&made, Err(Unmade::Folder(e)) if e.contains("No space left on device")), "{made:?}");
        assert_eq!(names(&app), before);
    }
}
