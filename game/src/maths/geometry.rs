// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Plane geometry (U6): where a moving segment crosses a bound, how far a point is from a segment, where two segments
//! cross, where a circle meets a segment.

use super::{atan2, cos, sin, wrap_signed};
use crate::GameData;

/// 1.0 in 4.12: "all the way", or "it doesn't".
const ONE: i32 = 4096;

/// Where a moving segment crosses a bound, as a fraction of its move (4.12; `ONE`: it doesn't). The move has `step`
/// toward the bound, which is `distance` away; the crossing point, `length` times the fraction along the other
/// axis, must lie in `min..=max`.
pub fn crossing(length: i32, step: i32, distance: i32, min: i32, max: i32) -> i32 {
    // Moving away from the bound, or not toward it.
    if (step > 0 && distance < 0) || (step <= 0 && (step == 0 || distance > 0)) {
        return ONE;
    }
    if distance == 0 {
        return if min <= 0 && max >= 0 { 0 } else { ONE };
    }
    if distance.abs() > step.abs() {
        return ONE; // too far for this move
    }
    let fraction = ((distance << 12) / step) as i16 as i32;
    let at = (length * fraction) >> 12;
    if at < min || at > max { ONE } else { fraction }
}

/// The distance from point `p` to the segment from `a` to `b`, all on a plane, and where the nearest point is along
/// the segment (4.12: 0 at `a`, `ONE` at `b`). Coarse: offsets in 1/64ths before squaring. Beside the segment, the
/// distance across it; else to the nearer end.
pub fn distance_to_segment(data: &GameData, p: [i32; 2], a: [i32; 2], b: [i32; 2]) -> (u32, i32) {
    let angle = |dx: i32, dy: i32| wrap_signed(atan2(dx, dy) as i16 as i32);
    let coarse_sq = |dx: i32, dy: i32| (dx >> 6).wrapping_mul(dx >> 6).wrapping_add((dy >> 6).wrapping_mul(dy >> 6));
    let length = |dx: i32, dy: i32| (super::sqrt(coarse_sq(dx, dy) as u32) as i32) << 6;
    let (pax, pay) = (p[0].wrapping_sub(a[0]), p[1].wrapping_sub(a[1]));
    let (pbx, pby) = (p[0].wrapping_sub(b[0]), p[1].wrapping_sub(b[1]));
    let (abx, aby) = (b[0].wrapping_sub(a[0]), b[1].wrapping_sub(a[1]));
    let from_a = angle(pax, pay);
    let from_b = angle(pbx, pby);
    let segment = angle(abx, aby);
    let to_a = length(pax, pay);
    let to_b = length(pbx, pby);
    // |r f(angle)| >> 12.
    let projection = |r: i32, f: fn(&GameData, i32) -> i32, angle: i32| {
        let v = r.wrapping_mul(f(data, angle));
        if v < 0 { (v >> 12).wrapping_neg() } else { v >> 12 }
    };
    let across = projection(to_a, sin, from_a - segment);
    let (far, near) = if to_b < to_a { (to_a, to_b) } else { (to_b, to_a) };
    // Beside the segment: the far end is nearer than the near one and the segment together would put it.
    if (far >> 6).wrapping_mul(far >> 6) < (near >> 6).wrapping_mul(near >> 6).wrapping_add(coarse_sq(abx, aby)) {
        let from_start = projection(to_a, cos, from_a - segment);
        let from_end = projection(to_b, cos, from_b - segment);
        // The game's rule when the two ends' distances along are both 0 (each is 0 or more, so only then is their sum
        // 0): the place along is -1 (the start's distance 0). It is met in play's coordinates: far from a short
        // segment the game's 32-bit products wrap, e.g. map0_s00's 1 metre darkness end with Harry 256 metres south
        // of it, still inside the map (map0_s00's test `darkness_end_far_away`).
        let ends = from_start.wrapping_add(from_end);
        let start = from_start << 12;
        let along = (if ends == 0 { if start >= 0 { -1 } else { 1 } } else { start.wrapping_div(ends) }) as i16 as i32;
        return (across.wrapping_abs() as u32, along);
    }
    if to_a < to_b { (to_a.wrapping_abs() as u32, 0) } else { (to_b.wrapping_abs() as u32, ONE) }
}

/// Where the segments `a0`-`a1` and `b0`-`b1` (x, z) cross, if they do: their bounding boxes first, then the sides
/// by cross products in 1/64ths (the first segment's from one way only); the place from the lines' slopes in 1/512ths
/// (a vertical first segment at its x).
pub fn segments_cross(a0: [i32; 2], a1: [i32; 2], b0: [i32; 2], b1: [i32; 2]) -> Option<(i32, i32)> {
    let ([x0, z0], [x1, z1], [x2, z2], [x3, z3]) = (a0, a1, b0, b1);
    if x0.max(x1) < x2.min(x3) || x2.max(x3) < x0.min(x1) {
        return None;
    }
    if z0.max(z1) < z2.min(z3) || z2.max(z3) < z0.min(z1) {
        return None;
    }
    let q6 = |a: i32, b: i32| a.wrapping_sub(b) >> 6;
    let cross = |ax: i32, az: i32, bx: i32, bz: i32| ax.wrapping_mul(bz).wrapping_sub(az.wrapping_mul(bx));
    let (dx, dz) = (x1.wrapping_sub(x0), z1.wrapping_sub(z0));
    if cross(q6(x2, x0), q6(z2, z0), dx >> 6, dz >> 6) > 0 || cross(q6(x3, x0), q6(z3, z0), dx >> 6, dz >> 6) < 0 {
        return None;
    }
    if cross(q6(x0, x2), q6(z0, z2), q6(x3, x2), q6(z3, z2)) < 0 || cross(q6(x1, x2), q6(z1, z2), q6(x3, x2), q6(z3, z2)) > 0 {
        return None;
    }
    let (slope, offset, at_x);
    if x0 == x1 {
        // Both upright: the game's slope for the second is -1 when it rises 0 or more, else 1 (the place is then
        // at most 63 to one side of the second's start, as the cross tests allow).
        let rise = z3.wrapping_sub(z2).wrapping_shl(9);
        slope = if x2 == x3 { if rise >= 0 { -1 } else { 1 } } else { rise.wrapping_div(x3.wrapping_sub(x2)) };
        at_x = x0;
        offset = z2.wrapping_shl(9).wrapping_sub(slope.wrapping_mul(x2));
    } else {
        slope = dz.wrapping_shl(9).wrapping_div(dx);
        offset = z0.wrapping_shl(9).wrapping_sub(slope.wrapping_mul(x0));
        at_x = if x2 == x3 {
            x2
        } else {
            let other = z3.wrapping_sub(z2).wrapping_shl(9).wrapping_div(x3.wrapping_sub(x2));
            let other_offset = z2.wrapping_shl(9).wrapping_sub(other.wrapping_mul(x2));
            let apart = offset.wrapping_sub(other_offset);
            // Lines of the same slope (in 1/512ths): the game places the crossing at x -1, or at 1 when the first
            // line lies below the other.
            if other == slope { if apart >= 0 { -1 } else { 1 } } else { apart.wrapping_div(other.wrapping_sub(slope)) }
        };
    }
    Some((at_x, slope.wrapping_mul(at_x).wrapping_add(offset) >> 9))
}

/// Where the circle at `centre` (x, z) of `radius` meets the segment `s0`-`s1`, if it does: by its bounding box,
/// then the distance to the segment's start and the angle off its line. The place is the segment's start when the
/// circle holds it, else the first point of the line inside the circle.
pub fn circle_meets_segment(data: &GameData, centre: [i32; 2], radius: i32, s0: [i32; 2], s1: [i32; 2]) -> Option<(i32, i32)> {
    let ([x, z], [x0, z0], [x1, z1]) = (centre, s0, s1);
    if x.wrapping_add(radius) < x0.min(x1) || x.wrapping_sub(radius) > x0.max(x1) {
        return None;
    }
    if z.wrapping_add(radius) < z0.min(z1) || z.wrapping_sub(radius) > z0.max(z1) {
        return None;
    }
    let square_q6 = |v: i32| (v >> 6).wrapping_mul(v >> 6);
    let distance = {
        let (dx, dz) = (x.wrapping_sub(x0) >> 6, z.wrapping_sub(z0) >> 6);
        (super::sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)) as u32) as i32) << 6
    };
    if radius < distance
        && square_q6(x1.wrapping_sub(x0)).wrapping_add(square_q6(z1.wrapping_sub(z0))) < square_q6(distance.wrapping_sub(radius))
    {
        return None;
    }
    let to_centre = atan2(z.wrapping_sub(z0), x.wrapping_sub(x0)) as i16 as i32;
    let along = atan2(z1.wrapping_sub(z0), x1.wrapping_sub(x0)) as i16 as i32;
    let swing = distance.wrapping_mul(sin(data, to_centre - along)) >> 12;
    let across = swing.wrapping_abs();
    if radius < across {
        return None;
    }
    if distance < radius {
        return Some((x0, z0));
    }
    let c = cos(data, to_centre - along);
    let half_chord = (super::sqrt(square_q6(radius).wrapping_sub(square_q6(across)) as u32) as i32) << 6;
    let reach = (distance.wrapping_mul(c) >> 12).wrapping_sub(half_chord);
    Some((x0.wrapping_add(reach.wrapping_mul(cos(data, along)) >> 12), z0.wrapping_add(reach.wrapping_mul(sin(data, along)) >> 12)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worked() {
        assert_eq!(crossing(4096, 100, 50, -10000, 10000), 2048);
        assert_eq!(crossing(4096, -100, 50, -10000, 10000), ONE);
        assert_eq!(segments_cross([0, 0], [4096, 4096], [0, 4096], [4096, 0]), Some((2048, 2048)));
        assert_eq!(segments_cross([0, 0], [10, 10], [100, 100], [200, 200]), None);
        // On one line: the crossing at x -1 (the lines' offsets equal), on the line there.
        assert_eq!(segments_cross([0, 0], [4096, 4096], [1024, 1024], [8192, 8192]), Some((-1, -1)));
        // Both upright on one x: the second's start.
        assert_eq!(segments_cross([64, 0], [64, 4096], [64, 1024], [64, 8192]), Some((64, 1024)));
    }
}
