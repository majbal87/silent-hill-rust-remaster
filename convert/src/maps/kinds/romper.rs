// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Romper's tables beside its anim table (44 entries): its collision-shape keyframes and its strides. Each copy of its
//! code (map2_s02, map4_s02, map5_s01, map6_s00) holds them at these places; the numbers are that file's.

use super::{Layout, Numbers, Shapes, Width};

pub(in crate::maps) const LAYOUT: Layout = Layout {
    character: "romper",
    shapes: &[
        Shapes("standing", 0x2F0, 1),
        Shapes("run_up", 0x304, 5),
        Shapes("landing", 0x368, 1),
        Shapes("landing_running", 0x37C, 5),
        Shapes("holding", 0x3E0, 1),
        Shapes("to_run_right", 0x3F4, 11),
        Shapes("to_run_left", 0x4D0, 11),
        Shapes("stun", 0x5AC, 5),
        Shapes("grab", 0x610, 9),
        Shapes("run", 0x6C4, 22),
        Shapes("walk", 0x87C, 12),
        Shapes("creeping", 0x96C, 1),
    ],
    numbers: &[
        Numbers("walk_stride_from", 0x980, 8, Width::I32, 8),
        Numbers("walk_stride_change", 0x984, 8, Width::I32, 8),
        Numbers("run_stride_pace", 0x9C0, 22, Width::I32, 8),
        Numbers("run_stride_speed", 0x9C4, 22, Width::I32, 8),
    ],
};
