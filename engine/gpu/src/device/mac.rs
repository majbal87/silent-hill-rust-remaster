// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The Mac's way to the card: Metal.

use super::{Gpu, GpuError, block_on};

/// The Mac's graphics card, with no window.
pub(super) fn headless() -> Result<Gpu, GpuError> {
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
