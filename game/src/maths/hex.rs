// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Numbers written as hexadecimal text (U6).

/// The value of a hex digit: `0`-`9` and `A`-`F` (upper case only, as the game reads them).
fn digit(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// The two hex digits `high`, `low` read as a signed byte; none if either is not a hex digit.
pub fn parse_i8(high: u8, low: u8) -> Option<i32> {
    let (h, l) = (digit(high)?, digit(low)?);
    Some((h << 4 | l) as i8 as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worked() {
        assert_eq!(parse_i8(b'7', b'F'), Some(127));
        assert_eq!(parse_i8(b'8', b'0'), Some(-128));
        assert_eq!(parse_i8(b'F', b'F'), Some(-1));
        assert_eq!(parse_i8(b'a', b'0'), None);
        assert_eq!(parse_i8(b'0', b'G'), None);
    }
}
