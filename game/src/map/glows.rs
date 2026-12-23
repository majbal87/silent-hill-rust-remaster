// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The lamps' glows (decision GLOWS): each glow of a model group shown, handed over with the group, as the game makes
//! it: a run of upright diamond-shaped quads around the glow's point, textured from the glow picture, facing the
//! camera, in the world's tint by the ambient light.
//!
//! Made once (when the chunks' state is first made): each quad's place around a glow's point, and the glow picture
//! read through the file queue (the engine loads it by its name, `pictures3d/glow`). Each step, per glow shown: each
//! quad of its kind as a decal in the world, its four corners (top, right, left, bottom) the quad's half width and
//! height around its place, across the view (the game sized each quad on the screen by its depth so that it is that
//! big in the world: the size is the world's, the depth buffer and the fog do the rest).
//!
//! Who decided what: the places, sizes, texels and colours are the game's tables and maths. In the fog the game
//! fades a glow's colour once for all its quads, by the fog at the glow's point (`unlit_colour`: the colour handed is
//! that one), and lays the fog's colour over each quad by the fog at the quad's own depth, as over any see-through
//! shape: the renderer's, from the handed fog values (scene.wgsl `written`). Every quad is a shaded, textured shape,
//! which the game dithers. A quad whose place is not more than half a metre before the camera is left out, by the game's
//! own test (`before_the_camera`): so a camera the game puts inside a tree's leaves looks out past them (the
//! reservoir's gate breaking open; docs/notes/leaves-at-the-camera.md). The far cull at the draw table's end was the
//! console's: gone (the depth buffer). The light's own colour on a lit glow (light kinds 1 and 2, from its
//! four normals) is the renderer's, from the handed light.
//!
//! Facts: the translation's gfx/fx/billboard.rs:87-100 (the places), :109-287 (the drawing), gfx/world.rs:111-120
//! (which glows, where), world/enter.rs:424 (made at map entry from the constant tables).

use engine::loads::Loads;
use engine::scene::{self, Blend, Frame, Id, Item, Shape};

use super::chunks::{Entry, READ, ask, take};
use super::meshes;
use crate::GameData;
use crate::environment::{View, WorldLight};
use crate::files::Queue;
use crate::maths::{self, Vector};
use crate::records::pictures3d::{self, GLOW};
use crate::records::tables3d::GlowTables;

/// What is made once for the glows: each quad's place around a glow's point (1/256 metre), the glow picture's read and,
/// once it is read, whether it is in (none handed without it).
#[derive(Clone, Debug, Default)]
pub(super) struct Glows {
    pub(super) places: Option<Vec<Vector>>,
    pub(super) picture: Entry,
    pub(super) made: Option<bool>,
}

/// Each quad around a glow's point: at its distance and angle (x = distance x sine, z = distance x cosine, each
/// shifted down by 12) and its rise, each kept to 16 bits.
pub(super) fn places(data: &GameData, tables: &GlowTables) -> Vec<Vector> {
    tables
        .quads
        .iter()
        .map(|q| {
            let (distance, angle) = (q.distance as i32, q.angle as i32);
            let x = distance.wrapping_mul(maths::sin(data, angle)) >> 12;
            let z = distance.wrapping_mul(maths::cos(data, angle)) >> 12;
            [x as i16 as i32, q.rise as i32, z as i16 as i32]
        })
        .collect()
}

/// Made once: the quads' places worked out and the glow picture asked for.
pub(super) fn make(glows: &mut Glows, data: &GameData, files: &mut Queue, loads: &mut Loads) {
    if glows.places.is_none() {
        glows.places = Some(places(data, &data.tables3d.glows));
    }
    if glows.picture == Entry::None {
        glows.picture = ask::<engine::assets::Picture>(files, loads, &format!("pictures3d/{GLOW}"));
    }
}

/// Once the glow picture is read: taken, and whether it is in kept.
pub(super) fn update(glows: &mut Glows, files: &Queue, loads: &mut Loads) {
    if glows.made.is_some() || glows.picture == Entry::None || glows.picture.state(files) < READ {
        return;
    }
    let picture = take::<engine::assets::Picture>(loads, glows.picture, "the glow picture");
    glows.made = Some(picture.as_ref().is_some_and(pictures3d::is_in));
}

/// Glow kind `kind` (of the tables) at `point` (1/4096 metre) handed over: one decal per quad of the kind, `id` naming
/// each by its quad.
#[allow(clippy::too_many_arguments)]
pub(super) fn hand_over(
    scene: &mut Frame,
    glows: &Glows,
    tables: &GlowTables,
    kind: usize,
    point: Vector,
    light: &WorldLight,
    view: &View,
    id: &dyn Fn(usize) -> Id,
) {
    let (Some(places), Some(true)) = (&glows.places, glows.made) else { return };
    let Some(k) = tables.kinds.get(kind) else { return };
    let across = view.across();
    let colour = scene::tint_from_bytes(unlit_colour(light, view, point));
    let (l, t, r, b) = (k.left as f32, k.top as f32, k.right as f32, k.bottom as f32);
    let first = k.first_quad as usize;
    let point_depth = view_depth(view, point);
    for i in 0..k.count as usize {
        let (Some(q), Some(place)) = (tables.quads.get(first + i), places.get(first + i)) else { continue };
        if !before_the_camera(point_depth.wrapping_add(maths::rotate(&view.world_to_view.rotation, *place)[2])) {
            continue;
        }
        let centre: [i32; 3] = std::array::from_fn(|c| (point[c] >> 4).wrapping_add(place[c]));
        let corners = quad_corners(q.half_width as f32, q.height as f32).map(|(x, y)| {
            std::array::from_fn(|c| scene::metres_from_256ths(centre[c]) + (across[c][0] * x + across[c][1] * y) / 256.0)
        });
        scene.hand_item(Item {
            id: id(i),
            shape: Shape::Decal { corners, places: [[l, t], [r, t], [l, b], [r, b]] },
            picture: meshes::picture(GLOW),
            colour,
            blend: Blend::Opaque,
            dither: true,
            mark: None,
            bands: None,
            lit: true,
            nearer: 0.0,
            ordered_at: None,
            ordered_nearer: None,
            layer: 0,
            cut: false,
            flame: false,
            light: None,
        });
    }
}

/// The view depth of the world place `point` (1/4096 metre), in 1/256 metre.
fn view_depth(view: &View, point: Vector) -> i32 {
    let turned = maths::rotate(&view.world_to_view.rotation, point.map(|c| c >> 4));
    turned[2].wrapping_add(view.world_to_screen_move()[2])
}

/// The game's nearest view depth for a quad, in 1/64 metre: it draws only those deeper (Version 1's
/// gfx/fx/billboard.rs `draw`, `depth > 32`).
const NEAREST: i32 = 32;

/// Whether the game draws a quad whose place is at view depth `depth` (1/256 metre): its depth in whole 1/64 metres is
/// over `NEAREST`.
fn before_the_camera(depth: i32) -> bool {
    depth >> 2 > NEAREST
}

/// A quad's corners across the view (x right, y down, the quad's own units): top (0, -2 height), right (half width,
/// -height), left (-half width, -height), bottom (0, 0).
fn quad_corners(half_width: f32, height: f32) -> [(f32, f32); 4] {
    [(0.0, -2.0 * height), (half_width, -height), (-half_width, -height), (0.0, 0.0)]
}

/// A glow's colour with no light on it: the world's tint by the ambient light, each channel, and in the fog faded by
/// what the fog leaves at the glow's point `point` (1/4096 metre): all, less the ramp's step at the point's view depth
/// (without the fog's intensity). One colour for every quad of the glow, each step held to a byte.
fn unlit_colour(light: &WorldLight, view: &View, point: Vector) -> [u8; 3] {
    let left = light.fog.on.then(|| {
        4096 - ((light.fog.at(view_depth(view, point).wrapping_shl(4)) as i32) << 4)
    });
    std::array::from_fn(|i| {
        let c = ((light.tint[i] as i32).wrapping_mul(light.ambient) >> 12) as u8;
        left.map_or(c, |f| ((c as i32).wrapping_mul(f) >> 12) as u8)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maths::Transform;
    use crate::records::tables3d::{GlowKind, GlowQuad};

    const ONE: i32 = 4096;

    /// The game's sine table as it is shaped.
    fn sine() -> Vec<i16> {
        (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect()
    }

    /// One quad (100 half wide, 50 high) at the glow's point, every kind made of it.
    fn tables() -> GlowTables {
        let quad = GlowQuad { rise: 0, distance: 0, angle: 0, half_width: 100, height: 50 };
        let kind = GlowKind { first_quad: 0, count: 1, light_rise: 0, left: 0, top: 128, right: 63, bottom: 191 };
        GlowTables { quads: vec![quad], kinds: vec![kind.clone(), kind.clone(), kind], normals: Vec::new() }
    }

    fn glows() -> Glows {
        Glows { places: Some(vec![[0; 3]]), picture: Entry::Read, made: Some(true) }
    }

    /// The camera at the origin looking along +z, distance 224; no light, the tint 128, 64, 32 at half ambient.
    fn view_and_light() -> (View, WorldLight) {
        let mut view = View::default();
        view.set_camera(Transform { rotation: [[ONE, 0, 0], [0, ONE, 0], [0, 0, ONE]], translation: [0; 3] });
        let light = WorldLight { tint: [128, 64, 32], ambient: 2048, ..WorldLight::default() };
        (view, light)
    }

    /// A quad's place: x = distance x sine >> 12, z = distance x cosine >> 12, y its rise (quad 0 of the game's table:
    /// distance 102 at angle 1820, rise 89).
    #[test]
    fn quad_place() {
        let data = GameData { sine: sine(), ..GameData::default() };
        let t = GlowTables { quads: vec![GlowQuad { rise: 89, distance: 102, angle: 1820, half_width: 542, height: 387 }], ..GlowTables::default() };
        // sin 1820 = 1404, cos 1820 = -3848: 102 x 1404 = 143208 >> 12 = 34; 102 x -3848 = -392496 >> 12 = -96.
        assert_eq!((maths::sin(&data, 1820), maths::cos(&data, 1820)), (1404, -3848));
        assert_eq!(places(&data, &t), vec![[34, 89, -96]]);
    }

    /// A glow 1000/256 m ahead and 100/256 m right: one decal, its corners (top, right, left, bottom) across the view
    /// around its point, landing where the game drew them (224 x 100 / 1000 = 22.4 pixels a side, 11.2 a rise); the
    /// kind's texels; the glow picture; the tint by the ambient light (128, 64, 32 at half: 64, 32, 16); opaque,
    /// dithered.
    #[test]
    fn a_glow_handed_as_a_decal() {
        let (view, light) = view_and_light();
        let mut scene = Frame::default();
        hand_over(&mut scene, &glows(), &tables(), 1, [100 << 4, 0, 1000 << 4], &light, &view, &|q| Id::of(9, q as u64));
        assert_eq!(scene.items.len(), 1);
        let item = &scene.items[0];
        let Shape::Decal { corners, places } = item.shape else { panic!("a decal") };
        // Each corner seen through the game's view (world to view, aspect included) lands on the game's pixel.
        let m = scene::rotation_from_q12(view.world_to_view.rotation);
        let pixels: Vec<(i32, i32)> = corners
            .iter()
            .map(|c| {
                let v: [f32; 3] = std::array::from_fn(|r| (0..3).map(|k| m[r][k] * c[k]).sum());
                ((v[0] * 224.0 / v[2]).round() as i32, (v[1] * 224.0 / v[2]).round() as i32)
            })
            .collect();
        assert_eq!(pixels, [(22, -22), (45, -11), (0, -11), (22, 0)]);
        assert_eq!(places, [[0.0, 128.0], [63.0, 128.0], [0.0, 191.0], [63.0, 191.0]]);
        assert_eq!((item.id, item.picture.as_str()), (Id::of(9, 0), "pictures3d/glow"));
        assert_eq!(item.colour, scene::tint_from_bytes([64, 32, 16]));
        assert_eq!((item.blend, item.dither, item.mark, item.cut), (Blend::Opaque, true, None, false));
    }

    /// In the fog a glow's colour is faded once for all its quads, by the fog at its point: the tint by the ambient
    /// light (64, 32, 16), times all less 16 x the ramp's step at the point's view depth, shifted down by 12. The fog
    /// 4 to 5 metres (near 1024, shift 10: a step every 8/256 m); the point 3 m ahead (depth 768, step 96) where the
    /// ramp is 200: 4096 - 3200 = 896 left, so 64 x 896 >> 12 = 14, 32 -> 7, 16 -> 3. A quad nearer or farther than the
    /// point takes the same colour. With the fog off: the colour as it is.
    #[test]
    fn a_glows_colour_is_faded_by_the_fog_at_its_point() {
        let (view, mut light) = view_and_light();
        light.fog.on = true;
        light.fog.near = 1024;
        light.fog.shift = 10;
        light.fog.ramp[96] = 200;
        light.fog.ramp[97] = 255;
        light.fog.intensity = 1000;
        let mut t = tables();
        t.quads.push(GlowQuad { rise: 0, distance: 0, angle: 0, half_width: 10, height: 10 });
        t.kinds[2].count = 2;
        let g = Glows { places: Some(vec![[0, 0, 0], [0, 0, 8]]), ..glows() };
        let mut scene = Frame::default();
        hand_over(&mut scene, &g, &t, 2, [0, 0, 768 << 4], &light, &view, &|q| Id::of(9, q as u64));
        assert_eq!(scene.items.len(), 2);
        assert!(scene.items.iter().all(|i| i.colour == scene::tint_from_bytes([14, 7, 3])), "{:?}", scene.items[1].colour);
        light.fog.on = false;
        scene.items.clear();
        hand_over(&mut scene, &g, &t, 2, [0, 0, 768 << 4], &light, &view, &|q| Id::of(9, q as u64));
        assert_eq!(scene.items[0].colour, scene::tint_from_bytes([64, 32, 16]));
    }

    /// The game's near test, a quad at a time by its own place (not its glow's point): over 32 in 1/64 metre is drawn
    /// (131 of 256: 32, left out; 132: 33, drawn), nearer or behind the camera is not; each keeps its own id.
    #[test]
    fn a_quad_at_the_camera_is_left_out() {
        let (view, light) = view_and_light();
        let mut t = tables();
        t.kinds[1].count = 4;
        let g = Glows { places: Some(vec![[0, 0, -9], [0, 0, -8], [0, 0, -400], [0, 0, 100]]), ..glows() };
        t.quads = vec![t.quads[0].clone(); 4];
        let mut scene = Frame::default();
        hand_over(&mut scene, &g, &t, 1, [0, 0, 140 << 4], &light, &view, &|q| Id::of(9, q as u64));
        assert_eq!(scene.items.iter().map(|i| i.id).collect::<Vec<_>>(), [Id::of(9, 1), Id::of(9, 3)]);
    }

    /// Nothing before the glow picture is in, nothing when it is missing; a kind's quads one item each.
    #[test]
    fn handed_once_the_picture_is_in() {
        let (view, light) = view_and_light();
        let mut scene = Frame::default();
        for made in [None, Some(false)] {
            hand_over(&mut scene, &Glows { made, ..glows() }, &tables(), 1, [0, 0, 1000 << 4], &light, &view, &|q| Id::of(9, q as u64));
        }
        assert!(scene.items.is_empty());
        let mut t = tables();
        t.quads.push(GlowQuad { rise: 0, distance: 0, angle: 0, half_width: 10, height: 10 });
        t.kinds[2].count = 2;
        let g = Glows { places: Some(vec![[0; 3]; 2]), ..glows() };
        hand_over(&mut scene, &g, &t, 2, [0, 0, 1000 << 4], &light, &view, &|q| Id::of(9, q as u64));
        assert_eq!(scene.items.iter().map(|i| i.id).collect::<Vec<_>>(), [Id::of(9, 0), Id::of(9, 1)]);
    }
}
