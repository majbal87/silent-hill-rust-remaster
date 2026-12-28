# wgpu-hal 25.0.2, the Metal device's lock taken out, each program made only for the constants it reads

This folder is wgpu-hal 25.0.2 exactly as published on crates.io (the registry's .cargo-ok marker left out), with three
changes: the Metal device is no longer kept behind a lock, each program is made only for the pipeline constants its
entry point reaches, and each program's first compile stage is read from a file the app carries where it holds it. The root Cargo.toml's [patch.crates-io] puts it in place of
the published crate. Since Dec 26 Windows' two backends (Direct3D 12 and Vulkan) have changes of their own too ("Windows",
below). Every other backend, and every other line, is the published crate's.

## Why
wgpu 25 kept one lock around the Metal device and held it for the whole of each call, a program's compile included.
The Remaster makes its programs on background threads; while one compiled, the picture's own thread (which also runs
the game's steps) waited on that lock to make a texture or a buffer: stops of 3 to 5 s on a first start, 90 to 175 ms
at new kinds of picture in play (work/start-lag, work/stutter, Nov 29). wgpu 28 removed the same lock ("MTLDevice is
thread-safe", gfx-rs/wgpu #8168). The device's own calls are made directly, as there.

## The lines that differ (21 taken out and one blank line, 15 put in; all in src/metal)
- mod.rs, struct AdapterShared: `device: Mutex<metal::Device>` is `device: metal::Device`; in AdapterShared::new,
  `device: Mutex::new(device)` is `device`.
- adapter.rs, open(): `.lock()` dropped before new_command_queue_with_max_command_buffer_count, before name()
  (the Intel timestamp check) and in `supports_any(self.shared.device.as_ref(), ...)`.
- device.rs: the import `use parking_lot::Mutex;` (now unused) taken out; `.lock()` dropped before
  new_library_with_source (load_shader), new_buffer (create_buffer, the argument buffers of create_bind_group, the
  occlusion query set), new_texture, new_sampler, new_depth_stencil_state, new_render_pipeline_state,
  new_compute_pipeline_state, new_shared_event (create_fence); `let device = self.shared.device.lock();` is
  `let device = &self.shared.device;` in create_shader_module (MSL source), the timestamp query set and
  start_graphics_debugger_capture; `raw_device()` returns `&metal::Device` instead of `&Mutex<metal::Device>`
  (nothing in the Remaster calls it).
- surface.rs, configure(): `device.shared.device.lock()` is `&device.shared.device`.

To see them: `diff -ru <cargo registry>/wgpu-hal-25.0.2 vendor/wgpu-hal-25.0.2`.

## Each program made only for the constants it reads (Dec 2)
Every Graphics setting reaches the shaders as a pipeline constant (`override` in the WGSL). wgpu 25 hands naga every
constant a pipeline names and writes the whole module (every function, every constant's value) into each program's
Metal text, so a setting a stage never reads still changes its text: every program of a mix of settings was compiled
again for a change in a setting it does not read (1,183 distinct texts for one mix; 7,440 programs for the settings one
switch away; 41,266 for every mix). wgpu 26 and later reduce the module to the one entry point before the constants go
in (naga's `process_overrides` given the entry point, then `compact`), so there a program's text no longer depends on
what its stage does not reach. Here the same effect in its smallest form: before `process_overrides`, the constants the
entry point cannot reach are left out (they keep the module's own defaults, in code the stage never runs); the text of
everything the stage runs is as before.

What a stage reaches is read from the module itself when it is made (src/reads.rs: every `Override` expression of
the entry point and of every function it calls, through calls, global expressions, array sizes and the overrides'
own defaults), never from a list. engine/gpu/tests/reads.rs proves it against naga for every module the renderer makes,
every entry point and every constant: a constant that changes what the entry point uses is always kept (757 of the
1,846 entry point and constant pairs; none kept that makes no difference).

The lines: src/reads.rs (new; until Dec 26 src/metal/reads.rs); mod.rs, `use crate::reads;` and the field `reads` of struct ShaderModule; device.rs,
create_shader_module fills it (`Reads::of` for a naga module, empty for Metal source), and load_shader narrows the
constants (`stage.module.reads.narrow`) before process_overrides.

## Each program's first compile stage carried in a file (Dec 2)
Making a pipeline, wgpu 25 writes each stage's whole Metal text again (naga: process_overrides, then the text, up to
133 KB) and has Metal compile it; the Mac's store answers by the text once it has it. Measured on the M5 at the owner's
settings: one mix of settings is 3,814 pipelines and 7,990 stage texts written for 680 distinct ones; made the first
time 25 to 38 s, read back once made 1.5 to 1.9 s, of which Metal's own calls are 0.3 s: the rest is the text writing.

src/metal/programs.rs: a key made of everything a stage's text is made from (the module as naga holds it, the entry
point, the constants it reads, the pipeline layout's resource map, the vertex buffers, the device's Metal version and
checks) looks the stage up in a programs file the app carries (tools/pack-programs: every text the game can ask,
compiled ahead by Xcode's metal with the names kept and a macOS 14 minimum, packed with zstd against one dictionary).
A key in the file: the library is loaded from it, no text written, nothing compiled (the first compile stage is the
same for every Apple chip; the Mac still makes the second stage itself, into its own store). A key not in it, or a
library the Mac will not load: the published way exactly, counted. With the file the same mix is made the first time
in 6.8 s and read back in 0.13 s. No file named, or SH_PROGRAMS=off: the published way, nothing else run.
The file is made from the very build it ships with: its keys are that build's (the salt in programs.rs is changed
whenever naga or this folder changes what a key stands for).

The lines: src/metal/programs.rs (new); mod.rs, `pub mod programs;` and the field `id` of struct ShaderModule;
device.rs, create_shader_module leaves `id` unset, load_shader takes the Metal version out before the text's options,
asks the file first and returns its library on a hit, lists the text when asked (SH_PROGRAMS=dump), and on a thread
set dry (`dry_here`, for listing every text without compiling) answers with a stand-in in place of the library, the
function and the two pipeline states; Cargo.toml, zstd for Apple targets.

Dec 3 (docs/notes/instant-switch.md, "Where the carried programs are not used"): device.rs, load_shader takes where
the stages loaded from the file are counted (none: the file is not asked); create_render_pipeline and
create_compute_pipeline keep their published body as a closure, run once with the file and, where it failed after a
stage was loaded from the file (the Mac made no pipeline of it: the second compile stage), once more without it, the
stages from their text (`programs::not_made` says it once and counts them as not loaded). programs.rs: `reading`,
`old_way_here` (the stages a thread made the published way though a file is read), SH_PROGRAMS_SECOND=refuse (a
check: every pipeline of loaded stages taken as refused). What a key stands for is unchanged: the salt stays.

## Windows (Dec 26)
What the Mac's changes above share with Windows moved out of src/metal, as it was: src/reads.rs (which constants a stage
reaches) and src/programs.rs (the programs file's form and reading, the counts, the listing); src/metal/programs.rs keeps
the Mac's key and its library loading. The Mac's keys are the same (its salt stays).
- src/dx12/programs.rs (new), device.rs, mod.rs: each stage's key is made from its Direct3D text (written by naga: about
  half a millisecond), its entry point, its shader model and the compiler's options; the programs file holds the compiled
  program (DXIL) by it, so with the file nothing is compiled on the player's PC; two pipelines asking one text in a run
  share one compile. A file that makes no pipeline: once more from the text, as on the Mac. Without a file a first start
  compiles for minutes (Microsoft's compiler takes 0.05 to 1 s a stage).
- src/dx12/shader_compilation.rs: the compile of a text apart from the pipeline that wants it (`compile_text`), used by
  the pack step too (`compile_listed`).
- src/dx12/view.rs: the stencil read as a picture gives its value in the red channel, as WGSL says (Direct3D puts it in
  green).
- src/dx12/mod.rs: `PRESENT_INTERVAL`, how many refreshes each picture shown with the screen stays (the Frame Rate row).
  Since Dec 27 configure() also says the pictures' colours each time (SetColorSpace1): a chain resized from an 8-bit
  format to Rgba16Float kept the 8-bit one's, and the picture came out far too dark on the desktop (measured).
- src/vulkan: on Windows the constants a stage does not reach left out, and each stage's SPIR-V written once a run.
- Cargo.toml: zstd on Windows too. src/lib.rs: the two shared modules.
gpu-allocator must be resolved with the same `windows` crate as wgpu-hal (0.58) in Cargo.lock; cargo picks an older one.

## When to drop it
On moving wgpu to 28 or later: delete this folder and the [patch.crates-io] lines in the root Cargo.toml. Both changes
are wgpu's own there (the lock: #8168; the program reduced to its entry point before the constants: process_overrides
with the entry point, from wgpu 26).
