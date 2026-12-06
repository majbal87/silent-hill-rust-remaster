// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The doors' events every map shares (translation event/doors.rs): the door's sound at the running event's map
//! point, 1.2 up, and its message ("jammed", "locked", "unlocked"). What a door event shows: the map's message showing
//! it plays them (with Harry stopped).

use crate::World;
use crate::maths::Vector;

/// The map messages and the sounds: jammed, locked, unlocked; another lock's sound.
const JAMMED: (i32, i32) = (11, 1334);
const LOCKED: (i32, i32) = (12, 1344);
const UNLOCKED: (i32, i32) = (13, 1342);
const OTHER_LOCK: i32 = 1349;

/// A door's message: the map message, the sound and where it sounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DoorMessage {
    pub message: i32,
    pub sound: i32,
    pub place: Vector,
}

/// The message `(message, sound)` at the running event's map point, 1.2 up.
fn door(w: &World, (message, sound): (i32, i32)) -> DoorMessage {
    let door = w.play.event.map(|e| e.door).unwrap_or_default();
    DoorMessage { message, sound, place: [door.x, -4915, door.z] }
}

/// A jammed door.
pub fn door_jammed(w: &World) -> DoorMessage {
    door(w, JAMMED)
}

/// A locked door. Some maps' doors sound another lock (map1_s02's map point 27, map2_s00's 57 and 58); map3_s02 shows
/// its own "It's locked." (its message 16).
pub fn door_locked(w: &World) -> DoorMessage {
    let point = w.play.event.map_or(0, |e| e.map_point as i32);
    let chosen = match w.map.name.as_str() {
        "map1_s02" if point == 27 => (LOCKED.0, OTHER_LOCK),
        "map2_s00" if point == 57 || point == 58 => (LOCKED.0, OTHER_LOCK),
        "map3_s02" => (16, LOCKED.1),
        _ => LOCKED,
    };
    door(w, chosen)
}

/// A door unlocked.
pub fn door_unlocked(w: &World) -> DoorMessage {
    door(w, UNLOCKED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::testing::{map0_s00, world};
    use crate::play::{Point, RunningEvent};

    /// The sound at the event's door point, 1.2 up; map2_s00's point 57 sounds the other lock.
    #[test]
    fn door_messages() {
        let mut w = world(map0_s00());
        let door = Point { x: 4096, z: -8192, ..Point::default() };
        w.play.event = Some(RunningEvent { map_point: 57, door, ..RunningEvent::default() });
        assert_eq!(door_jammed(&w), DoorMessage { message: 11, sound: 1334, place: [4096, -4915, -8192] });
        assert_eq!((door_locked(&w).message, door_locked(&w).sound), (12, 1344));
        w.map.name = "map2_s00".into();
        assert_eq!((door_locked(&w).message, door_locked(&w).sound), (12, 1349));
        w.map.name = "map3_s02".into();
        assert_eq!((door_locked(&w).message, door_locked(&w).sound), (16, 1344));
        assert_eq!((door_unlocked(&w).message, door_unlocked(&w).sound), (13, 1342));
    }
}
