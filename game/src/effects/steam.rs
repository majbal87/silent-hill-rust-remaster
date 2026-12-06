// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map's steam (Version 1's and Version 2's gfx/fx/steam.rs; the smoke of the melting hand in map 1_s01, the park's
//! in map 6_s04): puffs rising from a patch of ground, drifting out from its middle and fading as they rise; as the
//! map's step thickens the steam (up to a quarter turn) they rise less far, fade, and stop coming back.
//!
//! `start` takes the first free slots, each waiting (kind 13) a share of the rise time, so the puffs come one after
//! another. A waiting slot's wait runs down (`step_waiting`); then it starts as a puff (kind 14, unless the steam is
//! held) at a random place in the patch (a circle, or a square), with one of the three pictures. A puff (`step_puff`)
//! rises, drifts out, ages by the drift and the rise, is drawn; at its end it starts over, or goes once the steam's
//! delay is over.
//!
//! The rules run as the game's order has them (the look is made before the puff moves where the game's drawing reads
//! it so, the random draws in order). The hand-over draws the puff as the step left it: a sprite of the blood's picture
//! in its colour row 4 (the steam's texels in `pictures3d`), added, a light of HDR's alone (`SMOKE_LIGHT`).
//!
//! The fixed numbers, and who decided them: the kinds, 0.8-1.2 of a second per second of wait, the three pictures, the
//! smaller first eighth of a puff's life, the fade: the game's. The steam's values (patch, height, speed) are the
//! map's own (the map's script sets them before `start`).

use engine::scene::{self, Blend, Id, Shape};

use crate::World;
use crate::maths;
use crate::records::pictures3d::STEAM;

use super::map_fx::{SMOKE_ON, div, item, mul12, rem};
use super::slots::{Frame, Slot};

/// HDR's name for the light of the map's smoke and steam puffs (engine::hdr `KINDS`): the blood picture's smoke row
/// added, the map's steam here. A light of HDR's alone (`Frame::hand_light`): with HDR off, and with its Glow 0, nothing
/// of the picture changes. (The gun's smoke, gunfire.rs, is not one: as a light layer it changes under HDR at Glow 0.)
pub const SMOKE_LIGHT: &str = "smoke";

/// The slot kinds: waiting to become a puff, a puff.
pub const WAITING: u8 = 13;
pub const PUFF: u8 = 14;

/// A puff's age at its end, and the part of its life it is drawn smaller in (the game's numbers).
const OLD: i32 = 4096;
const SMALL_UNTIL: i32 = 0x200;

/// The steam: the map's own values, the map's script sets them before `start`. `square`: the patch is a square (a
/// round one otherwise); `puff_size`: a puff's half width on the screen at one metre; `held`: a waiting slot stays
/// waiting; `slots`: how many it takes; `top`, `base`: how high they rise from where (4096ths of a metre); `radius`: the
/// patch's; `rise`: how fast; `rate`: how fast it thickens and `thickness` how thick it is (a quarter turn at the end);
/// `depth_bias`: how much nearer it is drawn; `middle_x`, `middle_z`: the patch's middle; `delay`: its wait before it
/// thickens (4.12 seconds).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Steam {
    pub square: bool,
    pub puff_size: u8,
    pub held: bool,
    pub slots: i16,
    pub top: i16,
    pub base: i16,
    pub radius: i16,
    pub rise: i16,
    pub rate: i16,
    pub thickness: i16,
    pub depth_bias: i16,
    pub middle_x: i32,
    pub middle_z: i32,
    pub delay: i32,
}

/// A puff (an effect slot): its kind, its place from the patch's middle (4096ths of a metre, the height as the game
/// holds it), its picture (0-2), its age (4.12, to 1.0; while waiting, its wait) and what the hand-over reads of it
/// this step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Puff {
    pub kind: u8,
    pub x: i32,
    pub y: i16,
    pub z: i32,
    pub picture: u8,
    pub age: i32,
    shown: Option<Shown>,
}

/// What the hand-over reads: the puff's place, its half width (256ths of a metre, in 4096ths) and its shade.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Shown {
    at: [i32; 3],
    half: i32,
    shade: u8,
}

/// How long a puff takes to rise its whole way (4.12 seconds).
fn rise_time(s: &Steam) -> i32 {
    div((s.top as i32).wrapping_sub(s.base as i32) << 12, s.rise as i32)
}

/// The steam started: up to `slots` free slots from the start of the list waiting, the first the longest (a share of
/// the rise time), the thickness back to 0, the map's smoke step on (steam.rs:121-140).
pub fn start(w: &mut World) {
    let s = w.effects.map_fx.steam;
    let mut left = s.slots as i32;
    for slot in w.effects.slots.list.iter_mut() {
        if *slot != Slot::Free {
            continue;
        }
        let rise = div((s.top as i32).wrapping_sub(s.base as i32).wrapping_mul(1 << 12), s.rise as i32);
        *slot = Slot::Puff(Puff { kind: WAITING, age: div(rise.wrapping_mul(left), s.slots as i32), ..Puff::default() });
        left -= 1;
        if left == 0 {
            break;
        }
    }
    w.effects.map_fx.steam.thickness = 0;
    w.effects.map_fx.systems |= SMOKE_ON;
}

/// The steam stopped: its slots freed and the map's smoke step off (map 6_s04's end of it).
pub fn stop(w: &mut World) {
    for slot in &mut w.effects.slots.list {
        if matches!(slot, Slot::Puff(_)) {
            *slot = Slot::Free;
        }
    }
    w.effects.map_fx.systems &= !SMOKE_ON;
}

/// Every puff's height moved by `by` (4096ths of a metre; map 6_s04 carries the steam so with its source).
pub fn shift_heights(w: &mut World, by: i32) {
    for slot in &mut w.effects.slots.list {
        if let Slot::Puff(p) = slot
            && p.kind == PUFF
        {
            p.y = p.y.wrapping_sub(by as i16);
        }
    }
}

/// The map's smoke step (effects.rs:497-505): the steam's delay runs down; then it thickens, up to a quarter turn.
pub fn run(w: &mut World, f: &Frame) {
    let s = &mut w.effects.map_fx.steam;
    if s.delay > 0 {
        s.delay = s.delay.wrapping_sub(f.delta_time).max(0);
    } else {
        let thicker = ((f.delta_time as i64 * s.rate as i64) >> 12) as i32;
        s.thickness = thicker.wrapping_add(s.thickness as i32) as i16;
        s.thickness = (s.thickness as i32).min(1024) as i16;
    }
}

/// Puff `p` started over (steam.rs:144-169): a puff unless the steam is held, at a random place in the patch (round:
/// within its radius; square: within it along x and z), at its base, a random picture, age 0.
fn respawn(w: &mut World, p: &mut Puff) {
    let s = w.effects.map_fx.steam;
    if !s.held {
        p.kind = PUFF;
    }
    if !s.square {
        let out = rem(w.random.next_15_bits(), s.radius as i32) as i16 as i32;
        let angle = (w.random.next_15_bits() as u32 % 4096) as i32;
        p.x = out.wrapping_mul(maths::cos(&w.data, angle)) >> 12;
        p.z = out.wrapping_mul(maths::sin(&w.data, angle)) >> 12;
    } else {
        let radius = s.radius as i32;
        p.x = rem(w.random.next_15_bits(), radius * 2) - radius;
        p.z = rem(w.random.next_15_bits(), radius * 2) - radius;
    }
    p.y = s.base;
    p.picture = (w.random.next_15_bits() % 3) as u8;
    p.age = 0;
}

/// Waiting slot `i`'s wait run down (at 0.8-1.2 a second); once past the rise time it starts as a puff.
pub fn step_waiting(w: &mut World, f: &Frame, i: usize) {
    let Slot::Puff(mut p) = w.effects.slots.list[i] else { return };
    let step = mul12(f.delta_time, w.random.next_15_bits() % 1638 + 3276);
    p.age = p.age.wrapping_add(step);
    p.shown = None;
    if rise_time(&w.effects.map_fx.steam) < p.age {
        respawn(w, &mut p);
    }
    w.effects.slots.list[i] = Slot::Puff(p);
}

/// Puff `i` stepped (steam.rs:186-263's rules, in its order): dimmer as it ages and as the steam thickens, it rises,
/// drifts out from the middle at random (more the farther out), and ages by the drift and the rise (faster as the
/// steam thickens: it rises less far). When its age passes 1.0, or the steam is whole, it starts over, or goes once the
/// steam's delay is over, more likely the thicker the steam; a puff that starts over is not shown this step.
pub fn step_puff(w: &mut World, f: &Frame, i: usize) {
    let Slot::Puff(mut p) = w.effects.slots.list[i] else { return };
    let s = w.effects.map_fx.steam;
    let left = 0x40 - (p.age >> 6);
    let shade = if left >= 0 {
        let fading = 0x400 - (s.thickness as i32 * 2).min(0x400);
        mul12(left, fading * 4)
    } else {
        0
    };
    let (x6, z6) = (p.x >> 6, p.z >> 6);
    let dt = f.delta_time;
    p.y = (p.y as i32).wrapping_add(mul12(dt, s.rise as i32)) as i16;
    let out = (maths::sqrt(x6.wrapping_mul(x6).wrapping_add(z6.wrapping_mul(z6)) as u32) as i32) << 10;
    let spread = mul12(out, s.radius as i32);
    let drift = rem(w.random.next_15_bits(), spread) - (spread >> 2);
    let drift = mul12(dt, drift) >> 1;
    let away = maths::atan2(p.x, p.z);
    p.x = p.x.wrapping_add(drift.wrapping_mul(maths::cos(&w.data, away)) >> 12);
    p.z = p.z.wrapping_add(drift.wrapping_mul(maths::sin(&w.data, away)) >> 12);
    p.age = p.age.wrapping_add(drift.max(0));
    // It ages by its rise too: faster as the steam thickens (it can rise less far).
    let by_rise = {
        let height = (maths::cos(&w.data, s.thickness as i32).wrapping_mul(s.top as i32) >> 12) - s.base as i32;
        div(mul12(dt, s.rise as i32).wrapping_mul(1 << 12), height)
    };
    p.age = p.age.wrapping_add(by_rise.max(0));

    if p.age > OLD || s.thickness == 0x400 {
        if s.delay == 0 && maths::cos(&w.data, s.thickness as i32) < (w.random.next_15_bits() as u32 % 4096) as i32 {
            w.effects.slots.list[i] = Slot::Free;
            return;
        }
        respawn(w, &mut p);
        p.shown = None;
        w.effects.slots.list[i] = Slot::Puff(p);
        return;
    }

    let half = if p.age < SMALL_UNTIL { (s.puff_size as i32).wrapping_mul(p.age * 4 + 0x800) } else { (s.puff_size as i32) << 12 };
    let at = [p.x.wrapping_add(s.middle_x), p.y as i32, p.z.wrapping_add(s.middle_z)];
    p.shown = Some(Shown { at, half, shade: shade as u8 });
    w.effects.slots.list[i] = Slot::Puff(p);
}

/// Puff `i` handed over, as the step left it: a sprite of its half width each way, its shade added, the picture's row by
/// its picture; none where it was not shown.
pub fn hand_over(w: &World, i: usize, p: &Puff, scene: &mut scene::Frame) {
    let Some(shown) = p.shown else { return };
    let side = shown.half as f32 / 4096.0 / 256.0 * 2.0;
    let row = (p.picture as f32) * 32.0 + 160.0;
    let (l, r) = (224.0, 255.0);
    let places = [[l, row], [r, row], [l, row + 31.0], [r, row + 31.0]];
    let shape = Shape::Sprite { place: engine::scene::place_from_4096ths(shown.at), size: [side, side], places, from_corner: false };
    let mut it = item(Id::of(super::ids::STEAM, i as u64), shape, STEAM, [shown.shade; 3], Blend::Add);
    // The game's own bias for it (map 6_s04's); it reads a depth, so it moves the depth only.
    it.nearer = engine::scene::metres_from_256ths(w.effects.map_fx.steam.depth_bias as i32);
    scene.hand_light(it, SMOKE_LIGHT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::slots;

    fn sine() -> Vec<i16> {
        (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect()
    }

    fn world() -> World {
        let mut w = World::default();
        w.data = std::sync::Arc::new(crate::data::GameData { sine: sine(), ..Default::default() });
        w.effects.slots.reset_to(300);
        w.effects.map_fx.steam = Steam {
            square: false,
            puff_size: 0x20,
            held: false,
            slots: 0x96,
            top: -6144,
            base: -4096,
            radius: 0x2E1,
            rise: -1638,
            rate: 0x51,
            thickness: 0,
            depth_bias: 0,
            middle_x: -242483,
            middle_z: 407552,
            delay: 12288,
        };
        w.random.seed = 0x1234_5678;
        w.clock.delta_time = 136;
        w
    }

    fn frame(w: &mut World) -> slots::Frame {
        slots::begin(w)
    }

    /// The first free slots wait, the first the longest, each a share of the rise time; a taken slot is passed.
    #[test]
    fn start_takes_the_first_free_slots() {
        let mut w = world();
        w.effects.map_fx.steam.slots = 4;
        w.effects.slots.list[1] = Slot::Other(1);
        start(&mut w);
        let rise = div(-2048 << 12, -1638);
        let waits: Vec<i32> = [0, 2, 3, 4]
            .iter()
            .map(|&i| {
                let Slot::Puff(p) = w.effects.slots.list[i] else { panic!("slot {i}") };
                assert_eq!(p.kind, WAITING);
                p.age
            })
            .collect();
        assert_eq!(waits, [4, 3, 2, 1].map(|n| div(rise * n, 4)));
        assert_eq!(w.effects.slots.list[5], Slot::Free);
        assert_eq!(w.effects.map_fx.systems & SMOKE_ON, SMOKE_ON);
    }

    /// A waiting slot's wait runs at 0.8-1.2 of the frame's time and starts it as a puff past the rise time, at the
    /// base, with a random picture; a held steam keeps it waiting.
    #[test]
    fn waiting_slots_become_puffs() {
        let mut w = world();
        w.effects.slots.list[0] = Slot::Puff(Puff { kind: WAITING, age: 0, ..Puff::default() });
        let f = frame(&mut w);
        let before = w.random.clone().next_15_bits();
        step_waiting(&mut w, &f, 0);
        let Slot::Puff(p) = w.effects.slots.list[0] else { panic!() };
        assert_eq!((p.kind, p.age), (WAITING, mul12(136, before % 1638 + 3276)));
        w.effects.slots.list[0] = Slot::Puff(Puff { kind: WAITING, age: 0x7FFF_0000, ..Puff::default() });
        step_waiting(&mut w, &f, 0);
        let Slot::Puff(p) = w.effects.slots.list[0] else { panic!() };
        assert_eq!((p.kind, p.y, p.age), (PUFF, -4096, 0));
        assert!(p.picture < 3);
        assert!(p.x * p.x + p.z * p.z <= 0x2E1 * 0x2E1 * 2);
    }

    /// The steam thickens only after its delay, up to a quarter turn.
    #[test]
    fn the_step_thickens_after_the_delay() {
        let mut w = world();
        let f = frame(&mut w);
        run(&mut w, &f);
        assert_eq!((w.effects.map_fx.steam.delay, w.effects.map_fx.steam.thickness), (12288 - 136, 0));
        w.effects.map_fx.steam.delay = 100;
        run(&mut w, &f);
        assert_eq!(w.effects.map_fx.steam.delay, 0);
        run(&mut w, &f);
        assert_eq!(w.effects.map_fx.steam.thickness, ((136i64 * 0x51) >> 12) as i16);
        w.effects.map_fx.steam.thickness = 1020;
        w.effects.map_fx.steam.rate = 0x7FFF;
        run(&mut w, &f);
        assert_eq!(w.effects.map_fx.steam.thickness, 1024);
    }

    /// A puff rises and ages; the draw's shade and half width are the game's sums; one past its age starts over (delay
    /// not over) and is not shown that step, and goes once the steam thickens with the delay over.
    #[test]
    fn a_puff_rises_and_starts_over() {
        let mut w = world();
        w.effects.slots.list[0] = Slot::Puff(Puff { kind: PUFF, x: 512, y: -4096, z: 256, age: 0x100, ..Puff::default() });
        let f = frame(&mut w);
        let mut scene = scene::Frame::default();
        step_puff(&mut w, &f, 0);
        let Slot::Puff(p) = w.effects.slots.list[0] else { panic!() };
        assert_eq!(p.y as i32, -4096 + mul12(136, -1638));
        assert!(p.age > 0x100);
        let s = p.shown.expect("shown");
        assert_eq!(s.shade, mul12(0x40 - (0x100 >> 6), 0x400 * 4) as u8);
        assert_eq!(s.at[1], p.y as i32);
        hand_over(&w, 0, &p, &mut scene);
        let [it] = scene.items.as_slice() else { panic!() };
        assert_eq!((it.blend, it.picture.as_str()), (Blend::Add, "pictures3d/blood_4"));
        w.effects.slots.list[0] = Slot::Puff(Puff { kind: PUFF, age: 0x1100, ..Puff::default() });
        step_puff(&mut w, &f, 0);
        let Slot::Puff(p) = w.effects.slots.list[0] else { panic!() };
        assert_eq!((p.kind, p.age, p.shown), (PUFF, 0, None), "starts over while the delay runs");
        w.effects.map_fx.steam.delay = 0;
        w.effects.map_fx.steam.thickness = 0x400;
        w.effects.slots.list[0] = Slot::Puff(Puff { kind: PUFF, ..Puff::default() });
        step_puff(&mut w, &f, 0);
        assert_eq!(w.effects.slots.list[0], Slot::Free, "the whole steam goes with its delay over");
    }
}
