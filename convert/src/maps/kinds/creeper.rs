// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Creeper's tables beside its anim table (36 entries).

use super::{Layout, Shapes};

pub(in crate::maps) const LAYOUT: Layout = Layout {
    character: "creeper",
    shapes: &[
        Shapes("bite_to_walk", 0x240, 4),
        Shapes("biting", 0x290, 1),
        Shapes("dead", 0x2A4, 1),
        Shapes("dead_after_run", 0x2B8, 1),
        Shapes("stun", 0x2CC, 10),
        Shapes("stun_once_start", 0x394, 1),
        Shapes("to_run", 0x3A8, 6),
        Shapes("run_stun_start", 0x420, 1),
        Shapes("stunned", 0x434, 1),
        Shapes("running", 0x448, 1),
        Shapes("waiting", 0x45C, 1),
        Shapes("bite_start", 0x470, 1),
        Shapes("walking", 0x484, 1),
    ],
    numbers: &[],
};
