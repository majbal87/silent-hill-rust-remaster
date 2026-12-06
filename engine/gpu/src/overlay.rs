// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The window's note over the finished picture: a small picture of the window's own pixels (the app makes it: the X
//! note's button, ring and word) laid over the output after the final pass, never in the game's picture and never
//! graded. Nothing is made or drawn while none is set.
//!
//! The readout (`Overlays::set_readout`: the app's performance readout, its numbers as a small picture the app makes
//! off this thread) is such a picture too, laid by a draw at the end of the pass that already writes the output (the
//! final pass, or the shown pass): no pass of its own, its programs made with the note's. Its texels come on the card
//! from the thread that draws them (`Strip`), into a buffer of the card's, with the texture they go to (kept while the
//! strip's size stays); the picture's thread records the copy of a new strip into that texture with one command and
//! draws it: nothing of the strip is made, filled or let go there. None set: nothing made, written or drawn.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::device::Gpu;
use crate::renderer::{PipelineParts, pipeline};

/// A picture over the output: its top left and size in the output's pixels, and its texels as premultiplied RGBA
/// bytes in the screen's values (row by row).
#[derive(Clone, Debug)]
pub struct Overlay {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub rgba: Arc<Vec<u8>>,
}

impl PartialEq for Overlay {
    fn eq(&self, other: &Overlay) -> bool {
        (self.x, self.y, self.w, self.h) == (other.x, other.y, other.w, other.h) && Arc::ptr_eq(&self.rgba, &other.rgba)
    }
}

/// The readout's small picture on the card (`Overlays::set_readout`): its top left and size in the output's pixels, its
/// texels (premultiplied RGBA bytes in the screen's values) in a buffer of the card's, put there by the thread that drew
/// them (`Strip::new`), and the texture they are copied into, made by that thread for the strip's size and kept while
/// the size stays. The picture's thread records the copy, once a strip, and draws it.
#[derive(Clone, Debug)]
pub struct Strip {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    /// The strips in the order made (which one was copied).
    number: u64,
    texels: wgpu::Buffer,
    /// A row's bytes in `texels` (the card copies rows of a multiple of 256 bytes).
    row: u32,
    texture: wgpu::Texture,
}

impl PartialEq for Strip {
    fn eq(&self, other: &Strip) -> bool {
        (self.x, self.y, self.w, self.h, self.number) == (other.x, other.y, other.w, other.h, other.number)
    }
}

/// The strips made so far.
static STRIPS: AtomicU64 = AtomicU64::new(0);

impl Strip {
    /// `rgba` (`w` x `h` texels, row by row) at `x`, `y`, put on the card here, on the caller's thread: written into a
    /// new buffer of the card's, with a texture of its size made unless `before` (the strip this one follows) has one.
    /// None for an empty strip or texels of another count.
    pub fn new(device: &wgpu::Device, [x, y, w, h]: [u32; 4], rgba: &[u8], before: Option<&Strip>) -> Option<Strip> {
        if w == 0 || h == 0 || rgba.len() != (w * h * 4) as usize {
            return None;
        }
        let (bytes, row) = ((w * 4) as usize, (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT));
        let texels = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readout"),
            size: u64::from(row) * u64::from(h),
            usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        {
            let mut mapped = texels.slice(..).get_mapped_range_mut();
            for (to, from) in mapped.chunks_exact_mut(row as usize).zip(rgba.chunks_exact(bytes)) {
                to[..bytes].copy_from_slice(from);
            }
        }
        texels.unmap();
        let texture = match before {
            Some(b) if (b.w, b.h) == (w, h) => b.texture.clone(),
            _ => texture_of(device, w, h),
        };
        Some(Strip { x, y, w, h, number: STRIPS.fetch_add(1, Ordering::Relaxed), texels, row, texture })
    }

    /// The copy of its texels into its texture, in `encoder`.
    fn copy(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo { buffer: &self.texels, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.row), rows_per_image: Some(self.h) } },
            wgpu::TexelCopyTextureInfo { texture: &self.texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 },
        );
    }
}

/// The readout's texture as drawn: the group that reads it, and the strip last copied into it.
struct ReadoutMade {
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
    copied: Option<u64>,
}

struct Made {
    texture: wgpu::Texture,
    group: wgpu::BindGroup,
    /// What it was made from.
    from: Overlay,
}

pub(crate) struct Overlays {
    layout: wgpu::BindGroupLayout,
    module: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    place: wgpu::Buffer,
    set: Option<Overlay>,
    made: Option<Made>,
    /// The readout: its place, the one set, its texture, and its program for the shown pass (the output with a second
    /// picture beside it, left as it is); in the final pass the note's own program draws it.
    readout_place: wgpu::Buffer,
    readout_set: Option<Strip>,
    readout_made: Option<ReadoutMade>,
    beside: HashMap<(wgpu::TextureFormat, wgpu::TextureFormat), wgpu::RenderPipeline>,
    /// The readout is drawn in this picture's last pass (`readout_ready`); where its place was last written for (its
    /// top left, the output's size).
    readout_now: bool,
    readout_placed: Option<([u32; 2], [u32; 2])>,
}

/// One picture laid over another, its opacity already in its colours.
const OVER: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
    alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
};

/// Whether an output of `format` takes light (a floating-point or an sRGB one) or the screen's values as they are.
fn in_light(format: wgpu::TextureFormat) -> bool {
    format.is_srgb() || matches!(format, wgpu::TextureFormat::Rgba16Float | wgpu::TextureFormat::Rgba32Float)
}

/// A texture for a small picture of `w` x `h` texels.
fn texture_of(device: &wgpu::Device, w: u32, h: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("overlay"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

/// The group that reads `texture` at `place`.
fn group_of(gpu: &Gpu, layout: &wgpu::BindGroupLayout, place: &wgpu::Buffer, texture: &wgpu::Texture) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("overlay"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())) },
            wgpu::BindGroupEntry { binding: 1, resource: place.as_entire_binding() },
        ],
    })
}

/// `set`'s place in an output `size` large, as the program reads it.
fn place_bytes(set: &Strip, size: [u32; 2]) -> Vec<u8> {
    let numbers = [set.x as f32, set.y as f32, set.w as f32, set.h as f32, size[0] as f32, size[1] as f32, 0.0, 0.0];
    numbers.iter().flat_map(|v| v.to_le_bytes()).collect()
}

impl Overlays {
    pub(crate) fn new(gpu: &Gpu) -> Overlays {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("overlay"),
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
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("overlay"), source: wgpu::ShaderSource::Wgsl(include_str!("overlay.wgsl").into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("overlay"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let place = device.create_buffer(&wgpu::BufferDescriptor { label: Some("overlay: place"), size: 32, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let readout_place = device.create_buffer(&wgpu::BufferDescriptor { label: Some("readout: place"), size: 32, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        Overlays { layout, module, pipeline_layout, pipelines: HashMap::new(), place, set: None, made: None, readout_place, readout_set: None, readout_made: None, beside: HashMap::new(), readout_now: false, readout_placed: None }
    }

    /// Whether it is another than the one set.
    pub(crate) fn set(&mut self, overlay: Option<Overlay>) -> bool {
        let other = self.set != overlay;
        self.set = overlay;
        other
    }

    /// Its program for an output of `format`, made once (before play: renderer `prepare`, so the note shown in play
    /// makes nothing).
    pub(crate) fn make(&mut self, gpu: &Gpu, format: wgpu::TextureFormat) {
        if !self.pipelines.contains_key(&format) {
            let in_light = in_light(format);
            let over = OVER;
            let made = pipeline(
                gpu,
                "overlay",
                PipelineParts {
                    module: &self.module,
                    layout: &self.pipeline_layout,
                    vertex: "vs_overlay",
                    buffers: &[],
                    fragment: Some("fs_overlay"),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: Some(over), write_mask: wgpu::ColorWrites::ALL })],
                    depth: None,
                    constants: if in_light { &[] } else { &[("IN_LIGHT", 0.0)] },
                    whole: false,
                },
            );
            self.pipelines.insert(format, made);
        }
    }

    /// Whether the readout is another than the one set.
    pub(crate) fn set_readout(&mut self, readout: Option<Strip>) -> bool {
        let other = self.readout_set != readout;
        self.readout_set = readout;
        other
    }

    /// The readout's program for the shown pass on an output of `format` with a picture of `beside` beside it (which
    /// the readout leaves as it is), made once with the note's (before play); the final pass's is the note's own.
    pub(crate) fn make_beside(&mut self, gpu: &Gpu, format: wgpu::TextureFormat, beside: wgpu::TextureFormat) {
        if !self.beside.contains_key(&(format, beside)) {
            let made = pipeline(
                gpu,
                "readout",
                PipelineParts {
                    module: &self.module,
                    layout: &self.pipeline_layout,
                    vertex: "vs_overlay",
                    buffers: &[],
                    fragment: Some("fs_overlay_beside"),
                    targets: &[
                        Some(wgpu::ColorTargetState { format, blend: Some(OVER), write_mask: wgpu::ColorWrites::ALL }),
                        Some(wgpu::ColorTargetState { format: beside, blend: None, write_mask: wgpu::ColorWrites::empty() }),
                    ],
                    depth: None,
                    constants: if in_light(format) { &[] } else { &[("IN_LIGHT", 0.0)] },
                    whole: false,
                },
            );
            self.beside.insert((format, beside), made);
        }
    }

    /// Before a picture's passes: whether the readout is drawn in its last one (`draw_readout`), into an output `size`
    /// large. A strip not drawn before is copied into its texture by a command in `encoder` (its texels are on the card
    /// already: nothing of it is written here); a texture not drawn before (the strip's size changed) is given its
    /// group; its place written when it moved. With none set, or on a check's other drawings (`on` false), nothing.
    /// (Its programs for an output of `format`, beside a picture of `beside`, are made here only where they were not
    /// made ahead: the window makes them before its first picture.)
    pub(crate) fn readout_ready(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, size: [u32; 2], format: wgpu::TextureFormat, beside: wgpu::TextureFormat, on: bool) -> bool {
        self.readout_now = false;
        let Some(set) = self.readout_set.clone().filter(|_| on) else { return false };
        self.make(gpu, format);
        self.make_beside(gpu, format, beside);
        let placed = ([set.x, set.y], size);
        if self.readout_made.as_ref().is_none_or(|made| made.texture != set.texture) {
            let group = group_of(gpu, &self.layout, &self.readout_place, &set.texture);
            self.readout_made = Some(ReadoutMade { texture: set.texture.clone(), group, copied: None });
            self.readout_placed = None;
        }
        let made = self.readout_made.as_mut().expect("just made");
        if made.copied != Some(set.number) {
            set.copy(encoder);
            made.copied = Some(set.number);
        }
        if self.readout_placed != Some(placed) {
            gpu.queue.write_buffer(&self.readout_place, 0, &place_bytes(&set, size));
            self.readout_placed = Some(placed);
        }
        self.readout_now = true;
        true
    }

    /// The readout drawn at the end of `pass`, the one that writes the output (`format`, `size` large; `beside`: the
    /// format of the picture written beside it in the shown pass): over what the pass drew there. Its draws: none
    /// unless `readout_ready` said so.
    pub(crate) fn draw_readout(&self, pass: &mut wgpu::RenderPass<'_>, format: wgpu::TextureFormat, beside: Option<wgpu::TextureFormat>, size: [u32; 2]) -> u32 {
        let Some(made) = self.readout_made.as_ref().filter(|_| self.readout_now) else { return 0 };
        let pipeline = match beside {
            Some(beside) => self.beside.get(&(format, beside)),
            None => self.pipelines.get(&format),
        };
        let Some(pipeline) = pipeline else { return 0 };
        pass.set_scissor_rect(0, 0, size[0], size[1]);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &made.group, &[]);
        pass.draw(0..6, 0..1);
        1
    }

    /// The overlay laid over `view` (the output's, `format`, `size` large) by a pass of its own; its draws.
    pub(crate) fn pass(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, format: wgpu::TextureFormat, size: [u32; 2]) -> u32 {
        let Some(set) = self.set.clone().filter(|o| o.w > 0 && o.h > 0 && o.rgba.len() == (o.w * o.h * 4) as usize) else { return 0 };
        if self.made.as_ref().is_none_or(|m| m.from != set) {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("overlay"),
                size: wgpu::Extent3d { width: set.w, height: set.h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &set.rgba,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(set.w * 4), rows_per_image: Some(set.h) },
                wgpu::Extent3d { width: set.w, height: set.h, depth_or_array_layers: 1 },
            );
            let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("overlay"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())) },
                    wgpu::BindGroupEntry { binding: 1, resource: self.place.as_entire_binding() },
                ],
            });
            self.made = Some(Made { texture, group, from: set.clone() });
        }
        let _ = &self.made.as_ref().expect("just made").texture;
        let numbers = [set.x as f32, set.y as f32, set.w as f32, set.h as f32, size[0] as f32, size[1] as f32, 0.0, 0.0];
        let bytes: Vec<u8> = numbers.iter().flat_map(|v| v.to_le_bytes()).collect();
        gpu.queue.write_buffer(&self.place, 0, &bytes);
        self.make(gpu, format);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("overlay"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.pipelines[&format]);
        pass.set_bind_group(0, &self.made.as_ref().expect("just made").group, &[]);
        pass.draw(0..6, 0..1);
        1
    }
}
