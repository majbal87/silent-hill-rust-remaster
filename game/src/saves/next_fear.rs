// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Next Fear: a new game from a finished save (the facts of the translation's screens/results.rs `prepare_next_fear`).
//! The results screen makes the save over, one difficulty harder, with what carries on: the games and endings cleared,
//! the ending seen, the gasoline, the rooms the endings open, the hyper blaster's beam colour by the rank. Nothing else
//! is special about it: it is a save whose map is the café and whose story flags are almost none.

use crate::World;
use crate::screens::results::Results;

/// The map a Next Fear game starts in (the café).
const CAFE: i32 = 1;

/// The ending's byte in the new save: the UFO ending's bit moved up three, the results seen; the mark of a perfect rank.
const UFO: i32 = 16;
const RESULTS_SEEN: i32 = 64;
const PERFECT_RANK: i8 = 32;

/// The story flags: the gasoline used on the chainsaw and the rock drill, the gasoline tank, the katana's room, the
/// channeling stone's.
pub const CHAINSAW_FUEL: i32 = 61;
pub const ROCK_DRILL_FUEL: i32 = 183;
const GASOLINE_TANK: i32 = 62;
const KATANA_ROOM: i32 = 57;
const CHANNELING_STONE: i32 = 58;

/// The extras unlocked: by a good ending (bits 0, 1) and a bad one (bits 2, 3); the best ending's bit 0.
pub const GOOD_ENDINGS: u8 = 0x3;
pub const BAD_ENDINGS: u8 = 0xC;
pub const BEST_ENDING: u8 = 1;

/// The hyper blaster's beam colour by the rank (kept with the special items' count): from 80, and at 100.
const FIRST_BEAM: u8 = 8;
const SECOND_BEAM: u8 = 16;
const RANK_FOR_BEAM: i8 = 80;
const PERFECT: i8 = 100;

/// Both kinds of ending reached.
pub fn both_kinds_reached(extras: u8) -> bool {
    extras & GOOD_ENDINGS != 0 && extras & BAD_ENDINGS != 0
}

/// The save, made new a moment before, becomes a Next Fear game from `r`, the statistics taken from the finished one.
pub fn prepare(w: &mut World, r: &Results) {
    let save = &mut w.save;
    save.location = r.end_location;
    save.stats.games_cleared = r.games_cleared;
    save.stats.endings_cleared = r.endings_cleared;
    save.stats.ending_reached = ((r.ending as i32 & UFO) * 8 + RESULTS_SEEN) as i8;
    save.next_fear = true;
    save.map = CAFE;
    if r.chainsaw_fuelled {
        save.set_story_flag(CHAINSAW_FUEL);
    }
    if r.rock_drill_fuelled {
        save.set_story_flag(ROCK_DRILL_FUEL);
    }
    save.set_story_flag(GASOLINE_TANK);
    let extras = w.options.extras_unlocked;
    if both_kinds_reached(extras) {
        save.set_story_flag(KATANA_ROOM);
    }
    if extras & BEST_ENDING != 0 {
        save.set_story_flag(CHANNELING_STONE);
    }
    if r.rank >= RANK_FOR_BEAM {
        save.special_items = FIRST_BEAM;
        if r.rank == PERFECT {
            save.stats.ending_reached |= PERFECT_RANK;
            save.special_items = SECOND_BEAM;
        }
    }
}
