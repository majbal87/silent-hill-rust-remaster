// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry: his state, his update each frame (the translation's order) and his drawing.
//!
//! Harry is played as two bodies on one set of bones: his lower body (legs and feet: `anim`, with its control state
//! and step) and his upper body (torso, arms, head: `upper`), each with its own animation and state; his state says
//! what he does (none: his bodies run their own states from the controls). Facts: the translation's actor/player
//! (mod.rs, update.rs, control.rs, movement.rs, lower_body.rs, animation.rs, sounds.rs) and actor/common.rs's
//! properties.

pub mod aim;
mod anims;
mod attack;
mod control;
mod damage;
mod land;
mod logic;
mod lower_body;
mod map_side;
mod map_states;
mod movement;
mod scripts;
mod sounds;
mod upper_body;
mod upper_weapon;
mod weapon;

use engine::Services;

use crate::World;
use crate::anim::ModelAnim;
use crate::physics::CollisionResult;

pub use anims::{Anims, MapKeyframes, anim_info, anim_info_mut, ask_keyframes, ask_keyframes_over, enter_map_anims, read_keyframes_over_map_set, read_map_keyframes, set_map_anim};
pub use control::Input;
pub use logic::{free_from_grab, replace_specials, reset_state};
pub use map_side::{pushed_by_boss, reset_collision, unfreeze, walk_path};
pub use movement::WallAhead;
pub use scripts::{
    freeze, lock_animation, map_animation_state, request_restart, set_script_state, standing_still, stop_moving,
    unequip_for_cutscene, unlock_animation,
};
pub use attack::{Beam, update_attack};
pub use upper_body::attacking;
pub use weapon::{HeldPart, attach_weapon, empty_hand, equip, held_part, load_weapon_sounds, restore_weapon, take_weapon_from_save};

/// Harry's state.
#[derive(Clone, Debug, Default)]
pub struct Harry {
    /// Where he is: x, y, z in 4096ths of a metre.
    pub position: [i32; 3],
    /// His health, 4.12 (at 0 or below he is dead).
    pub health: i32,
    /// How fast he moves, 4.12 metres a second.
    pub move_speed: i32,
    /// His heading (4096 to a turn).
    pub heading: i16,
    /// His rotation: x, y, z (4096 to a turn).
    pub rotation: [i16; 3],
    /// The heading he moves along (4096 to a turn).
    pub move_heading: i16,
    /// The controls don't move him.
    pub control_disabled: bool,
    /// His flags (`STEP_2_SOUNDED`, `STEP_1_SOUNDED`, ...).
    pub flags: i32,
    /// How loud his last footstep was (the monsters' test for noticing him scales it).
    pub step_loudness: u8,
    /// His collision shape.
    pub shape: crate::physics::Shape,
    /// His bones.
    pub bones: crate::anim::Bones,
    /// How fast he turns: x, y, z (4096 to a turn a second, by 16).
    pub rotation_speed: [i16; 3],
    /// How fast he falls (4.12 metres a second, down positive).
    pub fall_speed: i32,
    /// The character he targets, by its id in `w.chars` (none: none).
    pub target: Option<i32>,
    /// He aims his weapon (0 no).
    pub aiming: u8,
    /// His lower body's animation, and its control state and step in it.
    pub anim: ModelAnim,
    pub control_state: u8,
    pub state_step: u8,
    /// His upper body's.
    pub upper: Body,
    /// His state, and his upper and lower body's states.
    pub state: i32,
    pub upper_state: i32,
    pub lower_state: i32,
    /// His one anim table.
    pub anims: Anims,
    /// The map's special animations as a place has rewritten them for now (none: the map's own).
    pub special_anims: Option<Vec<crate::records::maps::SpecialAnim>>,
    /// The map's keyframe set for his map animations, and his weapon's for its animations (held: its file).
    pub keyframes: MapKeyframes,
    pub weapon_keyframes: MapKeyframes,
    /// What the controls ask of him this frame, and whether a move or an action button was pressed.
    pub input: Input,
    pub has_move_input: bool,
    pub has_action_input: bool,
    /// He changes between a walk and a run (his lower body holds his still pose until it links on).
    pub walk_run_change: bool,
    /// How far the move stick was pushed (the game's 128ths; 0: not by the stick).
    pub move_stick: u8,
    /// His turn this frame (16ths of the 4096 to a turn).
    pub turn: i32,
    /// The speed his state gives him this frame (4.12 metres a second).
    pub state_speed: i32,
    /// The speed his lower body's state sets (4.12 metres a second).
    pub speed: i16,
    /// The heading he moves along from his facing (4096 to a turn).
    pub heading_offset: i32,
    /// What stops his walk (1) or his walk backward (2).
    pub stop_flags: u8,
    /// How long he has been running (4.12 seconds), his running steps sounded, how long he has stood idle.
    pub exhaustion: i32,
    pub run_steps: i32,
    pub idle_time: i32,
    /// The heading he quick-turns from.
    pub quick_turn_heading: i16,
    /// How far he has run since he started running (4.12 metres).
    pub run_distance: i32,
    /// The ground height under him after his last move.
    pub ground_height: i32,
    /// What his last move gave back: the move made, the ground there, the ceiling.
    pub collision: CollisionResult,
    /// Where he was before his last move.
    pub previous_position: [i32; 3],
    /// What is in front of his feet.
    pub wall_ahead: WallAhead,
    /// The match held up (the map's script lights it; his right hand holds it).
    pub match_lit: bool,
    /// The attack that hit him (-1 none), its damage (4.12), its push (x, y, z) and the character that made it (its
    /// place in `w.chars`; -1 none).
    pub attack_received: i32,
    pub damage: i32,
    pub hit_push: [i32; 3],
    /// Split Head's push this frame kept for his move (x, z), the heading it turned him toward and how long it has pushed
    /// (map1_s05's boss, nothing elsewhere).
    pub boss_push: [i32; 2],
    pub boss_push_heading: i16,
    pub boss_push_time: i32,
    pub attacker: i32,
    /// The enemies holding him, front and back (their places in `w.chars`; -1 none).
    pub holders: [i32; 4],
    /// The hit kept while he changes between a walk and a run (-1 none).
    pub previous_hit: i32,
    /// He is dead; he takes no damage.
    pub dead: bool,
    pub damage_disabled: bool,
    /// Frozen (hurt, held by a script): how long, and the most before it ends.
    pub frozen: bool,
    pub frozen_time: i32,
    pub frozen_limit: i32,
    /// The motor weapons' power left (4.12 seconds).
    pub gas_timer: i32,
    /// The presses toward getting free of a grab.
    pub grab_release_time: i32,
    /// Where he is pulled to while pinned down (x, z).
    pub pin_point: [i32; 2],
    /// The map's special animation he plays (its place in the map's list).
    pub special: usize,
    /// His last fall was backward.
    pub fell_backward: bool,
    /// How far his upper body turns from his legs, about x and about y.
    pub flex_x: i16,
    pub flex_y: i16,
    /// The heading toward what he aims at.
    pub angle_to_target: i16,
    /// While a script holds him: the walk its states follow, a restart of his state asked, the map's speed and turn
    /// for him this frame.
    pub cutscene_walk: u8,
    pub restart_asked: u8,
    pub script_speed: i32,
    pub script_turn: i32,
    /// A script's walk along a path: its step, the point walked to, the heading to it and to the next, the distance to
    /// it last frame.
    pub walk: map_side::Walk,
    /// map0_s00's own collision result for his scripted moves.
    pub script_collision: CollisionResult,
    /// His aim and his attack's window.
    pub aim: aim::Aim,
}

/// One of Harry's bodies as it plays: its animation, its control state and step in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Body {
    pub anim: ModelAnim,
    pub control_state: u8,
    pub state_step: u8,
}

/// The first gun's weapon attack (the handgun's): the attacks from here on are the guns'.
pub(crate) const FIRST_GUN: i32 = crate::combat::weapons::attack::HANDGUN;

/// His flags: the second and the first footstep of a step cycle sounded.
pub const STEP_2_SOUNDED: i32 = 1 << 4;
pub const STEP_1_SOUNDED: i32 = 1 << 5;

/// His flags (player/mod.rs:155-163, lower_body.rs:56-60): the wall stop's on the right foot, a footstep sounded, his
/// flag 10, a sound of his animation sounded, he moves.
pub(crate) mod flag {
    /// Locked on with a gun (back to the lock after an attack), a shot fired in this attack's window, flag 2 (a
    /// sound or a hit made once in a window), the weapon raised past its start, switching targets, a gun's attack
    /// asked while aiming, his lower body carrying a melee attack on, a gun's attack asked before the aim was up,
    /// switching targets with the turn buttons.
    pub const UNK_0: i32 = 1;
    pub const SHOOTING: i32 = 1 << 1;
    pub const UNK_2: i32 = 1 << 2;
    pub const UNK_6: i32 = 1 << 6;
    pub const UNK_8: i32 = 1 << 8;
    pub const UNK_9: i32 = 1 << 9;
    pub const UNK_11: i32 = 1 << 11;
    pub const UNK_12: i32 = 1 << 12;
    pub const WALL_STOP_RIGHT: i32 = 1 << 3;
    pub const STEP_2_SOUNDED: i32 = super::STEP_2_SOUNDED;
    pub const STEP_1_SOUNDED: i32 = super::STEP_1_SOUNDED;
    pub const UNK_10: i32 = 1 << 10;
    pub const SOUND_PLAYED: i32 = 1 << 13;
    pub const MOVING: i32 = 1 << 15;
}

/// His states (player/mod.rs:100-118).
pub(crate) mod state {
    pub const NONE: i32 = 0;
    pub const COMBAT: i32 = 1;
    pub const IDLE: i32 = 2;
    pub const RUN_FORWARD: i32 = 54;
    pub const FALL_FORWARD: i32 = 3;
    pub const FALL_BACKWARD: i32 = 4;
    pub const KICK_ENEMY: i32 = 5;
    pub const STOMP_ENEMY: i32 = 6;
    pub const UNK_7: i32 = 7;
}

/// His upper body's states the lower body reads (player/mod.rs:121-130, lower_body.rs:47-53).
pub(crate) mod upper {
    pub const NONE: i32 = 0;
    pub const WALK_FORWARD: i32 = 1;
    pub const RUN_FORWARD: i32 = 2;
    pub const RUN_RIGHT: i32 = 6;
    pub const RUN_LEFT: i32 = 7;
    pub const TURN_RIGHT: i32 = 11;
    pub const TURN_LEFT: i32 = 12;
    pub const JUMP_BACKWARD: i32 = 13;
    pub const AIM: i32 = 19;
    pub const AIM_TARGET_LOCK: i32 = 20;
    pub const AIM_START: i32 = 21;
    pub const AIM_START_TARGET_LOCK: i32 = 22;
    pub const AIM_TARGET_LOCK_SWITCH: i32 = 23;
    pub const AIM_STOP: i32 = 24;
    pub const ATTACK: i32 = 25;
    pub const RELOAD: i32 = 26;
}

/// His lower body's states (lower_body.rs:16-45).
pub(crate) mod lower {
    pub const NONE: i32 = 0;
    pub const WALK_FORWARD: i32 = 1;
    pub const RUN_FORWARD: i32 = 2;
    pub const RUN_WALL_STOP: i32 = 3;
    pub const WALK_BACKWARD: i32 = 4;
    pub const SIDESTEP_RIGHT: i32 = 5;
    pub const SIDESTEP_LEFT: i32 = 6;
    pub const RUN_RIGHT: i32 = 7;
    pub const RUN_LEFT: i32 = 8;
    pub const QUICK_TURN_RIGHT: i32 = 9;
    pub const QUICK_TURN_LEFT: i32 = 10;
    pub const JUMP_BACKWARD: i32 = 11;
    pub const STUMBLE: i32 = 12;
    pub const RUN_LEFT_WALL_STOP: i32 = 13;
    pub const RUN_RIGHT_WALL_STOP: i32 = 14;
    pub const RUN_LEFT_STUMBLE: i32 = 15;
    pub const RUN_RIGHT_STUMBLE: i32 = 16;
    /// The aiming states from here on (each moving one the plain one plus 20), attacking, reloading.
    pub const AIM: i32 = 20;
    pub const AIM_WALK_FORWARD: i32 = 21;
    pub const AIM_WALK_BACKWARD: i32 = 24;
    pub const AIM_SIDESTEP_RIGHT: i32 = 25;
    pub const AIM_SIDESTEP_LEFT: i32 = 26;
    pub const AIM_RUN_LEFT: i32 = 28;
    pub const AIM_QUICK_TURN_RIGHT: i32 = 29;
    pub const AIM_QUICK_TURN_LEFT: i32 = 30;
    pub const UNK_31: i32 = 31;
    pub const ATTACK: i32 = 34;
    pub const RELOAD: i32 = 35;
}

/// Puts Harry in state `state`: both bodies' control state and step start over, his upper and lower body's states end
/// (player/mod.rs:415-423).
pub(crate) fn set_state(h: &mut Harry, state: i32) {
    h.state = state;
    h.state_step = 0;
    h.control_state = 0;
    h.upper.state_step = 0;
    h.upper.control_state = 0;
    h.upper_state = upper::NONE;
    h.lower_state = lower::NONE;
}

/// Harry's update, once a frame (update.rs:57-83): unless the frame takes no time, the damage he took, a walk/run
/// change's controls released, his state's logic (the map's scripted states while a script holds him), his move and
/// landing (the map's scripted move while a script holds him), both his animations and his upper body's turn.
pub fn update(w: &mut World, s: &mut Services<'_>) {
    if w.clock.delta_time != 0 {
        damage::receive_damage(w, s);
        let h = &mut w.harry;
        if h.walk_run_change {
            h.has_action_input = false;
            h.has_move_input = false;
            h.input.release();
        }
        if !w.harry.control_disabled {
            logic::update(w, s);
        } else {
            map_states::script_states(w, s);
        }
        if !w.harry.control_disabled {
            land::move_and_land(w);
        } else {
            map_side::script_move(w, s);
        }
        anims::animate(w, s);
        upper_body::turn_upper_body(w, s);
    }
    w.harry.boss_push = [0, 0];
}

/// Harry drawn, once a frame while he is shown.
pub fn draw(_w: &mut World, _s: &mut Services<'_>) {}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::{data, with_services, world};

    /// With his control off his frame runs no move and landing: his place before the move is not taken; with it on it
    /// is (update.rs:73-77).
    #[test]
    fn control_off_runs_no_move() {
        for disabled in [true, false] {
            let mut w = world(data());
            with_services(Path::new("/nonexistent"), |s| reset_state(&mut w, s));
            w.harry.bones.fit(1);
            (w.harry.control_disabled, w.harry.move_speed) = (disabled, 4096);
            w.harry.previous_position = [1, 2, 3];
            with_services(Path::new("/nonexistent"), |s| update(&mut w, s));
            let taken = w.harry.previous_position != [1, 2, 3];
            assert_eq!(taken, !disabled, "control disabled {disabled}");
        }
    }
}
