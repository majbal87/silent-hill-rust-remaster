// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A character's move for the frame and its collision shape from its animation (decision MOVE): the move along its
//! heading against the map and the other characters, the shape blended between two keyframes and its offsets turned
//! by its heading, how strongly it notices Harry, a bone scaled. Every kind's code calls these; the collision itself
//! is this module's parent's.
//!
//! Facts: the translation's physics/movement.rs:56-142 (the move, the offsets turned), :325-384 (the shape blended,
//! noticing Harry), :415-436 (a bone scaled).
//!
//! Fixed numbers here, who decided them (the game's own, all): a long move scaled down by 2 bits for the products and
//! back up by 4 (the game's own number size, kept); 4096 a whole (4.12).

use crate::anim::bones::Bones;
use crate::chars::{Character, with_space};
use crate::maths;
use crate::records::maps::ShapeKeyframe;
use crate::{GameData, World};

/// The character at `who` moved for the frame (physics/movement.rs:98-142): along its heading at its speed (a long move
/// scaled down by 2 bits for the products and back up by 4 after), plus (`dx`, `dz`), falling at its fall speed,
/// against the map and the other characters; it lands on the ground it reaches (its fall stops). The ground's height there.
pub fn move_character(w: &mut World, who: usize, dx: i16, dz: i16) -> i32 {
    let delta_time = w.clock.delta_time;
    let mul = |a: i32, b: i32| ((a as i64 * b as i64) >> 12) as i32;
    let c = &w.chars.list[who];
    let heading = c.heading as i32;
    let speed = mul(delta_time, c.move_speed);
    let restore = if speed.wrapping_add(32_767) as u32 >= 65_535 { 4 } else { 0 };
    let reduce = restore >> 1;
    let distance = speed >> reduce;
    let x = mul(distance, maths::sin(&w.data, heading) >> reduce) << restore;
    let z = mul(distance, maths::cos(&w.data, heading) >> reduce) << restore;
    let offset = [x.wrapping_add(dx as i32), mul(delta_time, c.fall_speed), z.wrapping_add(dz as i32)];
    let (_, result) = with_space(w, |physics, space, _| physics.collide_character(space, who, offset));
    let c = &mut w.chars.list[who];
    for (p, d) in c.position.iter_mut().zip(result.offset) {
        *p = p.wrapping_add(d);
    }
    if c.position[1] > result.ground.height {
        c.position[1] = result.ground.height;
        c.fall_speed = 0;
    }
    result.ground.height
}

/// Its shape's box and cylinder offsets (as set for it facing +z) turned by its heading (physics/movement.rs:73-93).
pub fn turn_shape_offsets(data: &GameData, c: &mut Character) {
    let s = &c.shape;
    let (box_x, box_z, cylinder_x, cylinder_z) = (s.box_x as i32, s.box_z as i32, s.cylinder_x as i32, s.cylinder_z as i32);
    let cos_y = maths::cos(data, c.rotation[1] as i32) as i16 as i32;
    let sin_y = maths::sin(data, c.rotation[1] as i32) as i16 as i32;
    let turn = |x: i32, z: i32| {
        (
            (x.wrapping_mul(cos_y).wrapping_add(z.wrapping_mul(sin_y)) >> 12) as i16,
            (x.wrapping_neg().wrapping_mul(sin_y).wrapping_add(z.wrapping_mul(cos_y)) >> 12) as i16,
        )
    };
    let s = &mut c.shape;
    (s.box_x, s.box_z) = turn(box_x, box_z);
    (s.cylinder_x, s.cylinder_z) = turn(cylinder_x, cylinder_z);
}

/// Its shape between keyframes `a` and `b`, by its animation's time (playing) or blend (physics/movement.rs:325-351).
pub fn blend_shape(c: &mut Character, a: &ShapeKeyframe, b: &ShapeKeyframe) {
    let alpha = if c.anim.status & 1 != 0 { c.anim.time & 0xFFF } else { c.anim.alpha as i32 };
    let inverse = 4096 - alpha;
    let blend = |a: i16, b: i16| ((a as i32).wrapping_mul(inverse).wrapping_add((b as i32).wrapping_mul(alpha)) >> 12) as i16;
    let s = &mut c.shape;
    s.top = blend(a.top, b.top);
    s.bottom = blend(a.bottom, b.bottom);
    s.height = blend(a.height, b.height);
    s.eyes = blend(a.offset_y, b.offset_y);
    s.cylinder_x = blend(a.cylinder_offset_x, b.cylinder_offset_x);
    s.cylinder_z = blend(a.cylinder_offset_z, b.cylinder_offset_z);
    s.radius = blend(a.radius, b.radius);
    s.box_x = blend(a.box_offset_x, b.box_offset_x);
    s.box_z = blend(a.box_offset_z, b.box_offset_z);
    s.outer_radius = blend(a.extent, b.extent);
}

/// How strongly the character at `who` notices Harry `distance` away (0: measured here): his step's loudness scaled
/// by `scale` (4.12), less the distance over 256; at least 0 (physics/movement.rs:353-370).
pub fn harry_noticed(w: &World, who: usize, distance: i32, scale: i32) -> i32 {
    let c = &w.chars.list[who];
    let mut distance = distance;
    if distance == 0 {
        let dx = w.harry.position[0].wrapping_sub(c.position[0]) >> 6;
        let dz = w.harry.position[2].wrapping_sub(c.position[2]) >> 6;
        distance = sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz))) << 6;
    }
    let noticed = ((scale as i16 as i32 * w.harry.step_loudness as i32) >> 12).wrapping_sub(distance >> 8);
    noticed.max(0)
}

/// The square root of a value the game holds in 32 bits.
fn sqrt(v: i32) -> i32 {
    maths::sqrt(v as u32) as i32
}

/// Bone `bone` scaled by `x`, `y` and `z` (4.12, as 16 bits; 1.0 leaves that axis): each column of its own turn times
/// its scale; the skeleton's first bone marked out of date, as the game marks it (movement.rs:415-436).
pub fn scale_bone(bones: &mut Bones, bone: usize, x: i32, y: i32, z: i32) {
    let Some(b) = bones.list.get_mut(bone) else { return };
    let matrix = &mut b.local.rotation;
    for (column, scale) in [x, y, z].into_iter().enumerate() {
        let scale = scale as i16 as i64;
        if scale == 4096 {
            continue;
        }
        for row in matrix.iter_mut() {
            row[column] = ((scale * row[column] as i16 as i64) >> 12) as i16 as i32;
        }
    }
    if let Some(first) = bones.list.first_mut() {
        first.fresh = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::bones::{Bone, IDENTITY};

    /// A bone scaled: each scaled column of its turn times its scale (as 16 bits), 1.0 left; the first bone out of
    /// date.
    #[test]
    fn a_bone_scaled() {
        let mut bones = Bones { list: vec![Bone { local: IDENTITY, fresh: 3, ..Bone::default() }; 2] };
        bones.list[1].local.rotation[2][0] = -100;
        scale_bone(&mut bones, 1, 2048, 4096, 8192);
        assert_eq!(bones.list[1].local.rotation, [[2048, 0, 0], [0, 4096, 0], [-50, 0, 8192]]);
        assert_eq!((bones.list[0].fresh, bones.list[1].fresh), (0, 3));
        scale_bone(&mut bones, 1, 0x1_0000 + 4096, 4096, 4096);
        assert_eq!(bones.list[1].local.rotation[0][0], 2048, "the scale as 16 bits");
    }
}
