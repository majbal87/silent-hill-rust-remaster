// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Back to the game with the weapon chosen (the facts of the translation's items/screen.rs `equip_chosen` and
//! `settle_harry`, Version 2's copies): the save's equipped weapon becomes Harry's attack (none: not aiming), it is put
//! in his hands, and his animations are settled for the change: with a new weapon he stops aiming and fighting, a
//! motor weapon put away stops its motor, and (but in a quick turn or a jump back) his aim goes back 5 animations with
//! the same weapon, else both halves go to standing still; then both halves are posed at their keyframes. Ours: the
//! weapon put away in a quick turn, his upper body still aiming, the turn goes on as the plain one (a bug of the
//! original, fixed: aiming with nothing, an attack press locked him in place).

use engine::Services;

use crate::harry::{self, lower, state};
use crate::{World, chars};

/// Harry's attack with no weapon.
const NO_WEAPON: i8 = -1;
/// A weapon's attack is its number less 128 (a byte: the number plus 128).
const ATTACK_FROM_ITEM: u8 = 128;

/// The motor weapons' attacks: the rock drill, the chainsaw (a weapon's attack is its own number in tens: a tap).
const ROCK_DRILL: i32 = 2;
const CHAINSAW: i32 = 5;
const TAP_STEP: i32 = 10;

/// The aiming animations from status 66 on go back 10 statuses (5 animations); the still pose's status; full blend.
const AIM_STATUSES_FROM: u8 = 66;
const BACK_STATUSES: u8 = 10;
const STILL_STATUS: u8 = 3;
const FULL: i32 = 4096;

/// The bones each half holds still while the other is posed: the upper body's, the lower body's.
const UPPER_BODY_BONES: u32 = 0x7FF;
const LOWER_BODY_BONES: u32 = 0x3_F800;

/// The weapon chosen equipped as the screen is left: its attack Harry's (a tap), none clearing his attack and aim;
/// put in his hands; Harry settled for the change.
pub(super) fn equip_chosen(w: &mut World, _s: &mut Services<'_>) {
    let equipped = w.save.equipped_weapon;
    if equipped != 0 {
        w.items.weapon.attack = equipped.wrapping_add(ATTACK_FROM_ITEM) as i8;
    } else {
        w.items.weapon.attack = NO_WEAPON;
        w.harry.aiming = 0;
    }
    harry::attach_weapon(w, w.items.weapon.attack as i32);
    settle_harry(w);
}

/// Harry settled after the screen (see the module's note).
fn settle_harry(w: &mut World) {
    let h = &mut w.harry;
    h.has_action_input = false;
    h.has_move_input = false;
    h.input.release();
    h.walk_run_change = false;
    let attack = w.items.weapon.attack;
    let changed = w.inventory.opened_with_attack != attack;
    if h.state < state::IDLE && h.state >= state::NONE {
        if changed {
            h.aiming = 0;
        }
        // The weapon the screen opened with (a tap of it is its own number).
        let before = w.inventory.opened_with_attack as i32 % TAP_STEP;
        if (before == CHAINSAW || before == ROCK_DRILL) && attack as i32 != before {
            w.combat.harry.phase = 0;
            h.gas_timer = 0;
        }
        let turning = matches!(
            h.lower_state,
            lower::QUICK_TURN_RIGHT | lower::QUICK_TURN_LEFT | lower::JUMP_BACKWARD | lower::AIM_QUICK_TURN_RIGHT | lower::AIM_QUICK_TURN_LEFT
        );
        if !turning {
            if h.state == state::COMBAT && changed {
                h.state = state::NONE;
                h.flags = 0;
            }
            if h.lower_state >= lower::AIM && attack != NO_WEAPON && !changed {
                if h.upper.anim.status >= AIM_STATUSES_FROM {
                    h.upper.anim.status = h.upper.anim.status.wrapping_sub(BACK_STATUSES);
                    h.control_state = 0;
                    h.state_step = 0;
                    h.upper.control_state = 0;
                    h.upper.state_step = 0;
                    h.anim.status = h.anim.status.wrapping_sub(BACK_STATUSES);
                }
            } else {
                h.anim.status = STILL_STATUS;
                h.anim.keyframe = 0;
                h.upper.anim.status = STILL_STATUS;
                h.upper.anim.keyframe = 0;
                h.control_state = 0;
                h.state_step = 0;
                h.upper_state = harry::upper::NONE;
                h.lower_state = lower::NONE;
                h.upper.control_state = 0;
                h.upper.state_step = 0;
            }
            h.speed = 0;
            h.idle_time = 0;
        } else if attack == NO_WEAPON && h.upper_state >= harry::upper::AIM {
            // A bug of the original, fixed: the weapon put away in a quick turn made while aiming left his upper body
            // aiming with nothing, and an attack press then started an attack that never ends, locking him in place.
            // The turn goes on as the plain turn (its animation and heading the same), his upper body turning with it.
            if let Some(plain) = match h.lower_state {
                lower::QUICK_TURN_RIGHT | lower::AIM_QUICK_TURN_RIGHT => Some(lower::QUICK_TURN_RIGHT),
                lower::QUICK_TURN_LEFT | lower::AIM_QUICK_TURN_LEFT => Some(lower::QUICK_TURN_LEFT),
                _ => None,
            } {
                h.lower_state = plain;
                // (the plain quick turn's upper body state has the lower body's number)
                h.upper_state = plain;
                h.upper.control_state = 0;
                h.upper.state_step = 0;
                if h.state == state::COMBAT {
                    h.state = state::NONE;
                    h.flags = 0;
                }
            }
        }
    }
    h.anim.alpha = FULL as i16;
    h.upper.anim.alpha = FULL as i16;
    h.anim.time = (h.anim.keyframe as i32) << 12;
    h.upper.anim.time = (h.upper.anim.keyframe as i32) << 12;
    pose(w);
}

/// Both halves posed at their keyframes: the lower body's with the upper body's bones still, then the upper body's
/// with the lower body's (nothing before his animations are in; a keyframe not in them leaves its half as it is: the
/// original read past them).
fn pose(w: &mut World) {
    let Some(file) = w.chars.models.kind(chars::HARRY).and_then(|m| m.anim_file.clone()) else { return };
    let sets: Vec<_> = [&w.harry.weapon_keyframes.set, &w.harry.keyframes.set].into_iter().flatten().cloned().collect();
    let sets: Vec<_> = sets.iter().map(|s| s.as_ref()).collect();
    let h = &mut w.harry;
    for (keyframe, still) in [(h.anim.keyframe as i32, UPPER_BODY_BONES), (h.upper.anim.keyframe as i32, LOWER_BODY_BONES)] {
        let pose = crate::anim::Pose { file: &file, more: &sets, harry_still_bones: Some(still), only_bones: None };
        if pose.keyframe(keyframe).is_some() {
            crate::anim::set_pose(&pose, &mut h.bones, keyframe, keyframe, FULL);
        }
    }
}
