// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Harry's sounds (decision SOUND3D; translation actor/player/sounds.rs:189-217): the sounds of his animations other
//! than his footsteps, each played once at its keyframe and saying how loud he was. His footsteps by the ground are
//! the characters' shared code (`chars::footstep_sound`, `chars::play_footsteps`, decision CHARSIN), played by his
//! lower body.

use engine::Services;

use super::flag;
use crate::{World, sound};

/// Sounds with their own volume and flags (sounds.rs:37-46).
const STUMBLE_0: i32 = 1314;
const UNK_1316: i32 = 1316;
const UNK_1318: i32 = 1318;
const UNK_1319: i32 = 1319;
const STUMBLE_1: i32 = 1333;
const UNK_1283: i32 = 1283;
const UNK_1626: i32 = 1626;
const UNK_1628: i32 = 1628;
const UNK_1638: i32 = 1638;

/// Sound flags: none, mono, no fall-off with distance.
const NO_FLAGS: i32 = 0;
const MONO: i32 = 1;
const NO_DISTANCE_FALLOFF: i32 = 2;

/// Sound `sound` played at Harry's place once while his lower body's animation `status` reaches `keyframe` (again
/// after it falls back below), at that sound's volume and flags; his step loudness set for the sounds that set it.
/// Whether it sounded (sounds.rs:189-217; called by his states and upper body).
pub(super) fn play_animation_sound(w: &mut World, s: &mut Services<'_>, status: u8, keyframe: i32, sound: i32) -> bool {
    let h = &mut w.harry;
    if h.anim.status != status {
        return false;
    }
    if (h.anim.keyframe as i32) < keyframe {
        h.flags &= !flag::SOUND_PLAYED;
        return false;
    }
    if h.flags & flag::SOUND_PLAYED != 0 {
        return false;
    }
    // The volume, flags and how loud Harry was (none: left as it was).
    let (volume, flags, loudness) = match sound {
        STUMBLE_0 | UNK_1316 | UNK_1318 | UNK_1319 | STUMBLE_1 => (0x80, NO_FLAGS, Some(0x40)),
        UNK_1283 => (0xC8, NO_DISTANCE_FALLOFF, Some(0)),
        UNK_1628 => (0x40, MONO, None),
        UNK_1626 => (0xFF, MONO, None),
        UNK_1638 => (0xFF, NO_DISTANCE_FALLOFF, None),
        _ => (0x40, NO_DISTANCE_FALLOFF, Some(0)),
    };
    let at = h.position;
    sound::requests::play_at(w, s, sound, at, volume, flags);
    if let Some(loudness) = loudness {
        w.harry.step_loudness = loudness;
    }
    w.harry.flags |= flag::SOUND_PLAYED;
    true
}
