// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Clear Maps (Version 1's feature; the owner, Nov 16: "in version 1 we made it very efficient to draw. Make sure you
//! have the same efficiency or less"): the finer pictures of the paper maps, put on the card for the game's map draws
//! (game::screens::paper_map `FinerMaps`). They are the app's own, made from the player's prepared game and kept in the
//! app's folder (made_maps.rs). One pair a paper map, named by the map's key (`school-1f-fog`):
//! - `<key>.paper.png` (RGB): the map's picture, whole multiples of the game's picture across and down;
//! - `<key>.marks.png` (RGBA): the markings' picture, the same; alpha 0 nothing drawn, 255 solid, else drawn with the
//!   marks' blend (they are taken off the map).
//!
//! As Version 1 reads them: each colour cut to the console's 5 bits (shown as the console's 5 bits are), a picture whose
//! size is not whole multiples of the game's left out (the game's own drawn). Only read.
//!
//! Followed as Version 1 follows them: the files of the maps the game has read are looked at about once a second and
//! when the game reads a map's picture; a new or changed file is read on a thread of its own and put on the card once
//! read (the map's pictures before it, or the game's own, drawn meanwhile); a run without a window reads at once, so it
//! draws the same whatever the Mac's speed. The last four maps' pictures stay on the card (Version 1 kept four). Clear
//! Maps off: none on the card. One of the app's own that is not there to read (never kept: the disk full; or damaged
//! since: the next start then makes them again, made_maps.rs) is made then instead, the same way (0.2 to 1.1 s on that
//! thread, measured), so the finer map is still what the player sees.
//!
//! The cost: nothing a frame but the look at the files' times once a second; a picture's read (about 0.1 s, off the
//! game's thread) and its one upload when it is new.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use engine::draw2d::{Picture, TexId, Texel, Textures};
use game::World;

/// The paper maps by the game's number.
pub const MAPS: std::ops::RangeInclusive<i32> = 1..=MAP_NAMES.len() as i32;
/// Their names, as SH Studio's Maps page has them.
const MAP_NAMES: [&str; 23] = [
    "Old Silent Hill",
    "Central Silent Hill (fog)",
    "Central Silent Hill (other world)",
    "Resort area",
    "School basement (fog)",
    "School 1F (fog)",
    "School 2F (fog)",
    "School roof (fog)",
    "School basement (other world)",
    "School 1F (other world)",
    "School 2F (other world)",
    "School roof (other world)",
    "Sewer 1 (fog)",
    "Sewer 2 (fog)",
    "Sewer (other world)",
    "Hospital basement (fog)",
    "Hospital 1F (fog)",
    "Hospital 2F (fog)",
    "Hospital 3F (fog)",
    "Hospital basement (other world)",
    "Hospital 1F (other world)",
    "Hospital 2F (other world)",
    "Hospital 3F (other world)",
];

/// How often the files' times are looked at (besides when the game reads a map's picture).
const EVERY: Duration = Duration::from_secs(1);
/// How many maps' pictures stay on the card.
const KEPT: usize = 4;

/// Paper map `map`'s key (None: no such map): its name in lower case, words joined by '-' ("school-1f-fog").
pub fn map_key(map: i32) -> Option<String> {
    let name = MAP_NAMES.get(usize::try_from(map).ok()?.checked_sub(1)?)?;
    let mut key = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            key.push(c.to_ascii_lowercase());
        } else if !key.is_empty() && !key.ends_with('-') {
            key.push('-');
        }
    }
    Some(key.trim_end_matches('-').to_string())
}

/// Where the finer pictures come from.
#[derive(Clone, Debug, Default)]
pub struct Source {
    /// The folder of their files (none: none kept).
    pub files: Option<PathBuf>,
    /// The prepared game a picture without a file is made from (none: the game's own map is drawn).
    pub make_from: Option<PathBuf>,
}

impl Source {
    /// The app's own, made from the game prepared under `data`: those kept in the app folder `app_dir` where they are
    /// this app's and this game's, else each made as it is read.
    pub fn made(app_dir: &Path, data: &Path) -> Source {
        let dir = app_dir.join(crate::made_maps::FOLDER);
        Source { files: crate::made_maps::is_current(&dir, data).then_some(dir), make_from: Some(data.to_path_buf()) }
    }
}

/// A file's modified time (None: no file).
fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// A finished picture read: its texels as the game's pictures hold them (the console's 5 bits widened), its size and
/// its file's time.
struct Read {
    picture: Picture,
    /// (None: made, not read from a file.)
    modified: Option<SystemTime>,
}

/// A colour byte cut to the console's 5 bits, widened as the game's pictures are (v x 8 + v / 4).
fn five_bits(byte: u8) -> u8 {
    let v = byte >> 3;
    v << 3 | v >> 2
}

/// The picture of `path` (None: no file), RGB or RGBA: the colours cut to 5 bits; alpha as the game's texels (0
/// clear, 255 solid, between see-through), none: solid.
fn read(path: &Path) -> Result<Option<Read>, String> {
    let Some(modified) = modified(path) else { return Ok(None) };
    let err = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let file = std::fs::File::open(path).map_err(|e| err(&e))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| err(&e))?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| err(&e))?;
    let (width, height, n) = (info.width, info.height, info.color_type.samples());
    if n < 3 {
        return Err(err(&"not RGB"));
    }
    let texels = texels(&buf[..(width * height) as usize * n], n);
    Ok(Some(Read { picture: Picture { width, height, texels }, modified: Some(modified) }))
}

/// A finished picture's pixels (RGB or RGBA, `n` bytes each) as the game's pictures hold theirs.
fn texels(px: &[u8], n: usize) -> Vec<[u8; 4]> {
    px.chunks_exact(n)
        .map(|p| {
            let alpha = match p.get(3) {
                None | Some(255) => Texel::SOLID,
                Some(0) => Texel::CLEAR,
                Some(_) => Texel::SEE_THROUGH,
            };
            [five_bits(p[0]), five_bits(p[1]), five_bits(p[2]), alpha]
        })
        .collect()
}

/// Which of a map's two pictures: its paper (standing in for the map's picture) or its marks (for the markings').
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Paper,
    Marks,
}

/// Map `map`'s file of `kind` in `dir` (None: no such map).
pub fn file(dir: &Path, map: i32, kind: Kind) -> Option<PathBuf> {
    let key = map_key(map)?;
    Some(dir.join(format!("{key}.{}.png", if kind == Kind::Paper { "paper" } else { "marks" })))
}

/// The picture of `kind` of `map` read from its file, else made (None: neither).
fn read_one(from: &Source, map: i32, kind: Kind) -> Option<Read> {
    let start = Instant::now();
    let took = || start.elapsed().as_secs_f64() * 1e3;
    let path = from.files.as_ref().and_then(|dir| file(dir, map, kind));
    if let Some(path) = &path {
        match read(path) {
            Ok(None) => {}
            Ok(read) => {
                eprintln!("[clear maps] {}: read ({:.0} ms)", path.display(), took());
                return read;
            }
            Err(e) => eprintln!("[clear maps] {e}: left out"),
        }
    }
    let data = from.make_from.as_ref()?;
    // The app's own kept ones are every map's: one that is not there, or does not read, is damage.
    if let Some(dir) = &from.files {
        crate::made_maps::make_again(dir);
    }
    let made = crate::made_maps::one(data, map, kind);
    let name = map_key(map).unwrap_or_default();
    match made {
        Ok(made) => {
            let made = made?;
            eprintln!("[clear maps] {name} {kind:?}: made from the prepared game ({:.0} ms)", took());
            let texels = texels(&made.px, if made.alpha { 4 } else { 3 });
            let picture = Picture { width: made.width as u32, height: made.height as u32, texels };
            Some(Read { picture, modified: path.as_deref().and_then(modified) })
        }
        Err(e) => {
            eprintln!("[clear maps] {name} {kind:?}: not made ({e}): the game's own");
            None
        }
    }
}

/// A picture on the card: the map and kind it is of, its id and its file's time when read.
struct OnCard {
    map: i32,
    kind: Kind,
    id: TexId,
    modified: Option<SystemTime>,
}

/// The reads in flight and done (shared with their threads).
#[derive(Default)]
struct Reads {
    busy: Vec<(i32, Kind)>,
    done: Vec<(i32, Kind, Option<Read>)>,
}

pub struct ClearMaps {
    from: Source,
    /// Read at once (a run without a window), else on a thread of its own.
    at_once: bool,
    reads: Arc<Mutex<Reads>>,
    /// Oldest first.
    on_card: Vec<OnCard>,
    /// Those with no file that could not be made either: not tried again.
    unmade: Vec<(i32, Kind)>,
    next: Instant,
    /// The game's map pictures in last seen (a new one: the files looked at).
    seen: (Option<TexId>, Option<TexId>),
}

impl ClearMaps {
    pub fn new(from: Source, at_once: bool) -> ClearMaps {
        match (&from.files, &from.make_from) {
            (Some(dir), _) if dir.is_dir() => eprintln!("[clear maps] the finer pictures from {}", dir.display()),
            (_, Some(data)) => eprintln!("[clear maps] the finer pictures made as each map is read, from {}", data.display()),
            (dir, None) => eprintln!("[clear maps] none yet in {}: the game's own maps", dir.as_deref().unwrap_or(Path::new("(no folder)")).display()),
        }
        ClearMaps { from, at_once, reads: Arc::default(), on_card: Vec::new(), unmade: Vec::new(), next: Instant::now(), seen: (None, None) }
    }

    /// Before the game's step: the finer pictures of the maps whose pictures the game has in, on the card (read again
    /// when their files changed) and handed to the game; Clear Maps off, none.
    pub fn follow(&mut self, w: &mut World, textures: &mut Textures) {
        if !w.picture.clear_maps {
            if !self.on_card.is_empty() {
                for c in self.on_card.drain(..) {
                    textures.remove(c.id);
                }
                w.paper_map.finer = Default::default();
            }
            return;
        }
        // The game's pictures in, each with its map and size (a finer picture stands in for one of the game's).
        let pm = &w.paper_map;
        let own = |n: Option<u32>| n.and_then(|n| w.files.picture(n));
        let in_now = (own(pm.picture), own(pm.markings_picture));
        let size = |t: Option<TexId>| t.and_then(|t| textures.get(t)).map(|p| (p.width, p.height));
        // The marks of the map whose picture is in: maps sharing one markings' picture each have their own.
        let wanted: Vec<(i32, Kind, (u32, u32))> = [(in_now.0, pm.picture_of, Kind::Paper), (in_now.1, pm.picture_of, Kind::Marks)]
            .into_iter()
            .filter_map(|(t, map, kind)| Some((map?, kind, size(t)?)))
            .collect();
        let check = std::mem::replace(&mut self.seen, in_now) != in_now || Instant::now() >= self.next;
        if check {
            self.next = Instant::now() + EVERY;
            for &(map, kind, _) in &wanted {
                if self.stale(map, kind) {
                    self.start(map, kind);
                }
            }
        }
        let done = std::mem::take(&mut self.reads.lock().unwrap().done);
        if done.is_empty() {
            return;
        }
        for (map, kind, read) in done {
            // Its earlier picture let go, the new one put on the card if it fits the game's it stands in for.
            if let Some(at) = self.on_card.iter().position(|c| (c.map, c.kind) == (map, kind)) {
                textures.remove(self.on_card.remove(at).id);
            }
            let Some(read) = read else {
                if self.from.make_from.is_some() {
                    self.unmade.push((map, kind));
                }
                continue;
            };
            let Some(&(_, _, (w, h))) = wanted.iter().find(|x| (x.0, x.1) == (map, kind)) else { continue };
            let (pw, ph) = (read.picture.width, read.picture.height);
            if w == 0 || h == 0 || pw < w || ph < h || pw % w != 0 || ph % h != 0 {
                eprintln!("[clear maps] {} {kind:?}: {pw} x {ph}, not whole multiples of the game's {w} x {h}: the game's own", map_key(map).unwrap_or_default());
                continue;
            }
            let id = textures.add_finer(read.picture, [pw / w, ph / h]);
            self.on_card.push(OnCard { map, kind, id, modified: read.modified });
        }
        // The last four maps' kept.
        let mut maps: Vec<i32> = Vec::new();
        for c in self.on_card.iter().rev() {
            if !maps.contains(&c.map) {
                maps.push(c.map);
            }
        }
        maps.truncate(KEPT);
        for c in self.on_card.extract_if(.., |c| !maps.contains(&c.map)) {
            textures.remove(c.id);
        }
        let list = |kind| self.on_card.iter().filter(|c| c.kind == kind).map(|c| (c.map, c.id)).collect();
        w.paper_map.finer = game::screens::paper_map::FinerMaps { paper: list(Kind::Paper), marks: list(Kind::Marks) };
    }

    /// Whether map `map`'s picture of `kind` is not on the card as its file is now (and not being read), or, without a
    /// file, is there to be made.
    fn stale(&self, map: i32, kind: Kind) -> bool {
        if self.reads.lock().unwrap().busy.contains(&(map, kind)) {
            return false;
        }
        let now = self.from.files.as_ref().and_then(|dir| file(dir, map, kind)).and_then(|f| modified(&f));
        match self.on_card.iter().find(|c| (c.map, c.kind) == (map, kind)) {
            Some(card) => card.modified != now,
            None if now.is_some() => true,
            None => self.from.make_from.is_some() && !self.unmade.contains(&(map, kind)),
        }
    }

    /// Map `map`'s file of `kind` read: at once, or on a thread of its own.
    fn start(&mut self, map: i32, kind: Kind) {
        let from = self.from.clone();
        if self.at_once {
            let read = read_one(&from, map, kind);
            self.reads.lock().unwrap().done.push((map, kind, read));
            return;
        }
        self.reads.lock().unwrap().busy.push((map, kind));
        let reads = self.reads.clone();
        let spawned = std::thread::Builder::new().name("clear maps".into()).spawn(move || {
            let read = read_one(&from, map, kind);
            let mut r = reads.lock().unwrap();
            r.busy.retain(|&b| b != (map, kind));
            r.done.push((map, kind, read));
        });
        if let Err(e) = spawned {
            eprintln!("[clear maps] no thread to read on: {e}");
            self.reads.lock().unwrap().busy.retain(|&b| b != (map, kind));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys SH Studio's Maps page names its files by.
    #[test]
    fn the_maps_keys() {
        assert_eq!(map_key(1).as_deref(), Some("old-silent-hill"));
        assert_eq!(map_key(3).as_deref(), Some("central-silent-hill-other-world"));
        assert_eq!(map_key(6).as_deref(), Some("school-1f-fog"));
        assert_eq!(map_key(23).as_deref(), Some("hospital-3f-other-world"));
        assert_eq!((map_key(0), map_key(24)), (None, None));
    }

    /// A kept picture that is gone, cut short or damaged: the app's own folder is marked for the next start, its stamp and
    /// its other pictures left; one that reads marks nothing. A folder of finished pictures alone (SH Studio's) is only read.
    #[test]
    fn a_kept_picture_that_does_not_read_marks_the_folder() {
        let root = std::env::temp_dir().join(format!("app-clear-maps-mark-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut good = Vec::new();
        let mut encoder = png::Encoder::new(&mut good, 8, 8);
        encoder.set_color(png::ColorType::Rgb);
        encoder.write_header().unwrap().write_image_data(&[90; 8 * 8 * 3]).unwrap();
        let mut flipped = good.clone();
        let middle = good.len() / 2;
        flipped[middle] ^= 1;
        let cases = [("whole", Some(&good[..])), ("gone", None), ("empty", Some(&[][..])), ("cut", Some(&good[..good.len() / 2])), ("damaged", Some(&flipped[..]))];
        for (case, bytes) in cases {
            for own in [true, false] {
                let dir = root.join(format!("{case}-{own}"));
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(dir.join("made"), "the stamp").unwrap();
                if let Some(bytes) = bytes {
                    std::fs::write(file(&dir, 6, Kind::Paper).unwrap(), bytes).unwrap();
                }
                let before = std::fs::read_dir(&dir).unwrap().count();
                let from = Source { files: Some(dir.clone()), make_from: own.then(|| root.join("no prepared game")) };
                assert_eq!(read_one(&from, 6, Kind::Paper).is_some(), case == "whole", "{case}");
                let marked = own && case != "whole";
                assert_eq!(dir.join("make-again").exists(), marked, "{case}, the app's own: {own}");
                assert_eq!(std::fs::read_dir(&dir).unwrap().count(), before + usize::from(marked), "{case}, the app's own: {own}");
                assert_eq!(std::fs::read_to_string(dir.join("made")).unwrap(), "the stamp");
            }
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The kept pictures from a prepared game, some then damaged, session by session: a healthy folder has nothing made or
    /// written; a picture gone, cut short or damaged is made as it is read, the same picture; the next start makes them
    /// again, the bytes as before, and every read after it is the file's; where they cannot be made again, the others kept
    /// are still read.
    #[test]
    #[ignore = "reads a prepared game: REMASTER_DATA=<folder>"]
    fn a_damaged_map_is_met_once() {
        use crate::made_maps::{FOLDER, Unmade, ready};
        let data = PathBuf::from(std::env::var_os("REMASTER_DATA").expect("REMASTER_DATA names a prepared game"));
        let app = std::env::temp_dir().join(format!("app-clear-maps-once-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&app);
        std::fs::create_dir_all(&app).unwrap();
        let dir = app.join(FOLDER);
        // Every file's name, time and bytes.
        let look = || {
            let mut all: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
            all.sort();
            all.into_iter().map(|p| (modified(&p), std::fs::read(&p).unwrap(), p)).collect::<Vec<_>>()
        };
        let bytes = |look: &[(Option<SystemTime>, Vec<u8>, PathBuf)]| look.iter().map(|f| (f.1.clone(), f.2.clone())).collect::<Vec<_>>();
        // One session: the start, then every map opened; how many pictures were made as they were read.
        let session = |start: Result<(), Unmade>| {
            let from = Source::made(&app, &data);
            let mut made = 0;
            for map in MAPS {
                for kind in [Kind::Paper, Kind::Marks] {
                    let kept = read(&file(&dir, map, kind).unwrap()).ok().flatten();
                    made += usize::from(kept.is_none());
                    let read = read_one(&from, map, kind).unwrap();
                    assert!(kept.is_none_or(|k| k.picture.texels == read.picture.texels), "{map} {kind:?}");
                }
            }
            (start.is_ok(), made)
        };
        assert_eq!(session(ready(&dir, &data)), (true, 0));
        let healthy = look();
        assert_eq!(session(ready(&dir, &data)), (true, 0));
        assert!(look() == healthy, "a healthy folder: nothing written");
        let paper = file(&dir, 1, Kind::Paper).unwrap();
        let marks = file(&dir, 6, Kind::Marks).unwrap();
        let cut = |p: &Path, to: usize| std::fs::write(p, &std::fs::read(p).unwrap()[..to]).unwrap();
        let flip = |p: &Path, at: usize| {
            let mut b = std::fs::read(p).unwrap();
            b[at] ^= 1;
            std::fs::write(p, b).unwrap();
        };
        let half = std::fs::metadata(&paper).unwrap().len() as usize / 2;
        let cases: [(&str, usize, &dyn Fn()); 5] = [
            ("deleted", 1, &|| std::fs::remove_file(&paper).unwrap()),
            ("cut short", 1, &|| cut(&paper, half)),
            ("empty", 1, &|| cut(&paper, 0)),
            ("damaged by one bit", 1, &|| flip(&paper, half)),
            ("two of them", 2, &|| {
                flip(&paper, 20);
                std::fs::remove_file(&marks).unwrap();
            }),
        ];
        for (case, n, damage) in cases {
            damage();
            let met = [(); 3].map(|()| session(ready(&dir, &data)));
            println!("{case}: made as they were read, session by session: {:?}", met.map(|m| m.1));
            assert_eq!(met, [(true, n), (true, 0), (true, 0)], "{case}");
            assert!(bytes(&look()) == bytes(&healthy), "{case}: the same bytes, nothing else in the folder");
        }
        // The app's folder closed to writing (as a full disk is): the start cannot make them again.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let writable = |yes: bool| std::fs::set_permissions(&app, std::fs::Permissions::from_mode(if yes { 0o755 } else { 0o555 })).unwrap();
            std::fs::remove_file(&paper).unwrap();
            assert_eq!(session(ready(&dir, &data)), (true, 1));
            writable(false);
            let closed = ready(&dir, &data);
            assert!(matches!(closed, Err(Unmade::Folder(_))), "{closed:?}");
            assert_eq!(session(closed), (false, 1), "the others kept are read");
            writable(true);
        }
        assert_eq!(session(ready(&dir, &data)), (true, 0));
        assert!(bytes(&look()) == bytes(&healthy));
        std::fs::remove_dir_all(&app).unwrap();
    }

    /// Colours cut to the console's 5 bits and widened as the game's pictures are.
    #[test]
    fn five_bit_colours() {
        assert_eq!([five_bits(0), five_bits(7), five_bits(8), five_bits(255), five_bits(128)], [0, 0, 8, 255, 132]);
    }
}
