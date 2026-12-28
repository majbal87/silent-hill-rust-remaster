// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The DualSenses on this PC, by cable and by Bluetooth, each read from its own input report by a thread that keeps the
//! newest reading (250 a second on the cable), so none waits in a queue.
//!
//! One thread finds them: it looks at the start and each time Windows says a device came (nothing is polled while none
//! is there). A controller on the cable and on Bluetooth at once is one controller, its cable kept, as macOS keeps it:
//! the two are told by the controller's own address (its feature report 09h). Nothing is ever written here.
//!
//! Over Bluetooth a DualSense sends a short report without its full buttons until one of its feature reports is read
//! (SDL's finding); reading its firmware does that.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_NOTIFY_ACTION, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER, CM_NOTIFY_FILTER_0, CM_NOTIFY_FILTER_0_2, CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CM_Register_Notification,
    CM_Unregister_Notification, CR_SUCCESS, HCMNOTIFICATION,
};
use windows::core::GUID;

use super::super::Snapshot;
use super::super::dualsense::windows_side::{Place, firmware, with_api};
use super::super::dualsense::{MAKER, PRODUCTS, crc32};
use super::wait::{self, Bell, Timer};

/// While Windows' word of new devices cannot be had, how often a controller is looked for.
const LOOK: Duration = Duration::from_secs(2);
/// After a device came, how soon it is looked for again while a DualSense there does not open yet, and how often.
const AGAIN: Duration = Duration::from_millis(250);
const TRIES: u32 = 12;
/// A controller that says nothing for this long holds nothing: every button let go until it speaks again (its reports
/// come every 4 ms; another program can stop them, Windows' Game Bar does on some PCs).
const SILENT: Duration = Duration::from_millis(250);

/// The newest reading of one controller: which connection it is (counted), where it is, its inputs, when they came.
#[derive(Clone)]
pub struct Seen {
    pub key: usize,
    pub place: Place,
    inputs: Snapshot,
    /// When its inputs last changed, and when its last report came.
    pub changed: Instant,
    heard: Instant,
}

impl Seen {
    pub fn inputs(&self) -> Snapshot {
        if self.heard.elapsed() < SILENT { self.inputs } else { Snapshot::default() }
    }
}

struct One {
    key: usize,
    place: Place,
    address: Option<[u8; 6]>,
    seen: Seen,
    /// Told to end (its cable took over, or the game ends).
    end: Arc<AtomicBool>,
}

#[derive(Default)]
struct Shared {
    /// In the order they came.
    all: Mutex<Vec<One>>,
    end: AtomicBool,
    /// The first look is over.
    looked: AtomicBool,
}

impl Shared {
    fn all(&self) -> MutexGuard<'_, Vec<One>> {
        self.all.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The DualSenses there are.
pub struct DualSenses {
    shared: Arc<Shared>,
    bell: Option<Bell>,
    finder: Option<std::thread::JoinHandle<()>>,
}

impl DualSenses {
    pub fn start() -> DualSenses {
        let shared = Arc::new(Shared::default());
        let bell = Bell::new().ok();
        let finder = bell.clone().and_then(|b| {
            let s = shared.clone();
            std::thread::Builder::new().name("dualsenses".into()).spawn(move || find(&s, &b)).ok()
        });
        if finder.is_none() {
            shared.looked.store(true, Ordering::Release);
        }
        DualSenses { shared, bell, finder }
    }

    /// The first look is over: a DualSense that was there at the start is there now.
    pub fn looked(&self) -> bool {
        self.shared.looked.load(Ordering::Acquire)
    }

    /// Every one's newest reading, in the order they came.
    pub fn seen(&self, into: &mut Vec<Seen>) {
        into.clear();
        into.extend(self.shared.all().iter().map(|o| o.seen.clone()));
    }
}

impl Drop for DualSenses {
    fn drop(&mut self) {
        self.shared.end.store(true, Ordering::Release);
        if let Some(b) = &self.bell {
            b.ring();
        }
        if let Some(t) = self.finder.take() {
            let _ = t.join();
        }
    }
}

/// Windows' word that a device came (any that speaks as a controller does), rung on a bell until dropped.
struct Arrivals {
    handle: HCMNOTIFICATION,
    /// Kept for Windows, which rings through its address.
    _bell: Box<Bell>,
}

/// GUID_DEVINTERFACE_HID: the devices that speak as a controller does.
const HID: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);

unsafe extern "system" fn arrived(_: HCMNOTIFICATION, bell: *const c_void, _: CM_NOTIFY_ACTION, _: *const CM_NOTIFY_EVENT_DATA, _: u32) -> u32 {
    // SAFETY: the bell `Arrivals` keeps until Windows was told to stop.
    unsafe { &*bell.cast::<Bell>() }.ring();
    0
}

impl Arrivals {
    fn tell(bell: &Bell) -> Option<Arrivals> {
        let bell = Box::new(bell.clone());
        let filter = CM_NOTIFY_FILTER {
            cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
            Flags: 0,
            FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
            Reserved: 0,
            u: CM_NOTIFY_FILTER_0 { DeviceInterface: CM_NOTIFY_FILTER_0_2 { ClassGuid: HID } },
        };
        let mut handle = HCMNOTIFICATION::default();
        // SAFETY: the filter is read during the call; the bell stays where it is until `drop`.
        let said = unsafe { CM_Register_Notification(&filter, Some((&raw const *bell).cast()), Some(arrived), &mut handle) };
        (said == CR_SUCCESS).then_some(Arrivals { handle, _bell: bell })
    }
}

impl Drop for Arrivals {
    fn drop(&mut self) {
        // SAFETY: our own registration; Windows waits for a call under way to end.
        unsafe {
            let _ = CM_Unregister_Notification(self.handle);
        }
    }
}

/// Finds the DualSenses and starts a reader for each, until the end.
fn find(shared: &Arc<Shared>, bell: &Bell) {
    let timer = Timer::new();
    let arrivals = Arrivals::tell(bell);
    if arrivals.is_none() {
        eprintln!("[controller] Windows does not say when a controller comes: looked for every {} s", LOOK.as_secs());
    }
    let mut readers = Vec::new();
    let (mut key, mut tries) = (0usize, 0);
    while !shared.end.load(Ordering::Acquire) {
        let all_open = look(shared, bell, &mut key, &mut readers);
        shared.looked.store(true, Ordering::Release);
        readers.retain(|r: &std::thread::JoinHandle<()>| !r.is_finished());
        tries = if all_open { 0 } else { tries + 1 };
        let wait = match (&arrivals, all_open) {
            (_, false) if tries <= TRIES => AGAIN,
            (None, _) => LOOK,
            (Some(_), _) => Duration::from_secs(3600),
        };
        if timer.wait(bell, wait) {
            tries = 0;
        }
    }
    drop(arrivals);
    for o in shared.all().iter() {
        o.end.store(true, Ordering::Release);
    }
    for r in readers {
        let _ = r.join();
    }
    shared.all().clear();
}

/// One look: a reader started for each DualSense that has none; false: one is there that did not open.
fn look(shared: &Arc<Shared>, bell: &Bell, key: &mut usize, readers: &mut Vec<std::thread::JoinHandle<()>>) -> bool {
    let there = with_api(|api| {
        api.reset_devices().map_err(|e| e.to_string())?;
        for product in PRODUCTS {
            api.add_devices(MAKER, product).map_err(|e| e.to_string())?;
        }
        let place = |d: &hidapi::DeviceInfo| Place { path: d.path().to_owned(), bluetooth: matches!(d.bus_type(), hidapi::BusType::Bluetooth), container: None };
        Ok(api.device_list().map(place).collect::<Vec<_>>())
    });
    let Ok(mut there) = there else { return false };
    // The cable first: the same controller's Bluetooth is then known for its twin.
    there.sort_by_key(|p| p.bluetooth);
    let mut all_open = true;
    for mut place in there {
        if shared.all().iter().any(|o| o.place == place) {
            continue;
        }
        let device = match place.open() {
            Ok(d) => d,
            Err(e) => {
                eprintln!("[controller] a DualSense over {} does not open ({e})", place.link());
                all_open = false;
                continue;
            }
        };
        place.container = container(&device);
        let address = address(&device);
        let twin = |o: &One| address.is_some() && o.address == address;
        if place.bluetooth && shared.all().iter().any(|o| twin(o) && !o.place.bluetooth) {
            continue; // the same controller, on the cable already
        }
        let update = firmware(&device); // (over Bluetooth this also asks for its full report)
        *key += 1;
        let now = Instant::now();
        let end = Arc::new(AtomicBool::new(false));
        let seen = Seen { key: *key, place: place.clone(), inputs: Snapshot::default(), changed: now, heard: now };
        {
            let mut all = shared.all();
            // Its cable takes over from its Bluetooth, in its place in the order.
            let at = all.iter().position(&twin);
            let one = One { key: *key, place: place.clone(), address, seen, end: end.clone() };
            match at {
                Some(at) => {
                    all[at].end.store(true, Ordering::Release);
                    all[at] = one;
                }
                None => all.push(one),
            }
        }
        eprintln!("[controller] a DualSense over {}, firmware update {update:04X}: its buttons and sticks are the game's", place.link());
        let (s, b, k) = (shared.clone(), bell.clone(), *key);
        let reader = std::thread::Builder::new().name("dualsense".into()).spawn(move || {
            read(&s, &device, k, place.bluetooth, &end);
            let mut all = s.all();
            if let Some(at) = all.iter().position(|o| o.key == k) {
                all.remove(at);
                drop(all);
                // (Its other link, if it has one, is found now.)
                b.ring();
            }
        });
        match reader {
            Ok(r) => readers.push(r),
            Err(_) => shared.all().retain(|o| o.key != *key),
        }
    }
    all_open
}

/// The number Windows gives every part of the one thing plugged in.
fn container(device: &hidapi::HidDevice) -> Option<u128> {
    let g = device.get_container_id().ok()?;
    Some((u128::from(g.data1) << 96) | (u128::from(g.data2) << 80) | (u128::from(g.data3) << 64) | u128::from(u64::from_be_bytes(g.data4)))
}

/// The controller's own address, the same on both its links (its feature report 09h, bytes 1 to 6, as Linux reads it).
fn address(device: &hidapi::HidDevice) -> Option<[u8; 6]> {
    let mut b = [0u8; 64];
    b[0] = 0x09;
    let n = device.get_feature_report(&mut b).ok()?;
    let a: [u8; 6] = b[1..7].try_into().ok()?;
    (n >= 7 && a != [0; 6]).then_some(a)
}

/// Reads one controller's reports until it goes or is told to end.
fn read(shared: &Shared, device: &hidapi::HidDevice, key: usize, bluetooth: bool, end: &AtomicBool) {
    wait::on_time();
    let mut b = [0u8; 128];
    let (mut reports, mut bad, since) = (0u64, 0u64, Instant::now());
    let why = loop {
        if end.load(Ordering::Acquire) || shared.end.load(Ordering::Acquire) {
            break "let go".to_string();
        }
        match device.read_timeout(&mut b, 100) {
            Ok(0) => {}
            Ok(n) => match inputs(&b[..n], bluetooth) {
                Some(i) => {
                    reports += 1;
                    let now = Instant::now();
                    if let Some(o) = shared.all().iter_mut().find(|o| o.key == key) {
                        o.seen.heard = now;
                        if o.seen.inputs != i {
                            (o.seen.inputs, o.seen.changed) = (i, now);
                        }
                    }
                }
                None => bad += 1,
            },
            Err(e) => break format!("it went: {e}"),
        }
    };
    eprintln!("[controller] the DualSense over {}: {why}; {reports} reports read in {:.1} s, {bad} others", if bluetooth { "Bluetooth" } else { "the cable" }, since.elapsed().as_secs_f64());
}

/// One input report as the game's names have it (none: not one that says its buttons, or damaged on the air).
///
/// The cable's report 01h and Bluetooth's 31h hold the same from their first stick on, one byte further in on
/// Bluetooth; Bluetooth's ends with a CRC-32 over the seed A1h and itself (Linux's and SDL's drivers). Before a feature
/// report is read Bluetooth sends 01h with ten bytes: the sticks, the buttons, then the triggers.
fn inputs(b: &[u8], bluetooth: bool) -> Option<Snapshot> {
    match (bluetooth, b.first()?) {
        (false, 0x01) if b.len() >= 11 => Some(state([b[1], b[2], b[3], b[4]], [b[5], b[6]], [b[8], b[9], b[10]])),
        (true, 0x31) if b.len() >= 78 => {
            let crc = u32::from_le_bytes([b[74], b[75], b[76], b[77]]);
            (crc32(&[&[0xA1], &b[..74]]) == crc).then(|| state([b[2], b[3], b[4], b[5]], [b[6], b[7]], [b[9], b[10], b[11]]))
        }
        (true, 0x01) if b.len() >= 10 => Some(state([b[1], b[2], b[3], b[4]], [b[8], b[9]], [b[5], b[6], b[7]])),
        _ => None,
    }
}

/// The sticks 0 to 255 straight to -1 to 1, up positive (how Apple's side turns them on the Mac is not known), the
/// triggers' pulls 0 to 255, the three bytes of buttons.
fn state(sticks: [u8; 4], pulls: [u8; 2], held: [u8; 3]) -> Snapshot {
    let axis = |v: u8| (f32::from(v) - 127.5) / 127.5;
    let hat = held[0] & 0x0F;
    let bit = |at: usize, mask: u8| held[at] & mask != 0;
    Snapshot {
        up: matches!(hat, 7 | 0 | 1),
        right: matches!(hat, 1..=3),
        down: matches!(hat, 3..=5),
        left: matches!(hat, 5..=7),
        west: bit(0, 0x10),
        south: bit(0, 0x20),
        east: bit(0, 0x40),
        north: bit(0, 0x80),
        left_shoulder: bit(1, 0x01),
        right_shoulder: bit(1, 0x02),
        left_trigger: f32::from(pulls[0]) / 255.0,
        right_trigger: f32::from(pulls[1]) / 255.0,
        options: bit(1, 0x10),
        menu: bit(1, 0x20),
        left_thumb: bit(1, 0x40),
        right_thumb: bit(1, 0x80),
        home: bit(2, 0x01),
        touchpad: bit(2, 0x02),
        left_stick: [axis(sticks[0]), -axis(sticks[1])],
        right_stick: [axis(sticks[2]), -axis(sticks[3])],
    }
}

/// A place made of nothing, for the checks.
#[cfg(test)]
pub fn nowhere(n: u8) -> Place {
    Place { path: std::ffi::CString::new(format!("nowhere {n}")).unwrap(), bluetooth: false, container: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cable's report at rest, and with everything held.
    #[test]
    fn the_cables_report_reads() {
        let mut b = [0u8; 64];
        (b[0], b[1], b[2], b[3], b[4], b[8]) = (1, 128, 127, 128, 128, 8);
        let s = inputs(&b, false).unwrap();
        assert!(!(s.up || s.down || s.left || s.right || s.south || s.menu));
        assert!(s.left_stick.iter().chain(&s.right_stick).all(|v| v.abs() < 0.01));
        (b[1], b[2], b[8], b[9], b[10], b[6]) = (0, 0, 0x21, 0x20, 2, 255);
        let s = inputs(&b, false).unwrap();
        assert!(s.up && s.right && !s.down && !s.left && s.south && s.menu && !s.options && s.touchpad);
        assert_eq!((s.left_stick, s.right_trigger), ([-1.0, 1.0], 1.0));
        assert!(inputs(&b[..5], false).is_none() && inputs(&[], false).is_none());
    }

    /// Bluetooth's full report gives what the cable's gives, one byte further in; one damaged on the air is left; the
    /// short one before the full ones reads too.
    #[test]
    fn bluetooths_reports_read_as_the_cables() {
        let mut c = [0u8; 64];
        c[..11].copy_from_slice(&[1, 10, 250, 128, 90, 200, 255, 7, 0x83, 0x5A, 0x03]);
        let want = inputs(&c, false).unwrap();
        let mut b = [0u8; 78];
        b[0] = 0x31;
        b[2..65].copy_from_slice(&c[1..64]);
        let crc = crc32(&[&[0xA1], &b[..74]]);
        b[74..].copy_from_slice(&crc.to_le_bytes());
        assert_eq!(inputs(&b, true), Some(want));
        b[5] ^= 1;
        assert_eq!(inputs(&b, true), None);
        let short = [1, c[1], c[2], c[3], c[4], c[8], c[9], c[10], c[5], c[6]];
        assert_eq!(inputs(&short, true), Some(want));
    }

    /// A silent controller holds nothing.
    #[test]
    fn silence_lets_go() {
        let now = Instant::now();
        let held = Snapshot { south: true, ..Snapshot::default() };
        let mut s = Seen { key: 1, place: nowhere(1), inputs: held, changed: now, heard: now };
        assert_eq!(s.inputs(), held);
        s.heard = now.checked_sub(SILENT * 2).unwrap();
        assert_eq!(s.inputs(), Snapshot::default());
    }
}
