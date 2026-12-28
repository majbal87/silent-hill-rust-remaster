// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The Mac's side of the window (window.rs): its Metal layer and the display link's drawables (platform::mac), the
//! controllers and the keyboard through the Game Controller framework (platform::controllers::mac), its room above
//! white, the Mac's store of the app's made programs and its guard, the app's bundle, the app menu.

use std::ffi::c_void;
use std::path::Path;

use engine::controller::TriggerFeel;
use metal::foreign_types::ForeignTypeRef as _;
use platform::controllers::mac::{GameControllers, available};
use platform::mac::{LayerDraw, run_window};
use platform::{Controllers, NoControllers};

use super::*;

pub use platform::mac::Parts;

/// The window's drawing as the Mac's window takes it.
pub type ScreenDraw = dyn LayerDraw;

/// The window as the drawing needs it.
pub struct Place {
    view: *mut c_void,
    layer: *mut c_void,
    /// Its screen's pixels, and its pixels a point.
    pub screen: Option<[u32; 2]>,
    pub scale: f64,
}

impl Place {
    pub fn room(&self) -> Room {
        Room { view: self.view, layer: self.layer }
    }
}

/// The window's room above white: its view (its screen's) and its layer.
pub struct Room {
    view: *mut c_void,
    layer: *mut c_void,
}

impl Room {
    /// The room now and at most (1.0: none).
    pub fn headroom(&self) -> (f32, f32) {
        platform::mac::headroom(self.view)
    }

    /// The layer asks for the screen's room above white, or not.
    pub fn set_extended(&self, on: bool) {
        platform::mac::set_extended_range(self.layer, on);
    }
}

/// The game's window. For a start of the app's own (`own`: no records given; the disc given, `disc`, or not) a game
/// whose tables do not read never ends the app without a word: the first open's window says it and prepares the game
/// again from the disc (first_open.rs: the disc given read without asking, else chosen); any other start ends with the
/// reason.
pub fn run(o: Options, own: bool, disc: Option<PathBuf>) -> Result<(), String> {
    let app_dir = o.app_dir.clone();
    // (A start given its disc, the Efficient game's, never asks for saves: first_open.rs. So it offers no Bring Saves….)
    let asks_saves = disc.is_none();
    platform::menu::name_app(crate::APP_NAME);
    let (options, make) = match opening(o.clone()) {
        Ok(opened) => opened,
        Err(e) if own => {
            eprintln!("[app] {e}: the first open's window prepares the game again");
            return crate::first_open::run(o, Some(e), disc);
        }
        Err(e) => return Err(e),
    };
    crate::first_open::game_opens();
    // The app menu's Bring Saves… (first_open.rs) and Uninstall (uninstall.rs), added as the window opens (the app's menu
    // made by then).
    let make = platform::mac::make(move |window, layer, asks| {
        if asks_saves {
            crate::first_open::add_to_menu(app_dir.clone());
        }
        crate::uninstall::add_to_menu(app_dir);
        make(window, layer, asks)
    });
    run_window(options, make).map_err(|e| e.to_string())
}

/// The window's options and the make of its parts for the Mac's window (`opened`). The first open (first_open.rs) takes
/// them once the game is prepared.
pub fn opening(o: Options) -> Result<(WindowOptions, platform::mac::Make), String> {
    let (options, build) = opened(o)?;
    let make = platform::mac::make(move |window, layer, asks| {
        let place = Place {
            view: platform::mac::view_of(window),
            layer: std::ptr::from_ref(layer).cast_mut().cast::<c_void>(),
            screen: window.current_monitor().map(|m| [m.size().width, m.size().height]),
            scale: window.scale_factor(),
        };
        build(place, asks).expect("the Mac's window goes on without its drawing (`no_drawing`)")
    });
    Ok((options, make))
}

/// The controllers and the keyboard, and where the game's motors are handed to them.
pub fn controllers(rumble: Option<RumbleTuning>, sound: Arc<engine::controller_sound::Feed>) -> (Box<dyn Controllers>, Option<Rc<RefCell<Hand>>>) {
    if available() {
        let c = GameControllers::new(TriggerFeel::OWNER, rumble, sound);
        let hand = c.hand();
        (Box::new(c), Some(hand))
    } else {
        eprintln!("[app] no Game Controller framework: no controllers, no keyboard");
        (Box::new(NoControllers), None)
    }
}

/// The window's pictures. The display link owns the layer's drawables and hands one out with each callback; the picture
/// is drawn into that drawable. Without a link (before macOS 14) the drawing asks the layer for its drawable itself.
/// Nothing else asks the layer for one: two owners of its drawables leave the window empty.
pub struct Chain {
    layer: metal::MetalLayer,
    /// The drawable the link handed out for the coming picture.
    drawable: Option<metal::MetalDrawable>,
}

impl Chain {
    pub fn format(&self) -> wgpu::TextureFormat {
        // (platform::mac sets the layer's.)
        WINDOW_FORMAT
    }

    /// This picture's drawable: the link's, else (no link) the layer's next.
    pub fn take(&mut self) -> Option<Taken> {
        self.drawable.take().or_else(|| self.layer.next_drawable().map(ToOwned::to_owned)).map(Taken)
    }

    /// The link's drawable for the coming picture.
    fn hand(&mut self, drawable: &platform::mac::Drawable) {
        // SAFETY: the link's CAMetalDrawable, retained here until it is presented or let go.
        let raw = std::ptr::from_ref(&**drawable).cast_mut().cast::<metal::MTLDrawable>();
        self.drawable = Some(unsafe { metal::MetalDrawableRef::from_ptr(raw.cast()) }.to_owned());
    }
}

/// A picture of the window's, taken to be drawn into.
pub struct Taken(metal::MetalDrawable);

impl Taken {
    pub fn size(&self) -> [u32; 2] {
        let raw = self.0.texture();
        [raw.width() as u32, raw.height() as u32]
    }

    pub fn view(&self, gpu: &Gpu) -> (wgpu::Texture, wgpu::TextureView) {
        drawable_view(gpu, &self.0)
    }

    pub fn present(self, gpu: &Gpu) {
        present(gpu, &self.0);
    }
}

/// The drawable's texture as the card's, and its view (the layer's format, the drawable's size).
fn drawable_view(gpu: &Gpu, drawable: &metal::MetalDrawableRef) -> (wgpu::Texture, wgpu::TextureView) {
    let raw = drawable.texture().to_owned();
    let (width, height) = (raw.width() as u32, raw.height() as u32);
    // SAFETY: the drawable's texture, 2D, one layer and level, in the layer's format; it lives until presented.
    let hal = unsafe {
        wgpu::hal::metal::Device::texture_from_raw(raw, WINDOW_FORMAT, metal::MTLTextureType::D2, 1, 1, wgpu::hal::CopyExtent { width, height, depth: 1 })
    };
    // SAFETY: the texture was made by the same graphics card's layer and is initialised by the drawing.
    let texture = unsafe {
        gpu.device.create_texture_from_hal::<wgpu::hal::api::Metal>(
            hal,
            &wgpu::TextureDescriptor {
                label: Some("the window's picture"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: WINDOW_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            },
        )
    };
    let view = texture.create_view(&Default::default());
    (texture, view)
}

/// `drawable` presented on the card's queue after what was submitted (the queue keeps the order), as wgpu presents its
/// own.
fn present(gpu: &Gpu, drawable: &metal::MetalDrawableRef) {
    // SAFETY: the card's Metal queue, used on this thread while no other submission is made.
    unsafe {
        gpu.queue.as_hal::<wgpu::hal::api::Metal, _, _>(|queue| {
            if let Some(queue) = queue {
                let queue = queue.as_raw().lock();
                let buffer = queue.new_command_buffer();
                buffer.present_drawable(drawable);
                buffer.commit();
            }
        });
    }
}

impl LayerDraw for Window {
    fn drawable(&mut self, drawable: platform::mac::Drawable) {
        match self {
            Window::Opening(o) => {
                if let Some(chain) = &mut o.chain {
                    chain.hand(&drawable);
                }
            }
            Window::Open(d) => d.chain.hand(&drawable),
        }
    }
}

/// No drawing (the card would not open): the game still runs and is heard.
struct NoDraw;

impl Draw for NoDraw {
    fn draw(&mut self, _picture: Picture<'_>) {}
}

impl LayerDraw for NoDraw {}

/// What the window draws when the card would not open (said by the caller).
pub fn no_drawing(_why: String) -> Result<Box<ScreenDraw>, String> {
    Ok(Box::new(NoDraw))
}

/// The card opened for the window, and the window's pictures.
pub fn open(place: Place) -> Result<(Gpu, Chain), String> {
    // SAFETY: the window's own CAMetalLayer, alive while the window loop runs; retained here.
    let layer = unsafe { metal::MetalLayerRef::from_ptr(place.layer.cast()) }.to_owned();
    // The Mac's store of this app's made programs started afresh when it is all but full (`guard_store`), before
    // the card opens it.
    if let Some(folder) = store_folder() {
        let (sizes, removed, known) = guard_store(&folder, &build_stamp(), programs_identity(), STORE_ROOM, [STORE_FULL, STORE_FULL_SECOND], STORE_OWN_SECOND);
        // (Afresh on a start that is not this build's first here: its preparing is not a first start's.)
        STORE_AFRESH_LATER.store(removed && known, std::sync::atomic::Ordering::Relaxed);
        eprintln!(
            "[prepared] the Mac's store of made programs: {} MB of first-stage programs, {} MB of second-stage{}",
            sizes[0] >> 20,
            sizes[1] >> 20,
            if removed { ": no room left, started afresh with the record" } else { "" }
        );
    }
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::METAL, ..Default::default() });
    let adapter = gpu::device::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
    }))
    .ok_or("the graphics card did not answer in time")?
    .map_err(|e| e.to_string())?;
    let gpu = Gpu::open(&adapter).map_err(|e| e.to_string())?;
    Ok((gpu, Chain { layer, drawable: None }))
}

/// The Mac's store of an app's made programs keeps no more once its first-stage file reaches about 1.33 GB (measured,
/// docs/notes/prepare-all.md: 1,327 MB): programs made after that are made again at every start. So the store is
/// started afresh, with the record, before the card opens: at a build's first start when what is there leaves no room
/// for that build's own (`ROOM`: every setting's take about 0.4 GB of first-stage programs), and at any start once
/// it is all but full (`FULL`).
const STORE_ROOM: u64 = 800 << 20;
const STORE_FULL: u64 = 1150 << 20;
/// The same guard for the store's second-stage file (`functions.data`). With the carried programs nothing goes into
/// the first-stage file: every mix of settings made is 541 MB of second-stage programs (docs/notes/instant-switch.md),
/// and each build whose shaders changed adds its own. Apple publishes no limit for either file (Dec 3: the Metal
/// documentation and its talks name none; the Metal framework itself has a setting for the store's size,
/// MTL_SHADER_CACHE_SIZE), and what the Mac does when this file is full was not measured: it is taken to do as with the
/// first-stage file (keep no more). The largest second-stage file seen on the owner's Mac is 1,062 MB (the headless
/// runs' store, Dec 3), so the file is known to hold that much: all but full is taken below it. Raise it only on a
/// measurement of where this file stops.
const STORE_FULL_SECOND: u64 = 1000 << 20;
/// What one build's own programs take of the second-stage file once its walk has made every mix of settings behind
/// the menus: 541 to 562 MB (docs/notes/instant-switch.md, the Dec 4 review's finding 7), the largest taken. A build
/// whose programs file differs from the one the store was filled with adds this much, so at its first start the store
/// is started afresh when the file holds more than `STORE_FULL_SECOND` less this (not at a later start, under a second
/// hold of the title).
const STORE_OWN_SECOND: u64 = 562 << 20;

/// This app's folder in the user's cache folder (the Mac's shader store for it, `com.apple.metal`, and the record
/// `prepared.txt`); none when not started as an app. The id is the app's own (its bundle's Info.plist, beside its
/// program), never the `__CFBundleIdentifier` it was handed: a program started from a terminal is handed the
/// terminal's (Ghostty's, seen Dec 4), and the guard would then clear the terminal's own store.
pub fn store_folder() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let plist = std::fs::read_to_string(exe.parent()?.parent()?.join("Info.plist")).ok()?;
    let bundle = plist.split("<key>CFBundleIdentifier</key>").nth(1)?.split("<string>").nth(1)?.split('<').next()?.trim();
    if bundle.is_empty() {
        return None;
    }
    Some(std::path::PathBuf::from(std::env::var_os("TMPDIR")?).parent()?.join("C").join(bundle))
}

/// The app's version as its bundle carries it: Info.plist's CFBundleShortVersionString, a number of two or three
/// parts (1.5, 1.5.1; from app/macos/VERSION, written once as the app is made: tools/stamp-version.sh). None outside a
/// made app or with no version in it.
pub fn app_version() -> Option<game::Version> {
    let exe = std::env::current_exe().ok()?;
    let plist = std::fs::read_to_string(exe.parent()?.parent()?.join("Info.plist")).ok()?;
    let value = version_in(&plist)?;
    let version = value.parse::<game::Version>().ok();
    eprintln!("[app] version {}", version.map_or_else(|| format!("{value:?}: not a number like 1.5 or 1.5.1, not shown"), |v| v.to_string()));
    version
}

/// The version's words in an Info.plist (`app_version`).
fn version_in(plist: &str) -> Option<&str> {
    Some(plist.split("<key>CFBundleShortVersionString</key>").nth(1)?.split("<string>").nth(1)?.split('<').next()?.trim())
}

/// The programs file this app carries (gpu::programs, named as main.rs names it), known by its index (every program's
/// key, made from its text, and its place and lengths): none with no whole programs file.
fn programs_identity() -> Option<u64> {
    gpu::programs::identity(&platform::system::carried("programs.pack")?)
}

/// The Mac's system build.
pub fn system_build() -> Option<String> {
    std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist")
        .ok()
        .and_then(|t| t.split("<key>ProductBuildVersion</key>").nth(1).and_then(|r| r.split("<string>").nth(1)).and_then(|r| r.split('<').next()).map(str::to_string))
}

/// The store's guard (`STORE_ROOM`, `STORE_FULL`, `STORE_FULL_SECOND`, `STORE_OWN_SECOND`), before the card opens: the
/// Mac's store of this app's made programs in `folder` and the record beside it removed when the store's largest
/// first-stage file (`libraries.data`) or its largest second-stage file (`functions.data`: where the programs go whose
/// first stage the programs file carries) is past its limit for this start (a first start of the build `stamp`: `room`,
/// or the file's own `full` where that is less, and for the second-stage file `full` less `own` where the store was
/// filled with another programs file than this build's, `programs`; else its `full`: the first stage's, the second's).
/// The programs file the store is filled with is kept beside it (`programs.txt`, written at each start; none: not known,
/// as on every Mac before it was kept, and the rule as before). The next preparing makes this build's programs into a
/// fresh store, under the preparing words. What was there (the first stage's file, the second's), whether it was
/// removed, and whether the record named this build (a start that is not its first here).
fn guard_store(folder: &Path, stamp: &str, programs: Option<u64>, room: u64, full: [u64; 2], own: u64) -> ([u64; 2], bool, bool) {
    let store = folder.join("com.apple.metal");
    // (Each stage's file is in a folder of its own: the first's named by the compiler's build, the second's by the card.)
    let largest = |name: &str| {
        std::fs::read_dir(&store).map(|d| d.flatten().filter_map(|e| std::fs::metadata(e.path().join(name)).ok()).map(|m| m.len()).max().unwrap_or(0)).unwrap_or(0)
    };
    let sizes = [largest("libraries.data"), largest("functions.data")];
    let record = folder.join("prepared.txt");
    let known = std::fs::read_to_string(&record).is_ok_and(|t| t.lines().any(|l| l.starts_with(&format!("{stamp} "))));
    let kept = folder.join("programs.txt");
    let filled_with = std::fs::read_to_string(&kept).ok().and_then(|t| u64::from_str_radix(t.trim(), 16).ok());
    let other_programs = matches!((filled_with, programs), (Some(was), Some(now)) if was != now);
    let limit = |stage: usize| match (known, stage) {
        (true, _) => full[stage],
        (false, 1) if other_programs => room.min(full[1].saturating_sub(own)),
        (false, _) => room.min(full[stage]),
    };
    let removed = !(sizes[0] <= limit(0) && sizes[1] <= limit(1)) && std::fs::remove_dir_all(&store).is_ok();
    if removed {
        let _ = std::fs::remove_file(&record);
    }
    // (From this start the store is filled with this build's programs file.)
    match programs {
        Some(now) => drop(std::fs::create_dir_all(folder).and_then(|_| std::fs::write(&kept, format!("{now:016x}\n")))),
        None => drop(std::fs::remove_file(&kept)),
    }
    (sizes, removed, known)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stamp tool and the game agree: the version tools/stamp-version.sh writes into an app's Info.plist (this
    /// tree's own, and any of two or three parts) is read back by it and by the game in the same words; what is not such
    /// a number is refused, and the app then carries none. Run on a copy of the tool, so it reads a VERSION of the test's.
    #[test]
    fn the_stamped_version_is_read_back() {
        let root = std::env::temp_dir().join(format!("sh-stamp-version-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (tool, number, contents) = (root.join("tools/stamp-version.sh"), root.join("app/macos/VERSION"), root.join("Game.app/Contents"));
        for folder in [tool.parent().unwrap(), number.parent().unwrap(), &contents] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(&tool, include_str!("../../../tools/stamp-version.sh")).unwrap();
        let plist = contents.join("Info.plist");
        // The tool run on the app: what it said, or none when it refused.
        let run = |check: bool| {
            let mut sh = std::process::Command::new("sh");
            sh.arg(&tool).args(check.then_some("--check")).arg(root.join("Game.app"));
            let out = sh.output().unwrap();
            out.status.success().then(|| String::from_utf8(out.stdout).unwrap())
        };
        let stamp = |words: &str| {
            std::fs::write(&number, format!("{words}\n")).unwrap();
            std::fs::write(&plist, include_str!("../../macos/Info.plist")).unwrap();
            run(false)
        };
        for words in [include_str!("../../macos/VERSION").trim(), "1.0", "1.5", "1.5.1", "1.10.12"] {
            let said = stamp(words).unwrap_or_else(|| panic!("{words} refused"));
            assert!(said.starts_with(&format!("{words} (")), "{said}");
            assert_eq!(run(true), Some(said), "--check says the same");
            let text = std::fs::read_to_string(&plist).unwrap();
            assert_eq!(version_in(&text).and_then(|v| v.parse::<game::Version>().ok()).map(|v| v.to_string()).as_deref(), Some(words));
        }
        for words in ["", "1", "1.5.", "1.5.1.2", "1.5b", "1.05", "1.5.01", "v1.5"] {
            assert_eq!(stamp(words), None, "{words:?}");
            assert_eq!(version_in(&std::fs::read_to_string(&plist).unwrap()), None, "{words:?}: nothing written");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The store's folder is the app's own: a program outside an app started from a terminal, which hands down its own
    /// bundle id in `__CFBundleIdentifier`, has none, so the store's guard never clears the terminal's store.
    #[test]
    fn a_program_started_from_a_terminal_takes_no_store_folder() {
        // SAFETY: no other test reads or sets this variable; std's own lock keeps the environment's calls apart.
        unsafe { std::env::set_var("__CFBundleIdentifier", "com.mitchellh.ghostty") };
        assert_eq!(store_folder(), None, "a test's program is in no app: no store folder, whatever the terminal handed down");
    }

    /// The store's guard: the Mac's store and the record are removed when the store's first-stage file or its
    /// second-stage file (where the programs go whose first stage is carried) leaves no room (a build's first start:
    /// past `room`; a later start: past the file's `full`), and left alone otherwise.
    #[test]
    fn the_store_is_started_afresh_only_when_it_has_no_room() {
        let base = std::env::temp_dir().join(format!("sh-store-guard-{}", std::process::id()));
        // A store with a first-stage file of `first` bytes and a second-stage file of `second` (each in its own folder,
        // as the Mac keeps them; 0: no such file), and the record.
        let make = |name: &str, first: u64, second: u64, record: &str| {
            let folder = base.join(name);
            for (stage, file, bytes) in [("32024", "libraries.data", first), ("16777235_339", "functions.data", second)] {
                let store = folder.join("com.apple.metal").join(stage);
                std::fs::create_dir_all(&store).unwrap();
                if bytes > 0 {
                    std::fs::File::create(store.join(file)).unwrap().set_len(bytes).unwrap();
                }
            }
            std::fs::write(folder.join("prepared.txt"), record).unwrap();
            folder
        };
        let there = |folder: &Path| (folder.join("com.apple.metal").exists(), folder.join("prepared.txt").exists());
        let (room, full, own) = (800, [1150, 1000], 562);
        // This build's first start (the record names another build only).
        let f = make("first-small", 700, 100, "old 1 Prepared\n");
        assert_eq!((guard_store(&f, "new 1", None, room, full, own), there(&f)), (([700, 100], false, false), (true, true)));
        let f = make("first-big", 900, 100, "old 1 Prepared\n");
        assert_eq!((guard_store(&f, "new 1", None, room, full, own), there(&f)), (([900, 100], true, false), (false, false)));
        // A later start of the same build.
        let f = make("later-big", 900, 100, "old 1 Prepared\nnew 1 Prepared\n");
        assert_eq!((guard_store(&f, "new 1", None, room, full, own), there(&f)), (([900, 100], false, true), (true, true)));
        let f = make("later-full", 1200, 100, "new 1 Prepared\n");
        assert_eq!((guard_store(&f, "new 1", None, room, full, own), there(&f)), (([1200, 100], true, true), (false, false)));
        // The carried programs: no first-stage file at all, the second-stage file alone grows. Every mix of one build
        // (541) stays, at its first start and after.
        let f = make("carried-first", 0, 541, "old 1 Prepared\n");
        assert_eq!((guard_store(&f, "new 1", None, room, full, own), there(&f)), (([0, 541], false, false), (true, true)));
        // A build's first start with no room left in the second-stage file for its own.
        let f = make("carried-first-big", 0, 900, "old 1 Prepared\n");
        assert_eq!((guard_store(&f, "new 1", None, room, full, own), there(&f)), (([0, 900], true, false), (false, false)));
        // A later start: left alone up to the second stage's own limit, afresh past it (the first stage's would not
        // have told: 1100 is under 1150).
        let f = make("carried-later", 0, 900, "new 1 Prepared\n");
        assert_eq!((guard_store(&f, "new 1", None, room, full, own), there(&f)), (([0, 900], false, true), (true, true)));
        let f = make("carried-later-full", 300, 1100, "new 1 Prepared\n");
        assert_eq!((guard_store(&f, "new 1", None, room, full, own), there(&f)), (([300, 1100], true, true), (false, false)));
        // No store yet.
        assert_eq!(guard_store(&base.join("none"), "new 1", None, room, full, own), ([0, 0], false, false));
        // An update whose programs file differs from the one the store was filled with, over the build before's every
        // mix (562): started afresh at its first start, where it holds anyway (its walk then makes its own every mix,
        // 562), and kept at every later start: one hold, not a second (the Dec 4 review, finding 7).
        let (a, b) = (Some(0xA), Some(0xB));
        let filled = |folder: &Path, with: u64| std::fs::write(folder.join("programs.txt"), format!("{with:016x}\n")).unwrap();
        let programs = |folder: &Path| std::fs::read_to_string(folder.join("programs.txt")).ok();
        let f = make("update-first", 0, 562, "old 1 Prepared\n");
        filled(&f, 0xA);
        assert_eq!((guard_store(&f, "new 1", b, room, full, own), there(&f)), (([0, 562], true, false), (false, false)));
        assert_eq!(programs(&f).as_deref(), Some("000000000000000b\n"), "the fresh store is filled with this build's programs");
        let f = make("update-later", 0, 562, "new 1 Prepared\n");
        filled(&f, 0xB);
        assert_eq!((guard_store(&f, "new 1", b, room, full, own), there(&f)), (([0, 562], false, true), (true, true)));
        // An update that carries the same programs file (as 1.1 and 1.2 did): every mix kept, as before.
        let f = make("same-programs", 0, 562, "old 1 Prepared\n");
        filled(&f, 0xA);
        assert_eq!((guard_store(&f, "new 1", a, room, full, own), there(&f)), (([0, 562], false, false), (true, true)));
        // Not known what filled it (every Mac before the file was kept): the rule as before, and it is known from now.
        let f = make("not-known", 0, 562, "old 1 Prepared\n");
        assert_eq!((guard_store(&f, "new 1", b, room, full, own), there(&f)), (([0, 562], false, false), (true, true)));
        assert_eq!(programs(&f).as_deref(), Some("000000000000000b\n"));
        // Another programs file over a store that leaves room for its own: kept.
        let f = make("update-small", 0, 400, "old 1 Prepared\n");
        filled(&f, 0xA);
        assert_eq!(guard_store(&f, "new 1", b, room, full, own), ([0, 400], false, false));
        // A build with no programs file: nothing known kept.
        assert_eq!(guard_store(&f, "new 1", None, room, full, own), ([0, 400], false, false));
        assert_eq!(programs(&f), None);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
