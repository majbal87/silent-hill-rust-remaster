// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map's trigger boxes and the collision flags (translation physics/triggers.rs): the boxes near Harry that lower
//! the ceiling, and the flags that switch the map's and the objects' collision on and off.
//!
//! A trigger is a box on the ground plane in whole metres with a ceiling in half metres. Once a frame the triggers
//! within 16 metres of Harry are gathered (`find_near`, as many as there are); a character's move then keeps its head
//! under them (`ceiling_height`), and flying monsters look ahead for the first one on their path (`trigger_ahead`).

use super::*;

/// The collision flags: the map's collision, the objects', the other set of objects.
pub const FLAG_MAP: u16 = 1;
pub const FLAG_OBJECTS: u16 = 2;
pub const FLAG_OBJECTS_ALT: u16 = 4;

/// How far from Harry a trigger counts as near: 16 metres around its box.
const NEAR: i32 = 16 * 4096;

/// 1.0: the whole move.
const ONE: i32 = 4096;

/// What `trigger_ahead` gives when no trigger is on the path: 32 metres to go.
const FAR_AWAY: i32 = 32 * 4096;

/// The map types with a spot where the objects' collision switches: Old Silent Hill, Central Silent Hill and its
/// other version.
const OLD_TOWN: i32 = 0;
const CENTRAL_TOWN: i32 = 3;
const CENTRAL_TOWN_ALT: i32 = 4;

/// A trigger's box on the ground plane: min x, max x, min z, max z.
fn bounds(t: &Trigger) -> (i32, i32, i32, i32) {
    (t.x << 12, (t.x + t.size_x as i32) << 12, t.z << 12, (t.z + t.size_z as i32) << 12)
}

/// A trigger's ceiling (Y down): its height in half metres above 1.5 metres.
fn ceiling(t: &Trigger) -> i32 {
    (-((t.height as i32) << 12) >> 1) - 6144
}

impl Physics {
    /// Resets the collision: only the map's collision on, no triggers near.
    pub fn reset(&mut self) {
        self.flags = FLAG_MAP;
        self.nearby.clear();
    }

    /// Turns the collision flags `bits` on.
    pub fn set_flag_bits(&mut self, bits: u16) {
        self.flags |= bits;
    }

    /// Turns the collision flags `bits` off; the map's collision stays on.
    pub fn clear_flag_bits(&mut self, bits: i32) {
        self.flags = (self.flags as i32 & !bits | FLAG_MAP as i32) as u16;
    }

    /// Gathers the triggers of `triggers` within 16 metres of (`x`, `z`) (Harry's place), in their order.
    pub fn find_near(&mut self, x: i32, z: i32, triggers: &[Trigger]) {
        self.nearby.clear();
        for t in triggers {
            let (min_x, max_x, min_z, max_z) = bounds(t);
            if x >= min_x - NEAR && max_x + NEAR >= x && z >= min_z - NEAR && max_z + NEAR >= z {
                self.nearby.push(*t);
            }
        }
    }

    /// Saves the collision flags, then switches the objects' collision to the other set while a character at (`x`,
    /// `z`) stands in one of two spots of map type `map_type`: a corner of Old Silent Hill, one of Central Silent
    /// Hill (both versions).
    pub fn apply_spot_flags(&mut self, x: i32, z: i32, map_type: i32) {
        self.saved_flags = self.flags;
        let mut flags = self.saved_flags;
        let within = |min_x: i32, max_x: i32, min_z: i32, max_z: i32| x >= min_x && x <= max_x && z >= min_z && z <= max_z;
        let in_spot = match map_type {
            // x 191.6..198.8, z -96..-90.3 metres.
            OLD_TOWN => within(0xB_F999, 0xC_6CCC, -0x6_0000, -0x5_A4CC),
            // x -100..-94.5, z -70.3..-62 metres.
            CENTRAL_TOWN | CENTRAL_TOWN_ALT => within(-0x6_4000, -0x5_E800, -0x4_64CC, -0x3_E000),
            _ => false,
        };
        if in_spot {
            flags = flags & !FLAG_OBJECTS | FLAG_OBJECTS_ALT;
        }
        self.flags = flags;
    }

    /// Puts the collision flags saved by `apply_spot_flags` back.
    pub fn restore_flags(&mut self) {
        self.flags = self.saved_flags;
    }

    /// Keeps a cylinder moving by `offset` clear of the triggers near whose ceiling its top (`height` above its
    /// place) would reach: a move that would take it into one is pushed back out (`radius` its radius, with 0.1 metre
    /// of overlap allowed), a cylinder ending under one takes that ceiling and its move stops rising into it. The
    /// lowest ceiling found (`NO_CEILING` if none).
    pub(super) fn ceiling_height(
        &self, data: &GameData, offset: &mut [i32; 3], cylinder: &Cylinder, radius: i32, height: i32,
    ) -> i32 {
        let mut ceiling_y = NO_CEILING;
        let (mut push_x, mut push_z) = (0, 0);
        let (mut move_x, mut move_z) = (offset[0], offset[2]);
        let [cx, cy, cz] = cylinder.position;
        let top = cy.wrapping_add(height);
        let moved_top = top.wrapping_add(offset[1]);
        for t in &self.nearby {
            // Its ceiling is above where the top goes.
            let trigger_ceiling = ceiling(t);
            if moved_top.wrapping_sub(trigger_ceiling) >= 0 {
                continue;
            }
            // Where the move ends: a box test, then the distance.
            let (moved_dx, moved_dz) = offset_from_box(cx.wrapping_add(move_x), cz.wrapping_add(move_z), t);
            if moved_dx.wrapping_abs().max(moved_dz.wrapping_abs()) >= radius {
                continue;
            }
            let moved_distance = crate::maths::length(moved_dx, 0, moved_dz);
            if moved_distance >= radius {
                continue;
            }
            if moved_distance > 0 {
                // It ends overlapping the box's edge: no deeper than it already is, or 0.1 metre.
                let (dx, dz) = offset_from_box(cx, cz, t);
                let mut allowed = MARGIN;
                let distance = crate::maths::length(dx, 0, dz);
                if radius.wrapping_sub(distance) <= MARGIN {
                    allowed = radius.wrapping_sub(distance);
                }
                let closer = moved_distance.wrapping_sub(distance);
                if closer < allowed {
                    let angle = atan2(moved_dx, moved_dz);
                    let push = allowed.wrapping_sub(closer);
                    push_x = crate::maths::mul_fixed(push, sin(data, angle));
                    push_z = crate::maths::mul_fixed(push, cos(data, angle));
                }
            } else {
                // It ends inside the box: under that ceiling, with its whole move.
                if trigger_ceiling < ceiling_y {
                    ceiling_y = trigger_ceiling;
                }
                move_x = offset[0];
                move_z = offset[2];
                break;
            }
            // The push carries over to the next triggers even where they set none (the game's own).
            move_x = move_x.wrapping_add(push_x);
            move_z = move_z.wrapping_add(push_z);
        }
        offset[0] = move_x;
        offset[2] = move_z;
        // Under a ceiling: the top rises no closer to it than 0.1 metre.
        if ceiling_y != NO_CEILING {
            let headroom = ceiling_y.wrapping_sub(top).min(MARGIN);
            if offset[1] < headroom {
                offset[1] = headroom;
            }
        }
        ceiling_y
    }

    /// The first trigger near on a move from (`x`, `z`) by (`dx`, `dz`): how far along the move it starts and its
    /// ceiling; 32 metres and no ceiling if none.
    pub fn trigger_ahead(&self, x: i32, z: i32, dx: i32, dz: i32) -> (i32, i32) {
        let mut probe = Probe::new(x, z, dx, dz);
        for t in &self.nearby {
            if probe.test(t) {
                break;
            }
        }
        if probe.fraction == ONE {
            (FAR_AWAY, NO_CEILING)
        } else {
            let distance = crate::maths::length(probe.offset_x, 0, probe.offset_z);
            (crate::maths::mul_fixed(distance, probe.fraction), probe.ceiling)
        }
    }
}

/// The offset of (`x`, `z`) from `t`'s box on each axis: 0 within it, else from its nearer side.
fn offset_from_box(x: i32, z: i32, t: &Trigger) -> (i32, i32) {
    let (min_x, max_x, min_z, max_z) = bounds(t);
    let dx = if x < min_x {
        x.wrapping_sub(min_x)
    } else if max_x >= x {
        0
    } else {
        x.wrapping_sub(max_x)
    };
    let dz = if z < min_z {
        z.wrapping_sub(min_z)
    } else if max_z >= z {
        0
    } else {
        z.wrapping_sub(max_z)
    };
    (dx, dz)
}

/// A move tested against the triggers near: where it starts, the move, the box it covers, and the first trigger it
/// meets: how far along (a fraction; 1.0 none) and its ceiling.
struct Probe {
    x: i32,
    z: i32,
    offset_x: i32,
    offset_z: i32,
    min_x: i32,
    max_x: i32,
    min_z: i32,
    max_z: i32,
    fraction: i32,
    ceiling: i32,
}

impl Probe {
    fn new(x: i32, z: i32, dx: i32, dz: i32) -> Probe {
        let (end_x, end_z) = (x.wrapping_add(dx), z.wrapping_add(dz));
        Probe {
            x,
            z,
            offset_x: dx,
            offset_z: dz,
            min_x: x.min(end_x),
            max_x: if end_x >= x { end_x } else { x },
            min_z: z.min(end_z),
            max_z: if end_z >= z { end_z } else { z },
            fraction: ONE,
            ceiling: NO_CEILING,
        }
    }

    /// Tests the move against `t`: if it starts inside the box, or enters it earlier than the triggers tested so far,
    /// the probe takes that fraction of the move and the trigger's ceiling. True once the move starts inside one.
    fn test(&mut self, t: &Trigger) -> bool {
        let (min_x, max_x, min_z, max_z) = bounds(t);
        // Skipped only when the boxes are apart on both axes (the game's own test).
        if (min_x >= self.max_x || self.min_x >= max_x) && (min_z >= self.max_z || self.min_z >= max_z) {
            return false;
        }
        let (x, z) = (self.x, self.z);
        if x >= min_x && max_x >= x && z >= min_z && max_z >= z {
            self.fraction = 0;
            self.ceiling = ceiling(t);
        } else {
            // The sides the move can enter by: the near x side and the near z side.
            let (dx, dz) = (self.offset_x, self.offset_z);
            let side_x = if dx >= 0 { min_x } else { max_x };
            let side_z = if dz >= 0 { min_z } else { max_z };
            // Where the move crosses each side's line within the box's span, in 1/256 metre kept to 16 bits.
            let q8 = |v: i32| (v >> 4) as i16 as i32;
            let (min_dx, max_dx) = (q8(min_x.wrapping_sub(x)), q8(max_x.wrapping_sub(x)));
            let through_z = crate::maths::crossing(q8(dx), q8(dz), q8(side_z.wrapping_sub(z)), min_dx, max_dx);
            let (min_dz, max_dz) = (q8(min_z.wrapping_sub(z)), q8(max_z.wrapping_sub(z)));
            let through_x = crate::maths::crossing(q8(dz), q8(dx), q8(side_x.wrapping_sub(x)), min_dz, max_dz);
            let first = through_x.min(through_z);
            if first < self.fraction {
                self.fraction = first;
                self.ceiling = ceiling(t);
            }
        }
        self.fraction == 0
    }
}
