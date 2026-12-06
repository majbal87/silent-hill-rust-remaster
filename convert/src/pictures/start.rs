// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The pictures from start-up to the title, by their paths in the file table.

/// The boot picture, the 16-pixel font, the Konami and KCET logos, the Options and controller screens' pictures, the
/// Brightness picture (drawn from the title and from play) and the title.
pub(super) const PICTURES: &[&str] = &[
    "1ST/2ZANKO_E.TIM",
    "1ST/FONT16.TIM",
    "1ST/KONAMI.TIM",
    "1ST/KONAMI2.TIM",
    "TIM/OPTION.TIM",
    "TIM/OPTION2.TIM",
    "TIM/OP_BRT_E.TIM",
    "TIM/TITLE_E.TIM",
];

/// The pictures the logos read by number before play (the blood's picture under the Konami logo, the effects' picture
/// under the KCET logo, boot_logos.rs): each is asked for by its file's record name, so each is written as that one
/// record, through its first colour table. The 3D scene draws what they hold from its own pictures (`pictures3d`: the
/// blood, the flies, the bugs, the glow, the snow and the rain), made from the same files.
pub(crate) const READ_BY_LOGOS: [&str; 2] = ["TIM/BLD.TIM", "TIM/BG_ETC.TIM"];
