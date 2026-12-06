// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The lighter's flame in Harry's right hand (the alley in the opening), drawn while the lighting's preset uses the
//! lighter: a flickering picture at a point jittered round the lighter.
//!
//! The rules (`step`, the last part of the environment's step): each step that time passes the flicker moves on and
//! eight new random numbers are drawn; where the game's own test sees the flame (its depth, from the view of Harry's
//! right hand), the flicker is cut short at random and wraps. The hand-over (`hand_over`) only reads: a decal facing
//! the camera round the flame's point, its corners jittered, in the flicker's shade, added.
//!
//! Facts: V2 gfx/env.rs:1435-1442 (the flame's picture read through the game's file queue), :1448-1520 (the flame:
//! the jitter, the point (1, -7, 33) on bone 10, the depth test, the flicker, the shade 48 up, the corners 51 round
//! with their jitter, texels u 128-191, v 0-63 of its page: the whole picture, added); :1058 (run last in the
//! environment's step when the preset's flags use the lighter).

use engine::Services;
use engine::scene::{self, Blend, Id, Item, Shape, place_from_256ths, tint_from_bytes};

use crate::World;
use crate::environment::USE_LIGHTER;
use crate::files::Asked;
use crate::maths::{self, Transform, Vector, depth as held_depth};
use crate::records::pictures3d::{self, FLAME};

/// Harry's bone the lighter is held in: the right hand.
const RIGHT_HAND: usize = 10;

/// The flame's point on the hand (256ths of a metre), before its jitter.
const POINT: Vector = [1, -7, 33];

/// How far the flame's corners reach round its point (256ths of a metre, seen from the camera), before their jitter.
const REACH: i32 = 51;

/// How far in front of the flame's point a surface may stand and still be drawn over by it (metres, in depth only;
/// the lead's decision, Nov 7). The game sorts the flame as one primitive, two of its depth steps in front of its point
/// (V2 env.rs: its entry, its depth over 2 less 2), and the walls and pipes the hand holds it by as whole primitives
/// too, so near the hand the flame shows over them; our depth is per pixel, so the flame is drawn over what stands up
/// to Harry's reach in front of it, and depth-tested as anything else beyond that.
const NEARER: f32 = 0.5;

/// How much nearer than its point the game lays the flame in its order (metres): two of its table's entries (V1
/// gfx/env.rs:1375, its entry its depth over 2 less 2). Its order alone: `NEARER` is its depth's.
const ORDERED_NEARER: f32 = 2.0 / 32.0;

/// The flame's texels: the whole picture.
const PLACES: [[f32; 2]; 4] = [[0.0, 0.0], [63.0, 0.0], [0.0, 63.0], [63.0, 63.0]];

/// The lighter: the flicker, the step's eight random numbers, the flame's place in the world (256ths of a metre), the
/// step it was seen on; its picture asked through the game's file queue and whether it is in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lighter {
    pub flicker: u32,
    pub random: [i16; 8],
    pub place: Vector,
    pub shown: Option<u32>,
    pub asked: Option<Asked>,
    pub picture_in: bool,
}

/// The flame's picture asked through the game's file queue, in its place there (the queue's length is a rule input).
pub fn read_flame(w: &mut World, s: &mut Services<'_>) {
    w.effects.lighter.asked = Some(w.files.request_record::<engine::assets::Picture>(s.loads, &format!("pictures3d/{FLAME}")));
}

/// The flame's picture taken in once its request is done (the engine loads its own copy by name).
pub fn take_picture(w: &mut World, s: &mut Services<'_>) {
    let l = &mut w.effects.lighter;
    let Some(asked) = l.asked else { return };
    if !w.files.is_done(asked.number) {
        return;
    }
    l.asked = None;
    l.picture_in = s.loads.take::<engine::assets::Picture>(asked.load).is_some_and(|p| pictures3d::is_in(&p));
}

/// The jitter of random number `r`: its low 12 bits, signed, times 5 over 4096 (-3 to 2).
fn jitter(r: i16) -> i32 {
    ((r as i32) << 20 >> 20).wrapping_mul(5) >> 12
}

/// The lighter's step, run last in the environment's step (V2 env.rs:1058): nothing unless the current preset uses the
/// lighter. Time passing moves the flicker on by 8 and draws eight random numbers; the flame's point on Harry's right
/// hand, jittered, seen from the camera: where the game's test sees it (its depth over 4 past 32, and nearer than the
/// game's far limit), the flicker is cut short one time in about seven and wraps past 32.
pub fn step(w: &mut World) {
    if w.environment.current.preset.flags & USE_LIGHTER == 0 {
        return;
    }
    if w.clock.delta_time != 0 {
        let l = &mut w.effects.lighter;
        l.flicker = l.flicker.wrapping_add(8);
        for i in 0..8 {
            w.effects.lighter.random[i] = w.random.next_15_bits() as i16;
        }
    }
    let random = w.effects.lighter.random;
    let point = [jitter(random[0]) + POINT[0], POINT[1], jitter(random[1]) + POINT[2]];
    w.harry.bones.fit(RIGHT_HAND + 1);
    let hand = w.harry.bones.world(RIGHT_HAND);
    let z = held_depth(w.view.view_of(&hand).apply(point)[2]) >> 2;
    let l = &mut w.effects.lighter;
    let size = z.wrapping_mul(4);
    let far = ((z >> 1) - 2).max(0);
    if !(size > 128 && far < 2047) {
        l.shown = None;
        return;
    }
    let r = random[2] as i32;
    if r & 0xFFF >= 3482 {
        l.flicker = l.flicker.wrapping_sub((16 + (r & 0xF)) as u32);
    }
    if l.flicker >= 33 {
        l.flicker = 0;
    }
    l.place = hand.apply(point);
    l.shown = Some(w.clock.ticks);
}

/// The flame handed over on a step its rules saw it, once its picture is in: a decal facing the camera round its
/// place, each corner 51 out (less or more by its jitter), in the flicker's shade 48 up, added.
pub fn hand_over(w: &World, scene: &mut scene::Frame) {
    let l = &w.effects.lighter;
    if l.shown != Some(w.clock.ticks) || !l.picture_in {
        return;
    }
    let d = [0, 1, 2, 3].map(|i| (l.random[3 + i] as i32 & 0xF) - 8);
    let offsets = [
        (d[0] - REACH, d[2] - REACH),
        (d[1] + REACH, d[3] - REACH),
        (-REACH - d[1], REACH - d[3]),
        (REACH - d[0], REACH - d[2]),
    ];
    let camera: &Transform = &w.view.camera_world;
    let corners = offsets.map(|(x, y)| {
        let across = maths::rotate(&camera.rotation, [x, y, 0]);
        place_from_256ths(std::array::from_fn(|k| l.place[k].wrapping_add(across[k])))
    });
    let shade = l.flicker.wrapping_add(48) as u8;
    scene.hand_item(Item {
        id: Id::of(super::ids::FLAME, 0),
        shape: Shape::Decal { corners, places: PLACES },
        picture: crate::map::meshes::picture(FLAME),
        colour: tint_from_bytes([shade; 3]),
        blend: Blend::Add,
        // A tinted textured quad, drawn with the game's dither on (V2 env.rs: its code 0x2E): dithered.
        dither: true,
        mark: None,
        bands: None,
        lit: false,
        nearer: NEARER,
        ordered_at: None,
        ordered_nearer: Some(ORDERED_NEARER),
        layer: 0,
        cut: false,
        flame: false,
        light: Some("lighter"),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::environment::DARK;
    use crate::maths::Random;

    const ONE: [[i32; 3]; 3] = [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]];

    /// Harry's right hand 2 m ahead of the camera at the origin looking along z, the lighter's preset on, its picture
    /// in.
    fn world() -> World {
        let mut w = World::default();
        w.environment.current.preset.flags = USE_LIGHTER | DARK;
        w.view.set_camera(Transform { rotation: ONE, translation: [0; 3] });
        w.harry.bones.fit(RIGHT_HAND + 1);
        for bone in &mut w.harry.bones.list {
            bone.local.rotation = ONE;
        }
        w.harry.bones.list[RIGHT_HAND].local.translation = [0, 0, 512];
        w.random = Random { seed: 0x1234_5678 };
        w.clock.delta_time = 136;
        w.effects.lighter.picture_in = true;
        w
    }

    /// A step: eight random numbers drawn, the flicker 8 on (or cut short and wrapped), the flame placed on the hand
    /// with its jitter and seen; the hand-over a decal round it in the flicker's shade 48 up.
    #[test]
    fn a_step_flickers_and_hands_over_the_flame() {
        let mut w = world();
        let mut random = w.random.clone();
        let drawn: [i16; 8] = std::array::from_fn(|_| random.next_15_bits() as i16);
        step(&mut w);
        let l = &w.effects.lighter;
        assert_eq!((l.random, w.random.seed), (drawn, random.seed));
        let mut flicker = 8u32;
        if drawn[2] as i32 & 0xFFF >= 3482 {
            flicker = flicker.wrapping_sub(16 + (drawn[2] as u32 & 0xF));
        }
        let flicker = if flicker >= 33 { 0 } else { flicker };
        assert_eq!(l.flicker, flicker);
        let hand = w.harry.bones.world(RIGHT_HAND);
        assert_eq!(l.place, hand.apply([jitter(drawn[0]) + 1, -7, jitter(drawn[1]) + 33]));
        let mut frame = scene::Frame::default();
        hand_over(&w, &mut frame);
        let [item] = frame.items.as_slice() else { panic!("one flame") };
        assert_eq!((item.blend, item.picture.as_str().trim_start_matches("pictures3d/"), item.colour), (Blend::Add, FLAME, tint_from_bytes([(flicker + 48) as u8; 3])));
        let Shape::Decal { corners, places } = item.shape else { panic!() };
        let d0 = (drawn[3] as i32 & 0xF) - 8;
        let d2 = (drawn[5] as i32 & 0xF) - 8;
        let at = l.place;
        assert_eq!(corners[0], place_from_256ths([at[0] + d0 - 51, at[1] + d2 - 51, at[2]]));
        assert_eq!(places, PLACES);
    }

    /// No time passing: no random number drawn, the flicker as it was; a flame too near the eye is not seen (the
    /// flicker kept) and not handed over; no lighter in the preset: nothing at all.
    #[test]
    fn paused_near_or_unused() {
        let mut w = world();
        w.clock.delta_time = 0;
        let seed = w.random.seed;
        step(&mut w);
        assert_eq!((w.random.seed, w.effects.lighter.random), (seed, [0; 8]));
        let mut w = world();
        w.harry.bones.list[RIGHT_HAND].local.translation = [0, 0, 64];
        w.effects.lighter.flicker = 40;
        step(&mut w);
        assert_eq!((w.effects.lighter.flicker, w.effects.lighter.shown), (48, None));
        let mut frame = scene::Frame::default();
        hand_over(&w, &mut frame);
        assert!(frame.items.is_empty());
        let mut w = world();
        w.environment.current.preset.flags = DARK;
        let seed = w.random.seed;
        step(&mut w);
        assert_eq!((w.random.seed, w.effects.lighter), (seed, Lighter { picture_in: true, ..Lighter::default() }));
    }
}
