// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The places' own 2D pictures (drawn over a place's scene by its scripts), by their paths in the file table: each
//! place's package lists its own. The old town's: the sketchbook's cover, the doghouse's inside, the map on the wall,
//! and the Door of Eclipse's locks by the keys used (the note to the school and the doghouse's note are the inventory's too); Nowhere's second part's pictures
//! looked at (map7_s02's events);
//! the UFO ending's seven full-screen pictures; the antique shop's clock (map4_s01).

pub(super) const PICTURES: &[&str] = &[
    "TIM/SKETCHBK.TIM",
    "TIM/INKENNEL.TIM",
    "TIM/KEYMAP.TIM",
    "TIM/DOOR_ABC.TIM",
    "TIM/DOOR_ABX.TIM",
    "TIM/DOOR_AXC.TIM",
    "TIM/DOOR_AXX.TIM",
    "TIM/DOOR_XBC.TIM",
    "TIM/DOOR_XBX.TIM",
    "TIM/DOOR_XXC.TIM",
    "TIM/DOOR_XXX.TIM",
    "TIM/DRAINKEY.TIM",
    "TIM/DORPANEL.TIM",
    "TIM/BICITEM.TIM",
    "TIM/MOTELKEY.TIM",
    "TIM/DIARYMTL.TIM",
    "TIM/NEWSP2.TIM",
    "TIM/DIARYINR.TIM",
    "TIM/PICT_INR.TIM",
    "TIM/MEMO_INR.TIM",
    // Nowhere's first part (map7_s01): the nine-square pictures and their hints, the door of squares and the squares'
    // panel (336 and 334 x 240: the lit square in their last columns), the desk, the door panel, the bird cage, the
    // clock, the live wire, the diary, the slates, the newspaper, the plant book, the tap and the pictures on the walls.
    "TIM/3X3HINT1.TIM",
    "TIM/3X3HINT2.TIM",
    "TIM/3X3PICT1.TIM",
    "TIM/3X3PICT2.TIM",
    "TIM/3X3DOR.TIM",
    "TIM/HS_PANEL.TIM",
    "TIM/ABUSEDSK.TIM",
    "TIM/ALERTDOR.TIM",
    "TIM/BIRDCAGE.TIM",
    "TIM/CAGEEMPT.TIM",
    "TIM/CLOCKKEY.TIM",
    "TIM/ELCWIRE1.TIM",
    "TIM/ALESSA.TIM",
    "TIM/CHAINRF1.TIM",
    "TIM/CHAINRF2.TIM",
    "TIM/ELCWIRE0.TIM",
    "TIM/ELCWIRE2.TIM",
    "TIM/JELYBEAN.TIM",
    "TIM/LASTDOOR.TIM",
    "TIM/LISAVTR.TIM",
    "TIM/LISDIARY.TIM",
    "TIM/LITHGRPH.TIM",
    "TIM/LITHGR_3.TIM",
    "TIM/NEWSP3.TIM",
    "TIM/PLANTBK.TIM",
    "TIM/WATERTAP.TIM",
    "TIM/HS_0.TIM",
    "TIM/HS_1.TIM",
    "TIM/HS_10.TIM",
    "TIM/HS_3.TIM",
    "TIM/HS_6.TIM",
    "TIM/HS_7.TIM",
    "TIM/HS_9.TIM",
    "TIM/UFO1.TIM",
    "TIM/UFO2.TIM",
    "TIM/UFO3.TIM",
    "TIM/UFO4.TIM",
    "TIM/UFO5.TIM",
    "TIM/UFO6.TIM",
    "TIM/UFO7.TIM",
    // The hospital's: the elevators' panels, the shattered vial, the newspaper with its article clipped out.
    // The hospital's: the plates' door, their poem, the lithographs, the tape's picture, the bird cage, the steel plate
    // (map3_s03), the vines over the grate and Alessa's picture (map3_s05), and the elevator's panels.
    "TIM/COLORS.TIM",
    "TIM/PLATECLR.TIM",
    "TIM/LITHGR_2.TIM",
    "TIM/LISAVTR2.TIM",
    "TIM/IVIES.TIM",
    "TIM/ELEVATOR.TIM",
    "TIM/ELEVAT_2.TIM",
    "TIM/ELEVAT_3.TIM",
    "TIM/ELEVAT_4.TIM",
    "TIM/SHATVIAL.TIM",
    "TIM/NEWSP1.TIM",
    // The school in the fog: the clock's hands, the symbols' places, the papers in blood, the picture of a door, the
    // teachers' lists, the hand statue, the poem, the piano and its keys, the empty locker.
    "TIM/CLOCK.TIM",
    "TIM/CLOCK12.TIM",
    "TIM/CLOCK5.TIM",
    "TIM/GOLD1.TIM",
    "TIM/GOLD2.TIM",
    "TIM/SILVER1.TIM",
    "TIM/SILVER2.TIM",
    "TIM/PAPER1.TIM",
    "TIM/PAPER2.TIM",
    "TIM/PAPER3.TIM",
    "TIM/RECEPPIC.TIM",
    "TIM/USCBOOK.TIM",
    "TIM/RSCBOOK.TIM",
    "TIM/HAND.TIM",
    "TIM/SCORE.TIM",
    "TIM/PIANO1.TIM",
    "TIM/PIANO2.TIM",
    "TIM/LOCKER0.TIM",
    "TIM/RECEPDR1.TIM",
    "TIM/RECEPDR2.TIM",
    "TIM/LVTRYMSG.TIM",
    "TIM/HOLEKEY0.TIM",
    "TIM/HOLEKEY1.TIM",
    "TIM/BALLHOLE.TIM",
    "TIM/BALLHOL1.TIM",
    "TIM/LMONSTER.TIM",
    "TIM/LIBRBOOK.TIM",
    "TIM/LOCKER1.TIM",
    // The police station (map2_s04): the memo on the desk and the chalkboard.
    "TIM/PLCSMEMO.TIM",
    "TIM/PLCSBORD.TIM",
    // The antique shop (map4_s01): the clock.
    "TIM/CLOCKATQ.TIM",
];

#[cfg(test)]
mod tests {
    use super::super::from_tim;

    /// Each picture from the player's disc: one colour table, 320 x 240 (the panel's 334, its strip beside it).
    /// Each picture from the player's disc: one colour table, 320 x 240; the plates' door two tables, 384 x 240 (the
    /// picture and the plates beside it, the second table the plates' colours).
    #[test]
    fn sizes() {
        let disc = crate::disc::test_disc();
        for path in super::PICTURES {
            let made = from_tim(&disc.file(path).unwrap()).unwrap();
            // The door of squares and the panel have their lit square in a strip beside them; the colours' picture has two rows.
            let (count, width) = match *path {
                "TIM/3X3DOR.TIM" => (1, 336),
                "TIM/HS_PANEL.TIM" => (1, 334),
                "TIM/COLORS.TIM" => (2, 384),
                _ => (1, 320),
            };
            assert_eq!((made.len(), made[0].width, made[0].height), (count, width, 240), "{path}");
        }
    }
}
