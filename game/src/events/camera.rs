// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The event camera (translation event/camera.rs): where the camera moves to and what it looks at, with the automatic
//! camera's speeds wherever the event gives none.

use crate::camera::{Along, flag};
use crate::maths::Vector;
use crate::records::tables3d::{Movement, Turning};
use crate::World;

/// (`x`, `y`, `z`) from `base`, or the point itself with no base.
fn place_target(base: Option<Vector>, x: i32, y: i32, z: i32) -> Vector {
    match base {
        Some(b) => [b[0].wrapping_add(x), b[1].wrapping_add(y), b[2].wrapping_add(z)],
        None => [x, y, z],
    }
}

/// `value`, or the automatic camera's `default` when 0.
fn or_default(value: i32, default: i32) -> i32 {
    if value == 0 { default } else { value }
}

/// Moves the camera to (`x`, `y`, `z`) from `base` (none: that point), accelerating and at most as fast as given
/// (4096ths; 0 the automatic camera's), straight there if `warp`.
#[allow(clippy::too_many_arguments)]
pub fn move_camera(
    w: &mut World,
    base: Option<Vector>,
    x: i32,
    y: i32,
    z: i32,
    accel_xz: i32,
    accel_y: i32,
    max_speed_xz: i32,
    max_speed_y: i32,
    warp: bool,
) {
    let target = place_target(base, x, y, z);
    let auto = w.camera.auto_params().0;
    let params = Movement {
        accel_xz: or_default(accel_xz, auto.accel_xz),
        accel_y: or_default(accel_y, auto.accel_y),
        max_speed_xz: or_default(max_speed_xz, auto.max_speed_xz),
        max_speed_y: or_default(max_speed_y, auto.max_speed_y),
    };
    w.camera.move_to(target, Some(&params), warp);
}

/// `move_camera` warped to (`x`, `y`, `z`) from `base` at the automatic camera's speeds, as the next step of a placement
/// going on (`Along`).
pub fn move_camera_along(w: &mut World, base: Option<Vector>, x: i32, y: i32, z: i32, along: Along) {
    let params = w.camera.auto_params().0.clone();
    w.camera.move_along(place_target(base, x, y, z), Some(&params), along);
}

/// `look_camera` warped to (`x`, `y`, `z`) from `base` at the automatic camera's speeds, as the next step of a
/// placement going on (`Along`).
pub fn look_camera_along(w: &mut World, base: Option<Vector>, x: i32, y: i32, z: i32, along: Along) {
    let params = w.camera.auto_params().1.clone();
    w.camera.set_flags(0, flag::SUBJECT_IN_VIEW);
    w.camera.look_along(place_target(base, x, y, z), Some(&params), along);
}

/// Makes the camera look at (`x`, `y`, `z`) from `base` (none: that point), turning as given (4096ths of a turn; 0
/// the automatic camera's), straight there if `warp`; the subject need not stay in the picture.
#[allow(clippy::too_many_arguments)]
pub fn look_camera(
    w: &mut World,
    base: Option<Vector>,
    x: i32,
    y: i32,
    z: i32,
    accel_x: i32,
    accel_y: i32,
    max_speed_x: i32,
    max_speed_y: i32,
    warp: bool,
) {
    let target = place_target(base, x, y, z);
    let auto = w.camera.auto_params().1;
    let params = Turning {
        accel_x: or_default(accel_x, auto.accel_x),
        accel_y: or_default(accel_y, auto.accel_y),
        // The top speeds are kept as 16 bits; 0 is tested on the whole value.
        max_speed_x: if max_speed_x == 0 { auto.max_speed_x } else { max_speed_x as i16 },
        max_speed_y: if max_speed_y == 0 { auto.max_speed_y } else { max_speed_y as i16 },
    };
    w.camera.set_flags(0, flag::SUBJECT_IN_VIEW);
    w.camera.look_at(target, Some(&params), warp);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::testing::{map0_s00, world};

    /// From Harry's place, the event's speeds where given and the automatic camera's (here all 0) elsewhere; warped.
    #[test]
    fn move_and_look() {
        let mut w = world(map0_s00());
        move_camera(&mut w, Some([4096, -8192, 12288]), 0, -2457, 0, 0, 12288, 0, 0, true);
        assert_eq!(w.camera.target, [4096, -10649, 12288]);
        assert_ne!(w.camera.flags & flag::WARP_CAMERA, 0);
        w.camera.flags |= flag::SUBJECT_IN_VIEW;
        look_camera(&mut w, None, 1, 2, 3, 0, 0, 0, 160, false);
        assert_eq!(w.camera.look_target, [1, 2, 3]);
        assert_eq!(w.camera.flags & (flag::SUBJECT_IN_VIEW | flag::WARP_LOOK | flag::USER_LOOK), flag::USER_LOOK);
    }
}
