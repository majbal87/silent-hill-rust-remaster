// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the attract mode's demos, each of the game's own list (`tables::demo_list`), into the game's own records
//! (`game::records::demos`): a demo's start (`DemoStart`: the options and the save as the game's own types, the demo's
//! length and its random seed) and its play (`DemoPlay`: one recorded frame a step). Each is written under the game's
//! record name for its file, `files/FOLDER-NAME`.
//!
//! A demo's start file as the disc stores it (a fact of the file, read only here): 2048 bytes; the options at byte 0
//! (the 14 actions' buttons, 16 bits each in the disc's button bits, then one byte each: the screen's X and Y offset,
//! mono, music volume, effects volume, vibration, brightness, weapon control, blood colour, auto load, a byte not
//! used, the extras unlocked, view reversed, self view, retreat turn, walk/run, auto aim, more ammo, then the game
//! over tips seen, 16 bits); the save at byte 0x100, whole, as the game keeps a save (636 bytes: `v1_saves::read_block`
//! reads it); the demo's length in steps at byte 0x7F8 (32 bits); its random seed at byte 0x7FC (16 bits).
//!
//! A demo's play file: 16 bytes a step, as many steps as the demo's length (the file is padded to whole disc
//! sectors): the controller as the console read it (a status byte, 0xFF with none connected; a byte naming the
//! controller's kind, an analog one with bits 0x53 all set; the 16 buttons, a bit each clear while held; the right
//! stick's x and y and the left stick's, a byte each, 128 the middle), the game state the step was recorded in (a
//! signed byte), the step's length in frames (a byte), two bytes not used, the step's random seed (32 bits).
//! Little-endian.

use std::path::Path;

use engine::named::{Record, write_record};
use game::Options;
use game::records::demos::{DemoFrame, DemoPlay, DemoStart};

use crate::Disc;
use crate::disc::program_file;
use crate::pictures::record_name;
use crate::tables::{buttons, demo_list};

/// The game's program file that holds the demo list.
const PROGRAM: &str = "1ST/BODYPROG.BIN";

/// A demo's start file's length and its parts' places.
const FILE_BYTES: usize = 2048;
const OPTIONS_AT: usize = 0;
const SAVE_AT: usize = 0x100;
const LENGTH_AT: usize = 0x7F8;
const SEED_AT: usize = 0x7FC;

/// The options' places from their start (after the 14 actions' buttons).
pub(crate) mod options_at {
    pub const ACTIONS: usize = 14;
    pub const SCREEN_X: usize = 0x1C;
    pub const SCREEN_Y: usize = 0x1D;
    pub const MONO: usize = 0x1E;
    pub const MUSIC_VOLUME: usize = 0x1F;
    pub const EFFECTS_VOLUME: usize = 0x20;
    pub const VIBRATION: usize = 0x21;
    pub const BRIGHTNESS: usize = 0x22;
    pub const WEAPON_CONTROL: usize = 0x23;
    pub const BLOOD_COLOUR: usize = 0x24;
    pub const AUTO_LOAD: usize = 0x25;
    pub const EXTRAS_UNLOCKED: usize = 0x27;
    pub const VIEW_REVERSED: usize = 0x28;
    pub const SELF_VIEW: usize = 0x29;
    pub const RETREAT_TURN: usize = 0x2A;
    pub const WALK_RUN: usize = 0x2B;
    pub const AUTO_AIM: usize = 0x2C;
    pub const MORE_AMMO: usize = 0x2D;
    pub const TIPS_SEEN: usize = 0x2E;
}

/// A recorded frame's length and its parts' places.
mod frame_at {
    pub const BYTES: usize = 16;
    pub const STATUS: usize = 0;
    pub const KIND: usize = 1;
    pub const BUTTONS: usize = 2;
    pub const RIGHT_X: usize = 4;
    pub const RIGHT_Y: usize = 5;
    pub const LEFT_X: usize = 6;
    pub const LEFT_Y: usize = 7;
    pub const GAME_STATE: usize = 8;
    pub const FRAMES: usize = 9;
    pub const SEED: usize = 12;
}

/// The status of no controller connected; the bits of an analog controller's kind; a stick's middle.
const NO_CONTROLLER: u8 = 0xFF;
const ANALOG: u8 = 0x53;
const STICK_MIDDLE: u8 = 128;

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn u8(&self, at: usize) -> u8 {
        self.0[at]
    }
    fn i8(&self, at: usize) -> i8 {
        self.0[at] as i8
    }
    fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.0[at], self.0[at + 1]])
    }
    fn u32(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.0[at..at + 4].try_into().unwrap())
    }
}

/// The options' length (through the game over tips seen).
pub(crate) const OPTIONS_BYTES: usize = options_at::TIPS_SEEN + 2;

/// The game's options as it keeps them, read: the same in a demo's start and beside the saves (`v1_saves`).
pub(crate) fn options_block(block: &[u8]) -> Options {
    options(&Bytes(block), 0)
}

fn options(b: &Bytes, at: usize) -> Options {
    use options_at::*;
    let mut o = Options::default();
    for (i, control) in o.controls.iter_mut().enumerate().take(ACTIONS) {
        control.0 = buttons(b.u16(at + i * 2));
    }
    o.screen_x = b.i8(at + SCREEN_X);
    o.screen_y = b.i8(at + SCREEN_Y);
    o.mono = b.u8(at + MONO) != 0;
    o.music_volume = b.u8(at + MUSIC_VOLUME);
    o.effects_volume = b.u8(at + EFFECTS_VOLUME);
    o.vibration = b.u8(at + VIBRATION);
    o.brightness = b.u8(at + BRIGHTNESS);
    o.weapon_control = b.u8(at + WEAPON_CONTROL);
    o.blood_colour = b.u8(at + BLOOD_COLOUR);
    o.auto_load = b.u8(at + AUTO_LOAD) != 0;
    o.extras_unlocked = b.u8(at + EXTRAS_UNLOCKED);
    o.view_reversed = b.u8(at + VIEW_REVERSED) != 0;
    o.self_view = b.u8(at + SELF_VIEW) != 0;
    o.retreat_turn = b.u8(at + RETREAT_TURN) != 0;
    o.walk_run = b.u8(at + WALK_RUN) != 0;
    o.auto_aim = b.u8(at + AUTO_AIM) != 0;
    o.more_ammo = b.i8(at + MORE_AMMO);
    o.tips_seen = b.u16(at + TIPS_SEEN);
    o
}

/// A demo's start from its file.
pub(crate) fn demo_start(bytes: &[u8]) -> Result<DemoStart, String> {
    if bytes.len() < FILE_BYTES {
        return Err(format!("a demo's start file of {} bytes, not {FILE_BYTES}", bytes.len()));
    }
    let b = Bytes(bytes);
    Ok(DemoStart {
        options: options(&b, OPTIONS_AT),
        save: crate::v1_saves::read_block(&bytes[SAVE_AT..SAVE_AT + crate::v1_saves::BLOCK_BYTES])?,
        length: b.u32(LENGTH_AT),
        random_seed: b.u16(SEED_AT),
    })
}

/// A demo's play from its file: its first `length` steps (the demo's length).
pub(crate) fn demo_play(bytes: &[u8], length: u32) -> Result<DemoPlay, String> {
    use frame_at::*;
    let steps = length as usize;
    if bytes.len() / BYTES < steps {
        return Err(format!("a demo's play file of {} steps, not the demo's {steps}", bytes.len() / BYTES));
    }
    let stick = |byte: u8| byte.wrapping_sub(STICK_MIDDLE) as i8;
    let frames = bytes
        .chunks_exact(BYTES)
        .take(steps)
        .map(|f| {
            let b = Bytes(f);
            DemoFrame {
                connected: b.u8(STATUS) != NO_CONTROLLER,
                buttons: buttons(!b.u16(BUTTONS)),
                analog: b.u8(KIND) & ANALOG == ANALOG,
                left_x: stick(b.u8(LEFT_X)),
                left_y: stick(b.u8(LEFT_Y)),
                right_x: stick(b.u8(RIGHT_X)),
                right_y: stick(b.u8(RIGHT_Y)),
                game_state: b.i8(GAME_STATE) as i32,
                frames: b.u8(FRAMES),
                random_seed: b.u32(SEED),
            }
        })
        .collect();
    Ok(DemoPlay { frames })
}

/// The path of file `number` of the disc's table.
fn path_of(disc: &Disc, number: i32) -> Result<String, String> {
    let entry = usize::try_from(number).ok().and_then(|n| disc.state.table.get(n));
    entry.map(|e| e.path()).ok_or_else(|| format!("the game's demo list names file {number}, which the disc's table lacks"))
}

pub(crate) fn convert(disc: &Disc, data: &Path) -> Result<(), String> {
    let body = program_file(&disc.state, PROGRAM)?;
    for demo in demo_list(&body)? {
        let path = path_of(disc, demo.start_file)?;
        let mut start = demo_start(&disc.file(&path)?).map_err(|e| format!("{path}: {e}"))?;
        let name = record_name(&path, 0);
        disc.source(format!("{}/{name}", DemoStart::KIND), &path);
        write_record(data, &name, &mut start).map_err(|e| format!("files/{name}: {e}"))?;

        let path = path_of(disc, demo.play_file)?;
        let mut play = demo_play(&disc.file(&path)?, start.length).map_err(|e| format!("{path}: {e}"))?;
        let name = record_name(&path, 0);
        disc.source(format!("{}/{name}", DemoPlay::KIND), &path);
        write_record(data, &name, &mut play).map_err(|e| format!("files/{name}: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::named::read_record;
    use game::play::SavedPlace;

    /// The game's own list, and the first demo from the player's disc as the game reads it by name.
    #[test]
    fn the_demos_from_the_disc() {
        let disc = crate::disc::test_disc();
        let data = std::env::temp_dir().join(format!("sh-convert-demos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        convert(disc, &data).unwrap();
        // The list: five demos, each its start and its play.
        let list = demo_list(&program_file(&disc.state, PROGRAM).unwrap()).unwrap();
        let paths: Vec<(String, String)> =
            list.iter().map(|d| (path_of(disc, d.start_file).unwrap(), path_of(disc, d.play_file).unwrap())).collect();
        let named: Vec<(&str, &str)> = paths.iter().map(|(s, p)| (s.as_str(), p.as_str())).collect();
        assert_eq!(
            named,
            [
                ("MISC/DEMO0009.DAT", "MISC/PLAY0009.DAT"),
                ("MISC/DEMO000A.DAT", "MISC/PLAY000A.DAT"),
                ("MISC/DEMO0003.DAT", "MISC/PLAY0003.DAT"),
                ("MISC/DEMO000B.DAT", "MISC/PLAY000B.DAT"),
                ("MISC/DEMO0005.DAT", "MISC/PLAY0005.DAT"),
            ]
        );
        for (start_path, play_path) in &paths {
            let made = demo_start(&disc.file(start_path).unwrap()).unwrap();
            let back: DemoStart = read_record(&data, &record_name(start_path, 0)).unwrap();
            assert_eq!(back, made, "{start_path} read back");
            let play: DemoPlay = read_record(&data, &record_name(play_path, 0)).unwrap();
            assert_eq!(play.frames.len(), made.length as usize, "{play_path}: a frame a step");
            // Harry alive, and every recorded step in play or one of its screens, of 1 to 4 frames.
            assert!(made.save.health > 0, "{start_path}: Harry alive");
            assert!(play.frames.iter().all(|f| f.connected && (11..=18).contains(&f.game_state)), "{play_path}");
            assert!(play.frames.iter().all(|f| (1..=4).contains(&f.frames)), "{play_path}");
        }
        let first: DemoStart = read_record(&data, "MISC-DEMO0009").unwrap();
        let play: DemoPlay = read_record(&data, "MISC-PLAY0009").unwrap();
        let _ = std::fs::remove_dir_all(&data);
        // Its options: the buttons of a layout with the right face button to enter and act (enter, cancel, skip,
        // action, aim, light, run, view, step left and right, pause, item, map, option), the screen moved, brightness 1.
        use engine::controller::Buttons as B;
        let controls: Vec<u32> = first.options.controls.iter().map(|c| c.0).collect();
        let (s, e, w, n) = (B::SOUTH.0, B::EAST.0, B::WEST.0, B::NORTH.0);
        assert_eq!(controls, [e, s | w | n, B::START.0, e, B::R2.0, w, s, B::L2.0, B::L1.0, B::R1.0, 0, B::SELECT.0, n, 0]);
        let o = &first.options;
        assert_eq!((o.screen_x, o.screen_y, o.brightness, o.music_volume, o.effects_volume, o.vibration), (-2, 2, 1, 128, 128, 128));
        assert_eq!((o.weapon_control, o.blood_colour, o.mono, o.auto_aim, o.more_ammo), (1, 0, false, false, 0));
        // Its save: map 10, room 8, Harry's place and heading, normal difficulty, 57 story flags set of 52 x 32.
        let s = &first.save;
        assert_eq!((s.map, s.room, s.difficulty), (10, 8, 0));
        assert_eq!(s.harry, SavedPlace { x: 638_949, z: 529_306, heading: 1154 });
        assert_eq!(s.story_flags.len(), 52 * 32);
        assert_eq!(s.story_flags.iter().filter(|&&f| f).count(), 57);
        // Its length and seed; its play's first step recorded in play.
        assert_eq!((first.length, first.random_seed), (2047, 9));
        assert_eq!(play.frames[0].game_state, 11);
    }
}
