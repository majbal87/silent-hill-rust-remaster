// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The processor: each core's busy time and clock, and its watts where Windows meters them.

use std::time::Instant;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PDH_RAW_COUNTER_ITEM_W, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhGetRawCounterArrayW, PdhOpenQueryW,
};
use windows_sys::Win32::System::Power::{CallNtPowerInformation, PROCESSOR_POWER_INFORMATION, ProcessorInformation};
use windows_sys::Win32::System::SystemInformation::{GetSystemCpuSetInformation, SYSTEM_CPU_SET_INFORMATION};
use windows_sys::Win32::System::WindowsProgramming::QueryIdleProcessorCycleTimeEx;

use crate::{Core, Reading, Tier};

/// Windows' word (pdh.h) for "do not cut the share at 100": the clock goes past the named one.
const PDH_FMT_NOCAP100: u32 = 0x8000;
/// Looks at the energy meter before it is taken as not there (its first answers can be empty).
const METER_TRIES: u32 = 5;
/// A picowatt-hour in joules.
const PICOWATT_HOUR: f64 = 3.6e-9;

pub struct ProcessorMeter {
    places: Vec<Place>,
    /// The tiers as they are told, with nothing measured.
    tiers: Vec<Tier>,
    steady: u64,
    idle: Vec<u64>,
    speeds: Option<Counter>,
    energy: Option<Counter>,
    energy_tries: u32,
    /// The packages' energy at the last look, in picowatt-hours, and when.
    energy_before: Option<(f64, Instant)>,
}

/// A logical processor: its group and number in it, its tier, its named clock.
struct Place {
    group: u16,
    number: u8,
    tier: usize,
    base: u32,
}

impl ProcessorMeter {
    pub fn new() -> ProcessorMeter {
        let (places, tiers) = places();
        let speeds = Counter::new(r"\Processor Information(*)\% Processor Performance");
        let energy = Counter::new(r"\Energy Meter(*)\Energy");
        let mut meter = ProcessorMeter { steady: 0, idle: Vec::new(), places, tiers, speeds, energy, energy_tries: 0, energy_before: None };
        (meter.steady, meter.idle) = meter.idle_now();
        meter.watts();
        meter
    }

    /// The steady counter now, and each place's idle cycles so far.
    fn idle_now(&self) -> (u64, Vec<u64>) {
        let mut idle = vec![0; self.places.len()];
        let mut group = Vec::new();
        for (i, place) in self.places.iter().enumerate() {
            if i == 0 || self.places[i - 1].group != place.group {
                group = idle_of(place.group);
            }
            idle[i] = group.get(usize::from(place.number)).copied().unwrap_or(0);
        }
        (steady(), idle)
    }

    /// The processor's part of a reading; the steady counter's beats since the last one.
    pub fn read(&mut self, reading: &mut Reading) -> u64 {
        let (steady, idle) = self.idle_now();
        let beats = steady.saturating_sub(self.steady).max(1);
        let speeds = self.speeds.as_ref().map(|c| if c.look() { c.values() } else { Vec::new() }).unwrap_or_default();
        reading.cores = self
            .places
            .iter()
            .enumerate()
            .map(|(i, place)| {
                let resting = idle[i].saturating_sub(self.idle[i]) as f64 / beats as f64;
                let name = format!("{},{}", place.group, place.number);
                let mhz = speeds.iter().find(|(n, _)| *n == name).map(|(_, share)| (share / 100.0 * f64::from(place.base)).round() as u32).filter(|&m| m > 0);
                Core { tier: place.tier, busy: (1.0 - resting).clamp(0.0, 1.0) as f32, mhz }
            })
            .collect();
        (self.steady, self.idle) = (steady, idle);
        reading.tiers = self.tiers.iter().enumerate().map(|(i, tier)| together(tier, reading.cores.iter().filter(|c| c.tier == i))).collect();
        // The whole: against the fastest kind's named clock.
        let mut whole = self.tiers.last().cloned().unwrap_or_default();
        whole.label.clear();
        whole.count = self.places.len();
        reading.processor = together(&whole, reading.cores.iter());
        reading.processor_watts = self.watts();
        beats
    }

    /// The packages' watts since the last look; none on a PC without the meter.
    fn watts(&mut self) -> Option<f32> {
        let counter = self.energy.as_ref()?;
        let energy: Vec<f64> = if counter.look() {
            // (A package's own channel only: its cores, graphics and memory are parts of it.)
            counter.raw().into_iter().filter(|(name, _)| name.starts_with("RAPL_Package") && name.ends_with("_PKG")).map(|(_, e)| e as f64).collect()
        } else {
            Vec::new()
        };
        let now = Instant::now();
        if energy.is_empty() {
            self.energy_tries += 1;
            if self.energy_tries >= METER_TRIES {
                self.energy = None;
            }
            return None;
        }
        self.energy_tries = 0;
        let energy: f64 = energy.iter().sum();
        let before = self.energy_before.replace((energy, now));
        let (was, at) = before?;
        let seconds = (now - at).as_secs_f64();
        (energy > was && seconds > 0.0).then(|| ((energy - was) * PICOWATT_HOUR / seconds) as f32)
    }
}

/// A tier's cores as one: the mean busy time, the mean clock over the time worked, the share of its named speed.
fn together<'a>(tier: &Tier, cores: impl Iterator<Item = &'a Core>) -> Tier {
    let (mut count, mut busy, mut clocked, mut work) = (0, 0.0f64, 0.0f64, 0.0f64);
    for core in cores {
        count += 1;
        busy += f64::from(core.busy);
        if let Some(mhz) = core.mhz {
            clocked += f64::from(core.busy);
            work += f64::from(core.busy) * f64::from(mhz);
        }
    }
    let mhz = (clocked > 0.0).then(|| work / clocked);
    let busy = busy / f64::from(count.max(1));
    let named = f64::from(tier.base_mhz).max(1.0);
    Tier { busy: busy as f32, mhz: mhz.map(|m| m.round() as u32), full: mhz.map(|m| (busy * m / named) as f32), ..tier.clone() }
}

fn idle_of(group: u16) -> Vec<u64> {
    let mut bytes = 0;
    unsafe { QueryIdleProcessorCycleTimeEx(group, &mut bytes, std::ptr::null_mut()) };
    let mut idle = vec![0u64; bytes as usize / 8];
    let answered = unsafe { QueryIdleProcessorCycleTimeEx(group, &mut bytes, idle.as_mut_ptr()) } != 0;
    if answered { idle } else { Vec::new() }
}

/// The processor's steady counter: it beats at one pace whatever the clock, and Windows counts cycles in it.
fn steady() -> u64 {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        std::arch::x86_64::_rdtsc()
    }
    #[cfg(not(target_arch = "x86_64"))]
    compile_error!("the steady counter is read on x86-64 only")
}

/// The logical processors and the kinds of core they are of, slowest kind first.
fn places() -> (Vec<Place>, Vec<Tier>) {
    let mut bytes = 0;
    let this = usize::MAX as HANDLE;
    unsafe { GetSystemCpuSetInformation(std::ptr::null_mut(), 0, &mut bytes, this, 0) };
    // (In eights of bytes, so each record lies on its boundary.)
    let mut buffer = vec![0u64; (bytes as usize).div_ceil(8)];
    let answered = unsafe { GetSystemCpuSetInformation(buffer.as_mut_ptr().cast(), bytes, &mut bytes, this, 0) } != 0;
    let mut found = Vec::new();
    let mut at = 0;
    while answered && at + size_of::<SYSTEM_CPU_SET_INFORMATION>() <= bytes as usize {
        let set = unsafe { &*buffer.as_ptr().cast::<u8>().add(at).cast::<SYSTEM_CPU_SET_INFORMATION>() };
        let core = unsafe { set.Anonymous.CpuSet };
        found.push((core.Group, core.LogicalProcessorIndex, core.EfficiencyClass));
        if set.Size == 0 {
            break;
        }
        at += set.Size as usize;
    }
    if found.is_empty() {
        let count = std::thread::available_parallelism().map_or(1, |n| n.get());
        found = (0..count.min(64)).map(|i| (0, i as u8, 0)).collect();
    }
    found.sort_unstable();
    let mut classes: Vec<u8> = found.iter().map(|f| f.2).collect();
    classes.sort_unstable();
    classes.dedup();
    let named = named_clocks();
    let base = |i: usize| named.get(i).or(named.first()).copied().unwrap_or(0);
    let labels: &[&str] = match classes.len() {
        1 => &[""],
        2 => &["E", "P"],
        _ => &["LP", "E", "P"],
    };
    let tiers = classes
        .iter()
        .enumerate()
        .map(|(t, &class)| {
            let first = found.iter().position(|f| f.2 == class).unwrap_or(0);
            Tier {
                label: labels.get(t).copied().unwrap_or("P").into(),
                count: found.iter().filter(|f| f.2 == class).count(),
                base_mhz: base(first),
                ..Tier::default()
            }
        })
        .collect();
    let places = found
        .iter()
        .enumerate()
        .map(|(i, &(group, number, class))| Place { group, number, tier: classes.iter().position(|&c| c == class).unwrap_or(0), base: base(i) })
        .collect();
    (places, tiers)
}

/// The clock each logical processor is named for, in MHz (of the caller's group of at most 64).
fn named_clocks() -> Vec<u32> {
    let mut all = vec![PROCESSOR_POWER_INFORMATION::default(); 64];
    let size = (all.len() * size_of::<PROCESSOR_POWER_INFORMATION>()) as u32;
    if unsafe { CallNtPowerInformation(ProcessorInformation, std::ptr::null(), 0, all.as_mut_ptr().cast(), size) } != 0 {
        return Vec::new();
    }
    all.into_iter().map(|p| p.MaxMhz).take_while(|&m| m > 0).collect()
}

/// One of Windows' performance counters, for all its instances.
struct Counter {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl Counter {
    /// By its English path, whatever Windows' language. None: this Windows does not have it.
    fn new(path: &str) -> Option<Counter> {
        let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let (mut query, mut counter) = (std::ptr::null_mut(), std::ptr::null_mut());
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0 {
                PdhCloseQuery(query);
                return None;
            }
            // (A share needs two looks: this is the first.)
            PdhCollectQueryData(query);
        }
        Some(Counter { query, counter })
    }

    fn look(&self) -> bool {
        unsafe { PdhCollectQueryData(self.query) == 0 }
    }

    /// Each instance's name and value at this look.
    fn values(&self) -> Vec<(String, f64)> {
        let (mut bytes, mut count) = (0, 0);
        let format = PDH_FMT_DOUBLE | PDH_FMT_NOCAP100;
        unsafe {
            if PdhGetFormattedCounterArrayW(self.counter, format, &mut bytes, &mut count, std::ptr::null_mut()) != PDH_MORE_DATA {
                return Vec::new();
            }
            let mut buffer = vec![0u64; (bytes as usize).div_ceil(8)];
            let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(self.counter, format, &mut bytes, &mut count, items) != 0 {
                return Vec::new();
            }
            // (Status 0 and 1: a good value, and a good new one.)
            std::slice::from_raw_parts(items, count as usize)
                .iter()
                .filter(|i| i.FmtValue.CStatus <= 1)
                .map(|i| (wide(i.szName), i.FmtValue.Anonymous.doubleValue))
                .collect()
        }
    }

    /// Each instance's name and own number, as the counter holds it.
    fn raw(&self) -> Vec<(String, i64)> {
        let (mut bytes, mut count) = (0, 0);
        unsafe {
            if PdhGetRawCounterArrayW(self.counter, &mut bytes, &mut count, std::ptr::null_mut()) != PDH_MORE_DATA {
                return Vec::new();
            }
            let mut buffer = vec![0u64; (bytes as usize).div_ceil(8)];
            let items = buffer.as_mut_ptr().cast::<PDH_RAW_COUNTER_ITEM_W>();
            if PdhGetRawCounterArrayW(self.counter, &mut bytes, &mut count, items) != 0 {
                return Vec::new();
            }
            std::slice::from_raw_parts(items, count as usize).iter().filter(|i| i.RawValue.CStatus <= 1).map(|i| (wide(i.szName), i.RawValue.FirstValue)).collect()
        }
    }
}

impl Drop for Counter {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

fn wide(text: *const u16) -> String {
    let mut length = 0;
    unsafe {
        while *text.add(length) != 0 {
            length += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tier_is_its_cores_weighed_by_the_time_they_worked() {
        let cores = [Core { tier: 0, busy: 0.5, mhz: Some(4000) }, Core { tier: 0, busy: 0.0, mhz: Some(800) }];
        let t = together(&Tier { base_mhz: 2000, ..Tier::default() }, cores.iter());
        // Half the time on one of two: a quarter; only the working core's clock counts; twice the named clock.
        assert_eq!((t.busy, t.mhz, t.full), (0.25, Some(4000), Some(0.5)));
        let none = together(&Tier::default(), [Core { tier: 0, busy: 0.5, mhz: None }].iter());
        assert_eq!((none.mhz, none.full), (None, None));
    }

    /// This PC read for real: a thread kept at work for the whole time is seen as one core of this process.
    #[test]
    fn a_working_thread_reads_as_one_core() {
        let mut meter = crate::Meter::new(Some(std::process::id()), None);
        let until = Instant::now() + std::time::Duration::from_millis(300);
        let mut worked = 0u64;
        while Instant::now() < until {
            worked += 1;
        }
        let r = meter.read();
        assert!(worked > 0 && !r.cores.is_empty());
        assert!(r.cores.iter().all(|c| (0.0..=1.0).contains(&c.busy)));
        // (Another test's thread may work beside it, and a loaded PC gives it less.)
        let cores = r.game.expect("this process runs").cores;
        assert!(cores > 0.2 && cores < 2.5, "{cores}");
        assert!(r.memory.0 > 0 && r.memory.0 < r.memory.1);
    }
}
