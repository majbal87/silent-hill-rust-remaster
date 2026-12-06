// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Hanged Scratcher's tables beside its anim table (54 entries): its collision keyframes, one table of 99 rows that
//! follows the anim table directly. Each of its animations has its stretch of rows, and the kind's code reads them across
//! the stretches' ends as one table, so it is read as one.

use super::{Layout, Shapes};

pub(in crate::maps) const LAYOUT: Layout =
    Layout { character: "hanged_scratcher", shapes: &[Shapes("keyframes", 0x360, 99)], numbers: &[] };

#[cfg(test)]
mod tests {
    use crate::disc::test_disc;
    use crate::maps::maps;

    /// The keyframes are the same in both copies of its code, the anim table's 54 entries before them, and none in a
    /// place without its code; the rows the rule depends on read as the game's own (standing and hanging poses).
    #[test]
    fn the_keyframes_in_both_copies() {
        let m = maps(test_disc()).unwrap();
        let table = |name: &str| m.map(name).unwrap().kind_tables("hanged_scratcher").unwrap().clone();
        let sewer = table("map5_s00");
        assert_eq!(sewer.shapes.len(), 1);
        let rows = sewer.shapes("keyframes");
        assert_eq!(rows.len(), 99);
        assert_eq!(table("map6_s03"), sewer);
        assert_eq!(m.map("map5_s00").unwrap().anim_table("hanged_scratcher").unwrap().len(), 54);
        assert!(m.map("map0_s00").unwrap().kind_tables("hanged_scratcher").is_none());
        for pose in [39, 77] {
            assert!(rows[pose].radius > 0, "row {pose}");
        }
    }
}
