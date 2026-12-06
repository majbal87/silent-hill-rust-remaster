// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The reverb: the game's reverberator (`ReverbSettings`), run at its own rate (`REVERB_RATE`, the rate its distances
//! count and its gains are set for) at any output rate. What is sent to it is read at the reverberator's steps through
//! our windowed sinc (`Kernel::between`), and what it answers is read back at the output's samples the same way; its
//! sound comes `late` output samples after the steps' own time (the two filters' reach, under a millisecond). The
//! game's depths scale what each side hears.
//!
//! Who decided each part: the memory, distances, gains and order of the reads and writes are the game's settings,
//! kept exactly; the half rate is the settings' own (it keeps the reverb under 11 kHz), kept. Each stage held to full
//! scale (its input, each reflection before and after its smoothing, each all-pass stage, its output): kept as part of
//! the reverb's sound, because the game's own sounds reach it in play (type 1's stages go to 1.5 times full on the
//! title's confirm sound; held, the reverb's answer there differs by up to 13 dB under its peak, a change of tone in its
//! tail). Ours: the filters between the rates, and floating point between the holds (no 16-bit cut, the console's
//! number size: it only made the tail's last 40 dB hold at its own noise). Values under 1e-30 (600 dB under full) are
//! written as 0, so a reverb that has died away costs the same on every processor.

use std::sync::Arc;

use engine::mixer::{REVERB_RATE, ReverbSettings};

use crate::kernel::Kernel;

/// The settings' distances as places in the memory, each already wrapped.
#[derive(Clone, Debug, Default)]
struct Places {
    own_from: usize,
    own_to: usize,
    own_last: usize,
    cross_from: usize,
    cross_to: usize,
    cross_last: usize,
    echoes: [usize; 4],
    /// Each all-pass stage: where it writes and where it reads back.
    stage_to: [usize; 2],
    stage_from: [usize; 2],
}

/// The reverb's settings made ready at an output rate (done once, off the sound's thread). Shared, never changed.
#[derive(Debug)]
pub struct Ready {
    rate: u32,
    settings: ReverbSettings,
    places: [Places; 2],
    /// Output rate to the reverberator's, and back.
    down: Kernel,
    up: Kernel,
    late: u64,
}

impl Ready {
    /// `settings` made ready at `rate`.
    pub fn new(settings: &ReverbSettings, rate: u32) -> Ready {
        let n = settings.memory as usize;
        let wrap = |d: i64| if n == 0 { 0 } else { d.rem_euclid(n as i64) as usize };
        let places = std::array::from_fn(|side| {
            let s = settings;
            Places {
                own_from: wrap(s.own_from[side].into()),
                own_to: wrap(s.own_to[side].into()),
                own_last: wrap(i64::from(s.own_to[side]) - 1),
                cross_from: wrap(s.cross_from[side].into()),
                cross_to: wrap(s.cross_to[side].into()),
                cross_last: wrap(i64::from(s.cross_to[side]) - 1),
                echoes: s.echoes[side].map(|d| wrap(d.into())),
                stage_to: s.diffusers.map(|d| wrap(d.to[side].into())),
                stage_from: s.diffusers.map(|d| wrap(i64::from(d.to[side]) - i64::from(d.span))),
            }
        });
        let down = Kernel::between(rate, REVERB_RATE);
        let up = Kernel::between(REVERB_RATE, rate);
        // The answer for an output sample needs the steps its filter reaches, and each step the output samples its
        // filter reaches (see `Reverb::next`).
        let late = down.half() as u64 + ((1 + up.half() as u64) * u64::from(rate)).div_ceil(u64::from(REVERB_RATE));
        Ready { rate, settings: settings.clone(), places, down, up, late }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Output samples the reverb's sound comes after its steps' own time.
    pub fn late(&self) -> u64 {
        self.late
    }
}

/// Values this small are written as 0.
const SILENT: f32 = 1e-30;

/// Every stage of the reverberator is held within full scale (1).
fn held(v: f32) -> f32 {
    v.clamp(-1.0, 1.0)
}

/// A signal's recent samples, by their number from its start (none before it: 0).
#[derive(Debug, Default)]
struct History {
    /// The number of `samples[0]`.
    from: u64,
    samples: Vec<f32>,
}

impl History {
    fn push(&mut self, v: f32) {
        self.samples.push(v);
    }

    /// The samples `whole - half + 1 ..= whole + half` into `taps`.
    fn taps(&self, whole: u64, half: usize, taps: &mut [f32]) {
        let first = whole as i64 - half as i64 + 1;
        for (k, t) in taps.iter_mut().enumerate() {
            let n = first + k as i64 - self.from as i64;
            *t = if n < 0 { 0.0 } else { self.samples.get(n as usize).copied().unwrap_or(0.0) };
        }
    }

    /// Forgets the samples before number `keep`, a block at a time.
    fn forget_before(&mut self, keep: u64) {
        let drop = keep.saturating_sub(self.from) as usize;
        if drop >= 4096 {
            self.samples.drain(..drop);
            self.from += drop as u64;
        }
    }

    fn clear(&mut self) {
        self.samples.clear();
        self.from = 0;
    }
}

/// The reverb playing.
#[derive(Debug, Default)]
pub struct Reverb {
    ready: Option<Arc<Ready>>,
    /// The game's depth on each side (1 full).
    depth: [f32; 2],
    memory: Vec<f32>,
    /// Where the memory stands.
    at: usize,
    /// What it has heard (output rate) and answered (its own rate), each side.
    heard: [History; 2],
    said: [History; 2],
    /// Output samples heard, steps run.
    samples: u64,
    steps: u64,
    taps: Vec<f32>,
}

impl Reverb {
    /// New settings and depths. The same settings again change only the depths; new ones start from silence.
    /// Hands back the settings it no longer plays.
    pub fn set(&mut self, ready: Arc<Ready>, left: f32, right: f32) -> Option<Arc<Ready>> {
        self.depth = [left, right];
        if self.ready.as_ref().is_some_and(|r| Arc::ptr_eq(r, &ready)) {
            return None;
        }
        self.memory.clear();
        self.memory.resize(ready.settings.memory as usize, 0.0);
        self.at = 0;
        for h in self.heard.iter_mut().chain(&mut self.said) {
            h.clear();
        }
        (self.samples, self.steps) = (0, 0);
        let taps = 2 * ready.down.half().max(ready.up.half());
        if self.taps.len() < taps {
            self.taps.resize(taps, 0.0);
        }
        self.ready.replace(ready)
    }

    /// Whether it plays at all.
    pub fn on(&self) -> bool {
        self.ready.is_some()
    }

    /// Hears one output sample on each side, answers one, scaled by the depths.
    pub fn next(&mut self, left: f32, right: f32) -> (f32, f32) {
        let Some(ready) = self.ready.clone() else { return (0.0, 0.0) };
        let (rate, own) = (u64::from(ready.rate), u64::from(REVERB_RATE));
        self.heard[0].push(left);
        self.heard[1].push(right);
        let heard = self.samples;
        self.samples += 1;
        // Every step whose input the filter can now read: step k stands at output sample k x rate / its rate.
        let half = ready.down.half();
        loop {
            let place = self.steps * rate;
            let (whole, frac) = (place / own, (place % own) as f64 / own as f64);
            if whole + half as u64 > heard {
                break;
            }
            let mut x = [0.0f32; 2];
            for (side, v) in x.iter_mut().enumerate() {
                let taps = &mut self.taps[..2 * half];
                self.heard[side].taps(whole, half, taps);
                *v = ready.down.read(taps, frac);
            }
            let y = self.step(&ready, x);
            self.said[0].push(y[0]);
            self.said[1].push(y[1]);
            self.steps += 1;
        }
        let Some(m) = heard.checked_sub(ready.late) else { return (0.0, 0.0) };
        // Output sample m stands at step m x its rate / rate.
        let place = m * own;
        let (whole, frac) = (place / rate, (place % rate) as f64 / rate as f64);
        let half = ready.up.half();
        debug_assert!(whole + (half as u64) < self.steps, "the reverb's steps ran behind");
        let mut out = [0.0f32; 2];
        for (side, o) in out.iter_mut().enumerate() {
            let taps = &mut self.taps[..2 * half];
            self.said[side].taps(whole, half, taps);
            *o = ready.up.read(taps, frac) * self.depth[side];
        }
        // What the filters still reach.
        let next_step = (self.steps * rate / own).saturating_sub(ready.down.half() as u64);
        for h in &mut self.heard {
            h.forget_before(next_step);
        }
        for h in &mut self.said {
            h.forget_before(whole.saturating_sub(half as u64));
        }
        (out[0], out[1])
    }

    /// One step of the reverberator (see `ReverbSettings`): left, then right, each reading what the other wrote.
    fn step(&mut self, ready: &Ready, x: [f32; 2]) -> [f32; 2] {
        let n = self.memory.len();
        if n == 0 {
            return [0.0; 2];
        }
        let s = &ready.settings;
        let at = self.at;
        let mut out = [0.0; 2];
        for (side, o) in out.iter_mut().enumerate() {
            let p = &ready.places[side];
            let m = &mut self.memory;
            let cell = |d: usize| if at + d >= n { at + d - n } else { at + d };
            let keep = |v: f32| if v.abs() < SILENT { 0.0 } else { v };
            let input = held(x[side]) * s.input[side];
            let own = held(s.reflection * m[cell(p.own_from)] + input);
            let cross = held(s.reflection * m[cell(p.cross_from)] + input);
            let own = held(own * s.smoothing + m[cell(p.own_last)] * (1.0 - s.smoothing));
            let cross = held(cross * s.smoothing + m[cell(p.cross_last)] * (1.0 - s.smoothing));
            m[cell(p.own_to)] = keep(own);
            m[cell(p.cross_to)] = keep(cross);
            let echoes: f32 = p.echoes.iter().zip(&s.echo_gains).map(|(d, g)| m[cell(*d)] * g).sum();
            let [first, second] = s.diffusers;
            let back = [m[cell(p.stage_from[0])], m[cell(p.stage_from[1])]];
            let one = held(echoes - back[0] * first.gain);
            let two = held(back[0] + one * first.gain - back[1] * second.gain);
            *o = held(back[1] + two * second.gain);
            m[cell(p.stage_to[0])] = keep(one);
            m[cell(p.stage_to[1])] = keep(two);
        }
        self.at = if at + 1 == n { 0 } else { at + 1 };
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::within;
    use engine::mixer::{Diffuser, RATE};

    /// Settings that echo once on each side: the input written at `own_to`, read back as the one echo `delay` cells
    /// behind; no smoothing, no reflection, the all-passes (gain 0) each a step's delay: `delay + 2` steps in all.
    fn one_echo(delay: [u32; 2]) -> ReverbSettings {
        let to = [4000, 6000];
        ReverbSettings {
            memory: 8000,
            input: [1.0, 1.0],
            reflection: 0.0,
            smoothing: 1.0,
            own_from: [0, 0],
            own_to: to,
            cross_from: [0, 0],
            cross_to: [7000, 7000],
            echoes: [[to[0] - delay[0], 7500, 7500, 7500], [to[1] - delay[1], 7500, 7500, 7500]],
            echo_gains: [1.0, 0.0, 0.0, 0.0],
            diffusers: [Diffuser { to: [100, 200], span: 1, gain: 0.0 }, Diffuser { to: [300, 400], span: 1, gain: 0.0 }],
        }
    }

    fn answer(settings: &ReverbSettings, rate: u32, side: usize, len: usize) -> [Vec<f32>; 2] {
        let mut r = Reverb::default();
        r.set(Arc::new(Ready::new(settings, rate)), 1.0, 1.0);
        let mut out = [Vec::with_capacity(len), Vec::with_capacity(len)];
        for n in 0..len {
            let x = if n == 0 { 1.0 } else { 0.0 };
            let (l, r) = if side == 0 { r.next(x, 0.0) } else { r.next(0.0, x) };
            out[0].push(l);
            out[1].push(r);
        }
        out
    }

    /// The loudest sample's place.
    fn peak(a: &[f32]) -> usize {
        (0..a.len()).max_by(|x, y| a[*x].abs().total_cmp(&a[*y].abs())).unwrap()
    }

    /// One echo `delay` steps on comes `delay` steps on (plus the filters' `late`) at any output rate, on its own side
    /// only, and carries the sound's whole effect (its sum).
    #[test]
    fn one_echo_at_each_rate() {
        within(60, || {
            let settings = one_echo([920, 1072]);
            for rate in [RATE, 48_000, 96_000] {
                let late = Ready::new(&settings, rate).late();
                for (side, delay) in [(0, 920u64), (1, 1072)] {
                    let heard = answer(&settings, rate, side, 6000 * rate as usize / 22_050);
                    let want = ((delay + 2) * u64::from(rate)).div_ceil(u64::from(REVERB_RATE)) + late;
                    let at = peak(&heard[side]) as i64;
                    assert!((at - want as i64).abs() <= 2, "{rate} side {side}: at {at}, {want} wanted");
                    assert!(heard[1 - side].iter().all(|v| *v == 0.0), "{rate}: nothing across");
                    let sum: f64 = heard[side].iter().map(|v| f64::from(*v)).sum();
                    assert!((sum - 1.0).abs() < 0.01, "{rate} side {side}: sum {sum}");
                }
            }
        });
    }

    /// A steady sound through one echo comes out at its level; the depth scales it.
    #[test]
    fn a_steady_sound_at_its_level() {
        within(60, || {
            let settings = one_echo([100, 100]);
            let mut r = Reverb::default();
            r.set(Arc::new(Ready::new(&settings, 48_000)), 0.5, 1.0);
            let mut last = (0.0, 0.0);
            for _ in 0..4000 {
                last = r.next(0.8, -0.4);
            }
            assert!((last.0 - 0.4).abs() < 1e-3 && (last.1 + 0.4).abs() < 1e-3, "{last:?}");
        });
    }

    /// The smoothing, the reflection and the all-passes as the settings say, step by step at the reverberator's own
    /// rate: the memory's cells after a few steps, against the formula worked by hand.
    #[test]
    fn one_step_by_hand() {
        within(10, || {
            let s = ReverbSettings {
                memory: 64,
                input: [0.5, -1.0],
                reflection: 0.25,
                smoothing: 0.75,
                own_from: [10, 11],
                own_to: [20, 21],
                cross_from: [12, 13],
                cross_to: [30, 31],
                echoes: [[20, 0, 0, 0], [21, 0, 0, 0]],
                echo_gains: [1.0, 0.0, 0.0, 0.0],
                diffusers: [Diffuser { to: [40, 41], span: 2, gain: 0.5 }, Diffuser { to: [50, 51], span: 1, gain: 0.25 }],
            };
            let ready = Ready::new(&s, RATE);
            let mut r = Reverb::default();
            r.set(Arc::new(Ready::new(&s, RATE)), 1.0, 1.0);
            // Seed cells the first step reads.
            r.memory[10] = 0.2; // own reflection, left
            r.memory[19] = 0.1; // the smoothing's last value, left
            r.memory[38] = 0.3; // the first stage read back, left (40 - 2)
            r.memory[49] = -0.2; // the second stage read back, left (50 - 1)
            let out = r.step(&ready, [0.4, 0.0]);
            let own = (0.25 * 0.2 + 0.5 * 0.4) * 0.75 + 0.1 * 0.25;
            assert!((r.memory[20] - own).abs() < 1e-6);
            let cross = (0.25 * 0.0 + 0.5 * 0.4) * 0.75;
            assert!((r.memory[30] - cross).abs() < 1e-6);
            let one = own - 0.3 * 0.5;
            assert!((r.memory[40] - one).abs() < 1e-6);
            let two = 0.3 + one * 0.5 - (-0.2) * 0.25;
            assert!((r.memory[50] - two).abs() < 1e-6);
            assert!((out[0] - (-0.2 + two * 0.25)).abs() < 1e-6);
            // The memory moved one cell: the same distances now land one further.
            assert_eq!(r.at, 1);
        });
    }

    /// A stage driven past full scale is held there: one echo of a steady sound at twice full comes out at full.
    #[test]
    fn held_at_full_scale() {
        within(30, || {
            let settings = ReverbSettings { input: [2.0, -3.0], ..one_echo([100, 100]) };
            let mut r = Reverb::default();
            r.set(Arc::new(Ready::new(&settings, RATE)), 1.0, 1.0);
            let mut last = (0.0, 0.0);
            for _ in 0..4000 {
                last = r.next(0.8, 0.8);
            }
            assert!((last.0 - 1.0).abs() < 1e-3 && (last.1 + 1.0).abs() < 1e-3, "{last:?}");
        });
    }

    /// The same settings again change only the depth; the sound carries on.
    #[test]
    fn depth_changes_keep_the_sound() {
        within(30, || {
            let settings = one_echo([2000, 2000]);
            let ready = Arc::new(Ready::new(&settings, RATE));
            let mut a = Reverb::default();
            let mut b = Reverb::default();
            a.set(ready.clone(), 1.0, 1.0);
            b.set(ready.clone(), 1.0, 1.0);
            for n in 0..2000 {
                let x = if n == 0 { 1.0 } else { 0.0 };
                a.next(x, x);
                b.next(x, x);
            }
            assert!(b.set(ready.clone(), 0.5, 0.5).is_none(), "the same settings are kept");
            for _ in 0..6000 {
                let (la, _) = a.next(0.0, 0.0);
                let (lb, _) = b.next(0.0, 0.0);
                assert!((lb - 0.5 * la).abs() < 1e-7);
            }
        });
    }
}
