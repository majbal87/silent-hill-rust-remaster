// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the model libraries (decisions SCENE, NOCAP): every model file on the disc (types PLM and ILM: the maps'
//! global models, the characters' body parts, the held items) into a record `models/<FOLDER-NAME>`
//! (game::records::models), read by name. Every list is as long as the file's own counts make it.
//!
//! The model file, as the disc stores it (a fact of the file), little-endian, every place a byte offset from the
//! file's start:
//!
//! ```text
//! header     20 bytes: '0', the version (6), a byte the game sets once the file is set up (0 on the disc), the
//!            material count (u8), the materials' place (u32), the model count (u8), 3 bytes, the models' place (u32),
//!            the drawing order's place (u32: one model number a byte, model count bytes)
//! material   24 bytes: its picture's name (8 bytes, the rest 0), then 16 bytes the game fills when it places the
//!            picture (all 0 on the disc)
//! model      16 bytes: its name (8 bytes), its mesh count, its first corner slot, its first normal slot, its marks
//!            (bit 0 lit by normals, bits 1-3 its layer, bits 4-5 a flat mode; u8 each), its meshes' place (u32)
//! mesh       24 bytes: its primitive, corner, normal and shade counts (u8 each), then the places of its primitives,
//!            its corners' x and y (two i16 a corner), their z (one i16 a corner), its normals (x, y, z as i8 and
//!            the count of shade slots it shades as u8) and its shaded corners (one byte a shade slot) (u32 each)
//! primitive  20 bytes: corner 0's texel (u, v), its colour set (u16: 64 a set), corner 1's texel, its marks (u16:
//!            bit 15 semi-transparent, bits 8-14 its material's number or 127 for none, bits 0-7 0 on the disc),
//!            corner 2's texel, corner 3's texel, its 4 corner slots (a triangle's fourth 255), its 4 shade or normal
//!            slots (u8 each)
//! ```
//!
//! The record widens every one of the file's byte-wide numbers (slots, counts, model, material and colour set numbers,
//! texels) to 32 bits, and keeps a triangle as a mark with its fourth corner its third.
//!
//! On the disc no primitive names a corner past its model's own slots, nor a normal or shade slot past them
//! (checked here: a file that does is refused, as is anything else the game's own files never hold).

use std::path::Path;

use engine::named::{Record, write_record};
use game::records::chunks::Numbers;
use game::records::models::{Corner, Drawing, Material, Mesh, Model, Models, Normal, Primitive};

use crate::Disc;

/// The first byte of a model file.
const MAGIC: u8 = b'0';
/// The version the game's model files have.
const VERSION: u8 = 6;
const HEADER: usize = 20;
const MATERIAL: usize = 24;
const MODEL: usize = 16;
const MESH: usize = 24;
const PRIMITIVE: usize = 20;
/// A primitive's material number when it has none.
const NO_MATERIAL: u16 = 127;
/// A primitive's fourth corner slot when it is a triangle.
const NO_CORNER: u8 = 255;

/// The model files on the disc (PLM and ILM).
pub(crate) fn model_files(disc: &Disc) -> Vec<String> {
    disc.files().into_iter().filter(|f| f.ends_with(".PLM") || f.ends_with(".ILM")).collect()
}

pub fn convert(disc: &Disc, data: &Path) -> Result<(), String> {
    for path in model_files(disc) {
        let mut models = library(&disc.file(&path)?).map_err(|e| format!("{path}: {e}"))?;
        let name = crate::banks::record_name(&path);
        disc.source(format!("{}/{name}", Models::KIND), &path);
        write_record(data, &name, &mut models).map_err(|e| format!("models/{name}: {e}"))?;
    }
    Ok(())
}

/// The file's bytes, read with the place of each value checked.
struct File<'a> {
    bytes: &'a [u8],
}

impl File<'_> {
    fn at(&self, at: usize, len: usize, what: &str) -> Result<&[u8], String> {
        at.checked_add(len)
            .and_then(|end| self.bytes.get(at..end))
            .ok_or_else(|| format!("its {what} at {at} past its {} bytes", self.bytes.len()))
    }
    fn u8(&self, at: usize) -> Result<u8, String> {
        Ok(self.at(at, 1, "byte")?[0])
    }
    fn u16(&self, at: usize) -> Result<u16, String> {
        let b = self.at(at, 2, "halfword")?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn i16(&self, at: usize) -> Result<i16, String> {
        Ok(self.u16(at)? as i16)
    }
    fn u32(&self, at: usize) -> Result<usize, String> {
        let b = self.at(at, 4, "word")?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    }
    /// A name of 8 bytes: up to its first 0, every byte after that 0.
    fn name(&self, at: usize) -> Result<String, String> {
        let b = self.at(at, 8, "name")?;
        let len = b.iter().position(|&c| c == 0).unwrap_or(8);
        if b[len..].iter().any(|&c| c != 0) || b[..len].iter().any(|c| !c.is_ascii_graphic()) {
            return Err(format!("the name at {at} is not one ({b:?})"));
        }
        Ok(String::from_utf8_lossy(&b[..len]).into_owned())
    }
}

/// One model file into its record.
pub(crate) fn library(bytes: &[u8]) -> Result<Models, String> {
    let f = File { bytes };
    f.at(0, HEADER, "header")?;
    if f.u8(0)? != MAGIC || f.u8(1)? != VERSION {
        return Err(format!("not a model file of version {VERSION} (starts {:?})", &bytes[..2]));
    }
    let material_count = f.u8(3)? as usize;
    let (materials_at, model_count, models_at, order_at) = (f.u32(4)?, f.u8(8)? as usize, f.u32(12)?, f.u32(16)?);
    let mut materials = Vec::with_capacity(material_count);
    for i in 0..material_count {
        let at = materials_at + i * MATERIAL;
        if f.at(at + 8, MATERIAL - 8, "material")?.iter().any(|&b| b != 0) {
            return Err(format!("material {i}: its placing fields are not 0"));
        }
        materials.push(Material { name: f.name(at)? });
    }
    let draw_order: Vec<u32> = f.at(order_at, model_count, "drawing order")?.iter().map(|&m| u32::from(m)).collect();
    let mut sorted = draw_order.clone();
    sorted.sort_unstable();
    if sorted.iter().enumerate().any(|(i, &m)| m as usize != i) {
        return Err(format!("its drawing order {draw_order:?} is not each model once"));
    }
    let mut models = Vec::with_capacity(model_count);
    for i in 0..model_count {
        let at = models_at + i * MODEL;
        let name = f.name(at)?;
        let model = model(&f, at, name.clone(), material_count).map_err(|e| format!("model {i} ({name}): {e}"))?;
        models.push(model);
    }
    Ok(Models { materials, models, draw_order: Numbers(draw_order) })
}

/// The model whose 16 bytes are at `at`.
fn model(f: &File, at: usize, name: String, material_count: usize) -> Result<Model, String> {
    let (mesh_count, first_corner, first_normal, marks) = (f.u8(at + 8)?, f.u8(at + 9)?, f.u8(at + 10)?, f.u8(at + 11)?);
    if marks >> 6 != 0 {
        return Err(format!("its marks {marks:#04X} have bits 6-7"));
    }
    let drawing = match (marks >> 4 & 3, marks & 1) {
        (0, 0) => Drawing::Shaded,
        (0, _) => Drawing::LitByNormals,
        (mode, _) => Drawing::Flat(mode),
    };
    let meshes_at = f.u32(at + 12)?;
    let mut meshes = Vec::with_capacity(mesh_count as usize);
    for j in 0..mesh_count as usize {
        let m = mesh(f, meshes_at + j * MESH, material_count).map_err(|e| format!("mesh {j}: {e}"))?;
        // Every slot a primitive names: corners within the model's own (or below them: the part drawn before it),
        // shades or normals likewise; a shaded corner one of the mesh's own corners.
        let corner_end = first_corner as usize + m.corners.len();
        let lit = drawing == Drawing::LitByNormals;
        let shade_end = first_normal as usize + if lit { m.normals.len() } else { m.shaded_corners.len() };
        for (k, p) in m.primitives.iter().enumerate() {
            let n = if p.triangle() { 3 } else { 4 };
            if p.corners[..n].iter().any(|&c| c as usize >= corner_end) || p.shades[..n].iter().any(|&s| s as usize >= shade_end) {
                return Err(format!("mesh {j}, primitive {k}: a slot past the model's own ({p:?})"));
            }
        }
        if m.shaded_corners.iter().any(|&c| c as usize >= corner_end) {
            return Err(format!("mesh {j}: a shaded corner past the model's own"));
        }
        meshes.push(m);
    }
    Ok(Model { name, drawing, layer: marks >> 1 & 7, first_corner: first_corner.into(), first_normal: first_normal.into(), meshes })
}

/// The mesh whose 24 bytes are at `at`.
fn mesh(f: &File, at: usize, material_count: usize) -> Result<Mesh, String> {
    let (primitive_count, corner_count, normal_count, shade_count) = (f.u8(at)?, f.u8(at + 1)?, f.u8(at + 2)?, f.u8(at + 3)?);
    let (primitives_at, xy_at, z_at, normals_at, shaded_at) = (f.u32(at + 4)?, f.u32(at + 8)?, f.u32(at + 12)?, f.u32(at + 16)?, f.u32(at + 20)?);
    let corners = (0..corner_count as usize)
        .map(|i| Ok(Corner { x: f.i16(xy_at + 4 * i)?, y: f.i16(xy_at + 4 * i + 2)?, z: f.i16(z_at + 2 * i)? }))
        .collect::<Result<Vec<_>, String>>()?;
    let normals = (0..normal_count as usize)
        .map(|i| {
            let b = f.at(normals_at + 4 * i, 4, "normal")?;
            Ok(Normal { x: b[0] as i8, y: b[1] as i8, z: b[2] as i8, corners: b[3].into() })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let shaded_corners = Numbers(f.at(shaded_at, shade_count as usize, "shaded corners")?.iter().map(|&c| u32::from(c)).collect());
    let mut primitives = Vec::with_capacity(primitive_count as usize);
    for k in 0..primitive_count as usize {
        let p = primitives_at + k * PRIMITIVE;
        primitives.push(primitive(f, p, material_count).map_err(|e| format!("primitive {k}: {e}"))?);
    }
    Ok(Mesh { corners, normals, shaded_corners, primitives })
}

/// The primitive whose 20 bytes are at `at`.
fn primitive(f: &File, at: usize, material_count: usize) -> Result<Primitive, String> {
    let texel = |at: usize| -> Result<[u32; 2], String> { Ok(f.u16(at)?.to_le_bytes().map(u32::from)) };
    let (colour_set, marks) = (f.u16(at + 2)?, f.u16(at + 6)?);
    if colour_set % 64 != 0 {
        return Err(format!("its colour set {colour_set} is not a whole set"));
    }
    if marks & 0xFF != 0 {
        return Err(format!("its marks {marks:#06X} have bits 0-7"));
    }
    let material = match marks >> 8 & 127 {
        NO_MATERIAL => None,
        m if (m as usize) < material_count => Some(u32::from(m)),
        m => return Err(format!("its material {m} of {material_count}")),
    };
    let c = f.at(at + 12, 4, "corners")?;
    let triangle = c[3] == NO_CORNER;
    let corners = [c[0], c[1], c[2], if triangle { c[2] } else { c[3] }].map(u32::from);
    let shades = <[u8; 4]>::try_from(f.at(at + 16, 4, "shades")?).unwrap().map(u32::from);
    let places = [texel(at)?, texel(at + 4)?, texel(at + 8)?, texel(at + 10)?];
    Ok(Primitive { corners, triangle, shades, places, material, colours: u32::from(colour_set / 64), semi: marks & 0x8000 != 0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::test_disc;
    use engine::named::read_record;

    fn le32(b: &[u8], at: usize) -> usize {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
    }

    /// Harry's body parts and the town's global models from the player's disc: the counts and the first primitive
    /// as the file holds them, written and read back as records.
    #[test]
    fn disc_models() {
        let disc = test_disc();
        let data = std::env::temp_dir().join(format!("sh-convert-models-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        convert(disc, &data).unwrap();
        let hero: Models = read_record(&data, "CHARA-HERO").unwrap();
        let town: Models = read_record(&data, "BG-THR_GLB").unwrap();
        let files = model_files(disc);
        for path in &files {
            read_record::<Models>(&data, &crate::banks::record_name(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        }
        let _ = std::fs::remove_dir_all(&data);
        assert_eq!(files.len(), 79);

        // Harry: one material, 23 parts drawn from part 1; his chest takes slots from 50 and is lit by normals.
        assert_eq!(hero.materials, vec![Material { name: "HERO".into() }]);
        assert_eq!((hero.models.len(), &hero.draw_order[..4]), (23, &[1u32, 21, 22, 20][..]));
        let chest = &hero.models[0];
        assert_eq!((chest.name.as_str(), chest.drawing, chest.layer, chest.first_corner, chest.first_normal), ("01CHEST_", Drawing::LitByNormals, 0, 50, 50));
        let m = &chest.meshes[0];
        assert_eq!((chest.meshes.len(), m.primitives.len(), m.corners.len(), m.normals.len(), m.shaded_corners.len()), (1, 45, 30, 30, 0));
        assert_eq!(m.corners[0], Corner { x: 1, y: -95, z: 14 });
        assert_eq!(m.normals[0], Normal { x: -34, y: 88, z: -84, corners: 1 });
        // A triangle sharing corners 37 and 35 with the part drawn before it, colour set 9 (0x240 / 64).
        let p = m.primitives[0];
        assert_eq!(p, Primitive { corners: [67, 37, 35, 35], triangle: true, shades: [67, 36, 35, 0], places: [[91, 19], [81, 22], [81, 18], [0, 0]], material: Some(0), colours: 9, semi: false });
        assert!(p.triangle());

        // The town: 4 materials, 25 models; its first a shaded leaf of three corners, its quad with no material.
        let names: Vec<&str> = town.materials.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["THR0001F", "THR0003F", "THR0002F", "THR0004F"]);
        assert_eq!(town.models.len(), 25);
        let leaf = &town.models[0];
        assert_eq!((leaf.name.as_str(), leaf.drawing, leaf.first_corner), ("LEAF_1", Drawing::Shaded, 0));
        let m = &leaf.meshes[0];
        assert_eq!((m.primitives.len(), m.corners.len(), m.normals.len(), m.shaded_corners.len()), (1, 3, 1, 3));
        assert_eq!(m.corners[0], Corner { x: -128, y: 0, z: 0 });
        assert_eq!(m.normals[0], Normal { x: 0, y: 0, z: 127, corners: 3 });
        assert_eq!(m.primitives[0], Primitive { corners: [2, 1, 0, 0], triangle: false, shades: [0, 2, 1, 1], places: [[0; 2]; 4], material: None, colours: 0, semi: false });

        // Every file's counts as its own bytes give them.
        for path in &files {
            let b = disc.file(path).unwrap();
            let lib = library(&b).unwrap();
            assert_eq!((lib.materials.len(), lib.models.len()), (b[3] as usize, b[8] as usize), "{path}");
            for (i, model) in lib.models.iter().enumerate() {
                let at = le32(&b, 12) + i * MODEL;
                assert_eq!(model.meshes.len(), b[at + 8] as usize, "{path}");
                let mesh_at = le32(&b, at + 12);
                assert_eq!(model.meshes[0].primitives.len(), b[mesh_at] as usize, "{path}");
            }
        }
    }

    /// A file the game's never are is refused: another version, a material past the count, a corner past the slots.
    #[test]
    fn refused() {
        let disc = test_disc();
        let good = disc.file("CHARA/HERO.ILM").unwrap();
        let mut b = good.clone();
        b[1] = 5;
        assert!(library(&b).is_err());
        // The first primitive of the first model's first mesh.
        let mesh_at = le32(&good, le32(&good, 12) + 12);
        let prim = le32(&good, mesh_at + 4);
        let mut b = good.clone();
        b[prim + 7] = 3; // material 3 of 1
        assert!(library(&b).unwrap_err().contains("material 3 of 1"));
        let mut b = good.clone();
        b[prim + 12] = 50 + 30; // corner 80: past the chest's slots 50-79
        assert!(library(&b).unwrap_err().contains("past the model's own"));
        assert!(library(&good[..10]).is_err());
    }
}
