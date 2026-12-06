// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The mixer's face: what the game and the disc reader hand the sound, as plain data. No sound device and no mixing
//! live here; the real mixer (engine/sound) drains what each step sends and plays it on the device at its own rate.
//!
//! How it fits together:
//! - The disc reader makes samples (`Pcm`), envelopes (`Envelope` of four `Segment`s in seconds) and the reverb types'
//!   settings (`ReverbSettings`). The game adds samples and streams to the mixer's stores (`samples()`, `streams()`) and gets
//!   ids back.
//! - Each game step the game calls `play`, `set_rate`, `key_off`, `start_stream` and the rest. Each call is queued
//!   with its place in the step's frame (`When`, in `RATE` units from the frame's start), so a note lands on its
//!   sample and voice and picture stay in step.
//! - The engine's loop calls `end_step` after each step: it hands back the step's commands in the order they land
//!   (`StepCommands`), for the real mixer to play from that frame's place on the audio clock, and publishes the
//!   voices' state as it stands at the frame's end.
//! - What the game reads back (`playing`, `envelope_level`) is that published state: worked out here from the
//!   commands, the samples' lengths and the envelopes, never from the device, so it is the same every run for the
//!   same commands. Inside a step the game sees the state at the step's start; a voice played in this step reads as
//!   playing, at its envelope's level at its start. A voice never played, stopped or ended reads as not playing, at
//!   level 0. Without a mixer (`Services::mixer` is `None`, as in the game's tests) the game decides for itself.
//!
//! The fixed numbers in it, and who decided them:
//!
//! | Number | Who decided it | What it is here |
//! |---|---|---|
//! | `RATE` 44,100 | The game's song timer counts in it (its tick is 7,329 / 96 of one), and the samples are made at it | The timeline unit only; the device plays at its own rate and resamples |
//! | Voices, samples, streams at once | No limit of the game's | No cap; ids count up and are never reused |
//! | `REVERB_RATE` 22,050 | The game's reverb settings: their distances count its steps, their gains are set for it, and it keeps the reverb under 11 kHz | The reverb's own rate at any output rate |
//! | A rising exponential's last quarter at a quarter of the speed | The game's envelopes (the disc reader's curves) | Kept, as a curve in seconds |
//! | A falling exponential's floor below silence | The game's envelopes (the disc reader's curves) | Kept, carried in each `Segment` |

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// The mixer's timeline unit: 44,100 a second. Samples are made at it and a command's place in its frame is counted
/// in it; the game's song timer keeps its tempo in it. The device plays at its own rate.
pub const RATE: u32 = 44_100;

/// Where a command lands: `RATE` units after the start of the game frame of the step that sent it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct When(pub u32);

impl When {
    /// The place in seconds after the frame's start.
    pub fn seconds(self) -> f64 {
        f64::from(self.0) / f64::from(RATE)
    }
}

/// A sample in the mixer's store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SampleId(pub u32);

/// A stream's sound in the mixer's store (a voice line's or a movie's), started any number of times.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RecordId(pub u32);

/// One voice the mixer plays: one note, from `play` until it ends. Never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VoiceId(pub u64);

/// One stream playing, from `start_stream` until it stops or ends. Never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StreamId(pub u64);

/// A sample: mono 16-bit sound at its own rate, looping back to `loop_start` (in samples) when it has one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pcm {
    pub samples: Vec<i16>,
    /// Samples a second.
    pub rate: u32,
    pub loop_start: Option<usize>,
}

/// A stream's sound: 16-bit, at its own rate, mono or stereo (a stereo frame is a left and a right sample).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StreamPcm {
    pub samples: Vec<i16>,
    /// Frames a second.
    pub rate: u32,
    pub stereo: bool,
}

impl StreamPcm {
    /// Its frames.
    pub fn frames(&self) -> usize {
        if self.stereo { self.samples.len() / 2 } else { self.samples.len() }
    }
}

/// How a segment of an envelope moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Curve {
    /// At one speed all the way.
    #[default]
    Linear,
    /// Rising: at full speed to three quarters, the last quarter at a quarter of it. Falling: toward `floor` below
    /// silence, its distance shrinking by the same share each moment, down to the knee at twice the floor, then in a
    /// straight line to silence at the speed it would have at the floor.
    Exponential,
}

/// One segment of an envelope: it moves the level toward `to_level` (0 silence, 1 full), up or down, and ends there.
/// `time` is the seconds it takes over the whole range from silence to full (a linear segment's speed is
/// `1 / time`); infinite: it never moves; 0: it ends at once. A segment never moves the level away from its
/// `to_level`: one already past it ends at once where the level is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Segment {
    pub curve: Curve,
    pub rising: bool,
    pub time: f32,
    pub to_level: f32,
    /// A falling exponential's floor below silence (0 for every other segment).
    pub floor: f32,
}

/// A note's envelope: the attack from silence, the decay, then the sustain while the note is held (it holds its
/// level once it reaches its end), and the release from wherever the level is when the note is let go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Envelope {
    pub attack: Segment,
    pub decay: Segment,
    pub sustain: Segment,
    pub release: Segment,
}

impl Envelope {
    /// The level `at` seconds after the note starts, let go `released` seconds after it starts (none: held).
    pub fn level(&self, at: f32, released: Option<f32>) -> f32 {
        self.level_at(f64::from(at), released.map(f64::from)) as f32
    }

    fn level_at(&self, at: f64, released: Option<f64>) -> f64 {
        let at = at.max(0.0);
        let held = released.map_or(at, |r| r.clamp(0.0, at));
        let level = walk(&[self.attack, self.decay, self.sustain], 0.0, held);
        match released {
            Some(r) if at > r.max(0.0) => walk(&[self.release], level, at - r.max(0.0)),
            _ => level,
        }
    }
}

/// The level after `time` seconds through `segments` in turn from `from`; the last one holds its end.
fn walk(segments: &[Segment], from: f64, mut time: f64) -> f64 {
    let mut level = from;
    for s in segments {
        let length = s.length(level);
        if time < length {
            return s.after(level, time);
        }
        time -= length;
        level = s.end(level);
    }
    level
}

/// A falling exponential's shape: its floor and its time constant, when its floor makes one (0 < floor < 1/2).
struct Fall {
    floor: f64,
    constant: f64,
}

impl Segment {
    fn target(&self) -> f64 {
        f64::from(self.to_level)
    }

    /// Whether the level `from` still has a way to go.
    fn moves_from(&self, from: f64) -> bool {
        if self.rising { from < self.target() } else { from > self.target() }
    }

    /// Where it ends from `from`.
    fn end(&self, from: f64) -> f64 {
        if self.moves_from(from) { self.target() } else { from }
    }

    fn fall(&self) -> Option<Fall> {
        let (time, floor) = (f64::from(self.time), f64::from(self.floor));
        if self.curve != Curve::Exponential || self.rising || !(floor > 0.0 && floor < 0.5) {
            return None;
        }
        // The whole range: down to the knee (twice the floor) in ln((1 + floor) / (3 floor)) time constants, then one
        // more along the straight line to silence.
        let constant = time / (((1.0 + floor) / (3.0 * floor)).ln() + 1.0);
        Some(Fall { floor, constant })
    }

    /// Seconds from `from` to its end (infinite: never).
    fn length(&self, from: f64) -> f64 {
        let time = f64::from(self.time);
        if !self.moves_from(from) || time <= 0.0 {
            return 0.0;
        }
        if !time.is_finite() {
            return f64::INFINITY;
        }
        let to = self.target();
        match (self.curve, self.rising, self.fall()) {
            (Curve::Exponential, true, _) => {
                let straight = time / 1.75;
                let low = (to.min(0.75) - from).max(0.0) * straight;
                let high = (to - from.max(0.75)).max(0.0) * 4.0 * straight;
                low + high
            }
            (Curve::Exponential, false, Some(Fall { floor, constant })) => {
                let knee = 2.0 * floor;
                let line = |from: f64, to: f64| (from - to) * constant / knee;
                if from <= knee {
                    line(from, to)
                } else if to >= knee {
                    constant * ((from + floor) / (to + floor)).ln()
                } else {
                    constant * ((from + floor) / (3.0 * floor)).ln() + line(knee, to)
                }
            }
            _ => (to - from).abs() * time,
        }
    }

    /// The level `time` seconds on from `from`, before its end.
    fn after(&self, from: f64, time: f64) -> f64 {
        let whole = f64::from(self.time);
        let level = match (self.curve, self.rising, self.fall()) {
            (Curve::Exponential, true, _) => {
                let straight = whole / 1.75;
                let to_knee = (0.75 - from).max(0.0) * straight;
                if time <= to_knee { from + time / straight } else { from.max(0.75) + (time - to_knee) / (4.0 * straight) }
            }
            (Curve::Exponential, false, Some(Fall { floor, constant })) => {
                let knee = 2.0 * floor;
                let to_knee = if from > knee { constant * ((from + floor) / (3.0 * floor)).ln() } else { 0.0 };
                if time <= to_knee {
                    (from + floor) * (-time / constant).exp() - floor
                } else {
                    from.min(knee) - (time - to_knee) * knee / constant
                }
            }
            (_, true, _) => from + time / whole,
            (_, false, _) => from - time / whole,
        };
        let to = self.target();
        if self.rising { level.clamp(from, to) } else { level.clamp(to, from) }
    }
}

/// The reverb's own rate: half `RATE`. Its settings count their distances in its steps and set their gains for them.
pub const REVERB_RATE: u32 = RATE / 2;

/// The settings of one of the game's reverb types: one memory of `memory` cells that moves one cell on each step (at
/// `REVERB_RATE`); every read and write sits a distance (in cells) ahead of where it stands, wrapping round the
/// memory. Gains are 1 full; `[left, right]` where a setting is per side.
///
/// Each step, each side (left, then right), in this order:
/// - its input times `input`, plus `reflection` times what it reads back at `own_from` (and, for the other side's
///   reflection, at `cross_from`); each smoothed with what it wrote last (the cell before `own_to` or `cross_to`):
///   `new x smoothing + last x (1 - smoothing)`, and written at `own_to` and `cross_to`;
/// - the four echoes read at `echoes` times `echo_gains`, summed;
/// - two all-pass stages in a row (`diffusers`), each writing at its `to` and reading back `span` cells behind it;
/// - out: the second stage's read back plus its new value times its gain.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReverbSettings {
    pub memory: u32,
    pub input: [f32; 2],
    pub reflection: f32,
    pub smoothing: f32,
    pub own_from: [u32; 2],
    pub own_to: [u32; 2],
    pub cross_from: [u32; 2],
    pub cross_to: [u32; 2],
    pub echoes: [[u32; 4]; 2],
    pub echo_gains: [f32; 4],
    pub diffusers: [Diffuser; 2],
}

/// One all-pass stage of the reverb: written at `to` on each side, read back `span` cells behind, at `gain`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Diffuser {
    pub to: [u32; 2],
    pub span: u32,
    pub gain: f32,
}

impl crate::named::Named for ReverbSettings {
    fn visit(&mut self, v: &mut dyn crate::named::Visitor) {
        use crate::named::Field;
        self.memory.visit_field("memory", v);
        self.input.visit_field("input", v);
        self.reflection.visit_field("reflection", v);
        self.smoothing.visit_field("smoothing", v);
        self.own_from.visit_field("own_from", v);
        self.own_to.visit_field("own_to", v);
        self.cross_from.visit_field("cross_from", v);
        self.cross_to.visit_field("cross_to", v);
        self.echoes.visit_field("echoes", v);
        self.echo_gains.visit_field("echo_gains", v);
        self.diffusers.visit_field("diffusers", v);
    }
}

impl crate::named::Named for Diffuser {
    fn visit(&mut self, v: &mut dyn crate::named::Visitor) {
        use crate::named::Field;
        self.to.visit_field("to", v);
        self.span.visit_field("span", v);
        self.gain.visit_field("gain", v);
    }
}

/// A voice to play: a sample at `rate` times its own rate (1 its own pitch), at `left` and `right` amounts (1 full;
/// negative plays that side inverted), shaped by `envelope`, looping back to `loop_start` when it has one, and fed to
/// the reverb or not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceSpec {
    pub sample: SampleId,
    pub loop_start: Option<usize>,
    pub rate: f32,
    pub left: f32,
    pub right: f32,
    pub envelope: Envelope,
    pub reverb: bool,
}

/// One thing the game asked of the mixer.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Play { voice: VoiceId, spec: VoiceSpec },
    SetRate { voice: VoiceId, rate: f32 },
    SetVolume { voice: VoiceId, left: f32, right: f32 },
    SetReverb { voice: VoiceId, on: bool },
    /// The note let go: its envelope's release starts.
    KeyOff { voice: VoiceId },
    /// Silent at once.
    Stop { voice: VoiceId },
    /// The voice is music: it also goes to a music-only recording (for checking the music on its own).
    MarkMusic { voice: VoiceId },
    /// The voice is the app's own (a menu's sound): the whole game's volume leaves it alone.
    Own { voice: VoiceId },
    /// The voice plays on the controller too: `speaker` on its speaker, `grips` felt in its grips (1 as it plays).
    OnController { voice: VoiceId, speaker: f32, grips: f32 },
    /// A sound's touch, felt in the controller's grips from here (`controller_sound`): handed over with the sound.
    Touch { touch: crate::controller_sound::Effect },
    /// The sines of the step's vibrations in the controller's grips from here (`controller_sound`): handed over with
    /// the sound.
    Tones { tones: [Option<crate::controller_sound::Tone>; 2] },
    /// The reverb's settings and its depth on each side (1 full).
    Reverb { settings: ReverbSettings, left: f32, right: f32 },
    /// Everything's volume (1 full).
    MasterVolume { amount: f32 },
    /// Both sides mixed to one.
    Mono { on: bool },
    /// Stream `record` from frame `from`, at `left` and `right` amounts (1 full).
    StartStream { stream: StreamId, record: RecordId, from: usize, left: f32, right: f32 },
    SetStreamVolume { stream: StreamId, left: f32, right: f32 },
    StopStream { stream: StreamId },
}

/// A command and where it lands in its step's frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Timed {
    pub at: When,
    pub command: Command,
}

/// What one step sent: its game frame (counted from 0) and its commands in the order they land (by place, and in the
/// order sent at one place).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepCommands {
    pub frame: u64,
    pub commands: Vec<Timed>,
}

/// A voice's state as published at a step's end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceState {
    /// Its envelope's level (0 silence, 1 full).
    pub envelope_level: f32,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The mixer's samples, by id. A sample stays until it is removed; a voice playing it keeps it until it ends.
#[derive(Debug, Default)]
pub struct Samples {
    list: Mutex<Vec<Option<Arc<Pcm>>>>,
}

impl Samples {
    pub fn add(&self, pcm: Pcm) -> SampleId {
        let mut list = lock(&self.list);
        list.push(Some(Arc::new(pcm)));
        SampleId((list.len() - 1) as u32)
    }

    pub fn get(&self, id: SampleId) -> Option<Arc<Pcm>> {
        lock(&self.list).get(id.0 as usize).cloned().flatten()
    }

    pub fn remove(&self, id: SampleId) {
        if let Some(slot) = lock(&self.list).get_mut(id.0 as usize) {
            *slot = None;
        }
    }
}

/// The mixer's streams' sounds, by id. Each stays until it is removed; a stream playing it keeps it until it ends.
#[derive(Debug, Default)]
pub struct Streams {
    list: Mutex<Vec<Option<Arc<StreamPcm>>>>,
}

impl Streams {
    pub fn add(&self, pcm: StreamPcm) -> RecordId {
        let mut list = lock(&self.list);
        list.push(Some(Arc::new(pcm)));
        RecordId((list.len() - 1) as u32)
    }

    pub fn get(&self, id: RecordId) -> Option<Arc<StreamPcm>> {
        lock(&self.list).get(id.0 as usize).cloned().flatten()
    }

    pub fn remove(&self, id: RecordId) {
        if let Some(slot) = lock(&self.list).get_mut(id.0 as usize) {
            *slot = None;
        }
    }
}

/// A voice as the state works it out: where it is in its sample and its envelope, on the timeline (seconds from the
/// first frame's start).
#[derive(Clone, Debug)]
struct Model {
    start: f64,
    envelope: Envelope,
    /// Seconds after its start that it was let go.
    released: Option<f64>,
    /// Its sample's length in samples; none when it loops.
    length: Option<f64>,
    /// Its sample's own rate, and the voice's rate on it.
    own_rate: f64,
    rate: f64,
    /// Where it is in its sample, at `since`.
    position: f64,
    since: f64,
    stopped: bool,
}

impl Model {
    fn advance(&mut self, t: f64) {
        if t > self.since {
            self.position += self.rate * self.own_rate * (t - self.since);
            self.since = t;
        }
    }

    fn level(&self, t: f64) -> f64 {
        self.envelope.level_at(t - self.start, self.released)
    }

    /// Ended by `t`: stopped, past its sample's end, or let go and silent.
    fn ended(&self, t: f64) -> bool {
        self.stopped
            || self.length.is_some_and(|l| self.position >= l)
            || (self.released.is_some_and(|r| t - self.start >= r) && self.level(t) <= 0.0)
    }
}

#[derive(Debug, Default)]
struct Inner {
    /// The step being sent (its game frame).
    frame: u64,
    queue: Vec<Timed>,
    next_voice: u64,
    next_stream: u64,
    /// The voices still playing, as the state works them out.
    models: BTreeMap<VoiceId, Model>,
    /// The state published at the last step's end.
    published: BTreeMap<VoiceId, VoiceState>,
    /// The voices played in this step, at their envelopes' level at their start.
    fresh: BTreeMap<VoiceId, f32>,
}

/// The mixer as the game sees it. The game holds it shared (`&Mixer`): each call queues a command for this step.
#[derive(Debug)]
pub struct Mixer {
    /// A game frame's length in seconds (the engine's pace).
    frame: f64,
    samples: Samples,
    streams: Streams,
    inner: Mutex<Inner>,
}

impl Mixer {
    /// A mixer whose game frames last `frame` each (the engine's pace).
    pub fn new(frame: Duration) -> Mixer {
        Mixer { frame: frame.as_secs_f64(), samples: Samples::default(), streams: Streams::default(), inner: Mutex::default() }
    }

    pub fn samples(&self) -> &Samples {
        &self.samples
    }

    pub fn streams(&self) -> &Streams {
        &self.streams
    }

    fn send(&self, at: When, command: Command) {
        lock(&self.inner).queue.push(Timed { at, command });
    }

    /// Plays `spec` from `at`: a new voice.
    pub fn play(&self, spec: VoiceSpec, at: When) -> VoiceId {
        let mut inner = lock(&self.inner);
        let voice = VoiceId(inner.next_voice);
        inner.next_voice += 1;
        inner.fresh.insert(voice, spec.envelope.level(0.0, None));
        inner.queue.push(Timed { at, command: Command::Play { voice, spec } });
        voice
    }

    pub fn set_rate(&self, voice: VoiceId, rate: f32, at: When) {
        self.send(at, Command::SetRate { voice, rate });
    }

    pub fn set_volume(&self, voice: VoiceId, left: f32, right: f32, at: When) {
        self.send(at, Command::SetVolume { voice, left, right });
    }

    pub fn set_reverb(&self, voice: VoiceId, on: bool, at: When) {
        self.send(at, Command::SetReverb { voice, on });
    }

    pub fn key_off(&self, voice: VoiceId, at: When) {
        self.send(at, Command::KeyOff { voice });
    }

    pub fn stop(&self, voice: VoiceId, at: When) {
        self.send(at, Command::Stop { voice });
    }

    /// Voice `voice` plays on the controller too (`engine::controller_sound`): `speaker` on its speaker, `grips` felt
    /// in its grips, after its own volume and envelope (1 as it plays).
    pub fn on_controller(&self, voice: VoiceId, speaker: f32, grips: f32, at: When) {
        self.send(at, Command::OnController { voice, speaker, grips });
    }

    /// A sound's touch (`controller_sound::Effect`) felt from `at`, where the sound it comes with lands: handed to the
    /// controller's player with the sound, so it is felt where the controller plays that sound.
    pub fn touch(&self, touch: crate::controller_sound::Effect, at: When) {
        self.send(at, Command::Touch { touch });
    }

    /// The sines of the step's vibrations in the grips (`controller_sound::Tone`, one for each motor's at most), from
    /// `at`: handed to the controller's player with the sound, so each starts and stops where the controller plays the
    /// step's sound.
    pub fn tones(&self, tones: [Option<crate::controller_sound::Tone>; 2], at: When) {
        self.send(at, Command::Tones { tones });
    }

    /// Voice `voice` is the app's own (a menu's sound): the master volume, the game's mute and fades, leave its own
    /// sound alone (the reverb it feeds is still the game's).
    pub fn own(&self, voice: VoiceId, at: When) {
        self.send(at, Command::Own { voice });
    }

    pub fn mark_music(&self, voice: VoiceId, at: When) {
        self.send(at, Command::MarkMusic { voice });
    }

    /// The reverb's settings and depths (1 full), from the frame's start.
    pub fn reverb(&self, settings: &ReverbSettings, left: f32, right: f32) {
        self.send(When(0), Command::Reverb { settings: settings.clone(), left, right });
    }

    /// Everything's volume (1 full), from the frame's start.
    pub fn master_volume(&self, amount: f32) {
        self.send(When(0), Command::MasterVolume { amount });
    }

    /// Both sides mixed to one, from the frame's start.
    pub fn mono(&self, on: bool) {
        self.send(When(0), Command::Mono { on });
    }

    /// Starts stream `record` from its frame `from`: a new stream.
    pub fn start_stream(&self, record: RecordId, from: usize, left: f32, right: f32, at: When) -> StreamId {
        let mut inner = lock(&self.inner);
        let stream = StreamId(inner.next_stream);
        inner.next_stream += 1;
        inner.queue.push(Timed { at, command: Command::StartStream { stream, record, from, left, right } });
        stream
    }

    pub fn set_stream_volume(&self, stream: StreamId, left: f32, right: f32, at: When) {
        self.send(at, Command::SetStreamVolume { stream, left, right });
    }

    pub fn stop_stream(&self, stream: StreamId, at: When) {
        self.send(at, Command::StopStream { stream });
    }

    /// Whether `voice` is playing, as published at the step's start (a voice played in this step: yes).
    pub fn playing(&self, voice: VoiceId) -> bool {
        let inner = lock(&self.inner);
        inner.fresh.contains_key(&voice) || inner.published.contains_key(&voice)
    }

    /// `voice`'s envelope level (0 silence, 1 full), as published at the step's start (a voice played in this step:
    /// its level at its start; one not playing: 0).
    pub fn envelope_level(&self, voice: VoiceId) -> f32 {
        let inner = lock(&self.inner);
        inner.fresh.get(&voice).copied().or_else(|| inner.published.get(&voice).map(|s| s.envelope_level)).unwrap_or(0.0)
    }

    /// The state published at the last step's end: each voice playing then, by id.
    pub fn state(&self) -> BTreeMap<VoiceId, VoiceState> {
        lock(&self.inner).published.clone()
    }

    /// Ends the step (the engine's loop, after each game step): hands back its commands in the order they land, and
    /// publishes the voices' state at its frame's end.
    pub fn end_step(&self) -> StepCommands {
        let mut inner = lock(&self.inner);
        let start = inner.frame as f64 * self.frame;
        let end = start + self.frame;
        let mut commands = std::mem::take(&mut inner.queue);
        commands.sort_by_key(|c| c.at);
        for c in &commands {
            self.apply(&mut inner.models, start + c.at.seconds(), &c.command);
        }
        let mut published = BTreeMap::new();
        inner.models.retain(|&voice, m| {
            m.advance(end);
            if m.ended(end) {
                return false;
            }
            published.insert(voice, VoiceState { envelope_level: m.level(end).max(0.0) as f32 });
            true
        });
        inner.published = published;
        inner.fresh.clear();
        let frame = inner.frame;
        inner.frame += 1;
        StepCommands { frame, commands }
    }

    fn apply(&self, models: &mut BTreeMap<VoiceId, Model>, t: f64, command: &Command) {
        let voice = match command {
            Command::Play { voice, spec } => {
                let pcm = self.samples.get(spec.sample);
                let length = match spec.loop_start {
                    Some(_) => None,
                    None => Some(pcm.as_ref().map_or(0.0, |p| p.samples.len() as f64)),
                };
                let model = Model {
                    start: t,
                    envelope: spec.envelope,
                    released: None,
                    length,
                    own_rate: pcm.map_or(0.0, |p| f64::from(p.rate)),
                    rate: f64::from(spec.rate),
                    position: 0.0,
                    since: t,
                    stopped: false,
                };
                models.insert(*voice, model);
                return;
            }
            Command::SetRate { voice, .. } | Command::KeyOff { voice } | Command::Stop { voice } => *voice,
            _ => return,
        };
        let Some(m) = models.get_mut(&voice) else { return };
        m.advance(t);
        match command {
            Command::SetRate { rate, .. } => m.rate = f64::from(*rate),
            Command::KeyOff { .. } => {
                if m.released.is_none() {
                    m.released = Some((t - m.start).max(0.0));
                }
            }
            Command::Stop { .. } => m.stopped = true,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Duration = Duration::from_nanos(16_666_667);

    fn linear(rising: bool, time: f32, to_level: f32) -> Segment {
        Segment { curve: Curve::Linear, rising, time, to_level, floor: 0.0 }
    }

    fn never(rising: bool, to_level: f32) -> Segment {
        linear(rising, f32::INFINITY, to_level)
    }

    /// Attack 0.1 s, decay exponential to 0.5, sustain held, release linear 0.2 s.
    fn envelope() -> Envelope {
        Envelope {
            attack: linear(true, 0.1, 1.0),
            decay: Segment { curve: Curve::Exponential, rising: false, time: 0.4, to_level: 0.5, floor: 1.0 / 16.0 },
            sustain: never(false, 0.0),
            release: linear(false, 0.2, 0.0),
        }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    #[test]
    fn the_timeline_unit() {
        assert_eq!(RATE, 44_100);
        assert!((When(441).seconds() - 0.01).abs() < 1e-12);
        assert!(When(0) < When(1));
    }

    #[test]
    fn a_linear_attack_and_release() {
        let e = envelope();
        assert_eq!(e.level(0.0, None), 0.0);
        assert!(close(e.level(0.05, None), 0.5));
        assert!(close(e.level(0.1, None), 1.0));
        // Let go at full during the attack's end: the release falls 1 / 0.2 a second, silent 0.2 s on.
        assert!(close(e.level(0.15, Some(0.1)), 0.75));
        assert_eq!(e.level(0.3, Some(0.1)), 0.0);
        assert_eq!(e.level(5.0, Some(0.1)), 0.0);
        // Let go at half during the attack: silent 0.1 s on.
        assert!(close(e.level(0.1, Some(0.05)), 0.25));
        assert_eq!(e.level(0.15, Some(0.05)), 0.0);
    }

    /// The falling exponential: toward its floor below silence, its time constant from its time, ending at its level.
    #[test]
    fn an_exponential_decay() {
        let e = envelope();
        let floor = 1.0f64 / 16.0;
        let constant = 0.4 / (((1.0 + floor) / (3.0 * floor)).ln() + 1.0);
        for t in [0.01, 0.03, 0.06] {
            let want = (1.0 + floor) * (-t / constant).exp() - floor;
            assert!((e.level((0.1 + t) as f32, None) as f64 - want).abs() < 1e-5, "{t}");
        }
        // It reaches 0.5 and holds there (the sustain never moves).
        let at = 0.1 + constant * ((1.0 + floor) / (0.5 + floor)).ln();
        assert!(close(e.level(at as f32 + 1e-4, None), 0.5));
        assert_eq!(e.level(10.0, None), 0.5);
    }

    /// A falling exponential from full to silence takes its whole time, down to the knee and then in a straight line,
    /// and a curve moved whole step by whole step (a share of the level each step, rounded away from zero) keeps
    /// close to it all the way.
    #[test]
    fn a_falling_exponential_to_silence() {
        let full = 32_768.0f64;
        for (size, apart) in [(8i64, 1usize), (8, 16), (64, 1), (5, 4)] {
            let floor = 1.0 / (2.0 * size as f64);
            let straight = full / size as f64 * apart as f64 / f64::from(RATE);
            let time = straight * (((1.0 + floor) / (3.0 * floor)).ln() + 1.0);
            let at_once = linear(true, 0.0, 1.0);
            let fall = Segment { curve: Curve::Exponential, rising: false, time: time as f32, to_level: 0.0, floor: floor as f32 };
            let e = Envelope { attack: at_once, decay: at_once, sustain: fall, release: never(false, 0.0) };
            let moves = (time * 1.2 * f64::from(RATE)) as usize;
            let mut level = 0x7FFFi64;
            let mut worst = 0.0f32;
            let (mut ours_silent, mut steps_silent) = (None, None);
            for n in 0..moves {
                if n > 0 && n % apart == 0 {
                    level = (level - ((level * size + 0x7FFF) >> 15)).max(0);
                }
                let ours = e.level(n as f32 / RATE as f32, None);
                worst = worst.max((ours - level as f32 / full as f32).abs());
                if ours <= 0.0 && ours_silent.is_none() {
                    ours_silent = Some(n);
                }
                if level == 0 && steps_silent.is_none() {
                    steps_silent = Some(n);
                }
            }
            assert!(worst < 0.012, "size {size} every {apart}: {worst} off");
            let (a, b) = (ours_silent.unwrap(), steps_silent.unwrap());
            assert!(a.abs_diff(b) * 50 < b, "size {size} every {apart}: silent at {a}, the steps at {b}");
            assert!((e.sustain.length(1.0) / time - 1.0).abs() < 1e-6, "the whole fall takes its time");
        }
    }

    /// A rising exponential: three quarters at full speed, the last quarter at a quarter of it.
    #[test]
    fn a_rising_exponential() {
        let attack = Segment { curve: Curve::Exponential, rising: true, time: 1.75, to_level: 1.0, floor: 0.0 };
        let e = Envelope { attack, decay: never(false, 0.0), sustain: never(false, 0.0), release: never(false, 0.0) };
        assert!(close(e.level(0.5, None), 0.5));
        assert!(close(e.level(0.75, None), 0.75));
        assert!(close(e.level(1.25, None), 0.875));
        assert!(close(e.level(1.75, None), 1.0));
        assert!(close(e.level(9.0, None), 1.0));
    }

    /// A segment that never moves holds; one already past its level ends at once where the level is.
    #[test]
    fn never_and_past() {
        let e = Envelope { attack: never(true, 1.0), ..envelope() };
        assert_eq!(e.level(100.0, None), 0.0);
        let e = Envelope { decay: linear(false, 1.0, 1.0), sustain: linear(false, 1.0, 0.0), ..envelope() };
        assert!(close(e.level(0.6, None), 0.5), "the decay to full ends at once, the sustain falls from full");
    }

    fn sample(mixer: &Mixer, length: usize) -> SampleId {
        mixer.samples().add(Pcm { samples: vec![0; length], rate: RATE, loop_start: None })
    }

    fn spec(sample: SampleId) -> VoiceSpec {
        VoiceSpec { sample, loop_start: None, rate: 1.0, left: 1.0, right: 1.0, envelope: envelope(), reverb: false }
    }

    #[test]
    fn the_stores() {
        let mixer = Mixer::new(FRAME);
        let a = sample(&mixer, 3);
        let b = sample(&mixer, 5);
        assert_ne!(a, b);
        assert_eq!(mixer.samples().get(b).unwrap().samples.len(), 5);
        mixer.samples().remove(a);
        assert!(mixer.samples().get(a).is_none());
        assert_ne!(sample(&mixer, 1), a, "an id is never reused");
        let r = mixer.streams().add(StreamPcm { samples: vec![1, 2, 3, 4], rate: 37_800, stereo: true });
        assert_eq!(mixer.streams().get(r).unwrap().frames(), 2);
        assert!(mixer.streams().get(RecordId(9)).is_none());
    }

    /// The step's commands come back in the order they land: by place, and in the order sent at one place.
    #[test]
    fn commands_in_the_order_they_land() {
        let mixer = Mixer::new(FRAME);
        let s = sample(&mixer, 100);
        let v = mixer.play(spec(s), When(300));
        mixer.set_rate(v, 2.0, When(300));
        mixer.master_volume(0.5);
        let stream = mixer.start_stream(RecordId(0), 10, 0.5, 0.5, When(100));
        mixer.key_off(v, When(300));
        let step = mixer.end_step();
        assert_eq!(step.frame, 0);
        let at: Vec<u32> = step.commands.iter().map(|c| c.at.0).collect();
        assert_eq!(at, [0, 100, 300, 300, 300]);
        let c: Vec<&Command> = step.commands.iter().map(|c| &c.command).collect();
        assert!(matches!(c[0], Command::MasterVolume { .. }));
        assert!(matches!(c[1], Command::StartStream { stream: s, from: 10, .. } if *s == stream));
        assert!(matches!(c[2], Command::Play { voice, .. } if *voice == v));
        assert!(matches!(c[3], Command::SetRate { .. }));
        assert!(matches!(c[4], Command::KeyOff { .. }));
        let next = mixer.end_step();
        assert_eq!((next.frame, next.commands.len()), (1, 0));
    }

    /// What the game reads: a voice played in the step reads as playing at its start; the state at the step's end is
    /// published; a voice never played reads as not playing.
    #[test]
    fn the_state_the_game_reads() {
        let mixer = Mixer::new(FRAME);
        let s = sample(&mixer, RATE as usize);
        assert!(!mixer.playing(VoiceId(7)));
        assert_eq!(mixer.envelope_level(VoiceId(7)), 0.0);
        let v = mixer.play(spec(s), When(0));
        assert!(mixer.playing(v));
        assert_eq!(mixer.envelope_level(v), 0.0);
        mixer.end_step();
        assert!(mixer.playing(v));
        let want = envelope().level(FRAME.as_secs_f32(), None);
        assert!(close(mixer.envelope_level(v), want));
        // The state stays as published while the next step sends.
        mixer.key_off(v, When(0));
        assert!(close(mixer.envelope_level(v), want));
        // Let go at the second frame's start: the release falls 1 / 0.2 a second, silent within 0.2 s.
        mixer.end_step();
        let level = mixer.envelope_level(v);
        assert!(close(level, want - FRAME.as_secs_f32() / 0.2), "{level}");
        for _ in 0..12 {
            mixer.end_step();
        }
        assert!(!mixer.playing(v));
        assert_eq!(mixer.envelope_level(v), 0.0);
    }

    /// A sample with no loop ends after its length at its rate; a rate change moves its end; a looped one plays on;
    /// a stopped one ends at once.
    #[test]
    fn voices_end() {
        let mixer = Mixer::new(FRAME);
        let frame = FRAME.as_secs_f64() * f64::from(RATE);
        // 2.5 frames long at its own rate.
        let s = sample(&mixer, (frame * 2.5) as usize);
        let plain = mixer.play(spec(s), When(0));
        let fast = mixer.play(spec(s), When(0));
        mixer.set_rate(fast, 2.0, When(0));
        let looped = mixer.play(VoiceSpec { loop_start: Some(0), ..spec(s) }, When(0));
        let stopped = mixer.play(spec(s), When(0));
        mixer.stop(stopped, When(10));
        mixer.end_step();
        assert!(mixer.playing(plain) && mixer.playing(fast) && mixer.playing(looped));
        assert!(!mixer.playing(stopped));
        mixer.end_step();
        assert!(mixer.playing(plain) && !mixer.playing(fast), "twice as fast: ended within 1.25 frames");
        mixer.end_step();
        assert!(!mixer.playing(plain), "ended within 2.5 frames");
        for _ in 0..100 {
            mixer.end_step();
        }
        assert!(mixer.playing(looped));
        assert!(close(mixer.envelope_level(looped), 0.5), "held at the sustain");
    }

    /// The same commands give the same state every run.
    #[test]
    fn the_same_every_run() {
        let run = || {
            let mixer = Mixer::new(FRAME);
            let s = sample(&mixer, 20_000);
            let mut seen = Vec::new();
            for n in 0..40u32 {
                let v = mixer.play(spec(s), When(n * 17 % 735));
                mixer.set_rate(v, 0.5 + n as f32 / 40.0, When(n * 31 % 735));
                if n % 3 == 0 {
                    mixer.key_off(v, When(700));
                }
                mixer.end_step();
                seen.push(mixer.state());
            }
            seen
        };
        assert_eq!(run(), run());
    }
}
