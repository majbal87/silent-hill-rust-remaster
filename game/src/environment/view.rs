// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The camera's view as the rules keep it (gfx/view.rs in V1 and V2): the camera's world system, world to view (its
//! rotation turned back, times the picture's aspect), the projection distance (lines of the logical screen) and the
//! logical screen. The rules read where a view-space point lands (`see_view`, with the game's own rounding of the
//! projection), the world-to-screen move and the held depth (`box_on_screen` in the stalker and map code, the blood's
//! cull); the hand-over hands the same values to the renderer as floating point.

use engine::draw2d::Screen;

use crate::maths::{self, Transform, Vector};

/// The game's logical screen: 320 x 224.
pub const LOGICAL_SCREEN: Screen = Screen { width: 320, height: 224 };

/// The view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    /// The camera's world system (its move in 256ths of a metre).
    pub camera_world: Transform,
    /// World to view: the camera's rotation turned back, times the picture's aspect; no move.
    pub world_to_view: Transform,
    /// The projection distance, in lines of the logical screen (its height, 224, narrowed by the cutscene borders).
    pub distance: i32,
    /// The logical screen the state set (320 x 224 in play).
    pub screen: Screen,
}

impl Default for View {
    fn default() -> View {
        let mut view = View { camera_world: Transform::default(), world_to_view: Transform::default(), distance: 224, screen: LOGICAL_SCREEN };
        view.set_camera(Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [0; 3] });
        view
    }
}

/// Where a view-space point lands: its place on the screen from the screen's centre, and the point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub x: i32,
    pub y: i32,
    pub view: Vector,
}

/// The projection the drawing uses: the distance and the logical screen, as floating point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    pub distance: f32,
    pub screen: [f32; 2],
}

impl View {
    /// The camera's world system `camera`: world to view from it.
    pub fn set_camera(&mut self, camera: Transform) {
        self.camera_world = camera;
        self.world_to_view = maths::world_to_view(&camera);
    }

    /// The view matrix of a system whose world matrix is `world`: its move taken relative to the camera's place, then
    /// composed under world to view.
    pub fn view_of(&self, world: &Transform) -> Transform {
        let moved = Transform {
            rotation: world.rotation,
            translation: std::array::from_fn(|i| world.translation[i].wrapping_sub(self.camera_world.translation[i])),
        };
        maths::compose(&self.world_to_view, &moved)
    }

    /// The world-to-screen move: the camera's place, negated, turned by world to view (a world place turned by world
    /// to view plus this is in view space, each part rounded on its own).
    pub fn world_to_screen_move(&self) -> Vector {
        maths::rotate(&self.world_to_view.rotation, self.camera_world.translation.map(|c| c.wrapping_neg()))
    }

    /// Where the view-space point `v` (256ths of a metre) lands on the screen, from its centre: x and y times the
    /// distance over the held depth, as the game's projection rounds it (`projection_scale`), shifted down by 16.
    pub fn see_view(&self, v: Vector) -> Seen {
        let scale = projection_scale(self.distance, held_depth(v[2]));
        let place = |c: i32| ((scale * c as i64) >> 16) as i32;
        Seen { x: place(v[0]), y: place(v[1]), view: v }
    }

    /// The world's ways across the view: the world move of one unit of the view's x and of its y (world to view turned
    /// back, its aspect with it), row c the world axis c.
    pub fn across(&self) -> [[f32; 2]; 3] {
        let m = engine::scene::rotation_from_q12(self.world_to_view.rotation).map(|r| r.map(|v| v as f64));
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        if det.abs() < 1e-12 {
            return [[1.0, 0.0], [0.0, 1.0], [0.0, 0.0]];
        }
        // Entry (r, c) of the inverse: the cofactor of (c, r) over the determinant.
        let inverse = |r: usize, c: usize| {
            let (r1, r2) = ((c + 1) % 3, (c + 2) % 3);
            let (c1, c2) = ((r + 1) % 3, (r + 2) % 3);
            (m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]) / det
        };
        std::array::from_fn(|r| [inverse(r, 0) as f32, inverse(r, 1) as f32])
    }

    /// The projection the drawing uses.
    pub fn projection(&self) -> Projection {
        Projection { distance: self.distance as f32, screen: [self.screen.width as f32, self.screen.height as f32] }
    }
}

/// The depth the rules read: a view depth (256ths of a metre) held in 0..=65535.
pub fn held_depth(vz: i32) -> i32 {
    maths::depth(vz)
}

/// How many parts of the view depth one part of the depth below is.
pub const RETURNED_PARTS: i32 = 4;

/// The depth the game's projection of a single point gives back to the rule that asks: a quarter of the held view
/// depth, whole (Version 1's math/projection.rs `depth`), its drawing order's unit. A size the game makes of so many
/// units times the distance over this depth is `RETURNED_PARTS` times as many 256ths of a metre in the world.
pub fn returned_depth(vz: i32) -> i32 {
    held_depth(vz) / RETURNED_PARTS
}

/// The projection's scale, distance / depth in 16.16, as the game's 3D maths chip works it out for a depth over half
/// the distance: the depth normalised to 16 bits, a first guess of its reciprocal from a 257-step table, two
/// Newton-Raphson steps, then times the distance, rounded. Nearer (a depth up to half the distance) the chip's own
/// formula ((distance x 2^17 / depth) + 1) / 2, which the chip held to under 2.0 (a limit of its result's 17 bits,
/// not kept: a near point lands where it is). A depth of 0 (at or behind the eye) is taken as 1; the rules drop such
/// points by their depth.
pub fn projection_scale(distance: i32, depth: i32) -> i64 {
    let h = distance as i64;
    let z = depth.max(1) as i64;
    if h >= z * 2 {
        return ((h << 17) / z + 1) / 2;
    }
    let shift = (z as u16).leading_zeros();
    let n = h << shift;
    let d = z << shift;
    let u = reciprocal_guess((d - 0x7FC0) >> 7) + 0x101;
    let d = (0x200_0080 - d * u) >> 8;
    let d = (0x80 + d * u) >> 8;
    (n * d + 0x8000) >> 16
}

/// The reciprocal table's entry `i` (0..=256): max(0, (2^18 / (i + 256) + 1) / 2 - 257).
fn reciprocal_guess(i: i64) -> i64 {
    ((0x4_0000 / (i + 0x100) + 1) / 2 - 0x101).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: [[i32; 3]; 3] = [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]];

    /// The table's ends and a step: 0xFF, 0xFD, then down to 0.
    #[test]
    fn the_reciprocal_table() {
        assert_eq!((reciprocal_guess(0), reciprocal_guess(1), reciprocal_guess(255), reciprocal_guess(256)), (0xFF, 0xFD, 0, 0));
    }

    /// The scale: 224 / 1000 is 14680 (14680.06), 224 / 6144 2389 as exact; 224 / 113 the chip's 129911 where the
    /// exact rounding is 129912; nearer than half the distance the formula, unheld: 224 / 100 is 146801 (the chip
    /// would hold it at 131071); depth 0 as 1.
    #[test]
    fn the_projections_scale() {
        assert_eq!(projection_scale(224, 1000), 14680);
        assert_eq!(projection_scale(224, 6144), 2389);
        assert_eq!(projection_scale(224, 113), 129_911);
        assert_eq!(projection_scale(377, 30000), 824);
        assert_eq!(projection_scale(224, 65535), 224);
        assert_eq!(projection_scale(224, 112), 131_072);
        assert_eq!(projection_scale(224, 100), 146_801);
        assert_eq!(projection_scale(224, 0), 224 << 16);
    }

    /// Seen from the centre: 224 x 100 / 1000 = 22.4 -> 22, x -50 -> -11.2 -> -12 (down); Harry 6144 ahead and 6963
    /// below: 253; at depth 113 the chip's rounding: 621 lands on 1230 (exactly 1231.0); a point 1 m ahead at 100
    /// lines' depth lands on 224 (unheld); past 65535 the depth is held there.
    #[test]
    fn seeing_view_points() {
        let view = View::default();
        assert_eq!(view.see_view([100, -50, 1000]), Seen { x: 22, y: -12, view: [100, -50, 1000] });
        assert_eq!(view.see_view([0, 6963, 6144]).y, 253);
        let seen = view.see_view([621, -621, 113]);
        assert_eq!((seen.x, seen.y), (1230, -1231));
        assert_eq!(view.see_view([100, 0, 100]).x, 224);
        assert_eq!(view.see_view([65536, 0, 70000]).x, 224);
        let narrow = View { distance: 377, ..View::default() };
        assert_eq!(narrow.see_view([1000, 0, 30000]).x, 12);
    }

    /// The camera set: world to view its rotation turned back times the aspect (a height at 3822); the view of a system
    /// relative to the camera's place; the world-to-screen move the camera's place turned back and negated.
    #[test]
    fn the_camera_and_its_matrices() {
        let mut view = View::default();
        assert_eq!((view.distance, view.screen), (224, LOGICAL_SCREEN));
        let quarter_y = [[0, 0, 4096], [0, 4096, 0], [-4096, 0, 0]];
        let camera = Transform { rotation: quarter_y, translation: [100, -50, 25] };
        view.set_camera(camera);
        assert_eq!(view.camera_world, camera);
        assert_eq!(view.world_to_view.rotation, [[0, 0, -4096], [0, 3822, 0], [4096, 0, 0]]);
        // The camera's place turned back: (-100, 50, -25) -> (25, 50 x 3822 / 4096 = 46, -100).
        assert_eq!(view.world_to_screen_move(), [25, 46, -100]);
        let thing = Transform { rotation: ONE, translation: [100, -50, 125] };
        let seen = view.view_of(&thing);
        // (0, 0, 100) relative to the camera, turned back: (-100, 0, 0).
        assert_eq!(seen.translation, [-100, 0, 0]);
        assert_eq!(seen.rotation, view.world_to_view.rotation);
        assert_eq!(view.projection(), Projection { distance: 224.0, screen: [320.0, 224.0] });
    }

    /// The held depth: 0..=65535.
    #[test]
    fn held_depths() {
        assert_eq!((held_depth(-3), held_depth(6144), held_depth(70000)), (0, 6144, 0xFFFF));
    }
}
