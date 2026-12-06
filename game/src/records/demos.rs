// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The attract mode's demos (the facts of the original's attract mode; Version 1 the same:
//! reference/v1/native/src/input/demo.rs:13-62). A demo is two records `files/<FOLDER-NAME>`, each made once from the
//! file of the player's disc the game reads (the game's own record name for a file by number): its start (the options
//! and the save as the game's own types, its length in steps and its random seed) and its play, one recorded frame a
//! step. Which demos there are, and in what turn, is the game's own list (`GameData::demos`).

use engine::named::{Field, Named, Record, Visitor};

use crate::Options;
use crate::play::Save;

/// A demo's state as it starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DemoStart {
    /// The options the demo plays with (the player's are kept aside while it plays).
    pub options: Options,
    /// The save the demo plays from.
    pub save: Save,
    /// The demo's length in steps: it ends once its step count reaches this.
    pub length: u32,
    /// The random seed the demo starts from.
    pub random_seed: u16,
}

impl Named for DemoStart {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.options.visit_field("options", v);
        // The save by its own names (`saves::record`).
        self.save.visit_field("save", v);
        self.length.visit_field("length", v);
        self.random_seed.visit_field("random_seed", v);
    }
}

impl Record for DemoStart {
    const KIND: &'static str = "files";
}

/// One recorded frame of a demo: the controller as it was read that step, the game state it was recorded in, the
/// step's length in frames and the random seed the step starts from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DemoFrame {
    /// A controller was connected (none: nothing held).
    pub connected: bool,
    /// The buttons down (the controller's 16, the game's own bits).
    pub buttons: u32,
    /// The sticks were read (an analog controller).
    pub analog: bool,
    /// The sticks from the middle, in the 128ths of their travel the game reads: right and down positive.
    pub left_x: i8,
    pub left_y: i8,
    pub right_x: i8,
    pub right_y: i8,
    /// The game state the frame was recorded in (its number among the game's states): a frame met in another is
    /// dropped.
    pub game_state: i32,
    /// The step's length in frames.
    pub frames: u8,
    /// The random seed the step starts from.
    pub random_seed: u32,
}

impl Named for DemoFrame {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.connected.visit_field("connected", v);
        self.buttons.visit_field("buttons", v);
        self.analog.visit_field("analog", v);
        self.left_x.visit_field("left_x", v);
        self.left_y.visit_field("left_y", v);
        self.right_x.visit_field("right_x", v);
        self.right_y.visit_field("right_y", v);
        self.game_state.visit_field("game_state", v);
        self.frames.visit_field("frames", v);
        self.random_seed.visit_field("random_seed", v);
    }
}

/// A demo's play: its recorded frames, one a step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DemoPlay {
    pub frames: Vec<DemoFrame>,
}

impl Named for DemoPlay {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.frames.visit_field("frames", v);
    }
}

impl Record for DemoPlay {
    const KIND: &'static str = "files";
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A demo's start written and read back the same, its story flags as many as written.
    #[test]
    fn read_back() {
        let dir = std::env::temp_dir().join(format!("sh-demos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut start = DemoStart { length: 900, random_seed: 0x1234, ..Default::default() };
        start.options.brightness = 3;
        start.options.controls[2] = engine::controller::Buttons::SOUTH;
        start.save.map = 1;
        start.save.story_flags = vec![false, true, true];
        start.save.harry.heading = -1024;
        start.save.difficulty = -1;
        engine::named::write_record(&dir, "MISC-DEMO0009", &mut start).unwrap();
        let back: DemoStart = engine::named::read_record(&dir, "MISC-DEMO0009").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(back, start);
    }

    /// A demo's play written and read back the same, frame by frame.
    #[test]
    fn a_play_reads_back() {
        let dir = std::env::temp_dir().join(format!("sh-demo-play-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let frame = DemoFrame {
            connected: true,
            buttons: 0x4010,
            analog: true,
            left_y: -128,
            right_x: 127,
            game_state: 11,
            frames: 2,
            random_seed: 0xDEAD_BEEF,
            ..Default::default()
        };
        let mut play = DemoPlay { frames: vec![frame, DemoFrame::default(), frame] };
        engine::named::write_record(&dir, "MISC-PLAY0009", &mut play).unwrap();
        let back: DemoPlay = engine::named::read_record(&dir, "MISC-PLAY0009").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(back, play);
    }
}
