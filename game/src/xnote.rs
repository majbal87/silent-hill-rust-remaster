// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What the window's X note asks of the game: Continue (the load hold: while the main loading screen with Harry
//! running is up, the game's file queue waits for the player's X) and Skip (hold X: where the game acts on its skip
//! button, the app gives it that button once the ring is full). The game's rules are not changed: the checks below
//! only count where the game looks at its skip button, and the hold only keeps the queue's passes from finishing
//! entries. The app turns the hold on in the window only (a replay never holds: every load at once, as before).

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use engine::controller::Buttons;

use crate::World;

/// Counts of the moments the game looks at its skip button.
static CHECKS: AtomicU64 = AtomicU64::new(0);

// The same count for the thread alone: a test's own (the tests run side by side, each on its thread).
#[cfg(test)]
thread_local! {
    static CHECKS_HERE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The skip checks counted on this thread so far.
#[cfg(test)]
pub(crate) fn checks_here() -> u64 {
    CHECKS_HERE.with(|n| n.get())
}

/// A place's scene as its tests call it.
#[cfg(test)]
pub(crate) type Scene = fn(&mut World, &mut engine::Services<'_>);

/// Each scene counts one skip check a frame at its steps `counted` (steps its skip button skips at) and none at its
/// steps `not` (the steps beside them), no button pressed, each in a world `world` makes: where the game would skip at
/// a press of its skip button, holding X can.
#[cfg(test)]
pub(crate) fn counts_only_where_skippable(world: fn() -> World, scenes: &[(&str, Scene, &[i32], &[i32])]) {
    let checks_at = |scene: Scene, step: i32| {
        let mut w = world();
        w.input.pads = vec![crate::input::Pad::default()];
        w.states.play_steps[0] = step;
        let before = checks_here();
        crate::chars::testing::with_services(std::path::Path::new("/nonexistent"), |s| scene(&mut w, s));
        checks_here() - before
    };
    for &(name, scene, counted, not) in scenes {
        for &step in counted {
            assert_eq!(checks_at(scene, step), 1, "{name} at step {step}: the game looks at its skip button here");
        }
        for &step in not {
            assert_eq!(checks_at(scene, step), 0, "{name} at step {step}: nothing to skip here");
        }
    }
}

/// A skip check's condition (the moment the game acts on its skip button), counted when it holds; `when` back.
pub fn skippable(when: bool) -> bool {
    if when {
        CHECKS.fetch_add(1, Relaxed);
        #[cfg(test)]
        CHECKS_HERE.with(|n| n.set(n.get() + 1));
    }
    when
}

/// The skip checks made so far whose condition held. A check since the last look is a moment the game would skip at a
/// press of its skip button.
pub fn skip_checks() -> u64 {
    CHECKS.load(Relaxed)
}

/// The buttons of the game's skip action (its Controls).
pub fn skip_buttons(w: &World) -> Buttons {
    w.options.controls[2]
}

/// The load hold's place: the main loading screen with Harry running, while it is drawn (the loading steps below 10),
/// outside the attract demos.
pub fn load_hold_place(w: &World) -> bool {
    crate::map::load_hold_place(w)
}

/// The load hold up or let go: the game's file queue's passes finish nothing while it is up.
pub fn hold_loads(w: &mut World, held: bool) {
    w.files.held = held;
}

/// Entries of the game's file queue still waiting (what the hold keeps).
pub fn loads_waiting(w: &World) -> bool {
    w.files.length() > 0
}
