//! The Remaster's third addition to this folder (vendor/wgpu-hal-25.0.2.md): each program's first compile stage carried
//! in a file of our own (the programs file), so the Mac makes only the second stage and no Metal text is written.
//!
//! As published, every pipeline made writes each of its stages' whole Metal text again (naga: process_overrides, then
//! the text) and has Metal compile it (the first stage: the text to Apple's intermediate form; the Mac's store answers
//! by the text when it has it). That is five sixths of the time a mix of settings takes to make, and nearly all of
//! the time one takes to read back once made. The intermediate form is the same for every Apple chip.
//!
//! With a programs file: what the text is made from (the module, the entry point, the constants it reads, the
//! pipeline's resource map and vertex buffers, the device's Metal version and checks) gives a key; the file holds, by
//! key, the stage compiled ahead (a .metallib made by Xcode's metal with the names kept, the same intermediate form the
//! Mac's own compile gives) and the few facts the text's making gave (the function's name, the sizes), packed small (zstd
//! with one dictionary for the whole file: the libraries are much alike, a ninth of their size that way). A key in the
//! file: the library is loaded from it, nothing written, nothing compiled. A key not in it, or a library the Mac will
//! not load: today's way exactly, counted. The file is made from the very build it ships with (tools/pack-programs.sh):
//! the keys are that build's.
//!
//!   SH_PROGRAMS=off          no file, today's way
//!   SH_PROGRAMS=read:FILE    FILE as the programs file (else the one `set_file` named, if any)
//!   SH_PROGRAMS=dump:DIR     each stage made today's way has its text and facts written to DIR/<key>.metal and .info
//!                            (with a programs file named besides: only the stages it does not hold)
//!   SH_PROGRAMS_SECOND=refuse  (a check) every pipeline of stages loaded from the file is taken as one the Mac did
//!                            not make: each is made again from its text (`not_made`)
//! A pipeline of loaded stages that the Mac then does not make (the second compile stage) is made again of stages made
//! from their text, today's way (device.rs, create_render_pipeline and create_compute_pipeline), counted and said once.
//! `dry_here`: on this thread nothing is compiled and no pipeline made (a stand-in answers): for listing every text.

use core::fmt::Write as _;
use core::hash::Hash as _;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::borrow::ToOwned as _;
use std::path::PathBuf;
use std::string::{String, ToString as _};
use std::sync::OnceLock;
use std::vec::Vec;
use std::{eprintln, format};

/// What the keys are made with: changed whenever the text a key stands for could change (naga, this folder).
const SALT: &[u8] = b"Remaster programs 1, naga 25.0.1, wgpu-hal 25.0.2";
const MAGIC: &[u8; 8] = b"SHPROGS2";

/// FNV-1a, 128 bits: the same on every Mac and in every build.
pub(super) struct Fnv(u128);

impl Fnv {
    pub(super) const fn new() -> Self {
        Self(0x6c62272e07bb014262b821756295c58d)
    }
    fn bytes(&mut self, bytes: &[u8]) {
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
pub(super) fn module_id(module: &naga::Module) -> u128 {
    let mut h = Fnv::new();
    let _ = write!(h, "{module:?}");
    h.0
}

/// What a stage's text is made from.
pub(super) struct Ask<'a> {
    pub module: u128,
    pub stage: naga::ShaderStage,
    pub entry: &'a str,
    /// The constants the entry point reads (reads.rs), with their values.
    pub constants: &'a naga::back::PipelineConstants,
    pub resources: &'a naga::back::msl::EntryPointResources,
    pub mappings: &'a [naga::back::msl::VertexBufferMapping],
    /// Bounds checks, the workgroup memory zeroed, loops bounded, the point size forced, invariance preserved.
    pub flags: [bool; 5],
    pub lang: (u8, u8),
}

impl Ask<'_> {
    pub(super) fn key(&self) -> u128 {
        let mut h = Fnv::new();
        h.bytes(SALT);
        h.bytes(&self.module.to_le_bytes());
        h.bytes(&[match self.stage {
            naga::ShaderStage::Vertex => 0,
            naga::ShaderStage::Fragment => 1,
            naga::ShaderStage::Compute => 2,
            _ => 3,
        }]);
        h.bytes(self.entry.as_bytes());
        h.bytes(&[0]);
        let mut constants: Vec<(&str, u64)> = self.constants.iter().map(|(k, v)| (k.as_str(), v.to_bits())).collect();
        constants.sort_unstable();
        for (name, bits) in constants {
            h.bytes(name.as_bytes());
            h.bytes(&[0]);
            h.bytes(&bits.to_le_bytes());
        }
        h.bytes(&[1]);
        self.resources.hash(&mut h);
        self.mappings.hash(&mut h);
        h.bytes(&[self.flags[0] as u8, self.flags[1] as u8, self.flags[2] as u8, self.flags[3] as u8, self.flags[4] as u8, self.lang.0, self.lang.1]);
        h.0
    }
}

/// What the text's making gives besides the text.
pub(super) struct Facts {
    pub name: String,
    pub wg_size: [u32; 3],
    pub wg_memory_sizes: Vec<u32>,
    pub sized_bindings: Vec<(u32, u32)>,
    pub immutable_buffer_mask: u64,
}

impl Facts {
    fn write(&self) -> String {
        let list = |v: &[u32]| v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
        let sized = self.sized_bindings.iter().map(|(g, b)| format!("{g}:{b}")).collect::<Vec<_>>().join(" ");
        format!("name {}\nwg {}\nmem {}\nsized {}\nmask {}\n", self.name, list(&self.wg_size), list(&self.wg_memory_sizes), sized, self.immutable_buffer_mask)
    }
    fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let mut line = |word: &str| lines.next()?.strip_prefix(word).map(|rest| rest.trim().to_owned());
        let name = line("name")?;
        let wg: Vec<u32> = line("wg")?.split_whitespace().map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let wg_memory_sizes = line("mem")?.split_whitespace().map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let sized_bindings = line("sized")?.split_whitespace().map(|p| p.split_once(':').and_then(|(g, b)| Some((g.parse().ok()?, b.parse().ok()?)))).collect::<Option<_>>()?;
        let immutable_buffer_mask = line("mask")?.parse().ok()?;
        (wg.len() == 3 && !name.is_empty()).then(|| Self { name, wg_size: [wg[0], wg[1], wg[2]], wg_memory_sizes, sized_bindings, immutable_buffer_mask })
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
        use std::os::unix::fs::FileExt as _;
        let file = std::fs::File::open(path).ok()?;
        let mut head = [0u8; 16];
        file.read_exact_at(&mut head, 0).ok()?;
        if &head[..8] != MAGIC {
            return None;
        }
        let n = u32::from_le_bytes([head[8], head[9], head[10], head[11]]) as usize;
        let dictionary_len = u32::from_le_bytes([head[12], head[13], head[14], head[15]]) as usize;
        let mut dictionary = std::vec![0u8; dictionary_len];
        file.read_exact_at(&mut dictionary, 16).ok()?;
        let mut lines = std::vec![0u8; n * 40];
        file.read_exact_at(&mut lines, 16 + dictionary_len as u64).ok()?;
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
    fn get(&self, key: u128) -> Option<(Facts, Vec<u8>)> {
        use std::os::unix::fs::FileExt as _;
        let (_, at, packed, facts, whole) = self.index[self.index.binary_search_by_key(&key, |l| l.0).ok()?];
        let mut bytes = std::vec![0u8; packed as usize];
        self.file.read_exact_at(&mut bytes, at).ok()?;
        let mut unpack = match &self.dictionary {
            Some(d) => zstd::bulk::Decompressor::with_prepared_dictionary(d).ok()?,
            None => zstd::bulk::Decompressor::new().ok()?,
        };
        let mut bytes = unpack.decompress(&bytes, whole as usize).ok()?;
        if bytes.len() != whole as usize || facts > whole {
            return None;
        }
        let read = Facts::read(core::str::from_utf8(&bytes[..facts as usize]).ok()?)?;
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
    matches!(mode(), Mode::Read(_) | Mode::Dump(_, _, Some(_)))
}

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
pub(super) fn on() -> bool {
    !matches!(mode(), Mode::Off)
}

/// The stage of `key` from the programs file: its library, its function and its facts. None: make it today's way.
pub(super) fn load(device: &metal::DeviceRef, key: u128) -> Option<(metal::Library, metal::Function, Facts)> {
    let (Mode::Read(file) | Mode::Dump(_, _, Some(file))) = mode() else { return None };
    let Some((facts, bytes)) = file.get(key) else {
        old_way(1, 1);
        return None;
    };
    let loaded = device.new_library_with_data(&bytes).and_then(|library| library.get_function(&facts.name, None).map(|f| (library, f)));
    match loaded {
        Ok((library, function)) => {
            COUNTS[0].fetch_add(1, Relaxed);
            Some((library, function, facts))
        }
        Err(e) => {
            if old_way(2, 1) == 0 {
                eprintln!("[programs] this Mac does not load the carried programs ({e}): made as before");
            }
            None
        }
    }
}

/// A pipeline of `stages` stages loaded from the file that the Mac then did not make (`error`: the second compile
/// stage's, or whatever stopped it): its stages are made from their text, today's way, by the caller; here they are
/// counted with those the Mac did not load, no longer with those loaded. Said once.
pub(super) fn not_made(stages: u32, error: &dyn core::fmt::Display) {
    static SAID: AtomicBool = AtomicBool::new(false);
    COUNTS[0].fetch_sub(u64::from(stages), Relaxed);
    old_way(2, u64::from(stages));
    if !SAID.swap(true, Relaxed) {
        eprintln!("[programs] this Mac makes no pipeline of the carried programs ({error}): made from their text as before");
    }
}

/// (A check, SH_PROGRAMS_SECOND=refuse) Every pipeline of stages loaded from the file is taken as one the Mac did not
/// make, so the fall-back (`not_made`) runs for each.
pub(super) fn second_refused() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("SH_PROGRAMS_SECOND").is_ok_and(|v| v == "refuse"))
}

/// (SH_PROGRAMS=dump) The text and facts of `key` written down, once; a key that stands for two texts is said.
pub(super) fn dump(key: u128, source: &str, facts: &Facts) {
    let Mode::Dump(dir, seen, _) = mode() else { return };
    let text = {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        source.hash(&mut h);
        core::hash::Hasher::finish(&h)
    };
    match seen.lock().insert(key, text) {
        None => {
            let _ = std::fs::write(dir.join(format!("{key:032x}.metal")), source);
            let _ = std::fs::write(dir.join(format!("{key:032x}.info")), facts.write());
        }
        Some(before) if before != text => {
            eprintln!("[programs] KEY CLASH {key:032x}: two texts under one key");
            let _ = std::fs::write(dir.join(format!("{key:032x}.clash")), source);
        }
        Some(_) => {}
    }
}

std::thread_local! {
    static DRY: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// On this thread, from now (until turned off): no text compiled and no pipeline made, a stand-in answers each; the
/// texts are still written and listed (SH_PROGRAMS=dump). For listing every program's text; a stand-in is never drawn.
pub fn dry_here(on: bool) {
    DRY.with(|d| d.set(on));
}

pub(super) fn dry() -> bool {
    DRY.with(|d| d.get())
}

pub(super) struct StandIn {
    pub library: metal::Library,
    pub vertex: metal::Function,
    pub fragment: metal::Function,
    pub compute: metal::Function,
    pub render: metal::RenderPipelineState,
    pub computing: metal::ComputePipelineState,
}

/// The stand-in a dry thread is answered with.
pub(super) fn stand_in(device: &metal::DeviceRef) -> &'static StandIn {
    static MADE: OnceLock<StandIn> = OnceLock::new();
    MADE.get_or_init(|| {
        let source = "#include <metal_stdlib>\nusing namespace metal;\nstruct V { float4 p [[position]]; };\nvertex V stand_v(uint i [[vertex_id]]) { V o; o.p = float4(0.0); return o; }\nfragment float4 stand_f() { return float4(0.0); }\nkernel void stand_c() {}\n";
        let library = device.new_library_with_source(source, &metal::CompileOptions::new()).expect("the stand-in's library");
        let function = |name: &str| library.get_function(name, None).expect("the stand-in's function");
        let (vertex, fragment, compute) = (function("stand_v"), function("stand_f"), function("stand_c"));
        let descriptor = metal::RenderPipelineDescriptor::new();
        descriptor.set_vertex_function(Some(&vertex));
        descriptor.set_fragment_function(Some(&fragment));
        descriptor.color_attachments().object_at(0).expect("an attachment").set_pixel_format(metal::MTLPixelFormat::BGRA8Unorm);
        let render = device.new_render_pipeline_state(&descriptor).expect("the stand-in's pipeline");
        let descriptor = metal::ComputePipelineDescriptor::new();
        descriptor.set_compute_function(Some(&compute));
        let computing = device.new_compute_pipeline_state(&descriptor).expect("the stand-in's compute pipeline");
        StandIn { library, vertex, fragment, compute, render, computing }
    })
}
