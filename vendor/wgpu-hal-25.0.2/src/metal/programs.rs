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

use core::hash::Hash as _;
use std::borrow::ToOwned as _;
use std::string::{String, ToString as _};
use std::sync::OnceLock;
use std::vec::Vec;
use std::format;

// (What every system shares: the file's form and reading, the counts, the listing.)
use crate::programs::{Fnv, held, loaded, not_loaded};
pub(super) use crate::programs::{dry, module_id, not_made, on, second_refused};
pub use crate::programs::{counts, dry_here, old_way_here, reading, set_file};

/// What the keys are made with: changed whenever the text a key stands for could change (naga, this folder).
const SALT: &[u8] = b"Remaster programs 1, naga 25.0.1, wgpu-hal 25.0.2";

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

/// The stage of `key` from the programs file: its library, its function and its facts. None: make it today's way.
pub(super) fn load(device: &metal::DeviceRef, key: u128) -> Option<(metal::Library, metal::Function, Facts)> {
    let (facts, bytes) = held(key, Facts::read)?;
    let made = device.new_library_with_data(&bytes).and_then(|library| library.get_function(&facts.name, None).map(|f| (library, f)));
    match made {
        Ok((library, function)) => {
            loaded();
            Some((library, function, facts))
        }
        Err(e) => {
            not_loaded(&e);
            None
        }
    }
}

/// (SH_PROGRAMS=dump) The text and facts of `key` written down (programs.rs, `dump`).
pub(super) fn dump(key: u128, source: &str, facts: &Facts) {
    crate::programs::dump(key, "metal", source, &facts.write());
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
