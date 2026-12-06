// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The item models made ready for the graphics card, once (study 4 piece C: "item models go through the same mesh
//! builder"): every model file of the items' folder (the item sets the maps share, `ITEM/IT_00n.TMD`; the items picked
//! up, `ITEM/UNQxx.TMD`; `ITEM/ITEM_00.TMD` and `ITEM/FOOK.TMD`) into `engine::assets::Mesh` records, under the names the
//! game asks for (game/src/map/meshes.rs `model_mesh`, the same rule as every model library's):
//!
//! - `meshes/<library>.<model>`: model `model` of the file, `library` its `FOLDER-NAME` (`ITEM-IT_001`, `ITEM-UNQ20`).
//!   A set's model n is the map's loadable item n (the game's numbering); a picked-up item's file holds one model, 0.
//!
//! The file, as the disc stores it (a fact of the file), little-endian, every place a byte offset from byte 12:
//!
//! ```text
//! header   12 bytes: its id (0x41), its flags (0), its model count
//! model    28 bytes: its corners' place and count, its normals' place and count, its shapes' place and count (u32
//!          each), its scale (0: whole units)
//! corner   8 bytes: x, y, z (i16), a halfword unused; a normal the same, 4096 long
//! shape    a word: its packet length, its word count, its flags (0 on the disc: lit, one-sided), its kind (0x30 a
//!          shaded triangle, 0x38 a shaded quad, 0x34 and 0x3C the same with a picture; bit 1 semi-transparent);
//!          then with a picture one word a corner (u, v; the first's high half the colour row's place, the
//!          second's the picture's page), without one its colour (r, g, b); then one word a corner (the normal's
//!          number in the low half, the corner's in the high half)
//! ```
//!
//! A page word: bits 0-4 the page (the game's picture places: x in 64-word steps, bit 4 the lower half), bits 5-6
//! the blend of its semi-transparent texels (the game's numbers: 0 average, 1 add, 2 subtract, 3 add a quarter), bits
//! 7-8 the depth (0: 4-bit texels). A colour row's place: bits 0-5 x in 16-word steps, bits 6-14 y.
//!
//! What a mesh holds, and who decided it (as meshes.rs, with these differences):
//! - Positions: the file's whole units / 256, exactly (the items' screen uses the game's scale: 256 units a metre).
//! - Corners of a shape are its own; a quad (corners 0, 1, 2, 3) is the two triangles 0-1-2 and 2-1-3.
//! - Normals: the file's, one long; they face out of their surfaces already (the file's corner order makes
//!   (corner 2 - corner 0) x (corner 1 - corner 0) point along them, as it points out of a model library's surface:
//!   116,684 corners of the disc's item models agree, 154 not), so none is turned.
//! - Pictures: a shape's page and colour row name the picture the game placed there when the model is drawn: the
//!   common items' (`ITEM/TIM00.TIM`) at the game's common place, `ITEM/TIM07.TIM` at its place, the map's item set's
//!   (set 1 `ITEM/TIM02.TIM`, set 2 `ITEM/TIM01.TIM`, set n from 3 `ITEM/TIM0n.TIM`, set 0 none: the game's own
//!   choice) at the set place, and the dial lock's (`ITEM/FOOK.TIM`, for `ITEM/FOOK.TMD`) at its place: the places
//!   read from the game's own table in BODYPROG. The picture is named by its file
//!   (`TIM00`, `TIM02`, `FOOK`: `game::records::pictures3d::in_palette`), the colour row is the material's layer and a
//!   texel place is the file's u, v less the place's own corner in the page (exact: whole texels).
//!   A set's models file draws with its own set's picture. A picked-up item's file is drawn while the map's set is
//!   loaded: its set is the first set (by number) whose models file holds the same model, else the same corners and
//!   normals (the game draws a picked-up item in the map that holds it). A file held by more than one set is listed
//!   (`Written::held_by_several`): the sets' pictures can differ where it draws, so the game draws every set picture's
//!   material with the set picture it read to the set place last (game/src/items/files.rs `set_pictures_drawn_as`).
//! - Colours: 128 (the picture as it is: the game's light shades it at run time) for a shape with a picture; a shape
//!   without one keeps its own colour (r, g, b).
//! - Materials: the blend of a semi-transparent shape's see-through texels by its page word; an opaque shape's
//!   see-through texels are drawn solid. The game also draws most items semi-transparent as a whole (a choice per
//!   item when it shows one: the draw's look, not the mesh's). Every shape is shaded, so every material is dithered.
//!
//! The exactness check runs on every mesh before it is written (`check_item`): a mesh whose corners, texel places or
//! counts do not map back to the file's integers is refused, never written.

use std::path::Path;

use engine::assets::{Material, Mesh};
use engine::named::write_record;
use engine::scene::Blend;
use game::records::pictures3d::{Pictures3d, in_palette};

use crate::Disc;
use crate::meshes::{AS_THE_PICTURE, Builder, UNITS_PER_METRE, UP, blend_of_number, check_shape, face_normal, unit, whole_texel, whole_units};
use crate::tables3d::Bytes;

/// The items' folder on the disc.
const FOLDER: &str = "ITEM/";
/// A model file's id.
const ID: u32 = 0x41;
const HEADER: usize = 12;
const MODEL: usize = 28;
/// A normal's length: 4096 is one.
const NORMAL_ONE: f64 = 4096.0;
/// Shape kinds (bit 1, semi-transparent, apart): a shaded triangle, with a picture, a shaded quad, with a picture.
const TRIANGLE: u8 = 0x30;
const TRIANGLE_PICTURED: u8 = 0x34;
const QUAD: u8 = 0x38;
const QUAD_PICTURED: u8 = 0x3C;
const SEMI: u8 = 2;
/// Texels a picture word holds at 4-bit depth.
const TEXELS_A_WORD: u32 = 4;

const BODYPROG: &str = "1ST/BODYPROG.BIN";
/// BODYPROG's picture places (8 bytes each: depth, page, u in words, v, the colour rows' x and y as i16), by byte
/// offset in the file: the item set's, the common items', `ITEM/TIM07.TIM`'s and the dial lock's.
mod at {
    pub const SET_PLACE: usize = 0x8_4504;
    pub const COMMON_PLACE: usize = 0x8_450C;
    pub const SECOND_PLACE: usize = 0x8_4514;
    pub const DIAL_LOCK_PLACE: usize = 0x8_451C;
}

/// The common items' picture and the second item picture, each at its own place.
const COMMON_PICTURE: &str = "ITEM/TIM00.TIM";
const SECOND_PICTURE: &str = "ITEM/TIM07.TIM";
/// The dial lock's model file and its picture (map5_s01's code reads both).
const DIAL_LOCK: &str = "ITEM/FOOK.TMD";
const DIAL_LOCK_PICTURE: &str = "ITEM/FOOK.TIM";
/// The item sets: set n's models file, and its picture (none for set 0), the game's own choice.
const SETS: [(&str, Option<&str>); 7] = [
    ("ITEM/IT_000.TMD", None),
    ("ITEM/IT_001.TMD", Some("ITEM/TIM02.TIM")),
    ("ITEM/IT_002.TMD", Some("ITEM/TIM01.TIM")),
    ("ITEM/IT_003.TMD", Some("ITEM/TIM03.TIM")),
    ("ITEM/IT_004.TMD", Some("ITEM/TIM04.TIM")),
    ("ITEM/IT_005.TMD", Some("ITEM/TIM05.TIM")),
    ("ITEM/IT_006.TMD", Some("ITEM/TIM06.TIM")),
];

/// A shape of an item model, as the file holds it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shape {
    pub(crate) quad: bool,
    pub(crate) semi: bool,
    /// Each corner's corner number and normal number.
    pub(crate) corners: [u16; 4],
    pub(crate) normals: [u16; 4],
    /// Each corner's texel place in the page (0 without a picture).
    pub(crate) places: [[u8; 2]; 4],
    /// The page word and the colour row's place word, for a shape with a picture.
    pub(crate) picture: Option<(u16, u16)>,
    /// The shape's own colour (a shape without a picture).
    pub(crate) colour: [u8; 3],
}

impl Shape {
    fn count(&self) -> usize {
        if self.quad { 4 } else { 3 }
    }

    /// The triangles, as corner numbers: a triangle's three, a quad's 0-1-2 and 2-1-3.
    fn halves(&self) -> &'static [[usize; 3]] {
        if self.quad { &[[0, 1, 2], [2, 1, 3]] } else { &[[0, 1, 2]] }
    }
}

/// An item model, as the file holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ItemModel {
    pub(crate) corners: Vec<[i16; 3]>,
    pub(crate) normals: Vec<[i16; 3]>,
    pub(crate) shapes: Vec<Shape>,
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, String> {
    let b = at.checked_add(4).and_then(|end| bytes.get(at..end)).ok_or_else(|| format!("a word at {at} past its {} bytes", bytes.len()))?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn triples(bytes: &[u8], at: usize, count: usize, what: &str) -> Result<Vec<[i16; 3]>, String> {
    (0..count)
        .map(|i| {
            let a = at + i * 8;
            let b = bytes.get(a..a + 6).ok_or_else(|| format!("its {what} {i} at {a} past the file"))?;
            Ok([0, 2, 4].map(|k| i16::from_le_bytes([b[k], b[k + 1]])))
        })
        .collect()
}

/// One item model file into its models; anything the game's own files never hold is refused.
pub(crate) fn models(bytes: &[u8]) -> Result<Vec<ItemModel>, String> {
    if u32_at(bytes, 0)? != ID || u32_at(bytes, 4)? != 0 {
        return Err(format!("not an item model file of id {ID:#x} with no flags"));
    }
    let count = u32_at(bytes, 8)? as usize;
    (0..count)
        .map(|m| {
            let at = HEADER + m * MODEL;
            let w = |k: usize| u32_at(bytes, at + k * 4).map(|v| v as usize);
            let (corners_at, corner_count, normals_at, normal_count, shapes_at, shape_count) = (w(0)?, w(1)?, w(2)?, w(3)?, w(4)?, w(5)?);
            if w(6)? != 0 {
                return Err(format!("model {m}: its scale is {}, not whole units", w(6)?));
            }
            let corners = triples(bytes, HEADER + corners_at, corner_count, "corner")?;
            let normals = triples(bytes, HEADER + normals_at, normal_count, "normal")?;
            let mut shapes = Vec::with_capacity(shape_count);
            let mut p = HEADER + shapes_at;
            for k in 0..shape_count {
                let head = u32_at(bytes, p)?;
                let (words, flags, kind) = ((head >> 8 & 0xFF) as usize, (head >> 16 & 0xFF) as u8, (head >> 24) as u8);
                let word = |i: usize| u32_at(bytes, p + 4 + i * 4);
                let shape = shape(kind, flags, words, &word, corner_count, normal_count).map_err(|e| format!("model {m} shape {k}: {e}"))?;
                shapes.push(shape);
                p += 4 + words * 4;
            }
            Ok(ItemModel { corners, normals, shapes })
        })
        .collect()
}

/// A shape from its kind, flags and words.
fn shape(kind: u8, flags: u8, words: usize, word: &dyn Fn(usize) -> Result<u32, String>, corners: usize, normals: usize) -> Result<Shape, String> {
    let (quad, pictured) = match kind & !SEMI {
        TRIANGLE => (false, false),
        TRIANGLE_PICTURED => (false, true),
        QUAD => (true, false),
        QUAD_PICTURED => (true, true),
        _ => return Err(format!("its kind {kind:#04x} is none the game's files hold")),
    };
    if flags != 0 {
        return Err(format!("its flags are {flags:#x}, not lit and one-sided"));
    }
    let n = if quad { 4 } else { 3 };
    let first = if pictured { n } else { 1 };
    if words != first + n {
        return Err(format!("{words} words, its kind has {}", first + n));
    }
    let mut s = Shape { quad, semi: kind & SEMI != 0, ..Shape::default() };
    if pictured {
        for c in 0..n {
            let w = word(c)?;
            s.places[c] = [w as u8, (w >> 8) as u8];
        }
        let page = (word(1)? >> 16) as u16;
        if page >> 7 & 3 != 0 {
            return Err(format!("its page word {page:#x} is not 4-bit texels"));
        }
        s.picture = Some((page, (word(0)? >> 16) as u16));
    } else {
        let w = word(0)?;
        s.colour = [w as u8, (w >> 8) as u8, (w >> 16) as u8];
    }
    for c in 0..n {
        let w = word(first + c)?;
        let (normal, corner) = (w as u16, (w >> 16) as u16);
        if usize::from(corner) >= corners || usize::from(normal) >= normals {
            return Err(format!("corner {c} names corner {corner} of {corners} or normal {normal} of {normals}"));
        }
        s.corners[c] = corner;
        s.normals[c] = normal;
    }
    Ok(s)
}

/// A picture as the game places it when an item model is drawn: its name, its page, its corner in the page (texels),
/// its colour rows' place (x in 16-word steps, the first row's y), its rows and its size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    pub(crate) name: String,
    pub(crate) page: u16,
    pub(crate) from: [u32; 2],
    pub(crate) colours: [u16; 2],
    pub(crate) rows: u32,
    pub(crate) size: [u32; 2],
}

/// The picture file `path`'s name (`TIM00` for `ITEM/TIM00.TIM`).
pub(crate) fn picture_name(path: &str) -> &str {
    path.rsplit('/').next().and_then(|f| f.split('.').next()).unwrap_or(path)
}

/// The picture of `path` at the game's place `place` (8 bytes of BODYPROG's).
fn placed(d: &Disc, path: &str, place: &[u8]) -> Result<Placed, String> {
    let bytes = d.file(path)?;
    if bytes.get(4).map(|f| f & 0xF) != Some(8) {
        return Err(format!("{path}: not 4-bit texels with colour rows"));
    }
    let (width, words) = crate::pictures::tim_words(&bytes).map_err(|e| format!("{path}: {e}"))?;
    let rows = crate::pictures::from_tim(&bytes).map_err(|e| format!("{path}: {e}"))?.len() as u32;
    let size = [width as u32 * TEXELS_A_WORD, (words.len() / width.max(1)) as u32];
    let colour_x = i16::from_le_bytes([place[4], place[5]]);
    let colour_y = i16::from_le_bytes([place[6], place[7]]);
    if place[0] != 0 || colour_x < 0 || colour_x % 16 != 0 || colour_y < 0 {
        return Err(format!("{path}: the game's place {place:?} is not 4-bit texels with colour rows"));
    }
    Ok(Placed {
        name: picture_name(path).to_string(),
        page: u16::from(place[1]) & 0x1F,
        from: [u32::from(place[2]) * TEXELS_A_WORD, u32::from(place[3])],
        colours: [colour_x as u16 / 16, colour_y as u16],
        rows,
        size,
    })
}

/// The picture and colour row a shape's page word and colour row word name among `placed`.
fn find(placed: &[Placed], (page, row): (u16, u16)) -> Option<(&Placed, u32)> {
    let (x, y) = (row & 0x3F, row >> 6);
    placed
        .iter()
        .find(|p| p.page == page & 0x1F && p.colours[0] == x && y >= p.colours[1] && u32::from(y - p.colours[1]) < p.rows)
        .map(|p| (p, u32::from(y - p.colours[1])))
}

/// Every picture file an item model draws from: the common items', the second, each set's and the dial lock's. The
/// pictures' conversion writes each (pictures3d.rs).
pub(crate) fn picture_files() -> Vec<&'static str> {
    let mut out = vec![COMMON_PICTURE, SECOND_PICTURE];
    out.extend(SETS.iter().filter_map(|(_, p)| *p));
    out.push(DIAL_LOCK_PICTURE);
    out
}

/// The item model files on the disc.
pub(crate) fn model_files(d: &Disc) -> Vec<String> {
    d.files().into_iter().filter(|f| f.starts_with(FOLDER) && f.ends_with(".TMD")).collect()
}

/// Where an item mesh's triangle came from: its shape and which of its triangles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ItemSource {
    pub(crate) shape: usize,
    pub(crate) half: usize,
}

/// The material, corner corner (the picture's corner in the page) and the shape is drawn with among `placed`.
fn material_of(s: &Shape, placed: &[Placed]) -> (Material, [u32; 2]) {
    let found = s.picture.and_then(|p| find(placed, p));
    let picture = found.map(|(p, _)| format!("pictures3d/{}", in_palette(&p.name, 0))).unwrap_or_default();
    let blend = match s.picture {
        Some((page, _)) if s.semi => blend_of_number((page >> 5 & 3) as u8),
        None if s.semi => blend_of_number(0),
        _ => Blend::Opaque,
    };
    let layer = found.map_or(0, |(_, row)| row);
    (Material { picture, layer, blend, see_through: s.semi, dither: true, ordered_at: 0.0, flat: false }, found.map_or([0, 0], |(p, _)| p.from))
}

/// A shape's corner's colour: the picture as it is, or the shape's own colour.
fn colour_of(s: &Shape) -> [u8; 4] {
    if s.picture.is_some() { [AS_THE_PICTURE; 4] } else { [s.colour[0], s.colour[1], s.colour[2], AS_THE_PICTURE] }
}

/// What the building counted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Counted {
    pub(crate) pictured: usize,
    pub(crate) plain: usize,
    /// Shapes with a picture no placed picture has at their page and colour row.
    pub(crate) unplaced: usize,
    /// Corners whose normal was built from the face (a normal of no length in the file).
    pub(crate) built_normals: usize,
}

/// An item model as a mesh, its pictures among `placed`; refused if a texel place falls outside its picture.
pub(crate) fn item_mesh(model: &ItemModel, placed: &[Placed]) -> Result<(Mesh, Vec<ItemSource>, Counted), String> {
    let mut b = Builder::new();
    let mut counted = Counted::default();
    for (k, s) in model.shapes.iter().enumerate() {
        let (material, from) = material_of(s, placed);
        let found = s.picture.and_then(|p| find(placed, p));
        match (s.picture, found) {
            (None, _) => counted.plain += 1,
            (Some(_), None) => counted.unplaced += 1,
            (Some(_), Some(_)) => counted.pictured += 1,
        }
        let mat = b.material(material);
        let at: Vec<[f64; 3]> = (0..s.count()).map(|c| model.corners[s.corners[c] as usize].map(f64::from)).collect();
        let face = face_normal(&at);
        let mut ids = [0u32; 4];
        for c in 0..s.count() {
            let n = model.normals[s.normals[c] as usize].map(|v| f64::from(v) / NORMAL_ONE);
            // At its own length, as the game lights by it (`meshes::NORMAL_ONE`).
            let normal = unit(n).map(|_| n).or_else(|| {
                counted.built_normals += 1;
                face
            });
            let position = at[c].map(|v| (v / UNITS_PER_METRE) as f32);
            let [u, v] = s.places[c].map(u32::from);
            let place = match found {
                Some((p, _)) => {
                    let place = [u.checked_sub(from[0]), v.checked_sub(from[1])];
                    match place {
                        [Some(x), Some(y)] if x < p.size[0] && y < p.size[1] => [x, y],
                        _ => return Err(format!("shape {k} corner {c}: texel ({u}, {v}) outside {} placed at {from:?}", p.name)),
                    }
                }
                None => [u, v],
            };
            ids[c] = b.corner(position, normal.unwrap_or(UP), place, colour_of(s), 0, 0);
        }
        for (half, t) in s.halves().iter().enumerate() {
            b.triangle(0, 0, mat, t.map(|c| ids[c]), ItemSource { shape: k, half });
        }
    }
    let (mesh, sources) = b.finish();
    Ok((mesh, sources, counted))
}

/// Every triangle of an item mesh maps back to the file: as many triangles as its shapes make (one a triangle, two a
/// quad, each once), each corner's f32 place the whole units of the file's corner, each texel place plus its
/// picture's corner the file's, its material's picture and layer the ones the shape names, its colour the shape's.
pub(crate) fn check_item(model: &ItemModel, placed: &[Placed], mesh: &Mesh, sources: &[ItemSource]) -> Result<(), String> {
    check_shape(mesh)?;
    let want: usize = model.shapes.iter().map(|s| s.halves().len()).sum();
    if sources.len() != want || mesh.indices.len() != want * 3 {
        return Err(format!("{} triangles, the file's shapes make {want}", mesh.indices.len() / 3));
    }
    let mut material_of_triangle = vec![0u32; want];
    for part in &mesh.parts {
        for t in part.first / 3..(part.first + part.count) / 3 {
            material_of_triangle[t as usize] = part.material;
        }
    }
    let mut seen = std::collections::HashSet::new();
    for (t, src) in sources.iter().enumerate() {
        if !seen.insert(*src) {
            return Err(format!("triangle {src:?} twice"));
        }
        let s = model.shapes.get(src.shape).ok_or_else(|| format!("no shape {src:?}"))?;
        let half = s.halves().get(src.half).ok_or_else(|| format!("no triangle {src:?}"))?;
        let (want_material, from) = material_of(s, placed);
        if mesh.materials[material_of_triangle[t] as usize] != want_material {
            return Err(format!("triangle {src:?}'s material is not its shape's {want_material:?}"));
        }
        for (i, &c) in half.iter().enumerate() {
            let v = mesh.indices[t * 3 + i] as usize;
            let file = model.corners[s.corners[c] as usize];
            for a in 0..3 {
                let got = whole_units(mesh.positions[v * 3 + a], "a corner")?;
                if got != i64::from(file[a]) {
                    return Err(format!("corner {v} axis {a}: {got} units, the file's {}", file[a]));
                }
            }
            for a in 0..2 {
                let got = whole_texel(mesh.places[v * 2 + a], "a texel place")? + from[a];
                if got != u32::from(s.places[c][a]) {
                    return Err(format!("corner {v}'s texel place {a}: {got} in the page, the file's {}", s.places[c][a]));
                }
            }
            if mesh.colours[v * 4..v * 4 + 4] != colour_of(s) {
                return Err(format!("corner {v}'s colour {:?}, its shape's {:?}", &mesh.colours[v * 4..v * 4 + 4], colour_of(s)));
            }
        }
    }
    Ok(())
}

/// What was written, counted.
#[derive(Clone, Debug, Default)]
pub(crate) struct Written {
    pub(crate) files: usize,
    pub(crate) meshes: usize,
    pub(crate) corners: usize,
    pub(crate) triangles: usize,
    pub(crate) counted: Counted,
    /// Each file outside the sets that draws from the set place, and the set it is drawn with.
    pub(crate) set_of: Vec<(String, usize)>,
    /// Files held by more than one set with a picture, and those sets: written with the first's picture, drawn with
    /// the one the game read to the set place last (the item view's `drawn_as`, game/src/items/files.rs).
    pub(crate) held_by_several: Vec<(String, Vec<usize>)>,
}

impl Counted {
    fn add(&mut self, o: &Counted) {
        self.pictured += o.pictured;
        self.plain += o.plain;
        self.unplaced += o.unplaced;
        self.built_normals += o.built_normals;
    }
}

/// The game's picture place at BODYPROG byte `at`.
fn place<'a>(b: &'a Bytes, at: usize) -> Result<&'a [u8], String> {
    b.get(at, 8)
}

/// The sets (by number, with a picture) a lone file's models are drawn with: those whose models file holds one of
/// them as it is, else those holding one's corners and normals.
fn sets_of(models: &[ItemModel], sets: &[Vec<ItemModel>]) -> Vec<usize> {
    let with_picture = |n: &usize| SETS[*n].1.is_some();
    let same: Vec<usize> = (0..sets.len()).filter(with_picture).filter(|&n| sets[n].iter().any(|m| models.contains(m))).collect();
    if !same.is_empty() {
        return same;
    }
    (0..sets.len())
        .filter(with_picture)
        .filter(|&n| sets[n].iter().any(|m| models.iter().any(|x| x.corners == m.corners && x.normals == m.normals)))
        .collect()
}

/// Writes every item model as a mesh, each checked against its file before it is written.
pub(crate) fn convert(d: &Disc, data: &Path) -> Result<Written, String> {
    let body = crate::disc::program_file(&d.state, BODYPROG)?;
    let b = Bytes { name: BODYPROG, bytes: &body };
    let base = vec![placed(d, COMMON_PICTURE, place(&b, at::COMMON_PLACE)?)?, placed(d, SECOND_PICTURE, place(&b, at::SECOND_PLACE)?)?];
    let dial_lock = placed(d, DIAL_LOCK_PICTURE, place(&b, at::DIAL_LOCK_PLACE)?)?;
    let set_place = place(&b, at::SET_PLACE)?;
    let set_pictures: Vec<Option<Placed>> = SETS.iter().map(|(_, p)| p.map(|p| placed(d, p, set_place)).transpose()).collect::<Result<_, _>>()?;
    let sets: Vec<Vec<ItemModel>> = SETS.iter().map(|(f, _)| models(&d.file(f)?).map_err(|e| format!("{f}: {e}"))).collect::<Result<_, _>>()?;
    let libraries: std::collections::HashSet<String> = crate::models::model_files(d).iter().map(|p| crate::banks::record_name(p)).collect();
    let mut w = Written::default();
    for path in model_files(d) {
        if libraries.contains(&crate::banks::record_name(&path)) {
            return Err(format!("{path}: its meshes would take a model library's names"));
        }
        let file = models(&d.file(&path)?).map_err(|e| format!("{path}: {e}"))?;
        let mut placed_here = base.clone();
        if path == DIAL_LOCK {
            placed_here.push(dial_lock.clone());
        }
        let set = match SETS.iter().position(|(f, _)| *f == path) {
            Some(n) => Some(n),
            None => {
                let needs = file.iter().flat_map(|m| &m.shapes).any(|s| s.picture.is_some_and(|p| find(&placed_here, p).is_none()));
                let candidates = if needs { sets_of(&file, &sets) } else { Vec::new() };
                if candidates.len() > 1 {
                    w.held_by_several.push((path.clone(), candidates.clone()));
                }
                if let Some(&n) = candidates.first() {
                    w.set_of.push((path.clone(), n));
                }
                candidates.first().copied()
            }
        };
        if let Some(p) = set.and_then(|n| set_pictures[n].clone()) {
            placed_here.push(p);
        }
        let name = crate::banks::record_name(&path);
        for (m, model) in file.iter().enumerate() {
            let (mut mesh, sources, counted) = item_mesh(model, &placed_here).map_err(|e| format!("{path} model {m}: {e}"))?;
            // Drawn with any of its sets' pictures (the one read to the set place last), each must hold every shape.
            for (other, n) in w.held_by_several.iter().filter(|(p, _)| *p == path).flat_map(|(_, s)| s.iter().skip(1)).map(|&n| (set_pictures[n].clone(), n)) {
                let mut with = base.clone();
                with.extend(other);
                let (_, _, c) = item_mesh(model, &with).map_err(|e| format!("{path} model {m} with set {n}'s picture: {e}"))?;
                if c != counted {
                    return Err(format!("{path} model {m}: set {n}'s picture holds its shapes otherwise ({c:?}, {counted:?})"));
                }
            }
            check_item(model, &placed_here, &mesh, &sources).map_err(|e| format!("{path} model {m}: {e}"))?;
            let record = format!("{name}.{m}");
            d.source(format!("{}/{record}", <engine::assets::Mesh as engine::named::Record>::KIND), &path);
            write_record(data, &record, &mut mesh).map_err(|e| format!("meshes/{record}: {e}"))?;
            w.counted.add(&counted);
            w.corners += mesh.bones.len();
            w.triangles += mesh.indices.len() / 3;
            w.meshes += 1;
        }
        w.files += 1;
    }
    Ok(w)
}

/// The pictures' index has every picture the item models draw from (each by its file's name).
pub(crate) fn pictures_listed(index: &Pictures3d) -> Result<(), String> {
    for path in picture_files() {
        if index.named(picture_name(path)).is_none() {
            return Err(format!("{path}: no picture {} listed", picture_name(path)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::test_disc;
    use engine::named::read_record;

    /// A pictured quad and a plain triangle by hand: places less the picture's corner, the quad split 0-1-2 / 2-1-3,
    /// normals one long, colours, the material by the page word; the check passes, and a changed corner, place or
    /// colour fails it.
    #[test]
    fn a_model_by_hand() {
        let quad = Shape {
            quad: true,
            semi: true,
            corners: [0, 1, 2, 3],
            normals: [0, 0, 0, 0],
            places: [[130, 4], [140, 4], [130, 9], [140, 9]],
            // Page 13, blend 1 (add); colour row place x 15, y 2.
            picture: Some((13 | 1 << 5, 15 | 2 << 6)),
            colour: [0; 3],
        };
        let tri = Shape { quad: false, semi: false, corners: [0, 1, 2, 0], normals: [1, 1, 1, 0], colour: [10, 20, 30], ..Shape::default() };
        let model = ItemModel {
            corners: vec![[0, 0, 0], [256, 0, 0], [0, -256, 0], [256, -256, 0]],
            normals: vec![[0, 0, -4096], [0, 0, 0]],
            shapes: vec![quad, tri],
        };
        let placed = vec![Placed { name: "TIM07".into(), page: 13, from: [128, 0], colours: [15, 0], rows: 8, size: [128, 256] }];
        let (mesh, sources, counted) = item_mesh(&model, &placed).unwrap();
        assert_eq!(counted, Counted { pictured: 1, plain: 1, unplaced: 0, built_normals: 3 });
        assert_eq!(mesh.indices.len(), 9);
        assert_eq!(&mesh.places[..8], &[2.0, 4.0, 12.0, 4.0, 2.0, 9.0, 12.0, 9.0]);
        assert_eq!(&mesh.positions[3..6], &[1.0, 0.0, 0.0]);
        assert_eq!(&mesh.normals[..3], &[0.0, 0.0, -1.0]);
        assert_eq!(mesh.materials[0], Material { picture: "pictures3d/TIM07".into(), layer: 2, blend: Blend::Add, see_through: true, dither: true, ordered_at: 0.0, flat: false });
        assert_eq!(mesh.materials[1], Material { picture: String::new(), layer: 0, blend: Blend::Opaque, see_through: false, dither: true, ordered_at: 0.0, flat: false });
        // The plain triangle's corners keep its colour; its normal (none in the file) is its face's, out of it.
        assert_eq!(&mesh.colours[16..20], &[10, 20, 30, 128]);
        assert_eq!(&mesh.normals[12..15], &[0.0, 0.0, 1.0]);
        check_item(&model, &placed, &mesh, &sources).unwrap();

        let mut bad = mesh.clone();
        bad.positions[0] += 1.0 / 512.0;
        assert!(check_item(&model, &placed, &bad, &sources).is_err());
        let mut bad = mesh.clone();
        bad.places[0] = 3.0;
        assert!(check_item(&model, &placed, &bad, &sources).is_err());
        let mut bad = mesh.clone();
        bad.colours[16] = 11;
        assert!(check_item(&model, &placed, &bad, &sources).is_err());
        assert!(check_item(&model, &placed, &mesh, &sources[..1]).is_err());
        // A place outside the picture is refused.
        let mut out = model.clone();
        out.shapes[0].places[0] = [100, 4];
        assert!(item_mesh(&out, &placed).is_err());
    }

    /// Every item model file on the player's disc into meshes, each checked against its file as it is written; the
    /// counts; a set's model and a picked-up item's read back with every material's picture written.
    #[test]
    fn the_discs_item_models() {
        let disc = test_disc();
        let data = std::env::temp_dir().join(format!("sh-convert-items-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let index = crate::pictures3d::convert(disc, &data).unwrap();
        pictures_listed(&index).unwrap();
        let w = convert(disc, &data).unwrap();
        eprintln!("{w:#?}");
        assert_eq!(w.files, 87, "IT_000-IT_006, 78 picked-up items, ITEM_00 and FOOK");
        assert_eq!(w.meshes, 7 + 34 + 30 + 36 + 32 + 40 + 39 + 78 + 1 + 6);
        assert_eq!(w.counted.unplaced, 0, "every pictured shape finds its picture");
        assert_eq!(w.counted.built_normals, 0);

        // The health drink (UNQ20) is set 0's model 0 and every other set's model 1, drawn from the common picture.
        let drink: Mesh = read_record(&data, "ITEM-UNQ20.0").unwrap();
        let set1: Mesh = read_record(&data, "ITEM-IT_001.1").unwrap();
        assert_eq!(drink, set1);
        assert!(drink.materials.iter().all(|m| m.picture == "pictures3d/TIM00"), "{:?}", drink.materials);
        // Set 1's own items draw from its set picture, TIM02; set 2's from TIM01.
        let set1_key: Mesh = read_record(&data, "ITEM-IT_001.17").unwrap();
        assert!(set1_key.materials.iter().any(|m| m.picture == "pictures3d/TIM02"));
        let set2_key: Mesh = read_record(&data, "ITEM-IT_002.17").unwrap();
        assert!(set2_key.materials.iter().any(|m| m.picture == "pictures3d/TIM01"));
        // The normals face out as the file's corner order does: (corner 2 - corner 0) x (corner 1 - corner 0) of each
        // triangle points along its corners' normals.
        let (mut along, mut against) = (0, 0);
        for path in model_files(disc) {
            let name = crate::banks::record_name(&path);
            for m in 0..models(&disc.file(&path).unwrap()).unwrap().len() {
                let mesh: Mesh = read_record(&data, &format!("{name}.{m}")).unwrap();
                let at = |v: u32| -> [f64; 3] { std::array::from_fn(|a| f64::from(mesh.positions[v as usize * 3 + a])) };
                for t in mesh.indices.chunks_exact(3) {
                    let Some(face) = face_normal(&[at(t[0]), at(t[1]), at(t[2])]) else { continue };
                    for &v in t {
                        let n = &mesh.normals[v as usize * 3..v as usize * 3 + 3];
                        let dot: f64 = (0..3).map(|a| face[a] * f64::from(n[a])).sum();
                        if dot > 0.0 { along += 1 } else { against += 1 }
                    }
                }
            }
        }
        eprintln!("item normals along their faces' {along}, against {against}");
        assert!(along > 100 * against, "along {along}, against {against}");
        // The dial lock draws from its own picture.
        let fook: Mesh = read_record(&data, "ITEM-FOOK.0").unwrap();
        assert!(fook.materials.iter().all(|m| m.picture == "pictures3d/FOOK"));
        for mesh in [&drink, &set1_key, &set2_key, &fook] {
            for m in &mesh.materials {
                if !m.picture.is_empty() {
                    let p: engine::assets::Picture = read_record(&data, m.picture.strip_prefix("pictures3d/").unwrap()).unwrap();
                    assert!(m.layer < p.layers, "{m:?}");
                    for v in mesh.places.chunks_exact(2) {
                        assert!(v[0] < p.width as f32 && v[1] < p.height as f32);
                    }
                }
            }
        }
        let _ = std::fs::remove_dir_all(&data);
    }
}
