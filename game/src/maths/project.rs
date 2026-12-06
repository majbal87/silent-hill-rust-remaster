// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A point's place on screen and its held depth (decision MATHS3D), our own: the place by a plain floor division, the
//! depth held to the range the game's rules read.

use super::Vector;

/// Where the view-space point `v` lands on screen: offset + floor(distance x v / vz) for x and y, `distance` the
/// projection distance (the screen's height in lines) and `offset` the screen's centre. None at or behind the eye
/// (vz <= 0), where it has no place; a place beyond the i32 range is held at its ends.
pub fn screen_place(v: Vector, distance: i32, offset: [i32; 2]) -> Option<[i32; 2]> {
    let vz = v[2] as i64;
    if vz <= 0 {
        return None;
    }
    let place = |c: usize| {
        let q = (distance as i64 * v[c] as i64).div_euclid(vz);
        (offset[c] as i64 + q).clamp(i32::MIN as i64, i32::MAX as i64) as i32
    };
    Some([place(0), place(1)])
}

/// The depth the keys read: vz held in 0..=65535.
pub fn depth(vz: i32) -> i32 {
    vz.clamp(0, 0xFFFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The projection distance: the screen's height, 224 lines (camera/game.rs, the non-interlaced screen).
    const H: i32 = 224;
    const CENTRE: [i32; 2] = [160, 112];

    #[test]
    fn place() {
        assert_eq!(screen_place([0, 0, 1000], H, CENTRE), Some(CENTRE));
        // 224 x 100 / 1000 = 22.4 -> 22; 224 x -50 / 1000 = -11.2 -> -12 (floor, not toward zero).
        assert_eq!(screen_place([100, -50, 1000], H, CENTRE), Some([182, 100]));
        // Harry 6144 ahead and 6963 below the camera (the matrix tests' view): 224 x 6963 / 6144 = 253.86 -> 253.
        assert_eq!(screen_place([0, 6963, 6144], H, CENTRE), Some([160, 365]));
        // Not held to 16 bits: far off to the side at a small depth.
        assert_eq!(screen_place([40000, 0, 1], H, [0, 0]), Some([8_960_000, 0]));
        assert_eq!(screen_place([1, 1, 0], H, CENTRE), None);
        assert_eq!(screen_place([1, 1, -5], H, CENTRE), None);
        assert_eq!(screen_place([i32::MAX, i32::MIN, 1], H, CENTRE), Some([i32::MAX, i32::MIN]));
    }

    #[test]
    fn depth_held() {
        assert_eq!(depth(-3), 0);
        assert_eq!(depth(6144), 6144);
        assert_eq!(depth(70000), 0xFFFF);
    }
}
