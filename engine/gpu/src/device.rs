// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The graphics card: wgpu's device and queue, and an offscreen picture to draw into and read back (for tests and
//! for measuring; it never opens a window).

use std::fmt;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

/// The bytes a pixel of the scene's pictures takes with HDR's planes, rounded up as the card lays them.
const HDR_BYTES: u32 = 40;

/// The longest the card is waited for: when it is opened, for its work to finish (`settle`), or for a picture's read back
/// (a bound for a stuck card, never a pace: each takes far less).
pub const WAIT: Duration = Duration::from_secs(20);

/// The graphics card in use (a copy is the same card: the looks' pipelines are made on a thread of their own with one).
#[derive(Clone)]
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// The card's name, as the system gives it.
    pub name: String,
    /// The card can time each pass (timestamp queries).
    pub timestamps: bool,
    /// The card keeps a stencil beside a floating-point depth (the blood's marking needs it; without it the marks are
    /// not kept and every blood pass draws).
    pub depth_stencil: bool,
    /// The card can hold a depth nearer than its nearest at its nearest instead of cutting the face there (the scene
    /// draws a face whole however near the camera it comes, as Version 1 does: scene.wgsl `vs_scene`).
    pub unclipped_depth: bool,
    /// The card can draw the scene with HDR's planes beside it (gpu::hdr: four pictures and the marks, 33 bytes a
    /// pixel; the Mac's cards take 64).
    pub hdr_planes: bool,
}

/// Why no card could be opened.
#[derive(Debug)]
pub enum GpuError {
    /// The system offers no graphics card wgpu can use.
    NoAdapter(String),
    /// The card would not open.
    NoDevice(String),
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GpuError::NoAdapter(e) => write!(f, "no graphics card available ({e})"),
            GpuError::NoDevice(e) => write!(f, "the graphics card would not open ({e})"),
        }
    }
}

impl std::error::Error for GpuError {}

impl Gpu {
    /// The system's graphics card, opened with no window: for drawing offscreen.
    pub fn headless() -> Result<Gpu, GpuError> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..Default::default()
        });
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
        }))
        .ok_or_else(|| GpuError::NoAdapter("the card did not answer in time".into()))?
        .map_err(|e| GpuError::NoAdapter(e.to_string()))?;
        Gpu::open(&adapter)
    }

    /// The card behind `adapter`, opened with the features the renderer uses when the card has them.
    pub fn open(adapter: &wgpu::Adapter) -> Result<Gpu, GpuError> {
        let timestamps = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let depth_stencil = adapter.features().contains(wgpu::Features::DEPTH32FLOAT_STENCIL8);
        let unclipped_depth = adapter.features().contains(wgpu::Features::DEPTH_CLIP_CONTROL);
        let mut required_features = wgpu::Features::empty();
        if timestamps {
            required_features |= wgpu::Features::TIMESTAMP_QUERY;
        }
        if depth_stencil {
            required_features |= wgpu::Features::DEPTH32FLOAT_STENCIL8;
        }
        if unclipped_depth {
            required_features |= wgpu::Features::DEPTH_CLIP_CONTROL;
        }
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("engine gpu"),
            required_features,
            required_limits: wgpu::Limits {
                max_color_attachment_bytes_per_sample: adapter.limits().max_color_attachment_bytes_per_sample,
                ..wgpu::Limits::default().using_resolution(adapter.limits())
            },
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .ok_or_else(|| GpuError::NoDevice("the card did not answer in time".into()))?
        .map_err(|e| GpuError::NoDevice(e.to_string()))?;
        let hdr_planes = adapter.limits().max_color_attachment_bytes_per_sample >= HDR_BYTES;
        Ok(Gpu { device, queue, name: adapter.get_info().name, timestamps, depth_stencil, unclipped_depth, hdr_planes })
    }

    /// Waits until the card has done everything handed to it, for at most `WAIT` (`settle`): true when it has.
    pub fn wait(&self) -> bool {
        settle(&self.device)
    }
}

/// The card's work on `device` finished, waited for at most `WAIT`: true when it is. Polled each millisecond (the pace of
/// wgpu's own wait on the Mac), never waited on: wgpu's Metal backend waits for a command buffer until the card
/// *completed* it, so one that ended in an error (the card cancelled it: too long, out of memory) was waited for to wgpu's
/// own limit of 60 s, and one that never ends for that long in silence (SH Studio froze in a picture's read back, Nov
/// 28). A poll counts an ended command buffer as done, whatever its end, and a bound passed is said.
pub fn settle(device: &wgpu::Device) -> bool {
    let deadline = Instant::now() + WAIT;
    loop {
        match device.poll(wgpu::PollType::Poll) {
            Ok(wgpu::PollStatus::QueueEmpty) => return true,
            Ok(_) => {}
            Err(e) => {
                eprintln!("[gpu] the card: {e}");
                return false;
            }
        }
        if Instant::now() >= deadline {
            eprintln!("[gpu] the card has not finished its work in {} s: not waited for longer", WAIT.as_secs());
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A future run to its end on this thread (wgpu's own futures on the desktop are ready at once), or None past the
/// deadline.
pub fn block_on<F: Future>(future: F) -> Option<F::Output> {
    let mut cx = Context::from_waker(Waker::noop());
    let mut future = pin!(future);
    let deadline = Instant::now() + WAIT;
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return Some(v);
        }
        if Instant::now() > deadline {
            return None;
        }
        std::thread::yield_now();
    }
}

/// A picture on the card to draw into instead of a window, read back to the processor on demand.
pub struct Offscreen {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    pub width: u32,
    pub height: u32,
}

impl Offscreen {
    pub fn new(gpu: &Gpu, width: u32, height: u32, format: wgpu::TextureFormat) -> Offscreen {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Offscreen { texture, view, format, width, height }
    }

    /// The renderer's output: this picture.
    pub fn output(&self) -> crate::Output<'_> {
        crate::Output { view: &self.view, format: self.format, width: self.width, height: self.height }
    }

    /// The picture's bytes, row after row from the top left, as the format keeps them (waits for the card).
    pub fn read(&self, gpu: &Gpu) -> Vec<u8> {
        read_texture(gpu, &self.texture, self.format, self.width, self.height)
    }
}

/// A picture's bytes (`texture`, `width` x `height`, made to be copied from), row after row from the top left, as its
/// format keeps them (waits for the card, for at most `WAIT`: past it, black, and said).
pub fn read_texture(gpu: &Gpu, texture: &wgpu::Texture, format: wgpu::TextureFormat, width: u32, height: u32) -> Vec<u8> {
    let texel = format.block_copy_size(None).expect("a plain colour format");
    let row = width * texel;
    let padded = row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("offscreen read"),
        size: (padded * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(height) },
        },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    let read = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let told = read.clone();
    slice.map_async(wgpu::MapMode::Read, move |r| told.store(r.is_ok(), std::sync::atomic::Ordering::Release));
    gpu.wait();
    if !read.load(std::sync::atomic::Ordering::Acquire) {
        eprintln!("[gpu] a picture's read back not in after {} s: black given", WAIT.as_secs());
        return vec![0; (row * height) as usize];
    }
    let mapped = slice.get_mapped_range();
    let mut out = Vec::with_capacity((row * height) as usize);
    for y in 0..height {
        let at = (y * padded) as usize;
        out.extend_from_slice(&mapped[at..at + row as usize]);
    }
    drop(mapped);
    buffer.unmap();
    out
}
