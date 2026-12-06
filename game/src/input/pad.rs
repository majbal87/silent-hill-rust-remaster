// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The pad rules (U5): each controller frame the app read turned into the game's buttons. Held: the controller's 16
//! buttons and the touch pad's press (ours: a button of its own the controls can be given), a stick's direction once
//! it is pushed past the dead zone (read from the stick's value, only from an analog controller), and the game's four
//! directions, the D-pad's and the left stick's together with opposite ones dropped;
//! pressed and released against the frame before; repeated: held unchanged for 30 frames, a repeat, then one every 3;
//! the menus' repeats with opposite directions dropped and left and right dropped while up or down repeats.

use engine::controller::{Buttons, PadFrame, Stick};

use super::Pad;
use crate::World;

/// The controller's own 16 buttons and the touch pad's press (the owner's Controller Config), the only ones the game
/// reads from a frame.
pub(super) const GAME_BUTTONS: Buttons = Buttons(
    Buttons::SOUTH.0
        | Buttons::EAST.0
        | Buttons::WEST.0
        | Buttons::NORTH.0
        | Buttons::L1.0
        | Buttons::R1.0
        | Buttons::L2.0
        | Buttons::R2.0
        | Buttons::L3.0
        | Buttons::R3.0
        | Buttons::SELECT.0
        | Buttons::START.0
        | Buttons::UP.0
        | Buttons::DOWN.0
        | Buttons::LEFT.0
        | Buttons::RIGHT.0
        | Buttons::TOUCH_PAD.0,
);

/// How far a stick must be pushed from the middle to count as a direction: half its travel (the game's 64 of its 128
/// a side). Up and left count past it, down and right from it on.
const DEAD_ZONE: f32 = 0.5;

/// Frames a button is held unchanged before it repeats, and the frames between repeats after that.
const REPEAT_AFTER: i32 = 30;
const REPEAT_EVERY: i32 = 3;

/// Each direction of a stick: its up, down, left and right buttons.
struct StickButtons {
    up: Buttons,
    down: Buttons,
    left: Buttons,
    right: Buttons,
}

const LEFT_STICK: StickButtons = StickButtons {
    up: Buttons::LEFT_STICK_UP,
    down: Buttons::LEFT_STICK_DOWN,
    left: Buttons::LEFT_STICK_LEFT,
    right: Buttons::LEFT_STICK_RIGHT,
};

const RIGHT_STICK: StickButtons = StickButtons {
    up: Buttons::RIGHT_STICK_UP,
    down: Buttons::RIGHT_STICK_DOWN,
    left: Buttons::RIGHT_STICK_LEFT,
    right: Buttons::RIGHT_STICK_RIGHT,
};

/// The controllers' frames this frame: the player's first, and every controller connected (the player's first kept
/// with no controller, holding nothing).
pub(super) fn read(w: &mut World, pads: &[PadFrame]) {
    let frames = w.clock.frames;
    w.input.pads.resize_with(pads.len().max(1), Pad::default);
    for (i, pad) in w.input.pads.iter_mut().enumerate() {
        update(pad, pads.get(i), frames);
    }
}

/// One controller's buttons from its frame (none: nothing held), `frames` frames after the last.
fn update(pad: &mut Pad, frame: Option<&PadFrame>, frames: i32) {
    let before = pad.held;
    let (mut held, analog, left, right) = match frame {
        Some(f) => (f.buttons & GAME_BUTTONS, f.analog, f.left, f.right),
        None => (Buttons::NONE, false, Stick::default(), Stick::default()),
    };
    // The sticks, from an analog controller only.
    if analog {
        held |= directions(left, &LEFT_STICK) | directions(right, &RIGHT_STICK);
        pad.left = left;
        pad.right = right;
    } else {
        pad.left = Stick::default();
        pad.right = Stick::default();
    }
    // The game's directions: the D-pad's and the left stick's, opposite ones dropped.
    let mut moves = Buttons::NONE;
    for (dpad, stick, to) in [
        (Buttons::UP, Buttons::LEFT_STICK_UP, Buttons::MOVE_UP),
        (Buttons::RIGHT, Buttons::LEFT_STICK_RIGHT, Buttons::MOVE_RIGHT),
        (Buttons::DOWN, Buttons::LEFT_STICK_DOWN, Buttons::MOVE_DOWN),
        (Buttons::LEFT, Buttons::LEFT_STICK_LEFT, Buttons::MOVE_LEFT),
    ] {
        if held.any(dpad | stick) {
            moves |= to;
        }
    }
    held |= moves;
    held = without_opposites(held);
    pad.held = held;
    pad.pressed = held.without(before);
    pad.released = before.without(held);
    let mut time = pad.repeat_timer;
    if held != before {
        time = 0;
    } else {
        time = time.wrapping_add(frames);
    }
    if time >= REPEAT_AFTER {
        pad.repeated = held;
        time = REPEAT_AFTER - REPEAT_EVERY;
    } else {
        pad.repeated = pad.pressed;
    }
    pad.repeat_timer = time;
    let mut menu = without_opposites(pad.repeated);
    if menu.any(Buttons::MOVE_UP | Buttons::MOVE_DOWN) {
        menu = menu.without(Buttons::MOVE_RIGHT | Buttons::MOVE_LEFT);
    }
    pad.menu_repeated = menu;
}

/// The game's directions with both of an opposite pair dropped (up and down, right and left).
fn without_opposites(mut b: Buttons) -> Buttons {
    for pair in [Buttons::MOVE_UP | Buttons::MOVE_DOWN, Buttons::MOVE_RIGHT | Buttons::MOVE_LEFT] {
        if b.contains(pair) {
            b = b.without(pair);
        }
    }
    b
}

/// A stick's directions held: up or left once pushed past the dead zone, down or right from it on.
fn directions(stick: Stick, to: &StickButtons) -> Buttons {
    let mut held = Buttons::NONE;
    for (value, negative, positive) in [(stick.y, to.up, to.down), (stick.x, to.left, to.right)] {
        if value < -DEAD_ZONE {
            held |= negative;
        } else if value >= DEAD_ZONE {
            held |= positive;
        }
    }
    held
}

/// SELECT pressed this frame on the second controller, when one is connected.
pub(super) fn press_select_on_second(w: &mut World) {
    if let Some(pad) = w.input.pads.get_mut(1) {
        pad.pressed |= Buttons::SELECT;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(buttons: Buttons) -> PadFrame {
        PadFrame { buttons, analog: true, ..PadFrame::default() }
    }

    fn stick(x: f32, y: f32) -> PadFrame {
        PadFrame { left: Stick { x, y }, analog: true, ..PadFrame::default() }
    }

    fn step(w: &mut World, pads: &[PadFrame]) -> Pad {
        read(w, pads);
        w.input.pads[0].clone()
    }

    fn world() -> World {
        let mut w = World::default();
        w.clock.frames = 1;
        w
    }

    /// A button held: pressed and repeated on its first frame, then repeated after 30 frames, then every 3.
    #[test]
    fn repeat_after_30_then_every_3() {
        let mut w = world();
        let held = [frame(Buttons::SOUTH)];
        let mut repeats = Vec::new();
        for n in 1..=40 {
            let p = step(&mut w, &held);
            assert!(p.held.contains(Buttons::SOUTH));
            assert_eq!(p.pressed.contains(Buttons::SOUTH), n == 1);
            if p.repeated.contains(Buttons::SOUTH) {
                repeats.push(n);
            }
        }
        assert_eq!(repeats, [1, 31, 34, 37, 40]);
        // Released: the timer starts again.
        let p = step(&mut w, &[frame(Buttons::NONE)]);
        assert_eq!((p.released, p.repeat_timer, p.repeated), (Buttons::SOUTH, 0, Buttons::NONE));
        // Two frames a step count twice toward the repeat.
        let mut w = world();
        w.clock.frames = 2;
        let repeats: Vec<i32> = (1..=20).filter(|_| step(&mut w, &held).repeated.contains(Buttons::SOUTH)).collect();
        assert_eq!(repeats, [1, 16, 18, 20]);
    }

    /// A direction is held once the stick is pushed half its travel: up and left past it, down and right from it on.
    #[test]
    fn dead_zone_at_half_travel() {
        let mut w = world();
        let held = |w: &mut World, x, y| step(w, &[stick(x, y)]).held;
        assert_eq!(held(&mut w, 0.49, 0.0), Buttons::NONE);
        assert_eq!(held(&mut w, 0.5, 0.0), Buttons::LEFT_STICK_RIGHT | Buttons::MOVE_RIGHT);
        assert_eq!(held(&mut w, -0.5, 0.0), Buttons::NONE);
        assert_eq!(held(&mut w, -0.51, 0.0), Buttons::LEFT_STICK_LEFT | Buttons::MOVE_LEFT);
        assert_eq!(held(&mut w, 0.0, 0.5), Buttons::LEFT_STICK_DOWN | Buttons::MOVE_DOWN);
        assert_eq!(held(&mut w, 0.0, -0.75), Buttons::LEFT_STICK_UP | Buttons::MOVE_UP);
        // The right stick is no game direction.
        let p = step(&mut w, &[PadFrame { right: Stick { x: 1.0, y: -1.0 }, analog: true, ..PadFrame::default() }]);
        assert_eq!(p.held, Buttons::RIGHT_STICK_RIGHT | Buttons::RIGHT_STICK_UP);
        // A controller not in analog mode: its sticks are not read.
        let p = step(&mut w, &[PadFrame { left: Stick { x: 1.0, y: 0.0 }, ..PadFrame::default() }]);
        assert_eq!((p.held, p.left), (Buttons::NONE, Stick::default()));
    }

    /// The D-pad stands in for the left stick in the game's directions; opposite ones are dropped there only.
    #[test]
    fn dpad_and_stick_directions() {
        let mut w = world();
        let p = step(&mut w, &[frame(Buttons::UP | Buttons::HOME | Buttons::LEFT_STICK_DOWN)]);
        assert_eq!(p.held, Buttons::UP | Buttons::MOVE_UP);
        // The touch pad's press is read as a button of its own.
        let p = step(&mut w, &[frame(Buttons::UP | Buttons::TOUCH_PAD)]);
        assert_eq!((p.held, p.pressed), (Buttons::UP | Buttons::MOVE_UP | Buttons::TOUCH_PAD, Buttons::TOUCH_PAD));
        let p = step(&mut w, &[PadFrame { buttons: Buttons::UP, left: Stick { x: 0.0, y: 1.0 }, analog: true, ..PadFrame::default() }]);
        assert_eq!(p.held, Buttons::UP | Buttons::LEFT_STICK_DOWN);
        assert_eq!(p.pressed, Buttons::LEFT_STICK_DOWN);
        assert_eq!(p.released, Buttons::MOVE_UP | Buttons::TOUCH_PAD);
        // The menus' repeats: up with right keeps up only.
        let p = step(&mut w, &[frame(Buttons::UP | Buttons::RIGHT)]);
        assert_eq!(p.repeated, Buttons::RIGHT | Buttons::MOVE_UP | Buttons::MOVE_RIGHT);
        assert_eq!(p.menu_repeated, Buttons::RIGHT | Buttons::MOVE_UP);
    }

    /// No controller: the player's first is kept, holding nothing; a second is read when connected.
    #[test]
    fn controllers_connected() {
        let mut w = world();
        step(&mut w, &[frame(Buttons::START), frame(Buttons::SELECT)]);
        assert_eq!(w.input.pads[1].held, Buttons::SELECT);
        press_select_on_second(&mut w);
        assert!(w.input.pads[1].pressed.contains(Buttons::SELECT));
        let p = step(&mut w, &[]);
        assert_eq!(w.input.pads.len(), 1);
        assert_eq!((p.held, p.released), (Buttons::NONE, Buttons::START));
    }
}
