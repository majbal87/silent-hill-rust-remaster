// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map map7_s01's own code: Nowhere, its first part, the rooms past the hospital's other side.
//!
//! The story here: Lisa in the nurses' room (her track: she understands she is dead like the others, "Save me from
//! them..."), and her coming after Harry as he shuts the door on her (a second track, the light on its own track); her
//! diary on the floor (eight pages). The puzzles: the three keys (Ophiel, Hagith, Phaleg) for the three carved doors, the
//! key in the faucet (the pliers), the clock whose hand is a key (its glass cover broken), the key on the live wire, the
//! bird cage and its key, the door panel's five buttons pressed in order, the pictures with the nine-square panel that
//! drops the stone, the steel plate unscrewed, the camera's photo of the nine squares. Also the room's music, the
//! pick-ups (the Stone of Time, the Amulet of Solomon, the Crest of Mercury, the Ring of Contract, the camera, the
//! pliers, the screwdriver), the newspaper and the plant book, the doors opening slowly, Alessa as a ghost child, and
//! which characters the place spawns. The two doors of squares are shared with map7_s02 (`square_door`).
//!
//! Each event function is a play state's function run once a frame through its steps, as in the other places. Where the
//! game waits for the file queue inside a step, the rest of the step runs once it is over (`AfterLoads`).
//!
//! Facts: Version 2's maps/map7_s01.rs and Version 1's (their maths, branches, order and values); the place's file on
//! the player's disc (its event table's 47 functions, the voice commands, the sound places, the squares and the
//! button places); docs/notes/nowhere-first.md.
//!
//! Left out, with who decided it (GUARD.md question 3, the console's): where a picture lies in the screen memory (the
//! panels are read whole: the lit square's texels are the picture's own, in its last columns). The elevator is the
//! shared rule's (`maps/elevator.rs`): its car's six door halves are this place's six slow doors, so their places
//! along z are the car's (`script.elevator.door_z`).

use engine::Services;
use engine::draw2d::{Blend, Draw, DrawKind, Rect, Shape, Tint};

use crate::anim::cutscene;
use crate::chars;
use crate::effects::glass;
use crate::environment::Attachment;
use crate::events::{
    self, AnimCommand, BORDERS_SHOWN, CommonPickup, FADE_AUTO, FADE_BLACK, FADE_SCREEN_BORDERS, FADE_START, FADE_WAIT,
    PictureCommand, Walker, look_camera, move_camera, set_story_flag, story_flag,
};
use crate::fade::{self, PICTURE_LAYER, at};
use crate::files::Asked;
use crate::items;
use crate::maps::doors::{self, KeyUse};
use crate::maps::elevator;
use crate::maps::inspect;
use crate::maps::objects::{self, LyingPickup, cell, harry_cell};
use crate::maps::pickups;
use crate::maps::shared;
use crate::maps::places::{Hook, NONE, Place};
use crate::maps::{MapState, clear_story_flag, first_character};
use crate::maths::{self, Vector};
use crate::play::{MUSIC_PAUSE, SESSION_CUTSCENE};
use crate::records::anims::Cutscene;
use crate::sound::requests;
use crate::{PlayState, World, harry, map};

/// `x` in 4096ths, as the game writes it (`x * 4096` in single precision, cut toward zero).
const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// `x` in 256ths, the same way.
const fn q8(x: f32) -> i32 {
    (x * 256.0) as i32
}

/// `degrees` as an angle (4096 to a turn), the same way.
const fn deg(degrees: f32) -> i16 {
    (degrees / 360.0 * 4096.0) as i32 as i16
}

// ---- Story flags ----------------------------------------------------------------------------------------------------

/// The doors opened slowly; flags of the story elsewhere read here; Lisa's first scene over, her second over; the
/// characters' spawn changed; the plate unscrewed; the stone dropped; the door panel solved; the clock's glass broken;
/// the faucet turned; the bird cage opened; the photo taken of the second or first picture, its hints seen; which
/// picture is looked at (one each from 500); the panels' squares chosen (four bits for each of three pictures from
/// 507); the three carved doors opened; the key of Ophiel being taken; the ghost child seen; the clock's glass being
/// broken; Lisa turned and her scene skipped; the song updated once.
const DOORS_OPENED: i32 = 479;
const FLAG_481: i32 = 481;
const LISA_SCENE_OVER: i32 = 482;
const BLOODY_LISA_OVER: i32 = 484;
const NURSES_SPAWN: i32 = 485;
const PLATE_UNSCREWED: i32 = 486;
const STONE_DROPPED: i32 = 487;
const DOOR_PANEL_SOLVED: i32 = 488;
const CLOCK_GLASS_BROKEN: i32 = 489;
const FAUCET_TURNED: i32 = 490;
const BIRD_CAGE_OPENED: i32 = 491;
const SECOND_PHOTO: i32 = 496;
const FIRST_PHOTO: i32 = 497;
const SECOND_HINT_SEEN: i32 = 498;
const FIRST_HINT_SEEN: i32 = 499;
const PICTURE_LOOKED_AT: i32 = 500;
const PANEL_SQUARES: i32 = 507;
const KEY_OF_OPHIEL_TAKEN: i32 = 525;
const OPHIEL_DOOR_OPEN: i32 = 530;
const HAGITH_DOOR_OPEN: i32 = 531;
const PHALEG_DOOR_OPEN: i32 = 532;
const GHOST_CHILD_SEEN: i32 = 562;
const FLAG_223: i32 = 223;
const BREAKING_CLOCK_GLASS: i32 = 563;
const LISA_TURNED: i32 = 570;
const LISA_SCENE_SKIPPED: i32 = 571;
const SONG_UPDATED: i32 = 574;
const FIRST_SQUARE_DOOR_OPEN: i32 = 492;
const FIRST_SQUARE_DOOR: i32 = 493;
const SECOND_SQUARE_DOOR_OPEN: i32 = 494;
const SECOND_SQUARE_DOOR: i32 = 495;
/// Items taken.
const CAMERA_TAKEN: i32 = 519;
const RING_OF_CONTRACT_TAKEN: i32 = 520;
const STONE_OF_TIME_TAKEN: i32 = 521;
const PLIERS_TAKEN: i32 = 522;
const SCREWDRIVER_TAKEN: i32 = 523;
const BIRD_CAGE_KEY_TAKEN: i32 = 524;
const KEY_OF_HAGITH_TAKEN: i32 = 526;
const KEY_OF_PHALEG_TAKEN: i32 = 527;
const AMULET_OF_SOLOMON_TAKEN: i32 = 535;
const CREST_OF_MERCURY_TAKEN: i32 = 536;
/// Story flags the objects follow: Lisa's diary on the floor, the Key of Aratron taken, the second newspaper seen, the
/// live wire cut.
const DIARY_ON_FLOOR: i32 = 569;
const KEY_OF_ARATRON_TAKEN: i32 = 529;
const SECOND_NEWSPAPER_SEEN: i32 = 393;
const WIRE_CUT: i32 = 549;

// ---- The code's own values, read from the map's file ----------------------------------------------------------------

/// The voice commands of the spoken lines.
const VOICE_COMMANDS: [u16; 12] = [4690, 4677, 4686, 4670, 4669, 4685, 4679, 4689, 4672, 4673, 4682, 4671];
/// Where the clock's knocks and crack sound.
const CLOCK_PLACE: Vector = [-68276, -2908, -251883];
/// The door panel: its 26 buttons' places on the picture (x, y bytes, the picture's centre at 160, 120) and the order
/// that opens it.
const PANEL_BUTTONS: [(i32, i32); 26] = [
    (66, 49), (91, 36), (118, 31), (145, 27), (173, 27), (200, 31), (227, 35), (254, 49), (105, 93), (133, 102), (159, 106),
    (186, 102), (214, 93), (105, 146), (131, 139), (159, 134), (186, 138), (214, 147), (64, 191), (91, 204), (118, 209),
    (146, 214), (172, 214), (200, 209), (226, 205), (254, 191),
];
const BUTTON_COUNT: i32 = 26;
const BUTTON_ORDER: [u8; 5] = [0, 11, 4, 17, 19];
/// Lisa's diary's pages' messages.
const DIARY_PAGES: [i32; 8] = [40, 42, 46, 41, 44, 43, 45, 47];
/// The squares that drop the stone (12 bits, four per picture), each picture's file.
const STONE_SQUARES: i32 = 1668;
const PICTURE_FILES: [i32; 7] = [1861, 1862, 1863, 1859, 1857, 1858, 1860];
/// The doors of squares: the squares lit each opens; the squares' places on the picture (3 grids, 3 rows, 3 columns of
/// x, y bytes).
pub const FIRST_DOOR_SQUARES: u32 = 81622479;
pub const SECOND_DOOR_SQUARES: u32 = 98551903;
pub const SQUARE_PLACES: [[[(i32, i32); 3]; 3]; 3] = [
    [[(133, 34), (159, 34), (185, 34)], [(133, 60), (159, 60), (185, 60)], [(133, 86), (159, 86), (185, 86)]],
    [[(67, 152), (93, 152), (120, 152)], [(67, 178), (93, 178), (120, 178)], [(67, 204), (93, 204), (119, 204)]],
    [[(198, 152), (224, 152), (251, 152)], [(198, 178), (224, 178), (251, 178)], [(198, 204), (224, 204), (251, 204)]],
];

/// The tracks: Lisa's first, Bloody Lisa's, the screwdriver's; Harry's animations for Lisa's scene (a file's number:
/// ANIM/HBM7_SLS).
const LISA_TRACK: &str = "cutscenes/NURSE1";
const BLOODY_LISA_TRACK: &str = "cutscenes/NURSE2";
const SCREWDRIVER_TRACK: &str = "cutscenes/DRIVR";
const HARRY_LISA_ANIMATIONS: i32 = 57;
/// The tracks' names: Harry, Lisa, Bloody Lisa, the light and its target, the door.
const HERO: &[u8] = b"HERO";
const LISA_NAME: &[u8] = b"LISA";
const BLOODY_LISA_NAME: &[u8] = b"BLS";
const LIGHT: &[u8] = b"LIGHT";
const LIGHT_TARGET: &[u8] = b"L_INT";
const DOOR_TRACK: &[u8] = b"ADOOR";

/// The pictures looked at.
const NINE_SQUARES_HINT_1: i32 = 1789;
const NINE_SQUARES_HINT_2: i32 = 1790;
const NINE_SQUARES_1: i32 = 1791;
const NINE_SQUARES_2: i32 = 1792;
const SCRAWLED_DESK: i32 = 1793;
const DOOR_PANEL: i32 = 1794;
const BIRD_CAGE: i32 = 1801;
const EMPTY_CAGE: i32 = 1806;
const CLOCK_KEY: i32 = 1813;
const LIVE_WIRE: i32 = 1838;
/// The steel plate screwed over the live wire (the picture the second part shows, map7_s02).
const PLATE_ON_WIRE: i32 = 1837;
const SQUARES_PANEL: i32 = 1864;
const LISA_DIARY: i32 = 1884;
const LITHOGRAPH: i32 = 1885;
const LITHOGRAPH_VERSE: i32 = 1887;
const NEWSPAPER: i32 = 1918;
const PLANT_BOOK: i32 = 1929;
const WATER_TAP: i32 = 1994;
const SQUARE_DOOR_PICTURE: i32 = 1788;

/// The places sounds play: the bird cage's lock; the faucet's squeak and key; the clock's glass flying (from, to),
/// breaking, its pieces landing; the screwdriver, the plate falling; the newspaper; the plant book; the key's sound; the
/// live wire's buzz.
const CAGE_PLACE: Vector = [-735805, -4096, -82124];
const FAUCET_PLACE: Vector = [-573644, -5734, -90726];
const FAUCET_KEY_PLACE: Vector = [-573644, 0, -90726];
const GLASS_FROM: Vector = [-68264, -5054, -251894];
const GLASS_TO: Vector = [-68264, -5054, -252713];
const GLASS_PLACE: Vector = [-64716, -5038, -246661];
const GLASS_LANDS: Vector = [-68403, -6144, -249036];
const SCREW_PLACE: Vector = [-258867, -5939, -569548];
const PLATE_PLACE: Vector = [-257638, 0, -569753];
const NEWSPAPER_PLACE: Vector = [412876, -4096, -81920];
const BOOK_PLACE: Vector = [400588, -4096, -78643];
const KEY_SOUND_PLACE: Vector = [-740556, -4096, -81920];
const BUZZ_PLACE: Vector = [-259276, -6553, -570163];

/// Characters: the puppet nurse (and its second kind), the doctor (and its second kind), Lisa, Bloody Lisa, the ghost
/// child.
const PUPPET_NURSE: i32 = 16;
const LISA: i32 = 32;
const BLOODY_LISA: i32 = 33;
const GHOST_CHILD_ALESSA: i32 = 35;
const CHARACTERS: &[(i32, chars::Update)] = &[
    (PUPPET_NURSE, chars::Update::PuppetNurse),
    (17, chars::Update::PuppetNurse),
    (18, chars::Update::PuppetDoctor),
    (19, chars::Update::PuppetDoctor),
    (LISA, chars::Update::Lisa),
    (BLOODY_LISA, chars::Update::BloodyLisa),
    (GHOST_CHILD_ALESSA, chars::Update::GhostChildAlessa),
];
/// The spawn points' flags the map's code writes.
const SPAWN_0: i32 = 1;
const SPAWN_1: i32 = 2;
const SPAWN_2: i32 = 4;
const SPAWN_3: i32 = 8;
const SPAWN_4: i32 = 16;
const EASY: i32 = -1;
const HARD: i32 = 1;

/// Items.
const KEY_OF_OPHIEL: u8 = 78;
const KEY_OF_HAGITH: u8 = 79;
const KEY_OF_PHALEG: u8 = 80;
const BIRD_CAGE_KEY: u8 = 117;
const PLIERS: u8 = 118;
const SCREWDRIVER: u8 = 119;
const CAMERA: u8 = 120;
const RING_OF_CONTRACT: u8 = 121;
const STONE_OF_TIME: u8 = 122;
const AMULET_OF_SOLOMON: u8 = 123;
const CREST_OF_MERCURY: u8 = 124;

/// Sounds: doors, the door slammed and hit, the faucet's squeaks and key, the squares' click, the bird cage's lock, the
/// stone moving, landing and lying, the door panel's button, the live wire's buzz, the newspaper, the plate falling, the
/// screwdriver, the camera's flash, the glass, the clock's knocks, the plant book, the panel solved, the page's sound;
/// Lisa's voice and another voice line; the key's sound; the ghost child's voice.
const DOOR_LOCKED_SOUND: i32 = 1344;
const DOOR_SLAM: i32 = 1336;
const DOOR_HIT: i32 = 1337;
const GLASS_LANDING: i32 = 1327;
const PANEL_OPEN: i32 = 1343;
const BOOK_SOUND: i32 = 1464;
const FAUCET_SQUEAK: i32 = 1642;
const FAUCET_KEY: i32 = 1643;
const SQUARE_CLICK: i32 = 1644;
const CAGE_LOCK: i32 = 1645;
const STONE_MOVING_SOUND: i32 = 1647;
const STONE_LANDS: i32 = 1648;
const STONE_LIES: i32 = 1649;
const BUTTON_CLICK: i32 = 1650;
const WIRE_BUZZ: i32 = 1653;
const PAPER_SOUND: i32 = 1654;
const PLATE_FALLS: i32 = 1655;
const SCREW_TURN: i32 = 1656;
const CAMERA_FLASH: i32 = 1657;
const GLASS_BREAKS: i32 = 1658;
const GLASS_CRACK: i32 = 1660;
const CLOCK_KNOCK: i32 = 1661;
const MENU_MAP_SOUND: i32 = 1308;
const LISA_VOICE: i32 = 4664;
const XA_4662: i32 = 4662;
const KEY_SOUND: i32 = 1646;
const GHOST_CHILD_VOICE: i32 = 4665;
const SQUARE_TOGGLE: i32 = 1652;
const CUTSCENE_SOUNDS_END: i32 = 19;
const HALF: i32 = 128;
const NO_FLAGS: i32 = 0;

/// Songs.
const UPDATE_TRACK: i32 = 1;
const TRACK_4: i32 = 4;
const TRACK_14: i32 = 14;
const TRACK_15: i32 = 15;
const TRACK_22: i32 = 22;

/// The controller's actions: enter, cancel, skip.
const ENTER: usize = 0;
const CANCEL: usize = 1;
const SKIP: usize = 2;

/// The world objects' models by name.
const NAME_DIARY: &str = "DIARY_HI";
const SAVE_PAD: &str = "PAD_NEAR";
const NAME_RIGHT_PICTURE: [&str; 2] = ["KAIGAR_H", "KAIGAR2_"];
const NAME_LEFT_PICTURE: [&str; 2] = ["KAIGAL_H", "KAIGAL2_"];
const NAME_KEY: &str = "KEY_HIDE";
const NAME_AMULET: &str = "GOFU_HID";
const NAME_PLIERS: &str = "PENCHI_H";
const NAME_DRIVER: &str = "DRIVER_H";
const NAME_ZUKAN: &str = "ZUKAN_HI";
const NAME_SCRAP: &str = "SCRAP_HI";
const NAME_PLATE: [&str; 2] = ["FUTA1_HI", "FUTA2_HI"];
const NAME_FAUCET: [&str; 2] = ["KEY1_HID", "KEY2_HID"];
const NAME_CAMERA: &str = "CAMERA_H";
const NAME_STONE: &str = "STONE1_H";
const NAME_STONE_MOVING: &str = "STONE2_H";
const NAME_STONE_LYING: &str = "STONE3_H";
const NAME_DOOR: &str = "DOOR_HID";
const NAME_RING: &str = "RING_NEA";
const NAME_CREST: &str = "GOFU_B_H";
const NAME_KEY_HAND: &str = "KEYX1_HI";
const NAME_OTHER_HAND: &str = "KEYX2_HI";
const NAME_HOLE: &str = "ANA_HIDE";
const NAME_CLOCK_STONE: &str = "STONE_HI";
const NAME_WINDOW: &str = "WINDOW_H";
const NAME_KUBOMI: &str = "KUBOMI_H";
const NAME_SLOW_DOORS: [&str; 6] = ["DR1L_HID", "DR1R_HID", "DR3L_HID", "DR3R_HID", "DR2L_HID", "DR2R_HID"];
const COMMON_MODELS: [&str; 6] = ["AIDKIT_N", "DRINK_NE", "AMPULE_N", "BULLET_N", "SHELL_NE", "SHOT_NEA"];

/// A place in metres.
const fn place(x: f32, y: f32, z: f32) -> Vector {
    [q12(x), q12(y), q12(z)]
}

/// A turn of pitch and heading, no roll.
const fn turn(pitch: f32, heading: f32) -> [i16; 3] {
    [deg(pitch), deg(heading), 0]
}

const DIARY_AT: (Vector, [i16; 3]) = (place(-180.0, 0.0, -140.755), turn(0.0, 180.0));
const SAVE_PAD_AT: (Vector, [i16; 3]) = (place(-16.6226, -1.2396, -59.0691), turn(0.0, 105.21));
const PICTURES_TURN: [i16; 3] = turn(0.0, 180.0);
const RIGHT_PICTURE_AT: Vector = place(56.0, -1.9, -19.25);
const LEFT_PICTURE_AT: Vector = place(56.0, -1.9, -21.45);
const KEY_OF_PHALEG_AT: (Vector, [i16; 3]) = (place(-181.05, 0.0, -20.0), turn(0.0, 180.0));
const AMULET_AT: Vector = place(17.072, -1.6, -19.2);
const BIRD_CAGE_KEY_AT: Vector = place(141.811, -0.4, -21.4512);
const PLIERS_AT: Vector = place(-19.2, 0.0, -97.45);
const SCREWDRIVER_AT: Vector = place(-19.2, 0.0, -97.45);
const PLANT_BOOK_AT: Vector = place(99.8, 0.0, -20.0);
const NEWSPAPER_AT: Vector = place(100.0, 0.0, -20.0);
const PLATE_AT: (Vector, [i16; 3]) = (place(-60.0, 0.0, -140.8), turn(0.0, 180.0));
const FAUCET_KEY_AT: (Vector, [i16; 3]) = (place(-140.0, 0.0, -20.0), turn(0.0, 90.0));
const CAMERA_AT: (Vector, [i16; 3]) = (place(-19.6, -0.8, -142.2), turn(0.0, 126.7));
const DOOR_AT: (Vector, [i16; 3]) = (place(182.5247, 0.0, -106.064), [0, 0, 0]);
const RING_AT: (Vector, [i16; 3]) = (place(-178.381, -0.5716, -98.846), [0, 0, deg(-32.5)]);
const CREST_AT: (Vector, [i16; 3]) = (place(-181.9, -0.57, -101.2), turn(0.0, 59.0));
const HANDS_AT: Vector = place(-16.6692, -1.23, -61.6);
const KEY_HAND_TURN: [i16; 3] = turn(25.6, 90.0);
const KEY_HAND_TURN_AFTER: [i16; 3] = turn(-113.0, 90.0);
const OTHER_HAND_TURN: [i16; 3] = turn(126.8, 90.0);
const OTHER_HAND_TURN_AFTER: [i16; 3] = turn(90.9, 90.0);
const HOLE_AT: (Vector, [i16; 3]) = (place(-16.6661, -0.7271, -61.6368), turn(0.0, 90.0));
const CLOCK_STONE_AT: (Vector, [i16; 3]) = (place(-16.6692, -0.71, -61.533), turn(0.0, 90.0));
const WINDOW_AT: (Vector, [i16; 3]) = (place(-16.666, -1.235, -61.503), turn(0.0, 90.0));
const HOLLOW_AT: Vector = place(-139.5, 0.0, -138.1);

const fn pickup(x: (i32, i32, i32, i32), z: (i32, i32, i32, i32), taken: i32, model: usize, at: Vector, turn_y: i16) -> LyingPickup {
    LyingPickup { x, z, taken, model, at, turn: [0, turn_y, 0] }
}

/// The common pick-ups on the ground: their chunk, their flag, the model and the place.
const LYING_PICKUPS: [LyingPickup; 8] = [
    pickup((1, -5, -1, -5), (1, -3, -1, -3), RIFLE_SHELLS_TAKEN, 4, [-749363, -5120, -421187], 0),
    pickup((1, -1, 0, 0), (1, -4, -1, -4), BULLETS_1_TAKEN, 3, [-85196, -4096, -571801], 978),
    pickup((1, 3, -1, 3), (1, -1, 0, 0), DRINK_1_TAKEN, 1, [403865, -4096, -78233], 0),
    pickup((1, -5, -1, -5), (1, -1, 0, 0), BULLETS_2_TAKEN, 3, [-746700, -2867, -83763], 0),
    pickup((1, -1, 0, 0), (1, -2, -1, -2), SHOTGUN_SHELLS_TAKEN, 5, [-83968, -2867, -244817], 0),
    pickup((1, -1, 0, 0), (1, -2, -1, -2), FIRST_AID_KIT_TAKEN, 0, [-71270, -2048, -237813], 0),
    pickup((1, 2, -1, 2), (1, -2, -1, -2), BULLETS_3_TAKEN, 3, [251621, -3686, -233996], 170),
    pickup((1, 2, -1, 2), (1, -2, -1, -2), DRINK_2_TAKEN, 1, [235520, -3686, -251084], 0),
];
const RIFLE_SHELLS_TAKEN: i32 = 27;
const BULLETS_1_TAKEN: i32 = 28;
const DRINK_1_TAKEN: i32 = 29;
const BULLETS_2_TAKEN: i32 = 30;
const SHOTGUN_SHELLS_TAKEN: i32 = 31;
const FIRST_AID_KIT_TAKEN: i32 = 32;
const BULLETS_3_TAKEN: i32 = 33;
const DRINK_2_TAKEN: i32 = 86;

// ---- The place's state ----------------------------------------------------------------------------------------------

/// What a door of squares keeps (shared with map7_s02).
#[derive(Clone, Copy, Debug, Default)]
pub struct SquareDoor {
    pub cursor: [i32; 2],
    pub lit: u32,
}

/// The rest of a step that waited for the file queue inside its tick, by what it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterLoads {
    LisaTrack,
    LisaModel,
    LisaSkipped,
    LisaSkippedEnd,
    BloodyTrack,
    BloodyEnd,
    ScrewTrack,
    GhostModel,
    PanelPicture,
    SquareDoorPicture,
}

/// The place's own values from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    track: Option<Cutscene>,
    track_read: Option<Asked>,
    loads_wait: Option<AfterLoads>,
    /// The time on the cutscene's timeline (4096ths of a keyframe).
    cutscene_time: i32,
    voice_line: u8,
    /// The door follows its track in Bloody Lisa's scene; its place and turn.
    door_on_track: bool,
    door_at: (Vector, [i16; 3]),
    /// The faucet's squeaks still to come, the clock's knocks so far.
    faucet_squeaks: [i16; 4],
    clock_knocks: u8,
    /// The cursor over a picture, x and y from the centre; the last five buttons pressed.
    cursor: [i32; 2],
    buttons_pressed: [u8; 5],
    diary_page: usize,
    chosen_square: i32,
    picture: i32,
    stone_fall_speed: u16,
    stone_at: (Vector, [i16; 3]),
    next_screw_sound: i16,
    next_buzz: i16,
    door_speeds: [i16; 2],
    /// Where the six slow doors stand; their z is the elevator car's `door_z` (the same six objects).
    slow_doors: Vector,
    /// The elevator's car (the shared rule's state).
    pub script: shared::Script,
    key_sound_time: i32,
    ghost_fade: i16,
    square_door: SquareDoor,
    /// The cursor's picture, asked with an event's panel (the game's effects picture).
    cursor_picture: Option<u32>,
    models: Models,
}

/// Every world object's model number.
#[derive(Clone, Copy, Debug, Default)]
struct Models {
    diary: usize,
    save_pad: usize,
    right_picture: [usize; 2],
    left_picture: [usize; 2],
    key_of_phaleg: usize,
    amulet: usize,
    bird_cage_key: usize,
    pliers: usize,
    screwdriver: usize,
    plant_book: usize,
    newspaper: usize,
    key_of_aratron: usize,
    plate: [usize; 2],
    faucet_key: [usize; 2],
    camera: usize,
    stone: usize,
    stone_moving: usize,
    stone_lying: usize,
    door: usize,
    ring: usize,
    crest: usize,
    key_hand: usize,
    other_hand: usize,
    hole: usize,
    clock_stone: usize,
    window: usize,
    hollow: usize,
    slow_doors: [usize; 6],
    common: [usize; 6],
}

/// The place's name.
pub const NAME: &str = "map7_s01";

/// The play state of an event that runs one of the map's functions; the live wire's function, its message "A steel
/// plate is screwed to the wall." and the plate's picture's level.
const FUNCTION_EVENT: u8 = 10;
const LIVE_WIRE_FUNCTION: u8 = 36;
const PLATE_SCREWED_MESSAGE: i32 = 87;
const PLATE_LEVEL: u8 = 112;

/// The live wire's event runs whatever the plate's state, as the second part's does (map7_s02's needs no flag): the
/// file's needs the plate unscrewed, leaving the screwed plate to a plain message with no picture (a bug of the
/// original fixed; Konami's later disc shows the picture). Set as the map is read; the converted file keeps it.
pub fn live_wire_event_for_both_states(maps: &mut crate::records::maps::Maps) {
    let Some(map) = maps.maps.iter_mut().find(|m| m.name == NAME) else { return };
    for e in map.events.iter_mut() {
        if e.play_state == FUNCTION_EVENT && e.parameter == LIVE_WIRE_FUNCTION && e.needed_flag as i32 == PLATE_UNSCREWED {
            e.needed_flag = 0;
        }
    }
}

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
    resume: Some(resume_after_loads),
    characters: CHARACTERS,
    ..NONE
};

fn start_map_state() -> MapState {
    MapState::Map7S01(Box::default())
}

fn st(w: &mut World) -> &mut State {
    if !matches!(w.maps, MapState::Map7S01(_)) {
        w.maps = MapState::Map7S01(Box::default());
    }
    match &mut w.maps {
        MapState::Map7S01(state) => state,
        _ => unreachable!(),
    }
}

/// This place's door of squares.
fn square_door_of(w: &mut World) -> &mut SquareDoor {
    &mut st(w).square_door
}

// ---- Helpers --------------------------------------------------------------------------------------------------------

fn step(w: &World) -> i32 {
    w.states.play_steps[0]
}

fn sub_step(w: &World) -> i32 {
    w.states.play_steps[1]
}

fn next(w: &mut World) {
    crate::next_play_step(w);
}

fn set_step(w: &mut World, step: i32) {
    crate::set_play_step(w, step);
}

fn flag(w: &World, f: i32) -> bool {
    story_flag(w, f)
}

fn pressed(w: &World, action: usize) -> bool {
    w.input.pads.first().is_some_and(|p| p.pressed.any(w.options.controls[action]))
}

/// Whether the skip button was pressed this frame (a look at it the X note counts: asked only at a scene's steps the
/// button skips at).
fn skip_pressed(w: &World) -> bool {
    crate::xnote::skippable(true);
    pressed(w, SKIP)
}

fn fade_step(w: &mut World, command: u32, out: bool, kind: i32, speed: i32) {
    events::screen_fade(w, command, out, kind, speed, false);
}

fn set_animation(w: &mut World, who: Walker, state: i32) {
    events::animate(w, AnimCommand::SetState, who, state, false);
}

fn message(w: &mut World, s: &mut Services<'_>, m: i32) {
    events::show_message(w, s, false, m, 0, 0, 0, false);
}

fn say(w: &mut World, s: &mut Services<'_>, m: i32) {
    let line = st(w).voice_line;
    let after = events::show_spoken_message(w, s, m, &VOICE_COMMANDS, line);
    st(w).voice_line = after;
}

/// The cutscene's timeline moved on at 10 keyframes a second from `start` to `end`.
fn advance(w: &mut World, start: i32, end: i32, stop_at_end: bool, then_next: bool) {
    let time = st(w).cutscene_time;
    let time = events::advance_cutscene_timer(w, time, q12(10.0), q12(start as f32), q12(end as f32), stop_at_end, then_next);
    st(w).cutscene_time = time;
}

fn on_track(w: &mut World, name: &[u8], time: i32) -> (Vector, [i16; 3]) {
    st(w).track.as_ref().and_then(|t| cutscene::character(t, name, time)).unwrap_or_default()
}

fn set_harry_on_track(w: &mut World, time: i32) {
    let (position, rotation) = on_track(w, HERO, time);
    w.harry.position = position;
    w.harry.rotation = rotation;
}

fn set_first_on_track(w: &mut World, name: &[u8], time: i32) {
    let (position, rotation) = on_track(w, name, time);
    let c = first_character(w);
    c.position = position;
    c.rotation = rotation;
}

/// The camera along the cutscene's track at `time`, warped there.
fn camera_along_track(w: &mut World, time: i32) {
    let Some(track) = st(w).track.clone() else { return };
    let (at, along) = (cutscene::camera_at(&track, time), crate::camera::Along::track(&track, time));
    w.camera.set_projection(at.projection as i16);
    w.camera.move_along(at.position, None, along);
    w.camera.look_along(at.look_at, None, along);
}

fn warp_camera(w: &mut World, at: Vector, looking_at: Vector) {
    move_camera(w, None, at[0], at[1], at[2], 0, 0, 0, 0, true);
    look_camera(w, None, looking_at[0], looking_at[1], looking_at[2], 0, 0, 0, 0, true);
}

fn back_to_gameplay(w: &mut World, s: &mut Services<'_>) {
    harry::unfreeze(w, s, 0);
    crate::set_play_state(w, PlayState::Gameplay);
}

fn back_to_auto(w: &mut World, warp: bool) {
    let height = w.view.screen.height as i32;
    w.camera.back_to_auto(warp, height);
}

fn picture(w: &mut World, s: &mut Services<'_>, command: PictureCommand, file: i32) {
    events::picture(w, s, command, file, false);
}

/// The event's wait for the file queue inside its tick; once over, what the step does after it. False while it waits.
fn after_loads(w: &mut World, s: &mut Services<'_>) -> bool {
    loop {
        if !crate::frame::wait_for_loads(w, s) {
            return false;
        }
        chars::finish_loads(w, s);
        if w.files.length() != 0 {
            continue;
        }
        return true;
    }
}

/// The wait begun for `wait`; true when it is over in this tick (the caller goes on).
fn begin_wait(w: &mut World, s: &mut Services<'_>, wait: AfterLoads) -> bool {
    st(w).loads_wait = Some(wait);
    if after_loads(w, s) {
        st(w).loads_wait = None;
        true
    } else {
        false
    }
}

/// An event waiting for the file queue inside its tick.
pub fn waits_for_loads(w: &World) -> bool {
    matches!(&w.maps, MapState::Map7S01(state) if state.loads_wait.is_some())
}

/// The tick resumed in an event's wait for the file queue: true once the event's function has ended.
pub fn resume_after_loads(w: &mut World, s: &mut Services<'_>) -> bool {
    if !after_loads(w, s) {
        return false;
    }
    let wait = st(w).loads_wait.take();
    match wait {
        Some(AfterLoads::LisaTrack) => {
            lisa_tracks_in(w, s);
            lisa_tail(w, s);
        }
        Some(AfterLoads::LisaModel) => {
            chars::spawn(w, LISA, 0, q12(130.0), q12(-70.0), deg(0.0), 3);
            next(w);
            lisa_step_3_rest(w, s);
            lisa_tail(w, s);
        }
        Some(AfterLoads::LisaSkipped) => {
            next(w);
            lisa_end(w, s);
        }
        Some(AfterLoads::LisaSkippedEnd) => {
            lisa_end_after(w, s);
        }
        Some(AfterLoads::BloodyTrack) => {
            bloody_track_in(w, s);
            bloody_tail(w);
        }
        Some(AfterLoads::BloodyEnd) => {
            next(w);
            bloody_end(w, s);
        }
        Some(AfterLoads::ScrewTrack) => {
            screw_track_in(w, s);
            advance(w, 0, 31, false, true);
            screw_sound(w, s);
            screw_tail(w);
        }
        Some(AfterLoads::GhostModel) => ghost_model_in(w, s),
        Some(AfterLoads::PanelPicture) => panel_picture_in(w, s),
        Some(AfterLoads::SquareDoorPicture) => square_door_picture_in(w, s),
        None => {}
    }
    true
}

// ---- The event table ------------------------------------------------------------------------------------------------

/// The place's event function `index` (its place in the file's list of 47).
pub fn event(w: &mut World, s: &mut Services<'_>, index: i32) {
    match index {
        0 => doors::jammed(w, s),
        1 => doors::locked(w, s),
        2 => doors::unlocked(w, s),
        3 => take_pickup(w, s),
        4 => carved_door_locked(w, s, 81),
        5 => carved_door_locked(w, s, 83),
        6 => carved_door_locked(w, s, 85),
        7 => doors::use_key(w, s, &KeyUse { key: KEY_OF_OPHIEL, message: 48, flags: &[OPHIEL_DOOR_OPEN] }),
        8 => doors::use_key(w, s, &KeyUse { key: KEY_OF_HAGITH, message: 49, flags: &[HAGITH_DOOR_OPEN] }),
        9 => doors::use_key(w, s, &KeyUse { key: KEY_OF_PHALEG, message: 50, flags: &[PHALEG_DOOR_OPEN] }),
        10 => spoken_message_15(w, s),
        11 => inspect::show_message_over_picture(w, s, BIRD_CAGE, 0, 0, 78),
        12 => use_bird_cage_key(w, s),
        13 => events::take_item(w, s, KEY_OF_PHALEG, 1, KEY_OF_PHALEG_TAKEN, 59),
        14 => inspect::show_message_over_picture(w, s, WATER_TAP, 0, 0, 68),
        15 => turn_faucet(w, s),
        16 => pickups::take_from_floor(w, s, KEY_OF_OPHIEL, 1, KEY_OF_OPHIEL_TAKEN, 57),
        17 => inspect::show_message_over_picture(w, s, CLOCK_KEY, 0, 0, 65),
        18 => break_clock_glass(w, s),
        19 => events::take_item(w, s, KEY_OF_HAGITH, 1, KEY_OF_HAGITH_TAKEN, 58),
        20 => inspect::show_message_over_picture(w, s, SCRAWLED_DESK, 0, 0, 62),
        21 => events::take_item(w, s, PLIERS, 1, PLIERS_TAKEN, 52),
        22 => events::take_item(w, s, SCREWDRIVER, 1, SCREWDRIVER_TAKEN, 53),
        23 => lithograph(w, s, LITHOGRAPH, 70),
        24 => lithograph(w, s, LITHOGRAPH_VERSE, 71),
        25 => door_panel(w, s),
        26 => events::take_item(w, s, AMULET_OF_SOLOMON, 1, AMULET_OF_SOLOMON_TAKEN, 60),
        27 => lisa_scene(w, s),
        28 => bloody_lisa(w, s),
        29 => lisa_diary(w, s),
        30 => picture_with_panel(w, s),
        31 => pickups::take_from_floor(w, s, STONE_OF_TIME, 1, STONE_OF_TIME_TAKEN, 56),
        32 => events::take_item(w, s, CREST_OF_MERCURY, 1, CREST_OF_MERCURY_TAKEN, 61),
        33 => events::take_item(w, s, RING_OF_CONTRACT, 1, RING_OF_CONTRACT_TAKEN, 51),
        34 => events::take_item(w, s, CAMERA, 1, CAMERA_TAKEN, 55),
        35 => unscrew_plate(w, s),
        36 => key_on_live_wire(w, s),
        37 => ghost_child_alessa(w, s),
        38 => nine_squares_picture(w, s),
        39 => photograph_nine_squares(w, s),
        40 => square_door(w, s, square_door_of, false),
        41 => newspaper(w, s),
        42 => plant_book(w, s),
        43 => events::take_item(w, s, BIRD_CAGE_KEY, 1, BIRD_CAGE_KEY_TAKEN, 54),
        44 => elevator::run(w, s, &elevator::NOWHERE),
        45 => doors_open_slowly(w, s),
        46 => inspect::show_message_over_picture(w, s, EMPTY_CAGE, 0, 0, 80),
        _ => {}
    }
}

// ---- Music ----------------------------------------------------------------------------------------------------------

/// The room's music: on entering (`room_song`) the song, else Nowhere's layers.
pub fn room_music(w: &mut World, s: &mut Services<'_>, room_song: u32) {
    if room_song != 0 {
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
    } else {
        crate::sound::nowhere::room_music(w, s, room_song);
    }
}

// ---- Lisa -----------------------------------------------------------------------------------------------------------

/// Lisa's first scene, the rest of step 0 once the track and Harry's animations are in: the model asked, the borders
/// shown, the light dimmed, the song changed.
fn lisa_tracks_in(w: &mut World, s: &mut Services<'_>) {
    take_track(w, s);
    st(w).cutscene_time = 0;
    chars::free_models(w, s);
    chars::load_model(w, s, LISA);
    fade::fade_in_default_speed(w);
    w.events.borders.step = BORDERS_SHOWN;
    w.environment.attachment.strength = q12(0.8) as i16;
    w.play.session_flags |= SESSION_CUTSCENE;
    w.environment.flashlight_on(&mut w.save.item_toggles);
    set_animation(w, Walker::Harry, 51);
    harry::empty_hand(w);
    items::held::show(w, false);
    requests::change_song(w, TRACK_4);
    next(w);
    requests::crossfade_to(w, s, TRACK_4);
}

fn take_track(w: &mut World, s: &mut Services<'_>) {
    if let Some(asked) = st(w).track_read.take() {
        let track = s.loads.take::<Cutscene>(asked.load);
        st(w).track = track;
    }
}

fn read_track(w: &mut World, s: &mut Services<'_>, name: &str) {
    let asked = w.files.request_record::<Cutscene>(s.loads, name);
    st(w).track_read = Some(asked);
}

/// The rest of step 3 (and the whole of step 4): "Harry?" along the track.
fn lisa_step_3_rest(w: &mut World, s: &mut Services<'_>) {
    say(w, s, 17);
    advance(w, 0, 20, true, false);
    events::wait(w, q12(0.8), false);
}

/// The game's end of Lisa's scene (past its steps): the scene over and her despawned.
fn lisa_end_after(w: &mut World, s: &mut Services<'_>) {
    crate::set_play_state(w, PlayState::Gameplay);
    set_story_flag(w, LISA_SCENE_OVER);
    chars::despawn(w, 0);
    requests::request(w, s, CUTSCENE_SOUNDS_END);
    lisa_tail(w, s);
}

/// What the end of her scene does past the second wait.
fn lisa_end(w: &mut World, s: &mut Services<'_>) {
    if !begin_wait(w, s, AfterLoads::LisaSkippedEnd) {
        return;
    }
    lisa_end_after(w, s);
}

/// Lisa in the nurses' room: Harry's animations for it and the track read while the borders show and the light dims,
/// her model read and her placed; "Harry?", her lines as she understands ("I'm the same as them"), "Save me from them.
/// Please... Harry...", her voice as she turns, Bloody Lisa's model reading as the picture fades; Harry put at the room's
/// door. The skip button jumps to a quick fade from step 4 to 20 (then the same loads at once). While the timeline runs
/// it places Harry, Lisa and the camera.
pub fn lisa_scene(w: &mut World, s: &mut Services<'_>) {
    if (4..=20).contains(&step(w)) && skip_pressed(w) {
        set_step(w, 22);
    }
    let now = step(w);
    let harry_is = Walker::Harry;
    let lisa = Walker::Character(0);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                st(w).voice_line = 0;
                harry::ask_keyframes_over(w, s, HARRY_LISA_ANIMATIONS);
                read_track(w, s, LISA_TRACK);
                if !begin_wait(w, s, AfterLoads::LisaTrack) {
                    return;
                }
                lisa_tracks_in(w, s);
            } else {
                requests::crossfade_to(w, s, TRACK_4);
            }
        }
        2 => fade_step(w, FADE_AUTO, false, FADE_BLACK, q12(1.0)),
        3 | 4 => {
            if now == 3 {
                if !begin_wait(w, s, AfterLoads::LisaModel) {
                    return;
                }
                chars::spawn(w, LISA, 0, q12(130.0), q12(-70.0), deg(0.0), 3);
                next(w);
            }
            lisa_step_3_rest(w, s);
        }
        5 | 6 => {
            if now == 5 {
                set_animation(w, harry_is, 72);
                next(w);
            }
            say(w, s, 17);
            advance(w, 0, 20, true, false);
        }
        7 => advance(w, 0, 20, true, true),
        8 | 9 => {
            if now == 8 {
                set_animation(w, lisa, 5);
                set_animation(w, harry_is, 51);
                st(w).cutscene_time = q12(21.0);
                next(w);
            }
            say(w, s, 18);
        }
        10 => say(w, s, 24),
        11 | 12 => {
            if now == 11 {
                set_animation(w, lisa, 17);
                next(w);
            }
            say(w, s, 27);
            advance(w, 22, 97, false, false);
        }
        13 | 14 => {
            if now == 13 {
                next(w);
            }
            advance(w, 22, 97, false, true);
        }
        15 | 16 => {
            if now == 15 {
                set_animation(w, harry_is, 155);
                requests::request(w, s, LISA_VOICE);
                next(w);
            }
            advance(w, 22, 132, true, true);
        }
        17 | 18 => {
            if now == 17 {
                set_animation(w, lisa, 18);
                set_story_flag(w, LISA_TURNED);
                next(w);
            }
            advance(w, 133, 157, true, true);
        }
        19 | 20 => {
            if now == 19 {
                chars::load_model(w, s, BLOODY_LISA);
                put_harry_at_door(w, s);
                next(w);
            }
            fade_step(w, FADE_AUTO, true, FADE_BLACK, q12(0.5));
        }
        21 => crate::end_play_steps(w),
        22 => fade_step(w, FADE_AUTO, true, FADE_BLACK, 0),
        _ => {
            if now == 23 {
                set_story_flag(w, LISA_SCENE_SKIPPED);
                next(w);
            }
            if now == 23 || now == 24 {
                put_harry_at_door(w, s);
                chars::load_model(w, s, BLOODY_LISA);
                if !begin_wait(w, s, AfterLoads::LisaSkipped) {
                    return;
                }
                next(w);
            }
            lisa_end(w, s);
            return;
        }
    }
    lisa_tail(w, s);
}

/// While the timeline runs: Harry, Lisa and the camera on the track.
fn lisa_tail(w: &mut World, _s: &mut Services<'_>) {
    let time = st(w).cutscene_time;
    if time >= 0 {
        set_harry_on_track(w, time);
        set_first_on_track(w, LISA_NAME, time);
        camera_along_track(w, time);
    }
}

/// Harry at the nurses' room's door, the chunks around him chosen again.
fn put_harry_at_door(w: &mut World, s: &mut Services<'_>) {
    w.harry.position[0] = q12(180.0);
    w.harry.position[2] = q12(-100.0);
    map::choose_chunks_and_check(w, s);
}

/// Bloody Lisa's track read: she appears behind Harry on her first keyframes, the door still off its track.
fn bloody_track_in(w: &mut World, s: &mut Services<'_>) {
    take_track(w, s);
    let [x, _, z] = w.harry.position;
    chars::spawn(w, BLOODY_LISA, 0, x, z.wrapping_add(q12(1.0)), 0, 3);
    let state = st(w);
    state.cutscene_time = 0;
    state.voice_line = 0;
    state.door_on_track = false;
    next(w);
}

/// Bloody Lisa comes for Harry: she appears behind him (the track), the light leaves his chest to follow its own track
/// toward its target, he slams the door (from then the door follows its track) and she hits it, her voice; the picture
/// fades out while the voice plays, then Harry's own animations come back, the light on his chest, the weapon in his
/// hand. The skip button jumps to a quick fade from step 2 to 15.
pub fn bloody_lisa(w: &mut World, s: &mut Services<'_>) {
    if (2..=15).contains(&step(w)) && skip_pressed(w) {
        set_step(w, 17);
    }
    let now = step(w);
    let lisa = Walker::Character(0);
    'steps: {
        match now {
            0 => {
                read_track(w, s, BLOODY_LISA_TRACK);
                if !begin_wait(w, s, AfterLoads::BloodyTrack) {
                    return;
                }
                bloody_track_in(w, s);
            }
            1 | 2 => {
                if now == 1 {
                    set_animation(w, Walker::Harry, 156);
                    set_animation(w, lisa, 6);
                    fade_step(w, FADE_START, false, FADE_BLACK, 0);
                    next(w);
                }
                advance(w, 0, 43, true, true);
            }
            3 => advance(w, 44, 59, true, true),
            4 | 5 => {
                if now == 4 {
                    set_animation(w, Walker::Harry, 157);
                    w.environment.attachment.bone = None;
                    w.environment.attachment.turn_bone = None;
                    w.environment.attachment.strength = q12(1.0) as i16;
                    w.environment.flare_off = true;
                    next(w);
                }
                advance(w, 60, 76, true, true);
                let time = st(w).cutscene_time;
                let (light_at, _) = on_track(w, LIGHT, time);
                let (target, _) = on_track(w, LIGHT_TARGET, time);
                w.environment.attachment.place = light_at;
                let dy = target[1].wrapping_sub(light_at[1]);
                let (dx, dz) = (target[0].wrapping_sub(light_at[0]), target[2].wrapping_sub(light_at[2]));
                let level = crate::maps::distance_q6(dx, dz);
                w.environment.attachment.angles = [(-maths::atan2(dy, level)) as i16, maths::atan2(dx, dz) as i16, 0];
            }
            6 | 7 => {
                if now == 6 {
                    st(w).door_on_track = true;
                    w.environment.attachment = Attachment::on_chest();
                    w.environment.attachment.strength = q12(0.8) as i16;
                    w.environment.flare_off = false;
                    let door = st(w).door_at.0;
                    requests::play_at(w, s, DOOR_SLAM, door, HALF, NO_FLAGS);
                    next(w);
                }
                advance(w, 77, 100, true, true);
            }
            8 | 9 => {
                if now == 8 {
                    set_animation(w, Walker::Harry, 158);
                    chars::despawn(w, 0);
                    let door = st(w).door_at.0;
                    requests::play_at(w, s, DOOR_HIT, door, HALF, NO_FLAGS);
                    next(w);
                }
                advance(w, 101, 152, true, false);
                events::wait(w, q12(0.3), false);
            }
            10 | 11 => {
                if now == 10 {
                    requests::request(w, s, XA_4662);
                    next(w);
                }
                advance(w, 101, 142, false, true);
            }
            12 | 13 => {
                if now == 12 {
                    next(w);
                }
                advance(w, 101, 152, true, false);
                fade_step(w, FADE_AUTO, true, FADE_BLACK, q12(0.25));
            }
            14 | 15 => {
                if now == 14 {
                    if !requests::idle(w) {
                        break 'steps;
                    }
                    next(w);
                }
                events::wait(w, q12(2.0), false);
            }
            16 => set_step(w, 19),
            17 => fade_step(w, FADE_AUTO, true, FADE_BLACK, 0),
            18 => {
                requests::request(w, s, CUTSCENE_SOUNDS_END);
                chars::despawn(w, 0);
                next(w);
            }
            _ => {
                if now == 19 {
                    let map = w.save.map as i32;
                    harry::read_map_keyframes(w, s, map);
                    if !begin_wait(w, s, AfterLoads::BloodyEnd) {
                        return;
                    }
                    next(w);
                }
                bloody_end(w, s);
            }
        }
    }
    bloody_tail(w);
}

/// Her scene's end: Harry free, the light back, the camera automatic.
fn bloody_end(w: &mut World, s: &mut Services<'_>) {
    harry::unfreeze(w, s, 0);
    crate::set_play_state(w, PlayState::Gameplay);
    st(w).cutscene_time = -1;
    back_to_auto(w, true);
    set_story_flag(w, BLOODY_LISA_OVER);
    fade_step(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
    w.environment.flare_off = false;
    w.environment.attachment = Attachment::on_chest();
    w.environment.attachment.strength = q12(1.0) as i16;
    w.environment.flashlight_on(&mut w.save.item_toggles);
    harry::restore_weapon(w);
    items::held::show(w, true);
    chars::free_models(w, s);
    fade_step(w, FADE_START, false, FADE_BLACK, q12(1.0));
}

/// While the timeline runs: Harry, Lisa, the door on its track, the camera.
fn bloody_tail(w: &mut World) {
    let time = st(w).cutscene_time;
    if time < 0 {
        return;
    }
    set_harry_on_track(w, time);
    set_first_on_track(w, BLOODY_LISA_NAME, time);
    if st(w).door_on_track {
        let door = on_track(w, DOOR_TRACK, time);
        st(w).door_at = door;
    }
    camera_along_track(w, time);
}

// ---- Doors and keys, the bird cage, the things to read --------------------------------------------------------------

/// A carved door (its own locked message, the locked sound).
fn carved_door_locked(w: &mut World, s: &mut Services<'_>, message: i32) {
    let at = doors::event_door(w);
    events::show_message_with_sound(w, s, message, DOOR_LOCKED_SOUND, at);
}

/// Harry stops and message 15 is spoken, then control back (no event of the table calls it).
fn spoken_message_15(w: &mut World, s: &mut Services<'_>) {
    match step(w) {
        now @ (0 | 1) => {
            if now == 0 {
                harry::freeze(w, s);
                st(w).voice_line = 0;
                next(w);
            }
            let line = st(w).voice_line;
            let after = events::show_spoken_message(w, s, 15, &[4665, 4683], line);
            st(w).voice_line = after;
        }
        _ => {
            harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
        }
    }
}

/// The bird cage key used: its lock's sound, "Used the Bird cage key.", the key gone, the cage open.
fn use_bird_cage_key(w: &mut World, s: &mut Services<'_>) {
    events::show_message_with_sound(w, s, 79, CAGE_LOCK, CAGE_PLACE);
    items::inventory::remove(w, BIRD_CAGE_KEY, 1);
    set_story_flag(w, BIRD_CAGE_OPENED);
}

/// The slate ("There is a slate.", its picture dimmed to 13/32), or its verse.
fn lithograph(w: &mut World, s: &mut Services<'_>, file: i32, m: i32) {
    w.events.pictures.level = Some(104);
    inspect::show_message_over_picture(w, s, file, 0, 0, m);
}

/// The faucet turned with the pliers: a fade while Harry stops and puts his weapon away, then at the faucet (the camera
/// on it) he turns it, three squeaks after 1.9, 1.5 and 1.5 seconds, the key dropping 0.4 seconds later; when his
/// animation ends, the fade back.
pub fn turn_faucet(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                st(w).faucet_squeaks = [q12(1.9) as i16, q12(1.5) as i16, q12(1.5) as i16, q12(0.4) as i16];
                fade_step(w, FADE_START, true, FADE_SCREEN_BORDERS, 0);
                harry::empty_hand(w);
                items::held::show(w, false);
                next(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => fade_step(w, FADE_WAIT, true, FADE_SCREEN_BORDERS, 0),
        3 | 4 => {
            if now == 3 {
                set_animation(w, Walker::Harry, 145);
                warp_camera(w, place(-139.38, -0.92, -19.99), place(-141.0, -1.64, -23.58));
                w.harry.position[0] = q12(-140.0);
                w.harry.position[2] = q12(-21.7);
                w.harry.rotation[1] = q12(0.5) as i16;
                next(w);
            }
            let dt = w.clock.delta_time;
            for i in 0..4 {
                let t = st(w).faucet_squeaks[i];
                if t > 0 {
                    let left = t.wrapping_sub(dt as i16);
                    st(w).faucet_squeaks[i] = left;
                    if left > 0 {
                        break;
                    }
                    st(w).faucet_squeaks[i] = 0;
                    if i == 3 {
                        next(w);
                        break;
                    }
                    requests::play_at(w, s, FAUCET_SQUEAK, FAUCET_PLACE, HALF, NO_FLAGS);
                    break;
                }
            }
        }
        5 | 6 => {
            if now == 5 {
                requests::play_at(w, s, FAUCET_KEY, FAUCET_KEY_PLACE, HALF, NO_FLAGS);
                next(w);
            }
            events::animate(w, AnimCommand::AwaitEnd, Walker::Harry, 0, false);
        }
        7 => fade_step(w, FADE_AUTO, true, FADE_BLACK, 0),
        _ => {
            back_to_gameplay(w, s);
            harry::restore_weapon(w);
            items::held::show(w, true);
            back_to_auto(w, true);
            fade_step(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            fade_step(w, FADE_START, false, FADE_BLACK, 0);
            set_story_flag(w, FAUCET_TURNED);
        }
    }
}

/// The clock's glass broken: the borders, the glass's picture read, a crack's sound, the camera on the clock and Harry
/// before it; once the chunks are in, five knocks 1.4 seconds apart, a wait, the glass flying off with its sound and
/// Harry's animation, the pieces landing.
pub fn break_clock_glass(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                fade::fade_in_default_speed(w);
                w.events.borders.step = BORDERS_SHOWN;
                glass::read_picture(w, s);
                set_story_flag(w, BREAKING_CLOCK_GLASS);
                requests::play_at(w, s, GLASS_CRACK, CLOCK_PLACE, HALF, NO_FLAGS);
                st(w).clock_knocks = 0;
                warp_camera(w, place(-15.39, -3.6, -61.47), place(-17.38, -0.18, -60.85));
                w.harry.position[0] = q12(-16.7);
                w.harry.position[2] = q12(-61.15);
                w.harry.rotation[1] = q12(0.5) as i16;
                next(w);
            }
            fade_step(w, FADE_AUTO, false, FADE_BLACK, 0);
        }
        3 => {
            if map::chunks_loaded(w, s) {
                glass::take_picture(w, s);
                next(w);
            }
        }
        4 => {
            if w.states.play_step_data[0] == 0 {
                requests::play_at(w, s, CLOCK_KNOCK, CLOCK_PLACE, HALF, NO_FLAGS);
                st(w).clock_knocks = st(w).clock_knocks.wrapping_add(1);
                if st(w).clock_knocks == 5 {
                    next(w);
                } else {
                    w.states.play_step_data[0] = w.states.play_step_data[0].wrapping_add(1);
                }
                return;
            }
            let dt = w.clock.delta_time;
            let data = &mut w.states.play_step_data[0];
            *data = data.wrapping_add(dt);
            if *data > q12(1.4) {
                *data = 0;
            }
        }
        5 => events::wait(w, q12(2.5), false),
        6 | 7 => {
            if now == 6 {
                glass::shatter(w, GLASS_FROM, GLASS_TO, q12(2.4) as i16, q12(0.022), q12(0.18) as i16, q12(0.2) as i16, q12(0.05), 0);
                requests::play_at(w, s, GLASS_BREAKS, GLASS_PLACE, HALF, NO_FLAGS);
                set_animation(w, Walker::Harry, 167);
                next(w);
            }
            events::wait(w, q12(0.2), false);
        }
        2 | 8 | 9 => {
            if now == 8 {
                requests::play_at(w, s, GLASS_LANDING, GLASS_LANDS, HALF, NO_FLAGS);
                next(w);
            }
            events::wait(w, q12(1.0), false);
        }
        _ => {
            back_to_gameplay(w, s);
            back_to_auto(w, true);
            w.harry.position[2] = q12(-60.7);
            fade_step(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            set_story_flag(w, CLOCK_GLASS_BROKEN);
        }
    }
}

/// The steel plate over the live wire: still screwed on, its picture (dimmed to 7/16) and "A steel plate is screwed to
/// the wall." (the second part's rule, map7_s02; the original showed the message alone here, the file's plain message
/// event); unscrewed, the key on the wire (its picture), buzzing at random every 0.2 to 2.2 seconds while it shows.
fn key_on_live_wire(w: &mut World, s: &mut Services<'_>) {
    if !flag(w, PLATE_UNSCREWED) {
        w.events.pictures.level = Some(PLATE_LEVEL);
        inspect::show_message_over_picture(w, s, PLATE_ON_WIRE, 0, 0, PLATE_SCREWED_MESSAGE);
        return;
    }
    inspect::show_message_over_picture(w, s, LIVE_WIRE, 0, 0, 74);
    if !(3..=5).contains(&sub_step(w)) {
        return;
    }
    let dt = w.clock.delta_time;
    if st(w).next_buzz != 0 {
        let left = st(w).next_buzz.wrapping_sub(dt as i16).max(0);
        st(w).next_buzz = left;
    } else {
        requests::request(w, s, WIRE_BUZZ);
        let next_buzz = (w.random.next_15_bits() % 8192 + q12(0.2)) as i16;
        st(w).next_buzz = next_buzz;
    }
}

/// A pick-up lying about, by its map point (170-177), else a first aid kit with no flag.
pub fn take_pickup(w: &mut World, s: &mut Services<'_>) {
    let point = w.play.event.map_or(0, |e| e.map_point);
    let (kind, taken) = match point {
        170 => (CommonPickup::RifleShells, RIFLE_SHELLS_TAKEN),
        171 => (CommonPickup::HandgunBullets, BULLETS_1_TAKEN),
        172 => (CommonPickup::HealthDrink, DRINK_1_TAKEN),
        173 => (CommonPickup::HandgunBullets, BULLETS_2_TAKEN),
        174 => (CommonPickup::ShotgunShells, SHOTGUN_SHELLS_TAKEN),
        175 => (CommonPickup::FirstAidKit, FIRST_AID_KIT_TAKEN),
        176 => (CommonPickup::HandgunBullets, BULLETS_3_TAKEN),
        177 => (CommonPickup::HealthDrink, DRINK_2_TAKEN),
        _ => (CommonPickup::FirstAidKit, 0),
    };
    events::take_common_item(w, s, kind, taken);
}

/// Lisa's diary on the floor ("There is a diary on the floor."): Harry bends down, its picture (dimmed to 9/32) and its
/// eight pages one after the other, each turned with the map's page sound; he stands up.
pub fn lisa_diary(w: &mut World, s: &mut Services<'_>) {
    w.events.pictures.level = Some(72);
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                picture(w, s, PictureCommand::Read, LISA_DIARY);
                st(w).diary_page = 0;
                next(w);
            }
            events::wait_until_harry_stops(w);
        }
        2 => events::play_to_end(w, Walker::Harry, pickups::BEND_DOWN),
        3 => message(w, s, 92),
        4 => picture(w, s, PictureCommand::AwaitRead, 0),
        5 => fade_step(w, FADE_AUTO, true, FADE_BLACK, 0),
        6 => {
            fade_step(w, FADE_AUTO, false, FADE_BLACK, 0);
            events::draw_picture(w, s);
        }
        7 | 8 => {
            if now == 7 {
                requests::request(w, s, MENU_MAP_SOUND);
                next(w);
            }
            events::wait(w, q12(0.3), false);
            events::draw_picture(w, s);
        }
        9 => {
            let page = DIARY_PAGES[st(w).diary_page];
            message(w, s, page);
            events::draw_picture(w, s);
        }
        10 => {
            events::draw_picture(w, s);
            st(w).diary_page += 1;
            if st(w).diary_page >= 8 {
                next(w);
            } else {
                set_step(w, 7);
            }
        }
        11 => {
            fade_step(w, FADE_AUTO, true, FADE_BLACK, 0);
            events::draw_picture(w, s);
        }
        12 => fade_step(w, FADE_AUTO, false, FADE_BLACK, 0),
        13 => events::play_to_end(w, Walker::Harry, pickups::STAND_UP),
        _ => back_to_gameplay(w, s),
    }
}

/// The nine-square picture: the second one if the photo was of it (its hint once seen), else the first; the photo's
/// flags cleared.
fn nine_squares_picture(w: &mut World, s: &mut Services<'_>) {
    if flag(w, SECOND_PHOTO) {
        let file = if flag(w, SECOND_HINT_SEEN) { NINE_SQUARES_HINT_2 } else { NINE_SQUARES_2 };
        inspect::show_message_over_picture(w, s, file, 0, 0, 77);
    } else {
        let file = if flag(w, FIRST_HINT_SEEN) { NINE_SQUARES_HINT_1 } else { NINE_SQUARES_1 };
        inspect::show_message_over_picture(w, s, file, 0, 0, 76);
    }
    clear_story_flag(w, SECOND_PHOTO);
    clear_story_flag(w, FIRST_PHOTO);
}

/// The camera's photo of the nine squares: the flash (the music paused), the picture fading in slowly with its hint,
/// its message; the camera back in the inventory at the end.
fn photograph_nine_squares(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 => {
            harry::freeze(w, s);
            if flag(w, SECOND_PHOTO) {
                picture(w, s, PictureCommand::Read, NINE_SQUARES_HINT_2);
                set_story_flag(w, SECOND_HINT_SEEN);
            } else {
                picture(w, s, PictureCommand::Read, NINE_SQUARES_HINT_1);
                set_story_flag(w, FIRST_HINT_SEEN);
            }
            w.fade.status = 0;
            w.sound.requests.music_flags |= MUSIC_PAUSE;
            requests::request(w, s, CAMERA_FLASH);
            next(w);
        }
        1 => {
            fade_step(w, FADE_AUTO, true, events::FADE_WHITE, q12(2.5));
            w.sound.requests.music_flags |= MUSIC_PAUSE;
        }
        2 => picture(w, s, PictureCommand::AwaitRead, 0),
        3 => {
            fade_step(w, FADE_AUTO, false, events::FADE_WHITE, q12(0.4));
            events::draw_picture(w, s);
        }
        4 => {
            let m = if flag(w, SECOND_PHOTO) { 77 } else { 76 };
            message(w, s, m);
            events::draw_picture(w, s);
        }
        5 => {
            fade_step(w, FADE_AUTO, true, FADE_BLACK, 0);
            events::draw_picture(w, s);
        }
        _ => {
            back_to_gameplay(w, s);
            clear_story_flag(w, SECOND_PHOTO);
            clear_story_flag(w, FIRST_PHOTO);
            fade_step(w, FADE_START, false, FADE_BLACK, 0);
            events::item_command(w, s, events::ItemCommand::Add, CAMERA, 1, false);
        }
    }
}

/// The newspaper: its sound, its picture, "Same thing..." and the article about the drug dealers, the paper's sound again
/// and the older one about the fire at the Gillespie home, the picture dimmed to 6/32 while the articles show.
fn newspaper(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                st(w).voice_line = 0;
                picture(w, s, PictureCommand::Read, NEWSPAPER);
                requests::play_at(w, s, PAPER_SOUND, NEWSPAPER_PLACE, HALF, NO_FLAGS);
                next(w);
            }
            fade_step(w, FADE_AUTO, true, FADE_BLACK, 0);
        }
        2 => picture(w, s, PictureCommand::AwaitRead, 0),
        3 => {
            fade_step(w, FADE_AUTO, false, FADE_BLACK, 0);
            events::draw_picture(w, s);
        }
        4 => {
            events::draw_picture(w, s);
            message(w, s, 30);
        }
        5 => {
            w.events.pictures.level = Some(48);
            events::draw_picture(w, s);
            message(w, s, 31);
        }
        6 | 7 => {
            if now == 6 {
                requests::request(w, s, PAPER_SOUND);
                next(w);
            }
            w.events.pictures.level = Some(48);
            events::draw_picture(w, s);
            message(w, s, 32);
        }
        8 => {
            w.events.pictures.level = Some(48);
            events::draw_picture(w, s);
            message(w, s, 35);
        }
        9 => {
            w.events.pictures.level = Some(48);
            events::draw_picture(w, s);
            fade_step(w, FADE_AUTO, true, FADE_BLACK, 0);
        }
        _ => {
            back_to_gameplay(w, s);
            fade_step(w, FADE_START, false, FADE_BLACK, 0);
        }
    }
}

/// The plant book with its place mark (white Claudia), its sound as it opens and its two messages over the dimmed
/// picture.
fn plant_book(w: &mut World, s: &mut Services<'_>) {
    if sub_step(w) == 0 {
        requests::play_at(w, s, BOOK_SOUND, BOOK_PLACE, HALF, NO_FLAGS);
    }
    inspect::show_messages_over_dimmed_picture(w, s, PLANT_BOOK, 0, 0, 37, 38);
}

// ---- Puzzles --------------------------------------------------------------------------------------------------------

/// The left stick as the panels' cursors read it: the input's one rule (its push past the dead zone, the direction
/// buttons standing in).
fn stick_x(w: &World) -> i32 {
    crate::input::left_stick_push(w).0
}

fn stick_y(w: &World) -> i32 {
    crate::input::left_stick_push(w).1
}

/// The panels' cursor drawn with its centre at (`x`, `y`), from the screen's centre: its 32 x 32 picture (at u 0, v 64 of
/// the game's effects picture) over 16 x 16 screen pixels.
fn draw_cursor(w: &mut World, s: &mut Services<'_>, x: i32, y: i32) {
    let Some(tex) = st(w).cursor_picture.and_then(|n| w.files.picture(n)) else { return };
    let canvas = &mut *s.canvas;
    let dst = [at(canvas, x - 8, y - 8), at(canvas, x + 8, y - 8), at(canvas, x - 8, y + 8), at(canvas, x + 8, y + 8)];
    canvas.add(Draw {
        layer: PICTURE_LAYER - 2,
        blend: Blend::Opaque,
        dither: false,
        kind: DrawKind(72),
        shape: Shape::Picture { tex, src: Rect { x: 0, y: 64, width: 32, height: 32 }, dst, tint: Tint::NONE },
    });
}

/// The game's effects picture's file (its cursor at u 0, v 64).
const EFFECTS_PICTURE_FILE: i32 = 1799;

/// The cursor's picture asked for (an event's panel: the game's effects picture is always in the card's memory).
fn ask_cursor_picture(w: &mut World, s: &mut Services<'_>) {
    if st(w).cursor_picture.is_none() {
        let name = w.data.record_name(EFFECTS_PICTURE_FILE);
        let asked = w.files.request_picture(s.loads, &name);
        st(w).cursor_picture = Some(asked);
    }
}

/// A piece of a panel's own picture drawn over it: its texels from (`u`, `v`) of `tex`, at (`x`, `y`) from the screen's
/// centre.
fn draw_picture_part(w: &World, s: &mut Services<'_>, u: i32, v: i32, width: i32, height: i32, x: i32, y: i32) {
    let Some(tex) = w.events.pictures.first.and_then(|n| w.files.picture(n)) else { return };
    let canvas = &mut *s.canvas;
    let dst = [at(canvas, x, y), at(canvas, x + width, y), at(canvas, x, y + height), at(canvas, x + width, y + height)];
    canvas.add(Draw {
        layer: PICTURE_LAYER - 1,
        blend: Blend::Opaque,
        dither: false,
        kind: DrawKind(72),
        shape: Shape::Picture { tex, src: Rect { x: u, y: v, width, height }, dst, tint: Tint::NONE },
    });
}

/// The cursor moved by the left stick (3.6 pixels a frame at full tilt), within `limit` pixels of the centre, and drawn.
fn move_and_draw_cursor(w: &mut World, s: &mut Services<'_>, limit: i32) {
    let step_of = |value: i32| (value * 16384) / 75;
    let (dx, dy) = (step_of(stick_x(w)), step_of(stick_y(w)));
    let state = st(w);
    state.cursor[0] = state.cursor[0].wrapping_add(dx).clamp(-limit * 4096, limit * 4096);
    state.cursor[1] = state.cursor[1].wrapping_add(dy).clamp(-limit * 4096, limit * 4096);
    let (x, y) = ((state.cursor[0] >> 12) + 8, (state.cursor[1] >> 12) + 8);
    let raw = w.clock.delta_time_raw;
    w.save.count_play_time(raw);
    draw_cursor(w, s, x, y);
}

/// The door panel: its picture, a cursor; each button pressed (within 14 pixels of its centre) clicks and joins the last
/// five pressed; when those are the panel's order the door opens (the solved sound after a wait). Cancel leaves.
fn door_panel(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                fade_step(w, FADE_START, true, FADE_BLACK, 0);
                st(w).cursor = [0, 0];
                st(w).buttons_pressed = [BUTTON_COUNT as u8; 5];
                ask_cursor_picture(w, s);
                next(w);
            }
            picture(w, s, PictureCommand::Auto, DOOR_PANEL);
        }
        2 => fade_step(w, FADE_WAIT, true, FADE_BLACK, 0),
        3 => {
            fade_step(w, FADE_AUTO, false, FADE_BLACK, 0);
            events::draw_picture(w, s);
        }
        4 => {
            events::draw_picture(w, s);
            move_and_draw_cursor(w, s, 120);
            if pressed(w, CANCEL) {
                set_step(w, 8);
                return;
            }
            if pressed(w, ENTER) {
                press_panel_buttons(w, s);
            }
        }
        5..=7 => {
            if now == 6 {
                requests::request(w, s, PANEL_OPEN);
                next(w);
            }
            events::wait(w, q12(0.6), false);
            events::draw_picture(w, s);
        }
        8 => {
            events::draw_picture(w, s);
            fade_step(w, FADE_AUTO, true, FADE_BLACK, 0);
        }
        _ => {
            back_to_gameplay(w, s);
            fade_step(w, FADE_START, false, FADE_BLACK, 0);
        }
    }
}

/// The buttons under the cursor pressed: each clicks and joins the last five; the five in the panel's order open it.
fn press_panel_buttons(w: &mut World, s: &mut Services<'_>) {
    let [x, y] = st(w).cursor.map(|v| v >> 12);
    for i in 0..BUTTON_COUNT {
        let (button_x, button_y) = PANEL_BUTTONS[i as usize];
        if button_x - 174 > x || button_x - 146 < x || button_y - 134 > y || button_y - 106 < y {
            continue;
        }
        let (dx, dy) = (button_x - 160 - x, button_y - 120 - y);
        if dx * dx + dy * dy >= 197 {
            continue;
        }
        requests::request(w, s, BUTTON_CLICK);
        let pressed = &mut st(w).buttons_pressed;
        pressed.copy_within(1..5, 0);
        pressed[4] = i as u8;
        if *pressed == BUTTON_ORDER {
            set_story_flag(w, DOOR_PANEL_SOLVED);
            set_step(w, 5);
        }
    }
}

/// The first of the four squares' flags of the picture looked at (pictures 1 and 5, else 6).
fn panel_flags(w: &mut World) -> i32 {
    match st(w).picture {
        1 => PANEL_SQUARES,
        5 => PANEL_SQUARES + 4,
        _ => PANEL_SQUARES + 8,
    }
}

/// A picture on the wall (the first one whose flag is set): with a panel not yet solved (pictures 1, 5 and 6), enter
/// shows the panel of nine squares with the square chosen lit; choosing a square keeps it in the picture's flags, and
/// the three pictures' squares together as the stone's drop it: the camera on the stone as it slides out, falls, rocks
/// and drops to the floor. Cancel leaves.
fn picture_with_panel(w: &mut World, s: &mut Services<'_>) {
    if st(w).chosen_square != 0 && (matches!(step(w), 8..=10) || step(w) == 15) {
        draw_chosen_square(w, s);
    }
    let now = step(w);
    match now {
        0..=2 => {
            if now == 0 {
                harry::freeze(w, s);
                st(w).chosen_square = 0;
                let mut index = 0;
                while !flag(w, PICTURE_LOOKED_AT + index) {
                    index += 1;
                }
                st(w).picture = index;
                picture(w, s, PictureCommand::Read, PICTURE_FILES[index as usize]);
                next(w);
            }
            if now <= 1 {
                fade_step(w, FADE_AUTO, true, FADE_BLACK, 0);
            }
            picture(w, s, PictureCommand::AwaitRead, 0);
        }
        3 => {
            fade_step(w, FADE_AUTO, false, FADE_BLACK, 0);
            events::draw_picture(w, s);
        }
        4 => {
            if pressed(w, ENTER) {
                let shown = st(w).picture;
                if !flag(w, STONE_DROPPED) && matches!(shown, 1 | 5 | 6) {
                    set_step(w, 5);
                } else {
                    set_step(w, 15);
                }
            } else if pressed(w, CANCEL) {
                set_step(w, 15);
            }
            events::draw_picture(w, s);
        }
        6..=8 => {
            if now == 6 {
                events::read_picture(w, s, SQUARES_PANEL);
                ask_cursor_picture(w, s);
                if !begin_wait(w, s, AfterLoads::PanelPicture) {
                    return;
                }
                next(w);
                panel_picture_rest(w, s, 7);
            } else {
                panel_picture_rest(w, s, now);
            }
        }
        9 => {
            events::draw_picture(w, s);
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
            if now == 11 {
                w.events.borders.step = BORDERS_SHOWN;
                st(w).stone_fall_speed = 0;
                w.harry.anim.visible = false;
                w.environment.flare_off = true;
                warp_camera(w, place(-138.15, -1.71, -138.77), place(-140.56, -1.03, -141.88));
                let moving = st(w).models.stone_moving;
                st(w).models.stone = moving;
                next(w);
            }
            fade_step(w, FADE_AUTO, false, FADE_BLACK, 0);
        }
        13 => drop_stone(w, s),
        14 => {
            harry::unfreeze(w, s, 0);
            crate::set_play_state(w, PlayState::Gameplay);
            w.environment.flare_off = false;
            back_to_auto(w, true);
            w.harry.anim.visible = true;
            let index = st(w).picture;
            clear_story_flag(w, PICTURE_LOOKED_AT + index);
            set_story_flag(w, STONE_DROPPED);
            fade_step(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
        }
        5 | 10 | 15 => {
            events::draw_picture(w, s);
            fade_step(w, FADE_AUTO, true, FADE_BLACK, 0);
        }
        _ => {
            back_to_gameplay(w, s);
            fade_step(w, FADE_START, false, FADE_BLACK, 0);
            let index = st(w).picture;
            clear_story_flag(w, PICTURE_LOOKED_AT + index);
        }
    }
}

/// The panel read in the wait: the picture's next step.
fn panel_picture_in(w: &mut World, s: &mut Services<'_>) {
    next(w);
    panel_picture_rest(w, s, 7);
}

/// Steps 7 and 8 of a picture's panel: the squares' flags read into the square chosen, the cursor centred; the picture
/// drawn and fading in.
fn panel_picture_rest(w: &mut World, s: &mut Services<'_>, now: i32) {
    if now <= 7 {
        let flags = panel_flags(w);
        for i in 0..4 {
            if flag(w, flags + i) {
                st(w).chosen_square += 1 << i;
            }
        }
        st(w).cursor = [0, 0];
        next(w);
    }
    events::draw_picture(w, s);
    fade_step(w, FADE_AUTO, false, FADE_BLACK, 0);
}

/// The square chosen lit on the panel: a 14-pixel part of the panel's picture at the square's place (3 to a row, 35
/// pixels apart).
fn draw_chosen_square(w: &mut World, s: &mut Services<'_>) {
    let square = st(w).chosen_square - 1;
    draw_picture_part(w, s, 320, 0, 14, 14, square % 3 * 35 - 42, square / 3 * 35 - 32);
}

/// The squares under the cursor chosen (within 11 pixels of a square's centre): the click, the square into the picture's
/// four flags; the twelve flags as the stone's squares drop it. The game's own loop goes on from its reused counters.
fn choose_square(w: &mut World, s: &mut Services<'_>) {
    let mut i = 0;
    while i < 3 {
        let mut j = 0;
        while j < 3 {
            let column = j * 35;
            let [x, y] = st(w).cursor.map(|v| v >> 12);
            let row = i * 35;
            let inside = x >= column - 46 && x <= column - 24 && y >= row - 37 && y <= row - 15;
            if inside {
                let (dx, dy) = (column - (x + 35), row - (y + 26));
                if dx * dx + dy * dy < 122 {
                    st(w).chosen_square = j + i * 3 + 1;
                    requests::request(w, s, SQUARE_CLICK);
                    let flags = panel_flags(w);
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

/// The stone's fall, on the sub-step: it slides out 0.1 m in 2 seconds (its moving model, its sound), drops under half
/// gravity to its ledge, rocks 0.5 seconds on its edge, tips over under gravity to the floor, and lies there.
fn drop_stone(w: &mut World, s: &mut Services<'_>) {
    let dt = w.clock.delta_time;
    let gravity = w.clock.gravity;
    match sub_step(w) {
        sub @ (0 | 1) => {
            if sub == 0 {
                let place = st(w).stone_at.0;
                requests::play_at(w, s, STONE_MOVING_SOUND, place, HALF, NO_FLAGS);
                crate::next_play_step_at(w, 1);
            }
            w.states.play_step_data[0] = w.states.play_step_data[0].wrapping_add(dt);
            if w.states.play_step_data[0] > q12(2.0) {
                w.states.play_step_data[0] = q12(2.0);
                let lying = st(w).models.stone_lying;
                st(w).models.stone = lying;
                crate::next_play_step_at(w, 1);
                requests::stop(w, s, STONE_MOVING_SOUND);
            }
            let z = w.states.play_step_data[0].wrapping_mul(q12(0.1)) / q12(2.0) - q12(140.6);
            st(w).stone_at.0[2] = z;
        }
        2 => {
            let state = st(w);
            state.stone_fall_speed = state.stone_fall_speed.wrapping_add((gravity >> 1) as u16);
            if state.stone_at.0[1] < q12(-1.05) {
                state.stone_at.0[1] = state.stone_at.0[1].wrapping_add(maths::mul_fixed(dt, state.stone_fall_speed as i32));
                if state.stone_at.0[1] > q12(-1.05) {
                    state.stone_at.0[1] = q12(-1.05);
                    state.stone_fall_speed = 0;
                    let place = state.stone_at.0;
                    crate::next_play_step_at(w, 1);
                    w.states.play_step_data[0] = 0;
                    requests::play_at(w, s, STONE_LANDS, place, HALF, NO_FLAGS);
                }
            }
        }
        3 => {
            let tilt = st(w).stone_at.1[2].wrapping_add(maths::mul_fixed(dt, deg(-25.0) as i32) as i16);
            let (cos, sin) = (maths::cos(&w.data, tilt as i32), maths::sin(&w.data, tilt as i32));
            let state = st(w);
            state.stone_at.1[2] = tilt;
            state.stone_at.0[1] = (cos.wrapping_mul(q12(0.15)) >> 12) - (q12(1.2) - 1);
            state.stone_at.0[2] = (sin.wrapping_mul(q12(-0.15)) >> 12) - q12(140.5);
            w.states.play_step_data[0] = w.states.play_step_data[0].wrapping_add(dt);
            if w.states.play_step_data[0] > q12(0.5) {
                crate::next_play_step_at(w, 1);
                w.states.play_step_data[0] = 0;
            }
        }
        4 => {
            let state = st(w);
            state.stone_fall_speed = state.stone_fall_speed.wrapping_add(gravity as u16);
            state.stone_at.1[2] = state.stone_at.1[2].wrapping_add(maths::mul_fixed(dt, deg(-120.0) as i32) as i16);
            state.stone_at.0[1] = state.stone_at.0[1].wrapping_add(maths::mul_fixed(state.stone_fall_speed as i32, dt));
            state.stone_at.0[2] = state.stone_at.0[2].wrapping_add(maths::mul_fixed(dt, q12(0.3)));
            if state.stone_at.0[1] > 0 {
                crate::next_play_step_at(w, 1);
            }
        }
        5 => {
            let state = st(w);
            state.stone_at.0 = place(-139.5, -0.05, -140.0);
            state.stone_at.1[2] = q12(-0.25) as i16;
            let at = state.stone_at.0;
            requests::play_at(w, s, STONE_LIES, at, HALF, NO_FLAGS);
            next(w);
        }
        _ => {}
    }
}

/// The steel plate unscrewed: the borders, the track, Harry's animation with the screwdriver, a turn's sound every 1.2
/// seconds along the timeline, the fade out, the plate falling.
pub fn unscrew_plate(w: &mut World, s: &mut Services<'_>) {
    let now = step(w);
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                w.events.borders.step = BORDERS_SHOWN;
                w.play.session_flags |= SESSION_CUTSCENE;
                read_track(w, s, SCREWDRIVER_TRACK);
                if !begin_wait(w, s, AfterLoads::ScrewTrack) {
                    return;
                }
                screw_track_in(w, s);
            }
            advance(w, 0, 31, false, true);
            screw_sound(w, s);
        }
        2 => {
            fade_step(w, FADE_AUTO, true, FADE_BLACK, 0);
            advance(w, 0, 32, true, false);
            screw_sound(w, s);
        }
        3 | 4 => {
            if now == 3 {
                requests::play_at(w, s, PLATE_FALLS, PLATE_PLACE, HALF, NO_FLAGS);
                next(w);
            }
            events::wait(w, q12(0.5), false);
        }
        _ => {
            harry::unfreeze(w, s, 1);
            crate::set_play_state(w, PlayState::Gameplay);
            back_to_auto(w, true);
            st(w).cutscene_time = -1;
            set_story_flag(w, PLATE_UNSCREWED);
            fade_step(w, FADE_START, false, FADE_BLACK, 0);
            fade_step(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
        }
    }
    screw_tail(w);
}

/// The plate's track read: Harry's animation with the screwdriver starts.
fn screw_track_in(w: &mut World, s: &mut Services<'_>) {
    take_track(w, s);
    set_animation(w, Walker::Harry, 148);
    fade_step(w, FADE_START, false, FADE_BLACK, 0);
    st(w).next_screw_sound = q12(0.3) as i16;
    st(w).cutscene_time = 0;
    next(w);
}

fn screw_tail(w: &mut World) {
    let time = st(w).cutscene_time;
    if time >= 0 {
        set_harry_on_track(w, time);
        camera_along_track(w, time);
    }
}

/// The screwdriver's turn sound when its time is up (then 1.2 seconds to the next), else the time counting down.
fn screw_sound(w: &mut World, s: &mut Services<'_>) {
    if st(w).next_screw_sound == 0 {
        requests::play_at(w, s, SCREW_TURN, SCREW_PLACE, HALF, NO_FLAGS);
        st(w).next_screw_sound = q12(1.2) as i16;
    } else {
        let dt = w.clock.delta_time;
        let left = st(w).next_screw_sound.wrapping_sub(dt as i16).max(0);
        st(w).next_screw_sound = left;
    }
}

// ---- The doors of squares (maps 7_s01 and 7_s02) --------------------------------------------------------------------

/// A door of squares: its three grids of nine squares in a picture, the squares lit drawn over it, the music paused. The
/// cursor moves by the left stick (1.8 pixels a frame at full tilt, 115 by 105 pixels from the centre); enter lights or
/// darkens each square under it (within 9 pixels of its centre, with a click), cancel darkens them all (map 7_s01 clicks
/// even with none lit; map 7_s02 only when some were) or, with none lit, leaves. When the squares lit are the door's own
/// (the door looked at: its flag), after 0.6 seconds the door's sound, its opened flag, 0.5 seconds more and the fade
/// out. `second_map`: map 7_s02's copy; the door's state lives in the running place, reached by `door`.
pub fn square_door(w: &mut World, s: &mut Services<'_>, door: fn(&mut World) -> &mut SquareDoor, second_map: bool) {
    let now = step(w);
    if (4..=8).contains(&now) {
        let lit = door(w).lit;
        draw_lit_squares(w, s, lit);
    }
    match now {
        0 | 1 => {
            if now == 0 {
                harry::freeze(w, s);
                next(w);
            }
            fade_step(w, FADE_AUTO, true, FADE_BLACK, 0);
        }
        2 | 3 => {
            if now == 2 {
                w.sound.requests.music_flags |= MUSIC_PAUSE;
                events::read_picture(w, s, SQUARE_DOOR_PICTURE);
                ask_cursor_picture(w, s);
                if !begin_wait(w, s, AfterLoads::SquareDoorPicture) {
                    return;
                }
                let d = door(w);
                d.cursor = [0, 0];
                d.lit = 0;
                next(w);
            }
            fade_step(w, FADE_AUTO, false, FADE_BLACK, 0);
            events::draw_picture(w, s);
        }
        4 => {
            events::draw_picture(w, s);
            let step_of = |value: i32| (value * 8192) / 75;
            let (dx, dy) = (step_of(stick_x(w)), step_of(stick_y(w)));
            let d = door(w);
            d.cursor[0] = d.cursor[0].wrapping_add(dx).clamp(q12(-115.0), q12(115.0));
            d.cursor[1] = d.cursor[1].wrapping_add(dy).clamp(q12(-105.0), q12(105.0));
            let (x, y) = ((d.cursor[0] >> 12) + 8, (d.cursor[1] >> 12) + 8);
            let raw = w.clock.delta_time_raw;
            w.save.count_play_time(raw);
            draw_cursor(w, s, x, y);
            if pressed(w, CANCEL) {
                if !second_map {
                    requests::request(w, s, SQUARE_TOGGLE);
                }
                if door(w).lit != 0 {
                    door(w).lit = 0;
                    if second_map {
                        requests::request(w, s, SQUARE_TOGGLE);
                    }
                } else {
                    set_step(w, 8);
                }
                return;
            }
            if pressed(w, ENTER) {
                let [x, y] = door(w).cursor.map(|v| v >> 12);
                toggle_squares(w, s, door, x, y);
            }
        }
        5 => {
            events::wait(w, q12(0.6), false);
            events::draw_picture(w, s);
        }
        6 | 7 => {
            if now == 6 {
                requests::request(w, s, PANEL_OPEN);
                let opened = if flag(w, FIRST_SQUARE_DOOR) { FIRST_SQUARE_DOOR_OPEN } else { SECOND_SQUARE_DOOR_OPEN };
                set_story_flag(w, opened);
                next(w);
            }
            events::draw_picture(w, s);
            events::wait(w, q12(0.5), false);
        }
        8 => {
            events::draw_picture(w, s);
            fade_step(w, FADE_AUTO, true, FADE_BLACK, 0);
        }
        _ => {
            back_to_gameplay(w, s);
            fade_step(w, FADE_START, false, FADE_BLACK, 0);
            clear_story_flag(w, FIRST_SQUARE_DOOR);
            clear_story_flag(w, SECOND_SQUARE_DOOR);
        }
    }
}

/// The door of squares' picture read in the wait.
fn square_door_picture_in(w: &mut World, s: &mut Services<'_>) {
    let state = square_door_of(w);
    state.cursor = [0, 0];
    state.lit = 0;
    next(w);
    fade_step(w, FADE_AUTO, false, FADE_BLACK, 0);
    events::draw_picture(w, s);
}

/// The bit of a square in the squares lit (the grid's 9, then the column's 3, then the row).
fn square_bit(grid: i32, row: i32, column: i32) -> u32 {
    1 << (grid * 9 + column * 3 + row)
}

/// The squares lit: a 9-pixel part of the picture's lit square on each.
fn draw_lit_squares(w: &mut World, s: &mut Services<'_>, lit: u32) {
    for grid in 0..3 {
        for row in 0..3 {
            for column in 0..3 {
                if lit & square_bit(grid, row, column) == 0 {
                    continue;
                }
                let (x, y) = SQUARE_PLACES[grid as usize][row as usize][column as usize];
                draw_picture_part(w, s, 320, 0, 9, 9, x - 164, y - 124);
            }
        }
    }
}

/// The squares under the cursor at (`x`, `y`) from the centre lit or darkened, each with a click; the door looked at
/// opens when the squares lit are its own.
fn toggle_squares(w: &mut World, s: &mut Services<'_>, door: fn(&mut World) -> &mut SquareDoor, x: i32, y: i32) {
    for grid in 0..3 {
        for row in 0..3 {
            for column in 0..3 {
                let (place_x, place_y) = SQUARE_PLACES[grid as usize][row as usize][column as usize];
                if place_x - 169 > x || place_x - 151 < x || place_y - 129 > y || place_y - 111 < y {
                    continue;
                }
                let (dx, dy) = (place_x - 160 - x, place_y - 120 - y);
                if dx * dx + dy * dy > 81 {
                    continue;
                }
                door(w).lit ^= square_bit(grid, row, column);
                requests::request(w, s, SQUARE_TOGGLE);
                let lit = door(w).lit;
                if lit == FIRST_DOOR_SQUARES && flag(w, FIRST_SQUARE_DOOR) || lit == SECOND_DOOR_SQUARES && flag(w, SECOND_SQUARE_DOOR) {
                    set_step(w, 5);
                }
            }
        }
    }
}

// ---- Other events ---------------------------------------------------------------------------------------------------

/// Alessa as a ghost child: her model reads and she is placed, then she starts her animation, the fade back.
fn ghost_child_alessa(w: &mut World, s: &mut Services<'_>) {
    if step(w) == 0 {
        harry::freeze(w, s);
        fade::fade_in_default_speed(w);
        chars::free_models(w, s);
        chars::load_model(w, s, GHOST_CHILD_ALESSA);
        if !begin_wait(w, s, AfterLoads::GhostModel) {
            return;
        }
        ghost_model_in(w, s);
        return;
    }
    set_animation(w, Walker::Character(0), 9);
    fade_step(w, FADE_START, false, FADE_BLACK, 0);
    back_to_gameplay(w, s);
    set_story_flag(w, GHOST_CHILD_SEEN);
    set_story_flag(w, FLAG_223);
}

fn ghost_model_in(w: &mut World, _s: &mut Services<'_>) {
    chars::spawn(w, GHOST_CHILD_ALESSA, 0, q12(57.2), q12(-20.4), q12(-0.25) as i16, 3);
    next(w);
}

/// The six doors opening slowly before Harry: the camera on them, the first four sliding apart faster and faster, then
/// all six as Harry walks through in slow motion (time at half speed) and the picture fades. The skip button jumps to a
/// quick fade from step 1 to 5. At the end the doors are put away.
fn doors_open_slowly(w: &mut World, s: &mut Services<'_>) {
    if step(w) > 0 && step(w) < 6 && skip_pressed(w) {
        set_step(w, 6);
    }
    let now = step(w);
    match now {
        0 => {
            harry::freeze(w, s);
            fade::fade_in_default_speed(w);
            w.events.borders.step = BORDERS_SHOWN;
            next(w);
        }
        1 | 2 => {
            if now == 1 {
                fade_step(w, FADE_START, false, FADE_BLACK, q12(0.6));
                warp_camera(w, place(-19.47, -2.18, -23.16), place(-22.32, -0.95, -20.64));
                crate::maps::set_waypoint(w, true, false, 0, deg(-90.0), q12(-26.0), q12(-20.9));
                next(w);
            }
            speed_up_door(w, 0);
            for i in 0..4 {
                let speed = st(w).door_speeds[0] as i32;
                slide_door(w, i, speed);
            }
            events::wait(w, q12(0.8), false);
        }
        3..=5 => {
            if now == 5 {
                fade_step(w, FADE_AUTO, true, FADE_BLACK, q12(1.5));
            }
            if now >= 4 {
                events::walk_harry(w, 53, 1, false);
            }
            speed_up_door(w, 0);
            speed_up_door(w, 1);
            for i in 0..6 {
                let speed = st(w).door_speeds[if i >= 4 { 1 } else { 0 }] as i32;
                slide_door(w, i, speed);
            }
            if step(w) == 3 {
                events::wait(w, q12(4.0), false);
            }
            if step(w) == 4 {
                events::wait(w, q12(2.0), false);
            }
            w.clock.delta_time >>= 1;
        }
        6 => {
            fade_step(w, FADE_AUTO, true, FADE_BLACK, 0);
            w.clock.delta_time >>= 1;
        }
        _ => {
            back_to_gameplay(w, s);
            fade_step(w, FADE_START, false, FADE_SCREEN_BORDERS, 0);
            set_story_flag(w, DOORS_OPENED);
            put_slow_doors(st(w), place(-100.9, 0.0, -60.9));
        }
    }
}

/// Speeds up door group `i` by a quarter a second each second, to 0.1.
fn speed_up_door(w: &mut World, i: usize) {
    let dt = w.clock.delta_time;
    let state = st(w);
    state.door_speeds[i] = (state.door_speeds[i] as i32).wrapping_add(maths::mul_fixed(dt, q12(0.25))).min(q12(0.1)) as i16;
}

/// Slides door `i` at `speed`: the odd ones one way, the even ones the other.
fn slide_door(w: &mut World, i: usize, speed: i32) {
    let dt = w.clock.delta_time;
    let speed = if i & 1 != 0 { speed } else { speed.wrapping_neg() };
    let z = &mut st(w).script.elevator.door_z[i];
    *z = z.wrapping_add(maths::mul_fixed(dt, speed));
}

/// The six slow doors put at `at`.
fn put_slow_doors(state: &mut State, at: Vector) {
    state.slow_doors = at;
    state.script.elevator.door_z = [at[2]; elevator::DOORS];
}

/// The map's characters on entering: before the nurses come the ghost child's model (unless in its slot already), after
/// it the puppet nurses' (their group's kind set); then which spawn points come alive: after the Stone of Time two (one
/// only on easy), else after the nurses came the first two; after the key of Ophiel three more (not on easy).
pub fn spawn_npcs(w: &mut World, s: &mut Services<'_>) {
    let in_slot = w.chars.models.kinds.iter().map(|m| m.kind).find(|&k| k != chars::HARRY).unwrap_or(0);
    let load = |w: &mut World, s: &mut Services<'_>, kind: i32| {
        chars::free_models(w, s);
        chars::load_model(w, s, kind);
    };
    if !flag(w, NURSES_SPAWN) {
        if in_slot != GHOST_CHILD_ALESSA || w.chars.models.kind(GHOST_CHILD_ALESSA).is_none() {
            load(w, s, GHOST_CHILD_ALESSA);
        }
    } else if in_slot == PUPPET_NURSE {
        if w.chars.models.kind(PUPPET_NURSE).is_none() {
            w.chars.first_group_kind = Some(PUPPET_NURSE as i8);
            load(w, s, PUPPET_NURSE);
        }
    } else {
        w.chars.first_group_kind = Some(PUPPET_NURSE as i8);
        load(w, s, PUPPET_NURSE);
    }
    let not_easy = w.save.difficulty != EASY;
    if flag(w, STONE_OF_TIME_TAKEN) {
        if not_easy {
            chars::set_spawn_flags(w, PUPPET_NURSE, 2, SPAWN_0 | SPAWN_1 | SPAWN_3 | SPAWN_4);
        }
        chars::set_spawn_flags(w, PUPPET_NURSE, 3, SPAWN_0 | SPAWN_1 | SPAWN_3 | SPAWN_4);
    } else if flag(w, NURSES_SPAWN) {
        chars::set_spawn_flags(w, PUPPET_NURSE, 0, SPAWN_0 | SPAWN_1 | SPAWN_4);
        chars::set_spawn_flags(w, PUPPET_NURSE, 1, SPAWN_0 | SPAWN_1 | SPAWN_4);
    }
    if flag(w, KEY_OF_OPHIEL_TAKEN) && not_easy {
        chars::set_spawn_flags(w, PUPPET_NURSE, 12, SPAWN_0 | SPAWN_1 | SPAWN_4);
        chars::set_spawn_flags(w, PUPPET_NURSE, 13, SPAWN_0 | SPAWN_1 | SPAWN_2 | SPAWN_4);
        chars::set_spawn_flags(w, PUPPET_NURSE, 14, SPAWN_0 | SPAWN_1 | SPAWN_3 | SPAWN_4);
    }
}

// ---- The world objects ----------------------------------------------------------------------------------------------

/// Changes the flags of spawn point `point` (of the first group) to `flags`.
fn set_point_flags(w: &mut World, point: usize, flags: i8) {
    let set = &mut w.chars.spawn_flags;
    if set.len() <= point {
        set.resize(point + 1, None);
    }
    set[point] = Some(flags);
}

/// The map's objects named and placed: the timers cleared (the key's sound in up to 4 seconds), the slow doors by the
/// first room when not yet opened (else where they opened), the stone lying in its hollow once dropped; the enemies'
/// spawns changed by difficulty; the pick-ups' models named.
pub fn init_world_objects(w: &mut World, _s: &mut Services<'_>) {
    let key_time = w.random.next_15_bits() % q12(4.0);
    let m = Models {
        diary: map::set_model_name(w, NAME_DIARY),
        save_pad: map::set_model_name(w, SAVE_PAD),
        right_picture: NAME_RIGHT_PICTURE.map(|n| map::set_model_name(w, n)),
        left_picture: NAME_LEFT_PICTURE.map(|n| map::set_model_name(w, n)),
        key_of_phaleg: map::set_model_name(w, NAME_KEY),
        amulet: map::set_model_name(w, NAME_AMULET),
        bird_cage_key: map::set_model_name(w, NAME_KEY),
        pliers: map::set_model_name(w, NAME_PLIERS),
        screwdriver: map::set_model_name(w, NAME_DRIVER),
        plant_book: map::set_model_name(w, NAME_ZUKAN),
        newspaper: map::set_model_name(w, NAME_SCRAP),
        key_of_aratron: map::set_model_name(w, NAME_KEY),
        plate: NAME_PLATE.map(|n| map::set_model_name(w, n)),
        faucet_key: NAME_FAUCET.map(|n| map::set_model_name(w, n)),
        camera: map::set_model_name(w, NAME_CAMERA),
        stone: 0,
        stone_moving: map::set_model_name(w, NAME_STONE_MOVING),
        stone_lying: map::set_model_name(w, NAME_STONE_LYING),
        door: map::set_model_name(w, NAME_DOOR),
        ring: map::set_model_name(w, NAME_RING),
        crest: map::set_model_name(w, NAME_CREST),
        key_hand: map::set_model_name(w, NAME_KEY_HAND),
        other_hand: map::set_model_name(w, NAME_OTHER_HAND),
        hole: map::set_model_name(w, NAME_HOLE),
        clock_stone: map::set_model_name(w, NAME_CLOCK_STONE),
        window: map::set_model_name(w, NAME_WINDOW),
        hollow: map::set_model_name(w, NAME_KUBOMI),
        slow_doors: NAME_SLOW_DOORS.map(|n| map::set_model_name(w, n)),
        common: COMMON_MODELS.map(|n| map::set_model_name(w, n)),
    };
    let stone_first = map::set_model_name(w, NAME_STONE);
    let dropped = flag(w, STONE_DROPPED);
    let opened = flag(w, DOORS_OPENED);
    let state = st(w);
    state.models = m;
    state.next_buzz = 0;
    state.key_sound_time = key_time;
    state.ghost_fade = 0;
    state.door_at = DOOR_AT;
    state.door_speeds = [0, 0];
    if dropped {
        state.models.stone = state.models.stone_lying;
        state.stone_at = (place(-139.5, -0.05, -140.0), [0, deg(90.0), deg(-90.0)]);
    } else {
        state.models.stone = stone_first;
        state.stone_at = (place(-139.5, -1.35, -140.6), turn(0.0, 90.0));
    }
    put_slow_doors(state, if opened { place(-100.9, 0.0, -60.9) } else { place(-20.9, 0.0, -20.9) });
    let difficulty = w.save.difficulty;
    if difficulty == EASY {
        set_point_flags(w, 8, 0);
    }
    if difficulty == HARD {
        set_point_flags(w, 9, 27);
        set_point_flags(w, 11, 23);
    }
}

fn add(w: &mut World, model: usize, at: (Vector, [i16; 3])) {
    map::add_object(w, model, at.0, at.1);
}

fn add_placed(w: &mut World, model: usize, at: Vector) {
    map::add_object(w, model, at, [0; 3]);
}

/// Each frame, by the room Harry is in, the objects drawn as the story has them; the ghost child; the Key of Phaleg's
/// sound; the live wire's buzz; the triggers cleared; the common pick-ups by chunk.
pub fn update_world_objects(w: &mut World, s: &mut Services<'_>) {
    let m = st(w).models;
    let c = harry_cell(w);
    if c == cell(11, 12) {
        if flag(w, DIARY_ON_FLOOR) {
            add(w, m.diary, DIARY_AT);
        }
    } else if c == cell(14, 15) {
        ghost_child_runs(w, s);
    } else if c == cell(11, 15) {
        if !flag(w, KEY_OF_PHALEG_TAKEN) {
            add(w, m.key_of_phaleg, KEY_OF_PHALEG_AT);
            key_sound(w, s);
        }
    } else if c == cell(18, 15) {
        if w.chars.list.first().is_some_and(|g| g.kind == GHOST_CHILD_ALESSA) {
            let dt = w.clock.delta_time;
            let ghost = first_character(w);
            ghost.fade = ghost.fade.wrapping_add(maths::mul_fixed(dt, q12(0.2)) as i16);
            if ghost.fade as i32 > q12(1.0) {
                chars::despawn(w, 0);
            }
        }
        let right = m.right_picture[flag(w, SECOND_HINT_SEEN) as usize];
        map::add_object(w, right, RIGHT_PICTURE_AT, PICTURES_TURN);
        let left = m.left_picture[flag(w, FIRST_HINT_SEEN) as usize];
        map::add_object(w, left, LEFT_PICTURE_AT, PICTURES_TURN);
    } else if c == cell(12, 15) {
        if !flag(w, FAUCET_TURNED) {
            add(w, m.faucet_key[0], FAUCET_KEY_AT);
        } else if !flag(w, KEY_OF_OPHIEL_TAKEN) {
            add(w, m.faucet_key[1], FAUCET_KEY_AT);
        }
    } else if c == cell(17, 15) {
        if !flag(w, AMULET_OF_SOLOMON_TAKEN) {
            add_placed(w, m.amulet, AMULET_AT);
        }
    } else if c == cell(20, 15) {
        if !flag(w, BIRD_CAGE_KEY_TAKEN) {
            add_placed(w, m.bird_cage_key, BIRD_CAGE_KEY_AT);
        }
    } else if c == cell(15, 13) {
        if !flag(w, PLIERS_TAKEN) {
            add_placed(w, m.pliers, PLIERS_AT);
        }
        if !flag(w, SCREWDRIVER_TAKEN) {
            add_placed(w, m.screwdriver, SCREWDRIVER_AT);
        }
    } else if c == cell(19, 15) {
        add_placed(w, m.plant_book, PLANT_BOOK_AT);
        if flag(w, SECOND_NEWSPAPER_SEEN) {
            add_placed(w, m.newspaper, NEWSPAPER_AT);
        }
    } else if c == cell(14, 12) {
        if flag(w, PLATE_UNSCREWED) {
            if !flag(w, KEY_OF_ARATRON_TAKEN) {
                add(w, m.key_of_aratron, PLATE_AT);
            }
            add(w, m.plate[1], PLATE_AT);
        } else {
            add(w, m.plate[0], PLATE_AT);
        }
        if flag(w, PLATE_UNSCREWED) && !flag(w, WIRE_CUT) {
            let dt = w.clock.delta_time;
            if st(w).next_buzz != 0 {
                let left = st(w).next_buzz.wrapping_sub(dt as i16).max(0);
                st(w).next_buzz = left;
            } else {
                requests::play_at(w, s, WIRE_BUZZ, BUZZ_PLACE, q8(0.125), NO_FLAGS);
                let next_buzz = (w.random.next_15_bits() % 8192 + 819) as i16;
                st(w).next_buzz = next_buzz;
            }
        }
    } else if c == cell(15, 12) {
        if !flag(w, CAMERA_TAKEN) {
            add(w, m.camera, CAMERA_AT);
        }
    } else if c == cell(12, 12) {
        if !flag(w, STONE_OF_TIME_TAKEN) {
            let at = st(w).stone_at;
            add(w, m.stone, at);
        }
        add_placed(w, m.hollow, HOLLOW_AT);
    } else if c == cell(21, 13) {
        let at = st(w).door_at;
        add(w, m.door, at);
    } else if c == cell(15, 15) || c == cell(13, 14) {
        for i in 0..6 {
            let state = st(w);
            let at = [state.slow_doors[0], state.slow_doors[1], state.script.elevator.door_z[i]];
            add_placed(w, m.slow_doors[i], at);
        }
    } else if c == cell(11, 13) {
        if !flag(w, RING_OF_CONTRACT_TAKEN) {
            add(w, m.ring, RING_AT);
        }
        if !flag(w, CREST_OF_MERCURY_TAKEN) {
            add(w, m.crest, CREST_AT);
        }
    } else if c == cell(15, 14) {
        if flag(w, BREAKING_CLOCK_GLASS) {
            add(w, m.clock_stone, CLOCK_STONE_AT);
        } else {
            add(w, m.hole, HOLE_AT);
        }
        if !flag(w, CLOCK_GLASS_BROKEN) {
            map::add_object(w, m.key_hand, HANDS_AT, KEY_HAND_TURN);
            map::add_object(w, m.other_hand, HANDS_AT, OTHER_HAND_TURN);
        } else {
            add(w, m.window, WINDOW_AT);
            if !flag(w, KEY_OF_HAGITH_TAKEN) {
                map::add_object(w, m.key_hand, HANDS_AT, KEY_HAND_TURN_AFTER);
            }
            map::add_object(w, m.other_hand, HANDS_AT, OTHER_HAND_TURN_AFTER);
        }
        add(w, m.save_pad, SAVE_PAD_AT);
    }
    w.map.physics.clear_flag_bits(0xFFFF);
    w.map.physics.set_flag_bits(0);
    objects::show_pickups(w, &m.common, &LYING_PICKUPS);
}

/// The sound by the Key of Phaleg every 2 to 4.5 seconds.
fn key_sound(w: &mut World, s: &mut Services<'_>) {
    let dt = w.clock.delta_time;
    let left = st(w).key_sound_time;
    if left != 0 {
        st(w).key_sound_time = left.wrapping_sub(dt).max(0);
    } else {
        requests::play_at(w, s, KEY_SOUND, KEY_SOUND_PLACE, HALF, NO_FLAGS);
        let time = w.random.next_15_bits() % (q12(4.5) - q12(2.0)) + q12(2.0);
        st(w).key_sound_time = time;
    }
}

/// The ghost child at the door to the corridor: spawned there, her voice made ready; once Harry is past -62 she runs off
/// along her path with her voice. Running, she fades by how far she is past -24 (a fifth of it, never less than before)
/// while her voice plays, by 0.6 a second after; gone past -30 or once faded out.
fn ghost_child_runs(w: &mut World, s: &mut Services<'_>) {
    let is_ghost = w.chars.list.first().is_some_and(|g| g.kind == GHOST_CHILD_ALESSA);
    if !flag(w, NURSES_SPAWN) {
        if !is_ghost {
            chars::spawn(w, GHOST_CHILD_ALESSA, 0, q12(-60.0), q12(-20.0), deg(180.0), 3);
            requests::seek_voice_line(w, GHOST_CHILD_VOICE);
        } else if w.harry.position[0] > q12(-62.0) {
            set_story_flag(w, NURSES_SPAWN);
            crate::maps::reset_movement(first_character(w));
            crate::maps::set_waypoint(w, true, true, 0, deg(90.0), q12(-60.0), q12(-35.0));
            requests::request(w, s, GHOST_CHILD_VOICE);
        }
    } else if is_ghost {
        first_character(w).npc.script_speed = q12(1.25) as i16;
        events::walk_character_on(w, 0, 2, 1);
        let voice_playing = w.sound.requests.voice_line != 0;
        let z = w.chars.list[0].position[2];
        let mut fade = 0;
        if voice_playing {
            if z < q12(-24.0) {
                fade = q12(-24.0).wrapping_sub(z) / 5;
                let kept = fade.max(st(w).ghost_fade as i32) as i16;
                st(w).ghost_fade = kept;
            } else {
                st(w).ghost_fade = 1;
            }
        } else if st(w).ghost_fade > 0 {
            let dt = w.clock.delta_time;
            let f = st(w).ghost_fade.wrapping_add(maths::mul_fixed(dt, q12(0.6)) as i16);
            st(w).ghost_fade = f;
            fade = f as i32;
        }
        let fade = fade.clamp(0, q12(1.0));
        let ghost = first_character(w);
        ghost.fade = fade as i16;
        if ghost.position[2] < q12(-30.0) || ghost.fade as i32 == q12(1.0) {
            chars::despawn(w, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square's bit, by grid, column then row.
    #[test]
    fn square_bits() {
        assert_eq!(square_bit(0, 0, 0), 1);
        assert_eq!(square_bit(0, 1, 0), 2);
        assert_eq!(square_bit(0, 0, 1), 8);
        assert_eq!(square_bit(1, 0, 0), 512);
    }

    /// The live wire's event as read: it no longer needs the plate unscrewed (the file's other events kept), and the
    /// screwed plate shows its picture dimmed, the unscrewed one the key's.
    #[test]
    fn the_plate_over_the_live_wire() {
        use crate::records::maps::{Event, Map, Maps};
        let ev = |needed_flag: i16, play_state: u8, parameter: u8| Event { needed_flag, play_state, parameter, ..Event::default() };
        let events = vec![ev(0, 10, 35), ev(PLATE_UNSCREWED as i16, 10, 36), ev(0, 7, 87), ev(PLATE_UNSCREWED as i16, 10, 37)];
        let mut maps = Maps { kinds: vec![], maps: vec![Map { name: NAME.into(), events: events.clone(), ..Map::default() }] };
        live_wire_event_for_both_states(&mut maps);
        let mut want = events;
        want[1].needed_flag = 0;
        assert_eq!(maps.maps[0].events, want);

        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| {
            let mut w = World::default();
            key_on_live_wire(&mut w, s);
            assert_eq!((w.events.pictures.level, w.states.play_steps[1]), (Some(PLATE_LEVEL), 1), "the plate's picture");
            let mut w = World::default();
            w.save.set_story_flag(PLATE_UNSCREWED);
            key_on_live_wire(&mut w, s);
            assert_eq!((w.events.pictures.level, w.states.play_steps[1]), (None, 1), "the key's picture");
        });
    }

    /// The door panel's order is the panel's last five buttons pressed.
    #[test]
    fn the_door_panel() {
        let mut w = World::default();
        st(&mut w).buttons_pressed = [BUTTON_COUNT as u8; 5];
        for b in BUTTON_ORDER {
            st(&mut w).buttons_pressed.copy_within(1..5, 0);
            st(&mut w).buttons_pressed[4] = b;
        }
        assert_eq!(st(&mut w).buttons_pressed, BUTTON_ORDER);
    }

    /// Each scene of this place looks at the skip button in its own steps only, and counts each look (the X note's hold
    /// to skip, `xnote::skippable`; Version 1's same scenes did not count: reference/v1/native/src/maps/map7_s01.rs:423,
    /// :574, :1980).
    #[test]
    fn the_scenes_count_their_skip_checks() {
        crate::xnote::counts_only_where_skippable(World::default, &[
            ("lisa_scene", lisa_scene, &[4, 20], &[3, 21]),
            ("bloody_lisa", bloody_lisa, &[2, 15], &[1, 16]),
            ("doors_open_slowly", doors_open_slowly, &[1, 5], &[0, 6]),
        ]);
    }
}
