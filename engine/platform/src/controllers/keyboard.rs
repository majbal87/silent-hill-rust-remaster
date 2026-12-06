// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The keyboard as a controller: the fallback when none is connected, and extra keys for the player's when one is. The
//! keys are where they sit on the keyboard (winit's physical key codes), so the map holds on any keyboard layout.
//!
//! The default map (Version 1's, so the owner's hands already know it):
//!
//! | Key | Button |
//! |---|---|
//! | Arrow keys | the direction pad (UP, DOWN, LEFT, RIGHT) |
//! | Z | SOUTH (the bottom face button) |
//! | X | EAST |
//! | A | WEST |
//! | S | NORTH |
//! | Return | START |
//! | Right Shift, Backspace | SELECT |
//! | Q | L1 |
//! | W | R1 |
//! | 1 | L2 |
//! | 2 | R2 |
//!
//! The keyboard has no sticks: its frame says so (`analog` false), and the game reads its buttons alone.

use engine::controller::{Buttons, PadFrame};
use winit::keyboard::KeyCode;

/// The default keys, each with its button.
pub const KEY_MAP: [(KeyCode, Buttons); 15] = [
    (KeyCode::ArrowUp, Buttons::UP),
    (KeyCode::ArrowDown, Buttons::DOWN),
    (KeyCode::ArrowLeft, Buttons::LEFT),
    (KeyCode::ArrowRight, Buttons::RIGHT),
    (KeyCode::KeyZ, Buttons::SOUTH),
    (KeyCode::KeyX, Buttons::EAST),
    (KeyCode::KeyA, Buttons::WEST),
    (KeyCode::KeyS, Buttons::NORTH),
    (KeyCode::Enter, Buttons::START),
    (KeyCode::ShiftRight, Buttons::SELECT),
    (KeyCode::Backspace, Buttons::SELECT),
    (KeyCode::KeyQ, Buttons::L1),
    (KeyCode::KeyW, Buttons::R1),
    (KeyCode::Digit1, Buttons::L2),
    (KeyCode::Digit2, Buttons::R2),
];

/// The button `key` stands for in the default map.
pub fn button_of(key: KeyCode) -> Option<Buttons> {
    KEY_MAP.iter().find(|(k, _)| *k == key).map(|&(_, b)| b)
}

/// A change on the keyboard, as the window sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyChange {
    Down(KeyCode),
    Up(KeyCode),
    /// The window lost the keyboard (another app came to the front): every key counts as let go.
    AllUp,
}

/// The keys held now and the time of the last change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keyboard {
    /// The mapped keys held (two keys for one button each count, so letting one go keeps the button).
    down: Vec<KeyCode>,
    /// When the last mapped key changed (the caller's clock).
    changed_at: Option<f64>,
}

impl Keyboard {
    /// A change at time `at`; keys outside the map are ignored, and a key held down again (the system's repeat) is
    /// the same key held.
    pub fn change(&mut self, change: KeyChange, at: f64) {
        match change {
            KeyChange::Down(key) if button_of(key).is_some() => {
                if !self.down.contains(&key) {
                    self.down.push(key);
                    self.changed_at = Some(at);
                }
            }
            KeyChange::Up(key) => {
                if let Some(i) = self.down.iter().position(|&k| k == key) {
                    self.down.remove(i);
                    self.changed_at = Some(at);
                }
            }
            KeyChange::AllUp => {
                if !self.down.is_empty() {
                    self.down.clear();
                    self.changed_at = Some(at);
                }
            }
            KeyChange::Down(_) => {}
        }
    }

    /// The buttons held.
    pub fn buttons(&self) -> Buttons {
        self.down.iter().filter_map(|&k| button_of(k)).fold(Buttons::NONE, |all, b| all | b)
    }

    /// The keyboard's frame: its buttons, no sticks.
    pub fn frame(&self) -> PadFrame {
        PadFrame { buttons: self.buttons(), analog: false, ..PadFrame::default() }
    }

    /// When a mapped key last changed.
    pub fn changed_at(&self) -> Option<f64> {
        self.changed_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each key of the default map, and only those, presses its button.
    #[test]
    fn the_default_map() {
        let expected = [
            (KeyCode::ArrowUp, Buttons::UP),
            (KeyCode::ArrowDown, Buttons::DOWN),
            (KeyCode::ArrowLeft, Buttons::LEFT),
            (KeyCode::ArrowRight, Buttons::RIGHT),
            (KeyCode::KeyZ, Buttons::SOUTH),
            (KeyCode::KeyX, Buttons::EAST),
            (KeyCode::KeyA, Buttons::WEST),
            (KeyCode::KeyS, Buttons::NORTH),
            (KeyCode::Enter, Buttons::START),
            (KeyCode::ShiftRight, Buttons::SELECT),
            (KeyCode::Backspace, Buttons::SELECT),
            (KeyCode::KeyQ, Buttons::L1),
            (KeyCode::KeyW, Buttons::R1),
            (KeyCode::Digit1, Buttons::L2),
            (KeyCode::Digit2, Buttons::R2),
        ];
        for (key, button) in expected {
            let mut k = Keyboard::default();
            k.change(KeyChange::Down(key), 1.0);
            assert_eq!(k.frame(), PadFrame { buttons: button, analog: false, ..PadFrame::default() }, "{key:?}");
        }
        // Every one of the game's 16 buttons but the sticks pushed in has a key.
        let all = KEY_MAP.iter().fold(Buttons::NONE, |a, &(_, b)| a | b);
        assert_eq!(all, Buttons(0xFFFF).without(Buttons::L3 | Buttons::R3));
        // Keys outside the map do nothing.
        let mut k = Keyboard::default();
        for key in [KeyCode::KeyP, KeyCode::Escape, KeyCode::Space, KeyCode::F1] {
            k.change(KeyChange::Down(key), 1.0);
        }
        assert!(k.buttons().is_empty());
        assert_eq!(k.changed_at(), None);
    }

    /// Held until let go; two keys for one button keep it until both are up; repeats change nothing; focus lost lets
    /// every key go.
    #[test]
    fn held_and_let_go() {
        let mut k = Keyboard::default();
        k.change(KeyChange::Down(KeyCode::KeyZ), 1.0);
        k.change(KeyChange::Down(KeyCode::ArrowUp), 2.0);
        k.change(KeyChange::Down(KeyCode::KeyZ), 3.0);
        assert_eq!(k.buttons(), Buttons::SOUTH | Buttons::UP);
        assert_eq!(k.changed_at(), Some(2.0));
        k.change(KeyChange::Up(KeyCode::KeyZ), 4.0);
        assert_eq!(k.buttons(), Buttons::UP);
        k.change(KeyChange::Down(KeyCode::ShiftRight), 5.0);
        k.change(KeyChange::Down(KeyCode::Backspace), 6.0);
        k.change(KeyChange::Up(KeyCode::ShiftRight), 7.0);
        assert_eq!(k.buttons(), Buttons::UP | Buttons::SELECT);
        k.change(KeyChange::AllUp, 8.0);
        assert!(k.buttons().is_empty());
        assert_eq!(k.changed_at(), Some(8.0));
        // Let go of a key never held: nothing changes.
        k.change(KeyChange::Up(KeyCode::KeyX), 9.0);
        assert_eq!(k.changed_at(), Some(8.0));
    }
}
