// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What Harry and the characters collide with (decision MOVE): an upright cylinder moved against the active chunks'
//! collision (decision NOCAP: as many active chunks as the map type keeps) and the other characters' cylinders, the
//! ground at a point, rays and lines of sight through the same data, and the map's trigger boxes that lower the
//! ceiling. The maths, branches, order and values are the translation's (port/v2/native/src/physics: collide.rs,
//! cells.rs, rays.rs, sight.rs, triggers.rs); the state is our own.
//!
//! What a query runs against is handed in as a `Space`: the map's set-up active chunks (`Placed`), what lies at a
//! world point (`Under`), every character as the collision sees it (`Body`, with its `Shape`) and the game's tables.
//! What the collision keeps from frame to frame is `Physics`: the collision flags, the triggers near Harry, the last
//! ground probed, the marks that test each map element once per pass (`Checks`, one per placed chunk, fresh when a
//! chunk is read again, as its file's are) and the length of the last ray set up.
//!
//! Units: world places in 1/4096 metre (Y down), the collision's own work in 1/256 metre (a world place `>> 4`, as
//! the chunks' data is), angles in 4096ths of a turn, fractions and directions in 4096ths.

mod cells;
mod collide;
pub mod movement;
mod rays;
mod sight;
mod triggers;

#[cfg(test)]
mod tests;

use crate::GameData;
use crate::records::chunks::Collision;

pub use triggers::{FLAG_MAP, FLAG_OBJECTS, FLAG_OBJECTS_ALT};

/// Ground kinds: the default, and none (a drop: no ground).
pub const GROUND_DEFAULT: i32 = 0;
pub const GROUND_NONE: i32 = 12;

/// A character's collision state: ignored, the player's, 2, an NPC's, 4, and no collision with the map.
pub const STATE_IGNORE: i8 = 0;
pub const STATE_PLAYER: i8 = 1;
pub const STATE_2: i8 = 2;
pub const STATE_NPC: i8 = 3;
pub const STATE_4: i8 = 4;
pub const STATE_NO_MAP: i8 = 5;

/// The ceiling when there is none: 16 metres up.
pub const NO_CEILING: i32 = -16 * 4096;

/// A margin of 0.1 metre.
const MARGIN: i32 = 409;

/// What the collision keeps from frame to frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Physics {
    /// The collision flags: bit 0 the map, bit 1 the objects, bit 2 the other objects; a map element collides only
    /// while its flag bit is set.
    pub flags: u16,
    /// The flags saved before a spot changed them (`apply_spot_flags`).
    pub saved_flags: u16,
    /// The map's triggers near Harry this frame, as many as there are.
    pub nearby: Vec<Trigger>,
    /// The last ground probed (`probe_ground`).
    pub probe: GroundProbe,
    /// The length of the last ray set up (1/256 metre): what a ray that was never set up reports.
    pub last_ray_length: i16,
    /// The marks of each placed chunk, kept while it stays placed.
    checks: Vec<ChunkChecks>,
}

impl Default for Physics {
    fn default() -> Physics {
        Physics {
            flags: 0,
            saved_flags: 0,
            nearby: Vec::new(),
            probe: GroundProbe::default(),
            last_ray_length: 0,
            checks: Vec::new(),
        }
    }
}

/// The last ground probed: the point (`y` its height), the ground there, and its kind (-1: none probed yet, as the
/// game starts).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroundProbe {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub surface: Surface,
    pub kind: i32,
}

impl Default for GroundProbe {
    fn default() -> GroundProbe {
        GroundProbe { x: 0, y: 0, z: 0, surface: Surface::default(), kind: -1 }
    }
}

/// The marks that test each element of a placed chunk once per pass: the pass number and a mark per element (its
/// edges, then its posts). A new chunk starts at 0, as the files hold them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checks {
    pass: u8,
    marks: Vec<u8>,
}

impl Checks {
    fn new(collision: &Collision) -> Checks {
        Checks { pass: 0, marks: vec![0; collision.edges.len() + collision.posts.len()] }
    }

    /// A new pass: the marks are cleared when the pass number passes 252.
    fn begin(&mut self) {
        self.pass = self.pass.wrapping_add(1);
        if self.pass > 252 {
            self.pass = 0;
            self.marks.fill(0);
        }
    }

    /// The end of a pass: the next one gets the next number.
    fn end(&mut self) {
        self.pass = self.pass.wrapping_add(1);
    }

    /// Whether element `e` is not tested yet in this pass; if so, it is now.
    fn take(&mut self, e: usize) -> bool {
        let Some(mark) = self.marks.get_mut(e) else { return false };
        if self.pass >= *mark {
            *mark = self.pass.wrapping_add(1);
            true
        } else {
            false
        }
    }
}

/// A placed chunk's marks and which chunk they are for.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ChunkChecks {
    name: String,
    x: i32,
    z: i32,
    checks: Checks,
}

/// A set-up active chunk as the collision reads it: its name, its collision, and where its collision is on the map
/// (1/256 metre: the chunk's own place moved to its grid place).
#[derive(Clone, Copy, Debug)]
pub struct Placed<'a> {
    pub name: &'a str,
    pub collision: &'a Collision,
    pub x: i32,
    pub z: i32,
}

/// What lies at a world point: a set-up active chunk (its place in `Space::chunks`), a chunk of the map not read yet,
/// or no chunk of the map (the map's empty collision).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Under {
    Chunk(usize),
    NotRead,
    NoChunk,
}

/// What a query runs against.
#[derive(Clone, Copy)]
pub struct Space<'a> {
    pub data: &'a GameData,
    /// The set-up active chunks with collision, in the map's order.
    pub chunks: &'a [Placed<'a>],
    /// What lies at a world point (x, z).
    pub under: &'a dyn Fn(i32, i32) -> Under,
    /// Every character, Harry included; the characters other than Harry are taken in this order, then Harry.
    pub bodies: &'a [Body<'a>],
}

/// A character as the collision sees it.
#[derive(Clone, Copy, Debug)]
pub struct Body<'a> {
    /// Its kind (the game's character number; 0 none).
    pub kind: i32,
    /// It is Harry.
    pub harry: bool,
    pub health: i32,
    pub position: [i32; 3],
    /// Its heading (its turn about Y).
    pub heading: i32,
    pub shape: &'a Shape,
}

/// A character's collision shape: its box (top, bottom and height relative to its position, Y down; the height of
/// its eyes), its cylinder's radius and its outer radius, where the box and the cylinder sit from its position on the
/// ground plane, its collision state, and the extra cylinders it carries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    pub top: i16,
    pub bottom: i16,
    pub height: i16,
    pub eyes: i16,
    pub radius: i16,
    pub outer_radius: i16,
    pub box_x: i16,
    pub box_z: i16,
    pub cylinder_x: i16,
    pub cylinder_z: i16,
    pub state: i8,
    pub extras: Vec<Extra>,
}

/// An extra cylinder a character carries: its place, its top and bottom relative to it, its radius and collision
/// state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extra {
    pub position: [i32; 3],
    pub top: i16,
    pub bottom: i16,
    pub radius: i16,
    pub state: i8,
}

/// A box of the map that lowers the ceiling (the map's record keeps its list).
pub use crate::records::maps::Trigger;

/// The ground at a point: its height (Y down), its tilt along x and z (4096ths per unit), its kind (`GROUND_NONE`: a
/// drop).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Surface {
    pub height: i32,
    pub tilt_x: i16,
    pub tilt_z: i16,
    pub kind: i8,
}

/// What a character's move gives back: the move it may make, the ground there, the ceiling (`NO_CEILING`: none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CollisionResult {
    pub offset: [i32; 3],
    pub ground: Surface,
    pub ceiling: i32,
}

/// What a ray gives back: whether it hit, the ground kind there, where it ended, the character it hit (its place in
/// `Space::bodies`), how far along, the ground height there, the heading of what it hit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RayHit {
    pub hit: bool,
    pub ground_kind: u8,
    pub target: [i32; 3],
    pub character: Option<usize>,
    pub distance: i32,
    pub ground_height: i32,
    pub heading: i16,
}

/// An upright cylinder moving: its place, its bottom and top relative to it (Y down), its radius, its collision
/// state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Cylinder {
    position: [i32; 3],
    bottom: i16,
    top: i16,
    radius: i16,
    state: i8,
}

impl Physics {
    /// The marks of `chunks`, in their order: a chunk still placed keeps its own, a newly placed one starts fresh, one
    /// no longer placed is dropped.
    fn checks_for(&mut self, chunks: &[Placed<'_>]) -> &mut [ChunkChecks] {
        let same = self.checks.len() == chunks.len()
            && self.checks.iter().zip(chunks).all(|(c, p)| c.name == p.name && c.x == p.x && c.z == p.z);
        if !same {
            let mut old = std::mem::take(&mut self.checks);
            self.checks = chunks
                .iter()
                .map(|p| {
                    match old.iter().position(|c| c.name == p.name && c.x == p.x && c.z == p.z) {
                        Some(i) => old.swap_remove(i),
                        None => ChunkChecks { name: p.name.to_string(), x: p.x, z: p.z, checks: Checks::new(p.collision) },
                    }
                })
                .collect();
        }
        &mut self.checks
    }
}

/// `a * b >> 12` with the product in 32 bits.
fn mul12(a: i32, b: i32) -> i32 {
    a.wrapping_mul(b) >> 12
}

/// The length of (`x`, `z`): `x * x + z * z` in 32 bits, its square root.
fn length_xz(x: i32, z: i32) -> i32 {
    sqrt(x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z)))
}

/// The square root of a value the game holds in 32 bits.
fn sqrt(v: i32) -> i32 {
    crate::maths::sqrt(v as u32) as i32
}

fn sin(data: &GameData, angle: i32) -> i32 {
    crate::maths::sin(data, angle)
}

fn cos(data: &GameData, angle: i32) -> i32 {
    crate::maths::cos(data, angle)
}

fn atan2(y: i32, x: i32) -> i32 {
    crate::maths::atan2(y, x)
}

/// The point (`x`, `z`) turned into the frame of the direction (`dir_x`, `dir_z`) (4096ths): how far along the
/// direction, how far across it, in 16 bits. The turn's across row is the direction's sine negated, one less when
/// its cosine's 16 bits are not 0 (the game's turn takes its across row from the direction word negated as a whole);
/// the point's two values are its low 16 bits; each sum is shifted down by 12.
fn turn_xz(dir_x: i32, dir_z: i32, x: i32, z: i32) -> (i16, i16) {
    let word = (dir_x as u32 & 0xFFFF).wrapping_add((dir_z as u32) << 16);
    let across_x = (word.wrapping_neg() >> 16) as i16 as i64;
    let (cos, sin) = (dir_x as i16 as i64, dir_z as i16 as i64);
    let (x, z) = (x as i16 as i64, z as i16 as i64);
    let along = ((cos * x + sin * z) >> 12) as i32 as i16;
    let across = ((across_x * x + cos * z) >> 12) as i32 as i16;
    (along, across)
}

/// `v` (16 bits each) scaled by the fraction `f` (its 16 bits, 4096ths), each kept in 16 bits.
fn scale16(f: i32, v: [i32; 3]) -> [i16; 3] {
    let f = f as i16 as i64;
    v.map(|c| ((f * c as i16 as i64) >> 12).clamp(-0x8000, 0x7FFF) as i16)
}
