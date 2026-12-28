// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The meter: a reading of everything since the last one.

use std::time::Instant;

use windows_sys::Win32::System::Power::{CallNtPowerInformation, SYSTEM_BATTERY_STATE, SystemBatteryState};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use crate::card::CardMeter;
use crate::process::Process;
use crate::processor::ProcessorMeter;
use crate::{Game, Reading};

/// Reads the PC. Everything it holds is let go with it. Use it from one thread.
pub struct Meter {
    processor: ProcessorMeter,
    card: Option<CardMeter>,
    game: Option<Followed>,
    since: Instant,
}

struct Followed {
    process: Process,
    cycles: u64,
}

impl Meter {
    /// `follow`: the process whose own share is told too. `luid`: the card to read, by Windows' number for it (the one the
    /// game draws on); none: the card the followed process has used most, else the one with the most memory.
    pub fn new(follow: Option<u32>, luid: Option<i64>) -> Meter {
        let process = follow.and_then(Process::open);
        let card = CardMeter::new(luid, process.as_ref());
        let game = process.map(|process| Followed { cycles: process.cycles().unwrap_or(0), process });
        let mut meter = Meter { processor: ProcessorMeter::new(), card, game, since: Instant::now() };
        // (Making it takes a good part of a second, piece after piece: everything is counted from one moment, now.)
        meter.read();
        meter
    }

    /// The card's clock (and its `watts`) looked at between two readings: they are of the moment, so a reading made of
    /// several glances is steadier. Not needed. A look at the clock costs next to nothing, at the watts 2 ms or more.
    pub fn glance(&mut self, watts: bool) {
        if let Some(card) = &mut self.card {
            card.glance(watts);
        }
    }

    pub fn read(&mut self) -> Reading {
        let now = Instant::now();
        let mut reading = Reading { over: now - self.since, memory: memory(), machine_watts: battery_watts(), ..Reading::default() };
        self.since = now;
        let steady = self.processor.read(&mut reading);
        let mut card_share = None;
        if let Some(card) = &mut self.card {
            let (told, share) = card.read(self.game.as_ref().map(|g| &g.process));
            reading.card = Some(told);
            card_share = share;
        }
        if let Some(followed) = &mut self.game
            && followed.process.runs()
            && let Some(cycles) = followed.process.cycles()
        {
            let cores = cycles.saturating_sub(followed.cycles) as f64 / steady.max(1) as f64;
            followed.cycles = cycles;
            reading.game = Some(Game {
                processor: (cores / reading.cores.len().max(1) as f64) as f32,
                cores: cores as f32,
                memory: followed.process.memory(),
                card_memory: self.card.as_ref().map_or(0, |c| c.memory_of(&followed.process)),
                card: card_share,
            });
        }
        reading
    }
}

fn memory() -> (u64, u64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return (0, 0);
    }
    (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys)
}

/// What leaves the battery, in watts, while nothing else feeds the machine; none while it is not known.
fn battery_watts() -> Option<f32> {
    let mut b = SYSTEM_BATTERY_STATE::default();
    let size = size_of::<SYSTEM_BATTERY_STATE>() as u32;
    let answer = unsafe { CallNtPowerInformation(SystemBatteryState, std::ptr::null(), 0, (&raw mut b).cast(), size) };
    if answer == 0 { drawn(&b) } else { None }
}

/// The least a battery can seem to give when its own chip has not measured yet: it then says 0xFFFF mA, the 16 bits' "not
/// known", and Windows takes that for a current and gives it on times the battery's voltage (943.7 W at 14.4 V on the
/// owner's PC, for the second after the cable goes). In mW at 3 V, the least one cell has. No laptop draws so much.
const NOT_MEASURED: u32 = 0xFFFF * 3;

fn drawn(b: &SYSTEM_BATTERY_STATE) -> Option<f32> {
    let rate = b.Rate as i32;
    // (The lowest number is Windows' own word for "not known": above the limit too.)
    (b.BatteryPresent && !b.AcOnLine && b.Discharging && rate < 0 && rate.unsigned_abs() < NOT_MEASURED).then(|| rate.unsigned_abs() as f32 / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_battery_that_has_not_measured_yet_tells_no_watts() {
        let on_battery = |rate: i32| SYSTEM_BATTERY_STATE { BatteryPresent: true, Discharging: true, Rate: rate as u32, ..Default::default() };
        assert_eq!(drawn(&on_battery(-45_300)), Some(45.3));
        assert_eq!(drawn(&on_battery(-943_704)), None, "0xFFFF mA at 14.4 V, as read on the owner's PC");
        assert_eq!(drawn(&on_battery(-242_479)), None, "the same at one cell's 3.7 V");
        assert_eq!(drawn(&on_battery(i32::MIN)), None);
        assert_eq!(drawn(&SYSTEM_BATTERY_STATE { AcOnLine: true, ..on_battery(-45_300) }), None);
    }
}
