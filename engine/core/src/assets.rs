// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The ready-to-draw records the disc reader writes once and the renderer reads by name: meshes, pictures and
//! skeletons, in our own format (engine::named), never the console's. Everything is real 3D: f32 positions and
//! normals, indices, materials as data. A mesh keeps the original's exact values (whole-unit corners are exact in
//! f32, texel places are kept in texels, the original's corner shades are kept as colours). A record's fields go by
//! name (engine::named), so one is added or left out without the rest moving.
//!
//! The game asks for these by the names in game/src/map/meshes.rs (`meshes/...`, `pictures3d/...`).

use crate::named::{Leaf, Named, Record, Visitor};
use crate::scene::Blend;

/// A mesh: corners, triangles and the materials its parts use.
///
/// Corners are kept as flat lists, one entry per corner (`positions` and `normals` 3 numbers each, `places` 2,
/// `colours` 4, `bones` 1), so the renderer uploads them as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    /// x, y, z per corner, in metres on the game's own axes (the game's whole units / 256 for rooms and models).
    pub positions: Vec<f32>,
    /// x, y, z per corner, at the game's own length (the disc's normal over 128: 0.99 for nearly every corner, far
    /// shorter on a few models, and the game's light takes the length as it is); one long where built from the faces
    /// where the original kept none.
    pub normals: Vec<f32>,
    /// u, v per corner, in texels of the material's picture (exact: the original's whole texel places).
    pub places: Vec<f32>,
    /// r, g, b, a per corner: the original's own shade of the corner (128 = as the picture is).
    pub colours: Vec<u8>,
    /// The bone each corner is bent by (an index into the character's bones); 0 for a mesh that is not bent.
    pub bones: Vec<u16>,
    /// Three corners per triangle. A quad of the original is two triangles with its own diagonal.
    pub indices: Vec<u32>,
    /// Runs of `indices` drawn with one material (and, for rooms, one of the game's groups).
    pub parts: Vec<MeshPart>,
    pub materials: Vec<Material>,
    /// The box around every corner: least x, y, z then most x, y, z (metres).
    pub bounds: [f32; 6],
    /// Per corner: how many of the mesh's surfaces lying in the same plane under its face the game draws before it
    /// (0 for most; empty for a mesh without any). Where two surfaces lie in one plane (a notepad on a counter, a
    /// picture on a wall) the game's drawing order decides which is seen; the renderer draws each step of the stack
    /// nearer in depth only, so the one the game draws last is seen. See convert/src/meshes.rs `stacks`.
    pub stacks: Vec<u8>,
}

/// A run of a mesh's triangles drawn with one material.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MeshPart {
    pub material: u32,
    /// The first index and how many indices (a multiple of 3).
    pub first: u32,
    pub count: u32,
    /// The game's group number in a room (its areas and cells choose which groups are seen); 0 elsewhere.
    pub group: u16,
    /// How far back the game's drawing order puts the part's faces among faces at one depth, in its own steps (0 the
    /// nearest): of two faces of two things lying in one plane, the one less far back is drawn over the other; with
    /// the same, the one of the thing handed over first. Within one mesh `Mesh::stacks` already holds the order.
    pub behind: u8,
}

/// How a part is drawn: its picture, which colour row of it, the game's blend, and its flags.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Material {
    /// The picture record's name (`pictures3d/...`); empty for a part with no picture.
    pub picture: String,
    /// The layer of the picture drawn (the game's colour row; which row is the game's choice, kept as data).
    pub layer: u32,
    /// The game's own blend for the part's see-through texels (the opaque texels are always opaque).
    pub blend: Blend,
    /// The part's picture has see-through texels (drawn with `blend`) or clear ones (cut out).
    pub see_through: bool,
    /// The original drew this part dithered (shaded or tinted shapes): the renderer lays a dithered write by it.
    pub dither: bool,
    /// Where the game draws the part among the faces around it whatever its own depth, as a view depth in metres (a
    /// fixed place of its drawing order, as `scene::Item::ordered_at`): it is seen where nothing stands nearer than
    /// that, and blends after what is ordered farther. 0: at its own depth.
    pub ordered_at: f32,
    /// The game draws the part flat (a model of its flat modes: the sewers' water, the light on the merry-go-round's
    /// centre): in its corners' own colour, with no light and no fog laid on it (Version 1's gfx/mesh.rs
    /// `draw_flat_mesh`).
    pub flat: bool,
}

/// A picture as layers of the same size, one per colour row: 8-bit red, green, blue and a mark in alpha (0 clear,
/// 128 see-through, 255 solid). The red, green and blue are the original's 5-bit values widened exactly
/// (c << 3 | c >> 2), so the original's 15-bit colour is c >> 3.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    /// width x height x 4 bytes per layer, layer after layer.
    pub texels: Vec<u8>,
}

/// A character's skeleton: each bone's parent and its place at rest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skeleton {
    /// The parent bone of each bone; -1 for a root.
    pub parents: Vec<i16>,
    /// 12 numbers per bone: the 3x3 rotation row by row, then the place (metres), relative to its parent.
    pub rest: Vec<f32>,
}

/// The blend as a number in the records (our own order).
fn blend_code(b: Blend) -> u8 {
    match b {
        Blend::Opaque => 0,
        Blend::Add => 1,
        Blend::Subtract => 2,
        Blend::Average => 3,
        Blend::AddQuarter => 4,
        Blend::SubtractHeld => 5,
    }
}

fn blend_of(code: u8) -> Blend {
    match code {
        1 => Blend::Add,
        2 => Blend::Subtract,
        3 => Blend::Average,
        4 => Blend::AddQuarter,
        5 => Blend::SubtractHeld,
        _ => Blend::Opaque,
    }
}

impl Named for Mesh {
    fn visit(&mut self, v: &mut dyn Visitor) {
        use crate::named::Field;
        self.positions.visit_field("positions", v);
        self.normals.visit_field("normals", v);
        self.places.visit_field("places", v);
        self.colours.visit_field("colours", v);
        self.bones.visit_field("bones", v);
        self.indices.visit_field("indices", v);
        self.parts.visit_field("parts", v);
        self.materials.visit_field("materials", v);
        self.bounds.visit_field("bounds", v);
        self.stacks.visit_field("stacks", v);
    }
}

impl Record for Mesh {
    const KIND: &'static str = "meshes";
}

impl Named for MeshPart {
    fn visit(&mut self, v: &mut dyn Visitor) {
        v.leaf("material", Leaf::U32(&mut self.material));
        v.leaf("first", Leaf::U32(&mut self.first));
        v.leaf("count", Leaf::U32(&mut self.count));
        v.leaf("group", Leaf::U16(&mut self.group));
        v.leaf("behind", Leaf::U8(&mut self.behind));
    }
}

impl Named for Material {
    fn visit(&mut self, v: &mut dyn Visitor) {
        v.leaf("picture", Leaf::Text(&mut self.picture));
        v.leaf("layer", Leaf::U32(&mut self.layer));
        let mut blend = blend_code(self.blend);
        v.leaf("blend", Leaf::U8(&mut blend));
        self.blend = blend_of(blend);
        v.leaf("see_through", Leaf::Bool(&mut self.see_through));
        v.leaf("dither", Leaf::Bool(&mut self.dither));
        v.leaf("ordered_at", Leaf::F32(&mut self.ordered_at));
        v.leaf("flat", Leaf::Bool(&mut self.flat));
    }
}

impl Named for Picture {
    fn visit(&mut self, v: &mut dyn Visitor) {
        v.leaf("width", Leaf::U32(&mut self.width));
        v.leaf("height", Leaf::U32(&mut self.height));
        v.leaf("layers", Leaf::U32(&mut self.layers));
        v.leaf("texels", Leaf::Bytes(&mut self.texels));
    }
}

impl Record for Picture {
    const KIND: &'static str = "pictures3d";
}

impl Named for Skeleton {
    fn visit(&mut self, v: &mut dyn Visitor) {
        use crate::named::Field;
        self.parents.visit_field("parents", v);
        self.rest.visit_field("rest", v);
    }
}

impl Record for Skeleton {
    const KIND: &'static str = "skeletons";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::named::{decode, encode};

    #[test]
    fn a_mesh_comes_back_whole() {
        let mut mesh = Mesh {
            positions: vec![0.0, 1.0, 2.0, 3.5, -4.0, 0.25, 1.0, 1.0, 1.0],
            normals: vec![0.0, -1.0, 0.0, 0.0, -1.0, 0.0, 0.0, -1.0, 0.0],
            places: vec![0.0, 0.0, 63.0, 0.0, 0.0, 31.0],
            colours: vec![128; 12],
            bones: vec![0, 1, 1],
            indices: vec![0, 1, 2],
            parts: vec![MeshPart { material: 0, first: 0, count: 3, group: 7, behind: 33 }],
            materials: vec![Material {
                picture: "pictures3d/TEST".into(),
                layer: 2,
                blend: Blend::Subtract,
                see_through: true,
                dither: true,
                ordered_at: 20.0,
                flat: true,
            }],
            bounds: [0.0, -4.0, 0.25, 3.5, 1.0, 2.0],
            stacks: vec![0, 1, 0],
        };
        let bytes = encode(&mut mesh).unwrap();
        assert_eq!(decode::<Mesh>(&bytes).unwrap(), mesh);
    }

    #[test]
    fn pictures_and_skeletons_come_back_whole() {
        let mut picture = Picture { width: 2, height: 1, layers: 2, texels: (0..16).collect() };
        assert_eq!(decode::<Picture>(&encode(&mut picture).unwrap()).unwrap(), picture);
        let mut skeleton = Skeleton { parents: vec![-1, 0], rest: (0..24).map(|i| i as f32).collect() };
        assert_eq!(decode::<Skeleton>(&encode(&mut skeleton).unwrap()).unwrap(), skeleton);
    }

    #[test]
    fn every_blend_keeps_its_code() {
        for b in [Blend::Opaque, Blend::Add, Blend::Subtract, Blend::Average, Blend::AddQuarter] {
            assert_eq!(blend_of(blend_code(b)), b);
        }
    }
}
