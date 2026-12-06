// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The new looks' drawing (engine::looks: lighting per pixel, shadows, grounding; looks.wgsl). With every look off the
//! renderer draws today's picture by today's pipelines and nothing here is made or runs; the flare's one-pixel question
//! is always asked with today's pipelines. The shadows' and the grounding's own pictures, buffers and pipelines are
//! made only when they are on: with the lighting alone (his game's Lighting: Per-pixel) none of them is.
//!
//! The lighting's own behaviour (`Look::light_beam`, `light_rim`, `light_way`: the lamp's beam alone, the pool's rim,
//! the way the flashlight's light is thrown and held (`light_way`); and the bone of the light's bearer the lamp sits on)
//! goes to the shader as numbers (`numbers`), each the game's own by default: nothing of it is another pipeline.
//!
//! With a look on, a mesh's draws (rooms, models, characters) take the looks' pipelines, made from scene.wgsl with
//! looks.wgsl after it, one set per mix of looks (each look a constant of the pipeline); an effect keeps today's.
//! Beside the scene's records each draw has its own (`look_draws`: where its corners' places in the grounding's atlas
//! begin, whether it casts a shadow, which bones of the light's bearer cast).
//!
//! **Shadows** (the frame's point light): a depth picture of the casters seen from the light on the six faces of a cube
//! (the game's light reaches all round near it: its depth term has no direction), drawn before the scene. Every
//! opaque mesh draw casts but a part the game draws flat (a lamp) and the light's bearer's body (his arms and what he
//! holds do: `scene::Light::carried`). A cut-out texel casts nothing.
//!
//! **Grounding**: the rooms' and models' openness baked once (gpu::ground) and read per pixel; the characters' bones
//! (spheres) and the models' boxes darken what is near them at the pixel (`occluders`). For the yardstick, every
//! pixel's nearest opaque surface traced at once (gpu::ground `trace_picture`).
//!
//! **Shadows by the beam** (`looks.shadows.system=beam`, the default): one depth picture of the casters seen along the
//! light's way (`Beam`), out to the fog's reach, each block's nearest and farthest beside it (beam.wgsl), drawn before
//! the scene. A light the bearer carries casts from a point behind and above him (`beam_frame`): his
//! own shadow, his raised hand's, keeps a natural size, not thrown huge by a light an arm's length from them; nothing
//! between that point and the light itself casts (the light is still where the game puts it). The bearer takes no
//! shadow of his own light.
//!
//! Fixed numbers, ours: the shadow map's 2048 texels a face side, its near plane (2 cm), a bone's sphere (14 cm), the
//! occluders kept (the 48 bones and 32 models nearest the camera within 30 m); the beam's picture's 1024 texels a side,
//! its half angle (55 degrees: the game's beam keeps half its light 60 degrees off its way), its near plane (5 cm), its
//! blocks (16 texels), the point the bearer's shadows are taken from (half as high above the light as it is behind),
//! how far the casters are drawn with no fog (40 m).

use std::collections::HashMap;

use engine::looks::Look;
use engine::scene::{Frame, LightKind};

use crate::device::Gpu;
use crate::ground::Ground;

pub(crate) const SHADOW_SIDE: u32 = 2048;
const SHADOW_NEAR: f32 = 0.02;
pub(crate) const SHADOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The beam's depth picture (looks.wgsl `beam_shadow_at`, beam.wgsl).
pub(crate) const BEAM_SIDE: u32 = 1024;
const BEAM_BLOCK: u32 = 16;
const BEAM_NEAR: f32 = 0.05;
const BEAM_HALF_ANGLE: f32 = 55.0 * std::f32::consts::PI / 180.0;
/// How far the beam's casters are drawn where there is no fog to end the view (metres).
const BEAM_NO_FOG_REACH: f32 = 40.0;
/// The bytes of the looks' numbers (looks.wgsl `Looks`).
const NUMBERS_BYTES: u64 = 4 * 16 + 18 * 16 + 16 + 16 + 8 * 16 + 2 * 16;
/// A face's number's place apart from the next (the card's least offset for a uniform).
const FACE_STRIDE: u64 = 256;
const BONE_SPHERE: f32 = 0.14;
/// How high above a character's lowest bone its bones still ground the floor (metres: the feet and the legs).
const CONTACT_HEIGHT: f32 = 0.5;
const MOST_CHARACTERS: usize = 8;
/// The characters' spheres kept at most (the nearest characters' first).
const MOST_SPHERES: usize = 16;
const OCCLUDERS_WITHIN: f32 = 30.0;

/// Which looks a pipeline set draws (a bit each).
pub(crate) const LIGHTING: u8 = 1;
pub(crate) const SHADOWS: u8 = 2;
pub(crate) const GROUNDING: u8 = 4;
pub(crate) const REFERENCE: u8 = 8;
pub(crate) const SHOW_GROUND: u8 = 16;
pub(crate) const SHOW_SHADOW: u8 = 32;
pub(crate) const BEAM: u8 = 64;

/// A draw's own record's flags (looks.wgsl `CASTS`, `BY_BONES`, `FRONT_ONLY`).
pub(crate) const CASTS: u32 = 1;
pub(crate) const BY_BONES: u32 = 2;
pub(crate) const FRONT_ONLY: u32 = 4;
pub(crate) const BEARER: u32 = 8;
pub(crate) const NO_PLACES: u32 = u32::MAX;

/// The bits of a place's look.
pub(crate) fn flags_of(look: &Look) -> u8 {
    let mut f = 0;
    if look.lighting {
        f |= LIGHTING;
    }
    if look.shadows {
        f |= SHADOWS;
        if look.shadow_system == engine::looks::ShadowSystem::Beam {
            f |= BEAM;
        }
        if look.show_shadow {
            f |= SHOW_SHADOW;
        }
    }
    if look.grounding {
        f |= GROUNDING;
        if look.reference {
            f |= REFERENCE;
        }
        if look.show_ground {
            f |= SHOW_GROUND;
        }
    }
    f
}

/// The six faces of the shadow map, each its right, up and forward (the card's own order of a cube's faces: +x, -x,
/// +y, -y, +z, -z, each face's texels as the card reads them by a way from the middle).
pub(crate) const FACES: [[[f32; 3]; 3]; 6] = [
    [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
    [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]],
    [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
    [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]],
];

/// The yardstick's pictures: each pixel's nearest opaque surface's place and facing, their depth, and what the tracing
/// found.
pub(crate) struct ReferencePictures {
    pub size: [u32; 2],
    pub places: wgpu::TextureView,
    pub facings: wgpu::TextureView,
    pub depth: wgpu::TextureView,
    pub traced: wgpu::TextureView,
}

pub(crate) struct LooksGpu {
    pub module: wgpu::ShaderModule,
    pub group_layout: wgpu::BindGroupLayout,
    pub shadow_layout: wgpu::BindGroupLayout,
    pub mesh_layout: wgpu::PipelineLayout,
    /// The marks laid under a mesh's draw (renderer.rs `LAY`): the marks picture read in the place of its picture.
    pub lay_layout: wgpu::PipelineLayout,
    shadow_pipeline_layout: wgpu::PipelineLayout,
    /// The scene's mesh pipelines by looks and HDR (made when first wanted).
    pub sets: HashMap<(u8, bool), HashMap<crate::renderer::Kind, wgpu::RenderPipeline>>,
    /// The sets being made on a thread of their own (a general set is 31 pipelines of the looks' module: seconds), and since.
    pub making: HashMap<(u8, bool), (std::sync::mpsc::Receiver<HashMap<crate::renderer::Kind, wgpu::RenderPipeline>>, std::time::Instant)>,
    /// How many pipelines each set asked for makes (renderer `counted`): its weight in the share made.
    pub weights: HashMap<(u8, bool), u32>,
    pub places_pipeline: Option<wgpu::RenderPipeline>,
    pub numbers: wgpu::Buffer,
    pub draws: crate::renderer::Grow,
    pub occluders: crate::renderer::Grow,
    ground_sampler: wgpu::Sampler,
    compare: wgpu::Sampler,
    plain: wgpu::Sampler,
    /// The shadows' own (made the first time the shadows are on; none with the lighting alone, the game's).
    pub shadows: Option<Shadows>,
    /// The grounding's atlas, its places and its tracing (made the first time the grounding is on).
    pub ground: Option<Ground>,
    pub reference: Option<ReferencePictures>,
    /// A picture standing in for the yardstick's where it is not drawn.
    no_reference: wgpu::TextureView,
    pub group: Option<wgpu::BindGroup>,
    pub shadow_group: Option<wgpu::BindGroup>,
    /// The beam's depth picture and its ranges (made when first wanted).
    pub beam: Option<Beam>,
    no_depth: wgpu::TextureView,
    no_ranges: wgpu::TextureView,
    /// What stands in for the shadow map and the grounding's atlas and places while they are not made.
    no_cube: wgpu::TextureView,
    no_atlas: wgpu::TextureView,
    no_places: wgpu::Buffer,
}

/// The shadows' own: each face's number (the casters' passes, the beam's too), and the first system's six-face shadow
/// map with its pipelines (every texel drawn, and texels cut out).
pub(crate) struct Shadows {
    pub face_numbers: wgpu::Buffer,
    pub faces: Vec<wgpu::TextureView>,
    pub cube: wgpu::TextureView,
    pub pipelines: [wgpu::RenderPipeline; 2],
}

/// The beam's depth pictures (`looks.shadows.system=beam`): the world's casters seen from the light (0) and the light's
/// bearer seen from behind him (1), each with its blocks' ranges (beam.wgsl); the pipelines that draw the casters
/// (every texel drawn, texels cut out).
pub(crate) struct Beam {
    pub maps: [BeamMap; 2],
    pub pipelines: [wgpu::RenderPipeline; 2],
    blocks_pipeline: wgpu::ComputePipeline,
    ranges_pipeline: wgpu::ComputePipeline,
}

/// One beam picture: its depth, its blocks' ranges, and the groups that work them out.
pub(crate) struct BeamMap {
    pub map: wgpu::TextureView,
    ranges: wgpu::TextureView,
    blocks_group: wgpu::BindGroup,
    ranges_group: wgpu::BindGroup,
}

impl Beam {
    /// Picture `which`'s blocks' ranges worked out from it, just drawn.
    pub fn ranges_pass(&self, encoder: &mut wgpu::CommandEncoder, which: usize) {
        let m = &self.maps[which];
        let blocks = BEAM_SIDE / BEAM_BLOCK;
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("beam ranges"), timestamp_writes: None });
        pass.set_pipeline(&self.blocks_pipeline);
        pass.set_bind_group(0, &m.blocks_group, &[]);
        pass.dispatch_workgroups(blocks.div_ceil(8), blocks.div_ceil(8), 1);
        pass.set_pipeline(&self.ranges_pipeline);
        pass.set_bind_group(0, &m.ranges_group, &[]);
        pass.dispatch_workgroups(blocks.div_ceil(8), blocks.div_ceil(8), 1);
    }
}

/// Where the beam's picture of a frame is drawn from, and its way (`beam_frame`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BeamFrame {
    /// The light's place: the world's casters are seen from it.
    pub eye: [f32; 3],
    /// The point behind the bearer his own shadow is taken from (none: he casts nothing).
    pub bearer_eye: Option<[f32; 3]>,
    pub ahead: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    /// How far ahead of the eye a caster may be and still shadow what is seen (metres).
    pub reach: f32,
}

fn normalized(v: [f32; 3]) -> Option<[f32; 3]> {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (l > 1e-6 && l.is_finite()).then(|| v.map(|c| c / l))
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The tangent of the beam's picture's half angle.
pub(crate) fn beam_tangent() -> f32 {
    BEAM_HALF_ANGLE.tan()
}

/// The beam's pictures for a frame whose look is `look` (its light a point light someone carries; none else): along the
/// light's way (a light with none: toward Harry's middle, else straight down); the world's from the light itself (a
/// monster's shadow grows on the wall as it nears the light, as Silent Hill 2 and 3's), and, when the bearer casts his
/// own shadow, his from a point `look.shadow_back` behind him along that way, half as high above the light.
pub(crate) fn beam_frame(look: &Look, frame: &Frame) -> Option<BeamFrame> {
    let light = frame.lights.first().filter(|l| l.kind == LightKind::Point && l.carried.is_some())?;
    // (The world's up is -y.)
    let up_world = [0.0, -1.0, 0.0];
    let toward = frame.environment.fog.focus.map(|f| [f[0] - light.place[0], f[1] - light.place[1], f[2] - light.place[2]]);
    let ahead = normalized(light.direction).or_else(|| toward.and_then(normalized)).unwrap_or([0.0, 1.0, 0.0]);
    let eye = light.place;
    let bearer_eye = look.harry_casts().then(|| {
        let flat = normalized([ahead[0], 0.0, ahead[2]]).unwrap_or([0.0, 0.0, 1.0]);
        let back = look.shadow_back;
        std::array::from_fn(|i| light.place[i] - flat[i] * back + up_world[i] * back * 0.5)
    });
    let side = if ahead[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { up_world };
    let right = normalized(cross(side, ahead))?;
    let up = cross(ahead, right);
    let fog = &frame.environment.fog;
    let camera = frame.camera.world.translation;
    let to_camera = [camera[0] - eye[0], camera[1] - eye[1], camera[2] - eye[2]];
    let apart = dot(to_camera, to_camera).sqrt();
    let reach = if fog.on && fog.far > 0.0 { (fog.far + apart + 1.0).min(BEAM_NO_FOG_REACH + apart) } else { BEAM_NO_FOG_REACH + apart };
    Some(BeamFrame { eye, bearer_eye, ahead, right, up, reach })
}

impl LooksGpu {
    pub fn new(gpu: &Gpu, scene_layout: &wgpu::BindGroupLayout, picture_layout: &wgpu::BindGroupLayout, face_layout: &wgpu::BindGroupLayout, marks_layout: &wgpu::BindGroupLayout) -> LooksGpu {
        let device = &gpu.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene looks"),
            source: wgpu::ShaderSource::Wgsl(concat!(include_str!("scene.wgsl"), include_str!("facing.wgsl"), include_str!("looks.wgsl")).into()),
        });
        let entry = |binding: u32, visibility: wgpu::ShaderStages, ty: wgpu::BindingType| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let storage = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None };
        let uniform = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("looks"),
            entries: &[
                entry(0, both, uniform),
                entry(1, both, storage),
                entry(2, wgpu::ShaderStages::VERTEX, storage),
                entry(
                    3,
                    fragment,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
                entry(4, fragment, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(
                    5,
                    fragment,
                    wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::Cube, multisampled: false },
                ),
                entry(6, fragment, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
                entry(7, fragment, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering)),
                entry(8, fragment, storage),
                entry(
                    9,
                    fragment,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(11, fragment, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                entry(
                    12,
                    fragment,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(13, fragment, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
                entry(
                    14,
                    fragment,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let shadow_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow"),
            entries: &[
                entry(0, both, uniform),
                entry(1, both, storage),
                entry(
                    10,
                    wgpu::ShaderStages::VERTEX,
                    wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: None },
                ),
            ],
        });
        let layout = |label: &str, groups: &[&wgpu::BindGroupLayout]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: groups, push_constant_ranges: &[] })
        };
        let mesh_layout = layout("looks meshes", &[scene_layout, picture_layout, face_layout, &group_layout]);
        let lay_layout = layout("marks laid under looks' meshes", &[scene_layout, marks_layout, face_layout, &group_layout]);
        let shadow_pipeline_layout = layout("shadow", &[scene_layout, picture_layout, face_layout, &shadow_layout]);
        let numbers = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("looks"),
            size: NUMBERS_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let clamp = wgpu::AddressMode::ClampToEdge;
        let ground_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ground"),
            address_mode_u: clamp,
            address_mode_v: clamp,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let compare = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow compare"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::GreaterEqual),
            ..Default::default()
        });
        let plain = device.create_sampler(&wgpu::SamplerDescriptor { label: Some("shadow plain"), ..Default::default() });
        let no_reference = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("no reference"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        // One texel standing in for a picture not made (its layers and its view's shape).
        let one = |label: &str, format: wgpu::TextureFormat, layers: u32, dimension: wgpu::TextureViewDimension| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: layers },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor { dimension: Some(dimension), ..Default::default() })
        };
        let no_depth = one("no depth", SHADOW_FORMAT, 1, wgpu::TextureViewDimension::D2);
        let no_ranges = one("no ranges", wgpu::TextureFormat::Rg32Float, 1, wgpu::TextureViewDimension::D2);
        let no_cube = one("no shadow map", SHADOW_FORMAT, 6, wgpu::TextureViewDimension::Cube);
        let no_atlas = one("no ground atlas", wgpu::TextureFormat::Rgba8Unorm, 1, wgpu::TextureViewDimension::D2Array);
        let no_places = device.create_buffer(&wgpu::BufferDescriptor { label: Some("no ground places"), size: 16, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        LooksGpu {
            module,
            group_layout,
            shadow_layout,
            mesh_layout,
            lay_layout,
            shadow_pipeline_layout,
            sets: HashMap::new(),
            making: HashMap::new(),
            weights: HashMap::new(),
            places_pipeline: None,
            numbers,
            draws: crate::renderer::Grow::new(gpu, "look draws", wgpu::BufferUsages::STORAGE),
            occluders: crate::renderer::Grow::new(gpu, "occluders", wgpu::BufferUsages::STORAGE),
            ground_sampler,
            compare,
            plain,
            shadows: None,
            ground: None,
            reference: None,
            no_reference,
            group: None,
            shadow_group: None,
            beam: None,
            no_depth,
            no_ranges,
            no_cube,
            no_atlas,
            no_places,
        }
    }

    /// The shadows' own (`Shadows`), made the first time the shadows are on (the groups made again then).
    pub fn make_shadows(&mut self, gpu: &Gpu) {
        if self.shadows.is_some() {
            return;
        }
        let device = &gpu.device;
        let corners = [wgpu::VertexBufferLayout {
            array_stride: crate::resources::CORNER_BYTES,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &crate::resources::CORNER_ATTRIBUTES,
        }];
        let pipeline = |cut: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow"),
                layout: Some(&self.shadow_pipeline_layout),
                vertex: wgpu::VertexState { module: &self.module, entry_point: Some("vs_shadow"), compilation_options: Default::default(), buffers: &corners },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: SHADOW_FORMAT,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Greater,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: cut.then(|| wgpu::FragmentState { module: &self.module, entry_point: Some("fs_shadow"), compilation_options: Default::default(), targets: &[] }),
                multiview: None,
                cache: None,
            })
        };
        let pipelines = [pipeline(false), pipeline(true)];
        let face_numbers = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow faces"),
            size: FACE_STRIDE * 6,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut numbers = vec![0u8; (FACE_STRIDE * 6) as usize];
        for f in 0..6u32 {
            numbers[(f as u64 * FACE_STRIDE) as usize..][..4].copy_from_slice(&f.to_le_bytes());
        }
        gpu.queue.write_buffer(&face_numbers, 0, &numbers);
        let map = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow map"),
            size: wgpu::Extent3d { width: SHADOW_SIDE, height: SHADOW_SIDE, depth_or_array_layers: 6 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SHADOW_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let faces = (0..6)
            .map(|f| {
                map.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: f,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let cube = map.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::Cube), ..Default::default() });
        self.shadows = Some(Shadows { face_numbers, faces, cube, pipelines });
        self.group = None;
    }

    /// The grounding's atlas, places and tracing (gpu::ground), made the first time the grounding is on (the groups
    /// made again then).
    pub fn make_ground(&mut self, gpu: &Gpu) {
        if self.ground.is_none() {
            self.ground = Some(Ground::new(gpu));
            self.group = None;
        }
    }

    /// The beam's depth picture, its ranges and their pipelines, made the first time the beam is wanted (the groups
    /// made again then).
    pub fn make_beam(&mut self, gpu: &Gpu) {
        if self.beam.is_some() {
            return;
        }
        let device = &gpu.device;
        let texture = |label: &str, side: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let corners = [wgpu::VertexBufferLayout {
            array_stride: crate::resources::CORNER_BYTES,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &crate::resources::CORNER_ATTRIBUTES,
        }];
        let pipeline = |cut: bool| {
            let constants: &[(&str, f64)] = if cut { &[] } else { &[("BEAM_CUTS", 0.0)] };
            let options = wgpu::PipelineCompilationOptions { constants, ..Default::default() };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("beam"),
                layout: Some(&self.shadow_pipeline_layout),
                vertex: wgpu::VertexState { module: &self.module, entry_point: Some("vs_beam_shadow"), compilation_options: options.clone(), buffers: &corners },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: SHADOW_FORMAT,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Greater,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &self.module, entry_point: Some("fs_beam_shadow"), compilation_options: options, targets: &[] }),
                multiview: None,
                cache: None,
            })
        };
        let pipelines = [pipeline(false), pipeline(true)];
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("beam ranges"), source: wgpu::ShaderSource::Wgsl(include_str!("beam.wgsl").into()) });
        let compute = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("beam ranges"),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let blocks_pipeline = compute("cs_blocks");
        let ranges_pipeline = compute("cs_ranges");
        let both = wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING;
        let map_of = |_: usize| {
            let map = texture("beam", BEAM_SIDE, SHADOW_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
            let blocks = texture("beam blocks", BEAM_SIDE / BEAM_BLOCK, wgpu::TextureFormat::Rg32Float, both);
            let ranges = texture("beam ranges", BEAM_SIDE / BEAM_BLOCK, wgpu::TextureFormat::Rg32Float, both);
            let blocks_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("beam blocks"),
                layout: &blocks_pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&map) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&blocks) },
                ],
            });
            let ranges_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("beam ranges"),
                layout: &ranges_pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&blocks) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&ranges) },
                ],
            });
            BeamMap { map, ranges, blocks_group, ranges_group }
        };
        let maps = [map_of(0), map_of(1)];
        self.beam = Some(Beam { maps, pipelines, blocks_pipeline, ranges_pipeline });
        self.group = None;
    }

    /// The looks' groups made again (a buffer or a picture they name was made anew).
    pub fn make_groups(&mut self, gpu: &Gpu) {
        self.group = Some(self.looks_group(gpu));
        self.shadow_group = self.shadows.as_ref().map(|s| {
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("shadow"),
                layout: &self.shadow_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.numbers.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: self.draws.buffer.as_entire_binding() },
                    wgpu::BindGroupEntry {
                        binding: 10,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &s.face_numbers,
                            offset: 0,
                            size: wgpu::BufferSize::new(16),
                        }),
                    },
                ],
            })
        });
        if let Some(ground) = &mut self.ground {
            ground.grew = false;
        }
    }

    /// The looks' group.
    fn looks_group(&self, gpu: &Gpu) -> wgpu::BindGroup {
        let reference = self.reference.as_ref().map_or(&self.no_reference, |r| &r.traced);
        let (map, ranges) = self.beam.as_ref().map_or((&self.no_depth, &self.no_ranges), |b| (&b.maps[0].map, &b.maps[0].ranges));
        let (bearer_map, bearer_ranges) = self.beam.as_ref().map_or((&self.no_depth, &self.no_ranges), |b| (&b.maps[1].map, &b.maps[1].ranges));
        let (places, atlas) = self.ground.as_ref().map_or((&self.no_places, &self.no_atlas), |g| (&g.places, &g.atlas_view));
        let cube = self.shadows.as_ref().map_or(&self.no_cube, |s| &s.cube);
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("looks"),
            layout: &self.group_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.numbers.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: self.draws.buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: places.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(atlas) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.ground_sampler) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(cube) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&self.compare) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.plain) },
                wgpu::BindGroupEntry { binding: 8, resource: self.occluders.buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(reference) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(map) },
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(ranges) },
                wgpu::BindGroupEntry { binding: 13, resource: wgpu::BindingResource::TextureView(bearer_map) },
                wgpu::BindGroupEntry { binding: 14, resource: wgpu::BindingResource::TextureView(bearer_ranges) },
            ],
        })
    }

    /// The yardstick's pictures at `size` (made when the size changes).
    pub fn reference_at(&mut self, gpu: &Gpu, size: [u32; 2]) -> bool {
        if self.reference.as_ref().is_some_and(|r| r.size == size) {
            return false;
        }
        let make = |label: &str, format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            gpu.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        self.reference = Some(ReferencePictures {
            size,
            places: make("reference places", wgpu::TextureFormat::Rgba32Float, drawn),
            facings: make("reference facings", wgpu::TextureFormat::Rgba16Float, drawn),
            depth: make("reference depth", SHADOW_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT),
            traced: make("reference traced", wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING),
        });
        true
    }

    /// The pipeline that draws the yardstick's places (made when first wanted).
    pub fn places_pipeline(&mut self, gpu: &Gpu) -> &wgpu::RenderPipeline {
        if self.places_pipeline.is_none() {
            let corners = [wgpu::VertexBufferLayout {
                array_stride: crate::resources::CORNER_BYTES,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &crate::resources::CORNER_ATTRIBUTES,
            }];
            self.places_pipeline = Some(gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("reference places"),
                layout: Some(&self.mesh_layout),
                vertex: wgpu::VertexState { module: &self.module, entry_point: Some("vs_mesh_looks"), compilation_options: Default::default(), buffers: &corners },
                primitive: wgpu::PrimitiveState { unclipped_depth: gpu.unclipped_depth, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: SHADOW_FORMAT,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::Greater,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &self.module,
                    entry_point: Some("fs_ground_places"),
                    compilation_options: Default::default(),
                    targets: &[
                        Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba32Float, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                        Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                    ],
                }),
                multiview: None,
                cache: None,
            }));
        }
        self.places_pipeline.as_ref().expect("made above")
    }
}

/// The looks' numbers for a frame at a place whose look is `look` (looks.wgsl `Looks`), with `spheres` and `boxes`
/// occluders; and whether the frame's light casts shadows (a point light).
pub(crate) fn numbers(look: &Look, frame: &Frame, spheres: u32, boxes: u32, beam: Option<&BeamFrame>) -> (Vec<u8>, bool) {
    let light = frame.lights.first();
    // (Only a light someone carries casts: the flashlight, the lighter, a gun's flash. A light placed in the world is
    // the place's own light, which the looks never take away: the owner, Nov 16.)
    let casts = look.shadows && light.is_some_and(|l| l.kind == LightKind::Point && l.carried.is_some());
    let lit = light.is_some();
    let mut v: Vec<f32> = Vec::with_capacity((NUMBERS_BYTES / 4) as usize);
    v.extend([look.shadow_size, look.shadow_strength, 2.0 / SHADOW_SIDE as f32, casts as u8 as f32]);
    v.extend([look.ground_strength, look.ground_reach, look.sky_at(lit), look.ground_characters]);
    let mut bytes: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
    // ("Only the beam casts" belongs to a light with a beam, the flashlight's: the lighter, a gun's flash, any carried
    // light without one casts with all of its light, the owner's lighter in the dark alley, Nov 16.)
    let beam_only = look.shadow_beam && light.is_some_and(|l| l.source.contains("flashlight"));
    for c in [spheres, boxes, beam_only as u32, (look.shadow_edge == engine::looks::ShadowEdge::Even) as u32] {
        bytes.extend_from_slice(&c.to_le_bytes());
    }
    let from = light.map_or([0.0; 3], |l| l.place);
    for x in [from[0], from[1], from[2], SHADOW_NEAR] {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    for face in FACES {
        for row in face {
            for x in [row[0], row[1], row[2], 0.0] {
                bytes.extend_from_slice(&x.to_le_bytes());
            }
        }
    }
    let contact_alone = look.ground_way == engine::looks::GroundWay::Contact;
    for x in [look.ground_light, contact_alone as u8 as f32, 0.0, 0.0] {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    // The lighting's own behaviour: the beam alone, the pool's rim; the bearer's bone the lamp sits on (none: -1); the
    // way the light is thrown and held (`light_way`).
    let lamp_bone = frame.lights.first().and_then(|l| l.carried).map_or(-1.0, |c| c.bone as f32);
    for x in [look.light_beam, look.light_rim, lamp_bone, light_way(look, light)] {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    let b = beam.copied().unwrap_or(BeamFrame { eye: [0.0; 3], bearer_eye: None, ahead: [0.0, 0.0, 1.0], right: [1.0, 0.0, 0.0], up: [0.0, 1.0, 0.0], reach: 0.0 });
    // The world's picture's rows, then the bearer's (its near plane 0: none).
    for (eye, near) in [(b.eye, BEAM_NEAR), (b.bearer_eye.unwrap_or([0.0; 3]), if b.bearer_eye.is_some() { BEAM_NEAR } else { 0.0 })] {
        for (row, w) in [(eye, near), (b.ahead, beam_tangent()), (b.right, BEAM_SIDE as f32), (b.up, 0.0)] {
            for x in [row[0], row[1], row[2], w] {
                bytes.extend_from_slice(&x.to_le_bytes());
            }
        }
    }
    // A light a scene places beside the frame's own (the light above Alessa in the park): its place, its strength (0:
    // none), its way. The lamp alone takes it (looks.wgsl `second_shade`).
    let second = frame.lights.get(1);
    let (place, way, strength) = second.map_or(([0.0; 3], [0.0, 1.0, 0.0], 0.0), |l| (l.place, l.direction, l.strength));
    for x in [place[0], place[1], place[2], strength, way[0], way[1], way[2], 0.0] {
        bytes.extend_from_slice(&x.to_le_bytes());
    }
    debug_assert_eq!(bytes.len() as u64, NUMBERS_BYTES);
    (bytes, casts)
}

/// How tightly the lamp's beam is gathered round its way (looks.wgsl `lamp_beam`: the cosine of the angle from the
/// lamp's way, raised to this). Ours, by the look: the one number of the lamp the game does not hold. The game's own
/// throw is 1, the bare cosine, whose full slope at the lamp's plane is the wall of light; at 3 the beam keeps half its
/// light 37 degrees off its way and meets the lamp's plane with no slope; on a wall beside Harry the brightest place
/// is then as far ahead of him as the wall is beside him.
const LAMP_BEAM: f32 = 3.0;

/// The lamp's beam for the frame's light at a place whose look is `look` (`looks.lighting.way=lamp`), 0 where the
/// light is thrown by the game's formula as it is. The flashlight alone is a hand lamp: the lighter is a flame, a
/// shot's flash and a light a script places light as the game has them, and the day's light has no place.
fn lamp_beam(look: &Look, light: Option<&engine::scene::Light>) -> f32 {
    let lamp = look.light_way == engine::looks::LightWay::Lamp && light.is_some_and(|l| l.kind == LightKind::Point && l.source.contains("flashlight"));
    if lamp { LAMP_BEAM } else { 0.0 }
}

/// The way the frame's light is thrown and held, as the shader takes it (looks.wgsl `looks.lighting.w`): 0 the game's
/// formula as it is, -1 the soft way (`soft_way`), over 0 the lamp's beam (`lamp_beam`).
fn light_way(look: &Look, light: Option<&engine::scene::Light>) -> f32 {
    match look.light_way {
        engine::looks::LightWay::Soft => -1.0,
        _ => lamp_beam(look, light),
    }
}

/// The lighting's ways a picture's own looks pipelines are made for (looks.wgsl `SOFT_WAY`, `LAMP_WAY`, `BEAM_RIM`): each
/// the one test of the looks' numbers (`numbers`' lighting row) the shader makes for it, so a looks pipeline made for a
/// picture's ways leaves the others out of its pixel program, and draws that picture exactly as one made by the numbers
/// (`Ways::ALL`, the shader's defaults; checked on the card). Like the picture's paths (gpu::picture `Paths`), each never
/// taken (0) or, where taken, always (1: the lamp, checked on the card at the infirmary and the boat) or by the numbers
/// (2: the soft way, the beam and rim, his settings never take them).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Ways(u8);

impl Ways {
    /// Each by the looks' numbers (the shader's defaults): a pipeline that draws any look.
    pub(crate) const ALL: Ways = Ways(0b111);
    /// The pipeline constants' names, one bit each.
    const NAMES: [&'static str; 3] = ["SOFT_WAY", "LAMP_WAY", "BEAM_RIM"];
    /// The ways taken without their test: the lamp.
    const UNTESTED: u8 = 0b010;

    /// The ways a frame takes at a place whose look is `look` (the lighting's numbers `numbers` writes: the way the
    /// frame's light is thrown, `light_way`; the beam and the rim).
    pub(crate) fn of(look: &Look, frame: &Frame) -> Ways {
        let way = light_way(look, frame.lights.first());
        let tests = [way == -1.0, way > 0.0, look.light_beam > 0.0 || look.light_rim > 0.0];
        Ways(tests.iter().enumerate().fold(0, |bits, (i, &on)| bits | (u8::from(on) << i)))
    }

    /// Up front: the ways of `look` with no light, the lamp left to the frame's light (`variants`): `of` then
    /// `settings_part`, for a look at any place, before any frame there.
    pub(crate) fn of_look(look: &Look) -> Ways {
        let tests = [matches!(look.light_way, engine::looks::LightWay::Soft), false, look.light_beam > 0.0 || look.light_rim > 0.0];
        Ways(tests.iter().enumerate().fold(0, |bits, (i, &on)| bits | (u8::from(on) << i)))
    }

    /// Up front: every ways a frame at a place of these settings' ways (`of_look`) can take, its light a point light
    /// or not (`point`): the lamp thrown (only by a point light, a flashlight: `lamp_beam`) or not, never with the soft
    /// way.
    pub(crate) fn variants(self, point: bool) -> Vec<Ways> {
        if self == Ways::ALL || (self.0 & 0b001) != 0 || !point { vec![self] } else { vec![self, Ways(self.0 | 0b010)] }
    }

    /// The pipeline constants for these ways (none for `ALL`).
    pub(crate) fn constants(self) -> Vec<(&'static str, f64)> {
        if self == Ways::ALL {
            return Vec::new();
        }
        let way = |i: usize| match ((self.0 >> i) & 1, (Ways::UNTESTED >> i) & 1) {
            (0, _) => 0.0,
            (_, 1) => 1.0,
            _ => 2.0,
        };
        Ways::NAMES.iter().enumerate().map(|(i, &name)| (name, way(i))).collect()
    }
}

/// The frame's occluders for the grounding at the pixel (looks.wgsl `open_to_occluders`): its characters' bones near
/// the floor as spheres (each character's after a sphere round them all), the nearest the camera first; and how many.
pub(crate) fn occluders(frame: &Frame) -> Occluders {
    let eye = frame.camera.world.translation;
    let far = |p: [f32; 3]| (p[0] - eye[0]).powi(2) + (p[1] - eye[1]).powi(2) + (p[2] - eye[2]).powi(2);
    // Each character near: a sphere round its bones (its middle, minus its bones' count; then its reach), then its
    // bones.
    let mut characters: Vec<(Vec<[f32; 4]>, f32)> = Vec::new();
    for c in frame.characters.iter().filter(|c| !c.bones.is_empty()) {
        // Only the bones near the floor (within `CONTACT_HEIGHT` of the lowest: the feet and legs): the grounding is
        // the contact where a character meets the floor (the owner: subtle, where he meets the floor, Nov 16). The
        // world's up is -y, so the lowest bone has the largest y.
        let lowest = c.bones.iter().map(|b| b.translation[1]).fold(f32::NEG_INFINITY, f32::max);
        let low: Vec<[f32; 3]> = c.bones.iter().map(|b| b.translation).filter(|t| t[1] >= lowest - CONTACT_HEIGHT).collect();
        let n = low.len() as f32;
        let mid = low.iter().fold([0.0f32; 3], |s, b| [s[0] + b[0] / n, s[1] + b[1] / n, s[2] + b[2] / n]);
        let d = far(mid);
        if d >= OCCLUDERS_WITHIN * OCCLUDERS_WITHIN {
            continue;
        }
        let reach = low.iter().map(|b| ((b[0] - mid[0]).powi(2) + (b[1] - mid[1]).powi(2) + (b[2] - mid[2]).powi(2)).sqrt()).fold(0.0, f32::max) + BONE_SPHERE;
        let mut rows = vec![[mid[0], mid[1], mid[2], -n], [reach, 0.0, 0.0, 0.0]];
        rows.extend(low.iter().map(|b| [b[0], b[1], b[2], BONE_SPHERE]));
        characters.push((rows, d));
    }
    characters.sort_by(|a, b| a.1.total_cmp(&b.1));
    characters.truncate(MOST_CHARACTERS);
    // (The spheres the nearest characters bring, at most `MOST_SPHERES` in all.)
    let mut kept = 0;
    characters.retain(|(rows, _)| {
        kept += rows.len() - 2;
        kept <= MOST_SPHERES || kept == rows.len() - 2
    });
    let mut near: Vec<([f32; 3], f32)> = characters.iter().map(|(rows, _)| ([rows[0][0], rows[0][1], rows[0][2]], rows[1][0])).collect();
    let spheres: Vec<[f32; 4]> = characters.into_iter().flat_map(|(rows, _)| rows).collect();
    // (A model has no grounding of its own round it: only what moves grounds live, the characters; the owner, Nov 16.
    // A model's box at every pixel near it cost 2 ms and more in a room full of them.)
    let boxes: Vec<([[f32; 4]; 4], f32)> = Vec::new();
    let characters = near.len();
    near.extend(boxes.iter().map(|(b, _)| ([b[0][0], b[0][1], b[0][2]], (0..3).map(|k| b[k + 1][0].powi(2) + b[k + 1][1].powi(2) + b[k + 1][2].powi(2)).sum::<f32>().sqrt())));
    let mut bytes = Vec::new();
    for s in &spheres {
        bytes.extend(s.iter().flat_map(|x| x.to_le_bytes()));
    }
    for (b, _) in &boxes {
        bytes.extend(b.iter().flatten().flat_map(|x| x.to_le_bytes()));
    }
    if bytes.is_empty() {
        bytes.resize(16, 0);
    }
    Occluders { bytes, spheres: spheres.len() as u32, boxes: boxes.len() as u32, near, characters }
}

/// The frame's occluders (`occluders`): their rows for the card, how many rows of characters and how many boxes, and
/// each one's middle and how far it reaches round it (the characters first, then the boxes), for each draw's own
/// list (`near_masks`).
pub(crate) struct Occluders {
    pub bytes: Vec<u8>,
    pub spheres: u32,
    pub boxes: u32,
    near: Vec<([f32; 3], f32)>,
    characters: usize,
}

impl Occluders {
    /// No occluders (the grounding off: nothing of it worked out).
    pub fn none() -> Occluders {
        Occluders { bytes: vec![0; 16], spheres: 0, boxes: 0, near: Vec::new(), characters: 0 }
    }

    /// Which characters (a bit each) and which boxes (a bit each) come within `reach` of a draw whose box in the world
    /// is `bounds` (least corner, then most): a pixel of the draw looks at those alone (looks.wgsl
    /// `open_to_occluders`).
    pub fn near_masks(&self, bounds: &[f32; 6], reach: f32) -> (u32, u32) {
        let mut masks = (0u32, 0u32);
        for (i, (c, r)) in self.near.iter().enumerate() {
            let d2: f32 = (0..3).map(|k| (c[k] - c[k].clamp(bounds[k], bounds[k + 3])).powi(2)).sum();
            if d2 < (reach + r) * (reach + r) {
                if i < self.characters {
                    masks.0 |= 1 << i;
                } else {
                    masks.1 |= 1 << (i - self.characters);
                }
            }
        }
        masks
    }
}

#[cfg(test)]
mod tests {
    use engine::scene::{Carried, Frame, Id, Light, LightKind};

    /// The lamp is the flashlight's alone, and only where the look asks for it: every other light is thrown by the
    /// game's formula as it is, and so is the flashlight the old way.
    #[test]
    fn the_lamp_is_the_flashlights_alone() {
        let lamp = engine::looks::Look { lighting: true, light_way: engine::looks::LightWay::Lamp, ..Default::default() };
        let today = engine::looks::Look { lighting: true, light_way: engine::looks::LightWay::Today, ..Default::default() };
        let light = |source, kind| Light { kind, source, strength: 1.0, carried: Some(Carried::default()), ..Default::default() };
        assert_eq!(super::lamp_beam(&lamp, Some(&light("flashlight", LightKind::Point))), super::LAMP_BEAM);
        assert_eq!(super::lamp_beam(&lamp, Some(&light("tv-room-flashlight", LightKind::Point))), super::LAMP_BEAM);
        for other in ["lighter", "gunfire-flash", "place", ""] {
            assert_eq!(super::lamp_beam(&lamp, Some(&light(other, LightKind::Point))), 0.0, "{other}");
        }
        assert_eq!(super::lamp_beam(&lamp, Some(&light("daylight", LightKind::Spot))), 0.0);
        assert_eq!(super::lamp_beam(&lamp, None), 0.0);
        assert_eq!(super::lamp_beam(&today, Some(&light("flashlight", LightKind::Point))), 0.0);
        let frame = Frame { lights: vec![light("flashlight", LightKind::Point)], ..Default::default() };
        let w = |look| f32::from_le_bytes(super::numbers(look, &frame, 0, 0, None).0[380..384].try_into().unwrap());
        let soft = engine::looks::Look { lighting: true, light_way: engine::looks::LightWay::Soft, ..Default::default() };
        assert_eq!((w(&today), w(&soft), w(&lamp)), (0.0, -1.0, super::LAMP_BEAM), "the shader's number: looks.wgsl `Looks::lighting.w`");
    }

    /// A carried light's beam: the world's casters from the light itself, the bearer from behind and above him (none with
    /// his own shadow off); a light placed in the world casts nothing.
    #[test]
    fn the_beam_is_taken_from_behind_its_bearer() {
        let light = Light {
            id: Id::default(),
            kind: LightKind::Point,
            place: [1.0, -1.3, 2.0],
            direction: [0.0, 0.0, 1.0],
            colour: [1.0; 3],
            strength: 1.0,
            source: "flashlight",
            carried: Some(Carried::default()),
        };
        let mut frame = Frame { lights: vec![light], ..Default::default() };
        let look = engine::looks::Look { shadows: true, ..Default::default() };
        let b = super::beam_frame(&look, &frame).expect("a point light");
        let back = look.shadow_back;
        assert_eq!(b.eye, light.place, "the world's casters seen from the light itself");
        let e = b.bearer_eye.expect("his own shadow");
        assert!((e[2] - (2.0 - back)).abs() < 1e-5 && (e[1] - (-1.3 - back * 0.5)).abs() < 1e-5 && e[0] == 1.0, "{e:?}");
        assert_eq!(b.ahead, [0.0, 0.0, 1.0]);
        assert!(super::dot(b.right, b.up).abs() < 1e-6 && super::dot(b.right, b.ahead).abs() < 1e-6);
        let off = engine::looks::Look { shadow_harry: Some(false), ..look };
        assert_eq!(super::beam_frame(&off, &frame).expect("a point light").bearer_eye, None);
        frame.lights[0].carried = None;
        assert_eq!(super::beam_frame(&look, &frame), None);
        assert!(!super::numbers(&look, &frame, 0, 0, None).1, "a light placed in the world casts no shadow");
    }

    /// The looks' and the tracing's shaders read and check as the card's compiler takes them.
    #[test]
    fn the_shaders_are_whole() {
        use wgpu::naga;
        for (name, source) in [
            ("looks", concat!(include_str!("scene.wgsl"), include_str!("facing.wgsl"), include_str!("looks.wgsl"))),
            ("trace", include_str!("trace.wgsl")),
            ("beam", include_str!("beam.wgsl")),
        ] {
            let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
        }
    }
}
