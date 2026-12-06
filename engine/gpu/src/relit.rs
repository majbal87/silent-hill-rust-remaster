// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The picture of the game step before laid at half over this step's 3D picture (`scene::Frame::relit`, the game's own
//! picture-lit-over-itself; `scene::Frame::feedback`, the trail the game leaves on the picture), rules-track E9: a frame
//! operation over the 3D and under the 2D. The picture held is the step before's own: the 3D picture its first
//! display frame left, kept as that frame ends and laid from the next step's first frame. With the screen faster than
//! the game, the frames after a step's first are blended between steps, and none of them is ever held, so the picture
//! held is the one a screen at the game's rate holds; at the first step that asks, nothing is kept yet, and the 3D
//! picture as the last frame left it is held. The frames of one step (at the screen's rate) all lay the same held
//! picture, so its speed is the game's whatever the screen's rate. Nothing is held and no pass is drawn on a step that
//! does not ask.
//!
//! The trail adds two things the game's own read-back had. The black the last step laid over its picture (a fade) is
//! the part of it the game read back, so it is taken off the held picture as it is laid; the picture is left with a
//! floor (the game's own subtract and add rectangles of one grey: what is below the grey is cut to black, and the grey
//! adds it back up). Each is a value of the game's colours, 8 bits, and is taken onto the picture's scale here.
//!
//! The picture lit over itself lays the held picture wherever anything was drawn since the game began asking, black
//! too, as the console's mask bit leaves it (relit.wgsl): the marks, a picture of their own beside the held one, take in
//! each held picture's pixels drawn on once a step, from none at the first step the game asks.

use engine::scene::Feedback;

use crate::device::Gpu;
use crate::renderer::SCENE_FORMAT;

/// The marks' picture: one value a pixel, 1 where anything was drawn since the game began asking.
const MARKS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

/// The two pictures, the size they were made for and the game step whose first frame laid the held one: the held one
/// (`laid`) and the other, where the step's first frame is kept (`kept`: the step it holds) to be held from the next
/// step. Each with its group and the group the marks are taken in with (the held picture alone); the marks beside them.
struct Held {
    size: [u32; 2],
    textures: [wgpu::Texture; 2],
    groups: [wgpu::BindGroup; 2],
    markings: [wgpu::BindGroup; 2],
    laid: usize,
    step: Option<u64>,
    kept: Option<u64>,
    marks: wgpu::TextureView,
    /// The game steps the held picture is laid for at the step it is held: 1, or more where steps ran undrawn since.
    steps: u32,
}

/// The pipelines, the operation's numbers and the held pictures. `asked`: the last frame asked the picture lit over
/// itself (else the marks start again from none).
pub(crate) struct Relit {
    layout: wgpu::BindGroupLayout,
    mark_layout: wgpu::BindGroupLayout,
    laying: wgpu::RenderPipeline,
    floor: wgpu::RenderPipeline,
    own: wgpu::RenderPipeline,
    lit: wgpu::RenderPipeline,
    marking: wgpu::RenderPipeline,
    numbers: wgpu::Buffer,
    held: Option<Held>,
    asked: bool,
}

/// A value of the game's 8-bit colours as the picture holds it: its 5 bits (k / 31, as the game's own tile cuts its
/// colour), on the screen's scale.
fn in_picture(value: u8) -> f32 {
    (value >> 3) as f32 / 31.0
}

impl Relit {
    pub(crate) fn new(gpu: &Gpu) -> Relit {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("relit"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
            ],
        });
        // (The marks are taken in from the held picture alone: the marks' picture is the one drawn.)
        let mark_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("relit marks"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }],
        });
        let mark_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("relit marks"), bind_group_layouts: &[&mark_layout], push_constant_ranges: &[] });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("relit"), source: wgpu::ShaderSource::Wgsl(include_str!("relit.wgsl").into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("relit"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let keep = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let pipeline = |label: &str, entry: &str, colour: wgpu::BlendComponent| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_relit"), buffers: &[], compilation_options: Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState { format: SCENE_FORMAT, blend: Some(wgpu::BlendState { color: colour, alpha: keep }), write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };
        // Half the held picture, half what is there, the scene's alpha (the view depth) kept.
        let half = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Constant, dst_factor: wgpu::BlendFactor::OneMinusConstant, operation: wgpu::BlendOperation::Add };
        let laying = pipeline("relit", "fs_relit", half);
        // Each channel what is there or the floor, whichever is greater: the game's grey taken off, then added back.
        let greater = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Max };
        let floor = pipeline("feedback floor", "fs_floor", greater);
        // The step's own picture over itself: what is there times the blend's constant.
        let times = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::Constant, operation: wgpu::BlendOperation::Add };
        let own = pipeline("feedback own", "fs_floor", times);
        let lit = pipeline("relit lit", "fs_lit", half);
        // The marks: 1 written where the held picture was drawn on, the rest kept.
        let marking = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("relit marks"),
            layout: Some(&mark_pipeline_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_relit"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_mark"),
                targets: &[Some(wgpu::ColorTargetState { format: MARKS_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let numbers = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("relit: its numbers"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Relit { layout, mark_layout, laying, floor, own, lit, marking, numbers, held: None, asked: false }
    }

    /// Before the frame's first pass: the first frame of game step `step` holds the 3D picture as the last frame left
    /// it (the picture of the step before), once a step. `relit`: the frame asks the picture lit over itself, so the
    /// held picture's pixels drawn on are taken into the marks, which start from none when the frame before did not ask.
    /// `steps`: the steps handed over since the last hold that asked it (each lays the held picture once; those not
    /// drawn, two run at a callback, lay it over this step's 3D); none counted is this step alone.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn hold(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::Texture, size: [u32; 2], step: u64, relit: bool, steps: u32) {
        if self.held.as_ref().is_none_or(|h| h.size != size) {
            let picture = || {
                gpu.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("relit: the held picture"),
                    size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: SCENE_FORMAT,
                    usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
            };
            let textures = [picture(), picture()];
            let marks = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("relit: the marks"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: MARKS_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let marks = marks.create_view(&Default::default());
            let views = [0, 1].map(|k| textures[k].create_view(&Default::default()));
            let groups = [0, 1].map(|k| {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("relit"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&views[k]) },
                        wgpu::BindGroupEntry { binding: 1, resource: self.numbers.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&marks) },
                    ],
                })
            });
            let markings = [0, 1].map(|k| {
                gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("relit marks"),
                    layout: &self.mark_layout,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&views[k]) }],
                })
            });
            self.held = Some(Held { size, textures, groups, markings, laid: 0, step: None, kept: None, marks, steps: 1 });
            // (New marks hold nothing: they start from none.)
            self.asked = false;
        }
        let held = self.held.as_mut().expect("just made");
        let new_step = held.step != Some(step);
        if new_step {
            held.step = Some(step);
            held.steps = steps.max(1);
            // The step before's own picture, kept as its first frame ended; else (the first step that asks) the 3D
            // picture as the last frame left it.
            if held.kept.take().is_some() {
                held.laid = 1 - held.laid;
            } else {
                copy(encoder, scene, &held.textures[held.laid], size);
            }
        }
        if relit && (new_step || !self.asked) {
            let first = !self.asked;
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("relit marks"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &held.marks,
                    resolve_target: None,
                    ops: wgpu::Operations { load: if first { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.marking);
            pass.set_bind_group(0, &held.markings[held.laid], &[]);
            pass.draw(0..3, 0..1);
        }
        self.asked = relit;
    }

    /// After the frame's last pass: the first frame of game step `step` keeps the 3D picture it leaves (`scene`), to be
    /// held from the next step (`hold`).
    pub(crate) fn keep(&mut self, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::Texture, size: [u32; 2], step: u64) {
        let Some(held) = self.held.as_mut().filter(|h| h.size == size && h.step == Some(step) && h.kept != Some(step)) else { return };
        copy(encoder, scene, &held.textures[1 - held.laid], size);
        held.kept = Some(step);
    }

    /// A frame that does not ask the picture lit over itself: the next that asks starts its marks from none. Nor does
    /// it keep a picture: the next step that asks holds the 3D picture as the last frame left it.
    pub(crate) fn rest(&mut self) {
        self.asked = false;
        if let Some(held) = &mut self.held {
            held.kept = None;
        }
    }

    /// The held picture laid at half over the 3D picture `scene` (its share of the last step's darkening taken off),
    /// then the floor; `feedback` none for the picture lit over itself, laid where the marks are (relit.wgsl `fs_lit`)
    /// with its colours as `look` holds them (relit.wgsl `Numbers::look`). The laid picture in the game's colour for it
    /// (`Feedback::level`); on a step that lays its own picture (`Feedback::own`) the scene over itself.
    /// `grey`: the Brightness Level's grey laid over the world after this pass (0 .. 1). The draws made.
    pub(crate) fn pass(&self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::TextureView, feedback: Option<Feedback>, grey: f32, look: f32) -> u32 {
        let Some(held) = &self.held else { return 0 };
        let lit = feedback.is_none();
        let feedback = feedback.unwrap_or_default();
        let darkened = in_picture(feedback.darkened);
        // The game lays its floor on the picture with the Brightness Level's grey already on it; here that grey is laid
        // after this pass (among the 2D), so the floor is what is left of it above the grey.
        let floor = (in_picture(feedback.floor) - grey).max(0.0);
        let level = feedback.level as f32 / 128.0;
        let numbers = [darkened, floor, level, look].map(f32::to_le_bytes).concat();
        gpu.queue.write_buffer(&self.numbers, 0, &numbers);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("relit"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: scene,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_bind_group(0, &held.groups[held.laid], &[]);
        // Half the held picture once a step it is laid for: the half of a half for two steps.
        let half = held_share(held.steps);
        if lit {
            pass.set_pipeline(&self.lit);
            pass.set_blend_constant(wgpu::Color { r: half, g: half, b: half, a: half });
        } else if feedback.own {
            // Half of it and half of it again in the game's colour.
            let k = 0.5 + 0.5 * level as f64;
            pass.set_pipeline(&self.own);
            pass.set_blend_constant(wgpu::Color { r: k, g: k, b: k, a: k });
        } else {
            pass.set_pipeline(&self.laying);
            pass.set_blend_constant(wgpu::Color { r: half, g: half, b: half, a: half });
        }
        pass.draw(0..3, 0..1);
        let mut draws = 1;
        if floor > 0.0 {
            pass.set_pipeline(&self.floor);
            pass.draw(0..3, 0..1);
            draws += 1;
        }
        draws
    }
}

/// The held picture's share laid once for each of `steps` game steps, each half the picture before: one half for one
/// step, a quarter for two.
fn held_share(steps: u32) -> f64 {
    0.5f64.powi(steps.clamp(1, 16) as i32)
}

/// The 3D picture `scene` copied into `into`.
fn copy(encoder: &mut wgpu::CommandEncoder, scene: &wgpu::Texture, into: &wgpu::Texture, size: [u32; 2]) {
    encoder.copy_texture_to_texture(
        wgpu::TexelCopyTextureInfo { texture: scene, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyTextureInfo { texture: into, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The held picture laid once a step: half for one step (the same as ever), a quarter for two.
    #[test]
    fn the_held_share_halves_once_a_step() {
        assert_eq!((held_share(0), held_share(1), held_share(2), held_share(3)), (0.5, 0.5, 0.25, 0.125));
    }

    /// The game's grey in the picture: its 5 bits (the game's tile keeps the top five).
    #[test]
    fn a_value_in_the_picture() {
        assert_eq!(in_picture(0), 0.0);
        assert_eq!(in_picture(28), 3.0 / 31.0);
        assert_eq!(in_picture(255), 1.0);
    }
}
