// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A glow (Version 1's and Version 2's gfx/fx/glow.rs; the boiler switch's light in map 1_s00): a soft light spot put at a
//! point for one step, the place's objects putting it there again each step it should show.
//!
//! `place` takes an effect slot (kind 31); the slots' step frees it and keeps what the hand-over draws: a square of its
//! size at its place, facing the camera, in the game's dim red, added, a little nearer the camera than it stands.
//!
//! The fixed numbers, and who decided them: the slot kind, the colour, the picture's texels, the nearness: the game's.
//! Its test against the screen's edges was the console's clipping: the renderer clips.

use engine::scene::{self, Blend, Id, Shape, metres_from_256ths};

use crate::World;
use crate::maths::Vector;
use crate::records::pictures3d::SWITCH_GLOW;

use super::map_fx::item;
use super::slots::Slot;

/// The slot kind of a glow.
pub const KIND: u8 = 31;
/// Its colour.
const COLOUR: [u8; 3] = [0x20, 0x10, 0x10];
/// How much nearer the camera it is drawn (256ths of a metre).
const NEARER: i32 = 32;
/// The picture's texels, the game's corners: the bottom of the screen shows the picture's top.
const PLACES: [[f32; 2]; 4] = [[0.0, 63.0], [63.0, 63.0], [0.0, 0.0], [63.0, 0.0]];

/// A glow: its place (256ths of a metre; y as the game holds it) and its size (a 16th of it is its half width, in 256ths
/// of a metre).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Glow {
    x: i32,
    y: i16,
    z: i32,
    size: u16,
}

/// A glow put at `at` (4096ths of a metre) for this step, of size `size`.
pub fn place(w: &mut World, at: Vector, size: u16) {
    w.effects.slots.take(Slot::Glow(Glow { x: at[0] >> 4, y: (at[1] >> 4) as i16, z: at[2] >> 4, size }));
}

/// Glow `i` stepped: kept for the hand-over, its slot freed.
pub fn step(w: &mut World, i: usize) {
    let Slot::Glow(glow) = w.effects.slots.list[i] else { return };
    w.effects.slots.list[i] = Slot::Free;
    w.effects.map_fx.glows.push(glow);
}

/// The glows the step made, handed over.
pub fn hand_over(w: &World, scene: &mut scene::Frame) {
    for (n, g) in w.effects.map_fx.glows.iter().enumerate() {
        let side = metres_from_256ths(g.size as i32) / 16.0 * 2.0;
        let at = [g.x, g.y as i32, g.z].map(metres_from_256ths);
        let shape = Shape::Sprite { place: at, size: [side, side], places: PLACES, from_corner: false };
        let mut it = item(Id::of(super::ids::GLOW, n as u64), shape, SWITCH_GLOW, COLOUR, Blend::Add);
        it.nearer = metres_from_256ths(NEARER);
        it.light = Some("boiler-glow");
        scene.hand_item(it);
    }
}
