// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The DualSense's report on Windows: where one is and how it is opened (`dualsense::Reports`), and the guard every
//! report passes before it is written.
//!
//! The guard is the controller's safety, whatever the code above it does: nothing for L2, no trigger effect but the
//! game's four (off 05h, resist 21h, gun 25h, vibrate 26h: the ones the controller bounds itself), no other report. The
//! trigger effects without that bound killed two of the owner's controllers.

use std::ffi::CString;
use std::sync::{Mutex, PoisonError};

/// Where a DualSense is: its Windows path, its link, and the number Windows gives every part of the one thing plugged
/// in (its sound device has the same).
#[derive(Clone, Debug)]
pub struct Place {
    pub path: CString,
    pub bluetooth: bool,
    pub container: Option<u128>,
}

impl PartialEq for Place {
    fn eq(&self, other: &Place) -> bool {
        self.path == other.path
    }
}

/// The library's list of devices, made once: making it asks every device of the PC its names.
static API: Mutex<Option<hidapi::HidApi>> = Mutex::new(None);

pub fn with_api<R>(f: impl FnOnce(&mut hidapi::HidApi) -> Result<R, String>) -> Result<R, String> {
    let mut api = API.lock().unwrap_or_else(PoisonError::into_inner);
    if api.is_none() {
        *api = Some(hidapi::HidApi::new().map_err(|e| e.to_string())?);
    }
    match api.as_mut() {
        Some(api) => f(api),
        None => Err("no list of devices".into()),
    }
}

impl Place {
    pub fn link(&self) -> &'static str {
        if self.bluetooth { "Bluetooth" } else { "the cable" }
    }

    pub fn open(&self) -> Result<hidapi::HidDevice, String> {
        with_api(|api| api.open_path(&self.path).map_err(|e| e.to_string()))
    }
}

/// The firmware's update number (its feature report 20h, bytes 44-45; 0 when unread).
pub fn firmware(device: &hidapi::HidDevice) -> u16 {
    let mut b = [0u8; 64];
    b[0] = 0x20;
    match device.get_feature_report(&mut b) {
        Ok(n) if n >= 46 => u16::from_le_bytes([b[44], b[45]]),
        _ => 0,
    }
}

/// Nothing goes to the controller that this refuses.
pub fn guard(report: &[u8]) -> Result<(), String> {
    match refused(report) {
        None => Ok(()),
        Some(why) => Err(format!("refused, nothing sent: {why}")),
    }
}

/// Why the controller may not be sent `r` (none: it is one of the game's).
fn refused(r: &[u8]) -> Option<&'static str> {
    let c = match (r.first(), r.len()) {
        (Some(0x02), 48) => &r[1..48],
        // (The tag 10h: the part that follows is the common one, laid out as on the cable.)
        (Some(0x31), 78) if r[2] == 0x10 && r[50..74].iter().all(|b| *b == 0) => &r[3..50],
        // The grips' samples over Bluetooth: its two parts, their settings and the samples, and nothing after them.
        (Some(0x32), 142) => {
            let its_own = (r[2], r[3], r[11], r[12]) == (0x91, 7, 0x92, 0x40) && r[77..138].iter().all(|b| *b == 0);
            return (!its_own).then_some("not the grips' report the game makes");
        }
        _ => return Some("not one of the game's reports"),
    };
    if c[0] & 0x08 != 0 || c[21..32].iter().any(|b| *b != 0) {
        return Some("it touches L2");
    }
    if c[0] & 0x04 != 0 {
        if ![0x05, 0x21, 0x25, 0x26].contains(&c[10]) {
            return Some("a trigger effect the game never uses");
        }
    } else if c[10..21].iter().any(|b| *b != 0) {
        return Some("R2's bytes without R2's flag");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::*;
    use crate::controllers::feel::{BT_FRAMES, Pull, TRIGGER_OFF, Trigger, haptics_report};

    /// Every report the game makes passes, over both links; L2, other trigger effects and other reports never do.
    #[test]
    fn only_the_games_reports_pass() {
        let gun = Trigger { pull: Pull::Gun, start: 2, give: 5, force: 8, kick: 8, buzz: 40, length: 120 };
        let resist = Trigger { pull: Pull::Resist, ..gun };
        let effects = [None, Some(TRIGGER_OFF), gun.pull_effect(), resist.pull_effect(), gun.kick_effect()];
        for bluetooth in [false, true] {
            let link = Link::new(bluetooth, 0x0630);
            for r2 in effects {
                for motors in [(0, 0), (10, 255)] {
                    let x = Extras { light_bar: Some([1, 2, 3]), audio_haptics: true, speaker: !bluetooth, r2 };
                    let c = common(link, motors, &x);
                    assert_eq!(refused(&output_report(link, 3, &c)), None, "{r2:?}");
                    // The same with L2's flag, one byte of L2's effect, another effect in R2.
                    let mut bad = c;
                    bad[0] |= 0x08;
                    assert!(refused(&output_report(link, 3, &bad)).is_some());
                    for at in 21..32 {
                        let mut bad = c;
                        bad[at] = 1;
                        assert!(refused(&output_report(link, 3, &bad)).is_some(), "L2's byte {at}");
                    }
                    for kind in (0..=255u8).filter(|k| ![0x05, 0x21, 0x25, 0x26].contains(k)) {
                        let mut bad = c;
                        bad[0] |= 0x04;
                        bad[10] = kind;
                        assert!(refused(&output_report(link, 3, &bad)).is_some(), "effect {kind:02X}");
                    }
                }
            }
            assert_eq!(refused(&output_report(link, 0, &light_setup())), None);
        }
        let grips = haptics_report(9, &[[127, -128]; BT_FRAMES]);
        assert_eq!(refused(&grips), None);
        let mut bad = grips;
        bad[100] = 1;
        assert!(refused(&bad).is_some());
        for (id, n) in [(0x02u8, 47usize), (0x02, 63), (0x31, 77), (0x32, 141), (0x36, 398), (0x80, 64), (0xA0, 48), (0, 48)] {
            let mut r = vec![0u8; n];
            if let Some(first) = r.first_mut() {
                *first = id;
            }
            assert!(refused(&r).is_some(), "report {id:02X} of {n}");
        }
    }
}
