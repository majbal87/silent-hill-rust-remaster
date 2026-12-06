// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The exit key's shimmer in the sewer (map5_s00): thirteen effect slots of the map's kind 32, a patch of water and up to
//! twelve glints at random over the key, each with a brightness that wanders each frame while Harry is in that part of the
//! sewer and it isn't dark with the flashlight allowed (facts: Version 2's maps/map5_s00.rs `start_key_shimmer`,
//! `draw_key_shimmer`).
//!
//! The rules run in the slots' step (the slots taken in the game's order, their random draws); the hand-over draws what
//! the step left, as Version 1's maps/map5_s00.rs `draw_key_shimmer` draws it. Both lie flat half a metre under the
//! floor's level, from the three cells of the blood's picture the steam's puffs are (u 224-255, v 160-255, a slot's
//! own of the three): a glint is a square up to 3 m across by its brightness, taken away from what is behind it, the
//! fainter the brighter it is (the picture's colour row 0); the patch of water is a grid of 4 by 4 quads over
//! (-93.5 to -90.5, 6.6 to 9.6) m, each an eighth of the cell, added in a dim red while the light on the water there
//! is bright (the picture's colour row 10). Each is drawn half a metre farther in the game's order than it lies.
//!
//! What changed from the original, and why: the original lost the patch's first quad (its corners' depths ran one past
//! their list onto the first one's): a bug, fixed, so all sixteen are drawn. Its tests of a quad's corner against the
//! screen's edges and the far end of its drawing order were the console's: the renderer clips.
//! docs/notes/differences-from-the-original.md.

use engine::scene::{self, Blend, Id, Shape, metres_from_256ths, place_from_4096ths};

use super::map_fx::item;
use super::slots::{Frame, Slot};
use crate::World;
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::maths;
use crate::records::pictures3d::{SHIMMER_GLINT, SHIMMER_WATER};

/// The game's number for the kind.
pub const KIND: u8 = 32;

/// The harder edges of where it runs: Harry's x and z.
const ROOM_EAST: i32 = -80 * 4096;

/// A slot of the shimmer: a glint or the patch of water; its place and brightness (0-0xFFF) and which of three pictures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shimmer {
    pub glint: bool,
    pub x: i32,
    pub y: i16,
    pub z: i32,
    pub brightness: u16,
    pub frame: u8,
}

/// The shimmer's slots taken as the place is entered, the game's random draws in its order: the patch of water, then up
/// to twelve glints.
pub fn start(w: &mut World) {
    let frame = (w.random.next_15_bits() as u32 % 3) as u8;
    w.effects.slots.take(Slot::Shimmer(Shimmer { glint: false, frame, ..Shimmer::default() }));
    for _ in 0..12 {
        let x = (w.random.next_15_bits() as u32 % 6144) as i32 + (-92.75f32 * 4096.0) as i32;
        let z = (w.random.next_15_bits() as u32 % 6144) as i32 + (7.35f32 * 4096.0) as i32;
        let brightness = (w.random.next_15_bits() as u32 % 4096) as u16;
        let frame = (w.random.next_15_bits() as u32 % 3) as u8;
        w.effects.slots.take(Slot::Shimmer(Shimmer { glint: true, x, y: (0.5f32 * 4096.0) as i16, z, brightness, frame }));
    }
}

/// How far in the game's drawing order it is drawn behind where it lies (256ths of a metre).
const FARTHER: i32 = 128;
/// The height it lies at (4096ths of a metre, down from the floor's level).
const DEPTH: i32 = 2048;
/// The patch of water: its north-west corner, a quad's side (4096ths of a metre), and where the light is read.
const PATCH_WEST: i32 = -93 * 4096 - 2048;
const PATCH_NORTH: i32 = 39321;
const PATCH_STEP: i32 = 3072;
const PATCH_LIGHT_AT: [i32; 3] = [-92 * 4096, 2048, 33177];
/// The patch's red, and the light's shade from which it shows.
const PATCH_RED: u8 = 8;
const PATCH_LIT_FROM: u8 = 129;
/// The cells' corner in the picture and their size (texels).
const CELL_U: i32 = 224;
const CELL_V: i32 = 160;
const CELL: i32 = 32;

/// Whether the shimmer runs: Harry is in that part of the sewer and it isn't dark with the flashlight allowed.
fn runs(w: &World) -> bool {
    if w.harry.position[0] > ROOM_EAST || w.harry.position[2] < 0 {
        return false;
    }
    let flags = w.environment.current.preset.flags;
    !(flags & FLASHLIGHT_ALLOWED != 0 && flags & DARK != 0)
}

/// A slot's step: while the shimmer runs, a glint's brightness wanders (the game's draw at the same place in its
/// random stream).
pub fn step(w: &mut World, _f: &Frame, i: usize) {
    let Slot::Shimmer(mut e) = w.effects.slots.list[i] else { return };
    if !runs(w) {
        return;
    }
    if e.glint {
        let flicker = (w.random.next_15_bits() as u32 % 64) as i32 - 32;
        e.brightness = e.brightness.wrapping_add(flicker as u16);
        e.brightness = (e.brightness as i32).min(0xFFF).max(0) as u16;
        w.effects.slots.list[i] = Slot::Shimmer(e);
    }
}

/// Slot `i` handed over as the step left it (see the file's header); nothing while the shimmer does not run.
pub fn hand_over(w: &World, i: usize, e: &Shimmer, scene: &mut scene::Frame) {
    if !runs(w) {
        return;
    }
    let v = (CELL_V + CELL * e.frame as i32) as f32;
    let farther = -metres_from_256ths(FARTHER);
    if e.glint {
        let half = maths::mul_fixed(e.brightness as i32, 6144);
        let corner = |dx: i32, dz: i32| place_from_4096ths([e.x.wrapping_add(dx), e.y as i32, e.z.wrapping_add(dz)]);
        let corners = [corner(-half, half), corner(half, half), corner(-half, -half), corner(half, -half)];
        let (l, r) = (CELL_U as f32, (CELL_U + CELL - 1) as f32);
        let places = [[l, v], [r, v], [l, v + 31.0], [r, v + 31.0]];
        let shade = maths::mul_fixed(4096 - e.brightness as i32, 32).clamp(0, 16) as u8;
        let mut it = item(Id::of(super::ids::SHIMMER, i as u64), Shape::Decal { corners, places }, SHIMMER_GLINT, [shade; 3], Blend::SubtractHeld);
        it.nearer = farther;
        scene.hand_item(it);
        return;
    }
    if w.light.shade_at(PATCH_LIGHT_AT[0], PATCH_LIGHT_AT[1], PATCH_LIGHT_AT[2]) < PATCH_LIT_FROM {
        return;
    }
    let corner = |row: i32, column: i32| place_from_4096ths([PATCH_WEST + PATCH_STEP * column, DEPTH, PATCH_NORTH - PATCH_STEP * row]);
    for row in 0..4 {
        for column in 0..4 {
            let corners = [corner(row, column), corner(row, column + 1), corner(row + 1, column), corner(row + 1, column + 1)];
            let (l, t) = ((CELL_U + 8 * column) as f32, v + (8 * row) as f32);
            let places = [[l, t], [l + 7.0, t], [l, t + 7.0], [l + 7.0, t + 7.0]];
            let id = Id::of(super::ids::SHIMMER, ((i as u64) << 8) | (1 << 7) | (row * 4 + column) as u64);
            let mut it = item(id, Shape::Decal { corners, places }, SHIMMER_WATER, [PATCH_RED, 0, 0], Blend::Add);
            it.nearer = farther;
            it.light = Some("sewer-key");
            scene.hand_item(it);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The patch's corners are the game's: 0.75 m apart from (-93.5, 9.6) m to (-90.5, 6.6) m, half a metre down; a
    /// glint's shade falls from 16 as its brightness passes a half.
    #[test]
    fn the_patch_and_the_shade() {
        assert_eq!((PATCH_WEST, PATCH_NORTH), ((-93.5f32 * 4096.0) as i32, (9.6f32 * 4096.0) as i32));
        assert_eq!((PATCH_WEST + 4 * PATCH_STEP, PATCH_NORTH - 4 * PATCH_STEP), ((-90.5f32 * 4096.0) as i32, 27033));
        let shade = |brightness: i32| maths::mul_fixed(4096 - brightness, 32).clamp(0, 16);
        assert_eq!((shade(0), shade(2048), shade(3072), shade(4095)), (16, 16, 8, 0));
    }
}
