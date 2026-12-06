// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The paper maps' pictures, by their paths in the file table (P8), each converted whole: the 14 paper maps (files 1896
//! to 1909, 320 x 480 texels of 256 colours: a map row is two of the picture's rows, the paper map screen being a
//! 480-line screen) and their 5 markings' pictures (files 1910 to 1914, 128 x 256 texels of 16 colours).

pub(super) const PICTURES: &[&str] = &[
    "TIM/MP_0TOWN.TIM",
    "TIM/MP_BSTLN.TIM",
    "TIM/MP_DRN1F.TIM",
    "TIM/MP_DRN2F.TIM",
    "TIM/MP_DRNBK.TIM",
    "TIM/MP_HSP1F.TIM",
    "TIM/MP_HSP2F.TIM",
    "TIM/MP_HSP3F.TIM",
    "TIM/MP_HSPBF.TIM",
    "TIM/MP_RSORT.TIM",
    "TIM/MP_SCL1F.TIM",
    "TIM/MP_SCL2F.TIM",
    "TIM/MP_SCLBF.TIM",
    "TIM/MP_SCLRF.TIM",
    "TIM/MR_0TOWN.TIM",
    "TIM/MR_BSTLN.TIM",
    "TIM/MR_DRN.TIM",
    "TIM/MR_HSP.TIM",
    "TIM/MR_SCL.TIM",
];
