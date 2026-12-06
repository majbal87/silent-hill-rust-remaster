// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The voice lines, streamed music and movie sound, decoded once into sound of ours (decision XA): every voice line
//! the game plays becomes the record `streams/<FOLDER-NAME>-<number>-<channel>` of the stream holding it, 16-bit PCM at
//! the stream's own rate, and `streams/voice_lines` lists the lines by the game's numbers. The movies' sound goes
//! through the same decoder (`decode`) into their own records.
//!
//! A stream file on the disc is kept as its 2336-byte sectors (extract.rs), several streams interleaved sector by
//! sector. A sector's first 8 bytes are its subheader, twice over: the stream's number, its channel, its kind (bit 2:
//! sound) and its coding (bit 0: stereo; bits 2-3: 0 for 37,800 frames a second, 1 for 18,900; bits 4-5: 0 for four-bit
//! values). A stream is the sound sectors of one number and channel, in order. A sound sector holds 18 groups of 128
//! bytes: 16 bytes of parameters, unit u's at byte 4 + u (a shift in bits 0-3, at most 12, and a filter in bits 4-5),
//! then 28 words of 4 bytes, word j holding the j-th value of the 8 units, unit u's in byte u / 2, the even units in
//! the low half. Each value v becomes (v << 12, signed) >> shift, plus the two samples before it times the filter's
//! weights / 64, rounded to the nearest; held to 16 bits. A mono group is its 8 units' 28 samples one after another; a
//! stereo group is 4 pairs, the even unit the left side's 28 samples and the odd unit the right's, each side carrying
//! on from its own samples before.
//!
//! The game's voice lines (BODYPROG, 727 entries of 12 bytes): the stream file (0 none, else its place in the main
//! program's list of 11 stream files' first sectors), 4 bytes; the sector in the file (24 bits) and the channel (8);
//! the length in the game's frames (24 bits) and the stream's number (8). The game plays a line from its sector on,
//! taking only the sectors of its number and channel, for its length.

use std::collections::BTreeMap;
use std::path::Path;

use engine::named::write_record;
use game::records::streams::{StreamRecord, VOICE_LINES, VoiceLine, VoiceLines};

use crate::Disc;
use crate::disc::{MAIN_PROGRAM, XA_SECTOR, program_file};
use crate::index::STREAM_FOLDER;

const BODYPROG: &str = "1ST/BODYPROG.BIN";

/// The voice lines' table in BODYPROG, by byte offset; its entries and their bytes.
const LINES_AT: usize = 0x8_5D34;
const LINE_COUNT: usize = 727;
const LINE_LEN: usize = 12;

/// The stream files' first sectors in the main program file, by byte offset; how many.
const STARTS_AT: usize = 0x1_1AB0;
const START_COUNT: usize = 11;

/// A sector's subheader, then its 18 groups of 128 bytes: 16 of parameters and 28 words of 4.
const SUBHEADER: usize = 8;
const GROUPS: usize = 18;
const GROUP: usize = 128;
const PARAMETERS: usize = 16;
const VALUES: usize = 28;
const UNITS: usize = 8;

/// The subheader's kind bit for sound.
const SOUND: u8 = 0x04;

/// The filters' weights / 64, for the sample before and the one before that.
const WEIGHTS: [(i32, i32); 4] = [(0, 0), (60, 0), (115, -52), (98, -55)];

/// A voice line as the game's table gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Line {
    /// The stream file's place in the list (0 none).
    file: u8,
    sector: u32,
    channel: u8,
    length: u32,
    number: u8,
}

/// The game's voice lines, by number.
fn lines(d: &Disc) -> Result<Vec<Line>, String> {
    let bytes = program_file(&d.state, BODYPROG)?;
    let table = bytes.get(LINES_AT..LINES_AT + LINE_COUNT * LINE_LEN).ok_or("BODYPROG is too short for the voice lines")?;
    Ok(table
        .chunks_exact(LINE_LEN)
        .map(|e| {
            let w = |i: usize| u32::from_le_bytes([e[i], e[i + 1], e[i + 2], e[i + 3]]);
            Line {
                file: e[0],
                sector: w(4) & 0xFF_FFFF,
                channel: (w(4) >> 24) as u8,
                length: w(8) & 0xFF_FFFF,
                number: (w(8) >> 24) as u8,
            }
        })
        .collect())
}

/// The path and first sector of each stream file of the main program's list, by its place (None where the list names
/// none).
fn stream_files(d: &Disc) -> Result<Vec<Option<(String, u32)>>, String> {
    let main = program_file(&d.state, MAIN_PROGRAM)?;
    let starts = main.get(STARTS_AT..STARTS_AT + START_COUNT * 4).ok_or("the main program is too short for the stream files")?;
    starts
        .chunks_exact(4)
        .map(|w| {
            let sector = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
            if sector == 0 {
                return Ok(None);
            }
            let entry = d.state.table.iter().find(|e| e.folder == STREAM_FOLDER && e.sector == sector);
            entry.map(|e| Some((e.path(), sector))).ok_or_else(|| format!("no stream file starts at sector {sector}"))
        })
        .collect()
}

/// A stream's record name: `FOLDER-NAME-<number>-<channel>`.
fn record_name(path: &str, number: u8, channel: u8) -> String {
    format!("{}-{number}-{channel}", path.replace('/', "-"))
}

/// Whether sector `s` is sound of stream `number`, channel `channel`.
fn is_sound_of(s: &[u8], number: u8, channel: u8) -> bool {
    s[0] == number && s[1] == channel && s[2] & SOUND != 0
}

/// Stream `number`, channel `channel` of a stream file's sectors, decoded.
pub(crate) fn decode(sectors: &[u8], number: u8, channel: u8) -> Result<StreamRecord, String> {
    let mut out = StreamRecord::default();
    let mut coding = None;
    let mut before = [(0i32, 0i32); 2];
    for s in sectors.chunks_exact(XA_SECTOR).filter(|s| is_sound_of(s, number, channel)) {
        match coding {
            None => {
                out.rate = match s[3] >> 2 & 3 {
                    0 => 37_800,
                    1 => 18_900,
                    r => return Err(format!("stream {number} channel {channel}: rate code {r}")),
                };
                if s[3] >> 4 & 3 != 0 {
                    return Err(format!("stream {number} channel {channel}: eight-bit values (coding {:#04x})", s[3]));
                }
                out.stereo = s[3] & 1 != 0;
                coding = Some(s[3]);
            }
            Some(c) if c != s[3] => {
                return Err(format!("stream {number} channel {channel}: coding {:#04x} after {c:#04x}", s[3]));
            }
            Some(_) => {}
        }
        for group in s[SUBHEADER..SUBHEADER + GROUPS * GROUP].chunks_exact(GROUP) {
            if out.stereo {
                for pair in 0..UNITS / 2 {
                    let left = unit(group, pair * 2, &mut before[0])?;
                    let right = unit(group, pair * 2 + 1, &mut before[1])?;
                    out.pcm.extend(left.iter().zip(&right).flat_map(|(l, r)| [*l, *r]));
                }
            } else {
                for u in 0..UNITS {
                    out.pcm.extend(unit(group, u, &mut before[0])?);
                }
            }
        }
    }
    if coding.is_none() {
        return Err(format!("no sound of stream {number} channel {channel}"));
    }
    Ok(out)
}

/// Unit `u`'s 28 samples of a group, carrying on from `before` (the sample before and the one before that).
fn unit(group: &[u8], u: usize, before: &mut (i32, i32)) -> Result<[i16; VALUES], String> {
    let parameter = group[4 + u];
    let shift = parameter & 0xF;
    if shift > 12 {
        return Err(format!("a shift of {shift}"));
    }
    let (w_old, w_older) = WEIGHTS[(parameter >> 4 & 3) as usize];
    let mut out = [0i16; VALUES];
    for (j, sample) in out.iter_mut().enumerate() {
        let byte = group[PARAMETERS + 4 * j + u / 2];
        let v = byte >> (4 * (u & 1)) & 0xF;
        let s = ((((v as u16) << 12) as i16 as i32) >> shift) + ((before.0 * w_old + before.1 * w_older + 32) >> 6);
        let s = s.clamp(-32_768, 32_767);
        *before = (s, before.0);
        *sample = s as i16;
    }
    Ok(out)
}

/// The frames of stream `number`, channel `channel` in a file's sectors before sector `sector` (a stereo sector holds
/// half the frames of a mono one).
fn frames_before(sectors: &[u8], sector: usize, number: u8, channel: u8, stereo: bool) -> u32 {
    let per_sector = (GROUPS * UNITS * VALUES / if stereo { 2 } else { 1 }) as u32;
    let count = sectors.chunks_exact(XA_SECTOR).take(sector).filter(|s| is_sound_of(s, number, channel)).count();
    count as u32 * per_sector
}

/// Each voice line's table entry and its stream file's path (None for a line the game has none of), checked: the
/// line's own sector is sound of its stream.
fn plan(d: &Disc) -> Result<Vec<(Line, Option<String>)>, String> {
    let files = stream_files(d)?;
    lines(d)?
        .into_iter()
        .enumerate()
        .map(|(n, line)| {
            if line.file == 0 {
                return Ok((line, None));
            }
            let path = files.get(line.file as usize).cloned().flatten().map(|(path, _)| path);
            let path = path.ok_or_else(|| format!("voice line {n}: no stream file {}", line.file))?;
            Ok((line, Some(path)))
        })
        .collect()
}

/// Voice line `line`'s stream decoded from its file's sectors, and its entry in the lines' table.
fn line_stream(path: &str, sectors: &[u8], line: Line) -> Result<(StreamRecord, VoiceLine), String> {
    let at = line.sector as usize * XA_SECTOR;
    let own = sectors.get(at..at + XA_SECTOR).ok_or_else(|| format!("{path}: no sector {}", line.sector))?;
    if !is_sound_of(own, line.number, line.channel) {
        return Err(format!("{path}: sector {} is not sound of stream {} channel {}", line.sector, line.number, line.channel));
    }
    let stream = decode(sectors, line.number, line.channel).map_err(|e| format!("{path}: {e}"))?;
    let from = frames_before(sectors, line.sector as usize, line.number, line.channel, stream.stereo);
    let entry = VoiceLine { stream: record_name(path, line.number, line.channel), from, length: line.length };
    Ok((stream, entry))
}

pub(crate) fn convert(d: &Disc, data: &Path) -> Result<(), String> {
    let plan = plan(d)?;
    let mut table = VoiceLines { lines: vec![VoiceLine::default(); plan.len()] };
    // Each stream file read once, its lines' streams written as they come.
    let mut by_file: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (n, (_, path)) in plan.iter().enumerate() {
        if let Some(p) = path {
            by_file.entry(p.as_str()).or_default().push(n);
        }
    }
    for (path, numbers) in by_file {
        let sectors = d.file(path)?;
        for n in numbers {
            let (mut stream, entry) = line_stream(path, &sectors, plan[n].0)?;
            if !table.lines.iter().any(|l| l.stream == entry.stream) {
                write_record(data, &entry.stream, &mut stream).map_err(|e| format!("streams/{}: {e}", entry.stream))?;
            }
            table.lines[n] = entry;
        }
    }
    write_record(data, VOICE_LINES, &mut table).map_err(|e| format!("streams/{VOICE_LINES}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::test_disc;

    /// A sector worked by hand: unit 0 shift 12 filter 0 values 1, -1, 7, -8; unit 1 shift 0 filter 1 value 1 then 0s.
    fn worked_sector(coding: u8) -> Vec<u8> {
        let mut s = vec![0u8; XA_SECTOR];
        s[..4].copy_from_slice(&[3, 2, 0x64, coding]);
        s[4..8].copy_from_slice(&[3, 2, 0x64, coding]);
        let g = SUBHEADER;
        s[g + 4] = 0x0C;
        s[g + 5] = 0x10;
        // Word j's byte 0: unit 0 in the low half, unit 1 in the high.
        for (j, b) in [0x11u8, 0x0F, 0x07, 0x08].into_iter().enumerate() {
            s[g + PARAMETERS + 4 * j] = b;
        }
        s
    }

    #[test]
    fn worked_samples() {
        // Mono: unit 0's samples, then unit 1's from unit 0's last two (0, 0): 4096; 3840 = 4096 * 60 / 64; 3600.
        let mono = decode(&worked_sector(0x00), 3, 2).unwrap();
        assert_eq!((mono.rate, mono.stereo, mono.pcm.len()), (37_800, false, 18 * 8 * 28));
        assert_eq!(&mono.pcm[..5], &[1, -1, 7, -8, 0]);
        assert_eq!(&mono.pcm[28..31], &[4096, 3840, 3600]);
        assert!(mono.pcm[56..].iter().all(|&v| v == 0));
        // Stereo at 18,900: unit 0 the left side, unit 1 the right, each from its own samples before.
        let stereo = decode(&worked_sector(0x05), 3, 2).unwrap();
        assert_eq!((stereo.rate, stereo.stereo, stereo.frames()), (18_900, true, 18 * 4 * 28));
        assert_eq!(&stereo.pcm[..8], &[1, 4096, -1, 3840, 7, 3600, -8, 3375]);
        // Another stream's sector is not read; a shift past 12 and eight-bit values are refused.
        let mut two = worked_sector(0x00);
        let mut other = worked_sector(0x00);
        other[1] = 5;
        two.extend(&other);
        assert_eq!(decode(&two, 3, 2).unwrap(), mono);
        assert_eq!(frames_before(&two, 1, 3, 5, false), 0);
        assert_eq!(frames_before(&two, 1, 3, 2, false), 4032);
        assert!(decode(&two, 3, 7).is_err());
        let mut bad = worked_sector(0x00);
        bad[SUBHEADER + 4] = 0x0D;
        assert!(decode(&bad, 3, 2).is_err());
        assert!(decode(&worked_sector(0x10), 3, 2).is_err());
    }

    /// Every voice line the game has names a stream file, and its own sector is sound of its stream; the alley's
    /// voice line (map message 27's, line 30) converts: stereo at 37,800, from the stream's first frame, the sectors of
    /// its stream and channel in that file decoded, sound and not noise.
    #[test]
    fn alley_line() {
        let d = test_disc();
        let plan = plan(d).unwrap();
        assert_eq!(plan.len(), LINE_COUNT);
        assert_eq!(plan.iter().filter(|(_, p)| p.is_some()).count(), 726);
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (n, (line, path)) in plan.iter().enumerate() {
            if let Some(p) = path {
                let sectors = files.entry(p.clone()).or_insert_with(|| d.file(p).unwrap());
                let at = line.sector as usize * XA_SECTOR;
                assert!(is_sound_of(&sectors[at..], line.number, line.channel), "voice line {n}");
            }
        }
        let (line, path) = plan[30].clone();
        let path = path.unwrap();
        assert_eq!(path, "XA/05_02152");
        assert_eq!(line, Line { file: 1, sector: 1457, channel: 1, length: 97, number: 4 });
        let sectors = &files[&path];
        let (stream, entry) = line_stream(&path, sectors, line).unwrap();
        assert_eq!(entry, VoiceLine { stream: "XA-05_02152-4-1".into(), from: 0, length: 97 });
        assert_eq!((stream.rate, stream.stereo), (37_800, true));
        let count = sectors.chunks_exact(XA_SECTOR).filter(|s| is_sound_of(s, 4, 1)).count();
        assert_eq!(stream.frames(), count * 2016);
        // The table's length is the sound's in the game's frames (60 a second), the last part frame counted whole.
        assert_eq!(stream.frames() * 60 / 37_800 + 1, 97);
        // Sound, not noise: loud somewhere and never held at the 16-bit ends; on each side the steps between neighbouring
        // samples add up to well under the samples' own size (noise's would be about 1.4 times it).
        assert!(stream.pcm.iter().any(|v| v.unsigned_abs() > 4096));
        assert!(stream.pcm.iter().all(|&v| v > i16::MIN && v < i16::MAX));
        for side in 0..2 {
            let s: Vec<i64> = stream.pcm.iter().skip(side).step_by(2).map(|&v| v as i64).collect();
            let steps: i64 = s.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
            let size: i64 = s.iter().map(|v| v.abs()).sum();
            assert!(steps * 4 < size * 3, "side {side}: steps {steps}, size {size}");
        }
        // Written and read back.
        let data = std::env::temp_dir().join(format!("sh-convert-xa-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut copy = stream.clone();
        write_record(&data, &entry.stream, &mut copy).unwrap();
        assert_eq!(game::records::streams::Streams::stream(&data, &entry.stream).unwrap(), stream);
        let _ = std::fs::remove_dir_all(&data);
    }
}
