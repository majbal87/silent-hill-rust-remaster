// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry moved by an event (decisions PLAYLOOP, CHARSIN, HARRYFRAME; translation actor/player/scripts.rs): the maps'
//! scripts freeze him for a cutscene, put him in a scripted state, ask his state to start over, stop and free his
//! animation, read where his map animation is and whether he stands still, and take his weapon away for a cutscene
//! (the hand emptied for a moment and given back is `weapon`'s).

use engine::Services;

use super::{anim_info, flag, set_state};
use crate::World;
use crate::anim::{Duration, Playback};
use crate::physics::STATE_4;

/// His states a script names (player/mod.rs:113-121).
pub(super) mod script_state {
    pub const RESET: i32 = 52;
    pub const WALK_FORWARD: i32 = 53;
    pub const RUN_FORWARD: i32 = 54;
    pub const TURN_RIGHT: i32 = 56;
    pub const TURN_LEFT: i32 = 57;
    pub const UNEQUIP: i32 = 84;
}

/// The walk a script's state follows (player/mod.rs:166-172).
pub(super) mod walk {
    pub const RUN_FORWARD: u8 = 0;
    pub const WALK_FORWARD: u8 = 1;
    pub const TURN_RIGHT: u8 = 3;
    pub const TURN_LEFT: u8 = 4;
}

/// Where a map animation is (anim/mod.rs's playback states): playing, ended, a blend, neither.
pub const PLAYBACK_ACTIVE: i32 = 0;
pub const PLAYBACK_END: i32 = 1;
pub const PLAYBACK_BLEND: i32 = -2;
pub const PLAYBACK_INVALID: i32 = -1;

/// Freezes Harry for a cutscene (scripts.rs:37-61): the controls stop moving him, his state starts over (reset), what
/// the controls asked is cleared, the map's turn for him cleared, he collides as a frozen character (no push), the
/// weapon the map keeps is none, and a weapon's hold or second tap falls back to its tap.
pub fn freeze(w: &mut World, _s: &mut Services<'_>) {
    let h = &mut w.harry;
    h.cutscene_walk = walk::RUN_FORWARD;
    h.walk.step = 0;
    h.control_disabled = true;
    h.walk_run_change = false;
    h.move_stick = 0;
    h.idle_time = 0;
    h.run_steps = 0;
    h.exhaustion = 0;
    set_state(h, script_state::RESET);
    h.input.release();
    h.script_turn = 0;
    h.shape.outer_radius = 0;
    h.flags |= flag::STEP_2_SOUNDED | flag::STEP_1_SOUNDED;
    h.frozen = true;
    h.shape.state = STATE_4;
    h.aim.kept_weapon_attack = -1;
    // A hold or a second tap falls back to its tap.
    let attack = w.items.weapon.attack as i32;
    if attack < super::FIRST_GUN {
        w.items.weapon.attack = (attack % crate::combat::weapons::attack::STEP) as i8;
    }
}

/// Puts Harry in `state` for a script (scripts.rs:67-82): he stops, a restart asked is dropped, and the cutscene's walk
/// follows the state (run, walk, turn right or left).
pub fn set_script_state(w: &mut World, state: i32) {
    let h = &mut w.harry;
    h.speed = 0;
    h.restart_asked = 0;
    let follows = match state {
        script_state::RUN_FORWARD => Some(walk::RUN_FORWARD),
        script_state::WALK_FORWARD => Some(walk::WALK_FORWARD),
        script_state::TURN_RIGHT => Some(walk::TURN_RIGHT),
        script_state::TURN_LEFT => Some(walk::TURN_LEFT),
        _ => None,
    };
    if let Some(follows) = follows {
        h.cutscene_walk = follows;
    }
    set_state(h, state);
}

/// Asks for Harry's state to start over (scripts.rs:88-90).
pub fn request_restart(w: &mut World) {
    w.harry.restart_asked = w.harry.restart_asked.wrapping_add(1);
}

/// Stops both of Harry's animations moving on (scripts.rs:96-100).
pub fn lock_animation(w: &mut World) {
    w.harry.upper.anim.unlocked = false;
    w.harry.anim.unlocked = false;
}

/// Lets both of Harry's animations move on again (scripts.rs:105-109).
pub fn unlock_animation(w: &mut World) {
    w.harry.upper.anim.unlocked = true;
    w.harry.anim.unlocked = true;
}

/// Where Harry's map animation is (scripts.rs:116-130): played once, it has ended when its keyframe is the last in the
/// direction it plays (the first for a negative speed), else it is playing; a blend; neither.
pub fn map_animation_state(w: &World) -> i32 {
    let h = &w.harry;
    let Some(info) = anim_info(h, h.anim.status) else { return PLAYBACK_INVALID };
    match info.playback {
        Playback::Once => {
            let forward = match info.duration {
                Duration::Constant(d) => d > 0,
                Duration::Variable => false,
            };
            let last = if forward { info.end_keyframe } else { info.start_keyframe };
            if h.anim.keyframe == last { PLAYBACK_END } else { PLAYBACK_ACTIVE }
        }
        Playback::BlendLinear => PLAYBACK_BLEND,
        _ => PLAYBACK_INVALID,
    }
}

/// Whether Harry stands still (his speed is 0; scripts.rs:136-138).
pub fn standing_still(w: &World) -> bool {
    w.harry.speed == 0
}

/// Stops Harry (scripts.rs:143-145).
pub fn stop_moving(w: &mut World) {
    w.harry.speed = 0;
}

/// Takes Harry's weapon away for a cutscene (scripts.rs:150-155): none equipped, frozen, and the state that puts it
/// away (in map0_s00 the one that lights the match).
pub fn unequip_for_cutscene(w: &mut World, s: &mut Services<'_>) {
    w.items.weapon.attack = crate::combat::weapons::attack::NONE as i8;
    w.save.equipped_weapon = 0;
    freeze(w, s);
    set_script_state(w, script_state::UNEQUIP);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::{data, with_services, world};

    /// Freezing in map0_s00 (scripts.rs:37-61): control off, state reset, both bodies restarted, the controls cleared,
    /// frozen and colliding as state 4 with no outer radius; his step flags both set.
    #[test]
    fn freeze_holds_him() {
        let mut w = world(data());
        w.map.name = "map0_s00".into();
        (w.harry.state, w.harry.state_step, w.harry.input.running, w.harry.exhaustion) = (0, 3, 1, 9);
        w.harry.shape.outer_radius = 942;
        with_services(Path::new("/nonexistent"), |s| freeze(&mut w, s));
        let h = &w.harry;
        assert!(h.control_disabled && h.frozen);
        assert_eq!((h.state, h.state_step, h.input.running, h.exhaustion), (script_state::RESET, 0, 0, 0));
        assert_eq!((h.shape.outer_radius, h.shape.state), (0, STATE_4));
        assert_eq!(h.flags & (flag::STEP_1_SOUNDED | flag::STEP_2_SOUNDED), flag::STEP_1_SOUNDED | flag::STEP_2_SOUNDED);
    }

    /// A script's state: walking forward follows the walk, the speed stops, a restart asked is dropped.
    #[test]
    fn script_state_follows_walk() {
        let mut w = world(data());
        (w.harry.speed, w.harry.restart_asked) = (5000, 1);
        set_script_state(&mut w, script_state::WALK_FORWARD);
        let h = &w.harry;
        assert_eq!((h.state, h.speed, h.restart_asked, h.cutscene_walk), (53, 0, 0, walk::WALK_FORWARD));
        set_script_state(&mut w, script_state::UNEQUIP);
        assert_eq!((w.harry.state, w.harry.cutscene_walk), (84, walk::WALK_FORWARD));
    }
}
