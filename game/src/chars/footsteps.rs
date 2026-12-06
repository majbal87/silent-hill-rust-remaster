// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The footsteps (decision CHARSIN (c)): which sound the ground makes where Harry stands and its two pitches, Harry's
//! two steps at their keyframes, and a story character's two steps. The maths, branches, order and values are the
//! translation's (actor/player/sounds.rs:79-183, actor/common.rs:748-772).

use engine::Services;

use crate::World;
use crate::harry::{STEP_1_SOUNDED, STEP_2_SOUNDED};
use crate::sound::requests::play_pitched_at;

/// Ground kinds.
mod ground {
    pub const KIND_1: i32 = 1;
    pub const KIND_2: i32 = 2;
    pub const GRASS: i32 = 3;
    pub const KIND_4: i32 = 4;
    pub const KIND_5: i32 = 5;
    pub const KIND_6: i32 = 6;
    pub const KIND_8: i32 = 8;
    pub const KIND_9: i32 = 9;
    pub const KIND_10: i32 = 10;
    pub const KIND_11: i32 = 11;
}

/// The footstep sounds.
mod step {
    pub const CONCRETE: i32 = 1311;
    pub const GRASS: i32 = 1312;
    pub const STEP_1313: i32 = 1313;
    pub const STEP_1330: i32 = 1330;
    pub const STEP_1331: i32 = 1331;
    pub const METAL: i32 = 1332;
    pub const STEP_1346: i32 = 1346;
    pub const STEP_1388: i32 = 1388;
    pub const STEP_1389: i32 = 1389;
    pub const STEP_1543: i32 = 1543;
    pub const STEP_1557: i32 = 1557;
    pub const STEP_1565: i32 = 1565;
    pub const STEP_1600: i32 = 1600;
    pub const STEP_1608: i32 = 1608;
}

/// The maps whose places sound otherwise (the game's map numbers).
mod map {
    pub const MAP0_S02: i32 = 2;
    pub const MAP2_S00: i32 = 10;
    pub const MAP4_S02: i32 = 24;
    pub const MAP4_S03: i32 = 25;
    pub const MAP6_S00: i32 = 33;
    pub const MAP6_S01: i32 = 34;
    pub const MAP6_S02: i32 = 35;
    pub const MAP6_S04: i32 = 37;
}

/// Harry's anim statuses whose footsteps are quiet: his sidesteps and turns.
const QUIET_STEPS: [i32; 4] = [13, 11, 25, 27];

/// A story character's step flags: its second and first footstep played.
pub(super) const NPC_STEP_2_PLAYED: i32 = 1 << 4;
pub(super) const NPC_STEP_1_PLAYED: i32 = 1 << 5;

/// The footstep sound of ground kind `ground` where Harry stands, and two random pitches (the sound's, a second): by
/// the ground's kind, then the places of some maps that sound otherwise; harder ground (kinds 5, 6, 10, 11) varies
/// less. Both pitches are drawn from the random numbers whoever asks (sounds.rs:79-147).
pub fn footstep_sound(w: &mut World, ground: i8) -> (i32, i8, i8) {
    let ground = ground as i32;
    let [hx, hy, hz] = w.harry.position;
    let within = |x0: i32, x1: i32, z0: i32, z1: i32| hx >= x0 && hx <= x1 && hz >= z0 && hz <= z1;
    let map = w.save.map;
    let mut sound = match ground {
        ground::KIND_8 => {
            if map == map::MAP2_S00 && within(0x5F000, 0x69000, -0x21000, -0x1C000) {
                step::STEP_1389
            } else {
                step::STEP_1330
            }
        }
        ground::GRASS => step::GRASS,
        ground::KIND_4 => step::STEP_1313,
        ground::KIND_5 if map == map::MAP4_S02 => step::STEP_1543,
        ground::KIND_5 => step::STEP_1557,
        ground::KIND_6 | ground::KIND_10 | ground::KIND_11 => step::METAL,
        ground::KIND_9 if map == map::MAP0_S02 => step::STEP_1388,
        ground::KIND_9 => step::STEP_1331,
        ground::KIND_2 => step::STEP_1389,
        _ => step::CONCRETE,
    };
    let in_map6_s00_spots = || {
        within(-0xA0199, -0x9E800, 0x1ACCC, 0x1B666)
            || within(-0xA0199, -0x9E800, 0x10CCC, 0x11800)
            || within(-0xAA000, -0xA5CCC, -0x10666, -58777)
            || within(-0xACB33, -0xAAE66, -0x18E66, -0x15400)
            || within(-0xAA47A, -0xA5D99, -0x23666, -0x22599)
    };
    match map {
        map::MAP6_S02 => match w.save.room {
            20 if hy > 0 => sound = step::STEP_1346,
            21 if ground != ground::KIND_1 => sound = step::STEP_1346,
            _ => {}
        },
        map::MAP4_S03 => {
            if hx >= 0xA5000 && hz >= 0x3A800 && hz <= 0x3D800 || hx <= 0x70199 && hz >= -0x65733 && hz <= -0x62800 {
                sound = step::STEP_1565;
            }
            // Map 4-3 goes on to map 6-0's places, as the game's does.
            if in_map6_s00_spots() {
                sound = step::STEP_1600;
            }
        }
        map::MAP6_S00 => {
            if in_map6_s00_spots() {
                sound = step::STEP_1600;
            }
        }
        map::MAP6_S01 => {
            if w.save.room == 18 {
                sound = step::STEP_1608;
            }
        }
        map::MAP6_S04 => sound = step::METAL,
        _ => {}
    }
    let random = &mut w.random;
    let (pitch, pitch_2) = if matches!(ground, ground::KIND_5 | ground::KIND_6 | ground::KIND_10 | ground::KIND_11) {
        let pitch = random.next_15_bits() % 8 - 4;
        (pitch, random.next_15_bits() % 16 + 56)
    } else {
        let pitch = random.next_15_bits() % 32 - 16;
        (pitch, random.next_15_bits() % 64 + 32)
    };
    (sound, pitch as i8, pitch_2 as i8)
}

/// Harry's two footsteps while the walking character plays anim status `status` (`now`: its status and keyframe this
/// frame, `at` where it is): sound `sound` at pitch `pitch` once when the keyframe reaches `keyframe_2`, once when it
/// reaches `keyframe_1`, each again after the keyframe falls back below, by Harry's step flags; louder for a high
/// pitch, quiet for a sidestep or a turn. The step's loudness when one sounded (sounds.rs:155-183).
#[allow(clippy::too_many_arguments)]
pub fn play_footsteps(
    w: &mut World,
    s: &mut Services<'_>,
    now: (i32, i32),
    at: [i32; 3],
    status: i32,
    keyframe_1: i32,
    keyframe_2: i32,
    sound: i32,
    pitch: i8,
) -> Option<u8> {
    let (anim_status, keyframe) = now;
    if anim_status != status {
        return None;
    }
    for (step_keyframe, sounded) in [(keyframe_2, STEP_2_SOUNDED), (keyframe_1, STEP_1_SOUNDED)] {
        if keyframe >= step_keyframe {
            if w.harry.flags & sounded == 0 {
                let (volume, loudness) = if pitch as i32 >= 32 {
                    (128, 64)
                } else if QUIET_STEPS.contains(&status) {
                    (24, 0)
                } else {
                    (64, 16)
                };
                play_pitched_at(w, s, sound, at, volume, pitch);
                w.harry.flags |= sounded;
                return Some((pitch as i32 + loudness) as u8);
            }
        } else {
            w.harry.flags &= !sounded;
        }
    }
    None
}

/// A story character's two footsteps while it plays anim status `status`: sound `sound` at half volume and pitch
/// `pitch` once when its keyframe reaches `keyframe_2`, once when it reaches `keyframe_1`, each again after the
/// keyframe falls back below, by its own step flags. Whether a step sounded (common.rs:748-772).
#[allow(clippy::too_many_arguments)]
pub(super) fn npc_footsteps(
    w: &mut World,
    s: &mut Services<'_>,
    who: usize,
    status: i32,
    keyframe_1: i32,
    keyframe_2: i32,
    sound: i32,
    pitch: i32,
) -> bool {
    let c = &w.chars.list[who];
    if c.anim.status as i32 != status {
        return false;
    }
    for (step_keyframe, played) in [(keyframe_2, NPC_STEP_2_PLAYED), (keyframe_1, NPC_STEP_1_PLAYED)] {
        let c = &mut w.chars.list[who];
        if c.anim.keyframe as i32 >= step_keyframe {
            if c.npc.flags & played == 0 {
                let at = c.position;
                play_pitched_at(w, s, sound, at, 128, pitch as i8);
                w.chars.list[who].npc.flags |= played;
                return true;
            }
        } else {
            c.npc.flags &= !played;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::{data, with_services, world};

    /// The sound by the ground and the two pitches from the random numbers: from seed 0 the next two 15-bit values are
    /// 7735 and 9128, so on concrete or grass 7735 % 32 - 16 = 7 and 9128 % 64 + 32 = 72, on metal (kind 6)
    /// 7735 % 8 - 4 = 3 and 9128 % 16 + 56 = 64; map 6-4 sounds metal on any ground.
    #[test]
    fn sound_and_pitches_by_ground() {
        let mut w = world(data());
        for (ground, want) in [(0, (1311, 7, 72)), (3, (1312, 7, 72)), (6, (1332, 3, 64)), (9, (1331, 7, 72)), (8, (1330, 7, 72))] {
            w.random.seed = 0;
            assert_eq!(footstep_sound(&mut w, ground), want, "ground {ground}");
        }
        w.save.map = map::MAP6_S04;
        w.random.seed = 0;
        assert_eq!(footstep_sound(&mut w, 3), (1332, 7, 72));
    }

    /// Every footstep sound the ground can give is one the controller feel has a line for (the owner, Nov 27: no
    /// ground silent in the grips).
    #[test]
    fn every_footstep_has_a_line() {
        let all = [
            step::CONCRETE,
            step::GRASS,
            step::STEP_1313,
            step::STEP_1330,
            step::STEP_1331,
            step::METAL,
            step::STEP_1346,
            step::STEP_1388,
            step::STEP_1389,
            step::STEP_1543,
            step::STEP_1557,
            step::STEP_1565,
            step::STEP_1600,
            step::STEP_1608,
        ];
        for id in all {
            assert!(crate::input::feel::SOUNDS.iter().any(|s| i32::from(s.id) == id), "sound {id}");
        }
    }

    /// Harry's steps: at keyframe 10 of status 5 with steps at 10 and 20, the first sounds (pitch 7 + 16), not again
    /// while held; at 20 the second (high pitch 40: + 64); back below 10 both clear.
    #[test]
    fn harry_steps_at_their_keyframes() {
        let mut w = world(data());
        with_services(Path::new("/nonexistent"), |s| {
            assert_eq!(play_footsteps(&mut w, s, (4, 10), [0; 3], 5, 10, 20, 1311, 7), None, "another status");
            assert_eq!(play_footsteps(&mut w, s, (5, 10), [0; 3], 5, 10, 20, 1311, 7), Some(23));
            assert_eq!(w.harry.flags, STEP_1_SOUNDED);
            assert_eq!(play_footsteps(&mut w, s, (5, 12), [0; 3], 5, 10, 20, 1311, 7), None);
            assert_eq!(play_footsteps(&mut w, s, (5, 20), [0; 3], 5, 10, 20, 1311, 40), Some(104));
            assert_eq!(w.harry.flags, STEP_1_SOUNDED | STEP_2_SOUNDED);
            assert_eq!(play_footsteps(&mut w, s, (5, 2), [0; 3], 5, 10, 20, 1311, 7), None);
            assert_eq!(w.harry.flags, 0);
            // A sidestep's step is quiet: loudness the pitch alone.
            assert_eq!(play_footsteps(&mut w, s, (13, 10), [0; 3], 13, 10, 20, 1311, 7), Some(7));
        });
    }
}
