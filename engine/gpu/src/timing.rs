// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The card's time for each pass (Part 4's measuring): a timestamp at the start and end of each pass, read back a few
//! frames later without ever waiting for the card. A frame whose slots are all still out is simply not timed. On a
//! card without timestamps nothing is timed and `PassTimes` never comes.
//!
//! Each slot has its own timestamps (its own range of one set: Metal allows few sets per program), so a frame never
//! writes over another's, and a frame's timestamps are resolved only once the card has said that frame is done
//! (measured on the M5: a resolve of a frame's timestamps in its own commands, or timestamps shared between frames,
//! read some passes' samples before they were written, or the next frame's). The resolve of the frames done so far
//! goes at the start of a later frame's own commands, so timing adds no command buffer of its own. If the card will
//! not make the set, nothing is timed.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::device::Gpu;

/// The passes timed, in the order drawn: the scene (with the blends in a frame with no averaged texels; none where it
/// has nothing to draw over pictures that hold their clear: renderer `Cleared`), the blend pass, the grade (with the 2D
/// canvas over it) and the final pass; or in their place the two as one, on a picture whose 2D draws nothing (renderer
/// `shown_pass`).
pub const PASSES: [&str; 5] = ["scene", "blend", "grade", "final", "shown"];
/// The scene pass's place in `PASSES`.
pub const SCENE: usize = 0;
pub const BLEND: usize = 1;
pub const GRADE: usize = 2;
pub const FINAL: usize = 3;
pub const SHOWN: usize = 4;

/// Slots in turn: enough for the card to be a few frames behind (ours).
const SLOTS: usize = 4;

const FREE: u8 = 0;
/// The frame is handed to the card.
const OUT: u8 = 1;
/// The card has done the frame: its timestamps can be resolved.
const DONE: u8 = 2;
/// Resolved in a frame's commands, to be read back once they are handed to the card.
const READING: u8 = 3;
const READY: u8 = 4;
/// Being read back.
const MAPPING: u8 = 5;

/// The card's time for each pass of one frame, in milliseconds (0 for a pass the frame did not need).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PassTimes {
    /// The scene pass (with the blends in a frame with no averaged texels).
    pub scene: f64,
    /// The blend pass.
    pub blend: f64,
    /// The grade pass (with the 2D canvas).
    pub grade: f64,
    /// The final pass.
    pub last: f64,
    /// The grade and the final pass as one (a picture whose 2D draws nothing).
    pub shown: f64,
    /// The whole frame on the card: from the first pass's start to the last pass's end. On a tiling card passes
    /// overlap (a pass's start is stamped before the one before it is done), so the passes' times may add up to more.
    pub frame: f64,
}

impl PassTimes {
    /// The passes' times added up.
    pub fn total(&self) -> f64 {
        self.scene + self.blend + self.grade + self.last + self.shown
    }
}

struct Slot {
    /// The slot's first timestamp in the set.
    first: u32,
    resolved: wgpu::Buffer,
    read: wgpu::Buffer,
    state: Arc<AtomicU8>,
    ran: [bool; PASSES.len()],
}

pub struct Timer {
    queries: wgpu::QuerySet,
    slots: Vec<Slot>,
    /// Nanoseconds per tick of the card's clock.
    period: f64,
    /// The slot this frame writes, if any is free.
    this_frame: Option<usize>,
    last: Option<PassTimes>,
}

const COUNT: u32 = (PASSES.len() * 2) as u32;
const BYTES: u64 = COUNT as u64 * 8;
/// Each pass's two times are resolved apart, where a resolve may start.
const RESOLVED_EACH: u64 = wgpu::QUERY_RESOLVE_BUFFER_ALIGNMENT;

impl Timer {
    /// A timer, or None on a card without timestamps.
    pub fn new(gpu: &Gpu) -> Option<Timer> {
        if !gpu.timestamps {
            return None;
        }
        let buffer = |label, size, usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
        };
        gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let queries = gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("pass times"),
            ty: wgpu::QueryType::Timestamp,
            count: COUNT * SLOTS as u32,
        });
        if let Some(Some(e)) = crate::device::block_on(gpu.device.pop_error_scope()) {
            eprintln!("[gpu] pass times off: the card made no timestamps ({e})");
            return None;
        }
        let slots = (0..SLOTS)
            .map(|i| Slot {
                first: i as u32 * COUNT,
                resolved: buffer("pass times resolved", RESOLVED_EACH * PASSES.len() as u64, wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
                read: buffer("pass times read", BYTES, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
                state: Arc::new(AtomicU8::new(FREE)),
                ran: [false; PASSES.len()],
            })
            .collect();
        Some(Timer { queries, slots, period: gpu.queue.get_timestamp_period() as f64, this_frame: None, last: None })
    }

    /// The start of a frame (its commands `encoder`, the card polled just before): times read back so far taken in,
    /// done frames' timestamps resolved at the start of this frame's commands, and a slot chosen for this frame if one
    /// is free. Never waits for the card.
    pub fn begin(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let mut newest: Option<(u64, PassTimes)> = None;
        for slot in &mut self.slots {
            match slot.state.load(Ordering::Acquire) {
                READY => {
                    let mut ticks = [0u64; COUNT as usize];
                    {
                        let mapped = slot.read.slice(..).get_mapped_range();
                        for (t, b) in ticks.iter_mut().zip(mapped.as_chunks::<8>().0) {
                            *t = u64::from_le_bytes(*b);
                        }
                    }
                    slot.read.unmap();
                    slot.state.store(FREE, Ordering::Release);
                    let ms = |pass: usize| {
                        if !slot.ran[pass] {
                            return 0.0;
                        }
                        ticks[pass * 2 + 1].saturating_sub(ticks[pass * 2]) as f64 * self.period / 1e6
                    };
                    let ran = (0..PASSES.len()).filter(|&p| slot.ran[p]);
                    let first = ran.clone().map(|p| ticks[p * 2]).min().unwrap_or(0);
                    let end = ran.map(|p| ticks[p * 2 + 1]).max().unwrap_or(0);
                    let frame = end.saturating_sub(first) as f64 * self.period / 1e6;
                    let times = PassTimes { scene: ms(SCENE), blend: ms(BLEND), grade: ms(GRADE), last: ms(FINAL), shown: ms(SHOWN), frame };
                    // The first pass's start orders the frames (a frame of the 2D alone may draw no scene pass).
                    let at = first;
                    if newest.is_none_or(|(was, _)| at > was) {
                        newest = Some((at, times));
                    }
                }
                DONE => {
                    // Only the passes the frame drew: a card asked on Vulkan for a time never written waits for it
                    // without end (the driver was reset).
                    for pass in (0..PASSES.len()).filter(|&p| slot.ran[p]) {
                        let (first, at) = (slot.first + pass as u32 * 2, pass as u64 * RESOLVED_EACH);
                        encoder.resolve_query_set(&self.queries, first..first + 2, &slot.resolved, at);
                        encoder.copy_buffer_to_buffer(&slot.resolved, at, &slot.read, pass as u64 * 16, 16);
                    }
                    slot.state.store(READING, Ordering::Release);
                }
                _ => {}
            }
        }
        if let Some((_, times)) = newest {
            self.last = Some(times);
        }
        self.this_frame = self.slots.iter().position(|s| s.state.load(Ordering::Acquire) == FREE);
        if let Some(i) = self.this_frame {
            self.slots[i].ran = [false; PASSES.len()];
        }
    }

    /// Which passes this frame draws (a pass not drawn has no time).
    pub fn ran(&mut self, ran: [bool; PASSES.len()]) {
        if let Some(slot) = self.this_frame {
            self.slots[slot].ran = ran;
        }
    }

    /// The timestamps for pass `pass` (an index into `PASSES`) this frame, if it is timed.
    pub fn pass(&self, pass: usize) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let first = self.slots[self.this_frame?].first;
        Some(wgpu::RenderPassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: Some(first + pass as u32 * 2),
            end_of_pass_write_index: Some(first + pass as u32 * 2 + 1),
        })
    }

    /// The frame handed to the card: the timestamps it resolved read back, and its own resolved at a later frame's
    /// start, once the card says it is done.
    pub fn submitted(&mut self, gpu: &Gpu) {
        for slot in self.slots.iter().filter(|s| s.state.load(Ordering::Acquire) == READING) {
            let state = slot.state.clone();
            state.store(MAPPING, Ordering::Release);
            slot.read.slice(..).map_async(wgpu::MapMode::Read, move |read| {
                state.store(if read.is_ok() { READY } else { FREE }, Ordering::Release);
            });
        }
        let Some(slot) = self.this_frame.take() else { return };
        let state = self.slots[slot].state.clone();
        state.store(OUT, Ordering::Release);
        gpu.queue.on_submitted_work_done(move || state.store(DONE, Ordering::Release));
    }

    /// The newest frame's times read back.
    pub fn last(&self) -> Option<PassTimes> {
        self.last
    }
}
