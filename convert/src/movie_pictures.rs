// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The movies' pictures decoded into RGB frames of ours (decision MOVIE-DATA), by our own decoder of the frames'
//! format (a fact of the file).
//!
//! A frame's data: 8 bytes of header (a count, the word 0x3800, the quantiser scale, the format version, 2, each 16
//! bits), then a bit stream read as 16-bit little-endian words, each word's bits from the top. The picture is made of
//! 16x16 macroblocks, column by column (top to bottom, then the next column to the right); each is six 8x8 blocks of
//! coefficients: the red and blue colour differences over the whole macroblock (halved each way), then the brightness
//! of its top left, top right, bottom left and bottom right quarters. A block: its first coefficient as 10 signed
//! bits, then (run, level) pairs in the zig-zag order by the MPEG-1 coefficient code (`CODES`), or an escape (000001)
//! with a 6-bit run and a 10-bit signed level, up to the end code (10). A coefficient at zig-zag place k is level x
//! the matrix's value at k x the scale / 8 (the first: its value x the matrix's first value, 2); the block is the
//! inverse 8x8 DCT of them; brightness + 128 and the colour differences give red, green and blue.

use std::sync::OnceLock;

/// The header's second word, and the format version this decoder reads.
const MAGIC: u16 = 0x3800;
const VERSION: u16 = 2;

/// The coefficients' matrix, in the picture's order (row by row), the first the first coefficient's.
const MATRIX: [i32; 64] = [
    2, 16, 19, 22, 26, 27, 29, 34, //
    16, 16, 22, 24, 27, 29, 34, 37, //
    19, 22, 26, 27, 29, 34, 34, 38, //
    22, 22, 26, 27, 29, 34, 37, 40, //
    22, 26, 27, 29, 32, 35, 40, 48, //
    26, 27, 29, 32, 35, 40, 48, 58, //
    26, 27, 29, 34, 38, 46, 56, 69, //
    27, 29, 35, 38, 46, 56, 69, 83,
];

/// Zig-zag place k's place in the block, row by row.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54,
    47, 55, 62, 63,
];

/// The MPEG-1 coefficient codes, run by run: for each run, its levels' codes from level 1 up, as (code, bits), the
/// sign bit after each (1: negative).
const CODES: [&[(u16, u8)]; 32] = [
    &[
        (0x3, 2), (0x4, 4), (0x5, 5), (0x6, 7), (0x26, 8), (0x21, 8), (0xA, 10), (0x1D, 12), (0x18, 12), (0x13, 12),
        (0x10, 12), (0x1A, 13), (0x19, 13), (0x18, 13), (0x17, 13), (0x1F, 14), (0x1E, 14), (0x1D, 14), (0x1C, 14),
        (0x1B, 14), (0x1A, 14), (0x19, 14), (0x18, 14), (0x17, 14), (0x16, 14), (0x15, 14), (0x14, 14), (0x13, 14),
        (0x12, 14), (0x11, 14), (0x10, 14), (0x18, 15), (0x17, 15), (0x16, 15), (0x15, 15), (0x14, 15), (0x13, 15),
        (0x12, 15), (0x11, 15), (0x10, 15),
    ],
    &[
        (0x3, 3), (0x6, 6), (0x25, 8), (0xC, 10), (0x1B, 12), (0x16, 13), (0x15, 13), (0x1F, 15), (0x1E, 15), (0x1D, 15),
        (0x1C, 15), (0x1B, 15), (0x1A, 15), (0x19, 15), (0x13, 16), (0x12, 16), (0x11, 16), (0x10, 16),
    ],
    &[(0x5, 4), (0x4, 7), (0xB, 10), (0x14, 12), (0x14, 13)],
    &[(0x7, 5), (0x24, 8), (0x1C, 12), (0x13, 13)],
    &[(0x6, 5), (0xF, 10), (0x12, 12)],
    &[(0x7, 6), (0x9, 10), (0x12, 13)],
    &[(0x5, 6), (0x1E, 12), (0x14, 16)],
    &[(0x4, 6), (0x15, 12)],
    &[(0x7, 7), (0x11, 12)],
    &[(0x5, 7), (0x11, 13)],
    &[(0x27, 8), (0x10, 13)],
    &[(0x23, 8), (0x1A, 16)],
    &[(0x22, 8), (0x19, 16)],
    &[(0x20, 8), (0x18, 16)],
    &[(0xE, 10), (0x17, 16)],
    &[(0xD, 10), (0x16, 16)],
    &[(0x8, 10), (0x15, 16)],
    &[(0x1F, 12)],
    &[(0x1A, 12)],
    &[(0x19, 12)],
    &[(0x17, 12)],
    &[(0x16, 12)],
    &[(0x1F, 13)],
    &[(0x1E, 13)],
    &[(0x1D, 13)],
    &[(0x1C, 13)],
    &[(0x1B, 13)],
    &[(0x1F, 16)],
    &[(0x1E, 16)],
    &[(0x1D, 16)],
    &[(0x1C, 16)],
    &[(0x1B, 16)],
];

/// The end of a block's code, and the escape's.
const END: (u16, u8) = (0x2, 2);
const ESCAPE: (u16, u8) = (0x1, 6);

/// The longest code with its sign bit.
const PEEK: u32 = 17;

/// What the next `PEEK` bits start with.
#[derive(Clone, Copy, Default)]
enum Code {
    #[default]
    Bad,
    End,
    Escape,
    /// A run and a signed level, and the bits it takes with its sign.
    Pair { run: u8, level: i16, bits: u8 },
}

/// Every `PEEK`-bit value's code.
fn codes() -> &'static [Code] {
    static TABLE: OnceLock<Vec<Code>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = vec![Code::Bad; 1 << PEEK];
        let mut fill = |code: u32, bits: u32, c: Code| {
            let from = (code << (PEEK - bits)) as usize;
            table[from..from + (1 << (PEEK - bits))].fill(c);
        };
        fill(END.0 as u32, END.1 as u32, Code::End);
        fill(ESCAPE.0 as u32, ESCAPE.1 as u32, Code::Escape);
        for (run, levels) in CODES.iter().enumerate() {
            for (l, &(code, bits)) in levels.iter().enumerate() {
                for sign in 0..2 {
                    let level = if sign == 0 { l as i16 + 1 } else { -(l as i16 + 1) };
                    let c = Code::Pair { run: run as u8, level, bits: bits + 1 };
                    fill((code as u32) << 1 | sign, bits as u32 + 1, c);
                }
            }
        }
        table
    })
}

/// The bit stream: 16-bit little-endian words, each from its top bit; past the end, zeros.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn bit(&self, n: usize) -> u32 {
        let word = n / 16;
        match self.data.get(word * 2..word * 2 + 2) {
            Some(w) => (u16::from_le_bytes([w[0], w[1]]) as u32 >> (15 - n % 16)) & 1,
            None => 0,
        }
    }

    fn peek(&self, count: u32) -> u32 {
        (0..count as usize).fold(0, |v, i| v << 1 | self.bit(self.at + i))
    }

    fn take(&mut self, count: u32) -> u32 {
        let v = self.peek(count);
        self.at += count as usize;
        v
    }

    fn signed(&mut self, count: u32) -> i32 {
        let v = self.take(count) as i32;
        (v << (32 - count)) >> (32 - count)
    }

    fn past_end(&self) -> bool {
        self.at > self.data.len() * 8
    }
}

/// The inverse DCT's weights: [x][u] = C(u) cos((2x + 1) u pi / 16) / 2, C(0) = 1/sqrt 2.
fn weights() -> &'static [[f32; 8]; 8] {
    static W: OnceLock<[[f32; 8]; 8]> = OnceLock::new();
    W.get_or_init(|| {
        let mut w = [[0.0; 8]; 8];
        for (x, row) in w.iter_mut().enumerate() {
            for (u, c) in row.iter_mut().enumerate() {
                let scale = if u == 0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
                *c = (scale * ((2 * x + 1) as f64 * u as f64 * std::f64::consts::PI / 16.0).cos() / 2.0) as f32;
            }
        }
        w
    })
}

/// One block's coefficients read from the stream and turned into its 8x8 values (row by row).
fn block(bits: &mut Bits, scale: i32) -> Result<[f32; 64], String> {
    let mut coefficients = [0f32; 64];
    coefficients[0] = (bits.signed(10) * MATRIX[0]) as f32;
    let table = codes();
    let mut k = 0usize;
    loop {
        let (run, level) = match table[bits.peek(PEEK) as usize] {
            Code::End => {
                bits.take(END.1 as u32);
                break;
            }
            Code::Escape => {
                bits.take(ESCAPE.1 as u32);
                let run = bits.take(6) as usize;
                (run, bits.signed(10))
            }
            Code::Pair { run, level, bits: n } => {
                bits.take(n as u32);
                (run as usize, level as i32)
            }
            Code::Bad => return Err(format!("no coefficient code at bit {}", bits.at)),
        };
        k += run + 1;
        if k >= 64 {
            return Err(format!("a coefficient past the block's end at bit {}", bits.at));
        }
        let at = ZIGZAG[k];
        coefficients[at] = ((level * MATRIX[at] * scale) / 8) as f32;
    }
    if bits.past_end() {
        return Err("the frame's data ends inside a block".into());
    }
    // Rows, then columns.
    let w = weights();
    let mut rows = [0f32; 64];
    for y in 0..8 {
        for x in 0..8 {
            rows[y * 8 + x] = (0..8).map(|u| w[x][u] * coefficients[y * 8 + u]).sum();
        }
    }
    let mut out = [0f32; 64];
    for x in 0..8 {
        for y in 0..8 {
            out[y * 8 + x] = (0..8).map(|v| w[y][v] * rows[v * 8 + x]).sum();
        }
    }
    Ok(out)
}

fn byte(v: f32) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

/// A frame's data decoded into its RGB picture, `width` x `height` x 3 bytes, rows top to bottom.
pub(crate) fn decode(data: &[u8], width: usize, height: usize) -> Result<Vec<u8>, String> {
    let half = |i: usize| data.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let (Some(magic), Some(scale), Some(version)) = (half(2), half(4), half(6)) else {
        return Err("a frame shorter than its header".into());
    };
    if magic != MAGIC || version != VERSION {
        return Err(format!("a frame of word {magic:#06x}, version {version}: this decoder reads {MAGIC:#06x}, version {VERSION}"));
    }
    let mut bits = Bits { data: &data[8..], at: 0 };
    let mut rgb = vec![0u8; width * height * 3];
    let scale = scale as i32;
    for mx in 0..width.div_ceil(16) {
        for my in 0..height.div_ceil(16) {
            let red = block(&mut bits, scale)?;
            let blue = block(&mut bits, scale)?;
            let mut bright = [[0f32; 64]; 4];
            for b in bright.iter_mut() {
                *b = block(&mut bits, scale)?;
            }
            for y in 0..16 {
                let py = my * 16 + y;
                if py >= height {
                    break;
                }
                for x in 0..16 {
                    let px = mx * 16 + x;
                    if px >= width {
                        break;
                    }
                    let c = (y / 2) * 8 + x / 2;
                    let (cr, cb) = (red[c], blue[c]);
                    let lum = bright[(y / 8) * 2 + x / 8][(y % 8) * 8 + x % 8] + 128.0;
                    let at = (py * width + px) * 3;
                    rgb[at] = byte(lum + 1.402 * cr);
                    rgb[at + 1] = byte(lum - 0.344_136 * cb - 0.714_136 * cr);
                    rgb[at + 2] = byte(lum + 1.772 * cb);
                }
            }
        }
    }
    Ok(rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bits written from the top of each 16-bit word, the words little-endian.
    fn stream(bits: &str) -> Vec<u8> {
        let bits: Vec<u8> = bits.bytes().filter(|b| *b == b'0' || *b == b'1').map(|b| b - b'0').collect();
        let mut out = Vec::new();
        for word in bits.chunks(16) {
            let w = word.iter().enumerate().fold(0u16, |w, (i, b)| w | (*b as u16) << (15 - i));
            out.extend(w.to_le_bytes());
        }
        out
    }

    /// The codes are prefix-free (each `PEEK`-bit value has one meaning) and 111 pairs, the end and the escape.
    #[test]
    fn codes_table() {
        let pairs: usize = CODES.iter().map(|l| l.len()).sum();
        assert_eq!(pairs, 111);
        let mut seen = std::collections::HashSet::new();
        let all = CODES.iter().flat_map(|l| l.iter()).chain([&END, &ESCAPE]);
        for &(code, bits) in all {
            assert!(seen.insert((code, bits)));
        }
        let t = codes();
        // Prefix-free: the values each code fills add up to the values filled.
        let filled: usize = CODES.iter().flat_map(|l| l.iter()).map(|&(_, b)| 2 << (PEEK - b as u32 - 1)).sum::<usize>()
            + (1 << (PEEK - END.1 as u32))
            + (1 << (PEEK - ESCAPE.1 as u32));
        assert_eq!(t.iter().filter(|c| !matches!(c, Code::Bad)).count(), filled);
        assert!(matches!(t[0b11 << 15], Code::Pair { run: 0, level: 1, bits: 3 }));
        assert!(matches!(t[0b111 << 14], Code::Pair { run: 0, level: -1, bits: 3 }));
        assert!(matches!(t[0b10 << 15], Code::End));
        assert!(matches!(t[0b000001 << 11], Code::Escape));
        assert!(matches!(t[0b0000000000011011_0 << 0], Code::Pair { run: 31, level: 1, bits: 17 }));
    }

    /// A block worked by hand: its first coefficient 64 (x 2 = 128: every value 128 / 8 = 16), then (run 0, level -1)
    /// at place 1 by the escape and the end; one by a code with a run.
    #[test]
    fn worked_block() {
        let flat = stream("0001000000 10");
        let b = block(&mut Bits { data: &flat, at: 0 }, 1).unwrap();
        assert!(b.iter().all(|v| (v - 16.0).abs() < 1e-4));
        // The escape, run 0, level -8 at place 1 (row 0, column 1): -8 x 16 x 1 / 8 = -16, the left side darker.
        let tilted = stream("0000000000 000001 000000 1111111000 10");
        let b = block(&mut Bits { data: &tilted, at: 0 }, 1).unwrap();
        assert!(b[0] < 0.0 && b[7] > 0.0 && (b[0] + b[7]).abs() < 1e-4);
        assert!((0..8).all(|y| (b[y * 8] - b[0]).abs() < 1e-4));
        // "0101" + sign 0: run 2, level 1, at zig-zag place 3 (row 2, column 0): (1 x 19 x 8) / 8 = 19.
        let run = stream("0000000000 01010 10");
        let mut bits = Bits { data: &run, at: 0 };
        let b = block(&mut bits, 8).unwrap();
        assert_eq!(bits.at, 10 + 5 + 2);
        assert!(b.iter().any(|v| v.abs() > 1.0) && (0..8).all(|x| (b[x] - b[0]).abs() < 1e-4));
        // A code past the block's end, and no code at all, are refused.
        assert!(block(&mut Bits { data: &stream("0000000000 000001 111111 0000000001 10"), at: 0 }, 1).is_err());
        assert!(block(&mut Bits { data: &stream("0000000000 0000000000000000000"), at: 0 }, 1).is_err());
    }

    /// A 16x16 frame of grey: every block's first coefficient 0 (brightness 128, no colour), each block ended at once.
    #[test]
    fn grey_frame() {
        let mut data = vec![0, 0, 0x00, 0x38, 1, 0, 2, 0];
        data.extend(stream(&"0000000000 10 ".repeat(6)));
        let rgb = decode(&data, 16, 16).unwrap();
        assert_eq!(rgb.len(), 16 * 16 * 3);
        assert!(rgb.iter().all(|&v| v == 128));
        let mut v3 = data.clone();
        v3[6] = 3;
        assert!(decode(&v3, 16, 16).is_err());
    }
}
