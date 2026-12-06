// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The 3D picture softened (`scene::Frame::softened`): the game's own blurred picture of a vision, a frame operation
//! over the 3D and under the 2D. The picture as it stands is copied and laid back over itself a screen pixel left,
//! right, up and down, four equal parts, the pixel the game's own (its 320 wide picture's pixel at this size).
//! Nothing is held and no pass is drawn on a step that does not ask.

use crate::device::Gpu;
use crate::renderer::SCENE_FORMAT;

/// The game's picture's width: one of its pixels at the scene's size is the offset.
const GAME_WIDTH: f32 = 320.0;

/// The held copy, the size it was made for.
struct Held {
    size: [u32; 2],
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
}

/// The pipeline and the held copies.
pub(crate) struct Softened {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    pixel: wgpu::Buffer,
    held: Option<Held>,
}

impl Softened {
    pub(crate) fn new(gpu: &Gpu) -> Softened {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("softened"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("softened"), source: wgpu::ShaderSource::Wgsl(include_str!("softened.wgsl").into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("softened"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        // The new colour replaces the old, the scene's alpha (the view depth) kept.
        let replace = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::Zero, operation: wgpu::BlendOperation::Add };
        let keep = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("softened"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_softened"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_softened"),
                targets: &[Some(wgpu::ColorTargetState { format: SCENE_FORMAT, blend: Some(wgpu::BlendState { color: replace, alpha: keep }), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let pixel = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("softened: the pixel"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Softened { layout, pipeline, pixel, held: None }
    }

    /// The 3D picture `scene` (the texture `texture`, `size` large, the game's picture `across` pixels wide in it)
    /// softened over itself.
    pub(crate) fn pass(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, texture: &wgpu::Texture, scene: &wgpu::TextureView, size: [u32; 2], across: f32) -> u32 {
        if self.held.as_ref().is_none_or(|h| h.size != size) {
            let held = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("softened: the held picture"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SCENE_FORMAT,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("softened"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&held.create_view(&Default::default())) },
                    wgpu::BindGroupEntry { binding: 1, resource: self.pixel.as_entire_binding() },
                ],
            });
            self.held = Some(Held { size, texture: held, group });
        }
        let held = self.held.as_ref().expect("just made");
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyTextureInfo { texture: &held.texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        );
        let pixel = ((across / GAME_WIDTH).round() as i32).max(1);
        gpu.queue.write_buffer(&self.pixel, 0, &[pixel.to_le_bytes(), [0; 4], [0; 4], [0; 4]].concat());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("softened"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: scene,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &held.group, &[]);
        pass.draw(0..3, 0..1);
        1
    }
}
