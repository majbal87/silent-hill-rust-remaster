// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Clear Maps (Version 1's feature; the owner, Nov 16: "in version 1 we made it very efficient to draw. Make sure you
//! have the same efficiency or less"): the finer pictures of the paper maps, put on the card for the game's map draws
//! (game::screens::paper_map `FinerMaps`). They are SH Studio's finished pictures: its Maps page writes them on every
//! Save beside its settings copy (`~/Library/Application Support/SH Studio/maps/finished`; SH_MAPS_FINISHED: another
//! folder, for checks), one pair a paper map, named by the map's key (`school-1f-fog`):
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
//! Maps off: none on the card.
//!
//! The cost: nothing a frame but the look at the files' times once a second; a picture's read (about 0.1 s, off the
//! game's thread) and its one upload when it is new.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use engine::draw2d::{Picture, TexId, Texel, Textures};
use game::World;

/// The paper maps by the game's number (1 to 23), as SH Studio's Maps page names them.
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
fn map_key(map: i32) -> Option<String> {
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

/// SH Studio's finished pictures' folder (SH_MAPS_FINISHED: another); with no SH Studio's, the app's own (inside.rs).
pub fn studio_folder() -> PathBuf {
    match std::env::var_os("SH_MAPS_FINISHED") {
        Some(p) => PathBuf::from(p),
        None => {
            let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
            crate::inside::or_carried(home.join("Library/Application Support/SH Studio/maps/finished"), "maps")
        }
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
    modified: SystemTime,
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
    let texels = buf[..(width * height) as usize * n]
        .chunks_exact(n)
        .map(|p| {
            let alpha = match p.get(3) {
                None | Some(255) => Texel::SOLID,
                Some(0) => Texel::CLEAR,
                Some(_) => Texel::SEE_THROUGH,
            };
            [five_bits(p[0]), five_bits(p[1]), five_bits(p[2]), alpha]
        })
        .collect();
    Ok(Some(Read { picture: Picture { width, height, texels }, modified }))
}

/// Which of a map's two pictures: its paper (standing in for the map's picture) or its marks (for the markings').
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Paper,
    Marks,
}

/// Map `map`'s file of `kind` in `dir` (None: no such map).
fn file(dir: &Path, map: i32, kind: Kind) -> Option<PathBuf> {
    let key = map_key(map)?;
    Some(dir.join(format!("{key}.{}.png", if kind == Kind::Paper { "paper" } else { "marks" })))
}

/// The picture of `kind` of `map` read (None: no file, or not readable).
fn read_one(dir: &Path, map: i32, kind: Kind) -> Option<Read> {
    let path = file(dir, map, kind)?;
    let start = Instant::now();
    let read = read(&path).unwrap_or_else(|e| {
        eprintln!("[clear maps] {e}: left out");
        None
    });
    if read.is_some() {
        eprintln!("[clear maps] {}: read ({:.0} ms)", path.display(), start.elapsed().as_secs_f64() * 1e3);
    }
    read
}

/// A picture on the card: the map and kind it is of, its id and its file's time when read.
struct OnCard {
    map: i32,
    kind: Kind,
    id: TexId,
    modified: SystemTime,
}

/// The reads in flight and done (shared with their threads).
#[derive(Default)]
struct Reads {
    busy: Vec<(i32, Kind)>,
    done: Vec<(i32, Kind, Option<Read>)>,
}

pub struct ClearMaps {
    dir: PathBuf,
    /// Read at once (a run without a window), else on a thread of its own.
    at_once: bool,
    reads: Arc<Mutex<Reads>>,
    /// Oldest first.
    on_card: Vec<OnCard>,
    next: Instant,
    /// The game's map pictures in last seen (a new one: the files looked at).
    seen: (Option<TexId>, Option<TexId>),
}

impl ClearMaps {
    pub fn new(dir: PathBuf, at_once: bool) -> ClearMaps {
        eprintln!("[clear maps] the finer pictures from {}{}", dir.display(), if dir.is_dir() { "" } else { " (none there yet: the game's own maps)" });
        ClearMaps { dir, at_once, reads: Arc::default(), on_card: Vec::new(), next: Instant::now(), seen: (None, None) }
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
            let Some(read) = read else { continue };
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

    /// Whether map `map`'s file of `kind` is not on the card as it is now (and not being read).
    fn stale(&self, map: i32, kind: Kind) -> bool {
        if self.reads.lock().unwrap().busy.contains(&(map, kind)) {
            return false;
        }
        let now = file(&self.dir, map, kind).and_then(|f| modified(&f));
        let card = self.on_card.iter().find(|c| (c.map, c.kind) == (map, kind)).map(|c| c.modified);
        now != card
    }

    /// Map `map`'s file of `kind` read: at once, or on a thread of its own.
    fn start(&mut self, map: i32, kind: Kind) {
        let dir = self.dir.clone();
        if self.at_once {
            let read = read_one(&dir, map, kind);
            self.reads.lock().unwrap().done.push((map, kind, read));
            return;
        }
        self.reads.lock().unwrap().busy.push((map, kind));
        let reads = self.reads.clone();
        let spawned = std::thread::Builder::new().name("clear maps".into()).spawn(move || {
            let read = read_one(&dir, map, kind);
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

    /// Colours cut to the console's 5 bits and widened as the game's pictures are.
    #[test]
    fn five_bit_colours() {
        assert_eq!([five_bits(0), five_bits(7), five_bits(8), five_bits(255), five_bits(128)], [0, 0, 8, 255, 132]);
    }
}
