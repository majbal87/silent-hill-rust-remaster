// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The dirt the Twinfeeler throws up (the rule half): dust clouds (16, each a 12 by 11 grid of heat that rises and spreads), marks
//! where a leg comes out of the ground off its patch (16), a crack (3) and rubble (2) where the ground breaks, and its dirt slots (3) that run
//! the rising's and the burrowing's steps. Places are 256ths of a metre from the origin, a multiple of 64 metres.
//!
//! The colours a cloud picks per corner draw random numbers from the game's one generator (by the heat, the cloud's brightness and the shade
//! where it is), so those draws stay here with the rule, in their order, each corner's colour kept for the hand-over; a cloud too near the eye
//! draws none.
//!
//! The hand-over (`hand_over`): a cloud is its grid of colour quads facing the camera, added, each corner its table colour; a mark, a crack and
//! the rubble lie on the ground (the crack and the rubble a 3 by 3 grid of corners each lit where it is), drawn from the ground's picture
//! (the mark's and the crack's: what is lighter added, what is darker taken away) and WARMTEST's (the rubble's: taken away, twice).
//!
//! Facts: the translation's actor/enemy/twinfeeler/effects.rs, actor/enemy/twinfeeler.rs:1511-1711, gfx/env.rs (the shade).
//!
//! Fixed numbers, who decided them (the game's own, all): how many there are of each (an effect not starting when none is free is how its dirt looks),
//! the grid's size, every speed and time.

use engine::named::Value;
use engine::scene::{self, Blend, Id, Shape, tint_from_bytes};

use super::mul;
use crate::World;
use crate::chars::enemy::q12;
use crate::effects::ids;
use crate::effects::map_fx::{item, untextured};
use crate::environment::{RETURNED_PARTS, WorldLight, projection_scale};
use crate::maths::{self, Matrix, Order, Transform};
use crate::records::pictures3d::{DIRT_ADD, DIRT_RUBBLE, DIRT_SUBTRACT};

const CLOUDS: usize = 16;
const MARKS: usize = 16;
const CRACKS: usize = 3;
const RUBBLES: usize = 2;
const SLOTS: usize = 3;

/// A cloud's heat grid: 12 wide, 11 high, stored one before it (the first byte, always clear), drawn 11 by 9.
const HEAT_WIDTH: usize = 12;
const HEAT_HEIGHT: usize = 11;
const HEAT_BYTES: usize = 133;
const COLUMNS: usize = 11;
const ROWS: usize = 9;
/// A drawn cloud's corners that take a colour: two (upper, lower) a quad whose right side is not the grid's end.
const CORNERS: usize = 2 * ROWS * (COLUMNS - 1);

/// How a cloud moves.
const DRIFT_FLY: i32 = 2;
const DRIFT_STILL: i32 = 3;

/// What a dirt slot runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Resurface,
    Burrow,
}

/// A dust cloud: how it moves; its time left; its speed and place; its heat; a clod's tick (phase and wait); its brightness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cloud {
    pub drift: i32,
    pub life: i32,
    pub speed: [i16; 3],
    pub place: [i16; 3],
    pub heat: [u8; HEAT_BYTES],
    pub clod: bool,
    pub brightness: i32,
    pub phase: i32,
    pub wait: i32,
    /// Drawn this step, and its corners' table indices (two a quad, upper and lower).
    pub shown: bool,
    pub corners: [u8; CORNERS],
    /// Its name in the drawing, given as it starts (`Dirt::started`): a leg's next cloud starts in the step after its last
    /// one was drawn, in the same place of the list, and is not that one.
    pub drawn_as: u64,
}

impl Default for Cloud {
    fn default() -> Cloud {
        Cloud {
            drift: 0,
            life: 0,
            speed: [0; 3],
            place: [0; 3],
            heat: [0; HEAT_BYTES],
            clod: false,
            brightness: 0,
            phase: 0,
            wait: 0,
            shown: false,
            corners: [0; CORNERS],
            drawn_as: 0,
        }
    }
}

/// A mark: its time left, how strong it is, where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    pub timer: i32,
    pub strength: i32,
    pub place: [i16; 3],
}

/// A crack or a rubble: its time left, how strong it is, its size, where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Broken {
    pub timer: i32,
    pub strength: i32,
    pub size: i32,
    pub place: [i16; 3],
}

/// A dirt slot: what it runs (none: free), its step and timer, its Twinfeeler, the ground below it when it began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slot {
    pub kind: Option<Kind>,
    pub step: i32,
    pub timer: i32,
    pub who: usize,
    pub at: [i32; 3],
}

/// The dirt of the place's Twinfeeler.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dirt {
    pub origin: [i32; 2],
    pub earth_source: [i32; 3],
    pub clouds: [Cloud; CLOUDS],
    pub marks: [Mark; MARKS],
    pub cracks: [Broken; CRACKS],
    pub rubble: [Broken; RUBBLES],
    pub slots: [Slot; SLOTS],
    /// The clouds started so far.
    pub started: u64,
    /// The step it last ran (its hand-over only on that step).
    pub shown: Option<u32>,
}

/// The dirt on the named line (`twinfeelers.dirt.<value>`).
pub(super) fn named(d: &Dirt, put: &mut dyn FnMut(String, Value)) {
    let ints = |xs: Vec<i64>| Value::List(xs.into_iter().map(Value::Int).collect());
    put("twinfeelers.dirt.origin".into(), ints(d.origin.iter().map(|&n| n as i64).collect()));
    put("twinfeelers.dirt.earth_source".into(), ints(d.earth_source.iter().map(|&n| n as i64).collect()));
    let clouds = d
        .clouds
        .iter()
        .map(|c| {
            ints(vec![
                c.drift as i64,
                c.life as i64,
                c.speed[0] as i64,
                c.speed[1] as i64,
                c.speed[2] as i64,
                c.place[0] as i64,
                c.place[1] as i64,
                c.place[2] as i64,
                c.heat.iter().map(|&h| h as i64).sum(),
                c.clod as i64,
                c.brightness as i64,
                c.phase as i64,
                c.wait as i64,
            ])
        })
        .collect();
    put("twinfeelers.dirt.clouds".into(), Value::List(clouds));
    let marks = d.marks.iter().map(|m| ints(vec![m.timer as i64, m.strength as i64, m.place[0] as i64, m.place[1] as i64, m.place[2] as i64])).collect();
    put("twinfeelers.dirt.marks".into(), Value::List(marks));
    let broken = |list: &[Broken]| {
        Value::List(list.iter().map(|c| ints(vec![c.timer as i64, c.strength as i64, c.size as i64, c.place[0] as i64, c.place[1] as i64, c.place[2] as i64])).collect())
    };
    put("twinfeelers.dirt.cracks".into(), broken(&d.cracks));
    put("twinfeelers.dirt.rubble".into(), broken(&d.rubble));
    let slots = d.slots.iter().map(|s| ints(vec![s.kind.map_or(0, |k| if k == Kind::Resurface { 1 } else { 2 }) as i64, s.step as i64, s.timer as i64])).collect();
    put("twinfeelers.dirt.slots".into(), Value::List(slots));
}

/// The dirt set up around `at`: its origin the 64-metre point toward 0 from it; the clouds, marks, cracks and rubble cleared, and the slots
/// (twinfeeler.rs:1511-1523).
pub(super) fn init(w: &mut World, at: [i32; 3]) {
    let to_64_metres = |v: i32| (if v < 0 { v.wrapping_add(0x3FFFF) } else { v }) >> 18 << 18;
    let d = &mut w.chars.twinfeeler.dirt;
    d.origin = [to_64_metres(at[0]), to_64_metres(at[2])];
    for cloud in &mut d.clouds {
        cloud.life = 0;
        cloud.phase = 0;
        cloud.clod = false;
        cloud.heat = [0; HEAT_BYTES];
    }
    for mark in &mut d.marks {
        mark.timer = 0;
        mark.strength = q12(0.5);
    }
    for crack in &mut d.cracks {
        crack.timer = 0;
    }
    for rubble in &mut d.rubble {
        rubble.timer = 0;
    }
    for slot in &mut d.slots {
        slot.kind = None;
    }
}

/// `at` (4.12, on the ground plane from the origin, its height from 0) as 256ths from the origin.
fn local(d: &Dirt, at: [i32; 3]) -> [i16; 3] {
    [(at[0].wrapping_sub(d.origin[0]) >> 4) as i16, (at[1] >> 4) as i16, (at[2].wrapping_sub(d.origin[1]) >> 4) as i16]
}

/// The heat grid (`width` by `height`) spread one step: each cell but the last row's the mean of the cell below it, the one before it
/// (already spread), itself and the one after it (twinfeeler/effects.rs:444-457).
fn spread_heat(heat: &mut [u8; HEAT_BYTES]) {
    let grid = 1i32;
    let (width, height) = (HEAT_WIDTH as i32, HEAT_HEIGHT as i32);
    let at = |i: i32| i as usize;
    let mut row = grid;
    for _ in 0..height - 1 {
        for j in 0..width {
            let sum = (heat[at(row + width + j)] as i32 + heat[at(row + j - 1)] as i32 + heat[at(row + j)] as i32 + heat[at(row + j + 1)] as i32) >> 2;
            heat[at(row + j)] = sum.max(0) as u8;
        }
        row += width;
    }
}

/// The heat fed from below: its last row cleared, and while `life` is over 0.75 s, up to three hot cells (each one time in eight not) in the
/// middle half of it (twinfeeler/effects.rs:554-567).
fn stoke(random: &mut maths::Random, heat: &mut [u8; HEAT_BYTES], life: i32) {
    let width = HEAT_WIDTH as i32;
    let row = 1 + width * (HEAT_HEIGHT as i32 - 1);
    for j in 0..width {
        heat[(row + j) as usize] = 0;
    }
    if life > q12(0.75) {
        for _ in 0..3 {
            if random.next_15_bits() & 0x70 != 0 {
                let r = random.next_15_bits() >> 2;
                let index = r % (width / 4) + width / 4;
                heat[(row + index + 1) as usize] = 0xFF;
            }
        }
    }
}

/// A cloud's `place` moved for this frame by how it moves: 0 and 1, a quarter turn one way or the other from `heading` (0.5 metres a second while
/// `life` is over 0.75 s, then 0.3) and down (0.35, then 0.5); 2, by its speed; 3, not at all (twinfeeler/effects.rs:574-596).
fn drift(data: &crate::GameData, cloud: &mut Cloud, heading: i32, delta_time: i32) {
    let (mut x, mut y, mut z) = (0, 0, 0);
    match cloud.drift {
        0 | 1 => {
            let distance = if cloud.life > q12(0.75) { 128 } else { 76 };
            let side = heading.wrapping_add(if cloud.drift != 0 { -1024 } else { 1024 });
            x = mul(distance, maths::sin(data, side));
            z = mul(distance, maths::cos(data, side));
            y = if cloud.life > q12(0.75) { 0x59 } else { 0x80 };
        }
        DRIFT_FLY => {
            x = cloud.speed[0] as i32;
            y = cloud.speed[1] as i32;
            z = cloud.speed[2] as i32;
        }
        _ => {}
    }
    cloud.place[0] = cloud.place[0].wrapping_add(mul(x, delta_time) as i16);
    cloud.place[1] = cloud.place[1].wrapping_add(mul(y, delta_time) as i16);
    cloud.place[2] = cloud.place[2].wrapping_add(mul(z, delta_time) as i16);
}

/// A clod's tick: it waits (not moving) until its wait has run out; then, while over 0.6 s are left, it brightens by 0.34 a second up to 0.65, then
/// dims by 0.25 a second to 0 (twinfeeler/effects.rs:732-759).
fn clod_tick(cloud: &mut Cloud, delta_time: i32) -> bool {
    if cloud.phase == 0 {
        if cloud.wait < 0 {
            cloud.phase = 1;
        }
        cloud.wait = cloud.wait.wrapping_sub(delta_time);
        return false;
    }
    if cloud.phase == 1 {
        if cloud.life > q12(0.6) {
            if cloud.brightness < q12(0.65) {
                cloud.brightness = cloud.brightness.wrapping_add(mul(delta_time, q12(0.34)));
            } else {
                cloud.brightness = q12(0.65);
            }
        } else if cloud.brightness > 0 {
            cloud.brightness = cloud.brightness.wrapping_sub(mul(delta_time, q12(0.25)));
        } else {
            cloud.brightness = 0;
        }
    }
    true
}

/// How lit the point at the origin of a model at `at` (256ths, an unturned model) with its normal straight up is, 0 up to the environment's
/// brightest shade: the light brought to the model, then the game's product of the projected x and y and the depth, less 16, plus the ambient
/// light and up to 48 more by x and the depth (gfx/env.rs:698-716, 777-821).
pub(crate) fn shade_up(light: &WorldLight, at: [i32; 3]) -> i32 {
    let saturate = |v: i64| v.clamp(-0x8000, 0x7FFF) as i32;
    let direction = light.direction.map(|d| saturate((d as i16 as i64 * light.strength as i16 as i64) >> 12));
    let place: [i32; 3] = std::array::from_fn(|i| ((light.place[i] >> 4).wrapping_sub(at[i])) as i16 as i32);
    let row: [i32; 3] = place.map(|p| p.wrapping_neg() as i16 as i32);
    let dot = |a: [i32; 3], b: [i32; 3]| a[0] as i64 * b[0] as i64 + a[1] as i64 * b[1] as i64 + a[2] as i64 * b[2] as i64;
    let ir1 = saturate(dot(direction, row) >> 12) as i64;
    let ir2 = saturate(dot([0, 4096, 0], row) >> 12) as i64;
    let depth = (dot(row, row) >> 12).clamp(0, 0xFFFF) as i32;
    const DISTANCE: i64 = 16;
    let n = if DISTANCE >= depth as i64 * 2 { 0x1FFFF } else { projection_scale(DISTANCE as i32, depth).min(0x1FFFF) };
    let to_screen = |ir: i64| ((n * ir + (-1024 << 16)) >> 16).clamp(-0x400, 0x3FF) as i32;
    let (sx, sy) = (to_screen(ir1), to_screen(ir2));
    let ir0 = ((n * (light.strength >> 8) as i16 as i64) >> 12).clamp(0, 0x1000) as i32;
    let x = (sx as i16).wrapping_add(1024) as i32;
    let y = (sy as i16).wrapping_add(1024) as i32;
    let mut shade = x.wrapping_mul(y).wrapping_add(y.wrapping_mul(ir0 >> 4)) >> 5;
    shade = shade.wrapping_sub(16).max(0);
    shade = shade.wrapping_add(light.ambient >> 5);
    shade = shade.wrapping_add(((x >> 1) + (ir0 >> 2)).min(48));
    shade.min(light.max_shade as i32) & 0xFF
}

/// While time runs, the dirt slots; then the clouds (drifting by `heading`), the marks and the broken ground (twinfeeler.rs:1530-1543).
pub(super) fn run(w: &mut World, heading: i32) {
    w.chars.twinfeeler.dirt.shown = Some(w.clock.ticks);
    if w.clock.delta_time != 0 {
        run_slots(w);
    }
    run_clouds(w, heading);
    let delta_time = w.clock.delta_time;
    let d = &mut w.chars.twinfeeler.dirt;
    for mark in &mut d.marks {
        if mark.timer > 0 {
            if mark.timer > q12(1.2) {
                mark.strength = q12(1.0);
            } else {
                mark.strength = mark.strength.wrapping_sub(mul(delta_time, q12(0.3))).max(0);
            }
            mark.timer = mark.timer.wrapping_sub(delta_time);
        }
    }
    for crack in &mut d.cracks {
        if crack.timer > 0 {
            crack.size = crack.size.wrapping_add(mul(delta_time, q12(0.5))).min(q12(1.0));
            if crack.timer > q12(2.7) {
                crack.strength = q12(1.0);
            } else {
                crack.strength = crack.strength.wrapping_sub(mul(delta_time, q12(0.4))).max(0);
            }
            crack.timer = crack.timer.wrapping_sub(delta_time);
        }
    }
    for rubble in &mut d.rubble {
        if rubble.timer > 0 {
            rubble.size = rubble.size.wrapping_add(mul(delta_time, q12(0.7))).min(q12(1.0));
            if rubble.timer > q12(2.7) {
                let rising = rubble.strength.wrapping_add(mul(delta_time, q12(0.5)));
                rubble.strength = if rising > q12(1.0) { q12(1.0) } else { rising };
            } else {
                rubble.strength = rubble.strength.wrapping_sub(mul(delta_time, q12(0.4))).max(0);
            }
            rubble.timer = rubble.timer.wrapping_sub(delta_time);
        }
    }
}

/// The live clouds: each whose tick lets it moves, gets its light at it, while time runs is stoked and spread, is drawn at its brightness times
/// that light (its random draws for its corners' colours kept here in the game's order), and ages (twinfeeler/effects.rs:603-643).
fn run_clouds(w: &mut World, heading: i32) {
    let World { chars, clock, random, light, view, data, .. } = w;
    let delta_time = clock.delta_time;
    let d = &mut chars.twinfeeler.dirt;
    let origin_at = [d.origin[0] >> 4, 0, d.origin[1] >> 4];
    for cloud in &mut d.clouds {
        cloud.shown = false;
        if cloud.life <= 0 {
            continue;
        }
        let moves = if cloud.clod { clod_tick(cloud, delta_time) } else { true };
        if !moves {
            continue;
        }
        drift(data, cloud, heading, delta_time);
        let at = [origin_at[0].wrapping_add(cloud.place[0] as i32), 0, origin_at[2].wrapping_add(cloud.place[2] as i32)];
        let lit = shade_up(light, at);
        if delta_time != 0 {
            stoke(random, &mut cloud.heat, cloud.life);
            spread_heat(&mut cloud.heat);
        }
        let brightness = mul(lit, cloud.brightness);
        let moved = view.view_of(&Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: origin_at });
        let place = cloud.place.map(|p| p as i32);
        let depth = maths::rotate(&moved.rotation, place)[2].wrapping_add(moved.translation[2]);
        let too_near = view.distance >= maths::depth(depth).wrapping_mul(2);
        if !too_near {
            // A grid of `COLUMNS` by `ROWS` quads, its corners picked from the upper and lower rows; a corner on the grid's end is clear.
            cloud.shown = true;
            for i in 1..=ROWS {
                for j in 1..COLUMNS {
                    let at = 2 * ((i - 1) * (COLUMNS - 1) + j - 1);
                    let upper = cloud.heat[1 + (i - 1) * HEAT_WIDTH + j];
                    cloud.corners[at] = colour_index(random, upper, brightness, delta_time);
                    if i != ROWS {
                        let lower = cloud.heat[1 + i * HEAT_WIDTH + j];
                        cloud.corners[at + 1] = colour_index(random, lower, brightness, delta_time);
                    }
                }
            }
        }
        cloud.life = cloud.life.wrapping_sub(delta_time);
    }
}

/// A cloud's corner's table index: while time runs a non-zero index moves by -2 to 1 at random, kept within 0 to 255
/// (twinfeeler/effects.rs:463-471).
fn colour_index(random: &mut maths::Random, heat: u8, brightness: i32, delta_time: i32) -> u8 {
    let mut index = (heat as i32).wrapping_mul(brightness) >> 8;
    if index != 0 && delta_time != 0 {
        index = (index + random.next_15_bits() % 4 - 2).clamp(0, 255);
    }
    index as u8
}

/// Starts leg `leg`'s dust (its own cloud, if free) at `at` (4.12) for a second, drifting to the left for the even legs, the right for the odd
/// ones, at full brightness (twinfeeler/effects.rs:670-684).
pub(super) fn start_leg_cloud(w: &mut World, at: [i32; 3], leg: i32) {
    let d = &mut w.chars.twinfeeler.dirt;
    let place = local(d, at);
    let cloud = &mut d.clouds[leg as usize];
    if cloud.life <= 0 {
        cloud.drift = leg & 1;
        cloud.life = q12(1.0);
        cloud.clod = false;
        cloud.phase = 0;
        cloud.brightness = q12(1.0);
        cloud.heat = [0; HEAT_BYTES];
        cloud.place = place;
        d.started += 1;
        cloud.drawn_as = d.started;
    }
}

/// Starts a cloud in the first free slot (none: none) at `at` for a second, moving by `drift`, its brightness as it was
/// (twinfeeler/effects.rs:690-708).
fn start_cloud(w: &mut World, at: [i32; 3], drift: i32) -> Option<usize> {
    let d = &mut w.chars.twinfeeler.dirt;
    let place = local(d, at);
    for (i, cloud) in d.clouds.iter_mut().enumerate() {
        if cloud.life <= 0 {
            cloud.clod = false;
            cloud.phase = 0;
            cloud.life = q12(1.0);
            cloud.drift = drift;
            cloud.place = place;
            cloud.heat = [0; HEAT_BYTES];
            d.started += 1;
            cloud.drawn_as = d.started;
            return Some(i);
        }
    }
    None
}

/// A cloud that stays where it is, at `at` (the dirt spurting in the cutscene before the fight).
pub fn start_still_cloud(w: &mut World, at: [i32; 3]) {
    start_cloud(w, at, DRIFT_STILL);
}

/// Throws five clods from where the earth comes from: outward at 0.6 metres a second, 72 degrees apart from a random angle (each step off by up
/// to 11 degrees), falling at 0.44 to 0.56, for 1.9 s after a wait of up to 0.06 s (twinfeeler/effects.rs:765-789).
fn throw_clods(w: &mut World) {
    let mut angle = w.random.next_15_bits();
    for _ in 0..5 {
        let at = w.chars.twinfeeler.dirt.earth_source;
        if let Some(i) = start_cloud(w, at, DRIFT_FLY) {
            angle = angle.wrapping_add(w.random.next_15_bits() % 256 - 128);
            let (sx, sz) = (mul(maths::sin(&w.data, angle), 0x99) as i16, mul(maths::cos(&w.data, angle), 0x99) as i16);
            let fall = (w.random.next_15_bits() % 32 + 0x70) as i16;
            let wait = w.random.next_15_bits() % 256;
            let cloud = &mut w.chars.twinfeeler.dirt.clouds[i];
            cloud.speed = [sx, fall, sz];
            cloud.life = q12(1.9);
            cloud.wait = wait;
            cloud.brightness = q12(0.3);
            cloud.phase = 0;
            cloud.clod = true;
        }
        angle = angle.wrapping_add(q12(0.2));
    }
}

/// One time in four, throws earth: a cloud 0.2 below where the earth comes from, rising at 0.3 a second and moving by up to 0.3 a second across
/// (twinfeeler/effects.rs:795-811).
fn throw_earth(w: &mut World) {
    if w.random.next_15_bits() & 0x30 == 0 {
        let source = w.chars.twinfeeler.dirt.earth_source;
        let at = [source[0], source[1].wrapping_add(q12(0.2)), source[2]];
        if let Some(i) = start_cloud(w, at, DRIFT_FLY) {
            let sx = (w.random.next_15_bits() % 0x99 - 0x4C) as i16;
            let sz = (w.random.next_15_bits() % 0x99 - 0x4C) as i16;
            w.chars.twinfeeler.dirt.clouds[i].speed = [sx, -0x4C, sz];
        }
    }
}

/// Starts mark `index` at `at` for 3 seconds, if it is free (twinfeeler/effects.rs:922-929).
pub(super) fn start_mark(w: &mut World, at: [i32; 3], index: i32) {
    let d = &mut w.chars.twinfeeler.dirt;
    let place = local(d, at);
    let mark = &mut d.marks[index as usize];
    if mark.timer <= 0 {
        mark.timer = q12(3.0);
        mark.place = place;
    }
}

/// Breaks the ground at `at` (twinfeeler/effects.rs:1055-1070): a crack in the first free slot for 8 seconds (from nothing), and rubble in the first free
/// slot for 4.5 seconds, at half strength and 0.4 of its size.
fn break_ground(w: &mut World, at: [i32; 3]) {
    let d = &mut w.chars.twinfeeler.dirt;
    let place = local(d, at);
    if let Some(crack) = d.cracks.iter_mut().find(|c| c.timer <= 0) {
        *crack = Broken { timer: q12(8.0), strength: 0, size: 0, place };
    }
    if let Some(rubble) = d.rubble.iter_mut().find(|r| r.timer <= 0) {
        *rubble = Broken { timer: q12(4.5), strength: q12(0.5), size: q12(0.4), place };
    }
}

/// `at` moved `distance` along `heading` on the ground plane.
fn step_along(w: &World, at: [i32; 3], heading: i32, distance: i32) -> [i32; 3] {
    [at[0].wrapping_add(mul(maths::sin(&w.data, heading), distance)), at[1], at[2].wrapping_add(mul(maths::cos(&w.data, heading), distance))]
}

/// Starts dirt in a free slot (none free: nothing), from the ground below its Twinfeeler (twinfeeler.rs:1582-1601).
pub(super) fn start_dirt(w: &mut World, who: usize, kind: Kind) {
    let [x, _, z] = w.chars.list[who].position;
    if !w.chars.twinfeeler.dirt.slots.iter().any(|s| s.kind.is_none()) {
        return;
    }
    let height = super::ground_height(w, x, z);
    let slot = w.chars.twinfeeler.dirt.slots.iter_mut().find(|s| s.kind.is_none()).expect("found free just above");
    *slot = Slot { kind: Some(kind), step: 0, timer: 0, who, at: [x, height, z] };
}

/// Each dirt slot's steps run (the game ran every slot's on the first slot's step and timer: each here runs its own) (twinfeeler.rs:1549-1561).
fn run_slots(w: &mut World) {
    for i in 0..SLOTS {
        match w.chars.twinfeeler.dirt.slots[i].kind {
            Some(Kind::Resurface) => resurface_dirt(w, i),
            Some(Kind::Burrow) => burrow_dirt(w, i),
            None => {}
        }
    }
}

/// The dirt of its burrowing: the source 1.25 metres ahead of where it began, clods and the ground broken there; clods again at 0.8 and 1.5 s
/// (when it ends) and earth at 1.0 s; from then on, earth tried one frame in two on average (twinfeeler.rs:1624-1662).
fn burrow_dirt(w: &mut World, i: usize) {
    let slot = w.chars.twinfeeler.dirt.slots[i];
    match slot.step {
        0 => {
            let heading = w.chars.list[slot.who].rotation[1] as i32;
            let ahead = step_along(w, slot.at, heading, q12(1.25));
            w.chars.twinfeeler.dirt.earth_source = ahead;
            throw_clods(w);
            break_ground(w, ahead);
            w.chars.twinfeeler.dirt.slots[i].step = 1;
        }
        1 => {
            if slot.timer >= q12(0.8) {
                throw_clods(w);
                w.chars.twinfeeler.dirt.slots[i].step = 2;
            }
        }
        2 => {
            if slot.timer >= q12(1.0) {
                throw_earth(w);
                w.chars.twinfeeler.dirt.slots[i].step = 3;
            }
        }
        3 => {
            if slot.timer >= q12(1.5) {
                throw_clods(w);
                w.chars.twinfeeler.dirt.slots[i].kind = None;
            }
            if w.random.next_15_bits() & 0x80 != 0 {
                throw_earth(w);
            }
        }
        _ => {}
    }
    let delta_time = w.clock.delta_time;
    let t = &mut w.chars.twinfeeler.dirt.slots[i].timer;
    *t = t.wrapping_add(delta_time);
}

/// The dirt of its rising: the source 1.3 metres ahead; earth tried each frame until 0.3 s; at 0.35 s the ground broken 1.15 metres ahead and clods;
/// earth at 0.9 s; clods at 1.3 s, when it ends (twinfeeler.rs:1669-1711).
fn resurface_dirt(w: &mut World, i: usize) {
    let slot = w.chars.twinfeeler.dirt.slots[i];
    match slot.step {
        0 => {
            let heading = w.chars.list[slot.who].rotation[1] as i32;
            w.chars.twinfeeler.dirt.earth_source = step_along(w, slot.at, heading, q12(1.3));
            w.chars.twinfeeler.dirt.slots[i].step = 1;
        }
        1 => {
            if slot.timer >= q12(0.3) {
                w.chars.twinfeeler.dirt.slots[i].step = 2;
            }
            throw_earth(w);
        }
        2 => {
            if slot.timer >= q12(0.35) {
                let heading = w.chars.list[slot.who].rotation[1] as i32;
                let ahead = step_along(w, slot.at, heading, q12(1.15));
                break_ground(w, ahead);
                throw_clods(w);
                w.chars.twinfeeler.dirt.slots[i].step = 3;
            }
        }
        3 => {
            if slot.timer >= q12(0.9) {
                throw_earth(w);
                w.chars.twinfeeler.dirt.slots[i].step = 4;
            }
        }
        4 => {
            if slot.timer >= q12(1.3) {
                throw_clods(w);
                w.chars.twinfeeler.dirt.slots[i].kind = None;
            }
        }
        _ => {}
    }
    let delta_time = w.clock.delta_time;
    let t = &mut w.chars.twinfeeler.dirt.slots[i].timer;
    *t = t.wrapping_add(delta_time);
}

// ---- The hand-over ------------------------------------------------------------------------------------------------------

/// The light of a cloud's corner: the table's word as bytes.
fn colour_of(table: &[i32], index: u8) -> [u8; 3] {
    let word = table.get(index as usize).copied().unwrap_or(0);
    [word as u8, (word >> 8) as u8, (word >> 16) as u8]
}

/// The world's tint at `amount` (128 the tint as it is): the colour the game gives a dirt patch's corner.
fn tint_at(w: &World, amount: i32) -> [u8; 3] {
    w.light.tint.map(|c| ((c as i32 * amount) >> 7).clamp(0, 255) as u8)
}

/// A 3 by 3 grid's corners (`step` apart, 256ths) and each one's colour: lit where it is, times `strength`.
fn grid(w: &World, place: [i32; 3], origin: [i32; 2], turn: &Matrix, step: i32, strength: i32, hold: bool) -> ([[f32; 3]; 9], [[u8; 3]; 9]) {
    let mut corners = [[0.0; 3]; 9];
    let mut colours = [[0; 3]; 9];
    for (n, (i, k)) in (-1..2).flat_map(|i| (-1..2).map(move |k| (i, k))).enumerate() {
        let turned = maths::rotate(turn, [step * k, 0, step * i]);
        let world: [i32; 3] = std::array::from_fn(|c| [origin[0], 0, origin[1]][c] + place[c] + turned[c]);
        corners[n] = scene::place_from_256ths(world);
        let lit = shade_up(&w.light, [world[0], 0, world[2]]);
        let amount = mul(lit, strength);
        colours[n] = tint_at(w, if hold { amount.min(0xFF) } else { amount & 0xFF });
    }
    (corners, colours)
}

/// The four quads of a grid, each four of its nine corners.
const GRID_QUADS: [[usize; 4]; 4] = [[3, 0, 4, 1], [4, 1, 5, 2], [6, 3, 7, 4], [7, 4, 8, 5]];

/// What the dirt looks like this step, handed over: the clouds, the marks, the cracks and the rubble, read from the World only.
pub fn hand_over(w: &World, frame: &mut scene::Frame) {
    let d = &w.chars.twinfeeler.dirt;
    if d.shown != Some(w.clock.ticks) {
        return;
    }
    let origin = [d.origin[0] >> 4, d.origin[1] >> 4];
    let table = w.data.maps.map(&w.map.name).and_then(|m| m.kind_tables("twinfeeler")).and_then(|t| t.numbers.iter().find(|n| n.name == "cloud_colours"));
    if let Some(table) = table {
        for cloud in d.clouds.iter().filter(|c| c.shown) {
            let at = [origin[0] + cloud.place[0] as i32, cloud.place[1] as i32, origin[1] + cloud.place[2] as i32];
            cloud_quads(w, cloud, at, &table.values, frame);
        }
    }
    for (n, mark) in d.marks.iter().enumerate().filter(|(_, m)| m.timer > 0) {
        let at = [origin[0] + mark.place[0] as i32, mark.place[1] as i32, origin[1] + mark.place[2] as i32];
        let lit = shade_up(&w.light, at) & 0xFF;
        let colour = tint_at(w, mul(lit, mark.strength).min(0xFF));
        let corners = [(-0x80, -0x80), (0x80, -0x80), (-0x80, 0x80), (0x80, 0x80)].map(|(dx, dz)| scene::place_from_256ths([at[0] + dx, at[1], at[2] + dz]));
        let places = [[224.0, 192.0], [255.0, 192.0], [224.0, 224.0], [255.0, 224.0]];
        let id = |pass: u64| Id::of(ids::DIRT, (1 << 20) + (n as u64) * 2 + pass);
        let shape = Shape::Decal { corners, places };
        let mut sub = item(id(0), shape, DIRT_SUBTRACT, colour, Blend::Subtract);
        let mut add = item(id(1), shape, DIRT_ADD, colour, Blend::Add);
        sub.nearer = LIES_ON_THE_GROUND;
        add.nearer = LIES_ON_THE_GROUND;
        (sub.ordered_nearer, add.ordered_nearer) = (Some(-LAID_BEHIND), Some(-LAID_BEHIND));
        frame.hand_item(sub);
        frame.hand_item(add);
    }
    let unturned = maths::rotation(&w.data, [0, 0, 0], Order::ZxyInverse);
    for (n, crack) in d.cracks.iter().enumerate().filter(|(_, c)| c.timer > 0) {
        let place = crack.place.map(|p| p as i32);
        let (corners, colours) = grid(w, place, origin, &unturned, mul(crack.size, 0x100), crack.strength, false);
        let places = texel_grid(64, 128);
        push_grid(frame, (2 << 20) + (n as u64) * 16, DIRT_SUBTRACT, Blend::Subtract, corners, places, colours, LAID_BEHIND);
        push_grid(frame, (2 << 20) + (n as u64) * 16 + 8, DIRT_ADD, Blend::Add, corners, places, colours, LAID_BEHIND);
    }
    let heading = (w.camera.angles[1] as i32).wrapping_add(q12(0.5));
    let turned = maths::rotation(&w.data, [0, heading, 0], Order::ZxyInverse);
    for (n, rubble) in d.rubble.iter().enumerate().filter(|(_, r)| r.timer > 0) {
        let place = rubble.place.map(|p| p as i32);
        let (corners, colours) = grid(w, place, origin, &turned, mul(rubble.size, q12(0.05)), rubble.strength, true);
        let (upper, lower) = (texel_grid(0, 0), texel_grid(0, 64));
        push_grid(frame, (3 << 20) + (n as u64) * 16, DIRT_RUBBLE, Blend::Subtract, corners, upper, colours, LAID_BEHIND);
        push_grid(frame, (3 << 20) + (n as u64) * 16 + 8, DIRT_RUBBLE, Blend::Subtract, corners, lower, colours, 0.0);
    }
}

/// How much nearer a patch on the ground is drawn (in depth only): the game sorts it over the ground it lies on.
const LIES_ON_THE_GROUND: f32 = 0.125;

/// How far back in the game's order the marks, the cracks and the rubble's upper half are laid (their order alone,
/// metres): 25 entries of its table (Version 1's twinfeeler/effects.rs:842, :989, :1060); the rubble's lower half at
/// its depth.
const LAID_BEHIND: f32 = 25.0 / 32.0;

/// A cloud's cell across the view at the cloud's depth (256ths of a metre): the game makes it 8 by 12 times the
/// distance over the depth its projection gives back, a quarter of the view depth (Version 1's twinfeeler/effects.rs
/// `draw_cloud`). Its size in whole pixels, rounded up one, is the console's and not kept.
const CELL_WIDE: i32 = 8 * RETURNED_PARTS;
const CELL_HIGH: i32 = 12 * RETURNED_PARTS;

/// The clouds' names in the drawing: from here on, past the marks', the cracks' and the rubble's.
const CLOUDS_NAMED: u64 = 1 << 40;

/// A cloud's quads: a grid facing the camera, each corner a colour of the cloud's table, the grid standing on `at`, centred on it.
/// The grid's two sides and its foot are the game's own black, so the light dies out there; its top is not, and where heat
/// had risen to it the cloud ended on a straight lit edge, a box on the dark sand: here it dies out at the top too (the
/// drawing alone; the corners' numbers and their random draws are the game's).
fn cloud_quads(w: &World, cloud: &Cloud, at: [i32; 3], table: &[i32], frame: &mut scene::Frame) {
    let (foot, across) = (scene::place_from_256ths(at), w.view.across());
    let world = |x: i32, y: i32| -> [f32; 3] {
        std::array::from_fn(|k| foot[k] + (across[k][0] * x as f32 + across[k][1] * y as f32) / 256.0)
    };
    let (left, top) = (-((COLUMNS / 2) as i32) * CELL_WIDE, -(ROWS as i32) * CELL_HIGH);
    for i in 1..=ROWS {
        let (mut tr, mut br) = (0u8, 0u8);
        let y = (i as i32 - 1) * CELL_HIGH + top;
        for j in 1..=COLUMNS {
            let (tl, bl) = (tr, br);
            if j == COLUMNS {
                (tr, br) = (0, 0);
            } else {
                let corner = 2 * ((i - 1) * (COLUMNS - 1) + j - 1);
                tr = cloud.corners[corner];
                br = if i == ROWS { 0 } else { cloud.corners[corner + 1] };
            }
            if i == 1 {
                tr = 0;
            }
            if tl == 0 && tr == 0 && bl == 0 && br == 0 {
                continue;
            }
            let x = (j as i32 - 1) * CELL_WIDE + left;
            let corners = [world(x, y), world(x + CELL_WIDE, y), world(x, y + CELL_HIGH), world(x + CELL_WIDE, y + CELL_HIGH)];
            let colours = [tl, tr, bl, br].map(|c| colour_of(table, c));
            let id = Id::of(ids::DIRT, CLOUDS_NAMED + (cloud.drawn_as << 8) + (i * (COLUMNS + 1) + j) as u64);
            // By its place in the game's drawing order alone, each face of the world whole before or after it: a cloud sinks
            // into the ground as it ages, and the game shows it over the ground it stands on, down to its foot. By each
            // pixel's depth the ground cut its foot off, its brightest part, on a straight line. Dust to HDR: what it
            // floats before is lifted as without it.
            frame.hand_dust_in_order(untextured(id, corners, colours, Blend::Add));
        }
    }
}

/// A grid's texels in the picture's own places: rows `v` + 0, 32, 63, columns `u` + 0, 32, 63.
fn texel_grid(u: i32, v: i32) -> [[f32; 2]; 9] {
    let step = [0, 32, 63];
    std::array::from_fn(|n| [(u + step[n % 3]) as f32, (v + step[n / 3]) as f32])
}

/// The grid's four quads in the game's order, drawn as the game draws what it links last first, laid `behind` metres
/// farther in its order.
#[allow(clippy::too_many_arguments)]
fn push_grid(
    frame: &mut scene::Frame, id: u64, name: &str, blend: Blend, corners: [[f32; 3]; 9], places: [[f32; 2]; 9], colours: [[u8; 3]; 9],
    behind: f32,
) {
    for (k, quad) in GRID_QUADS.iter().enumerate().rev() {
        let corners = quad.map(|c| corners[c]);
        let places = quad.map(|c| places[c]);
        let colours = quad.map(|c| colours[c]);
        let mut it = item(Id::of(ids::DIRT, id + k as u64), Shape::Shaded { corners, places, colours }, name, [128; 3], blend);
        it.colour = tint_from_bytes([128; 3]);
        it.nearer = LIES_ON_THE_GROUND;
        it.ordered_nearer = Some(-behind);
        frame.hand_item(it);
    }
}

#[cfg(test)]
mod look_tests {
    use super::*;

    /// A corner's colour is the table's bytes; only the quads touching a coloured corner are drawn.
    #[test]
    fn a_cloud_draws_only_where_it_has_colour() {
        let w = World::default();
        let mut cloud = Cloud::default();
        cloud.corners[2 * (COLUMNS - 1)] = 200;
        let table: Vec<i32> = (0..256).map(|i| i | i << 8 | i << 16).collect();
        let mut frame = scene::Frame::default();
        cloud_quads(&w, &cloud, [0; 3], &table, &mut frame);
        assert_eq!(frame.items.len(), 2, "the two quads either side of the corner");
        let Shape::Shaded { colours, .. } = frame.items[0].shape else { panic!() };
        assert_eq!(colours[1], [200; 3]);
        assert!(frame.items[0].picture.as_str().is_empty(), "no picture: the bytes as they are");
    }

    /// A leg's next cloud, begun in its last one's place of the list, has a name of its own; while it lives it keeps it.
    #[test]
    fn a_legs_next_cloud_is_another() {
        let mut w = World::default();
        start_leg_cloud(&mut w, [0; 3], 2);
        let first = w.chars.twinfeeler.dirt.clouds[2].drawn_as;
        start_leg_cloud(&mut w, [q12(3.0), 0, 0], 2);
        assert_eq!(w.chars.twinfeeler.dirt.clouds[2].drawn_as, first, "still the first: it has time left");
        w.chars.twinfeeler.dirt.clouds[2].life = 0;
        start_leg_cloud(&mut w, [q12(3.0), 0, 0], 2);
        assert_ne!(w.chars.twinfeeler.dirt.clouds[2].drawn_as, first);
    }

    /// A cloud hot right up to its top dies out on all four sides, no edge lit: its top as its two sides and its foot.
    #[test]
    fn a_cloud_ends_on_no_lit_edge() {
        let mut cloud = Cloud::default();
        cloud.corners = [200; CORNERS];
        let table: Vec<i32> = (0..256).map(|i| i | i << 8 | i << 16).collect();
        let mut frame = scene::Frame::default();
        cloud_quads(&World::default(), &cloud, [0; 3], &table, &mut frame);
        let colours: Vec<[[u8; 3]; 4]> = frame.items.iter().map(|i| if let Shape::Shaded { colours, .. } = i.shape { colours } else { panic!() }).collect();
        for (k, [tl, tr, bl, br]) in colours.iter().enumerate() {
            let (row, column) = (k / COLUMNS, k % COLUMNS);
            let dark = |edge: bool, a: &[u8; 3], b: &[u8; 3]| !edge || (*a == [0; 3] && *b == [0; 3]);
            assert!(dark(row == 0, tl, tr) && dark(row == ROWS - 1, bl, br) && dark(column == 0, tl, bl) && dark(column == COLUMNS - 1, tr, br), "row {row} column {column}");
            assert!(row == 0 || column == COLUMNS - 1 || *tr == [200; 3], "the rest as the game has it: row {row} column {column}");
        }
    }

    /// Every quad of a cloud is drawn by its place in the game's order alone, at the cloud's own depth, so the ground a
    /// cloud has sunk into does not cut its foot off.
    #[test]
    fn a_cloud_is_drawn_by_the_games_order() {
        let table: Vec<i32> = (0..256).map(|i| i | i << 8 | i << 16).collect();
        let mut cloud = Cloud::default();
        cloud.corners = [200; CORNERS];
        let mut frame = scene::Frame::default();
        cloud_quads(&World::default(), &cloud, [0, 100, 1000], &table, &mut frame);
        assert_eq!(frame.in_order, (0..COLUMNS * ROWS).collect::<Vec<_>>());
        assert_eq!(frame.dust, frame.in_order, "and each is dust to HDR");
        assert!(frame.items.iter().all(|i| i.nearer == 0.0 && i.ordered_at.is_none() && i.ordered_nearer.is_none()));
    }

    /// On the screen a cloud's cell is as big as the game makes it, 8 by 12 times the distance over the depth its
    /// projection gives back (Version 1's twinfeeler/effects.rs `draw_cloud`), the grid 5 cells left of its place and
    /// 9 above it, with a camera that looks down and to the side.
    #[test]
    fn a_clouds_cells_are_as_big_on_the_screen_as_the_games() {
        // Looking down 30 degrees, turned 40, 2 m up.
        let (down, turn) = ((30f64).to_radians(), (40f64).to_radians());
        let (sp, cp, sy, cy) = (down.sin(), down.cos(), turn.sin(), turn.cos());
        let camera = [[cy, -sy * sp, sy * cp], [0.0, cp, sp], [-sy, -cy * sp, cy * cp]];
        let rotation = camera.map(|r| r.map(|v| (v * 4096.0).round() as i32));
        let mut w = World::default();
        w.view.set_camera(maths::Transform { rotation, translation: [100, -512, 50] });
        let at = [1200, 0, 1000];
        let mut cloud = Cloud::default();
        cloud.corners = [200; CORNERS];
        let table: Vec<i32> = (0..256).map(|i| i | i << 8 | i << 16).collect();
        let mut frame = scene::Frame::default();
        cloud_quads(&w, &cloud, at, &table, &mut frame);
        assert_eq!(frame.items.len(), COLUMNS * ROWS);
        // A place in the world, on the screen as the game's projection has it, unrounded: x, y and the view depth.
        let m = w.view.world_to_view.rotation.map(|r| r.map(|v| v as f64 / 4096.0));
        let from = w.view.camera_world.translation;
        let seen = |p: [f32; 3]| {
            let v: [f64; 3] = std::array::from_fn(|r| (0..3).map(|c| m[r][c] * (p[c] as f64 * 256.0 - from[c] as f64)).sum());
            [v[0] * w.view.distance as f64 / v[2], v[1] * w.view.distance as f64 / v[2], v[2]]
        };
        let foot = seen(scene::place_from_256ths(at));
        let returned = foot[2] / 4.0;
        let (wide, high) = (w.view.distance as f64 * 8.0 / returned, w.view.distance as f64 * 12.0 / returned);
        assert!(foot[2] > 1000.0, "a cloud some metres off: {foot:?}");
        for (k, item) in frame.items.iter().enumerate() {
            let (row, column) = ((k / COLUMNS) as f64, (k % COLUMNS) as f64);
            let Shape::Shaded { corners, .. } = item.shape else { panic!() };
            for (n, corner) in corners.into_iter().enumerate() {
                let (right, below) = ((n % 2) as f64, (n / 2) as f64);
                let place = [foot[0] + (column + right - 5.0) * wide, foot[1] + (row + below - 9.0) * high];
                let [x, y, depth] = seen(corner);
                assert!((x - place[0]).abs() < 0.05 && (y - place[1]).abs() < 0.05, "quad {k} corner {n}: {x} {y}, the game's {place:?}");
                assert!((depth - foot[2]).abs() < 0.5, "at the cloud's depth");
            }
        }
    }

    /// A corner's index moves by -2 to 1 only while time runs and only when it is not 0.
    #[test]
    fn a_corners_index_draws_only_while_time_runs() {
        let mut r = maths::Random::default();
        let seed = r.seed;
        assert_eq!(colour_index(&mut r, 0, 200, 136), 0);
        assert_eq!(r.seed, seed, "index 0 draws nothing");
        assert_eq!(colour_index(&mut r, 255, 256, 0), 255);
        assert_eq!(r.seed, seed, "no time, no draw");
        let i = colour_index(&mut r, 100, 256, 136) as i32;
        assert!((98..=101).contains(&i));
    }
}
