// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! Rumble on a DualSense through its own output report, the way Version 1 and Version 2 drive it.
//!
//! On macOS 26.6.2, the system's controller service refuses the haptic patterns Core Haptics sends a DualSense, so
//! Core Haptics cannot rumble it (docs/notes/rumble-crash.md). The controller's own output report sets its two motors
//! directly. Core Haptics stays for every other controller.
//!
//! The report: a 47-byte common part (flags, then the right and left motors 0-255), framed for the link. Over a cable
//! it is report 02h, 48 bytes. Over Bluetooth it is report 31h, 78 bytes: a sequence number 0-15 in the high half of
//! byte 1, the tag 10h, the common part, and a CRC-32 over the seed A2h and the first 74 bytes. Layouts follow the
//! Linux and SDL drivers, as Version 1 did.
//!
//! The motors: the large motor plays in the left handle, the small one in the right (Version 1's choice), at the
//! owner's tuning (`RumbleTuning`). The strengths come as n/255, so they turn back into the same bytes.
//!
//! Fixed numbers here, who decided them:
//! - The report's bytes and flags: the controller's own (Linux's and SDL's drivers).
//! - Firmware update 0224h and later uses the second vibration mode (the first is weaker there): the controller's
//!   (Linux's driver), read from its feature report 20h at bytes 44-45.
//! - The device opened shared, never seized, so the Game Controller framework still reads it (Version 1).

use super::Strengths;

/// The controller's maker and the DualSense's product numbers (the plain one and the Edge).
pub const MAKER: u16 = 0x054C;
pub const PRODUCTS: [u16; 2] = [0x0CE6, 0x0DF2];

/// The firmware update from which the second vibration mode is used.
const SECOND_VIBRATION_FROM: u16 = 0x0224;

/// How a DualSense is connected, and what its firmware takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub bluetooth: bool,
    /// The second vibration mode (firmware update 0224h and later).
    pub second_vibration: bool,
}

impl Link {
    /// The link of a controller with firmware `update` (its feature report 20h, bytes 44-45; 0 when unread).
    pub fn new(bluetooth: bool, update: u16) -> Link {
        Link { bluetooth, second_vibration: update >= SECOND_VIBRATION_FROM }
    }
}

/// The two motors' bytes (right, left) for `s`: the small motor in the right handle, the large in the left.
pub fn motor_bytes(s: Strengths) -> (u8, u8) {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    (byte(s.small), byte(s.large))
}

/// What the controller feel sets beside the motors (`feel`); the default leaves the controller as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    /// The light bar's colour (sent once; a report without one leaves it).
    pub light_bar: Option<[u8; 3]>,
    /// The grips play the sound's channels 3-4 (or Bluetooth's report 32h): with the motors still the rumble bits are
    /// left off (SDL: they disable the audio haptics). On the whole time the feel plays, as SH Studio keeps it.
    pub audio_haptics: bool,
    /// The controller's speaker on: its volume and the path of channel 2 to it.
    pub speaker: bool,
    /// R2's effect (11 bytes; sent once, the controller keeps it; a report without one leaves it).
    pub r2: Option<[u8; 11]>,
}

/// The common part: the vibration flags and the motors (right, left), and the feel's extras; with none, nothing else
/// on the controller changed.
pub fn common(link: Link, (right, left): (u8, u8), x: &Extras) -> [u8; 47] {
    let mut c = [0u8; 47];
    // Rumble on (the first vibration mode's flag only before firmware 0224h), the motors' power level valid.
    c[0] = if link.second_vibration { 0x02 } else { 0x01 | 0x02 };
    c[1] = 0x40;
    c[2] = right;
    c[3] = left;
    if link.second_vibration {
        c[38] = 0x04;
    }
    if let Some(e) = x.r2 {
        // R2's effect at 10 (its flag 04h).
        c[0] |= 0x04;
        c[10..21].copy_from_slice(&e);
    }
    if x.audio_haptics && (right, left) == (0, 0) {
        // No rumble emulation: the audio haptics play.
        c[0] &= !(0x01 | 0x02);
        c[38] &= !0x04;
    }
    if x.speaker {
        // The speaker's volume and the audio path: the loudest volume, path 3 (channel 2 to the speaker).
        c[0] |= 0x20 | 0x80;
        c[5] = 0x64;
        c[7] = 0x30;
    }
    if let Some([r, g, b]) = x.light_bar {
        c[1] |= 0x04;
        (c[44], c[45], c[46]) = (r, g, b);
    }
    c
}

/// The light bar's setup: the controller's own light faded out (as Linux does once a connection, before a colour).
fn light_setup() -> [u8; 47] {
    let mut c = [0u8; 47];
    c[38] = 0x02;
    c[41] = 0x02;
    c
}

/// The output report around `common`, numbered `seq` (0-15, Bluetooth only).
pub fn output_report(link: Link, seq: u8, common: &[u8; 47]) -> Vec<u8> {
    if link.bluetooth {
        let mut r = vec![0u8; 78];
        r[0] = 0x31;
        r[1] = (seq & 0x0F) << 4;
        r[2] = 0x10;
        r[3..50].copy_from_slice(common);
        let crc = crc32(&[&[0xA2], &r[..74]]);
        r[74..78].copy_from_slice(&crc.to_le_bytes());
        r
    } else {
        let mut r = vec![0u8; 48];
        r[0] = 0x02;
        r[1..48].copy_from_slice(common);
        r
    }
}

/// CRC-32 (IEEE, reflected), as the controller checks its Bluetooth reports.
pub fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = !0u32;
    for b in parts.iter().flat_map(|p| p.iter()) {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// A connected DualSense, opened shared, and the motors last sent.
#[cfg(any(target_os = "macos", windows))]
pub struct Reports {
    device: hidapi::HidDevice,
    link: Link,
    seq: u8,
    sent: Option<((u8, u8), Extras)>,
    /// The light bar's setup sent.
    lit: bool,
}

#[cfg(any(target_os = "macos", windows))]
impl Reports {
    /// The first DualSense connected, opened shared (none: none connected, or it would not open).
    #[cfg(target_os = "macos")]
    pub fn open() -> Result<Reports, String> {
        let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
        // Shared, never seized: the Game Controller framework keeps reading the controller.
        api.set_open_exclusive(false);
        let info = api
            .device_list()
            .find(|d| d.vendor_id() == MAKER && PRODUCTS.contains(&d.product_id()))
            .ok_or("no DualSense to open")?;
        let bluetooth = matches!(info.bus_type(), hidapi::BusType::Bluetooth);
        let device = info.open_device(&api).map_err(|e| e.to_string())?;
        let mut firmware = [0u8; 64];
        firmware[0] = 0x20;
        let update = match device.get_feature_report(&mut firmware) {
            Ok(n) if n >= 46 => u16::from_le_bytes([firmware[44], firmware[45]]),
            _ => 0,
        };
        let link = Link::new(bluetooth, update);
        eprintln!("[rumble] DualSense over {}, firmware update {update:04X}", if bluetooth { "Bluetooth" } else { "cable" });
        Ok(Reports { device, link, seq: 0, sent: None, lit: false })
    }

    /// The DualSense at `place` (Windows; the reader found it), opened shared, as Windows opens it.
    #[cfg(windows)]
    pub fn open_at(place: &windows_side::Place) -> Result<Reports, String> {
        let device = place.open()?;
        let update = windows_side::firmware(&device);
        eprintln!("[rumble] DualSense over {}, firmware update {update:04X}", place.link());
        Ok(Reports { device, link: Link::new(place.bluetooth, update), seq: 0, sent: None, lit: false })
    }

    /// Plays `s` (sent only when the motors' bytes change). An error: the controller is gone.
    pub fn play(&mut self, s: Strengths) -> Result<(), String> {
        self.send(motor_bytes(s), Extras::default())
    }

    /// The motors' bytes (right, left) and the feel's extras (sent only when they change). An error: the controller
    /// is gone.
    pub fn send(&mut self, motors: (u8, u8), x: Extras) -> Result<(), String> {
        if self.sent == Some((motors, x)) {
            return Ok(());
        }
        if x.light_bar.is_some() && !self.lit {
            self.write(&light_setup())?;
            self.lit = true;
        }
        self.write(&common(self.link, motors, &x))?;
        self.sent = Some((motors, x));
        Ok(())
    }

    fn write(&mut self, c: &[u8; 47]) -> Result<(), String> {
        let report = output_report(self.link, self.seq, c);
        #[cfg(windows)]
        windows_side::guard(&report)?;
        self.seq = (self.seq + 1) & 0x0F;
        self.device.write(&report).map(|_| ()).map_err(|e| e.to_string())
    }

    /// A haptics report (Bluetooth's 32h) as it is.
    pub fn haptics(&mut self, report: &[u8]) -> Result<(), String> {
        #[cfg(windows)]
        windows_side::guard(report)?;
        self.device.write(report).map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn bluetooth(&self) -> bool {
        self.link.bluetooth
    }

    /// The motors still, and what the feel set given back (`back`; what the controller says changes nothing).
    pub fn stop(&mut self, back: Extras) {
        self.sent = None;
        let _ = self.send((0, 0), back);
    }
}

/// Windows' side: where a DualSense is, and the guard before every report.
#[cfg(windows)]
#[path = "win/report.rs"]
pub mod windows_side;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controllers::{Motors, RumbleTuning};

    /// The cable's report: 02h, the flags, the right and left motors, the second mode's flag; 48 bytes.
    #[test]
    fn the_cable_report() {
        let first = Link::new(false, 0x0223);
        let r = output_report(first, 9, &common(first, (10, 40), &Extras::default()));
        let mut want = vec![0u8; 48];
        (want[0], want[1], want[2], want[3], want[4]) = (0x02, 0x03, 0x40, 10, 40);
        assert_eq!(r, want, "the first vibration mode; the cable has no sequence");
        let second = Link::new(false, 0x0224);
        let r = output_report(second, 0, &common(second, (0, 255), &Extras::default()));
        (want[1], want[3], want[4], want[39]) = (0x02, 0, 255, 0x04);
        assert_eq!(r, want, "the second vibration mode");
    }

    /// Bluetooth's report: 31h, the sequence in the high half, the tag, the common part, the CRC at the end.
    #[test]
    fn the_bluetooth_report() {
        let link = Link::new(true, 0x0224);
        let c = common(link, (10, 40), &Extras::default());
        let r = output_report(link, 3, &c);
        assert_eq!(r.len(), 78);
        assert_eq!(&r[..7], &[0x31, 0x30, 0x10, 0x02, 0x40, 10, 40]);
        assert_eq!(&r[3..50], &c);
        assert!(r[50..74].iter().all(|b| *b == 0));
        assert_eq!(crc32(&[&[0xA2], &r[..74]]).to_le_bytes(), r[74..78]);
        assert_eq!(output_report(link, 19, &c)[1], 0x30, "the sequence counts 0-15");
        // The CRC is the standard one: "123456789" gives CBF43926h.
        assert_eq!(crc32(&[b"1234", b"56789"]), 0xCBF4_3926);
        // The first vibration mode over Bluetooth: both rumble flags, no second mode's flag.
        let still = output_report(Link::new(true, 0), 0, &common(Link::new(true, 0), (0, 0), &Extras::default()));
        assert_eq!(&still[..7], &[0x31, 0x00, 0x10, 0x03, 0x40, 0, 0]);
        assert_eq!(still[41], 0);
    }

    /// The feel's extras in the report: R2's effect at 10 with its flag, the rumble bits off only at still motors while
    /// the grips play, the speaker's volume and path, the light bar's colour; none: the motors' report as before.
    #[test]
    fn the_feels_report() {
        let link = Link::new(false, 0x0224);
        let plain = common(link, (10, 40), &Extras::default());
        let e = [0x25, 0x24, 0, 1, 0, 0, 0, 0, 0, 0, 0];
        let x = Extras { light_bar: Some([255, 170, 0]), audio_haptics: true, speaker: true, r2: Some(e) };
        let c = common(link, (0, 0), &x);
        assert_eq!((c[0], c[1], c[5], c[7], c[38]), (0x04 | 0x20 | 0x80, 0x40 | 0x04, 0x64, 0x30, 0));
        assert_eq!((&c[10..21], &c[44..47]), (&e[..], &[255, 170, 0][..]));
        // Motors running: the rumble bits stay on with the grips.
        let c = common(link, (0, 90), &Extras { audio_haptics: true, ..Extras::default() });
        assert_eq!((c[0], c[38]), (0x02, 0x04));
        assert_eq!(c[..4], plain[..2].iter().chain(&[0, 90]).copied().collect::<Vec<_>>()[..]);
        // The first vibration mode: both rumble bits off for the grips.
        let first = common(Link::new(true, 0), (0, 0), &Extras { audio_haptics: true, ..Extras::default() });
        assert_eq!(first[0], 0);
    }

    /// The owner's tuning in the motor bytes, by Version 1's rule: the large motor times 4.5 (his newer copy; held at 255)
    /// in the left, under the small motor at least 40; the small motor at 10 in the right.
    #[test]
    fn the_owners_rumble_in_bytes() {
        let t = RumbleTuning::OWNER;
        let bytes = |small, large| motor_bytes(t.strengths(Motors { small, large }));
        assert_eq!(bytes(false, 0), (0, 0));
        assert_eq!(bytes(false, 30), (0, 135));
        assert_eq!(bytes(false, 100), (0, 255));
        assert_eq!(bytes(true, 0), (10, 40));
        assert_eq!(bytes(true, 20), (10, 90));
        for large in 0..=255u8 {
            for small in [false, true] {
                let v1_left = ((f32::from(large) * 4.5).round().min(255.0) as u8).max(if small { 40 } else { 0 });
                assert_eq!(bytes(small, large), (if small { 10 } else { 0 }, v1_left));
            }
        }
    }
}
