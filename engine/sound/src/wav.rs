// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! WAV files: our offline renders written out, and recordings read in for the comparison. 16-bit and 32-bit
//! floating-point sound, any rate and number of channels.

use std::path::Path;

/// A recording: its samples (each channel's in turn, as floats, 1 full) at `rate`.
#[derive(Clone, Debug, PartialEq)]
pub struct Wav {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

impl Wav {
    pub fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels.max(1))
    }

    /// One channel's samples.
    pub fn channel(&self, n: usize) -> Vec<f32> {
        self.samples.iter().skip(n).step_by(usize::from(self.channels)).copied().collect()
    }

    /// The channels mixed to one.
    pub fn mono(&self) -> Vec<f32> {
        let c = usize::from(self.channels.max(1));
        self.samples.chunks_exact(c).map(|f| f.iter().sum::<f32>() / c as f32).collect()
    }

    /// As a file's bytes: 32-bit floating point.
    pub fn to_bytes(&self) -> Vec<u8> {
        let data = self.samples.len() * 4;
        let mut b = Vec::with_capacity(44 + data);
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&((36 + data) as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&3u16.to_le_bytes());
        b.extend_from_slice(&self.channels.to_le_bytes());
        b.extend_from_slice(&self.rate.to_le_bytes());
        b.extend_from_slice(&(self.rate * u32::from(self.channels) * 4).to_le_bytes());
        b.extend_from_slice(&(self.channels * 4).to_le_bytes());
        b.extend_from_slice(&32u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data as u32).to_le_bytes());
        for s in &self.samples {
            b.extend_from_slice(&s.to_le_bytes());
        }
        b
    }

    /// As a file's bytes: 16-bit, each sample rounded and held to 16 bits.
    pub fn to_bytes_16(&self) -> Vec<u8> {
        let data = self.samples.len() * 2;
        let mut b = Vec::with_capacity(44 + data);
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&((36 + data) as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&self.channels.to_le_bytes());
        b.extend_from_slice(&self.rate.to_le_bytes());
        b.extend_from_slice(&(self.rate * u32::from(self.channels) * 2).to_le_bytes());
        b.extend_from_slice(&(self.channels * 2).to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data as u32).to_le_bytes());
        for s in &self.samples {
            let v = (s * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16;
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    }

    /// A file's bytes read: 16-bit or 32-bit floating point (plain or extensible).
    pub fn from_bytes(b: &[u8]) -> Result<Wav, String> {
        if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
            return Err("not a WAV file".into());
        }
        let u16_at = |at: usize| u16::from_le_bytes([b[at], b[at + 1]]);
        let u32_at = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        let (mut format, mut channels, mut rate, mut bits) = (None, 0u16, 0u32, 0u16);
        let mut at = 12;
        while at + 8 <= b.len() {
            let (id, len) = (&b[at..at + 4], u32_at(at + 4) as usize);
            let body = at + 8;
            let end = (body + len).min(b.len());
            if id == b"fmt " && len >= 16 {
                let mut tag = u16_at(body);
                channels = u16_at(body + 2);
                rate = u32_at(body + 4);
                bits = u16_at(body + 14);
                if tag == 0xFFFE && len >= 26 {
                    tag = u16_at(body + 24);
                }
                format = Some(tag);
            } else if id == b"data" {
                let data = &b[body..end];
                let samples = match (format, bits) {
                    (Some(1), 16) => data.chunks_exact(2).map(|s| f32::from(i16::from_le_bytes([s[0], s[1]])) / 32_768.0).collect(),
                    (Some(3), 32) => data.chunks_exact(4).map(|s| f32::from_le_bytes([s[0], s[1], s[2], s[3]])).collect(),
                    _ => return Err(format!("a WAV of format {format:?}, {bits} bits")),
                };
                if channels == 0 || rate == 0 {
                    return Err("a WAV with no channels or rate".into());
                }
                return Ok(Wav { rate, channels, samples });
            }
            at = body + len + (len & 1);
        }
        Err("a WAV with no sound".into())
    }

    pub fn read(path: &Path) -> Result<Wav, String> {
        Wav::from_bytes(&std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?)
    }

    /// Written as 32-bit floating point.
    pub fn write(&self, path: &Path) -> Result<(), String> {
        std::fs::write(path, self.to_bytes()).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::within;

    #[test]
    fn round_trips() {
        within(10, || {
            let w = Wav { rate: 48_000, channels: 2, samples: vec![0.0, 0.5, -0.25, 1.0, -1.0, 0.125] };
            assert_eq!(Wav::from_bytes(&w.to_bytes()).unwrap(), w);
            let back = Wav::from_bytes(&w.to_bytes_16()).unwrap();
            assert_eq!((back.rate, back.channels), (48_000, 2));
            for (a, b) in w.samples.iter().zip(&back.samples) {
                assert!((a - b).abs() <= 1.0 / 32_768.0);
            }
            assert_eq!(w.channel(1), vec![0.5, 1.0, 0.125]);
            assert_eq!(w.mono(), vec![0.25, 0.375, -0.4375]);
            assert!(Wav::from_bytes(b"nothing").is_err());
        });
    }
}
