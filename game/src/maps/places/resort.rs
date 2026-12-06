// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What the resort's places (map5_s00 to map5_s03) share beyond the common script steps: the camera cut to, Harry put
//! at a place, the light handed to a scene's track and given back, Harry's and the item in his hand's show and hide,
//! and the common pick-ups' models.
//!
//! Facts: Version 2's maps/map5_s00.rs to map5_s03.rs.

use engine::Services;

use crate::environment::Attachment;
use crate::maps::objects::in_chunk;
use crate::maths::Vector;
use crate::{World, events, items};

/// The common pick-ups' models, in the game's order: first aid kit, health drink, ampoule, bullets, shells, shotgun
/// shells.
pub const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];

/// The save point's model.
pub const SAVE_POINT: &str = "PAD_NEAR";

/// The camera cut to `eye`, looking at `target` (the scenes' `move_camera` and `look_camera` with no limits).
pub fn cut_to(w: &mut World, eye: Vector, target: Vector) {
    events::move_camera(w, None, eye[0], eye[1], eye[2], 0, 0, 0, 0, true);
    events::look_camera(w, None, target[0], target[1], target[2], 0, 0, 0, 0, true);
}

/// Harry put at (`x`, `z`) facing `heading`, his height kept.
pub fn put_harry(w: &mut World, x: i32, z: i32, heading: i16) {
    w.harry.position[0] = x;
    w.harry.position[2] = z;
    w.harry.rotation[1] = heading;
}

/// The light taken off Harry for a scene's track: on no bone, at full strength.
pub fn light_off_harry(w: &mut World) {
    let light = &mut w.environment.attachment;
    light.bone = None;
    light.turn_bone = None;
    light.strength = 4096;
}

/// The light back on Harry's chest at full strength.
pub fn light_on_chest(w: &mut World) {
    w.environment.attachment = Attachment::on_chest();
    w.environment.attachment.strength = 4096;
}

/// The item in Harry's hand hidden or shown.
pub fn show_held_item(w: &mut World, shown: bool) {
    w.items.held.hidden = !shown;
}

/// The handgun's or other cutscene prop's item held (`hold`).
pub fn hold(w: &mut World, item: i32) {
    items::held::hold(&mut w.items, item);
}

/// The last weapon held again.
pub fn hold_last_weapon(w: &mut World) {
    items::held::hold_last_weapon(&mut w.items);
}

/// The flashlight on.
pub fn flashlight_on(w: &mut World) {
    w.environment.flashlight_on(&mut w.save.item_toggles);
}

/// The event's mapped door point's sound place (`at_event_point`).
pub fn event_point(w: &World) -> Vector {
    crate::maps::doors::event_door(w)
}

/// Harry in the chunk given by a `(positive offset, positive chunk, negative offset, negative chunk)` for x and for z.
pub fn in_chunks(w: &World, x: (i32, i32, i32, i32), z: (i32, i32, i32, i32)) -> bool {
    let [hx, _, hz] = w.harry.position;
    in_chunk(hx, x.0, x.1, x.2, x.3) && in_chunk(hz, z.0, z.1, z.2, z.3)
}

/// Harry in chunk `chunk` along a coordinate (`harry_in_chunk`).
pub fn in_x(w: &World, chunk: i32) -> bool {
    crate::maps::harry_in_chunk(w.harry.position[0], chunk)
}

/// As `in_x` along z.
pub fn in_z(w: &World, chunk: i32) -> bool {
    crate::maps::harry_in_chunk(w.harry.position[2], chunk)
}

/// The common models named, their numbers.
pub fn name_common(w: &mut World) -> [usize; 6] {
    COMMON_MODELS.map(|name| crate::map::set_model_name(w, name))
}

/// The music keeps to its pause this frame.
pub fn pause_music(w: &mut World) {
    w.sound.requests.music_flags |= crate::play::MUSIC_PAUSE;
}

/// A sound played at `at` at half loudness.
pub fn sound_at(w: &mut World, s: &mut Services<'_>, sound: i32, at: Vector) {
    crate::sound::requests::play_at(w, s, sound, at, 128, 0);
}

/// Ensures the place's state, made if missing (each place's accessor shape).
#[macro_export]
macro_rules! place_state {
    ($variant:ident) => {
        fn st(w: &mut World) -> &mut State {
            if !matches!(w.maps, MapState::$variant(_)) {
                w.maps = MapState::$variant(Box::default());
            }
            match &mut w.maps {
                MapState::$variant(state) => state,
                _ => unreachable!(),
            }
        }

        fn start_map_state() -> MapState {
            MapState::$variant(Box::default())
        }
    };
}
