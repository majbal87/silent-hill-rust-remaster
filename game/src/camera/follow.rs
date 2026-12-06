// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The camera's gathering from World (decisions CAMIN (b), CAMOUT): what it follows (Harry), the characters it may see
//! and the frame's inputs, handed to the camera's frame and start; the view given the camera's system after each; and
//! the camera handed over each step (`hand_over`) from the view.
//!
//! Facts: the translation's camera/game.rs:22-50 (the start), :111-166 (the follow: the ground and head, Harry's head
//! point), camera/update.rs:82-84, :269-291, :334-377 (the view button, the reversed view, switch 32, the aimed one),
//! world/enter.rs:304, :322-323, :506, :530 and core/game_states.rs:142 (where each is called).

use engine::Services;

use super::{Inputs, Sighted, Subject};
use crate::maths::{self, Transform, Vector};
use crate::physics::{Physics, Space};
use crate::play::SESSION_FLAG_5;
use crate::{World, chars};

/// Harry's head bone.
const HEAD_BONE: usize = 2;

/// The view action in the options' controls.
const VIEW: usize = 7;

/// While a map is entered: the ground taken as 2 metres up, the head 1.9 metres above Harry.
const ENTERING_GROUND: i32 = -8192;
const ENTERING_HEAD_UP: i32 = 7782;

/// The camera follows Harry, once a frame (game_states.rs:142): the ground under him from the collision, his head
/// point from his head bone.
pub fn follow_harry(w: &mut World, s: &mut Services<'_>) {
    follow(w, s, false);
}

/// The camera follows Harry while a map is entered (enter.rs:530): the ground 2 metres up, his head 1.9 metres above
/// him.
pub fn follow_harry_entering(w: &mut World, s: &mut Services<'_>) {
    follow(w, s, true);
}

/// The camera started in the running map behind Harry (enter.rs:322-323, :506): its roads and kind from the map's
/// record, the camera tables, the session's switches (the camera rail read and cleared), the logical screen's height as
/// the projection; the view given that distance and the camera's system.
pub fn start_harry_in_map(w: &mut World, _s: &mut Services<'_>) {
    let height = w.view.screen.height as i32;
    let data = &*w.data;
    let map = data.maps.map(&w.map.name);
    let roads = map.map_or(&[][..], |m| m.camera_roads.as_slice());
    let kind = map.map_or(0, |m| m.kind);
    w.camera.start_in_map(data, roads, kind, &data.tables3d.camera, w.harry.position, &mut w.play.session_flags, height);
    w.view.distance = height;
    w.view.set_camera(w.camera.view);
}

/// The camera put behind Harry, warped there (enter.rs:304), the camera rail read and cleared.
pub fn warp_behind_harry(w: &mut World, _s: &mut Services<'_>) {
    w.camera.warp_behind(&w.data, w.harry.position, &mut w.play.session_flags);
}

/// The follow (game.rs:111-148): the subject and the sighted characters from World, the camera's frame run inside the
/// collision space that reads Harry's ground first (not while entering) and gives the camera the ground under the
/// nearest anchored enemy; each death time handed back to its character; the view given the camera's system.
///
/// While the camera is on, its frame first gives the view its projection distance (the projection set from the camera's
/// own value at the start of each of its frames, after its on check; Version 1 the same:
/// reference/v1/native/src/camera/update.rs:45-49, the setters reference/v1/native/src/camera/system.rs:134-151), so
/// what an event or the cutscene borders set as the camera's projection is the projection the frame's 3D is handed over with from this frame on.
fn follow(w: &mut World, _s: &mut Services<'_>, entering: bool) {
    if w.camera.active {
        w.view.distance = w.camera.projection as i32;
    }
    let mut subject = subject(w, entering);
    let (places, mut sighted) = sighted(w);
    let inputs = inputs(w);
    let (x, z) = (w.harry.position[0], w.harry.position[2]);
    let mut camera = std::mem::take(&mut w.camera);
    chars::with_space(w, |physics, space, _| {
        if !entering {
            subject.ground = physics.ground_at(space, x, z).height;
        }
        camera.frame(space.data, &subject, &mut sighted, &inputs, &mut |x, z| ground(physics, space, x, z));
    });
    w.camera = camera;
    for (place, seen) in places.into_iter().zip(&sighted) {
        w.chars.list[place].death_time = seen.death_time;
    }
    w.view.set_camera(w.camera.view);
}

/// The camera handed over from the view: its world system (the camera's turn and place), the game's projection
/// distance (lines of the logical screen) and the logical screen, and whether it cut this step (the game warped it).
/// The view's picture aspect (world to view's 3822/4096 on y, the console's tall pixels) is the renderer's to apply.
pub fn hand_over(w: &World, scene: &mut engine::scene::Frame) {
    let v = &w.view;
    scene.camera = engine::scene::Camera {
        world: engine::scene::Transform::from_256ths(v.camera_world.rotation, v.camera_world.translation),
        distance: v.distance as f32,
        screen: [v.screen.width as f32, v.screen.height as f32],
        cut: w.camera.cut,
    };
}

/// The ground's kind and height at (`x`, `z`), as the collision gives them.
fn ground(physics: &mut Physics, space: &Space<'_>, x: i32, z: i32) -> (i8, i32) {
    let surface = physics.ground_at(space, x, z);
    (surface.kind, surface.height)
}

/// Harry as the camera's subject: his position, move speed, heading, turning speed and facing, his head bone's world
/// system and his animation's status; entering, the ground 2 metres up and the head 1.9 metres above him, else his
/// head point from his head bone (the ground filled from the collision by the follow).
fn subject(w: &mut World, entering: bool) -> Subject {
    let head_bone = w.harry.bones.world(HEAD_BONE);
    let h = &w.harry;
    let (ground, head) = if entering {
        (ENTERING_GROUND, [h.position[0], h.position[1].wrapping_sub(ENTERING_HEAD_UP), h.position[2]])
    } else {
        (0, head_point(&head_bone))
    };
    Subject {
        position: h.position,
        move_speed: h.move_speed,
        heading: h.heading as i32,
        turn_speed: h.rotation_speed[1],
        facing: h.rotation[1],
        head,
        ground,
        head_bone,
        anim_status: h.anim.status as i32,
    }
}

/// Harry's head point from his head bone's world system (game.rs:150-166): 0.1 metres (1/256 metre) up the bone, then
/// in world units 0.3 metres up again.
fn head_point(bone: &Transform) -> Vector {
    let offset = maths::rotate(&bone.rotation, [0, -25, 0]);
    let t = bone.translation;
    [
        offset[0].wrapping_add(t[0]) << 4,
        (offset[1].wrapping_add(t[1]) << 4).wrapping_add(-1228),
        offset[2].wrapping_add(t[2]) << 4,
    ]
}

/// The characters the camera may see, each place with a character in its list order (a free place the camera leaves),
/// with their places in `w.chars` for the death times handed back.
fn sighted(w: &World) -> (Vec<usize>, Vec<Sighted>) {
    let aiming = w.harry.aiming > 0;
    w.chars
        .list
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind != chars::NONE)
        .map(|(place, c)| {
            let seen = Sighted {
                id: c.id,
                kind: c.kind,
                health: c.health,
                hidden: c.flags & chars::HIDDEN != 0,
                still: c.flags & chars::HOLDING_STILL != 0,
                x: c.position[0],
                y: c.position[1],
                z: c.position[2],
                death_time: c.death_time,
                aimed_at: aiming && w.harry.target == Some(c.id),
            };
            (place, seen)
        })
        .unzip()
}

/// The frame's inputs: switch 32 (enemies ignored), the time step, the view button held on the first controller, the
/// reversed-view and from-the-eyes options, the logical screen's size.
fn inputs(w: &World) -> Inputs {
    Inputs {
        enemies_ignored: w.play.session_flags & SESSION_FLAG_5 != 0,
        delta_time: w.clock.delta_time,
        view_held: w.input.pads.first().is_some_and(|p| p.held.any(w.options.controls[VIEW])),
        view_reversed: w.options.view_reversed,
        self_view: w.options.self_view,
        screen: w.view.screen,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::camera::tests::tables;
    use crate::chars::Character;
    use crate::chars::testing::{data, folder, load_chunk, with_services, world};
    use crate::play::SESSION_CAMERA_RAIL;
    use crate::{FIRST_SCREEN, GameData};

    /// The test data with the camera tables.
    fn camera_data() -> GameData {
        let mut d = data();
        d.tables3d.camera = tables();
        d
    }

    /// Harry's bones up to his head, the head bone's world system `head`.
    fn head_bone(w: &mut World, head: Transform) {
        w.harry.bones.fit(3);
        w.harry.bones.list[2].local = head;
    }

    /// The head point: the bone's move plus its turned 25/256-metre step up, in world units, 0.3 metres up again.
    #[test]
    fn head_point_from_the_bone() {
        let plain = Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [100, -200, 300] };
        assert_eq!(head_point(&plain), [1600, (-225 << 4) - 1228, 4800]);
        // A quarter turn about x: the step up turned to -z.
        let turned = Transform { rotation: [[4096, 0, 0], [0, 0, -4096], [0, 4096, 0]], translation: [100, -200, 300] };
        assert_eq!(head_point(&turned), [1600, (-200 << 4) - 1228, 275 << 4]);
    }

    /// The subject from Harry: his values, his head bone and animation status; entering, the ground -8192 and the head
    /// 7782 above him; else the head point from the bone.
    #[test]
    fn subject_from_harry() {
        let mut w = world(camera_data());
        let bone = Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [10, -20, 30] };
        head_bone(&mut w, bone);
        w.harry.position = [4096, -100, 8192];
        (w.harry.move_speed, w.harry.heading, w.harry.rotation_speed, w.harry.rotation) = (5000, 300, [0, 77, 0], [0, 512, 0]);
        w.harry.anim.status = 41;
        let s = subject(&mut w, true);
        assert_eq!((s.position, s.move_speed, s.heading, s.turn_speed, s.facing), ([4096, -100, 8192], 5000, 300, 77, 512));
        assert_eq!((s.ground, s.head), (-8192, [4096, -100 - 7782, 8192]));
        assert_eq!((s.head_bone, s.anim_status), (bone, 41));
        let s = subject(&mut w, false);
        assert_eq!(s.head, head_point(&bone));
        assert_eq!((s.head_bone, s.anim_status), (bone, 41));
    }

    /// The sighted list: each character with its values, the free places left; the aimed one only while Harry aims.
    #[test]
    fn sighted_from_the_characters() {
        let mut w = world(camera_data());
        let enemy = Character { id: 7, kind: 5, health: 100, flags: chars::HIDDEN | chars::HOLDING_STILL, position: [1, 2, 3], death_time: 9, ..Character::default() };
        w.chars.list = vec![Character::default(), enemy];
        w.harry.target = Some(7);
        let (places, list) = sighted(&w);
        assert_eq!(places, [1]);
        let seen = Sighted { id: 7, kind: 5, health: 100, hidden: true, still: true, x: 1, y: 2, z: 3, death_time: 9, aimed_at: false };
        assert_eq!(list, [seen]);
        w.harry.aiming = 1;
        assert!(sighted(&w).1[0].aimed_at);
        w.harry.target = Some(8);
        assert!(!sighted(&w).1[0].aimed_at);
    }

    /// The inputs: switch 32, the time step, the view button held (by the options' controls), the options, the screen.
    #[test]
    fn inputs_from_world() {
        let mut w = world(camera_data());
        w.play.session_flags = SESSION_FLAG_5;
        w.options.controls[VIEW].0 = 8;
        w.input.pads = vec![Default::default()];
        w.input.pads[0].held.0 = 8;
        (w.options.view_reversed, w.options.self_view) = (true, true);
        let i = inputs(&w);
        assert_eq!(i, Inputs { enemies_ignored: true, delta_time: 136, view_held: true, view_reversed: true, self_view: true, screen: FIRST_SCREEN });
        w.play.session_flags = 0;
        w.input.pads[0].held.0 = 1;
        let i = inputs(&w);
        assert!(!i.enemies_ignored && !i.view_held);
    }

    /// The start: on the map's record (no roads: the no-roads road), the camera rail read and cleared, the view's
    /// distance the screen's height and its camera the camera's system; the warp clears the rail too.
    #[test]
    fn start_and_warp() {
        let mut w = world(camera_data());
        w.harry.position = [4096, 0, 8192];
        w.play.session_flags = SESSION_CAMERA_RAIL | 8;
        with_services(Path::new("/nonexistent"), |s| start_harry_in_map(&mut w, s));
        assert_eq!(w.play.session_flags, 8);
        assert!(w.camera.active && w.camera.start_through_door);
        assert_eq!(w.camera.position, [4096, -6963, 8192 - 6144]);
        assert_eq!((w.camera.projection, w.view.distance), (224, 224));
        assert_eq!(w.view.camera_world, w.camera.view);
        w.play.session_flags = SESSION_CAMERA_RAIL;
        w.harry.position = [0; 3];
        with_services(Path::new("/nonexistent"), |s| warp_behind_harry(&mut w, s));
        assert_eq!(w.play.session_flags, 0);
        assert_eq!(w.camera.position, [0, -6963, -6144]);
    }

    /// A frame over the test chunk (ground a metre up at Harry's place): the subject's ground from the collision and its
    /// head from the head bone; a dead character's death time counted and written back, a living one's 0; the nearest
    /// enemy found, none with switch 32; the view's camera the camera's system. Entering, the ground is 2 metres up.
    #[test]
    fn a_frame_over_the_chunk() {
        let dir = folder("camera-follow");
        let mut w = world(camera_data());
        with_services(&dir, |s| load_chunk(&mut w, s, &dir));
        let at = w.harry.position;
        let bone = Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [at[0] >> 4, -400, at[2] >> 4] };
        head_bone(&mut w, bone);
        let near = [at[0] + 4096, at[1], at[2] + 4096];
        w.chars.list = vec![
            Character { id: 3, kind: 5, health: 0, death_time: 100, position: near, ..Character::default() },
            Character { id: 4, kind: 5, health: 50, death_time: 100, position: [near[0] + 4096, near[1], near[2]], ..Character::default() },
        ];
        with_services(&dir, |s| {
            start_harry_in_map(&mut w, s);
            follow_harry(&mut w, s);
        });
        assert_eq!(w.camera.subject_ground, -4096);
        assert_eq!(w.camera.subject_head, head_point(&bone));
        assert_eq!((w.chars.list[0].death_time, w.chars.list[1].death_time), (236, 0));
        assert_eq!(w.camera.nearest_enemy, Some(3));
        assert_eq!(w.view.camera_world, w.camera.view);
        assert_ne!(w.camera.view, Transform::default());
        // The camera's projection (an event's, the borders') given to the view by its frame, and handed over with the
        // camera; none while the camera is off.
        w.camera.set_projection(153);
        with_services(&dir, |s| follow_harry(&mut w, s));
        let mut scene = engine::scene::Frame::default();
        hand_over(&w, &mut scene);
        assert_eq!((w.view.distance, scene.camera.distance, scene.camera.screen), (153, 153.0, [320.0, 224.0]));
        let t = w.view.camera_world.translation;
        assert_eq!(scene.camera.world.translation, [t[0] as f32 / 256.0, t[1] as f32 / 256.0, t[2] as f32 / 256.0]);
        w.camera.active = false;
        w.camera.set_projection(300);
        with_services(&dir, |s| follow_harry(&mut w, s));
        assert_eq!(w.view.distance, 153);
        w.camera.active = true;
        w.play.session_flags = SESSION_FLAG_5;
        with_services(&dir, |s| follow_harry_entering(&mut w, s));
        assert_eq!(w.camera.nearest_enemy, None);
        assert_eq!((w.camera.subject_ground, w.camera.subject_head), (-8192, [at[0], at[1] - 7782, at[2]]));
        // Counted on each frame the camera ran (the projection frame among them; not the one it was off).
        assert_eq!(w.chars.list[0].death_time, 508);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The ground the camera asks under an anchored enemy: over the chunk, its kind (grass, 3) and height a metre up
    /// (the anchor then the ground's height); over no chunk, kind 0 (the anchor then the enemy's own height) and 8
    /// metres down.
    #[test]
    fn ground_for_the_anchor() {
        let dir = folder("camera-follow-ground");
        let mut w = world(camera_data());
        with_services(&dir, |s| load_chunk(&mut w, s, &dir));
        let at = w.harry.position;
        let over = chars::with_space(&mut w, |physics, space, _| ground(physics, space, at[0], at[2]));
        assert_eq!(over, (3, -4096));
        let none = chars::with_space(&mut w, |physics, space, _| ground(physics, space, at[0] + 40 * 4096, at[2]));
        assert_eq!(none, (0, 8 * 4096));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
