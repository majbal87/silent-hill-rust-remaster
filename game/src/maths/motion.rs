// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Motion toward a target (U6): speeds that accelerate, keep to a top speed and brake before the target (the
//! camera's). Accelerations are per second (4.12), scaled by the frame's time step `delta_time` (the clock's).

use super::{Vector, atan2, cos, length, mul_fixed, sin};
use crate::GameData;

/// `value` held to -`max`..=`max` (tested in that order: a negative `max` gives -`max`).
fn limit(value: i32, max: i32) -> i32 {
    if value < max.wrapping_neg() {
        max.wrapping_neg()
    } else if value > max {
        max
    } else {
        value
    }
}

/// The new speed of something at `pos` moving toward `target`: `speed` accelerated by `accel` this frame, at most
/// `max_speed`, and no faster than `brake` times the distance left, so it slows to arrive.
pub fn approach_speed(delta_time: i32, speed: i32, pos: i32, target: i32, accel: i32, max_speed: i32, brake: i32) -> i32 {
    let left = target.wrapping_sub(pos);
    let step = mul_fixed(accel, delta_time);
    let speed = limit(if left >= 0 { step.wrapping_add(speed) } else { speed.wrapping_sub(step) }, max_speed);
    let arrive = mul_fixed(brake, left.wrapping_abs());
    if left >= 0 { arrive.min(speed) } else { arrive.wrapping_neg().max(speed) }
}

/// The new turning speed from `angle` toward `target`: `approach_speed` with the turn the shorter way round.
pub fn approach_turn_speed(delta_time: i32, speed: i32, angle: i32, target: i32, accel: i32, max_speed: i32, brake: i32) -> i32 {
    let turn = target.wrapping_sub(angle) << 20 >> 20;
    approach_speed(delta_time, speed, 0, turn, accel, max_speed, brake)
}

/// The XZ vector (`x`, `z`) with its part along the direction `angle` limited to `max`.
pub fn limit_along(data: &GameData, x: i32, z: i32, max: i32, angle: i32) -> (i32, i32) {
    let (dx, dz) = (sin(data, angle), cos(data, angle));
    let over = mul_fixed(x, dx).wrapping_add(mul_fixed(z, dz)).wrapping_sub(max);
    if over > 0 { (x.wrapping_sub(mul_fixed(over, dx)), z.wrapping_sub(mul_fixed(over, dz))) } else { (x, z) }
}

/// The XZ vector (`x`, `z`) with its part across the direction `angle` held to `max_side`, then braked by `amount`.
pub fn brake_sideways(data: &GameData, x: i32, z: i32, amount: i32, max_side: i32, angle: i32) -> (i32, i32) {
    let side = angle + 1024; // a quarter turn to the right
    let (sx, sz) = (sin(data, side), cos(data, side));
    let before = mul_fixed(x, sx).wrapping_add(mul_fixed(z, sz));
    let limited = limit(before, max_side);
    let after = if amount < limited {
        limited.wrapping_sub(amount)
    } else if limited >= amount.wrapping_neg() {
        0
    } else {
        limited.wrapping_add(amount)
    };
    let change = after.wrapping_sub(before);
    (x.wrapping_add(mul_fixed(change, sx)), z.wrapping_add(mul_fixed(change, sz)))
}

/// How the camera's velocity steers toward its target (`steer_xz`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Steer {
    /// How far short of the target it stops.
    pub radius: i32,
    /// Its acceleration a second.
    pub accel: i32,
    /// Its top speed.
    pub max_speed: i32,
    /// Its speed at most this times the distance left.
    pub brake_forward: i32,
    /// The part across the way braked by this a second.
    pub brake_side: i32,
}

/// One frame of the XZ velocity (`x`, `z`) toward `target` from `pos`: accelerates toward it, keeps to the top speed,
/// brakes to stop `radius` short of it and brakes the part across the way to it.
pub fn steer_xz(data: &GameData, delta_time: i32, x: i32, z: i32, pos: Vector, target: Vector, s: &Steer) -> (i32, i32) {
    let (dx, dz) = (target[0].wrapping_sub(pos[0]), target[2].wrapping_sub(pos[2]));
    let heading = atan2(dx, dz) as i16 as i32;
    let step = mul_fixed(s.accel, delta_time);
    let mut x = x.wrapping_add(step.wrapping_mul(sin(data, heading)) >> 12);
    let mut z = z.wrapping_add(step.wrapping_mul(cos(data, heading)) >> 12);
    let speed = length(x, 0, z);
    if s.max_speed < speed {
        let over = speed.wrapping_sub(s.max_speed);
        let direction = atan2(x, z);
        x = x.wrapping_sub(mul_fixed(over, sin(data, direction)));
        z = z.wrapping_sub(mul_fixed(over, cos(data, direction)));
    }
    let forward_max = mul_fixed(s.brake_forward, length(dx, 0, dz).wrapping_sub(s.radius)).max(0);
    let (x, z) = limit_along(data, x, z, forward_max, heading);
    brake_sideways(data, x, z, mul_fixed(s.brake_side, delta_time), forward_max >> 1, heading)
}

/// The speed a second that takes `from` toward `to` this frame, the change at most `max_rate` a second; 0 while time
/// stands still.
pub fn clamped_speed_to(delta_time: i32, from: i32, to: i32, max_rate: i32) -> i32 {
    let range = ((max_rate as i64 * delta_time as i64) >> 12) as i32;
    let mut change = to.wrapping_sub(from);
    // Held to -range..=range (a negative range holds everything to `range`).
    if change < range.wrapping_neg() {
        change = range.wrapping_neg();
    } else if change > range {
        change = range;
    }
    if delta_time == 0 {
        return 0;
    }
    change.wrapping_shl(12).wrapping_div(delta_time)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worked() {
        // From rest toward a far target, accel 1.0 a second: one frame's step is the time step itself.
        assert_eq!(approach_speed(204, 0, 0, 1 << 20, 4096, 1 << 20, 4096), 204);
        // Braking: no faster than half the 100 left.
        assert_eq!(approach_speed(204, 1000, 0, 100, 4096, 1 << 20, 2048), 50);
        assert_eq!(approach_turn_speed(204, 0, 4000, 100, 4096, 1 << 20, 4096), 196);
        assert_eq!(clamped_speed_to(0, 0, 100, 100), 0);
        assert_eq!(clamped_speed_to(4096, 0, 100, 4096 * 50), 100);
    }
}
