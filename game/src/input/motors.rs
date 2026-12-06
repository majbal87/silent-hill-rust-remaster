// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The motors and the runs (U5, motors.rs's rules): vibration set up (held off until a pattern lets it run), on or off,
//! held off or let run; the runs a list kept in the game's order by key; each frame's levels mixed into the motors
//! (the small one on or off, the large one a level 0-255), only while vibration is on and not held off.

use super::{Run, Vibration};
use crate::World;

/// Set up: no run, vibration on and held off.
pub(super) fn set_up(v: &mut Vibration) {
    v.runs.clear();
    v.set_up = true;
    v.on = true;
    v.held_off = true;
}

pub(super) fn turn_on(v: &mut Vibration) {
    v.on = true;
}

pub(super) fn turn_off(v: &mut Vibration) {
    v.on = false;
}

pub(super) fn hold_off(v: &mut Vibration) {
    v.held_off = true;
}

pub(super) fn let_run(v: &mut Vibration) {
    v.held_off = false;
}

pub(super) fn stop_all(v: &mut Vibration) {
    v.runs.clear();
}

/// The place of run `id` in the list.
pub(super) fn place(v: &Vibration, id: u32) -> Option<usize> {
    v.runs.iter().position(|r| r.id == id)
}

/// Run `id`.
pub(super) fn run(v: &mut Vibration, id: u32) -> Option<&mut Run> {
    v.runs.iter_mut().find(|r| r.id == id)
}

/// A new run keyed `key` (none before set up): larger keys first, found from the front when `key` is at least the
/// middle of the first and last runs' keys, else put at the end. Its number.
pub(super) fn insert(v: &mut Vibration, key: i32) -> Option<u32> {
    if !v.set_up {
        return None;
    }
    let at = match (v.runs.first(), v.runs.last()) {
        (Some(first), Some(last)) if first.key.wrapping_add(last.key) >> 1 <= key => {
            v.runs.iter().position(|r| key >= r.key).unwrap_or(v.runs.len())
        }
        _ => v.runs.len(),
    };
    let id = v.next_id;
    v.next_id = v.next_id.wrapping_add(1);
    v.runs.insert(at, Run { id, key, ..Run::default() });
    Some(id)
}

/// Run `id` stops.
pub(super) fn remove(v: &mut Vibration, id: u32) {
    if let Some(i) = place(v, id) {
        v.runs.remove(i);
    }
}

/// The frame's levels (small, large) into the motors, while vibration is on and not held off; else the motors still.
pub(super) fn mix(v: &mut Vibration, small: u32, large: u32) {
    if v.on && !v.held_off {
        v.small = small != 0;
        v.large = (large >> 24) as u8;
    } else {
        v.small = false;
        v.large = 0;
    }
}

/// This frame's motors as amounts: small on or off, large / 255.
pub(super) fn mix_actuators(w: &World) -> (f32, f32) {
    let v = &w.vibration;
    (if v.small { 1.0 } else { 0.0 }, v.large as f32 / 255.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(v: &Vibration) -> Vec<i32> {
        v.runs.iter().map(|r| r.key).collect()
    }

    /// Runs by key: larger first when the key reaches the middle of the first and last, else at the end.
    #[test]
    fn runs_in_the_games_order() {
        let mut v = Vibration::default();
        assert_eq!(insert(&mut v, 0), None);
        set_up(&mut v);
        insert(&mut v, 0);
        insert(&mut v, -255);
        insert(&mut v, 5);
        assert_eq!(keys(&v), [5, 0, -255]);
        // Middle of 5 and -255 is -125: -200 goes to the end, past -255.
        insert(&mut v, -200);
        assert_eq!(keys(&v), [5, 0, -255, -200]);
        let id = v.runs[1].id;
        remove(&mut v, id);
        assert_eq!(keys(&v), [5, -255, -200]);
    }

    #[test]
    fn motors_only_while_on_and_let_run() {
        let mut v = Vibration::default();
        set_up(&mut v);
        mix(&mut v, 1, 0x80FF_FFFF);
        assert_eq!((v.small, v.large), (false, 0));
        let_run(&mut v);
        mix(&mut v, 1, 0x80FF_FFFF);
        assert_eq!((v.small, v.large), (true, 128));
        turn_off(&mut v);
        mix(&mut v, 1, 0x80FF_FFFF);
        assert_eq!((v.small, v.large), (false, 0));
    }
}
