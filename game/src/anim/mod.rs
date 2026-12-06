// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The characters' animations (decision MOVE): the animation a model plays and how each of its statuses plays it
//! (`playback`), the bones the keyframes set and their world matrices (`bones`), a model's skeleton of parts
//! (`skeleton`), and the cutscene tracks that move the characters and the camera (`cutscene`). The rules, maths,
//! branches and values are the translation's (port/v2/native/src/anim: playback.rs, bones.rs, skeleton.rs, anm.rs,
//! dms.rs); the state is our own, held by the system that owns the model (Harry, the characters).
//!
//! Units: time on the timeline in 1/4096 keyframes (4096 one keyframe), a speed in 1/4096 keyframes a second at 30
//! frames a second (times the frame's time step, `Clock::delta_time`, shifted down by 12), a blend in 1/4096.

pub mod bones;
pub mod cutscene;
pub mod playback;
pub mod skeleton;

pub use bones::{Bone, Bones};
pub use playback::{Pose, duration, init_bones, play, set_pose};
pub use skeleton::{Node, Parts, Skeleton};

/// The animation a model plays: its status (bit 0 active, bits 1-7 the animation), the first status of Harry's map
/// animations (from it on they come from the map's table), whether it moves on (`unlocked`) and is drawn (`visible`),
/// where it is on the timeline, its keyframe and its blend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModelAnim {
    pub status: u8,
    pub map_status_start: u8,
    pub unlocked: bool,
    pub visible: bool,
    pub time: i32,
    pub keyframe: i16,
    pub alpha: i16,
}

impl ModelAnim {
    /// Whether the bones are set this frame: the animation moves on or the model is drawn (playback.rs:36).
    pub fn sets_bones(&self) -> bool {
        self.unlocked || self.visible
    }
}

/// How an anim status plays: once through, in a loop, or a linear blend between two keyframes (the game's tables name
/// no other; the translation's fourth, an eased blend, is called by no code: playback.rs:297-301).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    Once,
    Loop,
    BlendLinear,
}

/// An anim status's speed: a constant, or what the model's own speed function gives (Harry's, from his state and the
/// controller), asked only on a frame the animation moves on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duration {
    Constant(i32),
    Variable,
}

/// How one anim status plays: its playback, its status and the status it links to when done, its speed and its
/// keyframe range (the start sometimes -1: a blend from the model's keyframe).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimInfo {
    pub playback: Playback,
    pub status: u8,
    pub link_status: u8,
    pub duration: Duration,
    pub start_keyframe: i16,
    pub end_keyframe: i16,
}

/// Where an animation is, by its anim info (the game's playback states): playing once through and not at its last
/// keyframe yet, played once through to it, a blend, neither.
pub const PLAYBACK_ACTIVE: i32 = 0;
pub const PLAYBACK_END: i32 = 1;
pub const PLAYBACK_BLEND: i32 = -2;
pub const PLAYBACK_INVALID: i32 = -1;

/// Where `anim` is by its anim info `info` (the translation's actor/common.rs:1047-1066 for a character, player/scripts.rs for Harry): played
/// once through, it has ended when its keyframe is the last in the direction it plays (the first when its speed, asked
/// of `speed` for a variable one, is not above 0), else it is playing; a linear blend; neither.
pub fn playback_state(anim: &ModelAnim, info: &AnimInfo, speed: &mut dyn FnMut() -> i32) -> i32 {
    match info.playback {
        Playback::Once => {
            let last = if duration(info, speed) > 0 { info.end_keyframe } else { info.start_keyframe };
            if anim.keyframe == last { PLAYBACK_END } else { PLAYBACK_ACTIVE }
        }
        Playback::BlendLinear => PLAYBACK_BLEND,
        Playback::Loop => PLAYBACK_INVALID,
    }
}

/// The anim info of the status `anim` plays: from the map's table (`map_infos`, when the model has one) for a status
/// at or past its map statuses' start, else from its own table (playback.rs:139-147).
pub fn current_info<'a>(anim: &ModelAnim, infos: &'a [AnimInfo], map_infos: Option<&'a [AnimInfo]>) -> &'a AnimInfo {
    let status = anim.status as usize;
    let map_start = anim.map_status_start as usize;
    match map_infos {
        Some(map) if status >= map_start => &map[status - map_start],
        _ => &infos[status],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(status: u8) -> AnimInfo {
        AnimInfo { playback: Playback::Loop, status, link_status: status, duration: Duration::Constant(0), start_keyframe: 0, end_keyframe: 0 }
    }

    /// Harry's map statuses come from the map's table: status 80 with map statuses from 76 is the map's fifth entry.
    #[test]
    fn current_info_by_table() {
        let own: Vec<AnimInfo> = (0..90).map(info).collect();
        let map: Vec<AnimInfo> = (200..210).map(info).collect();
        let mut anim = ModelAnim { status: 80, map_status_start: 76, ..ModelAnim::default() };
        assert_eq!(current_info(&anim, &own, Some(&map)).status, 204);
        assert_eq!(current_info(&anim, &own, None).status, 80);
        anim.status = 75;
        assert_eq!(current_info(&anim, &own, Some(&map)).status, 75);
    }

    /// Played once forward it ends at its last keyframe, backward (a speed not above 0) at its first; a variable
    /// speed is asked; a blend is a blend; a loop is neither.
    #[test]
    fn playback_states() {
        let once = |duration| AnimInfo { playback: Playback::Once, status: 3, link_status: 3, duration, start_keyframe: 10, end_keyframe: 20 };
        let at = |keyframe| ModelAnim { keyframe, ..ModelAnim::default() };
        let forward = once(Duration::Constant(4096));
        assert_eq!(playback_state(&at(20), &forward, &mut || 0), PLAYBACK_END);
        assert_eq!(playback_state(&at(19), &forward, &mut || 0), PLAYBACK_ACTIVE);
        let backward = once(Duration::Constant(-4096));
        assert_eq!(playback_state(&at(10), &backward, &mut || 0), PLAYBACK_END);
        assert_eq!(playback_state(&at(20), &backward, &mut || 0), PLAYBACK_ACTIVE);
        let variable = once(Duration::Variable);
        assert_eq!(playback_state(&at(20), &variable, &mut || 1), PLAYBACK_END);
        assert_eq!(playback_state(&at(10), &variable, &mut || 0), PLAYBACK_END);
        let blend = AnimInfo { playback: Playback::BlendLinear, ..forward };
        assert_eq!(playback_state(&at(0), &blend, &mut || 0), PLAYBACK_BLEND);
        assert_eq!(playback_state(&at(0), &info(1), &mut || 0), PLAYBACK_INVALID);
    }
}
