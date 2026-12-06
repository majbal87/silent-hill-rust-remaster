// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Angles (U6): 4096 steps a turn. The angle of a direction, an angle wrapped to its range, the shorter turn between
//! two angles, an arc narrowed to a limit, and the arc cosine from the game's table of 32 steps.

use crate::GameData;

/// Steps in a full turn, and half a turn.
const TURN: i32 = 4096;
const HALF: i32 = 2048;

/// The angle of the direction (x, y): the game's `atan2(y, x)`.
pub(super) fn angle_of(x: i32, y: i32) -> i32 {
    super::atan2(y, x)
}

/// `angle` in -2048..=2047 (the same direction): its low 12 bits, signed.
pub fn wrap(angle: i32) -> i32 {
    angle << 20 >> 20
}

/// `angle` in -2047..=2048 (the same direction).
pub fn wrap_signed(angle: i32) -> i32 {
    let a = angle & (TURN - 1);
    if a > HALF { a - TURN } else { a }
}

/// The arc cosine of `x` / 1024 (0..=1024: a quarter turn down to 0) from the game's table (`GameData::arc_cos`, read
/// by the converter from the player's own program file: its 34 steps of 32, each close to the angle at its middle; no
/// formula gives every entry), not interpolated. Past the table's ends the original reads whatever lies beside its
/// table; here the nearer end's step is used (an input the game never gives).
pub fn arc_cos(data: &GameData, x: i32) -> i32 {
    let table = &data.arc_cos;
    let Some(last) = table.len().checked_sub(1) else { return 0 };
    let step = (x >> 5).clamp(0, last as i32) as usize;
    table[step] as i32
}

/// The turn from `from` to `to` the shorter way round, kept to the game's 16 bits.
pub fn shortest_turn(from: i32, to: i32) -> i32 {
    let diff = to.wrapping_sub(from);
    let way = if diff >= HALF {
        diff - TURN
    } else if diff <= -HALF {
        diff + TURN
    } else {
        diff
    };
    way as i16 as i32
}

/// The arc from `start` to `end` (counter-clockwise, in 12 bits) narrowed to the part inside the arc from
/// `limit_start` to `limit_end`: the new (start, end).
pub fn clamp_arc(start: i32, end: i32, limit_start: i32, limit_end: i32) -> (i32, i32) {
    let wrap = |a: i32| a & (TURN - 1);
    // Everything relative to the arc's start: the arc is 0..span.
    let mut span = wrap(end - start);
    let lo = wrap(limit_start - start);
    let hi = wrap(limit_end - start);
    let mut from = 0;
    if lo <= hi {
        from = lo;
        span = span.min(hi);
        from = from.min(span);
    } else if hi > 0 {
        span = span.min(hi);
    }
    (wrap(from + start), wrap(span + start))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worked() {
        assert_eq!(wrap(4095), -1);
        assert_eq!(wrap_signed(2048), 2048);
        assert_eq!(wrap_signed(2049), -2047);
        assert_eq!(shortest_turn(100, 4000), -196);
        assert_eq!(clamp_arc(0, 1000, 200, 800), (200, 800));
        let data = GameData { arc_cos: vec![10, 20, 30], ..GameData::default() };
        assert_eq!(arc_cos(&data, 40), 20);
        assert_eq!(arc_cos(&data, 5000), 30);
        assert_eq!(angle_of(100, 100), 512);
    }
}
