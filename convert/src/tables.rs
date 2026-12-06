// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the tables, by name (U1b): the record `tables/tables`, the game's own values read from its program files,
//! each table found by its byte offset in its file (a fact of that file's layout, named per table below) once the file
//! is checked by its size and hash. Only values are kept: no pointer is followed, no address exists; where the game
//! reached a string through a pointer, the string's own byte offset in the file is named here; the vibration steps'
//! links are read only as distances between them, each becoming a step's or a curve point's number.
//!
//! BODYPROG: the default controls, the sine table, the arc cosine table, the pitch table, the random pitch offsets, the
//! sound effects, the sound tasks (the game states' first ones, each song's load and layer setup, each ambience's
//! load), the song layers' limits and layer table, the banks and songs (each by its file), the reverb depths, the title
//! mist's colours, the title's strings, the vibration patterns' steps and strength curves. OPTION.BIN: the Options,
//! screen position, Brightness and controller strings, and the arrows' shapes. The file table: the intro movies' length
//! in frames. The reverb types' settings, from BODYPROG's sound library (`sound_settings`).

use std::path::Path;

use engine::mixer::ReverbSettings;
use engine::named::{Field, Named, Record, Visitor, write_record};

use crate::Disc;
use crate::disc::program_file;

const BODYPROG: &str = "1ST/BODYPROG.BIN";
const OPTION: &str = "VIN/OPTION.BIN";

/// BODYPROG's tables, by byte offset in the file.
mod at {
    /// 3 layouts of 14 actions' buttons, 16 bits each.
    pub const DEFAULT_CONTROLS: usize = 0x5BC;
    /// The area changes' 25 sound pairs: the sound on leaving and the sound on arriving, 16 bits each.
    pub const SOUND_PAIRS: usize = 0x75C;
    /// A full turn of 4096 steps and a quarter turn more (the cosine's reach), 16 bits each, 4.12.
    pub const SINE: usize = 0x6EA4;
    /// The arc cosine of x / 1024 by x / 32: 34 angles (4096ths of a turn), 16 bits each.
    pub const ARC_COS: usize = 0x8_99C0;
    /// 2^-(x / 32) by x, 0-33 (the sounds at a place's distance rule), 16 bits each, 4.12: straight after the arc cosine.
    pub const EXP2_NEG: usize = 0x8_9A04;
    /// Each of the 12 notes of an octave at each 1/128 note above it, 16 bits each.
    pub const PITCHES: usize = 0x8_CBC8;
    /// The random pitch's offsets, 512 signed bytes.
    pub const RANDOM_PITCHES: usize = 0x8_D7C8;
    /// The game states' first sound tasks (3), each song's load task and layer setup task (42 each), each ambience's
    /// load task (40), 16 bits each; the song layers' limits when none are given (8 bytes).
    pub const BASE_SOUND_TASKS: usize = 0x8_4C14;
    pub const SONG_LOADS: usize = 0x8_4CA4;
    pub const SONG_LAYER_SETUPS: usize = 0x8_4CF8;
    pub const AMBIENCE_LOADS: usize = 0x8_4D4C;
    pub const SONG_LAYER_LIMITS: usize = 0x8_4E44;
    /// The title mist's 256 colours: a word each, red in the low byte, then green and blue (the top byte is not read).
    pub const MIST_COLOURS: usize = 0x8_4F4C;
    /// The banks and songs: 127 entries of 12 bytes (type, unused, where the samples start, size, first sector).
    pub const AUDIO: usize = 0x8_548C;
    /// The reverb depth of each ambience bank (36 bytes) and the song layer table (41 x 16 bytes).
    pub const REVERB_DEPTHS: usize = 0x8_5A80;
    pub const SONG_LAYERS: usize = 0x8_5AA4;
    /// The sound effects: 420 entries of 6 bytes (tone, unused, program, bank, note, volume offset).
    pub const SOUND_EFFECTS: usize = 0x8_7F48;
    /// The title's strings: how far left of the centre each entry's name starts (5 bytes) and each difficulty's (3
    /// bytes); the names; the cursor's brackets, the blank before an entry not chosen, the line break.
    pub const ENTRY_OFFSETS: usize = 0x98C;
    pub const DIFFICULTY_OFFSETS: usize = 0x9BC;
    pub const ENTRIES: [usize; 5] = [0x984, 0x978, 0x970, 0x968, 0x960];
    pub const DIFFICULTIES: [usize; 3] = [0x9B4, 0x9AC, 0x9A4];
    pub const OPEN: usize = 0x994;
    pub const BLANK: usize = 0x998;
    pub const CLOSE: usize = 0x99C;
    pub const NEW_LINE: usize = 0x9A0;
    /// The vibration patterns' 48 steps of 16 bytes (the next step's link, the kind, a byte, 16 bits, two words), the
    /// strength curves' 120 bytes right after them.
    pub const VIBRATION_STEPS: usize = 0x60A4;
    pub const VIBRATION_CURVES: usize = 0x63A4;
    /// Each item's sort key in the inventory, a signed byte each from item 32 to the empty slot's item, 255 (the
    /// translation's items/inventory.rs `SORT_KEYS`, read by the item less 32).
    pub const ITEM_SORT_KEYS: usize = 0x1350;
    /// Each gun's magazine by its attack (the item less 128), 36 bytes (the translation's items/inventory.rs
    /// `MAGAZINES`, Version 2's actor/combat.rs `magazines`, 36 of them).
    pub const MAGAZINES: usize = 0x8_8940;
    /// The attract mode's demos in their turn: 5 entries of 8 bytes (the file of its start and the file of its play,
    /// 16 bits each, then a word: a check of the game's code whether it may play, none on this disc) (Version 1's
    /// input/demo.rs `DEMOS`).
    pub const DEMOS: usize = 0x8_B264;
}

/// The items with a sort key (32 to 255) and the attacks with a magazine.
const ITEM_SORT_KEY_COUNT: usize = 224;
const MAGAZINE_COUNT: usize = 36;

/// The demos of the attract mode's list.
const DEMO_COUNT: usize = 5;

/// The vibration steps and the curves' bytes.
const VIBRATION_STEP_COUNT: usize = 48;
const VIBRATION_STEP_SIZE: usize = 16;
const VIBRATION_CURVE_BYTES: usize = 120;

/// OPTION.BIN's tables, by byte offset in the file.
mod option_at {
    pub const MAIN_HEADING: usize = 0x184;
    /// Exit, Brightness Level, Controller Config, Screen Position, Vibration, Auto Load, Sound, BGM Volume, SE Volume.
    pub const MAIN_ENTRIES: [usize; 9] = [0x194, 0x19C, 0x1B0, 0x1C4, 0x1D4, 0x1E0, 0x1EC, 0x1F4, 0x200];
    pub const EXTRA_HEADING: usize = 0xCC;
    /// Weapon Control, Blood Color, View Control, Retreat Turn, Walk/Run Control, Auto Aiming, View Mode, Bullet
    /// Adjust.
    pub const EXTRA_ENTRIES: [usize; 8] = [0xE0, 0xF0, 0xFC, 0x10C, 0x11C, 0x13C, 0x148, 0x154];
    /// On, off, stereo, monaural.
    pub const MAIN_SETTINGS: [usize; 4] = [0x440, 0x444, 0x5C8, 0x5D0];
    /// Press, switch; normal, green, violet, black; an unused blank; normal, reverse; on, off; normal, self view;
    /// x1-x6.
    pub const EXTRA_SETTINGS: [usize; 19] = [
        0x404, 0x40C, 0x414, 0x41C, 0x424, 0x42C, 0x3FC, 0x414, 0x438, 0x440, 0x444, 0x414, 0x448, 0x454, 0x458, 0x45C,
        0x460, 0x464, 0x468,
    ];
    /// The screen position's X and Y, the Brightness's LEVEL.
    pub const POSITION_X: usize = 0x65C;
    pub const POSITION_Y: usize = 0x660;
    pub const BRIGHTNESS_LEVEL: usize = 0x664;
    /// The controller screen's presets (exit, types 1-3) and its 14 actions' names.
    pub const PRESETS: [usize; 4] = [0x6D8, 0x6D0, 0x6C8, 0x6C0];
    pub const ACTIONS: [usize; 14] =
        [0x73C, 0x734, 0x72C, 0x724, 0x720, 0x718, 0x714, 0x70C, 0x704, 0x6FC, 0x6F4, 0x6EC, 0x6E8, 0x6E0];
    /// The arrows' triangles (three corners, x and y, 16 bits each) and their frames: the main options' (10), the
    /// extra options' (16), the screen position's (4), the Brightness's (2).
    pub const MAIN_ARROWS: (usize, usize) = (0x4D8, 10);
    pub const MAIN_ARROW_FRAMES: (usize, usize) = (0x550, 10);
    pub const EXTRA_ARROWS: (usize, usize) = (0x284, 16);
    pub const EXTRA_ARROW_FRAMES: (usize, usize) = (0x344, 16);
    pub const POSITION_ARROWS: (usize, usize) = (0x5EC, 4);
    pub const POSITION_ARROW_FRAMES: (usize, usize) = (0x61C, 4);
    pub const BRIGHTNESS_ARROWS: (usize, usize) = (0x674, 2);
    pub const BRIGHTNESS_ARROW_FRAMES: (usize, usize) = (0x68C, 2);
}

/// The intro movies (the intro, and its other cut once an ending is reached), by path; a movie file's last 7 blocks
/// hold no frame.
const INTRO: &str = "XA/C1_20670";
const INTRO_AFTER_ENDING: &str = "XA/C2_20670";
const MOVIE_BLOCKS_WITHOUT_FRAMES: i32 = 7;

/// The disc's button bits, in the order the game's tables hold them, as our named buttons.
const BUTTONS: [engine::controller::Buttons; 16] = {
    use engine::controller::Buttons as B;
    [
        B::SELECT,
        B::L3,
        B::R3,
        B::START,
        B::UP,
        B::RIGHT,
        B::DOWN,
        B::LEFT,
        B::L2,
        B::R2,
        B::L1,
        B::R1,
        B::NORTH,
        B::EAST,
        B::SOUTH,
        B::WEST,
    ]
};

// ---- The record ------------------------------------------------------------------------------------------------------

/// A number in a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Value<T>(pub(crate) T);

impl<T: Field> Named for Value<T> {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.0.visit_field("value", v);
    }
}

fn values<T>(list: Vec<T>) -> Vec<Value<T>> {
    list.into_iter().map(Value).collect()
}

/// A button layout: each of the 14 actions' buttons (our `Buttons`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Layout {
    pub(crate) actions: [u32; 14],
}

impl Named for Layout {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.actions.visit_field("actions", v);
    }
}

/// A sound effect: its tone, its bank and program (the game's 16-bit value holds the bank in its high byte, the program
/// in its low byte), its note, and the offset added to the effects volume for its loudness.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SoundEffect {
    pub(crate) tone: u8,
    pub(crate) bank: u8,
    pub(crate) program: u8,
    pub(crate) note: u8,
    pub(crate) volume_offset: i8,
}

impl Named for SoundEffect {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.tone.visit_field("tone", v);
        self.bank.visit_field("bank", v);
        self.program.visit_field("program", v);
        self.note.visit_field("note", v);
        self.volume_offset.visit_field("volume_offset", v);
    }
}

/// An area change's sound pair: the sound on leaving and the sound on arriving.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SoundPair {
    pub(crate) leaving: u16,
    pub(crate) arriving: u16,
}

impl Named for SoundPair {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.leaving.visit_field("leaving", v);
        self.arriving.visit_field("arriving", v);
    }
}

/// The area changes' sound pairs.
const SOUND_PAIR_COUNT: usize = 25;

/// A bank or song: its type and its file's number (-1: none).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Audio {
    pub(crate) kind: i8,
    pub(crate) file: i32,
}

impl Named for Audio {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.kind.visit_field("kind", v);
        self.file.visit_field("file", v);
    }
}

/// The settings of one of the game's reverb types (`ReverbSettings`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Reverb {
    pub(crate) kind: i32,
    pub(crate) settings: ReverbSettings,
}

impl Named for Reverb {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.kind.visit_field("kind", v);
        self.settings.visit_field("settings", v);
    }
}

/// A song layer setup: the layer each of the song's 16 channels belongs to (0: none).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Layers {
    pub(crate) channels: Vec<u8>,
}

impl Named for Layers {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.channels.visit_field("channels", v);
    }
}

/// A colour: red, green, blue.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Colour {
    pub(crate) rgb: [u8; 3],
}

impl Named for Colour {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.rgb.visit_field("rgb", v);
    }
}

/// A string: the game's text with its own codes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Text {
    pub(crate) text: Vec<u8>,
}

impl Named for Text {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.text.visit_field("text", v);
    }
}

/// A triangle: three corners' x and y.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Triangle {
    pub(crate) corners: [i16; 6],
}

impl Named for Triangle {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.corners.visit_field("corners", v);
    }
}

/// The title's strings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TitleTexts {
    pub(crate) entries: Vec<Text>,
    pub(crate) entry_offsets: Vec<u8>,
    pub(crate) difficulties: Vec<Text>,
    pub(crate) difficulty_offsets: Vec<u8>,
    pub(crate) open: Vec<u8>,
    pub(crate) blank: Vec<u8>,
    pub(crate) close: Vec<u8>,
    pub(crate) new_line: Vec<u8>,
}

impl Named for TitleTexts {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.entries.visit_field("entries", v);
        self.entry_offsets.visit_field("entry_offsets", v);
        self.difficulties.visit_field("difficulties", v);
        self.difficulty_offsets.visit_field("difficulty_offsets", v);
        self.open.visit_field("open", v);
        self.blank.visit_field("blank", v);
        self.close.visit_field("close", v);
        self.new_line.visit_field("new_line", v);
    }
}

/// The Options' strings (with the screen position's, the Brightness's and the controller screen's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OptionsTexts {
    pub(crate) main_heading: Vec<u8>,
    pub(crate) main_entries: Vec<Text>,
    pub(crate) extra_heading: Vec<u8>,
    pub(crate) extra_entries: Vec<Text>,
    pub(crate) main_settings: Vec<Text>,
    pub(crate) extra_settings: Vec<Text>,
    pub(crate) position_x: Vec<u8>,
    pub(crate) position_y: Vec<u8>,
    pub(crate) brightness_level: Vec<u8>,
    pub(crate) presets: Vec<Text>,
    pub(crate) actions: Vec<Text>,
}

impl Named for OptionsTexts {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.main_heading.visit_field("main_heading", v);
        self.main_entries.visit_field("main_entries", v);
        self.extra_heading.visit_field("extra_heading", v);
        self.extra_entries.visit_field("extra_entries", v);
        self.main_settings.visit_field("main_settings", v);
        self.extra_settings.visit_field("extra_settings", v);
        self.position_x.visit_field("position_x", v);
        self.position_y.visit_field("position_y", v);
        self.brightness_level.visit_field("brightness_level", v);
        self.presets.visit_field("presets", v);
        self.actions.visit_field("actions", v);
    }
}

/// The arrows' shapes and their frames.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Arrows {
    pub(crate) main: Vec<Triangle>,
    pub(crate) main_frames: Vec<Triangle>,
    pub(crate) extra: Vec<Triangle>,
    pub(crate) extra_frames: Vec<Triangle>,
    pub(crate) position: Vec<Triangle>,
    pub(crate) position_frames: Vec<Triangle>,
    pub(crate) brightness: Vec<Triangle>,
    pub(crate) brightness_frames: Vec<Triangle>,
}

impl Named for Arrows {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.main.visit_field("main", v);
        self.main_frames.visit_field("main_frames", v);
        self.extra.visit_field("extra", v);
        self.extra_frames.visit_field("extra_frames", v);
        self.position.visit_field("position", v);
        self.position_frames.visit_field("position_frames", v);
        self.brightness.visit_field("brightness", v);
        self.brightness_frames.visit_field("brightness_frames", v);
    }
}

/// A demo of the attract mode's list: the file of its start and the file of its play, by number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DemoFiles {
    pub(crate) start_file: i32,
    pub(crate) play_file: i32,
}

impl Named for DemoFiles {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.start_file.visit_field("start_file", v);
        self.play_file.visit_field("play_file", v);
    }
}

/// The attract mode's demos in their turn, from the game's own list. A demo with a check of the game's code is
/// refused: the list of this disc has none, and a check could not be kept as a value.
pub(crate) fn demo_list(body: &[u8]) -> Result<Vec<DemoFiles>, String> {
    let b = Bytes { name: BODYPROG, bytes: body };
    b.get(at::DEMOS, DEMO_COUNT * 8)?
        .chunks_exact(8)
        .enumerate()
        .map(|(i, e)| {
            if e[4..] != [0; 4] {
                return Err(format!("demo {i} of the game's list has a check of the game's code"));
            }
            Ok(DemoFiles {
                start_file: i16::from_le_bytes([e[0], e[1]]) as i32,
                play_file: i16::from_le_bytes([e[2], e[3]]) as i32,
            })
        })
        .collect()
}

/// The record.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tables {
    pub(crate) demos: Vec<DemoFiles>,
    pub(crate) default_controls: Vec<Layout>,
    pub(crate) sine: Vec<Value<i16>>,
    pub(crate) arc_cos: Vec<Value<i16>>,
    pub(crate) exp2_neg: Vec<Value<i16>>,
    pub(crate) sound_pairs: Vec<SoundPair>,
    pub(crate) pitches: Vec<Value<u16>>,
    pub(crate) random_pitches: Vec<Value<i8>>,
    pub(crate) sound_effects: Vec<SoundEffect>,
    pub(crate) base_sound_tasks: Vec<Value<u16>>,
    pub(crate) song_loads: Vec<Value<u16>>,
    pub(crate) song_layer_setups: Vec<Value<u16>>,
    pub(crate) ambience_loads: Vec<Value<u16>>,
    pub(crate) song_layer_limits: Vec<u8>,
    pub(crate) song_layers: Vec<Layers>,
    pub(crate) audio: Vec<Audio>,
    pub(crate) reverb_depths: Vec<u8>,
    pub(crate) reverb_settings: Vec<Reverb>,
    pub(crate) intro_frames: i32,
    pub(crate) intro_after_ending_frames: i32,
    pub(crate) mist_colours: Vec<Colour>,
    pub(crate) title: TitleTexts,
    pub(crate) options: OptionsTexts,
    pub(crate) arrows: Arrows,
    pub(crate) vibration_steps: Vec<game::VibrationStep>,
    pub(crate) vibration_curves: Vec<u8>,
    pub(crate) item_sort_keys: Vec<Value<i8>>,
    pub(crate) magazines: Vec<u8>,
}

impl Named for Tables {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.default_controls.visit_field("default_controls", v);
        self.sine.visit_field("sine", v);
        self.arc_cos.visit_field("arc_cos", v);
        self.exp2_neg.visit_field("exp2_neg", v);
        self.sound_pairs.visit_field("sound_pairs", v);
        self.pitches.visit_field("pitches", v);
        self.random_pitches.visit_field("random_pitches", v);
        self.sound_effects.visit_field("sound_effects", v);
        self.base_sound_tasks.visit_field("base_sound_tasks", v);
        self.song_loads.visit_field("song_loads", v);
        self.song_layer_setups.visit_field("song_layer_setups", v);
        self.ambience_loads.visit_field("ambience_loads", v);
        self.song_layer_limits.visit_field("song_layer_limits", v);
        self.song_layers.visit_field("song_layers", v);
        self.audio.visit_field("audio", v);
        self.reverb_depths.visit_field("reverb_depths", v);
        self.reverb_settings.visit_field("reverb_settings", v);
        self.intro_frames.visit_field("intro_frames", v);
        self.intro_after_ending_frames.visit_field("intro_after_ending_frames", v);
        self.mist_colours.visit_field("mist_colours", v);
        self.title.visit_field("title", v);
        self.options.visit_field("options", v);
        self.arrows.visit_field("arrows", v);
        self.vibration_steps.visit_field("vibration_steps", v);
        self.vibration_curves.visit_field("vibration_curves", v);
        self.item_sort_keys.visit_field("item_sort_keys", v);
        self.magazines.visit_field("magazines", v);
        self.demos.visit_field("demos", v);
    }
}

impl Record for Tables {
    const KIND: &'static str = "tables";
}

/// The record's name.
pub(crate) const NAME: &str = "tables";

// ---- Reading -------------------------------------------------------------------------------------------------------

/// A program file's bytes, read by byte offset.
struct Bytes<'a> {
    name: &'static str,
    bytes: &'a [u8],
}

impl Bytes<'_> {
    fn get(&self, at: usize, len: usize) -> Result<&[u8], String> {
        self.bytes.get(at..at + len).ok_or_else(|| format!("{} is too short for a table at byte {at}", self.name))
    }

    fn u8s(&self, at: usize, count: usize) -> Result<Vec<u8>, String> {
        Ok(self.get(at, count)?.to_vec())
    }

    fn i8s(&self, at: usize, count: usize) -> Result<Vec<i8>, String> {
        Ok(self.get(at, count)?.iter().map(|&b| b as i8).collect())
    }

    fn u16s(&self, at: usize, count: usize) -> Result<Vec<u16>, String> {
        Ok(self.get(at, count * 2)?.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect())
    }

    fn i16s(&self, at: usize, count: usize) -> Result<Vec<i16>, String> {
        Ok(self.u16s(at, count)?.into_iter().map(|v| v as i16).collect())
    }

    fn u32s(&self, at: usize, count: usize) -> Result<Vec<u32>, String> {
        Ok(self.get(at, count * 4)?.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
    }

    /// The string at `at`, to its closing zero.
    fn string(&self, at: usize) -> Result<Vec<u8>, String> {
        let rest = self.bytes.get(at..).ok_or_else(|| format!("{} has no string at byte {at}", self.name))?;
        let end =
            rest.iter().position(|&b| b == 0).ok_or_else(|| format!("{}: the string at {at} has no end", self.name))?;
        Ok(rest[..end].to_vec())
    }

    fn texts(&self, places: &[usize]) -> Result<Vec<Text>, String> {
        places.iter().map(|&at| Ok(Text { text: self.string(at)? })).collect()
    }

    fn triangles(&self, (at, count): (usize, usize)) -> Result<Vec<Triangle>, String> {
        let values = self.i16s(at, count * 6)?;
        Ok(values.chunks_exact(6).map(|c| Triangle { corners: c.try_into().unwrap() }).collect())
    }
}

/// Our buttons for the disc's button bits.
pub(crate) fn buttons(bits: u16) -> u32 {
    BUTTONS.iter().enumerate().filter(|(i, _)| bits & 1 << i != 0).fold(0, |all, (_, b)| all | b.0)
}

/// The vibration patterns' steps and curves. A step links to its next step (0: none), a second part to the step its
/// second run starts on, a curve to its first point, each as a place in the game's memory; only the links' distances
/// are read. The steps and the curves lie one block, so the block's start is the one place every link fits: each step
/// link on a step's first byte, each curve link inside the curves. Each link becomes a step's number or a point's
/// number in the curves; no place is kept.
fn vibration(b: &Bytes) -> Result<(Vec<game::VibrationStep>, Vec<u8>), String> {
    let raw = b.get(at::VIBRATION_STEPS, VIBRATION_STEP_COUNT * VIBRATION_STEP_SIZE)?;
    let curves = b.u8s(at::VIBRATION_CURVES, VIBRATION_CURVE_BYTES)?;
    let word = |s: &[u8], i: usize| u32::from_le_bytes([s[i], s[i + 1], s[i + 2], s[i + 3]]);
    let steps: Vec<&[u8]> = raw.chunks_exact(VIBRATION_STEP_SIZE).collect();

    // The links, each to a step or into the curves.
    let (mut to_steps, mut to_curves) = (Vec::new(), Vec::new());
    for s in &steps {
        if word(s, 0) != 0 {
            to_steps.push(word(s, 0));
        }
        match s[4] {
            1 => to_steps.push(word(s, 8)),
            2 => to_curves.push(word(s, 8)),
            _ => {}
        }
    }
    let curves_from = (at::VIBRATION_CURVES - at::VIBRATION_STEPS) as u32;
    let fits = |start: u32| {
        to_steps.iter().all(|&l| {
            let d = l.wrapping_sub(start) as usize;
            d % VIBRATION_STEP_SIZE == 0 && d / VIBRATION_STEP_SIZE < VIBRATION_STEP_COUNT
        }) && to_curves.iter().all(|&l| (l.wrapping_sub(start).wrapping_sub(curves_from) as usize) < curves.len())
    };
    let first = *to_steps.first().ok_or("the vibration steps link to no step")?;
    let starts: Vec<u32> = (0..VIBRATION_STEP_COUNT)
        .map(|n| first.wrapping_sub((n * VIBRATION_STEP_SIZE) as u32))
        .filter(|&start| fits(start))
        .collect();
    let [start] = starts[..] else {
        return Err(format!("the vibration steps' links fit {} places, not one", starts.len()));
    };
    let step_of = |l: u32| (l.wrapping_sub(start) as usize / VIBRATION_STEP_SIZE) as i32;
    let point_of = |l: u32| l.wrapping_sub(start).wrapping_sub(curves_from) as i32;

    let mut out = Vec::new();
    for s in &steps {
        let (byte, half, w8, wc) = (s[5], u16::from_le_bytes([s[6], s[7]]), word(s, 8), word(s, 12));
        let mut step = game::VibrationStep {
            next: if word(s, 0) == 0 { -1 } else { step_of(word(s, 0)) },
            kind: s[4],
            mask: half,
            second: -1,
            curve: -1,
            ..Default::default()
        };
        match s[4] {
            0 => {
                step.only_one = byte & 0x20 != 0;
                step.stop_others = byte & 0x40 != 0;
                step.sets_mask = byte & 0x80 != 0;
                step.group = w8 as i32;
                step.key = wc as i32;
            }
            1 => {
                step.sets_mask = byte & 0x80 != 0;
                step.second = step_of(w8);
                step.key = wc as i32;
            }
            2 => {
                step.actuator = byte & 0x7F;
                step.curve = point_of(w8);
                step.length = wc & 0xFFFF;
                step.per_point = wc >> 16 & 0xFFF;
                step.width = wc >> 28 & 7;
                step.blend = wc >> 31 != 0;
            }
            3 if byte <= 4 => step.control = byte,
            4 => {
                step.actuator = byte & 0x7F;
                step.group = w8 as i32;
                step.key = wc as i32;
            }
            kind => return Err(format!("a vibration step of kind {kind} ({byte}) the game's table does not hold")),
        }
        out.push(step);
    }
    Ok((out, curves))
}

/// Every table, from the disc's checked program files and its file table.
pub(crate) fn tables(disc: &Disc) -> Result<Tables, String> {
    let body = program_file(&disc.state, BODYPROG)?;
    let option = program_file(&disc.state, OPTION)?;
    let b = Bytes { name: BODYPROG, bytes: &body };
    let o = Bytes { name: OPTION, bytes: &option };
    let files = crate::files::files(disc);

    let default_controls = b
        .u16s(at::DEFAULT_CONTROLS, 3 * 14)?
        .chunks_exact(14)
        .map(|layout| {
            let mut actions = [0; 14];
            for (a, &bits) in actions.iter_mut().zip(layout) {
                *a = buttons(bits);
            }
            Layout { actions }
        })
        .collect();

    // The table runs a quarter turn past the full turn, repeating its start: kept as the one turn.
    let sine = b.i16s(at::SINE, 4096 + 1024)?;
    if sine[4096..] != sine[..1024] {
        return Err("the sine table's last quarter turn is not its first".into());
    }

    let sound_effects = b
        .get(at::SOUND_EFFECTS, 420 * 6)?
        .chunks_exact(6)
        .map(|e| SoundEffect { tone: e[0], program: e[2], bank: e[3], note: e[4], volume_offset: e[5] as i8 })
        .collect();

    // Each bank and song's file, found by the disc place the entry names (0: none); the place is not kept.
    let mut audio = Vec::new();
    for e in b.get(at::AUDIO, 127 * 12)?.chunks_exact(12) {
        let place = i32::from_le_bytes([e[8], e[9], e[10], e[11]]);
        let file = if place == 0 {
            -1
        } else {
            let n = disc.state.table.iter().position(|f| f.sector as i32 == place);
            n.ok_or_else(|| format!("a bank or song at disc place {place} is no file of the table"))? as i32
        };
        audio.push(Audio { kind: e[0] as i8, file });
    }

    let movie_frames = |path: &str| -> Result<i32, String> {
        let n = crate::files::number(&files, path).ok_or_else(|| format!("no file {path}"))?;
        Ok(disc.state.table[n].blocks as i32 - MOVIE_BLOCKS_WITHOUT_FRAMES)
    };

    let mut mist_colours = Vec::new();
    for word in b.u32s(at::MIST_COLOURS, 256)? {
        mist_colours.push(Colour { rgb: [word as u8, (word >> 8) as u8, (word >> 16) as u8] });
    }

    let (vibration_steps, vibration_curves) = vibration(&b)?;

    use option_at as oa;
    Ok(Tables {
        demos: demo_list(&body)?,
        default_controls,
        sine: values(sine[..4096].to_vec()),
        arc_cos: values(b.i16s(at::ARC_COS, 34)?),
        exp2_neg: values(b.i16s(at::EXP2_NEG, 34)?),
        sound_pairs: b
            .u16s(at::SOUND_PAIRS, 2 * SOUND_PAIR_COUNT)?
            .chunks_exact(2)
            .map(|p| SoundPair { leaving: p[0], arriving: p[1] })
            .collect(),
        pitches: values(b.u16s(at::PITCHES, 12 * 128)?),
        random_pitches: values(b.i8s(at::RANDOM_PITCHES, 512)?),
        sound_effects,
        base_sound_tasks: values(b.u16s(at::BASE_SOUND_TASKS, 3)?),
        song_loads: values(b.u16s(at::SONG_LOADS, 42)?),
        song_layer_setups: values(b.u16s(at::SONG_LAYER_SETUPS, 42)?),
        ambience_loads: values(b.u16s(at::AMBIENCE_LOADS, 40)?),
        song_layer_limits: b.u8s(at::SONG_LAYER_LIMITS, 8)?,
        song_layers: b
            .get(at::SONG_LAYERS, 41 * 16)?
            .chunks_exact(16)
            .map(|c| Layers { channels: c.to_vec() })
            .collect(),
        audio,
        reverb_depths: b.u8s(at::REVERB_DEPTHS, 36)?,
        reverb_settings: crate::sound_settings::reverb_settings(&body)?
            .into_iter()
            .map(|(kind, settings)| Reverb { kind, settings })
            .collect(),
        intro_frames: movie_frames(INTRO)?,
        intro_after_ending_frames: movie_frames(INTRO_AFTER_ENDING)?,
        mist_colours,
        title: TitleTexts {
            entries: b.texts(&at::ENTRIES)?,
            entry_offsets: b.u8s(at::ENTRY_OFFSETS, 5)?,
            difficulties: b.texts(&at::DIFFICULTIES)?,
            difficulty_offsets: b.u8s(at::DIFFICULTY_OFFSETS, 3)?,
            open: b.string(at::OPEN)?,
            blank: b.string(at::BLANK)?,
            close: b.string(at::CLOSE)?,
            new_line: b.string(at::NEW_LINE)?,
        },
        options: OptionsTexts {
            main_heading: o.string(oa::MAIN_HEADING)?,
            main_entries: o.texts(&oa::MAIN_ENTRIES)?,
            extra_heading: o.string(oa::EXTRA_HEADING)?,
            extra_entries: o.texts(&oa::EXTRA_ENTRIES)?,
            main_settings: o.texts(&oa::MAIN_SETTINGS)?,
            extra_settings: o.texts(&oa::EXTRA_SETTINGS)?,
            position_x: o.string(oa::POSITION_X)?,
            position_y: o.string(oa::POSITION_Y)?,
            brightness_level: o.string(oa::BRIGHTNESS_LEVEL)?,
            presets: o.texts(&oa::PRESETS)?,
            actions: o.texts(&oa::ACTIONS)?,
        },
        arrows: Arrows {
            main: o.triangles(oa::MAIN_ARROWS)?,
            main_frames: o.triangles(oa::MAIN_ARROW_FRAMES)?,
            extra: o.triangles(oa::EXTRA_ARROWS)?,
            extra_frames: o.triangles(oa::EXTRA_ARROW_FRAMES)?,
            position: o.triangles(oa::POSITION_ARROWS)?,
            position_frames: o.triangles(oa::POSITION_ARROW_FRAMES)?,
            brightness: o.triangles(oa::BRIGHTNESS_ARROWS)?,
            brightness_frames: o.triangles(oa::BRIGHTNESS_ARROW_FRAMES)?,
        },
        vibration_steps,
        vibration_curves,
        item_sort_keys: values(b.i8s(at::ITEM_SORT_KEYS, ITEM_SORT_KEY_COUNT)?),
        magazines: b.u8s(at::MAGAZINES, MAGAZINE_COUNT)?,
    })
}

pub(crate) fn convert(disc: &Disc, data: &Path) -> Result<(), String> {
    let mut t = tables(disc)?;
    write_record(data, NAME, &mut t).map_err(|e| format!("the tables' record: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::test_disc;
    use engine::controller::Buttons as B;

    fn nums<T: Copy>(list: &[Value<T>]) -> Vec<T> {
        list.iter().map(|v| v.0).collect()
    }

    fn strings(list: &[Text]) -> Vec<&[u8]> {
        list.iter().map(|t| t.text.as_slice()).collect()
    }

    fn corners(list: &[Triangle]) -> Vec<[i16; 6]> {
        list.iter().map(|t| t.corners).collect()
    }

    /// Each part-1 table by name against the translation's values (tables/mod.rs, audio/mod.rs, screens/title.rs and
    /// options.rs, fmv.rs, math/angles.rs).
    #[test]
    fn each_table_by_name_against_the_translation() {
        let t = tables(test_disc()).unwrap();

        // The default controls: enter, cancel, skip, action, aim, light, run, view, step left and right, pause, item,
        // map, option.
        let one = |b: B| b.0;
        let enter = B::SOUTH.0 | B::START.0;
        let cancel = B::WEST.0 | B::EAST.0 | B::NORTH.0;
        let layout = |aim, view, step_left, step_right, item, map| {
            [
                enter,
                cancel,
                one(B::START),
                one(B::SOUTH),
                aim,
                one(B::EAST),
                one(B::WEST),
                view,
                step_left,
                step_right,
                one(B::START),
                item,
                map,
                0,
            ]
        };
        let (l1, r1, l2, r2) = (B::L1.0, B::R1.0, B::L2.0, B::R2.0);
        let (select, triangle) = (B::SELECT.0, B::NORTH.0);
        assert_eq!(t.default_controls.len(), 3);
        assert_eq!(t.default_controls[0].actions, layout(r2, l2, l1, r1, select, triangle));
        assert_eq!(t.default_controls[1].actions, layout(r1, l1, l2, r2, select, triangle));
        assert_eq!(t.default_controls[2].actions, layout(r2, l2, l1, r1, triangle, select));
        assert_eq!(buttons(16392), enter);
        assert_eq!(buttons(45056), cancel);

        // The sine: 4096 a turn, 4.12.
        let sine = nums(&t.sine);
        assert_eq!(sine.len(), 4096);
        assert_eq!((sine[0], sine[1], sine[2], sine[3]), (0, 6, 13, 19));
        assert_eq!((sine[1024], sine[2048], sine[3072]), (4096, 0, -4096));

        // The arc cosine by x / 32: a quarter turn less a little down to 0.
        let arc_cos = nums(&t.arc_cos);
        assert_eq!(arc_cos.len(), 34);
        assert_eq!((arc_cos[0], arc_cos[1], arc_cos[30], arc_cos[31], arc_cos[32]), (1014, 993, 197, 87, 0));

        // 2^-(x / 32) in 4.12 as the game's table has it: 1 at 0, a half at 32, 0 after.
        let exp2_neg = nums(&t.exp2_neg);
        assert_eq!(exp2_neg.len(), 34);
        let picked = (exp2_neg[0], exp2_neg[1], exp2_neg[8], exp2_neg[24], exp2_neg[32], exp2_neg[33]);
        assert_eq!(picked, (4096, 4045, 3443, 2435, 2048, 0));

        // The area changes' 25 sound pairs (leaving, arriving): pair 1 the door's open and close.
        let pairs: Vec<(u16, u16)> = t.sound_pairs.iter().map(|p| (p.leaving, p.arriving)).collect();
        assert_eq!(pairs.len(), 25);
        assert_eq!((pairs[0], pairs[1], pairs[7], pairs[24]), ((1280, 1280), (1309, 1310), (1521, 1280), (1487, 1280)));

        // The pitch table (12 x 128) and the random pitch's offsets.
        let pitches = nums(&t.pitches);
        assert_eq!(pitches.len(), 1536);
        assert_eq!(pitches[..8], [4096, 4097, 4099, 4101, 4103, 4105, 4107, 4108]);
        assert_eq!(pitches[128], 4339);
        assert_eq!(pitches[1533..], [8180, 8184, 8188]);
        let random = nums(&t.random_pitches);
        assert_eq!((random.len(), &random[..4], random[511]), (512, &[-97, 60, -78, 82][..], 123));

        // The items' sort keys (items 32 to 255, the empty slot's last) and the guns' magazines (36 attacks): the
        // translation's counts. Their values are the disc's; the pack and reload run on them in the game's own test
        // below (`the_inventory_on_the_discs_tables`).
        assert_eq!((t.item_sort_keys.len(), t.magazines.len()), (224, 36));
        assert_eq!((t.magazines.len(), &t.magazines[..32], &t.magazines[32..]), (36, &[0; 32][..], &[15, 6, 6, 255][..]));

        // The sound effects, by sound number less 1280: the title's and the menus' sounds (1281, 1304-1307).
        assert_eq!(t.sound_effects.len(), 420);
        let fx = |n: usize| {
            let s = &t.sound_effects[n - 1280];
            (s.tone, s.bank, s.program, s.note, s.volume_offset)
        };
        assert_eq!(fx(1281), (0, 2, 0, 48, -30));
        assert_eq!(fx(1536), (3, 2, 0, 51, -70));
        assert_eq!(fx(1560), (9, 2, 0, 58, -20));
        assert_eq!(fx(1561), (10, 2, 0, 59, -20));
        assert_eq!(fx(1562), (11, 2, 0, 60, -20));
        assert_eq!(fx(1563), (13, 2, 0, 61, -80));
        assert_eq!(fx(1699), (8, 2, 1, 54, -30));
        // Every sound effect's program and note are within the songs' 128 (a program played as it is named, a note
        // that can play directly).
        assert!(t.sound_effects.iter().all(|s| s.program < 128 && s.note < 128));

        // The sound tasks.
        assert_eq!(nums(&t.base_sound_tasks), [160, 162, 0]);
        assert_eq!(
            nums(&t.song_loads),
            [
                0, 0, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56,
                57, 58, 59, 60, 61, 62, 64, 65, 66, 67, 68, 69, 45, 70, 71, 63
            ]
        );
        assert_eq!(
            nums(&t.song_layer_setups),
            [
                0, 0, 769, 770, 771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 783, 784, 785, 786, 787, 788,
                789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 801, 802, 803, 804, 805, 806, 782, 807, 808,
                800
            ]
        );
        assert_eq!(
            nums(&t.ambience_loads),
            [
                0, 162, 170, 171, 204, 172, 173, 174, 175, 176, 177, 178, 179, 179, 179, 180, 181, 182, 183, 184, 185,
                186, 187, 188, 189, 184, 190, 191, 192, 193, 194, 195, 196, 197, 198, 199, 200, 201, 202, 203
            ]
        );
        assert_eq!(t.song_layer_limits, [128; 8]);

        // The song layers, the reverb depths.
        assert_eq!(t.song_layers.len(), 41);
        assert_eq!(t.song_layers[0].channels, [0; 16]);
        assert_eq!(t.song_layers[40].channels, [0, 1, 1, 2, 2, 3, 3, 4, 5, 6, 7, 0, 0, 0, 0, 0]);
        assert_eq!(
            t.reverb_depths,
            [
                20, 10, 40, 40, 60, 60, 60, 20, 20, 20, 40, 40, 60, 60, 60, 60, 40, 20, 20, 60, 60, 120, 20, 10, 20,
                60, 20, 20, 120, 20, 20, 40, 40, 40, 20, 0
            ]
        );

        // The banks and songs by file: 0 the first bank (1ST/BASE.VAB), 85 none, 86 the first song (SND/A2.KDT).
        assert_eq!(t.audio.len(), 127);
        assert_eq!((t.audio[0].kind, t.audio[0].file), (0, 2));
        assert_eq!(t.audio[85].file, -1);
        assert_eq!((t.audio[86].kind, t.audio[86].file), (0, 1625));
        assert_eq!(t.audio[126].file, -1);

        // The intro's length (fmv.rs: the file's blocks less 7).
        assert_eq!((t.intro_frames, t.intro_after_ending_frames), (2060, 2060));

        // The title mist's colours.
        assert_eq!(t.mist_colours.len(), 256);
        assert_eq!(t.mist_colours[0].rgb, [0, 0, 0]);
        assert_eq!(t.mist_colours[128].rgb, [0x42, 0x4B, 0x52]);
        assert_eq!(t.mist_colours[255].rgb, [0xB0, 0xB5, 0xC2]);

        // The title's strings.
        let title = &t.title;
        assert_eq!(strings(&title.entries), [&b"LOAD"[..], b"CONTINUE", b"START", b"OPTION", b"EXTRA"]);
        assert_eq!(title.entry_offsets, [29, 50, 32, 39, 33]);
        assert_eq!(strings(&title.difficulties), [&b"EASY"[..], b"NORMAL", b"HARD"]);
        assert_eq!(title.difficulty_offsets, [28, 43, 30]);
        assert_eq!(
            (&title.open[..], &title.blank[..], &title.close[..], &title.new_line[..]),
            (&b"["[..], &b"_"[..], &b"]"[..], &b"\n"[..])
        );

        // The Options' strings.
        let o = &t.options;
        assert_eq!(o.main_heading, b"OPTION_\x01\x01\x01\x01\x01S");
        assert_eq!(
            strings(&o.main_entries),
            [
                &b"Exit"[..],
                b"Brightness_Level",
                b"Controller_Config",
                b"Screen_Position",
                b"Vibration",
                b"Auto_Load",
                b"Sound",
                b"BGM_Volume",
                b"SE_Volume"
            ]
        );
        assert_eq!(o.extra_heading, b"EXTRA_OPTION_\x01\x01\x01\x01\x01S");
        assert_eq!(
            strings(&o.extra_entries),
            [
                &b"Weapon_Control"[..],
                b"Blood_Color",
                b"View_Control",
                b"Retreat_Turn",
                b"\x01W\x01a\x01l\x01k/R\x01\x01u\x01n_\x01\x01\x01\x01Co\x01n\x01t\x01ro\x01l",
                b"Auto_Aiming",
                b"View_Mode",
                b"Bullet_Adjust"
            ]
        );
        assert_eq!(strings(&o.main_settings), [&b"On"[..], b"Off", b"Stereo", b"Monaural"]);
        assert_eq!(
            strings(&o.extra_settings),
            [
                &b"Press"[..],
                b"Switch",
                b"Normal",
                b"Green",
                b"Violet",
                b"Black",
                b"_",
                b"Normal",
                b"Reverse",
                b"On",
                b"Off",
                b"Normal",
                b"Self_View",
                b"x1",
                b"x2",
                b"x3",
                b"x4",
                b"x5",
                b"x6"
            ]
        );
        assert_eq!((&o.position_x[..], &o.position_y[..]), (&b"X:_"[..], &b"Y:_"[..]));
        assert_eq!(o.brightness_level, b"LEVEL_________");
        assert_eq!(strings(&o.presets), [&b"EXIT"[..], b"TYPE_1", b"TYPE_2", b"TYPE_3"]);
        assert_eq!(
            strings(&o.actions),
            [
                &b"ENTER"[..],
                b"CANCEL",
                b"SKIP",
                b"ACTION",
                b"AIM",
                b"LIGHT",
                b"RUN",
                b"VIEW",
                b"STEP L",
                b"STEP R",
                b"PAUSE",
                b"ITEM",
                b"MAP",
                b"OPTION"
            ]
        );

        // The arrows (options.rs's tables).
        let a = &t.arrows;
        assert_eq!(
            corners(&a.main),
            [
                [40, 14, 48, 6, 48, 22],
                [96, 14, 88, 6, 88, 22],
                [40, 30, 48, 22, 48, 38],
                [96, 30, 88, 22, 88, 38],
                [19, 46, 27, 38, 27, 54],
                [124, 46, 116, 38, 116, 54],
                [12, 62, 20, 54, 20, 70],
                [131, 62, 123, 54, 123, 70],
                [12, 78, 20, 70, 20, 86],
                [131, 78, 123, 70, 123, 86]
            ]
        );
        assert_eq!(
            corners(&a.main_frames),
            [
                [39, 14, 49, 4, 49, 24],
                [97, 14, 87, 4, 87, 24],
                [39, 30, 49, 20, 49, 40],
                [97, 30, 87, 20, 87, 40],
                [18, 46, 28, 36, 28, 56],
                [125, 46, 115, 36, 115, 56],
                [11, 62, 21, 52, 21, 72],
                [132, 62, 122, 52, 122, 72],
                [11, 78, 21, 68, 21, 88],
                [132, 78, 122, 68, 122, 88]
            ]
        );
        assert_eq!(
            corners(&a.extra),
            [
                [38, -42, 46, -50, 46, -34],
                [120, -42, 112, -50, 112, -34],
                [38, -26, 46, -34, 46, -18],
                [120, -26, 112, -34, 112, -18],
                [35, -10, 43, -18, 43, -2],
                [123, -10, 115, -18, 115, -2],
                [35, 6, 43, -2, 43, 14],
                [123, 6, 115, -2, 115, 14],
                [35, 22, 43, 14, 43, 30],
                [123, 22, 115, 14, 115, 30],
                [51, 38, 59, 30, 59, 46],
                [107, 38, 99, 30, 99, 46],
                [24, 54, 32, 46, 32, 62],
                [131, 54, 123, 46, 123, 62],
                [57, 70, 65, 62, 65, 78],
                [104, 70, 96, 62, 96, 78]
            ]
        );
        assert_eq!(
            corners(&a.extra_frames),
            [
                [37, -42, 47, -52, 47, -32],
                [121, -42, 111, -52, 111, -32],
                [37, -26, 47, -36, 47, -16],
                [121, -26, 111, -36, 111, -16],
                [34, -10, 44, -20, 44, 0],
                [124, -10, 114, -20, 114, 0],
                [34, 6, 44, -4, 44, 16],
                [124, 6, 114, -4, 114, 16],
                [34, 22, 44, 12, 44, 32],
                [124, 22, 114, 12, 114, 32],
                [50, 38, 60, 28, 60, 48],
                [108, 38, 98, 28, 98, 48],
                [23, 54, 33, 44, 33, 64],
                [132, 54, 122, 44, 122, 64],
                [56, 70, 66, 60, 66, 80],
                [105, 70, 95, 60, 95, 80]
            ]
        );
        assert_eq!(
            corners(&a.position),
            [
                [0, -100, -8, -92, 8, -92],
                [0, 100, -8, 92, 8, 92],
                [-148, 0, -140, -8, -140, 8],
                [148, 0, 140, -8, 140, 8]
            ]
        );
        assert_eq!(
            corners(&a.position_frames),
            [
                [0, -101, -10, -91, 9, -91],
                [0, 101, -10, 91, 9, 91],
                [-149, 0, -139, -10, -139, 10],
                [149, 0, 139, -10, 139, 10]
            ]
        );
        assert_eq!(corners(&a.brightness), [[8, 84, 16, 76, 16, 92], [64, 84, 56, 76, 56, 92]]);
        assert_eq!(corners(&a.brightness_frames), [[7, 84, 17, 74, 17, 94], [65, 84, 55, 74, 55, 94]]);
    }

    /// The game's angle tables against exact maths, from the player's own program file (read in place from the disc):
    /// every sine entry is round(4096 sin) of its angle; every arc cosine entry for x / 1024 in 0..=1024 is an angle
    /// whose cosine, by that sine table, lies in its own step of 32; so the game's arc cosine of every x in 0..=1024 is
    /// an angle whose cosine is within one step of x.
    #[test]
    fn the_angle_tables_against_exact_maths() {
        let t = tables(test_disc()).unwrap();
        let sine = nums(&t.sine);
        for (i, &s) in sine.iter().enumerate() {
            let exact = (4096.0 * (i as f64 * std::f64::consts::TAU / 4096.0).sin()).round() as i16;
            assert_eq!(s, exact, "the sine of {i}");
        }
        // The cosine of an angle by the sine table, as x / 1024.
        let cos = |angle: i32| sine[((angle + 1024) & 4095) as usize] as i32 >> 2;
        let arc_cos = nums(&t.arc_cos);
        for (step, &angle) in arc_cos.iter().enumerate().take(33) {
            let start = 32 * step as i32;
            assert!((start..start + 32).contains(&cos(angle as i32)), "the arc cosine's step {step}: {angle}");
        }
        let data = game::GameData { arc_cos, ..game::GameData::default() };
        for x in 0..=1024 {
            let angle = game::maths::arc_cos(&data, x);
            assert!((cos(angle) - x).abs() < 32, "the arc cosine of {x}: {angle}");
        }
    }

    /// The record written and read back by name, by the converter and by the game (`GameData`), with the file table.
    /// The game's inventory on the disc's tables: the café's items and a health drink added in the order Harry finds
    /// them come out in the order of their keys on the disc (the slots' keys rising), every item kept with its count;
    /// a reload on the disc's magazines moves ammo from the spare into the gun, the two together the same, the gun
    /// never past its magazine.
    #[test]
    fn the_inventory_on_the_discs_tables() {
        use game::items::{Items, inventory};
        let t = tables(test_disc()).unwrap();
        let keys = nums(&t.item_sort_keys);
        let mut record = game::saves::Save::default();
        let mut items = Items::default();
        let found = [(225, 1), (224, 1), (128, 1), (160, 15), (32, 1)];
        for (item, count) in found {
            inventory::add_to(&mut record, &mut items, &keys, item, count);
        }
        let held: Vec<_> = record.items.iter().take_while(|s| s.item != 255).map(|s| (s.item, s.count)).collect();
        assert_eq!(held.len(), found.len());
        assert!(found.iter().all(|f| held.contains(f)));
        let key = |item: u8| keys[item as usize - 32] as u8;
        assert!(held.windows(2).all(|p| key(p[0].0) <= key(p[1].0)), "{held:?}");
        for gun in 32..35u8 {
            let magazine = inventory::magazine(&t.magazines, gun) as i32;
            let (mut loaded, mut spare) = (0, 40);
            inventory::reload(&t.magazines, gun, &mut loaded, &mut spare);
            assert_eq!((loaded + spare, loaded), (40, magazine.min(40)), "attack {gun}");
        }
    }

    #[test]
    fn the_game_reads_the_tables_by_name() {
        let dir = std::env::temp_dir().join(format!("sh-tables-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut t = tables(test_disc()).unwrap();
        write_record(&dir, NAME, &mut t).unwrap();
        let back: Tables = engine::named::read_record(&dir, NAME).unwrap();
        assert_eq!(back, t);
        crate::files::convert(test_disc(), &dir).unwrap();
        crate::files::convert_sources(&dir, Vec::new()).unwrap();
        crate::maps::convert(test_disc(), &dir).unwrap();
        crate::tables3d::convert(test_disc(), &dir).unwrap();
        crate::paper_maps::convert(test_disc(), &dir).unwrap();
        crate::items_text::convert(test_disc(), &dir).unwrap();
        crate::credits::convert(test_disc(), &dir).unwrap();

        let g = game::GameData::read(&dir).unwrap();
        assert_eq!(g.files.len(), 2074);
        assert_eq!((g.files[1980].folder.as_str(), g.files[1980].name.as_str()), ("TIM", "TITLE_E"));
        assert_eq!(g.default_controls[0][0], B(t.default_controls[0].actions[0]));
        assert_eq!(g.sine, nums(&t.sine));
        assert_eq!(g.arc_cos, nums(&t.arc_cos));
        assert_eq!(g.exp2_neg, nums(&t.exp2_neg));
        let pairs: Vec<[u16; 2]> = t.sound_pairs.iter().map(|p| [p.leaving, p.arriving]).collect();
        assert_eq!(g.sound_pairs, pairs);
        assert_eq!(g.pitches, nums(&t.pitches));
        assert_eq!(g.random_pitches, nums(&t.random_pitches));
        let fx = &g.sound_effects[1];
        assert_eq!((fx.tone, fx.bank, fx.program, fx.note, fx.volume_offset), (0, 2, 0, 48, -30));
        assert_eq!(g.base_sound_tasks, [160, 162, 0]);
        assert_eq!(g.song_loads, nums(&t.song_loads));
        assert_eq!(g.song_layer_setups, nums(&t.song_layer_setups));
        assert_eq!(g.ambience_loads, nums(&t.ambience_loads));
        assert_eq!(g.song_layer_limits, t.song_layer_limits);
        assert_eq!(g.song_layers[40], t.song_layers[40].channels);
        assert_eq!((g.audio[86].kind, g.audio[86].file), (0, 1625));
        assert_eq!(g.reverb_depths, t.reverb_depths);
        assert_eq!(g.reverb_settings.len(), 10);
        assert_eq!(g.reverb_settings[1], (1, t.reverb_settings[1].settings.clone()));
        assert_eq!((g.intro_frames, g.intro_after_ending_frames), (2060, 2060));
        assert_eq!(g.mist_colours[255], [0xB0, 0xB5, 0xC2]);
        assert_eq!(g.title.entries[1], b"CONTINUE");
        assert_eq!(g.title.entry_offsets, [29, 50, 32, 39, 33]);
        assert_eq!(g.title.difficulties[2], b"HARD");
        assert_eq!(g.title.new_line, b"\n");
        assert_eq!(g.options.main_entries[1], b"Brightness_Level");
        assert_eq!(g.options.extra_settings.len(), 19);
        assert_eq!(g.options.brightness_level, b"LEVEL_________");
        assert_eq!(g.options.actions[13], b"OPTION");
        assert_eq!(g.arrows.brightness_frames[1], [65, 84, 55, 74, 55, 94]);
        assert_eq!(g.arrows.extra.len(), 16);
        assert_eq!(g.vibration_steps, t.vibration_steps);
        assert_eq!(g.vibration_curves, t.vibration_curves);
        assert_eq!(g.item_sort_keys, nums(&t.item_sort_keys));
        assert_eq!(g.magazines, t.magazines);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The vibration patterns' steps and curves, read from the player's program file, run by the game's rules
    /// (`game::input`) against the translation's values (input/vibration.rs's patterns and curve_step, worked by hand).
    mod vibration {
        use std::sync::Arc;

        use game::World;
        use game::input::{self, hurt, mix_actuators, motor_weapon, rumble_medium, start_pattern, start_pattern_at};

        use super::super::tables;
        use crate::disc::test_disc;

        /// A world on the player's tables whose vibration is on, set up and let run, a frame a step.
        fn running() -> World {
            let t = tables(test_disc()).unwrap();
            let data = game::GameData {
                vibration_steps: t.vibration_steps,
                vibration_curves: t.vibration_curves,
                ..Default::default()
            };
            let mut w = World::new(Arc::new(data));
            w.clock.frames = 1;
            w.options.vibration = 128;
            input::update_vibration(&mut w);
            assert!(w.vibration.held_off);
            w
        }

        fn let_run(mut w: World) -> World {
            start_pattern(&mut w, 1);
            w
        }

        /// The large motor each frame until its runs end.
        fn large_frames(w: &mut World) -> Vec<u8> {
            let mut out = Vec::new();
            loop {
                input::update_vibration(w);
                if w.vibration.runs.is_empty() && w.vibration.large == 0 {
                    return out;
                }
                out.push(w.vibration.large);
            }
        }

        /// The steps as read: the motors' controls, the starts, the second part, the motor steps, the curves (a
        /// byte a point or a bit a point, blended or not), the unused entries, the last curve running on to itself.
        #[test]
        fn steps_and_curves_read() {
            let t = tables(test_disc()).unwrap();
            let s = &t.vibration_steps;
            assert_eq!((s.len(), t.vibration_curves.len()), (48, 120));
            let controls: Vec<_> = s[..5].iter().map(|s| (s.kind, s.control, s.next)).collect();
            assert_eq!(controls, [(3, 2, -1), (3, 3, -1), (3, 1, -1), (3, 0, -1), (3, 4, -1)]);
            assert_eq!((s[5].kind, s[5].only_one, s[5].group, s[5].next), (0, false, 5, 22));
            assert_eq!((s[9].only_one, s[9].group, s[9].next), (true, 9, 23));
            assert_eq!((s[17].group, s[17].next, s[19].group, s[19].next), (12, 46, 19, 29));
            assert_eq!((s[11].kind, s[11].next, s[11].second, s[11].key), (1, 5, 6, 0));
            assert_eq!((s[21].kind, s[21].actuator, s[21].mask, s[21].group, s[21].key), (4, 1, 0xFFFF, 21, -255));
            let c = &s[22];
            assert_eq!((c.kind, c.actuator, c.curve, c.length, c.per_point, c.width, c.blend), (2, 1, 108, 45, 9, 1, false));
            assert!(s[26].blend);
            assert_eq!((s[46].curve, s[46].length, s[46].width, s[46].next), (4, 2880, 0, 47));
            assert_eq!((s[47].curve, s[47].next), (0, 47));
            assert_eq!((s[30].kind, s[30].next, s[30].group), (0, -1, 0));
            assert_eq!(t.vibration_curves[68..78], [160, 160, 140, 70, 60, 50, 40, 30, 20, 10]);
        }

        /// The shared rumble at 160: a byte a point, 48 units a point, 384 long.
        #[test]
        fn rumble_steps_and_curve() {
            let mut w = let_run(running());
            rumble_medium(&mut w);
            let run = &w.vibration.runs[0];
            assert_eq!((run.pattern, run.group, run.strength, run.step), (9, 9, 160, Some(23)));
            let mut expected = Vec::new();
            for (value, frames) in [(100, 10), (50, 10), (75, 9), (25, 10), (87, 9), (37, 10), (62, 10), (12, 9)] {
                expected.extend(std::iter::repeat_n(value, frames));
            }
            assert_eq!(large_frames(&mut w), expected);
            assert!(!w.vibration.small);
        }

        /// A blended curve (pattern 7) at the usual strength.
        #[test]
        fn blended_curve() {
            let mut w = let_run(running());
            start_pattern(&mut w, 7);
            assert_eq!(
                large_frames(&mut w),
                [
                    160, 159, 159, 160, 153, 146, 140, 116, 93, 70, 66, 63, 60, 56, 53, 50, 46, 43, 40, 36, 33, 30, 26,
                    23, 20, 16, 13, 10, 6, 3
                ]
            );
        }

        /// The heartbeat (pattern 12): a bit a point on the small motor, 120 frames.
        #[test]
        fn heartbeat_bits() {
            let mut w = let_run(running());
            start_pattern(&mut w, 12);
            let mut beats = String::new();
            for _ in 0..120 {
                input::update_vibration(&mut w);
                beats.push(if w.vibration.small { '1' } else { '0' });
            }
            assert_eq!(
                beats,
                "000000000000111000000000000000000000000000111111000000000000000000000000000000000000000000000000000000000000000000000000"
            );
            assert!(w.vibration.runs.is_empty());
            // At most one of its group: a second heartbeat while one runs starts nothing.
            start_pattern(&mut w, 12);
            start_pattern(&mut w, 13);
            assert_eq!(w.vibration.runs.len(), 1);
        }

        /// The motors stay still before a pattern lets them run, with vibration off, and while held off (time
        /// stands).
        #[test]
        fn held_off_and_off() {
            let mut w = running();
            w.vibration = Default::default();
            start_pattern(&mut w, 9);
            assert!(w.vibration.runs.is_empty(), "no run before set up");
            input::update_vibration(&mut w);
            start_pattern(&mut w, 9);
            input::update_vibration(&mut w);
            assert_eq!((w.vibration.large, w.vibration.runs[0].step_time), (0, 0));
            start_pattern(&mut w, 1);
            input::update_vibration(&mut w);
            assert_eq!((w.vibration.large, w.vibration.runs[0].step_time), (80, 5));
            w.options.vibration = 0;
            input::update_vibration(&mut w);
            assert_eq!(w.vibration.large, 0);
            w.options.vibration = 128;
            start_pattern(&mut w, 0);
            input::update_vibration(&mut w);
            assert_eq!((w.vibration.large, w.vibration.runs[0].step_time), (0, 10));
            start_pattern(&mut w, 4);
            assert!(w.vibration.runs.is_empty());
        }

        /// A motor pattern sets its motor to its strength for one frame; a motor weapon's walk; Harry hurt.
        #[test]
        fn motor_and_amounts() {
            let mut w = let_run(running());
            start_pattern_at(&mut w, 21, 200);
            input::update_vibration(&mut w);
            assert_eq!((w.vibration.small, w.vibration.large), (false, 200));
            assert_eq!(mix_actuators(&w), (0.0, 200.0 / 255.0));
            input::update_vibration(&mut w);
            assert_eq!(w.vibration.large, 0);
            start_pattern_at(&mut w, 20, 1);
            input::update_vibration(&mut w);
            assert_eq!(mix_actuators(&w), (1.0, 0.0));
            // The rock drill: below 24 frames counted the walk stays, pattern 21 at 32.
            motor_weapon(&mut w, false);
            assert_eq!((w.vibration.motor_frames, w.vibration.runs[0].strength), (1, 32));
            hurt(&mut w, 10 * 4096);
            assert_eq!(w.vibration.runs.iter().find(|r| r.pattern == 10).unwrap().strength, 125);
        }

        /// Pattern 11's second part: a run keyed the same right after it, on pattern 6's steps with its group.
        #[test]
        fn second_part() {
            let mut w = let_run(running());
            start_pattern(&mut w, 11);
            assert_eq!(w.vibration.runs.len(), 2);
            assert_eq!(w.vibration.runs[0].step, Some(5));
            assert_eq!((w.vibration.runs[1].step, w.vibration.runs[1].strength), (Some(6), 128));
        }
    }
}
