// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The game's motion blur (`scene::Frame::blur`), the picture it holds across a load: the whole picture last shown
//! (the 3D, the Brightness Level's grey and the 2D over it) drawn again behind everything this step draws, in the
//! game's own colour for it (blur.wgsl). The picture is held at the first display frame of each game step that asks,
//! from the picture as the last frame left it; the frames of one step (at the screen's rate) all draw the same held
//! picture, so its pace is the game's whatever the screen's rate. Nothing is held and nothing is drawn on a step that
//! does not ask. With the base carried smooth (the Smooth row) the held picture keeps the look it was shown with, never
//! cut to the console's 5 bits, and darkens by the game's level all the same (blur.wgsl `kept_smooth`).

use crate::device::Gpu;
use crate::renderer::{self, PipelineParts, SCENE_FORMAT};

/// The held picture, the size it was made for and the game step it holds.
struct Held {
    size: [u32; 2],
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
    step: Option<u64>,
    /// The game's level for the held step (the darkest of the steps since the last hold: the renderer's `ask`).
    level: u8,
}

/// The pipeline, the game's level and the held picture.
pub(crate) struct Blur {
    layout: wgpu::BindGroupLayout,
    /// With the scene pass's marks picture and without it (renderer.rs `scene_pipelines`).
    pipeline: [wgpu::RenderPipeline; 2],
    /// The same with HDR's planes beside the scene (gpu::hdr), left as they are: none of the 3D's light behind it.
    pipeline_hdr: Option<[wgpu::RenderPipeline; 2]>,
    numbers: wgpu::Buffer,
    held: Option<Held>,
}

impl Blur {
    pub(crate) fn new(gpu: &Gpu, depth_format: wgpu::TextureFormat) -> Blur {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("blur"),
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
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("blur"), source: wgpu::ShaderSource::Wgsl(include_str!("blur.wgsl").into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("blur"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        // The held colour takes the place of what is there, and its fog with it (the scene's fourth value: blur.wgsl).
        // With the scene's own kept (the clear's, all fog), a street's fade into a load lost Black Level from its first
        // frame, a few values lighter at once.
        let replace = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::Zero, operation: wgpu::BlendOperation::Add };
        let held = Some(wgpu::BlendState { color: replace, alpha: replace });
        // (The marks, the scene pass's second picture: left as they are; the sky under it marks. A pass without them
        // has the place empty.)
        let targets = [renderer::target(SCENE_FORMAT, held, true), renderer::target(renderer::MARK_FORMAT, None, false)];
        let unmarked = [targets[0].clone(), None];
        let plane = renderer::target(crate::hdr::PLANE, None, false);
        let made = |targets: &[Option<wgpu::ColorTargetState>]| {
            renderer::pipeline(
                gpu,
                "blur",
                PipelineParts {
                    module: &module,
                    layout: &pipeline_layout,
                    vertex: "vs_blur",
                    buffers: &[],
                    fragment: Some("fs_blur"),
                    targets,
                    // Behind everything: it never reads nor writes the depth or the marks.
                    depth: renderer::depth(depth_format, false, wgpu::CompareFunction::Always, renderer::NO_MARK),
                    constants: &[],
                    whole: false,
                },
            )
        };
        let with_planes = |t: &[Option<wgpu::ColorTargetState>; 2]| made(&[t[0].clone(), t[1].clone(), plane.clone(), plane.clone(), plane.clone()]);
        let pipeline = [made(&targets), made(&unmarked)];
        let pipeline_hdr = gpu.hdr_planes.then(|| [with_planes(&targets), with_planes(&unmarked)]);
        let numbers = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("blur: its level"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Blur { layout, pipeline, pipeline_hdr, numbers, held: None }
    }

    /// Before the frame's first pass, for a picture of `size`: the first frame of game step `step` holds the picture
    /// last shown, `shown` (`shown_size`: the size it was drawn at, another than `size` on a frame whose window was
    /// just resized), once a step; the game's `level` for the step held written (the frames after its first draw it at
    /// the same), and whether the base is carried `smooth`.
    /// The held picture keeps its own size until the next step holds another, and is laid over the whole picture
    /// whatever its size.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn hold(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, shown: &wgpu::Texture, shown_size: [u32; 2], size: [u32; 2], step: u64, level: u8, smooth: bool) {
        if self.held.as_ref().is_none_or(|h| h.step != Some(step)) {
            if self.held.as_ref().is_none_or(|h| h.size != shown_size) {
                self.held = Some(self.make(gpu, shown_size));
            }
            let held = self.held.as_mut().expect("just made");
            held.step = Some(step);
            held.level = level;
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo { texture: shown, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyTextureInfo { texture: &held.texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::Extent3d { width: shown_size[0], height: shown_size[1], depth_or_array_layers: 1 },
            );
        }
        let held = self.held.as_ref().expect("held");
        let scale = [held.size[0] as f32 / size[0] as f32, held.size[1] as f32 / size[1] as f32];
        let smooth = if smooth { 1.0 } else { 0.0 };
        gpu.queue.write_buffer(&self.numbers, 0, &[f32::from(held.level), scale[0], scale[1], smooth].map(f32::to_le_bytes).concat());
    }

    /// A held picture of `size`, with its bind group.
    fn make(&self, gpu: &Gpu, size: [u32; 2]) -> Held {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("blur: the held picture"),
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SCENE_FORMAT,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blur"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 1, resource: self.numbers.as_entire_binding() },
            ],
        });
        Held { size, texture, group, step: None, level: 128 }
    }

    /// The held picture drawn over the whole of the scene's pass `pass` (of `size`, with the marks picture or not:
    /// `marking`), behind what the pass draws after it. The pass's first bind group is the blur's afterwards. The draws
    /// made.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, size: [u32; 2], hdr: bool, marking: bool) -> u32 {
        let Some(held) = &self.held else { return 0 };
        pass.set_viewport(0.0, 0.0, size[0] as f32, size[1] as f32, 0.0, 1.0);
        let pipelines = self.pipeline_hdr.as_ref().filter(|_| hdr).unwrap_or(&self.pipeline);
        pass.set_pipeline(&pipelines[usize::from(!marking)]);
        pass.set_bind_group(0, &held.group, &[]);
        pass.draw(0..3, 0..1);
        1
    }
}
