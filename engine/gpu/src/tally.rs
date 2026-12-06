// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A check's count of one picture (tools/drawn-check; nothing here is used when the app draws its picture), on the card
//! so a check can run at the player's size at the speed of play: the picture is drawn three times (`Check`), and for
//! each draw (a record's number) the card counts the pixels it is seen on, those where the shaken picture differs from
//! the plain one (undecided), those where the plain picture is not black (lit), and whether it reaches the 3D picture's
//! outermost pixels. Only the counts come back, a few bytes a draw.

use crate::device::Gpu;
use crate::renderer::SCENE_FORMAT;

/// What a draw counts: pixels seen, of them undecided, of them lit, and 1 when it reaches the 3D area's edge.
pub type Counts = [u32; 4];

const SHADER: &str = r#"
@group(0) @binding(0) var names: texture_2d<f32>;
@group(0) @binding(1) var shaken: texture_2d<f32>;
@group(0) @binding(2) var plain: texture_2d<f32>;
@group(0) @binding(3) var<storage, read_write> counts: array<atomic<u32>>;
@group(0) @binding(4) var<uniform> edge: vec4<u32>;

@compute @workgroup_size(8, 8)
fn tally(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(plain);
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    let p = vec2<i32>(id.xy);
    // A pixel's draw: its record's number plus one (scene.wgsl `NAMES`), 0 where nothing opaque was drawn.
    let n = textureLoad(names, p, 0);
    var record = 0u;
    if n.z == 1.0 {
        record = u32(n.x) + 1024u * u32(n.y) + 1u;
    }
    if record >= arrayLength(&counts) / 4u {
        record = 0u;
    }
    let a = textureLoad(plain, p, 0);
    let b = textureLoad(shaken, p, 0);
    atomicAdd(&counts[record * 4u], 1u);
    if any(a.rgb != b.rgb) {
        atomicAdd(&counts[record * 4u + 1u], 1u);
    }
    if any(a.rgb > vec3<f32>(0.0)) {
        atomicAdd(&counts[record * 4u + 2u], 1u);
    }
    if id.x == edge.x || id.y == edge.y || id.x == edge.z || id.y == edge.w {
        atomicOr(&counts[record * 4u + 3u], 1u);
    }
}
"#;

struct Sized {
    size: [u32; 2],
    names: wgpu::Texture,
    shaken: wgpu::Texture,
    plain: wgpu::Texture,
}

pub struct Tally {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    edge: wgpu::Buffer,
    sized: Option<Sized>,
    /// The counts on the card and their read-back, for this many draws (plus "nothing").
    counts: Option<(u32, wgpu::Buffer, wgpu::Buffer)>,
}

impl Tally {
    pub fn new(gpu: &Gpu) -> Tally {
        let device = &gpu.device;
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tally"),
            entries: &[
                texture(0),
                texture(1),
                texture(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("tally"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("tally"), bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("tally"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("tally"),
            compilation_options: Default::default(),
            cache: None,
        });
        let edge = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tally edge"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Tally { layout, pipeline, edge, sized: None, counts: None }
    }

    fn sized(&mut self, gpu: &Gpu, size: [u32; 2], format: wgpu::TextureFormat) -> &Sized {
        if self.sized.as_ref().is_none_or(|s| s.size != size) {
            let texture = |label, format| {
                gpu.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                })
            };
            self.sized = Some(Sized { size, names: texture("tally names", SCENE_FORMAT), shaken: texture("tally shaken", format), plain: texture("tally plain", format) });
        }
        self.sized.as_ref().expect("made")
    }

    /// The names drawing (the renderer's scene picture after a `Check::Names` drawing) kept.
    pub fn keep_names(&mut self, gpu: &Gpu, scene: &wgpu::Texture, out: &wgpu::Texture) {
        let size = [out.width(), out.height()];
        let to = &self.sized(gpu, size, out.format()).names;
        copy(gpu, scene, to);
    }

    /// The shaken drawing (the output after a `Check::Shaken` drawing) kept.
    pub fn keep_shaken(&mut self, gpu: &Gpu, out: &wgpu::Texture) {
        let to = &self.sized(gpu, [out.width(), out.height()], out.format()).shaken;
        copy(gpu, out, to);
    }

    /// The counts of each of `draws` draws (index 0: the pixels nothing opaque was drawn on, then record 0, 1, ...),
    /// from the plain picture `out` and the drawings kept; `edge`: the 3D area's outermost pixels (first x, first y, last
    /// x, last y). Waits for the card.
    pub fn count(&mut self, gpu: &Gpu, out: &wgpu::Texture, draws: u32, edge: [u32; 4]) -> Vec<Counts> {
        let size = [out.width(), out.height()];
        let slots = draws + 1;
        if self.counts.as_ref().is_none_or(|(n, _, _)| *n < slots) {
            let n = slots.next_power_of_two().max(1024);
            let buffer = |label, usage| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: u64::from(n) * 16, usage, mapped_at_creation: false });
            let on_card = buffer("tally counts", wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST);
            let back = buffer("tally back", wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
            self.counts = Some((n, on_card, back));
        }
        let edge_bytes: Vec<u8> = edge.iter().flat_map(|v| v.to_le_bytes()).collect();
        gpu.queue.write_buffer(&self.edge, 0, &edge_bytes);
        let format = out.format();
        let sized = self.sized(gpu, size, format);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(out.as_image_copy(), sized.plain.as_image_copy(), extent(size));
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let (names, shaken, plain) = (view(&sized.names), view(&sized.shaken), view(&sized.plain));
        let (n, on_card, back) = self.counts.as_ref().expect("made");
        let bytes = u64::from(*n) * 16;
        encoder.clear_buffer(on_card, 0, None);
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tally"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&names) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&shaken) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&plain) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: on_card, offset: 0, size: None }) },
                wgpu::BindGroupEntry { binding: 4, resource: self.edge.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("tally"), timestamp_writes: None });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(size[0].div_ceil(8), size[1].div_ceil(8), 1);
        }
        encoder.copy_buffer_to_buffer(on_card, 0, back, 0, bytes);
        gpu.queue.submit([encoder.finish()]);
        let slice = back.slice(..u64::from(slots) * 16);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        gpu.wait();
        let mapped = slice.get_mapped_range();
        let out: Vec<Counts> = mapped
            .chunks_exact(16)
            .map(|c| std::array::from_fn(|i| u32::from_le_bytes([c[i * 4], c[i * 4 + 1], c[i * 4 + 2], c[i * 4 + 3]])))
            .collect();
        drop(mapped);
        back.unmap();
        out
    }
}

impl Tally {
    /// The shaken drawing kept (none before the first), to read back beside the plain picture.
    pub fn shaken(&self) -> Option<&wgpu::Texture> {
        self.sized.as_ref().map(|s| &s.shaken)
    }
}

fn extent(size: [u32; 2]) -> wgpu::Extent3d {
    wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 }
}

fn copy(gpu: &Gpu, from: &wgpu::Texture, to: &wgpu::Texture) {
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_texture(from.as_image_copy(), to.as_image_copy(), extent([to.width(), to.height()]));
    gpu.queue.submit([encoder.finish()]);
}
