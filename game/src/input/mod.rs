// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The controller and vibration rules (U5): held, pressed, released, repeat (after 30 frames, then every 3), the
//! stick directions as named `Buttons` (held when pushed at least half the stick's travel from the middle), read from
//! the stick's value; the D-pad standing in for the left stick; vibration's patterns, steps and curves.

pub mod demo;
pub mod feel;
mod motors;
mod pad;
mod vibration;

use engine::controller::{Buttons, PadFrame, Stick};

use crate::World;

pub use vibration::Run;

/// One controller as the game reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pad {
    pub held: Buttons,
    pub pressed: Buttons,
    pub released: Buttons,
    pub repeated: Buttons,
    pub left: Stick,
    pub right: Stick,
    pub repeat_timer: i32,
    /// The repeats as the menus read them: opposite directions dropped, and left and right dropped while up or down
    /// repeats (U5).
    pub menu_repeated: Buttons,
}

/// The controllers connected, the player's first (no count of ports).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Input {
    pub pads: Vec<Pad>,
}

/// The vibration runs and this frame's motors.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vibration {
    pub runs: Vec<Run>,
    /// The small motor on or off; the large one 0-255.
    pub small: bool,
    pub large: u8,
    /// Set up (on the first vibration frame): until then no pattern takes a run (U5).
    pub set_up: bool,
    /// Vibration on (by the options, or a pattern's control step), and the motors held off (from set up until a
    /// pattern lets them run).
    pub on: bool,
    pub held_off: bool,
    /// The motor weapons' shaking: frames counted (wrapping, never set back) and the strength's walk (0-127).
    pub motor_frames: u8,
    pub motor_walk: u8,
    /// The next run's own number (each run is told apart by it while the runs step).
    pub next_id: u32,
    /// The controller feel's note: which pattern each motor plays (never read by the game's rules).
    pub feel: feel::Note,
}

/// How far the left stick must be pushed to count, in its 128ths of the travel a side.
const STICK_DEAD_ZONE: i32 = 64;
/// What a direction button held stands for on the left stick.
const BUTTON_AS_STICK: i32 = 45;

/// The first controller's left stick as the paper map's view and the panels' cursors read it (x then y; right and
/// down positive): its 128ths of the travel past the dead zone (-64 to -1 and 1 to 64), nothing within it; and on an
/// axis where the stick gives nothing, the direction buttons standing in at 45 their way (both of a pair held:
/// nothing). Version 1's input/pad.rs `read_sticks`.
pub fn left_stick_push(world: &World) -> (i32, i32) {
    let Some(pad) = world.input.pads.first() else { return (0, 0) };
    let axis = |value: f32, negative: Buttons, positive: Buttons| {
        let reading = ((value * 128.0).floor() as i32).clamp(-128, 127);
        if reading < -STICK_DEAD_ZONE {
            reading + STICK_DEAD_ZONE
        } else if reading >= STICK_DEAD_ZONE {
            reading - (STICK_DEAD_ZONE - 1)
        } else {
            match (pad.held.any(negative), pad.held.any(positive)) {
                (true, false) => -BUTTON_AS_STICK,
                (false, true) => BUTTON_AS_STICK,
                _ => 0,
            }
        }
    };
    (axis(pad.left.x, Buttons::LEFT, Buttons::RIGHT), axis(pad.left.y, Buttons::UP, Buttons::DOWN))
}

/// The app's controller frames turned into the game's buttons (held, pressed, released, repeated).
pub fn read(world: &mut World, pads: &[PadFrame]) {
    pad::read(world, pads)
}

/// Starts a vibration pattern.
pub fn start_pattern(world: &mut World, pattern: i32) {
    vibration::start_pattern(world, pattern)
}

/// The runs' steps for this frame.
pub fn update_vibration(world: &mut World) {
    vibration::update(world)
}

/// This frame's motors as amounts for `Controller::rumble`: small on or off, large / 255.
pub fn mix_actuators(world: &World) -> (f32, f32) {
    motors::mix_actuators(world)
}

/// Starts a vibration pattern at `strength` (0-255; `start_pattern` is 128) (U5).
pub fn start_pattern_at(world: &mut World, pattern: i32, strength: u8) {
    vibration::start_pattern_at(world, pattern, strength)
}

/// The shared rumble (pattern 9) at `strength`, and at 160 (medium, heavy) and 224 (strong) (U5).
pub fn rumble(world: &mut World, strength: i32) {
    vibration::rumble(world, strength)
}

pub fn rumble_medium(world: &mut World) {
    vibration::rumble_medium(world)
}

pub fn rumble_heavy(world: &mut World) {
    vibration::rumble_heavy(world)
}

pub fn rumble_strong(world: &mut World) {
    vibration::rumble_strong(world)
}

/// The landing's and the stumble's jolt (pattern 19 at 160) (U5).
pub fn land_jolt(world: &mut World) {
    vibration::land_jolt(world)
}

pub fn stumble_jolt(world: &mut World) {
    vibration::stumble_jolt(world)
}

/// Harry hurt by `damage` (4.12): pattern 10 at 100 to 200 (U5).
pub fn hurt(world: &mut World, damage: i32) {
    vibration::hurt(world, damage)
}

/// The controller shaking with a motor weapon (the chainsaw, else the rock drill) (U5).
pub fn motor_weapon(world: &mut World, chainsaw: bool) {
    vibration::motor_weapon(world, chainsaw)
}

/// SELECT pressed this frame on the second controller, when one is connected (U5).
pub fn press_select_on_second(world: &mut World) {
    pad::press_select_on_second(world)
}
