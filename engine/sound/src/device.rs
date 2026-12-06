// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The sound device: the system's default output at its own nominal rate, fed by the renderer on the device's
//! thread. Each step's events are made ready on the caller's thread and handed over through a ring with no lock;
//! what the renderer no longer uses comes back the same way, so the device's thread never makes or frees memory
//! in the usual run. Late commands, starved blocks and device errors are counted. The device's clock is published
//! (which output sample plays at which time) for the engine's loop to follow. While the game's window is off the screen
//! and its steps have stopped, the sound stands still with it (`hold`).
//!
//! The Mac's output changing is the Mac's own: the stream is opened on the default output, and the Mac moves it to
//! whatever output becomes the default (headphones connected, AirPods off, a cable pulled) by itself, within a quarter
//! second, with nothing reported (work/review-final/fix/sound-device: cpal 0.15.3's default output on this Mac). What
//! is ours, the keeper (`Keeper`, a thread of its own): a device that stops asking for blocks while the game's steps
//! come (the Mac's sound service restarting) is let go and the Mac's output opened again; until one plays, and when
//! there is none at the start, the steps are played unheard as they come, so nothing waits on the caller's side and the
//! sound goes on from where the game is.
//!
//! Nothing here opens a device in a test: opening the device makes sound. The keeper and what plays the steps
//! (`Player`) are checked without one.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use engine::controller_sound::Feed;
use engine::mixer::{Samples, StepCommands, Streams};

use crate::hold::{self, Block, Hold};
use crate::render::{Renderer, Trash};
use crate::ring::{Reader, Writer, ring};
use crate::steps::{Prepare, Step, Timeline};

/// Steps the ring holds: about 17 seconds of game frames, our choice; a full ring keeps the rest on the caller's
/// side until there is room (with the keeper playing them unheard while no device plays, it never fills; as many again
/// waiting, the oldest are let go: nothing has taken them for half a minute).
const STEPS_HELD: usize = 1024;
/// Things handed back at once: our choice, far more than a block lets go of.
const TRASH_HELD: usize = 4096;
/// How often the keeper looks at the device. Ours.
const LOOK: Duration = Duration::from_millis(250);
/// A device stopped: no block asked for this long while the game stepped all along (at least `STOPPED_STEPS` steps).
/// Ours: the Mac moves the sound to another output in under a quarter second, so a device silent for two seconds
/// while the game runs is not coming back by itself.
const STOPPED: Duration = Duration::from_secs(2);
const STOPPED_STEPS: u64 = 30;
/// While no device plays, the Mac's output is asked for again this often. Ours.
const AGAIN: Duration = Duration::from_secs(1);
/// The rate the sound is made at when no device can be opened at the start (any rate works; the Mac converts to the
/// output's own when one plays).
const NO_DEVICE_RATE: u32 = 48_000;

/// The device's counts, as it last published them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeviceCounts {
    /// Blocks the device asked for.
    pub blocks: u64,
    /// Commands that arrived after their sample was played, and the most samples one was late.
    pub late: u64,
    pub most_late: u64,
    /// Blocks played past the last step's frame end (the game's steps had not come yet).
    pub starved: u64,
    /// Errors the device reported.
    pub errors: u64,
    /// Things let go on the device's thread because the way back was full.
    pub freed_there: u64,
    /// Output samples of silence given while the sound stood still with the game (its window off the screen).
    pub held: u64,
    /// The device's clock: output sample `clock_sample` plays `clock_ns` after the first block's first sample.
    pub clock_sample: u64,
    pub clock_ns: u64,
}

#[derive(Default)]
struct Counters {
    blocks: AtomicU64,
    late: AtomicU64,
    most_late: AtomicU64,
    starved: AtomicU64,
    errors: AtomicU64,
    freed_there: AtomicU64,
    held: AtomicU64,
    clock_sample: AtomicU64,
    clock_ns: AtomicU64,
    /// Steps handed over by the caller (the keeper's sign that the game runs).
    sent: AtomicU64,
}

/// The sound device playing.
pub struct Device {
    rate: u32,
    channels: u16,
    prepare: Prepare,
    steps: Writer<Step>,
    waiting: VecDeque<Step>,
    trash: Reader<Trash>,
    counters: Arc<Counters>,
    /// The held samples already said, and as the last step saw them (`send`).
    held_said: u64,
    held_seen: u64,
    /// Steps were let go once a second ring's worth waited (said once).
    let_go: bool,
    /// The keeper's thread and the word that ends it (none in a check).
    keeper: Option<(Sender<()>, JoinHandle<()>)>,
}

/// What plays the steps: the renderer, the hold, the hand-over rings. It outlives any one stream: the device's thread
/// plays it block by block; while no device plays, the keeper plays it on unheard.
struct Player {
    renderer: Renderer,
    hold: Hold,
    stereo: Vec<f32>,
    steps_in: Reader<Step>,
    trash_out: Writer<Trash>,
    counters: Arc<Counters>,
    controller: Arc<Feed>,
    off_screen: Arc<AtomicBool>,
    rate: u32,
    /// A check run in a window with SH_SILENT=1 sends nothing to the speaker or the controller: every block is
    /// rendered as always (the same work, the same clock) and then silenced. The player's own start never sets it.
    silent: bool,
    /// The first block's time on the device's clock.
    first: Option<cpal::StreamInstant>,
}

impl Player {
    /// One block the device asks for (the device's thread): `data`, `channels` samples to a frame.
    fn block(&mut self, data: &mut [f32], channels: u16) {
        let mut steps = 0u32;
        while let Some(step) = self.steps_in.pop() {
            self.renderer.push(step);
            steps += 1;
        }
        let wide = usize::from(channels.max(1));
        let frames = data.len() / wide;
        if self.stereo.len() < 2 * frames {
            self.stereo.resize(2 * frames, 0.0);
        }
        let start = self.renderer.now();
        let c = &self.counters;
        match hold::play(&mut self.hold, &mut self.renderer, self.off_screen.load(Ordering::Relaxed), steps, &mut self.stereo[..2 * frames]) {
            Block::Still => {
                c.held.fetch_add(frames as u64, Ordering::Relaxed);
            }
            Block::Play | Block::Fade { .. } => {
                if let Some(s) = self.renderer.controller()
                    && !self.silent
                {
                    self.controller.push_with(self.rate, s, self.renderer.marks());
                }
            }
        }
        for (out, lr) in data.chunks_exact_mut(wide).zip(self.stereo.chunks_exact(2)) {
            if wide == 1 {
                out[0] = 0.5 * (lr[0] + lr[1]);
            } else {
                out[0] = lr[0];
                out[1] = lr[1];
                out[2..].fill(0.0);
            }
        }
        if self.silent {
            data.fill(0.0);
        }
        for t in self.renderer.take_trash() {
            if self.trash_out.push(t).is_err() {
                c.freed_there.fetch_add(1, Ordering::Relaxed);
            }
        }
        let counts = self.renderer.counts();
        c.blocks.fetch_add(1, Ordering::Relaxed);
        c.late.store(counts.late, Ordering::Relaxed);
        c.most_late.store(counts.most_late, Ordering::Relaxed);
        c.starved.store(counts.starved, Ordering::Relaxed);
        c.clock_sample.store(start, Ordering::Relaxed);
    }

    /// The block just played plays at `played` on the device's clock.
    fn clock(&mut self, played: cpal::StreamInstant) {
        let first = *self.first.get_or_insert(played);
        let ns = played.duration_since(&first).map_or(0, |d| d.as_nanos() as u64);
        self.counters.clock_ns.store(ns, Ordering::Release);
    }

    /// Output samples the sound stands ahead of the game's steps it has been given: its next sample less the last
    /// step's frame end (less than none when the steps come ahead of the sound).
    fn ahead(&self) -> i64 {
        self.renderer.now() as i64 - self.renderer.known() as i64
    }

    /// While no device plays (the keeper's): the steps that came, played unheard up to where a device would stand with
    /// them, `ahead` past the last one's frame end; so none waits, and a device that plays again goes on from where
    /// the game is. What the renderer lets go goes back as from the device's thread; the controller is given nothing.
    fn play_unheard(&mut self, ahead: i64) {
        while let Some(step) = self.steps_in.pop() {
            self.renderer.push(step);
        }
        let to = self.renderer.known() as i64 + ahead;
        while (self.renderer.now() as i64) < to {
            let n = ((to - self.renderer.now() as i64) as usize).min(self.stereo.len() / 2);
            self.renderer.render(&mut self.stereo[..2 * n], None);
            for t in self.renderer.take_trash() {
                if self.trash_out.push(t).is_err() {
                    self.counters.freed_there.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }
}

fn lock(player: &Mutex<Player>) -> MutexGuard<'_, Player> {
    player.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Watches the device play, and stands in for it while none does (its own thread; `S` the stream it keeps).
struct Keeper<S> {
    player: Arc<Mutex<Player>>,
    counters: Arc<Counters>,
    stream: Option<S>,
    /// The device's blocks and the game's steps at the last look; since when the blocks have stood still while the
    /// game stepped, and the steps then.
    blocks: u64,
    sent: u64,
    still: (Instant, u64),
    /// Where the sound stood from the game's steps when its device stopped (`Player::ahead`).
    ahead: i64,
    /// When the Mac's output was last asked for, and the last thing said of it.
    asked: Option<Instant>,
    said: Option<String>,
}

impl<S> Keeper<S> {
    fn new(player: Arc<Mutex<Player>>, counters: Arc<Counters>, now: Instant) -> Keeper<S> {
        Keeper { player, counters, stream: None, blocks: 0, sent: 0, still: (now, 0), ahead: 0, asked: None, said: None }
    }

    /// One look at `now`; `open` opens the Mac's output for the player.
    fn look(&mut self, now: Instant, open: &mut impl FnMut(&Arc<Mutex<Player>>) -> Result<S, String>) {
        let blocks = self.counters.blocks.load(Ordering::Relaxed);
        let sent = self.counters.sent.load(Ordering::Relaxed);
        let (moved, stepped) = (blocks != self.blocks, sent != self.sent);
        (self.blocks, self.sent) = (blocks, sent);
        if self.stream.is_some() {
            if moved || !stepped {
                // Playing; or the game stands still too (asleep, away): nothing to judge.
                self.still = (now, sent);
            } else if now - self.still.0 >= STOPPED && sent - self.still.1 >= STOPPED_STEPS {
                eprintln!("[sound] the sound device stopped playing ({:.1} s while the game ran): opening the Mac's output again", (now - self.still.0).as_secs_f64());
                self.stream = None;
                self.ahead = lock(&self.player).ahead();
                self.asked = None;
            }
        }
        if self.stream.is_none() {
            lock(&self.player).play_unheard(self.ahead);
            if self.asked.is_none_or(|t| now - t >= AGAIN) {
                self.asked = Some(now);
                match open(&self.player) {
                    Ok(stream) => {
                        self.stream = Some(stream);
                        self.still = (now, sent);
                        self.said = None;
                        eprintln!("[sound] playing on the Mac's output");
                    }
                    Err(e) => {
                        if self.said.as_ref() != Some(&e) {
                            eprintln!("[sound] no sound ({e}): the sound plays on unheard until the Mac has an output");
                            self.said = Some(e);
                        }
                    }
                }
            }
        }
    }
}

/// The Mac's default output and its settings: at its own nominal rate, or at `rate` (the sound already made at it;
/// the Mac converts to the output's own).
fn output(rate: Option<u32>) -> Result<(cpal::Device, cpal::StreamConfig), String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("no sound output device")?;
    let config = device.default_output_config().map_err(|e| format!("the sound device's settings: {e}"))?;
    if config.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!("the sound device plays {:?}, not 32-bit floating point", config.sample_format()));
    }
    let mut config = config.config();
    if let Some(rate) = rate {
        config.sample_rate = cpal::SampleRate(rate);
    }
    Ok((device, config))
}

/// `player` played on `device` from now on.
fn start(device: &cpal::Device, config: &cpal::StreamConfig, player: &Arc<Mutex<Player>>) -> Result<cpal::Stream, String> {
    let channels = config.channels;
    let p = player.clone();
    let on_block = move |data: &mut [f32], info: &cpal::OutputCallbackInfo| match p.try_lock() {
        Ok(mut p) => {
            p.block(data, channels);
            p.clock(info.timestamp().playback);
        }
        // Only while the keeper hands the sound over to this stream: silence.
        Err(_) => data.fill(0.0),
    };
    let c = lock(player).counters.clone();
    let on_error = move |_: cpal::StreamError| {
        c.errors.fetch_add(1, Ordering::Relaxed);
    };
    let stream = device.build_output_stream(config, on_block, on_error, None).map_err(|e| format!("the sound device: {e}"))?;
    stream.play().map_err(|e| format!("starting the sound device: {e}"))?;
    Ok(stream)
}

/// The caller's side and what plays the steps, at output rate `rate` (`Device::open`; a check's without a keeper).
fn parts(rate: u32, channels: u16, frame: Duration, reserve: Duration, controller: Arc<Feed>, off_screen: Arc<AtomicBool>) -> (Device, Arc<Mutex<Player>>) {
    let mut timeline = Timeline::new(rate, frame);
    timeline.delay = (reserve.as_secs_f64() * f64::from(rate)).round() as u64;
    let (steps, steps_in) = ring::<Step>(STEPS_HELD);
    let (trash_out, trash) = ring::<Trash>(TRASH_HELD);
    let counters = Arc::new(Counters::default());
    let mut renderer = Renderer::new(rate);
    renderer.keep_trash(true);
    let player = Player {
        renderer,
        hold: Hold::new(rate, frame),
        stereo: vec![0.0f32; 2 * 4096],
        steps_in,
        trash_out,
        counters: counters.clone(),
        controller,
        off_screen,
        rate,
        silent: std::env::var_os("SH_SILENT").is_some_and(|v| v == "1"),
        first: None,
    };
    let device = Device {
        rate,
        channels,
        prepare: Prepare::new(timeline),
        steps,
        waiting: VecDeque::new(),
        trash,
        counters,
        held_said: 0,
        held_seen: 0,
        let_go: false,
        keeper: None,
    };
    (device, Arc::new(Mutex::new(player)))
}

impl Device {
    /// Opens the default output device at its nominal rate and starts it (silent until steps come). Game frames
    /// last `frame` each; every command lands `reserve` after its place, the room the hand-over needs.
    /// The voices playing on the controller too go to `controller` (`engine::controller_sound`). `off_screen` is the
    /// window's word that the game is not shown now: while it is so and no step comes, the sound stands still (`hold`).
    /// With no output to open now, the sound plays on unheard and starts on the Mac's output once there is one (the
    /// keeper); an error only when the keeper's thread cannot start.
    pub fn open(frame: Duration, reserve: Duration, controller: Arc<Feed>, off_screen: Arc<AtomicBool>) -> Result<Device, String> {
        let first = output(None);
        let (rate, channels) = first.as_ref().map_or((NO_DEVICE_RATE, 2), |(_, c)| (c.sample_rate.0, c.channels));
        let (mut device, player) = parts(rate, channels, frame, reserve, controller, off_screen);
        let counters = device.counters.clone();
        let (stop, stopped) = mpsc::channel::<()>();
        let (answer, answered) = mpsc::channel::<()>();
        let keeper = std::thread::Builder::new()
            .name("sound keeper".into())
            .spawn(move || {
                // The stream lives on this thread, from its start to its end.
                let mut keeper = Keeper::new(player, counters, Instant::now());
                match first.and_then(|(d, c)| start(&d, &c, &keeper.player)) {
                    Ok(stream) => keeper.stream = Some(stream),
                    Err(e) => {
                        eprintln!("[sound] no sound ({e}): the sound plays on unheard until the Mac has an output");
                        keeper.said = Some(e);
                        keeper.asked = Some(Instant::now());
                    }
                }
                let _ = answer.send(());
                let mut open = |p: &Arc<Mutex<Player>>| output(Some(rate)).and_then(|(d, c)| start(&d, &c, p));
                while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(LOOK) {
                    keeper.look(Instant::now(), &mut open);
                }
            })
            .map_err(|e| format!("the sound's keeper: {e}"))?;
        let _ = answered.recv();
        device.keeper = Some((stop, keeper));
        Ok(device)
    }

    /// The device's nominal rate: the output rate everything is made at.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    /// Hands a step's commands to the device (after `Mixer::end_step`), and lets go of what it handed back.
    pub fn send(&mut self, step: StepCommands, samples: &Samples, streams: &Streams) {
        while self.trash.pop().is_some() {}
        // A hold that has ended (no more held since the last step), said once: the game was away that long, its sound
        // with it.
        let held = self.counters.held.load(Ordering::Relaxed);
        if held != self.held_said && held == self.held_seen {
            let seconds = (held - self.held_said) as f64 / f64::from(self.rate);
            eprintln!("[sound] held with the game for {seconds:.2} s (its window off the screen)");
            self.held_said = held;
        }
        self.held_seen = held;
        let step = self.prepare.step(step, samples, streams);
        self.waiting.push_back(step);
        while let Some(step) = self.waiting.pop_front() {
            if let Err(step) = self.steps.push(step) {
                self.waiting.push_front(step);
                break;
            }
        }
        // Never more than a second ring waiting: a device and its keeper that have taken nothing for half a minute will
        // play none of these (the keeper's thread held up); the oldest is let go, said once.
        if self.waiting.len() > STEPS_HELD {
            self.waiting.pop_front();
            if !self.let_go {
                eprintln!("[sound] nothing took the sound's steps for half a minute: the oldest are let go");
                self.let_go = true;
            }
        }
        self.counters.sent.fetch_add(1, Ordering::Relaxed);
    }

    pub fn counts(&self) -> DeviceCounts {
        let c = &self.counters;
        let clock_ns = c.clock_ns.load(Ordering::Acquire);
        DeviceCounts {
            blocks: c.blocks.load(Ordering::Relaxed),
            late: c.late.load(Ordering::Relaxed),
            most_late: c.most_late.load(Ordering::Relaxed),
            starved: c.starved.load(Ordering::Relaxed),
            errors: c.errors.load(Ordering::Relaxed),
            freed_there: c.freed_there.load(Ordering::Relaxed),
            held: c.held.load(Ordering::Relaxed),
            clock_sample: c.clock_sample.load(Ordering::Relaxed),
            clock_ns,
        }
    }
}

impl Drop for Device {
    /// The keeper ends, and with it the stream on its thread.
    fn drop(&mut self) {
        if let Some((stop, keeper)) = self.keeper.take() {
            let _ = stop.send(());
            let _ = keeper.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use engine::mixer::{Curve, Envelope, Mixer, Pcm, Segment, StepCommands, StreamPcm, VoiceSpec, When};
    use engine::pace::GAME_FRAME;

    use super::*;
    use crate::render::render_offline;
    use crate::tests::within;

    const RATE: u32 = 48_000;
    /// The device's blocks: 10 ms.
    const BLOCK: usize = 480;
    /// The spoken line: its level rises steadily over its length, so the level heard says where in it the sound is.
    const LINE_SECONDS: f64 = 100.0;
    const LINE_TOP: f64 = 0.25;

    fn held_note() -> Envelope {
        let at_once = Segment { curve: Curve::Linear, rising: true, time: 0.0, to_level: 1.0, floor: 0.0 };
        let sustain = Segment { curve: Curve::Linear, rising: false, time: f32::INFINITY, to_level: 0.0, floor: 0.0 };
        let release = Segment { curve: Curve::Linear, rising: false, time: 0.0, to_level: 0.0, floor: 0.0 };
        Envelope { attack: at_once, decay: at_once, sustain, release }
    }

    /// What a run gave.
    struct Heard {
        /// Each block the device played: its start (seconds) and its sound (left, right, ...).
        blocks: Vec<(f64, Vec<f32>)>,
        /// The most steps that ever waited on the caller's side (`Device::waiting`).
        most_waiting: usize,
        /// The most output samples the renderer stood behind the last step's frame end at a look.
        most_behind: i64,
        mixer: Mixer,
        steps: Vec<StepCommands>,
    }

    impl Heard {
        /// Where the spoken line is at the end of the last block heard, less that block's end (seconds; the sound plays
        /// the game's time, so in step it is nothing).
        fn line_ahead(&self) -> f64 {
            let (start, sound) = self.blocks.last().expect("heard");
            let line = f64::from(sound[sound.len() - 1]) / LINE_TOP * LINE_SECONDS;
            line - (start + BLOCK as f64 / f64::from(RATE))
        }

        /// The loudest sample on one side (0 left, 1 right) in the blocks heard from `from` seconds on.
        fn loudest(&self, from: f64, side: usize) -> f32 {
            self.blocks.iter().filter(|(t, _)| *t >= from).flat_map(|(_, s)| s.chunks_exact(2).map(move |lr| lr[side].abs())).fold(0.0, f32::max)
        }
    }

    /// The game and its sound as in play, offline: a looping note on the left and a spoken line on the right from the
    /// first step, the note let go at `note_off` seconds; a step every game frame, sent `lead` frames before its sound; the
    /// device asking for a block of 10 ms every 10 ms. The stream opened at the start (`first`; else none can be) dies
    /// at `dies` seconds and never plays again (the Mac's sound service gone); one opened later plays, and the Mac's
    /// output opens only while `output` says so. With `keeper_on` the keeper looks every quarter second; without,
    /// nothing opens again or plays on (the device before the keeper).
    fn run(seconds: f64, dies: f64, output: &dyn Fn(f64) -> bool, note_off: f64, keeper_on: bool, first: bool, lead: f64) -> Heard {
        let mixer = Mixer::new(GAME_FRAME);
        let tone: Vec<i16> = (0..480).map(|n| (8_192.0 * (std::f64::consts::TAU * f64::from(n) / 48.0).sin()).round() as i16).collect();
        let note = mixer.samples().add(Pcm { samples: tone, rate: RATE, loop_start: Some(0) });
        let length = (LINE_SECONDS * f64::from(RATE)) as usize;
        let line: Vec<i16> = (0..length).map(|n| (n as f64 * LINE_TOP * 32_768.0 / length as f64).round() as i16).collect();
        let line = mixer.streams().add(StreamPcm { samples: line, rate: RATE, stereo: false });
        let (mut device, player) = parts(RATE, 2, GAME_FRAME, Duration::ZERO, Arc::new(Feed::default()), Arc::new(AtomicBool::new(false)));
        let base = Instant::now();
        let mut keeper = Keeper::<u32>::new(player.clone(), device.counters.clone(), base);
        if first {
            keeper.stream = Some(0);
        }
        let mut next = 1u32;
        let (frame, block, look) = (GAME_FRAME.as_secs_f64(), BLOCK as f64 / f64::from(RATE), LOOK.as_secs_f64());
        let (mut steps, mut blocks, mut looks) = (0u64, 0u64, 1u64);
        let mut voice = None;
        let mut heard = Heard { blocks: Vec::new(), most_waiting: 0, most_behind: 0, mixer: Mixer::new(GAME_FRAME), steps: Vec::new() };
        let mut buffer = vec![0.0f32; 2 * BLOCK];
        loop {
            let (t_step, t_block, t_look) = ((steps as f64 - lead) * frame, blocks as f64 * block, looks as f64 * look);
            if t_step.min(t_block).min(t_look) >= seconds {
                break;
            }
            if t_step <= t_block && t_step <= t_look {
                if steps == 0 {
                    let spec = VoiceSpec { sample: note, loop_start: Some(0), rate: 1.0, left: 1.0, right: 0.0, envelope: held_note(), reverb: false };
                    voice = Some(mixer.play(spec, When(0)));
                    mixer.start_stream(line, 0, 0.0, 1.0, When(0));
                }
                if steps as f64 * frame >= note_off
                    && let Some(v) = voice.take()
                {
                    mixer.key_off(v, When(0));
                }
                let commands = mixer.end_step();
                heard.steps.push(commands.clone());
                device.send(commands, mixer.samples(), mixer.streams());
                heard.most_waiting = heard.most_waiting.max(device.waiting.len());
                steps += 1;
            } else if t_block <= t_look {
                let plays = match keeper.stream {
                    Some(0) => t_block < dies,
                    Some(_) => true,
                    None => false,
                };
                if plays {
                    lock(&player).block(&mut buffer, 2);
                    heard.blocks.push((t_block, buffer.clone()));
                }
                blocks += 1;
            } else {
                if keeper_on {
                    keeper.look(base + Duration::from_secs_f64(t_look), &mut |_| {
                        if output(t_look) {
                            next += 1;
                            Ok(next - 1)
                        } else {
                            Err("no output".into())
                        }
                    });
                }
                let p = lock(&player);
                heard.most_behind = heard.most_behind.max(p.renderer.known() as i64 - p.renderer.now() as i64);
                looks += 1;
            }
        }
        heard.mixer = mixer;
        heard
    }

    /// A game frame and a block, in seconds: how far from the game a sound in step may stand.
    fn in_step() -> f64 {
        GAME_FRAME.as_secs_f64() + BLOCK as f64 / f64::from(RATE)
    }

    /// The findings (S108, S112, O26, S34): the device stops asking for blocks in play and never comes back (the
    /// Mac's sound service restarting). Before the keeper the game went on silent and every step from then on waited
    /// on the caller's side. Now the steps never wait, the sound comes back on the Mac's output once it opens, in step
    /// with the game (the spoken line where the game is, as with a device that never stopped), and what the game did
    /// meanwhile holds (the note let go while no device played is not heard again).
    #[test]
    fn a_device_that_stops_plays_again_in_step_and_nothing_waits() {
        within(300, || {
            // Before: the device dead from 5 s and never heard again; every step since waits (the ring's 1,024 full, then
            // as many again until the last guard lets the oldest go).
            let before = run(65.0, 5.0, &|_| true, f64::INFINITY, false, true, 2.0);
            assert_eq!(before.most_waiting, STEPS_HELD, "before the keeper");
            assert!(before.blocks.iter().all(|(t, _)| *t < 5.0), "before the keeper: heard again");
            // The device dead from 5 s, the Mac's output back at 50 s; the note let go at 30 s.
            let back = run(60.0, 5.0, &|t| t >= 50.0, 30.0, true, true, 2.0);
            assert_eq!(back.most_waiting, 0, "steps waited on the caller's side");
            assert!(back.most_behind < 4 * 802, "the renderer stood {} samples behind the game's steps", back.most_behind);
            assert!(back.blocks.iter().all(|(t, _)| *t < 5.0 || *t >= 50.0), "heard while no device played");
            assert!(back.loudest(50.5, 1) > 0.1, "the line is heard again");
            assert_eq!(back.loudest(50.0, 0), 0.0, "the note let go while no device played sounds again");
            let never = run(60.0, f64::INFINITY, &|_| true, 30.0, true, true, 2.0);
            let (ahead, plain) = (back.line_ahead(), never.line_ahead());
            assert!((ahead - plain).abs() < in_step(), "the line is {ahead:.3} s from the game, {plain:.3} s with a device that never stopped");
        });
    }

    /// The findings (O25, O75, S35, S109, S113, F30, F104): no sound device at the start. The window kept every step's
    /// commands for the whole session. Now nothing waits or is kept; the sound plays on unheard and starts on the Mac's
    /// output once there is one, in step with the game (its steps come as their sound is due, as in the window).
    #[test]
    fn no_device_at_the_start_keeps_nothing_and_plays_once_there_is_one() {
        within(300, || {
            let heard = run(40.0, f64::INFINITY, &|t| t >= 30.0, f64::INFINITY, true, false, 0.0);
            assert_eq!(heard.most_waiting, 0, "steps waited on the caller's side");
            assert!(heard.most_behind < 4 * 802, "the renderer stood {} samples behind the game's steps", heard.most_behind);
            assert!(heard.blocks.iter().all(|(t, _)| *t >= 30.0), "heard before there was an output");
            assert!(heard.loudest(30.5, 0) > 0.1 && heard.loudest(30.5, 1) > 0.1, "the note and the line are heard once there is an output");
            let ahead = heard.line_ahead();
            assert!(ahead.abs() < in_step(), "the line is {ahead:.3} s from the game");
        });
    }

    /// The usual run is untouched: the device's blocks are the renderer's sound, sample for sample, as the offline
    /// render of the same steps gives it (the replay's sound files).
    #[test]
    fn the_device_plays_the_renderers_sound() {
        within(120, || {
            let heard = run(3.0, f64::INFINITY, &|_| true, 1.5, true, true, 2.0);
            let played: Vec<f32> = heard.blocks.iter().flat_map(|(_, s)| s.iter().copied()).collect();
            let offline = render_offline(RATE, GAME_FRAME, heard.mixer.samples(), heard.mixer.streams(), heard.steps.clone(), Duration::ZERO);
            assert!(played.len() <= offline.len());
            assert!(played == offline[..played.len()], "the device's sound differs from the offline render");
        });
    }
}
