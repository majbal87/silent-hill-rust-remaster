// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The doors' events the places share (facts: Version 2's maps/map2_s00.rs and event/doors.rs, the places' key events):
//! a door that is jammed, locked or unlocked, and a key used on a door. One rule each; a place's event names its door by
//! the map point of its event and its keys by a table of its own (`KeyUse`).

use engine::Services;

use crate::events;
use crate::maths::Vector;
use crate::{World, items};

/// The height a door's sound plays at, 1.2 m up (`-4915`, 4096ths: the game's 1.2 cut as it cuts it).
const DOOR_HEIGHT: i32 = -4915;
/// The sound of a key turned in a door.
const KEY_TURNED: i32 = 1335;

/// A jammed door's event: its sound at the door, "The door is jammed.", Harry stopped.
pub fn jammed(w: &mut World, s: &mut Services<'_>) {
    let door = events::door_jammed(w);
    events::show_message_with_sound(w, s, door.message, door.sound, door.place);
}

/// A locked door's event.
pub fn locked(w: &mut World, s: &mut Services<'_>) {
    let door = events::door_locked(w);
    events::show_message_with_sound(w, s, door.message, door.sound, door.place);
}

/// An unlocked door's event.
pub fn unlocked(w: &mut World, s: &mut Services<'_>) {
    let door = events::door_unlocked(w);
    events::show_message_with_sound(w, s, door.message, door.sound, door.place);
}

/// The running event's door at the height its sound plays at.
pub fn event_door(w: &World) -> Vector {
    let door = w.play.event.map(|e| e.door).unwrap_or_default();
    [door.x, DOOR_HEIGHT, door.z]
}

/// A key a place's door takes: the key, its message, and the story flags its use sets (what the door lets through and
/// the marks it adds to the paper map).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyUse {
    pub key: u8,
    pub message: i32,
    pub flags: &'static [i32],
}

/// A key used on a door: the key gone from Harry's items, its message with the key's sound at the door, the flags set
/// as it plays (the game sets them every frame the event runs, once the first has set them).
pub fn use_key(w: &mut World, s: &mut Services<'_>, key: &KeyUse) {
    let at = event_door(w);
    items::inventory::remove(w, key.key, 1);
    events::show_message_with_sound(w, s, key.message, KEY_TURNED, at);
    for &flag in key.flags {
        w.save.set_story_flag(flag);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::play::{Point, RunningEvent};
    use crate::saves::ItemSlot;
    use crate::saves::record::{INVENTORY_SLOTS, NEW_GAME_SLOTS};
    use crate::{PlayState, items::testing};
    use std::path::Path;

    /// A key's use: the key gone, the flags set, the sound asked at the door 1.2 up; the event ends after its message.
    #[test]
    fn a_key_used() {
        let mut w = world(map0_s00());
        let mut d = (*w.data).clone();
        d.item_sort_keys = testing::sort_keys();
        w.data = std::sync::Arc::new(d);
        w.save.items = vec![ItemSlot::default(); INVENTORY_SLOTS];
        w.save.slots_used = NEW_GAME_SLOTS;
        w.save.items[0] = ItemSlot { item: 65, count: 1, ..ItemSlot::default() };
        w.states.play_state = PlayState::EventCall;
        w.play.event = Some(RunningEvent { door: Point { x: 4096, z: 8192, ..Point::default() }, ..RunningEvent::default() });
        w.sound.requests.recording = true;
        let key = KeyUse { key: 65, message: 31, flags: &[934] };
        with_services(Path::new("/nonexistent"), |s| use_key(&mut w, s, &key));
        assert!(w.save.story_flag(934));
        assert_eq!(testing::held(&w), vec![]);
        assert_eq!(event_door(&w), [4096, -4915, 8192]);
    }
}
