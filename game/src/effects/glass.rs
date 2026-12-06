// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Breaking glass (the facts of Version 1's and Version 2's gfx/fx/glass.rs): the café's window the Air Screamer
//! breaks (map 0_s01) and the clock's glass near the end (map 7_s01).
//!
//! `shatter` breaks a pane into shards, each an effect slot of kind 23 + the pane: a grid of points over the pane (a
//! rectangle, or a disc when it is given no width), set about the spacing asked for apart (a little closer near the
//! middle), each point jittered and turned into the world along the burst's direction. A shard waits a moment (longer
//! the farther from the middle it is), then flies off from the burst, spinning, slowed sideways and pulled down, until
//! it lands. It is drawn as a small square of the glass picture, one of 16 cells of it, its size by its class.
//!
//! A shard's values (x and z from the pane, y in the world, in halfwords as the game keeps them): its place, its two
//! spin angles, its state (bit 7 waiting, bits 4-6 the size class, bits 0-3 the picture's cell), its speed, and a
//! halfword that is the wait while waiting, then the spins (bits 0-6 and 8-14 the speeds, bits 7 and 15 the
//! directions).
//!
//! Who decided the fixed numbers: the first kind (23), the grid and its leave-outs (the roll against 32 less how far
//! out the point is, 24 at the edge), the wait (at most a second), the size classes (0-7), the jitter (half the
//! spacing, less a quarter), the speeds' spread, the spins' spread, the drag, the fall, the picture's cells: the game's
//! own. The shards' place halves of 16 bits are the game's rule (a shard's x and z are relative to its pane there).
//!
//! Left out, the console's: the shard's depth in the console's draw order, its corners' screen test and the 1.5 metres
//! nearer it was sorted (the 3D scene has real depth); the slots run out (the slots' list grows, `slots.rs`). The
//! shard's ground is looked up at its place from the pane as if it were a place in the world (the game's own way:
//! with a pane far from the origin the ground there is none, and the shard lands at height 0).
//!
//! Fixed, the original's bug: after a shard lands the original still drew it that one frame with no pane behind it (a
//! read before the panes' list); here it is gone at once. Listed in docs/notes/differences-from-the-original.md.

use engine::Services;
use engine::named::Value;
use engine::scene::{self, Blend, Id, Item, Shape, place_from_4096ths, tint_from_bytes};

use crate::World;
use crate::files::Asked;
use crate::maths::{self, Order, Transform, Vector};
use crate::records::pictures3d::{self, GLASS};

use super::slots::{Frame, Ground, Slot};

/// A shard's effect kind: 23 + its pane.
const SHARD_KIND: i32 = 23;

/// A shard (an effect slot).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shard {
    pub kind: u8,
    pub x: i16,
    pub y: i16,
    pub z: i16,
    pub spin_x: i16,
    pub spin_y: i16,
    /// Bit 7 waiting, bits 4-6 the size class, bits 0-3 the picture's cell.
    pub state: u8,
    pub speed_x: i16,
    pub speed_y: i16,
    pub speed_z: i16,
    /// The wait while waiting, then the spins (bits 0-6 and 8-14 the speeds, bits 7 and 15 the directions).
    pub wait_or_spins: u16,
}

/// A pane: its x and z (4.12), its shards' size (4.12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pane {
    pub x: i32,
    pub z: i32,
    pub shard_size: i16,
}

/// The panes broken, and the glass picture asked through the game's file queue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glass {
    pub panes: Vec<Pane>,
    asked: Option<Asked>,
    pub picture_in: bool,
}

/// The glass picture asked through the game's file queue (where the game reads it as a map is loaded, and map 7_s01's
/// event).
pub fn read_picture(w: &mut World, s: &mut Services<'_>) {
    w.effects.glass.asked = Some(w.files.request_record::<engine::assets::Picture>(s.loads, &format!("pictures3d/{GLASS}")));
}

/// The glass picture taken in once its request is done (the engine loads its own copy by name).
pub fn take_picture(w: &mut World, s: &mut Services<'_>) {
    let Some(asked) = w.effects.glass.asked else { return };
    if !w.files.is_done(asked.number) {
        return;
    }
    w.effects.glass.asked = None;
    w.effects.glass.picture_in = s.loads.take::<engine::assets::Picture>(asked.load).is_some_and(|p| pictures3d::is_in(&p));
}

/// `a / b`, by zero as the game's own: -1 for `a` from 0, else 1.
fn div(a: i32, b: i32) -> i32 {
    if b == 0 { if a >= 0 { -1 } else { 1 } } else { a.wrapping_div(b) }
}

/// `a % b`, by zero `a` itself as the game's own.
fn rem(a: i32, b: i32) -> i32 {
    if b == 0 { a } else { a.wrapping_rem(b) }
}

/// A square's length: the square root of the sum of the squares of each value / 64, times 64.
fn length(values: &[i32]) -> i32 {
    let sum = values.iter().fold(0i32, |sum, &v| sum.wrapping_add((v >> 6).wrapping_mul(v >> 6)));
    (maths::sqrt(sum as u32) as i32) << 6
}

/// The step to the next point of a row or column: 3/4 of the spacing, plus a quarter of the spacing times how far
/// out `at` is of `half`.
fn grid_step(at: i32, spacing: i32, half: i32) -> i32 {
    let out = div(at.wrapping_mul(spacing), half);
    let out = if out < 0 { spacing.wrapping_mul(3).wrapping_sub(out) } else { out.wrapping_add(spacing.wrapping_mul(3)) };
    at.wrapping_add(out >> 2)
}

/// `(a * b) >> 12` on the whole product.
fn mul12(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// Breaks pane `pane` at `at` (4.12), the burst coming from `from`: its shards fly at `speed` (4.12, each a little
/// faster or slower), `shard_size` the size of a shard of the smallest class; the pane reaches `half_length` either
/// side of its middle one way (the points' first coordinate before the turn) and `half_width` the other (0: a disc of
/// radius `half_length`), its points `spacing` apart. A shard waits (4.12 seconds) its distance from the middle over
/// `speed` / 1024, at most a second; its size class is random, smaller toward the edge.
///
/// A point left out by the roll is rolled again at the same place (the game's own loop: the point is only passed when
/// the roll lets it in), and a point outside a disc pane is never passed; the two callers break rectangles.
#[allow(clippy::too_many_arguments)]
pub fn shatter(
    w: &mut World,
    at: Vector,
    from: Vector,
    speed: i16,
    shard_size: i32,
    half_length: i16,
    half_width: i16,
    spacing: i32,
    pane: usize,
) {
    let panes = &mut w.effects.glass.panes;
    if panes.len() <= pane {
        panes.resize(pane + 1, Pane::default());
    }
    panes[pane] = Pane { x: at[0], z: at[2], shard_size: shard_size as i16 };
    let disc = half_width == 0;
    let (length_half, width) = (half_length as i32, if disc { half_length as i32 } else { half_width as i32 });
    let dir = [at[0].wrapping_sub(from[0]), at[1].wrapping_sub(from[1]), at[2].wrapping_sub(from[2])];
    let pitch = maths::atan2(dir[1], dir[2]) as i16;
    let heading = maths::atan2(dir[0], dir[2]) as i16;
    let rotation = maths::rotation(&w.data, [pitch as i32, heading as i32, 0], Order::ZxyInverse);
    let turn = Transform { rotation, translation: [0; 3] };
    let radius = length(&[width, length_half]).wrapping_add(1);
    let random = |w: &mut World| w.random.next_15_bits();
    let mut along = length_half.wrapping_neg();
    while length_half >= along {
        let along_squared = (along >> 6).wrapping_mul(along >> 6);
        let mut across = width.wrapping_neg();
        while width >= across {
            let across_squared = (across >> 6).wrapping_mul(across >> 6);
            let disc_radius = (length_half >> 6).wrapping_mul(length_half >> 6);
            if disc && disc_radius < along_squared.wrapping_add(across_squared) {
                continue;
            }
            let roll = random(w);
            let out = div(((maths::sqrt(along_squared.wrapping_add(across_squared) as u32) as i32) << 6).wrapping_mul(24), radius);
            if rem(roll, 32i32.wrapping_sub(out)) == 0 {
                continue;
            }
            let kind = (pane as i32 + SHARD_KIND) as u8;
            let slot = w.effects.slots.take(Slot::Shard(Shard { kind, ..Shard::default() }));
            // The point jittered by up to half the spacing either way (less a quarter), turned into the world.
            let first = along.wrapping_add(rem(random(w), spacing >> 1)).wrapping_sub(spacing >> 2);
            let second = across.wrapping_add(rem(random(w), spacing >> 1)).wrapping_sub(spacing >> 2);
            let mut turned = turn.apply([first as i16 as i32, second as i16 as i32, 0]);
            let mut s = Shard {
                kind,
                x: turned[0] as i16,
                y: (turned[1] as u16).wrapping_add(at[1] as u16) as i16,
                z: turned[2] as i16,
                ..Shard::default()
            };
            let distance = length(&turned);
            let wait = div(distance, speed as i32 >> 10);
            s.wait_or_spins = (if wait < 0x1001 { wait } else { 0x1000 }) as u16;
            let class_roll = random(w);
            let cell = random(w) & 0xF;
            let classes = (div(distance.wrapping_mul(6), radius) + 3).min(8);
            s.state = (rem(class_roll, classes) * 16 - 0x80 + cell) as u8;
            for (t, d) in turned.iter_mut().zip(dir) {
                *t = t.wrapping_add(d);
            }
            let distance = length(&turned);
            let speed_along = |w: &mut World, v: i32| {
                let scaled = (speed as i32).wrapping_mul((random(w) & 0x7F) + 0x40) >> 7;
                div(scaled.wrapping_mul(v), distance) as i16
            };
            s.speed_x = speed_along(w, turned[0]);
            s.speed_y = speed_along(w, turned[1]);
            s.speed_z = speed_along(w, turned[2]);
            s.spin_x = (pitch as u16).wrapping_add((random(w) & 0x1FF) as u16).wrapping_sub(0xFF) as i16;
            s.spin_y = (heading as u16).wrapping_add((random(w) & 0x1FF) as u16).wrapping_sub(0xFF) as i16;
            w.effects.slots.list[slot] = Slot::Shard(s);
            across = grid_step(across, spacing, width);
        }
        along = grid_step(along, spacing, length_half);
    }
}

/// A shard's slowing sideways: `speed` toward 0 by the frame's time times `drag` times `factor` (sin or cos of its
/// heading), not past 0.
fn slow_toward_zero(speed: &mut i16, dt: i32, drag: i32, factor: i32) {
    let slowing = mul12(dt, drag.wrapping_mul(factor) >> 12);
    let value = *speed as i32;
    if value > 0 {
        *speed = if value.wrapping_sub(slowing) < 0 { 0 } else { (*speed as u16 as i32).wrapping_sub(slowing) as i16 };
    } else if value < 0 {
        *speed = if value.wrapping_sub(slowing) >= 0 { 0 } else { (*speed as u16 as i32).wrapping_sub(slowing) as i16 };
    }
}

/// A spin's speed from the shard's speed across it (`a`, `b`): that length, give or take an eighth (a random part of a
/// quarter), at most 0x7FFF, over 256. The random part is drawn again for the value kept unless it was clamped (the
/// game draws it twice).
#[cfg_attr(feature = "compare", track_caller)]
fn spin_speed(w: &mut World, a: i16, b: i16) -> i32 {
    let length = length(&[a as i32, b as i32]);
    let (quarter, eighth) = (length >> 2, length >> 3);
    let v = length.wrapping_add(rem(w.random.next_15_bits(), quarter)).wrapping_sub(eighth);
    if v > 0x7FFF {
        return 0x7F;
    }
    div(length.wrapping_add(rem(w.random.next_15_bits(), quarter)).wrapping_sub(eighth), 256)
}

/// Moves shard `i` a step (the rule half of the game's drawing of it, kept in its order). A waiting shard counts down
/// its wait; at its end it starts flying: its spin directions by where its speed points against its angles, its spin
/// speeds by its speed across each. A flying shard slows sideways along its heading from the pane (more for a larger
/// one), falls (faster for a larger one), moves and spins; it is gone once it is below the ground there (or below 0
/// where the ground is plain), the ground looked up at its place from the pane as if it were a place in the world.
pub fn step_shard(w: &mut World, f: &Frame, i: usize, ground: Ground<'_>) {
    let Slot::Shard(mut s) = w.effects.slots.list[i] else { return };
    let dt = f.delta_time;
    if s.state & 0x80 != 0 {
        let left = (s.wait_or_spins as i32).wrapping_sub(dt);
        s.wait_or_spins = if left < 0 { 0 } else { s.wait_or_spins.wrapping_sub(dt as u16) };
        if s.wait_or_spins == 0 {
            s.state = s.state.wrapping_add(0x80);
            let spin_x_up = (maths::atan2(s.speed_y as i32, s.speed_z as i32) - s.spin_x as i32 > 0) as u16;
            let spin_y_up = maths::atan2(s.speed_x as i32, s.speed_z as i32) - s.spin_y as i32 > 0;
            s.wait_or_spins = (spin_x_up << 7) | if spin_y_up { 0x8000 } else { 0 };
            s.wait_or_spins = s.wait_or_spins.wrapping_add(spin_speed(w, s.speed_y, s.speed_z) as u16);
            s.wait_or_spins = s.wait_or_spins.wrapping_add((spin_speed(w, s.speed_x, s.speed_z) << 8) as u16);
        }
    } else {
        let heading = maths::atan2(s.x as i32, s.z as i32);
        let class = (s.state >> 4) as i32;
        let drag = (class * class + 7) * 0x1800 / 28;
        slow_toward_zero(&mut s.speed_x, dt, drag, maths::sin(&w.data, heading));
        slow_toward_zero(&mut s.speed_z, dt, drag, maths::cos(&w.data, heading));
        let fall = f.gravity.wrapping_mul(class + 9) >> 4;
        let vy = s.speed_y as i32 + fall;
        s.speed_y = if vy > 0x7FFF { 0x7FFF } else { (s.speed_y as u16).wrapping_add(fall as u16) as i16 };
        let step = |v: i16| mul12(dt, v as i32);
        s.x = (s.x as i32).wrapping_add(step(s.speed_x)) as i16;
        s.y = (s.y as i32).wrapping_add(step(s.speed_y)) as i16;
        s.z = (s.z as i32).wrapping_add(step(s.speed_z)) as i16;
        let spins = s.wait_or_spins as i32;
        let turn_x = mul12(dt, (spins & 0x7F) << 7);
        s.spin_x = if spins & 0x80 != 0 {
            (s.spin_x as i32).wrapping_add(turn_x) as i16
        } else {
            (s.spin_x as i32).wrapping_sub(turn_x) as i16
        };
        let turn_y = mul12(dt, (spins >> 1) & 0x3F80);
        s.spin_y = if spins & 0x8000 != 0 {
            (s.spin_y as i32).wrapping_add(turn_y) as i16
        } else {
            (s.spin_y as i32).wrapping_sub(turn_y) as i16
        };
        let under = ground(w, s.x as i32, s.z as i32);
        if (under.kind == 0 && s.y > 0) || under.height < s.y as i32 {
            w.effects.slots.list[i] = Slot::Free;
            return;
        }
    }
    w.effects.slots.list[i] = Slot::Shard(s);
}

/// The texels of shard `s`'s picture cell: 16 by 16, column by bits 0-1, row by bits 2-3 of its state.
fn cell_places(s: &Shard) -> [[f32; 2]; 4] {
    let b = s.state as u32;
    let (l, t) = (((b & 3) << 4) as f32, ((b >> 2 & 3) << 4) as f32);
    let (r, bottom) = (l + 15.0, t + 15.0);
    [[l, t], [r, t], [l, bottom], [r, bottom]]
}

/// Shard `i`, kind 23 + its pane, handed over: a square around its place, its half side its pane's shard size times its
/// class's factor (class squared, plus 4) / 16, turned by its spin angles; its colour the world's at its depth through
/// the fog (the game's own colour, its own light and fog), added.
pub fn hand_over(w: &World, f: &Frame, i: usize, s: &Shard, scene: &mut scene::Frame) {
    if !w.effects.glass.picture_in {
        return;
    }
    let Some(pane) = w.effects.glass.panes.get(s.kind as usize - SHARD_KIND as usize) else { return };
    let class = if s.state & 0x80 != 0 { (s.state as i32 - 0x80) >> 4 } else { (s.state >> 4) as i32 };
    let size = class * class;
    let half = (pane.shard_size as i32).wrapping_mul(size + 4) >> 4;
    let rotation = maths::rotation(&w.data, [s.spin_x as i32, s.spin_y as i32, 0], Order::ZxyInverse);
    let turn = Transform { rotation, translation: [pane.x, 0, pane.z] };
    let corner = |k: usize| -> Vector {
        let x = if k & 1 == 0 { half.wrapping_neg() } else { half };
        let y = if k >= 2 { half.wrapping_neg() } else { half };
        let turned = turn.apply([x as i16 as i32, y as i16 as i32, 0]);
        [(s.x as i32).wrapping_add(turned[0]), (s.y as i32).wrapping_add(turned[1]), (s.z as i32).wrapping_add(turned[2])]
    };
    let corners: [Vector; 4] = std::array::from_fn(corner);
    let depth = corners.iter().map(|&c| view_depth(f, c)).sum::<i32>() >> 2;
    let (_, lit) = w.light.fog.colours(0x80, depth.wrapping_mul(16), w.light.tint);
    scene.hand_item(Item {
        id: Id::of(super::ids::GLASS, i as u64),
        shape: Shape::Decal { corners: corners.map(place_from_4096ths), places: cell_places(s) },
        picture: crate::map::meshes::picture(GLASS),
        colour: tint_from_bytes(lit),
        blend: Blend::Add,
        dither: false,
        mark: None,
        bands: None,
        lit: false,
        nearer: 0.0,
        ordered_at: None,
        // Laid 0x1800 256ths nearer in the game's order (Version 1's gfx/fx/glass.rs:481; the table's first entry at
        // the least, its end, not kept).
        ordered_nearer: Some(24.0),
        layer: 0,
        cut: false,
        flame: false,
        light: None,
    });
}

/// A corner's view depth (256ths of a metre), none behind the eye.
fn view_depth(f: &Frame, c: Vector) -> i32 {
    let at = std::array::from_fn(|i| (c[i] >> 4).wrapping_sub(f.origin[i]) as i16 as i32);
    f.view.apply(at)[2].max(0)
}

/// What the glass decides this step, by name: how many shards are out, and each one's place.
pub fn named(w: &World, put: &mut dyn FnMut(&str, Value)) {
    let shards: Vec<&Shard> = w
        .effects
        .slots
        .list
        .iter()
        .filter_map(|slot| match slot {
            Slot::Shard(s) => Some(s),
            _ => None,
        })
        .collect();
    if shards.is_empty() {
        return;
    }
    put("effects.glass.count", Value::Int(shards.len() as i64));
    put(
        "effects.glass.places",
        Value::List(shards.iter().map(|s| Value::List(vec![Value::Int(s.x as i64), Value::Int(s.y as i64), Value::Int(s.z as i64)])).collect()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::Surface;

    /// The game's sine table as it is shaped.
    fn sine() -> Vec<i16> {
        (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect()
    }

    fn world() -> World {
        let mut w = World::default();
        w.data = std::sync::Arc::new(crate::data::GameData { sine: sine(), ..Default::default() });
        w.effects.slots.reset_to(300);
        w.random.seed = 0x1234_5678;
        w
    }

    fn frame() -> Frame {
        Frame {
            origin: [0; 3],
            view: Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [0, 0, 256] },
            distance: 0,
            moved: Default::default(),
            delta_time: 136,
            gravity: 1176,
            light: true,
            raining: false,
            camera: [0; 3],
        }
    }

    fn shards(w: &World) -> Vec<Shard> {
        w.effects.slots.list.iter().filter_map(|s| if let Slot::Shard(s) = s { Some(*s) } else { None }).collect()
    }

    /// The café's first break: every point of its grid passes (rolled again until it does), each shard kind 23, the
    /// pane kept; each waits a time within a second, its class under 8; the same every run.
    #[test]
    fn the_crash_breaks_the_pane_into_a_grid() {
        let run = || {
            let mut w = world();
            shatter(&mut w, [3276, -5734, 1096499], [1228, -5734, 1096499], 10240, 204, 2457, 1638, 409, 0);
            w
        };
        let w = run();
        let out = shards(&w);
        assert!(out.len() > 50, "{} shards", out.len());
        assert!(out.iter().all(|s| s.kind == 23 && s.wait_or_spins <= 0x1000 && s.state & 0x80 != 0));
        assert!(out.iter().all(|s| (s.state & 0x7F) >> 4 < 8));
        assert_eq!(w.effects.glass.panes[0], Pane { x: 3276, z: 1096499, shard_size: 204 });
        assert_eq!(out, shards(&run()));
    }

    /// A waiting shard counts down and then flies, spin speeds worked out; a flying shard falls.
    #[test]
    fn a_shard_waits_then_flies() {
        let mut w = world();
        w.effects.slots.list[0] = Slot::Shard(Shard {
            kind: 23,
            state: 0x83,
            speed_x: 500,
            speed_y: -400,
            speed_z: 300,
            wait_or_spins: 200,
            ..Shard::default()
        });
        let f = frame();
        let mut ground = |_: &mut World, _: i32, _: i32| Surface { height: 1 << 20, kind: 1, ..Surface::default() };
        step_shard(&mut w, &f, 0, &mut ground);
        let Slot::Shard(s) = w.effects.slots.list[0] else { panic!() };
        assert_eq!((s.state, s.wait_or_spins), (0x83, 64), "136 of 200 gone");
        step_shard(&mut w, &f, 0, &mut ground);
        let Slot::Shard(s) = w.effects.slots.list[0] else { panic!() };
        assert_eq!(s.state, 0x03, "flying");
        let before = s;
        step_shard(&mut w, &f, 0, &mut ground);
        let Slot::Shard(s) = w.effects.slots.list[0] else { panic!() };
        assert!(s.speed_y > before.speed_y, "falls");
        assert!(s.y != before.y);
    }

    /// A shard below the ground is gone; where the ground is plain (kind 0) it is gone below 0.
    #[test]
    fn a_shard_lands() {
        let mut w = world();
        let f = frame();
        w.effects.slots.list[0] = Slot::Shard(Shard { kind: 23, y: 10, ..Shard::default() });
        let mut plain = |_: &mut World, _: i32, _: i32| Surface::default();
        step_shard(&mut w, &f, 0, &mut plain);
        assert_eq!(w.effects.slots.list[0], Slot::Free);
        w.effects.slots.list[0] = Slot::Shard(Shard { kind: 23, y: 10, ..Shard::default() });
        let mut under = |_: &mut World, _: i32, _: i32| Surface { height: 5, kind: 1, ..Surface::default() };
        step_shard(&mut w, &f, 0, &mut under);
        assert_eq!(w.effects.slots.list[0], Slot::Free);
    }

    /// The shard's cell in the glass picture: the state's low bits, 16 by 16.
    #[test]
    fn a_shards_cell() {
        let s = Shard { state: 0b1011, ..Shard::default() };
        assert_eq!(cell_places(&s), [[48.0, 32.0], [63.0, 32.0], [48.0, 47.0], [63.0, 47.0]]);
    }

    /// A division by zero as the game's: -1, or 1 for a negative.
    #[test]
    fn division_by_zero_is_the_games() {
        assert_eq!((div(5, 0), div(-5, 0), rem(7, 0)), (-1, 1, 7));
    }
}
