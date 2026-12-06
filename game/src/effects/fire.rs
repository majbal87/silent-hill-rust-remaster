// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map's fire (Version 1's and Version 2's gfx/fx/fire.rs and the fire step of effects.rs: maps 1_s05, 3_s05 and
//! 4_s01): a column of flakes that rise and swirl while they burn from yellow to red, now and then a glint, and after a
//! flake burns out, smoke or an ember.
//!
//! `start` lights it: it sets the column's size and takes its slots from the end of the list, flakes when it is lit
//! (mode 0), else slots waiting to be lit (kind 12), lit by the fire's step. The map's fire step (`run`) keeps the
//! values the slots read and acts by its mode: 0 every waiting slot lit, 1 the fire grows, 2 every flake back to
//! waiting, 3 the fire dies down and flakes go out at random, more the weaker it is. A flake starts at a random place in
//! the column (in a circle or a rectangle) and height, its age farther along the higher and the farther out it starts.
//! Each step (`step_flake`, `step_smoke`) it rises, swirls round its place (narrower near the bottom) and ages; when
//! one burns out it starts over, as a flake, as smoke or as an ember.
//!
//! The rules run in the game's order, the random draws in order. Entering a room stops the system (the slots keep their
//! last values and go on burning), as the game's. The hand-over draws what the step left: a flake a sprite of the fire's
//! picture, a quarter added; smoke subtracted from what is behind (the fire's picture's other colours); an ember, a
//! speck averaged in; a glint a small square, subtracted.
//!
//! The fixed numbers, and who decided them: the slot kinds, the flags' meanings, the ages and rises, 1 glint in 64, 1
//! ember in 16, the flame's colour by age: the game's. A column's size, height, swirl and speed are the map's own
//! (the map's script sets them before `start`).
//!
//! The game's fires are these three (no other place starts one): each place names its own (`Fire::name`), and the
//! hand-over says which fire the step's flakes are and where its foot is (`scene::Burning`), so the owner's look for
//! the fire (gpu `Flames`: its size and its flames over what stands in them) is set for the whole game and for each.

use engine::scene::{self, Blend, Id, Shape, metres_from_256ths, place_from_4096ths};

use crate::World;
use crate::maths;
use crate::records::pictures3d::{FIRE_FLAKES, FIRE_SMOKE};

use super::map_fx::{FIRE_ON, div, item, rem, view_depth};
use super::slots::{Frame, Slot};

/// The game's fires, by the name each place gives its own: the school's courtyard under the light (map1_s05, from the
/// light coming on until it goes out after Split Head), the hospital's basement (map3_s05, the vines burnt in the
/// grate) and the antique shop (map4_s01, the vision's light from above the altar).
pub const COURTYARD: &str = "courtyard";
pub const BASEMENT: &str = "basement";
pub const SHOP: &str = "shop";
pub const FIRES: [&str; 3] = [COURTYARD, BASEMENT, SHOP];

/// The slot kinds: a flake, smoke, a glint, an ember, a slot waiting to be lit.
pub const FLAKE: u8 = 8;
pub const SMOKE: u8 = 9;
pub const GLINT: u8 = 10;
pub const EMBER: u8 = 11;
pub const WAITING: u8 = 12;

/// The column's flags (the game's): a round column, flakes make smoke when they burn out, glints, embers, sparser flakes.
pub const ROUND: u8 = 1 << 0;
pub const FLAKES_SMOKE: u8 = 1 << 1;
pub const GLINTS: u8 = 1 << 2;
pub const EMBERS: u8 = 1 << 3;
pub const SPARSE: u8 = 1 << 4;

/// A flake's end of life (4.12).
const OLD: i32 = 4096;

/// The map's fire: the map's script sets it before `start`. `flags`, `mode` (0 lit, 1 grows, 2 back to waiting, 3 dies
/// down), `growth`, `spread` (how far along a flake starts for each unit out from the middle), `narrow_height`,
/// `narrow_share` (the lower part of the column where the flakes keep narrower, 256ths of it), `flake_size`, `swirl_radius`,
/// `swirl_speed`, `slots` (how many it takes), `rise` (its speed), `strength` (4.12), `top`, `bottom`, `height`, `half_x`,
/// `half_z`, `radius`, `middle_x`, `middle_z`; and `name`, which of the game's fires it is (`FIRES`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fire {
    pub name: &'static str,
    pub flags: u8,
    pub mode: u8,
    pub growth: u8,
    pub spread: u8,
    pub narrow_height: u8,
    pub narrow_share: u8,
    pub flake_size: u8,
    pub swirl_radius: u16,
    pub swirl_speed: u16,
    pub slots: u16,
    pub rise: i16,
    pub strength: i16,
    pub top: i16,
    pub bottom: i16,
    pub height: i16,
    pub half_x: i16,
    pub half_z: i16,
    pub radius: u16,
    pub middle_x: i32,
    pub middle_z: i32,
    /// The values the slots read (the game's work area), as the step left them; while the fire's step does not run
    /// they stay as they were.
    values: Values,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Values {
    rise: i16,
    smoke_swirl: i16,
    narrow_height: i16,
    narrow_width: i16,
    narrow_least: i16,
    ageing: i16,
    middle: [i32; 2],
    /// The flakes' on-screen side at a metre (256ths of a metre seen at one distance).
    side: i32,
}

/// A flake, smoke, a glint or an ember (an effect slot): its kind, its place from the column's middle (4096ths of a metre,
/// its height as the game holds it), its look (0-5: bit 0 the swirl's way, the rest the picture's cell), its age (4.12,
/// done at 1.0), its height in the column (4.12 of it), its swirl's speed, radius and angle; what the hand-over reads
/// of it this step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flake {
    pub kind: u8,
    pub x: i32,
    pub y: i16,
    pub z: i32,
    pub look: u8,
    pub age: u16,
    pub height: u16,
    pub swirl_speed: u8,
    pub swirl_radius: u8,
    pub swirl: i16,
    shown: Option<Shown>,
}

/// Which part of the fire's picture a flake is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Flake(u8),
    Glint,
    Smoke,
    Ember,
}

/// What the hand-over reads of a flake: its place, its side (256ths of a metre), its least side on the screen in lines,
/// its colour and its part of the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    at: [i32; 3],
    side: i32,
    least: i32,
    colour: [u8; 3],
    part: Part,
}

/// A random value in 0..`n` (an unsigned remainder, the game's).
#[cfg_attr(feature = "compare", track_caller)]
fn below(w: &mut World, n: u32) -> i32 {
    (w.random.next_15_bits() as u32 % n) as i32
}

/// Lights the fire (fire.rs:173-202): the column's size (a round one's square around its circle, else its circle
/// between the rectangle's sides), its height, its strength (1.0 unless mode 0), then up to `slots` free slots from the
/// end of the list, flakes in mode 0, else waiting; and the map's fire step on.
pub fn start(w: &mut World) {
    let fire = &mut w.effects.map_fx.fire;
    if fire.flags & ROUND != 0 {
        fire.half_x = (fire.radius as i32 * 2) as i16;
        fire.half_z = fire.half_x;
    } else {
        fire.radius = ((fire.half_x as i32 + fire.half_z as i32) >> 1) as u16;
    }
    fire.height = (fire.top as i32 - fire.bottom as i32) as i16;
    fire.strength = if fire.mode != 0 { 4096 } else { 0 };
    let mode = fire.mode;
    let mut left = fire.slots as i32;
    for i in (0..w.effects.slots.list.len()).rev() {
        if w.effects.slots.list[i] == Slot::Free {
            if mode == 0 {
                w.effects.slots.list[i] = Slot::Flake(Flake { kind: FLAKE, ..Flake::default() });
                respawn(w, i, 0);
            } else {
                w.effects.slots.list[i] = Slot::Flake(Flake { kind: WAITING, ..Flake::default() });
            }
            left -= 1;
            if left == 0 {
                break;
            }
        }
    }
    w.effects.map_fx.systems |= FIRE_ON;
}

/// Slot `i` started over as a flake (a glint 1 time in 64 with glints on), or left waiting (fire.rs:210-257): in mode 1
/// more often the weaker the fire is (1 in 8 of those times), with sparse flakes 1 time in 4. A flake starts at a random
/// place in the column and a random height (`again`: near the bottom), its age farther along the higher and the
/// farther out, with sparse flakes a little more; a random swirl and look.
pub fn respawn(w: &mut World, i: usize, again: u32) {
    let fire = w.effects.map_fx.fire;
    let Slot::Flake(mut f) = w.effects.slots.list[i] else { return };
    if fire.mode == 1 && below(w, 4096) < fire.strength as i32 && below(w, 8) == 0 {
        f.kind = WAITING;
        f.shown = None;
        w.effects.slots.list[i] = Slot::Flake(f);
        return;
    }
    if fire.flags & SPARSE != 0 && below(w, 4) == 0 {
        f.kind = WAITING;
        f.shown = None;
        w.effects.slots.list[i] = Slot::Flake(f);
        return;
    }
    let out = rem(w.random.next_15_bits(), fire.radius as i16 as i32);
    let angle = below(w, 4096);
    f.kind = if fire.flags & GLINTS != 0 && below(w, 64) == 0 { GLINT } else { FLAKE };
    f.height = if again == 1 { below(w, 16) } else { below(w, 4096) } as u16;
    let base = div(((fire.spread as i32) << 4).wrapping_mul(out), fire.radius as i16 as i32).wrapping_add(f.height as i32).wrapping_add(fire.strength as i32);
    // The game's `MIN` evaluates its first argument twice: with sparse flakes the random part is drawn again for the result.
    let age = if fire.flags & SPARSE != 0 {
        let first = base.wrapping_add(below(w, 1024));
        if first < 4095 { base.wrapping_add(below(w, 1024)) } else { 4095 }
    } else {
        base.min(4095)
    };
    f.age = age as u16;
    f.swirl_speed = w.random.next_15_bits() as u8 | 0x80;
    f.swirl_radius = w.random.next_15_bits() as u8 | 0x80;
    f.swirl = below(w, 4096) as i16;
    if fire.flags & ROUND != 0 {
        f.x = out.wrapping_mul(maths::cos(&w.data, angle)) >> 12;
        f.z = out.wrapping_mul(maths::sin(&w.data, angle)) >> 12;
    } else {
        let half_x = fire.half_x as i32;
        f.x = rem(w.random.next_15_bits(), half_x.wrapping_mul(2)).wrapping_sub(half_x);
        let half_z = fire.half_z as i32;
        f.z = rem(w.random.next_15_bits(), half_z.wrapping_mul(2)).wrapping_sub(half_z);
    }
    let up = (f.height as i32).wrapping_mul(fire.height as i32) >> 12;
    f.y = (fire.bottom as i32).wrapping_add(up) as i16;
    let way = below(w, 2);
    f.look = way.wrapping_add(rem(w.random.next_15_bits(), 3) * 2) as u8;
    f.shown = None;
    w.effects.slots.list[i] = Slot::Flake(f);
}

/// The map's fire step (effects.rs:617-660): its values for the slots, then by its mode: 0 every waiting slot lit, 1
/// the fire grows, 2 every flake and spark back to waiting, 3 the fire dies down and flakes go out at random, more the
/// weaker it is.
pub fn run(w: &mut World, f: &Frame) {
    let dt = f.delta_time;
    let fire = &mut w.effects.map_fx.fire;
    fire.values = Values {
        rise: ((dt as i64 * fire.rise as i64) >> 12) as i16,
        smoke_swirl: (fire.swirl_speed >> 2) as i16,
        narrow_height: (fire.narrow_height as i32 * 16) as i16,
        narrow_width: (fire.narrow_share as i32 * 16) as i16,
        narrow_least: ((0x100 - fire.narrow_share as i32) * 16) as i16,
        ageing: div(dt.wrapping_mul(fire.rise as i32), fire.height as i32) as i16,
        middle: [fire.middle_x, fire.middle_z],
        side: (fire.flake_size as i32).wrapping_mul(2),
    };
    let (mode, growth) = (fire.mode, fire.growth as i32);
    match mode {
        0 => {
            for i in 0..w.effects.slots.list.len() {
                if matches!(w.effects.slots.list[i], Slot::Flake(p) if p.kind == WAITING) {
                    respawn(w, i, 0);
                }
            }
        }
        1 => {
            let fire = &mut w.effects.map_fx.fire;
            let grown = (fire.strength as i32).wrapping_add(dt.wrapping_mul(growth) >> 5);
            fire.strength = grown.min(4096) as i16;
        }
        2 => {
            for slot in &mut w.effects.slots.list {
                if let Slot::Flake(p) = slot
                    && matches!(p.kind, FLAKE | SMOKE | GLINT | EMBER)
                {
                    p.kind = WAITING;
                }
            }
        }
        3 => {
            let fire = &mut w.effects.map_fx.fire;
            let weaker = (fire.strength as i32).wrapping_sub(dt.wrapping_mul(growth) >> 5);
            fire.strength = weaker.max(0) as i16;
            let strength = fire.strength as i32;
            for i in 0..w.effects.slots.list.len() {
                if matches!(w.effects.slots.list[i], Slot::Flake(p) if p.kind == WAITING)
                    && w.random.next_15_bits() % 4096 > strength
                    && w.random.next_15_bits() % 16 != 0
                {
                    respawn(w, i, 1);
                }
            }
        }
        _ => {}
    }
}

/// Flake `f` risen and swirled: its place (`middle_first`: from the column's middle as it is, else the swirl's offset
/// narrowed near the bottom and then moved to the middle), its swirl turned by `swirl_speed` each way by its look; aged
/// (fire.rs:266-300). Returns its place (4096ths of a metre).
fn rise_and_swirl(w: &World, dt: i32, f: &mut Flake, middle_first: bool, swirl_speed: i32) -> [i32; 3] {
    let fire = &w.effects.map_fx.fire;
    let v = fire.values;
    f.y = (f.y as i32).wrapping_add(v.rise as i32) as i16;
    let radius = (fire.swirl_radius as i32).wrapping_mul(f.swirl_radius as i32) >> 8;
    let (sin, cos) = (maths::sin(&w.data, f.swirl as i32), maths::cos(&w.data, f.swirl as i32));
    let (mut x, mut z);
    if middle_first {
        x = fire.middle_x.wrapping_add(f.x).wrapping_add(sin.wrapping_mul(radius) >> 12);
        z = fire.middle_z.wrapping_add(f.z).wrapping_add(cos.wrapping_mul(radius) >> 12);
    } else {
        x = f.x.wrapping_add(sin.wrapping_mul(radius) >> 12);
        z = f.z.wrapping_add(cos.wrapping_mul(radius) >> 12);
        // Near the bottom the flakes keep to a narrower column.
        if f.height < v.narrow_height as u16 {
            let up = div((f.height as i32) << 6, fire.narrow_height as i32);
            let angle = maths::arc_cos(&w.data, 1024 - up);
            let width = ((v.narrow_width as u16 as i32).wrapping_mul(maths::sin(&w.data, angle)) >> 12).wrapping_add(v.narrow_least as u16 as i32);
            x = x.wrapping_mul(width) >> 12;
            z = z.wrapping_mul(width) >> 12;
        }
        x = x.wrapping_add(v.middle[0]);
        z = z.wrapping_add(v.middle[1]);
    }
    let at = [x, f.y as i32, z];
    let turn = ((dt as i64 * (swirl_speed.wrapping_mul(f.swirl_speed as i32) >> 8) as i64) >> 12) as i32 as i16;
    f.swirl = if f.look & 1 != 0 { f.swirl.wrapping_add(turn) } else { f.swirl.wrapping_sub(turn) };
    f.age = f.age.wrapping_add(v.ageing as u16);
    at
}

/// Flake `i` stepped (fire.rs:308-390's rules): a flake's colour by its age (before it moves), a glint's its own; it
/// rises and ages; burnt out it becomes smoke or an ember (flakes making smoke) or starts over (an ember now and then).
pub fn step_flake(w: &mut World, f: &Frame, i: usize) {
    let Slot::Flake(mut p) = w.effects.slots.list[i] else { return };
    let fire = w.effects.map_fx.fire;
    let (colour, part) = if p.kind == FLAKE { (flake_colour(p.age as i32), Part::Flake(p.look)) } else { ([120, 128, 128], Part::Glint) };
    let at = rise_and_swirl(w, f.delta_time, &mut p, false, fire.swirl_speed as i32);
    p.height = p.height.wrapping_add(fire.values.ageing as u16);
    p.shown = None;
    if p.age as i32 >= OLD {
        if fire.flags & FLAKES_SMOKE != 0 && p.kind == FLAKE {
            p.age = (fire.strength as u16 as i32 + below(w, 4096)) as u16;
            p.kind = if fire.flags & EMBERS != 0 && below(w, 16) == 0 { EMBER } else { SMOKE };
        } else {
            if fire.flags & EMBERS != 0 && below(w, 16) == 0 {
                let age = below(w, 2048) + 2048;
                p.age = (age + (fire.strength as i32 >> 1)) as u16;
                p.kind = EMBER;
                w.effects.slots.list[i] = Slot::Flake(p);
            } else {
                w.effects.slots.list[i] = Slot::Flake(p);
                respawn(w, i, 1);
            }
            return;
        }
    }
    let (side, least) = if p.kind != FLAKE { (4, 2) } else { (fire.values.side, 2) };
    p.shown = Some(Shown { at, side, least, colour, part });
    w.effects.slots.list[i] = Slot::Flake(p);
}

/// Smoke or an ember `i` stepped (fire.rs:398-445's rules): smoke grows and fades as it ages; both rise and swirl; once
/// its age passes 1.0 it starts over as a flake.
pub fn step_smoke(w: &mut World, f: &Frame, i: usize) {
    let Slot::Flake(mut p) = w.effects.slots.list[i] else { return };
    let v = w.effects.map_fx.fire.values;
    let age = p.age as i32;
    let (side, colour, part) = if p.kind == SMOKE {
        let grey = (0x40 - (age >> 6)).max(0) as u8;
        ((age >> 6) + 0x24, [grey; 3], Part::Smoke)
    } else {
        (2, [0xFF, (0xC0 - (age >> 6)).max(0) as u8, 0x80], Part::Ember)
    };
    let at = rise_and_swirl(w, f.delta_time, &mut p, true, v.smoke_swirl as i32);
    p.shown = None;
    if p.age as i32 > OLD {
        w.effects.slots.list[i] = Slot::Flake(p);
        respawn(w, i, 1);
        return;
    }
    p.shown = Some(Shown { at, side: side * 2, least: 1, colour, part });
    w.effects.slots.list[i] = Slot::Flake(p);
}

/// A flake's colour by its age (4.12): yellow-white turning red, then fading at the end.
fn flake_colour(age: i32) -> [u8; 3] {
    if age < 0xE00 {
        let red_green = 0xB4 + ((0xC4 - (age >> 5)) << 8) - (age >> 7);
        let word = red_green + ((0xC4 - (age >> 4)).max(0) << 16);
        [word as u8, (word >> 8) as u8, (word >> 16) as u8]
    } else {
        [(0x418 - (age >> 2)).max(0) as u8, (0x3D4 - (age >> 2)).max(0) as u8, 0]
    }
}

/// The part of the fire's picture a flake shows (its texels' top left, top right, bottom left, bottom right, in the file's
/// places: the game's v less the 120 the file is loaded at); a flake's are the game's corners mirrored both ways (its
/// corners run backwards on the screen).
fn places(part: Part) -> ([[f32; 2]; 4], &'static str, Blend) {
    let f = |u: i32, v: i32| [u as f32, (v - 120) as f32];
    match part {
        Part::Flake(look) => {
            let (right, low) = (look >= 2, look >= 3);
            let u = (right as i32) << 6;
            let u_end = if right { 0x7F } else { 0x3F };
            let (v, v_end) = if low { (0xC0, 0xFF) } else { (0x80, 0xBF) };
            ([f(u_end, v_end), f(u, v_end), f(u_end, v), f(u, v)], FIRE_FLAKES, Blend::AddQuarter)
        }
        Part::Glint => ([f(7, 127), f(0, 127), f(7, 120), f(0, 120)], FIRE_SMOKE, Blend::Subtract),
        Part::Smoke => ([f(0, 0xC0), f(0x3F, 0xC0), f(0, 0xFF), f(0x3F, 0xFF)], FIRE_SMOKE, Blend::Subtract),
        Part::Ember => ([f(0, 0x78), f(7, 0x78), f(0, 0x7F), f(7, 0x7F)], FIRE_FLAKES, Blend::Average),
    }
}

/// Flake `i` handed over, as the step left it: a sprite facing the camera, its side the game's (and at least the game's
/// least on the screen), its picture, colour and blend by its part.
pub fn hand_over(w: &World, f: &Frame, i: usize, p: &Flake, scene: &mut scene::Frame) {
    let Some(s) = p.shown else { return };
    if !w.effects.map_fx.fire_picture.is_in {
        return;
    }
    let depth = view_depth(f, s.at).max(1);
    let seen = div(s.side.wrapping_mul(f.distance), depth);
    let side = if seen < s.least { s.least.wrapping_mul(depth) as f32 / f.distance.max(1) as f32 / 256.0 } else { metres_from_256ths(s.side) };
    let (places, picture, blend) = places(s.part);
    let shape = Shape::Sprite { place: place_from_4096ths(s.at), size: [side, side], places, from_corner: false };
    // A flame of this fire: the renderer draws it over what stands a little in front of it, at the fire's size (the
    // owner's look, Nov 15: gpu `Flames`), taken round the foot of its column.
    let mut it = item(Id::of(super::ids::FIRE, i as u64), shape, picture, s.colour, blend);
    it.flame = true;
    // The flames and the embers are the fire's light (HDR's kind of light); its smoke and glints are not.
    if matches!(s.part, Part::Flake(_) | Part::Ember) {
        it.light = Some("fire");
    }
    scene.hand_item(it);
    let fire = &w.effects.map_fx.fire;
    scene.fire = Some(scene::Burning { name: fire.name, foot: place_from_4096ths([fire.middle_x, fire.bottom as i32, fire.middle_z]) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::slots;

    fn sine() -> Vec<i16> {
        (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect()
    }

    /// Map 3_s05's fire over the vines (its values from start_fire), a list of 16 slots.
    fn world() -> World {
        let mut w = World::default();
        w.data = std::sync::Arc::new(crate::data::GameData { sine: sine(), arc_cos: (0..35).map(|i| 1024 - i * 30).collect(), ..Default::default() });
        w.effects.slots.reset_to(16);
        let fire = &mut w.effects.map_fx.fire;
        *fire = Fire {
            name: BASEMENT,
            flags: ROUND | FLAKES_SMOKE | EMBERS,
            mode: 1,
            growth: 8,
            spread: 0x20,
            narrow_height: 0x40,
            narrow_share: 0x20,
            flake_size: 0x2D,
            swirl_radius: 0x200,
            swirl_speed: 0x400,
            slots: 4,
            rise: -4096,
            top: -8192,
            bottom: -2048,
            radius: 0xA00,
            middle_x: 88473,
            middle_z: -81920,
            ..Fire::default()
        };
        w.random.seed = 0x1234_5678;
        w.clock.delta_time = 136;
        w
    }

    /// `start` takes the slots from the end of the list, waiting (mode other than 0), the column's height, its strength
    /// 1.0, and the fire's step on; a round column's square around its circle.
    #[test]
    fn start_takes_slots_from_the_end() {
        let mut w = world();
        start(&mut w);
        let kinds: Vec<u8> = w.effects.slots.list.iter().map(Slot::kind).collect();
        assert_eq!(kinds, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 12, 12, 12, 12]);
        let fire = w.effects.map_fx.fire;
        assert_eq!((fire.height, fire.strength, fire.half_x, fire.half_z), (-8192 + 2048, 4096, 0x1400, 0x1400));
        assert_eq!(w.effects.map_fx.systems & FIRE_ON, FIRE_ON);
    }

    /// The fire's step: its values worked out; in mode 1 it grows to 1.0 at most, in mode 3 it dies down, in mode 2
    /// every flake goes back to waiting, in mode 0 every waiting slot is lit (a flake or a glint) with the game's
    /// random draws.
    #[test]
    fn the_step_acts_by_its_mode() {
        let mut w = world();
        w.effects.map_fx.fire.height = -6144;
        w.effects.map_fx.fire.strength = 1000;
        w.effects.slots.list[0] = Slot::Flake(Flake { kind: FLAKE, ..Flake::default() });
        let f = slots::begin(&mut w);
        run(&mut w, &f);
        assert_eq!(w.effects.map_fx.fire.strength as i32, 1000 + (136 * 8 >> 5));
        assert_eq!(w.effects.map_fx.fire.values.side, 0x5A);
        w.effects.map_fx.fire.strength = 4090;
        run(&mut w, &f);
        assert_eq!(w.effects.map_fx.fire.strength, 4096);
        w.effects.map_fx.fire.mode = 2;
        run(&mut w, &f);
        assert_eq!(w.effects.slots.list[0].kind(), WAITING);
        w.effects.map_fx.fire.mode = 0;
        run(&mut w, &f);
        assert_eq!(w.effects.slots.list[0].kind(), FLAKE);
        w.effects.map_fx.fire.mode = 3;
        w.effects.map_fx.fire.strength = 1000;
        run(&mut w, &f);
        assert_eq!(w.effects.map_fx.fire.strength as i32, 1000 - (136 * 8 >> 5));
    }

    /// A flake rises by the step's rise and ages by the step's ageing; burnt out with flakes making smoke it becomes
    /// smoke at the strength plus a random age; else it starts over near the bottom.
    #[test]
    fn a_flake_rises_and_burns_out() {
        let mut w = world();
        w.effects.map_fx.fire.height = -6144;
        w.effects.slots.list[3] = Slot::Flake(Flake { kind: FLAKE, x: 100, y: -3000, z: -200, age: 1000, height: 3000, look: 1, swirl_speed: 0x80, swirl_radius: 0x80, swirl: 100, ..Flake::default() });
        let f = slots::begin(&mut w);
        run(&mut w, &f);
        step_flake(&mut w, &f, 3);
        let Slot::Flake(p) = w.effects.slots.list[3] else { panic!() };
        let v = w.effects.map_fx.fire.values;
        assert_eq!((p.y, p.age), ((-3000 + v.rise as i32) as i16, (1000 + v.ageing as i32) as u16));
        assert!(p.shown.is_some());
        let shown = p.shown.unwrap();
        assert_eq!((shown.side, shown.least), (0x5A, 2));
        // Burnt out with flakes making smoke: its kind changes and it is still shown that step at the flake's own place.
        w.effects.slots.list[3] = Slot::Flake(Flake { kind: FLAKE, age: 4095, height: 0, ..Flake::default() });
        step_flake(&mut w, &f, 3);
        let Slot::Flake(p) = w.effects.slots.list[3] else { panic!() };
        assert!(matches!(p.kind, SMOKE | EMBER));
        // Without flakes making smoke or embers: it starts over near the bottom (a height under 16).
        w.effects.map_fx.fire.flags = ROUND;
        w.effects.slots.list[3] = Slot::Flake(Flake { kind: FLAKE, age: 4095, ..Flake::default() });
        step_flake(&mut w, &f, 3);
        let Slot::Flake(p) = w.effects.slots.list[3] else { panic!() };
        assert!(matches!(p.kind, FLAKE | GLINT));
        assert!(p.height < 16 && p.shown.is_none());
    }

    /// The flame's colours by age: yellow-white young, red old, fading at its end; smoke darker as it ages; an ember's
    /// green falls with age.
    #[test]
    fn the_flame_cools_with_age() {
        assert_eq!(flake_colour(0), [0xB4, 0xC4, 0xC4]);
        let young = flake_colour(0x400);
        let old = flake_colour(0xD00);
        assert!(young[1] > old[1] && young[2] > old[2]);
        assert_eq!(flake_colour(0xE00)[2], 0);
        let late = flake_colour(0xFFF);
        assert!(late[0] < 40 && late[1] == 0);
    }

    /// The hand-over: a flake a quarter added from the flame's picture in the file's places, smoke subtracted from the
    /// other colours; none before the picture is in; a flake far away keeps the game's least size.
    #[test]
    fn a_flake_is_handed_over_by_its_part() {
        let mut w = world();
        let f = slots::begin(&mut w);
        let flake = Flake { kind: FLAKE, shown: Some(Shown { at: [0, 0, 400 * 4096], side: 0x5A, least: 2, colour: [10, 20, 30], part: Part::Flake(0) }), ..Flake::default() };
        let mut frame = scene::Frame::default();
        hand_over(&w, &f, 2, &flake, &mut frame);
        assert!(frame.items.is_empty(), "not before the picture is in");
        w.effects.map_fx.fire_picture.is_in = true;
        hand_over(&w, &f, 2, &flake, &mut frame);
        let [it] = frame.items.as_slice() else { panic!() };
        assert_eq!((it.blend, it.picture.as_str()), (Blend::AddQuarter, "pictures3d/fire_flakes"));
        // Which fire it is, by its place's name, and the foot of its column (the middle of its base), in metres.
        assert!(it.flame);
        let fire = frame.fire.expect("the fire handed over with its flake");
        assert_eq!(fire.name, BASEMENT);
        assert_eq!(fire.foot, place_from_4096ths([88473, -2048, -81920]));
        let Shape::Sprite { size, places: pl, .. } = it.shape else { panic!("sprite") };
        assert_eq!((pl[3], pl[0]), ([0.0, 8.0], [63.0, 71.0]));
        assert!(size[0] > 0.0);
        let (_, name, blend) = places(Part::Smoke);
        assert_eq!((name, blend), (FIRE_SMOKE, Blend::Subtract));
    }
}
