// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! Split Head's slime (the effect slot kinds 5, 6 and 7).
//!
//! As it moves, globs come off its body (`shed`): each flies off along a heading, slowing, and falls until it lands, with a splat's
//! sound, where it lies as a splat spreading on the ground and fading. While its jaws are open, strands hang between them: each a pair
//! of slots made each frame (`strand`) and freed the same frame as the slots are stepped.
//!
//! The hand-over: a glob a small upright sprite, a splat flat on the ground, added a quarter, both from the blood's picture in its colour
//! row 1; a strand a ribbon between its two ends (the game's EF picture), from the strands made this step. Only what is within 20 metres of
//! Harry (along x plus along z) is drawn.
//!
//! Facts: the translation's gfx/fx/slime.rs. Its place's height kept whole (the original held it in 16 bits: the console's memory).
//!
//! The fixed numbers, and who decided them (the game's own, all): the glob's spawn offsets, its slowing, half the gravity on its fall, the
//! splat's 4.8 seconds, the sound.

use engine::Services;
use engine::scene::{self, Blend, Id, Shape, metres_from_256ths, place_from_4096ths};

use crate::World;
use crate::effects::ids;
use crate::effects::map_fx::{item, view_depth};
use crate::effects::slots::{Frame, Ground, Slot};
use crate::maths;
use crate::records::pictures3d::{SLIME, STRANDS};
use crate::sound::requests;

/// A glob landing.
const SPLAT_SOUND: i32 = 1476;

/// A splat's life: 4.8 seconds (4.12).
const SPLAT_LIFE: i32 = 0x4CC0;

/// The effect kinds: a strand's first end, its second, a glob or splat.
const STRAND: u8 = 5;
const STRAND_END: u8 = 6;
const GLOB: u8 = 7;

/// The strands' names in the drawing: from here on, past any the slots give (`Slots::drawn_as`).
const STRANDS_NAMED: u64 = 1 << 40;

/// A glob or splat: its place (4096ths of a metre), whether it has landed, its fall speed while flying or its age once landed
/// (4.12), its speed along its heading, its heading, its size (16 to 47), its picture's cell and mirroring (0 to 15).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Glob {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub landed: bool,
    pub fall_or_age: i32,
    pub speed: i32,
    pub heading: i16,
    pub size: u8,
    pub look: u8,
}

/// A strand's first end (256ths of a metre): which of the game's strands it is (`strand`), its picture row, its shade and its other end's
/// slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Strand {
    pub which: u8,
    pub at: [i32; 3],
    pub row: u8,
    pub shade: u8,
    pub other: usize,
}

/// The slime's state from step to step: the splats landed this step, sounded once the slots have run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slime {
    pub splats: Vec<[i32; 3]>,
    /// The strands made this step, as the game drew and freed them (their ends, a picture row and a shade), and that step.
    pub strands: Vec<StrandLook>,
    pub strands_step: u32,
}

/// A strand as drawn: which of the game's strands it is, both ends (256ths of a metre), its picture row and its shade.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StrandLook {
    pub which: u8,
    pub a: [i32; 3],
    pub b: [i32; 3],
    pub row: u8,
    pub shade: u8,
}

/// A slot's kind number.
pub fn kind_of(slot: &Slot) -> u8 {
    match slot {
        Slot::Strand(_) => STRAND,
        Slot::StrandEnd(_) => STRAND_END,
        _ => GLOB,
    }
}

fn mul_q12(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

#[cfg_attr(feature = "compare", track_caller)]
fn below(w: &mut World, n: i32) -> i32 {
    w.random.next_15_bits() % n
}

/// A glob comes off near (`x`, `y`, `z`, 256ths: up to a quarter metre to either side, up to half a metre below) flying at `speed` along
/// `heading`, its size and look at random; the slot taken first (slime.rs:146-162).
pub fn shed(w: &mut World, [x, y, z]: [i32; 3], speed: i32, heading: i32) {
    let slot = w.effects.slots.take(Slot::Glob(Glob::default()));
    let dx = below(w, 64);
    let dy = below(w, 64);
    let dz = below(w, 64);
    let size = below(w, 32) + 16;
    let look = below(w, 16);
    let glob = Glob {
        x: x.wrapping_add(dx).wrapping_sub(32).wrapping_mul(16),
        y: y.wrapping_add(dy).wrapping_mul(16),
        z: z.wrapping_add(dz).wrapping_sub(32).wrapping_mul(16),
        landed: false,
        fall_or_age: 0,
        speed,
        heading: heading as i16,
        size: size as u8,
        look: look as u8,
    };
    w.effects.slots.list[slot] = Slot::Glob(glob);
}

/// A strand for this frame from `a` to `b` (256ths of a metre): picture row `row`, shade `shade` (slime.rs:343-365). `which` is its place in
/// the game's list of strands: its name for the drawing (`hand_over_strands`), the same every step whatever slots it takes.
pub fn strand(w: &mut World, which: usize, row: i32, shade: i32, [a, b]: [[i32; 3]; 2]) {
    let first = w.effects.slots.take(Slot::Strand(Strand::default()));
    let second = w.effects.slots.take(Slot::StrandEnd(b));
    w.effects.slots.list[first] = Slot::Strand(Strand { which: which as u8, at: a, row: row as u8, shade: shade as u8, other: second });
}

/// Glob `i` this step (slime.rs:170-195, 245-256, 329-336): flying, on along its heading, slowing by half a metre a second, falling faster
/// by half the gravity each frame; when it reaches the ground (or y 0) it lands there with a splat. Landed, it ages and ends after 4.8
/// seconds.
pub fn step_glob(w: &mut World, f: &Frame, i: usize, ground: Ground<'_>) {
    let Slot::Glob(mut g) = w.effects.slots.list[i] else { return };
    if g.landed {
        g.fall_or_age = g.fall_or_age.wrapping_add(f.delta_time);
        if g.fall_or_age > SPLAT_LIFE {
            w.effects.slots.list[i] = Slot::Free;
            return;
        }
        w.effects.slots.list[i] = Slot::Glob(g);
        return;
    }
    let along_x = g.speed.wrapping_mul(maths::sin(&w.data, g.heading as i32)) >> 12;
    g.y = g.y.wrapping_add(mul_q12(f.delta_time, g.fall_or_age));
    g.x = g.x.wrapping_add(mul_q12(f.delta_time, along_x));
    let along_z = g.speed.wrapping_mul(maths::cos(&w.data, g.heading as i32)) >> 12;
    g.z = g.z.wrapping_add(mul_q12(f.delta_time, along_z));
    g.fall_or_age = g.fall_or_age.wrapping_add(f.gravity >> 1);
    g.speed = (g.speed - mul_q12(f.delta_time, 0x800)).max(0);
    let height = ground(w, g.x, g.z).height;
    if height < g.y || g.y > 0 {
        g.y = height.min(0);
        g.landed = true;
        g.fall_or_age = 0;
        w.effects.slime.splats.push([g.x, g.y, g.z]);
    }
    w.effects.slots.list[i] = Slot::Glob(g);
}

/// Strand `i` this step: its look is the frame's only, both its slots freed (slime.rs:372-382).
pub fn step_strand(w: &mut World, i: usize) {
    let Slot::Strand(strand) = w.effects.slots.list[i] else { return };
    w.effects.slots.list[i] = Slot::Free;
    let mut b = None;
    if let Some(slot) = w.effects.slots.list.get_mut(strand.other) {
        if let Slot::StrandEnd(end) = *slot {
            b = Some(end);
        }
        *slot = Slot::Free;
    }
    let slime = &mut w.effects.slime;
    if slime.strands_step != w.clock.ticks {
        slime.strands.clear();
        slime.strands_step = w.clock.ticks;
    }
    if let Some(b) = b {
        slime.strands.push(StrandLook { which: strand.which, a: strand.at, b, row: strand.row, shade: strand.shade });
    }
}

/// The splats landed this step, each sounded at its place.
pub fn sound_splats(w: &mut World, s: &mut Services<'_>) {
    for at in std::mem::take(&mut w.effects.slime.splats) {
        requests::play_at(w, s, SPLAT_SOUND, at, 128, 0);
    }
}

// ---- The hand-over -----------------------------------------------------------------------------------------------------

/// Whether (x, z, 4096ths) is more than 20 metres from Harry along x plus along z: the game draws neither globs nor splats there.
fn far_from_harry(w: &World, x: i32, z: i32) -> bool {
    w.harry.position[0].wrapping_sub(x).wrapping_abs().wrapping_add(w.harry.position[2].wrapping_sub(z).wrapping_abs()) > 20 * 4096
}

/// Glob `i` handed over, flying or landed.
pub fn hand_over_glob(w: &World, f: &Frame, i: usize, g: &Glob, scene: &mut scene::Frame) {
    if far_from_harry(w, g.x, g.z) {
        return;
    }
    if g.landed {
        hand_over_splat(w, f, i, g, scene);
        return;
    }
    let lit = (w.light.shade_at(g.x, g.y, g.z) as i32 * 0x31) >> 5;
    let shade = lit.min(0xC4) as u8;
    let tilt = ((w.camera.angles[0] as i32 + 0x400) >> 9) + 7;
    let (width, height) = (metres_from_256ths(8), metres_from_256ths(2 * tilt));
    let places = [[0.0, 0.0], [31.0, 0.0], [0.0, 31.0], [31.0, 31.0]];
    let shape = Shape::Sprite { place: place_from_4096ths([g.x, g.y, g.z]), size: [width, height], places, from_corner: false };
    let mut it = item(Id::of(ids::SLIME, w.effects.slots.drawn_as(i)), shape, SLIME, [shade; 3], Blend::AddQuarter);
    it.nearer = metres_from_256ths(8);
    scene.hand_item(it);
}

/// A splat handed over: a square flat on the ground spreading from 8 toward its size, its cell a row further down each 0.6 seconds, its
/// shade 255 less 16 for each 0.3 seconds of age and no brighter than the light there.
fn hand_over_splat(w: &World, f: &Frame, i: usize, g: &Glob, scene: &mut scene::Frame) {
    let age = g.fall_or_age;
    let shade = (0xFF - (age.wrapping_sub(f.delta_time) * 16 / 1228)).max(0);
    let size = g.size as i32;
    let half = size.min(age * size / 2456 + 8);
    let (x, y, z) = (g.x >> 4, g.y >> 4, g.z >> 4);
    let corners = [(-half, half), (half, half), (-half, -half), (half, -half)].map(|(dx, dz)| [x + dx, y, z + dz]).map(scene::place_from_256ths);
    let lit = shade.wrapping_mul(w.light.shade_at(g.x, g.y, g.z) as i32) >> 7;
    let shade = shade.min(lit) as u8;
    let look = g.look as i32 & 7;
    let left = ((g.look & 8) == 0) as i32;
    let (not_bit0, not_bit1) = ((look ^ 1) & 1, ((look >> 1) ^ 1) & 1);
    let far_side = |bit: i32| bit == (look >> 2) & 1;
    let side = |far_when: bool, bit: i32| if far_side(bit) == far_when { 31 } else { 0 };
    let parts = [
        [side(false, not_bit0 ^ not_bit1), if look >= 4 { 31 } else { 0 }],
        [side(false, not_bit0), side(true, not_bit1)],
        [side(true, not_bit0), side(false, not_bit1)],
        [side(true, not_bit0 ^ not_bit1), if look < 4 { 31 } else { 0 }],
    ];
    let (u, v) = (left << 5, (age / 2456).min(7) << 5);
    let places = parts.map(|[du, dv]| [(u + du) as f32, (v + dv) as f32]);
    let mut it = item(Id::of(ids::SLIME, w.effects.slots.drawn_as(i)), Shape::Decal { corners, places }, SLIME, [shade; 3], Blend::AddQuarter);
    it.nearer = metres_from_256ths(16);
    scene.hand_item(it);
}

/// The strands made this step: a ribbon from one end to the other, wider the closer the ends are (24 at most, at least a pixel wide on the
/// screen), its picture row by the strand, its shade by the light at its middle. Each keeps its own name from step to step (`StrandLook::which`),
/// for the picture's blend between two steps. Not its place among the strands made: they are made in their slots' order, the slots are taken
/// anew each step on from the last taken, and where the taking comes round to the list's start the order turns, so a strand was blended with
/// another one's ends and slid across the mouth.
pub fn hand_over_strands(w: &World, f: &Frame, scene: &mut scene::Frame) {
    let slime = &w.effects.slime;
    if slime.strands_step != w.clock.ticks {
        return;
    }
    for s in &slime.strands {
        let (ax, az) = ((s.a[0].wrapping_sub(s.b[0])) >> 6, (s.a[2].wrapping_sub(s.b[2])) >> 6);
        let apart = (maths::sqrt(ax.wrapping_mul(ax).wrapping_add(az.wrapping_mul(az)) as u32) as i32) << 6;
        let half = mul_q12(4096 - apart, 24);
        let middle: [i32; 3] = std::array::from_fn(|k| s.a[k].wrapping_add(s.b[k]).wrapping_mul(16) >> 1);
        let near = view_depth(f, s.a.map(|c| c << 4));
        let far = view_depth(f, s.b.map(|c| c << 4));
        let depth = (near.min(far) * 3 + near.max(far)) >> 2;
        let half = half.max(depth / f.distance.max(1));
        let lit = (s.shade as i32 * w.light.shade_at(middle[0], middle[1], middle[2]) as i32) >> 6;
        let shade = (s.shade as i32).min(lit) as u8;
        let v = s.row as f32 * 12.0;
        let places = [[0.0, v], [0.0, v + 11.0], [127.0, v], [127.0, v + 11.0]];
        let shape = Shape::Streak { from: scene::place_from_256ths(s.a), to: scene::place_from_256ths(s.b), width: metres_from_256ths(half * 2), places, colours: [[128; 3]; 2] };
        scene.hand_item(item(Id::of(ids::SLIME, STRANDS_NAMED + s.which as u64), shape, STRANDS, [shade; 3], Blend::AddQuarter));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::slots;
    use crate::physics::Surface;

    fn world() -> World {
        let mut w = crate::chars::testing::world(crate::chars::testing::data());
        w.effects.reset_to(8, 0);
        w.clock.delta_time = 136;
        w.clock.gravity = 4096;
        w
    }

    fn level(height: i32) -> impl FnMut(&mut World, i32, i32) -> Surface {
        move |_, _, _| Surface { height, kind: 1, ..Surface::default() }
    }

    /// A glob flies on, falling, then lands on the ground with a splat; a landed glob ages and is freed after 4.8 seconds.
    #[test]
    fn a_glob_lands_and_ends() {
        let mut w = world();
        let at = w.effects.slots.take(Slot::Glob(Glob { y: -4096, speed: 4096, ..Glob::default() }));
        let f = slots::begin(&mut w);
        step_glob(&mut w, &f, at, &mut level(0));
        let Slot::Glob(g) = w.effects.slots.list[at] else { panic!("it ended") };
        assert!(!g.landed);
        assert_eq!(g.fall_or_age, 2048);
        assert_eq!(g.z, 136);
        let mut low = level(-8192);
        step_glob(&mut w, &f, at, &mut low);
        let Slot::Glob(g) = w.effects.slots.list[at] else { panic!("it ended") };
        assert!(g.landed);
        assert_eq!((g.y, g.fall_or_age), (-8192, 0));
        assert_eq!(w.effects.slime.splats.len(), 1);
        w.effects.slots.list[at] = Slot::Glob(Glob { landed: true, fall_or_age: SPLAT_LIFE, ..g });
        step_glob(&mut w, &f, at, &mut level(0));
        assert_eq!(w.effects.slots.list[at], Slot::Free);
    }

    /// A strand's two slots are taken and both freed by its step.
    #[test]
    fn a_strand_frees_both_slots() {
        let mut w = world();
        strand(&mut w, 0, 2, 196, [[1, 2, 3], [4, 5, 6]]);
        assert_eq!(w.effects.slots.list[1], Slot::StrandEnd([4, 5, 6]));
        step_strand(&mut w, 0);
        assert_eq!((w.effects.slots.list[0], w.effects.slots.list[1]), (Slot::Free, Slot::Free));
    }

    /// Six strands made each step keep their own names, wherever their slots come round to the list's start (14 slots, 12 taken a step):
    /// the strand of each name has the same ends in every step.
    #[test]
    fn each_strand_keeps_its_name() {
        let mut w = world();
        w.effects.reset_to(14, 0);
        let places = |n: i32| [[n * 256, 0, 0], [n * 256, 512, 0]];
        for tick in 1..=7 {
            w.clock.ticks = tick;
            for n in 0..6 {
                strand(&mut w, n as usize, 2, 196, places(n));
            }
            let f = slots::begin(&mut w);
            slots::step_on(&mut w, &f, &mut level(0));
            let mut frame = scene::Frame::default();
            slots::hand_over(&w, &mut frame);
            assert_eq!(frame.items.len(), 6, "step {tick}");
            for n in 0..6 {
                let id = Id::of(ids::SLIME, STRANDS_NAMED + n as u64);
                let Some(Shape::Streak { from, to, .. }) = frame.items.iter().find(|i| i.id == id).map(|i| i.shape) else { panic!("strand {n}") };
                assert_eq!([from, to], places(n).map(scene::place_from_256ths), "strand {n} in step {tick}");
            }
        }
    }

    /// A strand's look outlives its slots until the step's hand-over; a splat spreads and fades through its life.
    #[test]
    fn the_strand_and_the_splat_hand_over() {
        let mut w = world();
        w.clock.ticks = 7;
        strand(&mut w, 0, 2, 196, [[0, 0, 0], [256, 0, 0]]);
        step_strand(&mut w, 0);
        let f = slots::begin(&mut w);
        let mut frame = scene::Frame::default();
        hand_over_strands(&w, &f, &mut frame);
        let [it] = frame.items.as_slice() else { panic!("no strand") };
        assert_eq!((it.blend, it.picture.as_str()), (Blend::AddQuarter, "pictures3d/strands"));
        let Shape::Streak { places, .. } = it.shape else { panic!() };
        assert_eq!((places[0], places[3]), ([0.0, 24.0], [127.0, 35.0]));
        w.clock.ticks = 8;
        frame.items.clear();
        hand_over_strands(&w, &f, &mut frame);
        assert!(frame.items.is_empty(), "a step later it is gone");
        let g = Glob { landed: true, fall_or_age: 2456, size: 32, look: 8, ..Glob::default() };
        hand_over_glob(&w, &f, 3, &g, &mut frame);
        let [it] = frame.items.as_slice() else { panic!("no splat") };
        let Shape::Decal { corners, places } = it.shape else { panic!() };
        assert_eq!(corners[1][0] - corners[0][0], 2.0 * 32.0 / 256.0);
        assert_eq!((places[0][1], it.picture.as_str()), (32.0 + places[0][1] - 32.0, "pictures3d/slime"));
    }

    /// A glob comes off at a random place near the spot, its random numbers drawn in the game's order.
    #[test]
    fn a_glob_is_shed() {
        let mut w = world();
        shed(&mut w, [100, 200, 300], 500, 1024);
        let Slot::Glob(g) = w.effects.slots.list[0] else { panic!("no glob") };
        assert!((g.x - 100 * 16).abs() <= 32 * 16);
        assert!((16..48).contains(&(g.size as i32)));
        assert!(g.look < 16);
        assert_eq!((g.speed, g.heading, g.landed), (500, 1024, false));
    }
}
