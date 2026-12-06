// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map2_s02: Central Silent Hill's streets, walked three times in the story (from the bridge to the hospital,
//! out of the hospital to the antique shop, and after the Floatstinger as the town changes).
//!
//! Its own rules: the Antique shop key used on the shop's door; five pick-ups lying about; the town changing (the
//! picture white at once and fading back over 4 seconds, the game saved after) and its ambience started with the game
//! held still, and again as the place's characters spawn once the town has changed. Each frame: the objects' collision
//! or its alternative in one chunk, the fade's speed growing in one chunk until the ambience is back, the flashlight
//! off in another, a sound heard twice near the passage at (-96, -89) m, and the pick-ups drawn by chunk.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map2_s02.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the pick-ups' places and the sound's place).
//!
//! The file's table of event functions, by their place in it:
//!     0: a jammed door (the shared rule)
//!     1: a locked door (the shared rule)
//!     2: the Antique shop key used
//!     3: a pick-up taken
//!     4: the town changes
//!     5: the town's ambience starts

use engine::Services;

use crate::events::{self, CommonPickup, FADE_BLACK, FADE_START, FADE_WHITE};
use crate::maps::doors::{self, KeyUse};
use crate::maps::objects::{self, LyingPickup};
use crate::maps::pickups::{self, Pickup};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::script::{clear_flag, flag, q12, set_flag};
use crate::maps::shared::{self, Script};
use crate::maps::{MapState, distance_q6, harry_in_chunk};
use crate::maths::Vector;
use crate::physics::{FLAG_OBJECTS, FLAG_OBJECTS_ALT};
use crate::sound::{self, requests};
use crate::{World, chars, fade, harry, map, saves};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The Antique shop open; the pick-ups taken (three health drinks, two boxes of handgun bullets); the town changed, its
/// ambience started again as the place's characters spawn, the ambience started; the sound near the passage heard; the
/// alternative objects' collision on in chunk (-3, -2) (also read by map4_s02 and map4_s05); the Antique shop's sign
/// marked on the fog world's map, and on the other world's.
const SHOP_OPEN: i32 = 190;
const DRINK_0_TAKEN: i32 = 669;
const DRINK_1_TAKEN: i32 = 670;
const BULLETS_0_TAKEN: i32 = 671;
const BULLETS_1_TAKEN: i32 = 672;
const DRINK_2_TAKEN: i32 = 673;
const TOWN_CHANGED: i32 = 191;
const AMBIENCE_AGAIN: i32 = 194;
const AMBIENCE_STARTED: i32 = 189;
const SOUND_HEARD: i32 = 192;
const ALT_COLLISION: i32 = 346;
const FOG_SHOP_SIGN_MARK: i32 = 944;
const OTHER_SHOP_SIGN_MARK: i32 = 978;

// ---- The code's own values, read from the place's file --------------------------------------------------------------

/// The Antique shop key, used at the shop's door: "Used the Antique shop key.", the shop open.
const SHOP_KEY: KeyUse = KeyUse { key: 76, message: 15, flags: &[SHOP_OPEN] };

/// The hum cut as the town changes; the sound near the passage, at 196 of 255, where it plays (the file's place) and
/// the time to its second play.
const HUM: i32 = 1522;
const NEAR_SOUND: i32 = 1492;
const NEAR_SOUND_LOUDNESS: i32 = 196;
const NEAR_SOUND_PLACE: Vector = [-409600, -4915, -442368];
const NEAR_SOUND_AGAIN: i32 = q12(0.3);

/// The fade's top speed while it grows as Harry walks on after the town changes.
const FADE_TOP_SPEED: i32 = q12(3.0);

/// Every collision trigger flag.
const ALL_TRIGGERS: i32 = 0xFFFF;

/// The common pick-ups' models, in the game's order.
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];
const DRINK: usize = 1;
const BULLETS: usize = 3;

/// The pick-ups lying about, by map point (41-45); another point is a first aid kit with no flag.
const PICKUPS: [Pickup; 5] = [
    Pickup { point: 41, kind: CommonPickup::HealthDrink, flag: DRINK_0_TAKEN },
    Pickup { point: 42, kind: CommonPickup::HealthDrink, flag: DRINK_1_TAKEN },
    Pickup { point: 43, kind: CommonPickup::HandgunBullets, flag: BULLETS_0_TAKEN },
    Pickup { point: 44, kind: CommonPickup::HandgunBullets, flag: BULLETS_1_TAKEN },
    Pickup { point: 45, kind: CommonPickup::HealthDrink, flag: DRINK_2_TAKEN },
];

/// The same pick-ups lying on the ground: their chunks, flags, models, and their places and turns from the file.
const GROUND_PICKUPS: [LyingPickup; 5] = [
    LyingPickup { x: (1, -1, 0, 0), z: (1, -2, -1, -2), taken: DRINK_0_TAKEN, model: DRINK, at: [-78659, -4096, -285491], turn: [0, 0, 0] },
    LyingPickup { x: (1, -1, 0, 0), z: (1, -3, -1, -3), taken: DRINK_1_TAKEN, model: DRINK, at: [-40259, -614, -424009], turn: [0, 0, 0] },
    LyingPickup { x: (1, -1, 0, 0), z: (1, -3, -1, -3), taken: BULLETS_0_TAKEN, model: BULLETS, at: [-59441, -614, -399011], turn: [0, 227, 0] },
    LyingPickup { x: (1, -4, -1, -4), z: (1, -1, 0, 0), taken: BULLETS_1_TAKEN, model: BULLETS, at: [-595886, 5857, -63488], turn: [0, 796, 0] },
    LyingPickup { x: (1, -5, -1, -5), z: (0, 0, -1, 1), taken: DRINK_2_TAKEN, model: DRINK, at: [-800358, -5345, 48742], turn: [0, 170, 0] },
];

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (2, chars::Update::AirScreamer),
    (3, chars::Update::AirScreamer),
    (4, chars::Update::Groaner),
    (5, chars::Update::Groaner),
    (12, chars::Update::Romper),
];

// ---- The place's state ----------------------------------------------------------------------------------------------

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The common pick-ups' models, named as the place is entered.
    pub common_models: [usize; 6],
    /// The time left to the sound's second play near the passage (4096ths of a second; 0: not counting).
    pub near_sound_time: i16,
}

/// The place's name.
pub const NAME: &str = "map2_s02";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    spawn: Some(restart_ambience as Hook),
    event: Some(event),
    waits_for_loads: Some(shared::waits_for_loads),
    resume: Some(shared::resume),
    characters: CHARACTERS,
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map2S02(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map2S02(_)) {
        w.maps = MapState::Map2S02(Box::default());
    }
    match &mut w.maps {
        MapState::Map2S02(state) => state,
        _ => unreachable!(),
    }
}

// ---- Events ---------------------------------------------------------------------------------------------------------

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => doors::use_key(w, s, &SHOP_KEY),
        3 => pickups::take_pickup(w, s, &PICKUPS),
        4 => town_changes(w, s),
        5 => start_town_ambience(w, s),
        _ => {}
    }
}

/// The town changing: Harry stops, the picture goes white at once (from white, the fade's speed reset) and the hum is
/// cut; the picture fades back from white at a quarter a second while 1.2 seconds pass; then Harry is free, the town
/// changed, the flashlight off, and the game saves itself.
fn town_changes(w: &mut World, s: &mut Services<'_>) {
    let at = w.states.play_steps[0];
    match at {
        0 => {
            harry::freeze(w, s);
            fade::white_at_once(w);
            requests::stop(w, s, HUM);
            crate::next_play_step(w);
        }
        1 | 2 => {
            if at == 1 {
                events::screen_fade(w, FADE_START, false, FADE_WHITE, q12(0.25), false);
                crate::next_play_step(w);
            }
            events::wait(w, q12(1.2), false);
        }
        _ => {
            shared::back_to_play(w, s, 0);
            set_flag(w, TOWN_CHANGED);
            w.environment.flashlight_off(&mut w.save.item_toggles);
            saves::autosave(w);
        }
    }
}

/// The town's ambience started with the game held still (no time passes): Harry stops, the fade's speed is reset, the
/// ambience starts (waiting while the sound is busy or files are coming); then Harry is free, the ambience started, and
/// the picture fades in.
fn start_town_ambience(w: &mut World, s: &mut Services<'_>) {
    w.clock.delta_time = 0;
    let at = w.states.play_steps[0];
    if at == 0 {
        harry::freeze(w, s);
        fade::fade_in_default_speed(w);
        crate::next_play_step(w);
    }
    if at <= 1 {
        if sound::ambience::start(w, s) != 0 {
            return;
        }
        crate::next_play_step(w);
    }
    shared::back_to_play(w, s, 0);
    set_flag(w, AMBIENCE_STARTED);
    events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
}

/// As the place's characters spawn, once the town has changed: its ambience starts again (once).
fn restart_ambience(w: &mut World, s: &mut Services<'_>) {
    if flag(w, TOWN_CHANGED) && !flag(w, AMBIENCE_AGAIN) {
        set_flag(w, AMBIENCE_AGAIN);
        sound::ambience::start(w, s);
    }
}

// ---- World objects --------------------------------------------------------------------------------------------------

/// The place's objects: the Antique shop's sign marked on the fog world's map marks it on the other world's too; the
/// sound near the passage not counting; 2 enemies out at once on easy, 3 on normal, 4 on hard; the common pick-ups'
/// models.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    if flag(w, FOG_SHOP_SIGN_MARK) {
        set_flag(w, OTHER_SHOP_SIGN_MARK);
    }
    w.chars.limit = match w.save.difficulty {
        -1 => 2,
        0 => 3,
        _ => 4,
    };
    let common_models = COMMON_MODELS.map(|name| map::set_model_name(w, name));
    let state = st(w);
    state.near_sound_time = 0;
    state.common_models = common_models;
}

/// Each frame, every trigger cleared, then by the 40 m chunk Harry is in: in chunk (-3, -2) the alternative objects'
/// collision while flag 346 is set (cleared once Harry is south of z -68 m), else the objects'; once the town has
/// changed and until its ambience is back, in chunk (-3, 3) past x -116 m and below the ground, a fade's speed grows by
/// the frame's time (to at most 3); in chunk (-6, 3) the flashlight off; near (-96, -89) m (within 4 m, in chunk
/// (-3, -3)) the sound plays, and again 0.3 seconds later (then heard); the pick-ups not taken.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let [x, y, z] = w.harry.position;
    w.map.physics.clear_flag_bits(ALL_TRIGGERS);
    if harry_in_chunk(x, -3) && harry_in_chunk(z, -2) {
        if flag(w, ALT_COLLISION) {
            w.map.physics.set_flag_bits(FLAG_OBJECTS_ALT);
            if z < q12(-68.0) {
                clear_flag(w, ALT_COLLISION);
            }
        } else {
            w.map.physics.set_flag_bits(FLAG_OBJECTS);
        }
    }
    if flag(w, TOWN_CHANGED)
        && !flag(w, AMBIENCE_AGAIN)
        && harry_in_chunk(x, -3)
        && harry_in_chunk(z, 3)
        && x > q12(-116.0)
        && y > 0
        && w.fade.speed > 0
    {
        w.fade.speed = w.fade.speed.wrapping_add(w.clock.delta_time).min(FADE_TOP_SPEED);
    }
    if harry_in_chunk(x, -6) && harry_in_chunk(z, 3) {
        w.environment.flashlight_off(&mut w.save.item_toggles);
    }
    if !flag(w, SOUND_HEARD) {
        if harry_in_chunk(x, -3)
            && harry_in_chunk(z, -3)
            && st(w).near_sound_time == 0
            && distance_q6(x.wrapping_add(q12(96.0)), z.wrapping_add(q12(89.0))) < q12(4.0)
        {
            requests::play_at(w, s, NEAR_SOUND, NEAR_SOUND_PLACE, NEAR_SOUND_LOUDNESS, requests::ANY_DISTANCE);
            st(w).near_sound_time = NEAR_SOUND_AGAIN as i16;
        }
        if st(w).near_sound_time > 0 {
            let dt = w.clock.delta_time as i16;
            let state = st(w);
            state.near_sound_time = state.near_sound_time.wrapping_sub(dt);
            if state.near_sound_time < 0 {
                set_flag(w, SOUND_HEARD);
                requests::play_at(w, s, NEAR_SOUND, NEAR_SOUND_PLACE, NEAR_SOUND_LOUDNESS, requests::ANY_DISTANCE);
            }
        }
    }
    let common = st(w).common_models;
    objects::show_pickups(w, &common, &GROUND_PICKUPS);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::records::maps::Map;

    fn street_world() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        w.save.story_flags = vec![false; 1024];
        crate::maps::start_state(&mut w);
        w
    }

    /// The enemies' limit by difficulty: 2 on easy, 3 on normal, 4 on hard.
    #[test]
    fn limit_by_difficulty() {
        with_services(Path::new("/nonexistent"), |s| {
            for (difficulty, limit) in [(-1, 2), (0, 3), (1, 4)] {
                let mut w = street_world();
                w.save.difficulty = difficulty;
                init_world_objects(&mut w, s);
                assert_eq!(w.chars.limit, limit);
            }
        });
    }

    /// The shop's sign marked on the fog world's map marks it on the other world's.
    #[test]
    fn the_shop_sign_marked_on_both_maps() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = street_world();
            init_world_objects(&mut w, s);
            assert!(!flag(&w, OTHER_SHOP_SIGN_MARK));
            set_flag(&mut w, FOG_SHOP_SIGN_MARK);
            init_world_objects(&mut w, s);
            assert!(flag(&w, OTHER_SHOP_SIGN_MARK));
        });
    }

    /// In chunk (-3, -2) the alternative collision while 346 is set, cleared south of z -68 m; else the objects'.
    #[test]
    fn the_collision_in_chunk_minus_3_minus_2() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = street_world();
            init_world_objects(&mut w, s);
            w.harry.position = [q12(-100.0), 0, q12(-60.0)];
            update_world_objects(&mut w, s);
            assert_eq!(w.map.physics.flags & (FLAG_OBJECTS | FLAG_OBJECTS_ALT), FLAG_OBJECTS);
            set_flag(&mut w, ALT_COLLISION);
            update_world_objects(&mut w, s);
            assert_eq!(w.map.physics.flags & (FLAG_OBJECTS | FLAG_OBJECTS_ALT), FLAG_OBJECTS_ALT);
            assert!(flag(&w, ALT_COLLISION));
            w.harry.position = [q12(-100.0), 0, q12(-70.0)];
            update_world_objects(&mut w, s);
            assert!(!flag(&w, ALT_COLLISION));
            w.harry.position = [q12(10.0), 0, q12(10.0)];
            update_world_objects(&mut w, s);
            assert_eq!(w.map.physics.flags & (FLAG_OBJECTS | FLAG_OBJECTS_ALT), 0);
        });
    }

    /// Near the passage the sound counts 0.3 s to its second play, then is heard and never counts again.
    #[test]
    fn the_sound_near_the_passage() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = street_world();
            init_world_objects(&mut w, s);
            w.harry.position = [q12(-96.0), 0, q12(-90.0)];
            w.clock.delta_time = 136;
            update_world_objects(&mut w, s);
            assert_eq!(st(&mut w).near_sound_time as i32, NEAR_SOUND_AGAIN - 136);
            for _ in 0..8 {
                update_world_objects(&mut w, s);
            }
            assert!(!flag(&w, SOUND_HEARD), "1228 less nine frames of 136 is still more than 0");
            update_world_objects(&mut w, s);
            assert!(flag(&w, SOUND_HEARD));
            assert!(st(&mut w).near_sound_time < 0);
        });
    }

    /// The fade's speed grows by the frame's time to at most 3 in chunk (-3, 3) past x -116 m once the town has changed.
    #[test]
    fn the_fade_speeds_up_after_the_change() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = street_world();
            init_world_objects(&mut w, s);
            set_flag(&mut w, TOWN_CHANGED);
            w.harry.position = [q12(-110.0), 1, q12(100.0)];
            w.fade.speed = q12(0.25);
            w.clock.delta_time = 136;
            update_world_objects(&mut w, s);
            assert_eq!(w.fade.speed, q12(0.25) + 136);
            w.fade.speed = q12(2.99);
            update_world_objects(&mut w, s);
            assert_eq!(w.fade.speed, FADE_TOP_SPEED);
            set_flag(&mut w, AMBIENCE_AGAIN);
            w.fade.speed = q12(1.0);
            update_world_objects(&mut w, s);
            assert_eq!(w.fade.speed, q12(1.0));
        });
    }

    /// The pick-ups' map points: drinks and bullets by their flags, another point a first aid kit with no flag.
    #[test]
    fn the_pickups_by_point() {
        assert_eq!(PICKUPS.iter().map(|p| p.point).collect::<Vec<_>>(), [41, 42, 43, 44, 45]);
        assert!(GROUND_PICKUPS.iter().zip(PICKUPS.iter()).all(|(g, p)| g.taken == p.flag));
    }

    /// The spawn hook starts the ambience again once, after the town has changed.
    #[test]
    fn the_ambience_again_once() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = street_world();
            restart_ambience(&mut w, s);
            assert!(!flag(&w, AMBIENCE_AGAIN));
            set_flag(&mut w, TOWN_CHANGED);
            restart_ambience(&mut w, s);
            assert!(flag(&w, AMBIENCE_AGAIN));
        });
    }
}
