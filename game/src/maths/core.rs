// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Konami's maths core (U0): sine and cosine from the game's sine table (4096 a turn, values 4.12, 4096 = 1.0), the
//! angle of a direction, the turn about Z, the rotations from three angles, fixed point and the random numbers, on
//! plain values. The maths, its order and its rounding are the game's: each product in 4.12 is the full product
//! shifted down by 12, a halving rounds toward zero, and a matrix element keeps the game's 16 bits.

use super::{Matrix, Order, Random, Vector};
use crate::GameData;

/// Steps in a full turn, and a quarter turn (the cosine reads a quarter turn on).
const TURN: i32 = 4096;
const QUARTER_TURN: i32 = 1024;
/// 1.0 in 4.12.
const ONE: i32 = 4096;

/// The next random value: seed x 1664525 + 1013904223, wrapping; the value is the next seed.
pub(super) fn random_next(r: &mut Random) -> u32 {
    r.seed = r.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    r.seed
}

/// The top 15 bits of the next value (0..32768).
pub(super) fn random_15_bits(r: &mut Random) -> i32 {
    (random_next(r) >> 17) as i32
}

/// A fraction in 4.12 (0..4096): the next 15-bit value r, then ((r << 1) ^ r) >> 3, its low 12 bits.
pub(super) fn random_fraction(r: &mut Random) -> i32 {
    let v = random_15_bits(r);
    (((v << 1) ^ v) >> 3) & 0xFFF
}

/// The table's entry for `angle`, a turn being 4096 steps.
fn entry(data: &GameData, angle: i32) -> i32 {
    data.sine.get((angle & (TURN - 1)) as usize).map_or(0, |&v| v as i32)
}

/// sin(angle) in 4.12.
pub(super) fn sin(data: &GameData, angle: i32) -> i32 {
    entry(data, angle)
}

/// cos(angle) in 4.12: the sine a quarter turn on.
pub(super) fn cos(data: &GameData, angle: i32) -> i32 {
    entry(data, (angle & (TURN - 1)) + QUARTER_TURN)
}

/// a x b in 4.12: the full product shifted down by 12, kept to 32 bits.
fn times(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// Half of `v`, rounded toward zero.
fn halve(v: i32) -> i32 {
    v.wrapping_add((v as u32 >> 31) as i32) >> 1
}

/// A matrix element as the game keeps it: 16 bits, signed.
fn element(v: i32) -> i32 {
    v as i16 as i32
}

/// The game's arctangent of q / 1024 for q in 0..=1024, a turn being 4096 steps (0..=512): the arctangent taken
/// 3/8 of a step on, atan((q + 3/8) / 1024), rounded to the nearest step. This gives every one of the game's 1025
/// angles exactly (each the nearest step to its value by at least 0.0008 of a step, far beyond any rounding of the
/// arctangent itself).
fn arctangent(q: i32) -> i32 {
    ((((8 * q + 3) as f64) / 8192.0).atan() * (TURN as f64 / 2.0) / std::f64::consts::PI).round() as i32
}

/// The angle of the direction (x, y), 4096 to a turn (-2048..=2048): from the ratio of the smaller part to the
/// larger, scaled to 1024 (the larger divided by 1024 first when the smaller has bits above 21, so the scaling
/// cannot overflow), then put in its octant. (0, 0) gives 0.
pub(super) fn atan2(y: i32, x: i32) -> i32 {
    let (x_negative, y_negative) = (x < 0, y < 0);
    let x = if x_negative { x.wrapping_neg() } else { x };
    let y = if y_negative { y.wrapping_neg() } else { y };
    if x == 0 && y == 0 {
        return 0;
    }
    let ratio = |small: i32, large: i32| {
        if small & 0x7FE0_0000 != 0 { small / (large >> 10) } else { small.wrapping_shl(10) / large }
    };
    let mut a = if y < x { arctangent(ratio(y, x)) } else { QUARTER_TURN - arctangent(ratio(x, y)) };
    if x_negative {
        a = 2 * QUARTER_TURN - a;
    }
    if y_negative {
        a = a.wrapping_neg();
    }
    a
}

/// The turn by `angle` about Z applied to `m` from the left: rows 0 and 1 turned (row 0 := c x row 0 - s x row 1,
/// row 1 := c x row 1 + s x row 0, each product in 4.12), row 2 kept.
pub(super) fn rotate_z(data: &GameData, m: &Matrix, angle: i32) -> Matrix {
    let (c, s) = (cos(data, angle), sin(data, angle));
    let (r0, r1) = (m[0], m[1]);
    let top: [i32; 3] = std::array::from_fn(|j| element(times(c, r0[j]).wrapping_sub(times(s, r1[j]))));
    let middle: [i32; 3] = std::array::from_fn(|j| element(times(c, r1[j]).wrapping_add(times(s, r0[j]))));
    [top, middle, m[2]]
}

/// The elements of the X-Y-Z rotation for angles (a, b, c), in the game's own rounding:
///
///   m00 = cb cc            m01 = -cb sc            m02 = sb
///   m10 = ca sc + sa sb cc m11 = ca cc - sa sb sc  m12 = -sa cb
///   m20 = sa sc - ca sb cc m21 = sa cc + ca sb sc  m22 = ca cb
///
/// The four mixed elements are made from the sine and cosine of a + c and a - c times (1 + sb) and (sb - 1), each
/// product in 4.12, then halved. [m02, m10, m11, m20, m21, m00, m01, m12, m22].
fn elements(data: &GameData, a: i32, b: i32, c: i32) -> [i32; 9] {
    let sb = sin(data, b);
    let (sum, difference) = (a.wrapping_add(c), a.wrapping_sub(c));
    let (up, down) = (sb + ONE, sb - ONE);
    let sin_sum = times(sin(data, sum), up);
    let cos_sum = times(cos(data, sum), up);
    let cos_difference = times(cos(data, difference).wrapping_neg(), down);
    let sin_difference = times(sin(data, difference), down);
    let cb = cos(data, b);
    let (ca, sa) = (cos(data, a), sin(data, a));
    let (cc, sc) = (cos(data, c), sin(data, c));
    [
        sb,
        halve(sin_sum.wrapping_add(sin_difference)),
        halve(cos_difference.wrapping_add(cos_sum)),
        halve(cos_difference.wrapping_sub(cos_sum)),
        halve(sin_sum.wrapping_sub(sin_difference)),
        times(cc, cb),
        times(sc.wrapping_neg(), cb),
        times(sa.wrapping_neg(), cb),
        times(ca, cb),
    ]
}

/// Where each of `elements`' nine lands, as (row, column), for an order.
type Places = [(usize, usize); 9];

/// X then Y then Z: each element in its own place.
const XYZ: Places = [(0, 2), (1, 0), (1, 1), (2, 0), (2, 1), (0, 0), (0, 1), (1, 2), (2, 2)];
/// Z then X then Y: the X-Y-Z elements for the angles (z, x, y), moved.
const ZXY: Places = [(2, 1), (0, 2), (0, 0), (1, 2), (1, 0), (2, 2), (2, 0), (0, 1), (1, 1)];
/// The Z-X-Y rotation turned back: the X-Y-Z elements for the angles (-z, -x, -y), placed as the Z-X-Y rotation's
/// turned over its diagonal.
const ZXY_INVERSE: Places = [(1, 2), (2, 0), (0, 0), (2, 1), (0, 1), (2, 2), (0, 2), (1, 0), (1, 1)];

/// The rotation for `angles` (x, y, z) in `order`, the game's three: X-Y-Z, Z-X-Y, and the Z-X-Y turned back (the
/// Z-X-Y rotation for the negated angles, turned over its diagonal: the turns in the reverse order). The game's variants with three products on the 3D maths' own rounding are
/// this same plain maths.
pub(super) fn rotation(data: &GameData, angles: Vector, order: Order) -> Matrix {
    let [x, y, z] = angles;
    let (abc, places) = match order {
        Order::Xyz => ([x, y, z], &XYZ),
        Order::Zxy => ([z, x, y], &ZXY),
        Order::ZxyInverse => ([z.wrapping_neg(), x.wrapping_neg(), y.wrapping_neg()], &ZXY_INVERSE),
    };
    let e = elements(data, abc[0], abc[1], abc[2]);
    let mut m = [[0; 3]; 3];
    for (v, &(i, j)) in e.into_iter().zip(places.iter()) {
        m[i][j] = element(v);
    }
    m
}

/// a x b in 4.12 (1.0 is 4096): the product taken whole, shifted down by 12 (toward minus infinity), its low 32 bits.
pub(super) fn mul_fixed(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// a + (b - a) x t (t in 4.12): the two parts multiplied apart, a x (1 - t) and b x t, as the game rounds them.
pub(super) fn lerp(a: i32, b: i32, t: i32) -> i32 {
    mul_fixed(a, ONE.wrapping_sub(t)).wrapping_add(mul_fixed(b, t))
}

/// `value` moved `by` toward zero, stopping at zero.
pub(super) fn toward_zero(value: i32, by: i32) -> i32 {
    let magnitude = value.wrapping_abs().wrapping_sub(by).max(0);
    if value < 0 { magnitude.wrapping_neg() } else { magnitude }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sine table of 4096 steps as the game's is shaped: sin in 4.12.
    fn data() -> GameData {
        let sine = (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect();
        GameData { sine, ..GameData::default() }
    }

    #[test]
    fn sine_and_cosine() {
        let d = data();
        assert_eq!((sin(&d, 0), sin(&d, 1024), sin(&d, 2048), sin(&d, 3072)), (0, 4096, 0, -4096));
        assert_eq!((cos(&d, 0), cos(&d, 1024), cos(&d, 2048), cos(&d, 3072)), (4096, 0, -4096, 0));
        // A turn on, or back, is the same angle.
        assert_eq!(sin(&d, 512 + 4096), sin(&d, 512));
        assert_eq!(cos(&d, -512), cos(&d, 3584));
        assert_eq!(cos(&d, 3500), sin(&d, 3500 + 1024 - 4096));
    }

    #[test]
    fn angle_of_a_direction() {
        assert_eq!(atan2(0, 0), 0);
        assert_eq!(atan2(0, 100), 0);
        assert_eq!(atan2(100, 100), 512);
        assert_eq!(atan2(100, 0), 1024);
        assert_eq!(atan2(100, -100), 1536);
        assert_eq!(atan2(0, -100), 2048);
        assert_eq!(atan2(-100, -100), -1536);
        assert_eq!(atan2(-100, 0), -1024);
        // Worked: y / x = 1 / 2: atan(0.5) = 0.4636 rad = 302.2 steps.
        assert_eq!(atan2(50, 100), 302);
        // Large parts: the larger divided first.
        assert_eq!(atan2(0x4000_0000, 0x4000_0000), 512);
    }

    #[test]
    fn turn_about_z() {
        let d = data();
        let m = [[4096, 0, 0], [0, 4096, 0], [7, 8, 9]];
        // A quarter turn: row 0 := -row 1, row 1 := row 0; row 2 kept.
        assert_eq!(rotate_z(&d, &m, 1024), [[0, -4096, 0], [4096, 0, 0], [7, 8, 9]]);
        // Worked: an eighth turn, c = s = 2896: 2896 x 4096 >> 12 = 2896.
        assert_eq!(rotate_z(&d, &m, 512), [[2896, -2896, 0], [2896, 2896, 0], [7, 8, 9]]);
    }

    #[test]
    fn rotations() {
        let d = data();
        let identity = [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]];
        for order in [Order::Xyz, Order::Zxy, Order::ZxyInverse] {
            assert_eq!(rotation(&d, [0, 0, 0], order), identity, "{order:?}");
        }
        // About X by a quarter turn: m11 = ca = 0, m12 = -sa = -4096, m21 = sa = 4096.
        assert_eq!(rotation(&d, [1024, 0, 0], Order::Xyz), [[4096, 0, 0], [0, 0, -4096], [0, 4096, 0]]);
        // About Z by a quarter turn: m01 = -sc, m10 = sc.
        assert_eq!(rotation(&d, [0, 0, 1024], Order::Xyz), [[0, -4096, 0], [4096, 0, 0], [0, 0, 4096]]);
        // Worked by the game's sums for (a, b, c) = (512, 512, 0): sb = 2896, (1 + sb) = 6992, (sb - 1) = -1200;
        // sin(a + c) = sin(a - c) = 2896, cos(a + c) = cos(a - c) = 2896.
        // sin_sum = 2896 x 6992 >> 12 = 4943, sin_diff = 2896 x -1200 >> 12 = -849, cos_sum = 4943,
        // cos_diff = -2896 x -1200 >> 12 = 848. m10 = (4943 - 849) / 2 = 2047, m11 = (848 + 4943) / 2 = 2895,
        // m20 = (848 - 4943) / 2 = -2047 (toward zero), m21 = (4943 + 849) / 2 = 2896;
        // m00 = 4096 x 2896 >> 12 = 2896, m01 = 0, m12 = -2896 x 2896 >> 12 = -2048, m22 = 2047.
        assert_eq!(rotation(&d, [512, 512, 0], Order::Xyz), [[2896, 0, 2896], [2047, 2895, -2048], [-2047, 2896, 2047]]);
        // Z-X-Y: the same nine for the angles (z, x, y), moved. For (x, y, z) = (512, 0, 512) the nine are those above.
        let zxy = rotation(&d, [512, 0, 512], Order::Zxy);
        assert_eq!(zxy, [[2895, -2048, 2047], [2896, 2047, -2047], [0, 2896, 2896]]);
        // Turned back: the nine for the negated angles (-z, -x, -y), placed over the diagonal; for (-512, 0, -512) the
        // nine are those above again, so it is the Z-X-Y rotation for (512, 0, 512) turned over its diagonal.
        let inverse = rotation(&d, [-512, 0, -512], Order::ZxyInverse);
        assert_eq!(inverse, [[2895, 2896, 0], [-2048, 2047, 2896], [2047, -2047, 2896]]);
        let transposed: Matrix = std::array::from_fn(|i| std::array::from_fn(|j| zxy[j][i]));
        assert_eq!(inverse, transposed);
        // It is the Z-X-Y rotation for the negated angles turned back: Y then X then Z for the angles as given, so a
        // turn about Z alone is the plain turn about Z.
        assert_eq!(rotation(&d, [0, 0, 1024], Order::ZxyInverse), [[0, -4096, 0], [4096, 0, 0], [0, 0, 4096]]);
    }

    #[test]
    fn fixed_point() {
        assert_eq!(mul_fixed(4096 * 3, 4096 / 2), 4096 * 3 / 2);
        assert_eq!(mul_fixed(-3, 4096), -3);
        assert_eq!(mul_fixed(-1, 1), -1);
        // The product taken whole: 2^20 x 2^20 >> 12 = 2^28, past what 32 bits hold before the shift.
        assert_eq!(mul_fixed(1 << 20, 1 << 20), 1 << 28);
        assert_eq!(lerp(0, 4096, 2048), 2048);
        assert_eq!(lerp(100, 200, 4096), 200);
        // -7 x 4095 >> 12 = -7 (toward minus), 7 x 1 >> 12 = 0.
        assert_eq!(lerp(-7, 7, 1), -7);
        assert_eq!(toward_zero(10, 3), 7);
        assert_eq!(toward_zero(-10, 3), -7);
        assert_eq!(toward_zero(2, 3), 0);
        assert_eq!(toward_zero(-2, 3), 0);
    }

    #[test]
    fn random_numbers() {
        let mut r = Random { seed: 0 };
        assert_eq!(random_next(&mut r), 1_013_904_223);
        assert_eq!(random_next(&mut r), 1_196_435_762);
        assert_eq!(r.seed, 1_196_435_762);
        // Worked: seed 0 gives 1013904223, whose top 15 bits are 7735 (1013904223 >> 17).
        let mut r = Random { seed: 0 };
        assert_eq!(random_15_bits(&mut r), 7735);
        // ((7735 << 1) ^ 7735) >> 3 = (15470 ^ 7735) >> 3 = 8793 >> 3 = 1099, low 12 bits 1099.
        let mut r = Random { seed: 0 };
        assert_eq!(random_fraction(&mut r), 1099);
        let mut r = Random { seed: 0 };
        for _ in 0..1000 {
            let f = random_fraction(&mut r);
            assert!((0..4096).contains(&f));
        }
    }
}
