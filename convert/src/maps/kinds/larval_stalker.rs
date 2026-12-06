// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Larval Stalker's tables beside its anim table (38 entries): its collision-shape keyframes, one table after the
//! other as the file lays them out (its code reads on past a table's last row into those after it).

use super::{Layout, Shapes};

pub(in crate::maps) const LAYOUT: Layout = Layout {
    character: "larval_stalker",
    shapes: &[
        Shapes("lying_back", 0x260, 1),
        Shapes("back_end", 0x274, 1),
        Shapes("dead_front", 0x288, 1),
        Shapes("stagger_back", 0x29C, 36),
        Shapes("stagger_front", 0x56C, 25),
        Shapes("fall_back", 0x760, 15),
        Shapes("fall_back_end", 0x88C, 1),
        Shapes("fall_front", 0x8A0, 7),
        Shapes("fall_front_end", 0x92C, 1),
        Shapes("lying_front", 0x940, 1),
        Shapes("standing", 0x954, 1),
        Shapes("walking", 0x968, 1),
    ],
    numbers: &[],
};

#[cfg(test)]
mod tests {
    use crate::disc::test_disc;
    use crate::maps::maps;

    /// Its tables, the same in every place that holds its code; none in a place that holds none of it.
    #[test]
    fn its_tables_in_every_copy() {
        let m = maps(&test_disc()).unwrap();
        let table = |name: &str| m.map(name).unwrap().kind_tables("larval_stalker").unwrap().clone();
        let first = table("map1_s00");
        assert_eq!(first.shapes.len(), 12);
        assert_eq!((first.shapes("stagger_back").len(), first.shapes("fall_front").len()), (36, 7));
        assert_eq!((first.shapes("standing")[0].radius, first.shapes("lying_back")[0].radius), (655, 942));
        for place in ["map1_s01", "map6_s04"] {
            assert_eq!(table(place), first, "{place}");
        }
        assert!(m.map("map0_s00").unwrap().kind_tables("larval_stalker").is_none());
    }
}
