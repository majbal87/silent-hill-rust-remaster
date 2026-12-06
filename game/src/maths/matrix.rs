// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Matrices (U6): the product, a rotation read back as angles, and a coordinate system placed from a position and
//! angles. The 3D scene's (decision MATHS3D): a coordinate system's rotation and move, the rotation of a vector,
//! compose, world to view and the view matrix, each with the game's rounding.

use super::{Matrix, Order, Vector, atan2, rotation};
use crate::GameData;

/// a x b in 4.12: each element the full sum of products shifted down by 12, held to the game's 16 bits at their
/// ends.
pub(super) fn mul(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            let sum: i64 = (0..3).map(|k| a[r][k] as i64 * b[k][c] as i64).sum();
            (sum >> 12).clamp(i16::MIN as i64, i16::MAX as i64) as i32
        })
    })
}

/// A coordinate system: its rotation (4.12, each entry held in -32768..=32767 as the game's matrices keep them) and
/// its move (the game's whole units).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Transform {
    pub rotation: Matrix,
    pub translation: Vector,
}

impl Transform {
    /// The point `p` in this system's parent: turned by the rotation, then moved.
    pub fn apply(&self, p: Vector) -> Vector {
        let turned = rotate(&self.rotation, p);
        std::array::from_fn(|r| self.translation[r].wrapping_add(turned[r]))
    }
}

/// `v` turned by `m`: each row's full sum of products shifted down by 12 (arithmetic, so toward minus infinity), not
/// held to 16 bits (a caller that keeps it in a 16-bit field holds it there).
pub fn rotate(m: &Matrix, v: Vector) -> Vector {
    std::array::from_fn(|r| {
        let sum: i64 = (0..3).map(|k| m[r][k] as i64 * v[k] as i64).sum();
        (sum >> 12) as i32
    })
}

/// `parent` x `local`: the rotations multiplied column by column (each entry the sum shifted down by 12, held in
/// -32768..=32767), and `local`'s move turned by `parent`'s rotation and moved by `parent`'s move.
pub fn compose(parent: &Transform, local: &Transform) -> Transform {
    Transform { rotation: mul(&parent.rotation, &local.rotation), translation: parent.apply(local.translation) }
}

/// The picture's aspect in the world-to-view rotation (4.12): the game's 3D picture is 320 x 224 pixels shown as a
/// 4:3 picture, so its world-to-view rotation takes a world height at 4096 x 224 x 4 / (320 x 3) = 3822 of a width or
/// depth (the world-to-screen matrix: the camera's rotation turned back, times the picture's aspect;
/// measured on the original, its world-to-screen rotation's height column 3936 -> 3672 and 1135 -> 1059 at the
/// opening's first gameplay frame).
pub const PICTURE_ASPECT: i32 = 3822;

/// World to view from the camera's world system: its rotation transposed, times the picture's aspect (a world height
/// taken at `PICTURE_ASPECT`), no move. Everything the game draws in 3D is seen through it: each model's view matrix,
/// the world-to-screen move, the glows, the boxes' screen check, a character's depth.
pub fn world_to_view(camera_world: &Transform) -> Transform {
    let m = camera_world.rotation;
    let turned_back: Matrix = std::array::from_fn(|r| std::array::from_fn(|c| m[c][r]));
    let aspect: Matrix = [[4096, 0, 0], [0, PICTURE_ASPECT, 0], [0, 0, 4096]];
    Transform { rotation: mul(&turned_back, &aspect), translation: [0; 3] }
}

/// The view matrix of a system whose world matrix is `world`: its move taken relative to the camera's position, then
/// composed under world to view. The world matrix itself is left as it was (the game moves it by the camera and back,
/// so the world and view matrices together are `world` and this).
pub fn view_matrix(world: &Transform, camera_world: &Transform) -> Transform {
    let moved = Transform {
        rotation: world.rotation,
        translation: std::array::from_fn(|i| world.translation[i].wrapping_sub(camera_world.translation[i])),
    };
    compose(&world_to_view(camera_world), &moved)
}

/// The rotation `m` as angles applied Y, then X, then Z (x: pitch, y: yaw, z: roll). Looking straight up or down
/// (pitch a quarter turn) the roll is 0 and the yaw takes it all.
pub fn to_angles_yxz(m: &Matrix) -> Vector {
    let (m02, m22) = (m[0][2], m[2][2]);
    let flat = super::sqrt(m02.wrapping_mul(m02).wrapping_add(m22.wrapping_mul(m22)) as u32) as i32;
    let pitch = atan2(m[1][2].wrapping_neg(), flat) as i16 as i32;
    let (yaw, roll) = match pitch {
        1024 => (atan2(m[0][1], m[2][1]), 0),
        -1024 => (atan2(m[0][1].wrapping_neg(), m[2][1].wrapping_neg()), 0),
        _ => (atan2(m[0][2], m[2][2]), atan2(m[1][0], m[1][1])),
    };
    [pitch, yaw as i16 as i32, roll as i16 as i32]
}

/// A coordinate system placed at `pos` (4.12 world units; the system's move in 1/256ths) turned by `angles` (the
/// Z-X-Y rotation turned back): its rotation and its move.
pub fn place(data: &GameData, pos: Vector, angles: Vector) -> (Matrix, Vector) {
    (rotation(data, angles, Order::ZxyInverse), pos.map(|c| c >> 4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worked() {
        let one: Matrix = [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]];
        let m: Matrix = [[1, 2, 3], [4, 5, 6], [7, 8, 9]].map(|r: [i32; 3]| r.map(|v| v * 256));
        assert_eq!(mul(&one, &m), m);
        assert_eq!(mul(&m, &m)[0], [480, 576, 672]);
        let big: Matrix = [[32767, 0, 0], [0, -32768, 0], [0, 0, 1]];
        assert_eq!(mul(&big, &big), [[32767, 0, 0], [0, 32767, 0], [0, 0, 0]]);
        assert_eq!(to_angles_yxz(&one), [0, 0, 0]);
        // A quarter turn about Y: z goes to x.
        assert_eq!(to_angles_yxz(&[[0, 0, 4096], [0, 4096, 0], [-4096, 0, 0]]), [0, 1024, 0]);
    }

    const ONE: Matrix = [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]];
    /// A quarter turn about Y (z goes to x).
    const QUARTER_Y: Matrix = [[0, 0, 4096], [0, 4096, 0], [-4096, 0, 0]];

    #[test]
    fn rotate_shifts_down() {
        // Arithmetic: -1 x 2048 >> 12 = -1, not 0.
        assert_eq!(rotate(&[[2048, 0, 0], [0, 2048, 0], [0, 0, 2048]], [-1, 1, 3]), [-1, 0, 1]);
        // The full sum, not each product, is shifted: 1366 >> 12 is 0 alone, 3 x 1366 = 4098 >> 12 is 1.
        assert_eq!(rotate(&[[1366, 1366, 1366], ONE[1], ONE[2]], [1, 1, 1]), [1, 1, 1]);
        // Not held to 16 bits.
        assert_eq!(rotate(&ONE, [40000, -40000, 7]), [40000, -40000, 7]);
    }

    #[test]
    fn compose_values() {
        // A parent turned a quarter about Y at (100, -6963, 200), a child 1000 along its own z: 1000 along world x.
        let parent = Transform { rotation: QUARTER_Y, translation: [100, -6963, 200] };
        let local = Transform { rotation: ONE, translation: [0, 0, 1000] };
        let out = compose(&parent, &local);
        assert_eq!(out.rotation, QUARTER_Y);
        assert_eq!(out.translation, [1100, -6963, 200]);
        // The 16-bit entries held: 2.0 x 2.0 = 4.0 is 16384 x 4 = 65536 > 32767.
        let two = Transform { rotation: [[8192, 0, 0], [0, -8192, 0], [0, 0, 8192]], translation: [0; 3] };
        let four = compose(&two, &two);
        assert_eq!(four.rotation, [[16384, 0, 0], [0, 16384, 0], [0, 0, 16384]]);
        assert_eq!(compose(&four, &four).rotation, [[32767, 0, 0], [0, 32767, 0], [0, 0, 32767]]);
        let neg = Transform { rotation: [[-16384, 0, 0], ONE[1], ONE[2]], translation: [0; 3] };
        assert_eq!(compose(&neg, &four).rotation[0][0], -32768);
        // The move wraps at 32 bits as the game's words do.
        let far = Transform { rotation: ONE, translation: [i32::MAX, 0, 0] };
        assert_eq!(compose(&far, &Transform { rotation: ONE, translation: [1, 0, 0] }).translation[0], i32::MIN);
    }

    #[test]
    fn view_values() {
        // The camera at its reset: the origin looking down +z, unrolled; world to view is the picture's aspect alone.
        let reset = Transform { rotation: ONE, translation: [0; 3] };
        assert_eq!(world_to_view(&reset).rotation, [[4096, 0, 0], [0, PICTURE_ASPECT, 0], [0, 0, 4096]]);
        // Started behind Harry (camera/game.rs's 6144 behind, 6963 up): Harry at (4096, 0, 8192) facing +x (heading a
        // quarter turn), so the camera is at (4096 - 6144, -6963, 8192) turned a quarter about Y.
        let camera = Transform { rotation: QUARTER_Y, translation: [-2048, -6963, 8192] };
        let to_view = world_to_view(&camera);
        assert_eq!(to_view.rotation, [[0, 0, -4096], [0, PICTURE_ASPECT, 0], [4096, 0, 0]]);
        assert_eq!(to_view.translation, [0; 3]);
        let harry = Transform { rotation: ONE, translation: [4096, 0, 8192] };
        let view = view_matrix(&harry, &camera);
        // Harry 6144 ahead of the camera, 6963 below it, the height taken at the aspect: 6963 x 3822 / 4096 = 6497.
        assert_eq!(view.translation, [0, 6497, 6144]);
        assert_eq!(view.rotation, to_view.rotation);
        // A point 512 along world -z: the camera's x (its right) is world -z.
        assert_eq!(view.apply([0, 0, -512]), [512, 6497, 6144]);
        // The original's world-to-screen rotation at the opening's first gameplay frame (the camera's rotation there
        // turned back, times the aspect): the height column 3936 -> 3672, 1135 -> 1059, the others as they were.
        let camera = Transform { rotation: [[-4044, 180, -626], [0, 3936, 1135], [650, 1120, -3887]], translation: [0; 3] };
        assert_eq!(world_to_view(&camera).rotation, [[-4044, 0, 650], [180, 3672, 1120], [-626, 1059, -3887]]);
    }
}
