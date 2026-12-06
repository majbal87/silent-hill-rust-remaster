// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map1_s01: the school in the fog, its upper floors, the clock tower.
//!
//! The lab's statue of an old man's hand holds the Gold Medallion in its fist: the chemical poured on it melts the hand
//! (smoke, a sizzle) and the medallion can be taken. The music room's piano: five keys have blood on them and sound
//! dull; pressed in the order the poem on the blackboard tells, the Silver Medallion falls from the wall. In the locker
//! room a locker's door rattles until Harry opens it and a cat jumps out (a cutscene's track); which grey children come
//! depends on the medallions and the chemical taken and on the difficulty.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map1_s01.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the piano's keys, the sound places and the
//! pick-ups' places). The room's music is `maps::music`'s (`school_otherworld`).
//!
//! Left out, with who decided it (GUARD.md question 3, the console's): the cat's bones written over the first monster's
//! and set up again at the end of the locker's scene (our characters each keep their own).
//!
//! The file's table of event functions, by their place in it:
//!     0: map1_s01::door_jammed,map4_s01::door_jammed
//!     1: map1_s01::door_locked
//!     2: map1_s01::door_unlocked
//!     3: map0_s01::take_pickup,map0_s02::take_pickup,map1_s00::take_pickup,map1_s01::take_pickup,map1_s02::take_pickup,map1_s03::take_pickup,map3_s06::take_first_aid_kit,map4_s03::take_pickup,map5_s00::take_pickup,map5_s01::take_pickup,map5_s02::take_pickup,map5_s03::take_pickup,map6_s00::take_pickup,map6_s01::take_pickup,map6_s03::take_pickup,map7_s01::take_pickup,mod::take_pickup
//!     4: map1_s01::look_at_hand_statue
//!     5: map1_s01::take_chemical
//!     6: map1_s01::pour_chemical_on_hand
//!     7: map1_s01::take_gold_medallion
//!     8: map1_s01::read_poem
//!     9: map1_s01::piano
//!     10: map1_s01::look_at_solved_piano
//!     11: map1_s01::take_silver_medallion
//!     12: map1_s01::look_in_empty_locker
//!     13: map1_s01::open_rattling_locker

use engine::Services;

use crate::camera::mode;
use crate::effects::slots::Slot;
use crate::effects::steam::{self, Steam};
use crate::events::{self, AnimCommand, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_CUTSCENE_BORDERS, FADE_SCREEN_BORDERS, FADE_START, FADE_WAIT, ItemCommand, PictureCommand, Walker};
use crate::maps::doors;
use crate::maps::inspect;
use crate::maps::objects::{self, LyingPickup};
use crate::maps::pickups::{self, Pickup};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_auto, back_to_play, deg, flag, next_step, q12, say, script, set_step, step};
use crate::maps::{MapState, clear_story_flag, first_character};
use crate::maths::{self, Vector};
use crate::records::anims::Cutscene;
use crate::sound::requests;
use crate::{World, chars, fade, harry, input, items, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The pick-ups: the chemical, the gold and the silver medallion; the piano's keys pressed in the right order.
const CHEMICAL_TAKEN: i32 = 68;
const GOLD_MEDALLION_TAKEN: i32 = 69;
const SILVER_MEDALLION_TAKEN: i32 = 70;
const PIANO_SOLVED: i32 = 75;
/// The chemical poured on the hand; the locker opened, the cat out; the locker's cutscene over.
const HAND_MELTED: i32 = 74;
const LOCKER_OPENED: i32 = 76;
const CAT_SEEN: i32 = 77;
/// A sound played once; the Golden Sun placed (it picks the lid's model).
const SOUND_PLAYED: i32 = 240;
const GOLDEN_SUN_PLACED: i32 = 71;

// ---- The code's own values, read from the place's file ---------------------------------------------------------------

/// Where each key ends along the top half of the picture (pixels from the middle); the order of the keys with blood.
const KEY_ENDS: [i32; 11] = [-72, -57, -46, -31, -14, 1, 16, 29, 44, 58, 73];
const KEY_ORDER: [i32; 5] = [2, 9, 10, 7, 1];

/// Per key of the octave (semitones from C; the bottom half of the picture has only the white keys): the sub-step it
/// waits in (1: a note, 0.3 s; 3: a key with blood, 0.2 s, then its second sound and 0.3 s more), its sound, and where
/// the cursor is put (pixels from the middle).
const KEYS: [(i32, i32, i32); 12] = [
    (1, 1438, -77),
    (3, DULL_KEY, -64),
    (3, DULL_KEY, -52),
    (1, 1439, -39),
    (1, 1440, -27),
    (1, 1441, -2),
    (1, 1442, 8),
    (3, DULL_KEY, 23),
    (1, 1443, 36),
    (3, DULL_KEY, 48),
    (3, DULL_KEY, 64),
    (1, 1444, 73),
];

/// Where sounds play: the melting hand; in the locker's scene the door and the cat, the cat running off and the last
/// two; the rattling door; the sound played once.
const HAND_SOUND_AT: Vector = [-242483, -4096, 407552];
const DOOR_SOUND_AT: Vector = [-241664, -2048, 76185];
const CAT_SOUND_AT: Vector = [-240844, -4915, 77004];
const CAT_RUNS_AT: Vector = [-231014, -3276, 68812];
const LAST_SOUNDS_AT: Vector = [-235929, 0, 65536];
const RATTLE_SOUND_AT: Vector = [-240885, -5734, 73809];
const ONCE_SOUND_AT: Vector = [584089, -1638, 240844];

/// The hand statue's place; the objects unturned: the chemical, the lid's two models.
const HAND_AT: Vector = [q12(-59.2), q12(-1.0), q12(99.5)];
const CHEMICAL_OBJECT: (&str, Vector) = ("ACID_HID", [q12(-101.2), q12(-1.3), q12(100.3)]);
const LID_1: (&str, Vector) = ("FUTA1_HI", [q12(-98.2798), q12(-0.58), q12(19.93)]);
const LID_2: (&str, Vector) = ("FUTA2_HI", [q12(-99.44), q12(-0.85), q12(19.93)]);
/// The locker's two doors and what is in it.
const LOCKER_DOORS_AT: Vector = [q12(-58.81), q12(-1.3), q12(18.0198)];
const LOCKER_INSIDE_AT: Vector = [q12(-58.81), q12(-1.4), q12(18.0198)];
/// The Silver Medallion up on the wall (unturned); on the floor, turned.
const MEDALLION_ON_WALL: Vector = [q12(-99.0), q12(-2.68), q12(23.73)];
const MEDALLION_ON_FLOOR: Vector = [q12(-98.8), 0, q12(22.8)];
const MEDALLION_ON_FLOOR_TURN: [i16; 3] = [deg(-90.0), deg(28.5), 0];

/// The common pick-ups' models.
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];

/// The chunk from 0 either way, as the game's pair names it.
const FIRST: (i32, i32, i32, i32) = (0, 0, -1, 1);

/// The pick-ups lying about, by map point (96-100).
const PICKUPS: [Pickup; 5] = [
    Pickup { point: 96, kind: CommonPickup::HandgunBullets, flag: 610 },
    Pickup { point: 97, kind: CommonPickup::FirstAidKit, flag: 611 },
    Pickup { point: 98, kind: CommonPickup::HealthDrink, flag: 612 },
    Pickup { point: 99, kind: CommonPickup::HandgunBullets, flag: 613 },
    Pickup { point: 100, kind: CommonPickup::HandgunBullets, flag: 614 },
];

/// The pick-ups lying on the ground.
const GROUND_PICKUPS: [LyingPickup; 5] = [
    LyingPickup { x: (1, -2, -1, -2), z: (1, 3, -1, 3), taken: 610, model: 3, at: [-249856, -4096, 421068], turn: [0, 204, 0] },
    LyingPickup { x: (1, -2, -1, -2), z: (1, 4, -1, 4), taken: 611, model: 0, at: [-252600, -3072, 574627], turn: [0, 0, 0] },
    LyingPickup { x: (1, -4, -1, -4), z: (1, 4, -1, 4), taken: 612, model: 1, at: [-582451, -2867, 597975], turn: [0, 0, 0] },
    LyingPickup { x: (1, -4, -1, -4), z: FIRST, taken: 613, model: 3, at: [-586731, 0, 86847], turn: [0, 1058, 0] },
    LyingPickup { x: (1, -1, 0, 0), z: (1, 2, -1, 2), taken: 614, model: 3, at: [-72908, -2867, 226631], turn: [0, 102, 0] },
];

/// Pictures: the hand statue, the poem in blood, the piano and its keys, the empty locker.
const HAND_PICTURE: i32 = 1853;
const POEM_PICTURE: i32 = 1941;
const PIANO_PICTURE: i32 = 1926;
const KEYS_PICTURE: i32 = 1927;
const EMPTY_LOCKER_PICTURE: i32 = 1889;

/// The locker's cutscene; its tracks of Harry and the cat.
const LOCKER_TRACK: &str = "cutscenes/LOCKER";
const HERO: &[u8] = b"HERO";
const CAT_TRACK: &[u8] = b"CAT";

/// Items.
const CHEMICAL: u8 = 96;
const GOLD_MEDALLION: u8 = 97;
const SILVER_MEDALLION: u8 = 98;

/// Sounds: the hand melting; the medallion landing; a key with blood, then the sound after it; the locker's scene's; the
/// one played once.
const MELTING: i32 = 1433;
const MEDALLION_LANDS: i32 = 1417;
const DULL_KEY: i32 = 1445;
const AFTER_DULL_KEY: i32 = 1421;
const LOCKER_RATTLE: i32 = 1435;
const DOOR_OPENS: i32 = 1437;
const CAT_JUMPS: i32 = 1436;
const CAT_RUNS: i32 = 1448;
const CAT_RUNS_2: i32 = 1449;
const LAST_SOUND_1: i32 = 1446;
const LAST_SOUND_2: i32 = 1364;
const ONCE_SOUND: i32 = 1450;

/// Characters: the cat, the grey children; spawn flags; the difficulties.
const CAT: i32 = 29;
const GREY_CHILD: i32 = 8;
const SPAWN_FLAGS_0_1: i32 = 1 | 2;
const SPAWN_FLAGS_0_1_2: i32 = 1 | 2 | 4;
const EASY: i32 = -1;
const NORMAL: i32 = 0;
const HARD: i32 = 1;

/// Harry's animations: pouring the chemical, in the locker's scene, startled by the cat.
const POUR: i32 = 83;
const LOCKER_SCENE: i32 = 85;
const STARTLED: i32 = 122;

/// The music muted, in `w.sound.requests.music_flags`.
const MUTE_MUSIC: u32 = 2;
/// The controller's enter and cancel buttons, by their place in the options' controls.
const ENTER: usize = 0;
const CANCEL: usize = 1;

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (6, chars::Update::LarvalStalker),
    (7, chars::Update::Stalker),
    (8, chars::Update::Stalker),
    (9, chars::Update::Stalker),
    (29, chars::Update::Cat),
];

/// The objects' models, by their number among the world objects'.
#[derive(Clone, Copy, Debug, Default)]
pub struct Models {
    locker_door: usize,
    locker_door_2: usize,
    locker_inside: usize,
    hand: usize,
    melted_hand: usize,
    gold_medallion: usize,
    chemical: usize,
    lid_1: usize,
    lid_2: usize,
    silver_medallion: usize,
    common: [usize; 6],
}

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The Silver Medallion: where it is, how it is turned, how fast it falls.
    pub medallion_at: Vector,
    pub medallion_turn: [i16; 3],
    pub fall_speed: i32,
    /// The piano: the cursor (4.12 pixels from the middle), the keys pressed in order so far.
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub keys_in_order: i32,
    /// The locker door's turn; its rattle (how far it turns each frame, its sign the direction, 0 still).
    pub locker_door_turn: i16,
    pub rattle: i32,
    /// The locker's scene was skipped before Harry put his weapon away: it isn't given back.
    pub skipped_early: bool,
    pub models: Models,
}

impl State {
    /// The values the place has as its file is read: no time on the locker's track.
    fn start() -> State {
        State { script: Script { time: -1, ..Script::default() }, ..State::default() }
    }
}

/// The place's name.
pub const NAME: &str = "map1_s01";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    spawn: Some(set_enemy_spawns as Hook),
    event: Some(event),
    waits_for_loads: Some(shared::waits_for_loads),
    resume: Some(shared::resume),
    characters: CHARACTERS,
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map1S01(Box::new(State::start()))
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map1S01(_)) {
        w.maps = MapState::Map1S01(Box::new(State::start()));
    }
    match &mut w.maps {
        MapState::Map1S01(state) => state,
        _ => unreachable!(),
    }
}

/// The place's event function `index` (its place in the file's list).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => doors::unlocked(w, s),
        3 => pickups::take_pickup(w, s, &PICKUPS),
        4 => inspect::show_message_over_picture(w, s, HAND_PICTURE, q12(2.0), q12(1.5), 15),
        5 => events::take_item(w, s, CHEMICAL, 1, CHEMICAL_TAKEN, 18),
        6 => pour_chemical_on_hand(w, s),
        7 => take_gold_medallion(w, s),
        8 => inspect::show_messages_over_dimmed_picture(w, s, POEM_PICTURE, q12(2.0), q12(1.5), 31, 23),
        9 => piano(w, s),
        10 => inspect::show_message_over_picture(w, s, PIANO_PICTURE, 0, 0, 47),
        11 => pickups::take_from_floor(w, s, SILVER_MEDALLION, 1, SILVER_MEDALLION_TAKEN, 30),
        12 => inspect::show_message_over_picture(w, s, EMPTY_LOCKER_PICTURE, 0, 0, 32),
        13 => open_rattling_locker(w, s),
        _ => {}
    }
}

// ---- The chemistry lab ----------------------------------------------------------------------------------------------

/// The chemical poured on the hand statue, the music muted: the picture fades out, Harry is placed before the statue with
/// the camera on it, and pours (2.5 seconds); the hand melts with a sizzle and smoke for 6 seconds; the sizzle stops, the
/// picture fades out, the smoke is cleared, the picture fades back in and Harry is free, the hand melted. The skip button
/// after the first step jumps to the end.
fn pour_chemical_on_hand(w: &mut World, s: &mut Services<'_>) {
    w.sound.requests.music_flags |= MUTE_MUSIC;
    if step(w) > 0 && step(w) < 8 && shared::skip_pressed(w) {
        set_step(w, 8);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0, false);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::screen_fade(w, FADE_WAIT, true, FADE_SCREEN_BORDERS, 0, false),
        3..=5 => {
            if s0 == 3 {
                w.harry.position[0] = q12(-59.2);
                w.harry.position[2] = q12(98.9);
                w.harry.rotation[1] = 0;
                events::move_camera(w, None, q12(-59.61), q12(-0.41), q12(97.48), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(-58.6), q12(-2.29), q12(100.87), 0, 0, 0, 0, true);
                next_step(w);
            }
            if s0 <= 4 {
                events::animate(w, AnimCommand::SetState, Walker::Harry, POUR, false);
                next_step(w);
            }
            events::wait(w, q12(2.5), false);
        }
        6 | 7 => {
            if s0 == 6 {
                requests::play_at(w, s, MELTING, HAND_SOUND_AT, 128, 0);
                start_smoke(w);
                next_step(w);
            }
            events::wait(w, q12(6.0), false);
        }
        8 => {
            requests::stop(w, s, MELTING);
            shared::fade_auto(w, true);
        }
        _ => {
            if s0 == 9 {
                clear_smoke(w);
                next_step(w);
            }
            back_to_play(w, s, 0);
            back_to_auto(w, true);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            if fade::faded_out(w) {
                events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            }
            w.save.set_story_flag(HAND_MELTED);
        }
    }
}

/// The smoke over the melting hand started.
fn start_smoke(w: &mut World) {
    w.effects.map_fx.steam = Steam {
        square: false,
        puff_size: 0x20,
        held: false,
        slots: 0x96,
        top: q12(-1.5) as i16,
        base: q12(-1.0) as i16,
        radius: 0x2E1,
        rise: q12(-0.4) as i16,
        rate: 0x51,
        thickness: 0,
        depth_bias: 0,
        middle_x: q12(-59.2),
        middle_z: q12(99.5),
        delay: q12(3.0),
    };
    steam::start(w);
}

/// The smoke's slots freed (the place's system stays on, as the game leaves it, with nothing left to thicken).
fn clear_smoke(w: &mut World) {
    for slot in &mut w.effects.slots.list {
        if matches!(slot, Slot::Puff(_)) {
            *slot = Slot::Free;
        }
    }
}

/// The Gold Medallion in the melted hand: its model loads while Harry stops, turns on screen, "There is a Gold medallion.
/// Take it?"; yes: it is added; no: its flag is cleared again.
fn take_gold_medallion(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::item_command(w, s, ItemCommand::ReadModel, GOLD_MEDALLION, 0, false);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::item_command(w, s, ItemCommand::AwaitModel, GOLD_MEDALLION, 0, false),
        3 => {
            if items::picked_up::animate(w) {
                events::show_message(w, s, true, 17, 4, 5, 0, false);
            }
            w.save.set_story_flag(GOLD_MEDALLION_TAKEN);
        }
        5 => {
            clear_story_flag(w, GOLD_MEDALLION_TAKEN);
            back_to_play(w, s, 0);
        }
        _ => {
            if s0 == 4 {
                events::item_command(w, s, ItemCommand::Add, GOLD_MEDALLION, 1, false);
            }
            back_to_play(w, s, 0);
        }
    }
}

// ---- The music room -------------------------------------------------------------------------------------------------

/// The piano, the music muted: its picture, "There's some blood on some of the keys.....", "Check the piano?"; yes: the
/// keys' picture, played with the cursor (`play_piano`) until cancel or the five keys with blood in order. Solved: the
/// Silver Medallion falls from the wall in a short scene (Harry and the camera placed, the medallion turning down to the
/// floor, landing with a sound); the skip button during it puts it on the floor at once. Then the picture fades out and
/// back in and Harry is free.
fn piano(w: &mut World, s: &mut Services<'_>) {
    w.sound.requests.music_flags |= MUTE_MUSIC;
    if step(w) >= 10 && step(w) < 19 && shared::skip_pressed(w) {
        fade::fade_in_default_speed(w);
        set_step(w, 17);
        medallion_on_floor(w);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            shared::load_picture_in_black(w, s, PIANO_PICTURE, q12(2.5));
        }
        2 | 3 => {
            if s0 == 2 {
                events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(2.0), false);
                next_step(w);
            }
            events::draw_picture(w, s);
            say(w, s, 27);
        }
        4 => {
            events::draw_picture(w, s);
            events::show_message(w, s, true, 29, 5, 21, 0, false);
        }
        5 => {
            events::draw_picture(w, s);
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, q12(1.5), false);
        }
        6 => shared::picture(w, s, PictureCommand::Auto, KEYS_PICTURE),
        7 | 8 => {
            if s0 == 7 {
                events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(1.5), false);
                start_piano(w);
                next_step(w);
            }
            events::draw_picture(w, s);
            play_piano(w, s);
        }
        9 => {
            events::draw_picture(w, s);
            events::branch_on_flag(w, PIANO_SOLVED, 10, 19, false);
        }
        10 | 11 => {
            if s0 == 10 {
                events::screen_fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0, false);
                next_step(w);
            }
            w.harry.position[0] = q12(-100.0);
            w.harry.position[2] = q12(20.1);
            w.harry.rotation[1] = deg(-22.5);
            events::wait(w, q12(1.5), false);
            events::move_camera(w, None, q12(-97.3), q12(-2.3699), q12(21.97), 0, 0, 0, 0, true);
            events::look_camera(w, None, q12(-100.37), q12(-2.2), q12(24.53), 0, 0, 0, 0, true);
        }
        12 => {
            // It tips over from the wall on a circle of 0.12 m (the game writes the radius as an angle's number).
            events::wait(w, q12(0.5), false);
            let delta_time = w.clock.delta_time;
            let radius = deg(-43.2) as i32;
            let tilt = {
                let state = st(w);
                state.medallion_turn[0] = state.medallion_turn[0].wrapping_add(maths::mul_fixed(delta_time, q12(0.0555)) as i16);
                state.medallion_turn[0] as i32
            };
            let y = (maths::cos(&w.data, tilt).wrapping_mul(radius) >> 12).wrapping_sub(q12(2.5601));
            let z = (maths::sin(&w.data, tilt).wrapping_mul(radius) >> 12).wrapping_add(q12(23.73));
            let state = st(w);
            state.medallion_at[1] = y;
            state.medallion_at[2] = z;
        }
        13 => {
            let (delta_time, gravity) = (w.clock.delta_time, w.clock.gravity);
            let state = st(w);
            state.fall_speed = state.fall_speed.wrapping_add(gravity);
            state.medallion_turn[0] = state.medallion_turn[0].wrapping_add(maths::mul_fixed(delta_time, q12(0.75)) as i16);
            state.medallion_at[1] = state.medallion_at[1].wrapping_add(maths::mul_fixed(delta_time, state.fall_speed));
            state.medallion_at[2] = state.medallion_at[2].wrapping_add(maths::mul_fixed(delta_time, q12(-0.5)));
            if state.medallion_at[1] >= 0 {
                requests::request(w, s, MEDALLION_LANDS);
                next_step(w);
            }
        }
        14 => events::wait(w, q12(1.0), false),
        15 => {
            events::wait(w, q12(2.0), false);
            medallion_on_floor(w);
            events::move_camera(w, None, q12(-101.39), q12(-2.6099), q12(22.13), 0, 0, 0, 0, true);
            events::look_camera(w, None, q12(-98.4), q12(-0.14), q12(23.1), 0, 0, 0, 0, true);
        }
        17 => events::screen_fade(w, FADE_AUTO, false, FADE_SCREEN_BORDERS, 0, false),
        18 | 20 => crate::end_play_steps(w),
        16 | 19 | 21 => {
            if s0 != 16 {
                events::draw_picture(w, s);
            }
            events::screen_fade(w, FADE_AUTO, true, FADE_BLACK, q12(2.0), false);
        }
        _ => {
            events::screen_fade(w, FADE_START, false, FADE_BLACK, q12(2.5), false);
            back_to_play(w, s, 0);
            back_to_auto(w, true);
        }
    }
}

/// The Silver Medallion on the floor, flat.
fn medallion_on_floor(w: &mut World) {
    let state = st(w);
    state.medallion_turn[0] = MEDALLION_ON_FLOOR_TURN[0];
    state.medallion_at = MEDALLION_ON_FLOOR;
    state.medallion_turn[1] = MEDALLION_ON_FLOOR_TURN[1];
}

/// The piano set up: the cursor in the middle, no key pressed.
fn start_piano(w: &mut World) {
    let state = st(w);
    state.keys_in_order = 0;
    state.cursor_y = 0;
    state.cursor_x = 0;
}

/// The options' button `index` pressed this frame.
fn button_pressed(w: &World, index: usize) -> bool {
    w.input.pads.first().is_some_and(|p| p.pressed.any(w.options.controls[index]))
}

/// The piano played, a frame: the cursor moves with the left stick (4 pixels a frame at full tilt) and enter presses the
/// key under it: a note, or a key with blood (a dull sound, then a second one). The keys with blood pressed in the poem's
/// order solve it (the step moves on); any other key starts the order over. Cancel leaves.
fn play_piano(w: &mut World, s: &mut Services<'_>) {
    let sub = w.states.play_steps[1];
    if sub & 1 != 0 {
        match sub {
            1 => events::wait(w, q12(0.3), true),
            3 => events::wait(w, q12(0.2), true),
            5 => events::wait(w, q12(0.3), true),
            _ => {}
        }
        return;
    }
    if sub == 4 {
        requests::request(w, s, AFTER_DULL_KEY);
        crate::set_play_step_at(w, 1, 5);
        return;
    }
    w.states.play_steps[1] = 0;
    if st(w).keys_in_order == 5 {
        w.save.set_story_flag(PIANO_SOLVED);
        next_step(w);
        return;
    }
    if button_pressed(w, CANCEL) {
        next_step(w);
        return;
    }
    let (stick_x, stick_y) = shared::left_stick(w);
    let state = st(w);
    state.cursor_x = state.cursor_x.wrapping_add(shared::cursor_step(stick_x)).clamp(q12(-89.0), q12(85.0));
    state.cursor_y = state.cursor_y.wrapping_add(shared::cursor_step(stick_y)).clamp(q12(-71.0), q12(84.0));
    let (cursor_x, cursor_y) = (state.cursor_x >> 12, state.cursor_y >> 12);
    let raw = w.clock.delta_time_raw;
    w.save.count_play_time(raw);
    shared::draw_panel_cursor(w, s, cursor_x + 8, cursor_y + 8);
    if !button_pressed(w, ENTER) {
        return;
    }
    let key = key_under_cursor(cursor_x, cursor_y);
    let (wait_step, sound, at) = KEYS[key];
    crate::set_play_step_at(w, 1, wait_step);
    requests::request(w, s, sound);
    let state = st(w);
    state.cursor_x = at << 12;
    state.keys_in_order = keys_in_order_after(state.keys_in_order, key as i32);
}

/// How many keys are pressed in the poem's order after `key`: a note starts it over; the first key with blood is always
/// a first press.
fn keys_in_order_after(order: i32, key: i32) -> i32 {
    if KEYS[key as usize].0 == 1 {
        0
    } else if key == KEY_ORDER[0] {
        1
    } else if KEY_ORDER[order as usize] == key {
        order + 1
    } else {
        0
    }
}

/// The key under the cursor (pixels from the middle): the bottom half of the picture has only the white keys.
fn key_under_cursor(x: i32, y: i32) -> usize {
    if y >= 34 {
        return match x {
            x if x < -64 => 0,
            x if x < -39 => 2,
            x if x < -14 => 4,
            x if x < 11 => 5,
            x if x < 36 => 7,
            x if x < 61 => 9,
            _ => 11,
        };
    }
    (0..11).find(|&i| x < KEY_ENDS[i]).unwrap_or(11)
}

// ---- The locker room ------------------------------------------------------------------------------------------------

/// The track asked for taken once its read is done.
fn take_track(w: &mut World, s: &mut Services<'_>) {
    if let Some(asked) = script(w).track_read.take() {
        let track = s.loads.take::<Cutscene>(asked.load);
        script(w).track = track;
    }
}

/// Moves the locker's track on at `speed` keyframes a second up to `end`, kept from `start` on; the next step at the end.
fn advance_from(w: &mut World, speed: i32, start: i32, end: i32) {
    shared::advance_timer(w, speed, end, true);
    script(w).time = script(w).time.max(start);
}

/// The rattling locker opened (a cutscene's track, the skip button after the first step ends it): the track loads and the
/// cat's model while Harry stops, he puts his weapon away; the locker opens, the cat jumps out (the pad rumbles), Harry
/// startled, "Just a cat..."; the cat runs off, sounds, the picture fades. At the end Harry is put 1.1 m back from where
/// he faces, the cat is gone and he has his weapon again (unless skipped before putting it away). While it runs Harry,
/// the cat and the camera follow the track, the locker's door with them.
fn open_rattling_locker(w: &mut World, s: &mut Services<'_>) {
    if step(w) > 0 && step(w) < 20 && shared::skip_pressed(w) {
        if step(w) < 4 {
            st(w).skipped_early = true;
        }
        set_step(w, 20);
    }
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, true, FADE_CUTSCENE_BORDERS, 0, false);
                shared::read_track(w, s, LOCKER_TRACK);
                st(w).skipped_early = false;
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => {
            if map::chunks_loaded(w, s) {
                take_track(w, s);
                next_step(w);
            }
            if step(w) != 2 {
                chars::load_model(w, s, CAT);
            }
        }
        3 => events::screen_fade(w, FADE_WAIT, true, FADE_SCREEN_BORDERS, 0, false),
        4..=7 => {
            if s0 == 4 {
                script(w).time = 0;
                events::animate(w, AnimCommand::SetState, Walker::Harry, LOCKER_SCENE, false);
                w.items.held.hidden = true;
                harry::empty_hand(w);
                next_step(w);
            }
            if s0 <= 5 {
                shared::advance_timer(w, q12(12.0), q12(8.0), false);
                next_step(w);
            }
            if s0 <= 6 {
                shared::wait_then(w, s, spawn_cat);
                return;
            }
            shared::advance_timer(w, q12(12.0), q12(8.0), true);
        }
        8 | 9 => {
            if s0 == 8 {
                next_cat_state(w);
                w.save.set_story_flag(LOCKER_OPENED);
                events::animate(w, AnimCommand::SetState, Walker::Harry, STARTLED, false);
                input::start_pattern_at(w, 18, 96);
                requests::play_at(w, s, DOOR_OPENS, DOOR_SOUND_AT, 128, 0);
                requests::play_at(w, s, CAT_JUMPS, CAT_SOUND_AT, 128, 0);
                next_step(w);
            }
            advance_from(w, q12(18.0), q12(16.0), q12(33.0));
        }
        10 | 11 => {
            if s0 == 10 {
                next_cat_state(w);
                next_step(w);
            }
            advance_from(w, q12(21.0), q12(34.0), q12(48.0));
        }
        12 => {
            say(w, s, 33);
            shared::advance_timer(w, q12(20.0), q12(121.0), false);
            script(w).time = script(w).time.max(q12(49.0));
        }
        13 => advance_from(w, q12(20.0), q12(49.0), q12(121.0)),
        14 | 15 => {
            if s0 == 14 {
                requests::play_at(w, s, CAT_RUNS, CAT_RUNS_AT, 128, 0);
                chars::despawn(w, 0);
                next_step(w);
            }
            events::wait(w, q12(1.0), false);
        }
        16 | 17 => {
            if s0 == 16 {
                requests::play_at(w, s, CAT_RUNS_2, CAT_RUNS_AT, 128, 0);
                next_step(w);
            }
            events::wait(w, q12(2.0), false);
        }
        18 | 19 => {
            if s0 == 18 {
                requests::play_at(w, s, LAST_SOUND_1, LAST_SOUNDS_AT, 128, 0);
                requests::play_at(w, s, LAST_SOUND_2, LAST_SOUNDS_AT, 64, 0);
                next_step(w);
            }
            events::wait(w, q12(3.0), false);
        }
        20 => shared::fade_auto(w, true),
        _ => {
            script(w).time = -1;
            let heading = w.harry.rotation[1] as i32 + deg(180.0) as i32;
            let back_x = maths::sin(&w.data, heading).wrapping_mul(q12(1.1)) >> 12;
            let back_z = maths::cos(&w.data, heading).wrapping_mul(q12(1.1)) >> 12;
            w.harry.position[0] = w.harry.position[0].wrapping_add(back_x);
            w.harry.position[2] = w.harry.position[2].wrapping_add(back_z);
            back_to_auto(w, true);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
            w.save.set_story_flag(CAT_SEEN);
            back_to_play(w, s, 0);
            w.save.set_story_flag(LOCKER_OPENED);
            chars::despawn(w, 0);
            w.items.held.hidden = false;
            if !st(w).skipped_early {
                harry::restore_weapon(w);
            }
        }
    }
    locker_scene_follows_track(w);
}

/// The file queue empty: the cat out, its step moved on, the track's time on.
fn spawn_cat(w: &mut World, _s: &mut Services<'_>) {
    chars::spawn(w, CAT, 0, q12(-60.0), q12(18.0), 0, 3);
    next_step(w);
    shared::advance_timer(w, q12(12.0), q12(8.0), true);
    locker_scene_follows_track(w);
}

/// While the track runs: Harry, the cat (from its 16th keyframe) and the camera on it; the door swinging open once it is
/// opened, over the track's 16th to 18th keyframe.
fn locker_scene_follows_track(w: &mut World) {
    let time = script(w).time;
    if time >= 0 {
        shared::place_harry(w, HERO, time);
        if time >= q12(16.0) {
            shared::place_first(w, CAT_TRACK, time);
        }
        shared::camera_along_track(w, time);
    }
    if flag(w, LOCKER_OPENED) && !flag(w, CAT_SEEN) {
        let swing = script(w).time.wrapping_sub(q12(16.0)).min(q12(2.0));
        let angle = maths::mul_fixed(swing, deg(-4.1) as i32).wrapping_sub(deg(42.05) as i32);
        st(w).locker_door_turn = angle as i16;
    }
}

/// The cat's next control state, from its first step.
fn next_cat_state(w: &mut World) {
    let cat = first_character(w);
    cat.state_step = 0;
    cat.control_state = cat.control_state.wrapping_add(1);
}

// ---- Enemies --------------------------------------------------------------------------------------------------------

/// The place's enemy spawns: except on hard, a grey child once the chemical is taken (spawn point 0), one once the gold
/// medallion is (1) and on normal another (2); after the locker's cat, one more (3), and on easy spawn point 7 cleared.
fn set_enemy_spawns(w: &mut World, _s: &mut Services<'_>) {
    if w.save.difficulty != HARD {
        if flag(w, CHEMICAL_TAKEN) {
            chars::set_spawn_flags(w, GREY_CHILD, 0, SPAWN_FLAGS_0_1);
        }
        if flag(w, GOLD_MEDALLION_TAKEN) {
            chars::set_spawn_flags(w, GREY_CHILD, 1, SPAWN_FLAGS_0_1);
            if w.save.difficulty == NORMAL {
                chars::set_spawn_flags(w, GREY_CHILD, 2, SPAWN_FLAGS_0_1_2);
            }
        }
    }
    if flag(w, CAT_SEEN) {
        chars::set_spawn_flags(w, GREY_CHILD, 3, SPAWN_FLAGS_0_1);
        if w.save.difficulty == EASY {
            chars::set_spawn_flags(w, GREY_CHILD, 7, 0);
        }
    }
}

/// A random number in `low..=high`.
#[cfg_attr(feature = "compare", track_caller)]
fn random(w: &mut World, low: i32, high: i32) -> i32 {
    ((w.random.next_15_bits() as u32) % ((high - low + 1) as u32)) as i32 + low
}

/// The rattling locker, each frame: before it is opened its door now and then (1 in 32 frames when still) starts
/// rattling, swinging open a little and back with a knock each time it hits the frame (a sound) until it stops; once
/// opened, what is inside is shown until the scene is over, then the door stays a little open. The door and its second
/// half (turned the same) are shown.
fn rattle_locker(w: &mut World, s: &mut Services<'_>) {
    let inside = st(w).models.locker_inside;
    if !flag(w, LOCKER_OPENED) {
        if st(w).rattle == 0 && random(w, 0, 31) == 0 {
            st(w).rattle = -random(w, 2, 9);
        }
        let speed = st(w).rattle;
        if speed != 0 {
            let state = st(w);
            // A speed of 1 either way moves twice as far.
            if speed.wrapping_abs() == 1 {
                state.locker_door_turn = state.locker_door_turn.wrapping_add(speed as i16);
            }
            state.locker_door_turn = state.locker_door_turn.wrapping_add(speed as i16);
            let door = state.locker_door_turn;
            if speed > 0 {
                if door > 0 {
                    requests::play_at(w, s, LOCKER_RATTLE, RATTLE_SOUND_AT, 128, 0);
                    st(w).locker_door_turn = 0;
                    let rattle = if speed >= 8 && random(w, 0, 3) == 0 {
                        0
                    } else {
                        random(w, 0, 3).wrapping_sub(speed).wrapping_add(1)
                    };
                    st(w).rattle = rattle.min(0);
                }
            } else if (door as i32) < deg(-1.8) as i32 {
                requests::play_at(w, s, LOCKER_RATTLE, RATTLE_SOUND_AT, 128, 0);
                let r = random(w, 0, 3);
                st(w).rattle = (!r).wrapping_sub(speed).max(1);
            }
        }
    } else if !flag(w, CAT_SEEN) {
        map::add_object(w, inside, LOCKER_INSIDE_AT, [0, 0, 0]);
    } else {
        st(w).locker_door_turn = deg(-2.9);
    }
    let (door, m) = (st(w).locker_door_turn, st(w).models);
    map::add_object(w, m.locker_door, LOCKER_DOORS_AT, [0, door, 0]);
    map::add_object(w, m.locker_door_2, LOCKER_DOORS_AT, [0, door, 0]);
}

// ---- The place's objects --------------------------------------------------------------------------------------------

/// The place's objects named; the Silver Medallion up on the wall, or fallen once the piano is solved. Fewer grey children
/// on easy, more that come at once on hard.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let models = Models {
        locker_door: map::set_model_name(w, "TOBIRA00"),
        locker_door_2: map::set_model_name(w, "TOBIRA01"),
        locker_inside: map::set_model_name(w, "HAKO_HID"),
        hand: map::set_model_name(w, "HAND_HID"),
        melted_hand: map::set_model_name(w, "HAND2_HI"),
        gold_medallion: map::set_model_name(w, "PANELG_H"),
        chemical: map::set_model_name(w, CHEMICAL_OBJECT.0),
        lid_1: map::set_model_name(w, LID_1.0),
        lid_2: map::set_model_name(w, LID_2.0),
        silver_medallion: map::set_model_name(w, "SILVER_H"),
        common: COMMON_MODELS.map(|name| map::set_model_name(w, name)),
    };
    let solved = flag(w, PIANO_SOLVED);
    let state = st(w);
    state.models = models;
    state.locker_door_turn = 0;
    if solved {
        state.medallion_at = MEDALLION_ON_FLOOR;
        state.medallion_turn = MEDALLION_ON_FLOOR_TURN;
    } else {
        state.medallion_at = MEDALLION_ON_WALL;
        state.medallion_turn = [0, 0, 0];
    }
    if w.save.difficulty == EASY {
        chars::set_spawn_flags(w, GREY_CHILD, 10, 0);
    } else if w.save.difficulty == HARD {
        chars::set_spawn_flags(w, GREY_CHILD, 0, SPAWN_FLAGS_0_1);
        chars::set_spawn_flags(w, GREY_CHILD, 1, SPAWN_FLAGS_0_1);
        chars::set_spawn_flags(w, GREY_CHILD, 2, SPAWN_FLAGS_0_1);
    }
}

/// Each frame, by the 40 m chunk Harry is in: in the lab the hand statue, melted once the chemical is poured, with the
/// Gold Medallion in it until taken; the chemical until taken. The locker room's locker (`rattle_locker`). In the music
/// room a lid (its model by the Golden Sun's flag) and the Silver Medallion until taken. Once, a sound when Harry is west
/// of -138.6 m in the chunk at x -4, z 2 with the camera following him. Then the pick-ups not taken.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    let in_chunk = |cx: (i32, i32, i32, i32), cz: (i32, i32, i32, i32)| objects::in_chunk(x, cx.0, cx.1, cx.2, cx.3) && objects::in_chunk(z, cz.0, cz.1, cz.2, cz.3);
    let m = st(w).models;
    if in_chunk((1, -2, -1, -2), (1, 3, -1, 3)) {
        if flag(w, HAND_MELTED) {
            if !flag(w, GOLD_MEDALLION_TAKEN) {
                map::add_object(w, m.gold_medallion, HAND_AT, [0, 0, 0]);
            }
            map::add_object(w, m.melted_hand, HAND_AT, [0, 0, 0]);
        } else {
            map::add_object(w, m.hand, HAND_AT, [0, 0, 0]);
        }
    }
    if in_chunk((1, -3, -1, -3), (1, 3, -1, 3)) && !flag(w, CHEMICAL_TAKEN) {
        map::add_object(w, m.chemical, CHEMICAL_OBJECT.1, [0, 0, 0]);
    }
    if in_chunk((1, -2, -1, -2), FIRST) {
        rattle_locker(w, s);
    }
    if in_chunk((1, -3, -1, -3), FIRST) {
        let (model, at) = if flag(w, GOLDEN_SUN_PLACED) { (m.lid_1, LID_1.1) } else { (m.lid_2, LID_2.1) };
        map::add_object(w, model, at, [0, 0, 0]);
        if !flag(w, SILVER_MEDALLION_TAKEN) {
            let (at, turn) = (st(w).medallion_at, st(w).medallion_turn);
            map::add_object(w, m.silver_medallion, at, turn);
        }
    }
    if !flag(w, SOUND_PLAYED) && in_chunk((1, -4, -1, -4), (1, 2, -1, 2)) && x < q12(-138.5999) && w.camera.moved_smoothly() == mode::CHASE {
        requests::play_at(w, s, ONCE_SOUND, ONCE_SOUND_AT, 255, requests::ANY_DISTANCE);
        w.save.set_story_flag(SOUND_PLAYED);
    }
    objects::show_pickups(w, &m.common, &GROUND_PICKUPS);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;
    use crate::events::testing::{map0_s00, world};
    use crate::input::Pad;
    use crate::records::maps::Map;
    use crate::{PlayState, states};
    use engine::controller::Buttons;

    fn school_world() -> World {
        let mut w = world(Map { name: NAME.into(), ..map0_s00() });
        w.map.name = NAME.into();
        crate::maps::start_state(&mut w);
        states::set_play_state(&mut w, PlayState::EventCall);
        w
    }

    /// The keys under the cursor: the top half by the key ends; the bottom half only the white keys.
    #[test]
    fn keys_of_the_piano() {
        assert_eq!(key_under_cursor(-80, 0), 0);
        assert_eq!(key_under_cursor(-60, 0), 1);
        assert_eq!(key_under_cursor(60, 0), 10);
        assert_eq!(key_under_cursor(80, 0), 11);
        assert_eq!(key_under_cursor(-40, 40), 2);
        assert_eq!(key_under_cursor(70, 40), 11);
    }

    /// The five keys with blood in the poem's order solve the piano; a note in between starts it over.
    #[test]
    fn the_order_of_the_keys() {
        assert_eq!(KEY_ORDER.iter().fold(0, |order, &key| keys_in_order_after(order, key)), 5);
        assert_eq!(keys_in_order_after(keys_in_order_after(0, 2), 3), 0);
    }

    /// The piano played for real: the cursor put over each key with blood in the poem's order and enter pressed (each
    /// key's waits run down): five in order and the next frame the puzzle is solved and the step moves on.
    #[test]
    fn the_piano_solved() {
        let mut w = school_world();
        w.options.controls[ENTER] = Buttons::SOUTH;
        w.options.controls[CANCEL] = Buttons::EAST;
        w.clock.delta_time_raw = q12(1.0);
        w.states.play_steps[0] = 8;
        with_services(Path::new("/nonexistent"), |s| {
            for key in KEY_ORDER {
                let x = if key == 0 { -80 } else { (KEY_ENDS[key as usize - 1] + KEY_ENDS[key as usize]) / 2 };
                st(&mut w).cursor_x = x << 12;
                w.input.pads = vec![Pad { pressed: Buttons::SOUTH, ..Pad::default() }];
                play_piano(&mut w, s);
                w.input.pads = vec![Pad::default()];
                for _ in 0..8 {
                    if w.states.play_steps[1] != 0 {
                        play_piano(&mut w, s);
                    }
                }
                assert_eq!(w.states.play_steps[1], 0, "key {key}: its waits over");
            }
            assert_eq!(st(&mut w).keys_in_order, 5);
        });
        assert!(w.save.story_flag(PIANO_SOLVED));
        assert_eq!(w.states.play_steps[0], 9);
    }

    /// The Silver Medallion falls until the floor: the step moves on once it lands; the skip's rest puts it flat.
    #[test]
    fn the_medallion_falls() {
        let mut w = school_world();
        st(&mut w).medallion_at = MEDALLION_ON_WALL;
        w.clock.delta_time = 136;
        w.clock.gravity = 2675;
        w.states.play_steps[0] = 13;
        with_services(Path::new("/nonexistent"), |s| {
            for _ in 0..120 {
                if w.states.play_steps[0] == 13 {
                    event(&mut w, s, 9);
                }
            }
        });
        assert_eq!(w.states.play_steps[0], 14);
        assert!(st(&mut w).medallion_at[1] >= 0);
        medallion_on_floor(&mut w);
        assert_eq!(st(&mut w).medallion_at, MEDALLION_ON_FLOOR);
    }

    /// The place starts with no time on the locker's track.
    #[test]
    fn no_time_on_the_track() {
        let mut w = school_world();
        assert_eq!(script(&mut w).time, -1);
        with_services(Path::new("/nonexistent"), |s| event(&mut w, s, 99));
    }
}
