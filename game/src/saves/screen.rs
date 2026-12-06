// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The save and load screens' own state from frame to frame (their steps are screens/saves/), kept with the save list
//! (`SaveList::screen`), and the screens' picture asked for.

use engine::Services;

use crate::World;

/// The save screen's picture (SAVELOAD), by its file's number.
const PICTURE_FILE: i32 = 1939;

/// The work a message is shown for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Task {
    #[default]
    None,
    Saving,
    Loading,
}

/// How the work ended (the game's results past the card's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    Working,
    Done,
    /// A save not written.
    Failed,
    /// A load of a save that is not there, or of bytes that are not a save.
    NothingSaved,
    Damaged,
}

/// The screens' own state from frame to frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveScreen {
    /// The screen's picture: its request in the file queue.
    pub picture: Option<u32>,
    /// "New save" chosen (saving); else the save list's chosen save.
    pub new_save: bool,
    /// The first row shown.
    pub top: usize,
    /// The step the last frame ended in (the flash starts as a save comes back to choosing).
    pub last_step: i32,
    /// The flash's frame over the row just saved (0 none, 1 to 40), a save made on this visit, and its write failed (the
    /// notice stays until a button is pressed).
    pub flash: u8,
    pub saved: bool,
    pub failed: bool,
    /// The question: a save chosen to write over, yes chosen.
    pub overwrite: bool,
    pub yes: bool,
    /// The message: the work it is for, how the work ended, the frames it stays.
    pub task: Task,
    pub outcome: Outcome,
    pub message_time: i32,
    /// The details at the foot are shown this frame (no message, no question).
    pub details: bool,
    /// The last load failed; the screen last shown was the save screen.
    pub load_failed: bool,
    pub in_save_screen: bool,
    /// The save being written: its number and bytes, until the step it is seen written.
    pub writing: Option<(u32, Vec<u8>)>,
}

/// The save screen's picture asked for from the file queue (the KCET logo's autoload, the title's load and continue,
/// the save menu): its request kept for the screen.
pub(crate) fn load_picture(w: &mut World, s: &mut Services<'_>) {
    let name = w.data.record_name(PICTURE_FILE);
    w.save_list.screen.picture = Some(w.files.request_picture(s.loads, &name));
}
