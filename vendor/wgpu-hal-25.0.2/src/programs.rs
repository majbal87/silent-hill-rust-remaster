//! The programs file, for every system (vendor/wgpu-hal-25.0.2.md): each drawing program's first compile stage carried
//! ready made in a file of our own, found by a key. Here what the systems share: the key's hash, the file's form and its
//! reading, which way was asked for, the counts, the listing. What a key is made of, and how a stage is loaded, is each
//! system's own: metal/programs.rs (why the file, and SH_PROGRAMS) and dx12/programs.rs.

use core::fmt::Write as _;
use core::hash::Hash as _;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::vec::Vec;
use std::{eprintln, format};

const MAGIC: &[u8; 8] = b"SHPROGS2";

/// FNV-1a, 128 bits: the same on every computer and in every build.
pub(crate) struct Fnv(pub(crate) u128);

impl Fnv {
    pub(crate) const fn new() -> Self {
        Self(0x6c62272e07bb014262b821756295c58d)
    }
    pub(crate) fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u128;
            self.0 = self.0.wrapping_mul(0x0000000001000000000000000000013B);
        }
    }
}

impl core::hash::Hasher for Fnv {
    fn write(&mut self, bytes: &[u8]) {
        self.bytes(bytes);
    }
    fn finish(&self) -> u64 {
        (self.0 as u64) ^ ((self.0 >> 64) as u64)
    }
}

impl core::fmt::Write for Fnv {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.bytes(s.as_bytes());
        Ok(())
    }
}

/// A module's own part of the key: everything naga holds of it.
pub(crate) fn module_id(module: &naga::Module) -> u128 {
    let mut h = Fnv::new();
    let _ = write!(h, "{module:?}");
    h.0
}

/// `bytes` filled from `at` in the file, wherever another thread reads it.
fn read_at(file: &std::fs::File, bytes: &mut [u8], at: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::FileExt::read_exact_at(file, bytes, at);
    #[cfg(windows)]
    {
        let mut done = 0;
        while done < bytes.len() {
            match std::os::windows::fs::FileExt::seek_read(file, &mut bytes[done..], at + done as u64)? {
                0 => return Err(std::io::ErrorKind::UnexpectedEof.into()),
                n => done += n,
            }
        }
        Ok(())
    }
}

/// The programs file: the magic, how many, the dictionary's length; the dictionary; a line each sorted by key (key, where,
/// the packed length, the facts' length, the length unpacked); then each program packed, its facts and its library.
struct File {
    file: std::fs::File,
    dictionary: Option<zstd::dict::DecoderDictionary<'static>>,
    index: Vec<(u128, u64, u32, u32, u32)>,
}

impl File {
    fn open(path: &std::path::Path) -> Option<Self> {
        let file = std::fs::File::open(path).ok()?;
        let mut head = [0u8; 16];
        read_at(&file, &mut head, 0).ok()?;
        if &head[..8] != MAGIC {
            return None;
        }
        let n = u32::from_le_bytes([head[8], head[9], head[10], head[11]]) as usize;
        let dictionary_len = u32::from_le_bytes([head[12], head[13], head[14], head[15]]) as usize;
        let mut dictionary = std::vec![0u8; dictionary_len];
        read_at(&file, &mut dictionary, 16).ok()?;
        let mut lines = std::vec![0u8; n * 40];
        read_at(&file, &mut lines, 16 + dictionary_len as u64).ok()?;
        let index: Vec<(u128, u64, u32, u32, u32)> = lines
            .chunks_exact(40)
            .map(|l| {
                let (mut key, mut at) = ([0u8; 16], [0u8; 8]);
                key.copy_from_slice(&l[..16]);
                at.copy_from_slice(&l[16..24]);
                let n = |from: usize| u32::from_le_bytes([l[from], l[from + 1], l[from + 2], l[from + 3]]);
                (u128::from_le_bytes(key), u64::from_le_bytes(at), n(24), n(28), n(32))
            })
            .collect();
        let dictionary = (!dictionary.is_empty()).then(|| zstd::dict::DecoderDictionary::copy(&dictionary));
        index.is_sorted_by_key(|l| l.0).then_some(Self { file, dictionary, index })
    }
    fn get<F>(&self, key: u128, facts_of: impl Fn(&str) -> Option<F>) -> Option<(F, Vec<u8>)> {
        let (_, at, packed, facts, whole) = self.index[self.index.binary_search_by_key(&key, |l| l.0).ok()?];
        let mut bytes = std::vec![0u8; packed as usize];
        read_at(&self.file, &mut bytes, at).ok()?;
        let mut unpack = match &self.dictionary {
            Some(d) => zstd::bulk::Decompressor::with_prepared_dictionary(d).ok()?,
            None => zstd::bulk::Decompressor::new().ok()?,
        };
        let mut bytes = unpack.decompress(&bytes, whole as usize).ok()?;
        if bytes.len() != whole as usize || facts > whole {
            return None;
        }
        let read = facts_of(core::str::from_utf8(&bytes[..facts as usize]).ok()?)?;
        bytes.drain(..facts as usize);
        Some((read, bytes))
    }
}

enum Mode {
    Off,
    Read(File),
    /// Texts listed; with a file besides, only those it does not hold.
    Dump(PathBuf, parking_lot::Mutex<hashbrown::HashMap<u128, u64>>, Option<File>),
}

static NAMED: OnceLock<PathBuf> = OnceLock::new();
static MODE: OnceLock<Mode> = OnceLock::new();
/// Stages loaded from the file; stages not in it (made today's way); stages in it the Mac did not load, or loaded and
/// then made no pipeline of (the same).
static COUNTS: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

std::thread_local! {
    /// The stages this thread made today's way though a programs file is read (`old_way_here`).
    static OLD_WAY: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// `n` more stages made today's way though a programs file is read (`which` of `COUNTS`: 1 not in it, 2 not taken by
/// the Mac), counted for all and for this thread. How many of that kind there were before.
fn old_way(which: usize, n: u64) -> u64 {
    OLD_WAY.with(|o| o.set(o.get() + n));
    COUNTS[which].fetch_add(n, Relaxed)
}

/// How many stages this thread made today's way so far though a programs file is read: those the file does not hold,
/// those the Mac did not load, those it loaded and then made no pipeline of.
pub fn old_way_here() -> u64 {
    OLD_WAY.with(|o| o.get())
}

/// The programs file to use, named before the first program is made (the app's own, inside its bundle).
pub fn set_file(path: PathBuf) {
    let _ = NAMED.set(path);
}

/// Stages loaded from the programs file, stages it does not hold, stages it holds that the Mac did not load or made no
/// pipeline of.
pub fn counts() -> [u64; 3] {
    [COUNTS[0].load(Relaxed), COUNTS[1].load(Relaxed), COUNTS[2].load(Relaxed)]
}

/// Whether a programs file is read: a stage whose key it holds is loaded from it (the lookup's own condition, so the
/// two never disagree); false with none, or with SH_PROGRAMS=off.
pub fn reading() -> bool {
    !ASIDE.load(Relaxed) && matches!(mode(), Mode::Read(_) | Mode::Dump(_, _, Some(_)))
}

/// The card is drawn on another way than the one the file is made for (Vulkan on Windows): no file is read.
pub fn set_aside() {
    ASIDE.store(true, Relaxed);
}

static ASIDE: AtomicBool = AtomicBool::new(false);

fn mode() -> &'static Mode {
    MODE.get_or_init(|| {
        let asked = std::env::var("SH_PROGRAMS").unwrap_or_default();
        let read = |path: &std::path::Path| match File::open(path) {
            Some(file) => {
                eprintln!("[programs] {}: {} programs' first stage carried", path.display(), file.index.len());
                Mode::Read(file)
            }
            None => {
                eprintln!("[programs] {}: not a programs file, every program made as before", path.display());
                Mode::Off
            }
        };
        if asked == "off" {
            Mode::Off
        } else if let Some(dir) = asked.strip_prefix("dump:") {
            let _ = std::fs::create_dir_all(dir);
            Mode::Dump(PathBuf::from(dir), Default::default(), NAMED.get().and_then(|p| File::open(p)))
        } else if let Some(file) = asked.strip_prefix("read:") {
            read(std::path::Path::new(file))
        } else if let Some(path) = NAMED.get().filter(|p| p.exists()) {
            read(path)
        } else {
            Mode::Off
        }
    })
}

/// Whether a key is of any use (a file read or texts listed).
#[cfg(metal)]
pub(crate) fn on() -> bool {
    !matches!(mode(), Mode::Off)
}

/// The stage of `key` as the programs file holds it: its facts (as `facts_of` reads them) and its library. None: no file
/// is read, or the file does not hold it (counted).
pub(crate) fn held<F>(key: u128, facts_of: impl Fn(&str) -> Option<F>) -> Option<(F, Vec<u8>)> {
    let (Mode::Read(file) | Mode::Dump(_, _, Some(file))) = mode() else { return None };
    let held = file.get(key, facts_of);
    if held.is_none() {
        old_way(1, 1);
    }
    held
}

/// A stage the file holds was loaded.
pub(crate) fn loaded() {
    COUNTS[0].fetch_add(1, Relaxed);
}

/// A stage the file holds that the system did not load (`error`): made today's way by the caller. Said once.
#[cfg(metal)]
pub(crate) fn not_loaded(error: &dyn core::fmt::Display) {
    if old_way(2, 1) == 0 {
        eprintln!("[programs] {SYSTEM} does not load the carried programs ({error}): made as before");
    }
}

/// The system, as the lines name it.
const SYSTEM: &str = if cfg!(target_vendor = "apple") { "this Mac" } else { "this PC" };

/// A pipeline of `stages` stages loaded from the file that the system then did not make (`error`: the second compile
/// stage's, or whatever stopped it): its stages are made from their text, today's way, by the caller; here they are
/// counted with those the Mac did not load, no longer with those loaded. Said once.
pub(crate) fn not_made(stages: u32, error: &dyn core::fmt::Display) {
    static SAID: AtomicBool = AtomicBool::new(false);
    COUNTS[0].fetch_sub(u64::from(stages), Relaxed);
    old_way(2, u64::from(stages));
    if !SAID.swap(true, Relaxed) {
        eprintln!("[programs] {SYSTEM} makes no pipeline of the carried programs ({error}): made from their text as before");
    }
}

/// (A check, SH_PROGRAMS_SECOND=refuse) Every pipeline of stages loaded from the file is taken as one the Mac did not
/// make, so the fall-back (`not_made`) runs for each.
pub(crate) fn second_refused() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("SH_PROGRAMS_SECOND").is_ok_and(|v| v == "refuse"))
}

/// (SH_PROGRAMS=dump) The text (`<key>.<kind>`) and facts of `key` written down, once; a key that stands for two texts is said.
pub(crate) fn dump(key: u128, kind: &str, source: &str, facts: &str) {
    let Mode::Dump(dir, seen, _) = mode() else { return };
    let text = {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        source.hash(&mut h);
        core::hash::Hasher::finish(&h)
    };
    match seen.lock().insert(key, text) {
        None => {
            let _ = std::fs::write(dir.join(format!("{key:032x}.{kind}")), source);
            let _ = std::fs::write(dir.join(format!("{key:032x}.info")), facts);
        }
        Some(before) if before != text => {
            eprintln!("[programs] KEY CLASH {key:032x}: two texts under one key");
            let _ = std::fs::write(dir.join(format!("{key:032x}.clash")), source);
        }
        Some(_) => {}
    }
}

/// The stages made in this run, by key, kept: Direct3D 12 and Vulkan write and compile a stage's text again for every
/// pipeline that has it (the Mac's Metal keeps what it compiled by itself).
#[cfg(windows)]
pub(crate) struct Made(parking_lot::Mutex<hashbrown::HashMap<u128, std::sync::Arc<[u8]>>>);

#[cfg(windows)]
impl Made {
    pub(crate) fn new() -> Self {
        Self(Default::default())
    }

    /// The stage of `key`, made by `make` when it was not yet.
    pub(crate) fn stage<E>(&self, key: u128, make: impl FnOnce() -> Result<Vec<u8>, E>) -> Result<std::sync::Arc<[u8]>, E> {
        if let Some(held) = self.0.lock().get(&key) {
            return Ok(held.clone());
        }
        // (Made with the lock let go: two threads may make the same stage at once, alike; none waits for another's.)
        let made: std::sync::Arc<[u8]> = make()?.into();
        Ok(self.0.lock().entry(key).or_insert(made).clone())
    }
}

/// A stage's text and how it is compiled, as a key of `Made`.
#[cfg(windows)]
pub(crate) fn text_key(parts: &[&str]) -> u128 {
    let mut h = Fnv::new();
    for part in parts {
        h.bytes(part.as_bytes());
        h.bytes(&[0]);
    }
    h.0
}

/// (SH_PROGRAMS=dump) Whether the text of `key` is written down already.
#[cfg(windows)]
pub(crate) fn listed(key: u128) -> bool {
    matches!(mode(), Mode::Dump(_, seen, _) if seen.lock().contains_key(&key))
}

/// What a module's stages are made for: its own part of the key and the constants each entry point reaches (read once).
#[cfg(windows)]
#[derive(Debug, Default)]
pub struct Facts {
    id: OnceLock<u128>,
    reads: OnceLock<crate::reads::Reads>,
}

#[cfg(windows)]
impl Facts {
    pub(crate) fn id(&self, module: &naga::Module) -> u128 {
        *self.id.get_or_init(|| module_id(module))
    }

    /// The constants `entry` reaches, of those a pipeline names (reads.rs).
    pub(crate) fn constants(&self, module: &naga::Module, stage: naga::ShaderStage, entry: &str, all: &naga::back::PipelineConstants) -> naga::back::PipelineConstants {
        self.reads.get_or_init(|| crate::reads::Reads::of(module)).narrow(stage, entry, all)
    }
}

/// What a stage is made from, as Direct3D 12's and Vulkan's keys have it: `with` is what the system adds.
#[cfg(windows)]
pub(crate) fn key(salt: &str, module: u128, stage: naga::ShaderStage, entry: &str, constants: &naga::back::PipelineConstants, with: core::fmt::Arguments<'_>) -> u128 {
    let mut h = Fnv::new();
    h.bytes(salt.as_bytes());
    h.bytes(&module.to_le_bytes());
    h.bytes(&[match stage {
        naga::ShaderStage::Vertex => 0,
        naga::ShaderStage::Fragment => 1,
        naga::ShaderStage::Compute => 2,
        _ => 3,
    }]);
    h.bytes(entry.as_bytes());
    h.bytes(&[0]);
    let mut constants: Vec<(&str, u64)> = constants.iter().map(|(k, v)| (k.as_str(), v.to_bits())).collect();
    constants.sort_unstable();
    for (name, bits) in constants {
        h.bytes(name.as_bytes());
        h.bytes(&[0]);
        h.bytes(&bits.to_le_bytes());
    }
    h.bytes(&[1]);
    let _ = h.write_fmt(with);
    h.0
}

std::thread_local! {
    static DRY: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// On this thread, from now (until turned off): no text compiled and no pipeline made, a stand-in answers each; the
/// texts are still written and listed (SH_PROGRAMS=dump). For listing every program's text; a stand-in is never drawn.
pub fn dry_here(on: bool) {
    DRY.with(|d| d.set(on));
}

pub(crate) fn dry() -> bool {
    DRY.with(|d| d.get())
}

