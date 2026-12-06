// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Converts the sound banks (U2): every bank file on the disc (type VAB) into a record `banks/<FOLDER-NAME>`, its
//! samples decoded once into 16-bit PCM with their loop start, and each tone's envelope turned into our segments.
//!
//! The bank file, Sony's format as the disc stores it (a fact of the file), little-endian:
//!
//! ```text
//! 0      "pBAV", a version, an id, the file's length (header and samples), 2 bytes, the program count (u16),
//!        the tone count (u16), the sample count (u16), the bank's volume and pan (u8 each), 2 attribute bytes, 4 bytes
//! 32     128 program slots of 16 bytes: tones (u8), volume, priority, mode, pan, 1 byte, attribute (i16), 8 bytes
//! 2080   16 tone slots of 32 bytes for each program that has tones, in program order: priority, mode, volume, pan,
//!        centre note, fine tune, lowest note, highest note (u8 each), 4 bytes, bend down, bend up (u8), 2 bytes, the
//!        envelope's two words (u16 each), the program (i16), the sample (i16, 1 the first, 0 none), 8 bytes
//! then   256 sample lengths (u16, in 8-byte units; the first unused and 0), the samples after them, one after another
//! ```
//!
//! The header's length is 2,592 + 512 per program with tones. The game finds a program's tones after those of the
//! programs before it that have any, and plays tones 0 to its tone count - 1 of them. Many banks have more program
//! slots saying they have tones than the header's count (left filled by the bank's tool, after the real ones): those
//! have no tone block, and their record has no tones. No bank on the disc has an empty program before one with tones
//! (`disc_banks`), so each program's tones are found by its number.
//!
//! A sample is 16-byte blocks: a byte of shift (bits 0-3) and filter (bits 4-6), a byte of flags (bit 0 the end, bit 1
//! repeat from the loop start at the end, bit 2 the loop start is here), then 28 four-bit values, low half first.
//! Each value v becomes (v << 12, signed) >> shift, plus the two samples before it times the filter's weights / 64
//! (each rounded down), held to 16 bits; filters past 4 weigh nothing; a shift past 12 keeps only each value's top
//! bit, shifted by 8. The sample ends at its first block with the end flag (or its last block); it loops when that
//! block also repeats, from the last block before it with the loop start (the start when none); when it does not, the
//! last 9 values of that block are never heard in the original and are left out (`NEVER_HEARD`). The samples before a
//! loop carry on into it, so a loop's later passes may differ from its first by the last bits; the sound line judges
//! that (the design's unknown 5).

use std::path::Path;

use engine::mixer::{Curve, Envelope, RATE, Segment};
#[cfg(test)]
use engine::mixer::Pcm;
use engine::named::{Field, Named, Record, Visitor, write_record};

use crate::Disc;
use crate::envelopes::{ToneEnvelope, envelope};

const MAGIC: &[u8; 4] = b"pBAV";
const PROGRAMS_AT: usize = 32;
const PROGRAM_SLOTS: usize = 128;
const PROGRAM_LEN: usize = 16;
const TONES_AT: usize = PROGRAMS_AT + PROGRAM_SLOTS * PROGRAM_LEN;
const TONE_SLOTS: usize = 16;
const TONE_LEN: usize = 32;
const SAMPLE_LENGTHS: usize = 256;
const SAMPLE_UNIT: usize = 8;
const BLOCK: usize = 16;
const PER_BLOCK: usize = 28;

/// The filters' weights / 64, for the sample before and the one before that.
const WEIGHTS: [(i32, i32); 5] = [(0, 0), (60, 0), (115, -52), (98, -55), (122, -60)];

/// A one-shot sample's end: the original stops it while the last values of its end block are still unheard, so they
/// are not kept. It reads a sound 10 values ahead of where it plays (11 or more before it reads on), what it plays
/// centred one value past its reading point, and it stops the sound when its reading moves past the end block: of
/// the end block's 28 values the last 9 are never played (the sound line's L3, decision AL).
const NEVER_HEARD: usize = 9;

const END: u8 = 1;
const REPEAT: u8 = 2;
const LOOP_START: u8 = 4;

/// A bank record.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Bank {
    pub(crate) volume: u8,
    pub(crate) pan: u8,
    /// By program number, up to the last with tones.
    pub(crate) programs: Vec<Program>,
    /// By the tones' sample number - 1.
    pub(crate) samples: Vec<Sample>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Program {
    pub(crate) volume: u8,
    pub(crate) priority: u8,
    pub(crate) mode: u8,
    pub(crate) pan: u8,
    pub(crate) attribute: i16,
    /// The tones the game plays for it.
    pub(crate) tones: Vec<Tone>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Tone {
    pub(crate) priority: u8,
    /// Bit 2: reverb.
    pub(crate) mode: u8,
    pub(crate) volume: u8,
    pub(crate) pan: u8,
    pub(crate) centre: u8,
    pub(crate) fine: u8,
    pub(crate) lowest: u8,
    pub(crate) highest: u8,
    pub(crate) bend_down: u8,
    pub(crate) bend_up: u8,
    /// 1 the first sample, 0 none.
    pub(crate) sample: u16,
    /// Our envelope for the tone (its sustain the one of `sustain` going its way).
    pub(crate) envelope: EnvelopeRecord,
    /// Its sustain both ways at its sustain speed and the way it goes, for a song's data entry that turns it.
    pub(crate) sustain: SustainWays,
}

/// A tone's sustain going up and going down, and whether it goes down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SustainWays {
    pub(crate) rising: SegmentRecord,
    pub(crate) falling: SegmentRecord,
    pub(crate) goes_down: bool,
}

impl SustainWays {
    /// The sustain of the tone with envelope values `values`, both ways.
    fn of(values: ToneEnvelope) -> SustainWays {
        let way = |falling| SegmentRecord::from(envelope(ToneEnvelope { sustain_falling: falling, ..values }).sustain);
        SustainWays { rising: way(false), falling: way(true), goes_down: values.sustain_falling }
    }
}

/// Our envelope's segments, as a record keeps them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct EnvelopeRecord {
    pub(crate) attack: SegmentRecord,
    pub(crate) decay: SegmentRecord,
    pub(crate) sustain: SegmentRecord,
    pub(crate) release: SegmentRecord,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SegmentRecord {
    pub(crate) exponential: bool,
    pub(crate) rising: bool,
    /// Seconds for the whole range; infinite never moves.
    pub(crate) time: f32,
    pub(crate) to_level: f32,
    /// A falling exponential's floor below silence (engine::mixer's envelope).
    pub(crate) floor: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sample {
    /// 16-bit PCM at the output's rate.
    pub(crate) pcm: Vec<i16>,
    pub(crate) rate: u32,
    pub(crate) looped: bool,
    /// Where it loops back to, when it loops.
    pub(crate) loop_start: u32,
}

impl Named for Bank {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.volume.visit_field("volume", v);
        self.pan.visit_field("pan", v);
        self.programs.visit_field("programs", v);
        self.samples.visit_field("samples", v);
    }
}

impl Record for Bank {
    const KIND: &'static str = "banks";
}

impl Named for Program {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.volume.visit_field("volume", v);
        self.priority.visit_field("priority", v);
        self.mode.visit_field("mode", v);
        self.pan.visit_field("pan", v);
        self.attribute.visit_field("attribute", v);
        self.tones.visit_field("tones", v);
    }
}

impl Named for Tone {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.priority.visit_field("priority", v);
        self.mode.visit_field("mode", v);
        self.volume.visit_field("volume", v);
        self.pan.visit_field("pan", v);
        self.centre.visit_field("centre", v);
        self.fine.visit_field("fine", v);
        self.lowest.visit_field("lowest", v);
        self.highest.visit_field("highest", v);
        self.bend_down.visit_field("bend_down", v);
        self.bend_up.visit_field("bend_up", v);
        self.sample.visit_field("sample", v);
        self.envelope.visit_field("envelope", v);
        self.sustain.visit_field("sustain", v);
    }
}

impl Named for SustainWays {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.rising.visit_field("rising", v);
        self.falling.visit_field("falling", v);
        self.goes_down.visit_field("goes_down", v);
    }
}

impl Named for EnvelopeRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.attack.visit_field("attack", v);
        self.decay.visit_field("decay", v);
        self.sustain.visit_field("sustain", v);
        self.release.visit_field("release", v);
    }
}

impl Named for SegmentRecord {
    fn visit(&mut self, v: &mut dyn Visitor) {
        self.exponential.visit_field("exponential", v);
        self.rising.visit_field("rising", v);
        self.time.visit_field("time", v);
        self.to_level.visit_field("to_level", v);
        self.floor.visit_field("floor", v);
    }
}

impl Named for Sample {
    fn visit(&mut self, v: &mut dyn Visitor) {
        let mut bytes: Vec<u8> = self.pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        bytes.visit_field("pcm", v);
        self.pcm = bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        self.rate.visit_field("rate", v);
        self.looped.visit_field("looped", v);
        self.loop_start.visit_field("loop_start", v);
    }
}

impl SegmentRecord {
    fn from(s: Segment) -> SegmentRecord {
        SegmentRecord {
            exponential: s.curve == Curve::Exponential,
            rising: s.rising,
            time: s.time,
            to_level: s.to_level,
            floor: s.floor,
        }
    }
}

impl EnvelopeRecord {
    fn from(e: Envelope) -> EnvelopeRecord {
        EnvelopeRecord {
            attack: SegmentRecord::from(e.attack),
            decay: SegmentRecord::from(e.decay),
            sustain: SegmentRecord::from(e.sustain),
            release: SegmentRecord::from(e.release),
        }
    }
}

impl Sample {
    /// The sound for the mixer.
    #[cfg(test)]
    fn pcm(&self) -> Pcm {
        Pcm { samples: self.pcm.clone(), rate: self.rate, loop_start: self.looped.then_some(self.loop_start as usize) }
    }
}

/// A sample's blocks decoded once.
pub(crate) fn decode(bytes: &[u8]) -> Sample {
    let (mut old, mut older) = (0i32, 0i32);
    let mut pcm = Vec::with_capacity(bytes.len() / BLOCK * PER_BLOCK);
    let mut loop_at = None;
    let mut looped = false;
    for (n, block) in bytes.chunks_exact(BLOCK).enumerate() {
        let (mut shift, filter, flags) = (block[0] & 0xF, (block[0] >> 4 & 0xF) as usize, block[1]);
        if flags & LOOP_START != 0 {
            loop_at = Some(n * PER_BLOCK);
        }
        let mut top_only = false;
        if shift > 12 {
            shift = 8;
            top_only = true;
        }
        let (w_old, w_older) = WEIGHTS.get(filter).copied().unwrap_or((0, 0));
        for &byte in &block[2..] {
            for half in [byte & 0xF, byte >> 4] {
                let half = if top_only { half & 8 } else { half };
                let mut s = (((half as u16) << 12) as i16 as i32) >> shift;
                s += (older * w_older) >> 6;
                s += (old * w_old) >> 6;
                let s = s.clamp(-32768, 32767);
                pcm.push(s as i16);
                older = old;
                old = s;
            }
        }
        if flags & END != 0 {
            looped = flags & REPEAT != 0;
            if !looped {
                pcm.truncate(pcm.len() - NEVER_HEARD);
            }
            break;
        }
    }
    Sample { pcm, rate: RATE, looped, loop_start: if looped { loop_at.unwrap_or(0) as u32 } else { 0 } }
}

/// A bank file's record.
pub(crate) fn from_file(bytes: &[u8]) -> Result<Bank, String> {
    let u8_at = |a: usize| bytes.get(a).copied().ok_or_else(|| format!("the bank ends before byte {a}"));
    let u16_at = |a: usize| Ok::<_, String>(u16::from_le_bytes([u8_at(a)?, u8_at(a + 1)?]));
    let u32_at = |a: usize| Ok::<_, String>(u16_at(a)? as u32 | (u16_at(a + 2)? as u32) << 16);
    if bytes.get(..4) != Some(MAGIC) {
        return Err("not a sound bank".into());
    }
    let length = u32_at(12)? as usize;
    let with_tones = u16_at(18)? as usize;
    let sample_count = u16_at(22)? as usize;
    if sample_count >= SAMPLE_LENGTHS {
        return Err(format!("{sample_count} samples"));
    }
    let lengths_at = TONES_AT + with_tones * TONE_SLOTS * TONE_LEN;
    if u16_at(lengths_at)? != 0 {
        return Err("the first sample length is not 0".into());
    }
    let mut at = lengths_at + SAMPLE_LENGTHS * 2;
    let mut samples = Vec::with_capacity(sample_count);
    for i in 0..sample_count {
        let len = u16_at(lengths_at + 2 + i * 2)? as usize * SAMPLE_UNIT;
        let Some(data) = bytes.get(at..at + len) else {
            return Err(format!("sample {} runs past the file", i + 1));
        };
        samples.push(decode(data));
        at += len;
    }
    if at != length {
        return Err(format!("the bank says it is {length} bytes, its parts make {at}"));
    }

    let tone = |slot: usize| -> Result<Tone, String> {
        let a = TONES_AT + slot * TONE_LEN;
        let values = ToneEnvelope::from_words(u16_at(a + 16)?, u16_at(a + 18)?);
        let sample = u16_at(a + 22)?;
        if sample as usize > sample_count {
            return Err(format!("a tone plays sample {sample} of {sample_count}"));
        }
        Ok(Tone {
            priority: u8_at(a)?,
            mode: u8_at(a + 1)?,
            volume: u8_at(a + 2)?,
            pan: u8_at(a + 3)?,
            centre: u8_at(a + 4)?,
            fine: u8_at(a + 5)?,
            lowest: u8_at(a + 6)?,
            highest: u8_at(a + 7)?,
            bend_down: u8_at(a + 12)?,
            bend_up: u8_at(a + 13)?,
            sample,
            envelope: EnvelopeRecord::from(envelope(values)),
            sustain: SustainWays::of(values),
        })
    };

    let mut programs = Vec::new();
    let mut before = 0;
    for p in 0..PROGRAM_SLOTS {
        let a = PROGRAMS_AT + p * PROGRAM_LEN;
        let count = u8_at(a)? as usize;
        let mut tones = Vec::with_capacity(count);
        // A program past the bank's tone blocks is a slot the bank's tool left filled: no tones are kept for it.
        if count != 0 && before < with_tones {
            if count > TONE_SLOTS {
                return Err(format!("program {p} has {count} tones"));
            }
            for t in 0..count {
                tones.push(tone(before * TONE_SLOTS + t)?);
            }
            before += 1;
        }
        programs.push(Program {
            volume: u8_at(a + 1)?,
            priority: u8_at(a + 2)?,
            mode: u8_at(a + 3)?,
            pan: u8_at(a + 4)?,
            attribute: u16_at(a + 6)? as i16,
            tones,
        });
    }
    if before != with_tones {
        return Err(format!("{before} programs have tones, the bank holds tones for {with_tones}"));
    }
    let last = programs.iter().rposition(|p| !p.tones.is_empty()).map_or(0, |p| p + 1);
    programs.truncate(last);
    Ok(Bank { volume: u8_at(24)?, pan: u8_at(25)?, programs, samples })
}

/// The bank files on the disc.
pub(crate) fn bank_files(disc: &Disc) -> Vec<String> {
    disc.files().into_iter().filter(|f| f.ends_with(".VAB")).collect()
}

/// A bank record's name: `FOLDER-NAME` from `FOLDER/NAME.VAB`.
pub(crate) fn record_name(path: &str) -> String {
    path.split_once('.').map_or(path, |(b, _)| b).replace('/', "-")
}

pub(crate) fn convert(disc: &Disc, data: &Path) -> Result<(), String> {
    for path in bank_files(disc) {
        let mut bank = from_file(&disc.file(&path)?).map_err(|e| format!("{path}: {e}"))?;
        let name = record_name(&path);
        write_record(data, &name, &mut bank).map_err(|e| format!("banks/{name}: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::test_disc;
    use engine::named::read_record;

    /// Two blocks worked by hand: filter 0 shift 12 values 1, -1, 7, -8; then filter 1 shift 0, the end with repeat,
    /// the loop starting at the second block.
    #[test]
    fn worked_samples() {
        let mut bytes = vec![0u8; 32];
        bytes[0] = 12;
        bytes[2] = 0xF1; // 1, then -1
        bytes[3] = 0x87; // 7, then -8
        bytes[16] = 0x10;
        bytes[17] = END | REPEAT | LOOP_START;
        bytes[18] = 0x01; // 1 << 12, then 0
        let s = decode(&bytes);
        assert_eq!(s.pcm.len(), 56);
        assert_eq!(&s.pcm[..5], &[1, -1, 7, -8, 0]);
        assert_eq!(s.pcm[27], 0);
        // 4096 + 0 * 60 / 64; then 0 + 4096 * 60 / 64 = 3840; then 3840 * 60 / 64 = 3600.
        assert_eq!(&s.pcm[28..31], &[4096, 3840, 3600]);
        assert!(s.looped && s.loop_start == 28 && s.rate == RATE);
        assert_eq!(s.pcm().loop_start, Some(28));
        // The end without repeat: no loop; nothing read past the end; the end block's last 9 values never heard.
        bytes[17] = END;
        bytes[1] = END;
        let s = decode(&bytes);
        assert!(!s.looped && s.pcm.len() == 28 - NEVER_HEARD);
        assert_eq!(&s.pcm[..5], &[1, -1, 7, -8, 0]);
        // A one-shot of two blocks keeps the first whole and the end block's first 19 values.
        bytes[1] = 0;
        let s = decode(&bytes);
        assert!(!s.looped && s.pcm.len() == 56 - NEVER_HEARD);
        assert_eq!(&s.pcm[28..31], &[4096, 3840, 3600]);
    }

    /// Every bank on the disc converts, and its record reads back the same; each tone's sustain is its own going its
    /// way; each program's tones are its own.
    #[test]
    fn disc_banks() {
        let disc = test_disc();
        let files = bank_files(disc);
        assert!(!files.is_empty());
        let data = std::env::temp_dir().join(format!("sh-convert-banks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let (mut tones, mut samples) = (0, 0);
        for path in &files {
            let mut bank = from_file(&disc.file(path).unwrap()).unwrap_or_else(|e| panic!("{path}: {e}"));
            for p in &bank.programs {
                for t in &p.tones {
                    let s = &t.sustain;
                    assert_eq!(t.envelope.sustain, if s.goes_down { s.falling } else { s.rising });
                    tones += 1;
                }
            }
            // Every program kept has tones (none empty before one that has), so the tone block the game plays for a
            // program by its number is the program's own.
            assert!(bank.programs.iter().all(|p| !p.tones.is_empty()), "{path}: an empty program before one with tones");
            samples += bank.samples.len();
            let name = record_name(path);
            write_record(&data, &name, &mut bank).unwrap();
            assert_eq!(read_record::<Bank>(&data, &name).unwrap(), bank);
        }
        assert!(tones > 0 && samples > 0);
        let _ = std::fs::remove_dir_all(&data);
    }
}
