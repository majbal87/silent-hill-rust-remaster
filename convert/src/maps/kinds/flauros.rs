// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The tables beside the Flauros's anim table in the park's file (map6_s04): the colour ramps of its glow and of the light
//! gathering at Alessa, 256 colour words each (the code's two tables at the file's bytes 0x219A8 and 0x21DC0).

use super::{Layout, Numbers, Width};

pub(in crate::maps) const LAYOUT: Layout = Layout {
    character: "flauros",
    shapes: &[],
    numbers: &[Numbers("glow_colours", 0xA0, 256, Width::I32, 4), Numbers("heat_colours", 0x4B8, 256, Width::I32, 4)],
};

#[cfg(test)]
mod tests {
    use crate::disc::test_disc;
    use crate::maps::maps;

    /// The two colour ramps, with the game's semi-transparent code in each word's top byte.
    #[test]
    fn the_colour_ramps() {
        let m = maps(&test_disc()).unwrap();
        let t = m.map("map6_s04").unwrap().kind_tables("flauros").unwrap().clone();
        let (glow, heat) = (t.numbers("glow_colours"), t.numbers("heat_colours"));
        assert_eq!((glow.len(), heat.len()), (256, 256));
        assert_eq!((glow[2] as u32, glow[255] as u32), (0x3a010000, 0x3a8a947f));
        assert_eq!((heat[1] as u32, heat[255] as u32), (0x3a010000, 0x3afff2ed));
    }
}
