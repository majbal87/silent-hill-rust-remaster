// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The voice lines played (decision STREAMS): a voice line's sound is a stream of ours, the part of its stream record
//! from the line's first frame on, started on the mixer in the frame the game starts the line, at the voice lines'
//! volume, changed as that volume changes and stopped as the game mutes the line. The game's rules about a line (its
//! volume, the music's drop while it plays, its clock and its stop's fade) are the sound requests' (requests/tasks.rs);
//! this file is only the line's sound.
//!
//! The lines' table (`streams/voice_lines`, decision XA) is asked for once as the sound starts. A line's stream record
//! is asked for as its start begins, and given to the mixer once, the first time a line of that stream plays; the mixer
//! keeps it for every later line of the same stream.

use engine::Services;
use engine::loads::LoadId;
use engine::mixer::{RecordId, StreamId, StreamPcm, When};

use crate::World;
use crate::records::streams::{StreamRecord, VOICE_LINES, VoiceLine, VoiceLines};

/// A volume (0-127) as the stream's amount: 128 is full.
const FULL: f32 = 128.0;

/// The voice lines' sound: the table, the stream records given to the mixer, the line's stream being loaded and the
/// stream playing, with the volume last sent to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lines {
    /// The game's lines by number, once in (empty until then).
    pub table: Vec<VoiceLine>,
    pub table_load: Option<LoadId>,
    /// Each stream record given to the mixer, by its name.
    pub records: Vec<(String, RecordId)>,
    /// The stream record being loaded for the line being started, and its name.
    pub load: Option<(LoadId, String)>,
    pub playing: Option<StreamId>,
    /// The left and right volume last sent to the stream (0-127, after the options' voice volume), and whether the
    /// sound was mono then (the streams' mix, `stream_mix`).
    pub sent: (i16, i16, bool),
}

/// Asks for the lines' table (once, as the sound starts).
pub fn ask_table(w: &mut World, services: &mut Services<'_>) {
    let lines = &mut w.sound.requests.voice;
    if lines.table.is_empty() && lines.table_load.is_none() {
        lines.table_load = Some(services.loads.request::<VoiceLines>(&format!("streams/{VOICE_LINES}")));
    }
}

/// Takes the lines' table once it is in (none came: no lines).
pub fn take_table(w: &mut World, services: &mut Services<'_>) {
    let lines = &mut w.sound.requests.voice;
    let Some(id) = lines.table_load else { return };
    if services.loads.is_done(id) {
        if let Some(t) = services.loads.take::<VoiceLines>(id) {
            lines.table = t.lines;
        }
        lines.table_load = None;
    }
}

/// Voice line `line`, when the game has one by that number.
pub fn line(w: &World, line: u16) -> Option<&VoiceLine> {
    w.sound.requests.voice.table.get(line as usize).filter(|l| !l.stream.is_empty())
}

/// Asks for line `n`'s stream record, unless the mixer has it already.
pub fn ask_stream(w: &mut World, services: &mut Services<'_>, n: u16) {
    let Some(name) = line(w, n).map(|l| l.stream.clone()) else { return };
    let lines = &mut w.sound.requests.voice;
    if lines.records.iter().any(|(r, _)| *r == name) {
        return;
    }
    lines.load = Some((services.loads.request::<StreamRecord>(&format!("streams/{name}")), name));
}

/// Whether the stream record asked for is in (or none was asked for); once it is in, it is given to the mixer.
pub fn stream_ready(w: &mut World, services: &mut Services<'_>) -> bool {
    let Some((id, _)) = w.sound.requests.voice.load else { return true };
    if !services.loads.is_done(id) {
        return false;
    }
    let (id, name) = w.sound.requests.voice.load.take().unwrap_or((id, String::new()));
    let record = services.loads.take::<StreamRecord>(id);
    if let (Some(r), Some(mixer)) = (record, services.mixer) {
        let at = mixer.streams().add(StreamPcm { samples: r.pcm, rate: r.rate, stereo: r.stereo });
        w.sound.requests.voice.records.push((name, at));
    }
    true
}

/// The voice lines' volume (0-127 a side) after the options' voice volume.
fn scaled(w: &World, left: i16, right: i16) -> (i16, i16) {
    let option = w.sound.requests.option_voice as i32;
    (((left as i32 * option) >> 7) as i16, ((right as i32 * option) >> 7) as i16)
}

fn amount(w: &World, v: i16) -> f32 {
    v as f32 / FULL * stream_mix(w)
}

/// The game's mix of its streamed sound (voice lines, streamed music, movies) into the sound, set with stereo or mono
/// (the original's stereo task; Version 1 the same: reference/v1/native/src/audio/tasks.rs:134-162, each value out of
/// 128, reference/v1/engine/src/disc/xa.rs:72-82): in stereo each side takes 127/128 of the stream's own
/// side; in mono each side takes 79/128 of both sides, which our mono sound (the average of the two sides, the mixer's
/// `mono`) gives as 2 x 79/128 of the stream, as an amount on both sides.
pub fn stream_mix(w: &World) -> f32 {
    if w.sound.voices.mono { 2.0 * 79.0 / 128.0 } else { 127.0 / 128.0 }
}

/// Starts line `n`'s sound from its first frame at the voice lines' volume (the stream of the line before stopped).
pub fn start(w: &mut World, services: &mut Services<'_>, n: u16) {
    stop(w, services);
    let Some(l) = line(w, n).cloned() else { return };
    let level = w.sound.requests.voice_level;
    let (left, right) = scaled(w, level, level);
    let mono = w.sound.voices.mono;
    let (al, ar) = (amount(w, left), amount(w, right));
    let lines = &mut w.sound.requests.voice;
    lines.sent = (left, right, mono);
    let record = lines.records.iter().find(|(r, _)| *r == l.stream).map(|(_, id)| *id);
    if let (Some(record), Some(mixer)) = (record, services.mixer) {
        lines.playing = Some(mixer.start_stream(record, l.from as usize, al, ar, When(0)));
    }
}

/// Sends the voice lines' volume to the stream playing when it differs from what it was sent (a change of the volume,
/// of the options' voice volume, or of stereo and mono).
pub fn update_volume(w: &mut World, services: &mut Services<'_>) {
    let level = w.sound.requests.voice_level;
    let (left, right) = scaled(w, level, level);
    let mono = w.sound.voices.mono;
    if w.sound.requests.voice.sent == (left, right, mono) {
        return;
    }
    let (al, ar) = (amount(w, left), amount(w, right));
    let lines = &mut w.sound.requests.voice;
    lines.sent = (left, right, mono);
    if let (Some(stream), Some(mixer)) = (lines.playing, services.mixer) {
        mixer.set_stream_volume(stream, al, ar, When(0));
    }
}

/// Stops the line's sound.
pub fn stop(w: &mut World, services: &mut Services<'_>) {
    if let Some(stream) = w.sound.requests.voice.playing.take() {
        if let Some(mixer) = services.mixer {
            mixer.stop_stream(stream, When(0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The volume sent is the voice lines' volume times the options' voice volume over 128: line 724's 40 at the
    /// options' 127 is 39; at 64, 20. The amount is that over 128 times the game's stream mix: 127/128 in stereo,
    /// 2 x 79/128 in mono (the two sides' average on our side).
    #[test]
    fn volume_through_the_options() {
        let mut w = World::default();
        w.sound.requests.option_voice = 127;
        assert_eq!(scaled(&w, 40, 40), (39, 39));
        w.sound.requests.option_voice = 64;
        assert_eq!(scaled(&w, 40, 40), (20, 20));
        w.sound.voices.mono = false;
        assert_eq!(amount(&w, 64), 0.5 * 127.0 / 128.0);
        w.sound.voices.mono = true;
        assert_eq!(amount(&w, 64), 0.5 * 158.0 / 128.0);
    }

    /// A line is one the table names a stream for; line 0 and lines past the table are none.
    #[test]
    fn lines_by_number() {
        let mut w = World::default();
        w.sound.requests.voice.table =
            vec![VoiceLine::default(), VoiceLine { stream: "a-1-0".into(), from: 10, length: 90 }];
        assert!(line(&w, 0).is_none());
        assert_eq!(line(&w, 1).map(|l| l.from), Some(10));
        assert!(line(&w, 2).is_none());
    }
}
