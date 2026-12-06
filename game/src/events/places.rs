// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Placing Harry at a map point (translation event/places.rs): where an area change or an event puts him, and putting
//! him back on the ground where he stands.

use engine::Services;

use crate::play::Point;
use crate::{World, chars, harry, map, maps, maths};

/// A point's paper map 0: the paper map shown stays as it is.
const OTHER_PLACES: u8 = 0;
/// A point's paper map 24: no paper map is shown here (the save's becomes 0).
const NO_PAPER_MAP: u8 = 24;

/// Puts Harry at `point`, facing its heading (a 256th of a turn), on the ground at 0; with `param_1` 2 or more, 0.4
/// further along the heading. The point's loading screen becomes the area's and its paper map
/// the save's (24 none, 0 kept as it is), the camera starts from the heading, his
/// state is cleared, and the room is worked out again (translation places.rs:21-41).
pub fn place_harry(w: &mut World, s: &mut Services<'_>, point: &Point) {
    let heading = ((point.heading as i32) << 4) as i16 as i32;
    let h = &mut w.harry;
    h.rotation = [0, heading as i16, 0];
    h.position[1] = 0;
    h.position[0] = point.x;
    h.position[2] = point.z;
    if point.param_1 >= 2 {
        let (sin, cos) = (maths::sin(&w.data, heading), maths::cos(&w.data, heading));
        let h = &mut w.harry;
        h.position[0] = h.position[0].wrapping_add((sin as i64 * 1638 >> 12) as i32);
        h.position[2] = h.position[2].wrapping_add((cos as i64 * 1638 >> 12) as i32);
    }
    w.play.loading_screen = point.loading_screen;
    if point.paper_map == NO_PAPER_MAP {
        w.save.paper_map = OTHER_PLACES;
    } else if point.paper_map != OTHER_PLACES {
        w.save.paper_map = point.paper_map;
    }
    w.camera.orbit_heading = heading as i16;
    harry::reset_state(w, s);
    // His state cleared, the collision shape a cleared state had shrunk or shifted goes back too (an original bug
    // fixed: harry::reset_collision).
    harry::reset_collision(&mut w.harry.shape);
    map::rooms::update_room(w);
}

/// Updates the map's world objects (on a map that has them), then puts Harry on the ground where he stands
/// (translation places.rs:46-59).
pub fn put_harry_on_ground(w: &mut World, s: &mut Services<'_>) {
    maps::update_world_objects(w, s);
    let [x, _, z] = w.harry.position;
    let height = chars::with_space(w, |physics, space, _| physics.ground_at(space, x, z)).height;
    w.harry.position[1] = height;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::testing::{map0_s00, world};

    /// Harry placed at `point`, with the sound services the placement asks for.
    fn place(w: &mut World, point: &Point) {
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| place_harry(w, s, point));
    }

    /// Placing at map0_s00's point 0 (heading 128/256: a half turn): facing 2048, at its place on the ground at 0, the
    /// point's loading screen the area's, the camera's heading the same, his state cleared.
    #[test]
    fn placed_at_a_point() {
        let mut w = world(map0_s00());
        w.harry.position = [5, -900, 7];
        w.harry.rotation = [11, 12, 13];
        w.harry.state = 54;
        let p0 = Point { x: -25395, z: 657408, paper_map: 1, room_music: 0, loading_screen: 1, heading: 128, param_1: 0 };
        place(&mut w, &p0);
        assert_eq!((w.harry.position, w.harry.rotation), ([-25395, 0, 657408], [0, 2048, 0]));
        assert_eq!((w.play.loading_screen, w.camera.orbit_heading, w.harry.state), (1, 2048, 0));
        assert_eq!(w.harry.previous_position, [-25395, 0, 657408]);
        assert_eq!(w.save.paper_map, 1);
    }

    /// Placed at a point while an enemy has him pinned (his cylinder shrunk to nothing and shifted, his box lowered),
    /// his state clears and his collision is whole again: the room change during a blow no longer leaves him walking
    /// through walls (an original bug fixed, Nov 15).
    #[test]
    fn placed_while_pinned_stands_whole() {
        let mut w = world(map0_s00());
        w.harry.state = 39;
        let shape = &mut w.harry.shape;
        (shape.radius, shape.outer_radius, shape.cylinder_x, shape.cylinder_z, shape.top, shape.eyes) = (0, 0, -900, 400, -1638, -819);
        (shape.box_x, shape.box_z) = (300, -200);
        let p = Point { x: 4096, z: 8192, ..Point::default() };
        place(&mut w, &p);
        let s = &w.harry.shape;
        assert_eq!(w.harry.state, 0);
        assert_eq!((s.radius, s.outer_radius, s.top, s.bottom, s.eyes), (1228, 942, -6553, 0, -4505));
        assert_eq!((s.cylinder_x, s.cylinder_z, s.box_x, s.box_z), (0, 0, 0, 0));
    }

    /// The point's paper map: 24 stores 0, 0 leaves the save's as it is, any other number is stored
    /// (translation places.rs:36-42).
    #[test]
    fn paper_map_by_the_point() {
        let mut w = world(map0_s00());
        w.save.paper_map = 3;
        place(&mut w, &Point { paper_map: 0, ..Point::default() });
        assert_eq!(w.save.paper_map, 3);
        place(&mut w, &Point { paper_map: 24, ..Point::default() });
        assert_eq!(w.save.paper_map, 0);
        place(&mut w, &Point { paper_map: 5, ..Point::default() });
        assert_eq!(w.save.paper_map, 5);
    }

    /// A point with param_1 2 or more puts him 0.4 further along its heading (a quarter turn: +x); with param_1 1 he
    /// stands at the point itself.
    #[test]
    fn placed_a_step_forward() {
        let mut w = world(map0_s00());
        let p = Point { x: 4096, z: 8192, heading: 64, param_1: 2, ..Point::default() };
        place(&mut w, &p);
        assert_eq!((w.harry.position, w.harry.rotation[1]), ([4096 + 1638, 0, 8192], 1024));
        let p = Point { heading: 192, param_1: 1, ..Point::default() };
        place(&mut w, &p);
        assert_eq!((w.harry.position, w.harry.rotation[1], w.camera.orbit_heading), ([0, 0, 0], 3072, 3072));
    }
}
