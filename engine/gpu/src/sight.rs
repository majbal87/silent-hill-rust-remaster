// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The game's question to a step's picture (`scene::Frame::sight`): is a place still in sight once everything the step
//! draws is drawn? The console drew one white pixel at the place, in its drawing order, and read it back after the
//! frame: still white, nothing drawn over it had changed it. Here the step's own scene is drawn into a picture of that
//! one pixel (`Renderer::ask`) and the pixel is read back.
//!
//! An answer belongs to the step that asked (its step number); the game takes the answer of the step it asked at, never
//! another's. `Sight::answer` waits for the card to finish the questions asked and not back yet (the console waited for
//! its drawing to end before it read the pixel), so the answer never depends on how fast the card is: every run and
//! the window give the same. It waits for the questions' own commands only (and what the card was given before them),
//! never for a picture handed to the card after them. A step that asked nothing, or about a place behind the camera,
//! answers "not in sight". `Sight::answer_now` never waits: the game takes an answer still being drawn only where it
//! needs it, the lens flare's step at the end of the next pass (as the console read its pixel there), and waits there
//! alone (Nov 22: the frame after a question used to wait for the card, holding the window's picture).
//!
//! Fixed numbers, who decided them (ours): four answers in flight at once (one is asked a step and taken before the
//! next; a fifth waits for the card).

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use crate::device::Gpu;

/// Answers in flight at once.
const SLOTS: usize = 4;

const FREE: u8 = 0;
/// Asked in a picture's commands, not yet handed to the card.
const ASKED: u8 = 1;
/// Being read back.
const MAPPING: u8 = 2;
const READY: u8 = 3;

/// The pixel's bytes (the scene's format: four 16-bit floating-point channels), in a row of the copy's alignment.
const PIXEL_BYTES: u64 = 8;
const ROW_BYTES: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;

/// The game's white in the scene's picture (16-bit floating point 1.0); a positive value's bits order as its value.
const WHITE: u16 = 0x3C00;

struct Slot {
    read: wgpu::Buffer,
    state: Arc<AtomicU8>,
    /// The step that asked, and the question's number (every question in order).
    step: u64,
    asked: u64,
}

struct Inner {
    device: wgpu::Device,
    slots: Vec<Slot>,
    /// Questions so far.
    asked: u64,
    /// The newest answer taken in: its question's number, the step that asked, in sight or not.
    newest: Option<(u64, u64, bool)>,
}

/// The answers to the game's question, shared by the renderer (which asks the card) and the game's side (which reads).
#[derive(Clone)]
pub struct Sight {
    inner: Arc<Mutex<Inner>>,
}

impl Sight {
    pub(crate) fn new(gpu: &Gpu) -> Sight {
        let slots = (0..SLOTS)
            .map(|_| Slot {
                read: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("sight"),
                    size: u64::from(ROW_BYTES),
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
                state: Arc::new(AtomicU8::new(FREE)),
                step: 0,
                asked: 0,
            })
            .collect();
        Sight { inner: Arc::new(Mutex::new(Inner { device: gpu.device.clone(), slots, asked: 0, newest: None })) }
    }

    /// The newest answer: the step that asked, and whether its place was in sight; waiting for the card to finish the
    /// pictures asked and not back yet. None before any step asked.
    pub fn answer(&self) -> Option<(u64, bool)> {
        let mut inner = self.inner.lock().expect("the sight's lock");
        inner.wait();
        inner.newest.map(|(_, step, seen)| (step, seen))
    }

    /// The newest answer, as `answer` gives it, if every question asked is back; none while one is still being drawn.
    /// Never waits for the card.
    pub fn answer_now(&self) -> Option<Option<(u64, bool)>> {
        let mut inner = self.inner.lock().expect("the sight's lock");
        let _ = inner.device.poll(wgpu::PollType::Poll);
        inner.take_in();
        let out = inner.slots.iter().any(|s| s.state.load(Ordering::Acquire) == MAPPING);
        (!out).then(|| inner.newest.map(|(_, step, seen)| (step, seen)))
    }

    /// Step `step` asks: the slot its pixel is read into (waiting for the card when none is free).
    pub(crate) fn ask(&self, step: u64) -> usize {
        let mut inner = self.inner.lock().expect("the sight's lock");
        inner.take_in();
        let index = match inner.free() {
            Some(i) => i,
            None => {
                inner.wait();
                inner.free().expect("every slot back once the card is done")
            }
        };
        inner.asked += 1;
        let asked = inner.asked;
        let slot = &mut inner.slots[index];
        slot.state.store(ASKED, Ordering::Release);
        (slot.step, slot.asked) = (step, asked);
        index
    }

    /// Step `step` asks nothing, or about a place it does not show (behind the camera, off the picture): not in sight.
    pub(crate) fn unseen(&self, step: u64) {
        let mut inner = self.inner.lock().expect("the sight's lock");
        inner.take_in();
        inner.asked += 1;
        inner.newest = Some((inner.asked, step, false));
    }

    /// The asked picture's one pixel (`texture`) copied to be read back into `slot`.
    pub(crate) fn read(&self, encoder: &mut wgpu::CommandEncoder, texture: &wgpu::Texture, slot: usize) {
        let inner = self.inner.lock().expect("the sight's lock");
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &inner.slots[slot].read,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ROW_BYTES), rows_per_image: Some(1) },
            },
            wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
    }

    /// The asked pictures' commands are handed to the card: their pixels are read back.
    pub(crate) fn submitted(&self) {
        let mut inner = self.inner.lock().expect("the sight's lock");
        for slot in inner.slots.iter_mut().filter(|s| s.state.load(Ordering::Acquire) == ASKED) {
            let state = slot.state.clone();
            state.store(MAPPING, Ordering::Release);
            slot.read.slice(..PIXEL_BYTES).map_async(wgpu::MapMode::Read, move |read| {
                state.store(if read.is_ok() { READY } else { FREE }, Ordering::Release);
            });
        }
    }
}

impl Inner {
    fn free(&self) -> Option<usize> {
        self.slots.iter().position(|s| s.state.load(Ordering::Acquire) == FREE)
    }

    /// Waits for the card to finish the newest question being read back (so every one before it), and takes them in:
    /// only the questions' commands and what came before them, never what was handed to the card after. Polled each
    /// millisecond to a bound (`device::WAIT`, as `device::settle`), never waited on for ever: past it, the answers
    /// back are taken and the bound is said.
    fn wait(&mut self) {
        let mapping = self.slots.iter().filter(|s| s.state.load(Ordering::Acquire) == MAPPING);
        if let Some(newest) = mapping.max_by_key(|s| s.asked).map(|s| s.state.clone()) {
            let deadline = std::time::Instant::now() + crate::device::WAIT;
            loop {
                let _ = self.device.poll(wgpu::PollType::Poll);
                if newest.load(Ordering::Acquire) != MAPPING {
                    break;
                }
                if std::time::Instant::now() >= deadline {
                    eprintln!("[sight] the card has not read the pixel back in {} s: not waited for longer", crate::device::WAIT.as_secs());
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        self.take_in();
    }

    /// The pixels that have come back, each an answer; the newest question's is kept.
    fn take_in(&mut self) {
        for slot in &mut self.slots {
            if slot.state.load(Ordering::Acquire) != READY {
                continue;
            }
            let seen = {
                let mapped = slot.read.slice(..PIXEL_BYTES).get_mapped_range();
                in_sight(std::array::from_fn(|i| u16::from_le_bytes([mapped[2 * i], mapped[2 * i + 1]])))
            };
            slot.read.unmap();
            slot.state.store(FREE, Ordering::Release);
            if self.newest.is_none_or(|(asked, _, _)| slot.asked > asked) {
                self.newest = Some((slot.asked, slot.step, seen));
            }
        }
    }
}

/// Whether the pixel (red, green, blue, alpha as 16-bit floating point) is still the light's: every colour at the
/// game's white or past it (an add over white stays white; whatever is laid over it otherwise takes from it).
fn in_sight(pixel: [u16; 4]) -> bool {
    pixel[..3].iter().all(|&c| c & 0x8000 == 0 && c >= WHITE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_or_past_it_is_in_sight() {
        assert!(in_sight([WHITE, WHITE, WHITE, 0]));
        assert!(in_sight([0x4000, WHITE, 0x3C01, 0]), "added over");
        assert!(!in_sight([0x3BFF, WHITE, WHITE, 0]), "a hair under white");
        assert!(!in_sight([0xBC00, WHITE, WHITE, 0]), "below black");
    }
}
