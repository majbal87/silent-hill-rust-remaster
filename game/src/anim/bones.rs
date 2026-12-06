// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The bones: each a coordinate system of its parent's, its own turn and move (which the keyframes set), and its world
//! matrix, brought up to date only when it or a parent above it is out of date (translation gfx/view.rs:280-325, the
//! game's rule for every bone's world matrix). A model's bones are a list with no fixed count.

use crate::GameData;
use crate::maths::{self, Order, Transform};

/// No turn and no move.
pub const IDENTITY: Transform = Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [0; 3] };

/// A bone: its parent (none: a root), its own turn and move in its parent's system, its world matrix, and how many
/// times that was brought up to date since the bone was last set (0: out of date).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bone {
    pub parent: Option<usize>,
    pub local: Transform,
    pub world: Transform,
    pub fresh: u32,
}

/// A model's bones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bones {
    pub list: Vec<Bone>,
}

impl Bones {
    /// At least `count` bones, the new ones cleared.
    pub fn fit(&mut self, count: usize) {
        if self.list.len() < count {
            self.list.resize(count, Bone::default());
        }
    }

    /// Bone `bone`'s world matrix: first the bone and the parents above it brought up to date, from the highest out of
    /// date down (a root's world matrix its own, another's its parent's world matrix times its own); a bone already up
    /// to date keeps its world matrix, even when a parent's changed since (gfx/view.rs:295-325).
    pub fn world(&mut self, bone: usize) -> Transform {
        self.refresh(bone);
        self.list[bone].world
    }

    fn refresh(&mut self, bone: usize) {
        let b = self.list[bone];
        if b.fresh != 0 {
            return;
        }
        let world = match b.parent {
            None => b.local,
            Some(parent) => {
                self.refresh(parent);
                maths::compose(&self.list[parent].world, &b.local)
            }
        };
        let b = &mut self.list[bone];
        b.world = world;
        b.fresh = b.fresh.wrapping_add(1);
    }

    /// Turns bone `bone` by the angles (4096 a turn): its own rotation times the Z-X-Y rotation turned back for
    /// (`x`, `y`, `z`), `y` kept to 16 bits; it stays marked as it was (skeleton.rs:50-56).
    pub fn turn(&mut self, data: &GameData, bone: usize, z: i16, x: i16, y: i32) {
        let rotation = maths::rotation(data, [x as i32, y as i16 as i32, z as i32], Order::ZxyInverse);
        let local = &mut self.list[bone].local;
        local.rotation = maths::mul(&local.rotation, &rotation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> GameData {
        let sine = (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect();
        GameData { sine, ..GameData::default() }
    }

    /// A quarter turn about Y.
    const QUARTER_Y: [[i32; 3]; 3] = [[0, 0, 4096], [0, 4096, 0], [-4096, 0, 0]];

    /// A bone's world matrix: its parent's times its own; brought up to date once, kept while it is up to date.
    #[test]
    fn bone_matrix() {
        let mut bones = Bones::default();
        bones.fit(2);
        bones.list[0].local = Transform { rotation: QUARTER_Y, translation: [100, 0, 0] };
        bones.list[1] = Bone { parent: Some(0), local: Transform { rotation: IDENTITY.rotation, translation: [8, 2, 0] }, ..Bone::default() };
        let world = bones.world(1);
        // (8, 2, 0) turned a quarter about Y is (0, 2, -8), then moved by (100, 0, 0).
        assert_eq!(world, Transform { rotation: QUARTER_Y, translation: [100, 2, -8] });
        assert_eq!((bones.list[0].fresh, bones.list[1].fresh), (1, 1));
        // The root moved but not marked: the child keeps its world matrix.
        bones.list[0].local.translation = [0; 3];
        assert_eq!(bones.world(1).translation, [100, 2, -8]);
        // The child marked: it takes the root's world matrix as it is, the root (up to date) not again.
        bones.list[1].fresh = 0;
        assert_eq!(bones.world(1).translation, [100, 2, -8]);
        // Both marked: both again.
        bones.list[0].fresh = 0;
        bones.list[1].fresh = 0;
        assert_eq!(bones.world(1).translation, [0, 2, -8]);
        assert_eq!(bones.list[0].fresh, 1);
    }

    /// Turned by a quarter about Y: its rotation times the turned-back Z-X-Y rotation of (0, 1024, 0), which for one
    /// axis is the quarter turn itself (the turn of the negated angle, transposed).
    #[test]
    fn turn_a_bone() {
        let d = data();
        let mut bones = Bones::default();
        bones.fit(1);
        bones.list[0].local = IDENTITY;
        bones.turn(&d, 0, 0, 0, 1024);
        assert_eq!(bones.list[0].local.rotation, QUARTER_Y);
        // y kept to 16 bits: 1024 + 65536 turns as 1024.
        bones.turn(&d, 0, 0, 0, 1024 + 65536);
        assert_eq!(bones.list[0].local.rotation, [[-4096, 0, 0], [0, 4096, 0], [0, 0, -4096]]);
        assert_eq!(bones.list[0].fresh, 0);
    }
}
