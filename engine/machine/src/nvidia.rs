// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! NVIDIA's own library (NVML), which its driver puts in Windows' system folder: the card's watts,
//! which Windows itself does not tell. Taken from there only, never from another folder; a PC without it does without.

use std::ffi::{CString, c_char, c_void};

use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

type Device = *mut c_void;
type Ask = unsafe extern "C" fn(Device, *mut u32) -> i32;

pub struct Nvidia {
    library: HMODULE,
    device: Device,
    power: Option<Ask>,
    /// The watts it may draw.
    pub limit: Option<f32>,
}

impl Nvidia {
    /// The card at `address` (bus, device, function). None: not NVIDIA's, or no library.
    pub fn open(address: [u32; 3]) -> Option<Nvidia> {
        let name: Vec<u16> = "nvml.dll\0".encode_utf16().collect();
        let library = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if library.is_null() {
            return None;
        }
        // (From here its drop lets the library go; the shutdown answers "not started" harmlessly if the start failed.)
        let mut n = Nvidia { library, device: std::ptr::null_mut(), power: None, limit: None };
        // SAFETY: each name's shape is the one NVIDIA's nvml.h gives it.
        unsafe {
            let start: unsafe extern "C" fn() -> i32 = n.find(c"nvmlInit_v2".as_ptr())?;
            if start() != 0 {
                return None;
            }
            let by_address: unsafe extern "C" fn(*const c_char, *mut Device) -> i32 = n.find(c"nvmlDeviceGetHandleByPciBusId_v2".as_ptr())?;
            let place = CString::new(format!("00000000:{:02X}:{:02X}.{:X}", address[0], address[1], address[2])).ok()?;
            if by_address(place.as_ptr(), &mut n.device) != 0 {
                return None;
            }
            n.power = n.find(c"nvmlDeviceGetPowerUsage".as_ptr());
            let limit: Option<Ask> = n.find(c"nvmlDeviceGetEnforcedPowerLimit".as_ptr());
            n.limit = n.one(limit).filter(|&mw| mw > 0).map(|mw| mw as f32 / 1000.0);
        }
        Some(n)
    }

    /// A function of the library as the shape `F`.
    ///
    /// # Safety
    /// `F` is a function pointer of that function's true shape.
    unsafe fn find<F: Copy>(&self, name: *const c_char) -> Option<F> {
        const { assert!(size_of::<F>() == size_of::<usize>()) };
        let found = unsafe { GetProcAddress(self.library, name.cast()) }?;
        Some(unsafe { std::mem::transmute_copy(&found) })
    }

    fn one(&self, ask: Option<Ask>) -> Option<u32> {
        let mut told = 0;
        (unsafe { ask?(self.device, &mut told) } == 0).then_some(told)
    }

    pub fn watts(&self) -> Option<f32> {
        self.one(self.power).map(|mw| mw as f32 / 1000.0)
    }
}

impl Drop for Nvidia {
    fn drop(&mut self) {
        unsafe {
            if let Some(stop) = self.find::<unsafe extern "C" fn() -> i32>(c"nvmlShutdown".as_ptr()) {
                stop();
            }
            FreeLibrary(self.library);
        }
    }
}
