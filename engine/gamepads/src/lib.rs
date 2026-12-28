// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The gamepads Windows has beside the DualSense, through SDL 3's gamepad part (build.rs builds it in): Xbox and every
//! pad made like it (XInput), DualShock 4, Switch Pro and Joy-Cons, 8BitDo and the rest, each button by where it sits.
//! Every call is made on the thread that made `Sdl`; it polls, so its caller chooses when.
//!
//! SDL is asked in its own language, by a few functions under our own names (the C file beside this one), which also says
//! what SDL is told at its start: to leave alone the devices the caller keeps for itself, and Windows' timer as it is.
#![cfg(windows)]

#[cfg(feature = "stand-in")]
use std::ffi::c_void;
use std::ffi::{CStr, CString, c_char, c_int};
use std::marker::PhantomData;

/// SDL's gamepad buttons, its own numbers, by where they sit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Button {
    South = 0,
    East = 1,
    West = 2,
    North = 3,
    Back = 4,
    Guide = 5,
    Start = 6,
    LeftStick = 7,
    RightStick = 8,
    LeftShoulder = 9,
    RightShoulder = 10,
    Up = 11,
    Down = 12,
    Left = 13,
    Right = 14,
    Touchpad = 20,
}

/// SDL's gamepad axes, its own numbers: the sticks -32768 to 32767, down positive; the triggers 0 to 32767.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Axis {
    LeftX = 0,
    LeftY = 1,
    RightX = 2,
    RightY = 3,
    LeftTrigger = 4,
    RightTrigger = 5,
}

#[repr(C)]
struct RawGamepad {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn pads_start(ignored: *const c_char, ignored_hid: *const c_char) -> bool;
    fn pads_end();
    fn pads_why() -> *const c_char;
    fn pads_update();
    fn pads_list(ids: *mut u32, makers: *mut u16, products: *mut u16, most: c_int) -> c_int;
    fn pad_open(id: u32) -> *mut RawGamepad;
    fn pad_close(pad: *mut RawGamepad);
    fn pad_connected(pad: *mut RawGamepad) -> bool;
    fn pad_name(pad: *mut RawGamepad) -> *const c_char;
    fn pad_maker(pad: *mut RawGamepad) -> u16;
    fn pad_product(pad: *mut RawGamepad) -> u16;
    fn pad_button(pad: *mut RawGamepad, button: c_int) -> bool;
    fn pad_axis(pad: *mut RawGamepad, axis: c_int) -> i16;
    fn pad_rumble(pad: *mut RawGamepad, low: u16, high: u16, ms: u32) -> bool;
}

/// More pads than a PC has.
const MOST: usize = 32;

fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: SDL's own text, ended by its zero.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// SDL's gamepads, started; ended when dropped. It stays on the thread that made it.
pub struct Sdl {
    not_these: Vec<(u16, u16)>,
    _here: PhantomData<*mut ()>,
}

impl Sdl {
    /// Starts SDL's gamepads. `not_these`: the controllers (maker, product) it never opens, reads or writes.
    pub fn new(not_these: &[(u16, u16)]) -> Result<Sdl, String> {
        let ours: Vec<String> = not_these.iter().map(|(maker, product)| format!("0x{maker:04x}/0x{product:04x}")).collect();
        // (What the environment lists already, the pads Steam stands in for, stays listed.)
        let list = |name: &str| CString::new(std::env::var(name).into_iter().chain(ours.iter().cloned()).collect::<Vec<_>>().join(",")).map_err(|e| e.to_string());
        let (ignored, ignored_hid) = (list("SDL_GAMECONTROLLER_IGNORE_DEVICES")?, list("SDL_HIDAPI_IGNORE_DEVICES")?);
        // SAFETY: two texts ended by zeros, which SDL copies.
        unsafe {
            if !pads_start(ignored.as_ptr(), ignored_hid.as_ptr()) {
                return Err(text(pads_why()));
            }
        }
        Ok(Sdl { not_these: not_these.to_vec(), _here: PhantomData })
    }

    /// Every pad's inputs taken anew, and the pads that came or went noticed.
    pub fn update(&self) {
        // SAFETY: on SDL's thread.
        unsafe { pads_update() }
    }

    /// The pads connected now.
    pub fn ids(&self) -> Vec<u32> {
        let (mut ids, mut makers, mut products) = ([0u32; MOST], [0u16; MOST], [0u16; MOST]);
        // SAFETY: three lists of our own with room for `MOST`.
        let n = unsafe { pads_list(ids.as_mut_ptr(), makers.as_mut_ptr(), products.as_mut_ptr(), MOST as c_int) };
        let n = (n.max(0) as usize).min(MOST);
        // (SDL's own list keeps the caller's devices out; once more here, before anything is opened.)
        (0..n).filter(|&i| !self.not_these.contains(&(makers[i], products[i]))).map(|i| ids[i]).collect()
    }

    /// The pad `id` opened (none: it went, or Windows refused it).
    pub fn open(&self, id: u32) -> Option<Gamepad<'_>> {
        // SAFETY: on SDL's thread.
        let raw = unsafe { pad_open(id) };
        (!raw.is_null()).then_some(Gamepad { raw, id, _sdl: PhantomData })
    }
}

impl Drop for Sdl {
    fn drop(&mut self) {
        // SAFETY: every pad is closed by now (each borrows this).
        unsafe { pads_end() }
    }
}

/// One pad, open; its rumble ends and it is let go when dropped.
pub struct Gamepad<'a> {
    raw: *mut RawGamepad,
    id: u32,
    _sdl: PhantomData<&'a Sdl>,
}

impl Gamepad<'_> {
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn connected(&self) -> bool {
        // SAFETY: our own open pad, here and below.
        unsafe { pad_connected(self.raw) }
    }

    pub fn name(&self) -> String {
        text(unsafe { pad_name(self.raw) })
    }

    /// Its maker and product numbers.
    pub fn made_by(&self) -> (u16, u16) {
        unsafe { (pad_maker(self.raw), pad_product(self.raw)) }
    }

    pub fn held(&self, button: Button) -> bool {
        unsafe { pad_button(self.raw, button as c_int) }
    }

    pub fn axis(&self, axis: Axis) -> i16 {
        unsafe { pad_axis(self.raw, axis as c_int) }
    }

    /// The large (low, left) and small (high, right) motors at these strengths for `ms`, at most 65,535; false: it has none.
    pub fn rumble(&self, large: u16, small: u16, ms: u32) -> bool {
        unsafe { pad_rumble(self.raw, large, small, ms) }
    }
}

impl Drop for Gamepad<'_> {
    fn drop(&mut self) {
        // SAFETY: our own pad, closed once (SDL stills its motors as it closes).
        unsafe { pad_close(self.raw) }
    }
}

/// A pad made of nothing, for checks on a PC without one: SDL takes it as it takes any other.
#[cfg(feature = "stand-in")]
pub mod stand_in {
    use super::*;
    use std::sync::Mutex;

    unsafe extern "C" {
        fn stand_in_connect(maker: u16, product: u16, rumble: unsafe extern "C" fn(*mut c_void, u16, u16) -> bool) -> u32;
        fn stand_in_disconnect(id: u32);
        fn stand_in_press(pad: *mut RawGamepad, button: c_int, down: bool);
        fn stand_in_push(pad: *mut RawGamepad, axis: c_int, value: i16);
    }

    /// Every rumble the stand-ins were given (large, small).
    pub static RUMBLED: Mutex<Vec<(u16, u16)>> = Mutex::new(Vec::new());

    unsafe extern "C" fn rumble(_: *mut c_void, large: u16, small: u16) -> bool {
        RUMBLED.lock().unwrap_or_else(|e| e.into_inner()).push((large, small));
        true
    }

    /// Connects one that says it is `product` by `maker`; its number (none: SDL would not).
    pub fn connect(_: &Sdl, maker: u16, product: u16) -> Option<u32> {
        // SAFETY: the function given lives as long as the program.
        let id = unsafe { stand_in_connect(maker, product, rumble) };
        (id != 0).then_some(id)
    }

    pub fn disconnect(_: &Sdl, id: u32) {
        // SAFETY: a number `connect` gave.
        unsafe { stand_in_disconnect(id) }
    }

    impl Gamepad<'_> {
        /// A stand-in's own button and axis (0 to 20, 0 to 5), as its next reading gives them.
        pub fn press(&self, button: Button, down: bool) {
            // SAFETY: our own open pad.
            unsafe { stand_in_press(self.raw, button as c_int, down) }
        }

        pub fn push(&self, axis: Axis, value: i16) {
            // SAFETY: as above.
            unsafe { stand_in_push(self.raw, axis as c_int, value) }
        }
    }
}

#[cfg(all(test, feature = "stand-in"))]
mod tests {
    use super::*;

    /// SDL starts; a stand-in like an Xbox pad is a gamepad, its buttons, sticks and triggers read as given, its motors
    /// told; one that says it is a DualSense is never shown.
    #[test]
    fn a_pad_reads_and_rumbles_and_a_dualsense_is_left_alone() {
        let sdl = Sdl::new(&[(0x054C, 0x0CE6), (0x054C, 0x0DF2)]).expect("SDL");
        let real = sdl.ids();
        println!("connected here beside the stand-ins: {}", real.len());
        let id = stand_in::connect(&sdl, 0x045E, 0x0B12).expect("a stand-in");
        stand_in::connect(&sdl, 0x054C, 0x0CE6);
        sdl.update();
        let now: Vec<u32> = sdl.ids().into_iter().filter(|i| !real.contains(i)).collect();
        assert_eq!(now, [id], "the DualSense's twin is not shown");
        let pad = sdl.open(id).expect("open");
        assert_eq!(pad.made_by(), (0x045E, 0x0B12));
        pad.press(Button::South, true);
        pad.press(Button::Down, true);
        pad.push(Axis::LeftY, -32768);
        pad.push(Axis::RightTrigger, 32767);
        sdl.update();
        assert!(pad.held(Button::South) && pad.held(Button::Down) && !pad.held(Button::East));
        assert_eq!((pad.axis(Axis::LeftY), pad.axis(Axis::LeftX)), (-32768, 0));
        assert!(pad.axis(Axis::RightTrigger) > 32_000);
        assert!(pad.rumble(65535, 2570, 1000));
        assert_eq!(stand_in::RUMBLED.lock().unwrap().last(), Some(&(65535, 2570)));
        stand_in::disconnect(&sdl, id);
        sdl.update();
        assert!(!pad.connected());
    }
}
