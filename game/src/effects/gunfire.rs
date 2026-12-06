// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Gunfire (the translation's gfx/fx/gunfire.rs; decision BLOOD's shared slots): a shot puts a muzzle flash (slot
//! kinds 15-19, by the gun) and a few puffs of smoke (kinds 20-22) at the gun's muzzle; the chainsaw and the rock
//! drill only smoke.
//!
//! The flash follows the gun: each step it is placed at the muzzle again from its shooter's hand bone (Harry's, or the
//! bones its kind's characters share for Kaufmann's and Cybil's shots); its first step lights the scene (the
//! environment's flash), and it ends after 0.05 s (the rifle's 0.04 s, Kaufmann's 0.03 s). The smoke ages at a random
//! 0.8-1.2 of the step's time, faster in the wind, and ends after 0.4 s (the rifle's 0.35 s); once grown a little it
//! drifts its own way at 0.1 m/s and with the wind (a quarter of it in the rain, half in snow, else two thirds).
//!
//! The hand-over shows the flash as six blades turning round the barrel, added, and each puff as a square growing and
//! fading, added, in the blood picture's colour rows (the flash row 3, the smoke row 4; fogged smoke drawn twice, through
//! the fogged colour's shape first).
//!
//! What changed from the original, and why: the original stopped a puff's drift while it was off the screen (its
//! drawing returned before the drift): a screen test reaching the rules, removed, so the smoke drifts the same seen or
//! not. Each flash follows the shooter that fired it (the original kept one shooter for all of Harry's and the
//! enemies' flashes and one for the other characters', so a second shooter moved the first one's flash). The places
//! kept whole (the original held a flash's and a puff's height in 16 bits: the console's memory).
//! docs/notes/differences-from-the-original.md.
//!
//! The fixed numbers, and who decided them: the muzzles' places on the hand, the flashes' and the puffs' lives, the
//! three puffs (the shotgun's five), 1/16 metre round the muzzle, 0.8-1.2, the drift's speed and start, the wind's
//! shares: the game's.

use engine::scene::{self, Blend, Id, Item, Mark, Shape};

use crate::World;
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::maths::{self, Order, Vector};
use crate::records::pictures3d::{BLOOD_SHAPE, GUNFIRE, STEAM};

use super::ids;
use super::map_fx::{div, item, view_depth};
use super::slots::{Frame, Slot};

/// The hand bone a muzzle is placed on.
const HAND: usize = 10;

/// The weapon attacks that fire: the handgun, the hunting rifle, the shotgun, the chainsaw and the rock drill (a tap),
/// Kaufmann's and Cybil's guns.
const HANDGUN: i32 = 32;
const HUNTING_RIFLE: i32 = 33;
const SHOTGUN: i32 = 34;
const CHAINSAW: i32 = 5;
const ROCK_DRILL: i32 = 2;
const KAUFMANN_GUN: i32 = 70;
const CYBIL_GUN: i32 = 63;

/// Whose hand a gun is in: Harry's, or a character kind's (its characters share their bones).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shooter {
    #[default]
    Harry,
    Kind(i32),
}

/// A muzzle flash: its gun's kind (15 the handgun's, 16 the shotgun's, 17 the rifle's, 18 Kaufmann's, 19 Cybil's), who
/// fired it, mirrored or not, its turn, its tilt and heading, its age (4.12 seconds) and its place (4096ths of a
/// metre).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flash {
    pub kind: u8,
    pub shooter: Shooter,
    pub mirrored: bool,
    pub turn: i16,
    pub tilt: i16,
    pub heading: i16,
    pub age: i32,
    pub at: [i32; 3],
}

/// A puff of smoke: its kind (20 the handgun's and the others', 21 the shotgun's, 22 the rifle's), its row of the
/// smoke's picture (0-2), the heading it drifts along, its age and how grown it is (4.12 seconds of its own time) and
/// its place (4096ths of a metre).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Smoke {
    pub kind: u8,
    pub row: u8,
    pub heading: i16,
    pub age: u16,
    pub grown: u16,
    pub at: [i32; 3],
    /// The age and growth it was drawn with this step (the game drew it with those from before the step's own).
    pub drawn: [u16; 2],
}

/// The hand bone's world system of `shooter` (Harry's, or its kind's shared bones; none for a kind not loaded).
fn hand(w: &mut World, shooter: Shooter) -> Option<maths::Transform> {
    let bones = match shooter {
        Shooter::Harry => &mut w.harry.bones,
        Shooter::Kind(kind) => &mut w.chars.models.kind_mut(kind)?.bones,
    };
    bones.fit(HAND + 1);
    Some(bones.world(HAND))
}

/// The next 15-bit random value.
#[cfg_attr(feature = "compare", track_caller)]
fn random(w: &mut World) -> i32 {
    w.random.next_15_bits()
}

/// A shot of weapon attack `attack` from the gun in `shooter`'s hand (gunfire.rs:43-120): a flash turned by `tilt` and
/// `heading` (Kaufmann's straight up) and three puffs of smoke (five for the shotgun's) within 1/16 metre of the
/// muzzle, the flash's slot taken first. The chainsaw and the rock drill only smoke; other attacks make nothing.
pub fn shot(w: &mut World, attack: i32, tilt: i16, heading: i16, shooter: Shooter) {
    let muzzle = match attack {
        HANDGUN => [2, -15, 71],
        SHOTGUN => [3, -18, 109],
        HUNTING_RIFLE => [-2, -35, 221],
        KAUFMANN_GUN => [3, -24, 91],
        CYBIL_GUN => [2, -13, 67],
        CHAINSAW => [2, 20, 57],
        ROCK_DRILL => [2, 24, 67],
        _ => return,
    };
    let Some(hand) = hand(w, shooter) else { return };
    let at: Vector = hand.apply(muzzle);
    let (flash_kind, smoke_kind, count) = match attack {
        HANDGUN => (15, 20, 3),
        SHOTGUN => (16, 21, 5),
        HUNTING_RIFLE => (17, 22, 3),
        KAUFMANN_GUN => (18, 20, 3),
        CYBIL_GUN => (19, 20, 3),
        _ => (0, 20, 3),
    };
    let slots = &mut w.effects.slots;
    let flash = (flash_kind != 0).then(|| slots.take(Slot::Flash(Flash { kind: flash_kind, shooter, ..Flash::default() })));
    let puffs: Vec<usize> = (0..count).map(|_| slots.take(Slot::Smoke(Smoke { kind: smoke_kind, ..Smoke::default() }))).collect();

    if let Some(i) = flash {
        let (tilt, heading) = if attack == KAUFMANN_GUN { (-1024, 1024) } else { (tilt, heading) };
        let mirrored = random(w) % 2 != 0;
        let turn = (random(w) % 1024) as i16;
        w.effects.slots.list[i] = Slot::Flash(Flash { kind: flash_kind, shooter, mirrored, turn, tilt, heading, age: 0, at: [0; 3] });
    }
    for (n, &i) in puffs.iter().enumerate() {
        let near = |w: &mut World, v: i32| (v << 4).wrapping_add(random(w) % 256).wrapping_sub(128);
        let x = near(w, at[0]);
        let y = near(w, at[1]);
        let z = near(w, at[2]);
        // One of three rows of the smoke's picture: the first three in turn, the others at random.
        let row = if n < 3 { n as u8 } else { (random(w) % 3) as u8 };
        let heading = (random(w) % 4096) as i16;
        w.effects.slots.list[i] = Slot::Smoke(Smoke { kind: smoke_kind, row, heading, age: 0, grown: 0, at: [x, y, z], drawn: [0; 2] });
    }
}

/// Flash `i` stepped (gunfire.rs:122-150): on its first step it lights the scene; once older than its life it ends;
/// else it ages by the step's time and is placed at its shooter's muzzle again.
pub fn step_flash(w: &mut World, f: &Frame, i: usize) {
    let Slot::Flash(mut flash) = w.effects.slots.list[i] else { return };
    let (life, muzzle) = match flash.kind {
        15 => (0xCC, [2, -15, 0x47]),
        16 => (0xCC, [3, -18, 0x6D]),
        17 => (0xA3, [-2, -35, 0xDD]),
        18 => (0x7A, [3, -24, 0x5B]),
        _ => (0xCC, [2, -13, 0x43]),
    };
    if flash.age == 0 {
        w.environment.flash();
    } else if life < flash.age {
        w.effects.slots.list[i] = Slot::Free;
        return;
    }
    flash.age = flash.age.wrapping_add(f.delta_time);
    if let Some(hand) = hand(w, flash.shooter) {
        flash.at = hand.apply(muzzle).map(|c| c << 4);
    }
    w.effects.slots.list[i] = Slot::Flash(flash);
}

/// Puff `i` stepped (gunfire.rs:200-327's rules): it ages by a random 0.8-1.2 of the step's time, more in the wind,
/// and ends past its life; it grows by that step; once grown past its drift's start it drifts its own way at 0.1 m/s
/// and with the wind (a quarter of it in the rain, half in snow, else two thirds).
pub fn step_smoke(w: &mut World, f: &Frame, i: usize) {
    let Slot::Smoke(mut puff) = w.effects.slots.list[i] else { return };
    puff.drawn = [puff.age, puff.grown];
    let step = ((f.delta_time as i64 * (random(w) % 1638 + 3276) as i64) >> 12) as i32;
    let (drifts, life) = if puff.kind == 20 || puff.kind == 21 { (204, 1638) } else { (163, 1433) };
    let [wind_x, wind_z] = w.effects.particles.wind;
    let (wx, wz) = (wind_x >> 6, wind_z >> 6);
    let wind = maths::sqrt(wx.wrapping_mul(wx).wrapping_add(wz.wrapping_mul(wz)) as u32) as i32;
    let older = step.wrapping_add((wind << 6).wrapping_mul(step) >> 10);
    puff.age = (puff.age as i32).wrapping_add(older) as u16;
    if life < puff.age as i32 {
        w.effects.slots.list[i] = Slot::Free;
        return;
    }
    let grown = puff.grown;
    puff.grown = (puff.grown as i32).wrapping_add(step) as u16;
    if drifts < grown as i32 {
        let speed = ((step as i64 * 409) >> 12) as i32;
        puff.at[0] = puff.at[0].wrapping_add(speed.wrapping_mul(maths::sin(&w.data, puff.heading as i32)) >> 12);
        puff.at[2] = puff.at[2].wrapping_add(speed.wrapping_mul(maths::cos(&w.data, puff.heading as i32)) >> 12);
        // The wind over the step, as a frame at 30 a second takes it.
        let blown = |wind: i32| wind.wrapping_mul(step) / 136;
        let (bx, bz) = (blown(wind_x), blown(wind_z));
        let (bx, bz) = if f.raining {
            (bx >> 2, bz >> 2)
        } else if w.weather.snowing {
            (bx >> 1, bz >> 1)
        } else {
            (bx.wrapping_mul(2) / 3, bz.wrapping_mul(2) / 3)
        };
        puff.at[0] = puff.at[0].wrapping_add(bx);
        puff.at[2] = puff.at[2].wrapping_add(bz);
    }
    w.effects.slots.list[i] = Slot::Smoke(puff);
}

// ---- The hand-over -----------------------------------------------------------------------------------------------------

/// The place is dark for the gun's flash and smoke: dark or the flashlight allowed, as the blood's test (Version 1's
/// gfx/fx/gunfire.rs takes blood.rs's `DARK`, both flags: its flash brighter, its smoke one add with no fog).
fn dark(w: &World) -> bool {
    w.environment.current.preset.flags & (DARK | FLASHLIGHT_ALLOWED) != 0
}

/// Flash `i` handed over: its six blades, each a quad from the muzzle out along the barrel turned round it.
pub fn hand_over_flash(w: &World, i: usize, flash: &Flash, scene: &mut scene::Frame) {
    let (length, half_width, wobble) = match flash.kind {
        15 | 18 | 19 => (0x333, 0xA3, 256),
        16 => (0x28F, 0xCC, 0x180),
        _ => (0x2E1, 0x51, 0xC0),
    };
    // Brighter in the dark.
    let colour = if !dark(w) { [0x30, 0x30, 0x10] } else { [0x60, 0x60, 0x40] };
    let (left, right) = if flash.mirrored { (255.0, 224.0) } else { (224.0, 255.0) };
    let places = [[left, 128.0], [right, 128.0], [left, 159.0], [right, 159.0]];
    for blade in 0..6 {
        let angle = flash.turn as i32 + blade * 4096 / 6;
        let tilt = (flash.tilt as u16 as i32).wrapping_add(wobble * maths::cos(&w.data, angle) >> 12) - 1024;
        let turn = flash.heading as i32 + (wobble * maths::sin(&w.data, angle) >> 12);
        let m = maths::rotation(&w.data, [tilt, turn, angle], Order::ZxyInverse);
        let corners = [(-half_width, length), (half_width, length), (-half_width, 0), (half_width, 0)].map(|(side, along)| {
            let turned = maths::rotate(&m, [side, 0, along]);
            scene::place_from_4096ths(std::array::from_fn(|k| flash.at[k].wrapping_add(turned[k])))
        });
        let id = Id::of(ids::GUNFIRE_FLASH, (i as u64) * 6 + blade as u64);
        scene.hand_item(scene::Item { light: Some("gunfire"), ..item(id, Shape::Decal { corners, places }, GUNFIRE, colour, Blend::Add) });
    }
}

/// Puff `i` handed over as the step left it: a square facing the camera, growing with its age, fading in over its first eighth
/// and out after. In the light, the fog's colour through the blood's shape, drawn only where nothing is marked yet and
/// marking where it draws (the game sets both before it and clears them after: of the puffs laid over one another the
/// fog's colour goes on once; the translation's gunfire.rs:362-371), then the lit colour; in the dark, once.
pub fn hand_over_smoke(w: &World, f: &Frame, i: usize, puff: &Smoke, scene: &mut scene::Frame) {
    let [age, grown] = puff.drawn.map(|v| v as i32);
    let life = if puff.kind == 20 || puff.kind == 21 { 1638 } else { 1433 };
    let shade = if age < life >> 3 { (div(age << 9, life) + 48).min(128) } else { (120 - div(age * 120, life)).max(0) } as u8;
    let side = scene::metres_from_256ths(((grown >> 6) + 16) * 2);
    let v = puff.row as f32 * 32.0 + 160.0;
    let places = [[224.0, v], [255.0, v], [224.0, v + 31.0], [255.0, v + 31.0]];
    let shape = Shape::Sprite { place: scene::place_from_4096ths(puff.at), size: [side, side], places, from_corner: false };
    let id = |pass: u64| Id::of(ids::GUNFIRE_SMOKE, (i as u64) * 2 + pass);
    let light = &w.light;
    if !dark(w) {
        let depth = view_depth(f, puff.at);
        let (fogged, lit) = light.fog.colours(shade, depth.wrapping_mul(16), light.tint);
        scene.hand_item(Item { mark: Some(Mark::Once), ..item(id(0), shape, BLOOD_SHAPE, fogged, Blend::Add) });
        scene.hand_item(item(id(1), shape, STEAM, lit, Blend::Add));
    } else {
        let lit = light.tint.map(|c| (c as u32 * shade as u32 >> 7) as u8);
        scene.hand_item(item(id(0), shape, STEAM, lit, Blend::Add));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::slots;

    /// A world with Harry's hand bone at (1, 2, 3) metres, unturned, and 8 free slots.
    fn world() -> World {
        let mut w = crate::chars::testing::world(crate::chars::testing::data());
        w.harry.bones.fit(HAND + 1);
        w.harry.bones.list[HAND].local = crate::maths::Transform { translation: [256, 512, 768], ..crate::anim::bones::IDENTITY };
        w.effects.reset_to(8, 2);
        w
    }

    /// The handgun's shot: its flash, then three puffs, in the slots in turn; the draws in the game's order (the
    /// flash's mirror and turn, then each puff's x, y, z, its heading); the puffs within 1/16 metre of the muzzle.
    #[test]
    fn a_handgun_shot_takes_a_flash_and_three_puffs() {
        let mut w = world();
        let mut r = w.random.clone();
        let mirrored = r.next_15_bits() % 2 != 0;
        let turn = (r.next_15_bits() % 1024) as i16;
        let muzzle = [(256 + 2) << 4, (512 - 15) << 4, (768 + 71) << 4];
        let near = |r: &mut crate::maths::Random, v: i32| v + r.next_15_bits() % 256 - 128;
        let first = [near(&mut r, muzzle[0]), near(&mut r, muzzle[1]), near(&mut r, muzzle[2])];
        shot(&mut w, HANDGUN, 100, 200, Shooter::Harry);
        let kinds: Vec<u8> = w.effects.slots.list.iter().map(Slot::kind).collect();
        assert_eq!(kinds, [15, 20, 20, 20, 0, 0, 0, 0]);
        let Slot::Flash(f) = w.effects.slots.list[0] else { panic!() };
        assert_eq!((f.mirrored, f.turn, f.tilt, f.heading, f.age), (mirrored, turn, 100, 200, 0));
        let Slot::Smoke(p) = w.effects.slots.list[1] else { panic!() };
        assert_eq!((p.at, p.row), (first, 0));
        for (n, s) in w.effects.slots.list[1..4].iter().enumerate() {
            let Slot::Smoke(p) = s else { panic!() };
            assert_eq!(p.row, n as u8);
            assert!((0..3).all(|k| (p.at[k] - muzzle[k]).abs() <= 128));
        }
        // The shotgun's five puffs, the chainsaw's smoke alone, nothing for a knife.
        let mut w = world();
        shot(&mut w, SHOTGUN, 0, 0, Shooter::Harry);
        assert_eq!(w.effects.slots.list.iter().filter(|s| s.kind() == 21).count(), 5);
        let mut w = world();
        shot(&mut w, CHAINSAW, 0, 0, Shooter::Harry);
        shot(&mut w, 0, 0, 0, Shooter::Harry);
        let kinds: Vec<u8> = w.effects.slots.list.iter().map(Slot::kind).collect();
        assert_eq!(kinds, [20, 20, 20, 0, 0, 0, 0, 0]);
    }

    /// The flash lights the scene on its first step and follows the muzzle; it ends once older than its life.
    #[test]
    fn the_flash_lights_once_and_ends() {
        let mut w = world();
        shot(&mut w, HANDGUN, 0, 0, Shooter::Harry);
        w.clock.delta_time = 136;
        let f = slots::begin(&mut w);
        step_flash(&mut w, &f, 0);
        assert!(w.environment.flash);
        let Slot::Flash(fl) = w.effects.slots.list[0] else { panic!() };
        assert_eq!((fl.age, fl.at), (136, [(256 + 2) << 4, (512 - 15) << 4, (768 + 71) << 4]));
        w.environment.flash = false;
        step_flash(&mut w, &f, 0);
        assert!(!w.environment.flash);
        step_flash(&mut w, &f, 0);
        assert_eq!(w.effects.slots.list[0], Slot::Free, "past 0.05 s");
    }

    /// A flash is six added blades; a puff is two added passes in the light and one in the dark.
    #[test]
    fn the_flash_and_the_smoke_hand_over() {
        let mut w = world();
        shot(&mut w, HANDGUN, 0, 0, Shooter::Harry);
        w.clock.delta_time = 136;
        let f = slots::begin(&mut w);
        step_flash(&mut w, &f, 0);
        step_smoke(&mut w, &f, 1);
        let Slot::Flash(flash) = w.effects.slots.list[0] else { panic!() };
        let Slot::Smoke(puff) = w.effects.slots.list[1] else { panic!() };
        let mut frame = scene::Frame::default();
        hand_over_flash(&w, 0, &flash, &mut frame);
        assert_eq!(frame.items.len(), 6);
        assert!(frame.items.iter().all(|i| i.blend == Blend::Add && i.picture.as_str() == "pictures3d/gunfire"));
        frame.items.clear();
        hand_over_smoke(&w, &f, 1, &puff, &mut frame);
        assert_eq!(frame.items.len(), 2, "the fogged colour, then the lit");
        assert!(frame.items.iter().all(|i| i.blend == Blend::Add));
        assert_eq!(frame.items.iter().map(|i| i.mark).collect::<Vec<_>>(), [Some(Mark::Once), None], "the fog's colour once");
        frame.items.clear();
        w.environment.current.preset.flags |= DARK;
        hand_over_smoke(&w, &f, 1, &puff, &mut frame);
        assert_eq!(frame.items.len(), 1, "in the dark, once");
        frame.items.clear();
        w.environment.current.preset.flags = FLASHLIGHT_ALLOWED;
        hand_over_smoke(&w, &f, 1, &puff, &mut frame);
        assert_eq!(frame.items.len(), 1, "where the flashlight is allowed, as in the dark");
    }

    /// A puff ages by a random share of the step, grows, and drifts once grown past its start, with the wind's two
    /// thirds; it ends past its life.
    #[test]
    fn the_smoke_ages_and_drifts() {
        let mut w = world();
        shot(&mut w, HANDGUN, 0, 0, Shooter::Harry);
        w.effects.particles.wind = [300, 0];
        w.clock.delta_time = 136;
        let f = slots::begin(&mut w);
        let Slot::Smoke(before) = w.effects.slots.list[1] else { panic!() };
        let step = |w: &World| ((136i64 * (w.random.clone().next_15_bits() % 1638 + 3276) as i64) >> 12) as i32;
        let s1 = step(&w);
        step_smoke(&mut w, &f, 1);
        let Slot::Smoke(p) = w.effects.slots.list[1] else { panic!() };
        let wind = crate::maths::sqrt(16) as i32;
        assert_eq!((p.age as i32, p.grown as i32, p.at), (s1 + ((wind << 6) * s1 >> 10), s1, before.at));
        for _ in 0..3 {
            step_smoke(&mut w, &f, 1);
        }
        let Slot::Smoke(p) = w.effects.slots.list[1] else { panic!() };
        assert!(p.at[0] > before.at[0], "blown along +x");
        for _ in 0..20 {
            step_smoke(&mut w, &f, 1);
        }
        assert_eq!(w.effects.slots.list[1], Slot::Free);
    }
}
