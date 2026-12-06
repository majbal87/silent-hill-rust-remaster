// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Pictures laid on a finished picture: the Brightness screen's small pictures, each drawn alone by a renderer of its own
//! (`Renderer::set_window`, its own Black Level and HDR as play's), laid after the screen's own picture is finished so
//! nothing of the screen's rules touches them twice. Each is copied texel for texel (nearest) onto its rectangle of the
//! output, under the screen's fade (its level taken from the values the screen shows, or added for a fade to white, as
//! the game's fade lies over its 2D).

use std::collections::HashMap;

use crate::device::Gpu;
use crate::renderer::{Output, PipelineParts, pipeline};

/// A picture to lay: its texels (made to be read: `Offscreen`), its size, and the rectangle of the output it covers
/// (x, y, width, height in the output's pixels).
pub struct Laid<'a> {
    pub picture: &'a wgpu::TextureView,
    pub size: [u32; 2],
    pub at: [f32; 4],
}

/// The screen's fade over the pictures: its level (0 to 255 of the screen's values) and whether to white.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fade {
    pub level: u8,
    pub white: bool,
}

pub struct Lay {
    layout: wgpu::BindGroupLayout,
    module: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
}

/// The numbers a picture's draw reads (lay.wgsl `Place`).
const PLACE_BYTES: u64 = 48;

impl Lay {
    pub fn new(gpu: &Gpu) -> Lay {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lay"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("lay"), source: wgpu::ShaderSource::Wgsl(include_str!("lay.wgsl").into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("lay"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        Lay { layout, module, pipeline_layout, pipelines: HashMap::new() }
    }

    /// The pipeline for an output in `format` made now (else at the first pass into it).
    pub fn make(&mut self, gpu: &Gpu, format: wgpu::TextureFormat) {
        if !self.pipelines.contains_key(&format) {
            let in_light = format.is_srgb() || matches!(format, wgpu::TextureFormat::Rgba16Float | wgpu::TextureFormat::Rgba32Float);
            let made = pipeline(
                gpu,
                "lay",
                PipelineParts {
                    module: &self.module,
                    layout: &self.pipeline_layout,
                    vertex: "vs_lay",
                    buffers: &[],
                    fragment: Some("fs_lay"),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                    depth: None,
                    constants: if in_light { &[] } else { &[("IN_LIGHT", 0.0)] },
                    whole: false,
                },
            );
            self.pipelines.insert(format, made);
        }
    }

    /// `pictures` laid on `output` under `fade`, by a pass of their own.
    pub fn pass(&mut self, gpu: &Gpu, output: &Output<'_>, pictures: &[Laid<'_>], fade: Fade) {
        if pictures.is_empty() {
            return;
        }
        let format = output.format;
        self.make(gpu, format);
        let groups: Vec<wgpu::BindGroup> = pictures
            .iter()
            .map(|p| {
                let numbers = [
                    p.at[0],
                    p.at[1],
                    p.at[2],
                    p.at[3],
                    output.width as f32,
                    output.height as f32,
                    p.size[0] as f32,
                    p.size[1] as f32,
                    f32::from(fade.level) / 255.0,
                    fade.white as u8 as f32,
                    0.0,
                    0.0,
                ];
                let place = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("lay: place"), size: PLACE_BYTES, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
                let bytes: Vec<u8> = numbers.iter().flat_map(|v| v.to_le_bytes()).collect();
                gpu.queue.write_buffer(&place, 0, &bytes);
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("lay"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(p.picture) },
                        wgpu::BindGroupEntry { binding: 1, resource: place.as_entire_binding() },
                    ],
                })
            })
            .collect();
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("lay") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lay"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: output.view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipelines[&format]);
            for group in &groups {
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..6, 0..1);
            }
        }
        gpu.queue.submit([encoder.finish()]);
    }
}
