// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Windows' side of the window (window.rs): the chain of its pictures through Direct3D 12, or Vulkan behind it
//! (gpu::device), the controllers and the keyboard (platform::controllers::win), the record of the programs made on
//! this PC. The loop itself, on a thread of its own, is platform::win's.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

use engine::controller::TriggerFeel;
use platform::Controllers;
use platform::controllers::win::WindowsControllers;
use platform::win::{self, run_window};

use super::*;

pub use platform::win::Parts;

/// The window's drawing as Windows' loop takes it.
pub type ScreenDraw = dyn win::WindowDraw;

/// The window as the drawing needs it.
pub struct Place {
    window: win::Place,
    pub screen: Option<[u32; 2]>,
    pub scale: f64,
}

impl Place {
    pub fn room(&self) -> Room {
        Room
    }
}

/// The window's room above white. None yet: HDR on Windows is a piece of its own, still to come (the screen's brightest
/// and its white asked of DXGI, the chain told its colours); until then HDR on draws the picture HDR Off draws. Its rows
/// show on every screen all the same (window.rs `draw`).
pub struct Room;

impl Room {
    pub fn headroom(&self) -> (f32, f32) {
        (1.0, 1.0)
    }

    pub fn set_extended(&self, on: bool) {
        assert!(!on, "no room above white was told");
    }
}

/// The folder the record of the made programs is kept in: the app folder, told at the start (`run`).
static STORE: OnceLock<PathBuf> = OnceLock::new();
/// The graphics card's driver, told as the card opens.
static DRIVER: OnceLock<String> = OnceLock::new();

/// The game's window, on this thread; the game itself on its own. For a start of the app's own (`own`: no records given;
/// the disc given, `disc`, or not) a game whose tables do not read never ends the app without a word: the first open's
/// window says it and prepares the game again from the disc (first_open.rs); any other start ends with the reason.
pub fn run(o: Options, own: bool, disc: Option<PathBuf>) -> Result<(), String> {
    // (A start given its disc never asks for saves: first_open.rs. So it offers no Bring Saves….)
    if disc.is_none() {
        crate::first_open::add_to_menu(o.app_dir.clone());
    }
    crate::uninstall::add_to_menu(o.app_dir.clone());
    if !crate::first_open::maps(&mut None, &o) {
        return Ok(());
    }
    match play(o.clone()) {
        Err(win::Failed::Opening(e)) if own => {
            eprintln!("[app] {e}: the first open's window prepares the game again");
            crate::first_open::run(o, Some(e), disc)
        }
        ended => ended.map_err(win::Failed::why),
    }
}

/// The game opened and played until its window is closed. Not opened (its tables do not read): said as such, and it can
/// be asked for again.
pub fn play(o: Options) -> Result<(), win::Failed> {
    let _ = STORE.set(o.app_dir.clone());
    let app_dir = o.app_dir.clone();
    let ended = run_window(move || {
        let (options, build) = opened(o)?;
        crate::first_open::game_opens();
        let make: win::Make = Box::new(move |window, asks| build(Place { window: *window, screen: window.screen, scale: window.scale }, asks));
        Ok((options, make))
    });
    crate::uninstall::after_the_game(&app_dir);
    ended
}

/// The controllers and the keyboard, and where the game's motors are handed to them.
pub fn controllers(rumble: Option<RumbleTuning>, sound: Arc<engine::controller_sound::Feed>) -> (Box<dyn Controllers>, Option<Rc<RefCell<Hand>>>) {
    let c = WindowsControllers::new(TriggerFeel::OWNER, rumble, sound);
    let hand = c.hand();
    (Box::new(c), Some(hand))
}

/// The window's pictures: one queued, shown on the screen's refresh.
pub struct Chain {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    /// The picture asked for (`next`) and not drawn yet.
    frame: Option<wgpu::SurfaceTexture>,
    faults: u32,
    /// Vulkan alone: how far apart pictures that stay more than one refresh are asked for (Direct3D's stay by their own
    /// present), and when the last was.
    apart: Option<Duration>,
    asked: Instant,
    vulkan: bool,
}

/// The kind of picture the window shows, of those the card offers it: 16-bit floating point in light, as on the Mac, with
/// HDR on and Off alike (`WINDOW_FORMAT`; the owner, Nov 8: no banding in Full Color). Not offered (Vulkan on a screen
/// without HDR): 8 bits a colour, written in light too where it can be (sRGB: the card makes the screen's values of it),
/// so whatever is laid over the picture blends the same.
fn kind(offered: &[wgpu::TextureFormat]) -> Option<wgpu::TextureFormat> {
    use wgpu::TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgba8Unorm, Rgba8UnormSrgb};
    [WINDOW_FORMAT, Bgra8UnormSrgb, Rgba8UnormSrgb, Bgra8Unorm, Rgba8Unorm].into_iter().find(|f| offered.contains(f))
}

/// How many times a picture that did not come is said in the log.
const FAULTS_SAID: u32 = 20;

impl Chain {
    pub fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    /// Waits for room for a picture; false: none came, the chain set up again where it needs it.
    fn next(&mut self) -> bool {
        if self.frame.is_some() {
            return true;
        }
        if let Some(apart) = self.apart {
            std::thread::sleep((self.asked + apart).saturating_duration_since(Instant::now()));
        }
        match self.surface.get_current_texture() {
            Ok(frame) => {
                self.asked = Instant::now();
                self.frame = Some(frame);
                true
            }
            Err(e) => {
                self.faults += 1;
                if self.faults <= FAULTS_SAID {
                    eprintln!("[window] no picture this time: {e:?}");
                }
                if !matches!(e, wgpu::SurfaceError::Timeout) {
                    self.surface.configure(&self.device, &self.config);
                }
                false
            }
        }
    }

    fn resized(&mut self, size: [u32; 2]) {
        self.frame = None;
        [self.config.width, self.config.height] = size;
        self.surface.configure(&self.device, &self.config);
    }

    /// Each picture stays `n` refreshes of a screen of `hz` from now on.
    fn refreshes_each(&mut self, n: u32, hz: f64) {
        if self.vulkan {
            // (Half a refresh before its own: the wait for the screen itself then finds it.)
            self.apart = (n > 1).then(|| Duration::from_secs_f64((f64::from(n) - 0.5) / hz));
        } else {
            wgpu::hal::dx12::PRESENT_INTERVAL.store(n, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub fn take(&mut self) -> Option<Taken> {
        self.frame.take().map(Taken)
    }
}

/// A picture of the window's, taken to be drawn into.
pub struct Taken(wgpu::SurfaceTexture);

impl Taken {
    pub fn size(&self) -> [u32; 2] {
        [self.0.texture.width(), self.0.texture.height()]
    }

    pub fn view(&self, _gpu: &Gpu) -> (wgpu::Texture, wgpu::TextureView) {
        (self.0.texture.clone(), self.0.texture.create_view(&Default::default()))
    }

    pub fn present(self, _gpu: &Gpu) {
        self.0.present();
    }
}

impl win::WindowDraw for Window {
    fn next(&mut self) -> bool {
        self.chain().is_some_and(Chain::next)
    }

    fn resized(&mut self, size: [u32; 2]) {
        self.chain().into_iter().for_each(|c| c.resized(size));
    }

    fn refreshes_each(&mut self, n: u32, hz: f64) {
        self.chain().into_iter().for_each(|c| c.refreshes_each(n, hz));
    }
}

impl Window {
    fn chain(&mut self) -> Option<&mut Chain> {
        match self {
            Window::Opening(o) => o.chain.as_mut(),
            Window::Open(d) => Some(&mut d.chain),
        }
    }
}

/// The card would not open: the game does not run unseen, the player is told why (main.rs).
pub fn no_drawing(why: String) -> Result<Box<ScreenDraw>, String> {
    Err(why)
}

/// The card opened for the window, and the window's pictures.
pub fn open(place: Place) -> Result<(Gpu, Chain), String> {
    use wgpu::rwh::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};
    let mut handle = Win32WindowHandle::new(std::num::NonZeroIsize::new(place.window.hwnd).ok_or("no window to draw into")?);
    handle.hinstance = std::num::NonZeroIsize::new(place.window.hinstance);
    let make = |instance: &wgpu::Instance| {
        // SAFETY: the window stays until the game's thread, which owns the chain, has ended (platform::win).
        unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: RawDisplayHandle::Windows(WindowsDisplayHandle::new()),
                raw_window_handle: RawWindowHandle::Win32(handle),
            })
        }
        .map_err(|e| format!("the window's pictures: {e}"))
    };
    let gpu::device::ForWindow { gpu, surface, capabilities, driver, vulkan } = gpu::device::for_window(&make).map_err(|e| e.to_string())?;
    let _ = DRIVER.set(driver.split_whitespace().collect::<Vec<_>>().join("-"));
    let format = kind(&capabilities.formats).ok_or_else(|| format!("the window's pictures are of no kind the game draws: {:?}", capabilities.formats))?;
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: place.window.size[0].max(1),
        height: place.window.size[1].max(1),
        present_mode: wgpu::PresentMode::Fifo,
        desired_maximum_frame_latency: 1,
        alpha_mode: wgpu::CompositeAlphaMode::Opaque,
        view_formats: vec![],
    };
    surface.configure(&gpu.device, &config);
    eprintln!("[window] its pictures: {format:?}, one queued");
    let device = gpu.device.clone();
    Ok((gpu, Chain { surface, config, device, frame: None, faults: 0, apart: None, asked: Instant::now(), vulkan }))
}

/// Where the record of the made programs is kept (the programs themselves are kept by the card's driver).
pub fn store_folder() -> Option<PathBuf> {
    STORE.get().cloned()
}

/// The app's version, compiled in from the tree's one number.
pub fn app_version() -> Option<game::Version> {
    include_str!("../../macos/VERSION").trim().parse().ok()
}

/// The card's driver: a new one makes the programs anew.
pub fn system_build() -> Option<String> {
    DRIVER.get().cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgba8Unorm, Rgba8UnormSrgb, Rgba16Float};

    /// 16-bit pictures wherever the card offers them, in whatever order; else the 8-bit ones written in light first.
    #[test]
    fn the_window_s_kind_of_picture() {
        assert_eq!(kind(&[Bgra8Unorm, Bgra8UnormSrgb, Rgba16Float]), Some(Rgba16Float));
        assert_eq!(kind(&[Rgba8Unorm, Rgba8UnormSrgb]), Some(Rgba8UnormSrgb), "no 16-bit one offered");
        assert_eq!(kind(&[]), None);
    }
}
