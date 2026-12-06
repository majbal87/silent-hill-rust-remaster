// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map3_s05: the other hospital, the fire, the director's office.
//!
//! The vines over a grate: under the grate a hallway shows; lit with the lighter they won't burn; the Disinfecting alcohol
//! poured on them soaks in; then the lighter sets them on fire: the fire grows and lights the room, dies down, and the
//! vines are gone. A cabinet pushed aside (it slides with a scraping sound), a running generator (the pad rumbles),
//! Alessa's picture, a cutscene where Harry finds that someone has been here, the pick-ups and the Basement storeroom key
//! used.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map3_s05.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the common pick-ups' places, the sounds' places).
//!
//! The file's table of event functions, by their place in it:
//!     0: map3_s05::jammed_door
//!     1: map1_s01::door_locked
//!     2: map3_s05::take_common_pickup
//!     3: map3_s05::use_storeroom_key
//!     4: map3_s05::look_at_grate
//!     5: map3_s05::light_dry_vines
//!     6: map3_s05::pour_alcohol_on_vines
//!     7: map3_s05::look_at_soaked_vines
//!     8: map3_s05::burn_vines
//!     9: map3_s05::take_video_tape
//!     10: map3_s05::look_at_alessa_picture
//!     11: map3_s05::take_examination_key
//!     12: map3_s05::alessa_cutscene
//!     13: map3_s05::push_cabinet
//!     14: map3_s05::take_hammer
//!     15: map3_s05::running_generator
//!     16: elevator::elevator

use engine::Services;

use crate::effects::fire;
use crate::effects::slots::Slot;
use crate::environment::{self, Transition};
use crate::events::{
    self, AnimCommand, BORDERS_SHOWN, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START, ItemCommand,
    PictureCommand, Walker,
};
use crate::maps::doors::{self, KeyUse};
use crate::maps::elevator;
use crate::maps::pickups::{self, BEND_DOWN, Pickup, STAND_UP};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::objects::{self, LyingPickup};
use crate::maps::shared::{self, Script, back_to_play, deg, flag, next_step, q8, q12, say, script, set_step, step};
use crate::maps::{MapState, clear_story_flag};
use crate::maths::{self, Vector};
use crate::physics::{self, FLAG_OBJECTS, FLAG_OBJECTS_ALT};
use crate::sound::requests;
use crate::{World, chars, harry, items, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

const STOREROOM_MAP_MARK: i32 = 1537;
const STOREROOM_KEY_USED: i32 = 256;
const VIDEO_TAPE_TAKEN: i32 = 253;
const EXAMINATION_KEY_TAKEN: i32 = 257;
const HAMMER_TAKEN: i32 = 289;
const AMPOULE_TAKEN: i32 = 692;
const HEALTH_DRINK_TAKEN: i32 = 693;
const HANDGUN_BULLETS_TAKEN: i32 = 694;
const SHOTGUN_SHELLS_TAKEN: i32 = 695;
const ALESSA_SEEN: i32 = 260;
const CABINET_PUSHED: i32 = 282;
const ALCOHOL_POURED: i32 = 283;
const VINES_BURNT: i32 = 284;
/// Set while the cabinet stands in its first place, cleared once it is pushed.
const CABINET_IN_PLACE: i32 = 288;

// ---- Names ----------------------------------------------------------------------------------------------------------

const VINES_PICTURE: i32 = 1866;
const ALESSA_PICTURE: i32 = 1795;

const STOREROOM_KEY: u8 = 74;
const EXAMINATION_KEY: u8 = 75;
const LIGHTER: u8 = 109;
const VIDEO_TAPE: u8 = 110;
const HAMMER: u8 = 132;

const DOOR_JAMMED: i32 = 1334;
const POINT_25_DOOR: i32 = 1350;
const BASE_SOUND: i32 = 1280;
const LIGHTER_CLICK: i32 = 1532;
const SPLASH: i32 = 1531;
const GLUG: i32 = 1536;
const FIRE_SOUND: i32 = 1533;
const LAST_CRACKLE: i32 = 1534;
const SCRAPE: i32 = 1535;
const HUM: i32 = 1503;
const NOISE: i32 = 1537;
/// A sound played as loud anywhere.
const ANY_DISTANCE: i32 = 2;

const LOCK_JAMMED: i32 = 11;
const VIDEO_TAPE_HERE: i32 = 15;
const ALESSA: i32 = 16;
const ALESSA_QUESTION: i32 = 17;
const WHATS_THIS: i32 = 18;
const SOMEONE_WAS_HERE: i32 = 19;
const PAUSE: i32 = 20;
const EXAMINATION_KEY_HERE: i32 = 21;
const HALLWAY_UNDER_GRATE: i32 = 22;
const FIRE_GOES_OUT: i32 = 24;
const POURED_ALCOHOL: i32 = 25;
const ALCOHOL_ABSORBED: i32 = 26;
const USED_STOREROOM_KEY: i32 = 27;
const PUSH_CABINET: i32 = 28;
const GENERATOR_ON: i32 = 29;
const HAMMER_HERE: i32 = 31;

/// Harry's animations: by the fire, looking around, pushing, pouring, walking along waypoints.
const BY_THE_FIRE: i32 = 81;
const PUSHING: i32 = 105;
const LOOKING_AROUND: i32 = 116;
const POURING: i32 = 141;
const WALK: i32 = 53;

/// The Alessa cutscene's voice commands, by spoken line.
const VOICE_COMMANDS: [u16; 2] = [4320, 4273];

/// Where sounds play and the map's places (the place's file).
const LIGHTER_SOUND_PLACE: Vector = [86425, 0, -81920];
const POUR_SOUND_PLACE: Vector = [88473, 0, -81920];
const FIRE_SOUND_PLACE: Vector = [88473, -2048, -81920];
const LAST_CRACKLE_PLACE: Vector = [88473, -1228, -81920];
const HUM_PLACE: Vector = [576716, -4915, -81920];

const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];
const DOOR_NAMES: [&str; 6] = ["DR1L_HID", "DR1R_HID", "DR3L_HID", "DR3R_HID", "DR2L_HID", "DR2R_HID"];
const DOORS_X: i32 = q12(19.1);
const DOORS_Z: i32 = q12(59.1);
/// The cabinet at z -21.6 m, x from 60 m to 61.25 m, turned 180 degrees.
const CABINET_Z: i32 = q12(-21.6);
const CABINET_START_X: i32 = q12(60.0);
const CABINET_PUSHED_X: i32 = q12(61.25);
/// The grate's two halves.
const GRATE_SHUT: Vector = [q12(20.0), 0, q12(-20.0)];
const GRATE_OPEN: Vector = [q12(19.9998), q12(-0.682), q12(-21.05005)];

/// The pick-ups lying about.
const GROUND_PICKUPS: [LyingPickup; 4] = [
    LyingPickup { x: (0, 0, -1, 1), z: (1, -2, -1, -2), taken: AMPOULE_TAKEN, model: 2, at: [73728, -4096, -247398], turn: [0, 0, 0] },
    LyingPickup { x: (0, 0, -1, 1), z: (1, -2, -1, -2), taken: HEALTH_DRINK_TAKEN, model: 1, at: [73728, -4096, -237158], turn: [0, 0, 0] },
    LyingPickup { x: (1, 2, -1, 2), z: (1, -1, 0, 0), taken: HANDGUN_BULLETS_TAKEN, model: 3, at: [237568, -3686, -72704], turn: [0, 0, 0] },
    LyingPickup { x: (1, 2, -1, 2), z: (1, -1, 0, 0), taken: SHOTGUN_SHELLS_TAKEN, model: 5, at: [237363, -3686, -84787], turn: [0, 0, 0] },
];

/// The pick-ups by map point.
const PICKUPS: [Pickup; 4] = [
    Pickup { point: 96, kind: CommonPickup::Ampoule, flag: AMPOULE_TAKEN },
    Pickup { point: 97, kind: CommonPickup::HealthDrink, flag: HEALTH_DRINK_TAKEN },
    Pickup { point: 98, kind: CommonPickup::HandgunBullets, flag: HANDGUN_BULLETS_TAKEN },
    Pickup { point: 99, kind: CommonPickup::ShotgunShells, flag: SHOTGUN_SHELLS_TAKEN },
];

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (11, chars::Update::Creeper),
    (16, chars::Update::PuppetNurse),
    (17, chars::Update::PuppetNurse),
    (18, chars::Update::PuppetDoctor),
    (19, chars::Update::PuppetDoctor),
];

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The pouring's sound timer (4096ths of a second; below 0: to the next splash, above: to the next glug).
    pour_timer: i16,
    /// The fire's light, from 0 up and back (4096ths): the light presets' blend as the vines burn.
    fire_light: i32,
    /// The cabinet's place along x and its scraping's loudness.
    cabinet_x: i32,
    scrape_loudness: i16,
    voice_line: u8,
    /// The hum by the hammer: started; the time to the next noise in the room beside it.
    hum_started: bool,
    next_noise: i16,
    hammer_model: usize,
    tape_model: usize,
    bed_model: usize,
    key_model: usize,
    cabinet_model: usize,
    grate_models: [usize; 2],
    door_models: [usize; 6],
    common_models: [usize; 6],
}

/// The place's name.
pub const NAME: &str = "map3_s05";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    light_value: Some(light_value),
    event: Some(event),
    waits_for_loads: Some(shared::waits_for_loads),
    resume: Some(shared::resume),
    characters: CHARACTERS,
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map3S05(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map3S05(_)) {
        w.maps = MapState::Map3S05(Box::default());
    }
    match &mut w.maps {
        MapState::Map3S05(state) => state,
        _ => unreachable!(),
    }
}

/// The value driving the light's change as the vines burn.
fn light_value(w: &World) -> i32 {
    match &w.maps {
        MapState::Map3S05(state) => state.fire_light,
        _ => 0,
    }
}

/// Harry placed at (`x`, `z`) facing `heading`.
fn place_harry(w: &mut World, x: i32, z: i32, heading: i16) {
    w.harry.position[0] = x;
    w.harry.position[2] = z;
    w.harry.rotation[1] = heading;
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => jammed_door(w, s),
        1 => doors::locked(w, s),
        2 => pickups::take_pickup(w, s, &PICKUPS),
        3 => doors::use_key(w, s, &KeyUse { key: STOREROOM_KEY, message: USED_STOREROOM_KEY, flags: &[STOREROOM_MAP_MARK, STOREROOM_KEY_USED] }),
        4 => look_at_grate(w, s),
        5 => light_dry_vines(w, s),
        6 => pour_alcohol_on_vines(w, s),
        7 => look_at_soaked_vines(w, s),
        8 => burn_vines(w, s),
        9 => events::take_item(w, s, VIDEO_TAPE, 1, VIDEO_TAPE_TAKEN, VIDEO_TAPE_HERE),
        10 => look_at_alessa_picture(w, s),
        11 => events::take_item(w, s, EXAMINATION_KEY, 1, EXAMINATION_KEY_TAKEN, EXAMINATION_KEY_HERE),
        12 => alessa_cutscene(w, s),
        13 => push_cabinet(w, s),
        14 => events::take_item(w, s, HAMMER, 1, HAMMER_TAKEN, HAMMER_HERE),
        15 => running_generator(w, s),
        16 => elevator::run(w, s, &elevator::HOSPITAL),
        _ => {}
    }
}

/// A jammed door: "The lock is jammed." with its sound at the event's map point (map point 25's own sound there).
pub fn jammed_door(w: &mut World, s: &mut Services<'_>) {
    let at = shared::at_event_point(w);
    let sound = if w.play.event.map_or(0, |e| e.map_point) == 25 { POINT_25_DOOR } else { DOOR_JAMMED };
    events::show_message_with_sound(w, s, LOCK_JAMMED, sound, at);
}

/// Looking at the grate: Harry bends down, the vines' picture (dimmed to 10/32) fades in with a sound, "Looks like a
/// hallway under the grate.", it fades out and he stands up.
pub fn look_at_grate(w: &mut World, s: &mut Services<'_>) {
    w.events.pictures.level = Some(80);
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                events::picture(w, s, PictureCommand::Read, VINES_PICTURE, false);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, BEND_DOWN),
        3 => shared::fade_auto(w, true),
        4 => events::picture(w, s, PictureCommand::AwaitRead, 0, false),
        5 => {
            shared::fade_auto(w, false);
            events::picture(w, s, PictureCommand::Draw, 0, false);
        }
        6 | 7 => {
            if now == 6 {
                requests::request(w, s, BASE_SOUND);
                next_step(w);
            }
            events::picture(w, s, PictureCommand::Draw, 0, false);
            say(w, s, HALLWAY_UNDER_GRATE);
        }
        8 => {
            shared::fade_auto(w, true);
            events::picture(w, s, PictureCommand::Draw, 0, false);
        }
        9 | 10 => {
            if now == 9 {
                events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
                next_step(w);
            }
            events::play_to_end(w, Walker::Harry, STAND_UP);
        }
        _ => back_to_play(w, s, 0),
    }
}

/// The lighter on the vines before the alcohol: Harry is placed before them with the camera on him, bends down, the
/// lighter clicks three times (0.6, 0.8 and 0.5 s apart), "No. The fire goes out right away when I light the vines."; he
/// stands up 0.2 m back and the lighter goes back into the inventory.
pub fn light_dry_vines(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0, false);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 | 3 => {
            if now == 2 {
                place_harry(w, q12(20.4), q12(-20.0), deg(90.0));
                w.harry.shape.state = physics::STATE_NO_MAP;
                events::move_camera(w, None, q12(18.29), q12(-0.92), q12(-19.71), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(22.24), q12(-0.76), q12(-20.32), 0, 0, 0, 0, true);
                next_step(w);
            }
            events::play_to_end(w, Walker::Harry, BEND_DOWN);
        }
        4 => events::wait(w, q12(0.6), false),
        5..=10 => {
            if now % 2 == 1 {
                requests::play_at(w, s, LIGHTER_CLICK, LIGHTER_SOUND_PLACE, 128, 0);
                next_step(w);
            }
            let delay = match now {
                5 | 6 => q12(0.8),
                7 | 8 => q12(0.5),
                _ => q12(1.0),
            };
            events::wait(w, delay, false);
        }
        11 => say(w, s, FIRE_GOES_OUT),
        12 => events::play_to_end(w, Walker::Harry, STAND_UP),
        _ => {
            back_to_play(w, s, 0);
            place_harry(w, q12(20.6), q12(-20.0), deg(90.0));
            events::item_command(w, s, ItemCommand::Add, LIGHTER, 1, false);
            w.harry.shape.state = physics::STATE_NPC;
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            shared::back_to_auto(w, true);
        }
    }
}

/// The Disinfecting alcohol poured on the vines: Harry is placed before them and pours; for 3.2 s the pouring sounds (a
/// splash, then a glug 0.05 to 0.1 s later, the next splash 0.3 to 0.4 s after that), at 3.8 s "Poured Disinfecting
/// alcohol on the vines." with his pose held, then he finishes.
pub fn pour_alcohol_on_vines(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0, false);
                st(w).pour_timer = q12(-0.3) as i16;
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 | 3 => {
            if now == 2 {
                place_harry(w, q12(20.3), q12(-20.0), deg(90.0));
                events::move_camera(w, None, q12(19.5), q12(-1.09), q12(-20.0), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(23.49), q12(-0.85), q12(-19.74), 0, 0, 0, 0, true);
                events::animate(w, AnimCommand::SetState, Walker::Harry, POURING, false);
                next_step(w);
            }
            events::wait(w, q12(1.05), false);
        }
        4 => pouring_sounds(w, s),
        5 => {
            events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
            say(w, s, POURED_ALCOHOL);
        }
        6 | 7 => {
            if now == 6 {
                events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
                next_step(w);
            }
            events::animate(w, AnimCommand::AwaitEnd, Walker::Harry, 0, false);
        }
        _ => {
            back_to_play(w, s, 0);
            events::set_story_flag(w, ALCOHOL_POURED);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            shared::back_to_auto(w, true);
        }
    }
}

/// The pouring's step: its time runs on; past 3.8 s the next step; before 3.2 s the sound timer counts down to a glug
/// (then 0.3 s plus up to 0.1 s more, below 0) or up to a splash (then 0.05 s plus up to 0.05 s more).
fn pouring_sounds(w: &mut World, s: &mut Services<'_>) {
    w.states.play_step_data[0] = w.states.play_step_data[0].wrapping_add(w.clock.delta_time);
    if w.states.play_step_data[0] > q12(3.8) {
        next_step(w);
        return;
    }
    if w.states.play_step_data[0] >= q12(3.2) {
        return;
    }
    let dt = w.clock.delta_time;
    let timer = st(w).pour_timer;
    if timer > 0 {
        let timer = (timer as i32).wrapping_sub(dt) as i16;
        st(w).pour_timer = timer;
        if timer < 0 {
            let r = w.random.next_15_bits() % q12(0.1);
            st(w).pour_timer = (st(w).pour_timer as u16 as i32 - q12(0.3) - r) as i16;
            requests::play_at(w, s, GLUG, POUR_SOUND_PLACE, 128, 0);
        }
    } else {
        let timer = (timer as i32).wrapping_add(dt) as i16;
        st(w).pour_timer = timer;
        if timer >= 0 {
            let r = w.random.next_15_bits() % q12(0.05);
            st(w).pour_timer = (timer as i32 + q12(0.05) + r) as i16;
            requests::play_at(w, s, SPLASH, POUR_SOUND_PLACE, 128, 0);
        }
    }
}

/// Looking at the vines once soaked: Harry bends down, "The vines absorbed the alcohol.", 0.3 s, he stands up.
pub fn look_at_soaked_vines(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, BEND_DOWN),
        3 => say(w, s, ALCOHOL_ABSORBED),
        4 => events::wait(w, q12(0.3), false),
        5 => events::play_to_end(w, Walker::Harry, STAND_UP),
        _ => back_to_play(w, s, 0),
    }
}

/// The fire's light moved on by `speed` a second.
fn grow_light(w: &mut World, speed: i32) {
    let dt = w.clock.delta_time;
    let state = st(w);
    state.fire_light = state.fire_light.wrapping_add(maths::mul_fixed(dt, speed));
}

/// The lighter on the soaked vines: Harry is placed before them, his weapon put away, and bends down; the lighter clicks
/// three times (0.8, 0.5 and 0.65 s apart); the fire starts (its flames, its sound) as he stands up and steps back, the
/// camera on the fire; it burns 3 s, dies down 0.5 s, the picture fades out, its sound stops and a last crackle 1 s later;
/// 0.5 s more and the vines are gone: their flames cleared, the room's light back (presets 7 and 4), Harry 1.2 m further
/// from them with his weapon back. The room's light follows the fire (presets 7 and 9 blended by the fire's light), and
/// its sound grows quieter as the fire grows.
pub fn burn_vines(w: &mut World, s: &mut Services<'_>) {
    match step(w) {
        0 => {
            st(w).fire_light = 0;
            w.environment.change_presets(&w.data.tables3d.light, 7, 9, Some(Transition { from: 0, to: q12(100.0) }));
        }
        5 | 7 | 9 => grow_light(w, q12(5.0)),
        11..=13 => grow_light(w, q12(10.0)),
        14 | 15 => grow_light(w, -q12(20.0)),
        _ => {}
    }
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0, false);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 | 3 => {
            if now == 2 {
                place_harry(w, q12(20.65), q12(-20.0), q12(0.25) as i16);
                w.harry.shape.state = physics::STATE_NO_MAP;
                events::move_camera(w, None, q12(17.15), q12(-1.32), q12(-18.71), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(20.96), q12(-1.13), -q12(19.93), 0, 0, 0, 0, true);
                items::held::show(w, false);
                harry::empty_hand(w);
                next_step(w);
            }
            events::play_to_end(w, Walker::Harry, BEND_DOWN);
        }
        4..=9 => {
            if now % 2 == 0 {
                requests::play_at(w, s, LIGHTER_CLICK, LIGHTER_SOUND_PLACE, 128, 0);
                next_step(w);
            }
            let delay = match now {
                4 | 5 => q12(0.8),
                6 | 7 => q12(0.5),
                _ => q12(0.65),
            };
            events::wait(w, delay, false);
        }
        10 | 11 => {
            if now == 10 {
                start_fire(w);
                fire::start(w);
                requests::request(w, s, FIRE_SOUND);
                w.environment.flare_off = true;
                next_step(w);
            }
            events::play_to_end(w, Walker::Harry, STAND_UP);
        }
        12 => {
            events::play_to_end(w, Walker::Harry, BY_THE_FIRE);
            events::move_camera(w, None, q12(23.61), q12(-2.78), q12(-18.69), 0, 0, 0, 0, true);
            events::look_camera(w, None, q12(20.64), q12(-0.67), q12(-20.33), 0, 0, 0, 0, true);
        }
        13 => events::wait(w, q12(3.0), false),
        14 => {
            let f = &mut w.effects.map_fx.fire;
            f.mode = 1;
            f.growth = 4;
            events::wait(w, q12(0.5), false);
        }
        15 => shared::fade_auto(w, true),
        16 | 17 => {
            if now == 16 {
                requests::stop(w, s, FIRE_SOUND);
                next_step(w);
            }
            events::wait(w, q12(1.0), false);
        }
        18 | 19 => {
            if now == 18 {
                requests::play_at(w, s, LAST_CRACKLE, LAST_CRACKLE_PLACE, 128, 0);
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        _ => {
            back_to_play(w, s, 1);
            for slot in w.effects.slots.list.iter_mut() {
                if matches!(slot, Slot::Flake(f) if f.kind == fire::FLAKE || f.kind == fire::EMBER) {
                    *slot = Slot::Free;
                }
            }
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            events::set_story_flag(w, VINES_BURNT);
            environment::set_presets(w, 7, 4);
            w.environment.flare_off = false;
            shared::back_to_auto(w, true);
            w.harry.position[0] = w.harry.position[0].wrapping_sub(q12(1.2));
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            w.harry.shape.state = physics::STATE_NPC;
            items::held::show(w, true);
            harry::restore_weapon(w);
        }
    }
    let now = step(w);
    if now > 10 && now < 16 {
        let strength = w.effects.map_fx.fire.strength as i32;
        let loudness = 0x80 - maths::mul_fixed(strength, 0x80);
        requests::update_with_falloff(w, s, FIRE_SOUND, FIRE_SOUND_PLACE, loudness, q12(16.0), 0);
    }
}

/// The fire's source set up over the vines: its place x 21.6, z -20.0 and the rest of its values as the place's code
/// writes them.
fn start_fire(w: &mut World) {
    let f = &mut w.effects.map_fx.fire;
    f.name = fire::BASEMENT;
    f.mode = 3;
    f.flags = 0x18;
    f.slots = 0x12C;
    f.top = q12(-0.2) as i16;
    f.bottom = q12(0.05) as i16;
    f.half_x = q12(0.6) as i16;
    f.half_z = q12(0.6) as i16;
    f.rise = q12(-1.0) as i16;
    f.middle_x = q12(21.6);
    f.middle_z = q12(-20.0);
    f.spread = 0x20;
    f.narrow_height = 0x40;
    f.flake_size = 0x2D;
    f.narrow_share = 0x20;
    f.swirl_radius = 0x100;
    f.swirl_speed = q12(1.0) as u16;
    f.growth = 8;
}

// ---- Alessa -------------------------------------------------------------------------------------------------------------

/// Alessa's picture: it fades in with "Alessa", then out.
pub fn look_at_alessa_picture(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::fade_in_picture(w, s, ALESSA_PICTURE, 0, 0);
        }
        2 => {
            events::picture(w, s, PictureCommand::Draw, 0, false);
            say(w, s, ALESSA);
        }
        3 => events::fade_out_picture(w, s, 0, 0),
        _ => back_to_play(w, s, 0),
    }
}

/// A spoken line of the Alessa cutscene, the counter kept.
fn speak(w: &mut World, s: &mut Services<'_>, message: i32) {
    let line = st(w).voice_line;
    let line = events::show_spoken_message(w, s, message, &VOICE_COMMANDS, line);
    st(w).voice_line = line;
}

/// The cutscene in the room someone has been in, the cutscene borders on, Harry's weapon put away and the flashlight on:
/// "What's this?", Harry looks around, "Looks like someone's been here...", he walks three waypoints (the camera moving
/// above after 2 s), a pause, Alessa's picture with "Alessa", the camera back, the picture out, "Alessa...?". The skip
/// button during the first ten steps fades out and places Harry at the walk's end. At the end his weapon is back and the
/// cutscene is marked seen.
pub fn alessa_cutscene(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    if now > 0 && now < 11 && shared::skip_pressed(w) {
        set_step(w, 15);
    }
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                w.events.borders.step = BORDERS_SHOWN;
                events::move_camera(w, None, q12(18.1), q12(-1.71), q12(-97.34), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(20.04), q12(-0.74), q12(-100.7), 0, 0, 0, 0, true);
                st(w).voice_line = 0;
                items::held::show(w, false);
                harry::empty_hand(w);
                w.environment.flashlight_on(&mut w.save.item_toggles);
                next_step(w);
            }
            speak(w, s, WHATS_THIS);
        }
        2 => events::play_to_end(w, Walker::Harry, LOOKING_AROUND),
        3 => speak(w, s, SOMEONE_WAS_HERE),
        4 | 5 => {
            if now == 4 {
                crate::maps::set_waypoint(w, true, false, 0, 0, q12(21.7), q12(-100.9));
                crate::maps::set_waypoint(w, true, false, 1, 0, q12(21.9), q12(-100.3));
                crate::maps::set_waypoint(w, true, false, 2, 0, q12(21.0), q12(-99.4));
                next_step(w);
            }
            events::walk_harry(w, WALK, 3, false);
            events::wait(w, q12(2.0), false);
        }
        6 | 7 => {
            if now == 6 {
                events::move_camera(w, None, q12(18.44), q12(-4.54), q12(-100.98), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(20.54), q12(-1.58), q12(-99.3), 0, 0, 0, 0, true);
                next_step(w);
            }
            events::walk_harry(w, WALK, 3, false);
        }
        8 => say(w, s, PAUSE),
        9 => events::fade_in_picture(w, s, ALESSA_PICTURE, 0, 0),
        10 => {
            events::picture(w, s, PictureCommand::Draw, 0, false);
            say(w, s, ALESSA);
        }
        11 | 12 => {
            if now == 11 {
                shared::back_to_auto(w, true);
                next_step(w);
            }
            events::fade_out_picture(w, s, 0, 0);
        }
        13 => say(w, s, ALESSA_QUESTION),
        15 => events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, 0, false),
        // Step 14 (after "Alessa...?") and the skip's step 16 end it.
        _ => {
            if now == 16 {
                shared::back_to_auto(w, true);
                place_harry(w, q12(21.0), q12(-99.4), 0);
                events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            }
            back_to_play(w, s, 0);
            items::held::show(w, true);
            harry::restore_weapon(w);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            events::set_story_flag(w, ALESSA_SEEN);
        }
    }
}

// ---- The generator and the cabinet --------------------------------------------------------------------------------------

/// The generator: "The generator is on.", the pad rumbling all the while.
pub fn running_generator(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => say(w, s, GENERATOR_ON),
        _ => back_to_play(w, s, 0),
    }
    crate::input::feel::because(w, crate::input::feel::Cause::Machine); // the controller feel's note
    crate::input::rumble(w, 0x60);
}

/// Harry and the cabinet move east together at 0.23 m/s.
fn push_on(w: &mut World) {
    let push = maths::mul_fixed(w.clock.delta_time, q12(0.23));
    w.harry.position[0] = w.harry.position[0].wrapping_add(push);
    let state = st(w);
    state.cabinet_x = state.cabinet_x.wrapping_add(push);
}

/// The cabinet's place.
fn cabinet_place(w: &mut World) -> Vector {
    [st(w).cabinet_x, 0, CABINET_Z]
}

/// The cabinet: "Do you want to push the cabinet?"; yes: the camera above, Harry placed at it pushing, and both move east
/// at 0.23 m/s, the scraping rising to full in 0.5 s; past x 61.0 the push slows: the scraping falls, the picture fades
/// out, the cabinet stops at 61.25 and is marked pushed when the fade ends.
pub fn push_cabinet(w: &mut World, s: &mut Services<'_>) {
    const DONT_PUSH: i32 = 3;
    const PUSH: i32 = 4;
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                st(w).scrape_loudness = 0;
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::show_message(w, s, true, PUSH_CABINET, PUSH, DONT_PUSH, 0, false),
        DONT_PUSH => back_to_play(w, s, 0),
        PUSH..=6 => {
            if now == PUSH {
                next_step(w);
            }
            if now <= 5 {
                events::move_camera(w, None, q12(57.86), q12(-3.62), q12(-21.1), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(58.37), q12(-0.4), q12(-23.42), 0, 0, 0, 0, true);
                events::screen_fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0, false);
                events::animate(w, AnimCommand::SetState, Walker::Harry, PUSHING, false);
                place_harry(w, q12(57.15), q12(-22.8), deg(90.0));
                requests::request(w, s, SCRAPE);
                next_step(w);
            }
            push_on(w);
            if st(w).cabinet_x > q12(61.0) {
                next_step(w);
            }
            let dt = w.clock.delta_time as u16 as i32;
            let state = st(w);
            state.scrape_loudness = (state.scrape_loudness as i32 + dt * 2).min(q12(1.0)) as i16;
            let loudness = state.scrape_loudness as i32 >> 5;
            let at = cabinet_place(w);
            requests::update_with_falloff(w, s, SCRAPE, at, loudness, q12(16.0), 0);
        }
        7 => {
            push_on(w);
            let x = st(w).cabinet_x;
            if x > CABINET_PUSHED_X {
                let over = x - CABINET_PUSHED_X;
                w.harry.position[0] = w.harry.position[0].wrapping_sub(over);
                st(w).cabinet_x = x.wrapping_sub(over);
            }
            let dt = w.clock.delta_time as u16 as i32;
            let state = st(w);
            state.scrape_loudness = (state.scrape_loudness as i32 - dt * 2).max(0) as i16;
            let loudness = state.scrape_loudness as i32 >> 5;
            let at = cabinet_place(w);
            requests::update_with_falloff(w, s, SCRAPE, at, loudness, q12(16.0), 0);
            shared::fade_auto(w, true);
            if step(w) != 7 {
                events::set_story_flag(w, CABINET_PUSHED);
            }
        }
        _ => {
            back_to_play(w, s, 1);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            shared::back_to_auto(w, true);
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            requests::stop(w, s, SCRAPE);
        }
    }
}

// ---- World objects ------------------------------------------------------------------------------------------------------

/// The cabinet's, the tape's, the bed's, the key's and the hammer's places; the grate's halves' turns; shut, the second
/// opened tipped 58.05 degrees, both turned 180.
const HAMMER_AT: (Vector, [i16; 3]) = ([q12(140.4485), q12(-0.5), q12(-18.9)], [deg(-87.05), deg(-73.2), 0]);
const TAPE_AT: (Vector, [i16; 3]) = ([q12(59.64), q12(-0.85), q12(-100.27)], [0, deg(7.5), 0]);
const BED_AT: (Vector, [i16; 3]) = ([q12(19.6), 0, q12(-99.6)], [0, deg(90.0), 0]);
const KEY_AT: (Vector, [i16; 3]) = ([q12(20.6587), q12(-0.81055), q12(-98.93555)], [0, deg(-31.7), 0]);
const CABINET_TURN: [i16; 3] = [0, deg(180.0), 0];
const GRATE_SHUT_TURN: [i16; 3] = [0, deg(180.0), 0];
const GRATE_OPEN_TURN: [i16; 3] = [deg(58.05), deg(180.0), 0];

/// The place's objects named: the hum and the noise reset; the cabinet at x 60 m (61.25 once pushed).
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let hammer_model = map::set_model_name(w, "HAMMER_H");
    let tape_model = map::set_model_name(w, "TAPE_HID");
    let bed_model = map::set_model_name(w, "BED3_HID");
    let key_model = map::set_model_name(w, "KEY_HIDE");
    let cabinet_model = map::set_model_name(w, "TANA_HID");
    let grate_models = ["DOR1_HID", "DOR2_HID"].map(|name| map::set_model_name(w, name));
    let door_models = DOOR_NAMES.map(|name| map::set_model_name(w, name));
    let common_models = COMMON_MODELS.map(|name| map::set_model_name(w, name));
    let cabinet_x = if flag(w, CABINET_PUSHED) { CABINET_PUSHED_X } else { CABINET_START_X };
    let state = st(w);
    state.hum_started = false;
    state.next_noise = 0;
    state.hammer_model = hammer_model;
    state.tape_model = tape_model;
    state.bed_model = bed_model;
    state.key_model = key_model;
    state.cabinet_model = cabinet_model;
    state.grate_models = grate_models;
    state.door_models = door_models;
    state.common_models = common_models;
    state.cabinet_x = cabinet_x;
    script(w).elevator.door_z = [DOORS_Z; elevator::DOORS];
}

/// Where the noise in the room beside the hammer's plays and how loud: x 137.5 m and up to 5 m more, up to 2 m up,
/// z -56.8 m and up to 6.4 m less, 192 to 255 loud; four draws in the original's order.
///
/// A bug of the original fixed (docs/notes/differences-from-the-original.md): it wrote x a second time where z was
/// meant, so the noise came from x -56.8 m and less and a z nothing had set.
fn noise_place(w: &mut World) -> (Vector, i32) {
    let x = w.random.next_15_bits() % q12(5.0) + q12(137.5);
    let y = -(w.random.next_15_bits() % 8192);
    let z = q12(-56.8) - w.random.next_15_bits() % q12(6.4);
    let loudness = w.random.next_15_bits() % 64 + 192;
    ([x, y, z], loudness)
}

/// Each frame, by the 40 m chunk Harry is in: the video tape until taken; the bed and the key on it until taken; the
/// cabinet, solid where it stands (and flag 288 set while it is in its first place); the grate shut, or its second half
/// opened once the vines are burnt; the hammer until taken, with its hum (started on entering, heard within 16 m, stopped
/// on leaving). In the room beside, every 0.8 s at least, a 1 in 64 chance a frame of a noise heard anywhere (192-255
/// loud) at a random place in that room. The door halves; the pick-ups not taken.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let [hx, _, hz] = w.harry.position;
    let chunk = |v: i32| if v > 0 { v / q12(40.0) + 1 } else { v / q12(40.0) - 1 };
    let (cx, cz) = (chunk(hx), chunk(hz));
    let mut collision = 0;
    w.map.physics.clear_flag_bits(0xFFFF);
    if cx == 2 && cz == -3 && !flag(w, VIDEO_TAPE_TAKEN) {
        let model = st(w).tape_model;
        map::add_object(w, model, TAPE_AT.0, TAPE_AT.1);
    }
    if cx == 1 && cz == -3 {
        let model = st(w).bed_model;
        map::add_object(w, model, BED_AT.0, BED_AT.1);
        if !flag(w, EXAMINATION_KEY_TAKEN) {
            let model = st(w).key_model;
            map::add_object(w, model, KEY_AT.0, KEY_AT.1);
        }
    }
    if cx == 2 && cz == -1 {
        if !flag(w, CABINET_PUSHED) {
            collision |= FLAG_OBJECTS;
            events::set_story_flag(w, CABINET_IN_PLACE);
        } else {
            collision |= FLAG_OBJECTS_ALT;
            clear_story_flag(w, CABINET_IN_PLACE);
        }
        let model = st(w).cabinet_model;
        let at = cabinet_place(w);
        map::add_object(w, model, at, CABINET_TURN);
    }
    if cx == 1 && cz == -1 {
        let [grate_1, grate_2] = st(w).grate_models;
        if !flag(w, VINES_BURNT) {
            map::add_object(w, grate_1, GRATE_SHUT, GRATE_SHUT_TURN);
            map::add_object(w, grate_2, GRATE_SHUT, GRATE_SHUT_TURN);
        } else {
            map::add_object(w, grate_2, GRATE_OPEN, GRATE_OPEN_TURN);
        }
    }
    if cx == 4 && cz == -1 {
        if !flag(w, HAMMER_TAKEN) {
            let model = st(w).hammer_model;
            map::add_object(w, model, HAMMER_AT.0, HAMMER_AT.1);
        }
        if !st(w).hum_started {
            requests::request(w, s, HUM);
            st(w).hum_started = true;
        }
        requests::update_with_falloff(w, s, HUM, HUM_PLACE, q8(0.5), q12(16.0), 0);
    } else if st(w).hum_started {
        requests::stop(w, s, HUM);
        st(w).hum_started = false;
    }
    w.map.physics.set_flag_bits(collision);
    if cx == 4 && cz == -2 {
        let dt = w.clock.delta_time;
        let state = st(w);
        if state.next_noise > 0 {
            state.next_noise = (state.next_noise as i32 - dt).max(0) as i16;
        }
        if state.next_noise == 0 && w.random.next_15_bits() % 64 == 0 {
            st(w).next_noise = q12(0.8) as i16;
            let (at, loudness) = noise_place(w);
            requests::play_at(w, s, NOISE, at, loudness, ANY_DISTANCE);
        }
    }
    if cx == 1 && cz == 2 {
        let doors = st(w).door_models;
        shared::draw_elevator_doors(w, &doors, DOORS_X, DOORS_Z);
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

    fn place_world() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        w
    }

    /// The noise's place lies in the room beside the hammer's, whatever the draws.
    #[test]
    fn the_noise_is_in_its_room() {
        let mut w = place_world();
        for _ in 0..200 {
            let ([x, y, z], loudness) = noise_place(&mut w);
            assert!((q12(137.5)..q12(142.5)).contains(&x), "x {x}");
            assert!((-8191..=0).contains(&y), "y {y}");
            assert!(z <= q12(-56.8) && z > q12(-56.8) - q12(6.4), "z {z}");
            assert!((192..256).contains(&loudness));
        }
    }

    /// In that room a noise comes sooner or later, and the next waits 0.8 s at least; elsewhere the wait stands still.
    #[test]
    fn the_noise_comes_in_the_room_beside_the_hammer() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            init_world_objects(&mut w, s);
            w.harry.position = [q12(140.0), 0, q12(-60.0)];
            let mut heard = false;
            for _ in 0..2000 {
                update_world_objects(&mut w, s);
                if st(&mut w).next_noise == q12(0.8) as i16 {
                    heard = true;
                    break;
                }
            }
            assert!(heard);
            update_world_objects(&mut w, s);
            assert_eq!(st(&mut w).next_noise as i32, q12(0.8) - w.clock.delta_time);
            w.harry.position = [q12(20.0), 0, q12(-20.0)];
            let before = st(&mut w).next_noise;
            update_world_objects(&mut w, s);
            assert_eq!(st(&mut w).next_noise, before);
        });
    }

    /// The cabinet stands at 60 m until pushed and at 61.25 m after, and says which it is while Harry is in its room.
    #[test]
    fn the_cabinet_stands_where_it_was_left() {
        with_services(Path::new("/nonexistent"), |s| {
            let mut w = place_world();
            init_world_objects(&mut w, s);
            assert_eq!(st(&mut w).cabinet_x, CABINET_START_X);
            w.harry.position = [q12(58.0), 0, q12(-22.0)];
            update_world_objects(&mut w, s);
            assert!(w.save.story_flag(CABINET_IN_PLACE));
            w.save.set_story_flag(CABINET_PUSHED);
            init_world_objects(&mut w, s);
            assert_eq!(st(&mut w).cabinet_x, CABINET_PUSHED_X);
            update_world_objects(&mut w, s);
            assert!(!w.save.story_flag(CABINET_IN_PLACE));
        });
    }
}
