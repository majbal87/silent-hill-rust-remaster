// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The player's disc, opened and checked (U1a, the disc reader moved): a `.cue` sheet naming one MODE2/2352 data track
//! in a `.bin` of raw 2352-byte sectors (or the `.bin` itself), the ISO 9660 files of its root, and the program files'
//! check by size and hash before any table is read from them.
//!
//! A raw sector is 12 sync bytes, a 4-byte header, then 2336 bytes: an 8-byte subheader and the data. A Form 1 sector
//! (the game's data files) carries 2048 bytes of user data at byte 24; a Form 2 sector (sound streams, movies) is kept
//! whole as its 2336 bytes. Sector 0 is the image's first.
//!
//! The disc must be the US release, version 1.1, identified in layers (`open`): a disc image, Silent Hill's own files,
//! its SYSTEM.CNF booting the main program file of the known size and hash (the release's fingerprint), every program
//! file of its known size and hash, and every file of the game's file table of its known CRC32 (extract.rs). A refusal
//! says which layer refused (`Refusal`). `data/converted.txt` stamps a whole conversion with the disc's fingerprint and
//! the converter's version; the start-up check reads the stamp alone, so the disc is needed only to convert again
//! (when the converter's version changes).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::index::{self, Entry};

/// Bytes in one raw sector.
pub(crate) const RAW_SECTOR: usize = 2352;
/// Bytes of a Form 1 sector's user data.
pub(crate) const DATA_SECTOR: usize = 2048;
/// Bytes of a sector after its sync and header: subheader and data, as the sound streams and movies are kept.
pub(crate) const XA_SECTOR: usize = 2336;
/// Where a Form 1 sector's user data starts in the raw sector.
const DATA_START: usize = 24;
/// Where the subheader starts.
const SUBHEADER_START: usize = 16;

/// The main program file's name in the disc's root.
pub(crate) const MAIN_PROGRAM: &str = "SLUS_007.07";

/// The converter's version: a new one whenever what it writes changes, so the records are made again (2: the
/// ready-to-draw meshes, layered pictures and skeletons; 3: the meshes' normals face out of their surfaces; 4: the
/// item models' meshes and pictures; 5: the movies' show times in the engine's game frames, no event start; 6: the
/// items' sort keys and the guns' magazines in the tables, the weapons' tables in the 3D tables; 7: the rooms' baked
/// ambient occlusion; 8: the Air Screamer's tables in the places that hold its code; 9: the paper maps' tables and
/// pictures; 10: the items' texts and the inventory's pictures; 11: the no-cast tags and the scan's data: the rooms'
/// parts that cast nothing marked (flat overlays, layers, the painted shadows), each room's open sky, the grounding
/// scan's report; 16: the voice lines' and the files' places on the disc, which time a voice line's start; 17: the ten
/// reverb types' settings from the game's sound library; 18: the movies' last picture held to their last frame's last
/// sector read; 19: the file each record read through the game's file queue was made from, which times a read inside
/// an event; 20: each chunk's own library's models as meshes of their own, which the map's objects draw; 22: the baked
/// key's rays spread over its disc, its shadows' edges by its size; 23: each face's stack, where faces lie in one plane
/// over each other, by the game's drawing order; 24: each room floor face's ground kind from the game's own ground
/// query and our record's metal props, what the weather's drops show where they land; 25: a character's skin (its
/// head, neck and hands by their part names) told from its cloth, for the rain; 26: every normal at the game's own
/// length, which its light takes as it is: the few models with short normals, the alley's wheelchair wheel among them,
/// take that share of the light; 27: every place of the game; 28: the Groaner's tables and the Air Screamer's table of
/// forward moves, in the places that hold their code; 29: the game over's tips; 30: the old town's pictures; 31: the tables
/// each other kind reads beside its anim table, in the places that hold its code; 32: the map's own effects' pictures: the
/// water's, the fire's, the shine's and the drains' wave, baked a layer a step as the chunks' water draws it; 33: the acid's
/// two pictures; 34: the last fight's bolts, bursts and flash;
/// 35: the paper maps' finer pictures, Clear Maps; 36: the resort's pictures; 37: Flauros's tables; 38: Nowhere's first part's pictures;
/// 49: indoors, the key's finer charts hold contact; 39: its second part's; 40: the endings' pictures; 41: every message of a place's table; 42: the hospital's pictures; 43: the fog school's pictures; 44: the other school's pictures; 45: Nowhere's second part's pictures; 46: the results' and credits' pictures; 47: the effects' pictures and the bosses' colours; 48: the other hospital's pictures;
/// 50: nothing baked for a feature set aside (the owner, Nov 10): the meshes without the rooms' occlusion, sky, key,
/// contact, lamps and light grid (7, 22, 49), the parts that cast nothing and the open sky (11), the smooth normals
/// (15), the ground kinds and the skin (24, 25) and the light layers' mark; the paper maps without their finer
/// pictures (35); no grounding scan's report); 53: each spawn set's save word, from its place's table; 55 (51, 52 and
/// 54 are other branches' numbers): each mesh part's place in the game's drawing order among faces at one depth (its
/// model's layer), for faces of two things lying in one plane; 56: every mesh and skeleton listed with the file it is
/// made from (`files/sources`), so the drawing reads them when the game reads that file; 57: 55 and 56 together; 58: the
/// police station's two pictures (the memo and the chalkboard); 59: the items' library's BG_ETC material drawn from the
/// place the game gives it (the save point's notebook); 60: each place's collision triggers, the boxes that lower the
/// ceiling; 61: 58, 59 and 60 together; 68 (62 to 67 are other branches' numbers): the sewers (docs/notes/
/// the-sewers.md): the blood's picture through its colour row 10 (the patch of water in the exit key's shimmer); the
/// drains' wave see-through as its texels are; every mesh material with the fixed place of the drawing order it is
/// drawn at (the drains' water: 20 m), a flat model's subtract held at black; 66: the room of screens' three
/// pictures (map4_s03); 75 (69 to 74 are other branches' numbers): 66 and 68 together; 76: 75 and the attract demos
/// (docs/notes/attract-demos.md): each demo's whole save in its start, its play (a recorded frame a step), and the
/// game's own list of them in the tables; 70: the lake side's two effect pictures, the cracking ground's
/// (TIM/GROUND.TIM, a layer per colour row) and the lighthouse beam's (TIM/LHEFFECT.TIM and its seven blurs, a layer
/// each); 77: 70 and 76 together; 78: each mesh material marked when the game draws its model flat (no light, no fog:
/// the merry-go-round's light, the sewers' water); 80 (79 a folder of another try's): the rain's colour row 105, the
/// weapons' beams' (`rain_band_1`); 81: the antique shop's clock picture (TIM/CLOCKATQ.TIM, docs/notes/shop-clock.md).
const CONVERTER_VERSION: &str = "81";

/// A program file the converter reads tables from, as the US disc version 1.1 holds it (BODYPROG once decrypted).
struct ProgramFile {
    name: &'static str,
    size: usize,
    crc32: u32,
}

/// The program files, by name (the disc's root name for the main program, else its path in the file table).
const PROGRAM_FILES: [ProgramFile; 4] = [
    ProgramFile { name: MAIN_PROGRAM, size: 81_920, crc32: 0x1C2B_2258 },
    ProgramFile { name: "1ST/BODYPROG.BIN", size: 674_560, crc32: 0xC1D0_81E4 },
    ProgramFile { name: "1ST/B_KONAMI.BIN", size: 4_096, crc32: 0x17E5_8B4B },
    ProgramFile { name: "VIN/OPTION.BIN", size: 19_968, crc32: 0x5CDE_A460 },
];

/// The open disc: its image, its root files and the game's file table.
pub(crate) struct State {
    pub(crate) image: Image,
    pub(crate) root: Vec<RootFile>,
    pub(crate) table: Vec<Entry>,
    /// The sector after the root file `HILL`, which the sound-stream folder's files fill (the last runs to it).
    pub(crate) streams_end: u32,
    /// The main program's hash: the release's fingerprint.
    pub(crate) fingerprint: u32,
}

/// Why a disc image is refused, by the layer that refused it (cheapest first): not a disc image at all; the `.bin` a
/// `.cue` names not opened (not there by that name, or the Mac would not let the app read it); an archive or a
/// compressed image, not raw sectors; a disc, but not Silent Hill; Silent Hill, but a release whose facts the converter
/// does not hold; the right release, but a file damaged or the image cut short. Each says what was found, so the player
/// can report it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotAnImage(String),
    Unopened(String),
    Compressed(String),
    NotSilentHill(String),
    OtherRelease(String),
    Damaged(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::NotAnImage(why) => write!(f, "not a disc image this app reads (a .cue or .bin of raw sectors): {why}"),
            Refusal::Unopened(why) => write!(f, "the .bin its cue sheet names did not open (not there by that name, or not ours to read): {why}"),
            Refusal::Compressed(why) => write!(f, "an archive or a compressed disc image, not raw sectors (turn it back into a .bin and .cue): {why}"),
            Refusal::NotSilentHill(why) => write!(f, "a disc image, but not Silent Hill: {why}"),
            Refusal::OtherRelease(why) => write!(f, "Silent Hill, but a release this app does not read yet (it reads the US disc, version 1.1): {why}"),
            Refusal::Damaged(why) => write!(f, "the US Silent Hill disc, but damaged: {why}"),
        }
    }
}

/// The dumps of the US disc version 1.1 known by their image's size in bytes (the whole track as raw sectors).
const KNOWN_SIZES: [u64; 1] = [616_494_480];

/// The game's own data files in the disc's root: a disc without them is not Silent Hill.
const GAME_FILES: [&str; 2] = ["SILENT", "HILL"];

/// Opens and identifies the disc image at `path` in layers, cheapest first: (0) a .cue/.bin of raw sectors holding a
/// disc's file system; (1) its size against the known dumps' (a known size skips nothing: the layers after decide,
/// so a dump padded otherwise is still read); (2) its fingerprint: the game's own files and the main program its
/// SYSTEM.CNF boots, by size and hash, naming the release; (3) every file of the game's file table against its
/// known hash.
pub(crate) fn open(path: &Path) -> Result<State, Refusal> {
    let image = Image::open(path)?;
    let root = image.root_files().map_err(Refusal::NotAnImage)?;
    let known_size = KNOWN_SIZES.contains(&image.len);
    let size = if known_size { format!("{} bytes, a known dump's size", image.len) } else { format!("{} bytes", image.len) };
    if let Some(missing) = GAME_FILES.iter().find(|f| find_root(&root, f).is_err()) {
        return Err(Refusal::NotSilentHill(format!("its root has no {missing} ({size})")));
    }
    let cnf = find_root(&root, "SYSTEM.CNF").map_err(Refusal::NotSilentHill)?;
    let cnf = String::from_utf8_lossy(&image.read_data(cnf.sector, cnf.size as usize).map_err(Refusal::NotAnImage)?).into_owned();
    let boot = cnf.lines().find(|l| l.starts_with("BOOT")).unwrap_or("").trim().to_string();
    if !boot.contains(MAIN_PROGRAM) {
        return Err(Refusal::OtherRelease(format!("its SYSTEM.CNF boots {boot:?} ({size})")));
    }
    let main = find_root(&root, MAIN_PROGRAM).map_err(Refusal::OtherRelease)?;
    let main = image.read_data(main.sector, main.size as usize).map_err(Refusal::Damaged)?;
    check_program(MAIN_PROGRAM, &main).map_err(|e| Refusal::OtherRelease(format!("{e} ({size})")))?;
    let fingerprint = crc32(&main);
    let table = index::read(&main).map_err(Refusal::Damaged)?;
    let hill = find_root(&root, "HILL").map_err(Refusal::NotSilentHill)?;
    let streams_end = hill.sector + hill.sectors();
    let state = State { image, root, table, streams_end, fingerprint };
    crate::extract::check_all(&state).map_err(|e| Refusal::Damaged(format!("{e} ({size})")))?;
    Ok(state)
}

/// A program file's bytes, checked by its size and hash before any table is read from it.
pub(crate) fn program_file(state: &State, name: &str) -> Result<Vec<u8>, String> {
    let bytes = crate::extract::file(state, name)?;
    check_program(name, &bytes)?;
    Ok(bytes)
}

/// Refuses a program file of another size or hash than the US disc version 1.1's.
pub(crate) fn check_program(name: &str, bytes: &[u8]) -> Result<(), String> {
    let Some(known) = PROGRAM_FILES.iter().find(|p| p.name == name) else {
        return Err(format!("{name} is not a program file the converter reads"));
    };
    let crc = crc32(bytes);
    if bytes.len() != known.size || crc != known.crc32 {
        return Err(format!(
            "{name} is {} bytes with hash {crc:08x}, not the US version 1.1's {} bytes with hash {:08x}",
            bytes.len(),
            known.size,
            known.crc32
        ));
    }
    Ok(())
}

/// The CRC32 (IEEE) of `bytes`.
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (n, entry) in t.iter_mut().enumerate() {
            let mut c = n as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *entry = c;
        }
        t
    });
    let mut crc = !0u32;
    for &b in bytes {
        crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// The stamp of what was converted: the disc it came from (its image's length, for a report, and its fingerprint) and
/// the converter's version.
fn stamp(state: &State) -> String {
    format!("disc={}:{:08x}\n{CONVERTER}{CONVERTER_VERSION}\n", state.image.len, state.fingerprint)
}

const CONVERTED: &str = "converted.txt";
const CONVERTER: &str = "converter=";

/// Whether `data` holds a whole conversion by this converter: its stamp alone (written last, so a stamped folder is
/// whole), never the disc, so the app starts without the disc once converted.
pub(crate) fn is_current(data: &Path) -> bool {
    std::fs::read_to_string(data.join(CONVERTED)).is_ok_and(|text| {
        text.lines().any(|l| l.starts_with("disc=")) && text.lines().any(|l| l.strip_prefix(CONVERTER) == Some(CONVERTER_VERSION))
    })
}

/// What the stamp under `data` says its records are: the disc's fingerprint and the converter's version (none: no
/// whole stamp there). The image's length is no part of it: every dump `open` takes holds the same files, each
/// checked by its hash, so the records made from it are the same whatever sectors its image has after them.
pub(crate) fn records_of(data: &Path) -> Option<(String, String)> {
    let text = std::fs::read_to_string(data.join(CONVERTED)).ok()?;
    let disc = text.lines().find_map(|l| l.strip_prefix("disc="))?;
    let fingerprint = disc.rsplit(':').next().filter(|f| !f.is_empty())?;
    let converter = text.lines().find_map(|l| l.strip_prefix(CONVERTER))?;
    Some((fingerprint.to_string(), converter.to_string()))
}

/// Stamps `data` as converted from the disc `state` by this converter.
pub(crate) fn mark_converted(state: &State, data: &Path) -> Result<(), String> {
    std::fs::create_dir_all(data).map_err(|e| format!("{}: {e}", data.display()))?;
    let tmp = data.join(format!("{CONVERTED}.part"));
    std::fs::write(&tmp, stamp(state)).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, data.join(CONVERTED)).map_err(|e| format!("{}: {e}", data.display()))
}

/// A file in the disc's root directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RootFile {
    /// Its name without the version (`;1`) or a trailing dot.
    pub(crate) name: String,
    pub(crate) sector: u32,
    /// Its size as the directory gives it (2048 bytes a sector).
    pub(crate) size: u32,
}

impl RootFile {
    fn sectors(&self) -> u32 {
        self.size.div_ceil(DATA_SECTOR as u32)
    }
}

pub(crate) fn find_root<'a>(root: &'a [RootFile], name: &str) -> Result<&'a RootFile, String> {
    root.iter().find(|f| f.name == name).ok_or_else(|| format!("the disc has no {name}"))
}

/// The disc image: raw sectors read on request.
pub(crate) struct Image {
    file: Mutex<File>,
    len: u64,
    /// The data track's sectors in the file, from its first on.
    sectors: u32,
    /// Where the data track starts in the file (a sector), as its cue sheet's INDEX 01 gives it: 0 unless the file
    /// holds the track's pregap before it.
    first: u32,
}

/// The first bytes of archives and compressed disc images, which the app does not read (the player turns them back
/// into a .bin and .cue): their kind, for a report. Their contents decide, never their names.
const COMPRESSED: [(&[u8], &str); 6] = [
    (b"MComprHD", "a compressed disc image (CHD)"),
    (b"\0PBP", "a compressed disc image (PBP)"),
    (b"ECM\0", "a compressed disc image (ECM)"),
    (b"PK\x03\x04", "a zip archive"),
    (b"7z\xBC\xAF\x27\x1C", "a 7z archive"),
    (b"Rar!\x1A\x07", "a rar archive"),
];

impl Image {
    /// The image at `path`: a .cue's .bin from the sheet's INDEX 01 on, or the file itself; read as its whole raw
    /// sectors (a last one cut short is no sector: what it misses is the layers' to find, a file past the end damaged).
    fn open(path: &Path) -> Result<Image, Refusal> {
        let cue = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cue"));
        let (bin, first) = if cue { bin_of_cue(path).map_err(Refusal::NotAnImage)? } else { (path.to_path_buf(), 0) };
        let file = File::open(&bin).map_err(|e| {
            let why = format!("{}: {e}", bin.display());
            if cue { Refusal::Unopened(why) } else { Refusal::NotAnImage(why) }
        })?;
        let len = file.metadata().map_err(|e| Refusal::NotAnImage(format!("{}: {e}", bin.display())))?.len();
        let mut head = [0u8; 8];
        let read = (&file).take(head.len() as u64).read(&mut head).map_err(|e| Refusal::NotAnImage(format!("{}: {e}", bin.display())))?;
        if let Some((_, kind)) = COMPRESSED.iter().find(|(magic, _)| head[..read].starts_with(magic)) {
            return Err(Refusal::Compressed(format!("{} is {kind}", bin.display())));
        }
        let whole = len / RAW_SECTOR as u64;
        if whole <= first as u64 || whole - first as u64 > u32::MAX as u64 {
            return Err(Refusal::NotAnImage(format!("{} holds no raw image of 2352-byte sectors", bin.display())));
        }
        Ok(Image { file: Mutex::new(file), len, sectors: (whole - first as u64) as u32, first })
    }

    /// `count` raw sectors from `sector` on.
    fn raw_sectors(&self, sector: u32, count: u32) -> Result<Vec<u8>, String> {
        if sector.checked_add(count).is_none_or(|end| end > self.sectors) {
            return Err(format!("sectors {sector}+{count} are past the image's end ({})", self.sectors));
        }
        let mut raw = vec![0; count as usize * RAW_SECTOR];
        let mut file = self.file.lock().map_err(|_| "the disc image's reader failed".to_string())?;
        file.seek(SeekFrom::Start((self.first as u64 + sector as u64) * RAW_SECTOR as u64)).map_err(|e| e.to_string())?;
        file.read_exact(&mut raw).map_err(|e| e.to_string())?;
        Ok(raw)
    }

    /// The first `len` bytes of the user data of the Form 1 sectors from `sector` on.
    pub(crate) fn read_data(&self, sector: u32, len: usize) -> Result<Vec<u8>, String> {
        let count = len.div_ceil(DATA_SECTOR) as u32;
        let raw = self.raw_sectors(sector, count)?;
        let mut data = Vec::with_capacity(count as usize * DATA_SECTOR);
        for s in raw.chunks_exact(RAW_SECTOR) {
            data.extend_from_slice(&s[DATA_START..DATA_START + DATA_SECTOR]);
        }
        data.truncate(len);
        Ok(data)
    }

    /// The `count` sectors from `sector` on as 2336-byte sectors (subheader and data).
    pub(crate) fn read_xa(&self, sector: u32, count: u32) -> Result<Vec<u8>, String> {
        let raw = self.raw_sectors(sector, count)?;
        let mut data = Vec::with_capacity(count as usize * XA_SECTOR);
        for s in raw.chunks_exact(RAW_SECTOR) {
            data.extend_from_slice(&s[SUBHEADER_START..SUBHEADER_START + XA_SECTOR]);
        }
        Ok(data)
    }

    /// The files in the root directory of the ISO 9660 volume (its primary volume descriptor at sector 16).
    fn root_files(&self) -> Result<Vec<RootFile>, String> {
        let pvd = self.read_data(16, DATA_SECTOR)?;
        if &pvd[0..6] != b"\x01CD001" {
            return Err("no ISO 9660 primary volume descriptor at sector 16".into());
        }
        // The root directory's record is at 156: its extent at +2, its size at +10.
        let le = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        let root_sector = le(&pvd, 158);
        let root_size = le(&pvd, 166) as usize;
        let dir = self.read_data(root_sector, root_size)?;
        let mut files = Vec::new();
        for sector in dir.chunks(DATA_SECTOR) {
            let mut at = 0;
            while at < sector.len() && sector[at] != 0 {
                let end = at + sector[at] as usize;
                let Some(record) = sector.get(at..end).filter(|r| r.len() >= 33) else {
                    return Err("a broken record in the root directory".into());
                };
                let name_len = record[32] as usize;
                let name = String::from_utf8_lossy(record.get(33..33 + name_len).unwrap_or(&[])).into_owned();
                // Directories (flag bit 1: "." and ".." among them) are left out.
                if record[25] & 2 == 0 {
                    files.push(RootFile {
                        name: name.split(';').next().unwrap_or("").trim_end_matches('.').to_string(),
                        sector: le(record, 2),
                        size: le(record, 10),
                    });
                }
                at = end;
            }
        }
        Ok(files)
    }
}

/// The `.bin` file a `.cue` sheet names, checked to be one MODE2/2352 track, and where in it the track starts (its
/// INDEX 01, a sector; 0 when the sheet gives none). Only a file in the sheet's own folder (`beside`): a sheet is a
/// stranger's text, and could name any place of the player's computer or of the network. The sheet read as its text: UTF-8 (a leading byte order mark
/// dropped), UTF-16 by its mark, else a byte a letter (an older Windows tool's); its words in any letter case.
fn bin_of_cue(cue: &Path) -> Result<(PathBuf, u32), String> {
    let bytes = std::fs::read(cue).map_err(|e| format!("{}: {e}", cue.display()))?;
    let text = sheet_text(&bytes);
    let mut bin = None;
    let mut tracks = Vec::new();
    let mut first = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = after_word(line, "FILE") {
            let name = match rest.strip_prefix('"') {
                Some(quoted) => quoted.split('"').next().unwrap_or(""),
                None => rest.split_whitespace().next().unwrap_or(""),
            };
            if bin.is_some() {
                return Err("the cue sheet names more than one file".into());
            }
            let name = beside(name).ok_or_else(|| format!("the cue sheet names no file: {name:?}"))?;
            bin = Some(cue.parent().unwrap_or(Path::new(".")).join(name));
        } else if let Some(rest) = after_word(line, "TRACK") {
            tracks.push(rest.split_whitespace().nth(1).unwrap_or("").to_string());
        } else if let Some(rest) = after_word(line, "INDEX") {
            let mut parts = rest.split_whitespace();
            if parts.next().and_then(|n| n.parse::<u32>().ok()) == Some(1) {
                let at = parts.next().unwrap_or("");
                first = Some(sector_of(at).ok_or_else(|| format!("the cue sheet's INDEX 01 is at {at:?}, not minutes:seconds:frames"))?);
            }
        }
    }
    match (bin, tracks.as_slice()) {
        (Some(bin), [mode]) if mode.eq_ignore_ascii_case("MODE2/2352") => Ok((bin, first.unwrap_or(0))),
        (Some(_), _) => Err(format!("the cue sheet's tracks are {tracks:?}, not one MODE2/2352 track")),
        (None, _) => Err("the cue sheet names no file".into()),
    }
}

/// The file's own name in what a cue sheet's FILE names (none: there is none): what follows its last `/` or `\`. Most
/// tools write the name alone; some write the whole path the image had where it was made (Brasero, older Windows tools)
/// or `./` before the name, and the image is beside its sheet all the same. On either system, a sheet being made on the
/// other. (On Windows no name holds a `:`: `C:game.bin` is a drive's.)
fn beside(named: &str) -> Option<&str> {
    let name = named.rsplit(['/', '\\']).next()?;
    let name = if cfg!(windows) { name.rsplit(':').next()? } else { name };
    matches!(Path::new(name).components().next(), Some(std::path::Component::Normal(_))).then_some(name)
}

/// A cue sheet's bytes as text: UTF-8 with its byte order mark dropped, UTF-16 by its mark, else (not UTF-8) each byte
/// a letter of the first 256.
fn sheet_text(bytes: &[u8]) -> String {
    let utf16 = |be: bool| {
        let units = bytes[2..].chunks_exact(2).map(|p| if be { u16::from_be_bytes([p[0], p[1]]) } else { u16::from_le_bytes([p[0], p[1]]) });
        char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, ..] => utf16(false),
        [0xFE, 0xFF, ..] => utf16(true),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_string(),
            Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
        },
    }
}

/// What follows the word `word` (any letter case) at the start of a cue sheet's line, spaces after it skipped.
fn after_word<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let rest = line.get(word.len()..)?;
    (line.get(..word.len())?.eq_ignore_ascii_case(word) && rest.starts_with(char::is_whitespace)).then(|| rest.trim_start())
}

/// A cue sheet's place `mm:ss:ff` as a sector (75 a second).
fn sector_of(at: &str) -> Option<u32> {
    let mut parts = at.split(':').map(|p| p.parse::<u32>().ok());
    let (m, s, f) = (parts.next()??, parts.next()??, parts.next()??);
    (parts.next().is_none() && s < 60 && f < 75).then(|| (m * 60 + s) * 75 + f)
}

/// The player's disc for the tests, opened once: `SH_DISC`, else `disc/Silent Hill (USA).cue` in a folder above this
/// crate (the project's own, read in place, never copied).
#[cfg(test)]
pub(crate) fn test_disc() -> &'static crate::Disc {
    static DISC: std::sync::OnceLock<crate::Disc> = std::sync::OnceLock::new();
    DISC.get_or_init(|| crate::Disc::open(&test_disc_path()).expect("the player's disc opens and checks"))
}

/// Where the tests' disc is (see `test_disc`).
#[cfg(test)]
fn test_disc_path() -> PathBuf {
    let path = std::env::var_os("SH_DISC").map(PathBuf::from).or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .map(|a| a.join("disc").join("Silent Hill (USA).cue"))
            .find(|p| p.exists())
    });
    path.expect("the player's disc: set SH_DISC or keep it in a disc/ folder above the project")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_files_checked() {
        let disc = test_disc();
        let main = program_file(&disc.state, MAIN_PROGRAM).unwrap();
        assert_eq!(main.len(), 81_920);
        for name in ["1ST/BODYPROG.BIN", "1ST/B_KONAMI.BIN", "VIN/OPTION.BIN"] {
            program_file(&disc.state, name).unwrap();
        }
        // Another size, or the same size with one byte changed, is refused.
        assert!(check_program(MAIN_PROGRAM, &main[..main.len() - 1]).is_err());
        let mut changed = main.clone();
        changed[100] ^= 1;
        assert!(check_program(MAIN_PROGRAM, &changed).is_err());
        assert!(check_program("1ST/FONT16.TIM", &main).is_err());
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    /// The stamp: the disc's size and fingerprint and the converter's version; the start-up check reads the stamp
    /// alone (no disc), and another converter's stamp or none is not current.
    #[test]
    fn converted_mark() {
        let state = &test_disc().state;
        let data = std::env::temp_dir().join(format!("sh-convert-mark-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        assert!(!is_current(&data));
        mark_converted(state, &data).unwrap();
        assert!(is_current(&data));
        assert_eq!(std::fs::read_to_string(data.join(CONVERTED)).unwrap(), format!("disc=616494480:1c2b2258\nconverter={CONVERTER_VERSION}\n"));
        assert_eq!(records_of(&data), Some(("1c2b2258".to_string(), CONVERTER_VERSION.to_string())), "the disc and the converter, the length apart");
        std::fs::write(data.join(CONVERTED), "disc=616494480:1c2b2258\nconverter=1\n").unwrap();
        assert!(!is_current(&data));
        assert_eq!(records_of(&data), Some(("1c2b2258".to_string(), "1".to_string())));
        std::fs::write(data.join(CONVERTED), "converter=1\n").unwrap();
        assert_eq!(records_of(&data), None, "no disc named: no whole stamp");
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A dump of the disc with a sector more after its last file (another tool's end of track) is the same disc: taken,
    /// every file of it checked, with the same fingerprint; its stamp differs from the known dump's only in the
    /// image's length. Copies the image beside the test's folder (the disc itself only read). Run on purpose
    /// (`--ignored`): it checks every file of the disc a second time.
    #[test]
    #[ignore = "copies the disc image and checks it whole again"]
    fn a_dump_of_another_length_is_the_same_disc() {
        let known = &test_disc().state;
        let dir = std::env::temp_dir().join(format!("sh-convert-length-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bin = match test_disc_path() {
            cue if cue.extension().is_some_and(|e| e.eq_ignore_ascii_case("cue")) => bin_of_cue(&cue).unwrap().0,
            bin => bin,
        };
        let padded = dir.join("padded.bin");
        std::fs::copy(&bin, &padded).unwrap();
        {
            use std::io::Write;
            std::fs::File::options().append(true).open(&padded).unwrap().write_all(&[0; RAW_SECTOR]).unwrap();
        }
        let other = open(&padded).expect("a dump of another length is taken");
        assert_eq!(other.image.len, known.image.len + RAW_SECTOR as u64);
        assert!(!KNOWN_SIZES.contains(&other.image.len));
        assert_eq!(other.fingerprint, known.fingerprint);
        let (a, b) = (dir.join("known"), dir.join("padded"));
        mark_converted(known, &a).unwrap();
        mark_converted(&other, &b).unwrap();
        let text = |d: &Path| std::fs::read_to_string(d.join(CONVERTED)).unwrap();
        eprintln!("the known dump's stamp: {:?}; the padded dump's: {:?}", text(&a), text(&b));
        assert_ne!(text(&a), text(&b), "the image's length is in the stamp");
        assert_eq!(records_of(&a), Some(("1c2b2258".to_string(), CONVERTER_VERSION.to_string())));
        assert_eq!(records_of(&a), records_of(&b), "the same records");
        if let Some(keep) = std::env::var_os("PADDED_STAMP_OUT") {
            std::fs::copy(b.join(CONVERTED), keep).unwrap();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A small image of raw sectors whose file system's root holds `files` (name, contents), each one sector.
    fn small_image(files: &[(&str, &[u8])]) -> Vec<u8> {
        let sectors = 19 + files.len();
        let mut raw = vec![0u8; sectors * RAW_SECTOR];
        let mut put = |sector: usize, bytes: &[u8]| {
            let at = sector * RAW_SECTOR + DATA_START;
            raw[at..at + bytes.len()].copy_from_slice(bytes);
        };
        let mut pvd = vec![0u8; DATA_SECTOR];
        pvd[..6].copy_from_slice(b"\x01CD001");
        pvd[158..162].copy_from_slice(&18u32.to_le_bytes());
        pvd[166..170].copy_from_slice(&(DATA_SECTOR as u32).to_le_bytes());
        put(16, &pvd);
        let mut dir = Vec::new();
        for (i, (name, contents)) in files.iter().enumerate() {
            let name = format!("{name};1");
            let len = 33 + name.len() + (name.len() + 1) % 2;
            let mut record = vec![0u8; len];
            record[0] = len as u8;
            record[2..6].copy_from_slice(&((19 + i) as u32).to_le_bytes());
            record[10..14].copy_from_slice(&(contents.len() as u32).to_le_bytes());
            record[32] = name.len() as u8;
            record[33..33 + name.len()].copy_from_slice(name.as_bytes());
            dir.extend(record);
            put(19 + i, contents);
        }
        put(18, &dir);
        raw
    }

    /// Each layer refuses what it should, with its own class: not an image (a size of no whole sectors; sectors with
    /// no file system), not Silent Hill (no game files), another release (another main program, or the right name
    /// with another hash). The player's disc passes every layer.
    #[test]
    fn refusals_by_layer() {
        let dir = std::env::temp_dir().join(format!("sh-convert-refusals-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let refused = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            open(&path).err().expect("refused")
        };
        assert!(matches!(refused("cut.bin", &[0; RAW_SECTOR + 1]), Refusal::NotAnImage(_)));
        assert!(matches!(refused("blank.bin", &vec![0; 20 * RAW_SECTOR]), Refusal::NotAnImage(_)));
        let cnf: &[u8] = b"BOOT = cdrom:\\SLUS_007.07;1\r\n";
        assert!(matches!(refused("other.bin", &small_image(&[("SYSTEM.CNF", cnf)])), Refusal::NotSilentHill(_)));
        let other = small_image(&[("SYSTEM.CNF", b"BOOT = cdrom:\\SLES_015.14;1\r\n"), ("SILENT", b"x"), ("HILL", b"x")]);
        let refusal = refused("release.bin", &other);
        assert!(matches!(refusal, Refusal::OtherRelease(ref why) if why.contains("SLES_015.14")), "{refusal}");
        let changed = small_image(&[("SYSTEM.CNF", cnf), ("SILENT", b"x"), ("HILL", b"x"), (MAIN_PROGRAM, b"not the program")]);
        assert!(matches!(refused("changed.bin", &changed), Refusal::OtherRelease(_)));
        let cue = dir.join("two.cue");
        std::fs::write(&cue, "FILE \"a.bin\" BINARY\n  TRACK 01 MODE2/2352\n  TRACK 02 AUDIO\n").unwrap();
        assert!(matches!(open(&cue).err().unwrap(), Refusal::NotAnImage(_)));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(test_disc().state.fingerprint, 0x1C2B_2258);
        assert!(KNOWN_SIZES.contains(&test_disc().state.image.len));
    }

    /// A folder of its own for a test, made fresh.
    fn folder(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sh-convert-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A cue sheet is read as its text whatever a tool saved it as: with a byte order mark, in UTF-16, in an older
    /// Windows code page (a letter of a name past ASCII), its words in lower case; its two refusals stay (more than one
    /// file; anything but one MODE2/2352 track).
    #[test]
    fn a_cue_sheet_saved_by_any_tool_is_read() {
        let dir = folder("sheets");
        let sheet = |name: &str, bytes: Vec<u8>| {
            let cue = dir.join(name);
            std::fs::write(&cue, bytes).unwrap();
            bin_of_cue(&cue)
        };
        let text = "FILE \"a.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n";
        assert_eq!(sheet("plain.cue", text.into()), Ok((dir.join("a.bin"), 0)));
        assert_eq!(sheet("mark.cue", [&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat()), Ok((dir.join("a.bin"), 0)), "a byte order mark");
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(sheet("wide.cue", utf16), Ok((dir.join("a.bin"), 0)), "UTF-16");
        let latin: Vec<u8> = b"FILE \"Caf\xE9.bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n".to_vec();
        assert_eq!(sheet("latin.cue", latin), Ok((dir.join("Caf\u{e9}.bin"), 0)), "a Windows code page's letter");
        assert_eq!(sheet("lower.cue", text.to_lowercase().into()), Ok((dir.join("a.bin"), 0)), "words in lower case");
        assert!(sheet("two.cue", "FILE \"a.bin\" BINARY\n TRACK 01 MODE2/2352\n TRACK 02 AUDIO\n".into()).is_err());
        assert!(sheet("files.cue", "FILE \"a.bin\" BINARY\n TRACK 01 MODE2/2352\nFILE \"b.bin\" BINARY\n".into()).is_err());
        assert!(sheet("none.cue", "TRACK 01 MODE2/2352\n".into()).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Whatever a sheet names, the file opened is in the sheet's own folder: the names tools write are as they were, a path
    /// is its last part, and a name that is no file's is refused.
    #[test]
    fn only_a_file_beside_the_sheet_is_opened() {
        let dir = folder("beside");
        let cue = dir.join("game.cue");
        let named = |file: &str| {
            std::fs::write(&cue, format!("FILE {file} BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n")).unwrap();
            bin_of_cue(&cue).map(|(bin, _)| bin)
        };
        for name in ["Silent Hill (USA).bin", "Silent Hill [SLUS-00707] (v1.1).BIN", "Harry's disc, 1 & 2 100% #1.bin", "silent.hill.v1.1.img", ".hidden.bin", "a..b.bin", "Ночь 静岡.bin"] {
            assert_eq!(named(&format!("\"{name}\"")), Ok(dir.join(name)), "as it was: {name}");
        }
        assert_eq!(named("SLUS_007.BIN"), Ok(dir.join("SLUS_007.BIN")), "without quotes");
        for path in [
            "./g a.bin", ".\\g a.bin", "../g a.bin", "..\\..\\g a.bin", "discs/g a.bin", "discs\\g a.bin", "/home/me/g a.bin", "file:///home/me/g a.bin",
            "C:\\Games\\Silent Hill\\g a.bin", "C:/Games/g a.bin", "\\g a.bin", "\\\\pc\\share\\g a.bin", "//pc/share/g a.bin", "\\/pc\\share/g a.bin",
            "\\\\pc@80\\share\\g a.bin", "\\\\?\\UNC\\pc\\share\\g a.bin", "\\\\?\\C:\\g a.bin", "\\\\.\\pipe\\g a.bin", "\\??\\UNC\\pc\\share\\g a.bin",
        ] {
            assert_eq!(named(&format!("\"{path}\"")), Ok(dir.join("g a.bin")), "{path}");
        }
        for none in ["", ".", "..", "discs/", "C:\\", "\\\\pc\\share\\", "discs\\.."] {
            assert!(named(&format!("\"{none}\"")).is_err(), "no file: {none:?}");
        }
        // (A drive's own folder, and a file's second stream.)
        #[cfg(windows)]
        for (path, name) in [("C:g a.bin", "g a.bin"), ("g a.bin:more", "more")] {
            assert_eq!(named(&format!("\"{path}\"")), Ok(dir.join(name)), "{path}");
        }
        // The image opened by a path that led elsewhere is the one beside the sheet.
        std::fs::write(dir.join("g a.bin"), small_image(&[("SYSTEM.CNF", b"BOOT = x")])).unwrap();
        named("\"\\\\pc\\share\\g a.bin\"").unwrap();
        assert!(matches!(open(&cue).err().expect("refused"), Refusal::NotSilentHill(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A .bin that holds its track's pregap before it (the sheet's INDEX 01 after 0) is read from INDEX 01 on: its file
    /// system found, the image read as from its track's first sector.
    #[test]
    fn a_bin_with_its_pregap_is_read_from_index_01() {
        let dir = folder("pregap");
        let cnf: &[u8] = b"BOOT = cdrom:\\SLUS_007.07;1\r\n";
        let image = small_image(&[("SYSTEM.CNF", cnf)]);
        std::fs::write(dir.join("gap.bin"), [vec![0u8; 150 * RAW_SECTOR], image].concat()).unwrap();
        let cue = dir.join("gap.cue");
        std::fs::write(&cue, "FILE \"gap.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 00 00:00:00\n    INDEX 01 00:02:00\n").unwrap();
        let refusal = open(&cue).err().expect("refused");
        assert!(matches!(refusal, Refusal::NotSilentHill(_)), "its file system read from INDEX 01: {refusal}");
        assert_eq!(sector_of("00:02:00"), Some(150));
        assert_eq!(sector_of("01:00:74"), Some(4574));
        assert_eq!(sector_of("00:60:00"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The .bin a .cue names that does not open (another name beside it, or not ours to read) is said as such, not
    /// as no disc image.
    #[test]
    fn a_bin_beside_a_cue_that_does_not_open_is_said() {
        let dir = folder("unopened");
        std::fs::write(dir.join("renamed.bin"), small_image(&[])).unwrap();
        let cue = dir.join("game.cue");
        std::fs::write(&cue, "FILE \"Silent Hill (USA).bin\" BINARY\n  TRACK 01 MODE2/2352\n").unwrap();
        let refusal = open(&cue).err().expect("refused");
        assert!(matches!(refusal, Refusal::Unopened(ref why) if why.contains("Silent Hill (USA).bin")), "{refusal}");
        // (Not ours to read: by the Mac's way of saying so.)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = dir.join("locked.bin");
            std::fs::write(&locked, small_image(&[])).unwrap();
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
            let cue = dir.join("locked.cue");
            std::fs::write(&cue, "FILE \"locked.bin\" BINARY\n  TRACK 01 MODE2/2352\n").unwrap();
            let refusal = open(&cue).err().expect("refused");
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert!(matches!(refusal, Refusal::Unopened(ref why) if why.contains("ermission")), "{refusal}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An archive or a compressed disc image is said as such, by its first bytes, whatever its name.
    #[test]
    fn a_compressed_image_is_said() {
        let dir = folder("compressed");
        for (i, (magic, _)) in COMPRESSED.iter().enumerate() {
            let path = dir.join(format!("game-{i}.bin"));
            std::fs::write(&path, [magic.to_vec(), vec![0; 20 * RAW_SECTOR]].concat()).unwrap();
            let refusal = open(&path).err().expect("refused");
            assert!(matches!(refusal, Refusal::Compressed(_)), "{refusal}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An image cut short (its length no whole number of sectors) is read as the sectors it has: the layers find what
    /// it misses, so a disc image's file system is still found, not refused as no disc image.
    #[test]
    fn a_cut_image_is_read_as_far_as_it_goes() {
        let dir = folder("cut");
        let cnf: &[u8] = b"BOOT = cdrom:\\SLUS_007.07;1\r\n";
        let image = small_image(&[("SYSTEM.CNF", cnf), ("PAD", b"x")]);
        let cut = dir.join("cut.bin");
        std::fs::write(&cut, &image[..image.len() - 1000]).unwrap();
        let refusal = open(&cut).err().expect("refused");
        assert!(matches!(refusal, Refusal::NotSilentHill(_)), "{refusal}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The player's disc cut short half way (an unpacking stopped, a copy ended early) is refused as damaged, not as no disc
    /// image. Copies the disc image beside the test's folder (the disc itself only read). Run on purpose (`--ignored`).
    #[test]
    #[ignore = "copies the disc image"]
    fn the_disc_cut_short_is_damaged() {
        let dir = folder("cut-disc");
        let bin = match test_disc_path() {
            cue if cue.extension().is_some_and(|e| e.eq_ignore_ascii_case("cue")) => bin_of_cue(&cue).unwrap().0,
            bin => bin,
        };
        let cut = dir.join("cut.bin");
        let len = std::fs::metadata(&bin).unwrap().len();
        std::io::copy(&mut std::fs::File::open(&bin).unwrap().take(len / 2 + 1000), &mut std::fs::File::create(&cut).unwrap()).unwrap();
        let refusal = open(&cut).err().expect("refused");
        assert!(matches!(refusal, Refusal::Damaged(_)), "{refusal}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
