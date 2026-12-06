// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's lower body moving (decision FEEL; translation actor/player/movement.rs): the quick turn, his turn from the
//! controls (movement.rs:39-50), a lower body state's start, and what is in front of his feet.

use super::{Harry, lower, upper};
use crate::World;
use crate::maths;

/// The quick turn: with both step buttons tapped (and not attacking), his lower body turns left or right, from the
/// lower body state `state` on (movement.rs:14-20).
pub(super) fn quick_turn(h: &mut Harry, state: i32) {
    if h.upper_state == upper::ATTACK || h.input.step_left_tap == 0 || h.input.step_right_tap == 0 {
        return;
    }
    let turn = if h.input.turn_left != 0 { lower::QUICK_TURN_LEFT } else { lower::QUICK_TURN_RIGHT };
    h.lower_state = state.wrapping_add(turn);
}

/// The quick turn of the side steps: as `quick_turn`, but right while the turn right button is held, else left
/// (movement.rs:26-32).
pub(super) fn quick_turn_stepping(h: &mut Harry, state: i32) {
    if h.upper_state == upper::ATTACK || h.input.step_left_tap == 0 || h.input.step_right_tap == 0 {
        return;
    }
    let turn = if h.input.turn_right != 0 { lower::QUICK_TURN_RIGHT } else { lower::QUICK_TURN_LEFT };
    h.lower_state = state.wrapping_add(turn);
}

/// Harry's turn this frame at `speed` from the turn buttons (a stick's strength): to the right positive, to the left
/// negative, the other way round while he walks backward unless the retreat turn option is on (movement.rs:39-50).
pub(super) fn turn(w: &mut World, speed: i32) {
    let delta_time = w.clock.delta_time;
    let h = &mut w.harry;
    let backward = !w.options.retreat_turn && matches!(h.lower_state, lower::WALK_BACKWARD | lower::AIM_WALK_BACKWARD);
    let (strength, right) = if h.input.turn_right != 0 {
        (h.input.turn_right, true)
    } else if h.input.turn_left != 0 {
        (h.input.turn_left, false)
    } else {
        return;
    };
    let signed = if right != backward { speed } else { speed.wrapping_neg() };
    h.turn = signed.wrapping_mul(delta_time).wrapping_mul(strength as i32) >> 6;
}

/// Starts lower body state `state` when it differs from the one Harry is in: the model's control state and step, the
/// running steps counted and the idle time start over, nothing stops his walk or run (movement.rs:57-66).
pub(super) fn start_lower_state(h: &mut Harry, state: i32) {
    if h.lower_state == state {
        return;
    }
    h.state_step = 0;
    h.control_state = 0;
    h.run_steps = 0;
    h.idle_time = 0;
    h.stop_flags = 0;
}

/// What is in front of Harry's feet: the ground kind of the wall there and the two rays' hits' mean distance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WallAhead {
    pub ground_kind: u8,
    pub distance: i32,
}

/// What is in front of Harry's feet, as the lower body state it calls for (movement.rs:79-131): two rays from 0.2
/// metre either side of him, 0.4 metre up, slanting forward and down by his speed; when both hit a wall he faces (its
/// heading within 20 degrees of straight at him), a walk for one higher than 1.3 metres, a run for a step between 0.3
/// and 1.3 metres high (or a wall without ground), else none. The two hits' mean distance and the ground kind are
/// kept in `w.harry.wall_ahead`.
pub(super) fn wall_ahead(w: &mut World) -> i32 {
    let data = std::sync::Arc::clone(&w.data);
    let h = &w.harry;
    let speed = h.speed as i32;
    let heading = h.heading as i32;
    let [x, y, z] = h.position;
    let reach = (speed >> 3) + 3072;
    let mut drop = -2457 - (speed >> 4);
    let side_x = maths::cos(&data, heading).wrapping_mul(819) >> 12;
    let side_z = maths::sin(&data, heading).wrapping_mul(819) >> 12;
    let ahead_x = reach.wrapping_mul(maths::sin(&data, heading)) >> 12;
    let ahead_z = reach.wrapping_mul(maths::cos(&data, heading)) >> 12;
    drop -= 1638;
    let end_y = y.wrapping_add(drop);
    let start_y = y.wrapping_sub(1638);
    let end_right = [x.wrapping_add(side_x).wrapping_add(ahead_x), end_y, z.wrapping_sub(side_z).wrapping_add(ahead_z)];
    let start_right = [x.wrapping_add(side_x), start_y, z.wrapping_sub(side_z)];
    let end_left = [x.wrapping_sub(side_x).wrapping_add(ahead_x), end_y, z.wrapping_add(side_z).wrapping_add(ahead_z)];
    let start_left = [x.wrapping_sub(side_x), start_y, z.wrapping_add(side_z)];
    let hits = crate::chars::with_space(w, |physics, space, _| {
        let right = physics.trace_to(space, start_right, end_right);
        if !right.hit {
            return None;
        }
        let left = physics.trace_to(space, start_left, end_left);
        if !left.hit {
            return None;
        }
        Some((right, left))
    });
    let Some((right, left)) = hits else { return lower::NONE };
    let h = &mut w.harry;
    h.wall_ahead.distance = right.distance.wrapping_add(left.distance) >> 1;
    h.wall_ahead.ground_kind = right.ground_kind;
    let wall = (((right.heading as i32 + left.heading as i32) >> 1) + 4096) & 4095;
    let facing = (wall - h.heading as i32).unsigned_abs() as u16;
    if facing > 1820 && facing < 2275 {
        let y = h.position[1];
        let kind = right.ground_kind;
        if y.wrapping_sub(5324) < right.ground_height || kind == 0 || kind == 12 {
            if y.wrapping_sub(1228) >= right.ground_height {
                return lower::RUN_FORWARD;
            }
        } else {
            return lower::WALK_FORWARD;
        }
    }
    lower::NONE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A turn by the stick (decision FEEL): pushed fully right (strength 64) at speed 7 for a 30 frames a second step
    /// (136): 7 * 136 * 64 >> 6 = 952 to the right; walking backward the other way, unless retreat turn is on.
    #[test]
    fn turn_by_strength() {
        let mut w = World::default();
        w.clock.delta_time = 136;
        w.harry.input.turn_right = 64;
        turn(&mut w, 7);
        assert_eq!(w.harry.turn, 952);
        w.harry.input = Default::default();
        w.harry.input.turn_left = 36;
        turn(&mut w, 10);
        assert_eq!(w.harry.turn, -(10 * 136 * 36 >> 6));
        w.harry.lower_state = lower::WALK_BACKWARD;
        turn(&mut w, 10);
        assert_eq!(w.harry.turn, 10 * 136 * 36 >> 6);
        w.options.retreat_turn = true;
        turn(&mut w, 10);
        assert_eq!(w.harry.turn, -(10 * 136 * 36 >> 6));
        // No turn button: the turn is left as it was.
        w.harry.input = Default::default();
        w.harry.turn = 5;
        turn(&mut w, 10);
        assert_eq!(w.harry.turn, 5);
    }

    /// Both step buttons tapped: the quick turn by the turn button, not while attacking; a new lower body state
    /// starts over, the same one does not.
    #[test]
    fn quick_turn_and_state_start() {
        let mut h = Harry::default();
        h.input.step_left_tap = 1;
        h.input.step_right_tap = 4;
        quick_turn(&mut h, 0);
        assert_eq!(h.lower_state, lower::QUICK_TURN_RIGHT);
        h.input.turn_left = 64;
        quick_turn(&mut h, 0);
        assert_eq!(h.lower_state, lower::QUICK_TURN_LEFT);
        quick_turn_stepping(&mut h, 0);
        assert_eq!(h.lower_state, lower::QUICK_TURN_LEFT);
        h.upper_state = upper::ATTACK;
        h.lower_state = 0;
        quick_turn(&mut h, 0);
        assert_eq!(h.lower_state, 0);
        (h.state_step, h.control_state, h.run_steps, h.idle_time, h.stop_flags) = (3, 2, 7, 9, 1);
        start_lower_state(&mut h, 0);
        assert_eq!((h.state_step, h.run_steps), (3, 7));
        start_lower_state(&mut h, lower::WALK_FORWARD);
        assert_eq!((h.state_step, h.control_state, h.run_steps, h.idle_time, h.stop_flags), (0, 0, 0, 0, 0));
    }
}
