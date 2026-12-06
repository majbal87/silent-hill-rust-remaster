// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Brightness screen's five small pictures (Version 1's, its addons brightness_screen.rs; its design, option C
//! "Preview": Harry at the café's door with the fog behind, the Infirmary's cabinet, the red room's rust wall and its lit
//! floor, the grass at night) and its two real pictures with HDR on (the owner, Dec 4: "a real picture of the game,
//! Harry with the flashlight"; "maybe we can make 2 images ... adjacent to each other, so we can adjust them": at the
//! desk in Nowhere, as his save 47 shows it, Harry from the side and Harry facing us with his flashlight's flare; `real`),
//! made on the player's own Mac from the player's own disc: the game is run, hidden, from a start of its own to each of
//! six places (`make`), and the step it shows there kept as play keeps it for Show the game
//! (its scene, the place's share of the Brightness Level's grey); the renderer draws a piece of it in each picture's
//! place with the screen's settings as play shows them (`frame_at`: the grey at the screen's Level). Nothing of
//! Version 1's pictures is used; its pictures said where the pieces are.
//!
//! The starts (`starts`): each a save the game loads as it loads the player's, written here: the map, the room, Harry's
//! place and heading, the story flags of the game's way there, his inventory (the flashlight and radio, a gun), the
//! flashlight on or off, every enemy gone. They are the places Version 1's pictures were taken at (its checkpoints of
//! those maps, and the Infirmary's save point), and twice the place of the owner's save 47 (Nowhere's first room, Harry
//! with his flashlight at the desk), with the red room's flags (the other world's way): his own heading, and turned to
//! the camera (the room's camera follows him) so the lamp's flare faces us.
//!
//! Fixed numbers, who decided them: the places, flags and items (the game's own values for those places); the frames a
//! start runs in play before its step is kept (`SETTLE`: Harry at rest, the camera come to its place), ours; the
//! pieces' places on the game's screens (`PIECES`), Version 1's pictures'.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use engine::Services;
use engine::controller::PadFrame;
use engine::draw2d::{Canvas, Rect, Textures};
use engine::scene::Frame;

use crate::play::{ItemSlot, Save, SavedPlace};
use crate::{GameData, GameState, PlayState, Step, World};

/// A place shown: its start's map (the game's number), room, Harry's place (x, z in 4096ths of a metre) and heading,
/// the story flags past the way's first ones, and the flashlight on.
struct Start {
    map: i32,
    room: i32,
    place: [i32; 3],
    flags: &'static [i32],
    flashlight: bool,
}

/// The story flags of the game's way to its second day's town, set in every start: the opening, the café, the alley
/// and the town's first streets.
const WAY: &[i32] = &[
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 21, 22, 23, 24, 25, 26, 35, 36, 37, 38, 39, 40, 41,
    42, 43, 45, 46, 47, 48, 51, 146, 172, 186, 188, 596, 597, 663, 664, 870, 872, 874,
];

/// The six places: the café (Harry at its door), the school's Infirmary, the red room (the other world past the
/// lighthouse), the resort's streets at night; Nowhere's desk, Harry with the flashlight at it from the side and facing
/// us.
const STARTS: [Start; 6] = [
    Start { map: 1, room: 36, place: [4914, 1103872, 1024], flags: &[], flashlight: false },
    Start { map: 3, room: 9, place: [251377, 576625, 1363], flags: &[147, 226], flashlight: true },
    Start {
        map: 40,
        room: 4,
        place: [-265011, -114688, 1024],
        flags: OTHER_WORLD,
        flashlight: true,
    },
    Start { map: 30, room: 11, place: [-246169, 10240, 1024], flags: &[355, 358, 359], flashlight: true },
    Start { map: 39, room: 1, place: [66167, -577316, 3729], flags: OTHER_WORLD, flashlight: true },
    Start { map: 39, room: 1, place: [66167, -577316, 700], flags: OTHER_WORLD, flashlight: true },
];

/// The other world's flags past the way (the red room's and Nowhere's starts).
const OTHER_WORLD: &[i32] = &[355, 358, 359, 401, 402, 403, 411, 429, 431, 432, 433, 451, 466, 471, 472, 473, 476, 479, 480];

/// The places' count.
pub const PLACES: usize = STARTS.len();

/// Harry's inventory in every start: a health drink, the handgun (in hand) and its bullets, the kitchen knife, the
/// flashlight and the radio.
const ITEMS: [(u8, u8); 6] = [(32, 2), (160, 10), (192, 30), (128, 1), (224, 1), (225, 1)];
const HANDGUN: u8 = 160;
/// The item toggles: the radio on (bit 0), the flashlight off (bit 1).
const RADIO_ON: u32 = 1;
const FLASHLIGHT_OFF: u32 = 2;
/// Full health (Q12: 100).
const FULL_HEALTH: i32 = 100 << 12;

/// The five pictures: the place each is a piece of and the piece's top left on that place's screen (44 x 44 of the
/// game's 320 x 224 pixels: Harry's face at the café's door, the Infirmary's cabinet, the red room's rust wall and its
/// lit floor, the grass at night).
pub const PIECE: i32 = 44;
pub const PIECES: [(usize, [i32; 2]); 5] = [(0, [129, 58]), (1, [133, 46]), (2, [26, 52]), (2, [110, 130]), (3, [238, 150])];

/// The two real pictures (HDR on), left and right: each its place and the piece of that place's screen it shows, 158 x 84
/// of the game's pixels (the room: Harry's lamp with its flare, the lit desk and wall; the flare: Harry facing us, the
/// whole flare with its ring; the owner's pick of Dec 4).
pub const REAL: [(usize, [i32; 4]); 2] = [(4, [78, 40, 158, 84]), (5, [95, 44, 158, 84])];

/// The real pictures' places and their pieces on those places' screens (game pixels).
pub fn real() -> [(usize, Rect); 2] {
    REAL.map(|(place, [x, y, width, height])| (place, Rect { x, y, width, height }))
}

/// The frames a start runs in play before its step is kept, and the most a start may take to get there.
const SETTLE: u32 = 120;
const MOST_FRAMES: u32 = 4000;

/// A place as made: its step's scene and the place's share of the Brightness Level's grey (its lighting's brightness,
/// 4096ths).
#[derive(Clone, Debug)]
pub struct Made {
    pub scene: Frame,
    pub share: i16,
}

/// The starts as the saves the game loads, in `STARTS`' order.
pub fn starts() -> Vec<Save> {
    STARTS
        .iter()
        .map(|s| {
            let mut save = Save { map: s.map, room: s.room, harry: SavedPlace { x: s.place[0], z: s.place[1], heading: s.place[2] }, ..Save::default() };
            for &f in WAY.iter().chain(s.flags) {
                save.set_story_flag(f);
            }
            save.items = vec![ItemSlot::default(); crate::saves::record::INVENTORY_SLOTS];
            for (slot, &(item, count)) in save.items.iter_mut().zip(&ITEMS) {
                (slot.item, slot.count) = (item, count);
            }
            save.slots_used = crate::saves::record::NEW_GAME_SLOTS;
            save.equipped_weapon = HANDGUN;
            save.item_toggles = RADIO_ON | if s.flashlight { 0 } else { FLASHLIGHT_OFF };
            save.enemy_states = vec![0; crate::saves::record::MAPS];
            save.health = FULL_HEALTH;
            save.paper_map = 1;
            save
        })
        .collect()
}

/// What a place's steps ask of their picture (the lens flare's question: crate::effects::flare), asked and answered
/// as play's drawing does: the app's, with a renderer of its own (none: nothing answers, the light counts as hidden, as
/// in any run without a picture).
pub trait Asking {
    /// The answers the steps take from here on.
    fn answers(&mut self) -> Box<dyn crate::effects::flare::Answers>;
    /// A step's question asked of its own scene.
    fn ask(&mut self, scene: &Frame);
}

/// Each place made: the game run from its start (the boot loading it as the player's save) until it has been in play
/// `SETTLE` frames, its step then kept. A place that does not get there by `MOST_FRAMES` frames or `deadline` is none.
/// The real pictures' places (`REAL`) have their steps' questions answered by `asking` as play's are, so the
/// flashlight's flare is as play shows it (the owner, Dec 4: "show ... the flare of the flashlight and the cast on the
/// room"; without an answer the light counts as hidden and only its small hidden glow is drawn).
/// The game's records are read from `records`; nothing is written anywhere.
pub fn make(data: Arc<GameData>, records: &Path, deadline: Duration, mut asking: Option<&mut dyn Asking>) -> Vec<Option<Made>> {
    let until = Instant::now() + deadline;
    let starts = starts();
    let mut made = Vec::with_capacity(starts.len());
    for (i, save) in starts.iter().enumerate() {
        let asks = if REAL.iter().any(|&(place, _)| place == i) { asking.as_deref_mut() } else { None };
        made.push(make_one(data.clone(), records, save, until, asks));
    }
    made
}

fn make_one(data: Arc<GameData>, records: &Path, save: &Save, until: Instant, mut asking: Option<&mut (dyn Asking + '_)>) -> Option<Made> {
    const NUMBER: u32 = 1;
    let bytes = save.to_bytes().ok()?;
    let mut saves = engine::save_files::Saves::none();
    saves.write(NUMBER, bytes);
    saves.settle();
    let mut pace = engine::pace::Pace::counted();
    let mut loads = engine::loads::Loads::new(records);
    let mut canvas = Canvas::new(crate::FIRST_SCREEN);
    let mut textures = Textures::new();
    let mut settings = engine::settings::Settings::default();
    let mut scene = Frame::default();
    let mut w = World::new(data);
    if let Some(a) = asking.as_deref_mut() {
        w.answers = Some(a.answers());
    }
    crate::saves::start_from(&mut w, NUMBER);
    let mut in_play = 0;
    for _ in 0..MOST_FRAMES {
        if Instant::now() >= until {
            break;
        }
        loads.settle();
        saves.settle();
        pace.wait_frame();
        canvas.begin();
        scene.clear();
        let mut s = Services {
            pace: &mut pace,
            loads: &mut loads,
            canvas: &mut canvas,
            textures: &mut textures,
            scene: &mut scene,
            mixer: None,
            settings: &mut settings,
            saves: &mut saves,
        };
        let step = crate::step(&mut w, &mut s, &[PadFrame::default()]);
        // (As play's drawing: asked of each step's scene as the step hands it over.)
        if step == Step::Drew
            && let Some(a) = asking.as_deref_mut()
        {
            a.ask(&scene);
        }
        let playing = w.states.game_state == GameState::InGame && w.states.play_state == PlayState::Gameplay;
        if step == Step::Drew && playing && scene.screen_effects {
            in_play += 1;
            if in_play >= SETTLE {
                let mut scene = scene.clone();
                (scene.blur, scene.relit, scene.feedback, scene.kept, scene.sight) = (None, false, None, None, None);
                return Some(Made { scene, share: w.environment.current.brightness });
            }
        }
    }
    eprintln!("[previews] map {}: not in play after its frames (in play {in_play})", save.map);
    None
}

/// Place `made`'s step as play shows it at Brightness Level `level`: its scene with the grey at that level (the game's
/// formula), and the 2D of it (the grey laid where the world has its screen effects) on a canvas of the game's screen.
pub fn frame_at(made: &Made, level: u8) -> (Frame, Canvas) {
    let grey = crate::environment::screen_brightness(made.share, level);
    let mut scene = made.scene.clone();
    scene.environment.brightness = grey as f32 / 255.0;
    let mut canvas = Canvas::new(crate::FIRST_SCREEN);
    if scene.screen_effects {
        crate::map::lay_grey(grey, &mut canvas);
    }
    (scene, canvas)
}

/// Picture `i`'s piece on its place's screen (game pixels), and its place.
pub fn piece(i: usize) -> (usize, Rect) {
    let (place, [x, y]) = PIECES[i.min(PIECES.len() - 1)];
    (place, Rect { x, y, width: PIECE, height: PIECE })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each start: its place, the way's flags and its own, the inventory with the handgun in hand, the flashlight on
    /// but in the café, every enemy gone; and through our own bytes as the saves service keeps it.
    #[test]
    fn the_starts() {
        let starts = starts();
        assert_eq!(starts.len(), PLACES);
        let maps: Vec<i32> = starts.iter().map(|s| s.map).collect();
        assert_eq!(maps, [1, 3, 40, 30, 39, 39]);
        for (s, start) in starts.iter().zip(&STARTS) {
            assert!(WAY.iter().chain(start.flags).all(|&f| s.story_flag(f)));
            assert_eq!(s.story_flags.iter().filter(|&&f| f).count(), WAY.len() + start.flags.len());
            assert_eq!((s.equipped_weapon, s.items.iter().filter(|i| i.item != crate::saves::record::NO_ITEM).count()), (HANDGUN, ITEMS.len()));
            assert_eq!(s.item_toggles & FLASHLIGHT_OFF == 0, start.flashlight);
            assert!(s.enemy_states.iter().all(|&e| e == 0));
            assert_eq!(&Save::from_bytes(&s.to_bytes().unwrap()).unwrap(), s);
        }
        // Each picture a piece of a place, inside its screen; the real one too.
        for (place, r) in (0..PIECES.len()).map(piece).chain(real()) {
            assert!(place < PLACES && r.x >= 0 && r.y >= 0 && r.x + r.width <= 320 && r.y + r.height <= 224);
        }
    }

    /// The whole way, with the game's records (REMASTER_DATA=<the app folder's data>, only read): every place made, in
    /// play with its world drawn and a camera; the café a lit place (no grey), the other three with the grey, which
    /// follows the Level by the game's formula.
    #[test]
    #[ignore = "reads the game's records: REMASTER_DATA=<folder>"]
    fn every_place_is_made() {
        let dir = std::path::PathBuf::from(std::env::var_os("REMASTER_DATA").expect("REMASTER_DATA"));
        let data = Arc::new(GameData::read(&dir).expect("the game's tables"));
        let made = make(data, &dir, Duration::from_secs(60), None);
        assert_eq!(made.len(), PLACES);
        for (i, m) in made.iter().enumerate() {
            let m = m.as_ref().unwrap_or_else(|| panic!("place {i} not made"));
            assert!(m.scene.screen_effects && m.scene.has_view() && !m.scene.rooms.is_empty(), "place {i}");
            if i < 4 {
                assert_eq!(m.share == 0, i == 0, "place {i}'s grey");
            }
            let (scene, canvas) = frame_at(m, 5);
            let grey = crate::environment::screen_brightness(m.share, 5);
            assert_eq!(scene.environment.brightness, grey as f32 / 255.0);
            assert_eq!(canvas.draws().len(), (grey > 0) as usize);
        }
    }
}
