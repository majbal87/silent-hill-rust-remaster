// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The graphics card, from Windows' graphics kernel: any maker's card, whatever draws with it (Direct3D or Vulkan). It is
//! what Task Manager shows; reading it asks the driver for nothing but its clocks and temperature.
//!
//! Microsoft marks the statistics call "reserved for system use": if a later Windows changes it, the card's box is left
//! out (no node answers), nothing else fails.

use std::time::Instant;

use windows_sys::Wdk::Graphics::Direct3D::*;
use windows_sys::Win32::Foundation::{HANDLE, LUID};

use crate::nvidia::Nvidia;
use crate::process::Process;
use crate::Card;

/// Windows' times are in units of 100 nanoseconds.
const A_SECOND: f64 = 1e7;

pub struct CardMeter {
    adapter: Adapter,
    name: String,
    own: u64,
    nvidia: Option<Nvidia>,
    /// Each engine's time so far, at the last reading and at the last glance.
    times: Vec<i64>,
    glanced: Vec<i64>,
    game_times: Vec<i64>,
    read_at: Instant,
    glanced_at: Instant,
    /// Since the last reading: the time worked, the glances' clocks x their busy time, the watts seen and how often.
    work: Work,
}

#[derive(Default)]
struct Work {
    busy: f64,
    clocked: f64,
    seconds: f64,
    watts: f64,
    looks: f64,
    clock: Option<f64>,
}

struct Adapter {
    handle: u32,
    luid: LUID,
    nodes: u32,
    segments: Vec<Segment>,
}

struct Segment {
    id: u32,
    /// The PC's memory lent to the card, not its own.
    shared: bool,
}

impl CardMeter {
    pub fn new(luid: Option<i64>, game: Option<&Process>) -> Option<CardMeter> {
        let adapters = adapters();
        let best = adapters
            .into_iter()
            .filter(|a| luid.is_none_or(|l| number(a.luid) == l))
            .map(|a| {
                let used: i64 = game.map_or(0, |g| a.times(g.handle).iter().sum());
                ((used, a.own_memory()), a)
            })
            .max_by_key(|(rank, _)| *rank)?;
        let ((_, own), adapter) = best;
        let nvidia = adapter.address().and_then(Nvidia::open);
        let times = adapter.times(std::ptr::null_mut());
        let game_times = game.map(|g| adapter.times(g.handle)).unwrap_or_default();
        let now = Instant::now();
        Some(CardMeter { name: adapter.name(), own, nvidia, glanced: times.clone(), times, game_times, read_at: now, glanced_at: now, work: Work::default(), adapter })
    }

    /// The busy time and clock since the last glance; `watts`: the watts now too (NVIDIA's library takes 2 ms or more to
    /// say them, everything else here together a twentieth of one).
    pub fn glance(&mut self, watts: bool) {
        let times = self.adapter.times(std::ptr::null_mut());
        let now = Instant::now();
        let seconds = (now - self.glanced_at).as_secs_f64();
        let (node, busy) = busiest(&self.glanced, &times, seconds);
        (self.glanced, self.glanced_at) = (times, now);
        self.work.seconds += seconds;
        self.work.busy += busy * seconds;
        if let Some((clock, _)) = self.adapter.clock(node) {
            self.work.clocked += busy * seconds * clock;
            self.work.clock = Some(clock);
        }
        if watts && let Some(watts) = self.nvidia.as_ref().and_then(Nvidia::watts) {
            self.work.watts += f64::from(watts);
            self.work.looks += 1.0;
        }
    }

    /// The card since the last reading, and the share of the time it worked for `game`.
    pub fn read(&mut self, game: Option<&Process>) -> (Card, Option<f32>) {
        self.glance(true);
        let seconds = (self.glanced_at - self.read_at).as_secs_f64();
        let (node, busy) = busiest(&self.times, &self.glanced, seconds);
        self.times.clone_from(&self.glanced);
        self.read_at = self.glanced_at;
        let share = game.and_then(|g| {
            let times = self.adapter.times(g.handle);
            let share = (!times.is_empty()).then(|| busiest(&self.game_times, &times, seconds).1 as f32);
            self.game_times = times;
            share
        });
        let work = std::mem::take(&mut self.work);
        let top = self.adapter.clock(node).and_then(|c| c.1).map(|t| t.round() as u32);
        // (The mean clock over the time worked; a card at rest the whole time: its clock now.)
        let mhz = work.clock.map(|last| if work.busy > 1e-6 && work.clocked > 0.0 { work.clocked / work.busy } else { last });
        let state = self.adapter.state();
        let used = |shared: bool| self.adapter.segments.iter().filter(|s| s.shared == shared).map(|s| self.adapter.in_segment(s.id)).sum();
        let watts = (work.looks > 0.0).then(|| (work.watts / work.looks) as f32);
        let told = |v: u32| (v > 0).then_some(v);
        let card = Card {
            name: self.name.clone(),
            busy: busy as f32,
            mhz: mhz.map(|m| m.round() as u32),
            top_mhz: top,
            full: top.filter(|_| work.clock.is_some()).map(|top| (work.clocked / work.seconds.max(1e-6) / f64::from(top)) as f32),
            memory_mhz: state.and_then(|s| told((s.MemoryFrequency / 1_000_000) as u32)),
            memory_top_mhz: state.and_then(|s| told((s.MaxMemoryFrequency / 1_000_000) as u32)),
            watts,
            watts_share: match (watts, self.nvidia.as_ref().and_then(|n| n.limit)) {
                (Some(watts), Some(limit)) => Some(watts / limit),
                _ => state.and_then(|s| told(s.Power)).map(|tenths| tenths as f32 / 1000.0),
            },
            degrees: state.and_then(|s| told(s.Temperature)).map(|tenths| tenths as f32 / 10.0),
            fan_rpm: state.and_then(|s| told(s.FanRPM)),
            memory: (used(false), self.own),
            shared: used(true),
        };
        (card, share)
    }

    /// The card's own memory `game` holds, in bytes.
    pub fn memory_of(&self, game: &Process) -> u64 {
        let held = |id: u32| {
            let ask = D3DKMT_QUERYSTATISTICS_0 { QueryProcessSegment: D3DKMT_QUERYSTATISTICS_QUERY_SEGMENT { SegmentId: id } };
            self.adapter.ask(D3DKMT_QUERYSTATISTICS_PROCESS_SEGMENT, game.handle, ask).map_or(0, |r| unsafe { r.ProcessSegmentInformation.BytesCommitted })
        };
        self.adapter.segments.iter().filter(|s| !s.shared).map(|s| held(s.id)).sum()
    }
}

/// The engine that worked most between two looks, and its share of the time.
fn busiest(before: &[i64], after: &[i64], seconds: f64) -> (u32, f64) {
    let worked = before.iter().zip(after).map(|(b, a)| a - b).enumerate().max_by_key(|&(i, t)| (t, std::cmp::Reverse(i)));
    worked.map_or((0, 0.0), |(i, t)| (i as u32, (t as f64 / A_SECOND / seconds.max(1e-6)).clamp(0.0, 1.0)))
}

fn number(luid: LUID) -> i64 {
    i64::from(luid.HighPart) << 32 | i64::from(luid.LowPart)
}

/// The real cards that draw (Windows' own software one is left out).
fn adapters() -> Vec<Adapter> {
    let mut list = D3DKMT_ENUMADAPTERS2::default();
    if unsafe { D3DKMTEnumAdapters2(&mut list) } != 0 {
        return Vec::new();
    }
    let mut found = vec![D3DKMT_ADAPTERINFO::default(); list.NumAdapters as usize];
    list.pAdapters = found.as_mut_ptr();
    if unsafe { D3DKMTEnumAdapters2(&mut list) } != 0 {
        return Vec::new();
    }
    found.truncate(list.NumAdapters as usize);
    // (Each is an open handle from here on: one left out below is closed as it is dropped.)
    let mut all: Vec<Adapter> = found.iter().map(|a| Adapter { handle: a.hAdapter, luid: a.AdapterLuid, nodes: 0, segments: Vec::new() }).collect();
    all.retain_mut(|a| {
        const DRAWS: u32 = 1;
        const SOFTWARE: u32 = 4;
        let mut kind = 0u32;
        if !a.query(KMTQAITYPE_ADAPTERTYPE, &mut kind) || kind & DRAWS == 0 || kind & SOFTWARE != 0 {
            return false;
        }
        let nothing = std::ptr::null_mut();
        let Some(told) = a.ask(D3DKMT_QUERYSTATISTICS_ADAPTER, nothing, D3DKMT_QUERYSTATISTICS_0::default()) else { return false };
        let told = unsafe { told.AdapterInformation };
        a.nodes = told.NodeCount;
        a.segments = (0..told.NbSegments).filter_map(|id| a.segment(id).map(|s| Segment { id, shared: s.Aperture != 0 })).collect();
        a.nodes > 0
    });
    all
}

impl Adapter {
    fn ask(&self, kind: D3DKMT_QUERYSTATISTICS_TYPE, process: HANDLE, what: D3DKMT_QUERYSTATISTICS_0) -> Option<D3DKMT_QUERYSTATISTICS_RESULT> {
        let mut q = D3DKMT_QUERYSTATISTICS { Type: kind, AdapterLuid: self.luid, hProcess: process, Anonymous: what, ..Default::default() };
        // (Windows writes its answer into what it is given.)
        (unsafe { D3DKMTQueryStatistics(&raw mut q) } == 0).then_some(q.QueryResult)
    }

    fn query<T>(&self, kind: KMTQUERYADAPTERINFOTYPE, into: &mut T) -> bool {
        let mut q = D3DKMT_QUERYADAPTERINFO { hAdapter: self.handle, Type: kind, pPrivateDriverData: (&raw mut *into).cast(), PrivateDriverDataSize: size_of::<T>() as u32 };
        unsafe { D3DKMTQueryAdapterInfo(&mut q) == 0 }
    }

    /// Each engine's running time so far: for everything (no process), or for one process alone.
    fn times(&self, process: HANDLE) -> Vec<i64> {
        (0..self.nodes)
            .map_while(|id| {
                let node = D3DKMT_QUERYSTATISTICS_QUERY_NODE { NodeId: id };
                if process.is_null() {
                    let r = self.ask(D3DKMT_QUERYSTATISTICS_NODE, process, D3DKMT_QUERYSTATISTICS_0 { QueryNode: node })?;
                    Some(unsafe { r.NodeInformation.GlobalInformation.RunningTime })
                } else {
                    let r = self.ask(D3DKMT_QUERYSTATISTICS_PROCESS_NODE, process, D3DKMT_QUERYSTATISTICS_0 { QueryProcessNode: node })?;
                    Some(unsafe { r.ProcessNodeInformation.RunningTime })
                }
            })
            .collect()
    }

    fn segment(&self, id: u32) -> Option<D3DKMT_QUERYSTATISTICS_SEGMENT_INFORMATION> {
        let ask = D3DKMT_QUERYSTATISTICS_0 { QuerySegment: D3DKMT_QUERYSTATISTICS_QUERY_SEGMENT { SegmentId: id } };
        self.ask(D3DKMT_QUERYSTATISTICS_SEGMENT, std::ptr::null_mut(), ask).map(|r| unsafe { r.SegmentInformation })
    }

    fn in_segment(&self, id: u32) -> u64 {
        self.segment(id).map_or(0, |s| s.BytesResident)
    }

    fn own_memory(&self) -> u64 {
        let mut size = D3DKMT_SEGMENTSIZEINFO::default();
        if self.query(KMTQAITYPE_GETSEGMENTSIZE, &mut size) { size.DedicatedVideoMemorySize } else { 0 }
    }

    /// An engine's clock now and its highest without overclocking, in MHz (a driver may tell its first engine's alone:
    /// then that). None: the driver does not say.
    fn clock(&self, node: u32) -> Option<(f64, Option<f64>)> {
        self.clock_of(node).or_else(|| self.clock_of(0))
    }

    fn clock_of(&self, node: u32) -> Option<(f64, Option<f64>)> {
        let mut told = D3DKMT_NODE_PERFDATA { NodeOrdinal: node, ..Default::default() };
        if !self.query(KMTQAITYPE_NODEPERFDATA, &mut told) || told.Frequency == 0 {
            return None;
        }
        Some((told.Frequency as f64 / 1e6, (told.MaxFrequency > 0).then_some(told.MaxFrequency as f64 / 1e6)))
    }

    fn state(&self) -> Option<D3DKMT_ADAPTER_PERFDATA> {
        let mut told = D3DKMT_ADAPTER_PERFDATA::default();
        self.query(KMTQAITYPE_ADAPTERPERFDATA, &mut told).then_some(told)
    }

    /// Its place on the PC's bus: bus, device, function.
    fn address(&self) -> Option<[u32; 3]> {
        let mut told = D3DKMT_ADAPTERADDRESS::default();
        self.query(KMTQAITYPE_ADAPTERADDRESS, &mut told).then_some([told.BusNumber, told.DeviceNumber, told.FunctionNumber])
    }

    fn name(&self) -> String {
        // (Four texts of 260 letters: the card's name is the first.)
        let mut told = [0u16; 4 * 260];
        if self.query(KMTQAITYPE_ADAPTERREGISTRYINFO, &mut told) { text(&told[..260]) } else { String::new() }
    }
}

impl Drop for Adapter {
    fn drop(&mut self) {
        unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: self.handle }) };
    }
}

/// A text of Windows' up to its end mark.
pub(crate) fn text(of: &[u16]) -> String {
    String::from_utf16_lossy(&of[..of.iter().position(|&c| c == 0).unwrap_or(of.len())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_busiest_engine_speaks_for_the_card() {
        // (Two tenths of a second on the second engine, over one.)
        assert_eq!(busiest(&[0, 100, 0], &[1_000_000, 2_000_100, 0], 1.0), (1, 0.2));
        assert_eq!(busiest(&[5, 5], &[5, 5], 1.0), (0, 0.0));
        assert_eq!(busiest(&[], &[], 1.0), (0, 0.0));
    }
}
