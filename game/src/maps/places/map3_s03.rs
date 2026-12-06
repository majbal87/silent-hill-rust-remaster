// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The place map3_s03: the other hospital, room 302, the plates.
//!
//! A door with four square indentations takes the plates (Turtle, Hatter, Cat, Queen): with a plate used on it the door's
//! picture shows and a cursor picks the indentation to set it in; with none, one to take a plate back out. Each plate in
//! each indentation is a story flag; the four in their own places mark the door on the map. The poem, the lithographs,
//! the empty bird cage and the steel plate on the wall are pictures with a message; the video tape plays in the VCR;
//! the blood pack is thrown down to lure what drinks; the pick-ups lie about.
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. The
//! place's values from frame to frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map3_s03.rs and Version 1's (their maths, branches, order and values), the place's file on
//! the player's disc (its event table's functions, the character kinds, the common pick-ups' places, the door's spots).
//!
//! The file's table of event functions, by their place in it:
//!     0: map1_s01::door_jammed,map4_s01::door_jammed
//!     1: map1_s01::door_locked
//!     2: map1_s01::door_unlocked
//!     3: map3_s03::take_common_pickup
//!     4: map3_s03::take_hatter_plate
//!     5: map3_s03::take_cat_plate
//!     6: map3_s03::take_turtle_plate
//!     7: map3_s03::plate_door
//!     8: map3_s03::look_at_poem
//!     9: map3_s03::look_at_lithograph
//!     10: map3_s03::look_at_slate
//!     11: map3_s03::stop_and_go_on (no event of the table calls it)
//!     12: map3_s03::play_video_tape
//!     13: map3_s03::take_blood_pack
//!     14: map3_s03::take_alcohol
//!     15: map3_s03::take_lighter
//!     16: map3_s03::take_storeroom_key
//!     17: map3_s03::throw_blood_pack
//!     18: map3_s03::look_at_cage
//!     19: map3_s03::look_at_steel_plate
//!     20: elevator::elevator

use engine::Services;
use engine::draw2d::{Blend, Rect};

use crate::effects::blood;
use crate::events::{
    self, AnimCommand, CommonPickup, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START, ItemCommand, PictureCommand,
    Walker,
};
use crate::maps::elevator;
use crate::maps::inspect;
use crate::maps::objects::{self, ByFlag, LyingPickup, cell};
use crate::maps::pickups::{self, Pickup};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared::{self, Script, back_to_play, deg, flag, next_step, q12, say, script, set_step, step};
use crate::maps::doors;
use crate::maps::{MapState, clear_story_flag};
use crate::maths::Vector;
use crate::physics::{FLAG_OBJECTS, FLAG_OBJECTS_ALT};
use crate::play::MUSIC_PAUSE;
use crate::sound::requests;
use crate::{World, chars, harry, items, map};

// ---- Story flags ----------------------------------------------------------------------------------------------------

const TURTLE_TAKEN: i32 = 242;
const HATTER_TAKEN: i32 = 243;
const CAT_TAKEN: i32 = 244;
const BLOOD_PACK_TAKEN: i32 = 249;
const ALCOHOL_TAKEN: i32 = 251;
const LIGHTER_TAKEN: i32 = 252;
const STOREROOM_KEY_TAKEN: i32 = 255;
const FIRST_AID_KIT_TAKEN: i32 = 682;
const HEALTH_DRINK_TAKEN: i32 = 683;
const HANDGUN_BULLETS_TAKEN: i32 = 684;
const FIRST_AID_KIT_2_TAKEN: i32 = 685;
const SHOTGUN_SHELLS_TAKEN: i32 = 686;
const BLOOD_PACK_THROWN: i32 = 250;
const TAPE_PLAYED: i32 = 254;
/// Plate `p` in indentation `i`: flag 265 + `i` + 4 `p`; all four in their own indentations mark the door on the map.
const PLATE_IN_PLACE: i32 = 265;
const PLATES_IN_ORDER: i32 = 1577;
/// The sound heard once the Turtle plate is taken.
const PANEL_SOUND_HEARD: i32 = 239;

// ---- The plate door ---------------------------------------------------------------------------------------------------

/// No plate in an indentation.
const EMPTY: u8 = 8;
/// The door picture's eight spots, 28 pixels square (x and y from the picture's top left): the four indentations, then
/// four that take no plate; and each plate's row on the picture, beside it (x 320 on), by the plate's number (0 Turtle,
/// 1 Hatter, 2 Cat, 3 Queen).
const SPOTS: [(u8, u8); 8] = [(207, 42), (207, 166), (84, 166), (84, 42), (146, 33), (216, 104), (146, 174), (75, 104)];
const PLATE_ROWS: [u8; 4] = [128, 0, 64, 192];
const SPOT_SIZE: i32 = 28;
const PLATES_X: i32 = 320;

// ---- Files ------------------------------------------------------------------------------------------------------------

const DOOR_PICTURE: i32 = 1814;
const POEM_PICTURE: i32 = 1930;
const LITHOGRAPH_PICTURE: i32 = 1885;
const SLATE_PICTURE: i32 = 1886;
const TAPE_PICTURE: i32 = 1883;
const CAGE_PICTURE: i32 = 1806;
const STEEL_PLATE_PICTURE: i32 = 1837;

// ---- Items, sounds, messages, animations ----------------------------------------------------------------------------

const TURTLE: u8 = 103;
const HATTER: u8 = 104;
const CAT: u8 = 105;
const BLOOD_PACK: u8 = 107;
const ALCOHOL: u8 = 108;
const LIGHTER: u8 = 109;
const VIDEO_TAPE: u8 = 110;
const STOREROOM_KEY: u8 = 74;
const BLOOD_PACK_PROP: i32 = 169;

const DOOR_LOCKED: i32 = 1344;
const PLATE_MOVED: i32 = 1524;
const PLATES_DONE: i32 = 1343;
const VCR: i32 = 1526;
const STOP_VOICE: i32 = 19;
const ROOM_SOUND_1: i32 = 1525;
const ROOM_SOUND_2: i32 = 1527;
const PANEL_SOUND: i32 = 1528;
/// A sound played as loud anywhere.
const ANY_DISTANCE: i32 = 2;

const LOCKED: i32 = 12;
const HATTER_HERE: i32 = 15;
const CAT_HERE: i32 = 16;
const TURTLE_HERE: i32 = 17;
const POEM: i32 = 18;
const TAPE_VOICE: i32 = 27;
const BLOOD_PACK_HERE: i32 = 40;
const ALCOHOL_HERE: i32 = 41;
const LIGHTER_HERE: i32 = 42;
const STOREROOM_KEY_HERE: i32 = 43;
const LITHOGRAPH: i32 = 44;
const SLATE: i32 = 45;
const WHERE_TO_SET: i32 = 47;
const CANT_SET: i32 = 48;
const WHICH_TO_REMOVE: i32 = 49;
const CANT_REMOVE: i32 = 50;
const INDENTATIONS: i32 = 51;
const EMPTY_CAGE: i32 = 53;
const STEEL_PLATE: i32 = 55;
/// The tape's voice commands, by spoken line (the place's file).
const VOICE_COMMANDS: [u16; 2] = [4659, 0];

const PLAYS_TAPE: i32 = 146;
const AFTER_TAPE: i32 = 147;
const HOLDS_BLOOD_PACK: i32 = 154;
const THROWS_BLOOD_PACK: i32 = 51;

/// Which controller action: enter, cancel.
const ENTER: usize = 0;
const CANCEL: usize = 1;

// ---- The map's places (the place's file) ------------------------------------------------------------------------------

const VCR_PLACE: Vector = [-256409, -2048, -241664];
const BLOOD_PLACE: Vector = [-580403, 0, 246579];
const POOL_1_PLACE: Vector = [-579584, 0, 251494];
const POOL_2_PLACE: Vector = [-579584, 0, 251289];
const PANEL_SOUND_PLACE: Vector = [-573440, -4915, -96256];

const SAVE_POINT: &str = "PAD_NEAR";
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];
const DOOR_NAMES: [&str; 6] = ["DR1L_HID", "DR1R_HID", "DR3L_HID", "DR3R_HID", "DR2L_HID", "DR2R_HID"];
const PLATE_NAMES: [&str; 4] = ["BLUE_HID", "GREEN_HI", "YELLOW_H", "RED_HIDE"];
const THROWN_BLOOD_NAME: &str = "BLOOD_HI";
/// Where the double doors stand, x and z shut.
const DOORS_X: i32 = q12(19.1);
const DOORS_Z: i32 = q12(59.1);

/// The objects shown by their cell and flags: the Hatter plate, the Cat plate, the panel with the Turtle plate, the
/// lighter, the alcohol, the storeroom key, the blood pack, the save point.
const OBJECTS: &[ByFlag] = &[
    ByFlag { name: "PLATE_HI", at: [q12(-140.15), 0, q12(59.75)], turn: [0, deg(180.0), 0], cells: &[cell(12, 18)], needs: 0, hidden_by: HATTER_TAKEN },
    ByFlag { name: "PLATE_HI", at: [q12(-20.0), 0, q12(-19.2)], turn: [0, 0, 0], cells: &[cell(15, 15)], needs: 0, hidden_by: CAT_TAKEN },
    ByFlag { name: "PANEL_HI", at: [q12(-140.0), 0, q12(-20.0)], turn: [0, deg(90.0), 0], cells: &[cell(12, 15)], needs: 0, hidden_by: TURTLE_TAKEN },
    ByFlag { name: "LIGHTER_", at: [q12(-100.7), 0, q12(57.95)], turn: [0, deg(180.0), 0], cells: &[cell(13, 18)], needs: 0, hidden_by: LIGHTER_TAKEN },
    ByFlag { name: "ALCOHOL_", at: [q12(-60.8), 0, q12(21.6)], turn: [0, 0, 0], cells: &[cell(14, 17)], needs: 0, hidden_by: ALCOHOL_TAKEN },
    ByFlag { name: "KEY_HIDE", at: [q12(-99.2), 0, q12(22.55)], turn: [0, 0, 0], cells: &[cell(13, 17)], needs: 0, hidden_by: STOREROOM_KEY_TAKEN },
    ByFlag { name: "BLOOD_NE", at: [q12(-57.45), q12(-0.9), q12(-21.05)], turn: [0, deg(90.0), 0], cells: &[cell(14, 15)], needs: 0, hidden_by: BLOOD_PACK_TAKEN },
    ByFlag { name: SAVE_POINT, at: [q12(-58.6104), q12(-1.0), q12(-59.1241)], turn: [0, deg(9.0), 0], cells: &[cell(14, 14)], needs: 0, hidden_by: 0 },
];

/// The pick-ups lying about.
const GROUND_PICKUPS: [LyingPickup; 5] = [
    LyingPickup { x: (1, -1, 0, 0), z: (0, 0, -1, 1), taken: FIRST_AID_KIT_TAKEN, model: 0, at: [-75366, -1638, 84582], turn: [0, 0, 0] },
    LyingPickup { x: (1, -3, -1, -3), z: (1, -2, -1, -2), taken: HEALTH_DRINK_TAKEN, model: 1, at: [-414515, -4096, -238387], turn: [0, 0, 0] },
    LyingPickup { x: (1, -2, -1, -2), z: (1, -1, 0, 0), taken: HANDGUN_BULLETS_TAKEN, model: 3, at: [-256204, -3686, -86835], turn: [0, 0, 0] },
    LyingPickup { x: (1, -2, -1, -2), z: (1, -1, 0, 0), taken: FIRST_AID_KIT_2_TAKEN, model: 0, at: [-235110, -3686, -70451], turn: [0, 0, 0] },
    LyingPickup { x: (1, -2, -1, -2), z: (1, -2, -1, -2), taken: SHOTGUN_SHELLS_TAKEN, model: 5, at: [-251494, -2867, -247603], turn: [0, 0, 0] },
];

/// The pick-ups by map point.
const PICKUPS: [Pickup; 5] = [
    Pickup { point: 126, kind: CommonPickup::FirstAidKit, flag: FIRST_AID_KIT_TAKEN },
    Pickup { point: 127, kind: CommonPickup::HealthDrink, flag: HEALTH_DRINK_TAKEN },
    Pickup { point: 128, kind: CommonPickup::HandgunBullets, flag: HANDGUN_BULLETS_TAKEN },
    Pickup { point: 129, kind: CommonPickup::FirstAidKit, flag: FIRST_AID_KIT_2_TAKEN },
    Pickup { point: 130, kind: CommonPickup::ShotgunShells, flag: SHOTGUN_SHELLS_TAKEN },
];

/// Each plate set in the door: the x where it sits in indentations `x_at` (else the other x) and the y where it sits in
/// indentations `y_at` (else the other y), each a pair of indentations.
const PLATE_PLACES: [((i32, i32), i32, i32, (i32, i32), i32, i32); 4] = [
    ((0, 1), q12(-20.0), q12(-19.6), (0, 3), 0, q12(0.4)),
    ((0, 1), q12(-20.0), q12(-19.6), (1, 2), 0, q12(-0.4)),
    ((2, 3), q12(-20.0), q12(-20.4), (1, 2), 0, q12(-0.4)),
    ((2, 3), q12(-20.0), q12(-20.4), (0, 3), 0, q12(0.4)),
];

/// The characters on this place, each kind's update.
const CHARACTERS: &[(i32, chars::Update)] = &[
    (16, chars::Update::PuppetNurse),
    (17, chars::Update::PuppetNurse),
    (18, chars::Update::PuppetDoctor),
    (19, chars::Update::PuppetDoctor),
    (21, chars::Update::Bloodsucker),
];

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub script: Script,
    /// The door: which plate is in each indentation (`EMPTY` none), the plate being set or the indentation one moves in
    /// or out of, how many hold one; the cursor (4096ths of a pixel from the middle); a plate's fade.
    slots: [u8; 4],
    held: u8,
    plates_in: u8,
    cursor_x: i32,
    cursor_y: i32,
    plate_fade: i16,
    /// The tape's spoken line.
    voice_line: u8,
    /// The blood pools by the Hatter plate laid, until Harry leaves its chunk; Harry in that chunk.
    pools_laid: bool,
    in_hatter_room: bool,
    /// The objects' models.
    door_models: [usize; 6],
    plate_models: [usize; 4],
    object_models: Vec<usize>,
    common_models: [usize; 6],
    thrown_blood_model: usize,
}

/// The place's name.
pub const NAME: &str = "map3_s03";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    event: Some(event),
    waits_for_loads: Some(shared::waits_for_loads),
    resume: Some(shared::resume),
    characters: CHARACTERS,
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map3S03(Box::default())
}

/// The place's state.
fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map3S03(_)) {
        w.maps = MapState::Map3S03(Box::default());
    }
    match &mut w.maps {
        MapState::Map3S03(state) => state,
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
        4 => events::take_item(w, s, HATTER, 1, HATTER_TAKEN, HATTER_HERE),
        5 => events::take_item(w, s, CAT, 1, CAT_TAKEN, CAT_HERE),
        6 => events::take_item(w, s, TURTLE, 1, TURTLE_TAKEN, TURTLE_HERE),
        7 => plate_door(w, s),
        8 => look_at(w, s, Some(104), POEM_PICTURE, POEM),
        9 => look_at(w, s, Some(104), LITHOGRAPH_PICTURE, LITHOGRAPH),
        10 => look_at(w, s, Some(96), SLATE_PICTURE, SLATE),
        11 => stop_and_go_on(w, s),
        12 => play_video_tape(w, s),
        13 => events::take_item(w, s, BLOOD_PACK, 1, BLOOD_PACK_TAKEN, BLOOD_PACK_HERE),
        14 => events::take_item(w, s, ALCOHOL, 1, ALCOHOL_TAKEN, ALCOHOL_HERE),
        15 => events::take_item(w, s, LIGHTER, 1, LIGHTER_TAKEN, LIGHTER_HERE),
        16 => events::take_item(w, s, STOREROOM_KEY, 1, STOREROOM_KEY_TAKEN, STOREROOM_KEY_HERE),
        17 => throw_blood_pack(w, s),
        18 => look_at(w, s, None, CAGE_PICTURE, EMPTY_CAGE),
        19 => look_at(w, s, Some(112), STEEL_PLATE_PICTURE, STEEL_PLATE),
        20 => elevator::run(w, s, &elevator::HOSPITAL),
        _ => {}
    }
}

/// A picture on the wall with its message, the picture dimmed to `level` where it asks.
fn look_at(w: &mut World, s: &mut Services<'_>, level: Option<u8>, picture: i32, message: i32) {
    if level.is_some() {
        w.events.pictures.level = level;
    }
    inspect::show_message_over_picture(w, s, picture, 0, 0, message);
}

/// Harry stops and is given his control back at once (no event of the table calls it).
fn stop_and_go_on(w: &mut World, s: &mut Services<'_>) {
    if step(w) == 0 {
        harry::freeze(w, s);
        next_step(w);
    }
    back_to_play(w, s, 0);
}

// ---- The plate door ---------------------------------------------------------------------------------------------------

/// Whether controller action `action` was pressed this frame.
fn pressed(w: &World, action: usize) -> bool {
    w.input.pads.first().is_some_and(|p| p.pressed.any(w.options.controls[action]))
}

/// The door's picture with the plates in its indentations (a 28-pixel sprite each, opaque, from the strip beside the
/// picture in the file's second colours). Plate `chosen`, and with `fade` above 0 the indentation `chosen` from the
/// door's own picture in its own colours, shows at `fade` (4096ths; 1.0 and up as the others, 0 and below not at
/// all): the patch taken from the picture, the plate added, so the indentation crosses over to the plate. The game's
/// display list draws the patch first and the plates over it; the fades of what is under them follow the same order.
fn draw_plates(w: &mut World, s: &mut Services<'_>, chosen: i32, fade: i32) {
    events::picture(w, s, PictureCommand::Draw, 0, false);
    let (read, second) = (w.events.pictures.first, w.events.pictures.second);
    if fade > 0 && st(w).held != EMPTY {
        let (x, y) = SPOTS[chosen as usize];
        let (blend, level) = if fade < q12(1.0) { (Blend::Subtract, (fade >> 5) as u8) } else { (Blend::Opaque, 128) };
        let src = Rect { x: x as i32, y: y as i32, width: SPOT_SIZE, height: SPOT_SIZE };
        events::draw_picture_part(w, s, read, src, x as i32 - 160, y as i32 - 120, blend, level);
    }
    for i in (0..4).rev() {
        let plate = st(w).slots[i];
        if plate == EMPTY {
            continue;
        }
        let fading = i as i32 == chosen && fade < q12(1.0);
        if fading && fade <= 0 {
            continue;
        }
        let (blend, level) = if fading { (Blend::Add, (fade >> 5) as u8) } else { (Blend::Opaque, 128) };
        let (x, y) = SPOTS[i];
        let src = Rect { x: PLATES_X, y: PLATE_ROWS[plate as usize] as i32, width: SPOT_SIZE, height: SPOT_SIZE };
        events::draw_picture_part(w, s, second, src, x as i32 - 160, y as i32 - 120, blend, level);
    }
}

/// The plate door. With no plate used and none in it: the locked sound at the door, "It's locked.". Else the picture
/// fades out and the door's picture loads with the plates in it (from the flags), the music paused. With a plate used:
/// "Where do you want to set the plate?" and a cursor; enter on an empty indentation sets the plate in it (its flag; the
/// four in order mark the map and a sound), fading in; enter elsewhere: "Can't set the plate there."; cancel gives the
/// plate back. With none used: "Which plate do you want to remove?" and a cursor; enter on a plate gives it back and fades
/// it out; on a spot with none: "Can't remove that plate."; cancel ends it. With none in it and none used: "There are 4
/// square indentations on the door.". Then the picture fades out and Harry is free.
pub fn plate_door(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 => {
            harry::freeze(w, s);
            let any_in = (0..16).any(|i| flag(w, PLATE_IN_PLACE + i));
            if w.events.last_used_item != 0 || any_in {
                set_step(w, 4);
            } else {
                next_step(w);
            }
        }
        1 | 2 => {
            if now == 1 {
                let at = shared::at_event_point(w);
                requests::play_at(w, s, DOOR_LOCKED, at, 128, 0);
                next_step(w);
            }
            events::wait(w, q12(0.2), false);
        }
        3 => say(w, s, LOCKED),
        4 => shared::fade_auto(w, true),
        5 | 6 => {
            if now == 5 {
                w.sound.requests.music_flags |= MUSIC_PAUSE;
                read_door_pictures(w, s);
                shared::wait_then(w, s, door_read);
                return;
            }
            door_fading_in(w, s);
        }
        7 => {
            draw_plates(w, s, EMPTY as i32, 0);
            say(w, s, WHERE_TO_SET);
        }
        8 => {
            draw_plates(w, s, EMPTY as i32, 0);
            move_cursor(w, s);
            if pressed(w, ENTER) {
                if let Some(i) = spot_at_cursor(w) {
                    if i >= 4 || st(w).slots[i as usize] != EMPTY {
                        set_step(w, 10);
                    } else {
                        set_plate(w, s, i);
                    }
                }
            } else if pressed(w, CANCEL) {
                let held = st(w).held;
                events::item_command(w, s, ItemCommand::Add, held + TURTLE, 1, false);
                set_step(w, 16);
            }
        }
        9 => {
            let (held, fade) = (st(w).held as i32, st(w).plate_fade as i32);
            draw_plates(w, s, held, fade);
            st(w).plate_fade = st(w).plate_fade.wrapping_add(0x40);
            if st(w).plate_fade as i32 >= q12(1.2) {
                if flag(w, PLATES_IN_ORDER) {
                    requests::request(w, s, PLATES_DONE);
                }
                set_step(w, 16);
            }
        }
        10 => {
            draw_plates(w, s, EMPTY as i32, 0);
            say(w, s, CANT_SET);
            if step(w) != 10 {
                set_step(w, 8);
            }
        }
        11 => {
            draw_plates(w, s, EMPTY as i32, 0);
            say(w, s, WHICH_TO_REMOVE);
        }
        12 => {
            draw_plates(w, s, EMPTY as i32, 0);
            move_cursor(w, s);
            if pressed(w, ENTER) {
                if let Some(i) = spot_at_cursor(w) {
                    if i >= 4 {
                        set_step(w, 14);
                    } else if st(w).slots[i as usize] != EMPTY {
                        take_plate(w, s, i);
                    }
                }
            } else if pressed(w, CANCEL) {
                set_step(w, 16);
            }
        }
        13 => {
            let (held, fade) = (st(w).held as i32, st(w).plate_fade as i32);
            draw_plates(w, s, held, fade);
            st(w).plate_fade = st(w).plate_fade.wrapping_sub(0x40);
            if st(w).plate_fade as i32 <= q12(-0.2) {
                let state = st(w);
                state.slots[state.held as usize] = EMPTY;
                set_step(w, 16);
            }
        }
        14 => {
            draw_plates(w, s, EMPTY as i32, 0);
            say(w, s, CANT_REMOVE);
            if step(w) != 14 {
                set_step(w, 12);
            }
        }
        15 => {
            say(w, s, INDENTATIONS);
            draw_plates(w, s, EMPTY as i32, 0);
        }
        16 => {
            draw_plates(w, s, EMPTY as i32, 0);
            shared::fade_auto(w, true);
        }
        _ => {
            back_to_play(w, s, 0);
            events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
        }
    }
}

/// The door's picture asked for, and its second colours (the same file's: read once).
fn read_door_pictures(w: &mut World, s: &mut Services<'_>) {
    events::read_picture(w, s, DOOR_PICTURE);
    let name = format!("{}.1", w.data.record_name(DOOR_PICTURE));
    w.events.pictures.second = Some(w.files.request_picture(s.loads, &name));
}

/// The wait for the door's picture over: the plates' places from their flags, then step 6's work.
fn door_read(w: &mut World, s: &mut Services<'_>) {
    let mut plates_in = 0;
    let mut slots = [EMPTY; 4];
    for (i, slot) in slots.iter_mut().enumerate() {
        if let Some(p) = (0..4).find(|&p| flag(w, PLATE_IN_PLACE + i as i32 + p * 4)) {
            *slot = p as u8;
            plates_in += 1;
        }
    }
    let state = st(w);
    state.plates_in = plates_in;
    state.slots = slots;
    state.cursor_x = 0;
    state.cursor_y = 0;
    state.held = EMPTY;
    next_step(w);
    door_fading_in(w, s);
}

/// The door's picture fading in; when it is, the question asked or the door's empty indentations told.
fn door_fading_in(w: &mut World, s: &mut Services<'_>) {
    shared::fade_auto(w, false);
    draw_plates(w, s, EMPTY as i32, 0);
    if step(w) != 6 {
        let used = w.events.last_used_item;
        if used != 0 {
            set_step(w, 7);
            st(w).held = used.wrapping_sub(TURTLE);
        } else if st(w).plates_in == 0 {
            set_step(w, 15);
        } else {
            set_step(w, 11);
        }
    }
}

/// The cursor moved by the left stick, within 100 pixels of the middle; the play time counted; the cursor drawn.
fn move_cursor(w: &mut World, s: &mut Services<'_>) {
    let (x, y) = shared::left_stick(w);
    let state = st(w);
    state.cursor_x = state.cursor_x.wrapping_add(shared::cursor_step(x)).clamp(q12(-100.0), q12(100.0));
    state.cursor_y = state.cursor_y.wrapping_add(shared::cursor_step(y)).clamp(q12(-100.0), q12(100.0));
    let (cx, cy) = ((state.cursor_x >> 12) + 8, (state.cursor_y >> 12) + 8);
    let raw = w.clock.delta_time_raw;
    w.save.count_play_time(raw);
    shared::draw_panel_cursor(w, s, cx, cy);
}

/// The first of the door's spots under the cursor.
fn spot_at_cursor(w: &mut World) -> Option<i32> {
    let state = st(w);
    let (x, y) = (state.cursor_x >> 12, state.cursor_y >> 12);
    SPOTS.iter().position(|&(sx, sy)| {
        let (left, top) = (sx as i32 - 160, sy as i32 - 120);
        left <= x && x < left + SPOT_SIZE && top <= y && y < top + SPOT_SIZE
    }).map(|i| i as i32)
}

/// The plate held set in empty indentation `i`: its flag, the fade in from 0, the sound; all four in their own
/// indentations mark the map.
fn set_plate(w: &mut World, s: &mut Services<'_>, i: i32) {
    let state = st(w);
    let held = state.held;
    state.slots[i as usize] = held;
    state.held = i as u8;
    state.plate_fade = 0;
    let in_order = (0..4).all(|j| state.slots[j as usize] as i32 == j);
    events::set_story_flag(w, held as i32 * 4 + i + PLATE_IN_PLACE);
    requests::request(w, s, PLATE_MOVED);
    set_step(w, 9);
    if in_order {
        events::set_story_flag(w, PLATES_IN_ORDER);
    }
}

/// The plate in indentation `i` taken back: into the items, its flag cleared, the fade out from 1.0, the sound.
fn take_plate(w: &mut World, s: &mut Services<'_>, i: i32) {
    let plate = st(w).slots[i as usize];
    if plate < 4 {
        events::item_command(w, s, ItemCommand::Add, TURTLE + plate, 1, false);
    }
    clear_story_flag(w, plate as i32 * 4 + i + PLATE_IN_PLACE);
    let state = st(w);
    state.held = i as u8;
    state.plate_fade = q12(1.0) as i16;
    set_step(w, 13);
    requests::request(w, s, PLATE_MOVED);
}

// ---- The video tape and the blood pack --------------------------------------------------------------------------------

/// The video tape played in the VCR: Harry is placed at it and puts it in (the VCR's sound after 2.5 s), the tape's
/// picture fades in and its broken voice plays line by line (skip or cancel stops it); the picture fades out, Harry takes
/// the tape out (the VCR's sound again) and has it back; the tape marked played.
pub fn play_video_tape(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                events::picture(w, s, PictureCommand::Read, TAPE_PICTURE, false);
                st(w).voice_line = 0;
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 | 3 => {
            if now == 2 {
                events::animate(w, AnimCommand::SetState, Walker::Harry, PLAYS_TAPE, false);
                events::screen_fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0, false);
                w.harry.position[0] = q12(-62.38);
                w.harry.position[2] = q12(-59.66);
                w.harry.rotation[1] = deg(320.9);
                events::move_camera(w, None, q12(-61.03), q12(-2.14), q12(-62.3), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(-62.93), q12(-0.95), q12(-58.99), 0, 0, 0, 0, true);
                next_step(w);
            }
            events::wait(w, q12(2.5), false);
        }
        4 | 5 => {
            if now == 4 {
                requests::play_at(w, s, VCR, VCR_PLACE, 128, 0);
                next_step(w);
            }
            shared::fade_auto(w, true);
        }
        6 => events::picture(w, s, PictureCommand::AwaitRead, 0, false),
        7 => {
            shared::fade_auto(w, false);
            events::picture(w, s, PictureCommand::Draw, 0, false);
        }
        8 | 9 => {
            if now == 8 {
                next_step(w);
            }
            let line = st(w).voice_line;
            let line = events::show_spoken_message(w, s, TAPE_VOICE, &VOICE_COMMANDS, line);
            st(w).voice_line = line;
            events::picture(w, s, PictureCommand::Draw, 0, false);
            if step(w) == 9 && (shared::skip_pressed(w) || pressed(w, CANCEL)) {
                crate::sound::request(w, s, STOP_VOICE);
                next_step(w);
            }
        }
        10 => {
            shared::fade_auto(w, true);
            events::picture(w, s, PictureCommand::Draw, 0, false);
        }
        11 => {
            events::animate(w, AnimCommand::SetState, Walker::Harry, AFTER_TAPE, false);
            next_step(w);
        }
        12 | 13 => {
            if now == 12 {
                events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
                events::screen_fade(w, FADE_START, false, FADE_BLACK, 0, false);
                next_step(w);
            }
            events::wait(w, q12(0.5), false);
        }
        14 | 15 => {
            if now == 14 {
                requests::play_at(w, s, VCR, VCR_PLACE, 128, 0);
                next_step(w);
            }
            events::unlock_and_play_to_end(w, Walker::Harry);
        }
        _ => {
            back_to_play(w, s, 0);
            events::set_story_flag(w, TAPE_PLAYED);
            shared::back_to_auto(w, false);
            events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
            events::item_command(w, s, ItemCommand::Add, VIDEO_TAPE, 1, false);
        }
    }
}

/// The blood pack thrown: Harry is placed with it in his hand and the camera on him; 1.5 s; the characters in the first
/// three places told the pack is down (their control state 4), he throws it (blood spattered twice at the spot it lands),
/// his weapon back; 1.5 s, the throw marked, 2 s with the camera on the spot, then he is free.
pub fn throw_blood_pack(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                events::screen_fade(w, FADE_START, true, FADE_SCREEN_BORDERS, 0, false);
                crate::fade::fade_in_default_speed(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => {
            w.harry.position = [q12(-139.7), 0, q12(61.4)];
            w.harry.rotation[1] = crate::maths::atan2(q12(-2.0), q12(-1.2)) as i16;
            items::held::hold(&mut w.items, BLOOD_PACK_PROP);
            shared::wait_then(w, s, blood_pack_in_hand);
        }
        3 | 4 => {
            if now == 3 {
                events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
                next_step(w);
            }
            shared::fade_auto(w, false);
        }
        5 | 6 => {
            if now == 5 {
                events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
                next_step(w);
            }
            events::wait(w, q12(1.5), false);
        }
        7 | 8 => {
            if now == 7 {
                for i in (0..3).rev() {
                    if let Some(c) = w.chars.list.get_mut(i) {
                        c.control_state = 4;
                    }
                }
                events::animate(w, AnimCommand::SetState, Walker::Harry, THROWS_BLOOD_PACK, false);
                blood::pool_at(w, BLOOD_PLACE, 110, 15, 0);
                blood::pool_at(w, BLOOD_PLACE, 100, 15, 0);
                items::held::show(w, false);
                items::held::hold_last_weapon(&mut w.items);
                events::move_camera(w, None, q12(-140.45), q12(0.03), q12(59.45), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(-143.07), q12(-1.65), q12(61.97), 0, 0, 0, 0, true);
                next_step(w);
            }
            events::wait(w, q12(1.5), false);
        }
        9 | 10 => {
            if now == 9 {
                events::set_story_flag(w, BLOOD_PACK_THROWN);
                events::move_camera(w, None, q12(-140.05), q12(-3.09), q12(63.46), 0, 0, 0, 0, true);
                events::look_camera(w, None, q12(-142.08), q12(-0.92), q12(60.79), 0, 0, 0, 0, true);
                next_step(w);
            }
            events::wait(w, q12(2.0), false);
        }
        _ => shared::wait_then(w, s, blood_pack_thrown),
    }
}

/// The pack's model in: shown in his hand, the holding pose, the camera on him.
fn blood_pack_in_hand(w: &mut World, _s: &mut Services<'_>) {
    items::held::show(w, true);
    events::animate(w, AnimCommand::SetState, Walker::Harry, HOLDS_BLOOD_PACK, false);
    events::move_camera(w, None, q12(-139.3), q12(-2.9), q12(65.22), 0, 0, 0, 0, true);
    events::look_camera(w, None, q12(-140.67), q12(-1.26), q12(61.83), 0, 0, 0, 0, true);
    next_step(w);
}

/// The queue empty: Harry free, his held item shown, the camera his own.
fn blood_pack_thrown(w: &mut World, s: &mut Services<'_>) {
    back_to_play(w, s, 1);
    items::held::show(w, true);
    shared::back_to_auto(w, true);
    events::screen_fade(w, FADE_START, false, FADE_SCREEN_BORDERS, 0, false);
}

// ---- World objects ------------------------------------------------------------------------------------------------------

/// The place's objects named: the six door halves shut at (19.1, 0, 59.1) m, the plates' four models, the shown objects
/// and the common pick-ups' models; the pools by the Hatter plate not laid.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let door_models = DOOR_NAMES.map(|name| map::set_model_name(w, name));
    let plate_models = PLATE_NAMES.map(|name| map::set_model_name(w, name));
    let object_models = objects::name_models(w, OBJECTS);
    let common_models = COMMON_MODELS.map(|name| map::set_model_name(w, name));
    let thrown_blood_model = map::set_model_name(w, THROWN_BLOOD_NAME);
    let state = st(w);
    state.door_models = door_models;
    state.plate_models = plate_models;
    state.object_models = object_models;
    state.common_models = common_models;
    state.thrown_blood_model = thrown_blood_model;
    state.pools_laid = false;
    script(w).elevator.door_z = [DOORS_Z; elevator::DOORS];
}

/// Each frame, by the 40 m chunk Harry is in: the door halves; at the plate door, each plate set in an indentation (its
/// place by the indentation); in the Hatter plate's room, the thrown blood and its collision (the room's objects until
/// then), and once on entering, the blood pools there (two more where the pack was thrown); the panel with the Turtle
/// plate (once it is taken, a sound heard anywhere the first time Harry is north of z -18.2 m); the objects by their
/// flags. Leaving the Hatter plate's room stops its two sounds. Then the pick-ups not taken.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    let mut collision = 0;
    let in_hatter_room = crate::maps::harry_in_chunk(x, -4) && crate::maps::harry_in_chunk(z, 2);
    if !in_hatter_room {
        st(w).pools_laid = false;
    }
    let harry_cell = objects::harry_cell(w);
    if harry_cell == cell(17, 18) {
        let models = st(w).door_models;
        shared::draw_elevator_doors(w, &models, DOORS_X, DOORS_Z);
    } else if harry_cell == cell(15, 20) {
        for (plate, &(x_at, x_yes, x_no, y_at, y_yes, y_no)) in PLATE_PLACES.iter().enumerate() {
            let in_slot = |slot: i32| flag(w, PLATE_IN_PLACE + slot + 4 * plate as i32);
            if (0..4).any(in_slot) {
                let at = [
                    if in_slot(x_at.0) || in_slot(x_at.1) { x_yes } else { x_no },
                    if in_slot(y_at.0) || in_slot(y_at.1) { y_yes } else { y_no },
                    q12(140.0),
                ];
                let model = st(w).plate_models[plate];
                map::add_object(w, model, at, [0, 0, 0]);
            }
        }
    } else if harry_cell == cell(12, 18) {
        collision |= if flag(w, BLOOD_PACK_THROWN) { FLAG_OBJECTS_ALT } else { FLAG_OBJECTS };
        if flag(w, BLOOD_PACK_THROWN) {
            let model = st(w).thrown_blood_model;
            map::add_object(w, model, [q12(-141.7), q12(-0.05), q12(60.2)], [0, 0, 0]);
        }
        if !st(w).pools_laid {
            st(w).pools_laid = true;
            blood::pool_at(w, POOL_1_PLACE, 0x48, 15, 1);
            blood::pool_at(w, POOL_2_PLACE, 0x28, 15, 1);
            if flag(w, BLOOD_PACK_THROWN) {
                blood::pool_at(w, BLOOD_PLACE, 0x6E, 15, 1);
                blood::pool_at(w, BLOOD_PLACE, 0x64, 15, 1);
            }
        }
    } else if harry_cell == cell(12, 15) && !flag(w, PANEL_SOUND_HEARD) && flag(w, TURTLE_TAKEN) && z > q12(-18.2) {
        requests::play_at(w, s, PANEL_SOUND, PANEL_SOUND_PLACE, 255, ANY_DISTANCE);
        events::set_story_flag(w, PANEL_SOUND_HEARD);
    }
    let models = st(w).object_models.clone();
    objects::show_by_flag(w, &models, OBJECTS);
    w.map.physics.clear_flag_bits(0xFFFF);
    w.map.physics.set_flag_bits(collision);
    if in_hatter_room {
        st(w).in_hatter_room = true;
    } else if st(w).in_hatter_room {
        requests::stop(w, s, ROOM_SOUND_1);
        requests::stop(w, s, ROOM_SOUND_2);
        st(w).in_hatter_room = false;
    }
    let common = st(w).common_models;
    objects::show_pickups(w, &common, &GROUND_PICKUPS);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The door's spots and the plates' rows as the place's file holds them; the four indentations named in the game's
    /// order (0 top right, 1 bottom right, 2 bottom left, 3 top left).
    #[test]
    fn the_door() {
        assert_eq!(SPOTS[0], (207, 42));
        assert_eq!(SPOTS[3], (84, 42));
        assert_eq!(PLATE_ROWS, [128, 0, 64, 192]);
    }
}
