// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Vectors (U6): the square root, lengths, distances, directions as angles and back, a direction made unit length,
//! the cross product, the turn between two directions. Each with the game's rounding: a root is taken from the
//! value's top 8 bits (its 8-bit mantissa after an even shift), a unit length is 4096 (4.12).

use super::{Vector, atan2, cos, sin};
use crate::GameData;

/// x * x >> 12 on the full product, kept to 32 bits.
fn square_q12(x: i32) -> i32 {
    ((x as i64 * x as i64) >> 12) as i32
}

/// The even count of leading zeros of `a` (above 0), and the 8-bit mantissa (64..=255) that shifting `a` by it
/// leaves.
fn mantissa(a: u32) -> (i32, u32) {
    let even = (a.leading_zeros() & !1) as i32;
    let m = if even < 24 { a >> (24 - even) } else { a << (even - 24) };
    (even, m)
}

/// The whole square root of `n`, rounded down.
fn whole_root(n: u64) -> u64 {
    let mut r = (n as f64).sqrt() as u64;
    while r * r > n {
        r -= 1;
    }
    while (r + 1) * (r + 1) <= n {
        r += 1;
    }
    r
}

/// The root of a mantissa m, in 4.12 steps of √(m/64): ⌊512 √m⌋, every entry of the game's root table.
fn mantissa_root(m: u32) -> u32 {
    whole_root((m as u64) << 18) as u32
}

/// 1/√(m/64) in 4.12 for a mantissa m: ⌊32768 / √m⌋, every entry of the game's inverse root table (0 for 0).
fn mantissa_inverse_root(m: u32) -> u32 {
    if m == 0 { 0 } else { whole_root((1u64 << 30) / m as u64) as u32 }
}

/// The square root, from the value's 8-bit mantissa: its table root shifted back up, in whole units.
pub(super) fn sqrt(value: u32) -> u32 {
    if value == 0 {
        return 0;
    }
    let (even, m) = mantissa(value);
    let shift = (31 - even) >> 1;
    (mantissa_root(m) << shift) >> 12
}

/// The square root in 4.12 of a value in 4.12.
pub fn sqrt12(value: u32) -> u32 {
    if value == 0 {
        return 0;
    }
    let (even, m) = mantissa(value);
    let shift = (19 - even) >> 1;
    let root = mantissa_root(m);
    if shift < 0 { root >> -shift } else { root << shift }
}

/// The largest component's size gives the shift that keeps the squares in 32 bits.
fn magnitude_shift(largest: i32) -> i32 {
    match largest {
        i32::MIN..0x4000 => 0,
        0x4000..=0x3_FFFF => 4,
        0x4_0000..=0x3F_FFFF => 8,
        _ => 12,
    }
}

/// The length of (x, y, z): the components shifted down first so their squares fit, the root shifted back up.
pub fn length(x: i32, y: i32, z: i32) -> i32 {
    let shift = magnitude_shift(x.wrapping_abs().max(y.wrapping_abs()).max(z.wrapping_abs()));
    let (x, y, z) = (x >> shift, y >> shift, z >> shift);
    let sum = x.wrapping_mul(x).wrapping_add(y.wrapping_mul(y)).wrapping_add(z.wrapping_mul(z));
    (sqrt(sum as u32) as i32) << shift
}

/// Is `b` farther than `radius` from `a` on the XZ plane? A box test on each axis first, then the squares (4.12).
pub fn farther_xz(a: Vector, b: Vector, radius: i32) -> bool {
    let dx = a[0].wrapping_sub(b[0]);
    if radius < dx || radius < dx.wrapping_neg() {
        return true;
    }
    let dz = a[2].wrapping_sub(b[2]);
    if radius < dz || radius < dz.wrapping_neg() {
        return true;
    }
    square_q12(dx).wrapping_add(square_q12(dz)) > square_q12(radius)
}

/// The distance from `a` to `b` on the XZ plane (4.12).
pub fn distance_xz(a: Vector, b: Vector) -> i32 {
    let (dx, dz) = (b[0].wrapping_sub(a[0]), b[2].wrapping_sub(a[2]));
    sqrt12(square_q12(dx).wrapping_add(square_q12(dz)) as u32) as i32
}

/// The distance from `a` to `b` (4.12).
pub fn distance(a: Vector, b: Vector) -> i32 {
    let d: [i32; 3] = std::array::from_fn(|i| b[i].wrapping_sub(a[i]));
    sqrt12(square_q12(d[0]).wrapping_add(square_q12(d[1])).wrapping_add(square_q12(d[2])) as u32) as i32
}

/// The squared distance from `pos` to the camera at `camera` on the XZ plane, coarse: the offsets in 1/64ths.
pub fn camera_distance_sq_xz(camera: Vector, pos: Vector) -> i32 {
    let dx = camera[0].wrapping_sub(pos[0]) >> 6;
    let dz = camera[2].wrapping_sub(pos[2]) >> 6;
    square_q12(dx).wrapping_add(square_q12(dz))
}

/// The direction of `v` (a short vector) as angles (x: pitch, y: yaw, z: 0), and its length.
pub fn to_angles(v: Vector) -> (Vector, i32) {
    let [sx, sy, sz] = v.map(|c| c.wrapping_mul(c));
    let length = sqrt(sx.wrapping_add(sy).wrapping_add(sz) as u32) as i32;
    let pitch = atan2(v[1].wrapping_neg(), sqrt(sx.wrapping_add(sz) as u32) as i32);
    let yaw = atan2(v[0], v[2]);
    ([pitch, yaw, 0], length)
}

/// The short vector of `length` in the direction `angles` (x: pitch, y: yaw), each component the game's 16 bits.
pub fn from_angles(data: &GameData, angles: Vector, length: i32) -> Vector {
    let flat = length.wrapping_mul(cos(data, angles[0])) >> 12;
    let y = length.wrapping_neg().wrapping_mul(sin(data, angles[0])) >> 12;
    let x = flat.wrapping_mul(sin(data, angles[1])) >> 12;
    let z = flat.wrapping_mul(cos(data, angles[1])) >> 12;
    [x as i16 as i32, y as i16 as i32, z as i16 as i32]
}

/// `v` scaled to length 4096 (4.12), and its squared length: 1/√ of the squared length from its 8-bit mantissa,
/// each component times it, shifted by half the mantissa's shift. As the original, only each component's low 16 bits
/// count (signed).
pub fn normalize(v: Vector) -> (Vector, i32) {
    let v = v.map(|c| c as i16 as i32);
    let length2 = v.iter().fold(0i32, |s, &c| s.wrapping_add(c.wrapping_mul(c)));
    let lead = ((length2 as u32).leading_zeros() & !1) as i32;
    let shift = (31 - lead) >> 1;
    let up = lead - 24;
    let m = if up < 0 { (length2 as u32) >> (24 - lead) } else { (length2 as u32).wrapping_shl(up as u32) };
    let inverse = mantissa_inverse_root(m) as i64;
    let out = v.map(|c| ((inverse * c as i64) as i32) >> (shift & 31));
    (out, length2)
}

/// a x b in 4.12. As the original, only each component's low 16 bits count (signed).
pub fn outer_product(a: Vector, b: Vector) -> Vector {
    let (a, b) = (a.map(|c| c as i16 as i32), b.map(|c| c as i16 as i32));
    let cross = |p: i32, q: i32, r: i32, s: i32| ((p as i64 * q as i64 - r as i64 * s as i64) >> 12) as i32;
    [cross(a[1], b[2], a[2], b[1]), cross(a[2], b[0], a[0], b[2]), cross(a[0], b[1], a[1], b[0])]
}

/// The turn that takes direction `from` to direction `to`: its axis as an azimuth and the angle about it, both in
/// 0..4096.
pub fn rotation_between(from: Vector, to: Vector) -> (i32, i32) {
    let (a, _) = normalize(from);
    let (b, _) = normalize(to);
    let (axis, _) = normalize(outer_product(a, b));
    // The axis's angle, a quarter turn back.
    let azimuth = atan2(axis[1], axis[0]).wrapping_sub(1024) & 0xFFF;
    let dot = |p: Vector, q: Vector| {
        p[0].wrapping_mul(q[0]).wrapping_add(p[1].wrapping_mul(q[1])).wrapping_add(p[2].wrapping_mul(q[2])) >> 12
    };
    let cos_angle = dot(a, b) as i16 as i32;
    let sin_angle = dot(b, outer_product(axis, a)) as i16 as i32;
    (azimuth, atan2(sin_angle, cos_angle) & 0xFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worked() {
        // 10000: lead 18, mantissa 10000 >> 6 = 156, ⌊512 √156⌋ = 6394, << 6 >> 12 = 99 (the 8-bit mantissa's root).
        assert_eq!(sqrt(10000), 99);
        assert_eq!(sqrt(1 << 24), 4096);
        assert_eq!(sqrt12(4096), 4096);
        assert_eq!(sqrt12(4 * 4096), 8192);
        assert_eq!(mantissa_root(64), 4096);
        assert_eq!(mantissa_root(255), 8175);
        assert_eq!(mantissa_inverse_root(64), 4096);
        assert_eq!(mantissa_inverse_root(255), 2052);
        assert_eq!(normalize([3 * 4096, 0, 4 * 4096]).0, [2457, 0, 3276]);
        assert_eq!(outer_product([4096, 0, 0], [0, 4096, 0]), [0, 0, 4096]);
        // Components past 16 bits count by their low halves: 0x1_1000 is 4096, 0x1_F000 is -4096.
        assert_eq!(normalize([3 * 4096 + 0x1_0000, 0, 4 * 4096 - 0x3_0000]), normalize([3 * 4096, 0, 4 * 4096]));
        assert_eq!(outer_product([0x1_1000, 0, 0], [0, 0x1_F000, 0]), [0, 0, -4096]);
        assert_eq!(rotation_between([0x1_1000, 0, 0], [0, 0x2_0000 + 4096, 0]), rotation_between([4096, 0, 0], [0, 4096, 0]));
        assert_eq!(length(3000, 0, 4000), 4990);
    }
}
