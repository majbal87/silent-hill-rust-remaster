// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Nowhere, its second part (map7_s02): the room's music; the pick-ups lying about (the same as map7_s01's under the same
//! flags) and the items found here (the Ankh, the Disk of Ouroboros, the Key of Bethor in the jelly beans' bag, the Dagger
//! of Melchior in the refrigerator, the Key of Aratron on the live wire) or left from the first part (the screwdriver,
//! the Amulet of Solomon, the Crest of Mercury, the Ring of Contract, the camera); the doors of Bethor and Aratron; the
//! scrawled desk, the lithographs, the nine-square picture and its photo, the plant book, Alessa's name, Lisa's diary and
//! the newspaper; the refrigerator's chain fixed with the ring; the generator's switch and the steel plate over the live
//! wire; the door panel; the pictures with a panel of nine squares; the door with five places for five items; the
//! objects by room as the story has them; and which Stalkers the place spawns. The cutscenes are in `scenes`.
//!
//! Each event function is a play state's function run once a frame through its steps; the place's values from frame to
//! frame are `State`'s, held in `w.maps`.
//!
//! Facts: Version 2's maps/map7_s02/ and Version 1's (their maths, branches, order and values), the place's file on the
//! player's disc (its event table's functions in order, the character kinds, the places and voice commands the code
//! reads, the buttons and squares' places on their pictures).
//!
//! Left out, who decided it (GUARD.md question 3, the console's): the screen memory a picture covers kept aside and put
//! back (a picture is our own 2D drawing by its number); the sub-picture packets of the hidden room (`scenes`), which
//! capture the frame in the console's memory. Dead in the original (no event or code path reaches them): the model named
//! `MOV1_HID`, the bed's cover being a world object (a scene draws it with its own model, never the room), the stone's
//! models in this part (the stone never draws here though its fall still runs); two empty event functions and the
//! music's unused vial song (left out, listed by name below).
//!
//! Shared with other places: the elevator (event 42) is the one rule of `maps::elevator`, Nowhere's copy, and its car's
//! door halves are the slow doors drawn here; the door of squares (event 39) is map7_s01's rule with this place's own
//! cancel (`square_door`); Nowhere's layers of the room's music are `sound::nowhere::room_music`.

pub mod scenes;

use engine::Services;
use engine::draw2d::{Blend, Draw, DrawKind, Rect, Shape, Tint};

use crate::events::{
    self, AnimCommand, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START, FADE_WAIT, ItemCommand,
    PictureCommand, Walker, set_story_flag, story_flag,
};
use crate::fade::{PICTURE_LAYER, at};
use crate::maps::doors;
use crate::maps::elevator;
use crate::maps::inspect;
use crate::maps::objects::{self, ByFlag, LyingPickup, cell};
use crate::maps::pickups::{self, BEND_DOWN, Pickup, STAND_UP};
use crate::maps::places::map7_s01::{FIRST_DOOR_SQUARES, SECOND_DOOR_SQUARES, SQUARE_PLACES, SquareDoor};
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::shared;
use crate::maps::{MapState, clear_story_flag};
use crate::maths::{self, Vector};
use crate::play::MUSIC_PAUSE;
use crate::records::anims::Cutscene;
use crate::sound::requests;
use crate::files::Asked;
use crate::{PlayState, World, chars, fade, harry, input, items, map};

/// `x` in 4096ths, as the game writes it (`x * 4096` in single precision, cut toward zero).
pub(crate) const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// `x` in 256ths, the same way.
const fn q8(x: f32) -> i32 {
    (x * 256.0) as i32
}

/// `degrees` as an angle (4096 to a turn), the same way.
pub(crate) const fn deg(degrees: f32) -> i16 {
    (degrees / 360.0 * 4096.0) as i32 as i16
}

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// Flags of the story elsewhere read here: 481 (574 set the first time the song changes after it); the second newspaper
/// seen (393, map5_s03); a flag kept set while the generator runs (420); the sound once by the plant book's room (478);
/// the plate unscrewed (486); the stone dropped (487); the door panel solved (488); the photo of the second (496) or
/// first picture (497), its hints seen (498, 499); which picture is looked at (500 on, one each); the panels' squares
/// (507 on, four bits for each of the three pictures with a panel); the doors of Bethor and Aratron opened (533, 534);
/// the five items placed in the last door (540 on), all five (545), the one being used on it (564 on); the generator
/// switched off, the wire dead (549); the hidden room's scene seen (551); the refrigerator's chain fixed (552), and with
/// the dagger taken whether it was fixed (554) or not (553); the refrigerator shaken with the chain fixed (555); the
/// beans' bag opened (556); the refrigerator opened (557); the hallway's scene seen (560); Lisa's diary on the floor (569).
const FLAG_481: i32 = 481;
const SONG_UPDATED: i32 = 574;
const SECOND_NEWSPAPER_SEEN: i32 = 393;
const WIRE_LIVE: i32 = 420;
const BOOK_ROOM_SOUND: i32 = 478;
pub(crate) const PLATE_UNSCREWED_FLAG: i32 = 486;
const PLATE_UNSCREWED: i32 = PLATE_UNSCREWED_FLAG;
const STONE_DROPPED: i32 = 487;
const DOOR_PANEL_SOLVED: i32 = 488;
const SECOND_PHOTO: i32 = 496;
const FIRST_PHOTO: i32 = 497;
const SECOND_HINT_SEEN: i32 = 498;
const FIRST_HINT_SEEN: i32 = 499;
const PICTURE_LOOKED_AT: i32 = 500;
const PANEL_SQUARES: i32 = 507;
const BETHOR_DOOR_OPEN: i32 = 533;
const ARATRON_DOOR_OPEN: i32 = 534;
const ITEM_PLACED: i32 = 540;
const ALL_ITEMS_PLACED: i32 = 545;
const ITEM_USED: i32 = 564;
const GENERATOR_OFF: i32 = 549;
pub(crate) const HIDDEN_ROOM_SEEN: i32 = 551;
const CHAIN_FIXED: i32 = 552;
const DAGGER_TAKEN_CHAIN_BROKEN: i32 = 553;
const DAGGER_TAKEN_CHAIN_FIXED: i32 = 554;
pub(crate) const REFRIGERATOR_SHAKEN: i32 = 555;
const BEANS_OPENED: i32 = 556;
pub(crate) const REFRIGERATOR_OPEN: i32 = 557;
pub(crate) const HALLWAY_SEEN: i32 = 560;
const DIARY_ON_FLOOR: i32 = 569;
/// Items taken.
const CAMERA_TAKEN: i32 = 519;
const RING_OF_CONTRACT_TAKEN: i32 = 520;
const SCREWDRIVER_TAKEN: i32 = 523;
const KEY_OF_BETHOR_TAKEN: i32 = 528;
const KEY_OF_ARATRON_TAKEN: i32 = 529;
const AMULET_OF_SOLOMON_TAKEN: i32 = 535;
const CREST_OF_MERCURY_TAKEN: i32 = 536;
const ANKH_TAKEN: i32 = 537;
const DAGGER_TAKEN: i32 = 538;
const DISK_OF_OUROBOROS_TAKEN: i32 = 539;
/// The pick-ups' flags (the same as map7_s01's).
const RIFLE_SHELLS_TAKEN: i32 = 27;
const BULLETS_1_TAKEN: i32 = 28;
const DRINK_1_TAKEN: i32 = 29;
const BULLETS_2_TAKEN: i32 = 30;
const SHOTGUN_SHELLS_TAKEN: i32 = 31;
const FIRST_AID_KIT_TAKEN: i32 = 32;
const BULLETS_3_TAKEN: i32 = 33;
const DRINK_2_TAKEN: i32 = 86;

// ---- The code's own values, read from the place's file --------------------------------------------------------------

/// The pictures with a panel: each picture's file (the flag 500 on says which), and the squares that drop the stone
/// (12 bits, four per picture).
const PICTURE_FILES: [i32; 7] = [1861, 1862, 1863, 1859, 1857, 1858, 1860];
const STONE_SQUARES: i32 = 791;

/// The door panel: its 26 buttons' places on the picture (x, y), the picture's centre at 160, 120; the order that opens
/// it.
const PANEL_BUTTONS: [(i32, i32); 26] = [
    (66, 49),
    (91, 36),
    (118, 31),
    (145, 27),
    (173, 27),
    (200, 31),
    (227, 35),
    (254, 49),
    (105, 93),
    (133, 102),
    (159, 106),
    (186, 102),
    (214, 93),
    (105, 146),
    (131, 139),
    (159, 134),
    (186, 138),
    (214, 147),
    (64, 191),
    (91, 204),
    (118, 209),
    (146, 214),
    (172, 214),
    (200, 209),
    (226, 205),
    (254, 191),
];
const BUTTON_ORDER: [u8; 5] = [0, 11, 4, 17, 19];
const BUTTON_COUNT: u8 = 26;

/// Lisa's diary: its pages' messages.
const DIARY_PAGES: [i32; 8] = [25, 27, 31, 26, 29, 28, 30, 146];

/// Where sounds play: the live wire's buzz; by the plant book's room; the last door; the plant book; the beans spilling
/// and what falls with them landing; the generator's switch and its hum; the newspaper.
const BUZZ_PLACE: Vector = [-259276, -6553, -570163];
const BOOK_ROOM_SOUND_PLACE: Vector = [573440, -4915, -96256];
const LAST_DOOR_PLACE: Vector = [245760, -4915, -393216];
const BOOK_PLACE: Vector = [400588, -4096, -78643];
const BEANS_PLACE: Vector = [255180, -5939, -250142];
const LANDING_PLACE: Vector = [255180, 0, -250142];
const GENERATOR_PLACE: Vector = [739328, -2048, -248217];
const HUM_PLACE: Vector = [742604, -4915, -245760];
const NEWSPAPER_PLACE: Vector = [412876, -4096, -81920];

/// Pictures (the disc's file numbers): the scrawled desk, the lithograph and its verse, the nine-square pictures and
/// their hints, the panel of nine squares, the last door, the plant book, Alessa's name, the jelly beans' bag, the
/// refrigerator's chain (missing a link, fixed), the live wire (the plate on, the key live, the key dead), Lisa's diary,
/// the newspaper, the door panel.
const SCRAWLED_DESK: i32 = 1793;
const LITHOGRAPH: i32 = 1885;
const LITHOGRAPH_VERSE: i32 = 1887;
const NINE_SQUARES_HINT_1: i32 = 1789;
const NINE_SQUARES_HINT_2: i32 = 1790;
const NINE_SQUARES_1: i32 = 1791;
const NINE_SQUARES_2: i32 = 1792;
const SQUARES_PANEL: i32 = 1864;
const LAST_DOOR: i32 = 1873;
const PLANT_BOOK: i32 = 1929;
const ALESSA_NAME: i32 = 1795;
const JELLY_BEANS: i32 = 1867;
const CHAIN_BROKEN_PICTURE: i32 = 1807;
const CHAIN_FIXED_PICTURE: i32 = 1808;
const PLATE_ON_WIRE: i32 = 1837;
const KEY_ON_LIVE_WIRE: i32 = 1838;
const KEY_ON_DEAD_WIRE: i32 = 1839;
const LISA_DIARY: i32 = 1884;
const NEWSPAPER: i32 = 1918;
const DOOR_PANEL: i32 = 1794;

/// The picture holding the event cursor's arrow.
const BG_ETC: i32 = 1799;

/// Items.
const KEY_OF_BETHOR: u8 = 81;
const KEY_OF_ARATRON: u8 = 82;
const SCREWDRIVER: u8 = 119;
const CAMERA: u8 = 120;
const RING_OF_CONTRACT: u8 = 121;
const AMULET_OF_SOLOMON: u8 = 123;
const CREST_OF_MERCURY: u8 = 124;
const ANKH: u8 = 125;
const DAGGER_OF_MELCHIOR: u8 = 126;
const DISK_OF_OUROBOROS: u8 = 127;

/// The Stalker; the difficulties.
pub(crate) const STALKER: i32 = 7;
const EASY: i32 = -1;
const HARD: i32 = 1;
/// A spawn point's flags.
const SPAWN_0: i32 = 1;
const SPAWN_1: i32 = 2;
const SPAWN_3: i32 = 8;

/// Sounds: a key used, a locked door, the last door opening, the camera's flash, the plant book, the generator's hum (two
/// sounds), by the plant book's room, the live wire's buzz, an item set in the last door; the squares' click and the
/// stone's sounds (one number for all of them); the beans spilling and landing, the chain rattling, the chain's picture,
/// the ring fixing it; the generator's switch, its hum stopping; the newspaper; the map's page; the panel's button.
const USE_KEY: i32 = 1335;
const DOOR_LOCKED: i32 = 1344;
const LAST_DOOR_OPENS: i32 = 1343;
const CAMERA_FLASH: i32 = 1657;
const BOOK_SOUND: i32 = 1464;
const HUM_LOW: i32 = 1495;
const HUM_HIGH: i32 = 1503;
const BOOK_ROOM_SOUND_ID: i32 = 1528;
const BUZZ_SOUND: i32 = 1653;
const ITEM_SET_IN_DOOR: i32 = 1663;
const SFX_BASE: i32 = 1280;
const BEANS_SPILL: i32 = 1662;
const LANDING: i32 = 1651;
const CHAIN_RATTLE: i32 = 1664;
const CHAIN_SOUND: i32 = 1665;
const RING_FIXES_CHAIN: i32 = 1669;
const GENERATOR_SWITCH: i32 = 1494;
const HUM_STOPS: i32 = 1497;
const PAPER_SOUND: i32 = 1654;
const MENU_MAP_SOUND: i32 = 1308;
const BUTTON_CLICK: i32 = 1650;

/// Half loudness and full; no flags; no fall-off with distance.
const HALF: i32 = 128;
const FULL: i32 = 255;
const NO_FLAGS: i32 = 0;
const NO_DISTANCE_FALLOFF: i32 = 2;

/// Music: a song update; tracks 14, 15, 22.
const UPDATE_TRACK: i32 = 1;
const TRACK_14: i32 = 14;
const TRACK_15: i32 = 15;
const TRACK_22: i32 = 22;

/// The controller's rumble while the generator runs: stronger as it starts.
const RUMBLE_STARTING: i32 = 0x90;
const RUMBLE_RUNNING: i32 = 0x60;

/// The characters on this place: the Stalker, and those its scenes use.
pub(crate) const CHARACTERS: &[(i32, chars::Update)] = &[
    (STALKER, chars::Update::Stalker),
    (chars::npc::LISA, chars::Update::Lisa),
    (chars::npc::BLOODY_LISA, chars::Update::BloodyLisa),
    (21, chars::Update::Bloodsucker),
    (30, chars::Update::Dahlia),
    (35, chars::Update::GhostChildAlessa),
    (38, chars::Update::Kaufmann),
    (42, chars::Update::GhostDoctor),
];

// ---- World objects --------------------------------------------------------------------------------------------------

/// Common pick-up models, the same as every place's (`common` by number: 0 first aid kit, 1 drink, 2 ampoule, 3 bullets,
/// 4 shells, 5 shotgun shells); the save point's.
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];
const SAVE_POINT: &str = "PAD_NEAR";

/// The pictures on the wall's angles (no pitch, half a turn).
const PICTURE_TURN: [i16; 3] = [0, deg(180.0), 0];

/// The objects shown by flags and where Harry stands.
const OBJECTS: &[ByFlag] = &[
    ByFlag { name: "DIARY_HI", at: [q12(-180.0), 0, q12(-140.755)], turn: [0, deg(180.0), 0], cells: &[cell(11, 12)], needs: DIARY_ON_FLOOR, hidden_by: 0 },
    ByFlag { name: "KAIGAR_H", at: [q12(56.0), q12(-1.9), q12(-19.25)], turn: PICTURE_TURN, cells: &[cell(18, 15)], needs: 0, hidden_by: SECOND_HINT_SEEN },
    ByFlag { name: "KAIGAR2_", at: [q12(56.0), q12(-1.9), q12(-19.25)], turn: PICTURE_TURN, cells: &[cell(18, 15)], needs: SECOND_HINT_SEEN, hidden_by: 0 },
    ByFlag { name: "KAIGAL_H", at: [q12(56.0), q12(-1.9), q12(-21.45)], turn: PICTURE_TURN, cells: &[cell(18, 15)], needs: 0, hidden_by: FIRST_HINT_SEEN },
    ByFlag { name: "KAIGAL2_", at: [q12(56.0), q12(-1.9), q12(-21.45)], turn: PICTURE_TURN, cells: &[cell(18, 15)], needs: FIRST_HINT_SEEN, hidden_by: 0 },
    ByFlag { name: "STONE_HI", at: [q12(-16.6692), q12(-0.71), q12(-61.533)], turn: [0, deg(90.0), 0], cells: &[cell(15, 14)], needs: 0, hidden_by: 0 },
    ByFlag { name: "WINDOW_H", at: [q12(-16.666), q12(-1.235), q12(-61.503)], turn: [0, deg(90.0), 0], cells: &[cell(15, 14)], needs: 0, hidden_by: 0 },
    ByFlag { name: SAVE_POINT, at: [q12(-16.6226), q12(-1.2396), q12(-59.0691)], turn: [0, deg(105.21), 0], cells: &[cell(15, 14)], needs: 0, hidden_by: 0 },
    ByFlag { name: "KEYX2_HI", at: [q12(-16.6692), q12(-1.23), q12(-61.6)], turn: [deg(90.9), deg(90.0), 0], cells: &[cell(15, 14)], needs: 0, hidden_by: 0 },
    ByFlag { name: "BED3_HID", at: [q12(139.6), 0, q12(-59.6)], turn: [0, deg(90.0), 0], cells: &[cell(20, 14)], needs: HIDDEN_ROOM_SEEN, hidden_by: 0 },
    ByFlag { name: "KEY_HIDE", at: [q12(140.6558), q12(-0.81), q12(-58.937)], turn: [0; 3], cells: &[cell(20, 14)], needs: HIDDEN_ROOM_SEEN, hidden_by: DISK_OF_OUROBOROS_TAKEN },
    ByFlag { name: "ANK_HIDE", at: [q12(21.5767), q12(-1.3956), q12(-100.8592)], turn: [0; 3], cells: &[cell(17, 13)], needs: 0, hidden_by: ANKH_TAKEN },
    ByFlag { name: "JELLY_NE", at: [q12(62.55), q12(-0.9), q12(-61.05)], turn: [0, deg(90.0), 0], cells: &[cell(18, 14)], needs: 0, hidden_by: BEANS_OPENED },
    ByFlag { name: "KEY_HIDE", at: [q12(62.2), 0, q12(-61.1)], turn: [0, 0, deg(90.0)], cells: &[cell(18, 14)], needs: BEANS_OPENED, hidden_by: KEY_OF_BETHOR_TAKEN },
    ByFlag { name: "WALL9_HI", at: [q12(103.9), 0, q12(-99.5)], turn: [0; 3], cells: &[cell(19, 13)], needs: HALLWAY_SEEN, hidden_by: 0 },
    ByFlag { name: "DOOR9_HI", at: [q12(104.0), q12(-1.6), q12(-100.2)], turn: [0; 3], cells: &[cell(19, 13)], needs: HALLWAY_SEEN, hidden_by: 0 },
    ByFlag { name: "GOFU_HID", at: [q12(17.072), q12(-1.6), q12(-19.2)], turn: [0; 3], cells: &[cell(17, 15)], needs: 0, hidden_by: AMULET_OF_SOLOMON_TAKEN },
    ByFlag { name: "DRIVER_H", at: [q12(-19.2), 0, q12(-97.45)], turn: [0; 3], cells: &[cell(15, 13)], needs: 0, hidden_by: SCREWDRIVER_TAKEN },
    ByFlag { name: "ZUKAN_HI", at: [q12(99.8), 0, q12(-20.0)], turn: [0; 3], cells: &[cell(19, 15)], needs: 0, hidden_by: 0 },
    ByFlag { name: "SCRAP_HI", at: [q12(100.0), 0, q12(-20.0)], turn: [0; 3], cells: &[cell(19, 15)], needs: SECOND_NEWSPAPER_SEEN, hidden_by: 0 },
    ByFlag { name: "KUBOMI_H", at: [q12(-139.5), 0, q12(-138.1)], turn: [0; 3], cells: &[cell(12, 12)], needs: 0, hidden_by: 0 },
    ByFlag { name: "CAMERA_H", at: [q12(-19.6), q12(-0.8), q12(-142.2)], turn: [0, deg(126.7), 0], cells: &[cell(15, 12)], needs: 0, hidden_by: CAMERA_TAKEN },
    ByFlag { name: "RING_NEA", at: [q12(-178.381), q12(-0.5716), q12(-98.846)], turn: [0, 0, deg(-32.5)], cells: &[cell(11, 13)], needs: 0, hidden_by: RING_OF_CONTRACT_TAKEN },
    ByFlag { name: "GOFU_B_H", at: [q12(-181.9), q12(-0.57), q12(-101.2)], turn: [0, deg(59.0), 0], cells: &[cell(11, 13)], needs: 0, hidden_by: CREST_OF_MERCURY_TAKEN },
    ByFlag { name: "GOFUA_HI", at: [q12(59.7776), q12(-1.8433), q12(-96.1695)], turn: [0, deg(90.0), 0], cells: &[cell(18, 13)], needs: ITEM_PLACED, hidden_by: 0 },
    ByFlag { name: "GOFUB_HI", at: [q12(59.77), q12(-1.2757), q12(-95.924)], turn: [deg(90.0), deg(180.0), 0], cells: &[cell(18, 13)], needs: ITEM_PLACED + 1, hidden_by: 0 },
    ByFlag { name: "GOFUC_HI", at: [q12(60.2471), q12(-1.8104), q12(-95.917)], turn: [0, deg(90.0), 0], cells: &[cell(18, 13)], needs: ITEM_PLACED + 2, hidden_by: 0 },
    ByFlag { name: "GOFUD_HI", at: [q12(59.9993), q12(-1.5943), q12(-95.9087)], turn: [deg(90.0), 0, 0], cells: &[cell(18, 13)], needs: ITEM_PLACED + 3, hidden_by: 0 },
    ByFlag { name: "GOFUE_HI", at: [q12(60.2496), q12(-1.2691), q12(-95.9105)], turn: [deg(90.0), 0, 0], cells: &[cell(18, 13)], needs: ITEM_PLACED + 4, hidden_by: 0 },
    ByFlag { name: SAVE_POINT, at: [q12(58.9993), q12(-0.82), q12(-99.0521)], turn: [0, deg(-86.1), 0], cells: &[cell(18, 13)], needs: 0, hidden_by: 0 },
];

/// The plate over the live wire, at its pose (screwed, unscrewed) and the Key of Aratron behind it.
const PLATE_NAMES: [&str; 2] = ["FUTA1_HI", "FUTA2_HI"];
const KEY_OF_ARATRON_NAME: &str = "KEY_HIDE";
const PLATE_AT: Vector = [q12(-60.0), 0, q12(-140.8)];
const PLATE_TURN: [i16; 3] = [0, deg(180.0), 0];

/// The refrigerator (closed, open), its four door halves and their places, its chain (broken, fixed) and the dagger.
const REFRIGERATOR_NAMES: [&str; 2] = ["REF1_HID", "REF2_HID"];
const REFRIGERATOR_AT: Vector = [q12(20.3), 0, q12(-60.75)];
const DOOR_HALF_NAMES: [&str; 4] = ["DOR1_HID", "DOR2_HID", "DOR3_HID", "DOR4_HID"];
const DOOR_HALVES_AT: [[f32; 3]; 4] = [[21.15, -0.8, -60.0], [21.15, -0.1, -60.0], [21.15, -0.1, -61.5], [21.15, -0.8, -61.5]];
const CHAIN_NAMES: [&str; 2] = ["CHAIN1_N", "CHAIN1_H"];
const CHAIN_AT: [Vector; 2] = [[q12(20.3), q12(0.31), q12(-60.75)], [q12(20.3), q12(0.0206), q12(-60.75)]];
const DAGGER_NAME: &str = "SWORD_HI";

/// The door Lisa came through and the six slow doors' names and place along x; the beans' (`BEAN<n>_HI`: named by pairs).
const DOOR_NAME: &str = "DOOR_HID";
const DOOR_AT: Vector = [q12(182.5247), 0, q12(-106.064)];
const SLOW_DOOR_NAMES: [&str; elevator::DOORS] = ["DR1L_HID", "DR1R_HID", "DR3L_HID", "DR3R_HID", "DR2L_HID", "DR2R_HID"];
const SLOW_DOOR_X: i32 = q12(-100.9);
const SLOW_DOOR_CLOSED_Z: i32 = q12(-60.9);
const BEAN_COUNT: usize = 16;

/// The cells where the slow doors show.
const SLOW_DOOR_CELLS: [i32; 2] = [cell(15, 15), cell(13, 14)];

/// The pick-ups lying about (the same as map7_s01's), by their chunks, flags and common models, and where each lies (the
/// place's file's).
const GROUND_PICKUPS: [LyingPickup; 8] = [
    LyingPickup { x: (1, -5, -1, -5), z: (1, -3, -1, -3), taken: RIFLE_SHELLS_TAKEN, model: 4, at: [-749363, -5120, -421187], turn: [0; 3] },
    LyingPickup { x: (1, -1, 0, 0), z: (1, -4, -1, -4), taken: BULLETS_1_TAKEN, model: 3, at: [-85196, -4096, -571801], turn: [0, 978, 0] },
    LyingPickup { x: (1, 3, -1, 3), z: (1, -1, 0, 0), taken: DRINK_1_TAKEN, model: 1, at: [403865, -4096, -78233], turn: [0; 3] },
    LyingPickup { x: (1, -5, -1, -5), z: (1, -1, 0, 0), taken: BULLETS_2_TAKEN, model: 3, at: [-746700, -2867, -83763], turn: [0; 3] },
    LyingPickup { x: (1, -1, 0, 0), z: (1, -2, -1, -2), taken: SHOTGUN_SHELLS_TAKEN, model: 5, at: [-83968, -2867, -244817], turn: [0; 3] },
    LyingPickup { x: (1, -1, 0, 0), z: (1, -2, -1, -2), taken: FIRST_AID_KIT_TAKEN, model: 0, at: [-71270, -2048, -237813], turn: [0; 3] },
    LyingPickup { x: (1, 2, -1, 2), z: (1, -2, -1, -2), taken: BULLETS_3_TAKEN, model: 3, at: [251621, -3686, -233996], turn: [0, 170, 0] },
    LyingPickup { x: (1, 2, -1, 2), z: (1, -2, -1, -2), taken: DRINK_2_TAKEN, model: 1, at: [235520, -3686, -251084], turn: [0; 3] },
];

/// The pick-ups by map point.
const PICKUPS: [Pickup; 8] = [
    Pickup { point: 212, kind: CommonPickup::RifleShells, flag: RIFLE_SHELLS_TAKEN },
    Pickup { point: 213, kind: CommonPickup::HandgunBullets, flag: BULLETS_1_TAKEN },
    Pickup { point: 214, kind: CommonPickup::HealthDrink, flag: DRINK_1_TAKEN },
    Pickup { point: 215, kind: CommonPickup::HandgunBullets, flag: BULLETS_2_TAKEN },
    Pickup { point: 216, kind: CommonPickup::ShotgunShells, flag: SHOTGUN_SHELLS_TAKEN },
    Pickup { point: 217, kind: CommonPickup::FirstAidKit, flag: FIRST_AID_KIT_TAKEN },
    Pickup { point: 218, kind: CommonPickup::HandgunBullets, flag: BULLETS_3_TAKEN },
    Pickup { point: 219, kind: CommonPickup::HealthDrink, flag: DRINK_2_TAKEN },
];

// ---- The place's state ----------------------------------------------------------------------------------------------

/// The cutscenes' timeline, voice and light (the scenes' half of the state).
#[derive(Clone, Debug, Default)]
pub struct Timeline {
    /// The time on the running track (4096ths of a keyframe), or -1: none.
    pub time: i32,
    /// The track read while it is asked, and the track once taken.
    pub read: Option<Asked>,
    pub track: Option<Cutscene>,
    /// The voice line of the running spoken message.
    pub voice_line: u8,
}

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The running cutscene's timeline.
    pub timeline: Timeline,
    /// The objects' models, by table; the fixed ones.
    pub models: Vec<usize>,
    pub common_models: [usize; 6],
    pub refrigerator_models: [usize; 2],
    pub door_half_models: [usize; 4],
    pub chain_models: [usize; 2],
    pub dagger_model: usize,
    pub plate_models: [usize; 2],
    pub key_of_aratron_model: usize,
    pub door_model: usize,
    pub bed_model: usize,
    pub cover_model: usize,
    pub bean_models: [usize; BEAN_COUNT],
    pub slow_door_models: [usize; elevator::DOORS],
    pub cursor_picture: Option<u32>,
    /// The second picture's read (the chain's cross-fade).
    pub second_picture: Option<u32>,
    /// The door Lisa came through: where it stands now and how it is turned (her scene moves it), and whether it
    /// follows its track.
    pub door_at: Vector,
    pub door_turn: [i16; 3],
    pub door_on_track: bool,
    /// The refrigerator's door halves' turns (the Bloodsucker's scene throws them open).
    pub door_half_turns: [i16; 4],
    /// The cursor over a picture (Q12 pixels from the centre), the picture looked at, the square chosen (1-9, 0 none).
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub looked_picture: i32,
    pub chosen_square: i32,
    pub stone: Stone,
    /// The door panel's last five buttons pressed.
    pub buttons_pressed: [u8; 5],
    /// The item used on the last door (0-4) and the page of Lisa's diary showing.
    pub item_at_door: i32,
    pub diary_page: usize,
    /// The chain's next rattle, while fixing and while looking (Q12 seconds).
    pub next_rattle_fixing: i16,
    pub next_rattle_looking: i16,
    /// The jelly beans: each's place and turn, spin and speed; their fall speed and what falls with them.
    pub beans_at: [Vector; BEAN_COUNT],
    pub bean_turns: [[i16; 3]; BEAN_COUNT],
    pub bean_spins: [i16; BEAN_COUNT],
    pub bean_speeds: [i16; BEAN_COUNT],
    pub beans_fall_speed: i32,
    pub falling_height: i16,
    /// The live wire's next buzz (Q12 seconds).
    pub next_buzz: i16,
    /// The generator's hum: 0 not yet, 1 playing.
    pub hum_state: u8,
    /// The refrigerator's next rattle while it shakes; the screwdriver's next turn sound (Q12 seconds); how bright the
    /// hidden room's picture still is (Q12, 1 to 0).
    pub next_rattle: i16,
    pub next_screw_sound: i16,
    pub picture_light: i16,
    /// The event waiting for the file queue inside its tick.
    pub loads_wait: Option<AfterLoads>,
    /// The door of squares' cursor and lit squares.
    pub square_door: SquareDoor,
    /// What every scripted place keeps: here the elevator's car (its door halves are the slow doors).
    pub script: shared::Script,
}

/// The stone of the pictures with a panel (it falls but this part of the map never draws it): where it is, how it is
/// tilted, how fast it falls.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stone {
    pub at: Vector,
    pub tilt: i16,
    pub fall_speed: u16,
}

/// What an event's step does once its wait for the file queue is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterLoads {
    /// Lisa's: Harry's animations and her track in.
    LisaReads,
    /// Lisa's: her model in (the step that spawns her).
    LisaModel,
    /// Bloody Lisa's: her track in.
    BloodyLisaRead,
    /// Bloody Lisa's: Harry's place's animations in at the end.
    BloodyLisaEnd,
    /// The ghost child's model in.
    GhostChildModel,
    /// The Bloodsucker's model in.
    BloodsuckerModel,
    /// The hidden room's track in, then its models.
    HiddenRead,
    HiddenModels,
    /// The hallway's track in, then its models.
    HallwayRead,
    HallwayModels,
    /// The screwdriver's track in.
    ScrewdriverRead,
    /// The door of squares' picture in.
    SquareDoorPicture,
}

impl State {
    /// The values the place has as its file is read.
    pub fn start() -> State {
        State {
            timeline: Timeline { time: -1, ..Timeline::default() },
            buttons_pressed: [BUTTON_COUNT; 5],
            door_at: DOOR_AT,
            script: shared::Script {
                elevator: elevator::Car { door_z: [SLOW_DOOR_CLOSED_Z; elevator::DOORS], ..elevator::Car::default() },
                ..shared::Script::default()
            },
            ..State::default()
        }
    }
}

// ---- The place's row ------------------------------------------------------------------------------------------------

/// The place's name.
pub const NAME: &str = "map7_s02";

/// The place's row in the place table.
pub const PLACE: Place = Place {
    name: NAME,
    start_state: Some(start_map_state),
    init_world_objects: Some(init_world_objects as Hook),
    update_world_objects: Some(update_world_objects as Hook),
    spawn: Some(spawn_npcs as Hook),
    room_music: Some(room_music),
    event: Some(event),
    waits_for_loads: Some(waits_for_loads),
    resume: Some(scenes::resume_after_loads),
    characters: CHARACTERS,
    ..NONE
};

/// The place's state as its file is read.
fn start_map_state() -> MapState {
    MapState::Map7S02(Box::new(State::start()))
}

/// The place's state (made at its start values if the place's file read has not made it).
pub(crate) fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map7S02(_)) {
        w.maps = MapState::Map7S02(Box::new(State::start()));
    }
    match &mut w.maps {
        MapState::Map7S02(state) => state,
        _ => unreachable!(),
    }
}

/// An event waiting for the file queue inside its tick.
pub fn waits_for_loads(w: &World) -> bool {
    matches!(&w.maps, MapState::Map7S02(state) if state.loads_wait.is_some())
}

// ---- Helpers ----------------------------------------------------------------------------------------------------------

pub(crate) fn flag(w: &World, f: i32) -> bool {
    story_flag(w, f)
}

pub(crate) fn step(w: &World) -> i32 {
    w.states.play_steps[0]
}

pub(crate) fn next_step(w: &mut World) {
    crate::next_play_step(w);
}

pub(crate) fn set_step(w: &mut World, step: i32) {
    crate::set_play_step(w, step);
}

/// Harry given his control back and play going on.
pub(crate) fn back_to_gameplay(w: &mut World, s: &mut Services<'_>) {
    harry::unfreeze(w, s, 0);
    crate::set_play_state(w, PlayState::Gameplay);
}

/// Back to the automatic camera, with the logical screen's projection.
pub(crate) fn back_to_auto(w: &mut World, warp: bool) {
    let height = w.view.screen.height as i32;
    w.camera.back_to_auto(warp, height);
}

/// A fade of the picture: command, out or in, at `speed` (0: the default).
pub(crate) fn fade_picture(w: &mut World, command: u32, out: bool, speed: i32) {
    events::screen_fade(w, command, out, FADE_BLACK, speed, false);
}

/// The borders' fade (kind 2).
pub(crate) fn fade_borders(w: &mut World, command: u32, out: bool) {
    events::screen_fade(w, command, out, FADE_SCREEN_BORDERS, 0, false);
}

/// A map message with no choice.
pub(crate) fn message(w: &mut World, s: &mut Services<'_>, message: i32) {
    events::show_message(w, s, false, message, 0, 0, 0, false);
}

/// A still picture command, on the step.
pub(crate) fn picture(w: &mut World, s: &mut Services<'_>, command: PictureCommand, file: i32) {
    events::picture(w, s, command, file, false);
}

/// The picture drawn.
pub(crate) fn draw_picture(w: &mut World, s: &mut Services<'_>) {
    events::draw_picture(w, s);
}

/// Whether the controller's button of control `action` was pressed this frame.
pub(crate) fn pressed(w: &World, action: usize) -> bool {
    let pressed = w.input.pads.first().map(|p| p.pressed).unwrap_or_default();
    pressed.any(w.options.controls[action])
}

/// Whether the skip button was pressed this frame (a look at it the X note counts: asked only at a scene's steps the
/// button skips at).
pub(crate) fn skip_pressed(w: &World) -> bool {
    crate::xnote::skippable(true);
    pressed(w, SKIP)
}

/// The buttons' places in the controls: enter, cancel, skip.
pub(crate) const ENTER: usize = 0;
pub(crate) const CANCEL: usize = 1;
pub(crate) const SKIP: usize = 2;

/// The camera warped to `at`, looking at `looking_at`.
pub(crate) fn warp_camera(w: &mut World, at: Vector, looking_at: Vector) {
    events::move_camera(w, None, at[0], at[1], at[2], 0, 0, 0, 0, true);
    events::look_camera(w, None, looking_at[0], looking_at[1], looking_at[2], 0, 0, 0, 0, true);
}

/// The panels' cursor in the game's effects picture.
const CURSOR_TEXELS: Rect = Rect { x: 0, y: 64, width: 32, height: 32 };

/// Part of a read picture drawn over a panel's picture from (`left`, `top`) to (`right`, `bottom`), the screen's centre
/// at 0, 0, on `layer` (a lower one is in front: a panel's lit squares one in front of its picture, the cursor two).
fn draw_part_on(w: &mut World, s: &mut Services<'_>, layer: u16, read: Option<u32>, src: Rect, left: i32, top: i32, right: i32, bottom: i32) {
    let Some(tex) = read.and_then(|n| w.files.picture(n)) else { return };
    let canvas = &mut *s.canvas;
    let dst = [at(canvas, left, top), at(canvas, right, top), at(canvas, left, bottom), at(canvas, right, bottom)];
    canvas.add(Draw {
        layer,
        blend: Blend::Opaque,
        dither: false,
        kind: DrawKind(71),
        shape: Shape::Picture { tex, src, dst, tint: Tint { r: 1.0, g: 1.0, b: 1.0 } },
    });
}

// ---- Events ---------------------------------------------------------------------------------------------------------

/// The place's event function `index` (its place in the file's list). 13 and 19 are empty in the original (never run by
/// any event of its table).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => doors::unlocked(w, s),
        3 => take_pickup(w, s),
        4 => bethor_door_locked(w, s),
        5 => aratron_door_locked(w, s),
        6 => use_key_of_bethor(w, s),
        7 => use_key_of_aratron(w, s),
        8 => scenes::videotape(w, s),
        9 => scenes::ghost_child(w, s),
        10 => events::take_item(w, s, ANKH, 1, ANKH_TAKEN, 81),
        11 => jelly_beans(w, s),
        12 => take_key_of_bethor(w, s),
        14 => fix_chain(w, s),
        15 => chain_and_dagger(w, s),
        16 => scenes::bloodsucker_scene(w, s),
        17 => scenes::refrigerator_shakes(w, s),
        18 => generator_switch(w, s),
        20 => scenes::hidden_room(w, s),
        21 => events::take_item(w, s, DISK_OF_OUROBOROS, 1, DISK_OF_OUROBOROS_TAKEN, 83),
        22 => scenes::hallway(w, s),
        23 => inspect::show_message_over_picture(w, s, SCRAWLED_DESK, 0, 0, 98),
        24 => events::take_item(w, s, SCREWDRIVER, 1, SCREWDRIVER_TAKEN, 94),
        25 => {
            w.events.pictures.level = Some(104);
            inspect::show_message_over_picture(w, s, LITHOGRAPH, 0, 0, 101);
        }
        26 => {
            w.events.pictures.level = Some(104);
            inspect::show_message_over_picture(w, s, LITHOGRAPH_VERSE, 0, 0, 102);
        }
        27 => events::take_item(w, s, AMULET_OF_SOLOMON, 1, AMULET_OF_SOLOMON_TAKEN, 96),
        28 => scenes::lisa_scene(w, s),
        29 => scenes::bloody_lisa(w, s),
        30 => lisa_diary(w, s),
        31 => picture_with_panel(w, s),
        32 => events::take_item(w, s, CREST_OF_MERCURY, 1, CREST_OF_MERCURY_TAKEN, 97),
        33 => events::take_item(w, s, RING_OF_CONTRACT, 1, RING_OF_CONTRACT_TAKEN, 93),
        34 => events::take_item(w, s, CAMERA, 1, CAMERA_TAKEN, 95),
        35 => scenes::unscrew_plate(w, s),
        36 => live_wire(w, s),
        37 => nine_squares_picture(w, s),
        38 => photograph_nine_squares(w, s),
        39 => square_door(w, s),
        40 => newspaper(w, s),
        41 => plant_book(w, s),
        42 => elevator(w, s),
        43 => inspect::show_message_over_picture(w, s, ALESSA_NAME, 0, 0, 124),
        44 => last_door(w, s),
        45 => door_panel(w, s),
        _ => {}
    }
}

/// The elevator: the shared rule, Nowhere's copy (its panel, the ride, the car's door halves sliding).
fn elevator(w: &mut World, s: &mut Services<'_>) {
    elevator::run(w, s, &elevator::NOWHERE);
}

// ---- The door of squares ----------------------------------------------------------------------------------------------

/// The two doors of squares' flags: the first opened (492), looked at (493); the second opened (494), looked at (495).
/// Their picture; a square's click.
const FIRST_SQUARE_DOOR_OPEN: i32 = 492;
const FIRST_SQUARE_DOOR: i32 = 493;
const SECOND_SQUARE_DOOR_OPEN: i32 = 494;
const SECOND_SQUARE_DOOR: i32 = 495;
const SQUARE_DOOR_PICTURE: i32 = 1788;
const SQUARE_TOGGLE: i32 = 1652;

/// A door of squares (the rule map7_s01 has too, Version 1's one `square_door`; the squares' places and each door's
/// own squares are map7_s01's): its three grids of nine squares in a picture, the squares lit drawn over it, the music
/// paused. The cursor moves by the left stick (1.8 pixels a frame at full tilt, 115 by 105 pixels from the centre);
/// enter lights or darkens each square under it (within 9 pixels of its centre, with a click); cancel darkens them all,
/// with a click only when some were lit (this place's own), or, with none lit, leaves. When the squares lit are the
/// door's own (the door looked at: its flag), after 0.6 seconds the door's sound, its opened flag, 0.5 seconds more and
/// the fade out.
fn square_door(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    if (4..=8).contains(&now) {
        draw_lit_squares(w, s);
    }
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, true, 0);
        }
        2 | 3 => {
            if now == 2 {
                w.sound.requests.music_flags |= MUSIC_PAUSE;
                events::read_picture(w, s, SQUARE_DOOR_PICTURE);
                if !scenes::begin_wait(w, s, AfterLoads::SquareDoorPicture) {
                    return;
                }
                st(w).square_door = SquareDoor::default();
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, false, 0);
            draw_picture(w, s);
        }
        4 => {
            draw_picture(w, s);
            let (x, y) = left_stick(w);
            let door = &mut st(w).square_door;
            door.cursor[0] = door.cursor[0].wrapping_add((x * 8192) / 75).clamp(q12(-115.0), q12(115.0));
            door.cursor[1] = door.cursor[1].wrapping_add((y * 8192) / 75).clamp(q12(-105.0), q12(105.0));
            let [x, y] = door.cursor.map(|v| v >> 12);
            w.save.count_play_time(w.clock.delta_time_raw);
            let read = st(w).cursor_picture;
            draw_part_on(w, s, PICTURE_LAYER - 2, read, CURSOR_TEXELS, x, y, x + 16, y + 16);
            if pressed(w, CANCEL) {
                if st(w).square_door.lit != 0 {
                    st(w).square_door.lit = 0;
                    requests::request(w, s, SQUARE_TOGGLE);
                } else {
                    set_step(w, 8);
                }
                return;
            }
            if pressed(w, ENTER) {
                toggle_squares(w, s, x, y);
            }
        }
        5 => {
            events::wait(w, q12(0.6), false);
            draw_picture(w, s);
        }
        6 | 7 => {
            if now == 6 {
                requests::request(w, s, LAST_DOOR_OPENS);
                let opened = if flag(w, FIRST_SQUARE_DOOR) { FIRST_SQUARE_DOOR_OPEN } else { SECOND_SQUARE_DOOR_OPEN };
                set_story_flag(w, opened);
                next_step(w);
            }
            draw_picture(w, s);
            events::wait(w, q12(0.5), false);
        }
        8 => {
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, true, 0);
        }
        _ => {
            back_to_gameplay(w, s);
            fade_picture(w, FADE_START, false, 0);
            clear_story_flag(w, FIRST_SQUARE_DOOR);
            clear_story_flag(w, SECOND_SQUARE_DOOR);
        }
    }
}

/// The door of squares' picture read in the wait: the rest of its step.
pub(crate) fn square_door_picture_in(w: &mut World, s: &mut Services<'_>) {
    st(w).square_door = SquareDoor::default();
    next_step(w);
    fade_picture(w, FADE_AUTO, false, 0);
    draw_picture(w, s);
}

/// The bit of a square in the squares lit (the grid's 9, then the column's 3, then the row).
fn square_bit(grid: usize, row: usize, column: usize) -> u32 {
    1 << (grid * 9 + column * 3 + row)
}

/// The squares lit: the picture's own lit square on each (9 pixels at its top, in the columns past its 320: where the
/// game's sprite reads it, the picture's first row lying 16 down in the console's memory).
fn draw_lit_squares(w: &mut World, s: &mut Services<'_>) {
    let lit = st(w).square_door.lit;
    let read = w.events.pictures.first;
    for grid in 0..3 {
        for row in 0..3 {
            for column in 0..3 {
                if lit & square_bit(grid, row, column) == 0 {
                    continue;
                }
                let (x, y) = SQUARE_PLACES[grid][row][column];
                let (x, y) = (x - 164, y - 124);
                draw_part_on(w, s, PICTURE_LAYER - 1, read, Rect { x: 320, y: 0, width: 9, height: 9 }, x, y, x + 9, y + 9);
            }
        }
    }
}

/// The squares under the cursor at (`x`, `y`) from the centre lit or darkened, each with a click; the door looked at
/// opens when the squares lit are its own.
fn toggle_squares(w: &mut World, s: &mut Services<'_>, x: i32, y: i32) {
    for grid in 0..3 {
        for row in 0..3 {
            for column in 0..3 {
                let (place_x, place_y) = SQUARE_PLACES[grid][row][column];
                if place_x - 169 > x || place_x - 151 < x || place_y - 129 > y || place_y - 111 < y {
                    continue;
                }
                let (dx, dy) = (place_x - 160 - x, place_y - 120 - y);
                if dx * dx + dy * dy > 81 {
                    continue;
                }
                st(w).square_door.lit ^= square_bit(grid, row, column);
                requests::request(w, s, SQUARE_TOGGLE);
                let lit = st(w).square_door.lit;
                if lit == FIRST_DOOR_SQUARES && flag(w, FIRST_SQUARE_DOOR) || lit == SECOND_DOOR_SQUARES && flag(w, SECOND_SQUARE_DOOR) {
                    set_step(w, 5);
                }
            }
        }
    }
}

// ---- Music ----------------------------------------------------------------------------------------------------------

/// The room's music: on entering (`room_song` 1) the song, else its layers (Nowhere's shared rule).
fn room_music(w: &mut World, s: &mut Services<'_>, room_song: u32) {
    if room_song != 0 {
        song_on_entry(w);
    } else {
        // OWED: Nowhere's layers (the launching helper's `sound::nowhere::room_music`).
        crate::sound::nowhere::room_music(w, s, room_song);
    }
}

/// The song on entering: track 15 in room 3; after flag 481 the song updated once, then track 22; else track 14.
fn song_on_entry(w: &mut World) {
    let song = if w.save.room as i32 == 3 {
        TRACK_15
    } else if flag(w, FLAG_481) {
        if !flag(w, SONG_UPDATED) {
            set_story_flag(w, SONG_UPDATED);
            UPDATE_TRACK
        } else {
            TRACK_22
        }
    } else {
        TRACK_14
    };
    requests::change_song(w, song);
}

// ---- Doors and keys -------------------------------------------------------------------------------------------------

/// The door of Bethor, locked: "It's locked." with the door's sound.
fn bethor_door_locked(w: &mut World, s: &mut Services<'_>) {
    door_message(w, s, 86, DOOR_LOCKED);
}

/// The door of Aratron, locked.
fn aratron_door_locked(w: &mut World, s: &mut Services<'_>) {
    door_message(w, s, 88, DOOR_LOCKED);
}

/// A message with a sound at the event's door, 1.2 up.
fn door_message(w: &mut World, s: &mut Services<'_>, message: i32, sound: i32) {
    let at = doors::event_door(w);
    events::show_message_with_sound(w, s, message, sound, at);
}

/// The Key of Bethor used on its door: the key gone, the key's sound and its message, its door open.
fn use_key_of_bethor(w: &mut World, s: &mut Services<'_>) {
    use_key(w, s, KEY_OF_BETHOR, 77, BETHOR_DOOR_OPEN);
}

/// The Key of Aratron used on its door.
fn use_key_of_aratron(w: &mut World, s: &mut Services<'_>) {
    use_key(w, s, KEY_OF_ARATRON, 78, ARATRON_DOOR_OPEN);
}

/// A key used at the event's door.
fn use_key(w: &mut World, s: &mut Services<'_>, key: u8, message: i32, door_flag: i32) {
    let at = doors::event_door(w);
    items::inventory::remove(w, key, 1);
    events::show_message_with_sound(w, s, message, USE_KEY, at);
    set_story_flag(w, door_flag);
}

/// The last door, with a place for each of five items: an item being used on it (the first of their flags set) set in
/// its place ("Used the [item]."), its sound; with all five set, after 0.7 seconds the door's sound. With no item used,
/// the locked door's sound and "It's locked."; with none set yet, the door's picture and its verse, dimmed to 13/32.
/// Setting an item redraws the chunks around the door (Harry moved there for it, then put back).
fn last_door(w: &mut World, s: &mut Services<'_>) {
    w.events.pictures.level = Some(104);
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => match (0..5).find(|&i| flag(w, ITEM_USED + i)) {
            Some(i) => {
                st(w).item_at_door = i;
                set_story_flag(w, ITEM_PLACED + i);
                if (0..5).all(|j| flag(w, ITEM_PLACED + j)) {
                    set_story_flag(w, ALL_ITEMS_PLACED);
                }
                let saved = w.harry.position;
                w.harry.position[0] = q12(101.0);
                w.harry.position[2] = q12(-98.8);
                map::choose_chunks(w, s);
                w.harry.position = saved;
                set_step(w, 3);
            }
            None => set_step(w, 7),
        },
        3 => {
            let item_message = 125 + st(w).item_at_door;
            message(w, s, item_message);
        }
        4 => {
            requests::play_at(w, s, ITEM_SET_IN_DOOR, LAST_DOOR_PLACE, HALF, NO_FLAGS);
            if !flag(w, ALL_ITEMS_PLACED) {
                let used = ITEM_USED + st(w).item_at_door;
                clear_story_flag(w, used);
                back_to_gameplay(w, s);
            } else {
                next_step(w);
            }
        }
        5 => events::wait(w, q12(0.7), false),
        6 => {
            requests::play_at(w, s, LAST_DOOR_OPENS, LAST_DOOR_PLACE, HALF, NO_FLAGS);
            back_to_gameplay(w, s);
        }
        7 | 8 => {
            if s0 == 7 {
                requests::play_at(w, s, DOOR_LOCKED, LAST_DOOR_PLACE, HALF, NO_FLAGS);
                next_step(w);
            }
            message(w, s, 12);
        }
        9 => {
            if (0..5).any(|i| flag(w, ITEM_PLACED + i)) {
                back_to_gameplay(w, s);
            } else {
                next_step(w);
            }
        }
        10 | 11 => {
            if s0 == 10 {
                picture(w, s, PictureCommand::Read, LAST_DOOR);
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, true, 0);
        }
        12 => picture(w, s, PictureCommand::AwaitRead, 0),
        13 => {
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, false, 0);
        }
        14 => {
            message(w, s, 130);
            draw_picture(w, s);
        }
        15 => {
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, true, 0);
        }
        _ => {
            back_to_gameplay(w, s);
            fade_picture(w, FADE_START, false, 0);
        }
    }
}

// ---- Pick-ups -------------------------------------------------------------------------------------------------------

/// A pick-up lying about by its map point (212-219), else a first aid kit with no flag (the shared rule).
fn take_pickup(w: &mut World, s: &mut Services<'_>) {
    pickups::take_pickup(w, s, &PICKUPS);
}

// ---- Pictures and things to read ------------------------------------------------------------------------------------

/// The nine-square picture: the second one if the photo was of it (its hint once seen), else the first; the photo's flags
/// cleared.
fn nine_squares_picture(w: &mut World, s: &mut Services<'_>) {
    if flag(w, SECOND_PHOTO) {
        let file = if flag(w, SECOND_HINT_SEEN) { NINE_SQUARES_HINT_2 } else { NINE_SQUARES_2 };
        inspect::show_message_over_picture(w, s, file, 0, 0, 108);
    } else {
        let file = if flag(w, FIRST_HINT_SEEN) { NINE_SQUARES_HINT_1 } else { NINE_SQUARES_1 };
        inspect::show_message_over_picture(w, s, file, 0, 0, 107);
    }
    clear_story_flag(w, SECOND_PHOTO);
    clear_story_flag(w, FIRST_PHOTO);
}

/// The camera's photo of the nine squares: the flash (the music paused), the picture fading in slowly with its hint, its
/// message; the camera back in the inventory at the end.
fn photograph_nine_squares(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 => {
            harry::freeze(w, s);
            if flag(w, SECOND_PHOTO) {
                picture(w, s, PictureCommand::Read, NINE_SQUARES_HINT_2);
                set_story_flag(w, SECOND_HINT_SEEN);
            } else {
                picture(w, s, PictureCommand::Read, NINE_SQUARES_HINT_1);
                set_story_flag(w, FIRST_HINT_SEEN);
            }
            fade::reset_fade(w);
            w.sound.requests.music_flags |= MUSIC_PAUSE;
            requests::request(w, s, CAMERA_FLASH);
            next_step(w);
        }
        1 => {
            events::screen_fade(w, FADE_AUTO, true, events::FADE_WHITE, q12(2.5), false);
            w.sound.requests.music_flags |= MUSIC_PAUSE;
        }
        2 => picture(w, s, PictureCommand::AwaitRead, 0),
        3 => {
            events::screen_fade(w, FADE_AUTO, false, events::FADE_WHITE, q12(0.4), false);
            draw_picture(w, s);
        }
        4 => {
            let message_id = if flag(w, SECOND_PHOTO) { 108 } else { 107 };
            message(w, s, message_id);
            draw_picture(w, s);
        }
        5 => {
            fade_picture(w, FADE_AUTO, true, 0);
            draw_picture(w, s);
        }
        _ => {
            back_to_gameplay(w, s);
            clear_story_flag(w, SECOND_PHOTO);
            clear_story_flag(w, FIRST_PHOTO);
            fade_picture(w, FADE_START, false, 0);
            events::item_command(w, s, ItemCommand::Add, CAMERA, 1, false);
        }
    }
}

/// The plant book: its sound, "There's a place mark in the book..", the page on White Claudia over the picture dimmed.
fn plant_book(w: &mut World, s: &mut Services<'_>) {
    if w.states.play_steps[1] == 0 {
        requests::play_at(w, s, BOOK_SOUND, BOOK_PLACE, HALF, NO_FLAGS);
    }
    inspect::show_messages_over_dimmed_picture(w, s, PLANT_BOOK, 0, 0, 22, 23);
}

/// Lisa's diary on the floor: Harry bends down, its picture (dimmed to 9/32) and its eight pages one after the other,
/// each turned with the map's page sound; he stands up.
fn lisa_diary(w: &mut World, s: &mut Services<'_>) {
    w.events.pictures.level = Some(72);
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                picture(w, s, PictureCommand::Read, LISA_DIARY);
                st(w).diary_page = 0;
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, BEND_DOWN),
        3 => message(w, s, 147),
        4 => picture(w, s, PictureCommand::AwaitRead, 0),
        5 => fade_picture(w, FADE_AUTO, true, 0),
        6 => {
            fade_picture(w, FADE_AUTO, false, 0);
            draw_picture(w, s);
        }
        7 | 8 => {
            if s0 == 7 {
                requests::request(w, s, MENU_MAP_SOUND);
                next_step(w);
            }
            events::wait(w, q12(0.3), false);
            draw_picture(w, s);
        }
        9 => {
            let page = DIARY_PAGES[st(w).diary_page];
            message(w, s, page);
            draw_picture(w, s);
        }
        10 => {
            draw_picture(w, s);
            st(w).diary_page += 1;
            if st(w).diary_page >= DIARY_PAGES.len() {
                next_step(w);
            } else {
                set_step(w, 7);
            }
        }
        11 => {
            fade_picture(w, FADE_AUTO, true, 0);
            draw_picture(w, s);
        }
        12 => fade_picture(w, FADE_AUTO, false, 0),
        13 => events::play_to_end(w, Walker::Harry, STAND_UP),
        _ => back_to_gameplay(w, s),
    }
}

/// The newspaper: its sound, its picture, "Same thing..." and the article about the drug dealers, the paper's sound again
/// and the older one about the fire at the Gillespie home ("The date of the blaze..."), the picture dimmed to 6/32 while
/// the articles show.
fn newspaper(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                st(w).timeline.voice_line = 0;
                picture(w, s, PictureCommand::Read, NEWSPAPER);
                requests::play_at(w, s, PAPER_SOUND, NEWSPAPER_PLACE, HALF, NO_FLAGS);
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, true, 0);
        }
        2 => picture(w, s, PictureCommand::AwaitRead, 0),
        3 => {
            fade_picture(w, FADE_AUTO, false, 0);
            draw_picture(w, s);
        }
        4 => {
            draw_picture(w, s);
            message(w, s, 15);
        }
        5 => {
            w.events.pictures.level = Some(inspect::DIMMED);
            draw_picture(w, s);
            message(w, s, 16);
        }
        6 | 7 => {
            if s0 == 6 {
                requests::request(w, s, PAPER_SOUND);
                next_step(w);
            }
            w.events.pictures.level = Some(inspect::DIMMED);
            draw_picture(w, s);
            message(w, s, 17);
        }
        8 => {
            w.events.pictures.level = Some(inspect::DIMMED);
            draw_picture(w, s);
            message(w, s, 20);
        }
        9 => {
            w.events.pictures.level = Some(inspect::DIMMED);
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, true, 0);
        }
        _ => {
            back_to_gameplay(w, s);
            fade_picture(w, FADE_START, false, 0);
        }
    }
}

// ---- The refrigerator's room ----------------------------------------------------------------------------------------

/// The jelly beans' bag ("Do you want to open the bag?" over its picture): on yes, Harry by the table tips it out, the
/// camera beside him; the beans fall to the floor each along its own spin and speed, the sound as they spill and as what
/// falls with them lands; once all 16 are on the floor the fade out.
fn jelly_beans(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                picture(w, s, PictureCommand::Read, JELLY_BEANS);
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, true, 0);
        }
        2 => picture(w, s, PictureCommand::AwaitRead, 0),
        3 => {
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, false, 0);
        }
        4 => {
            draw_picture(w, s);
            events::show_message(w, s, true, 90, 7, 5, 0, false);
        }
        5 => {
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, true, 0);
        }
        6 => {
            fade_picture(w, FADE_START, false, 0);
            back_to_gameplay(w, s);
        }
        7 => {
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, true, 0);
        }
        8 => {
            set_story_flag(w, BEANS_OPENED);
            w.events.borders.step = events::BORDERS_SHOWN;
            events::animate(w, AnimCommand::SetState, Walker::Harry, 143, false);
            w.harry.position[0] = q12(61.9627);
            w.harry.position[2] = q12(-60.9957);
            w.harry.rotation[1] = deg(90.0);
            next_step(w);
        }
        9 | 10 => {
            if s0 == 9 {
                events::animate(w, AnimCommand::Lock, Walker::Harry, 0, false);
                warp_camera(w, [q12(59.74), q12(-1.22), q12(-60.36)], [q12(63.67), q12(-1.02), q12(-61.05)]);
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, false, 0);
        }
        11 | 12 => {
            if s0 == 11 {
                events::animate(w, AnimCommand::Unlock, Walker::Harry, 0, false);
                next_step(w);
            }
            events::wait(w, q12(4.5), false);
        }
        13 | 14 => {
            if s0 == 13 {
                st(w).falling_height = q12(-1.294) as i16;
                st(w).beans_fall_speed = 0;
                requests::play_at(w, s, BEANS_SPILL, BEANS_PLACE, HALF, NO_FLAGS);
                next_step(w);
            }
            beans_fall(w, s);
        }
        15 => fade_picture(w, FADE_AUTO, true, 0),
        _ => {
            back_to_gameplay(w, s);
            back_to_auto(w, true);
            fade_picture(w, FADE_START, false, 0);
            fade_borders(w, FADE_START, false);
        }
    }
}

/// The jelly beans falling a frame: the fall's speed up by gravity (to 5 m a second); each bean down by it and its own
/// speed along its spin, stopped at the floor, drawn; what falls with them lands with its sound; with all 16 on the
/// floor the next step.
fn beans_fall(w: &mut World, s: &mut Services<'_>) {
    let delta = w.clock.delta_time;
    let gravity = w.clock.gravity;
    let data = std::sync::Arc::clone(&w.data);
    let speed_now = {
        let state = st(w);
        state.beans_fall_speed = state.beans_fall_speed.wrapping_add(gravity).min(q12(5.0));
        state.beans_fall_speed
    };
    let mut on_floor = 0;
    for i in 0..BEAN_COUNT {
        let state = st(w);
        let speed = state.bean_speeds[i] as i32;
        let spin = state.bean_spins[i] as i32;
        let down = speed_now.wrapping_add(speed.wrapping_mul(maths::sin(&data, spin)) >> 12);
        state.beans_at[i][1] = state.beans_at[i][1].wrapping_add(maths::mul_fixed(delta, down));
        let along = speed.wrapping_mul(maths::cos(&data, spin)) >> 12;
        state.beans_at[i][2] = state.beans_at[i][2].wrapping_add(maths::mul_fixed(delta, along));
        if state.beans_at[i][1] > 0 {
            state.beans_at[i][1] = 0;
            on_floor += 1;
        }
        let (model, at, turn) = (state.bean_models[i], state.beans_at[i], state.bean_turns[i]);
        map::add_object(w, model, at, turn);
    }
    if st(w).falling_height < 0 {
        let fall = maths::mul_fixed(delta, speed_now);
        let state = st(w);
        state.falling_height = state.falling_height.wrapping_add(fall as i16);
        if state.falling_height > 0 {
            requests::play_at(w, s, LANDING, LANDING_PLACE, HALF, NO_FLAGS);
        }
    }
    if on_floor == BEAN_COUNT {
        next_step(w);
    }
}

/// The Key of Bethor out of the jelly beans' bag: Harry bends down, "There is a Key of [Bethor]. Take it?" over the key
/// turning; on yes it is added, on no its flag cleared again; he stands up.
fn take_key_of_bethor(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                events::item_command(w, s, ItemCommand::ReadModel, KEY_OF_BETHOR, 0, false);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, BEND_DOWN),
        3 => events::item_command(w, s, ItemCommand::AwaitModel, KEY_OF_BETHOR, 0, false),
        4 => {
            set_story_flag(w, KEY_OF_BETHOR_TAKEN);
            if items::picked_up::animate(w) {
                events::show_message(w, s, true, 79, 5, 6, 0, false);
            }
        }
        5 => {
            events::item_command(w, s, ItemCommand::Add, KEY_OF_BETHOR, 1, false);
            set_step(w, 7);
        }
        6 | 7 => {
            if s0 == 6 {
                clear_story_flag(w, KEY_OF_BETHOR_TAKEN);
                next_step(w);
            }
            events::play_to_end(w, Walker::Harry, STAND_UP);
        }
        _ => back_to_gameplay(w, s),
    }
}

/// The refrigerator's chain rattling (until the refrigerator was shaken): its sound when `timer`'s time is up (then 1.2
/// to 2.8 seconds to the next), else the time counting down to 0. `which`: the fixing or the looking timer.
fn chain_rattle(w: &mut World, s: &mut Services<'_>, looking: bool) {
    let delta = w.clock.delta_time;
    let timer = if looking { st(w).next_rattle_looking } else { st(w).next_rattle_fixing };
    let shaken = flag(w, REFRIGERATOR_SHAKEN);
    let next = if timer == 0 && !shaken {
        requests::play(w, s, CHAIN_RATTLE, 0, 224);
        (w.random.next_15_bits() % 6553 + q12(1.2)) as i16
    } else {
        let left = timer as i32 - delta;
        if left >= 0 { timer.wrapping_sub(delta as i16) } else { 0 }
    };
    let state = st(w);
    if looking {
        state.next_rattle_looking = next;
    } else {
        state.next_rattle_fixing = next;
    }
}

/// The refrigerator's chain fixed with the Ring of Contract: the broken chain's picture while the fixed one loads, the
/// ring's sound and the one picture crossing into the other (a sixteenth a frame), "Used the Ring of contract."; the
/// chain fixed. While the pictures show the chain rattles.
fn fix_chain(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                picture(w, s, PictureCommand::Read, CHAIN_BROKEN_PICTURE);
                st(w).next_rattle_fixing = 0;
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, true, 0);
        }
        2 => picture(w, s, PictureCommand::AwaitRead, 0),
        3 | 4 => {
            if s0 == 3 {
                fade_picture(w, FADE_START, false, 0);
                next_step(w);
            }
            if w.states.play_steps[2] == 0 {
                let name = w.data.record_name(CHAIN_FIXED_PICTURE);
                let read = w.files.request_picture(s.loads, &name);
                st(w).second_picture = Some(read);
                crate::next_play_step_at(w, 2);
            } else if map::chunks_loaded(w, s) {
                next_step(w);
            }
            draw_picture(w, s);
        }
        5 => {
            draw_picture(w, s);
            fade_picture(w, FADE_WAIT, false, 0);
        }
        6 => {
            draw_picture(w, s);
            events::wait(w, q12(0.5), false);
        }
        7 | 8 => {
            if s0 == 7 {
                requests::play(w, s, RING_FIXES_CHAIN, 0, HALF);
                next_step(w);
            }
            let alpha = w.states.play_step_data[0];
            let (from, to) = (w.events.pictures.first, st(w).second_picture);
            events::cross_fade_pictures(w, s, from, to, alpha);
            w.states.play_step_data[0] = alpha.wrapping_add(256);
            if w.states.play_step_data[0] > q12(1.0) {
                next_step(w);
            }
        }
        9 => {
            message(w, s, 134);
            let read = st(w).second_picture;
            events::draw_read_picture(w, s, read);
        }
        10 => {
            let read = st(w).second_picture;
            events::draw_read_picture(w, s, read);
            fade_picture(w, FADE_AUTO, true, 0);
        }
        _ => {
            back_to_gameplay(w, s);
            set_story_flag(w, CHAIN_FIXED);
            fade_picture(w, FADE_START, false, 0);
        }
    }
    let s0 = step(w);
    if (4..11).contains(&s0) {
        chain_rattle(w, s, false);
    } else {
        requests::stop(w, s, CHAIN_RATTLE);
    }
}

/// The refrigerator's chain looked at: its picture (fixed or missing a link), its sound, the message; with the Dagger of
/// Melchior still inside, "There is a Dagger of Melchior. Take it?" over the dagger turning, added on yes. The chain
/// rattles while its picture shows.
fn chain_and_dagger(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                let file = if flag(w, CHAIN_FIXED) { CHAIN_FIXED_PICTURE } else { CHAIN_BROKEN_PICTURE };
                picture(w, s, PictureCommand::Read, file);
                st(w).next_rattle_looking = 0;
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, true, 0);
        }
        2 => picture(w, s, PictureCommand::AwaitRead, 0),
        3 => {
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, false, 0);
            chain_rattle(w, s, true);
        }
        4 | 5 => {
            if s0 == 4 {
                requests::play(w, s, CHAIN_SOUND, 0, HALF);
                next_step(w);
            }
            let message_id = if flag(w, CHAIN_FIXED) { 92 } else { 91 };
            message(w, s, message_id);
            draw_picture(w, s);
            chain_rattle(w, s, true);
        }
        6 => {
            draw_picture(w, s);
            events::branch_on_flag(w, DAGGER_TAKEN, 14, 7, false);
        }
        7 | 8 => {
            if s0 == 7 {
                events::item_command(w, s, ItemCommand::ReadModel, DAGGER_OF_MELCHIOR, 0, false);
                next_step(w);
            }
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, true, 0);
            chain_rattle(w, s, true);
            if step(w) != 8 {
                requests::stop(w, s, CHAIN_RATTLE);
            }
        }
        9 => fade_picture(w, FADE_AUTO, false, 0),
        10 => events::item_command(w, s, ItemCommand::AwaitModel, DAGGER_OF_MELCHIOR, 0, false),
        11 => {
            if items::picked_up::animate(w) {
                events::show_message(w, s, true, 82, 12, 13, 0, false);
            }
            set_story_flag(w, DAGGER_TAKEN);
        }
        12 => {
            events::item_command(w, s, ItemCommand::Add, DAGGER_OF_MELCHIOR, 1, false);
            back_to_gameplay(w, s);
        }
        13 => {
            clear_story_flag(w, DAGGER_TAKEN);
            back_to_gameplay(w, s);
        }
        14 => {
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, true, 0);
            chain_rattle(w, s, true);
        }
        _ => {
            back_to_gameplay(w, s);
            fade_picture(w, FADE_START, false, 0);
            requests::stop(w, s, CHAIN_RATTLE);
        }
    }
}

// ---- The generator and the live wire --------------------------------------------------------------------------------

/// The generator's switch: stopped, "Do you want to press the switch?" (yes chosen silently) and on yes its switch and
/// hum start; running, "The generator is working..." and on yes the switch, the hum fading out over 3 seconds, the sound
/// of it stopping. While it runs the controller rumbles (harder as it starts).
fn generator_switch(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                next_step(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::branch_on_flag(w, GENERATOR_OFF, 3, 7, false),
        3 => {
            events::set_silent_yes(w, true);
            events::show_message(w, s, true, 85, 4, -1, 0, false);
        }
        4 | 5 => {
            if s0 == 4 {
                requests::play_at(w, s, GENERATOR_SWITCH, GENERATOR_PLACE, HALF, NO_FLAGS);
                requests::request(w, s, HUM_LOW);
                clear_story_flag(w, GENERATOR_OFF);
                st(w).hum_state = 1;
                next_step(w);
            }
            events::wait(w, q12(2.5), false);
        }
        7 => {
            events::set_silent_yes(w, true);
            events::show_message(w, s, true, 84, 8, -1, 0, false);
        }
        8 | 9 => {
            if s0 == 8 {
                requests::play_at(w, s, GENERATOR_SWITCH, GENERATOR_PLACE, HALF, NO_FLAGS);
                set_story_flag(w, GENERATOR_OFF);
                st(w).hum_state = 0;
                next_step(w);
            }
            let loudness = q12(4.0).wrapping_sub(w.states.play_step_data[0]) >> 7;
            requests::update_with_falloff(w, s, HUM_LOW, HUM_PLACE, loudness, q12(16.0), 0);
            let loudness = q12(4.0).wrapping_sub(w.states.play_step_data[0]) >> 7;
            requests::update_with_falloff(w, s, HUM_HIGH, HUM_PLACE, loudness, q12(16.0), 0);
            let delta = w.clock.delta_time;
            w.states.play_step_data[0] = w.states.play_step_data[0].wrapping_add(delta);
            if w.states.play_step_data[0] > q12(3.0) {
                next_step(w);
            }
        }
        6 | 10 => {
            if s0 == 10 {
                requests::stop(w, s, HUM_LOW);
                requests::stop(w, s, HUM_HIGH);
                requests::play_at(w, s, HUM_STOPS, HUM_PLACE, HALF, NO_FLAGS);
            }
            crate::end_play_steps(w);
        }
        _ => back_to_gameplay(w, s),
    }
    if !flag(w, GENERATOR_OFF) {
        let s0 = step(w);
        crate::input::feel::because(w, crate::input::feel::Cause::Machine); // the controller feel's note
        input::rumble(w, if (4..=5).contains(&s0) { RUMBLE_STARTING } else { RUMBLE_RUNNING });
    }
}

/// The steel plate over the live wire: still screwed on, its picture (dimmed to 7/16) and "A steel plate is screwed to
/// the wall."; unscrewed with the generator running, the key on the wire ("There is a key.") buzzing at random every 0.2
/// to 2.2 seconds while it shows; with the generator off, the key's picture (dimmed to 15/32) fading in, "There is a Key
/// of [Aratron]. Take it?", on yes the key added, the picture fading out.
fn live_wire(w: &mut World, s: &mut Services<'_>) {
    if flag(w, PLATE_UNSCREWED) && flag(w, GENERATOR_OFF) {
        w.events.pictures.level = Some(120);
        let s0 = step(w);
        match s0 {
            0 | 1 => {
                if s0 == 0 {
                    harry::freeze(w, s);
                    next_step(w);
                }
                load_picture_in_black(w, s, KEY_ON_DEAD_WIRE);
            }
            2..=4 => {
                if s0 == 2 {
                    fade_picture(w, FADE_START, false, 0);
                    next_step(w);
                }
                if s0 <= 3 {
                    next_step(w);
                }
                draw_picture(w, s);
                fade_picture(w, FADE_WAIT, false, 0);
            }
            5 => {
                draw_picture(w, s);
                events::show_message(w, s, true, 80, 6, 7, 0, false);
            }
            6 | 7 => {
                if s0 == 6 {
                    events::item_command(w, s, ItemCommand::Add, KEY_OF_ARATRON, 1, false);
                    set_story_flag(w, KEY_OF_ARATRON_TAKEN);
                    next_step(w);
                }
                events::fade_out_picture(w, s, 0, 0);
            }
            _ => back_to_gameplay(w, s),
        }
    } else if flag(w, PLATE_UNSCREWED) {
        inspect::show_message_over_picture(w, s, KEY_ON_LIVE_WIRE, 0, 0, 105);
        let sub = w.states.play_steps[1];
        if !(3..=5).contains(&sub) {
            return;
        }
        let delta = w.clock.delta_time;
        if st(w).next_buzz != 0 {
            let state = st(w);
            state.next_buzz = state.next_buzz.wrapping_sub(delta as i16);
            if state.next_buzz < 0 {
                state.next_buzz = 0;
            }
        } else {
            requests::request(w, s, BUZZ_SOUND);
            st(w).next_buzz = (w.random.next_15_bits() % 8192 + q12(0.2)) as i16;
        }
    } else {
        w.events.pictures.level = Some(112);
        inspect::show_message_over_picture(w, s, PLATE_ON_WIRE, 0, 0, 110);
    }
}

/// Fades to black, reads the still picture `file` meanwhile (sub-steps 0-1), then waits for black.
fn load_picture_in_black(w: &mut World, s: &mut Services<'_>, file: i32) {
    match w.states.play_steps[1] {
        sub @ (0 | 1) => {
            if sub == 0 {
                events::screen_fade(w, FADE_START, true, FADE_BLACK, 0, false);
                crate::next_play_step_at(w, 1);
            }
            events::picture(w, s, PictureCommand::Auto, file, true);
        }
        _ => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false),
    }
}

// ---- The door panel -------------------------------------------------------------------------------------------------

/// The door panel: its picture, a cursor; each button pressed (within 14 pixels of its centre) clicks and joins the last
/// five pressed; when those are the panel's order the door opens (after a wait, the sound, another wait). Cancel leaves.
fn door_panel(w: &mut World, s: &mut Services<'_>) {
    let s0 = step(w);
    match s0 {
        0 | 1 => {
            if s0 == 0 {
                harry::freeze(w, s);
                fade_picture(w, FADE_START, true, 0);
                let state = st(w);
                state.cursor_x = 0;
                state.cursor_y = 0;
                state.buttons_pressed = [BUTTON_COUNT; 5];
                next_step(w);
            }
            picture(w, s, PictureCommand::Auto, DOOR_PANEL);
        }
        2 => events::screen_fade(w, FADE_WAIT, true, FADE_BLACK, 0, false),
        3 => {
            fade_picture(w, FADE_AUTO, false, 0);
            draw_picture(w, s);
        }
        4 => {
            draw_picture(w, s);
            move_and_draw_cursor(w, s, 120);
            if pressed(w, CANCEL) {
                set_step(w, 8);
                return;
            }
            if pressed(w, ENTER) {
                press_panel_buttons(w, s);
            }
        }
        5 => {
            events::wait(w, q12(0.6), false);
            draw_picture(w, s);
        }
        6 | 7 => {
            if s0 == 6 {
                requests::request(w, s, LAST_DOOR_OPENS);
                next_step(w);
            }
            draw_picture(w, s);
            events::wait(w, q12(0.6), false);
        }
        8 => {
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, true, 0);
        }
        _ => {
            back_to_gameplay(w, s);
            fade_picture(w, FADE_START, false, 0);
        }
    }
}

/// The buttons under the cursor pressed: each clicks and joins the last five; the five in the panel's order open it.
fn press_panel_buttons(w: &mut World, s: &mut Services<'_>) {
    let (x, y) = (st(w).cursor_x >> 12, st(w).cursor_y >> 12);
    for (i, &(button_x, button_y)) in PANEL_BUTTONS.iter().enumerate() {
        if button_x - 174 > x || button_x - 146 < x || button_y - 134 > y || button_y - 106 < y {
            continue;
        }
        let (dx, dy) = (button_x - 160 - x, button_y - 120 - y);
        if dx * dx + dy * dy >= 197 {
            continue;
        }
        requests::request(w, s, BUTTON_CLICK);
        let pressed = &mut st(w).buttons_pressed;
        pressed.copy_within(1.., 0);
        pressed[4] = i as u8;
        if st(w).buttons_pressed == BUTTON_ORDER {
            set_story_flag(w, DOOR_PANEL_SOLVED);
            set_step(w, 5);
        }
    }
}

// ---- The pictures with a panel --------------------------------------------------------------------------------------

/// The first of the four squares' flags of the picture looked at (pictures 1 and 5, else 6).
fn panel_flags(w: &mut World) -> i32 {
    match st(w).looked_picture {
        1 => PANEL_SQUARES,
        5 => PANEL_SQUARES + 4,
        _ => PANEL_SQUARES + 8,
    }
}

/// A picture on the wall (the first one whose flag is set): with a panel not yet solved (pictures 1, 5 and 6), enter
/// shows the panel of nine squares with the square chosen lit; choosing a square keeps it in the picture's flags, and the
/// three pictures' squares together as the stone's drop it: the camera on the stone as it slides out, falls, rocks and
/// drops to the floor (this part of the map doesn't draw it). Cancel leaves.
fn picture_with_panel(w: &mut World, s: &mut Services<'_>) {
    let draws_square = st(w).chosen_square != 0 && ((8..=10).contains(&step(w)) || step(w) == 15);
    let s0 = step(w);
    match s0 {
        0..=2 => {
            if s0 == 0 {
                harry::freeze(w, s);
                let state = st(w);
                state.chosen_square = 0;
                state.looked_picture = 0;
                loop {
                    let picture_now = PICTURE_LOOKED_AT + st(w).looked_picture;
                    if flag(w, picture_now) {
                        break;
                    }
                    st(w).looked_picture += 1;
                }
                let file = PICTURE_FILES[st(w).looked_picture as usize];
                picture(w, s, PictureCommand::Read, file);
                next_step(w);
            }
            if s0 <= 1 {
                fade_picture(w, FADE_AUTO, true, 0);
            }
            picture(w, s, PictureCommand::AwaitRead, 0);
        }
        3 => {
            fade_picture(w, FADE_AUTO, false, 0);
            draw_picture(w, s);
        }
        4 => {
            if pressed(w, ENTER) || pressed(w, CANCEL) {
                let shown = st(w).looked_picture;
                if !flag(w, STONE_DROPPED) && (shown == 1 || shown == 5 || shown == 6) {
                    set_step(w, 5);
                } else {
                    set_step(w, 15);
                }
            }
            draw_picture(w, s);
        }
        6 => picture(w, s, PictureCommand::Auto, SQUARES_PANEL),
        7 | 8 => {
            if s0 == 7 {
                let flags = panel_flags(w);
                for i in 0..4 {
                    if flag(w, flags + i) {
                        st(w).chosen_square += 1 << i;
                    }
                }
                st(w).cursor_x = 0;
                st(w).cursor_y = 0;
                next_step(w);
            }
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, false, 0);
        }
        9 => {
            draw_picture(w, s);
            move_and_draw_cursor(w, s, 80);
            if pressed(w, CANCEL) {
                set_step(w, 15);
                return;
            }
            if pressed(w, ENTER) {
                choose_square(w, s);
            }
        }
        11 | 12 => {
            if s0 == 11 {
                w.events.borders.step = events::BORDERS_SHOWN;
                st(w).stone.fall_speed = 0;
                w.harry.anim.visible = false;
                w.environment.flare_off = true;
                warp_camera(w, [q12(-138.15), q12(-1.71), q12(-138.77)], [q12(-140.56), q12(-1.03), q12(-141.88)]);
                next_step(w);
            }
            fade_picture(w, FADE_AUTO, false, 0);
        }
        13 => drop_stone(w, s),
        14 => {
            harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
            back_to_auto(w, true);
            w.environment.flare_off = false;
            w.harry.anim.visible = true;
            let looked = st(w).looked_picture;
            clear_story_flag(w, PICTURE_LOOKED_AT + looked);
            set_story_flag(w, STONE_DROPPED);
            fade_borders(w, FADE_START, false);
        }
        5 | 10 | 15 => {
            draw_picture(w, s);
            fade_picture(w, FADE_AUTO, true, 0);
        }
        _ => {
            back_to_gameplay(w, s);
            fade_picture(w, FADE_START, false, 0);
            let looked = st(w).looked_picture;
            clear_story_flag(w, PICTURE_LOOKED_AT + looked);
        }
    }
    if draws_square {
        draw_chosen_square(w, s);
    }
}

/// Moves the cursor by the left stick (3.6 pixels a frame at full tilt), within `limit` pixels of the centre, and draws
/// it (8 pixels to its centre).
fn move_and_draw_cursor(w: &mut World, s: &mut Services<'_>, limit: i32) {
    let (sx, sy) = left_stick(w);
    let limit = limit << 12;
    {
        let state = st(w);
        state.cursor_x = state.cursor_x.wrapping_add((sx * 16384) / 75).clamp(-limit, limit);
        state.cursor_y = state.cursor_y.wrapping_add((sy * 16384) / 75).clamp(-limit, limit);
    }
    w.save.count_play_time(w.clock.delta_time_raw);
    let (x, y) = ((st(w).cursor_x >> 12) + 8, (st(w).cursor_y >> 12) + 8);
    let read = st(w).cursor_picture;
    draw_part_on(w, s, PICTURE_LAYER - 2, read, CURSOR_TEXELS, x - 8, y - 8, x + 8, y + 8);
}

/// The left stick as the panels' cursors read it (x then y): the one rule of maps/shared.rs.
fn left_stick(w: &World) -> (i32, i32) {
    crate::maps::shared::left_stick(w)
}

/// The square chosen lit on the panel: the picture's own lit square (14 pixels at its top, in the columns past its 320),
/// at the square's place (3 to a row, 35 pixels apart).
fn draw_chosen_square(w: &mut World, s: &mut Services<'_>) {
    let square = st(w).chosen_square - 1;
    let (x, y) = (square % 3 * 35 - 42, square / 3 * 35 - 32);
    let read = w.events.pictures.first;
    draw_part_on(w, s, PICTURE_LAYER - 1, read, Rect { x: 320, y: 0, width: 14, height: 14 }, x, y, x + 14, y + 14);
}

/// The squares under the cursor chosen (within 11 pixels of a square's centre): the click, the square into the picture's
/// four flags; the twelve flags as the stone's squares drop it.
fn choose_square(w: &mut World, s: &mut Services<'_>) {
    let mut i: i32 = 0;
    while i < 3 {
        let mut j: i32 = 0;
        while j < 3 {
            let column = j * 35;
            let x = st(w).cursor_x >> 12;
            let row = i * 35;
            let y = st(w).cursor_y >> 12;
            let inside = x >= column - 46 && x <= column - 24 && y >= row - 37 && y <= row - 15;
            if inside {
                let (dx, dy) = (column - (x + 35), row - (y + 26));
                if dx * dx + dy * dy < 122 {
                    st(w).chosen_square = j + i * 3 + 1;
                    requests::request(w, s, SFX_BASE);
                    let flags = panel_flags(w);
                    // The original reuses the row's counter `i` here (and `j` below), so after a choice the loops go on
                    // from those values.
                    i = 0;
                    while i < 4 {
                        if st(w).chosen_square >> i & 1 != 0 {
                            set_story_flag(w, flags + i);
                        } else {
                            clear_story_flag(w, flags + i);
                        }
                        i += 1;
                    }
                    i = 0;
                    j = 0;
                    while i < 12 {
                        if flag(w, PANEL_SQUARES + i) {
                            j += 1 << i;
                        }
                        i += 1;
                    }
                    if STONE_SQUARES == j {
                        set_step(w, 10);
                    }
                }
            }
            j += 1;
        }
        i += 1;
    }
}

/// The stone's fall, on the sub-step: it slides out 0.1 m in 2 seconds, drops under half gravity to its ledge, rocks 0.5
/// seconds on its edge, tips over under gravity to the floor, and lies there. (Its model isn't drawn in this part, so the
/// original's model name changes have no effect and are left out.)
fn drop_stone(w: &mut World, s: &mut Services<'_>) {
    let delta = w.clock.delta_time;
    let gravity = w.clock.gravity;
    match w.states.play_steps[1] {
        sub @ (0 | 1) => {
            if sub == 0 {
                requests::request(w, s, SFX_BASE);
                crate::next_play_step_at(w, 1);
            }
            w.states.play_step_data[0] = w.states.play_step_data[0].wrapping_add(delta);
            if w.states.play_step_data[0] > q12(2.0) {
                w.states.play_step_data[0] = q12(2.0);
                requests::stop(w, s, SFX_BASE);
                crate::next_play_step_at(w, 1);
            }
            let d = w.states.play_step_data[0];
            st(w).stone.at[2] = d.wrapping_mul(q12(0.1)) / q12(2.0) - q12(140.6);
        }
        2 => {
            {
                let state = st(w);
                state.stone.fall_speed = state.stone.fall_speed.wrapping_add((gravity >> 1) as u16);
            }
            if st(w).stone.at[1] < q12(-1.05) {
                let speed = st(w).stone.fall_speed as i32;
                st(w).stone.at[1] = st(w).stone.at[1].wrapping_add(maths::mul_fixed(delta, speed));
                if st(w).stone.at[1] > q12(-1.05) {
                    st(w).stone.at[1] = q12(-1.05);
                    crate::next_play_step_at(w, 1);
                    w.states.play_step_data[0] = 0;
                    st(w).stone.fall_speed = 0;
                    requests::request(w, s, SFX_BASE);
                }
            }
        }
        3 => {
            let data = std::sync::Arc::clone(&w.data);
            let state = st(w);
            state.stone.tilt = state.stone.tilt.wrapping_add(maths::mul_fixed(delta, q12(-0.0694)) as i16);
            let tilt = state.stone.tilt as i32;
            state.stone.at[1] = (maths::cos(&data, tilt).wrapping_mul(q12(0.15)) >> 12) - (q12(1.2) - 1);
            state.stone.at[2] = (maths::sin(&data, tilt).wrapping_mul(q12(-0.15)) >> 12) - q12(140.5);
            w.states.play_step_data[0] = w.states.play_step_data[0].wrapping_add(delta);
            if w.states.play_step_data[0] > q12(0.5) {
                crate::next_play_step_at(w, 1);
                w.states.play_step_data[0] = 0;
            }
        }
        4 => {
            let state = st(w);
            state.stone.fall_speed = state.stone.fall_speed.wrapping_add(gravity as u16);
            state.stone.tilt = state.stone.tilt.wrapping_add(maths::mul_fixed(delta, q12(-0.3333)) as i16);
            let speed = state.stone.fall_speed as i32;
            state.stone.at[1] = state.stone.at[1].wrapping_add(maths::mul_fixed(speed, delta));
            state.stone.at[2] = state.stone.at[2].wrapping_add(maths::mul_fixed(delta, q12(0.3)));
            if st(w).stone.at[1] > 0 {
                crate::next_play_step_at(w, 1);
            }
        }
        5 => {
            requests::request(w, s, SFX_BASE);
            let state = st(w);
            state.stone.at = [q12(-139.5), q12(-0.05), q12(-140.0)];
            state.stone.tilt = q12(-0.25) as i16;
            next_step(w);
        }
        _ => {}
    }
}

// ---- The world objects ----------------------------------------------------------------------------------------------

/// The place's objects named and placed: the live wire's timer cleared; the jelly beans named by pairs at random places
/// in the bag, turned at random, with random spins and speeds; the enemies' spawns changed by difficulty; the pick-ups'
/// models named.
pub fn init_world_objects(w: &mut World, s: &mut Services<'_>) {
    let data = std::sync::Arc::clone(&w.data);
    st(w).next_buzz = 0;
    let models = objects::name_models(w, OBJECTS);
    let common = COMMON_MODELS.map(|name| map::set_model_name(w, name));
    let refrigerator = REFRIGERATOR_NAMES.map(|name| map::set_model_name(w, name));
    let door_halves = DOOR_HALF_NAMES.map(|name| map::set_model_name(w, name));
    let chains = CHAIN_NAMES.map(|name| map::set_model_name(w, name));
    let dagger = map::set_model_name(w, DAGGER_NAME);
    let plates = PLATE_NAMES.map(|name| map::set_model_name(w, name));
    let key = map::set_model_name(w, KEY_OF_ARATRON_NAME);
    let door = map::set_model_name(w, DOOR_NAME);
    let bed = map::set_model_name(w, scenes::BED.0);
    let cover = map::set_model_name(w, scenes::COVER.0);
    let slow_doors = SLOW_DOOR_NAMES.map(|name| map::set_model_name(w, name));
    let mut beans = [0; BEAN_COUNT];
    for (i, bean) in beans.iter_mut().enumerate() {
        *bean = map::set_model_name(w, &format!("BEAN{}_HI", (i >> 1) + 1));
    }
    {
        let state = st(w);
        state.models = models;
        state.common_models = common;
        state.refrigerator_models = refrigerator;
        state.door_half_models = door_halves;
        state.chain_models = chains;
        state.dagger_model = dagger;
        state.plate_models = plates;
        state.key_of_aratron_model = key;
        state.door_model = door;
        state.bed_model = bed;
        state.cover_model = cover;
        state.slow_door_models = slow_doors;
        state.script.elevator.door_z = [SLOW_DOOR_CLOSED_Z; elevator::DOORS];
        state.bean_models = beans;
        state.door_at = DOOR_AT;
        state.door_turn = [0; 3];
        state.door_on_track = false;
        state.door_half_turns = [0; 4];
        state.cursor_picture = None;
    }
    let name = w.data.record_name(BG_ETC);
    let read = w.files.request_picture(s.loads, &name);
    st(w).cursor_picture = Some(read);
    place_beans(w, &data);
    let difficulty = w.save.difficulty;
    if difficulty == EASY {
        chars::set_spawn_flags(w, STALKER, 5, 0);
        chars::set_spawn_flags(w, STALKER, 7, 0);
        chars::set_spawn_flags(w, STALKER, 8, 0);
    }
    if difficulty == HARD {
        chars::set_spawn_flags(w, STALKER, 9, SPAWN_0 | SPAWN_1 | SPAWN_3);
        chars::set_spawn_flags(w, STALKER, 12, SPAWN_0 | SPAWN_1);
        chars::set_spawn_flags(w, STALKER, 13, SPAWN_0 | SPAWN_1);
        chars::set_spawn_flags(w, STALKER, 14, SPAWN_0 | SPAWN_1);
    }
}

/// The 16 jelly beans: each pair's model, at x 62.3 and a random height (-1.45 to -1.3501) and depth (-61.07 to -60.93),
/// turned at random on all three axes; a random spin and a speed (2.2 times the sine of a random angle from 0.125 to
/// 0.25 of a turn).
fn place_beans(w: &mut World, data: &std::sync::Arc<crate::GameData>) {
    for i in 0..BEAN_COUNT {
        let angle = |r: i32| (r as u32 % 4096) as i16;
        let y = w.random.next_15_bits() % 409 + q12(-1.45);
        let z = w.random.next_15_bits() % 573 + q12(-61.07);
        let turn = [angle(w.random.next_15_bits()), angle(w.random.next_15_bits()), angle(w.random.next_15_bits())];
        let spin = angle(w.random.next_15_bits());
        let sine = maths::sin(data, (w.random.next_15_bits() as u32 % 512) as i32 | 0x200);
        let state = st(w);
        state.beans_at[i] = [q12(62.3), y, z];
        state.bean_turns[i] = turn;
        state.bean_spins[i] = spin;
        state.bean_speeds[i] = (sine.wrapping_mul(q12(2.2)) >> 12) as i16;
    }
}

/// Each frame, by the room Harry is in, the objects shown as the story has them; the refrigerator's room, the plate and
/// its buzz, the door, the slow doors and a sound by the plant book's room; the generator's hum; the triggers cleared;
/// the pick-ups by chunk.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let models = std::mem::take(&mut st(w).models);
    objects::show_by_flag(w, &models, OBJECTS);
    st(w).models = models;
    let here = objects::harry_cell(w);
    if here == cell(17, 14) {
        refrigerator(w);
    }
    if here == cell(14, 12) {
        plate(w, s);
    }
    if here == cell(21, 13) {
        let (model, at, turn) = (st(w).door_model, st(w).door_at, st(w).door_turn);
        map::add_object(w, model, at, turn);
    }
    if SLOW_DOOR_CELLS.contains(&here) {
        let (models, door_z) = (st(w).slow_door_models, st(w).script.elevator.door_z);
        for (model, z) in models.into_iter().zip(door_z) {
            map::add_object(w, model, [SLOW_DOOR_X, 0, z], [0; 3]);
        }
    }
    if here == cell(12, 15) && !flag(w, BOOK_ROOM_SOUND) && w.harry.position[2] < q12(-19.0) {
        set_story_flag(w, BOOK_ROOM_SOUND);
        requests::play_at(w, s, BOOK_ROOM_SOUND_ID, BOOK_ROOM_SOUND_PLACE, FULL, NO_DISTANCE_FALLOFF);
    }
    generator_hum(w, s);
    w.map.physics.clear_flag_bits(0xFFFF);
    w.map.physics.set_flag_bits(0);
    let common = st(w).common_models;
    objects::show_pickups(w, &common, &GROUND_PICKUPS);
}

/// The refrigerator's room: opened, the open refrigerator with its four door halves; closed, the closed one and the dagger
/// in it until taken; the chain (fixed or broken). With the dagger taken, whether the chain was fixed is kept in flags 554
/// (fixed) and 553 (not); else both are cleared.
fn refrigerator(w: &mut World) {
    let (models, halves, turns, chains, dagger) = {
        let state = st(w);
        (state.refrigerator_models, state.door_half_models, state.door_half_turns, state.chain_models, state.dagger_model)
    };
    if flag(w, REFRIGERATOR_OPEN) {
        map::add_object(w, models[1], REFRIGERATOR_AT, [0; 3]);
        for i in 0..4 {
            let at = DOOR_HALVES_AT[i].map(|v| q12(v));
            map::add_object(w, halves[i], at, [0, turns[i], 0]);
        }
    } else {
        map::add_object(w, models[0], REFRIGERATOR_AT, [0; 3]);
        if !flag(w, DAGGER_TAKEN) {
            map::add_object(w, dagger, REFRIGERATOR_AT, [0; 3]);
        }
    }
    let chain = flag(w, CHAIN_FIXED) as usize;
    map::add_object(w, chains[chain], CHAIN_AT[chain], [0; 3]);
    if flag(w, DAGGER_TAKEN) {
        if flag(w, CHAIN_FIXED) {
            set_story_flag(w, DAGGER_TAKEN_CHAIN_FIXED);
            clear_story_flag(w, DAGGER_TAKEN_CHAIN_BROKEN);
        } else {
            set_story_flag(w, DAGGER_TAKEN_CHAIN_BROKEN);
            clear_story_flag(w, DAGGER_TAKEN_CHAIN_FIXED);
        }
    } else {
        clear_story_flag(w, DAGGER_TAKEN_CHAIN_BROKEN);
        clear_story_flag(w, DAGGER_TAKEN_CHAIN_FIXED);
    }
}

/// The plate (screwed on, or off with the Key of Aratron behind it until taken), and the live wire's buzz every 0.2 to
/// 2.2 seconds until cut.
fn plate(w: &mut World, s: &mut Services<'_>) {
    let (plates, key) = (st(w).plate_models, st(w).key_of_aratron_model);
    if flag(w, PLATE_UNSCREWED) {
        if !flag(w, KEY_OF_ARATRON_TAKEN) {
            map::add_object(w, key, PLATE_AT, PLATE_TURN);
        }
        map::add_object(w, plates[1], PLATE_AT, PLATE_TURN);
    } else {
        map::add_object(w, plates[0], PLATE_AT, PLATE_TURN);
    }
    if flag(w, PLATE_UNSCREWED) && !flag(w, GENERATOR_OFF) {
        let delta = w.clock.delta_time;
        if st(w).next_buzz != 0 {
            let state = st(w);
            state.next_buzz = state.next_buzz.wrapping_sub(delta as i16);
            if state.next_buzz < 0 {
                state.next_buzz = 0;
            }
        } else {
            requests::play_at(w, s, BUZZ_SOUND, BUZZ_PLACE, q8(0.125), NO_FLAGS);
            st(w).next_buzz = (w.random.next_15_bits() % q12(2.0) + q12(0.2)) as i16;
        }
    }
}

/// The generator's hum in its chunk (x 5, z -2) while it runs: started the first frame there, then both its sounds kept
/// at their place (half loudness, fading over 16 m); stopped once Harry leaves the chunk.
fn generator_hum(w: &mut World, s: &mut Services<'_>) {
    let [x, _, z] = w.harry.position;
    if objects::in_chunk(x, 1, 5, -1, 5) && objects::in_chunk(z, 1, -2, -1, -2) {
        if !flag(w, GENERATOR_OFF) {
            match st(w).hum_state {
                0 => {
                    requests::request(w, s, HUM_HIGH);
                    st(w).hum_state += 1;
                }
                1 => {
                    requests::update_with_falloff(w, s, HUM_LOW, HUM_PLACE, HALF, q12(16.0), 0);
                    requests::update_with_falloff(w, s, HUM_HIGH, HUM_PLACE, HALF, q12(16.0), 0);
                }
                _ => {}
            }
        }
    } else if st(w).hum_state == 1 {
        requests::stop(w, s, HUM_LOW);
        requests::stop(w, s, HUM_HIGH);
        st(w).hum_state = 0;
    }
}

// ---- The NPCs -------------------------------------------------------------------------------------------------------

/// The spawn event: the Stalker's model (unless it's loaded); after the Key of Aratron one more spawn point (on hard
/// another, set twice); flag 420 kept set while the generator runs.
pub fn spawn_npcs(w: &mut World, s: &mut Services<'_>) {
    if w.chars.models.kind(STALKER).is_none() {
        chars::free_models(w, s);
        chars::load_model(w, s, STALKER);
    }
    if flag(w, KEY_OF_ARATRON_TAKEN) {
        chars::set_spawn_flags(w, STALKER, 3, SPAWN_0 | SPAWN_1);
        if w.save.difficulty == HARD {
            chars::set_spawn_flags(w, STALKER, 10, SPAWN_0 | SPAWN_1 | SPAWN_3);
            chars::set_spawn_flags(w, STALKER, 10, SPAWN_0 | SPAWN_1);
        }
    }
    if flag(w, GENERATOR_OFF) {
        clear_story_flag(w, WIRE_LIVE);
    } else {
        set_story_flag(w, WIRE_LIVE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::testing::world;
    use crate::records::maps::Map;

    fn world_here() -> World {
        let mut w = world(Map { name: NAME.into(), ..Map::default() });
        w.map.name = NAME.into();
        w
    }

    /// The place's own values start with no track and every puzzle reset; a pick-up's point falls back to a first aid kit
    /// with no flag (the shared rule); the place's row reaches every event it names.
    #[test]
    fn start_values_and_the_row() {
        let state = State::start();
        assert_eq!((state.timeline.time, state.buttons_pressed), (-1, [BUTTON_COUNT; 5]));
        assert_eq!(PLACE.name, NAME);
        assert!(PLACE.event.is_some() && PLACE.characters.iter().any(|(k, _)| *k == STALKER));
        let mut w = world_here();
        assert_eq!(st(&mut w).door_at, DOOR_AT);
    }

    /// The song on entering: track 15 in room 3; after flag 481 first an update, then track 22; else 14.
    #[test]
    fn the_song_by_room_and_flag() {
        let mut w = world_here();
        w.save.room = 2;
        song_on_entry(&mut w);
        assert_eq!(w.sound.requests.map_song, TRACK_14);
        w.save.set_story_flag(FLAG_481);
        song_on_entry(&mut w);
        assert_eq!(w.sound.requests.map_song, UPDATE_TRACK);
        assert!(flag(&w, SONG_UPDATED));
        song_on_entry(&mut w);
        assert_eq!(w.sound.requests.map_song, TRACK_22);
        w.save.room = 3;
        song_on_entry(&mut w);
        assert_eq!(w.sound.requests.map_song, TRACK_15);
    }

    /// The panel's order: the five buttons in order set the flag and move the step on to the door opening.
    #[test]
    fn the_door_panels_order() {
        let mut w = world_here();
        st(&mut w).buttons_pressed = [BUTTON_COUNT; 5];
        for &button in &BUTTON_ORDER {
            let (x, y) = PANEL_BUTTONS[button as usize];
            st(&mut w).cursor_x = (x - 160) << 12;
            st(&mut w).cursor_y = (y - 120) << 12;
            crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| press_panel_buttons(&mut w, s));
        }
        assert!(flag(&w, DOOR_PANEL_SOLVED));
        assert_eq!(step(&w), 5);
    }
}
