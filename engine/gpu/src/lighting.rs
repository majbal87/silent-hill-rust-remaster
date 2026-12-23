// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only

//! The light and the fog as the card takes them: the frame's environment and its light written into the view's record,
//! a character's fog worked out once for the whole character as the game does, and what is far enough to be wholly
//! fogged left out.
//!
//! **The fog** comes from the game's own values per area (`scene::Fog`): its ramp (the game's 17-point curve over its
//! near distance, as the game builds it), read per corner by the entry for the corner's view depth (scene.wgsl
//! `fog_entry`), with the game's intensity, its colour, on or off. The draw distance is the game's: it draws nothing past
//! the fog's far distance (`Fog::drawn_to`; V2's gfx/mesh.rs `visible_quad`). A room, model or character wholly past it
//! is not drawn at all, and what straddles it is cut there at each pixel (scene.wgsl `colour_of`).
//!
//! **The characters' fog** is the game's rule, in two parts. Each part's light (the ambient and the handed light) is
//! faded by the fog's ramp at its bone's view depth, inside the light's own sum (scene.wgsl `character_light`,
//! `part_fade`; Version 1's gfx/mesh.rs `draw_lit_model`, `set_point_light`: the light's strength faded before it is
//! held and shared out, the back colour faded again); then one amount of the fog's colour is added
//! over the whole character, at the middle of its bones' depths, taken toward the player's middle when the player stands
//! up to four metres in front of it (V2's anim/skeleton.rs:326-363, the fog box).
//!
//! **The light** is the frame's first light: its place, its direction, its colour (the game's colour rows) and the
//! strength the game set (`Light::strength`), each corner lit by the game's own formula (scene.wgsl `game_shade`,
//! `character_light`, `game_light_at`).
//!
//! Fixed numbers, who decided them: the characters' rule's 0.2 m, 0.1 m, 4.1 m and 4 m (the game's 0x33, 0x1A, 0x41A,
//! 1024 in 256ths).

use engine::scene::{Character, Environment, Fog, Light, LightKind, Transform};

use crate::camera;

/// The bytes of the view's record (scene.wgsl `View`).
pub const VIEW_BYTES: usize = 18 * 16;

/// The light the frame is lit by: its first. The game hands over one light today (its world light: the flashlight or
/// the scene's own, game/src/map/mod.rs `hand_over_light`).
pub fn light_of(lights: &[Light]) -> Option<&Light> {
    lights.first()
}

/// The view's record: the camera (`rows`, `lens`), the fog, the game's own light values (the ambient light, the
/// brightest, the strength the game set, the light's kind), the tint and the light; last, the lens's move (`pick`:
/// none for a picture, `camera::GamePixel`'s for the picture of one of the game's pixels); then the jitter's numbers
/// (gpu::picture `jitter_numbers`; all 0: none); then HDR's lit area of the light's source (gpu::hdr `lit_area`; none
/// without HDR); then Steady 3D's numbers (gpu::picture `steady_numbers`; all 0: the 3D steady); last the camera's own
/// place `eye` (the rows undone would take the picture's aspect with the turn: scene.wgsl `drawn_at`).
#[allow(clippy::too_many_arguments)]
pub fn view_bytes(rows: &[[f32; 4]; 3], eye: [f32; 3], lens: &camera::Lens, pick: [f32; 2], environment: &Environment, light: Option<&Light>, jitter: crate::picture::JitterNumbers, lit_area: [f32; 4], steady: [f32; 4]) -> [u8; VIEW_BYTES] {
    let mut v: Vec<f32> = Vec::with_capacity(VIEW_BYTES / 4);
    v.extend(rows.iter().flatten().copied());
    v.extend([lens.fx, lens.fy, lens.near, 0.0]);
    let fog = &environment.fog;
    v.extend([fog.colour[0], fog.colour[1], fog.colour[2], fog_on(fog) as u8 as f32]);
    v.extend([fog.step, fog.ramp.len() as f32, fog.intensity, fog.drawn_to().unwrap_or(0.0)]);
    let kind = match light.map(|l| l.kind) {
        None => 0.0,
        Some(LightKind::Point) => 1.0,
        Some(LightKind::Spot) => 2.0,
    };
    v.extend([environment.ambient, environment.brightest, light.map_or(0.0, |l| l.strength), kind]);
    let tint = environment.tint;
    v.extend([tint[0], tint[1], tint[2], 0.0]);
    match light {
        Some(l) => {
            let d = unit(l.direction).unwrap_or([0.0; 3]);
            v.extend([l.place[0], l.place[1], l.place[2], 0.0]);
            v.extend([d[0], d[1], d[2], 0.0]);
            v.extend([l.colour[0], l.colour[1], l.colour[2], 0.0]);
        }
        None => v.extend([0.0; 12]),
    }
    v.extend([pick[0], pick[1], 0.0, 0.0]);
    v.extend(jitter);
    // HDR's lit area of the light's source (gpu::hdr `lit_area`; none without HDR).
    v.extend(lit_area);
    v.extend(steady);
    v.extend([eye[0], eye[1], eye[2], 0.0]);
    debug_assert_eq!(v.len() * 4, VIEW_BYTES);
    let mut bytes = [0u8; VIEW_BYTES];
    for (b, x) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(v) {
        b.copy_from_slice(&x.to_le_bytes());
    }
    bytes
}

/// Whether the game's fog is on as the card takes it (the view's `fog_colour.w`): on, with a step to read its ramp by.
pub fn fog_on(fog: &Fog) -> bool {
    fog.on && fog.step > 0.0
}

/// The ramp as the card reads it (at least one entry, so the buffer is never empty), into `bytes`.
pub fn ramp_bytes(fog: &Fog, bytes: &mut Vec<u8>) {
    bytes.clear();
    bytes.extend(fog.ramp.iter().flat_map(|x| x.to_le_bytes()));
    if bytes.is_empty() {
        bytes.extend(0f32.to_le_bytes());
    }
}

/// The view depths of the eight corners of the world box `bounds` (least x, y, z, then most) of a mesh placed by
/// `world`.
fn corner_depths<'a>(rows: &'a [[f32; 4]; 3], world: &'a Transform, bounds: &'a [f32; 6]) -> impl Iterator<Item = f32> + 'a {
    camera::box_corners(world, bounds).map(move |c| camera::in_view(rows, c)[2])
}

/// The world box `bounds` of a mesh placed by `world`: its nearest view depth.
pub fn nearest_depth(rows: &[[f32; 4]; 3], world: &Transform, bounds: &[f32; 6]) -> f32 {
    corner_depths(rows, world, bounds).fold(f32::INFINITY, f32::min)
}

/// The farthest view depth of the box `bounds` placed by `world`.
pub fn farthest_depth(rows: &[[f32; 4]; 3], world: &Transform, bounds: &[f32; 6]) -> f32 {
    corner_depths(rows, world, bounds).fold(f32::NEG_INFINITY, f32::max)
}

/// A character's fog (0 .. 1), the game's rule: the fog at the middle of its bones' view depths, taken toward the
/// player's middle (`fog.focus`) when the player stands up to about four metres in front of it.
pub fn character_fog(rows: &[[f32; 4]; 3], fog: &Fog, character: &Character) -> f32 {
    if !fog.on || character.bones.is_empty() {
        return 0.0;
    }
    let depths = character.bones.iter().map(|b| camera::in_view(rows, b.translation)[2]);
    let (near, far) = depths.fold((f32::INFINITY, f32::NEG_INFINITY), |(n, f), z| (n.min(z), f.max(z)));
    fog.at(fog_depth(near, far, fog.focus.map(|p| camera::in_view(rows, p)[2])))
}

/// The depth a character between view depths `near` and `far` is fogged at, with the player at view depth `player`.
pub fn fog_depth(near: f32, far: f32, player: Option<f32>) -> f32 {
    const M: f32 = 1.0 / 256.0;
    let mut depth = (near + far) / 2.0;
    let front = depth - (far - near) / 2.0;
    let limit = front - 51.0 * M;
    if let Some(h) = player
        && h >= front - 1050.0 * M
    {
        if h < front - 26.0 * M {
            let weight = (h - (front - 1050.0 * M)) / (1024.0 * M);
            depth += (limit - depth) * weight;
        } else if h < depth {
            depth = h;
        }
    }
    depth.max(4.0 * M)
}

fn unit(a: [f32; 3]) -> Option<[f32; 3]> {
    let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    (n > 1e-6).then(|| a.map(|v| v / n))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fog() -> Fog {
        Fog { on: true, near: 4.0, far: 5.0, colour: [0.5; 3], ramp: vec![0.0, 0.0, 0.5, 1.0], step: 1.0, intensity: 0.0, focus: None }
    }

    #[test]
    fn the_ramp_is_read_between_its_entries_and_is_whole_past_its_end() {
        let f = fog();
        assert_eq!(f.at(0.5), 0.0);
        assert_eq!(f.at(2.0), 0.5);
        assert_eq!(f.at(2.5), 0.75);
        assert_eq!(f.at(3.5), 1.0);
        assert_eq!(f.at(40.0), 1.0);
        assert_eq!(f.whole(), Some(4.0));
        assert_eq!(Fog { intensity: 0.25, ..fog() }.at(2.0), 0.75);
        assert_eq!(Fog { on: false, ..fog() }.at(40.0), 0.0);
    }

    /// The game's rule for a character's fog depth: its middle; the player a metre in front of it pulls it a quarter
    /// of the way from the middle toward just before its front; the player within its front half: the player's depth.
    #[test]
    fn a_characters_fog_depth() {
        assert_eq!(fog_depth(10.0, 11.0, None), 10.5);
        assert_eq!(fog_depth(10.0, 11.0, Some(2.0)), 10.5);
        let pulled = fog_depth(10.0, 11.0, Some(10.0 - 1050.0 / 256.0 + 1.0));
        let limit = 10.0 - 51.0 / 256.0;
        assert!((pulled - (10.5 + (limit - 10.5) * 0.25)).abs() < 1e-4, "{pulled}");
        assert_eq!(fog_depth(10.0, 11.0, Some(10.2)), 10.2);
    }
}
