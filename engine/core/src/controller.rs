// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The controller as the game is handed it: one `PadFrame` per controller each game frame, the player's first, as many
//! as are connected (no count of ports). A frame holds the buttons down, the two sticks and whether the sticks are
//! read. The platform (Part 5) reads every pad and the keyboard just before the due game frames run and turns each
//! into a `PadFrame`; the game's own rules (held, pressed, repeats, the dead zone, merged directions) stay in the game.
//!
//! `Buttons` is the game's own button word, bit for bit: the 16 buttons in the order the game's controls tables hold
//! them, then each stick's four directions, then the game's four directions. `HOME` and `TOUCH_PAD` are ours, above
//! the game's bits: the game masks the home button off, and reads the touch pad's press as a button of its own (the
//! owner's Controller Config, Nov 26: it can be given Item, Map or Pause). Keeping the game's bits keeps its tables (the default controls, the demos' controls)
//! the same numbers the game stored.
//!
//! Fixed numbers here, who decided them:
//! - The bit of each button: the game's own word (its controls tables and its pad rules). Kept.
//! - A trigger held as L2 or R2 from 75% of its pull, let go at 65% and under: the feel the owner plays (Version 1
//!   read the triggers that way). Kept as an engine setting, `TriggerFeel`.
//! - The sticks from -1 to 1: ours, in floating point (the game's own dead zone is a rule of the game, not here).

use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign};

/// A set of buttons: the game's button word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Buttons(pub u32);

impl Buttons {
    pub const NONE: Buttons = Buttons(0);

    // The controller's 16 buttons, in the game's order.
    pub const SELECT: Buttons = Buttons(1 << 0);
    /// The left stick pushed in, and the right.
    pub const L3: Buttons = Buttons(1 << 1);
    pub const R3: Buttons = Buttons(1 << 2);
    pub const START: Buttons = Buttons(1 << 3);
    /// The direction pad.
    pub const UP: Buttons = Buttons(1 << 4);
    pub const RIGHT: Buttons = Buttons(1 << 5);
    pub const DOWN: Buttons = Buttons(1 << 6);
    pub const LEFT: Buttons = Buttons(1 << 7);
    /// The shoulders: L2 and R2 the triggers, L1 and R1 the bumpers.
    pub const L2: Buttons = Buttons(1 << 8);
    pub const R2: Buttons = Buttons(1 << 9);
    pub const L1: Buttons = Buttons(1 << 10);
    pub const R1: Buttons = Buttons(1 << 11);
    /// The four face buttons by where they sit.
    pub const NORTH: Buttons = Buttons(1 << 12);
    pub const EAST: Buttons = Buttons(1 << 13);
    pub const SOUTH: Buttons = Buttons(1 << 14);
    pub const WEST: Buttons = Buttons(1 << 15);

    /// The left stick's directions (the game sets them from the stick's value).
    pub const LEFT_STICK_UP: Buttons = Buttons(1 << 16);
    pub const LEFT_STICK_RIGHT: Buttons = Buttons(1 << 17);
    pub const LEFT_STICK_DOWN: Buttons = Buttons(1 << 18);
    pub const LEFT_STICK_LEFT: Buttons = Buttons(1 << 19);
    /// The right stick's directions.
    pub const RIGHT_STICK_UP: Buttons = Buttons(1 << 20);
    pub const RIGHT_STICK_RIGHT: Buttons = Buttons(1 << 21);
    pub const RIGHT_STICK_DOWN: Buttons = Buttons(1 << 22);
    pub const RIGHT_STICK_LEFT: Buttons = Buttons(1 << 23);

    /// The game's four directions: the direction pad's and the left stick's together.
    pub const MOVE_UP: Buttons = Buttons(1 << 24);
    pub const MOVE_RIGHT: Buttons = Buttons(1 << 25);
    pub const MOVE_DOWN: Buttons = Buttons(1 << 26);
    pub const MOVE_LEFT: Buttons = Buttons(1 << 27);

    /// The controller's home button: ours (the game never reads it), above the game's bits.
    pub const HOME: Buttons = Buttons(1 << 28);

    /// The touch pad pressed (a DualSense's): ours, above the game's bits. The game reads it as a button of its own,
    /// which its controls tables can give an action (the owner's Controller Config).
    pub const TOUCH_PAD: Buttons = Buttons(1 << 29);

    /// No button in the set.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Any of `other`'s buttons in the set.
    pub const fn any(self, other: Buttons) -> bool {
        self.0 & other.0 != 0
    }

    /// Every one of `other`'s buttons in the set (true for none).
    pub const fn contains(self, other: Buttons) -> bool {
        self.0 & other.0 == other.0
    }

    /// The set with `other`'s buttons taken out.
    pub const fn without(self, other: Buttons) -> Buttons {
        Buttons(self.0 & !other.0)
    }
}

impl BitOr for Buttons {
    type Output = Buttons;
    fn bitor(self, other: Buttons) -> Buttons {
        Buttons(self.0 | other.0)
    }
}

impl BitOrAssign for Buttons {
    fn bitor_assign(&mut self, other: Buttons) {
        self.0 |= other.0;
    }
}

impl BitAnd for Buttons {
    type Output = Buttons;
    fn bitand(self, other: Buttons) -> Buttons {
        Buttons(self.0 & other.0)
    }
}

impl BitAndAssign for Buttons {
    fn bitand_assign(&mut self, other: Buttons) {
        self.0 &= other.0;
    }
}

/// A stick's position: x from -1 (left) to 1 (right), y from -1 (up) to 1 (down), 0 in the middle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stick {
    pub x: f32,
    pub y: f32,
}

/// One controller's reading for a game frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PadFrame {
    /// The buttons down (the controller's own; the game works out the directions).
    pub buttons: Buttons,
    /// The sticks are read: every modern controller has them. A controller without sticks leaves this false and the
    /// game reads only its buttons.
    pub analog: bool,
    pub left: Stick,
    pub right: Stick,
}

/// When a trigger's pull counts as its button (L2, R2) held: from `press` on, let go at `release` and under, unchanged
/// in between, so a trigger resting near one point never flickers. Pulls from 0 (let go) to 1 (full).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TriggerFeel {
    pub press: f32,
    pub release: f32,
}

impl TriggerFeel {
    /// The feel the owner plays: pressed at 75%, let go at 65%.
    pub const OWNER: TriggerFeel = TriggerFeel { press: 0.75, release: 0.65 };

    /// The trigger's button held at `pull`, given whether it was held at the reading before.
    pub fn held(self, pull: f32, was_held: bool) -> bool {
        if pull >= self.press {
            true
        } else if pull <= self.release {
            false
        } else {
            was_held
        }
    }
}

impl Default for TriggerFeel {
    fn default() -> TriggerFeel {
        TriggerFeel::OWNER
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Buttons; 30] = [
        Buttons::SELECT,
        Buttons::L3,
        Buttons::R3,
        Buttons::START,
        Buttons::UP,
        Buttons::RIGHT,
        Buttons::DOWN,
        Buttons::LEFT,
        Buttons::L2,
        Buttons::R2,
        Buttons::L1,
        Buttons::R1,
        Buttons::NORTH,
        Buttons::EAST,
        Buttons::SOUTH,
        Buttons::WEST,
        Buttons::LEFT_STICK_UP,
        Buttons::LEFT_STICK_RIGHT,
        Buttons::LEFT_STICK_DOWN,
        Buttons::LEFT_STICK_LEFT,
        Buttons::RIGHT_STICK_UP,
        Buttons::RIGHT_STICK_RIGHT,
        Buttons::RIGHT_STICK_DOWN,
        Buttons::RIGHT_STICK_LEFT,
        Buttons::MOVE_UP,
        Buttons::MOVE_RIGHT,
        Buttons::MOVE_DOWN,
        Buttons::MOVE_LEFT,
        Buttons::HOME,
        Buttons::TOUCH_PAD,
    ];

    /// Each button is one bit of its own, in the game's order.
    #[test]
    fn one_bit_each_in_the_games_order() {
        for (i, b) in ALL.iter().enumerate() {
            assert_eq!(b.0, 1 << i, "button {i}");
        }
    }

    /// The game's controls tables' numbers read as our buttons unchanged: enter (the bottom face button and start),
    /// cancel (the other three face buttons).
    #[test]
    fn the_games_table_numbers() {
        assert_eq!(Buttons::SOUTH | Buttons::START, Buttons(16392));
        assert_eq!(Buttons::WEST | Buttons::EAST | Buttons::NORTH, Buttons(45056));
        // The 16 buttons fill the low half, which `HOME` and `TOUCH_PAD` stay out of.
        let sixteen = ALL[..16].iter().fold(Buttons::NONE, |all, &b| all | b);
        assert_eq!(sixteen, Buttons(0xFFFF));
        assert!(!sixteen.any(Buttons::HOME | Buttons::TOUCH_PAD));
    }

    /// The game's directions sit where its rules move them from: the direction pad's 20 bits up, the left stick's 8.
    #[test]
    fn directions_line_up() {
        let pad = [Buttons::UP, Buttons::RIGHT, Buttons::DOWN, Buttons::LEFT];
        let stick = [Buttons::LEFT_STICK_UP, Buttons::LEFT_STICK_RIGHT, Buttons::LEFT_STICK_DOWN, Buttons::LEFT_STICK_LEFT];
        let moves = [Buttons::MOVE_UP, Buttons::MOVE_RIGHT, Buttons::MOVE_DOWN, Buttons::MOVE_LEFT];
        for i in 0..4 {
            assert_eq!(pad[i].0 << 20, moves[i].0);
            assert_eq!(stick[i].0 << 8, moves[i].0);
        }
    }

    #[test]
    fn sets() {
        let b = Buttons::SOUTH | Buttons::L1;
        assert!(b.any(Buttons::L1 | Buttons::R1));
        assert!(!b.any(Buttons::R1));
        assert!(b.contains(Buttons::SOUTH | Buttons::L1));
        assert!(!b.contains(Buttons::SOUTH | Buttons::R1));
        assert!(b.contains(Buttons::NONE));
        assert_eq!(b.without(Buttons::L1), Buttons::SOUTH);
        assert!(b.without(b).is_empty());
        assert!(Buttons::default().is_empty());
        assert_eq!(b & Buttons::L1, Buttons::L1);
        let mut c = Buttons::NONE;
        c |= Buttons::START;
        c &= Buttons::START | Buttons::SELECT;
        assert_eq!(c, Buttons::START);
    }

    #[test]
    fn an_empty_frame() {
        let f = PadFrame::default();
        assert_eq!((f.buttons, f.analog, f.left, f.right), (Buttons::NONE, false, Stick::default(), Stick::default()));
        assert_eq!(Stick::default(), Stick { x: 0.0, y: 0.0 });
    }

    /// Pressed from 75%, let go at 65% and under, unchanged in between.
    #[test]
    fn trigger_feel() {
        let feel = TriggerFeel::default();
        assert_eq!(feel, TriggerFeel { press: 0.75, release: 0.65 });
        let mut held = false;
        let mut seen = Vec::new();
        for pull in [0.0, 0.7, 0.74, 0.75, 0.7, 0.66, 0.65, 0.7, 1.0, 0.0] {
            held = feel.held(pull, held);
            seen.push(held);
        }
        assert_eq!(seen, [false, false, false, true, true, true, false, false, true, false]);
    }
}
