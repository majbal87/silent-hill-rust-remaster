// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The renderer's checks, offline (no device is opened), each with a deadline; and the helpers the modules' tests
//! share.

use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use engine::mixer::{Curve, Diffuser, Envelope, Mixer, Pcm, RATE, ReverbSettings, Segment, StepCommands, StreamPcm, VoiceSpec, When};
use engine::pace::GAME_FRAME;

use crate::render::{Renderer, render_offline};
use crate::reverb::{Ready, Reverb};
use crate::steps::{Prepare, Timeline};

/// Runs `f` and fails if it takes more than `seconds`.
pub(crate) fn within(seconds: u64, f: impl FnOnce() + Send + 'static) {
    let (done, wait) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        f();
        let _ = done.send(());
    });
    match wait.recv_timeout(Duration::from_secs(seconds)) {
        Ok(()) => worker.join().expect("the check"),
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            if let Err(e) = worker.join() {
                std::panic::resume_unwind(e);
            }
        }
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("past its deadline of {seconds} s"),
    }
}

/// A made-up reverb (not the game's): reflections, smoothing, two echoes a side, both all-pass stages, a path across.
pub(crate) fn small_room() -> ReverbSettings {
    ReverbSettings {
        memory: 3000,
        input: [-1.0, -1.0],
        reflection: -0.5,
        smoothing: 0.85,
        own_from: [1500, 1300],
        own_to: [2400, 2200],
        cross_from: [1250, 1450],
        cross_to: [2000, 1800],
        echoes: [[1900, 1700, 0, 0], [1950, 1650, 0, 0]],
        echo_gains: [0.6, -0.5, 0.0, 0.0],
        diffusers: [
            Diffuser { to: [900, 800], span: 300, gain: 0.6 },
            Diffuser { to: [400, 300], span: 250, gain: 0.55 },
        ],
    }
}

fn linear(rising: bool, time: f32, to_level: f32) -> Segment {
    Segment { curve: Curve::Linear, rising, time, to_level, floor: 0.0 }
}

/// Full at once and held there.
fn held() -> Envelope {
    let at_once = linear(true, 0.0, 1.0);
    Envelope { attack: at_once, decay: at_once, sustain: linear(false, f32::INFINITY, 0.0), release: linear(false, 0.0, 0.0) }
}

fn voice(sample: engine::mixer::SampleId, loop_start: Option<usize>, rate: f32, envelope: Envelope) -> VoiceSpec {
    VoiceSpec { sample, loop_start, rate, left: 1.0, right: 1.0, envelope, reverb: false }
}

fn sine(freq: f64, rate: u32, len: usize, level: f64) -> Vec<i16> {
    (0..len).map(|n| (level * 32_767.0 * (2.0 * PI * freq * n as f64 / f64::from(rate)).sin()).round() as i16).collect()
}

/// Runs `frames` steps of the face, `each` sending a step's commands; the steps' commands.
fn steps(mixer: &Mixer, frames: u64, mut each: impl FnMut(u64, &Mixer)) -> Vec<StepCommands> {
    (0..frames)
        .map(|f| {
            each(f, mixer);
            mixer.end_step()
        })
        .collect()
}

fn render(mixer: &Mixer, rate: u32, steps: Vec<StepCommands>, tail_ms: u64) -> Vec<f32> {
    render_offline(rate, GAME_FRAME, mixer.samples(), mixer.streams(), steps, Duration::from_millis(tail_ms))
}

fn left(out: &[f32]) -> Vec<f32> {
    out.iter().step_by(2).copied().collect()
}

/// A tone's frequency from its rising zero crossings (each placed between its two samples).
fn frequency(signal: &[f32], rate: u32) -> f64 {
    let mut crossings = Vec::new();
    for n in 1..signal.len() {
        let (a, b) = (signal[n - 1], signal[n]);
        if a < 0.0 && b >= 0.0 {
            crossings.push((n - 1) as f64 + f64::from(a / (a - b)));
        }
    }
    let (first, last) = (crossings[0], *crossings.last().unwrap());
    (crossings.len() - 1) as f64 / ((last - first) / f64::from(rate))
}

/// A 1 kHz sample at its own rate (44,100 or 22,050) played at known rates gives its pitch times the rate, at 44,100
/// and at 48,000 output.
#[test]
fn pitch_at_each_output_rate() {
    within(120, || {
        for own in [44_100u32, 22_050] {
            for out in [44_100u32, 48_000] {
                for rate in [1.0f32, 1.5, 0.75] {
                    let mixer = Mixer::new(GAME_FRAME);
                    // A whole second of whole cycles, looped: a steady tone.
                    let s = mixer.samples().add(Pcm { samples: sine(1000.0, own, own as usize, 0.5), rate: own, loop_start: Some(0) });
                    let all = steps(&mixer, 1, |_, m| {
                        m.play(voice(s, Some(0), rate, held()), When(0));
                    });
                    let sound = left(&render(&mixer, out, all, 600));
                    let heard = frequency(&sound[out as usize / 20..], out);
                    let want = 1000.0 * f64::from(rate);
                    assert!((heard / want - 1.0).abs() < 2e-4, "own {own}, out {out}, rate {rate}: {heard} Hz");
                }
            }
        }
    });
}

/// A loop plays on seamlessly: a tone whose loop holds whole cycles plays as one steady tone across every pass,
/// against the tone worked out directly.
#[test]
fn a_seamless_loop() {
    within(120, || {
        for out in [44_100u32, 48_000] {
            let mixer = Mixer::new(GAME_FRAME);
            // 441 samples (10 cycles) before the loop, 4,410 (100 cycles) in it: 0.1 s a pass.
            let pcm = sine(1000.0, RATE, 441 + 4410, 0.5);
            let s = mixer.samples().add(Pcm { samples: pcm, rate: RATE, loop_start: Some(441) });
            let all = steps(&mixer, 1, |_, m| {
                m.play(voice(s, Some(441), 1.0, held()), When(0));
            });
            let sound = left(&render(&mixer, out, all, 1000));
            let mut worst = 0.0f64;
            for (n, v) in sound.iter().enumerate().skip(32) {
                let want = 0.5 * (2.0 * PI * 1000.0 * n as f64 / f64::from(out)).sin();
                worst = worst.max((f64::from(*v) - want).abs());
            }
            assert!(worst < 2e-3, "{out}: {worst} off the steady tone over {} passes", sound.len() / (out as usize / 10));
        }
    });
}

/// The rendered level follows `Envelope::level` within 2%, through the attack, decay, sustain, key off and release;
/// the voice lets go once released to silence, as the face says it does.
#[test]
fn the_envelope_and_key_off() {
    within(120, || {
        let envelope = Envelope {
            attack: linear(true, 0.05, 1.0),
            decay: Segment { curve: Curve::Exponential, rising: false, time: 0.3, to_level: 0.6, floor: 1.0 / 16.0 },
            sustain: linear(false, 4.0, 0.0),
            release: Segment { curve: Curve::Exponential, rising: false, time: 0.2, to_level: 0.0, floor: 1.0 / 32.0 },
        };
        for out in [44_100u32, 48_000] {
            let mixer = Mixer::new(GAME_FRAME);
            let s = mixer.samples().add(Pcm { samples: vec![16_384; 1000], rate: RATE, loop_start: Some(0) });
            let mut id = None;
            let mut ended_at = None;
            let all = steps(&mixer, 60, |f, m| {
                if f == 0 {
                    id = Some(m.play(voice(s, Some(0), 1.0, envelope), When(0)));
                }
                if f == 30 {
                    m.key_off(id.unwrap(), When(100));
                }
                if f > 30 && ended_at.is_none() && !m.playing(id.unwrap()) {
                    ended_at = Some(f);
                }
            });
            let timeline = Timeline::new(out, GAME_FRAME);
            let off = timeline.sample(30, When(100));
            let released = off as f32 / out as f32;
            let sound = left(&render(&mixer, out, all, 200));
            let mut worst = 0.0f32;
            for (n, v) in sound.iter().enumerate() {
                let t = n as f32 / out as f32;
                let want = envelope.level(t, if n as u64 >= off { Some(released) } else { None });
                worst = worst.max((v / 0.5 - want).abs());
            }
            assert!(worst < 0.02, "{out}: {worst} off the envelope");
            // Released to silence well inside the steps: the face read it as ended, and the sound is silent after.
            let ended_at = ended_at.expect("the face reads it ended");
            let silent_from = timeline.sample(ended_at, When(0)) as usize;
            assert!(sound[silent_from..].iter().all(|v| *v == 0.0), "{out}: sound after the face read it ended");
            assert!(sound[off as usize + 10] > 0.0, "{out}: the release sounds");
        }
    });
}

/// Every command lands on its own sample: a note, a volume change, a stream from its start frame.
#[test]
fn commands_land_on_their_sample() {
    within(60, || {
        for out in [44_100u32, 48_000] {
            let mixer = Mixer::new(GAME_FRAME);
            let s = mixer.samples().add(Pcm { samples: vec![16_384; 20_000], rate: RATE, loop_start: None });
            let ramp: Vec<i16> = (0..20_000).map(|n| n as i16).collect();
            let r = mixer.streams().add(StreamPcm { samples: ramp, rate: out, stereo: false });
            let all = steps(&mixer, 8, |f, m| {
                if f == 3 {
                    let v = m.play(voice(s, None, 1.0, held()), When(123));
                    m.set_volume(v, 0.5, 0.25, When(400));
                    m.start_stream(r, 1000, 1.0, 0.0, When(600));
                }
            });
            let sound = render(&mixer, out, all, 0);
            // Worked out apart from the timeline: seconds into the run times the rate, rounded.
            let at = |frame: u64, when: u32| ((frame as f64 * GAME_FRAME.as_secs_f64() + f64::from(when) / 44_100.0) * f64::from(out)).round() as usize;
            let (play, volume, stream) = (at(3, 123), at(3, 400), at(3, 600));
            let first = sound.chunks(2).position(|f| f[0] != 0.0).unwrap();
            assert_eq!(first, play, "{out}: the note");
            assert_eq!((sound[2 * (volume - 1)], sound[2 * (volume - 1) + 1]), (0.5, 0.5), "{out}");
            assert_eq!((sound[2 * volume], sound[2 * volume + 1]), (0.25, 0.125), "{out}: the volume");
            // The stream (at the output's rate, so read sample for sample) adds its frame 1000 on the left only.
            let added = sound[2 * stream] - 0.25;
            assert!((added - 1000.0 / 32_768.0).abs() < 1e-6, "{out}: the stream's start {added}");
            assert_eq!(sound[2 * (stream - 1)], 0.25);
            assert_eq!(sound[2 * stream + 1], 0.125);
        }
    });
}

/// The reverb, sent one sound on the left at full depth, answers as the reverb itself does to it, at 44,100 to the
/// sample; the master volume scales everything; mono is the mean of the voices' two sides, the reverb keeping its own
/// (as Version 1).
#[test]
fn the_reverb_master_and_mono() {
    within(120, || {
        let settings = small_room();
        let run = |master: f32, mono: bool| {
            let mixer = Mixer::new(GAME_FRAME);
            let s = mixer.samples().add(Pcm { samples: vec![16_384], rate: RATE, loop_start: None });
            let settings = settings.clone();
            let all = steps(&mixer, 2, move |f, m| {
                if f == 0 {
                    m.reverb(&settings, 1.0, 1.0);
                    m.master_volume(master);
                    m.mono(mono);
                    m.play(VoiceSpec { reverb: true, right: 0.0, ..voice(s, None, 1.0, held()) }, When(0));
                }
            });
            render(&mixer, RATE, all, 800)
        };
        let mut reverb = Reverb::default();
        reverb.set(Arc::new(Ready::new(&settings, RATE)), 1.0, 1.0);
        let sound = run(1.0, false);
        let mut across = 0.0f32;
        for n in 0..sound.len() / 2 {
            let (l, r) = reverb.next(if n == 0 { 0.5 } else { 0.0 }, 0.0);
            let dry = if n == 0 { 0.5 } else { 0.0 };
            assert!((sound[2 * n] - dry - l).abs() < 1e-6 && (sound[2 * n + 1] - r).abs() < 1e-6, "sample {n}");
            across = across.max(r.abs());
        }
        assert!(across > 1e-3, "this reverb sounds across");
        let quiet = run(0.5, false);
        assert!(quiet.iter().zip(&sound).all(|(q, s)| (q - 0.5 * s).abs() < 1e-6));
        let mono = run(1.0, true);
        assert_eq!((mono[0], mono[1]), (0.25 + sound[0] - 0.5, 0.25 + sound[1]), "the note in the middle");
        assert!(mono[2..].iter().zip(&sound[2..]).all(|(m, s)| (m - s).abs() < 1e-6), "the reverb keeps its sides");
    });
}

/// A stereo stream at 37,800 plays each side at its pitch at 48,000, at its volumes, and stops on its sample; one
/// left to its end lets go.
#[test]
fn streams() {
    within(120, || {
        let mixer = Mixer::new(GAME_FRAME);
        let (l, r) = (sine(1000.0, 37_800, 37_800, 0.5), sine(500.0, 37_800, 37_800, 0.5));
        let record = mixer.streams().add(StreamPcm { samples: l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]).collect(), rate: 37_800, stereo: true });
        let mut id = None;
        let all = steps(&mixer, 50, |f, m| {
            if f == 0 {
                id = Some(m.start_stream(record, 0, 1.0, 0.5, When(0)));
            }
            if f == 40 {
                m.stop_stream(id.unwrap(), When(200));
            }
        });
        let sound = render(&mixer, 48_000, all, 0);
        let (left_side, right): (Vec<f32>, Vec<f32>) = sound.chunks(2).map(|f| (f[0], f[1])).unzip();
        let stop = Timeline::new(48_000, GAME_FRAME).sample(40, When(200)) as usize;
        assert!((frequency(&left_side[100..stop - 100], 48_000) / 1000.0 - 1.0).abs() < 2e-4);
        assert!((frequency(&right[100..stop - 100], 48_000) / 500.0 - 1.0).abs() < 2e-4);
        let peak = |s: &[f32]| s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak(&left_side[100..stop]) - 0.5).abs() < 0.01 && (peak(&right[100..stop]) - 0.25).abs() < 0.01);
        assert!(left_side[stop..].iter().chain(&right[stop..]).all(|v| *v == 0.0), "stopped on its sample");
        assert!(left_side[stop - 1] != 0.0 || left_side[stop - 2] != 0.0);

        // Left to its end: it plays to its last frame, then lets go.
        let mixer = Mixer::new(GAME_FRAME);
        let short = mixer.streams().add(StreamPcm { samples: vec![8_192; 1000], rate: 37_800, stereo: false });
        let all = steps(&mixer, 1, |_, m| {
            m.start_stream(short, 0, 1.0, 1.0, When(0));
        });
        let mut prepare = Prepare::new(Timeline::new(48_000, GAME_FRAME));
        let mut renderer = Renderer::new(48_000);
        renderer.push(prepare.step(all.into_iter().next().unwrap(), mixer.samples(), mixer.streams()));
        let mut out = vec![0.0f32; 2 * 4800];
        renderer.render(&mut out, None);
        assert_eq!(renderer.streams(), 0);
        let last = left(&out).iter().rposition(|v| *v != 0.0).unwrap();
        assert!((1270..1280).contains(&last), "1000 frames at 37,800 last 1,270 samples at 48,000: {last}");
    });
}

/// No cap and no clipping: a hundred voices at once all sound, summed in floating point past full.
#[test]
fn no_cap_and_no_clipping() {
    within(60, || {
        let mixer = Mixer::new(GAME_FRAME);
        let s = mixer.samples().add(Pcm { samples: vec![16_384; 4000], rate: RATE, loop_start: None });
        let all = steps(&mixer, 2, |f, m| {
            if f == 0 {
                for _ in 0..100 {
                    m.play(voice(s, None, 1.0, held()), When(0));
                }
            }
        });
        let sound = render(&mixer, 48_000, all, 0);
        assert!((sound[200] - 50.0).abs() < 1e-3, "{}", sound[200]);
    });
}

/// A busy run: notes at many rates and places, key offs, stops, volume and rate changes, the reverb at changing
/// depths, streams, the master volume and mono.
fn busy(mixer: &Mixer) -> Vec<StepCommands> {
    let tone = mixer.samples().add(Pcm { samples: sine(440.0, RATE, 4410, 0.3), rate: RATE, loop_start: Some(441) });
    let hit = mixer.samples().add(Pcm { samples: sine(97.0, 22_050, 3000, 0.6), rate: 22_050, loop_start: None });
    let line = mixer.streams().add(StreamPcm { samples: sine(300.0, 37_800, 20_000, 0.4), rate: 37_800, stereo: true });
    let settings = small_room();
    let envelope = Envelope {
        attack: Segment { curve: Curve::Exponential, rising: true, time: 0.02, to_level: 1.0, floor: 0.0 },
        decay: Segment { curve: Curve::Exponential, rising: false, time: 0.2, to_level: 0.5, floor: 1.0 / 16.0 },
        sustain: linear(false, 3.0, 0.0),
        release: Segment { curve: Curve::Exponential, rising: false, time: 0.1, to_level: 0.0, floor: 1.0 / 32.0 },
    };
    let mut held_voices = Vec::new();
    steps(mixer, 90, |f, m| {
        if f == 0 {
            m.reverb(&settings, 0.3, 0.3);
            m.start_stream(line, 500, 0.7, 0.2, When(50));
        }
        if f == 45 {
            m.reverb(&settings, 0.6, 0.4);
            m.master_volume(0.8);
        }
        if f == 70 {
            m.mono(true);
        }
        let n = f as u32;
        let v = m.play(
            VoiceSpec {
                sample: if f % 3 == 0 { hit } else { tone },
                loop_start: if f % 3 == 0 { None } else { Some(441) },
                rate: 0.5 + (n % 7) as f32 * 0.25,
                left: 0.2 + (n % 5) as f32 * 0.1,
                right: 0.6 - (n % 4) as f32 * 0.1,
                envelope,
                reverb: f % 2 == 0,
            },
            When(n * 97 % 700),
        );
        m.set_rate(v, 1.0 + (n % 3) as f32 * 0.1, When(710));
        held_voices.push(v);
        if f >= 4 {
            m.key_off(held_voices[f as usize - 4], When(n * 13 % 600));
        }
        if f % 11 == 10 {
            m.stop(held_voices[f as usize - 2], When(300));
            m.set_volume(held_voices[f as usize - 1], -0.3, 0.9, When(320));
        }
    })
}

fn hash(sound: &[f32]) -> u64 {
    // FNV-1a over the samples' bits.
    sound.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, v| v.to_bits().to_le_bytes().iter().fold(h, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)))
}

/// The same steps give the same sound every run, and for any block sizes (the device's blocks or the offline ones).
#[test]
fn the_same_every_run() {
    within(240, || {
        let once = || {
            let mixer = Mixer::new(GAME_FRAME);
            let all = busy(&mixer);
            (render(&mixer, 48_000, all, 500), mixer)
        };
        let (a, mixer) = once();
        let (b, _) = once();
        assert!(a.iter().any(|v| *v != 0.0));
        assert_eq!(hash(&a), hash(&b));
        assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()));

        // Blocks of 333 and 1 sample at a time for a while, pushed as they come: the same bits.
        let again = busy(&Mixer::new(GAME_FRAME));
        let mut prepare = Prepare::new(Timeline::new(48_000, GAME_FRAME));
        let mut renderer = Renderer::new(48_000);
        for step in again {
            renderer.push(prepare.step(step, mixer.samples(), mixer.streams()));
        }
        let mut c = Vec::with_capacity(a.len());
        let mut block = vec![0.0f32; 2 * 333];
        let mut size = 1;
        while c.len() < a.len() {
            let n = size.min((a.len() - c.len()) / 2);
            renderer.render(&mut block[..2 * n], None);
            c.extend_from_slice(&block[..2 * n]);
            size = if c.len() < 2000 { 1 } else { 333 };
        }
        assert_eq!(hash(&a), hash(&c), "the block sizes changed the sound");
        assert_eq!(renderer.counts().late, 0);
    });
}

/// Steps handed over late: their commands play at once where they arrive, counted; blocks past the last step are
/// counted as starved.
#[test]
fn late_and_starved_are_counted() {
    within(60, || {
        let mixer = Mixer::new(GAME_FRAME);
        let s = mixer.samples().add(Pcm { samples: vec![16_384; 2000], rate: RATE, loop_start: None });
        let all = steps(&mixer, 2, |f, m| {
            if f == 1 {
                m.play(voice(s, None, 1.0, held()), When(10));
            }
        });
        let mut prepare = Prepare::new(Timeline::new(48_000, GAME_FRAME));
        let mut renderer = Renderer::new(48_000);
        let mut out = vec![0.0f32; 2 * 2000];
        let mut steps = all.into_iter();
        renderer.push(prepare.step(steps.next().unwrap(), mixer.samples(), mixer.streams()));
        renderer.render(&mut out, None);
        assert_eq!(renderer.counts().starved, 1, "2000 samples played past one frame's 802");
        renderer.push(prepare.step(steps.next().unwrap(), mixer.samples(), mixer.streams()));
        renderer.render(&mut out[..200], None);
        let due = Timeline::new(48_000, GAME_FRAME).sample(1, When(10));
        assert_eq!(out[0], 0.5, "played at once where it arrived");
        assert_eq!((renderer.counts().late, renderer.counts().most_late), (1, 2000 - due));
    });
}

/// Played on a voice the store no longer holds a sample for: nothing plays, nothing fails.
#[test]
fn a_removed_sample_plays_nothing() {
    within(30, || {
        let mixer = Mixer::new(GAME_FRAME);
        let s = mixer.samples().add(Pcm { samples: vec![16_384; 100], rate: RATE, loop_start: None });
        mixer.samples().remove(s);
        let all = steps(&mixer, 2, |f, m| {
            if f == 0 {
                let v = m.play(voice(s, None, 1.0, held()), When(0));
                m.key_off(v, When(5));
            }
        });
        assert!(render(&mixer, 48_000, all, 10).iter().all(|v| *v == 0.0));
    });
}

/// The voices marked as music, alone.
#[test]
fn music_alone() {
    within(30, || {
        let mixer = Mixer::new(GAME_FRAME);
        let s = mixer.samples().add(Pcm { samples: vec![16_384; 4000], rate: RATE, loop_start: None });
        let all = steps(&mixer, 1, |_, m| {
            let v = m.play(voice(s, None, 1.0, held()), When(0));
            m.mark_music(v, When(0));
            m.play(VoiceSpec { left: 0.5, right: 0.5, ..voice(s, None, 1.0, held()) }, When(0));
        });
        let mut prepare = Prepare::new(Timeline::new(48_000, GAME_FRAME));
        let mut renderer = Renderer::new(48_000);
        renderer.push(prepare.step(all.into_iter().next().unwrap(), mixer.samples(), mixer.streams()));
        let (mut out, mut music) = (vec![0.0f32; 200], vec![0.0f32; 200]);
        renderer.render(&mut out, Some(&mut music));
        assert_eq!((out[50], music[50]), (0.75, 0.5));
    });
}

/// A voice marked the app's own (a menu's sound) is left alone by the master volume (the game's mute in the pause) and
/// mixed in mono as the rest; the others keep following the master.
#[test]
fn an_own_voice_ignores_the_master_volume() {
    within(30, || {
        let play = |own: bool, master: f32, mono: bool| {
            let mixer = Mixer::new(GAME_FRAME);
            let s = mixer.samples().add(Pcm { samples: vec![16_384; 4000], rate: RATE, loop_start: None });
            let all = steps(&mixer, 1, |_, m| {
                m.master_volume(master);
                m.mono(mono);
                let v = m.play(VoiceSpec { left: 1.0, right: 0.5, ..voice(s, None, 1.0, held()) }, When(0));
                if own {
                    m.own(v, When(0));
                }
            });
            render(&mixer, RATE, all, 10)
        };
        let (own, plain) = (play(true, 0.0, false), play(false, 0.0, false));
        assert_eq!((own[100], own[101]), (0.5, 0.25), "heard at its own level with the game muted");
        assert_eq!((plain[100], plain[101]), (0.0, 0.0), "a voice of the game's is muted");
        let half = play(false, 0.5, false);
        assert_eq!(half[100], 0.25, "the others follow the master");
        let mono = play(true, 0.0, true);
        assert_eq!((mono[100], mono[101]), (0.375, 0.375), "mono as the rest");
    });
}

/// The voices playing on the controller too, mixed apart after their own volume and the master volume: the speaker
/// the two sides' middle, the grips each side; a block with none of them gives nothing for the controller.
#[test]
fn the_controllers_voices() {
    within(30, || {
        let mixer = Mixer::new(GAME_FRAME);
        let s = mixer.samples().add(Pcm { samples: vec![16_384; 4000], rate: RATE, loop_start: None });
        let all = steps(&mixer, 1, |_, m| {
            let v = m.play(VoiceSpec { left: 1.0, right: 0.5, ..voice(s, None, 1.0, held()) }, When(0));
            m.on_controller(v, 2.0, 0.5, When(0));
            m.play(voice(s, None, 1.0, held()), When(0));
            m.master_volume(0.5);
        });
        let mut prepare = Prepare::new(Timeline::new(48_000, GAME_FRAME));
        let mut renderer = Renderer::new(48_000);
        renderer.push(prepare.step(all.into_iter().next().unwrap(), mixer.samples(), mixer.streams()));
        let mut out = vec![0.0f32; 200];
        renderer.render(&mut out, None);
        let c = renderer.controller().expect("a voice for the controller");
        assert_eq!(c.len(), 100);
        let want = [0.5 * (0.5 + 0.25) * 2.0 * 0.5, 0.5 * 0.5 * 0.5, 0.25 * 0.5 * 0.5];
        assert!(c[50].iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-5), "{:?}", c[50]);
        assert!((out[100] - (0.5 + 0.5) * 0.5).abs() < 1e-5, "the room's own mix unchanged");
        let mut plain = Renderer::new(48_000);
        plain.render(&mut out, None);
        assert!(plain.controller().is_none());
    });
}

/// A touch that comes with its sound: noted on the sample where its sound lands, in the block that plays it, the
/// controller's blocks handed over while it plays (and the next one at least); the room's own mix is the same with it
/// or without.
#[test]
fn a_touch_with_its_sound() {
    within(30, || {
        use engine::controller_sound::{Effect, Form, Mark};
        let tap = Effect { form: Form::Tap, strength: 30, tone: 7, length: 45, left: 100, right: 100 };
        let play = |touch: bool| {
            let mixer = Mixer::new(GAME_FRAME);
            let s = mixer.samples().add(Pcm { samples: vec![16_384; 4000], rate: RATE, loop_start: None });
            let all = steps(&mixer, 1, |_, m| {
                m.play(voice(s, None, 1.0, held()), When(441));
                if touch {
                    m.touch(tap, When(441));
                }
            });
            let mut prepare = Prepare::new(Timeline::new(48_000, GAME_FRAME));
            let mut renderer = Renderer::new(48_000);
            renderer.push(prepare.step(all.into_iter().next().unwrap(), mixer.samples(), mixer.streams()));
            let mut out = vec![0.0f32; 2 * 512];
            let mut blocks = Vec::new();
            for _ in 0..8 {
                renderer.render(&mut out, None);
                blocks.push((out.clone(), renderer.controller().is_some(), renderer.marks().to_vec()));
            }
            blocks
        };
        let (with, without) = (play(true), play(false));
        assert_eq!(with[0].2, vec![(480, Mark::Touch(tap))], "on the voice's own sample");
        assert!(with[1..].iter().all(|b| b.2.is_empty()));
        // 45 ms from sample 480: to 2,640, the blocks 0 to 5 handed over.
        assert_eq!(with.iter().map(|b| b.1).collect::<Vec<_>>(), [true, true, true, true, true, true, false, false]);
        assert!(without.iter().all(|b| !b.1 && b.2.is_empty()), "no touch: nothing for the controller");
        assert!(with.iter().zip(&without).all(|(a, b)| a.0 == b.0), "the room's own mix unchanged");
    });
}

/// The sines a step asks for: noted on its step's own sample, every block handed over while one sounds, and the one
/// where they stop (and the next); nothing in the room's own mix.
#[test]
fn the_sines_with_their_step() {
    within(30, || {
        use engine::controller_sound::{Mark, Tone};
        let on = [None, Some(Tone { id: 1, level: [1.0; 2], hz: 41.0, release: 0.138 })];
        let off = [None; 2];
        let mixer = Mixer::new(GAME_FRAME);
        let all = steps(&mixer, 6, |k, m| match k {
            0 => m.tones(on, When(0)),
            2 => m.tones(off, When(0)),
            _ => {}
        });
        let mut prepare = Prepare::new(Timeline::new(48_000, GAME_FRAME));
        let mut renderer = Renderer::new(48_000);
        for s in all {
            renderer.push(prepare.step(s, mixer.samples(), mixer.streams()));
        }
        let mut out = vec![0.0f32; 2 * 512];
        let mut blocks = Vec::new();
        for _ in 0..8 {
            renderer.render(&mut out, None);
            assert!(out.iter().all(|x| *x == 0.0), "nothing in the room's mix");
            blocks.push((renderer.controller().is_some(), renderer.marks().to_vec()));
        }
        // Game frame 2 starts on sample 1,605 (2 x 16.72 ms at 48 kHz): block 3, its sample 69.
        assert_eq!(blocks[0].1, [(0, Mark::Tones(on))]);
        assert_eq!(blocks[3].1, [(69, Mark::Tones(off))]);
        assert!(blocks.iter().enumerate().all(|(k, b)| b.1.is_empty() == !matches!(k, 0 | 3)));
        assert_eq!(blocks.iter().map(|b| b.0).collect::<Vec<_>>(), [true, true, true, true, true, false, false, false]);
    });
}
