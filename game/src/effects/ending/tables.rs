// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The endings' tables, the numbers the place's file holds, read from it once and written here (GUARD question 3: the game's).

use super::{EffectEvent, Shape, SpriteFrame, SpriteRect};

/// The sparks' grid colours by heat (a word each: blue, green, red).
pub const HEAT_COLOURS: [u32; 256] = [
    0x000000, 0x000001, 0x000002, 0x000104, 0x000105, 0x000107, 0x000208, 0x00020A, 0x00030B, 0x00030D, 0x01030E, 0x010410,
    0x010411, 0x010513, 0x010514, 0x010516, 0x010617, 0x010619, 0x01071A, 0x01071C, 0x02071D, 0x02081F, 0x020820, 0x020922,
    0x020923, 0x020924, 0x020A26, 0x020A27, 0x020B29, 0x030B2A, 0x030B2C, 0x030C2D, 0x030C2F, 0x030D30, 0x030D32, 0x030D33,
    0x030E35, 0x030E36, 0x030F38, 0x040F39, 0x040F3B, 0x04103C, 0x04103E, 0x04113F, 0x041141, 0x041142, 0x041244, 0x041245,
    0x051347, 0x051447, 0x051548, 0x051648, 0x051749, 0x051849, 0x05194A, 0x051A4A, 0x051B4B, 0x051C4B, 0x051E4C, 0x051F4C,
    0x05204D, 0x05214E, 0x05224E, 0x05234F, 0x04244F, 0x042550, 0x042650, 0x042751, 0x042951, 0x042A52, 0x042B52, 0x042C53,
    0x042D54, 0x042E54, 0x042F55, 0x043055, 0x043156, 0x043356, 0x043457, 0x043557, 0x033658, 0x033758, 0x033859, 0x033959,
    0x033A5A, 0x033B5B, 0x033C5B, 0x033E5C, 0x033F5C, 0x03405D, 0x03415D, 0x03425E, 0x03435E, 0x03445F, 0x03455F, 0x034660,
    0x024861, 0x024861, 0x024962, 0x024A63, 0x024A64, 0x024B65, 0x024C66, 0x024D67, 0x024D68, 0x024E69, 0x024F6A, 0x024F6B,
    0x02506C, 0x02516D, 0x02526E, 0x02526F, 0x025370, 0x025471, 0x025572, 0x025573, 0x025674, 0x025775, 0x025776, 0x025877,
    0x025978, 0x025A79, 0x025A7A, 0x025B7B, 0x025C7C, 0x025C7D, 0x025D7E, 0x025E7F, 0x025F80, 0x025F81, 0x026082, 0x026183,
    0x026284, 0x026285, 0x026386, 0x026487, 0x026488, 0x026589, 0x02668A, 0x02678B, 0x02678C, 0x02688D, 0x02698E, 0x02698F,
    0x026A90, 0x026B91, 0x026C92, 0x026C93, 0x026D94, 0x026E95, 0x026F96, 0x026F97, 0x027098, 0x027199, 0x02719A, 0x02729B,
    0x02739C, 0x02749D, 0x02749E, 0x02759F, 0x0276A0, 0x0277A1, 0x0277A2, 0x0278A3, 0x0279A4, 0x0279A5, 0x027AA6, 0x027BA7,
    0x027CA8, 0x027CA9, 0x027DAA, 0x027EAB, 0x027EAC, 0x027FAD, 0x0280AE, 0x0281AF, 0x0181B0, 0x0182B1, 0x0183B2, 0x0184B3,
    0x0184B4, 0x0185B5, 0x0186B6, 0x0186B7, 0x0187B8, 0x0188B9, 0x0189BA, 0x0189BB, 0x018ABC, 0x018BBD, 0x018BBE, 0x018CBF,
    0x018DC0, 0x018EC1, 0x018EC2, 0x018FC3, 0x0190C4, 0x0191C5, 0x0191C6, 0x0192C7, 0x0193C8, 0x0193C9, 0x0194CA, 0x0195CB,
    0x0196CC, 0x0196CD, 0x0197CE, 0x0198CF, 0x0199D0, 0x0199D1, 0x019AD2, 0x019BD3, 0x019BD4, 0x019CD5, 0x019DD6, 0x019ED7,
    0x019ED8, 0x019FD9, 0x01A0DA, 0x01A0DB, 0x01A1DC, 0x01A2DD, 0x01A3DE, 0x01A3DF, 0x01A4E0, 0x01A5E1, 0x01A6E2, 0x01A6E3,
    0x01A7E4, 0x01A8E5, 0x01A8E6, 0x01A9E7, 0x01AAE8, 0x01ABE9, 0x01ABEA, 0x01ACEB, 0x01ADEC, 0x01ADED, 0x01AEEE, 0x01AFEF,
    0x01B0F0, 0x01B0F1, 0x01B1F2, 0x01B2F3, 0x01B3F4, 0x01B3F5, 0x01B4F6, 0x01B5F7, 0x01B5F8, 0x01B6F9, 0x01B7FA, 0x01B8FB,
    0x01B8FC, 0x01B9FD, 0x01BAFE, 0x00BBFF,
];

/// The rays' colours by distance from the flash.
pub const RAY_COLOURS: [u32; 201] = [
    0x000000, 0x010000, 0x020001, 0x030001, 0x040102, 0x050102, 0x060103, 0x070103, 0x080204, 0x090204, 0x0A0205, 0x0B0205,
    0x0C0306, 0x0D0307, 0x0E0307, 0x0F0408, 0x100408, 0x110409, 0x120409, 0x13050A, 0x14050A, 0x15050B, 0x16050B, 0x17060C,
    0x18060C, 0x19060D, 0x1A070E, 0x1B070E, 0x1C070F, 0x1D070F, 0x1E0810, 0x1F0810, 0x200811, 0x210811, 0x220912, 0x230912,
    0x240913, 0x250913, 0x260A14, 0x270A15, 0x280A15, 0x290B16, 0x2A0B16, 0x2B0B17, 0x2C0B17, 0x2D0C18, 0x2E0C18, 0x2F0C19,
    0x300C19, 0x310D1A, 0x320D1A, 0x330D1B, 0x340E1C, 0x350E1C, 0x360E1D, 0x370E1D, 0x380F1E, 0x390F1E, 0x3A0F1F, 0x3B0F1F,
    0x3C1020, 0x3D1020, 0x3E1021, 0x401122, 0x401122, 0x411223, 0x411324, 0x421425, 0x431526, 0x431627, 0x441728, 0x441829,
    0x45192A, 0x461A2B, 0x461B2C, 0x471C2D, 0x471D2D, 0x481E2E, 0x491F2F, 0x492030, 0x4A2131, 0x4A2232, 0x4B2333, 0x4C2434,
    0x4C2535, 0x4D2636, 0x4D2737, 0x4E2838, 0x4F2838, 0x4F2939, 0x502A3A, 0x502B3B, 0x512C3C, 0x522D3D, 0x522E3E, 0x532F3F,
    0x533040, 0x543141, 0x553242, 0x553343, 0x563443, 0x563544, 0x573645, 0x583746, 0x583847, 0x593948, 0x593A49, 0x5A3B4A,
    0x5B3C4B, 0x5B3D4C, 0x5C3E4D, 0x5D3F4E, 0x5D3F4E, 0x5E404F, 0x5E4150, 0x5F4251, 0x604352, 0x604453, 0x614554, 0x614655,
    0x624756, 0x634857, 0x634958, 0x644A59, 0x644B59, 0x654C5A, 0x664D5B, 0x664E5C, 0x674F5D, 0x67505E, 0x68515F, 0x695260,
    0x695361, 0x6A5462, 0x6A5563, 0x6B5664, 0x6C5664, 0x6C5765, 0x6D5866, 0x6D5967, 0x6E5A68, 0x6F5B69, 0x6F5C6A, 0x705D6B,
    0x705E6C, 0x715F6D, 0x72606E, 0x72616F, 0x73626F, 0x736370, 0x746471, 0x756572, 0x756673, 0x766774, 0x766875, 0x776976,
    0x786A77, 0x786B78, 0x796C79, 0x7A6D7A, 0x7A6E7B, 0x7B6F7C, 0x7C717E, 0x7D727F, 0x7E7380, 0x7F7582, 0x807683, 0x817785,
    0x827986, 0x837A87, 0x837B89, 0x847D8A, 0x857E8C, 0x867F8D, 0x87818E, 0x888290, 0x898391, 0x8A8592, 0x8B8694, 0x8C8795,
    0x8D8997, 0x8D8A98, 0x8E8B99, 0x8F8D9B, 0x908E9C, 0x918F9E, 0x92919F, 0x9392A0, 0x9493A2, 0x9595A3, 0x9696A4, 0x9797A6,
    0x9799A7, 0x989AA9, 0x999BAA, 0x9A9DAB, 0x9B9EAD, 0x9C9FAE, 0x9DA1B0, 0x9EA2B1, 0x9FA3B2,
];

/// The flash's three places (256ths of a metre).
pub const FLASH_PLACES: [[i32; 3]; 3] = [[40960, -256, -17920], [35840, -256, -14080], [25600, -307, -25600]];

/// How far from a burst's point its sparks start (4096ths of a metre), and the spark sound's first two voice thresholds.
pub const SPARK_RADIUS: i32 = 4096;
pub const VOICE_RECENT: i32 = 4915;
pub const VOICE_FAIRLY_RECENT: i32 = 2048;

pub const TILTED_FRAMES: usize = 0;
pub const BREAKING_FRAMES: usize = 9;
pub const SPLASH_FRAMES: usize = 18;
pub const RISING_FRAMES: usize = 27;
/// The eight sparkles' animations.
pub const SPARKLE_FRAMES: [usize; 8] = [36, 37, 38, 39, 40, 41, 42, 43];
/// The frame at which a tilted sprite breaks, and at which a sparkle sends a piece up.
pub const TILTED_BREAKS: usize = 7;
pub const SPARKLE_RISES: usize = 33;

/// The sprites' places in the two pictures (0: ELAST, 1: ELAST2).
pub const SPRITES: [SpriteRect; 36] = [
    SpriteRect { picture: 1, u: 0, v: 0, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 32, v: 0, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 64, v: 0, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 96, v: 0, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 128, v: 0, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 160, v: 0, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 192, v: 0, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 224, v: 0, width: 31, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 0, v: 96, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 32, v: 96, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 64, v: 96, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 96, v: 96, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 128, v: 96, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 160, v: 96, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 192, v: 96, width: 32, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 1, u: 224, v: 96, width: 31, height: 96, pivot: [16, 96] },
    SpriteRect { picture: 0, u: 0, v: 192, width: 32, height: 60, pivot: [16, 60] },
    SpriteRect { picture: 0, u: 32, v: 192, width: 32, height: 60, pivot: [16, 60] },
    SpriteRect { picture: 0, u: 64, v: 192, width: 32, height: 60, pivot: [16, 60] },
    SpriteRect { picture: 0, u: 96, v: 192, width: 32, height: 60, pivot: [16, 60] },
    SpriteRect { picture: 1, u: 0, v: 160, width: 32, height: 64, pivot: [16, 64] },
    SpriteRect { picture: 1, u: 32, v: 160, width: 32, height: 64, pivot: [16, 64] },
    SpriteRect { picture: 1, u: 64, v: 160, width: 32, height: 64, pivot: [16, 64] },
    SpriteRect { picture: 1, u: 96, v: 160, width: 32, height: 64, pivot: [16, 64] },
    SpriteRect { picture: 1, u: 128, v: 160, width: 32, height: 64, pivot: [16, 64] },
    SpriteRect { picture: 1, u: 160, v: 160, width: 32, height: 64, pivot: [16, 64] },
    SpriteRect { picture: 1, u: 192, v: 160, width: 32, height: 64, pivot: [16, 64] },
    SpriteRect { picture: 1, u: 224, v: 160, width: 31, height: 64, pivot: [16, 64] },
    SpriteRect { picture: 0, u: 0, v: 0, width: 64, height: 96, pivot: [32, 96] },
    SpriteRect { picture: 0, u: 64, v: 0, width: 64, height: 96, pivot: [32, 96] },
    SpriteRect { picture: 0, u: 128, v: 0, width: 64, height: 96, pivot: [32, 96] },
    SpriteRect { picture: 0, u: 192, v: 0, width: 63, height: 96, pivot: [32, 96] },
    SpriteRect { picture: 0, u: 0, v: 96, width: 64, height: 96, pivot: [32, 96] },
    SpriteRect { picture: 0, u: 64, v: 96, width: 64, height: 96, pivot: [32, 96] },
    SpriteRect { picture: 0, u: 128, v: 96, width: 64, height: 96, pivot: [32, 96] },
    SpriteRect { picture: 0, u: 192, v: 96, width: 63, height: 96, pivot: [32, 96] },
];

/// The sprites' animation frames: how many steps each shows, its sprite (or, a jump, the frame shown instead) and its kind.
pub const FRAMES: [SpriteFrame; 45] = [
    SpriteFrame { steps: 0, sprite: 0, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 1, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 2, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 3, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 4, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 5, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 6, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 7, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 0, jump: true, last: false },
    SpriteFrame { steps: 0, sprite: 8, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 9, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 10, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 11, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 12, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 13, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 14, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 15, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 0, jump: false, last: true },
    SpriteFrame { steps: 0, sprite: 16, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 17, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 18, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 19, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 19, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 19, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 19, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 19, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 0, jump: false, last: true },
    SpriteFrame { steps: 0, sprite: 20, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 21, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 22, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 23, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 24, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 25, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 26, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 27, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 0, jump: false, last: true },
    SpriteFrame { steps: 0, sprite: 28, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 29, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 30, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 31, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 32, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 33, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 34, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 35, jump: false, last: false },
    SpriteFrame { steps: 0, sprite: 36, jump: true, last: false },
];

/// The ending effect's events of each cutscene's steps (none: a step with no events).
pub const GOOD_ENDING_EVENTS: &[&[EffectEvent]] = &[
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 8192], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: true },
        EffectEvent { place: [592691, 0, -428441], inner: 8192, outer: 24576, offset: [0, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: 0, fade: 0, rate: 40, first_only: true },
    ],
    &[
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
        EffectEvent { place: [551731, 0, -428441], inner: 8192, outer: 24576, offset: [0, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: 0, fade: 0, rate: 40, first_only: true },
    ],
    &[],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
    ],
];

pub const GOODBYE_EVENTS: &[&[EffectEvent]] = &[
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[
        EffectEvent { place: [572211, -32768, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -32768, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -32768, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -32768, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -32768, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -32768, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 40, first_only: false },
    ],
    &[],
    &[],
];

pub const ESCAPE_EVENTS: &[&[EffectEvent]] = &[
    &[],
    &[],
    &[
        EffectEvent { place: [410828, 0, -571801], inner: 8192, outer: 40960, offset: [8192, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: -8192, fade: 0, rate: 122, first_only: true },
    ],
    &[
        EffectEvent { place: [410828, -40960, -571801], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: -8192, fade: 0, rate: 122, first_only: false },
    ],
    &[],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
        EffectEvent { place: [572211, 0, -407961], inner: 4096, outer: 32768, offset: [0, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [572211, -40960, -407961], inner: 4096, outer: 32768, offset: [0, 8192], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 32768, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 32768, offset: [0, 0], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 409, first_only: false },
    ],
    &[],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
    ],
    &[],
    &[],
    &[],
];

pub const CYBIL_PART_EVENTS: &[&[EffectEvent]] = &[
    &[],
    &[
        EffectEvent { place: [572211, 0, -428441], inner: 8192, outer: 40960, offset: [0, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: 0, fade: 0, rate: 40, first_only: true },
    ],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [592691, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
        EffectEvent { place: [572211, 0, -428441], inner: 8192, outer: 40960, offset: [0, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: 0, fade: 0, rate: 40, first_only: true },
        EffectEvent { place: [572211, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [572211, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [572211, -40960, -428441], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
    ],
];

pub const CYBIL_ESCAPE_EVENTS: &[&[EffectEvent]] = &[
    &[],
    &[],
    &[
        EffectEvent { place: [410828, 0, -571801], inner: 8192, outer: 40960, offset: [8192, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: -8192, fade: 0, rate: 122, first_only: true },
    ],
    &[
        EffectEvent { place: [410828, -40960, -571801], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: -8192, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [410828, -40960, -571801], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: -8192, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [410828, -40960, -571801], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: -8192, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [410828, -40960, -571801], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: -8192, fade: 0, rate: 122, first_only: false },
    ],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
        EffectEvent { place: [410828, 0, -571801], inner: 8192, outer: 40960, offset: [0, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [410828, -40960, -571801], inner: 8192, outer: 40960, offset: [0, 8192], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [410828, -40960, -571801], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 409, first_only: false },
    ],
    &[
        EffectEvent { place: [410828, -40960, -571801], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 409, first_only: false },
    ],
    &[
        EffectEvent { place: [410828, -40960, -571801], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 409, first_only: false },
    ],
    &[],
    &[
        EffectEvent { place: [410828, -40960, -571801], inner: 8192, outer: 40960, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 409, first_only: false },
    ],
    &[],
    &[],
    &[],
    &[],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
        EffectEvent { place: [410828, 0, -571801], inner: 8192, outer: 40960, offset: [0, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: 0, fade: 0, rate: 40, first_only: true },
        EffectEvent { place: [410828, -40960, -571801], inner: 2048, outer: 32768, offset: [0, 4096], scale: [2048, 8192], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 8192, first_only: true },
        EffectEvent { place: [410828, -40960, -571801], inner: 0, outer: 12288, offset: [0, 6553], scale: [2048, 8192], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 1228, first_only: true },
    ],
    &[],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
        EffectEvent { place: [572211, 0, -403865], inner: 3276, outer: 32768, offset: [0, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [572211, -40960, -407961], inner: 2048, outer: 32768, offset: [0, 8192], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 12288, offset: [6553, 7782], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 1228, first_only: true },
    ],
    &[],
    &[],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
        EffectEvent { place: [410828, -40960, -571801], inner: 8192, outer: 40960, offset: [0, 8192], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: -8192, fade: 1, rate: 122, first_only: true },
        EffectEvent { place: [410828, 0, -571801], inner: 8192, outer: 40960, offset: [0, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: -8192, fade: 1, rate: 122, first_only: true },
        EffectEvent { place: [410828, -40960, -563609], inner: 8192, outer: 40960, offset: [0, 8192], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: -8192, fade: 1, rate: 122, first_only: false },
        EffectEvent { place: [410828, 0, -563609], inner: 8192, outer: 40960, offset: [0, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: -8192, fade: 1, rate: 122, first_only: false },
    ],
    &[],
    &[],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
        EffectEvent { place: [572211, 0, -407961], inner: 4096, outer: 32768, offset: [0, 16384], scale: [2048, 4096], shape: Shape::Ring, kind: 1, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [572211, -40960, -407961], inner: 4096, outer: 32768, offset: [0, 8192], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: true },
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 32768, offset: [0, 0], scale: [2048, 4096], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 122, first_only: false },
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 12288, offset: [6553, 8192], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 1228, first_only: true },
    ],
    &[],
    &[],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 32768, offset: [0, 0], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 409, first_only: false },
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 12288, offset: [4096, 6144], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 1228, first_only: true },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 32768, offset: [0, 0], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 409, first_only: false },
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 12288, offset: [4096, 6144], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 1228, first_only: true },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 32768, offset: [0, 0], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 409, first_only: false },
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 12288, offset: [4096, 6144], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 1228, first_only: true },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 32768, offset: [0, 0], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 409, first_only: false },
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 12288, offset: [4096, 6144], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 1228, first_only: true },
    ],
    &[
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 32768, offset: [0, 0], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 409, first_only: false },
        EffectEvent { place: [572211, -40960, -407961], inner: 0, outer: 12288, offset: [4096, 6144], scale: [2048, 6144], shape: Shape::Ring, kind: 0, drift: 0, fade: 0, rate: 1228, first_only: true },
    ],
    &[],
    &[],
    &[],
    &[
        EffectEvent { place: [0, 0, 0], inner: 0, outer: 0, offset: [0, 0], scale: [0, 0], shape: Shape::Ring, kind: 99, drift: 0, fade: 0, rate: 0, first_only: true },
    ],
    &[],
];

