// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Fitting a character's collision cylinder to its bones: the circle around some bones on the ground plane gives the
//! cylinder's middle and radius; the cylinder's offset from the character then moves toward that middle by at most 1/32
//! metre a call, and its radius toward the circle's by at most 1/32 metre, up to 0.35. The Puppet Nurse's and Doctor's
//! code calls these; the Twinfeeler's and the Incubator's will (the game holds one copy of this code in each place
//! with those kinds, all the same).
//!
//! Facts: the translation's actor/enemy/shape.rs.
//!
//! Fixed numbers here, who decided them (the game's own, all): the 1/32 metre step and the 0.35 metre widest radius.

use super::Character;
use super::enemy::q12;
use crate::maths;

/// How far the cylinder's offset and radius move in one call: 1/32 metre (4.12).
const STEP: i32 = q12(1.0 / 32.0);

/// The cylinder's widest radius (4.12).
const WIDEST: i32 = q12(0.35);

/// The square of a 4.12 value, 4.12, by the full product.
fn square(x: i32) -> i32 {
    ((x as i64 * x as i64) >> 12) as i32
}

/// The circle around `points` (world places, 1/256 metre) on the ground plane: the middle of their bounding rectangle
/// (x, z, 4.12) and half its diagonal.
pub fn ground_circle(points: &[[i32; 3]]) -> ([i32; 2], i32) {
    let (mut min_x, mut min_z) = (points[0][0], points[0][2]);
    let (mut max_x, mut max_z) = (min_x, min_z);
    for point in &points[1..] {
        min_x = min_x.min(point[0]);
        max_x = max_x.max(point[0]);
        min_z = min_z.min(point[2]);
        max_z = max_z.max(point[2]);
    }
    let width = max_x.wrapping_sub(min_x) << 4;
    let depth = max_z.wrapping_sub(min_z) << 4;
    let diagonal = maths::sqrt12(square(width).wrapping_add(square(depth)) as u32) as i32;
    ([(min_x << 4).wrapping_add(width / 2), (min_z << 4).wrapping_add(depth / 2)], diagonal / 2)
}

/// Its collision cylinder moved toward offset (`x`, `z`) from it (4.12): there when within sqrt(`range`) / 32 metre of
/// it (`range` 4.12), else 1/32 metre closer.
pub fn ease_cylinder_within(c: &mut Character, x: i32, z: i32, range: i32) {
    let mut away_x = (c.shape.cylinder_x as i32).wrapping_sub(x);
    let mut away_z = (c.shape.cylinder_z as i32).wrapping_sub(z);
    let (mut x, mut z) = (x, z);
    let distance_sq = square(away_x).wrapping_add(square(away_z));
    if distance_sq > ((range as i64 * 4) >> 12) as i32 {
        let distance = maths::sqrt12(distance_sq as u32) as i32;
        // Past the test above the distance is at least 64: never a division by zero.
        let scale = distance.wrapping_sub(STEP).wrapping_mul(4096) / distance;
        // The product over 4096, rounding toward zero.
        let shrink = |away: i32| {
            let scaled = scale.wrapping_mul(away);
            (if scaled < 0 { scaled.wrapping_add(4095) } else { scaled }) >> 12
        };
        away_x = shrink(away_x);
        away_z = shrink(away_z);
        x = x.wrapping_add(away_x);
        z = z.wrapping_add(away_z);
    }
    c.shape.cylinder_x = x as i16;
    c.shape.cylinder_z = z as i16;
}

/// `ease_cylinder_within` with range 1.0: the cylinder stays within 1/32 metre of where it was.
pub fn ease_cylinder(c: &mut Character, x: i32, z: i32) {
    ease_cylinder_within(c, x, z, q12(1.0));
}

/// The cylinder's next radius: `radius` (4.12), but at most 1/32 metre from `current`, and at most 0.35.
pub fn ease_radius(radius: i32, current: i32) -> i32 {
    let delta = radius.wrapping_sub(current);
    let radius = if delta.wrapping_abs() > STEP {
        if delta <= 0 { current.wrapping_sub(STEP) } else { current.wrapping_add(STEP) }
    } else {
        radius
    };
    radius.min(WIDEST)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The circle around three points (1/256 metre): the rectangle's middle in 4.12, half its diagonal.
    #[test]
    fn the_circle_around_points() {
        // x -256..256 (2 metres wide), z 0..512 (2 metres deep): the middle (0, 1 metre); the diagonal 2.83, halved.
        let (middle, radius) = ground_circle(&[[-256, 0, 0], [256, 1, 512], [0, 2, 256]]);
        assert_eq!(middle, [0, 4096]);
        assert_eq!(radius, maths::sqrt12((8 * 4096) as u32) as i32 / 2);
        // One point: its place, no radius.
        assert_eq!(ground_circle(&[[10, 0, 20]]), ([160, 320], 0));
    }

    /// Within range the cylinder goes there; farther it comes 1/32 metre closer along the line, the products rounded
    /// toward zero.
    #[test]
    fn the_cylinder_eased() {
        let mut c = Character::default();
        c.shape.cylinder_x = 100;
        ease_cylinder(&mut c, 40, 0);
        // 60 away: squared over 4096 is 0, within the range (4): there at once.
        assert_eq!((c.shape.cylinder_x, c.shape.cylinder_z), (40, 0));
        c.shape.cylinder_x = 1024;
        ease_cylinder(&mut c, 0, 0);
        // A quarter metre off: 1/32 closer.
        assert_eq!((c.shape.cylinder_x, c.shape.cylinder_z), (1024 - 128, 0));
        c.shape.cylinder_x = -1024;
        ease_cylinder(&mut c, 0, 0);
        assert_eq!(c.shape.cylinder_x, -1024 + 128, "the same the other way (toward zero)");
    }

    /// The radius moves at most 1/32 metre a call and never past 0.35.
    #[test]
    fn the_radius_eased() {
        assert_eq!(ease_radius(1000, 1000 - 100), 1000, "within a step: there");
        assert_eq!(ease_radius(1000, 500), 500 + 128);
        assert_eq!(ease_radius(100, 500), 500 - 128);
        assert_eq!(ease_radius(2000, 1400), 1433, "at most 0.35");
    }
}
