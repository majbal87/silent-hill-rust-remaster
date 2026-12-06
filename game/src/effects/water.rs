// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map's running water and the light's shine on water (Version 1's and Version 2's gfx/fx/water.rs and the water
//! half of flare.rs).
//!
//! **The school's water** (maps 1_s02 and 1_s03: the drain's stream and the valve's fall): a chain of up to four
//! segments, each a stream flowing along its heading on the ground (from its height to the next segment's) or a fall
//! straight down, both its run long. The map's water step (`run`, each step the system runs) sets the segments'
//! directions and draws the streams as sheets of scrolling water (`build_sheets`: rows of quads along each run, the
//! first row as far along as the sheet's scroll, the others a texture length apart, the last up to the run, shaded by
//! the light, dimmer where the segments join at an angle). The drops (slot kind 27) run over them: `start` scatters
//! them over the water; a drop moves along its segment, flowing on a stream or falling (by gravity, up to a speed),
//! fading in over its streak at the start and out past the run; then it starts over at the next segment (`place_drop`).
//! `stop` frees the drops.
//!
//! **The shine on water** (the drains, maps 5_s00, 6_s03 and the like): while the place's light has a lens flare and
//! stands over one of its water zones (`step_shine`, each step), the zone's water picture moves on: the chunks' water
//! (their material `DWAVE`) is a 32 x 32 picture worked out by the game each step from two scrolling layers of the
//! drains' wave picture. Here the converter bakes the picture for each of the 128 steps the two scrolls take to come
//! round (`WAVE_STEPS`, picture `DWAVE`) and the hand-over names this step's layer. Over a zone of kind 1 (a surface
//! that reflects) the light's reflection in the water and a ring of glow on the surface are drawn (`hand_over_shine`).
//!
//! The rules run in the game's order (the look is made before a drop moves where the game's drawing reads it so, the
//! random draws in order). The hand-over draws what the step left.
//!
//! The fixed numbers, and who decided them: the slot kind, the scattered placing, the drops' speeds (0.75 to 1.24 of
//! the segment's on a stream, 112 to 143 on a fall), the fastest fall (6 m/s), the fading, the sheet's texture rows, the
//! reflection and the ring's sizes: the game's. Arrays of four in the game, read past their end for the segment after
//! the last: here the list holds that segment. The sheet's 16 rows were the console's memory: no limit here. The game puts
//! the reflection and the ring deep in its draw order, behind what stands nearer: here they lie where they are and
//! are drawn at that place of the order (`Item::ordered_at`).
//!
//! What changed from the original, and why: the wave picture is baked once at conversion (it is the same pixels each
//! time round), so nothing is drawn into a picture each step. Listed in docs/notes/differences-from-the-original.md.

use engine::Services;
use engine::scene::{self, Blend, Id, Item, PictureName, Shape, metres_from_256ths, place_from_4096ths, tint_from_bytes};

use crate::World;
use crate::environment::POINT_LIGHT;
use crate::maths::{self, Vector};
use crate::records::maps::WaterZone;
use crate::records::pictures3d::{WATER_DROPS, WATER_SHEET, WAVE, WAVE_LAYERS, WAVE_REFLECTION};

use super::map_fx::{self, WATER_ON, div, item, mul12, mul12_short, rem};
use super::slots::{Frame, Slot};

/// The slot kinds of the drops and of the splashes where they fall (the roof's drains).
pub const DROP: u8 = 27;
pub const SPLASH: u8 = 28;
const OTHER_DROP: u8 = SPLASH;

/// How a drop is placed: anywhere on its segment, as the water starts.
const SCATTERED: i32 = 2;
/// The fastest a drop falls (6 m/s).
const FASTEST_FALL: i32 = 0x6000;

/// The ring's corners' colours (the game's): the warm middle, the inner ring's edge, its faint outer and the outer's.
const MIDDLE: [u8; 3] = [24, 22, 12];
const INNER: [u8; 3] = [20, 18, 12];
const INNER_EDGE: [u8; 3] = [4, 4, 4];
const OUTER_MIDDLE: [u8; 3] = [8, 8, 4];
const OUTER: [u8; 3] = [4, 8, 4];
const OUTER_EDGE: [u8; 3] = [0, 0, 0];

/// A segment of the water: where it starts (4096ths of a metre; y as the game holds it, 16 bits), how far it runs, whether
/// it falls, its heading, its sheet's width, the length of its sheet's texture, how fast the sheet scrolls and how far
/// it has, the drops' width, their streak's length and their speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Segment {
    pub x: i32,
    pub y: i16,
    pub z: i32,
    pub run: u16,
    pub falls: bool,
    pub heading: i16,
    pub sheet_width: u16,
    pub tile: u16,
    pub flow_speed: i16,
    pub flow: u16,
    pub drop_width: u16,
    pub streak: u16,
    pub drop_speed: i16,
}

/// A stream's directions for its drops (the game's work area, as the step left them): its sine and cosine and half the
/// drops' width and their streak along them; a fall's: its half width across the view (the left and right edges' x and
/// z moves).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Direction {
    sin: i16,
    cos: i16,
    half_z: i32,
    half_x: i32,
    length_x: i32,
    length_z: i32,
    left: (i16, i16),
    right: (i16, i16),
}

/// One quad of a sheet, as the step left it: its four corners (4096ths of a metre), texels and shades.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SheetQuad {
    corners: [Vector; 4],
    places: [[i32; 2]; 4],
    shades: [u8; 4],
    segment: u32,
    k: u32,
}

/// The map's water: the map's script fills the segments, `drops` (how many), `streams` (how many segments); the
/// segment after the last, read for the last's end, is held at the list's end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Water {
    pub segments: Vec<Segment>,
    pub drops: i16,
    pub streams: u8,
    directions: Vec<Direction>,
    sheets: Vec<SheetQuad>,
    /// The drains' wave picture as a map reads it; the steps the water has moved (the steps that take time); this
    /// step's reflective surface height and the light (none: not over a reflective zone this step).
    pub wave_picture: super::map_fx::Picture,
    pub wave_steps: u32,
    surface: Option<i32>,
    /// Where the map's water splashes, by source (the roof's drains: the map's script fills them).
    pub splash_sources: Vec<SplashSource>,
}

impl Water {
    /// Segment `i`, none past the end of the list.
    fn seg(&self, i: i32) -> Segment {
        self.segments.get(i as usize).copied().unwrap_or_default()
    }

    /// The segments in use.
    pub fn active(&self) -> impl Iterator<Item = &Segment> {
        self.segments.iter().take(self.streams as usize)
    }
}

/// Where a drain's water splashes: the middle (x, z, 4096ths), the splashes' height, the direction they spread to, how
/// far, how big, how long one lasts (4.12 seconds), how many start at once and the shape they spread in (0 a point, 1 a
/// line across `direction`, 2 a disc, 3 a ring, 4 half a ring facing `direction`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SplashSource {
    pub x: i32,
    pub z: i32,
    pub y: i16,
    pub direction: i16,
    pub spread: i16,
    pub size: i16,
    pub life: i16,
    pub count: i16,
    pub shape: u8,
}

/// A splash (an effect slot): where it is, how old (4.12 seconds), its picture of four, its size, its source; what the
/// hand-over reads of it this step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Splash {
    pub x: i32,
    pub z: i32,
    pub y: i16,
    pub age: i16,
    pub picture: u8,
    pub size: u8,
    pub source: u8,
    shown: Option<SplashShown>,
}

/// What the hand-over reads of a splash: its half width and height (256ths of a metre), its shade.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SplashShown {
    half_width: i32,
    height: i32,
    shade: u8,
}

/// A drop (an effect slot): where it is (4096ths of a metre; y as the game holds it), its segment times 4 plus its
/// picture (0, 2 or 3), its fall speed, how far along its segment and its speed; what the hand-over reads of it this
/// step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drop {
    pub x: i32,
    pub y: i16,
    pub z: i32,
    pub cell: u8,
    pub fall: u16,
    pub along: u16,
    pub speed: u16,
    shown: Option<Shown>,
}

/// What the hand-over reads of a drop: its streak's four corners, their texels, its shade.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Shown {
    corners: [Vector; 4],
    places: [[i32; 2]; 4],
    shade: u8,
}

/// A random value in 0..`n` (a signed remainder, the game's), the 16 bits the game keeps.
fn splash_random(w: &mut World, n: i32) -> i16 {
    rem(w.random.next_15_bits(), n) as i16
}

/// Splash `d` placed by source `source`: somewhere in the source's shape at its height; new (`again` false) at a random
/// age within its life, else its life younger than it was; one of four pictures, a size of 96-159.
fn place_splash(w: &mut World, d: &mut Splash, source: usize, again: bool) {
    let from = w.effects.map_fx.water.splash_sources.get(source).copied().unwrap_or_default();
    let spread = from.spread as i32;
    match from.shape {
        0 => {
            d.x = from.x;
            d.z = from.z;
        }
        1 => {
            let along = rem(w.random.next_15_bits(), spread).wrapping_sub(spread >> 1) as i16 as i32;
            d.x = from.x.wrapping_add(along.wrapping_mul(maths::sin(&w.data, from.direction as i32)) >> 12);
            d.z = from.z.wrapping_add(along.wrapping_mul(maths::cos(&w.data, from.direction as i32)) >> 12);
        }
        2 => {
            let (mut dx, mut dz) = (0i16, 0i16);
            let mut i = 0;
            while i < 8 {
                dx = (rem(w.random.next_15_bits(), spread.wrapping_mul(2)).wrapping_sub(spread)) as i16;
                dz = (rem(w.random.next_15_bits(), spread.wrapping_mul(2)).wrapping_sub(spread)) as i16;
                let (x, z) = (dx as i32, dz as i32);
                if x * x + z * z < spread.wrapping_mul(spread) {
                    break;
                }
                i += 1;
            }
            if i == 8 {
                dz = 0;
                dx = 0;
            }
            d.x = from.x.wrapping_add(dx as i32);
            d.z = from.z.wrapping_add(dz as i32);
        }
        3 => {
            let angle = (w.random.next_15_bits() as u32 % 4096) as i16 as i32;
            d.x = from.x.wrapping_add(spread.wrapping_mul(maths::sin(&w.data, angle)) >> 12);
            d.z = from.z.wrapping_add(spread.wrapping_mul(maths::cos(&w.data, angle)) >> 12);
        }
        4 => {
            let angle = (from.direction as i32).wrapping_add((w.random.next_15_bits() as u32 % 2048) as i32).wrapping_sub(1024) as i16 as i32;
            d.x = from.x.wrapping_add(spread.wrapping_mul(maths::sin(&w.data, angle)) >> 12);
            d.z = from.z.wrapping_add(spread.wrapping_mul(maths::cos(&w.data, angle)) >> 12);
        }
        _ => {}
    }
    d.y = from.y;
    if !again {
        d.age = splash_random(w, from.life as i32);
    } else {
        d.age = d.age.wrapping_sub(from.life);
    }
    d.picture = (w.random.next_15_bits() as u32 % 4) as u8;
    d.size = (w.random.next_15_bits() as u32 % 64 + 96) as u8;
    d.source = source as u8;
}

/// Starts source `source`'s splashes: as many as it has, each in an effect slot of its kind.
pub fn start_splashes(w: &mut World, source: usize) {
    let count = w.effects.map_fx.water.splash_sources.get(source).map_or(0, |s| s.count);
    for _ in 0..count {
        let i = w.effects.slots.take(Slot::Splash(Splash::default()));
        let mut d = Splash::default();
        place_splash(w, &mut d, source, false);
        w.effects.slots.list[i] = Slot::Splash(d);
    }
}

/// Splash `i` stepped: it ages; past its life it is placed again and not shown this step. Else its half width (growing
/// and shrinking with a sine over its life, as the game draws it at the frame's distance), its height (flattened as the
/// camera looks down) and shade (brightening then fading, by the light there).
pub fn step_splash(w: &mut World, f: &Frame, i: usize) {
    let Slot::Splash(mut d) = w.effects.slots.list[i] else { return };
    d.age = d.age.wrapping_add(f.delta_time as i16);
    let source = d.source as usize;
    let from = w.effects.map_fx.water.splash_sources.get(source).copied().unwrap_or_default();
    if d.age as u16 as i32 > from.life as i32 {
        d.shown = None;
        place_splash(w, &mut d, source, true);
        w.effects.slots.list[i] = Slot::Splash(d);
        return;
    }
    let life = from.life as i32;
    let phase = div((d.age as u16 as i32) << 12, life);
    let grow = mul12(from.size as i32 * d.size as i32, maths::sin(&w.data, phase >> 2)) >> 12;
    let pitch = maths::to_angles_yxz(&w.view.camera_world.rotation)[0];
    let height = grow.wrapping_mul(0x800 - pitch.abs()) >> 10;
    let mut shade = if phase < 0x800 { mul12(phase * 2, 0x80) } else { 0x80 - mul12((phase - 0x800) * 2, 0x80) };
    shade = shade.wrapping_mul(w.light.shade_at(d.x, d.y as i32, d.z) as i32) >> 7;
    d.shown = Some(SplashShown { half_width: grow, height, shade: shade as u8 });
    w.effects.slots.list[i] = Slot::Splash(d);
}

/// How far back in the game's order the water's drops, sheets and splashes are laid (their order alone: Version 1's
/// gfx/fx/water.rs:568, :736 and map1_s03.rs:1086, 256 256ths farther).
const WATER_BEHIND: f32 = 1.0;

/// Splash `i` handed over, as the step left it: a sprite facing the camera, its foot on the water, from the upper left of
/// the water's picture (four 64 x 32 cells) in the drops' colours, added.
pub fn hand_over_splash(w: &World, i: usize, d: &Splash, scene: &mut scene::Frame) {
    let Some(shown) = d.shown else { return };
    if !w.effects.map_fx.water_picture.is_in {
        return;
    }
    let (v, v_end) = ((d.picture as i32) << 5, ((d.picture as i32) << 5) + 31);
    let f = |u: i32, v: i32| [u as f32, v as f32];
    let places = [f(0, v), f(63, v), f(0, v_end), f(63, v_end)];
    // The sprite's middle is half its height up from the point its foot stands on.
    let middle = [d.x, (d.y as i32).wrapping_sub(shown.height << 3), d.z];
    let size = [metres_from_256ths(shown.half_width * 2), metres_from_256ths(shown.height)];
    let shape = Shape::Sprite { place: place_from_4096ths(middle), size, places, from_corner: false };
    let it = item(Id::of(super::ids::WATER_SPLASH, i as u64), shape, WATER_DROPS, [shown.shade; 3], Blend::Add);
    scene.hand_item(Item { ordered_nearer: Some(-WATER_BEHIND), ..it });
}

/// Starts the water: up to its drop count of free slots become drops scattered over it, every sheet's scroll back to
/// 0, and the map's water step on (water.rs:228-245).
pub fn start(w: &mut World) {
    for _ in 0..w.effects.map_fx.water.drops {
        let i = w.effects.slots.take(Slot::WaterDrop(Drop::default()));
        let water = std::mem::take(&mut w.effects.map_fx.water);
        let mut d = Drop::default();
        place_drop(w, &water, &mut d, SCATTERED, 0);
        w.effects.map_fx.water = water;
        w.effects.slots.list[i] = Slot::WaterDrop(d);
    }
    for i in 0..w.effects.map_fx.water.streams as usize {
        w.effects.map_fx.water.segments[i].flow = 0;
    }
    w.effects.map_fx.systems |= WATER_ON;
}

/// Stops the water: every drop's slot freed and the map's water step off (water.rs:250-257).
pub fn stop(w: &mut World) {
    for slot in &mut w.effects.slots.list {
        if slot.kind() == DROP || slot.kind() == OTHER_DROP {
            *slot = Slot::Free;
        }
    }
    w.effects.map_fx.systems &= !WATER_ON;
}

/// Places drop `d` on a segment (water.rs:191-225): scattered (`how` 2: a random segment, a random way along it, on a
/// stream that far along its heading, on a fall that far down), else at the start of segment `segment` (wrapping to the
/// first). Its speed: on a stream the segment's drop speed by 0.75 to 1.24, on a fall 112 to 143; a random picture.
fn place_drop(w: &mut World, water: &Water, d: &mut Drop, how: i32, segment: i32) {
    let streams = water.streams as i32;
    let segment = if how == SCATTERED {
        let segment = rem(w.random.next_15_bits(), streams);
        d.along = rem(w.random.next_15_bits(), water.seg(segment).run as i32) as u16;
        segment
    } else {
        d.along = 0;
        rem(segment, streams)
    };
    let s = water.seg(segment);
    d.x = s.x;
    d.y = s.y;
    d.z = s.z;
    if !s.falls {
        if how == SCATTERED {
            let (sin, cos) = (maths::sin(&w.data, s.heading as i32), maths::cos(&w.data, s.heading as i32));
            d.x = d.x.wrapping_add(mul12_short(d.along as i32, sin));
            d.z = d.z.wrapping_add(mul12_short(d.along as i32, cos));
        }
        let by = (w.random.next_15_bits() as u32 % 64) as i32 + 96;
        d.speed = ((s.drop_speed as i32).wrapping_mul(by) >> 7) as u16;
    } else {
        if how == SCATTERED {
            d.y = (d.y as i32).wrapping_add(d.along as i16 as i32) as i16;
        }
        d.speed = ((w.random.next_15_bits() as u32 % 32) as i32 + 112) as u16;
        d.fall = 0;
    }
    let picture = w.random.next_15_bits() % 3;
    let picture = if picture != 0 { picture + 1 } else { 0 };
    d.cell = (picture + segment * 4) as u8;
}

/// The picture's fade by how far along its segment a drop is: fading in over the streak's length at the start, out over
/// it past the run (4.12, 1.0 between); the texel rows to draw (from the top while fading out); the head or tail
/// height of a stream's drop where they are set here (`heights`).
fn fade_by_place(s: &Segment, next: &Segment, along: i32, heights: Option<(&mut i16, &mut i16)>) -> (i32, u8, u8) {
    let (streak, run) = (s.streak as i32, s.run as i32);
    if along < streak {
        let fade = div(along.wrapping_shl(12), streak);
        if let Some((head, _)) = heights {
            *head = s.y;
        }
        (fade, 0, (fade >> 6) as u8)
    } else if run < along {
        let fade = div((run + streak - along).wrapping_shl(12), streak);
        if let Some((_, tail)) = heights {
            *tail = next.y;
        }
        (fade, (63 - (fade >> 6)) as u8, (fade >> 6) as u8)
    } else {
        (4096, 0, 63)
    }
}

/// Drop `i` stepped (water.rs:265-500's rules, in the game's order): it moves (along a stream by its speed, down a fall
/// by its growing fall speed), and once past its run plus its streak it starts over at the next segment and is not
/// shown this step.
pub fn step_drop(w: &mut World, f: &Frame, i: usize) {
    let Slot::WaterDrop(mut d) = w.effects.slots.list[i] else { return };
    let water = std::mem::take(&mut w.effects.map_fx.water);
    d.shown = move_drop(w, f, &water, &mut d);
    w.effects.map_fx.water = water;
    w.effects.slots.list[i] = Slot::WaterDrop(d);
}

/// Drop `d` moved and what it looks like this step.
fn move_drop(w: &mut World, f: &Frame, water: &Water, d: &mut Drop) -> Option<Shown> {
    let segment = (d.cell >> 2) as i32;
    let (s, next) = (water.seg(segment), water.seg(segment + 1));
    let streams = water.streams as i32;
    let dt = f.delta_time;
    let dir = water.directions.get(segment as usize).copied().unwrap_or_default();
    let (run, streak) = (s.run as i32, s.streak as i32);
    let corners;
    let (first_row, rows);
    let mut shade;
    if !s.falls {
        let step = mul12(dt, d.speed as i32);
        let along = d.along as i32;
        if along + step < run {
            d.x = d.x.wrapping_add(mul12_short(step, dir.sin as i32));
            d.z = d.z.wrapping_add(mul12_short(step, dir.cos as i32));
        } else if along + step >= run + streak {
            place_drop(w, water, d, 3, segment + 1);
            return None;
        } else if along < run {
            let left = run - along;
            d.x = d.x.wrapping_add(mul12_short(left, dir.sin as i32));
            d.z = d.z.wrapping_add(mul12_short(left, dir.cos as i32));
        }
        d.along = (d.along as i16 as i32).wrapping_add(step) as i16 as u16;
        let along = d.along as i32;

        let (mut head_y, mut tail_y) = (0i16, 0i16);
        let (fade, first, row_count) = fade_by_place(&s, &next, along, Some((&mut head_y, &mut tail_y)));
        (first_row, rows) = (first, row_count);
        // The heights at the streak's ends, along the run from the segment's start to the next one's.
        let (y0, y1) = (s.y as i32, next.y as i32);
        if along >= streak {
            head_y = y0.wrapping_add(div((y1 - y0).wrapping_mul(along - streak), run)) as i16;
        }
        if run >= along {
            tail_y = y0.wrapping_add(div((y1 - y0).wrapping_mul(along), run)) as i16;
        }

        // The last segment narrows over its final stretch (the run past the end of the arrays).
        let beyond = water.seg(streams);
        let narrowing = run - beyond.run as i32;
        let (sin, cos) = (maths::sin(&w.data, s.heading as i32), maths::cos(&w.data, s.heading as i32));
        let (hz, hx, lx, lz);
        if segment == streams - 1 && narrowing < along {
            let t = div((run.min(along) - narrowing).wrapping_shl(12), beyond.run as i32);
            shade = mul12(fade >> 5, maths::cos(&w.data, t >> 2));
            let half = mul12(4096 - t, (s.drop_width >> 1) as i32).wrapping_add(mul12(t, (next.drop_width >> 1) as i32)) as i16 as i32;
            let length = mul12(4096 - t, streak).wrapping_add(mul12(t, next.streak as i32)) as i16 as i32;
            hz = half.wrapping_mul(sin);
            hx = half.wrapping_mul(cos);
            lx = mul12(fade, length.wrapping_mul(sin));
            lz = mul12(fade, length.wrapping_mul(cos));
        } else {
            shade = fade >> 5;
            hz = dir.half_z;
            hx = dir.half_x;
            lx = mul12(fade, dir.length_x);
            lz = mul12(fade, dir.length_z);
        }

        // Dimmer near the next segment's start where it turns, over the next drops' half width across it.
        if segment < streams - 1 && !next.falls {
            let across = mul12_short(next.drop_width as i32, maths::sin(&w.data, s.heading as i32 - next.heading as i32));
            let reach = across.wrapping_abs();
            let left = run - along;
            if left < reach {
                let left = if left >= 0 { div(left.wrapping_shl(12), reach) } else { 0 };
                shade = mul12(left, shade);
            }
        }
        // And near its start where the segment before turns.
        if segment > 0 && !water.seg(segment - 1).falls {
            let prev = water.seg(segment - 1);
            let turn = maths::sin(&w.data, prev.heading as i32 - s.heading as i32);
            let across = mul12_short(prev.drop_width as i32, turn);
            let reach = if (prev.drop_width as i32).wrapping_mul(turn) < 0 { streak - across } else { streak + across };
            if along < reach {
                shade = mul12(div(along.wrapping_shl(12), reach), shade);
            }
        }
        let (head, tail) = (head_y as i32, tail_y as i32);
        corners = [
            [d.x.wrapping_add(hx >> 12), head, d.z.wrapping_add(hz.wrapping_neg() >> 12)],
            [d.x.wrapping_add(hx.wrapping_neg() >> 12), head, d.z.wrapping_add(hz >> 12)],
            [d.x.wrapping_add(hx.wrapping_sub(lx) >> 12), tail, d.z.wrapping_add(hz.wrapping_neg().wrapping_sub(lz) >> 12)],
            [d.x.wrapping_add(hx.wrapping_neg().wrapping_sub(lx) >> 12), tail, d.z.wrapping_add(hz.wrapping_sub(lz) >> 12)],
        ];
    } else {
        let gained = f.gravity.wrapping_mul(d.speed as i32) >> 7;
        d.fall = (d.fall as i32 + gained).min(FASTEST_FALL) as i16 as u16;
        let step = mul12(dt, d.fall as i32);
        if d.along as i32 + step >= run + streak {
            place_drop(w, water, d, 3, segment + 1);
            return None;
        }
        d.along = (d.along as i32 + step) as u16;
        d.y = (d.y as i32).wrapping_add(step) as i16;
        let along = d.along as i32;

        let (fade, first, row_count) = fade_by_place(&s, &next, along, None);
        (first_row, rows) = (first, row_count);
        shade = fade >> 5;
        let length = mul12(fade, streak);

        // A fall's streak faces the camera: its edges are the step's offsets across the view.
        let (x, y, z) = (d.x, d.y as i32, d.z);
        let (left, right) = (dir.left, dir.right);
        let below = y.wrapping_add(length);
        corners = [
            [x.wrapping_add(left.0 as i32), y, z.wrapping_add(left.1 as i32)],
            [x.wrapping_add(right.0 as i32), y, z.wrapping_add(right.1 as i32)],
            [x.wrapping_add(left.0 as i32), below, z.wrapping_add(left.1 as i32)],
            [x.wrapping_add(right.0 as i32), below, z.wrapping_add(right.1 as i32)],
        ];
    }

    // The picture: a quarter of a 64-texel square by the cell's two low bits, its rows from the fade.
    let cell = d.cell as i32;
    let texel = |right: i32, row: i32| [((cell & 2) * 16) + right, row + ((cell & 1) << 6)];
    let (first, count) = (first_row as i32, rows as i32);
    let places = [texel(0x40, first), texel(0x5F, first), texel(0x40, count + first), texel(0x5F, count + first)];
    let lit = w.light.shade_at(d.x, d.y as i32, d.z) as i32;
    Some(Shown { corners, places, shade: (shade.wrapping_mul(lit) >> 7) as u8 })
}

/// A stream's sheet's edges: half its width across its heading.
fn set_edges(half: i32, sin: i16, cos: i16) -> [[i16; 2]; 2] {
    let along_x = mul12_short(half, cos as i32) as i16;
    let along_z = mul12_short(half.wrapping_neg(), sin as i32) as i16;
    [[along_x, (along_x as i32).wrapping_neg() as i16], [along_z, (along_z as i32).wrapping_neg() as i16]]
}

/// The map's water step (effects.rs:669-691 and water.rs:503-676): the segments' directions for the drops, then each
/// segment's sheet built and its scroll moved on. The game's order.
pub fn run(w: &mut World, f: &Frame) {
    set_directions(w);
    build_sheets(w, f);
}

/// The view's heading (the camera's world system turned to angles, its y), as the game's work area holds it.
fn view_heading(w: &World) -> i32 {
    maths::to_angles_yxz(&w.view.camera_world.rotation)[1]
}

/// The segments' directions for their drops (effects.rs:669-691): for a fixed stream the sine and cosine of its heading
/// and its half width and length along it; for one that faces the camera, its half width across the view.
fn set_directions(w: &mut World) {
    let view = view_heading(w);
    let (data, water) = (&w.data, &mut w.effects.map_fx.water);
    let mut directions = std::mem::take(&mut water.directions);
    directions.resize(water.streams as usize, Direction::default());
    for (i, d) in directions.iter_mut().enumerate() {
        let s = water.seg(i as i32);
        let half = (s.drop_width >> 1) as i32;
        if !s.falls {
            let (sin, cos) = (maths::sin(data, s.heading as i32), maths::cos(data, s.heading as i32));
            let length = s.streak as i32;
            *d = Direction {
                sin: sin as i16,
                cos: cos as i16,
                half_z: half.wrapping_mul(sin),
                half_x: half.wrapping_mul(cos),
                length_x: length.wrapping_mul(sin),
                length_z: length.wrapping_mul(cos),
                ..Direction::default()
            };
        } else {
            let side = |a: i32, turn: fn(&crate::GameData, i32) -> i32| (half.wrapping_mul(turn(data, a)) >> 12) as i16;
            d.left = (side(view - 1024, maths::sin), side(view - 1024, maths::cos));
            d.right = (side(view + 1024, maths::sin), side(view + 1024, maths::cos));
        }
    }
    water.directions = directions;
}

/// The water's sheets (water.rs:503-676): each segment as rows of quads along its run (a stream: along its heading,
/// from its height to the next segment's, the last one narrowing at its end; a fall: straight down, facing the
/// camera), the first row as far along as the sheet's scroll, the others a texture length apart, the last up to the
/// run; shaded by the light, dimmer where the segments join at an angle. Then the scroll moves on with the segment's
/// flow speed.
fn build_sheets(w: &mut World, f: &Frame) {
    let view = view_heading(w);
    let water = &mut w.effects.map_fx.water;
    let (data, light) = (&w.data, &w.light);
    let streams = water.streams as i32;
    let mut sheets = std::mem::take(&mut water.sheets);
    sheets.clear();
    let mut last_step = 0;
    let (mut row_y, mut sin, mut cos) = (0i16, 0i16, 0i16);
    let mut edges = [[0i16; 2]; 2];
    let (mut places, mut shades): (Vec<[Vector; 2]>, Vec<[u8; 2]>) = (Vec::new(), Vec::new());
    for i in 0..streams {
        let s = water.seg(i);
        let (next, beyond) = (water.seg(i + 1), water.seg(streams));
        let (run, half) = (s.run as i32, (s.sheet_width >> 1) as i32);
        if !s.falls {
            sin = maths::sin(data, s.heading as i32) as i16;
            cos = maths::cos(data, s.heading as i32) as i16;
            edges = set_edges(half, sin, cos);
        } else {
            edges[0][0] = mul12_short(half, maths::sin(data, view - 1024)) as i16;
            edges[1][0] = mul12_short(half, maths::cos(data, view - 1024)) as i16;
            edges[0][1] = mul12_short(half, maths::sin(data, view + 1024)) as i16;
            edges[1][1] = mul12_short(half, maths::cos(data, view + 1024)) as i16;
        }
        let narrowing_from = if i == streams - 1 { (run - beyond.run as i32) as u16 } else { 0xFFFF };

        places.clear();
        shades.clear();
        let mut along = 0;
        let mut row = 0;
        loop {
            // How far into the narrowing (4.12); the joins below reuse it, and the next edge's shade reads it so.
            let mut t = 0;
            if !s.falls {
                row_y = if along == 0 {
                    s.y
                } else if along == run {
                    next.y
                } else {
                    (s.y as i32).wrapping_add(div((next.y as i32 - s.y as i32).wrapping_mul(along), run)) as i16
                };
                if (narrowing_from as i32) < along {
                    t = div((along - narrowing_from as i32).wrapping_shl(12), beyond.run as i32);
                    let narrowed = mul12(4096 - t, (s.sheet_width >> 1) as i32).wrapping_add(mul12(t, (next.sheet_width >> 1) as i32));
                    edges = set_edges(narrowed, sin, cos);
                }
            }
            let mut row_places = [[0; 3]; 2];
            let mut row_shades = [0u8; 2];
            for edge in 0..2 {
                let (x, y, z) = if !s.falls {
                    (
                        s.x.wrapping_add(edges[0][edge] as i32).wrapping_add(mul12_short(along, sin as i32)),
                        row_y as i32,
                        s.z.wrapping_add(edges[1][edge] as i32).wrapping_add(mul12_short(along, cos as i32)),
                    )
                } else {
                    (s.x.wrapping_add(edges[0][edge] as i32), (s.y as i32).wrapping_add(along), s.z.wrapping_add(edges[1][edge] as i32))
                };
                let c = maths::cos(data, t >> 2);
                row_shades[edge] = mul12(c, light.shade_at(x, y, z) as i32) as u8;
                // Dimmer near the next segment's start where it turns (by the drops' width).
                if i < streams - 1 && !s.falls && !next.falls {
                    t = mul12_short(next.drop_width as i32, maths::sin(data, s.heading as i32 - next.heading as i32));
                    if edge == 0 {
                        t = t.wrapping_neg();
                    }
                    let left = run - along;
                    if left < t {
                        // The original divides the next segment's fall flag (0 here) when past the run.
                        let by = if left >= 0 { div(left.wrapping_shl(12), t) } else { div(0, t) };
                        row_shades[edge] = mul12(by, row_shades[edge] as i32) as u8;
                    }
                }
                // And near its start where the segment before turns.
                if i > 0 && !s.falls && !water.seg(i - 1).falls {
                    let prev = water.seg(i - 1);
                    t = mul12_short(prev.drop_width as i32, maths::sin(data, prev.heading as i32 - s.heading as i32));
                    if edge == 0 {
                        t = t.wrapping_neg();
                    }
                    if along < t {
                        row_shades[edge] = mul12(div(along.wrapping_shl(12), t), row_shades[edge] as i32) as u8;
                    }
                }
                row_places[edge] = [x, y, z];
            }
            places.push(row_places);
            shades.push(row_shades);
            if along == run {
                break;
            }
            let tile = s.tile as i32;
            if row != 0 {
                if run < along + tile {
                    last_step = run - along;
                    along = run;
                } else {
                    along += tile;
                }
            } else {
                along += s.flow as i32;
            }
            row += 1;
        }

        for k in 0..row {
            let tile = s.tile as i32;
            let (top, rows) = if k == 0 {
                let scrolled = div((s.flow as i32) << 6, tile);
                (0x7F - scrolled, scrolled)
            } else if k + 1 == row {
                (0x40, div(last_step << 6, tile))
            } else {
                (0x40, 0x3F)
            };
            let (a, b) = (k as usize, k as usize + 1);
            sheets.push(SheetQuad {
                corners: [places[a][0], places[a][1], places[b][0], places[b][1]],
                places: [[64, top], [95, top], [64, top + rows], [95, top + rows]],
                shades: [shades[a][0], shades[a][1], shades[b][0], shades[b][1]],
                segment: i as u32,
                k: k as u32,
            });
        }

        let moved = (s.flow as i32).wrapping_add(mul12(f.delta_time, s.flow_speed as i32)) as u16;
        let wrapped = if s.tile == 0 { moved } else { moved % s.tile };
        water.segments[i as usize].flow = wrapped;
    }
    water.sheets = sheets;
}

/// Each segment's sheet handed over: its quads with one colour a corner, added, from the water's picture in its sheet's
/// colours; none where the water's picture is not in or the water's step did not run this step.
pub fn hand_over_sheets(w: &World, scene: &mut scene::Frame) {
    let fx = &w.effects.map_fx;
    if fx.systems & WATER_ON == 0 || !fx.water_picture.is_in {
        return;
    }
    for quad in &fx.water.sheets {
        let shape = Shape::Shaded {
            corners: quad.corners.map(place_from_4096ths),
            places: quad.places.map(|p| [p[0] as f32, p[1] as f32]),
            colours: quad.shades.map(|s| [s; 3]),
        };
        let mut it = item(Id::of(super::ids::WATER_SHEET, ((quad.segment as u64) << 16) | quad.k as u64), shape, WATER_SHEET, [128; 3], Blend::Add);
        it.cut = true;
        it.ordered_nearer = Some(-WATER_BEHIND);
        scene.hand_item(it);
    }
}

/// Drop `i` handed over, as the step left it: its streak as a quad of the water's picture in the drops' colours, added.
pub fn hand_over_drop(i: usize, d: &Drop, scene: &mut scene::Frame) {
    let Some(shown) = d.shown else { return };
    let shape = Shape::Decal { corners: shown.corners.map(place_from_4096ths), places: shown.places.map(|p| [p[0] as f32, p[1] as f32]) };
    let it = item(Id::of(super::ids::WATER_DROP, i as u64), shape, WATER_DROPS, [shown.shade; 3], Blend::Add);
    scene.hand_item(Item { ordered_nearer: Some(-WATER_BEHIND), ..it });
}

// ---- The shine on water --------------------------------------------------------------------------------------------

/// The drains' wave picture asked through the game's file queue, where a map's effect pictures are asked.
pub fn read_wave_picture(w: &mut World, s: &mut Services<'_>) {
    w.effects.map_fx.water.wave_picture.read(&mut w.files, s, WAVE_REFLECTION);
}

/// The water zone a light at `x`, `z` (the zones' own units, 16ths of a metre) stands in, by the list's
/// order (water.rs flare half, world.rs: the game's own search).
fn zone_at(zones: &[WaterZone], x: i32, z: i32) -> Option<WaterZone> {
    zones.iter().find(|z_| z_.kind != 0 && x >= z_.min_x as i32 && x < z_.max_x as i32 && z >= z_.min_z as i32 && z < z_.max_z as i32).cloned()
}

/// The shine's step (flare.rs:157-176's water half, its rules; run by `flare::place` after the flare's own half, where
/// the world is drawn): over a water zone, while the light has a lens flare, the wave picture moves on one step (on
/// steps that take time); a zone of kind 1 also keeps its surface for this step's reflection and ring.
pub fn step_shine(w: &mut World) {
    let found = (w.light.kind == POINT_LIGHT && w.light.lens_flare != 0)
        .then(|| {
            let kind = w.data.maps.map(&w.map.name).and_then(|m| usize::try_from(m.kind).ok())?;
            zone_at(&w.data.maps.kinds.get(kind)?.water_zones, w.light.place[0] >> 8, w.light.place[2] >> 8)
        })
        .flatten();
    let water = &mut w.effects.map_fx.water;
    water.surface = None;
    if let Some(zone) = found {
        if w.clock.delta_time != 0 {
            water.wave_steps = water.wave_steps.wrapping_add(1);
        }
        if zone.kind == 1 {
            water.surface = Some((zone.surface as i32) << 8);
        }
    }
}

/// The wave picture's layer this step, by name, for the map's drains to draw: the steps the water has moved, a layer of
/// the baked picture each.
pub fn hand_over_wave(w: &World, scene: &mut scene::Frame) {
    if w.effects.map_fx.water.wave_picture.is_in {
        scene.picture_layers.push((PictureName::new(&format!("pictures3d/{WAVE}")), w.effects.map_fx.water.wave_steps % WAVE_LAYERS));
    }
}

/// No shine on water this step until the light's step finds it (`flare::place`, where the world is drawn).
pub(super) fn begin_shine(w: &mut World) {
    w.effects.map_fx.water.surface = None;
}

/// Where the game draws the light's reflection and the ring's inner part in its world's drawing order, and the ring's
/// outer part: fixed places of the order, whatever their depth (Version 1's gfx/fx/flare.rs `draw_reflection`,
/// `draw_water_glow`), so everything nearer than them is drawn over them.
const INNER_PLACE: i32 = 641;
const OUTER_PLACE: i32 = 639;

/// The view depth (metres) of a place of the game's world drawing order: 8 of its units (1/256 of a metre) a place
/// (V1 gfx/mesh.rs `entry`, the world's order shifted by 1).
fn at_place(place: i32) -> f32 {
    metres_from_256ths(place * 8)
}

/// HDR's kind of light of the shine on water: the flashlight's (Version 1's light.rs: the reflection, the pool and the
/// ring are light layers of the flashlight's kind in the maps with water), HDR's alone.
const SHINE_LIGHT: &str = "flashlight";

/// The light's reflection in the water and its ring of glow on the surface, for this step (flare.rs:488-632's drawing):
/// none where the light is not over a reflective zone. The reflection lies under the surface as the light is above
/// it, the ring on the surface; both are drawn at their places of the game's order (`INNER_PLACE`), under what stands
/// nearer.
pub fn hand_over_shine(w: &World, f: &Frame, scene: &mut scene::Frame) {
    let Some(surface) = w.effects.map_fx.water.surface else { return };
    let light = w.light.place;
    // The reflection.
    let mirrored = [light[0], (surface.wrapping_mul(2)) - light[1], light[2]];
    let depth = map_fx::view_depth(f, mirrored);
    if depth >= 128 && w.effects.map_fx.water.wave_picture.is_in {
        // How far the light's cone points away from the camera, as the lens flare keeps it (its 16 bits).
        let angle = (w.effects.flare.tilt as i16 as i32 - 455).min(1024);
        let shade = maths::sin(&w.data, angle).max(0) as u32;
        let colour = [(shade >> 6) as u8, (shade * 7 >> 9) as u8, (shade * 5 >> 9) as u8];
        // The game's 48 x 96 pixels at the reflection's depth.
        let (wide, tall) = (48.0 * depth as f32 / f.distance as f32 / 256.0, 96.0 * depth as f32 / f.distance as f32 / 256.0);
        let places = [[64.0, 31.0], [64.0, 0.0], [127.0, 31.0], [127.0, 0.0]];
        let shape = Shape::Sprite { place: place_from_4096ths(mirrored), size: [wide, tall], places, from_corner: false };
        let reflection = item(Id::of(super::ids::WATER_GLOW, 1 << 16), shape, WAVE_REFLECTION, colour, Blend::Add);
        scene.hand_light(Item { ordered_at: Some(at_place(INNER_PLACE)), ..reflection }, SHINE_LIGHT);
    }
    // The ring, a warm inner part and a faint outer one, each section a quad and a triangle to the middle.
    let heading = maths::atan2(w.light.direction[0], w.light.direction[2]);
    let (hs, hc) = (maths::sin(&w.data, heading), maths::cos(&w.data, heading));
    let on_surface = |x: i32, y: i32, z: i32| -> [f32; 3] {
        let turned = [(x * hc + z * hs) >> 12, y, (-x * hs + z * hc) >> 12];
        [metres_from_256ths((light[0] >> 4) + turned[0]), metres_from_256ths((surface >> 4) + turned[1]), metres_from_256ths((light[2] >> 4) + turned[2])]
    };
    let centre = on_surface(0, 0, 179);
    let mut k = 0u64;
    let mut push = |corners: [[f32; 3]; 4], colours: [[u8; 3]; 4], blend: Blend, scene: &mut scene::Frame| {
        // The inner ring (solid) at the reflection's place in the game's order, the outer (added) two places nearer.
        let place = if blend == Blend::Opaque { INNER_PLACE } else { OUTER_PLACE };
        let it = Item {
            id: Id::of(super::ids::WATER_GLOW, k),
            shape: Shape::Shaded { corners, places: [[0.0; 2]; 4], colours },
            picture: PictureName::new(""),
            colour: tint_from_bytes([128; 3]),
            blend,
            dither: true,
            mark: None,
            bands: None,
            lit: false,
            nearer: 0.0,
            ordered_at: Some(at_place(place)),
            ordered_nearer: None,
            layer: 0,
            cut: true,
            flame: false,
            light: None,
        };
        k += 1;
        scene.hand_light(it, SHINE_LIGHT);
    };
    let ring = |d: i32, angle: i32, far: i32, nearz: i32| {
        (maths::sin(&w.data, angle) * d >> far, (maths::cos(&w.data, angle) * d >> far) + nearz)
    };
    let mut angle: i32 = 0;
    for _ in 0..8 {
        let next = angle + 512;
        let (ix0, iz0) = ring(51, angle, 10, 307);
        let (ix1, iz1) = ring(51, next, 10, 307);
        let (ox0, oz0) = ring(563, angle, 12, 384);
        let (ox1, oz1) = ring(563, next, 12, 384);
        let (a, b, c, d) = (on_surface(ix0, 0, iz0), on_surface(ix1, 0, iz1), on_surface(ox0, 51, oz0), on_surface(ox1, 51, oz1));
        push([a, b, c, d], [INNER, INNER, INNER_EDGE, INNER_EDGE], Blend::Opaque, scene);
        push([centre, a, b, b], [MIDDLE, INNER, INNER, INNER], Blend::Opaque, scene);
        push([a, b, c, d], [OUTER, OUTER, OUTER_EDGE, OUTER_EDGE], Blend::Add, scene);
        push([centre, a, b, b], [OUTER_MIDDLE, OUTER, OUTER, OUTER], Blend::Add, scene);
        angle = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::slots;

    fn sine() -> Vec<i16> {
        (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect()
    }

    /// Map 1_s02's two channels and their end.
    fn water() -> Water {
        let channel = |heading: i16| Segment { x: -10000, y: 410, z: -51200, run: 6553, heading, sheet_width: 1638, tile: 2048, flow_speed: 204, drop_width: 1638, streak: 2048, drop_speed: 204, ..Segment::default() };
        Water { segments: vec![channel(0), channel(0x400), Segment { run: 0, y: 410, sheet_width: 1638, drop_width: 1638, streak: 2048, ..Segment::default() }], drops: 10, streams: 2, ..Water::default() }
    }

    fn world() -> World {
        let mut w = World::default();
        w.data = std::sync::Arc::new(crate::data::GameData { sine: sine(), ..Default::default() });
        w.effects.slots.reset_to(32);
        w.effects.map_fx.water = water();
        w.random.seed = 0x1234_5678;
        w.clock.delta_time = 136;
        w.clock.gravity = 0x4F;
        w
    }

    fn drops(w: &World) -> Vec<Drop> {
        w.effects.slots.list.iter().filter_map(|s| if let Slot::WaterDrop(d) = s { Some(*d) } else { None }).collect()
    }

    /// The water starts: its drops scattered over it, each on a random segment within its run, its speed the segment's
    /// by 0.75 to 1.24, every scroll back to 0, the map's step on; it stops: every drop gone, the step off.
    #[test]
    fn start_scatters_and_stop_frees() {
        let mut w = world();
        w.effects.map_fx.water.segments[0].flow = 77;
        start(&mut w);
        let out = drops(&w);
        assert_eq!(out.len(), 10);
        assert_eq!(w.effects.map_fx.water.segments[0].flow, 0);
        assert_eq!(w.effects.map_fx.systems & WATER_ON, WATER_ON);
        for d in &out {
            let seg = (d.cell >> 2) as usize;
            assert!(seg < 2, "segment {seg}");
            assert!((d.along as i32) < water().segments[seg].run as i32);
            assert!(matches!(d.cell & 3, 0 | 2 | 3));
            assert!((153..=252).contains(&(d.speed as i32)));
        }
        stop(&mut w);
        assert!(drops(&w).is_empty());
        assert_eq!(w.effects.map_fx.systems & WATER_ON, 0);
    }

    /// A drop moves by its speed along its stream, a fall's by its growing fall speed; past its run and streak it starts
    /// over at the next segment, unseen that step.
    #[test]
    fn a_drop_moves_along_its_segment() {
        let mut w = world();
        let i = w.effects.slots.take(Slot::WaterDrop(Drop { y: 410, along: 500, speed: 200, cell: 0, ..Drop::default() }));
        let f = slots::begin(&mut w);
        run(&mut w, &f);
        step_drop(&mut w, &f, i);
        let Slot::WaterDrop(d) = w.effects.slots.list[i] else { panic!() };
        assert_eq!(d.along, 500 + mul12(136, 200) as u16);
        assert!(d.shown.is_some());
        // Past the end: starts over at segment 1 and is not shown.
        let w_run = w.effects.map_fx.water.segments[0].run;
        w.effects.slots.list[i] = Slot::WaterDrop(Drop { along: w_run + 2000, speed: 2000, ..Drop::default() });
        step_drop(&mut w, &f, i);
        let Slot::WaterDrop(d) = w.effects.slots.list[i] else { panic!() };
        assert_eq!((d.along, d.cell >> 2, d.shown), (0, 1, None));
        // A fall: its fall speed grows by gravity, its height follows it.
        w.effects.map_fx.water.segments[0].falls = true;
        let f = slots::begin(&mut w);
        run(&mut w, &f);
        w.effects.slots.list[i] = Slot::WaterDrop(Drop { y: 0, along: 100, speed: 112, fall: 0, cell: 0, ..Drop::default() });
        step_drop(&mut w, &f, i);
        let Slot::WaterDrop(d) = w.effects.slots.list[i] else { panic!() };
        let fall = 0x4F * 112 >> 7;
        assert_eq!((d.fall as i32, d.y as i32), (fall, mul12(136, fall)));
    }

    /// The sheets: rows of quads along each run, the first as far as the scroll, the last up to the run; the scroll moves
    /// on with its flow speed and wraps at the texture's length.
    #[test]
    fn the_sheets_scroll() {
        let mut w = world();
        w.effects.map_fx.water.segments[0].flow = 100;
        let f = slots::begin(&mut w);
        build_sheets(&mut w, &f);
        let water = &w.effects.map_fx.water;
        let first: Vec<_> = water.sheets.iter().filter(|q| q.segment == 0).collect();
        assert_eq!(first[0].places[0][1], 0x7F - div(100 << 6, 2048));
        assert_eq!(water.segments[0].flow as i32, 100 + mul12(136, 204));
        // The rows reach the run: 100 (the scroll), then each 2048 along, the last 2048 up to it.
        assert_eq!(first.len(), 5);
        assert_eq!(first[1].places[0], [64, 0x40]);
        // Nearly round: the scroll wraps.
        w.effects.map_fx.water.segments[0].flow = 2047;
        build_sheets(&mut w, &f);
        assert_eq!(w.effects.map_fx.water.segments[0].flow as i32, (2047 + mul12(136, 204)) % 2048);
    }

    /// The sheet's hand-over: one colour a corner, added, none before the water's picture is in; its corner colours the
    /// shades the step worked out.
    #[test]
    fn the_sheets_are_handed_over_with_a_colour_each_corner() {
        let mut w = world();
        w.effects.map_fx.systems = WATER_ON;
        let f = slots::begin(&mut w);
        build_sheets(&mut w, &f);
        let mut scene = scene::Frame::default();
        hand_over_sheets(&w, &mut scene);
        assert!(scene.items.is_empty(), "not before the picture is in");
        w.effects.map_fx.water_picture.is_in = true;
        hand_over_sheets(&w, &mut scene);
        assert_eq!(scene.items.len(), w.effects.map_fx.water.sheets.len());
        let Shape::Shaded { colours, .. } = scene.items[0].shape else { panic!("a shaded quad") };
        assert_eq!((scene.items[0].blend, colours[0]), (Blend::Add, [w.effects.map_fx.water.sheets[0].shades[0]; 3]));
    }

    /// The wave picture moves on one step over a zone while the light has a lens flare, not without one; a reflective zone
    /// keeps its surface for the hand-over.
    #[test]
    fn the_shine_moves_on_over_a_zone_only() {
        let mut w = world();
        let zone = WaterZone { kind: 1, surface: 256, min_x: 0, max_x: 256, min_z: 0, max_z: 256 };
        let kind = crate::records::maps::MapKind { water_zones: vec![zone.clone()], ..Default::default() };
        let mut data = (*w.data).clone();
        data.maps.kinds = vec![kind];
        data.maps.maps.push(crate::records::maps::Map { name: "here".into(), kind: 0, ..Default::default() });
        w.data = std::sync::Arc::new(data);
        w.map.name = "here".into();
        w.light.place = [1 << 12, 0, 1 << 12];
        w.light.kind = POINT_LIGHT;
        w.light.lens_flare = 4096;
        step_shine(&mut w);
        assert_eq!((w.effects.map_fx.water.wave_steps, w.effects.map_fx.water.surface), (1, Some(256 << 8)));
        // The shine handed over: every item of it (the ring's parts; the reflection too once its picture is in) is
        // HDR's light of the flashlight's kind, HDR's alone.
        let mut scene = scene::Frame::default();
        let f = super::super::slots::begin(&mut w);
        hand_over_shine(&w, &f, &mut scene);
        assert!(scene.items.len() >= 32 && scene.lights_alone.len() == scene.items.len(), "{} items", scene.items.len());
        assert!(scene.lights_alone.iter().enumerate().all(|(k, l)| *l == (k, "flashlight")) && scene.items.iter().all(|i| i.light.is_none()));
        w.light.lens_flare = 0;
        step_shine(&mut w);
        assert_eq!((w.effects.map_fx.water.wave_steps, w.effects.map_fx.water.surface), (1, None));
        w.light.lens_flare = 4096;
        w.clock.delta_time = 0;
        step_shine(&mut w);
        assert_eq!(w.effects.map_fx.water.wave_steps, 1, "only on a step that takes time");
        assert_eq!(zone_at(&[zone], 300, 0), None);
    }
}
