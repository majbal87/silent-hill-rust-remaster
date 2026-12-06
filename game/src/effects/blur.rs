// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The motion blur (decisions READBACK, BLURAT): the whole picture last shown drawn again behind everything the step
//! draws, in the game's own colour for it: 127 of 128 on every `every`-th real frame (a darkening), else 128, the
//! picture as it is. The game asks for it once a step (`scene::Blur`); the renderer keeps the picture and draws it by
//! the rule every write of the game's colours follows, so a held picture goes to black between places as the
//! original's does.
//!
//! Facts: Version 1's gfx/display.rs:406-441 (the blur: every part of the screen drawn from the same place of the
//! last picture, in colour 127 when the count of real frames divides by `vblanks`, else 128), :412 (its link, behind
//! the world).

/// The game's colour for the held picture: as it is, and on a darkening frame.
pub const AS_IT_IS: u8 = 128;
pub const DARKER: u8 = 127;

/// The colour the held picture is drawn in on real frame `frame` (the count of real frames run): darker on every
/// `every`-th.
pub fn level(frame: u64, every: i32) -> u8 {
    if every > 0 && frame % every as u64 == 0 { DARKER } else { AS_IT_IS }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn darker_by_frame() {
        // Every second frame (the loading screen's): darker on the even frames, as it is on the odd.
        assert_eq!([0, 1, 2, 3, 4].map(|f| level(f, 2)), [DARKER, AS_IT_IS, DARKER, AS_IT_IS, DARKER]);
        // Every frame (a room change's): always darker.
        assert_eq!([0, 1, 7].map(|f| level(f, 1)), [DARKER; 3]);
    }
}
