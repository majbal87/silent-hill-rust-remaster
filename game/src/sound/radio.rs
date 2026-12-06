// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The radio's static (the facts of Version 1's actor/common.rs:575-733, audio/sfx.rs:415-445, Version 2's copies):
//! two channels of static follow the nearest enemies Harry's pocket radio hears. Each step the characters' update
//! keeps the three nearest enemies within 32 metres (with health, not hidden from the radio, and in a small interior
//! only in the same 40-metre chunk as Harry); the two channels keep following the enemies they followed if those are
//! still among the two nearest, and a free channel takes the nearest not followed yet; each channel starts its loop
//! when it finds an enemy, moves it in the stereo field and makes it louder as the enemy comes closer (quieter
//! outdoors), and stops it when it has no enemy left.
//!
//! How many enemies are heard is what ducks the music (the radio on and at least one heard: `radio_hears`).
//!
//! Fixed numbers here, who decided them: the sounds 1321 and 1322, the 32 metres, the three kept, the two channels, the
//! loudness (the root of the distance over 256, halved outdoors), the 40-metre chunks, "radio on" (bit 0 of the
//! save's item toggles): the game's.

use engine::Services;

use crate::chars::NO_RADIO_STATIC;
use crate::maths::{self, Vector};
use crate::sound::requests;
use crate::World;

/// The radio's two static loops.
const RADIO_STATIC: i32 = 1321;
/// The radio on, in the save's item toggles.
const RADIO_ON: u32 = 1;
/// The channels, and the enemies kept for them.
const CHANNELS: usize = 2;
const KEPT: usize = 3;
/// The radio hears no further: 32 metres, squared.
const FURTHEST: i32 = 32 * 32;

/// An enemy the radio hears: which character (-1: none), its squared distance (whole metres), its place on the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Near {
    pub npc: i32,
    pub distance: i32,
    pub x: i32,
    pub z: i32,
}

impl Default for Near {
    fn default() -> Near {
        Near { npc: -1, distance: FURTHEST, x: 0, z: 0 }
    }
}

/// The nearest enemies kept this step, nearest first.
pub type Nearest = [Near; KEPT];

/// A channel of static: the enemy it followed last step and follows now (characters, -1 none), and which of the
/// nearest that is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Channel {
    pub previous: i32,
    pub npc: i32,
    pub nearest: i32,
}

/// Which 40-metre chunk `x` (4.12) is in, counted from 160 metres below 0 (the chunk grid of a small interior).
fn chunk_band(x: i32) -> i32 {
    x.wrapping_add(0xA_0000) / 0x2_8000
}

/// Enemy `npc` (its `health`, `flags`, `position`, squared `distance` from Harry) considered by the radio: kept among
/// the nearest if it has health, is not hidden from the radio and is near enough, the farther ones moved down; in a
/// small interior only in the same chunk as Harry. Runs for each enemy, before it may go for being too far.
#[allow(clippy::too_many_arguments)]
pub fn consider(nearest: &mut Nearest, npc: i32, health: i32, flags: i16, position: Vector, harry: Vector, distance: i32, small_interior: bool) {
    for j in 0..KEPT {
        if health <= 0 || flags & NO_RADIO_STATIC != 0 || distance as u32 >= nearest[j].distance as u32 {
            continue;
        }
        if small_interior && (chunk_band(position[0]) != chunk_band(harry[0]) || chunk_band(position[2]) != chunk_band(harry[2])) {
            continue;
        }
        for m in (j + 1..KEPT).rev() {
            nearest[m] = nearest[m - 1];
        }
        nearest[j] = Near { npc, distance, x: position[0], z: position[2] };
        break;
    }
}

/// Which of the two nearest enemies is character `npc`, or -1.
fn nearest_index_of(nearest: &Nearest, npc: i32) -> i32 {
    (0..CHANNELS).find(|&i| nearest[i].npc == npc).map_or(-1, |i| i as i32)
}

/// The first of the two nearest enemies no channel follows yet, now followed, or -1.
fn follow_next_nearest(nearest: &Nearest, followed: &mut [i32; CHANNELS], count: &mut usize) -> i32 {
    for (i, near) in nearest.iter().take(CHANNELS).enumerate() {
        if near.npc == -1 {
            break;
        }
        if !followed[..*count].contains(&near.npc) {
            followed[*count] = near.npc;
            *count += 1;
            return i as i32;
        }
    }
    -1
}

/// The two channels follow no enemy (at the start of each map and room).
pub fn reset(w: &mut World) {
    for channel in &mut w.sound.requests.radio_noise {
        channel.nearest = -1;
        channel.npc = -1;
    }
}

/// The radio's step after the characters' update: how many enemies are heard; with the radio on, the channels follow
/// them and their loops start, follow or stop.
pub fn update(w: &mut World, s: &mut Services<'_>, nearest: &Nearest, outdoors: bool) {
    let heard = nearest.iter().rposition(|n| n.npc != -1).map_or(0, |i| i + 1);
    let on = w.save.item_toggles & RADIO_ON != 0;
    w.sound.requests.radio_hears = heard > 0 && on;
    if !on {
        return;
    }
    let mut followed = [-1; CHANNELS];
    let mut count = 0;
    for l in 0..CHANNELS {
        let channel = &mut w.sound.requests.radio_noise[l];
        let index = if channel.npc == -1 { -1 } else { nearest_index_of(nearest, channel.npc) };
        if index >= 0 {
            channel.nearest = index;
            followed[count] = channel.npc;
            count += 1;
        } else {
            channel.npc = -1;
        }
    }
    for l in 0..CHANNELS {
        let channel = &mut w.sound.requests.radio_noise[l];
        if channel.npc == -1 {
            let index = follow_next_nearest(nearest, &mut followed, &mut count);
            channel.nearest = index;
            channel.npc = if index != -1 { nearest[index as usize].npc } else { -1 };
        }
    }
    for l in 0..CHANNELS {
        let sound = RADIO_STATIC + l as i32;
        let Channel { previous, npc, nearest: index } = w.sound.requests.radio_noise[l];
        if previous == -1 {
            if npc >= 0 {
                requests::request(w, s, sound);
            }
        } else if npc >= 0 {
            let entry = nearest[index as usize];
            let balance = requests::stereo_balance(w, [entry.x, 0, entry.z]);
            let mut loudness = maths::sqrt12((entry.distance << 12) as u32) as i32 >> 8;
            if outdoors {
                loudness >>= 1;
            }
            requests::update_playing(w, s, sound as u16, balance as i8, loudness.clamp(0, 255) as u8, 0);
        } else {
            requests::stop(w, s, sound);
        }
        w.sound.requests.radio_noise[l].previous = npc;
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::with_services;

    fn near(npc: i32, distance: i32) -> Near {
        Near { npc, distance, x: 0, z: 0 }
    }

    /// The enemies heard are kept nearest first, at most three; one with no health or hidden from the radio is not.
    #[test]
    fn nearest_first() {
        let mut nearest = Nearest::default();
        let harry = [0; 3];
        consider(&mut nearest, 3, 100, 0, [0; 3], harry, 100, false);
        consider(&mut nearest, 5, 100, 0, [0; 3], harry, 25, false);
        consider(&mut nearest, 2, 100, 0, [0; 3], harry, 400, false);
        consider(&mut nearest, 4, 100, 0, [0; 3], harry, 16, false);
        consider(&mut nearest, 9, 0, 0, [0; 3], harry, 4, false);
        consider(&mut nearest, 8, 100, NO_RADIO_STATIC, [0; 3], harry, 4, false);
        assert_eq!(nearest.map(|n| n.npc), [4, 5, 3]);
        assert_eq!(nearest.map(|n| n.distance), [16, 25, 100]);
    }

    /// In a small interior an enemy in another chunk is not heard.
    #[test]
    fn a_small_interior_hears_its_own_chunk() {
        let mut nearest = Nearest::default();
        consider(&mut nearest, 1, 100, 0, [0x3_0000, 0, 0], [0, 0, 0], 10, true);
        assert_eq!(nearest[0].npc, -1);
        consider(&mut nearest, 2, 100, 0, [0x1000, 0, 0], [0, 0, 0], 10, true);
        assert_eq!(nearest[0].npc, 2);
    }

    /// The radio off: nothing follows; no enemy heard: not heard.
    #[test]
    fn the_radio_off_hears_nothing() {
        let mut w = World::default();
        let mut nearest = Nearest::default();
        nearest[0] = near(1, 25);
        with_services(Path::new("/nonexistent"), |s| update(&mut w, s, &nearest, true));
        assert!(!w.sound.requests.radio_hears);
        assert_eq!(w.sound.requests.radio_noise, [Channel::default(); 2]);
    }

    /// With the radio on: two enemies, two channels; the first enemy goes, its channel takes the next.
    #[test]
    fn channels_follow_the_two_nearest() {
        let mut w = World::default();
        w.save.item_toggles = RADIO_ON;
        reset(&mut w);
        w.sound.requests.radio_noise[0].previous = -1;
        w.sound.requests.radio_noise[1].previous = -1;
        let mut nearest = Nearest::default();
        nearest[0] = near(7, 25);
        nearest[1] = near(3, 36);
        with_services(Path::new("/nonexistent"), |s| update(&mut w, s, &nearest, false));
        assert!(w.sound.requests.radio_hears);
        let noise = w.sound.requests.radio_noise;
        assert_eq!((noise[0].npc, noise[0].nearest, noise[0].previous), (7, 0, 7));
        assert_eq!((noise[1].npc, noise[1].nearest, noise[1].previous), (3, 1, 3));
        // Enemy 7 gone: channel 0 free, enemy 3 now nearest kept by channel 1; nobody left for channel 0.
        let mut nearest = Nearest::default();
        nearest[0] = near(3, 36);
        with_services(Path::new("/nonexistent"), |s| update(&mut w, s, &nearest, false));
        let noise = w.sound.requests.radio_noise;
        assert_eq!((noise[0].npc, noise[1].npc, noise[1].nearest), (-1, 3, 0));
    }

    /// The loudness: the root of the squared distance (in 4.12) over 256; halved outdoors.
    #[test]
    fn farther_is_quieter() {
        assert_eq!(maths::sqrt12((36 << 12) as u32) as i32 >> 8, 96);
    }
}
