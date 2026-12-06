// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The reverb types' settings, read from the player's disc; and the named sound rules L3 finds.
//!
//! The reverb: the game sets type 1 at depth 20 at its start and keeps it (the alley's song and the title's confirm
//! sound play into it; the menus' move and back sounds do not ask for it). Type 1 is the only type the game ever sets;
//! only the depth changes later, per ambience (`reverb_depths`). The settings of all ten types sit in the sound library
//! linked into BODYPROG.BIN: each type's memory size in bytes (ten words), and each type's 32 settings (16 bits each,
//! 0x44 bytes a type). They are read here into our `ReverbSettings` (engine::mixer, which says how the reverberator
//! runs): distances in the memory's cells (a setting counts 4 of them; the memory moves one cell a step and holds
//! half its size in bytes), gains as 16-bit fractions of full (0x8000 is -1). Type 1 (a small room): its first echoes
//! 920 steps on the left and 1,072 on the right (42 and 49 ms at 22,050 steps a second); what it writes for the other
//! side is written over by its own side's before any echo reads it, so nothing crosses sides.
//!
//! What part 1's L3 line hears (owner.input, v1's capture with the owner's settings, against the new build's run):
//! - Sounds at once: at most one menu sound sounds at a time (each about 21 ms long, at least 13 frames apart), so no
//!   rule on sounds at once is found.
//! - The envelopes: the menu move sound (request 1305) matches v1's within about 2% in level for every millisecond
//!   of its 21 ms; the song player's tick rate has no song to be heard against in part 1.

use engine::mixer::{Diffuser, ReverbSettings};

/// BODYPROG's reverb tables, by byte offset in the file.
mod at {
    /// Each type's memory size in bytes, ten words.
    pub const SIZES: usize = 0x8_C8F0;
    /// Each type's 32 settings, 0x44 bytes a type.
    pub const SETTINGS: usize = 0x8_C91C;
}

/// The reverb types in the table.
const TYPES: usize = 10;
const TYPE_BYTES: usize = 0x44;

/// Memory cells a distance setting counts.
const CELLS: u32 = 4;

/// The places of a type's settings (16 bits each): the all-pass stages' spans (0, 1); the smoothing (2); the echoes'
/// gains (3-6); the reflection (7); the all-pass stages' gains (8, 9); then left and right in pairs: where the own
/// reflection is written (10), the first two echoes' distances (12, 14), where the own reflection is read (16), where
/// the other side's is written (18), the last two echoes' distances (20, 22), where the other side's is read (24, the
/// pair named by the side it is read for in the other order), where each all-pass stage writes (26, 28); the input's
/// gains (30).
mod place {
    pub const SPANS: usize = 0;
    pub const SMOOTHING: usize = 2;
    pub const ECHO_GAINS: usize = 3;
    pub const REFLECTION: usize = 7;
    pub const STAGE_GAINS: usize = 8;
    pub const OWN_TO: usize = 10;
    pub const ECHOES_1_2: [usize; 2] = [12, 14];
    pub const OWN_FROM: usize = 16;
    pub const CROSS_TO: usize = 18;
    pub const ECHOES_3_4: [usize; 2] = [20, 22];
    pub const CROSS_FROM: usize = 24;
    pub const STAGES_TO: [usize; 2] = [26, 28];
    pub const INPUT: usize = 30;
}

/// Every reverb type's settings from BODYPROG's bytes (already checked), by the game's type number.
pub(crate) fn reverb_settings(body: &[u8]) -> Result<Vec<(i32, ReverbSettings)>, String> {
    let get = |at: usize, len: usize| {
        body.get(at..at + len).ok_or_else(|| format!("BODYPROG is too short for the reverb table at byte {at}"))
    };
    let sizes = get(at::SIZES, 4 * TYPES)?;
    (0..TYPES)
        .map(|kind| {
            let size = u32::from_le_bytes(sizes[4 * kind..4 * kind + 4].try_into().unwrap());
            let raw = get(at::SETTINGS + kind * TYPE_BYTES, 64)?;
            let word = |n: usize| u16::from_le_bytes([raw[2 * n], raw[2 * n + 1]]);
            let gain = |n: usize| f32::from(word(n) as i16) / 32_768.0;
            let distance = |n: usize| u32::from(word(n)) * CELLS;
            let pair = |n: usize| [distance(n), distance(n + 1)];
            let s = ReverbSettings {
                memory: size / 2,
                input: [gain(place::INPUT), gain(place::INPUT + 1)],
                reflection: gain(place::REFLECTION),
                smoothing: gain(place::SMOOTHING),
                own_from: pair(place::OWN_FROM),
                own_to: pair(place::OWN_TO),
                cross_from: [distance(place::CROSS_FROM + 1), distance(place::CROSS_FROM)],
                cross_to: pair(place::CROSS_TO),
                echoes: [0, 1].map(|side| {
                    let [a, b] = place::ECHOES_1_2;
                    let [c, d] = place::ECHOES_3_4;
                    [distance(a + side), distance(b + side), distance(c + side), distance(d + side)]
                }),
                echo_gains: std::array::from_fn(|n| gain(place::ECHO_GAINS + n)),
                diffusers: [0, 1].map(|n| Diffuser {
                    to: pair(place::STAGES_TO[n]),
                    span: distance(place::SPANS + n),
                    gain: gain(place::STAGE_GAINS + n),
                }),
            };
            let places = s.own_from.iter().chain(&s.own_to).chain(&s.cross_from).chain(&s.cross_to).chain(s.echoes.iter().flatten());
            if let Some(far) = places.chain(s.diffusers.iter().flat_map(|d| &d.to)).find(|d| **d >= s.memory.max(1)) {
                return Err(format!("reverb type {kind}: a distance of {far} cells past its memory of {}", s.memory));
            }
            Ok((kind as i32, s))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::{program_file, test_disc};

    /// Type 1 as the header says: its memory, its first echoes 920 and 1,072 steps after where it writes, the input
    /// turned over at full; played through our reverb at 48,000, a sound on one side first heard there 42 and 49 ms on
    /// and never on the other side; the "off" type silent.
    #[test]
    fn type_1() {
        use engine_sound::{Ready, Reverb};
        use std::sync::Arc;

        let body = program_file(&test_disc().state, "1ST/BODYPROG.BIN").unwrap();
        let all = reverb_settings(&body).unwrap();
        assert_eq!(all.iter().map(|(k, _)| *k).collect::<Vec<_>>(), (0..10).collect::<Vec<_>>());
        let s = &all[1].1;
        assert_eq!(s.memory, 4960);
        assert_eq!(s.input, [-1.0, -1.0]);
        assert_eq!([s.own_to[0] - s.echoes[0][0], s.own_to[1] - s.echoes[1][0]], [920, 1072]);
        assert_eq!((s.echo_gains[2], s.echo_gains[3]), (0.0, 0.0));
        assert!(all[0].1.echo_gains.iter().chain(&all[0].1.input).all(|g| *g == 0.0));
        for (side, ms) in [(0, 42.0), (1, 49.0)] {
            let mut r = Reverb::default();
            r.set(Arc::new(Ready::new(s, 48_000)), 1.0, 1.0);
            let heard: Vec<(f32, f32)> =
                (0..48_000).map(|n| if side == 0 { r.next(f32::from(n == 0), 0.0) } else { r.next(0.0, f32::from(n == 0)) }).collect();
            let (own, other): (Vec<f32>, Vec<f32>) = heard.iter().map(|(l, r)| if side == 0 { (*l, *r) } else { (*r, *l) }).unzip();
            let peak = own.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let first = own.iter().position(|v| v.abs() > 0.1 * peak).unwrap() as f64 / 48.0;
            assert!((first - ms).abs() < 1.0, "side {side}: first heard {first} ms");
            assert!(other.iter().all(|v| *v == 0.0), "side {side}: heard across");
        }
    }
}
