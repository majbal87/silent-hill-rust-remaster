// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Each tone's attack, decay, sustain and release values turned into our segments with the same curve (U2).
//!
//! The tone's values, as the bank file holds them in two 16-bit words (a fact of the file):
//!
//! ```text
//! first word   bit 15 attack exponential; bits 14-8 attack rate (0-127); bits 7-4 decay rate (0-15);
//!              bits 3-0 sustain level (0-15)
//! second word  bit 15 sustain exponential; bit 14 sustain falling; bits 12-6 sustain rate (0-127);
//!              bit 5 release exponential; bits 4-0 release rate (0-31)
//! ```
//!
//! How the original's envelope moves, as heard (the facts the conversion keeps): the level runs from silence to
//! full in 32,768 steps, moving 44,100 times a second. A 7-bit rate is a shift (its top 5 bits) and a step (its low 2
//! bits): a rising move is 7 - step, a falling one 8 - step (decay and release always step 0); below shift 11 the move
//! is that many times 2^(11 - shift) each 1/44,100 s, from shift 11 it is that many every 2^(shift - 11) of them (at
//! most 2^15). Decay and release rates are their 4 and 5 bits times 4. The attack ends at full and the decay always
//! falls exponentially, to the sustain level (n + 1) / 16; the sustain then rises to full or falls to silence; the
//! release falls to silence. An exponential rise moves at a quarter of its speed from three quarters up; an
//! exponential fall moves by its move times the level, rounded away from zero: half a step more on average, so it
//! heads for 1 / (2 x move) below silence, and never less than one step, so below 1 / move it falls one step a move
//! (a straight line). The attack's and sustain's rate 127 and the release's 31 never move.
//!
//! Our segments carry the same curves in seconds (engine::mixer's envelope): a falling exponential gets its own
//! floor, 1 / (2 x move), and the same time constant, FULL / move moves; its knee (twice the floor) is 1 / move and
//! the straight line below it falls one step a move, so its tail ends where the original's does.

use engine::mixer::{Curve, Envelope, Segment};

/// A tone's attack, decay, sustain and release values as the bank holds them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ToneEnvelope {
    pub(crate) attack_exponential: bool,
    /// 0-127, 127 never.
    pub(crate) attack_rate: u8,
    /// 0-15.
    pub(crate) decay_rate: u8,
    /// 0-15: the decay ends at (n + 1) / 16.
    pub(crate) sustain_level: u8,
    pub(crate) sustain_exponential: bool,
    pub(crate) sustain_falling: bool,
    /// 0-127, 127 never.
    pub(crate) sustain_rate: u8,
    pub(crate) release_exponential: bool,
    /// 0-31, 31 never.
    pub(crate) release_rate: u8,
}

impl ToneEnvelope {
    /// The values from the tone's two words in the bank file.
    pub(crate) fn from_words(first: u16, second: u16) -> ToneEnvelope {
        ToneEnvelope {
            attack_exponential: first & 0x8000 != 0,
            attack_rate: (first >> 8 & 0x7F) as u8,
            decay_rate: (first >> 4 & 0xF) as u8,
            sustain_level: (first & 0xF) as u8,
            sustain_exponential: second & 0x8000 != 0,
            sustain_falling: second & 0x4000 != 0,
            sustain_rate: (second >> 6 & 0x7F) as u8,
            release_exponential: second & 0x20 != 0,
            release_rate: (second & 0x1F) as u8,
        }
    }
}

/// Moves a second.
const MOVES_A_SECOND: f64 = 44_100.0;
/// Steps from silence to full.
const FULL: f64 = 32_768.0;
/// The 7-bit rate that never moves, and the decay's and release's (their 4 or 5 bits times 4).
const NEVER: u8 = 127;
const NEVER_FALLING: u8 = 31 << 2;

/// A 7-bit rate's move (its size, a step count) and how many 1/44,100 s apart its moves are.
fn mover(rate: u8, rising: bool) -> (f64, f64) {
    let shift = (rate >> 2) as i32;
    let base = if rising { 7 - (rate & 3) as i32 } else { 8 - (rate & 3) as i32 } as f64;
    if shift < 11 {
        (base * f64::from(1 << (11 - shift)), 1.0)
    } else {
        (base, f64::from(1 << (shift - 11).min(15)))
    }
}

/// One segment of `rate` (7-bit), its curve and direction, ending at `to_level`.
fn segment(rate: u8, never: u8, exponential: bool, rising: bool, to_level: f32) -> Segment {
    let curve = if exponential { Curve::Exponential } else { Curve::Linear };
    if rate >= never {
        return Segment { curve, rising, time: f32::INFINITY, to_level, floor: 0.0 };
    }
    let (size, apart) = mover(rate, rising);
    // Seconds for the whole range at the segment's full speed.
    let straight = FULL / size * apart / MOVES_A_SECOND;
    let floor = 1.0 / (2.0 * size);
    let time = match (exponential, rising) {
        (false, _) => straight,
        // Three quarters at full speed, the last quarter at a quarter of it.
        (true, true) => straight * 1.75,
        // The original's (L + h)' = -(L + h) x size / FULL a move, h = 1 / (2 x size): a time constant of FULL /
        // size moves, down to the knee 2h in ln((1 + h) / 3h) of them, then one more along the line to silence.
        (true, false) => straight * (((1.0 + floor) / (3.0 * floor)).ln() + 1.0),
    };
    let floor = if exponential && !rising { floor as f32 } else { 0.0 };
    Segment { curve, rising, time: time as f32, to_level, floor }
}

/// Our envelope for a tone's values.
pub(crate) fn envelope(tone: ToneEnvelope) -> Envelope {
    let sustain_level = ((tone.sustain_level as f32 + 1.0) / 16.0).min(1.0);
    Envelope {
        attack: segment(tone.attack_rate, NEVER, tone.attack_exponential, true, 1.0),
        decay: segment(tone.decay_rate << 2, NEVER_FALLING, true, false, sustain_level),
        sustain: if tone.sustain_falling {
            segment(tone.sustain_rate, NEVER, tone.sustain_exponential, false, 0.0)
        } else {
            segment(tone.sustain_rate, NEVER, tone.sustain_exponential, true, 1.0)
        },
        release: segment(tone.release_rate << 2, NEVER_FALLING, tone.release_exponential, false, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original's level, worked move by move from the tone's values (the facts above, in whole steps), at each
    /// 1/44,100 s up to `moves`, the key released after `release` of them.
    fn worked(t: ToneEnvelope, moves: usize, release: usize) -> Vec<f32> {
        #[derive(PartialEq)]
        enum Part {
            Attack,
            Decay,
            Sustain,
            Release,
        }
        let mut part = Part::Attack;
        let mut level: i32 = 0;
        let mut count: i32 = 0;
        let sustain_at = (t.sustain_level as i32 + 1) << 11;
        let mut out = Vec::with_capacity(moves);
        for n in 0..moves {
            if n == release {
                part = Part::Release;
                count = 0;
            }
            if part == Part::Attack && level == 0x7FFF {
                part = Part::Decay;
            }
            let (rate, never, exp, rising) = match part {
                Part::Attack => (t.attack_rate, NEVER, t.attack_exponential, true),
                Part::Decay => (t.decay_rate << 2, NEVER_FALLING, true, false),
                Part::Sustain => (t.sustain_rate, NEVER, t.sustain_exponential, !t.sustain_falling),
                Part::Release => (t.release_rate << 2, NEVER_FALLING, t.release_exponential, false),
            };
            if rate < never {
                let (size, apart) = mover(rate, rising);
                let mut size = size as i32;
                let mut apart = apart as i32;
                if exp && rising && level >= 0x6000 {
                    if rate >> 2 < 10 {
                        size >>= 2;
                    } else if rate >> 2 == 10 {
                        size >>= 1;
                        apart *= 2;
                    } else {
                        apart *= 4;
                    }
                }
                count += 1;
                if count >= apart {
                    count = 0;
                    let step = if rising {
                        size
                    } else if exp {
                        -((level * size + 0x7FFF) >> 15)
                    } else {
                        -size
                    };
                    level = (level + step).clamp(0, 0x7FFF);
                    if part == Part::Decay && level < sustain_at {
                        part = Part::Sustain;
                    }
                }
            }
            out.push(level as f32 / FULL as f32);
        }
        out
    }

    /// How close our smooth curve keeps to the original's whole steps (its falls rounded a step at a time).
    const CLOSE: f32 = 0.012;

    /// A tone's values worked by hand: the first word 0x2DF5, the second 0x5FEB.
    #[test]
    fn worked_tone() {
        let t = ToneEnvelope::from_words(0x2DF5, 0x5FEB);
        assert_eq!(
            t,
            ToneEnvelope {
                attack_exponential: false,
                attack_rate: 0x2D,
                decay_rate: 15,
                sustain_level: 5,
                sustain_exponential: false,
                sustain_falling: true,
                sustain_rate: 127,
                release_exponential: true,
                release_rate: 11,
            }
        );
        let e = envelope(t);
        // Attack 0x2D: shift 11, step 1: a move of 6 each 1/44,100 s: 32,768 / 6 / 44,100 = 0.123840 s.
        assert_eq!((e.attack.curve, e.attack.rising, e.attack.to_level), (Curve::Linear, true, 1.0));
        assert!((e.attack.time - 0.123_840).abs() < 1e-5);
        // Decay 15 (rate 60): shift 15, moves of 8 every 16: floor 1/16, a time constant of 32,768 / 8 x 16 / 44,100 s,
        // the whole range in ln(17/3) + 1 of them = 4.06383 s, down to (5 + 1) / 16.
        assert_eq!((e.decay.curve, e.decay.rising, e.decay.to_level), (Curve::Exponential, false, 0.375));
        assert_eq!(e.decay.floor, 1.0 / 16.0);
        assert!((e.decay.time - 4.063_83).abs() < 1e-4, "{}", e.decay.time);
        // Sustain 127: never moves.
        assert!(e.sustain.time.is_infinite() && !e.sustain.rising && e.sustain.to_level == 0.0);
        // Release 11 (rate 44): shift 11, moves of 8 each: 4,096 x (ln(17/3) + 1) / 44,100 = 0.253989 s, exponential.
        assert_eq!((e.release.curve, e.release.rising, e.release.to_level), (Curve::Exponential, false, 0.0));
        assert!((e.release.time - 0.253_989).abs() < 1e-5, "{}", e.release.time);

        // The curve against the original's, move by move: held 2 s, released, 1 s more.
        let (moves, release) = (3 * 44_100, 2 * 44_100);
        let want = worked(t, moves, release);
        let worst = (0..moves)
            .map(|n| {
                let s = n as f32 / 44_100.0;
                (e.level(s, Some(release as f32 / 44_100.0)) - want[n]).abs()
            })
            .fold(0.0f32, f32::max);
        assert!(worst < CLOSE, "the curve is {worst} off the original's");
        // Silent within 2 ms of the original.
        let ours = silent(&|n| e.level(n as f32 / 44_100.0, Some(release as f32 / 44_100.0)), release, moves);
        let theirs = silent(&|n| want[n], release, moves);
        assert!(ours.abs_diff(theirs) < 90, "silent at {ours}, the original at {theirs}");
    }

    /// An exponential attack and a rising sustain, against the original's, move by move.
    #[test]
    fn exponential_attack_and_rising_sustain() {
        // Attack exponential rate 0x38 (shift 14), decay 12, sustain level 0, sustain rising linear rate 0x40, release
        // linear 20.
        let t = ToneEnvelope {
            attack_exponential: true,
            attack_rate: 0x38,
            decay_rate: 12,
            sustain_level: 0,
            sustain_exponential: false,
            sustain_falling: false,
            sustain_rate: 0x40,
            release_exponential: false,
            release_rate: 20,
        };
        let e = envelope(t);
        let (moves, release) = (4 * 44_100, 3 * 44_100);
        let want = worked(t, moves, release);
        let worst = (0..moves)
            .map(|n| (e.level(n as f32 / 44_100.0, Some(release as f32 / 44_100.0)) - want[n]).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < CLOSE, "the curve is {worst} off the original's");
    }

    /// The first move at or after `from` (before `to`) where `f` is silent.
    fn silent(f: &dyn Fn(usize) -> f32, from: usize, to: usize) -> usize {
        (from..to).find(|&n| f(n) <= 0.0).unwrap()
    }

    /// A fast decay (shift 4) and release (shift 6): the same curve to its end, the release silent with the original's.
    #[test]
    fn fast_falls() {
        let t = ToneEnvelope { attack_rate: 0x20, decay_rate: 4, sustain_level: 3, sustain_rate: 127, release_exponential: true, release_rate: 6, ..ToneEnvelope::default() };
        let e = envelope(t);
        let (moves, release) = (44_100, 22_050);
        let want = worked(t, moves, release);
        let worst = (0..moves)
            .map(|n| (e.level(n as f32 / 44_100.0, Some(release as f32 / 44_100.0)) - want[n]).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < CLOSE, "the curve is {worst} off the original's");
        let ours = silent(&|n| e.level(n as f32 / 44_100.0, Some(release as f32 / 44_100.0)), release, moves);
        let theirs = silent(&|n| want[n], release, moves);
        assert!(ours.abs_diff(theirs) < 10, "silent at {ours}, the original at {theirs}");
    }

    /// A falling exponential sustain of each step at a fast and a slow shift, from full, against the original's fall
    /// worked move by move: its floor is 1 / (2 x move) for every move, not one floor for all.
    #[test]
    fn falling_sustains() {
        for rate in [0x18u8, 0x19, 0x1A, 0x1B, 0x2C, 0x2F] {
            let sustain = segment(rate, NEVER, true, false, 0.0);
            let at_once = Segment { curve: Curve::Linear, rising: true, time: 0.0, to_level: 1.0, floor: 0.0 };
            let never = Segment { time: f32::INFINITY, ..at_once };
            let e = Envelope { attack: at_once, decay: at_once, sustain, release: never };
            let (size, apart) = mover(rate, false);
            let (size, apart) = (size as i32, apart as usize);
            let moves = 2 * 44_100;
            let mut level = 0x7FFF;
            let want: Vec<f32> = (0..moves)
                .map(|n| {
                    if n > 0 && n % apart == 0 {
                        level = (level - ((level * size + 0x7FFF) >> 15)).max(0);
                    }
                    level as f32 / FULL as f32
                })
                .collect();
            let ours = |n: usize| e.level(n as f32 / 44_100.0, None);
            let worst = (0..moves).map(|n| (ours(n) - want[n]).abs()).fold(0.0f32, f32::max);
            assert!(worst < CLOSE, "rate {rate:#x}: the curve is {worst} off the original's");
            let (a, b) = (silent(&ours, 0, moves), silent(&|n| want[n], 0, moves));
            assert!(a.abs_diff(b) * 50 < b, "rate {rate:#x}: silent at {a}, the original at {b}");
        }
    }

    /// The never rates, and a sustain level of 15 (the decay ends at once).
    #[test]
    fn nevers() {
        let e = envelope(ToneEnvelope::from_words(0x7FFF, 0x1FDF));
        assert!(e.attack.time.is_infinite() && e.sustain.time.is_infinite() && e.release.time.is_infinite());
        assert_eq!(e.decay.to_level, 1.0);
    }
}
