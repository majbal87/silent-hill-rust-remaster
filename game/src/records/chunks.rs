// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map chunks (decisions SCENE, NOCAP), converted once from the player's disc: one record `chunks/<NAME>` per chunk
//! file (a 40-metre square of a map, named by its map's tag and its grid place), and the list of them `chunks/chunks`.
//!
//! A chunk keeps what the game reads from it: the models its instances use (by name, from the map's global model
//! library or from the chunk's own), its own model library (its models and its materials with their names, read once
//! with the chunk and kept with it, decision CHUNKLIB), its model groups (each its instances with their matrices, its lamp glows, the
//! areas it is seen from and its box), the groups drawn from each of its 5 x 5 cells of 8 metres in their drawn order,
//! and its collision (its place, the ground mesh's split corners, ground surfaces with their ground kinds, edges, round
//! posts, and its grid of collision cells, each listing its elements and surfaces). Every list has the length the
//! chunk's data gives it, and every number naming an entry of a list (`Numbers`, `Entry`) or a grid's size is a
//! 32-bit number: none has a fixed count.

use std::ops::Deref;

use engine::named::{Field, Leaf, Named, Record, Visitor};

use crate::records::models::Models;

/// The list of the disc's chunks, in the file table's order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chunks {
    pub chunks: Vec<ChunkFile>,
}

/// A chunk's file: its name (its record's) and its number in the file table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChunkFile {
    pub name: String,
    pub file: u32,
}

/// The name of the list's record.
pub const LIST: &str = "chunks";

impl Chunks {
    /// The chunks of the map whose chunk names start with `tag`, from file `first` on, each at its grid place (the two
    /// hexadecimal numbers after the tag: x, then z, each a signed byte), in the file table's order: a later file at a
    /// place takes it (the game's grid rule, translation world/chunks.rs:521-547).
    pub fn grid(&self, tag: &str, first: u32) -> Vec<(i32, i32, &str)> {
        self.chunks
            .iter()
            .filter(|c| c.file >= first)
            .filter_map(|c| grid_place(&c.name, tag).map(|(x, z)| (x, z, c.name.as_str())))
            .collect()
    }
}

/// The grid place of the chunk named `name` in the map tagged `tag`: the name starts with the tag, and the four
/// characters after it are two hexadecimal numbers (digits and upper-case A-F), x then z, each a signed byte
/// (translation math/hex.rs:19-25, world/chunks.rs:538-542).
pub fn grid_place(name: &str, tag: &str) -> Option<(i32, i32)> {
    let rest = name.as_bytes().strip_prefix(tag.as_bytes())?;
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    };
    let byte = |at: usize| -> Option<i32> {
        let (high, low) = (digit(*rest.get(at)?)?, digit(*rest.get(at + 1)?)?);
        Some((high << 4 | low) as i8 as i32)
    };
    Some((byte(0)?, byte(2)?))
}

/// One chunk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chunk {
    /// The chunk place its file gives (the game moves the chunk and its collision from it to its grid place when it
    /// places it, translation world/ipd.rs:645-652).
    pub file_x: i8,
    pub file_z: i8,
    /// The models its instances use, by an instance's model number.
    pub models: Vec<ModelUse>,
    /// Its own model library: the models its `ModelUse`s with `global` false name, and its materials with their names.
    pub library: Models,
    /// Its model groups.
    pub groups: Vec<Group>,
    /// Each of its 5 x 5 cells (8 metres, cell (x, z) at z * 5 + x): the groups drawn from it, in their drawn order.
    pub cells: Vec<Cell>,
    pub collision: Collision,
}

/// A model an instance uses: its name, and whether it is in the map's global model library (else in the chunk's own,
/// `Chunk::library`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModelUse {
    pub name: String,
    pub global: bool,
}

/// A model group: its instances, its lamp glows, the areas it is seen from and its box on the ground (min and max x
/// and z, in 1/256 metre in the chunk; the box's height is the game's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    pub instances: Vec<Instance>,
    pub glows: Vec<Glow>,
    pub areas: Vec<Area>,
    pub min_x: i16,
    pub max_x: i16,
    pub min_z: i16,
    pub max_z: i16,
}

/// A model placed in a group: its model number (in the chunk's models), its rotation (3 x 3, row by row, 1.0 = 4096)
/// and its position in the chunk (1/256 metre).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Instance {
    pub model: u32,
    pub rotation: [i16; 9],
    pub position: [i32; 3],
}

/// A lamp's glow: its place in the chunk (1/256 metre) and its kind (the game draws kinds 0 and 1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Glow {
    pub x: i16,
    pub y: i16,
    pub z: i16,
    pub kind: i8,
}

/// An area a group is seen from: a point strictly inside it (1/256 metre in the chunk) sees the group.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub min_x: i16,
    pub max_x: i16,
    pub min_z: i16,
    pub max_z: i16,
}

/// Numbers naming entries of one of the chunk's lists, in their order: any count, each of any size.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Numbers(pub Vec<u32>);

impl Deref for Numbers {
    type Target = [u32];
    fn deref(&self) -> &[u32] {
        &self.0
    }
}

impl Field for Numbers {
    fn visit_field(&mut self, name: &str, v: &mut dyn Visitor) {
        let mut len = self.0.len();
        v.list(name, &mut len);
        self.0.resize(len, 0);
        for n in &mut self.0 {
            v.leaf(name, Leaf::U32(n));
        }
    }
}

/// The number of an entry of one of the chunk's lists, or none (kept as a list of none or one number).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry(pub Option<u32>);

impl Field for Entry {
    fn visit_field(&mut self, name: &str, v: &mut dyn Visitor) {
        let mut len = usize::from(self.0.is_some());
        v.list(name, &mut len);
        let mut n = self.0.unwrap_or(0);
        if len > 0 {
            v.leaf(name, Leaf::U32(&mut n));
        }
        self.0 = (len > 0).then_some(n);
    }
}

/// A cell's groups, by number, in their drawn order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub groups: Numbers,
}

/// A chunk's collision: its place (1/256 metre), the ground mesh's split corners, its ground surfaces, its edges and
/// round posts (the elements: the edges first, then the posts), and its grid of collision cells (`cell_size` a side,
/// more than 0 when there are cells; `cells_x` by `cells_z`, cell (x, z) at z * cells_x + x). A chunk with no
/// collision has none of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Collision {
    pub x: i32,
    pub z: i32,
    pub corners: Vec<Corner>,
    pub surfaces: Vec<Surface>,
    pub edges: Vec<Edge>,
    pub posts: Vec<Post>,
    pub cell_size: i16,
    pub cells_x: u32,
    pub cells_z: u32,
    pub cells: Vec<CollisionCell>,
}

/// A split corner of the ground mesh (1/256 metre in the chunk).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Corner {
    pub x: i16,
    pub y: i16,
    pub z: i16,
}

/// A ground surface: a point of it and its height there (1/256 metre), its tilt along x and z, its ground kind,
/// whether it has no height, its contact slot, and the collision flag bit that enables it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Surface {
    pub x: i16,
    pub height: i16,
    pub z: i16,
    pub tilt_x: i16,
    pub tilt_z: i16,
    pub ground: u8,
    pub no_height: u8,
    pub slot: u8,
    pub flag_bit: u8,
}

/// An edge of the ground mesh: its direction (x, z) and length (1/256 metre, more than 0), the collision flag bit
/// that enables it, its two corners and the surface on each side (none: no surface there).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edge {
    pub dir_x: i16,
    pub dir_z: i16,
    pub length: i16,
    pub flag_bit: u8,
    pub corner0: u32,
    pub corner1: u32,
    pub surface0: Entry,
    pub surface1: Entry,
}

/// A round post: its ground kind, whether it has no height, the collision flag bit that enables it, its place in the
/// chunk (1/256 metre, y its top) and its radius.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Post {
    pub ground: u8,
    pub no_height: u8,
    pub flag_bit: u8,
    pub x: i16,
    pub y: i16,
    pub z: i16,
    pub radius: i16,
}

/// A collision cell: the elements (edges, then posts after them by number) and the surfaces in it, by number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CollisionCell {
    pub elements: Numbers,
    pub surfaces: Numbers,
}

impl Record for Chunks {
    const KIND: &'static str = "chunks";
}

impl Record for Chunk {
    const KIND: &'static str = "chunks";
}

macro_rules! named {
    ($($t:ty { $($f:ident),* $(,)? })*) => {$(
        impl Named for $t {
            fn visit(&mut self, v: &mut dyn Visitor) {
                $(self.$f.visit_field(stringify!($f), v);)*
            }
        }
    )*};
}

named! {
    Chunks { chunks }
    ChunkFile { name, file }
    Chunk { file_x, file_z, models, library, groups, cells, collision }
    ModelUse { name, global }
    Group { instances, glows, areas, min_x, max_x, min_z, max_z }
    Instance { model, rotation, position }
    Glow { x, y, z, kind }
    Area { min_x, max_x, min_z, max_z }
    Cell { groups }
    Collision { x, z, corners, surfaces, edges, posts, cell_size, cells_x, cells_z, cells }
    Corner { x, y, z }
    Surface { x, height, z, tilt_x, tilt_z, ground, no_height, slot, flag_bit }
    Edge { dir_x, dir_z, length, flag_bit, corner0, corner1, surface0, surface1 }
    Post { ground, no_height, flag_bit, x, y, z, radius }
    CollisionCell { elements, surfaces }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_places_by_name() {
        assert_eq!(grid_place("THRFF03", "THR"), Some((-1, 3)));
        assert_eq!(grid_place("THR05FD", "THR"), Some((5, -3)));
        assert_eq!(grid_place("BTT_00FF", "BTT_"), Some((0, -1)));
        // Another map's tag, a lower-case or missing digit: no place.
        assert_eq!(grid_place("DRU0000", "DR"), None);
        assert_eq!(grid_place("THR0a00", "THR"), None);
        assert_eq!(grid_place("THR000", "THR"), None);
        let list = Chunks {
            chunks: vec![
                ChunkFile { name: "THR0000".into(), file: 5 },
                ChunkFile { name: "SC0101".into(), file: 6 },
                ChunkFile { name: "THRFF03".into(), file: 7 },
            ],
        };
        assert_eq!(list.grid("THR", 0), vec![(0, 0, "THR0000"), (-1, 3, "THRFF03")]);
        assert_eq!(list.grid("THR", 6), vec![(-1, 3, "THRFF03")]);
    }

    /// Numbers past a byte, a grid past 255 a side and an edge with no surface on one side read back as written.
    #[test]
    fn numbers_of_any_size() {
        let mut chunk = Chunk {
            cells: vec![Cell { groups: Numbers(vec![300, 0, 70_000]) }, Cell::default()],
            collision: Collision {
                edges: vec![Edge { corner0: 256, corner1: 1000, surface0: Entry(None), surface1: Entry(Some(512)), ..Default::default() }],
                cells_x: 300,
                cells_z: 2,
                cells: vec![CollisionCell { elements: Numbers(vec![999]), surfaces: Numbers(vec![]) }],
                ..Default::default()
            },
            ..Default::default()
        };
        let dir = std::env::temp_dir().join(format!("sh-chunk-numbers-{}", std::process::id()));
        engine::named::write_record(&dir, "TEST", &mut chunk).unwrap();
        let back: Chunk = engine::named::read_record(&dir, "TEST").unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(back, chunk);
    }
}
