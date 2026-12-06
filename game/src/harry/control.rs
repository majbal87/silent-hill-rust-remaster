// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What the controller asks of Harry each frame (decision FEEL: the controller path, dead zone 64; translation
//! actor/player/control.rs:12, :43-139): turning and moving by the left stick (by how far it is pushed) or the game's
//! four directions, stepping (held, or tapped: a short history of taps for the quick turn), running, aiming, the
//! action button (a tap told from a hold by its last frames), the action buttons pressed; by the controls set in the
//! options and the extra options (walk/run and weapon control).
//!
//! With a gun raised, the action button shoots while held (control.rs:94-97). The Hyper Blaster aims and shoots by the
//! save's extras (control.rs:113-125): not at all on the first map, with the gun controller's cross and square (the
//! second controller) when one is connected and the UFO ending is not cleared, else as any gun. Aiming the hunting
//! rifle, the hammer, the rock drill or the katana holds him still, the stick up or down choosing the rock drill's way
//! (control.rs:127-139).
//!
//! The fixed numbers, and who decided them: the weapons that hold him still, the gun controller's two buttons: the
//! game's.

use engine::controller::{Buttons, Stick};

use super::{FIRST_GUN, lower, upper};
use crate::combat::weapons::attack;
use crate::{PlayState, World};

/// The melee weapons that hold him still while he aims (the hammer, the rock drill, the katana; their taps).
const AIM_STILL_MELEE: [i32; 3] = [attack::HAMMER, attack::ROCK_DRILL, attack::KATANA];

/// His upper body's states while he is in fact aiming (ours, for the reload by hand's ask): raising the weapon, aiming
/// free or locked on, switching targets, shooting, reloading.
const AIMING: [i32; 7] = [
    upper::AIM_START,
    upper::AIM,
    upper::AIM_START_TARGET_LOCK,
    upper::AIM_TARGET_LOCK,
    upper::AIM_TARGET_LOCK_SWITCH,
    upper::ATTACK,
    upper::RELOAD,
];

/// The gun controller's buttons the Hyper Blaster aims and shoots with (its cross and square).
const GUN_AIM: Buttons = Buttons::SOUTH;
const GUN_SHOOT: Buttons = Buttons::WEST;

/// Whether a gun controller is connected as the second controller. The engine reports no controller kinds yet, so
/// none is (the engine track's item: a controller's kind).
fn gun_controller(_w: &World) -> bool {
    false
}

/// The left stick's dead zone, in the game's 128ths of the stick's travel a side.
pub(super) const DEAD_ZONE: i32 = 64;

/// The actions in the options' controls: the action button, aim, run, step left, step right.
const ACTION: usize = 3;
const AIM: usize = 4;
const RUN: usize = 6;
const STEP_LEFT: usize = 8;
const STEP_RIGHT: usize = 9;

/// The left stick's four directions once pushed past the dead zone.
const STICK_PUSHED: Buttons = Buttons(
    Buttons::LEFT_STICK_UP.0 | Buttons::LEFT_STICK_DOWN.0 | Buttons::LEFT_STICK_LEFT.0 | Buttons::LEFT_STICK_RIGHT.0,
);

/// The game's four directions (the D-pad's and the left stick's together).
const MOVES: Buttons = Buttons(Buttons::MOVE_UP.0 | Buttons::MOVE_DOWN.0 | Buttons::MOVE_LEFT.0 | Buttons::MOVE_RIGHT.0);

/// What the controls ask of Harry this frame, each a 16-bit value as the game keeps it: a truth value, a history of
/// frames (one bit a frame, the newest lowest) or a turn's strength.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    pub aiming: u16,
    pub step_left_tap: u16,
    pub step_right_tap: u16,
    pub turn_left: u16,
    pub turn_right: u16,
    pub step_left_hold: u16,
    pub step_right_hold: u16,
    pub hold_attack: u16,
    pub attacking: u16,
    pub shooting: u16,
    pub move_forward: u16,
    pub move_backward: u16,
    pub running: u16,
    /// The reload by hand asked (ours, not the game's: the owner's, Dec 3, "I want to trigger the reload manually"):
    /// the run button newly pressed while the aim is held and neither a turn nor a shot is asked; kept, the button held
    /// or let go, until the reload starts or cannot (`upper_weapon::reload_by_hand`), a turn or a shot is asked, or the
    /// aim is let go (the owner, Dec 3: one press, never a second or a harder one).
    pub reload: u16,
}

impl Input {
    /// Clears what the controls asked: shooting, attacking, aiming, running, moving, stepping, turning (the freeze's,
    /// the unfreeze's and a walk/run change's clear; translation player/mod.rs:427-449).
    pub fn release(&mut self) {
        *self = Input::default();
    }
}

/// A stick's value in the game's 128ths of its travel a side (-128 to 127; the pad's dead zone at half its travel is
/// the game's 64).
pub(super) fn raw(value: f32) -> i32 {
    ((value * 128.0).floor() as i32).clamp(-128, 127)
}

/// The first controller's left stick (centred with none connected).
pub(super) fn left_stick(w: &World) -> Stick {
    w.input.pads.first().map_or(Stick::default(), |p| p.left)
}

/// The left stick's y in the game's 128ths (up negative).
pub(super) fn stick_y(w: &World) -> i32 {
    raw(left_stick(w).y)
}

/// The first controller's buttons held and pressed this frame.
pub(super) fn buttons(w: &World) -> (Buttons, Buttons) {
    w.input.pads.first().map_or((Buttons::NONE, Buttons::NONE), |p| (p.held, p.pressed))
}

/// Reads the controller into what it asks of Harry this frame (`w.harry.input`, `has_move_input`,
/// `has_action_input`; control.rs:43-139).
pub(super) fn read(w: &mut World) {
    let (held, pressed) = buttons(w);
    let controls = w.options.controls;
    let (action, aim, run, step_left, step_right) = (controls[ACTION], controls[AIM], controls[RUN], controls[STEP_LEFT], controls[STEP_RIGHT]);
    let stick = left_stick(w);
    let (x, y) = (raw(stick.x), raw(stick.y));
    let h = &mut w.harry;
    let i = &mut h.input;
    let shifted = |flag: u16, mask: u16| (flag << 1) & mask;
    i.move_forward = shifted(i.move_forward, 0x3);
    i.step_left_tap = shifted(i.step_left_tap, 0x3F);
    i.step_right_tap = shifted(i.step_right_tap, 0x3F);
    if y < -DEAD_ZONE || y >= DEAD_ZONE || x < -DEAD_ZONE || x >= DEAD_ZONE {
        i.turn_left = if x < -DEAD_ZONE { (x + DEAD_ZONE).abs() as u16 } else { 0 };
        i.turn_right = if x >= DEAD_ZONE { (x - (DEAD_ZONE - 1)) as u16 } else { 0 };
        i.move_forward |= (y < -DEAD_ZONE) as u16;
        i.move_backward = (y >= DEAD_ZONE) as u16;
        h.has_move_input = pressed.any(step_left | STICK_PUSHED | step_right | aim);
    } else {
        let sideways = held & (Buttons::MOVE_RIGHT | Buttons::MOVE_LEFT);
        let upright = held & (Buttons::MOVE_UP | Buttons::MOVE_DOWN);
        i.turn_left = ((sideways == Buttons::MOVE_LEFT) as u16) << 6;
        i.turn_right = ((sideways == Buttons::MOVE_RIGHT) as u16) << 6;
        i.move_forward |= (upright == Buttons::MOVE_UP) as u16;
        i.move_backward = (upright == Buttons::MOVE_DOWN) as u16;
        h.has_move_input = pressed.any(step_left | MOVES | step_right | aim);
    }
    i.step_left_hold = (held.any(step_left) && !held.any(step_right)) as u16;
    i.step_right_hold = (held.any(step_right) && !held.any(step_left)) as u16;
    i.step_left_tap |= pressed.any(step_left) as u16;
    i.step_right_tap |= pressed.any(step_right) as u16;
    i.running = if w.options.walk_run { !held.any(run) as u16 } else { held.any(run) as u16 };
    i.aiming = if w.options.weapon_control != 0 { held.any(aim) as u16 } else { pressed.any(aim) as u16 };
    let weapon_attack = w.items.weapon.attack as i32;
    if weapon_attack >= FIRST_GUN && h.lower_state >= lower::AIM {
        // A gun raised: it shoots while the button is held.
        i.shooting = held.any(action) as u16;
        i.attacking = i.shooting;
    } else {
        // The action button's last frames tell a tap from a hold (control.rs:98-109).
        i.hold_attack = shifted(i.hold_attack, 0x1F);
        i.attacking = shifted(i.attacking, 0x3);
        i.shooting = shifted(i.shooting, 0x3);
        i.hold_attack |= held.any(action) as u16;
        i.attacking |= (i.hold_attack & 0xF == 0xF) as u16;
        i.shooting |= (i.hold_attack != 0 && i.hold_attack & 0x11 == 0) as u16;
        if i.shooting != 0 {
            i.hold_attack = 0;
        }
    }
    h.has_action_input = pressed.any(run | action);
    if w.states.play_state != PlayState::Gameplay {
        let i = &mut w.harry.input;
        i.shooting = 0;
        i.attacking = 0;
        i.hold_attack = 0;
    }
    if weapon_attack == attack::HYPER_BLASTER {
        let gun = w.input.pads.get(1).map_or(Buttons::NONE, |p| p.held);
        let mode = crate::items::inventory::hyper_blaster_mode(&w.save, gun_controller(w));
        let i = &mut w.harry.input;
        match mode {
            // Not unlocked: no aiming.
            0 => i.aiming = 0,
            // The gun controller.
            1 => {
                i.aiming = gun.any(GUN_AIM) as u16;
                i.shooting = gun.any(GUN_SHOOT) as u16;
                i.attacking = i.shooting;
            }
            _ => {}
        }
    }
    // The reload by hand (ours): asked by a new press of the run button while the aim is asked (the aim button held; with
    // the switch control, raised and not switched off this frame, or switched on this frame), with no turn and no shot
    // asked (while he turns, the run button turns him faster, the game's rule, untouched). The ask is kept, the button
    // held or let go, while the aim stays asked, neither is asked and he is in fact aiming (his weapon raised, his upper
    // body raising it, aiming, shooting or reloading) or still lowering his weapon (asked again, it comes up the frame
    // the lowering ends): a press made while the aim comes up, while the weapon is still being lowered or while a shot
    // recovers starts the reload the moment it may; one made while he is grabbed, knocked down, stumbling or running
    // is dropped, never left to start a reload by itself later. A press on the very frame the aim is asked is kept too
    // while he raises the weapon that frame or is still lowering it; while he runs or changes between a walk and a run
    // his weapon stays down, and the press is dropped.
    let gameplay = w.states.play_state == PlayState::Gameplay;
    let h = &w.harry;
    let aim_asked = if w.options.weapon_control != 0 { h.input.aiming != 0 } else { (h.aiming != 0) != (h.input.aiming != 0) };
    let aiming = h.aiming != 0 && AIMING.contains(&h.upper_state);
    let lowering = h.upper_state == upper::AIM_STOP;
    let i = &mut w.harry.input;
    let free = i.turn_left == 0 && i.turn_right == 0 && i.shooting == 0 && i.attacking == 0;
    i.reload = (gameplay && aim_asked && free && (pressed.any(run) || i.reload != 0 && (aiming || lowering))) as u16;
    let holds_still = weapon_attack == attack::HUNTING_RIFLE
        || weapon_attack < FIRST_GUN && AIM_STILL_MELEE.contains(&(weapon_attack % attack::STEP));
    let h = &mut w.harry;
    if h.aiming != 0 && holds_still {
        let i = &mut h.input;
        h.aim.way = if i.move_forward != 0 {
            1
        } else if i.move_backward != 0 {
            -1
        } else {
            0
        };
        i.running = 0;
        i.step_right_tap = 0;
        i.step_right_hold = 0;
        i.step_left_tap = 0;
        i.step_left_hold = 0;
        i.move_backward = 0;
        i.move_forward = 0;
    }
}

#[cfg(test)]
mod tests {
    use engine::controller::Buttons;

    use super::*;
    use crate::input::Pad;

    fn world_with(pad: Pad) -> World {
        let mut w = World::default();
        w.options.controls[RUN] = Buttons::EAST;
        w.options.controls[STEP_LEFT] = Buttons::L1;
        w.options.controls[STEP_RIGHT] = Buttons::R1;
        w.input.pads = vec![pad];
        w
    }

    /// The stick's value as the game's: half its travel is the dead zone's 64; up and left count past it, down and
    /// right from it on.
    #[test]
    fn stick_values_in_128ths() {
        assert_eq!((raw(0.5), raw(-0.5), raw(1.0), raw(-1.0), raw(0.0)), (64, -64, 127, -128, 0));
        assert_eq!(raw(-0.5001), -65);
    }

    /// Pushed fully right and up: turning right by 127 - 63 = 64, moving forward, the push a move input when the stick
    /// is newly pushed; inside the dead zone the game's directions turn by 64.
    #[test]
    fn stick_and_directions() {
        let pad = Pad { left: Stick { x: 1.0, y: -1.0 }, pressed: Buttons::LEFT_STICK_UP, ..Pad::default() };
        let mut w = world_with(pad);
        read(&mut w);
        let i = w.harry.input;
        assert_eq!((i.turn_right, i.turn_left, i.move_forward, i.move_backward), (64, 0, 1, 0));
        assert!(w.harry.has_move_input);
        // Pushed left by -100: (-100 + 64).abs() = 36.
        w.input.pads[0] = Pad { left: Stick { x: -100.0 / 128.0, y: 0.0 }, ..Pad::default() };
        read(&mut w);
        assert_eq!((w.harry.input.turn_left, w.harry.input.move_forward), (36, 0b10));
        w.input.pads[0] = Pad { held: Buttons::MOVE_LEFT | Buttons::MOVE_DOWN, ..Pad::default() };
        read(&mut w);
        let i = w.harry.input;
        assert_eq!((i.turn_left, i.turn_right, i.move_backward, i.move_forward), (64, 0, 1, 0));
    }

    /// Running by the run button, or with the walk/run option by letting it go; both step buttons held step neither
    /// way, a tap is remembered for 6 frames.
    #[test]
    fn running_and_steps() {
        let pad = Pad { held: Buttons::EAST | Buttons::L1 | Buttons::R1, pressed: Buttons::L1, ..Pad::default() };
        let mut w = world_with(pad);
        read(&mut w);
        let i = w.harry.input;
        assert_eq!((i.running, i.step_left_hold, i.step_right_hold, i.step_left_tap), (1, 0, 0, 1));
        w.options.walk_run = true;
        w.input.pads[0].pressed = Buttons::NONE;
        read(&mut w);
        assert_eq!((w.harry.input.running, w.harry.input.step_left_tap), (0, 0b10));
        for _ in 0..5 {
            read(&mut w);
        }
        assert_eq!(w.harry.input.step_left_tap, 0);
    }

    /// A gun raised shoots while the action button is held, from the first frame; lowered, a tap is told from a hold
    /// by the button's last frames.
    #[test]
    fn a_raised_gun_shoots_while_held() {
        let mut w = world_with(Pad { held: Buttons::SOUTH, ..Pad::default() });
        w.options.controls[ACTION] = Buttons::SOUTH;
        w.items.weapon.attack = 32;
        w.harry.lower_state = lower::AIM;
        read(&mut w);
        assert_eq!((w.harry.input.shooting, w.harry.input.attacking), (1, 1));
        w.harry.lower_state = lower::NONE;
        w.harry.input.release();
        read(&mut w);
        assert_eq!((w.harry.input.shooting, w.harry.input.attacking, w.harry.input.hold_attack), (0, 0, 1));
    }

    /// The Hyper Blaster on the first map does not aim; past it with the UFO ending cleared it aims as any gun.
    #[test]
    fn the_hyper_blaster_by_the_save() {
        let mut w = world_with(Pad { pressed: Buttons::L2, ..Pad::default() });
        w.options.controls[AIM] = Buttons::L2;
        w.items.weapon.attack = attack::HYPER_BLASTER as i8;
        read(&mut w);
        assert_eq!(w.harry.input.aiming, 0, "the first map: no aiming");
        w.save.map = 3;
        w.save.stats.endings_cleared = 1 << 4;
        read(&mut w);
        assert_eq!(w.harry.input.aiming, 1);
    }

    /// Aiming the hunting rifle holds him still: no run, step or move, the stick's way kept for the rock drill.
    #[test]
    fn aiming_the_rifle_holds_him_still() {
        let mut w = world_with(Pad { held: Buttons::MOVE_UP | Buttons::EAST, ..Pad::default() });
        w.items.weapon.attack = attack::HUNTING_RIFLE as i8;
        w.harry.aiming = 1;
        read(&mut w);
        let i = w.harry.input;
        assert_eq!((i.move_forward, i.running, w.harry.aim.way), (0, 0, 1));
        w.items.weapon.attack = attack::HANDGUN as i8;
        read(&mut w);
        assert_ne!(w.harry.input.move_forward, 0, "the handgun lets him walk");
    }

    /// The reload by hand is asked by a new press of the run button with no turn asked, kept while the button is held;
    /// a turn drops it (the run button then turns him faster, as before) and only a new press asks again; held from
    /// before, during a shot or outside play it asks nothing.
    #[test]
    fn the_run_button_asks_the_reload_without_a_turn() {
        let (run, aim) = (Buttons::EAST, Buttons::R2);
        let mut w = world_with(Pad { held: run | aim, pressed: run, ..Pad::default() });
        (w.options.controls[AIM], w.options.weapon_control) = (aim, 1);
        w.items.weapon.attack = attack::HANDGUN as i8;
        (w.harry.lower_state, w.harry.upper_state, w.harry.aiming) = (lower::AIM, upper::AIM, 1);
        read(&mut w);
        assert_eq!((w.harry.input.reload, w.harry.input.running), (1, 1));
        w.input.pads[0] = Pad { held: aim, ..Pad::default() };
        read(&mut w);
        assert_eq!(w.harry.input.reload, 1, "kept, the button let go");
        w.input.pads[0].held = aim | Buttons::MOVE_RIGHT;
        read(&mut w);
        assert_eq!((w.harry.input.reload, w.harry.input.turn_right), (0, 64), "a turn drops it");
        w.input.pads[0] = Pad { held: run | aim, ..Pad::default() };
        read(&mut w);
        assert_eq!(w.harry.input.reload, 0, "held on after the turn: no new press");
        // Pressed while turning: the faster turn only.
        w.input.pads[0] = Pad { held: run | aim | Buttons::MOVE_LEFT, pressed: run, ..Pad::default() };
        read(&mut w);
        assert_eq!((w.harry.input.reload, w.harry.input.turn_left, w.harry.input.running), (0, 64, 1));
        // The aim let go drops a kept ask; a press without the aim held asks nothing.
        w.input.pads[0] = Pad { held: run | aim, pressed: run, ..Pad::default() };
        read(&mut w);
        assert_eq!(w.harry.input.reload, 1);
        w.input.pads[0] = Pad::default();
        read(&mut w);
        assert_eq!(w.harry.input.reload, 0, "the aim let go");
        w.input.pads[0] = Pad { held: run, pressed: run, ..Pad::default() };
        read(&mut w);
        assert_eq!(w.harry.input.reload, 0, "no aim held");
        // Pressed while the gun shoots, or outside play: nothing asked; a shot asked drops a kept ask.
        w.options.controls[ACTION] = Buttons::SOUTH;
        w.input.pads[0] = Pad { held: run | aim | Buttons::SOUTH, pressed: run, ..Pad::default() };
        read(&mut w);
        assert_eq!((w.harry.input.reload, w.harry.input.shooting), (0, 1));
        w.input.pads[0] = Pad { held: run | aim, pressed: run, ..Pad::default() };
        read(&mut w);
        w.input.pads[0] = Pad { held: aim | Buttons::SOUTH, pressed: Buttons::SOUTH, ..Pad::default() };
        read(&mut w);
        assert_eq!(w.harry.input.reload, 0, "a shot asked");
        w.input.pads[0] = Pad { held: run | aim, pressed: run, ..Pad::default() };
        w.states.play_state = PlayState::StatusMenu;
        read(&mut w);
        assert_eq!(w.harry.input.reload, 0);
    }

    /// The ask is kept only while he is in fact aiming: pressed on the frame the aim button goes down (his weapon not
    /// yet raised) it is asked and kept once he raises it; pressed while he is grabbed or knocked down (the aim button
    /// held, his upper body neither raising, aiming, shooting nor reloading) it is dropped the next frame, never left to
    /// start a reload by itself when he gets up.
    #[test]
    fn the_reload_is_kept_only_while_he_aims() {
        let (run, aim) = (Buttons::EAST, Buttons::R2);
        let mut w = world_with(Pad { held: run | aim, pressed: run | aim, ..Pad::default() });
        (w.options.controls[AIM], w.options.weapon_control) = (aim, 1);
        w.items.weapon.attack = attack::HANDGUN as i8;
        read(&mut w);
        assert_eq!(w.harry.input.reload, 1, "asked on the aim's own frame");
        (w.harry.upper_state, w.harry.lower_state, w.harry.aiming) = (upper::AIM_START, lower::AIM, 1);
        w.input.pads[0] = Pad { held: aim, ..Pad::default() };
        read(&mut w);
        assert_eq!(w.harry.input.reload, 1, "kept while the weapon comes up");
        // Grabbed (his upper body in none of the aiming states), the aim button still held: dropped.
        w.harry.upper_state = upper::NONE;
        read(&mut w);
        assert_eq!(w.harry.input.reload, 0, "dropped while he is not aiming");
        (w.harry.upper_state, w.harry.aiming) = (upper::AIM, 1);
        read(&mut w);
        assert_eq!(w.harry.input.reload, 0, "not asked again when he aims once more");
        // Pressed while grabbed: asked that frame only (nothing can start it there), dropped the next.
        (w.harry.upper_state, w.harry.aiming) = (upper::NONE, 0);
        w.input.pads[0] = Pad { held: run | aim, pressed: run, ..Pad::default() };
        read(&mut w);
        w.input.pads[0] = Pad { held: aim, ..Pad::default() };
        read(&mut w);
        assert_eq!(w.harry.input.reload, 0);
    }

    /// With the switch control: a press while the weapon is raised asks the reload, and so does one on the frame the aim
    /// is switched on; one on the frame it is switched off asks nothing.
    #[test]
    fn the_reload_with_the_switch_control() {
        let (run, aim) = (Buttons::EAST, Buttons::R2);
        let mut w = world_with(Pad { held: run | aim, pressed: run | aim, ..Pad::default() });
        (w.options.controls[AIM], w.options.weapon_control) = (aim, 0);
        w.items.weapon.attack = attack::HANDGUN as i8;
        read(&mut w);
        assert_eq!(w.harry.input.reload, 1, "switched on this frame");
        (w.harry.upper_state, w.harry.lower_state, w.harry.aiming) = (upper::AIM, lower::AIM, 1);
        w.input.pads[0] = Pad::default();
        read(&mut w);
        assert_eq!(w.harry.input.reload, 1, "kept while raised");
        w.input.pads[0] = Pad { held: run | aim, pressed: run | aim, ..Pad::default() };
        read(&mut w);
        assert_eq!(w.harry.input.reload, 0, "switched off this frame");
    }

    /// Pressed with the aim while his weapon is still being lowered (the aim let go a moment before): the weapon cannot
    /// come up that frame, it comes up the frame the lowering ends, so the ask is kept through the lowering and the
    /// raise. Dropped as before when the lowering hands over to a run (the weapon stays down while he runs), when the
    /// aim is let go or a turn asked, and with the switch control (the aim switched on during the lowering raises
    /// nothing).
    #[test]
    fn the_reload_is_kept_through_the_lowering() {
        let (run, aim) = (Buttons::EAST, Buttons::R2);
        let mut w = world_with(Pad { held: run | aim, pressed: run | aim, ..Pad::default() });
        (w.options.controls[AIM], w.options.weapon_control) = (aim, 1);
        w.items.weapon.attack = attack::HANDGUN as i8;
        (w.harry.upper_state, w.harry.lower_state, w.harry.aiming) = (upper::AIM_STOP, lower::NONE, 0);
        read(&mut w);
        assert_eq!(w.harry.input.reload, 1, "asked with the aim, the weapon still being lowered");
        w.input.pads[0] = Pad { held: aim, ..Pad::default() };
        read(&mut w);
        assert_eq!(w.harry.input.reload, 1, "kept while it is lowered");
        (w.harry.upper_state, w.harry.lower_state, w.harry.aiming) = (upper::AIM_START, lower::AIM, 1);
        read(&mut w);
        assert_eq!(w.harry.input.reload, 1, "kept as it comes up, the lowering ended");
        // The lowering handed over to a run: dropped, and not asked again when the weapon comes up later.
        (w.harry.upper_state, w.harry.lower_state, w.harry.aiming) = (upper::AIM_STOP, lower::NONE, 0);
        w.input.pads[0] = Pad { held: run | aim, pressed: run | aim, ..Pad::default() };
        read(&mut w);
        (w.harry.upper_state, w.harry.lower_state) = (upper::RUN_FORWARD, lower::RUN_FORWARD);
        w.input.pads[0] = Pad { held: run | aim, ..Pad::default() };
        read(&mut w);
        assert_eq!(w.harry.input.reload, 0, "dropped: the weapon stays down while he runs");
        (w.harry.upper_state, w.harry.lower_state, w.harry.aiming) = (upper::AIM_START, lower::AIM, 1);
        read(&mut w);
        assert_eq!(w.harry.input.reload, 0, "not asked again when it comes up");
        // The aim let go, or a turn asked, while it is lowered: dropped.
        for after in [Pad::default(), Pad { held: aim | Buttons::MOVE_RIGHT, ..Pad::default() }] {
            (w.harry.upper_state, w.harry.lower_state, w.harry.aiming) = (upper::AIM_STOP, lower::NONE, 0);
            w.input.pads[0] = Pad { held: run | aim, pressed: run | aim, ..Pad::default() };
            read(&mut w);
            w.input.pads[0] = after;
            read(&mut w);
            assert_eq!(w.harry.input.reload, 0);
        }
        // The switch control: the aim switched on while the weapon is lowered raises nothing (the game's), the ask goes.
        w.options.weapon_control = 0;
        w.input.pads[0] = Pad { held: run | aim, pressed: run | aim, ..Pad::default() };
        read(&mut w);
        w.input.pads[0] = Pad::default();
        read(&mut w);
        assert_eq!(w.harry.input.reload, 0, "the switch control: dropped");
    }
}
