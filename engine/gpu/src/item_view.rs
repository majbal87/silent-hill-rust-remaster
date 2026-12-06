// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The item view (rules-track E3, `engine::scene::ItemView`): what the game shows in a 3D view of its own (the item
//! picked up turning before the camera, the inventory's ring and equipped weapon), drawn with its own camera, lights
//! and depth into a picture of its own, then laid by the canvas between the 2D layers (`canvas::Source::View`).
//!
//! The picture is the scene's size (the output's), so the item view is drawn as finely as the world. Its framing is
//! the 2D's and the scene's: drawn into the game's screen in whole pixels (`camera::fitted`) with the scene's lens, so
//! the things stand where the game put them among its 2D, to the pixel at every window size, and nothing of them
//! shows outside the screen (the game drew them in its one picture with the 2D).
//!
//! Each part of a shown thing is drawn as the game draws a lit model (item.wgsl): its solid texels first, writing the
//! depth; then, for a thing whose see-through texels blend (the game's choice per thing, or its shape's own), those
//! texels with their blend, tested against the depth, never writing it. The picture holds each colour weighted by how
//! much of the pixel it covers, so the canvas lays it over what is behind in one step (averaged texels half and half
//! with it, added and subtracted ones added to and taken from it).
//!
//! Fixed numbers, who decided them: none of the game's here (its camera, lights, ambient light and layer come in the
//! hand-over). Ours: the picture's 16-bit floating-point colour and 32-bit depth (as the scene's), the depth reversed
//! with the scene's near plane (`camera::NEAR`).

use engine::scene::{Blend, ItemView};

use crate::camera::{self, Area, Lens};
use crate::canvas;
use crate::device::Gpu;
use crate::renderer::{self, Belt, Grow, PipelineParts};
use crate::resources::{self, MeshId, PictureId, Resources};

/// The picture's colour and depth.
const COLOUR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The bytes of the view's record (item.wgsl `View`) and of one draw's (`Record`); a light's are 32 (`Light`).
const VIEW_BYTES: u64 = 128;
const RECORD_BYTES: usize = 80;

/// Which texels a draw draws (item.wgsl `info.y`).
const ALL: u32 = 0;
const SOLID: u32 = 1;
const SEE_THROUGH: u32 = 2;

/// A record's `info.w`: it has a picture; the game dithers it.
const PICTURED: u32 = 1;
const DITHERED: u32 = 2;

/// One part of a shown thing drawn: its mesh's indices, its texels, its record and its blend (`canvas::blend_code`;
/// 0 the solid texels).
struct Draw {
    mesh: MeshId,
    first: u32,
    count: u32,
    picture: Option<PictureId>,
    record: u32,
    blend: u32,
}

/// The item view's picture and depth at one size, and the group the canvas reads the picture by.
struct Target {
    size: [u32; 2],
    colour: wgpu::TextureView,
    depth: wgpu::TextureView,
    group: wgpu::BindGroup,
}

pub(crate) struct ItemViews {
    layout: wgpu::BindGroupLayout,
    /// By blend code: 0 the solid texels, then add, subtract, average, add a quarter.
    pipelines: [wgpu::RenderPipeline; 5],
    view: wgpu::Buffer,
    records: Grow,
    lights: Grow,
    group: Option<wgpu::BindGroup>,
    target: Option<Target>,
    /// The game's screen in the picture, where this frame's view is drawn.
    area: Area,
    /// This frame's draws: the solid texels' first, then the see-through texels'.
    draws: Vec<Draw>,
    records_bytes: Vec<u8>,
    lights_bytes: Vec<u8>,
}

impl ItemViews {
    pub(crate) fn new(gpu: &Gpu, resources: &Resources) -> ItemViews {
        let device = &gpu.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("item view"),
            source: wgpu::ShaderSource::Wgsl(concat!(include_str!("item.wgsl"), include_str!("facing.wgsl")).into()),
        });
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let buffer = |ty| wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: both, ty, count: None };
        let storage = wgpu::BufferBindingType::Storage { read_only: true };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("item view"),
            entries: &[entry(0, buffer(wgpu::BufferBindingType::Uniform)), entry(1, buffer(storage)), entry(2, buffer(storage))],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("item view"),
            bind_group_layouts: &[&layout, &resources.picture_layout, &resources.face_layout],
            push_constant_ranges: &[],
        });
        let corners = [wgpu::VertexBufferLayout {
            array_stride: resources::CORNER_BYTES,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &resources::CORNER_ATTRIBUTES,
        }];
        // The colour weighted by its cover laid over what is there; the cover taken from what still shows.
        let cover = Some(wgpu::BlendState { color: renderer::COVER, alpha: renderer::COVER });
        let summed = |colour| Some(wgpu::BlendState { color: colour, alpha: renderer::KEEP });
        let pipelines = std::array::from_fn(|code| {
            let (blend, write) = match code {
                0 => (None, true),
                2 => (summed(renderer::SUBTRACT), false),
                3 => (cover, false),
                _ => (summed(renderer::ADD), false),
            };
            renderer::pipeline(
                gpu,
                "item view",
                PipelineParts {
                    module: &module,
                    layout: &pipeline_layout,
                    vertex: "vs_item",
                    buffers: &corners,
                    fragment: Some("fs_item"),
                    targets: &[renderer::target(COLOUR_FORMAT, blend, true)],
                    depth: renderer::depth(DEPTH_FORMAT, write, wgpu::CompareFunction::Greater, renderer::NO_MARK),
                    constants: &[],
                    whole: false,
                },
            )
        });
        let view = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("item view"),
            size: VIEW_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let usage = wgpu::BufferUsages::STORAGE;
        ItemViews {
            layout,
            pipelines,
            view,
            records: Grow::new(gpu, "item view's records", usage),
            lights: Grow::new(gpu, "item view's lights", usage),
            group: None,
            target: None,
            area: Area { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
            draws: Vec::new(),
            records_bytes: Vec::new(),
            lights_bytes: Vec::new(),
        }
    }

    /// The group the canvas reads the picture by (none before a picture is made).
    pub(crate) fn picture_group(&self) -> Option<&wgpu::BindGroup> {
        self.target.as_ref().map(|t| &t.group)
    }

    /// `view` made ready to draw into a picture `size` pixels, in its `area` (the game's screen, `camera::fitted`):
    /// the picture made at that size, the view's record, each part's record and the lights written through `belt`.
    /// The meshes and pictures not in yet are asked for and left out, each told in `left` (by what and why). Whether
    /// there is anything to draw (the camera sets a view and the area is not empty). `steady`: Steady 3D's numbers
    /// (gpu::picture `steady_numbers`; the things shown are still things).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare(
        &mut self,
        gpu: &Gpu,
        resources: &mut Resources,
        belt: &mut Belt<'_>,
        view: &ItemView,
        size: [u32; 2],
        area: Area,
        jitter: crate::picture::JitterNumbers,
        steady: [f32; 4],
        left: &mut Vec<(renderer::Named, renderer::Why)>,
    ) -> bool {
        self.draws.clear();
        let lens = camera::lens(&view.camera, area.width, area.height);
        let (Some(rows), Some(lens), true) = (camera::world_to_view(&view.camera), lens, size[0] > 0 && size[1] > 0) else {
            return false;
        };
        self.area = area;
        self.make_target(gpu, resources, size);
        let mut bytes = Vec::with_capacity(VIEW_BYTES as usize);
        let Lens { fx, fy, near } = lens;
        let own = [fx, fy, near, 0.0, view.ambient, jitter[0], jitter[1], jitter[2], jitter[4], jitter[5], jitter[7], jitter[3], jitter[8], jitter[9], jitter[10], jitter[11]];
        for v in rows.iter().flatten().chain(&own).chain(&[steady[0], steady[1], steady[2], 0.0]) {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        belt.write(gpu, &self.view, &bytes);

        self.records_bytes.clear();
        self.lights_bytes.clear();
        let mut see_through = Vec::new();
        let mut light_count = 0u32;
        let drawn_as: Vec<(PictureId, PictureId)> =
            view.drawn_as.iter().map(|(from, to)| (resources.picture_id(from.as_str(), false), resources.picture_id(to.as_str(), true))).collect();
        for shown in &view.shown {
            let id = resources.mesh_id(shown.mesh.as_str(), true);
            let named = |part: u32, picture: Option<PictureId>| renderer::Named { thing: renderer::Thing::Item, id: shown.id.0, mesh: Some(id), part, picture };
            let Some(mesh) = resources.mesh(id) else {
                left.push((named(0, None), if resources.no_mesh(id) { renderer::Why::NoMesh } else { renderer::Why::MeshNotIn }));
                continue;
            };
            let first_light = light_count;
            for l in &shown.lights {
                for v in l.direction.iter().chain(&[0.0]).chain(&l.colour).chain(&[0.0]) {
                    self.lights_bytes.extend_from_slice(&v.to_le_bytes());
                }
                light_count += 1;
            }
            for (i, part) in mesh.parts.iter().enumerate() {
                let Some(material) = mesh.materials.get(part.material as usize) else { continue };
                let picture = material.picture.map(|p| drawn_as.iter().find(|(from, _)| *from == p).map_or(p, |&(_, to)| to));
                if let Some(p) = picture.filter(|&p| resources.picture(p).is_none()) {
                    left.push((named(i as u32, Some(p)), if resources.no_picture(p) { renderer::Why::NoPicture } else { renderer::Why::PictureNotIn }));
                    continue;
                }
                // Its see-through texels blend when the thing is drawn see-through or its shape is: with the shape's
                // own blend (the average where the shape names none: the disc's item pages all name it).
                let blends = shown.see_through || material.see_through;
                let blend = match material.blend {
                    Blend::Opaque => Blend::Average,
                    b => b,
                };
                let flags = if picture.is_some() { PICTURED } else { 0 } | if material.dither { DITHERED } else { 0 };
                let mut record = |which: u32, blend: Blend| {
                    let r = (self.records_bytes.len() / RECORD_BYTES) as u32;
                    let w = &shown.world;
                    for row in 0..3 {
                        let m = w.rotation[row];
                        for v in [m[0], m[1], m[2], w.translation[row]] {
                            self.records_bytes.extend_from_slice(&v.to_le_bytes());
                        }
                    }
                    let info = [material.layer, which, canvas::blend_code(blend), flags];
                    let lit = [first_light, shown.lights.len() as u32, 0, 0];
                    for v in info.iter().chain(&lit) {
                        self.records_bytes.extend_from_slice(&v.to_le_bytes());
                    }
                    Draw { mesh: id, first: part.first, count: part.count, picture, record: r, blend: canvas::blend_code(blend) }
                };
                if blends {
                    let solid = record(SOLID, Blend::Opaque);
                    self.draws.push(solid);
                    see_through.push(record(SEE_THROUGH, blend));
                } else {
                    let all = record(ALL, Blend::Opaque);
                    self.draws.push(all);
                }
            }
        }
        self.draws.append(&mut see_through);
        let grown = self.records.write(gpu, belt, &self.records_bytes) | self.lights.write(gpu, belt, &self.lights_bytes);
        if grown || self.group.is_none() {
            self.group = Some(gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("item view"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.view.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: self.records.buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: self.lights.buffer.as_entire_binding() },
                ],
            }));
        }
        true
    }

    /// The picture and depth made at `size` (once per size), and the group the canvas reads the picture by.
    fn make_target(&mut self, gpu: &Gpu, resources: &Resources, size: [u32; 2]) {
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let texture = |label, format, usage| {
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
        let colour = texture("item view", COLOUR_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let depth = texture("item view's depth", DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let read = colour.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("item view's picture"),
            layout: &resources.picture_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&read) }],
        });
        self.target = Some(Target { size, colour: colour.create_view(&Default::default()), depth: depth.create_view(&Default::default()), group });
    }

    /// The item view drawn into its picture, in the game's screen (the whole picture cleared to nothing first). Its
    /// draws.
    pub(crate) fn pass(&self, encoder: &mut wgpu::CommandEncoder, resources: &Resources) -> u32 {
        let (Some(target), Some(group)) = (&self.target, &self.group) else { return 0 };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("item view"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.colour,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        let a = self.area;
        pass.set_viewport(a.x, a.y, a.width, a.height, 0.0, 1.0);
        pass.set_bind_group(0, group, &[]);
        let mut draws = 0;
        for d in &self.draws {
            let Some(mesh) = resources.mesh(d.mesh) else { continue };
            let texels = match d.picture {
                Some(p) => match resources.picture(p) {
                    Some(p) => &p.group,
                    None => continue,
                },
                None => &resources.white_solid.group,
            };
            pass.set_pipeline(&self.pipelines[d.blend as usize]);
            pass.set_bind_group(1, texels, &[]);
            pass.set_vertex_buffer(0, mesh.corners.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(2, &mesh.faces, &[]);
            pass.draw_indexed(d.first..d.first + d.count, 0, d.record..d.record + 1);
            draws += 1;
        }
        draws
    }
}
