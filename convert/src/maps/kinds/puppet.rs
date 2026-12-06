// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Puppet Nurse's and Puppet Doctor's tables beside their anim tables (46 entries each, the doctor's right after the
//! nurse's, their stats right after that). One code runs both kinds, so all its tables are the nurse's layout's; the
//! four copies of the code (map3_s03, map3_s04, map3_s05, map7_s01) hold the same numbers at the same places after the
//! nurse's anim table.

use super::{Layout, Numbers, Width};

/// A stats record's bytes and where the four lie (the doctor's, then a nurse's per palette).
const STATS: usize = 0x5C0;
const RECORD: usize = 52;

/// A kind of light's senses: their bytes and where the three lie.
const SENSES: usize = 0x93C;
const SENSES_RECORD: usize = 12;

pub(in crate::maps) const NURSE: Layout = Layout {
    character: "puppet_nurse",
    shapes: &[],
    numbers: &[
        // The stats' fields the code reads (each by stats row).
        Numbers("health", STATS, 4, Width::I32, RECORD),
        Numbers("flinch_damage", STATS + 4, 4, Width::I32, RECORD),
        Numbers("range", STATS + 8, 4, Width::I32, RECORD),
        Numbers("walk_speed", STATS + 12, 4, Width::I32, RECORD),
        Numbers("size", STATS + 24, 4, Width::I32, RECORD),
        Numbers("sound_set", STATS + 28, 4, Width::I32, RECORD),
        Numbers("swing_attack", STATS + 32, 4, Width::I32, RECORD),
        Numbers("push_taken", STATS + 44, 4, Width::I32, RECORD),
        // Which sound of its set a hit makes, by how the hit hurts.
        Numbers("hurt_sounds", 0x690, 4, Width::I32, 4),
        // The sounds of the two sets (9 each): their numbers and loudness.
        Numbers("sounds", 0x6A0, 18, Width::U16, 4),
        Numbers("sound_loudness", 0x6A2, 18, Width::U16, 4),
        // What each keyframe sounds of (0 none).
        Numbers("keyframe_sounds", 0x6E8, 580, Width::U8, 1),
        // The animation a fall spills its blood from, and the fall's anim status, each by the kind of fall.
        Numbers("fall_pools", 0x92C, 2, Width::I32, 4),
        Numbers("fall_statuses", 0x934, 2, Width::I32, 4),
        // How it senses Harry in each kind of light.
        Numbers("sight", SENSES, 3, Width::I32, SENSES_RECORD),
        Numbers("sight_ahead", SENSES + 4, 3, Width::I32, SENSES_RECORD),
        Numbers("hearing", SENSES + 8, 3, Width::I16, SENSES_RECORD),
        // The anim statuses it changes between at random.
        Numbers("hunt_stances", 0x960, 4, Width::U8, 1),
        Numbers("hunt_twitches", 0x964, 2, Width::U8, 1),
        Numbers("pace_stances", 0x968, 4, Width::U8, 1),
    ],
};

/// The doctor's code is the nurse's: its numbers are read through the nurse's layout.
pub(in crate::maps) const DOCTOR: Layout = Layout { character: "puppet_doctor", shapes: &[], numbers: &[] };

#[cfg(test)]
mod tests {
    use crate::disc::test_disc;
    use crate::maps::maps;

    /// The same numbers in every copy of the code, as the player's disc holds them; each copy's stats name the doctor's
    /// anim table for row 0 and the nurse's for the others (each row's word, less the place the facts give that table,
    /// comes to one value in every copy).
    #[test]
    fn the_puppets_tables_in_every_copy() {
        let d = test_disc();
        let m = maps(d).unwrap();
        let table = |place: &str| m.map(place).unwrap().kind_tables("puppet_nurse").unwrap().clone();
        let first = table("map3_s03");
        assert_eq!(first.numbers("health"), [0x2E_E000, 0x19_0000, 0x28_A000, 0x32_0000]);
        assert_eq!(first.numbers("flinch_damage"), [0x12_C000, 0x15_E000, 0x9_6000, 0x15_E000]);
        assert_eq!(first.numbers("range"), [0x1000, 0x1000, 0x1000, 0x1800]);
        assert_eq!(first.numbers("walk_speed"), [0x1000; 4]);
        assert_eq!(first.numbers("size"), [0x1185, 0x1000, 0x1000, 0x1000]);
        assert_eq!(first.numbers("sound_set"), [1, 0, 0, 0]);
        assert_eq!(first.numbers("swing_attack"), [58, 57, 57, 57]);
        assert_eq!(first.numbers("push_taken"), [0x5000, 0x7800, 0x7800, 0x7800]);
        assert_eq!(first.numbers("hurt_sounds"), [3, 3, 4, 5]);
        assert_eq!(first.numbers("sounds")[..9], [1506, 1507, 1508, 1509, 1510, 1511, 1512, 1512, 1519]);
        assert_eq!(first.numbers("sound_loudness")[9..], [128, 128, 128, 128, 168, 255, 128, 128, 128]);
        assert_eq!(first.numbers("keyframe_sounds").len(), 580);
        assert_eq!((first.numbers("keyframe_sounds")[16], first.numbers("keyframe_sounds")[369]), (3, 2));
        assert_eq!(first.numbers("fall_pools"), [14, 15]);
        assert_eq!(first.numbers("fall_statuses"), [8, 6]);
        assert_eq!(first.numbers("sight"), [12288, 16384, 2048]);
        assert_eq!(first.numbers("sight_ahead"), [12288, 20480, 0]);
        assert_eq!(first.numbers("hearing"), [0x800, 0x800, 0x1333]);
        assert_eq!(first.numbers("hunt_stances"), [22, 22, 24, 26]);
        assert_eq!(first.numbers("hunt_twitches"), [14, 16]);
        assert_eq!(first.numbers("pace_stances"), [22, 22, 24, 26]);
        for place in ["map3_s04", "map3_s05", "map7_s01"] {
            assert_eq!(table(place), first, "{place}");
        }
        assert!(m.map("map0_s00").unwrap().kind_tables("puppet_nurse").is_none());
        let mut first_base = None;
        for (place, path, nurse, doctor) in [
            ("map3_s03", "VIN/MAP3_S03.BIN", 0xBBD8u32, 0xBEB8u32),
            ("map3_s04", "VIN/MAP3_S04.BIN", 0xB180, 0xB460),
            ("map3_s05", "VIN/MAP3_S05.BIN", 0x1_0248, 0x1_0528),
            ("map7_s01", "VIN/MAP7_S01.BIN", 0x1_5D94, 0x1_6074),
        ] {
            let file = d.file(path).unwrap();
            let names_table = |row: usize| {
                let at = nurse as usize + super::STATS + row * super::RECORD + 36;
                u32::from_le_bytes(file[at..at + 4].try_into().unwrap())
            };
            let base = names_table(1).wrapping_sub(nurse);
            assert_eq!(*first_base.get_or_insert(base), base, "{place}: one base in every copy");
            assert_eq!(names_table(0).wrapping_sub(doctor), base, "{place}: the doctor's row");
            for row in 2..4 {
                assert_eq!(names_table(row), names_table(1), "{place}: a nurse's row");
            }
        }
    }
}
