// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A step's 3D picture kept, then laid back over later steps' 3D pictures as it dissolves (`scene::Frame::kept`, the
//! game's own kept picture: the people of a vision fading into the empty room), rules-track E9: a frame operation over
//! the 3D and under the 2D, before the trail. Kept on the step that asks it, from the 3D picture as that step drew it;
//! laid at the game's level of 128 on each step that asks: the level's share of the kept picture, the rest of this
//! step's own. Nothing is kept and no pass is drawn on a step that does not ask. The picture's size changed since it was
//! kept (a window resized, Cmd+F, in the middle of a dissolve), it is laid on the game's screen where that now stands in
//! the picture, as large as it now is (kept.wgsl `Placing`); at the size it was kept, read pixel for pixel.

use crate::device::Gpu;
use crate::renderer::SCENE_FORMAT;

/// The kept picture, the size it was made for and where the game's screen stood in it (x, y, width, height).
struct Held {
    size: [u32; 2],
    area: [f32; 4],
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
}

/// The pipeline, where the kept picture is read for this picture's pixels, and the kept picture.
pub(crate) struct Kept {
    layout: wgpu::BindGroupLayout,
    laying: wgpu::RenderPipeline,
    placing: wgpu::Buffer,
    held: Option<Held>,
}

/// Where a pixel of a picture whose game's screen stands at `now` reads the kept picture, whose game's screen stood at
/// `kept` (x, y, width, height): its place times the first two, plus the last two. At the same place, as it is.
fn placing(kept: [f32; 4], now: [f32; 4]) -> [f32; 4] {
    if kept == now {
        return [1.0, 1.0, 0.0, 0.0];
    }
    let scale = [kept[2] / now[2].max(1.0), kept[3] / now[3].max(1.0)];
    [scale[0], scale[1], kept[0] - now[0] * scale[0], kept[1] - now[1] * scale[1]]
}

/// The game's level of 128 as a share (128: the kept picture alone).
fn share(level: u8) -> f64 {
    (level.min(128) as f64) / 128.0
}

impl Kept {
    pub(crate) fn new(gpu: &Gpu) -> Kept {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kept"),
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
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("kept"), source: wgpu::ShaderSource::Wgsl(include_str!("kept.wgsl").into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("kept"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        // The level's share of the kept picture, the rest of what is there; the scene's alpha (the view depth) kept.
        let shared = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Constant, dst_factor: wgpu::BlendFactor::OneMinusConstant, operation: wgpu::BlendOperation::Add };
        let keep = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let laying = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("kept"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_kept"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_kept"),
                targets: &[Some(wgpu::ColorTargetState { format: SCENE_FORMAT, blend: Some(wgpu::BlendState { color: shared, alpha: keep }), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let placing = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kept: where it is read"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Kept { layout, laying, placing, held: None }
    }

    /// The 3D picture `scene` kept as this step drew it (after the step's 3D passes), the game's screen at `area` in it.
    pub(crate) fn keep(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::Texture, size: [u32; 2], area: [f32; 4]) {
        if self.held.as_ref().is_none_or(|h| h.size != size) {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("kept: the kept picture"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SCENE_FORMAT,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("kept"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())) },
                    wgpu::BindGroupEntry { binding: 1, resource: self.placing.as_entire_binding() },
                ],
            });
            self.held = Some(Held { size, area, texture, group });
        }
        let held = self.held.as_mut().expect("just made");
        held.area = area;
        let held = &*held;
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo { texture: scene, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyTextureInfo { texture: &held.texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        );
    }

    /// The kept picture laid over the 3D picture `scene`, its game's screen at `area` in it, at `level` of 128. The draws
    /// made (none: nothing kept).
    pub(crate) fn pass(&self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::TextureView, area: [f32; 4], level: u8) -> u32 {
        let Some(held) = self.held.as_ref() else { return 0 };
        gpu.queue.write_buffer(&self.placing, 0, &placing(held.area, area).map(f32::to_le_bytes).concat());
        let share = share(level);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("kept"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: scene,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.laying);
        pass.set_bind_group(0, &held.group, &[]);
        pass.set_blend_constant(wgpu::Color { r: share, g: share, b: share, a: share });
        pass.draw(0..3, 0..1);
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Read pixel for pixel at the place it was kept; the game's screen moved and grown, read at its own place there.
    #[test]
    fn where_the_kept_picture_is_read() {
        let kept = [16.0, 0.0, 64.0, 48.0];
        assert_eq!(placing(kept, kept), [1.0, 1.0, 0.0, 0.0]);
        let p = placing(kept, [0.0, 0.0, 128.0, 96.0]);
        let read = |x: f32, y: f32| [x * p[0] + p[2], y * p[1] + p[3]];
        assert_eq!(read(0.0, 0.0), [16.0, 0.0], "the new screen's corner reads the kept one's");
        assert_eq!(read(128.0, 96.0), [80.0, 48.0], "and its far corner the kept one's");
    }

    /// The game's level as a share: 128 the kept picture alone, 64 half of it, 0 none.
    #[test]
    fn a_level_as_a_share() {
        assert_eq!((share(128), share(64), share(0)), (1.0, 0.5, 0.0));
        assert_eq!(share(200), 1.0);
    }
}
