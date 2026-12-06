// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The effects' area (the Graphics page's Effects row on Full Color, the owner's word Nov 16: "features from Version 1
//! come over completely"; docs/notes/look-and-effects.md). Version 1's "+ Effects" Colour look (reference/v1/frontend/
//! src/looks.rs `apply`): the game's own pixels where one of its light layers changed the picture (the flashlight's
//! flare, the lighter's flame, fire, gunfire...: `scene::Item::light`, `scene::Look::light`), grown 3 of them each
//! way, the edges repeated, show the original's whole pixel (Original Dither) or Full Color (Effects Full Color), never
//! the jitter; the rest of the picture is the Color Look's.
//!
//! With `Effects::Fine` or `Effects::Large` the light layers are written as the original writes them in the Color
//! Look's own picture (gpu::picture `EFFECTS_FINE`, `EFFECTS_ORIGINAL`), and the same area is only marked in that picture
//! (`EffectsArea::mark`; the owner, Nov 22: "change the colors underneath it in order to match the original, it's like
//! a trick... with the least amount of cost"): the grade, which reads every pixel of the picture anyway, reads the area
//! too and gives its pixels the original's dots (output.wgsl `fs_grade`, `EffectsArea::grade_group`). Nothing is drawn
//! a second time. The marks are then made in the scene's own pass, in its stencil, and gathered from there (renderer
//! `Renderer::layers_marks`; docs/notes/marks-scene.md).
//!
//! Drawn natively, by that rule: the scene is drawn as always (the Color Look's picture); where the frame has a light
//! layer, the same scene is drawn again into the area's picture with its own view (scene.wgsl `laid`: every write the
//! game dithers in Full Color, or as the console's own value), and the light layers' draws mark the pixels they write
//! something to, after the whole scene's depth (scene.wgsl `fs_area_mark`). The marks are gathered to the game's own
//! pixels, grown, and the area's picture laid over the Color Look's there (area.wgsl). A frame with no light layer, or
//! a picture whose area looks as the rest (Full Color, Effects Full Color), draws nothing more.
//!
//! The scene is drawn again on the area alone (Nov 22, the owner: "When I go and fight against Sybil... the game runs
//! slower there"): only the area's pixels of that picture are ever laid, so the area is gathered and grown first and
//! every other pixel of the game's screen is kept out of the drawing (`EffectsArea::gather`: its depth set nearest
//! there, so no draw passes; on the area the depth is as cleared, so every pixel laid is drawn as before). A light layer
//! is in nearly every picture where the flashlight is on (its flare's halo, hidden or not), so the whole scene used to
//! be drawn twice there, whatever the area's size.

use crate::camera::Area;
use crate::device::Gpu;
use crate::renderer::{MARK_FORMAT, SCENE_FORMAT};

/// How many of the game's pixels the area grows each way (Version 1's `EFFECT_GROW`).
pub(crate) const REACH: f32 = 3.0;

/// The area's own picture, depth and marks (as the scene's): the scene drawn again.
pub(crate) struct Again {
    /// (Its picture, as a check reads it: `Renderer::area_texture`.)
    pub(crate) scene_texture: wgpu::Texture,
    pub(crate) scene: wgpu::TextureView,
    pub(crate) depth: wgpu::TextureView,
    pub(crate) mark: wgpu::TextureView,
}

/// The pictures the area needs at the output's size: the light layers' marks, and the game's pixels marked and grown;
/// then the scene drawn again (`Again`: Effects Full Color and Original Dither), or nothing more (`Effects::Fine`,
/// `Effects::Large`: the area is marked in the scene's own picture). Their groups are made with them, once: they name
/// the same pictures every frame.
pub(crate) struct Pictures {
    pub(crate) size: [u32; 2],
    pub(crate) again: Option<Again>,
    pub(crate) marks: wgpu::TextureView,
    grid_size: [u32; 2],
    grid: wgpu::TextureView,
    grown: wgpu::TextureView,
    /// The marks read to gather them (`fs_grid`), the gathered read to grow them (`fs_grow`), the grown read to keep
    /// the rest out (`fs_keep_out`), the grown with the area's picture read to lay it (`fs_lay`; with `again` only),
    /// and the grown as the grade reads it.
    marks_read: wgpu::BindGroup,
    grid_read: wgpu::BindGroup,
    grown_read: wgpu::BindGroup,
    lay_read: Option<wgpu::BindGroup>,
    grade_read: wgpu::BindGroup,
}

pub(crate) struct EffectsArea {
    layout: wgpu::BindGroupLayout,
    grid: wgpu::RenderPipeline,
    /// `grid` from the marks made in the scene's own pass, the scene's stencil's (area.wgsl `fs_grid_stencil`), and the
    /// layout of what it reads (`stencil_group`).
    grid_stencil: wgpu::RenderPipeline,
    stencil_layout: wgpu::BindGroupLayout,
    grow: wgpu::RenderPipeline,
    lay: wgpu::RenderPipeline,
    /// The pixels outside the area kept out of the area's drawing: their depth set nearest.
    keep_out: wgpu::RenderPipeline,
    numbers: wgpu::Buffer,
    /// The area as the grade reads it (output.wgsl `fs_grade`'s group 1: the grown area, the numbers).
    pub(crate) grade_layout: wgpu::BindGroupLayout,
    /// What the grade reads on a picture with no area marked: one game pixel, not in the area, with the numbers.
    grade_none: wgpu::BindGroup,
    /// The numbers last written to the card (they change only with the picture's size): written again only when they
    /// change.
    written: std::cell::Cell<Option<[u8; 32]>>,
    pub(crate) pictures: Option<Pictures>,
}

impl EffectsArea {
    pub(crate) fn new(gpu: &Gpu, depth_format: wgpu::TextureFormat) -> EffectsArea {
        let device = &gpu.device;
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: fragment, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("effects' area"),
            entries: &[entry(0, texture), entry(1, uniform), entry(2, texture)],
        });
        let grade_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("effects' area: the grade's"),
            entries: &[entry(2, texture), entry(3, uniform)],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("effects' area"), source: wgpu::ShaderSource::Wgsl(include_str!("area.wgsl").into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("effects' area"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let stencil = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Uint, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let stencil_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("effects' area: the scene's stencil"),
            entries: &[entry(1, uniform), entry(3, stencil)],
        });
        let stencil_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("effects' area: the scene's stencil"), bind_group_layouts: &[&stencil_layout], push_constant_ranges: &[] });
        let made_by = |entry: &str, format: wgpu::TextureFormat, layout: &wgpu::PipelineLayout| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("effects' area"),
                layout: Some(layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_whole"), buffers: &[], compilation_options: Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };
        let made = |entry: &str, format: wgpu::TextureFormat| made_by(entry, format, &pipeline_layout);
        // (Only the area's depth written, whatever was there: no picture.)
        let keep_out = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("effects' area: kept out"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_whole"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs_keep_out"), targets: &[], compilation_options: Default::default() }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let numbers = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("effects' area: numbers"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // (A new texture is all 0s: nothing marked.)
        let none = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("effects' area: none"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: MARK_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let grade_none = grade_group(gpu, &grade_layout, &none, &numbers);
        EffectsArea {
            grid: made("fs_grid", MARK_FORMAT),
            grid_stencil: made_by("fs_grid_stencil", MARK_FORMAT, &stencil_pipeline_layout),
            stencil_layout,
            grow: made("fs_grow", MARK_FORMAT),
            lay: made("fs_lay", SCENE_FORMAT),
            keep_out,
            layout,
            numbers,
            grade_layout,
            grade_none,
            written: std::cell::Cell::new(None),
            pictures: None,
        }
    }

    /// The pictures made for an output of `size` and a game screen of `area` (the game's pixels `per` to a picture's
    /// pixel down, `wide` times that across), where they are not: with the scene drawn again, or (`dots`: the
    /// area only marked) without.
    pub(crate) fn make(&mut self, gpu: &Gpu, size: [u32; 2], area: Area, per: f32, wide: f32, depth_format: wgpu::TextureFormat, dots: bool) {
        let grid_size = [((area.width * per * wide).ceil() as u32).max(1), ((area.height * per).ceil() as u32).max(1)];
        if self.pictures.as_ref().is_some_and(|p| p.size == size && p.grid_size == grid_size && p.again.is_none() == dots) {
            return;
        }
        let made = |label: &str, size: [u32; 2], format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let texture = |label: &str, size: [u32; 2], format: wgpu::TextureFormat, usage: wgpu::TextureUsages| made(label, size, format, usage).create_view(&Default::default());
        let drawn_and_read = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let again = (!dots).then(|| {
            let scene_texture = made("effects' area: picture", size, SCENE_FORMAT, drawn_and_read | wgpu::TextureUsages::COPY_SRC);
            Again {
                scene: scene_texture.create_view(&Default::default()),
                scene_texture,
                depth: texture("effects' area: depth", size, depth_format, wgpu::TextureUsages::RENDER_ATTACHMENT),
                mark: texture("effects' area: marks", size, MARK_FORMAT, drawn_and_read),
            }
        });
        let marks = texture("effects' area: the light layers' marks", size, MARK_FORMAT, drawn_and_read);
        let grid = texture("effects' area: the game's pixels", grid_size, MARK_FORMAT, drawn_and_read);
        let grown = texture("effects' area: grown", grid_size, MARK_FORMAT, drawn_and_read);
        self.pictures = Some(Pictures {
            size,
            marks_read: self.group(gpu, [&marks, &marks]),
            grid_read: self.group(gpu, [&grid, &grid]),
            grown_read: self.group(gpu, [&grown, &grown]),
            lay_read: again.as_ref().map(|a| self.group(gpu, [&grown, &a.scene])),
            grade_read: grade_group(gpu, &self.grade_layout, &grown, &self.numbers),
            again,
            marks,
            grid_size,
            grid,
            grown,
        });
    }

    /// Before the scene is drawn again: the light layers' marks gathered to the game's pixels and grown (the area), and
    /// the area's depth cleared to `cleared` (as the scene's drawing clears it) but set nearest on every other pixel of
    /// the game's screen, so nothing is drawn again there (the drawing then keeps that depth: `Start::depth_laid`).
    /// Three draws. (`within`: as `mark`'s.)
    pub(crate) fn gather(&self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, area: Area, per: f32, wide: f32, cleared: f32, within: Option<[u32; 4]>) -> u32 {
        let Some((p, again)) = self.pictures.as_ref().and_then(|p| p.again.as_ref().map(|a| (p, a))) else { return 0 };
        self.numbers(gpu, area, per, wide, REACH);
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        let cells = within.map(|w| cells(p.grid_size, area, per, wide, w));
        self.run(encoder, &p.grid, clear, &self.grid, &p.marks_read, None, cells);
        self.run(encoder, &p.grown, clear, &self.grow, &p.grid_read, None, cells);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("effects' area: kept out"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &again.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(cleared), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_viewport(area.x, area.y, area.width, area.height, 0.0, 1.0);
        pass.set_pipeline(&self.keep_out);
        pass.set_bind_group(0, &p.grown_read, &[]);
        pass.draw(0..3, 0..1);
        3
    }

    /// The area's picture (the scene drawn again on the area) laid over the scene (`scene`, the Color Look's) there,
    /// after `gather`. One draw.
    pub(crate) fn lay(&self, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::TextureView, area: Area) -> u32 {
        let Some(group) = self.pictures.as_ref().and_then(|p| p.lay_read.as_ref()) else { return 0 };
        self.run(encoder, scene, wgpu::LoadOp::Load, &self.lay, group, Some(area), None);
        1
    }

    /// The light layers' marks gathered to the game's pixels and grown: the area the grade reads (`grade_group`,
    /// output.wgsl `fs_grade`), which gives its pixels the original's dots. Two draws.
    ///
    /// `within`: the picture's pixels the light layers' marks and the area grown from them lie in (from x, y up to x, y;
    /// renderer `LayersAt`; none: anywhere). Only the game's pixels there are gathered and grown: the rest stay as
    /// cleared, not marked, which is what both write of a game's pixel with no mark in reach.
    ///
    /// `stencil`: the marks are those made in the scene's own pass, the scene's stencil's (`stencil_group`; renderer
    /// `Renderer::layers_marks`); none: the picture of marks'.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn mark(&self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, area: Area, per: f32, wide: f32, within: Option<[u32; 4]>, stencil: Option<&wgpu::BindGroup>) -> u32 {
        let Some(p) = self.pictures.as_ref().filter(|p| p.again.is_none()) else { return 0 };
        self.numbers(gpu, area, per, wide, REACH);
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        let cells = within.map(|w| cells(p.grid_size, area, per, wide, w));
        let (grid, marks) = stencil.map_or((&self.grid, &p.marks_read), |s| (&self.grid_stencil, s));
        self.run(encoder, &p.grid, clear, grid, marks, None, cells);
        self.run(encoder, &p.grown, clear, &self.grow, &p.grid_read, None, cells);
        2
    }

    /// The area as the grade reads it (`grade_layout`): with `dots` (the frame's area marked: `mark`) the grown area,
    /// else none.
    pub(crate) fn grade_group(&self, dots: bool) -> &wgpu::BindGroup {
        self.pictures.as_ref().filter(|p| dots && p.again.is_none()).map_or(&self.grade_none, |p| &p.grade_read)
    }

    /// The numbers written to the card where they changed since they were last written (the same bytes every frame of
    /// one picture size: a write each frame made and let go a buffer of the card's each time).
    fn numbers(&self, gpu: &Gpu, area: Area, per: f32, wide: f32, reach: f32) {
        let mut numbers = [0u8; 32];
        for (to, v) in numbers.chunks_exact_mut(4).zip([area.x, area.y, per, reach, wide, 0.0, area.width, area.height]) {
            to.copy_from_slice(&v.to_le_bytes());
        }
        if self.written.get() != Some(numbers) {
            gpu.queue.write_buffer(&self.numbers, 0, &numbers);
            self.written.set(Some(numbers));
        }
    }

    /// One draw of the whole of `into` (or of `viewport` in it) by `pipeline`, reading `sources` (the shader's `source`
    /// and `area_picture`); with `only` (x, y, width, height), of those pixels of `into` alone (of no pixel: no draw).
    #[allow(clippy::too_many_arguments)]
    fn run(&self, encoder: &mut wgpu::CommandEncoder, into: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>, pipeline: &wgpu::RenderPipeline, group: &wgpu::BindGroup, viewport: Option<Area>, only: Option<[u32; 4]>) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("effects' area"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: into, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        if let Some(a) = viewport {
            pass.set_viewport(a.x, a.y, a.width, a.height, 0.0, 1.0);
        }
        if let Some([x, y, width, height]) = only {
            if width == 0 || height == 0 {
                return;
            }
            pass.set_scissor_rect(x, y, width, height);
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// The shader's `source` and `area_picture`, with the numbers (made with the pictures).
    /// What `mark` reads of the marks made in the scene's own pass: the scene's `stencil` (its depth's, the stencil
    /// alone), with the numbers.
    pub(crate) fn stencil_group(&self, gpu: &Gpu, stencil: &wgpu::TextureView) -> wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("effects' area: the scene's stencil"),
            layout: &self.stencil_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 1, resource: self.numbers.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(stencil) },
            ],
        })
    }

    fn group(&self, gpu: &Gpu, sources: [&wgpu::TextureView; 2]) -> wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("effects' area"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(sources[0]) },
                wgpu::BindGroupEntry { binding: 1, resource: self.numbers.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(sources[1]) },
            ],
        })
    }
}

/// The game's pixels (of the `grid_size` gathered: area.wgsl `game_pixel`) the picture's pixels `within` (from x, y up
/// to x, y) lie in, as (x, y, width, height).
fn cells(grid_size: [u32; 2], area: Area, per: f32, wide: f32, within: [u32; 4]) -> [u32; 4] {
    let low = |p: u32, start: f32, per: f32, most: u32| (((p as f32 - start) * per).floor().max(0.0) as u32).min(most);
    let high = |p: u32, start: f32, per: f32, most: u32| (((p as f32 - start) * per).ceil().max(0.0) as u32).min(most);
    let (x0, y0) = (low(within[0], area.x, per * wide, grid_size[0]), low(within[1], area.y, per, grid_size[1]));
    let (x1, y1) = (high(within[2], area.x, per * wide, grid_size[0]), high(within[3], area.y, per, grid_size[1]));
    [x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0)]
}

/// The area as the grade reads it: `grown` (or the one pixel not in the area) with the numbers.
fn grade_group(gpu: &Gpu, layout: &wgpu::BindGroupLayout, grown: &wgpu::TextureView, numbers: &wgpu::Buffer) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("effects' area: the grade's"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(grown) },
            wgpu::BindGroupEntry { binding: 3, resource: numbers.as_entire_binding() },
        ],
    })
}
