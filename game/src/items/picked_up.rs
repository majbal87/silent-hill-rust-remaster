// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The item Harry picks up, shown turning in front of the camera while he is asked to take it (facts: the
//! translation's items/display.rs `show_picked_up` and `animate_pickup`, items/files.rs `read_picked_up_model`): it
//! grows to full size over a quarter of a second, then turns at half a turn a second. Whether it has finished growing
//! decides when the question shows, so the growth is a rule; the hand-over draws the item's model in the second 3D
//! view (E3) by these values.

use crate::World;

/// Half the full scale (4.12): the growth ends there.
const HALF_SCALE: i32 = 2048;
const FULL_SCALE: i32 = 4096;

/// The growth's steps: growing, full size on the next frame, shown.
pub const GROWING: i32 = 0;
pub const FULL_NEXT: i32 = 1;
pub const SHOWN: i32 = 2;

/// Where the item is shown, in the camera's space (256 units a metre): centred, a quarter of a metre down, 32.69
/// metres away.
pub const PLACE: [i32; 3] = [0, 64, -8368];

/// The item picked up as shown: the item (0: none yet), its growth's step, half its scale while it grows (4.12, up to
/// 0.5), its scale (4.12), whether it is tilted as the item is shown (from the first growing frame on), and its turn
/// about the up axis (4096 a turn); the step it was last drawn on (the game draws it on the frames it animates it) and
/// its turn as drawn then (before that frame's turn on).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PickedUp {
    pub item: u8,
    pub step: i32,
    pub half_scale: i32,
    pub scale: i32,
    pub tilted: bool,
    pub turn: i16,
    pub drawn_at: Option<u32>,
    pub drawn_turn: i16,
}

/// Shows `item` alone, just picked up: unturned and full size, its growth from the start.
pub fn show(w: &mut World, item: u8) {
    w.items.picked_up = PickedUp { item, scale: FULL_SCALE, ..PickedUp::default() };
}

/// One frame of the item picked up: while it grows its scale is twice the half scale it had (and it is tilted, its
/// turn from 0); once grown, full size the next frame. The half scale grows by twice the frame's raw time. It is drawn
/// as it is now (the hand-over's: `items::view`), then it turns by half the frame's raw time. Whether it has finished
/// growing.
pub fn animate(w: &mut World) -> bool {
    let dt = w.clock.delta_time_raw;
    let p = &mut w.items.picked_up;
    match p.step {
        GROWING => {
            if p.half_scale >= HALF_SCALE {
                p.step = FULL_NEXT;
            }
            p.scale = (p.half_scale << 12) >> 11;
            p.tilted = true;
            p.turn = 0;
        }
        FULL_NEXT => {
            p.scale = FULL_SCALE;
            p.step = SHOWN;
        }
        _ => {}
    }
    p.half_scale = p.half_scale.wrapping_add(dt.wrapping_mul(2)).clamp(0, HALF_SCALE);
    (p.drawn_at, p.drawn_turn) = (Some(w.clock.ticks), p.turn);
    p.turn = p.turn.wrapping_add((dt >> 1) as i16);
    p.step > GROWING
}

/// The file of `item`'s model as picked up (the items' folder's `UNQxx` files, mostly xx the item's number in hex): the
/// health drink's and the first aid kit's are swapped, the sewer exit key has the sewer key's, the channeling stone
/// its own, the turtle's plate after the other three, the hammer, chainsaw and axe theirs, the rock drill its own; an
/// item without one has the first aid kit's. The game's own file numbers.
pub fn model_file(item: u8) -> i32 {
    let item = item as i32;
    match item {
        32 => 1516,
        34 => 1517,
        65..=85 => 1457 + item,
        87 => 1534,
        88 => 1543,
        96..=102 => 1449 + item,
        103 => 1555,
        104..=106 => 1448 + item,
        107..=110 => 1449 + item,
        112..=129 => 1448 + item,
        130 => 1581,
        132 | 133 => 1446 + item,
        134 => 1582,
        135 => 1580,
        160..=163 => 1423 + item,
        192..=194 => 1395 + item,
        224..=226 => 1366 + item,
        _ => 1515,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At 30 frames a second (a raw time of 136 a frame) the item grows for 8 frames (0, 272, ... 1904 doubled), is
    /// full size on the 9th and 10th, shown from then; the question waits for the 9th (the first not growing).
    #[test]
    fn growing_then_turning() {
        let mut w = crate::items::testing::world();
        w.clock.delta_time_raw = 136;
        show(&mut w, 32);
        assert_eq!((w.items.picked_up.scale, w.items.picked_up.step), (4096, GROWING));
        let mut scales = Vec::new();
        let mut frames = 0;
        while !animate(&mut w) {
            scales.push(w.items.picked_up.scale);
            frames += 1;
            assert!(frames < 30);
        }
        assert_eq!(scales, [0, 544, 1088, 1632, 2176, 2720, 3264, 3808]);
        // The 9th frame: half scale 2048 reached, full size next.
        let p = w.items.picked_up;
        assert_eq!((frames, p.step, p.scale, p.turn), (8, FULL_NEXT, 4096, 68));
        assert_eq!((p.drawn_at, p.drawn_turn), (Some(w.clock.ticks), 0), "drawn unturned, then turned on");
        assert!(animate(&mut w));
        assert_eq!((w.items.picked_up.step, w.items.picked_up.turn), (SHOWN, 136));
    }

    /// The model files by the game's numbering.
    #[test]
    fn model_files() {
        assert_eq!((model_file(32), model_file(33), model_file(34)), (1516, 1515, 1517));
        assert_eq!((model_file(160), model_file(192), model_file(224), model_file(128)), (1583, 1587, 1590, 1576));
        assert_eq!((model_file(0), model_file(131)), (1515, 1515));
    }
}
