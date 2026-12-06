// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the songs, kept as their events (U1b): every KDT file of the file table (Konami's own song format, the
//! game's music data) into the record `songs/<NAME>`: its time base (ticks a beat) and its tracks, each its event
//! stream as the song holds it, so the kept song reader reads them exactly.
//!
//! A KDT file: the tag `KDT1` (or `KDT `), the song's length in bytes, the time base, the number of tracks, each
//! track's length (16 bits each); then the tracks one after another, from just after the lengths (`KDT1`) or from
//! byte 80 (`KDT `, whose lengths have 32 slots). The tracks must end where the song's length says.
//!
//! A song's events can change a tone's envelope while it plays (a data entry, control 6, after the NRPN, controls 98
//! and 99, names one of the tone's envelope settings 4-12). Those values are converted here, once, into our segments
//! (`envelope_changes`, by setting and value), so the game takes them as they are and never works an envelope out:
//! 4-5 the attack, 6 the decay's time, 7 the decay's end level, 8-9 the sustain rising and falling, 10-11 the
//! release. Setting 12 turns the tone's sustain up or down, both ways already kept with the tone (the bank's own, or
//! a song's 8-9), so it needs none. A song with no such events has none (no song on the disc has any).

use std::path::Path;

use engine::named::{Field, Named, Record, Visitor, write_record};

use crate::Disc;
use crate::envelopes::{ToneEnvelope, envelope};

/// One track: its event stream.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Track {
    pub(crate) events: Vec<u8>,
}

impl Named for Track {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.events.visit_field("events", v);
    }
}

/// One envelope segment, as a record keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ChangeSegment {
    pub(crate) exponential: bool,
    pub(crate) rising: bool,
    pub(crate) time: f32,
    pub(crate) to_level: f32,
    /// A falling exponential's floor below silence (engine::mixer's envelope).
    pub(crate) floor: f32,
}

impl Named for ChangeSegment {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.exponential.visit_field("exponential", v);
        self.rising.visit_field("rising", v);
        self.time.visit_field("time", v);
        self.to_level.visit_field("to_level", v);
        self.floor.visit_field("floor", v);
    }
}

impl From<engine::mixer::Segment> for ChangeSegment {
    fn from(s: engine::mixer::Segment) -> ChangeSegment {
        ChangeSegment {
            exponential: s.curve == engine::mixer::Curve::Exponential,
            rising: s.rising,
            time: s.time,
            to_level: s.to_level,
            floor: s.floor,
        }
    }
}

/// An envelope change a song's events can make: the tone setting, the event's value, and the segments it makes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct EnvelopeChange {
    pub(crate) setting: u8,
    pub(crate) value: u8,
    pub(crate) segments: Vec<ChangeSegment>,
}

impl Named for EnvelopeChange {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.setting.visit_field("setting", v);
        self.value.visit_field("value", v);
        self.segments.visit_field("segments", v);
    }
}

/// The song record.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Song {
    pub(crate) time_base: u32,
    pub(crate) tracks: Vec<Track>,
    pub(crate) envelope_changes: Vec<EnvelopeChange>,
}

impl Named for Song {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.time_base.visit_field("time_base", v);
        self.tracks.visit_field("tracks", v);
        self.envelope_changes.visit_field("envelope_changes", v);
    }
}

/// The tone settings a data entry sets that change its envelope to segments of their own.
const ENVELOPE_SETTINGS: std::ops::RangeInclusive<u8> = 4..=11;

/// The segments envelope setting `setting` at value `value` makes, by the game's rule for the setting (the value a
/// rate with 127 the fastest), in our units.
pub(crate) fn change(setting: u8, value: u8) -> EnvelopeChange {
    let base = ToneEnvelope::default();
    let rate = 0x7F - value;
    let segments: Vec<ChangeSegment> = match setting {
        4 | 5 => vec![envelope(ToneEnvelope { attack_rate: rate, attack_exponential: setting == 5, ..base }).attack.into()],
        6 => vec![envelope(ToneEnvelope { decay_rate: (value as i32 * 2 & 0xF0) as u8 >> 4, ..base }).decay.into()],
        7 => vec![envelope(ToneEnvelope { sustain_level: value >> 3, ..base }).decay.into()],
        8 | 9 => [false, true]
            .iter()
            .map(|&falling| {
                let t = ToneEnvelope { sustain_rate: rate, sustain_exponential: setting == 9, sustain_falling: falling, ..base };
                envelope(t).sustain.into()
            })
            .collect(),
        10 | 11 => vec![envelope(ToneEnvelope { release_rate: rate >> 3, release_exponential: setting == 11, ..base }).release.into()],
        _ => Vec::new(),
    };
    EnvelopeChange { setting, value, segments }
}

/// Each envelope change the song's events can make: every envelope setting its NRPN events name, with every value
/// its data entries give.
fn envelope_changes(tracks: &[Track]) -> Vec<EnvelopeChange> {
    let mut settings = std::collections::BTreeSet::new();
    let mut values = std::collections::BTreeSet::new();
    for track in tracks {
        for (control, value) in controls(&track.events) {
            match control {
                98 if ENVELOPE_SETTINGS.contains(&value) => {
                    settings.insert(value);
                }
                6 => {
                    values.insert(value);
                }
                _ => {}
            }
        }
    }
    settings.iter().flat_map(|&s| values.iter().map(move |&v| change(s, v))).collect()
}

/// A track's controls in order (a delta time, then events, each byte below 0x80 a note and its velocity, else a
/// command and its value but for the last note's key off; bit 7 of an event's last byte: another follows at once).
fn controls(events: &[u8]) -> Vec<(u8, u8)> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut next = || {
        let b = events.get(at).copied();
        at += 1;
        b
    };
    'track: loop {
        loop {
            let Some(b) = next() else { break 'track };
            if b & 0x80 == 0 {
                break;
            }
        }
        loop {
            let Some(c) = next() else { break 'track };
            let more = if c & 0x80 == 0 {
                let Some(v) = next() else { break 'track };
                v & 0x80 != 0
            } else if c & 0x7F == 0x4A || c & 0x7F == 0x4B {
                c & 0x7F == 0x4B
            } else {
                let Some(v) = next() else { break 'track };
                match c & 0x7F {
                    0x46..=0x49 => {}
                    0x7F => break 'track,
                    control => out.push((control, v & 0x7F)),
                }
                v & 0x80 != 0
            };
            if !more {
                break;
            }
        }
    }
    out
}

impl Record for Song {
    const KIND: &'static str = "songs";
}

/// The song in a KDT file's bytes.
pub(crate) fn song(bytes: &[u8]) -> Result<Song, String> {
    let word = |at: usize| {
        bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or("the song ends early")
    };
    let tracks_from = match bytes.get(..4) {
        Some(b"KDT1") => None,
        Some(b"KDT ") => Some(80),
        _ => return Err("not a KDT song".into()),
    };
    let length = word(4)? as usize;
    let time_base = word(8)?;
    let count = word(12)? as usize;
    if count > 32 {
        return Err(format!("{count} tracks (at most 32)"));
    }
    let mut at = tracks_from.unwrap_or(16 + count * 2);
    let mut tracks = Vec::with_capacity(count);
    for t in 0..count {
        let len = bytes.get(16 + t * 2..18 + t * 2).ok_or("the song ends early")?;
        let len = u16::from_le_bytes([len[0], len[1]]) as usize;
        let events = bytes.get(at..at + len).ok_or_else(|| format!("track {t} runs past the song's end"))?;
        tracks.push(Track { events: events.to_vec() });
        at += len;
    }
    if at != length {
        return Err(format!("the song says it is {length} bytes, its tracks end at {at}"));
    }
    let envelope_changes = envelope_changes(&tracks);
    Ok(Song { time_base, tracks, envelope_changes })
}

/// The songs: each KDT file's name and its song.
pub(crate) fn songs(disc: &Disc) -> Result<Vec<(String, Song)>, String> {
    let files = crate::files::files(disc);
    let mut out = Vec::new();
    for f in files.files.iter().filter(|f| f.kind == "KDT") {
        let path = format!("{}/{}.{}", f.folder, f.name, f.kind);
        let song = song(&disc.file(&path)?).map_err(|e| format!("{path}: {e}"))?;
        out.push((f.name.clone(), song));
    }
    Ok(out)
}

pub(crate) fn convert(disc: &Disc, data: &Path) -> Result<(), String> {
    for (name, mut song) in songs(disc)? {
        write_record(data, &name, &mut song).map_err(|e| format!("song {name}'s record: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::test_disc;

    /// A track's events as the translation reads them (formats/kdt.rs `events`).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Event {
        Delta(u32),
        Note { key: u8, velocity: u8 },
        LastNoteOff,
        Channel(u8),
        Tempo(u8),
        Bend(u8),
        Program(u8),
        End,
        Control { control: u8, value: u8 },
    }

    fn events(data: &[u8]) -> Vec<Event> {
        let mut at = 0;
        let mut next = || {
            let b = data.get(at).copied();
            at += 1;
            b
        };
        let mut events = Vec::new();
        'track: loop {
            let mut delta = 0u32;
            loop {
                let Some(b) = next() else { break 'track };
                delta = delta << 7 | (b & 0x7F) as u32;
                if b & 0x80 == 0 {
                    break;
                }
            }
            events.push(Event::Delta(delta));
            loop {
                let Some(c) = next() else { break 'track };
                let (event, more) = if c & 0x80 == 0 {
                    let Some(v) = next() else { break 'track };
                    (Event::Note { key: c, velocity: v & 0x7F }, v & 0x80 != 0)
                } else if c & 0x7F == 0x4A || c & 0x7F == 0x4B {
                    (Event::LastNoteOff, c & 0x7F == 0x4B)
                } else {
                    let Some(v) = next() else { break 'track };
                    let value = v & 0x7F;
                    let event = match c & 0x7F {
                        0x46 => Event::Channel(value),
                        0x47 => Event::Tempo(value),
                        0x48 => Event::Bend(value),
                        0x49 => Event::Program(value),
                        0x7F => Event::End,
                        control => Event::Control { control, value },
                    };
                    (event, v & 0x80 != 0)
                };
                events.push(event);
                if event == Event::End {
                    break 'track;
                }
                if !more {
                    break;
                }
            }
        }
        events
    }

    #[test]
    fn songs_read_back_as_the_translation_reads_them() {
        let dir = std::env::temp_dir().join(format!("sh-songs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        convert(test_disc(), &dir).unwrap();
        let all = songs(test_disc()).unwrap();
        assert_eq!(all.len(), 40);
        for (name, song) in &all {
            let back: Song = engine::named::read_record(&dir, name).unwrap();
            assert_eq!(&back, song, "{name}");
            // Every track reads to its end.
            for (t, track) in back.tracks.iter().enumerate() {
                assert_eq!(events(&track.events).last(), Some(&Event::End), "{name} track {t}");
            }
        }

        // SND/A2.KDT, as the translation reads it: 9 tracks, 480 ticks a beat; each track's event count, its first
        // events and its end.
        let a2: Song = engine::named::read_record(&dir, "A2").unwrap();
        assert_eq!(a2.time_base, 480);
        let lengths: Vec<usize> = a2.tracks.iter().map(|t| t.events.len()).collect();
        assert_eq!(lengths, [7, 35, 99, 114, 105, 1454, 303, 888, 194]);
        let counts: Vec<usize> = a2.tracks.iter().map(|t| events(&t.events).len()).collect();
        assert_eq!(counts, [4, 17, 56, 62, 68, 968, 200, 575, 112]);
        use Event::*;
        let c = |control, value| Control { control, value };
        assert_eq!(events(&a2.tracks[0].events), [Delta(0), c(118, 16), Tempo(60), End]);
        assert_eq!(
            events(&a2.tracks[1].events)[..8],
            [Delta(0), c(10, 64), c(7, 0), c(11, 70), c(99, 16), c(98, 15), c(6, 1), c(99, 16)]
        );
        assert_eq!(
            events(&a2.tracks[2].events)[..8],
            [Delta(0), Channel(1), Program(1), c(10, 64), c(7, 0), c(11, 70), c(91, 0), Delta(185)]
        );
        assert_eq!(events(&a2.tracks[5].events)[..3], [Delta(0), Channel(4), Program(0)]);
        assert_eq!(events(&a2.tracks[5].events)[7], Delta(35));

        // No song on the disc changes a tone's envelope.
        assert!(all.iter().all(|(_, s)| s.envelope_changes.is_empty()));
        // A song that does: NRPN setting 4 (the attack) then a data entry of 100; setting 12 needs no segments.
        let events = vec![0, 0xE3, 0x90, 0xE2, 0x84, 0x86, 100];
        let changes = envelope_changes(&[Track { events }]);
        assert_eq!(changes.iter().map(|c| (c.setting, c.value)).collect::<Vec<_>>(), [(4, 100)]);
        let attack = envelope(ToneEnvelope { attack_rate: 27, ..ToneEnvelope::default() }).attack;
        assert_eq!(changes[0].segments, [ChangeSegment::from(attack)]);
        assert!(change(12, 64).segments.is_empty());
        let t = ToneEnvelope { sustain_rate: 0x7F - 0x40, sustain_exponential: true, sustain_falling: true, ..ToneEnvelope::default() };
        assert_eq!(change(9, 0x40).segments, [false, true].map(|f| ChangeSegment::from(envelope(ToneEnvelope { sustain_falling: f, ..t }).sustain)));

        // A song whose tracks do not end at its length, or another format, is refused.
        let mut bytes = test_disc().file("SND/A2.KDT").unwrap();
        assert!(song(&bytes).is_ok());
        bytes[4] ^= 1;
        assert!(song(&bytes).is_err());
        assert!(song(b"RIFF....").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
