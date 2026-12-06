// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! HDR: the picture with light brighter than white on a screen with room above white (the owner, Nov 15; its settings:
//! engine::hdr). With it off, or on a screen with no room above white, the renderer draws today's picture exactly, by
//! today's pipelines; nothing here runs.
//!
//! **What goes above white, and why.** Only light the game's own drawing makes, each by its own rule (hdr.wgsl):
//! - the game's light past white: where the game's colours times its light, or its added layers, go past the white the
//!   picture is held at, that light. The scene's draws write a second picture with no hold at white (`over`); over less
//!   the scene is the light the hold took.
//! - the lights the game draws as their own layer (the flashlight's flare, a fire's flames, a muzzle flash, the
//!   lighter...): each draw of one is named by the game (`Item::light`), and writes its share beside the picture
//!   (`layer`) with its kind's Glow; the share shows 1 + Glow times.
//! - the light the frame's source (the flashlight, the lighter, a place's lamp, a shot's flash, the day) puts on walls,
//!   floor and characters: each lit draw writes its colour's share above the colour it would have unlit, and how much
//!   the lit area lifts it there (`lit`), from how far the game's own light formula says the source reached it.
//! - Bright surfaces: a world surface's own bright light lifted; the 2D lifts of a menu, a close-up... and of the
//!   game's text in play.
//!
//! The game light, Bright surfaces and the lit area show only where the game lays its Brightness Level grey over the
//! world (the dark places), as the owner tuned them; the light layers and the 2D lifts everywhere.
//!
//! **The room above white.** HDR PEAK's share of the screen's headroom (how many times white it can show now), against
//! the screen's own peak (engine::hdr `Hdr::headroom`). Each channel above white is fitted into it: x = L - 1 shows as 1 + x (H - 1) /
//! (x + H - 1), so nothing passes the room and brighter stays brighter.
//!
//! **The planes.** Beside the scene, three 16-bit pictures the scene's draws write as they write the scene (`over`,
//! `layer`, `lit`), carried by the same blends; beside the graded picture one 8-bit picture the 2D writes (`left`: what
//! is left of the 3D's light under the 2D, which pixels are text, where the item view's 3D shows). The final pass
//! (hdr.wgsl `fs_final_hdr`) lays the lights over today's picture and writes light, linear, above 1 where it is
//! brighter than white.

use engine::draw2d::Shows;
use engine::hdr::{Lift, Look, ProfileLook};
use engine::scene::{Frame, LightKind};

/// HDR on for the coming pictures: the room above white (1: none: today's picture), and the profile's look.
#[derive(Clone, Debug, PartialEq)]
pub struct HdrOn {
    pub headroom: f32,
    pub look: ProfileLook,
}

/// The planes' formats.
pub(crate) const PLANE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub(crate) const LEFT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Bright surfaces' knee, in light (1 = white): the owner's (HDR Viewer's 0.3).
const KNEE: f32 = 0.3;
/// The pool's edge in the game's light values: the most the spill adds (the game's 48).
const SPILL: f32 = 48.0;

/// The numbers the final pass reads (hdr.wgsl `HdrNumbers`).
pub(crate) const NUMBERS_BYTES: usize = 48;
const GAME_LIGHT: u32 = 1;
const QUAD: u32 = 2;
const LIFTED: u32 = 4;

/// The look at a frame's place, kept while the place stays.
#[derive(Default)]
pub(crate) struct AtPlace {
    place: Option<String>,
    look: Option<Look>,
}

impl AtPlace {
    pub(crate) fn of<'a>(&'a mut self, on: &HdrOn, place: &str) -> &'a Look {
        if self.place.as_deref() != Some(place) || self.look.is_none() {
            self.place = Some(place.to_string());
            self.look = Some(on.look.at(place));
        }
        self.look.as_ref().expect("made above")
    }

    /// Forget the kept look (the look given changed).
    pub(crate) fn forget(&mut self) {
        self.place = None;
        self.look = None;
    }
}

/// The game lays its Brightness Level grey over this frame's world (the dark places).
pub(crate) fn quad(frame: &Frame) -> bool {
    frame.screen_effects && frame.environment.brightness > 0.0
}

/// Whether the final pass (hdr.wgsl `fs_final_hdr`) reads anything of the planes beside the scene on a frame showing
/// `shows`, with one of the light layers HDR takes among its 3D's draws or not (`layers`). Without, the scene is drawn as
/// without HDR and only the light layers' plane is cleared, which the final pass reads the same:
/// - the over picture's light (the game's light past white), Bright surfaces' world and the lit area are read only where
///   the game lays its grey, in play (`QUAD`);
/// - the over picture's fourth value (the world) is read besides only by the 2D's lift, never where the world shows: in
///   play that is the text's alone (`ProfileLook::lifts`: the picture none), and the world never shows under the
///   game's text (the 2D's `left`: a write of text is a draw over the 3D, its fourth value 1, and no later write takes
///   that below the text's mark);
/// - the light layers' share is none without a light layer among the 3D's draws (a 2D light adds its own after the
///   3D, onto the cleared plane as onto the scene's);
/// - so the over and lit planes, whatever they hold from an earlier picture, change nothing.
pub(crate) fn planes_read(frame: &Frame, shows: Shows, layers: bool) -> bool {
    layers || shows != Shows::Play || quad(frame)
}

/// Whether HDR's pixel program draws the 3D otherwise than today's on a picture with the jitter's numbers `jitter` and
/// the looks' `look_flags` (scene.wgsl `lights_of` against `colour_of`, looks.wgsl `opaque_looks`): with the 3D's dots
/// whole (`colour_of` takes each dithered write's dot at its middle, `lights_of` at the pixel) or a look's view of its
/// shadows or its grounding (today's alone shows it). Such a picture's scene is drawn by HDR's pipelines whatever its
/// final pass reads (`planes_read`), as before.
pub(crate) fn drawn_otherwise(jitter: &crate::picture::JitterNumbers, look_flags: u8) -> bool {
    let dots_whole = jitter[0] > 0.0 && jitter[8] > 0.5 && jitter[8] < 1.5 && jitter[3] < 0.5;
    dots_whole || look_flags & (crate::looks::SHOW_SHADOW | crate::looks::SHOW_GROUND) != 0
}

/// The lit area of the frame's light source, for the scene's view (scene.wgsl `View::lit_area`): its Strength, and the
/// edge and the fade's width in the game's light values over the unlit base; none (0) where it has none: no light,
/// no source said, its Strength 0, or not a dark place.
pub(crate) fn lit_area(look: &Look, frame: &Frame) -> [f32; 4] {
    let Some(light) = frame.lights.first() else { return [0.0; 4] };
    let Some(lit) = look.lit_of(light.source).filter(|l| l.strength > 0.0) else { return [0.0; 4] };
    if !quad(frame) {
        return [0.0; 4];
    }
    // The most the source adds over the unlit base: the cap less the ambient light (the game's 128ths).
    let env = &frame.environment;
    let cap = match light.kind {
        LightKind::Point => (env.brightest * 128.0).floor().min(255.0),
        LightKind::Spot => 255.0,
    };
    let top = cap - (env.ambient * 128.0).floor().min(cap);
    let (edge, width) = reach(top, lit.reach, lit.softness);
    [lit.strength, edge, width, 0.0]
}

/// The lit area's edge (no change at or below it) and the fade's width above it, in the game's light values, for a
/// source that adds up to `top`, by Reach and Softness (%): the owner's rule (HDR Viewer's `lit_reach`).
fn reach(top: f32, reach: f32, softness: f32) -> (f32, f32) {
    let r = reach / 100.0;
    let pool = SPILL.min(top / 2.0);
    let edge = if r >= 0.5 { pool * (2.0 - 2.0 * r) } else { top - (0.1 + 1.8 * r) * (top - pool) };
    (edge, softness / 100.0 * (top - edge).max(0.0))
}

/// The final pass's numbers for a frame showing `shows`, its picture's and its text's lifts `lifts`
/// (engine::hdr `ProfileLook::lifts`), at room `headroom`; a screen of the app's own over the game (`Shows::Covered`):
/// today's picture, as with no room above white (Version 1 draws no light there).
pub(crate) fn numbers(look: &Look, lifts: [Lift; 2], frame: &Frame, shows: Shows, headroom: f32) -> [u8; NUMBERS_BYTES] {
    let mut flags = 0;
    if look.game_light {
        flags |= GAME_LIGHT;
    }
    if quad(frame) && shows == Shows::Play {
        flags |= QUAD;
    }
    let [picture, text] = lifts;
    if picture.lift > 0.0 || text.lift > 0.0 {
        flags |= LIFTED;
    }
    let headroom = if shows == Shows::Covered { 1.0 } else { headroom };
    let a = [headroom, KNEE, look.bright_surfaces, 0.0];
    let lift = [picture.lift, picture.start / 100.0, text.lift, text.start / 100.0];
    let mut bytes = [0u8; NUMBERS_BYTES];
    for (k, v) in a.iter().chain(&lift).enumerate() {
        bytes[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    bytes[32..36].copy_from_slice(&flags.to_le_bytes());
    bytes
}

/// The steps the final pass (hdr.wgsl `fs_final_hdr`) can take on a picture showing `shows`, with its picture's and its
/// text's lifts `lifts`, the game's text among its 2D draws or not (`text`), and a light layer among its 3D's draws or
/// its 2D's or not (`layers`): its pipeline is made for them (gpu::picture `OutputPaths::with_steps`; hdr.wgsl
/// `HDR_LIFT` ... `HDR_LIT_AREA`). A step left out changes no pixel of such a picture:
/// - the 2D's lift (step 1) with no lift of the picture's part and no text drawn: the text's lift is taken only where a
///   draw of text lies (the 2D's `left`, cleared to none of it; only a draw of text sets it), the picture's of 0 returns
///   the pixel as it is (`lift_2d`);
/// - Bright surfaces, the lit area and the game's light past white (steps 2, 4, 5) without the grey (`QUAD`, by the same
///   test as `numbers`); step 5 without Game light (`GAME_LIGHT`);
/// - the light layers (step 3) with none drawn: their plane is cleared (the scene pass, or `clear_layer`) and only a
///   light layer's draw writes a share into it;
/// - the lit area (step 4) where the frame's source has none (`lit_area`): every draw's share is written with no
///   Strength, and the step reads none.
pub(crate) fn steps(look: &Look, lifts: [Lift; 2], frame: &Frame, shows: Shows, text: bool, layers: bool) -> [bool; 5] {
    let [picture, text_lift] = lifts;
    let grey = quad(frame) && shows == Shows::Play;
    [picture.lift > 0.0 || (text_lift.lift > 0.0 && text), grey, look.game_light, layers, lit_area(look, frame)[0] > 0.0]
}

/// The planes, sized to the picture, and the final pass's group reading them.
pub(crate) struct Planes {
    pub size: [u32; 2],
    pub over: wgpu::TextureView,
    pub layer: wgpu::TextureView,
    pub lit: wgpu::TextureView,
    pub left: wgpu::TextureView,
    pub group: wgpu::BindGroup,
}

impl Planes {
    pub(crate) fn new(gpu: &crate::Gpu, layout: &wgpu::BindGroupLayout, size: [u32; 2], scene: &wgpu::TextureView, numbers: &wgpu::Buffer) -> Planes {
        let make = |label: &str, format| {
            gpu.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let (over, layer, lit, left) = (make("hdr over", PLANE), make("hdr layer", PLANE), make("hdr lit", PLANE), make("hdr left", LEFT));
        fn view(binding: u32, v: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) }
        }
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hdr"),
            layout,
            entries: &[
                view(4, &over),
                view(5, &layer),
                view(6, &lit),
                view(7, &left),
                view(8, scene),
                wgpu::BindGroupEntry { binding: 9, resource: numbers.as_entire_binding() },
            ],
        });
        Planes { size, over, layer, lit, left, group }
    }
}

/// The final pass's group layout of the planes and numbers (hdr.wgsl group 1, from binding 4: output.wgsl has 0 and 1).
pub(crate) fn layout(gpu: &crate::Gpu) -> wgpu::BindGroupLayout {
    let fragment = wgpu::ShaderStages::FRAGMENT;
    let texture = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: fragment,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("hdr"),
        entries: &[
            texture(4),
            texture(5),
            texture(6),
            texture(7),
            texture(8),
            wgpu::BindGroupLayoutEntry {
                binding: 9,
                visibility: fragment,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reach_as_the_owner_tuned() {
        // The flashlight (top 255) at Reach 75 %, Softness 50 %: the edge at the pool's half, S 24.
        let (edge, width) = reach(255.0, 75.0, 50.0);
        assert_eq!(edge, 24.0);
        assert_eq!(width, 0.5 * (255.0 - 24.0));
        // Reach 0: the pool's brightest tenth.
        assert!((reach(255.0, 0.0, 0.0).0 - (255.0 - 0.1 * (255.0 - 48.0))).abs() < 1e-3);
    }
}
