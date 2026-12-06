// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The picture shown again (the window's rule, the owner's word, Nov 29: every refresh the screen asks for shows a
//! picture, as his Remaster does, and nothing is drawn twice). A refresh whose picture would be the last one drawn
//! again, bit for bit (`Renderer::repeats`), is shown from a picture held here: one pass laying it texel for texel on
//! the output, not the whole drawing again. The held picture is the output's size and format. A picture is drawn into
//! it (and then laid on the output) when the refresh before was a picture again, or when it is the last one again and
//! not held yet; otherwise it is drawn straight on the output as before, so a screen whose every picture is new (play)
//! pays nothing more.

use crate::device::Gpu;
use crate::renderer::Output;

/// The held picture: its size, texture, view and the pass's group reading it.
struct Held {
    size: [u32; 2],
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
}

/// Where a refresh's picture comes from.
pub enum Way {
    /// The held picture is this one: laid on the output (`Again::show`), nothing drawn.
    Shown,
    /// Drawn straight on the output.
    Drawn,
    /// Drawn into the held picture (this view, the output's size and format), then laid on the output.
    Held(wgpu::TextureView),
}

pub struct Again {
    format: wgpu::TextureFormat,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    held: Option<Held>,
    /// The held picture is the one last drawn.
    holds: bool,
    /// The refresh before was the picture again (a still screen: the next new one is drawn into the held picture).
    still: bool,
    /// The refreshes so far: shown from the held picture, and drawn into it.
    pub shown: u64,
    pub drawn_held: u64,
    /// The pass timed on the card (a headless run's counters, `time`): its two timestamps, resolved and read back.
    timed: Option<(wgpu::QuerySet, wgpu::Buffer, wgpu::Buffer)>,
}

impl Again {
    /// For an output of `format`; its program made here, before the first picture.
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat) -> Again {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("again"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("again"), source: wgpu::ShaderSource::Wgsl(include_str!("again.wgsl").into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("again"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("again"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_again"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_again"),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        Again { format, layout, pipeline, held: None, holds: false, still: false, shown: 0, drawn_held: 0, timed: None }
    }

    /// The pass timed on the card from here on, where the card makes timestamps (a headless run's counters).
    pub fn time(&mut self, gpu: &Gpu) {
        if !gpu.timestamps || self.timed.is_some() {
            return;
        }
        let queries = gpu.device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("again: times"), ty: wgpu::QueryType::Timestamp, count: 2 });
        let buffer = |label, usage| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: 16, usage, mapped_at_creation: false });
        let resolved = buffer("again: times resolved", wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
        let read = buffer("again: times read", wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
        self.timed = Some((queries, resolved, read));
    }

    /// The last pass's time on the card in ms (timed only: `time`); waits for the card.
    pub fn last_ms(&self, gpu: &Gpu) -> Option<f64> {
        let (_, _, read) = self.timed.as_ref()?;
        let slice = read.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        crate::device::settle(&gpu.device);
        let ticks: Vec<u64> = slice.get_mapped_range().as_chunks::<8>().0.iter().map(|b| u64::from_le_bytes(*b)).collect();
        read.unmap();
        Some(ticks[1].saturating_sub(ticks[0]) as f64 * f64::from(gpu.queue.get_timestamp_period()) / 1e6)
    }

    /// The coming refresh, of an output of `size` pixels: `again` when its picture would be the last one drawn
    /// again (`Renderer::repeats`). Shown from the held picture when that holds it; drawn into the held picture when
    /// the refresh before was a picture again or this one is and is not held; else drawn on the output.
    pub fn way(&mut self, gpu: &Gpu, again: bool, size: [u32; 2]) -> Way {
        let fits = self.held.as_ref().is_some_and(|h| h.size == size);
        let way = if again && self.holds && fits {
            self.shown += 1;
            Way::Shown
        } else if again || self.still {
            if !fits {
                self.held = Some(self.make(gpu, size));
            }
            self.holds = true;
            self.drawn_held += 1;
            Way::Held(self.held.as_ref().expect("made above").view.clone())
        } else {
            self.holds = false;
            Way::Drawn
        };
        self.still = again;
        way
    }

    /// The held picture laid on `output` (its size and format), texel for texel, by a pass of its own.
    pub fn show(&self, gpu: &Gpu, output: &Output<'_>) {
        let Some(held) = &self.held else { return };
        debug_assert!(output.format == self.format && [output.width, output.height] == held.size);
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("again") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("again"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output.view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: self.timed.as_ref().map(|(q, _, _)| wgpu::RenderPassTimestampWrites { query_set: q, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: Some(1) }),
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &held.group, &[]);
            pass.draw(0..3, 0..1);
        }
        if let Some((queries, resolved, read)) = &self.timed {
            encoder.resolve_query_set(queries, 0..2, resolved, 0);
            encoder.copy_buffer_to_buffer(resolved, 0, read, 0, 16);
        }
        gpu.queue.submit([encoder.finish()]);
    }

    fn make(&self, gpu: &Gpu, size: [u32; 2]) -> Held {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("the picture held to be shown again"),
            size: wgpu::Extent3d { width: size[0].max(1), height: size[1].max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("again"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }],
        });
        Held { size, view, group }
    }
}
