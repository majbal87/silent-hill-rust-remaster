// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's health picture on the inventory screen (the facts of the translation's items/screen.rs `draw_health`,
//! Version 2's copy): his portrait with a scan line sweeping down it, faster the more he is hurt; at times (more often
//! the more hurt) a row of it flickering, chosen with the game's random draws; and from where the scan line started, a
//! band in his health's colour fading out over 64 steps. The draws are the game's own random numbers in its order, so
//! the picture's rules run each step whether it is seen or not; the hand-over draws what this step decided (`drawn`).

use crate::World;

/// The scan line's sweep: 164 rows, drawn from row 30 on; the flicker's 134 rows and its 4 steps; the band's 64 steps.
const SWEEP: i32 = 164;
const SCAN_FROM: i16 = 30;
const FLICKER_ROWS: i32 = 134;
const FLICKER_STEPS: i16 = 4;
const BAND_STEPS: i16 = 64;
/// No band.
pub(super) const NO_BAND: i16 = -300;
/// Where the scan line starts as the screen opens.
const FIRST_ROW: i16 = 32;
/// Full health (4.12).
const FULL: i32 = 100 << 12;

/// The rows on the screen (from its centre): the scan line's top is its row less 214; the shade's top its row less
/// 212; the band ends above the shade unless that is above row -214 or the band's top, else at row -52; the band's top
/// no higher than row -182.
const SCAN_TOP: i32 = -214;
const SHADE_TOP: i32 = -212;
const BAND_LOWEST_END: i32 = -52;
const BAND_HIGHEST_TOP: i32 = -182;

/// The health picture's state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HealthPicture {
    /// The scan line's row in its sweep, the band's step (0-63) and the row it starts from (`NO_BAND` none), the
    /// flicker's step (0-3) and row.
    pub scan_row: i16,
    pub band_step: i16,
    pub band_row: i16,
    pub flicker_step: i16,
    pub flicker_row: i16,
    /// What this step drew.
    pub drawn: Drawn,
}

/// What the health picture drew this step: the scan line (its row), the flickering row (its top and row), the band
/// (its first part's top and end, its step).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    pub scan: Option<i32>,
    pub flicker: Option<(i32, i32)>,
    pub band: Option<Band>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Band {
    pub top: i32,
    pub end: i32,
    pub step: i32,
    /// Its colour band: 0 under 39 health, 1 under 65, 2 under 85, 3 the rest.
    pub colour: usize,
}

impl HealthPicture {
    /// As the screen opens: the scan line from row 32, no band, no flicker (the flicker's row kept).
    pub fn open(&mut self) {
        self.scan_row = FIRST_ROW;
        self.band_step = 0;
        self.flicker_step = 0;
        self.band_row = NO_BAND;
    }
}

/// How fast the picture moves: 3 under 10 health, 2 under 50, else 1.
fn speed(health: i32) -> i32 {
    if health < 10 << 12 {
        3
    } else if health < 50 << 12 {
        2
    } else {
        1
    }
}

/// One step of the health picture: the scan line moves on; from row 30 its line is drawn (and starts the band when
/// none is fading); hurt, a random draw may start a row flickering (a second draw chooses the row); the band fades a
/// step (by the speed), gone after 64.
pub(super) fn step(w: &mut World) {
    let health = w.harry.health;
    let speed = speed(health);
    let h = &mut w.inventory.health;
    h.drawn = Drawn::default();
    h.scan_row = super::flow::rem((speed as i16).wrapping_add(h.scan_row) as i32, SWEEP) as i16;
    let row = h.scan_row as i32;
    if h.scan_row >= SCAN_FROM {
        h.drawn.scan = Some(row);
        if h.band_step == 0 {
            h.band_row = (row + SCAN_TOP) as i16;
        }
    }
    if health != FULL {
        let draw = w.random.next_15_bits();
        let h = &mut w.inventory.health;
        // A divisor of 0 (health from -16384 to -8193: never in the inventory) starts no flicker.
        let starts = super::flow::rem(draw, (health >> 13) + 2) == 0 && (health >> 13) + 2 != 0;
        if starts || h.flicker_step != 0 {
            h.flicker_step += 1;
            if h.flicker_step == FLICKER_STEPS {
                h.flicker_step = 0;
            }
            let top = if h.flicker_step == 1 {
                let r = super::flow::rem(w.random.next_15_bits(), FLICKER_ROWS) as i16;
                let h = &mut w.inventory.health;
                h.flicker_row = r;
                r as i32
            } else {
                (h.flicker_row & 0xFF) as i32
            };
            let h = &mut w.inventory.health;
            h.drawn.flicker = Some((top, h.flicker_row as i32));
        }
    }
    let h = &mut w.inventory.health;
    let above = row + SHADE_TOP - 2;
    let end = if above >= SCAN_TOP && above >= h.band_row as i32 - (h.band_step as i32 >> 1) { above } else { BAND_LOWEST_END };
    if h.band_row != NO_BAND {
        let whole = health >> 12;
        let colour = if whole < 39 {
            0
        } else if whole < 65 {
            1
        } else if whole < 85 {
            2
        } else {
            3
        };
        let top = (h.band_row as i32 - (h.band_step as i32 >> 1)).max(BAND_HIGHEST_TOP);
        h.drawn.band = Some(Band { top, end, step: h.band_step as i32, colour });
    }
    h.band_step = (speed + h.band_step as i32) as i16;
    if h.band_step >= BAND_STEPS {
        h.band_step = 0;
        h.band_row = NO_BAND;
    }
}
