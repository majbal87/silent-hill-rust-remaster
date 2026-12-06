// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The model libraries, converted once (decisions SCENE, NOCAP): a map's global models, a character's body parts and
//! the other model files, each one record `models/<FOLDER-NAME>` (`models/BG-THR_GLB`, `models/CHARA-HERO`) holding
//! its materials, its models and the order its models are drawn in, every list as long as the file's own data makes
//! it (no fixed count).
//!
//! A model is one or more meshes. A mesh's corners are kept as the file has them (model space, whole units); its
//! primitives name their corners and their shades by number. The numbers count in the model's own corner and normal
//! slots: a model's corners take the slots from `first_corner` on, so a primitive's corner number below `first_corner`
//! is a corner of the part drawn before it (a character's parts share the corners where they join), and the same for
//! normals and shades from `first_normal`. Every number naming a slot, a model, a material or a colour set, and every
//! count, is a 32-bit number (`Numbers`, `Entry`, as the chunks' records): none has a fixed count. What a model draws,
//! and how, is the game's (game/src/scene); here only the data.

use engine::named::{Field, Leaf, Named, Record, Visitor};

use crate::records::chunks::{Entry, Numbers};

/// A model library: one model file's materials, models and drawing order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Models {
    pub materials: Vec<Material>,
    pub models: Vec<Model>,
    /// The models' numbers in the order they are drawn (each model once).
    pub draw_order: Numbers,
}

impl Models {
    /// The model named `name`.
    pub fn model(&self, name: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.name == name)
    }
}

/// A material: the name of the picture its primitives are textured with (the picture file's name without its
/// extension). How it blends is chosen by whoever loads the library.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Material {
    pub name: String,
}

/// How a model is drawn, as its file marks it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drawing {
    /// Each corner shaded by the room's light from the normals' runs of corners (the map's models).
    #[default]
    Shaded,
    /// Each corner lit by its own normal (the characters' parts).
    LitByNormals,
    /// Flat in one of the game's flat modes (1 to 3), whatever its other marks say.
    Flat(u8),
}

/// One model: its name, how it is drawn, its layer, its first corner and normal slots, its meshes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    /// Its name as the file has it (a character's part starts with its bone's two digits: `01CHEST_`).
    pub name: String,
    pub drawing: Drawing,
    /// Which of the game's model layers it is drawn into (0 to 7).
    pub layer: u8,
    /// The first corner slot its corners take; corner numbers below it are the part drawn before it.
    pub first_corner: u32,
    /// The first normal (and shade) slot its normals take.
    pub first_normal: u32,
    pub meshes: Vec<Mesh>,
}

/// One mesh: its corners, normals, shaded corners and primitives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mesh {
    pub corners: Vec<Corner>,
    pub normals: Vec<Normal>,
    /// For a shaded model: the corner each shade slot shades, in the normals' order (normal 0 shades the first
    /// `normals[0].corners` of them, and so on).
    pub shaded_corners: Numbers,
    pub primitives: Vec<Primitive>,
}

/// A corner in model space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Corner {
    pub x: i16,
    pub y: i16,
    pub z: i16,
}

/// A normal (127 the unit) and, for a shaded model, how many shade slots it shades.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Normal {
    pub x: i8,
    pub y: i8,
    pub z: i8,
    pub corners: u32,
}

/// One primitive: a quad, or a triangle (`triangle`, its fourth corner its third).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Primitive {
    /// Its corners' slot numbers, in the order the file draws them (a triangle's fourth its third).
    pub corners: [u32; 4],
    /// Three corners, not four.
    pub triangle: bool,
    /// Per corner: its shade slot (a shaded model) or its normal slot (a model lit by normals); a triangle's fourth
    /// unused.
    pub shades: [u32; 4],
    /// Per corner, the texel (u, v) of its material's picture; a triangle's fourth unused.
    pub places: [[u32; 2]; 4],
    /// Its material's number (None: it has none).
    pub material: Option<u32>,
    /// Which of its material picture's colour sets it is drawn in (0 the first).
    pub colours: u32,
    /// Drawn semi-transparent.
    pub semi: bool,
}

impl Primitive {
    pub fn triangle(&self) -> bool {
        self.triangle
    }
}

impl Named for Models {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.materials.visit_field("materials", v);
        self.models.visit_field("models", v);
        self.draw_order.visit_field("draw_order", v);
    }
}

impl Record for Models {
    const KIND: &'static str = "models";
}

impl Named for Material {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.name.visit_field("name", v);
    }
}

impl Named for Model {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.name.visit_field("name", v);
        let (mut kind, mut flat) = match self.drawing {
            Drawing::Shaded => ("shaded".to_string(), 0u8),
            Drawing::LitByNormals => ("lit_by_normals".to_string(), 0),
            Drawing::Flat(mode) => ("flat".to_string(), mode),
        };
        v.leaf("drawing", Leaf::Text(&mut kind));
        v.leaf("flat_mode", Leaf::U8(&mut flat));
        self.drawing = match kind.as_str() {
            "lit_by_normals" => Drawing::LitByNormals,
            "flat" => Drawing::Flat(flat),
            _ => Drawing::Shaded,
        };
        self.layer.visit_field("layer", v);
        self.first_corner.visit_field("first_corner", v);
        self.first_normal.visit_field("first_normal", v);
        self.meshes.visit_field("meshes", v);
    }
}

impl Named for Mesh {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.corners.visit_field("corners", v);
        self.normals.visit_field("normals", v);
        self.shaded_corners.visit_field("shaded_corners", v);
        self.primitives.visit_field("primitives", v);
    }
}

impl Named for Corner {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.x.visit_field("x", v);
        self.y.visit_field("y", v);
        self.z.visit_field("z", v);
    }
}

impl Named for Normal {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.x.visit_field("x", v);
        self.y.visit_field("y", v);
        self.z.visit_field("z", v);
        self.corners.visit_field("corners", v);
    }
}

impl Named for Primitive {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.corners.visit_field("corners", v);
        self.triangle.visit_field("triangle", v);
        self.shades.visit_field("shades", v);
        self.places.visit_field("places", v);
        // No material: an empty list.
        let mut material = Entry(self.material);
        material.visit_field("material", v);
        self.material = material.0;
        self.colours.visit_field("colours", v);
        self.semi.visit_field("semi", v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::named::{read_record, write_record};

    /// A library with every kind of field reads back the same.
    #[test]
    fn reads_back() {
        let prim = |material, corners, triangle| Primitive { corners, triangle, shades: [1, 2, 300, 0], places: [[4, 5], [6, 700], [8, 9], [0, 0]], material, colours: 3, semi: true };
        let mesh = Mesh {
            corners: vec![Corner { x: -1, y: 2, z: -3 }, Corner { x: 400, y: -500, z: 600 }],
            normals: vec![Normal { x: -127, y: 0, z: 127, corners: 2 }],
            shaded_corners: Numbers(vec![0, 1]),
            primitives: vec![prim(None, [0, 1, 0, 0], false), prim(Some(0), [0, 1, 300, 300], true)],
        };
        let mut lib = Models {
            materials: vec![Material { name: "THR0001F".into() }],
            models: vec![
                Model { name: "LEAF_1".into(), drawing: Drawing::Shaded, layer: 0, first_corner: 0, first_normal: 0, meshes: vec![mesh.clone()] },
                Model { name: "01CHEST_".into(), drawing: Drawing::LitByNormals, layer: 2, first_corner: 50, first_normal: 50, meshes: vec![mesh.clone()] },
                Model { name: "BIG".into(), drawing: Drawing::Shaded, layer: 1, first_corner: 70_000, first_normal: 70_000, meshes: vec![mesh.clone()] },
                Model { name: "SHADOW".into(), drawing: Drawing::Flat(2), layer: 5, first_corner: 0, first_normal: 0, meshes: vec![mesh] },
            ],
            draw_order: Numbers(vec![1, 0, 3, 2]),
        };
        let data = std::env::temp_dir().join(format!("sh-models-record-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        write_record(&data, "BG-TEST", &mut lib).unwrap();
        let back: Models = read_record(&data, "BG-TEST").unwrap();
        let _ = std::fs::remove_dir_all(&data);
        assert_eq!(back, lib);
        assert!(back.models[0].meshes[0].primitives[1].triangle() && !back.models[0].meshes[0].primitives[0].triangle());
        assert_eq!(back.model("01CHEST_").map(|m| m.first_corner), Some(50));
    }
}
