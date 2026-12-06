// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The inventory screen's pictures, by their paths in the file table: Harry's health picture, and the pictures the
//! keys and notes are looked at in (the translation's items/menu.rs: the keys' by item, 66, 67, 68, 78-82, 71, 112,
//! 76, 70; the notes', 83, 84, 113).

pub(super) const PICTURES: &[&str] = &[
    "ITEM/HEROPIC2.TIM",
    "TIM/LION.TIM",
    "TIM/KIKORI.TIM",
    "TIM/KAKASHI.TIM",
    "TIM/LAST_A.TIM",
    "TIM/LAST_B.TIM",
    "TIM/LAST_C.TIM",
    "TIM/LAST_D.TIM",
    "TIM/LAST_E.TIM",
    "TIM/K_GORDON.TIM",
    "TIM/MOTEL.TIM",
    "TIM/ANTIQUE.TIM",
    "TIM/KEY_OF_2.TIM",
    "TIM/TOSCHOOL.TIM",
    "TIM/STKENNEL.TIM",
    "TIM/RECEIPT.TIM",
];

#[cfg(test)]
mod tests {
    use super::super::from_tim;

    /// Each picture from the player's disc: one colour table; the health picture 104 x 152, the others 320 x 240.
    #[test]
    fn sizes() {
        let disc = crate::disc::test_disc();
        for path in super::PICTURES {
            let made = from_tim(&disc.file(path).unwrap()).unwrap();
            let want = if *path == "ITEM/HEROPIC2.TIM" { (104, 152) } else { (320, 240) };
            assert_eq!((made.len(), made[0].width, made[0].height), (1, want.0, want.1), "{path}");
        }
    }
}
