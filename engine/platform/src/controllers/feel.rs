// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The controller feel: each of the game's vibrations played as the owner tuned it, on a controller that can (the
//! DualSense). The game decides when it vibrates and how hard (its two motors); the app names, for each motor, the
//! vibration its level comes from and hands its feel (`Part`); this plays it. Version 1's rules (its feel.rs and
//! feel_game.rs), built here in the engine's own terms: nothing in this file knows the game.
//!
//! - **A vibration's feel** (`Vib`): Classic plays the two motors through the rumble tuning, times its strength and each
//!   grip's share; Haptic plays a sine in the grips' actuators, its pitch by `sharp` (30 Hz at 0 to 300 Hz at 100), its
//!   fade by `ring` (ms), a strength over 100 % driving the sine past full scale, clipped (more of each beat at full).
//!   Its light bar colour shows while it plays, its brightness following it by `pulse`, held 1.5 s after its last
//!   motor, then given back once (a dim blue: the controller's own light can't be asked back).
//! - **The motors' parts** (`Driver::drive`): each motor plays as its own vibration. A part at the plain feel
//!   (`Vib::PLAIN`) is the motors as before, and pauses while a Haptic part plays or rings out in the grips (a gun's
//!   shot over the heartbeat: the DualSense plays its grips only with its motors still), then goes on; a changed
//!   Classic part plays on. Each Haptic part plays its own sine, at its own pitch, ending with its own ring; the parts'
//!   sines are added together, held to full scale (`Sines`). The motors, the light and R2 go by the controller's report
//!   each pass; the sines come with the step's sound (`tones`, handed to the mixer by the app), so each starts and stops
//!   where the controller plays that step's sound.
//! - **R2** (`Trigger`): while a gun is held, its pull (a resistance, or a gun's that gives way); each shot kicks it (a
//!   buzz for its length). Each effect is sent once when it changes (the controller keeps it); let go once after.
//! - **The sounds' shapes** (`Effect`, `engine::controller_sound`'s): a sound's own touch in the grips when it starts
//!   (a tap, a double tap, rising, falling, a buzz), handed over with its sound through the feed, started as the player
//!   reaches the frame where the sound lands; and the sounds the game marks for the controller
//!   (`engine::controller_sound`): its speaker, and their lows felt in the grips.
//! - **The grips' players**: on the cable the DualSense is also a sound card, 4 channels at 48 kHz, 1-2 its speaker and
//!   3-4 the left and right actuators (`CablePlay`); over Bluetooth report 32h carries 32 stereo signed 8-bit frames at
//!   3 kHz, one every 10.667 ms while anything plays (`Wireless`); there is no speaker over Bluetooth.
//!
//! Fixed numbers here, who decided them:
//! - The pitch 30 + 2.7 x sharp Hz, the attack 3 ms, the strengths up to 200 %, the light's hold 1.5 s and fall 0.25 s,
//!   the dim blue (Linux's driver's), the shapes' curves, the grips' low pass at 250 Hz, the pass every 8 ms: Version 1's
//!   (the owner's tuning was made on them).
//! - Report 32h's layout and its 3 kHz, 32 frames a report; the cable's 4 channels at 48 kHz; the trigger effects'
//!   bytes (21h resist, 25h gun, 26h vibrate, 05h off): the DualSense's own (SAxense's, SDL's, Nielk1's layouts).

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub use engine::controller_sound::{Effect, Form, Tone};
use engine::controller_sound::{Feed, Frame, Mark, Queue, Reader};

use super::dualsense::{Extras, motor_bytes};
use super::{Motors, RumbleTuning};

/// The pass: how often the feel is worked out while it plays.
pub const PASS: Duration = Duration::from_millis(8);

/// A vibration's way of playing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// The two motors.
    Classic,
    /// The grips' actuators, a sine.
    Haptic,
}

/// A vibration's feel: all percent but `ring` (ms); `light` its colour (none: the light is left alone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vib {
    pub style: Style,
    /// 100: as the game asks (0: off), at most `STRENGTH`.
    pub strength: u16,
    /// Each grip's share.
    pub left: u16,
    pub right: u16,
    /// Haptic: 0 a deep 30 Hz .. 100 a sharp 300 Hz.
    pub sharp: u16,
    /// Haptic: how long it rings out after the game stops it.
    pub ring: u16,
    pub light: Option<[u8; 3]>,
    /// How much the light's brightness follows the vibration (0: steady while it plays).
    pub pulse: u16,
}

impl Vib {
    /// The plain feel: the motors as before, no light.
    pub const PLAIN: Vib = Vib { style: Style::Classic, strength: 100, left: 100, right: 100, sharp: 50, ring: 80, light: None, pulse: 60 };
    pub const STRENGTH: u16 = 200;
    pub const RING: (u16, u16) = (10, 1000);

    /// The pitch of its sine.
    pub fn hz(&self) -> f32 {
        pitch(self.sharp)
    }
}

/// A sharpness or tone (0-100) as its sine's pitch.
fn pitch(sharp: u16) -> f32 {
    30.0 + 2.7 * f32::from(sharp)
}

/// R2's pull while a gun is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pull {
    /// R2 left as it is.
    Off,
    /// A resistance from its start to the end of the pull.
    Resist,
    /// A gun's trigger: it resists from its start, then gives way.
    Gun,
}

/// A gun's R2: its pull and the kick on each shot. Its places are the trigger's 10 zones (0 the top of the pull, 9 its
/// end), its forces 1-8: the DualSense's own steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trigger {
    pub pull: Pull,
    pub start: u8,
    pub give: u8,
    pub force: u8,
    /// The kick: the trigger buzzes this strong (0 none), at `buzz` Hz, for `length` ms.
    pub kick: u8,
    pub buzz: u8,
    pub length: u16,
}

/// A trigger's effect let go (the effect's reset).
pub const TRIGGER_OFF: [u8; 11] = [0x05, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

impl Trigger {
    pub const NONE: Trigger = Trigger { pull: Pull::Off, start: 2, give: 5, force: 5, kick: 0, buzz: 40, length: 120 };
    pub const LENGTH: (u16, u16) = (20, 1000);

    /// R2's effect while the gun is held: Resist each zone from the start at the force (21h), Gun the start and
    /// give-way zones and the force (25h); none for Off.
    pub fn pull_effect(&self) -> Option<[u8; 11]> {
        let force = self.force.clamp(1, 8);
        match self.pull {
            Pull::Off => None,
            Pull::Resist => Some(zones(0x21, self.start.min(9), force, 0)),
            Pull::Gun => {
                let start = self.start.clamp(2, 7);
                let give = self.give.clamp(start + 1, 8);
                let at: u16 = 1 << start | 1 << give;
                let mut e = [0u8; 11];
                (e[0], e[1], e[2], e[3]) = (0x25, at as u8, (at >> 8) as u8, force - 1);
                Some(e)
            }
        }
    }

    /// The kick's effect: a vibration over the whole pull (26h) at its strength and buzz; none with no kick.
    pub fn kick_effect(&self) -> Option<[u8; 11]> {
        (self.kick > 0).then(|| zones(0x26, 0, self.kick.min(8), self.buzz.max(1)))
    }
}

/// A trigger effect over the zones from `from` to the end, each at `strength` (1-8, 3 bits a zone), `hz` at byte 9.
fn zones(kind: u8, from: u8, strength: u8, hz: u8) -> [u8; 11] {
    let (mut on, mut each) = (0u16, 0u32);
    for z in from..10 {
        on |= 1 << z;
        each |= (u32::from(strength.max(1) - 1) & 7) << (3 * z);
    }
    let mut e = [0u8; 11];
    e[0] = kind;
    e[1..3].copy_from_slice(&on.to_le_bytes());
    e[3..7].copy_from_slice(&each.to_le_bytes());
    e[9] = hz;
    e
}

/// A motor's part: the vibration its level comes from (`id`, the app's own number for it) and its feel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub id: usize,
    pub vib: Vib,
}

/// The feel after a step: each motor's part (small's, large's; none: still), R2's while a gun is held, and the kicks
/// asked for, counted (a new count: a shot of the gun `kick`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    pub parts: [Option<Part>; 2],
    pub r2: Option<Trigger>,
    pub kicks: u32,
    pub kick: Option<Trigger>,
}

/// What the game hands the controllers after each step: its motors and the feel (none: the motors as before). The
/// sounds' touches come with their sound (`engine::controller_sound`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hand {
    pub motors: Motors,
    pub feel: Option<Moment>,
    /// A new rumble tuning saved while the game runs (the settings' `rumble.*` keys), taken from the next call on.
    pub tuning: Option<super::RumbleTuning>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Each motor's part once (a part on both motors once, with both), with the motors it plays and their level (1 full).
fn each(motors: Motors, parts: [Option<Part>; 2]) -> impl Iterator<Item = (Part, Motors, f32)> {
    let same = |a: Option<Part>, b: Part| a.is_some_and(|a| a.id == b.id);
    (0..2).filter_map(move |i| {
        let p = parts[i]?;
        if i == 1 && same(parts[0], p) {
            return None;
        }
        let own = Motors { small: motors.small && same(parts[0], p), large: if same(parts[1], p) { motors.large } else { 0 } };
        let l = (f32::from(own.large) / 255.0).max(if own.small { 1.0 } else { 0.0 });
        Some((p, own, l))
    })
}

/// The sines a step's motors leave in the grips (handed with the step's sound, `engine::mixer::Mixer::tones`): one for
/// each Haptic part playing, at its level in each grip (its strength and share, up to `Vib::STRENGTH`), its pitch and
/// its fade.
pub fn tones(motors: Motors, parts: [Option<Part>; 2]) -> [Option<Tone>; 2] {
    let mut out = [None; 2];
    for (n, (p, _, l)) in each(motors, parts).enumerate() {
        let v = p.vib;
        let k = f32::from(v.strength) / 100.0;
        let grip = [f32::from(v.left) / 100.0, f32::from(v.right) / 100.0];
        let level = grip.map(|g| (l * k * g).min(f32::from(Vib::STRENGTH) / 100.0));
        let tone = Tone { id: p.id, level, hz: v.hz(), release: f32::from(v.ring) / 1000.0 };
        out[n] = (v.style == Style::Haptic && tone.on()).then_some(tone);
    }
    out
}

/// The sine's rise (s).
const ATTACK: f32 = 0.003;

/// The grips' sines, one for each vibration a step plays there (`Tone`), added together and held to full scale. Each
/// starts at the start of its wave and rises 3 ms; its level follows what its step asks, falling by its own fade (over
/// full scale in proportion, so a 200 % hit's clipped part is short and the ring stays the ring); one a step leaves out
/// falls silent with its own pitch and fade.
#[derive(Debug, Default)]
struct Sines {
    playing: Vec<Sine>,
}

/// A vibration's sine: what its step asks, where in its wave, each grip's level now.
#[derive(Debug)]
struct Sine {
    tone: Tone,
    phase: f32,
    level: [f32; 2],
}

impl Sines {
    /// A step's sines from now: each vibration's at its level, the others falling silent.
    fn ask(&mut self, tones: [Option<Tone>; 2]) {
        for s in &mut self.playing {
            s.tone = tones.iter().flatten().find(|t| t.id == s.tone.id).copied().unwrap_or(Tone { level: [0.0; 2], ..s.tone });
        }
        for t in tones.into_iter().flatten().filter(Tone::on) {
            if !self.playing.iter().any(|s| s.tone.id == t.id) {
                self.playing.push(Sine { tone: t, phase: 0.0, level: [0.0; 2] });
            }
        }
    }

    fn frame(&mut self, rate: f32) -> [f32; 2] {
        let mut out = [0.0; 2];
        if self.playing.is_empty() {
            return out;
        }
        for s in &mut self.playing {
            s.phase = (s.phase + s.tone.hz / rate).fract();
            let wave = (s.phase * TAU).sin();
            for g in 0..2 {
                let (want, l) = (s.tone.level[g], &mut s.level[g]);
                *l = if want > *l { (*l + l.max(1.0) / (ATTACK * rate)).min(want) } else { (*l - l.max(1.0) / (s.tone.release.max(0.001) * rate)).max(want) };
                out[g] += (wave * *l).clamp(-1.0, 1.0);
            }
        }
        self.playing.retain(|s| s.tone.on() || s.level != [0.0; 2]);
        out.map(|x| x.clamp(-1.0, 1.0))
    }

    fn quiet(&self) -> bool {
        self.playing.is_empty()
    }
}

/// An effect playing: how far in (s), its sine's phase.
#[derive(Debug)]
struct Touch {
    e: Effect,
    t: f32,
    phase: f32,
}

/// What came with the sound and reached its frame, from now: a touch plays (none for Off or 0 %), the sines go to the
/// step's.
fn start_with_sound(started: &mut Vec<Mark>, touches: &mut Vec<Touch>, sines: &mut Sines) {
    for m in started.drain(..) {
        match m {
            Mark::Touch(e) if e.form != Form::Off && e.strength != 0 => touches.push(Touch { e, t: 0.0, phase: 0.0 }),
            Mark::Touch(_) => {}
            Mark::Tones(t) => sines.ask(t),
        }
    }
}

/// The effects' next frame at `rate` (each grip's); an effect played to its end goes.
fn effects_frame(plays: &mut Vec<Touch>, rate: f32) -> [f32; 2] {
    let mut out = [0.0; 2];
    if plays.is_empty() {
        return out;
    }
    for p in plays.iter_mut() {
        let (level, share) = p.e.at(p.t);
        p.phase = (p.phase + pitch(p.e.tone) * share / rate).fract();
        let v = ((p.phase * TAU).sin() * level * f32::from(p.e.strength) / 100.0).clamp(-1.0, 1.0);
        out[0] += v * f32::from(p.e.left) / 100.0;
        out[1] += v * f32::from(p.e.right) / 100.0;
        p.t += 1.0 / rate;
    }
    plays.retain(|p| p.t < p.e.seconds());
    out
}

/// A one-pole low pass on the felt pair (the grips feel a sound's lows), at 250 Hz.
#[derive(Debug)]
struct Low {
    y: [f32; 2],
    a: f32,
}

impl Low {
    fn new(rate: f32) -> Low {
        Low { y: [0.0; 2], a: 1.0 - (-TAU * 250.0 / rate).exp() }
    }

    fn step(&mut self, l: f32, r: f32) -> [f32; 2] {
        self.y[0] += self.a * (l - self.y[0]);
        self.y[1] += self.a * (r - self.y[1]);
        self.y
    }
}

/// What the grips' and the speaker's players share with the pass: the touches playing, the game's sound for the
/// controller (with what its steps ask of the grips), and what the last block played (the speaker, the grips) and
/// whether the sine still rings.
#[derive(Debug, Default)]
pub struct Sound {
    touches: Mutex<Vec<Touch>>,
    pub feed: Arc<Feed>,
    played: [AtomicBool; 2],
    ringing: AtomicBool,
}

impl Sound {
    pub fn new(feed: Arc<Feed>) -> Sound {
        Sound { feed, ..Sound::default() }
    }

    /// The sine still rings in the grips after the last block.
    pub fn ringing(&self) -> bool {
        self.ringing.load(Relaxed)
    }

    /// No player runs: nothing played, nothing rings.
    pub fn no_player(&self) {
        for p in self.played.iter().chain([&self.ringing]) {
            p.store(false, Relaxed);
        }
    }

    /// Whether the speaker and the grips have sound to play now: the game's sound lately, touches playing, or the last
    /// block played.
    pub fn sounding(&self) -> [bool; 2] {
        let fed = self.feed.sounding();
        let touched = !lock(&self.touches).is_empty();
        [fed[0] || self.played[0].load(Relaxed), fed[1] || touched || self.played[1].load(Relaxed)]
    }
}

/// The cable's player: fills the DualSense's sound device's blocks (its channels interleaved, at 48 kHz): the speaker
/// the game's sound for it, the grips the sine, the game's sound's lows and the touches.
#[derive(Debug)]
pub struct CablePlay {
    sound: Arc<Sound>,
    channels: usize,
    reader: Reader,
    /// The feed's two frames around the output's place (`at`, 0..1 between them).
    a: Frame,
    b: Frame,
    at: f64,
    low: Low,
    sines: Sines,
    /// What the feed handed over, the player's own (`Feed::take`).
    q: Queue,
}

pub const CABLE_RATE: u32 = 48_000;

impl CablePlay {
    pub fn new(sound: Arc<Sound>, channels: usize) -> CablePlay {
        CablePlay { sound, channels, reader: Reader::default(), a: [0.0; 3], b: [0.0; 3], at: 0.0, low: Low::new(CABLE_RATE as f32), sines: Sines::default(), q: Queue::default() }
    }

    pub fn fill(&mut self, out: &mut [f32]) {
        let rate = CABLE_RATE as f32;
        let fed = self.sound.feed.rate();
        let handover = self.sound.feed.handover();
        self.sound.feed.take(&mut self.q);
        let q = &mut self.q;
        if fed > 0 {
            Reader::not_late(q, handover);
        }
        let mut touches = lock(&self.sound.touches);
        let step = if fed > 0 { f64::from(fed) / f64::from(CABLE_RATE) } else { 1.0 };
        for f in out.chunks_mut(self.channels.max(1)) {
            let s: Frame = std::array::from_fn(|k| self.a[k] + (self.b[k] - self.a[k]) * self.at as f32);
            self.at += step;
            while self.at >= 1.0 {
                self.at -= 1.0;
                self.a = self.b;
                self.b = if fed > 0 { self.reader.pop(q, handover) } else { [0.0; 3] };
            }
            start_with_sound(&mut q.started, &mut touches, &mut self.sines);
            let low = self.low.step(s[1], s[2]);
            let h = self.sines.frame(rate);
            let e = effects_frame(&mut touches, rate);
            f.fill(0.0);
            let speaker = s[0].clamp(-1.0, 1.0);
            f[0] = speaker;
            if f.len() > 1 {
                f[1] = speaker;
            }
            if f.len() > 3 {
                f[2] = (h[0] + low[0] + e[0]).clamp(-1.0, 1.0);
                f[3] = (h[1] + low[1] + e[1]).clamp(-1.0, 1.0);
            }
        }
        drop(touches);
        let ch = self.channels.max(1);
        let played = |c: usize| out.chunks(ch).any(|f| f.get(c).is_some_and(|x| x.abs() >= 1.0 / 32_768.0));
        self.sound.played[0].store(played(0), Relaxed);
        self.sound.played[1].store(played(2) || played(3), Relaxed);
        self.sound.ringing.store(!self.sines.quiet(), Relaxed);
    }
}

/// Bluetooth's haptics: report 32h's frames a report, their rate, a report's time.
pub const BT_FRAMES: usize = 32;
const BT_RATE: f32 = 3_000.0;
const BT_EVERY: Duration = Duration::from_nanos(10_666_667);

/// Report 32h (142 bytes): packet 11h (its counter at 10), packet 12h (the frames, left and right signed 8-bit, from
/// 13), the CRC-32 over the seed A2h and bytes 0..138 at 138.
pub fn haptics_report(counter: u8, frames: &[[i8; 2]; BT_FRAMES]) -> [u8; 142] {
    let mut r = [0u8; 142];
    r[0] = 0x32;
    (r[2], r[3]) = (0x91, 7);
    (r[4], r[9], r[10]) = (0xFE, 0xFF, counter);
    (r[11], r[12]) = (0x92, 0x40);
    for (i, f) in frames.iter().enumerate() {
        (r[13 + 2 * i], r[14 + 2 * i]) = (f[0] as u8, f[1] as u8);
    }
    let crc = super::dualsense::crc32(&[&[0xA2], &r[..138]]);
    r[138..].copy_from_slice(&crc.to_le_bytes());
    r
}

/// Bluetooth's player: the sine, the game's sound's lows and the touches at 3 kHz, a report every 10.667 ms while
/// anything plays.
#[derive(Debug)]
pub struct Wireless {
    sines: Sines,
    low: Low,
    reader: Reader,
    /// What the feed handed over, the player's own (`Feed::take`).
    q: Queue,
    /// The feed's frames owed to the next frame.
    owed: f64,
    next: Option<Instant>,
    counter: u8,
}

impl Default for Wireless {
    fn default() -> Wireless {
        Wireless { sines: Sines::default(), low: Low::new(BT_RATE), reader: Reader::default(), q: Queue::default(), owed: 0.0, next: None, counter: 0 }
    }
}

impl Wireless {
    /// The reports due by `now` (none while nothing plays).
    pub fn due(&mut self, sound: &Sound, now: Instant) -> Vec<[u8; 142]> {
        let fed = sound.feed.rate();
        let handover = sound.feed.handover();
        sound.feed.take(&mut self.q);
        let q = &mut self.q;
        let mut touches = lock(&sound.touches);
        let plays = !self.sines.quiet() || !q.is_empty() || !touches.is_empty();
        if !plays {
            self.next = None;
            sound.played[1].store(false, Relaxed);
            sound.ringing.store(false, Relaxed);
            return Vec::new();
        }
        let mut next = self.next.unwrap_or(now);
        if now.saturating_duration_since(next) > Duration::from_millis(100) {
            next = now; // fell behind (a stall): from now
        }
        if fed > 0 {
            Reader::not_late(q, handover);
        }
        let mut out = Vec::new();
        while next <= now {
            let frames: [[i8; 2]; BT_FRAMES] = std::array::from_fn(|_| {
                let (mut sum, mut n) = ([0.0f32; 2], 0);
                if fed > 0 {
                    self.owed += f64::from(fed) / f64::from(BT_RATE);
                    while self.owed >= 1.0 {
                        self.owed -= 1.0;
                        let s = self.reader.pop(q, handover);
                        (sum[0], sum[1], n) = (sum[0] + s[1], sum[1] + s[2], n + 1);
                    }
                    start_with_sound(&mut q.started, &mut touches, &mut self.sines);
                }
                let n = n.max(1) as f32;
                let low = self.low.step(sum[0] / n, sum[1] / n);
                let h = self.sines.frame(BT_RATE);
                let e = effects_frame(&mut touches, BT_RATE);
                [0, 1].map(|g| ((h[g] + low[g] + e[g]).clamp(-1.0, 1.0) * 127.0).round() as i8)
            });
            self.counter = self.counter.wrapping_add(1);
            out.push(haptics_report(self.counter, &frames));
            next += BT_EVERY;
        }
        self.next = Some(next);
        sound.played[1].store(out.iter().any(|r| r[13..13 + 2 * BT_FRAMES].iter().any(|&b| b != 0)), Relaxed);
        sound.ringing.store(!self.sines.quiet(), Relaxed);
        out
    }

    /// How long until the next report is due (none: nothing plays).
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.next.map(|n| n.saturating_duration_since(now))
    }
}

/// After a light with no colour of the controller's own: a dim blue (Linux's driver sets it after fading the
/// controller's own light out).
pub const DIM_BLUE: [u8; 3] = [0, 0, 128];
/// The light follows a vibration this long after its last motor; its brightness's fall (s).
const LIGHT_HOLD: Duration = Duration::from_millis(1500);
const LIGHT_FALL: f32 = 0.25;

/// A pass's output from the parts: the motors' bytes (right, left), and the light while a vibration's light plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    pub motors: (u8, u8),
    pub light: Option<[u8; 3]>,
}

/// The motors' parts played (`drive`), with what carries over from pass to pass: the light's envelope and the part it
/// follows.
#[derive(Debug)]
pub struct Driver {
    env: f32,
    last_on: Option<Instant>,
    at: Instant,
    light_by: Option<usize>,
    light: Option<([u8; 3], u16)>,
}

impl Default for Driver {
    fn default() -> Driver {
        Driver { env: 0.0, last_on: None, at: Instant::now(), light_by: None, light: None }
    }
}

impl Driver {
    /// The game's motors, each as its part plays it (a motor running with no part: the plain feel). `grips`: a player
    /// plays the grips; `ringing`: the sine still rings there.
    pub fn drive(&mut self, motors: Motors, parts: [Option<Part>; 2], tuning: &RumbleTuning, grips: bool, ringing: bool, now: Instant) -> Drive {
        const PLAIN: Part = Part { id: usize::MAX, vib: Vib::PLAIN };
        let parts = [parts[0].or(motors.small.then_some(PLAIN)), parts[1].or((motors.large != 0).then_some(PLAIN))];
        let (mut changed, mut plain) = ((0u8, 0u8), (0u8, 0u8));
        let mut light: Option<(Part, f32)> = None;
        for (p, own, l) in each(motors, parts) {
            let v = p.vib;
            let k = f32::from(v.strength) / 100.0;
            if v.style == Style::Classic {
                let grip = [f32::from(v.left) / 100.0, f32::from(v.right) / 100.0];
                let (r, lm) = motor_bytes(tuning.strengths(own));
                let at = |m: u8, g: f32| (f32::from(m) * k * g).round().min(255.0) as u8;
                let to = if v == Vib::PLAIN { &mut plain } else { &mut changed };
                *to = (to.0.max(at(r, grip[1])), to.1.max(at(lm, grip[0])));
            }
            if l > 0.0 && v.light.is_some() && light.is_none_or(|(_, x)| l * k > x) {
                light = Some((p, l * k));
            }
        }
        // The plain parts pause while the grips play a Haptic part's sine (the DualSense plays them only with its motors
        // still).
        let haptic = tones(motors, parts).iter().any(Option::is_some);
        let mut out = changed;
        if !(grips && (ringing || haptic)) {
            out = (out.0.max(plain.0), out.1.max(plain.1));
        }
        let dt = now.saturating_duration_since(self.at).as_secs_f32();
        self.at = now;
        let fell = self.env * (-dt / LIGHT_FALL).exp();
        self.env = match light {
            Some((p, lk)) => {
                let same = self.light_by == Some(p.id);
                self.light_by = Some(p.id);
                self.light = p.vib.light.map(|c| (c, p.vib.pulse));
                self.last_on = Some(now);
                lk.min(1.0).max(if same { fell } else { 0.0 })
            }
            None => fell,
        };
        let held = self.last_on.is_some_and(|t| now.saturating_duration_since(t) < LIGHT_HOLD);
        let light = match self.light {
            Some((c, pulse)) if held => {
                let b = 1.0 - f32::from(pulse) / 100.0 * (1.0 - self.env);
                Some(c.map(|x| (f32::from(x) * b).round() as u8))
            }
            _ => None,
        };
        Drive { motors: out, light }
    }
}

/// The light bar as the reports leave it: a vibration's light sets it while it plays (each colour sent once), then it
/// is given back once (`DIM_BLUE`), and no report carries it again.
#[derive(Debug, Default)]
struct Light {
    sent: Option<[u8; 3]>,
}

impl Light {
    fn out(&mut self, playing: Option<[u8; 3]>) -> Option<[u8; 3]> {
        match playing {
            Some(c) if self.sent != Some(c) => {
                self.sent = Some(c);
                Some(c)
            }
            Some(_) => None,
            None => self.give_back(),
        }
    }

    fn give_back(&mut self) -> Option<[u8; 3]> {
        self.sent.take().map(|_| DIM_BLUE)
    }
}

/// R2's effect as the reports leave it: a new effect sent once; let go once (`TRIGGER_OFF`) when none is wanted after
/// one.
#[derive(Debug, Default)]
struct R2 {
    sent: Option<[u8; 11]>,
}

impl R2 {
    fn out(&mut self, want: Option<[u8; 11]>) -> Option<[u8; 11]> {
        if want == self.sent {
            return None;
        }
        let was = std::mem::replace(&mut self.sent, want);
        want.or(was.map(|_| TRIGGER_OFF))
    }
}

/// A pass's output: the report's motors and extras, and the time to the next pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Out {
    pub motors: (u8, u8),
    pub extras: Extras,
    pub wait: Duration,
}

/// The feel a pass: the parts (`Driver`), the light bar and R2 sent when they change, R2's kick on each shot, the
/// sine's target for the grips' players.
#[derive(Debug, Default)]
pub struct Pass {
    driver: Driver,
    /// R2's kick: its trigger, until when; the kicks counted when last seen.
    kick: Option<(Trigger, Instant)>,
    seen: Option<u32>,
    light: Light,
    r2: R2,
}

impl Pass {
    /// The pass at `now` for the feel `m` of `motors`; `cable`: the cable's sound device is open; `grips`: a player
    /// plays the grips.
    pub fn step(&mut self, motors: Motors, m: &Moment, tuning: &RumbleTuning, sound: &Sound, cable: bool, grips: bool, now: Instant) -> Out {
        if self.seen.is_some_and(|s| s != m.kicks)
            && let Some(k) = m.kick.filter(|k| k.kick > 0)
        {
            self.kick = Some((k, now + Duration::from_millis(u64::from(k.length))));
        }
        self.seen = Some(m.kicks);
        let d = self.driver.drive(motors, m.parts, tuning, grips, sound.ringing(), now);
        let [speaker, _] = sound.sounding();
        let mut wait = PASS;
        let r2 = match self.kick {
            Some((k, until)) if now < until => {
                wait = wait.min(until - now);
                k.kick_effect()
            }
            _ => m.r2.and_then(|t| t.pull_effect()),
        };
        let extras = Extras {
            light_bar: self.light.out(d.light),
            // The grips' sound mode the whole time the feel plays (the rumble bits only while a motor runs), as SH
            // Studio keeps it: never switched on and off with each step's sound.
            audio_haptics: true,
            speaker: cable && speaker,
            r2: self.r2.out(r2),
        };
        Out { motors: d.motors, extras, wait }
    }

    /// The feel left: what it set on the controller given back once (the light, R2), then nothing.
    pub fn give_back(&mut self) -> Extras {
        Extras { light_bar: self.light.give_back(), r2: self.r2.out(None), ..Extras::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HAPTIC: Vib = Vib { style: Style::Haptic, strength: 150, light: Some([255, 170, 0]), pulse: 0, ..Vib::PLAIN };

    fn part(id: usize, vib: Vib) -> Option<Part> {
        Some(Part { id, vib })
    }

    /// The parts: the plain feel is the motors as before; a Haptic part plays in the grips at its strength, its light
    /// shown; a plain part paused while the grips play, a changed Classic one not; the light held 1.5 s, then none.
    #[test]
    fn the_parts() {
        let t = RumbleTuning::OWNER;
        let t0 = Instant::now();
        let mut d = Driver::default();
        let plain = d.drive(Motors { small: true, large: 0x60 }, [None, None], &t, true, false, t0);
        assert_eq!((plain.motors, plain.light), (motor_bytes(t.strengths(Motors { small: true, large: 0x60 })), None));
        // The shot (Haptic, 150 %) on the large motor at full, the heartbeat (plain) on the small: the beat paused.
        let shot = d.drive(Motors { small: true, large: 0xFF }, [part(14, Vib::PLAIN), part(1, HAPTIC)], &t, true, false, t0);
        assert_eq!((shot.motors, shot.light), ((0, 0), Some([255, 170, 0])));
        // No player for the grips: nothing pauses.
        let none = Driver::default().drive(Motors { small: true, large: 0xFF }, [part(14, Vib::PLAIN), part(1, HAPTIC)], &t, false, false, t0);
        assert_eq!(none.motors, motor_bytes(t.strengths(Motors { small: true, large: 0 })));
        // A changed Classic part plays on while the grips ring: half strength, the left grip only.
        let half = Vib { strength: 50, right: 0, ..Vib::PLAIN };
        let c = Driver::default().drive(Motors { small: false, large: 0x20 }, [None, part(3, half)], &t, true, true, t0);
        let (_, left) = motor_bytes(t.strengths(Motors { small: false, large: 0x20 }));
        assert_eq!(c.motors, (0, (f32::from(left) * 0.5).round() as u8));
        // The light after the shot's motors stop: held 1.5 s (steady, pulse 0), then none.
        assert_eq!(d.drive(Motors::default(), [None; 2], &t, true, false, t0 + Duration::from_millis(1000)).light, Some([255, 170, 0]));
        assert_eq!(d.drive(Motors::default(), [None; 2], &t, true, false, t0 + Duration::from_millis(1600)).light, None);
        // The pulse: brightness follows the envelope as it falls.
        let mut p = Driver::default();
        let pulsing = Vib { pulse: 100, ..HAPTIC };
        p.drive(Motors { small: false, large: 0xFF }, [None, part(1, pulsing)], &t, true, false, t0);
        let later = p.drive(Motors::default(), [None; 2], &t, true, false, t0 + Duration::from_millis(250)).light.unwrap();
        assert!(later[0] > 80 && later[0] < 110, "e^-1 of full: {later:?}");
    }

    /// The sines a step's motors leave: one for each Haptic part playing, at its level in each grip (strength and share,
    /// up to 200 %), its pitch and its ring; none for a plain part or a still motor.
    #[test]
    fn the_sines() {
        assert_eq!(tones(Motors { small: true, large: 0 }, [part(14, Vib::PLAIN), None]), [None; 2]);
        let left = Vib { left: 50, ..HAPTIC };
        let shot = Tone { id: 1, level: [0.75, 1.5], hz: HAPTIC.hz(), release: 0.08 };
        assert_eq!(tones(Motors { small: true, large: 0xFF }, [part(14, Vib::PLAIN), part(1, left)]), [None, Some(shot)]);
        let beat = Vib { strength: 95, sharp: 0, ring: 11, ..HAPTIC };
        let beating = Tone { id: 16, level: [0.95; 2], hz: 30.0, release: 0.011 };
        assert_eq!(tones(Motors { small: true, large: 0xFF }, [part(16, beat), part(1, left)]), [Some(beating), Some(shot)]);
        assert_eq!(tones(Motors::default(), [None; 2]), [None; 2]);
    }

    /// A shot fired during a heartbeat's beat: each plays its own sine, added together (held to full), and each ends with
    /// its own pitch and ring: the beat's 11 ms at 30 Hz, the shot's 138 ms at 41 Hz after it.
    #[test]
    fn each_part_its_own_sine() {
        const RATE: f32 = 48_000.0;
        let beat = Tone { id: 16, level: [0.95; 2], hz: 30.0, release: 0.011 };
        let shot = Tone { id: 1, level: [1.2; 2], hz: 30.0 + 2.7 * 4.0, release: 0.138 };
        let mut s = Sines::default();
        let run = |s: &mut Sines, n: usize| (0..n).map(|_| s.frame(RATE)[0]).collect::<Vec<f32>>();
        // Rising zero crossings a second.
        let hz = |x: &[f32]| x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 * RATE / x.len() as f32;
        s.ask([Some(beat), None]);
        run(&mut s, 800);
        s.ask([Some(beat), Some(shot)]);
        let both = run(&mut s, 800);
        assert!(both.iter().all(|x| x.abs() <= 1.0) && both.iter().any(|x| x.abs() == 1.0), "added, held to full");
        s.ask([None, Some(shot)]);
        run(&mut s, (0.011 * RATE) as usize + 2);
        assert_eq!(s.playing.iter().map(|p| p.tone.id).collect::<Vec<_>>(), [1], "the beat rang out its own 11 ms");
        let alone = run(&mut s, 4_800);
        assert!((hz(&alone) - shot.hz).abs() < 1.5, "the shot at its own pitch: {}", hz(&alone));
        s.ask([None; 2]);
        let ring = run(&mut s, 9_600);
        let last = ring.iter().rposition(|x| *x != 0.0).unwrap() as f32 / RATE;
        assert!((0.15..0.2).contains(&last), "the shot's own ring (138 ms past full scale): {last}");
        assert!((hz(&ring[..4_800]) - shot.hz).abs() < 2.5 && s.quiet(), "at its own pitch: {}", hz(&ring[..4_800]));
    }

    /// The pass: R2's pull while the gun is held, its kick on a new shot (sent once each), the pull again after;
    /// the light sent once, given back once; the feel left gives back the light and R2.
    #[test]
    fn the_pass() {
        let t = RumbleTuning::OWNER;
        let sound = Sound::default();
        let gun = Trigger { pull: Pull::Gun, kick: 6, buzz: 90, length: 120, ..Trigger::NONE };
        let t0 = Instant::now();
        let mut p = Pass::default();
        let m = Moment { r2: Some(gun), kick: Some(gun), ..Moment::default() };
        let out = p.step(Motors::default(), &m, &t, &sound, false, true, t0);
        assert_eq!((out.motors, out.extras.r2, out.extras.light_bar), ((0, 0), gun.pull_effect(), None));
        assert!(out.extras.audio_haptics, "the grips' sound mode with nothing sounding: on while the feel plays");
        let shot = Moment { parts: [None, part(1, HAPTIC)], kicks: 1, ..m };
        let out = p.step(Motors { small: false, large: 0xFF }, &shot, &t, &sound, false, true, t0 + Duration::from_millis(16));
        assert_eq!((out.motors, out.extras.r2, out.extras.light_bar), ((0, 0), gun.kick_effect(), Some([255, 170, 0])));
        assert!(out.extras.audio_haptics);
        let out = p.step(Motors { small: false, large: 0xFF }, &shot, &t, &sound, false, true, t0 + Duration::from_millis(24));
        assert_eq!((out.extras.r2, out.extras.light_bar), (None, None), "sent once each");
        let quiet = Moment { kicks: 1, ..m };
        let out = p.step(Motors::default(), &quiet, &t, &sound, false, true, t0 + Duration::from_millis(200));
        assert_eq!(out.extras.r2, gun.pull_effect(), "the kick over: the pull again");
        assert!(out.extras.audio_haptics);
        let out = p.step(Motors::default(), &quiet, &t, &sound, false, true, t0 + Duration::from_millis(1700));
        assert_eq!(out.extras.light_bar, Some(DIM_BLUE), "given back once");
        let back = p.give_back();
        assert_eq!((back.r2, back.light_bar), (Some(TRIGGER_OFF), None));
        assert_eq!(p.give_back(), Extras::default());
        // The first moment seen is no new shot.
        let mut fresh = Pass::default();
        let out = fresh.step(Motors::default(), &Moment { kicks: 7, ..m }, &t, &sound, false, true, t0);
        assert_eq!(out.extras.r2, gun.pull_effect());
    }

    /// The trigger effects' bytes: a gun's give-way, a resistance, a kick, the let-go.
    #[test]
    fn trigger_bytes() {
        let gun = Trigger { pull: Pull::Gun, start: 2, give: 5, force: 2, ..Trigger::NONE };
        assert_eq!(gun.pull_effect(), Some([0x25, 0x24, 0, 1, 0, 0, 0, 0, 0, 0, 0]));
        let resist = Trigger { pull: Pull::Resist, start: 8, force: 3, ..Trigger::NONE };
        let z = resist.pull_effect().unwrap();
        assert_eq!(z[0], 0x21);
        assert_eq!((z[1], z[2]), (0x00, 0x03));
        assert_eq!(u32::from_le_bytes([z[3], z[4], z[5], z[6]]), 2 << 24 | 2 << 27);
        let kick = Trigger { kick: 4, buzz: 40, ..Trigger::NONE };
        let k = kick.kick_effect().unwrap();
        assert_eq!((k[0], k[1], k[2], k[9]), (0x26, 0xFF, 0x03, 40));
        assert_eq!(Trigger::NONE.kick_effect(), None);
        assert_eq!(Trigger::NONE.pull_effect(), None);
    }

    /// The cable's player: the sine and the touches in channels 3-4, the game's sound on the speaker (1-2) and its lows
    /// in the grips; what played and what rings told.
    #[test]
    fn the_cable() {
        let sound = Arc::new(Sound::new(Arc::new(Feed::default())));
        let mut cable = CablePlay::new(sound.clone(), 4);
        let block: Vec<Frame> = (0..4_800).map(|i| [((i as f32) * 0.05).sin() * 0.5, 0.0, 0.0]).collect();
        sound.feed.push_with(48_000, &block[..2_400], &[(0, Mark::Tones([None, Some(Tone { id: 1, level: [1.0, 0.5], hz: 100.0, release: 0.08 })]))]);
        sound.feed.push(48_000, &block[2_400..]);
        let mut out = vec![0.0f32; 4 * 2_400];
        cable.fill(&mut out);
        let peak = |c: usize| out.chunks(4).map(|f| f[c].abs()).fold(0.0f32, f32::max);
        assert!(peak(0) > 0.4 && peak(1) > 0.4, "the speaker: {}", peak(0));
        assert!(peak(2) > 0.9 && (0.3..0.75).contains(&peak(3)), "the grips: {} {}", peak(2), peak(3));
        assert_eq!(sound.sounding(), [true, true]);
        assert!(sound.ringing());
        // A tap in the grips alone (it came with a silent sound), the left at half.
        let quiet = Arc::new(Sound::new(Arc::new(Feed::default())));
        let tap = Effect { form: Form::Tap, strength: 100, tone: 40, length: 50, left: 50, right: 100 };
        quiet.feed.push_with(48_000, &[[0.0; 3]; 512], &[(0, Mark::Touch(tap))]);
        quiet.feed.push(48_000, &[[0.0; 3]; 512]);
        assert_eq!(quiet.sounding(), [false, true]);
        let mut c = CablePlay::new(quiet.clone(), 4);
        let mut out = vec![0.0f32; 4 * 4_800];
        c.fill(&mut out);
        let peak = |out: &[f32], c: usize| out.chunks(4).map(|f| f[c].abs()).fold(0.0f32, f32::max);
        assert!(peak(&out, 0) == 0.0 && peak(&out, 3) > 0.5 && (peak(&out, 2) - peak(&out, 3) / 2.0).abs() < 0.05, "{} {} {}", peak(&out, 0), peak(&out, 2), peak(&out, 3));
        c.fill(&mut out);
        assert!(peak(&out, 2) == 0.0 && peak(&out, 3) == 0.0, "the tap played out");
    }

    /// A touch that came with the sound: the cable's player starts it as it reaches its frame in the feed (the feed's
    /// two hand-overs in first, as for the sound), at its strength in the grips, nothing on the speaker.
    #[test]
    fn a_touch_with_the_sound() {
        let sound = Arc::new(Sound::new(Arc::new(Feed::default())));
        let tap = Effect { form: Form::Tap, strength: 100, tone: 40, length: 50, left: 100, right: 100 };
        sound.feed.push_with(48_000, &[[0.0; 3]; 512], &[(100, Mark::Touch(tap))]);
        assert_eq!(sound.sounding(), [false, true], "the grips sound from the hand-over");
        let mut cable = CablePlay::new(sound.clone(), 4);
        let mut out = vec![0.0f32; 4 * 512];
        cable.fill(&mut out);
        assert!(out.iter().all(|x| *x == 0.0), "one hand-over in: not yet");
        sound.feed.push(48_000, &[[0.0; 3]; 512]);
        sound.feed.push(48_000, &[[0.0; 3]; 512]);
        cable.fill(&mut out);
        let first = out.chunks(4).position(|f| f[3] != 0.0).expect("the touch");
        assert!((97..=100).contains(&first), "on its frame: {first}");
        assert!(out.chunks(4).all(|f| f[0] == 0.0 && f[2] == f[3]));
        assert!(out.chunks(4).map(|f| f[3].abs()).fold(0.0f32, f32::max) > 0.5);
    }

    /// The grips' sine a step asks for: from its frame in the feed to the frame where a later step stops it (a 33 ms
    /// heartbeat beat: 1,600 frames), then its ring, wherever the player's blocks fall.
    #[test]
    fn a_sine_with_its_step() {
        let beat = Tone { id: 16, level: [0.95; 2], hz: 30.0, release: 0.011 };
        for block in [256usize, 512, 480] {
            let sound = Arc::new(Sound::new(Arc::new(Feed::default())));
            let frames = vec![[0.0f32; 3]; 4 * 512];
            sound.feed.push_with(48_000, &frames[..512], &[(100, Mark::Tones([Some(beat), None]))]);
            sound.feed.push(48_000, &frames[512..1024]);
            sound.feed.push(48_000, &frames[1024..1536]);
            sound.feed.push_with(48_000, &frames[1536..], &[(164, Mark::Tones([None; 2]))]);
            let mut cable = CablePlay::new(sound.clone(), 4);
            let mut grips = Vec::new();
            let mut out = vec![0.0f32; 4 * block];
            while grips.len() < 3_000 {
                cable.fill(&mut out);
                grips.extend(out.chunks(4).map(|f| f[3]));
            }
            // The feed's frame n plays at output frame n - 2 (the player's two frames between taking and playing).
            let heard: Vec<usize> = grips.iter().enumerate().filter(|(_, x)| **x != 0.0).map(|(i, _)| i).collect();
            let (first, last) = (heard[0], *heard.last().unwrap());
            assert!((98..=100).contains(&first), "starts on its frame: {first} ({block})");
            assert!((1_698..=1_700 + 528).contains(&last), "stops 1,600 frames later and rings 11 ms: {last} ({block})");
            assert!(grips[1_650].abs() > 0.0 && grips[1_699 + 530..].iter().all(|x| *x == 0.0), "{block}");
        }
    }

    /// Bluetooth: report 32h every 10.667 ms while the grips play, none once still; its layout and CRC.
    #[test]
    fn bluetooth_reports() {
        let sound = Sound::default();
        let on = Tone { id: 1, level: [1.0; 2], hz: 150.0, release: 0.05 };
        sound.feed.push_with(48_000, &[[0.0; 3]; 512], &[(0, Mark::Tones([None, Some(on)]))]);
        sound.feed.push(48_000, &[[0.0; 3]; 512]);
        let mut w = Wireless::default();
        let t0 = Instant::now();
        let r = w.due(&sound, t0);
        let r2 = w.due(&sound, t0 + Duration::from_millis(33));
        assert_eq!((r.len(), r2.len()), (1, 3));
        assert!(w.wait(t0 + Duration::from_millis(33)).unwrap() <= Duration::from_millis(11));
        let x = r2[2];
        assert_eq!((x[0], x[2], x[3], x[11], x[12]), (0x32, 0x91, 7, 0x92, 0x40));
        assert!(x[13..77].iter().any(|&b| b != 0));
        assert_eq!(super::super::dualsense::crc32(&[&[0xA2], &x[..138]]).to_le_bytes(), x[138..142]);
        for m in [&[(0, Mark::Tones([None; 2]))][..], &[]] {
            sound.feed.push_with(48_000, &[[0.0; 3]; 512], m);
        }
        let mut later = t0 + Duration::from_millis(40);
        w.due(&sound, later);
        while w.wait(later).is_some() {
            later += Duration::from_millis(11);
            w.due(&sound, later);
            assert!(later < t0 + Duration::from_secs(2), "it goes quiet");
        }
        assert!(!sound.ringing() && w.wait(later).is_none());
    }

    /// The shapes: a tap fades at once, a double tap knocks twice, a rising one climbs then clicks, a falling one
    /// falls, a buzz holds.
    #[test]
    fn the_shapes() {
        let e = |form| Effect { form, length: 100, ..Effect::OFF };
        assert!(e(Form::Tap).at(0.0).0 == 1.0 && e(Form::Tap).at(0.05).0 < 0.2);
        assert!(e(Form::DoubleTap).at(0.049).0 < 0.1 && e(Form::DoubleTap).at(0.05).0 == 1.0);
        assert!(e(Form::Rising).at(0.01).0 < e(Form::Rising).at(0.09).0);
        assert_eq!(e(Form::Rising).at(0.1).1, 1.5);
        assert!(e(Form::Falling).at(0.01).0 > e(Form::Falling).at(0.09).0);
        assert!((e(Form::Buzz).at(0.05).0 - 1.0).abs() < 1e-6);
        assert_eq!(e(Form::Rising).seconds(), 0.125);
    }
}
