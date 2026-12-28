// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Windows' window and screen clock.
//!
//! Two threads:
//! - **The window's** (the program's first): winit's window; it only passes on its size, the keyboard, focus, minimising
//!   and closing, and does what the game asks of it (full screen, side bars). Dragging the window or opening its menu holds this
//!   thread alone, never the game.
//! - **The game's**: everything else (the game, the drawing, the controllers), at high priority. Each round: wait for the
//!   chain's signal that there is room for a picture (`WindowDraw::next`), then read the controllers and the keys, run
//!   the steps due, draw for the moment the picture will show (the wake and one refresh in full screen, two in a window),
//!   show it. One picture queued.
//! Minimised (its size becomes nothing), or not seen as far as Windows lets us know (`seen`: covered whole by other
//! windows, on another desktop, the PC locked), the game stands still and the sound with it. In full screen with the
//! keyboard the keys by which Windows would take the player out are held off (`keys`). "Always on top" only in full screen,
//! with the keyboard, and only once the chain is made (before it, Direct3D refuses a full-screen window).

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{BOOL, HWND, RECT};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetMonitorInfoW, GetStockObject, HMONITOR, MONITORINFO};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GCLP_HBRBACKGROUND, GUI_INMOVESIZE, GUITHREADINFO, GetGUIThreadInfo, GetWindowRect, MSG, PM_REMOVE, PeekMessageW, SWP_NOACTIVATE, SWP_NOZORDER, SetClassLongPtrW, SetWindowPos};
use windows::core::{s, w};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, DeviceEvents, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::monitor::MonitorHandle;
use winit::platform::windows::MonitorHandleExtWindows;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Fullscreen, Window, WindowId, WindowLevel};

use crate::asks::{BarsSeen, BarsWindow, Filled, Screen, SideBars, Sides, WindowAsks, bar_share, kept_in};
use crate::controllers::KeyChange;
use crate::keys::Keys;
use crate::runner::{Callback, Controllers, Draw, Game, Runner};
pub use crate::window::WindowOptions;

/// The drawing on Windows: it owns the window's chain of pictures.
pub trait WindowDraw: Draw {
    /// The next picture's place asked for: waits until the chain has room (at most about a second). False: none came.
    fn next(&mut self) -> bool;
    /// The window's inside is this many pixels now.
    fn resized(&mut self, _size: [u32; 2]) {}
    /// Each picture stays `n` refreshes of a screen of `hz` from now on (the Frame Rate row).
    fn refreshes_each(&mut self, _n: u32, _hz: f64) {}
}

/// What the app builds once the window exists, on the game's thread.
pub struct Parts {
    pub controllers: Box<dyn Controllers>,
    pub game: Box<dyn Game>,
    pub draw: Box<dyn WindowDraw>,
}

/// The window as the drawing needs it.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub hwnd: isize,
    pub hinstance: isize,
    /// Its inside, and its screen, in pixels.
    pub size: [u32; 2],
    pub screen: Option<[u32; 2]>,
    pub scale: f64,
}

/// The make of the parts once the window exists (on the game's thread). An error: why the game cannot run here (no
/// graphics card for it, say); the window closes and `run_window` gives it back.
pub type Make = Box<dyn FnOnce(&Place, Rc<WindowAsks>) -> Result<Parts, String>>;

/// What the two threads tell each other.
#[derive(Default)]
struct Shared {
    size: AtomicU64,
    scale: AtomicU64,
    /// The screen's refreshes in thousandths a second (0: not told).
    rate: AtomicU32,
    focused: AtomicBool,
    minimised: AtomicBool,
    /// Nothing of the window is seen (`seen`).
    unseen: AtomicBool,
    fullscreen: AtomicBool,
    /// The window is closed: the game's thread ends.
    stop: AtomicBool,
    /// The game's thread has ended.
    ended: AtomicBool,
    /// The chain is made (`WindowLevel::AlwaysOnTop` before it makes Direct3D refuse a full-screen window).
    chain: AtomicBool,
    /// Asked by the game: 1 full screen, 2 a window.
    want_fullscreen: AtomicU8,
    keys: Mutex<Vec<KeyChange>>,
    /// Bars asked beside the game's picture in a window, and those the window holds (`WindowAsks`).
    side_bars: AtomicBool,
    /// A wide picture asked in a window.
    wide: AtomicBool,
    bars_held: Mutex<Option<([u32; 2], u32)>>,
}

impl Shared {
    fn set_size(&self, w: u32, h: u32) {
        self.size.store(u64::from(w) << 32 | u64::from(h), SeqCst);
        self.minimised.store(w == 0 || h == 0, SeqCst);
    }
    fn size(&self) -> [u32; 2] {
        let s = self.size.load(SeqCst);
        [(s >> 32) as u32, s as u32]
    }
    fn held(&self) -> Option<([u32; 2], u32)> {
        *self.bars_held.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Why the game did not run, or ended.
#[derive(Debug)]
pub enum Failed {
    /// `opening` said so: no window opened, and `run_window` can be called again.
    Opening(String),
    Playing(String),
}

impl Failed {
    pub fn why(self) -> String {
        match self {
            Failed::Opening(why) | Failed::Playing(why) => why,
        }
    }
}

/// Opens the window and runs the game until it is closed. `opening` runs on the game's thread first (the settings, the
/// game's tables): the window opens once it is done. On the program's first thread.
pub fn run_window(opening: impl FnOnce() -> Result<(WindowOptions, Make), String> + Send + 'static) -> Result<(), Failed> {
    run(opening)?.map_err(Failed::Playing)
}

fn run(opening: impl FnOnce() -> Result<(WindowOptions, Make), String> + Send + 'static) -> Result<Result<(), String>, Failed> {
    let shared = Arc::new(Shared::default());
    let (tell, options) = mpsc::channel::<Result<WindowOptions, String>>();
    let (place, placed) = mpsc::channel::<Place>();
    let (loops, looping) = mpsc::channel::<EventLoopProxy<()>>();
    let s = shared.clone();
    // (The game's stack: a Windows program's own first thread has 1 MB, the Mac's 8.)
    let game = std::thread::Builder::new()
        .name("the game".into())
        .stack_size(64 << 20)
        .spawn(move || {
            match opening() {
                Ok((o, make)) => {
                    let _ = tell.send(Ok(o.clone()));
                    let Ok(proxy) = looping.recv() else { return Ok(()) };
                    let _ended = Ended(s.clone(), proxy.clone());
                    // (No place told: the window did not open, and says why itself.)
                    placed.recv().map_or(Ok(()), |place| play(&s, &proxy, make, place, &o))
                }
                Err(e) => {
                    let _ = tell.send(Err(e));
                    Ok(())
                }
            }
        })
        .map_err(|e| Failed::Playing(e.to_string()))?;
    let options = match options.recv() {
        Ok(Ok(options)) => options,
        Ok(Err(e)) => {
            let _ = game.join();
            return Err(Failed::Opening(e));
        }
        Err(_) => return Ok(Err("the game stopped before its window opened".into())),
    };
    // (A program has one of these in its life: made only once a window is to open.)
    let event_loop = EventLoop::new().map_err(|e| Failed::Playing(e.to_string()))?;
    // (Nothing here reads the devices' own events, and a program that takes them has its keyboard hook (`keys`) never called.)
    event_loop.listen_device_events(DeviceEvents::Never);
    let _ = loops.send(event_loop.create_proxy());
    Ok(looped(event_loop, options, place, shared, game))
}

/// The window's thread, from its window's opening to the game's end.
fn looped(event_loop: EventLoop<()>, options: WindowOptions, place: mpsc::Sender<Place>, shared: Arc<Shared>, game: std::thread::JoinHandle<Result<(), String>>) -> Result<(), String> {
    let mut app = App { options, shared: shared.clone(), place: Some(place), window: None, error: None, modifiers: ModifiersState::empty(), pointer_moved: Instant::now(), pointer_hidden: false, top: false, bars: SideBars::default(), asks: WindowAsks::default(), rate_read: Instant::now(), keys: Keys::default(), looked: Instant::now(), unseen: 0 };
    let ran = event_loop.run_app(&mut app).map_err(|e| e.to_string());
    let error = app.error.take();
    shared.stop.store(true, SeqCst);
    // (Closed is closed: the window goes at once, not once the game's thread is done.)
    if let Some(window) = &app.window {
        window.set_visible(false);
    }
    drop(app);
    // The game's thread lets go of everything itself (the controller's motors and R2, the sound, the settings kept).
    let whole = game.join();
    // The window's end is a message winit leaves for this thread: taken now. (Left there, it was taken by the first
    // alert to come, which stood over that window and went with it unseen: the game ended without a word.)
    // SAFETY: this thread's own messages, handed to its windows.
    unsafe {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
    }
    ran?;
    if let Some(e) = error {
        return Err(e);
    }
    whole.map_err(|p| {
        let said = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()));
        format!("the game stopped by a fault: {}", said.unwrap_or_default())
    })?
}

/// Says the game's thread has ended, however it ends.
struct Ended(Arc<Shared>, EventLoopProxy<()>);
impl Drop for Ended {
    fn drop(&mut self) {
        self.0.ended.store(true, SeqCst);
        let _ = self.1.send_event(());
    }
}

/// The game's thread: the loop.
fn play(shared: &Shared, proxy: &EventLoopProxy<()>, make: Make, place: Place, o: &WindowOptions) -> Result<(), String> {
    let deadline = o.deadline;
    let asks = Rc::<WindowAsks>::default();
    asks.set_most_pictures(o.most_pictures);
    asks.set_side_bars(o.side_bars);
    asks.set_wide(o.wide);
    asks.set_bars_held(shared.held());
    asks.set_scale(place.scale);
    asks.set_in_fullscreen(shared.fullscreen.load(SeqCst));
    let mut parts = make(&place, asks.clone())?;
    shared.chain.store(true, SeqCst);
    let _ = proxy.send_event(());
    // SAFETY: this thread's own priority, and a request that ends with it: the screen stays lit while the game plays (a
    // controller does not count as activity).
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
    }
    let mut runner = Runner::new();
    let started = Instant::now();
    let (mut size, mut front, mut away) = (place.size, None, false);
    let (mut missed_since, mut each, mut hz_said) = (None::<Instant>, 1u32, 0.0f64);
    let mut watch = Watch::new(started);
    while !shared.stop.load(SeqCst) && deadline.is_none_or(|d| started.elapsed() < d) {
        if shared.minimised.load(SeqCst) || shared.unseen.load(SeqCst) {
            if !away {
                away = true;
                asks.set_off_screen(true);
                eprintln!("[window] {}: the game stands still", if shared.minimised.load(SeqCst) { "minimised" } else { "not seen" });
                // SAFETY: as above, the request let go.
                unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
            }
            tell_controllers(shared, &mut parts, &mut front);
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        if away {
            away = false;
            asks.set_off_screen(false);
            eprintln!("[window] shown again");
            // SAFETY: as above.
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED) };
            watch.skip();
        }
        let now_size = shared.size();
        if now_size != size && now_size[0] > 0 && now_size[1] > 0 {
            size = now_size;
            parts.draw.resized(size);
        }
        let hz = f64::from(shared.rate.load(SeqCst)) / 1000.0;
        asks.set_screen_rate(hz.round() as u32);
        asks.set_scale(f64::from_bits(shared.scale.load(SeqCst)));
        let fullscreen = shared.fullscreen.load(SeqCst);
        asks.set_in_fullscreen(fullscreen);
        asks.set_bars_held(shared.held());
        // The Frame Rate row: each picture stays a whole number of refreshes.
        let hz = if hz >= 1.0 { hz } else { 60.0 };
        let n = refreshes(hz, asks.most_pictures());
        if n != each || hz != hz_said {
            (each, hz_said) = (n, hz);
            parts.draw.refreshes_each(n, hz);
            eprintln!("[window] the screen refreshes {hz:.2} times a second, each picture stays {n}: {:.2} pictures a second", hz / f64::from(n));
        }
        // Wait for the screen.
        if !parts.draw.next() {
            let since = *missed_since.get_or_insert_with(Instant::now);
            if since.elapsed() > NO_PICTURE {
                return Err(format!("the graphics card gave no picture for {} seconds", NO_PICTURE.as_secs()));
            }
            std::thread::sleep(Duration::from_millis(2));
            continue;
        }
        missed_since = None;
        // Read the keys and the controllers now, run the steps due, draw and show.
        tell_controllers(shared, &mut parts, &mut front);
        let now = started.elapsed();
        let later = if fullscreen { 1 } else { 2 } + (n - 1);
        let show_at = now + Duration::from_secs_f64(f64::from(later) / hz);
        let Parts { controllers, game, draw } = &mut parts;
        let shown = runner.frame(Callback { now, show_at }, controllers.as_mut(), game.as_mut(), draw.as_mut());
        watch.picture(now, started.elapsed(), shown.game_frames, f64::from(n) / hz);
        if let Some(on) = asks.take_fullscreen() {
            shared.want_fullscreen.store(if on { 1 } else { 2 }, SeqCst);
            let _ = proxy.send_event(());
        }
        let bars_changed = shared.side_bars.swap(asks.side_bars(), SeqCst) != asks.side_bars();
        if shared.wide.swap(asks.wide(), SeqCst) != asks.wide() || bars_changed {
            let _ = proxy.send_event(());
        }
        if asks.close_asked() {
            break;
        }
    }
    watch.say();
    drop(parts);
    eprintln!("[window] the game's thread ends after {:.1} s", started.elapsed().as_secs_f64());
    Ok(())
}

/// How long the card may give no picture (its driver restarted, the screen gone) before the game ends with the reason.
const NO_PICTURE: Duration = Duration::from_secs(20);

/// The keys that came since, and whether the window is in front, told to the controllers.
fn tell_controllers(shared: &Shared, parts: &mut Parts, front: &mut Option<bool>) {
    let focused = shared.focused.load(SeqCst);
    if *front != Some(focused) {
        *front = Some(focused);
        parts.controllers.front(focused);
    }
    let keys = std::mem::take(&mut *shared.keys.lock().unwrap_or_else(|e| e.into_inner()));
    for change in keys {
        parts.controllers.key(change);
    }
}

/// How many refreshes each picture stays on a screen of `hz` for at most `most` pictures a second.
fn refreshes(hz: f64, most: Option<u32>) -> u32 {
    match most {
        Some(most) if most > 0 && hz > f64::from(most) * 1.02 => ((hz / f64::from(most)).round() as u32).clamp(1, 4),
        _ => 1,
    }
}

/// What the log says of the run each half minute: the pictures, the wakes that came late, the longest rounds.
struct Watch {
    from: Duration,
    last: Option<Duration>,
    said: u32,
    pictures: u32,
    steps: u32,
    late: u32,
    longest: f64,
    work: Vec<f32>,
    started: Instant,
}

impl Watch {
    fn new(started: Instant) -> Watch {
        Watch { from: Duration::ZERO, last: None, said: 0, pictures: 0, steps: 0, late: 0, longest: 0.0, work: Vec::new(), started }
    }
    fn skip(&mut self) {
        self.last = None;
    }
    fn picture(&mut self, now: Duration, done: Duration, steps: u32, each: f64) {
        self.pictures += 1;
        self.steps += steps;
        if let Some(last) = self.last {
            let gap = (now - last).as_secs_f64();
            self.longest = self.longest.max(gap);
            if gap > each * 1.5 {
                self.late += 1;
            }
        }
        self.last = Some(now);
        self.work.push((done - now).as_secs_f32() * 1e3);
        let every = Duration::from_secs(if self.said < 6 { 5 } else { 30 });
        if now - self.from >= every {
            self.say();
        }
    }
    fn say(&mut self) {
        let now = self.started.elapsed();
        if self.pictures == 0 {
            return;
        }
        self.work.sort_by(f32::total_cmp);
        let at = |p: f32| self.work[((self.work.len() - 1) as f32 * p) as usize];
        eprintln!(
            "[window] {:.0} to {:.0} s: {} pictures ({:.1} a second), {} game frames, {} late, longest gap {:.1} ms; the game's work a picture {:.1} ms in the middle, {:.1} at 99 of 100, {:.1} at most",
            self.from.as_secs_f64(),
            now.as_secs_f64(),
            self.pictures,
            f64::from(self.pictures) / (now - self.from).as_secs_f64().max(0.001),
            self.steps,
            self.late,
            self.longest * 1e3,
            at(0.5),
            at(0.99),
            at(1.0)
        );
        (self.from, self.pictures, self.steps, self.late, self.longest) = (now, 0, 0, 0, 0.0);
        self.work.clear();
        self.said += 1;
    }
}

/// How long the mouse pointer stays still before it hides over the game (as on the Mac).
const POINTER_HIDE: Duration = Duration::from_secs(2);

struct App {
    options: WindowOptions,
    shared: Arc<Shared>,
    place: Option<mpsc::Sender<Place>>,
    window: Option<Window>,
    error: Option<String>,
    modifiers: ModifiersState,
    pointer_moved: Instant,
    pointer_hidden: bool,
    /// The window is "always on top" now.
    top: bool,
    /// The side bars the window holds, followed (`asks.rs`), and this thread's own asks they are told through.
    bars: SideBars,
    asks: WindowAsks,
    /// When the screen's rate was last read (`RATE_LOOK`).
    rate_read: Instant,
    /// The keys by which Windows takes the player out of full screen.
    keys: Keys,
    /// When it was last looked whether the window is seen (`SEEN_LOOK`), and how many looks in a row it was not.
    looked: Instant,
    unseen: u32,
}

/// The smallest the window's inside can be dragged, in the screen's own pixels at every scale: about twice the original's
/// picture (320 x 224) each way, so its letters are still read, and it still fits a quarter of a 1920 x 1080 screen.
const SMALLEST: PhysicalSize<u32> = PhysicalSize::new(640, 480);

/// How often it is looked whether the window is seen, and how many looks in a row must say no before the game stands
/// still (one alone can fall inside a switch between windows).
const SEEN_LOOK: Duration = Duration::from_millis(100);
const UNSEEN_LOOKS: u32 = 3;

/// How often the screen's rate is read again (the player can change it while the window stands still: no event says so).
const RATE_LOOK: Duration = Duration::from_secs(2);

/// The window as the side bars follow it, in the screens' own pixels.
struct BarsOn<'a>(&'a Window, HWND);

impl BarsWindow for BarsOn<'_> {
    fn seen(&self) -> BarsSeen {
        let (size, at) = (self.0.inner_size(), self.0.outer_position().unwrap_or_default());
        ([size.width, size.height], self.0.scale_factor(), [at.x, at.y])
    }

    /// (Its title bar and its inside: the edges Windows adds around them are not seen.)
    fn frame(&self) -> Option<[f64; 4]> {
        let (at, inside, size) = (self.0.outer_position().ok()?, self.0.inner_position().ok()?, self.0.inner_size());
        Some([inside.x, at.y, size.width as i32, inside.y - at.y + size.height as i32].map(f64::from))
    }

    fn screens(&self, each: &mut dyn FnMut(Screen)) {
        for m in self.0.available_monitors() {
            let frame = [m.position().x, m.position().y, m.size().width as i32, m.size().height as i32].map(f64::from);
            each(Screen { frame, work: work_of(&m), share: bar_share(frame[2], frame[3]).unwrap_or(0.0) });
        }
    }

    fn units(&self) -> f64 {
        self.0.scale_factor()
    }

    fn filled(&self) -> Filled {
        if self.0.is_maximized() {
            Filled::Whole
        } else if snapped(self.1) {
            Filled::Part
        } else {
            Filled::No
        }
    }

    fn edge_dragged(&self) -> bool {
        let mut told = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        // SAFETY: this thread only asked what its windows do.
        unsafe { GetGUIThreadInfo(windows::Win32::System::Threading::GetCurrentThreadId(), &mut told) }.is_ok() && told.flags.contains(GUI_INMOVESIZE)
    }

    fn mouse_held(&self) -> bool {
        // SAFETY: only the button asked.
        unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0 }
    }

    fn place(&self, by: [f64; 2], width: f64, height: f64) {
        let (scale, size) = (self.0.scale_factor(), self.0.inner_size());
        let more = |to: f64, from: u32| (to * scale).round() as i32 - from as i32;
        let (wider, higher) = (more(width, size.width), more(height, size.height));
        let mut r = Default::default();
        // SAFETY: our own window, asked its place and given another.
        unsafe {
            if GetWindowRect(self.1, &mut r).is_ok() {
                let (x, y) = (r.left + by[0].round() as i32, r.top + by[1].round() as i32);
                let _ = SetWindowPos(self.1, None, x, y, r.right - r.left + wider, r.bottom - r.top + higher, SWP_NOACTIVATE | SWP_NOZORDER);
            }
        }
    }
}

/// What Windows leaves of a screen to windows (its taskbar's edge taken off), in pixels: x, y, width, height.
fn work_of(m: &MonitorHandle) -> [f64; 4] {
    let mut told = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: the screen asked, into a place of its own.
    let r = if unsafe { GetMonitorInfoW(HMONITOR(m.hmonitor() as _), &mut told) }.as_bool() {
        told.rcWork
    } else {
        let (at, size) = (m.position(), m.size());
        RECT { left: at.x, top: at.y, right: at.x + size.width as i32, bottom: at.y + size.height as i32 }
    };
    [r.left, r.top, r.right - r.left, r.bottom - r.top].map(f64::from)
}

/// Whether Windows has the window against an edge of its screen (snapped): the size it had comes back when it is let go
/// of that. (Asked by name: a Windows before 10's 1903 has no such word, and says no.)
fn snapped(window: HWND) -> bool {
    type Asked = unsafe extern "system" fn(HWND) -> BOOL;
    static ASKED: OnceLock<Option<Asked>> = OnceLock::new();
    let asked = ASKED.get_or_init(|| {
        // SAFETY: Windows' own library, loaded already by any window, and its word by its name and its shape.
        unsafe {
            let user = GetModuleHandleW(w!("user32.dll")).ok()?;
            GetProcAddress(user, s!("IsWindowArranged")).map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, Asked>(f))
        }
    });
    // SAFETY: our own window, asked only.
    asked.is_some_and(|asked| unsafe { asked(window) }.as_bool())
}

/// Where a window opens on a screen `screen` whose room for windows is `work` (x, y, width, height), and its inside's
/// size, all in pixels: `size` asked, its title bar `title` high, `up` above the screen's middle. Larger than the room
/// (a small screen at a large scale), it is made smaller in its own shape; it always stands whole in the room.
fn opens_at(screen: [f64; 4], work: [f64; 4], size: [f64; 2], title: f64, up: f64) -> ([f64; 2], [f64; 2]) {
    let fits = (work[2] / size[0]).min((work[3] - title) / size[1]).min(1.0);
    let [w, h] = size.map(|s| (s * fits).floor());
    let x = screen[0] + ((screen[2] - w) / 2.0).trunc();
    let y = screen[1] + ((screen[3] - h) / 2.0).trunc() - up;
    ([kept_in(x, w, work[0], work[0] + work[2]), kept_in(y, title + h, work[1], work[1] + work[3])], [w, h])
}

/// The window's handle.
fn handle_of(window: &Window) -> Result<(isize, isize), String> {
    match window.window_handle().map_err(|e| e.to_string())?.as_raw() {
        RawWindowHandle::Win32(h) => Ok((h.hwnd.get(), h.hinstance.map_or(0, |i| i.get()))),
        _ => Err("not a Windows window".into()),
    }
}

impl App {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<Window, String> {
        let o = &self.options;
        let screen = event_loop.primary_monitor().or_else(|| event_loop.available_monitors().next());
        let mut at = Window::default_attributes().with_title(o.title.clone()).with_inner_size(LogicalSize::new(o.width, o.height)).with_min_inner_size(SMALLEST);
        // Made hidden, given its size (full screen's, or with the side bars asked from the start), then shown: it is
        // never seen at any other.
        at = at.with_visible(false);
        if let Some(m) = &screen {
            // (On that screen from the start, so its scale is that screen's.)
            at = at.with_position(PhysicalPosition::new(m.position().x, m.position().y));
        }
        let window = event_loop.create_window(at).map_err(|e| e.to_string())?;
        let (hwnd, hinstance) = handle_of(&window)?;
        if let Some(m) = &screen {
            // In the middle of the screen, across, whole in what its taskbar leaves. One that opens in full screen has
            // this place too, for when it leaves it.
            let on = BarsOn(&window, HWND(hwnd as _));
            let (now, scale) = (on.frame().unwrap_or_default(), window.scale_factor());
            let inside = f64::from(window.inner_size().height);
            let whole = [m.position().x, m.position().y, m.size().width as i32, m.size().height as i32].map(f64::from);
            let (to, size) = opens_at(whole, work_of(m), [(o.width * scale).floor(), (o.height * scale).floor()], now[3] - inside, (40.0 * scale).floor());
            on.place([to[0] - now[0], to[1] - now[1]], size[0] / scale, size[1] / scale);
        }
        if o.fullscreen {
            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        self.shared.side_bars.store(o.side_bars, SeqCst);
        self.shared.wide.store(o.wide, SeqCst);
        let sides = Sides { wide: o.wide, bars: o.side_bars };
        if sides.any() && !o.fullscreen {
            self.bars.look(sides, &BarsOn(&window, HWND(hwnd as _)), &self.asks);
        }
        // Black until the game's first picture lies over it (Windows shows a window nobody painted white).
        // SAFETY: our own window's class, given a brush of Windows' own that is never let go.
        unsafe { SetClassLongPtrW(HWND(hwnd as _), GCLP_HBRBACKGROUND, GetStockObject(BLACK_BRUSH).0 as isize) };
        window.set_visible(true);
        window.focus_window();
        let shared = self.shared.clone();
        crate::menu::attach_over(HWND(hwnd as _), move || shared.want_fullscreen.store(2, SeqCst));
        let size = window.inner_size();
        let s = &self.shared;
        s.set_size(size.width, size.height);
        s.scale.store(window.scale_factor().to_bits(), SeqCst);
        s.fullscreen.store(window.fullscreen().is_some(), SeqCst);
        s.focused.store(window.has_focus(), SeqCst);
        self.rate(&window);
        *s.bars_held.lock().unwrap_or_else(|e| e.into_inner()) = self.asks.bars_held();
        let place = Place {
            hwnd,
            hinstance,
            size: [size.width, size.height],
            screen: window.current_monitor().map(|m| [m.size().width, m.size().height]),
            scale: window.scale_factor(),
        };
        eprintln!("[window] open: {}x{} pixels, scale {}, process {}, handle {:#x}", size.width, size.height, place.scale, std::process::id(), place.hwnd);
        if let Some(to) = self.place.take() {
            let _ = to.send(place);
        }
        Ok(window)
    }

    /// The side bars followed while it is a window, and what it holds told to the game's thread.
    fn follow_bars(&mut self) {
        let asked = Sides { wide: self.shared.wide.load(SeqCst), bars: self.shared.side_bars.load(SeqCst) };
        let Some(w) = &self.window else { return };
        if self.shared.minimised.load(SeqCst) || w.fullscreen().is_some() {
            return;
        }
        if let Ok((hwnd, _)) = handle_of(w) {
            self.bars.follow(asked, &BarsOn(w, HWND(hwnd as _)), &self.asks, Instant::now());
        }
        *self.shared.bars_held.lock().unwrap_or_else(|e| e.into_inner()) = self.asks.bars_held();
    }

    /// Whether the window is seen, looked at now and then.
    fn look(&mut self) {
        if self.looked.elapsed() < SEEN_LOOK {
            return;
        }
        self.looked = Instant::now();
        let Some(Ok((hwnd, _))) = self.window.as_ref().map(handle_of) else { return };
        let why = if self.shared.minimised.load(SeqCst) { None } else { crate::seen::unseen(HWND(hwnd as _)) };
        self.unseen = if why.is_some() { self.unseen + 1 } else { 0 };
        if self.unseen == UNSEEN_LOOKS {
            eprintln!("[window] not seen: {}", why.unwrap_or_default());
        }
        self.shared.unseen.store(self.unseen >= UNSEEN_LOOKS, SeqCst);
    }

    fn rate(&self, window: &Window) {
        let mhz = window.current_monitor().and_then(|m| m.refresh_rate_millihertz()).unwrap_or(0);
        self.shared.rate.store(mhz, SeqCst);
    }

    fn full(&self, on: bool) {
        if let Some(w) = &self.window
            && w.fullscreen().is_some() != on
        {
            // (Never on top while it changes: set again once it is done, `about_to_wait`.)
            w.set_window_level(WindowLevel::Normal);
            // (winit keeps its own word that the window is minimised, and takes it back only when Windows' own restore
            // command brings the window back; another program, or a second start of ours, brings it back without one. While
            // that word stood the title bar and frame stayed on in full screen. Said here it is right again, and a window
            // really minimised is brought back first.)
            w.set_minimized(false);
            w.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
            self.shared.fullscreen.store(on, SeqCst);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        match self.open(event_loop) {
            Ok(w) => self.window = Some(w),
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let key = |c| self.shared.keys.lock().unwrap_or_else(|e| e.into_inner()).push(c);
        match event {
            // (The window stays until the game's thread has let go of everything, `about_to_wait`.)
            WindowEvent::CloseRequested | WindowEvent::Destroyed => self.shared.stop.store(true, SeqCst),
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::KeyboardInput { event, is_synthetic, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else { return };
                let down = event.state == ElementState::Pressed;
                // Alt+Enter or F11: full screen in or out, never a key for the game (its letting go is).
                if down && (code == KeyCode::F11 || code == KeyCode::Enter && self.modifiers.alt_key()) {
                    // (Nor is a key still held as the window gets the keyboard, which winit says pressed again: the window
                    // brought back by that very key would leave full screen at once.)
                    if !event.repeat && !is_synthetic {
                        let now = self.window.as_ref().is_some_and(|w| w.fullscreen().is_some());
                        self.full(!now);
                    }
                    return;
                }
                key(if down { KeyChange::Down(code) } else { KeyChange::Up(code) });
            }
            WindowEvent::Focused(on) => {
                self.shared.focused.store(on, SeqCst);
                if !on {
                    self.keys.hold_off(false);
                    key(KeyChange::AllUp);
                }
            }
            WindowEvent::CursorMoved { .. } => {
                self.pointer_moved = Instant::now();
                if self.pointer_hidden && let Some(w) = &self.window {
                    w.set_cursor_visible(true);
                    self.pointer_hidden = false;
                }
            }
            WindowEvent::Resized(size) => {
                self.shared.set_size(size.width, size.height);
                if let Some(w) = &self.window {
                    self.rate(w);
                    self.shared.fullscreen.store(w.fullscreen().is_some(), SeqCst);
                }
            }
            WindowEvent::Moved(_) => {
                if let Some(w) = &self.window {
                    self.rate(w);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => self.shared.scale.store(scale_factor.to_bits(), SeqCst),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.shared.ended.load(SeqCst) {
            event_loop.exit();
            return;
        }
        match self.shared.want_fullscreen.swap(0, SeqCst) {
            1 => self.full(true),
            2 => self.full(false),
            _ => {}
        }
        self.follow_bars();
        self.look();
        if self.rate_read.elapsed() >= RATE_LOOK {
            self.rate_read = Instant::now();
            self.window.iter().for_each(|w| self.rate(w));
        }
        if let Some(w) = &self.window {
            // In full screen nothing may lie over the game's picture (NVIDIA's invisible overlay did): on top while the
            // game has the keyboard, let go of the moment another program does.
            let alone = w.fullscreen().is_some() && self.shared.focused.load(SeqCst);
            self.keys.hold_off(alone);
            let top = alone && self.shared.chain.load(SeqCst);
            if top != self.top {
                self.top = top;
                w.set_window_level(if top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
            }
            if !self.pointer_hidden && self.pointer_moved.elapsed() >= POINTER_HIDE {
                w.set_cursor_visible(false);
                self.pointer_hidden = true;
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(100)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window opens whole in what the taskbar leaves, its picture 4:3, at every scale; where it fits as it is, in the
    /// place it always had.
    #[test]
    fn a_window_opens_inside_its_screen() {
        for (screen, scale) in [([1920.0, 1080.0], 1.0), ([1920.0, 1080.0], 1.25), ([1920.0, 1080.0], 1.5), ([1280.0, 800.0], 1.5), ([1366.0, 768.0], 1.0), ([3840.0, 2160.0], 2.0), ([1080.0, 1920.0], 1.5)] {
            let whole = [0.0, 0.0, screen[0], screen[1]];
            let work = [0.0, 0.0, screen[0], screen[1] - 40.0 * scale];
            let (size, title) = ([896.0 * scale, 672.0 * scale], (31.0_f64 * scale).round());
            let ([x, y], [w, h]) = opens_at(whole, work, size, title, 40.0 * scale);
            assert!(x >= 0.0 && y >= 0.0 && x + w <= work[2] && y + title + h <= work[3], "{screen:?} at {scale}: {x},{y} {w}x{h}");
            assert!((w - h * 4.0 / 3.0).abs() < 2.0, "{screen:?} at {scale}: 4:3, {w}x{h}");
            assert!(w == size[0] || w >= work[2] - 1.0 || title + h >= work[3] - 1.0, "no smaller than it must be: {w}x{h}");
        }
        assert_eq!(opens_at([0.0, 0.0, 1920.0, 1080.0], [0.0, 0.0, 1920.0, 1040.0], [896.0, 672.0], 31.0, 40.0), ([512.0, 164.0], [896.0, 672.0]));
        // (At 150 % on that screen it was 1344 x 1008, its foot 34 pixels under the taskbar's edge.)
        assert_eq!(opens_at([0.0, 0.0, 1920.0, 1080.0], [0.0, 0.0, 1920.0, 1020.0], [1344.0, 1008.0], 46.0, 60.0).1, [1298.0, 974.0]);
    }
}
