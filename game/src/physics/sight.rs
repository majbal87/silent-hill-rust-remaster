// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Lines of sight between characters and points (translation physics/sight.rs): whether a character's line of sight
//! along a heading or to a point is blocked, whether a character sees Harry, and clear headings around a character
//! (each a ray).

use super::*;
use crate::maths::{Random, wrap_signed};

/// What the heading searches give when no heading is clear: a full turn.
pub const NO_HEADING: i32 = 4096;

/// The light flags: dark, the flashlight allowed.
const DARK: i32 = 1;
const FLASHLIGHT_ALLOWED: i32 = 2;

impl Physics {
    /// A clear heading near `heading` for character `who`: `heading` itself give or take a little, then turns either
    /// side, doubling from an eighth of a turn (each give or take a little; past half a turn they come round again),
    /// keeping the narrowest turn along which its line of sight of `distance` is not blocked (a wider one is not tried
    /// once one is found; the random draws are made all the same). That heading in -2047..=2048, or `NO_HEADING`.
    pub fn clear_heading_near(&mut self, space: &Space<'_>, random: &mut Random, who: usize, distance: i32, heading: i16) -> i32 {
        // -1 is also "none", so a turn of exactly -1 found first is forgotten (the game's own).
        let mut best: i16 = -1;
        for i in 0..15 {
            let jitter = (random.next_15_bits() as u32 % 64) as i32;
            let turn = if i == 0 {
                (jitter - 32) as i16
            } else if i & 1 != 0 {
                ((256 << ((i + 1) >> 1)) + jitter) as i16
            } else {
                (-(256 << (i >> 1)) - jitter) as i16
            };
            if best != -1 && (best as i32).abs() < (turn as i32).abs() {
                continue;
            }
            if !self.blocked_along(space, who, distance, (turn as i32 + heading as i32) as i16) {
                best = turn;
            }
        }
        if best != -1 { wrap_signed(best as i32 + heading as i32) } else { NO_HEADING }
    }

    /// A heading for character `who` to go `distance` along with its line of sight clear, toward the point (`to_x`,
    /// `to_z`) if `toward` (the clear heading ending nearest it), else away (farthest). Tried: 12 headings round the
    /// circle (30 degrees apart, each a random 0-29 degrees on) when `span` is a full turn, else 7 across `span` around
    /// where it faces (each a random fraction of a step on). That heading in -2047..=2048, or `NO_HEADING`.
    #[allow(clippy::too_many_arguments)]
    pub fn clear_heading(
        &mut self, space: &Space<'_>, random: &mut Random, who: usize, distance: i32, to_x: i32, to_z: i32, span: i16,
        toward: bool,
    ) -> i32 {
        let data = space.data;
        let body = space.bodies[who];
        let mut best_distance = if toward { i32::MAX } else { 0 };
        let step = (span as i32 / 3) as i16 as i32;
        let mut best: i16 = -4096;
        let full_turn = span as i32 == 4096;
        let count = if full_turn { 12 } else { 7 };
        for i in 0..count {
            let heading = if full_turn {
                (((i * 30 + random.next_15_bits() % 30) << 12) / 360) as i16
            } else {
                (body.heading + (i - 3) * step + (random.next_15_bits() % step >> 1) - (step >> 2)) as i16
            };
            let x = body.position[0].wrapping_add(distance.wrapping_mul(sin(data, heading as i32)) >> 12);
            let z = body.position[2].wrapping_add(distance.wrapping_mul(cos(data, heading as i32)) >> 12);
            if !self.blocked_to(space, who, x, body.position[1], z) {
                // Squared, in 1/64ths of a world unit.
                let (dx, dz) = (to_x.wrapping_sub(x) >> 6, to_z.wrapping_sub(z) >> 6);
                let d = dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz));
                if (!toward && best_distance < d) || (toward && d < best_distance) {
                    best_distance = d;
                    best = heading;
                }
            }
        }
        if best != -4096 { wrap_signed(best as i32) } else { NO_HEADING }
    }

    /// Whether character `who` sees Harry: he is within its sight range, `base_range` plus `range_step` times how much
    /// ahead of it he is (1.0 straight ahead, down to 0 behind, raised to the power `sharpness` + 1), and no wall
    /// stands between them (another character in the way does not count). Where the flashlight is allowed and it is
    /// not dark (`light_flags`), the line is level at the top of Harry's head; else from its eyes toward his.
    pub fn sees_harry(
        &mut self, space: &Space<'_>, who: usize, sharpness: i32, base_range: i32, range_step: i32, light_flags: i32,
    ) -> bool {
        let Some(harry) = space.bodies.iter().find(|b| b.harry).copied() else { return false };
        let body = space.bodies[who];
        let to_x = harry.position[0].wrapping_sub(body.position[0]);
        let to_z = harry.position[2].wrapping_sub(body.position[2]);
        // How far round from where it faces Harry is.
        let angle = wrap_signed(atan2(to_x, to_z).wrapping_sub(body.heading) as i16 as i32);
        let ahead = if angle < 0 { angle * 2 + 4096 } else { (2048 - angle) * 2 };
        let mut factor = ahead;
        for _ in 0..sharpness.max(0) {
            factor = ((factor as i64 * ahead as i64) >> 12) as i32;
        }
        // In 1/64ths before squaring, so it can't overflow.
        let (dx, dz) = (to_x >> 6, to_z >> 6);
        let distance = sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz))) << 6;
        let range = base_range.wrapping_add(((range_step as i64 * factor as i64) >> 12) as i32);
        if range < distance {
            return false;
        }
        let mut from = [body.position[0], 0, body.position[2]];
        let mut offset = [to_x, 0, to_z];
        if light_flags & (DARK | FLASHLIGHT_ALLOWED) == FLASHLIGHT_ALLOWED {
            from[1] = harry.position[1].wrapping_add(harry.shape.top as i32);
        } else {
            from[1] = body.position[1].wrapping_add(body.shape.eyes as i32);
            // Its eyes are taken as its place less their height here, plus it for the start (the game's own).
            let harry_eyes = harry.position[1].wrapping_add(harry.shape.eyes as i32);
            offset[1] = harry_eyes.wrapping_sub(body.position[1].wrapping_sub(body.shape.eyes as i32));
        }
        let hit = self.trace_from_character(space, from, offset, Some(who));
        !hit.hit || hit.character.is_some()
    }

    /// Whether character `who`'s line of sight to the point (`x`, `y`, `z`) is blocked.
    pub fn blocked_to(&mut self, space: &Space<'_>, who: usize, x: i32, y: i32, z: i32) -> bool {
        let at = space.bodies[who].position;
        let offset = [x.wrapping_sub(at[0]), y.wrapping_sub(at[1]), z.wrapping_sub(at[2])];
        self.trace_sight(space, at, offset, Some(who)).hit
    }

    /// Whether a wall stands between character `who` and Harry (`harry`): a line of sight from it, rising 0.1 metre,
    /// stopped by something other than a character.
    pub fn wall_between(&mut self, space: &Space<'_>, who: usize, harry: usize) -> bool {
        let from = space.bodies[who].position;
        let to = space.bodies[harry].position;
        let offset = [to[0].wrapping_sub(from[0]), -MARGIN, to[2].wrapping_sub(from[2])];
        let hit = self.trace_sight(space, from, offset, Some(who));
        hit.hit && hit.character.is_none()
    }

    /// Whether character `who`'s line of sight of `distance` along `heading` is blocked.
    pub fn blocked_along(&mut self, space: &Space<'_>, who: usize, distance: i32, heading: i16) -> bool {
        let data = space.data;
        let offset = [
            distance.wrapping_mul(sin(data, heading as i32)) >> 12,
            0,
            distance.wrapping_mul(cos(data, heading as i32)) >> 12,
        ];
        self.trace_sight(space, space.bodies[who].position, offset, Some(who)).hit
    }

    /// Whether a wall stands between character `who` and the point (`x`, `y`, `z`): its line of sight there stopped by
    /// something other than a character.
    pub fn wall_to(&mut self, space: &Space<'_>, who: usize, x: i32, y: i32, z: i32) -> bool {
        let at = space.bodies[who].position;
        let offset = [x.wrapping_sub(at[0]), y.wrapping_sub(at[1]), z.wrapping_sub(at[2])];
        let hit = self.trace_sight(space, at, offset, Some(who));
        hit.hit && hit.character.is_none()
    }

    /// Whether a wall stands within `distance` of character `who` along `heading` (at its height).
    pub fn wall_along(&mut self, space: &Space<'_>, who: usize, distance: i32, heading: i16) -> bool {
        let data = space.data;
        let at = space.bodies[who].position;
        let x = at[0].wrapping_add(distance.wrapping_mul(sin(data, heading as i32)) >> 12);
        let z = at[2].wrapping_add(distance.wrapping_mul(cos(data, heading as i32)) >> 12);
        self.wall_to(space, who, x, at[1], z)
    }
}
