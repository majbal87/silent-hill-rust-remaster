// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Acid: what the Twinfeeler and the Floatstinger spit (map4_s03, map4_s05).
//!
//! `spit` sends a stream from a point toward another. Each step its head moves on and the stream is looked along, from
//! the head to its tail, for what it meets: a character or the ground. There it splashes (12 drops) and fades out in a
//! quarter second; on Harry it splashes twice, at him and at the head, and he takes the spitter's hit. A drop grows over
//! 1.4 seconds, brightening for its first 0.4 and fading after.
//!
//! The hand-over shows the stream as a row of glowing blobs trailing back from its head (more of them as it lengthens,
//! smaller and dimmer toward the tail, fading in its last half of life) and each drop as a blob; a blob is two sprites
//! over one quarter of the 128-texel picture (the game's blood-and-acid picture file), one adding its light at a quarter of its shade, the
//! other, through the file's second colour row, taking away its full shade; the taking away is drawn first and the adding
//! over it (the game links the adding one first at their place in its order, so draws it last), so over dark ground the
//! blob still shows its light. Each costs next to nothing (a few dozen
//! sprites at most).
//!
//! What changed from the original, and why: a stream ended where a blob's shade came to 0 only while that blob was on the
//! screen (a screen test reaching the rules): here seen or not. The streams' and drops' heights kept whole (the original
//! held them in 16 bits: the console's memory). A full list of effect slots grows (`Slots::take`).
//! docs/notes/differences-from-the-original.md.
//!
//! Facts: the translation's gfx/fx/acid.rs (its copies on the disc are the same in both places), and each place's set-up
//! (maps/map4_s03.rs:1411-1422, maps/map4_s05.rs:474-485: the acid's settings).
//!
//! Fixed numbers, who decided them (the game's own, all): the settings below, the 12 drops, a splash's scatter and its drops'
//! ages and sizes, the drop's 1.4 and 0.4 seconds, the spitters' hits 60 and 62.

use engine::Services;
use engine::named::Value;
use engine::scene::{self, Blend, Id, Item, Shape, metres_from_4096ths, place_from_4096ths, tint_from_bytes};

use super::slots::{Frame, Slot};
use crate::chars::enemy::{length_xz, q12};
use crate::files::Asked;
use crate::map::meshes::picture;
use crate::maths::{atan2, cos, sin};
use crate::records::pictures3d::{self, ACID_ADD, ACID_SUBTRACT};
use crate::{GameData, World, chars};

/// The effect slots' kinds: a stream, a drop.
pub const STREAM: u8 = 33;
pub const DROP: u8 = 34;

/// How many drops a splash throws.
const DROPS: i32 = 12;

/// The enemies that spit it and the hit each gives Harry.
const FLOATSTINGER: i32 = 15;
const TWINFEELER: i32 = 20;
const FLOATSTINGER_ACID_HIT: i32 = 60;
const TWINFEELER_ACID_HIT: i32 = 62;

/// The first character's place in the list (the place the spitter holds, the game's own).
const SPITTER: usize = 0;

/// The difficulty the settings go faster on.
const HARD: i32 = 1;

/// The place's settings: the stream's speed (4.12 a second), the blob size at the head and at the tail, the drops' largest
/// size, its life (seconds) and its full length, how many blobs it has at full length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Settings {
    speed: i32,
    head_size: i32,
    tail_size: i32,
    drop_size: i32,
    life: i32,
    length: i32,
    blobs: i32,
}

/// The running place's settings: its speed by the difficulty, the rest the same in both places.
fn settings(w: &World) -> Settings {
    let hard = w.save.difficulty as i32 == HARD;
    let speed = match (w.map.name.as_str(), hard) {
        ("map4_s03", false) => q12(3.5),
        ("map4_s03", true) => q12(5.0),
        (_, false) => q12(3.75),
        (_, true) => q12(5.5),
    };
    Settings { speed, head_size: q12(0.2), tail_size: q12(0.1), drop_size: q12(0.45), life: q12(6.0), length: q12(0.55), blobs: 18 }
}

/// A stream: its head (4.12), whether it has splashed, its heading and pitch, its life left (4.12 seconds), its strength
/// (4.12), and where and how it looked on the step's start (the blobs drawn from there, as the game draws before it moves).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stream {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub splashed: u8,
    pub heading: i16,
    pub pitch: i16,
    pub life: u16,
    pub strength: u16,
    drawn: Option<Drawn>,
}

/// A stream as it was drawn this step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Drawn {
    head: [i32; 3],
    life: u16,
    strength: u16,
}

/// A drop: its place, whether it is on Harry (drawn nearer), its age (4.12 seconds), its size (4.12) and its brightness (64
/// to 127; its low bits pick the picture's quarter).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drop {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub on_harry: bool,
    pub age: u16,
    pub size: u16,
    pub brightness: u8,
}

/// The acid's two pictures, asked through the game's file queue as the place's file is, and whether they are in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Acid {
    asked: Vec<Asked>,
    asked_once: bool,
    pub pictures_in: bool,
}

/// The pictures asked once on a place that spits it, and taken in once their requests are done (the engine loads its own
/// copies by name).
pub fn take_pictures(w: &mut World, s: &mut Services<'_>) {
    if !w.effects.acid.asked_once && matches!(w.map.name.as_str(), "map4_s03" | "map4_s05") {
        w.effects.acid.asked_once = true;
        for name in [ACID_ADD, ACID_SUBTRACT] {
            let asked = w.files.request_record::<engine::assets::Picture>(s.loads, &format!("pictures3d/{name}"));
            w.effects.acid.asked.push(asked);
        }
    }
    let mut i = 0;
    while i < w.effects.acid.asked.len() {
        let asked = w.effects.acid.asked[i];
        if !w.files.is_done(asked.number) {
            i += 1;
            continue;
        }
        w.effects.acid.asked.remove(i);
        w.effects.acid.pictures_in = s.loads.take::<engine::assets::Picture>(asked.load).is_some_and(|p| pictures3d::is_in(&p));
    }
}

/// `a * b >> 12` on the full product.
fn mul_q12(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// `a / b` as the game divides (none by zero; `blobs` and `length` are the game's, never 0).
fn div(a: i32, b: i32) -> i32 {
    a.wrapping_div(b)
}

/// How many blobs the stream shows: as long as it has flown, up to its full length; at least one.
fn blob_count(st: &Settings, life: u16) -> i32 {
    let flown = mul_q12(st.speed, st.life - life as i32);
    div((st.blobs - 1).wrapping_mul(flown.min(st.length)), st.length) + 1
}

/// Blob `blob`'s place, from the head `head`, `pitch` and `heading`.
fn blob_place(data: &GameData, st: &Settings, head: [i32; 3], heading: i16, pitch: i16, blob: i32) -> [i32; 3] {
    let sin_pitch = sin(data, -(pitch as i32)) as i16 as i32;
    let cos_pitch = cos(data, -(pitch as i32)) as i16 as i32;
    let sin_back = sin(data, heading as i32 + 0x800) as i16 as i32;
    let cos_back = cos(data, heading as i32 + 0x800) as i16 as i32;
    let back = div(blob.wrapping_mul(st.length), st.blobs);
    let y = head[1].wrapping_add(back.wrapping_mul(sin_pitch) >> 12);
    let across = back.wrapping_mul(cos_pitch) >> 12;
    [head[0].wrapping_add(across.wrapping_mul(sin_back) >> 12), y, head[2].wrapping_add(across.wrapping_mul(cos_back) >> 12)]
}

/// Blob `blob`'s shade (0 and it ends the stream) at its place: dimmer toward the tail, lit by the place's light, fading in
/// the stream's last half of life and with its strength.
fn blob_shade(w: &World, st: &Settings, count: i32, life: u16, strength: u16, blob: i32, place: [i32; 3]) -> i32 {
    let from_head = blob + st.blobs - count;
    let mut shade = 128 - div(from_head << 7, st.blobs + 1);
    let lit = w.light.shade_at(place[0], place[1], place[2]) as i32;
    shade = shade.wrapping_mul(lit) >> 8;
    let half_life = st.life >> 1;
    if (life as i32) < half_life {
        shade = div(shade.wrapping_mul(life as i32), half_life);
    }
    mul_q12(shade, strength as i32)
}

/// A stream of acid sent from `from` toward `to` (4096ths of a metre): a new slot at `from`, heading and pitched at `to`,
/// with the whole life and full strength.
pub fn spit(w: &mut World, from: [i32; 3], to: [i32; 3]) {
    let st = settings(w);
    let (dx, dz) = (to[0].wrapping_sub(from[0]), to[2].wrapping_sub(from[2]));
    let stream = Stream {
        x: from[0],
        y: from[1],
        z: from[2],
        splashed: 0,
        heading: atan2(dx, dz) as i16,
        pitch: atan2(to[1].wrapping_sub(from[1]), length_xz(dx, dz)) as i16,
        life: st.life as u16,
        strength: q12(1.0) as u16,
        drawn: None,
    };
    w.effects.slots.take(Slot::AcidStream(stream));
}

/// Stream `i` this step: ended when its life or strength is gone. A blob of no shade ends it after this step. The head
/// moves at the stream's speed (a quarter of it once splashed); the stream is looked along from the head to its last blob
/// (the first character excepted) and at the ground there: on a hit or with the head under the ground it splashes. Its life
/// runs down; once splashed its strength fades in a quarter second.
pub fn step_stream(w: &mut World, f: &Frame, i: usize) {
    let Slot::AcidStream(mut s) = w.effects.slots.list[i] else { return };
    if s.life == 0 || s.strength == 0 {
        w.effects.slots.list[i] = Slot::Free;
        return;
    }
    let st = settings(w);
    let head_was = [s.x, s.y, s.z];
    let count = blob_count(&st, s.life);
    s.drawn = Some(Drawn { head: head_was, life: s.life, strength: s.strength });
    let mut ended = false;
    let mut tail = head_was;
    for blob in 0..count {
        tail = blob_place(&w.data, &st, head_was, s.heading, s.pitch, blob);
        if blob_shade(w, &st, count, s.life, s.strength, blob, tail) == 0 {
            ended = true;
        }
    }

    let dt = f.delta_time;
    let travel = (if s.splashed != 0 { mul_q12(dt, st.speed >> 2) } else { mul_q12(dt, st.speed) }) as i16 as i32;
    let step_y = travel.wrapping_mul(sin(&w.data, s.pitch as i32)) >> 12;
    let across = travel.wrapping_mul(cos(&w.data, s.pitch as i32)) >> 12;
    s.x = s.x.wrapping_add(across.wrapping_mul(sin(&w.data, s.heading as i32)) >> 12);
    s.y = s.y.wrapping_add(step_y);
    s.z = s.z.wrapping_add(across.wrapping_mul(cos(&w.data, s.heading as i32)) >> 12);

    let head = [s.x, s.y, s.z];
    let along = [0, 1, 2].map(|k| tail[k].wrapping_sub(head[k]));
    let hit = chars::with_space(w, |physics, space, _| physics.trace_from_character(space, head, along, Some(SPITTER)));
    let (x, z) = (head[0].wrapping_add(along[0]), head[2].wrapping_add(along[2]));
    let ground = chars::with_space(w, |physics, space, _| physics.ground_at(space, x, z)).height;

    s.life = (s.life as i32 - dt).max(0) as u16;
    let mut splash_at = None;
    if s.splashed != 0 {
        s.strength = (s.strength as i32 - (dt << 2)).max(0) as u16;
    } else if hit.hit || ground < s.y {
        s.splashed = s.splashed.wrapping_add(1);
        splash_at = Some(hit);
    }
    w.effects.slots.list[i] = if ended { Slot::Free } else { Slot::AcidStream(s) };

    let Some(hit) = splash_at else { return };
    let harry = w.chars.list.len();
    if hit.hit && hit.character == Some(harry) {
        splash(w, hit.target, true);
        splash(w, head, true);
        let spitter = w.chars.list.get(SPITTER).map_or(0, |c| c.kind);
        if spitter == FLOATSTINGER {
            w.harry.attack_received = FLOATSTINGER_ACID_HIT;
        } else if spitter == TWINFEELER {
            w.harry.attack_received = TWINFEELER_ACID_HIT;
        }
    } else {
        splash(w, head, false);
    }
}

/// 12 drops around `at` (within a quarter of a metre each way), on Harry or not: each with a random age up to 0.35 s, size
/// half to all of the drops' size, and brightness.
fn splash(w: &mut World, at: [i32; 3], on_harry: bool) {
    let st = settings(w);
    let random = |w: &mut World, n: u32| (w.random.next_15_bits() as u32 % n) as i32;
    for _ in 0..DROPS {
        let near = |w: &mut World, v: i32| v.wrapping_add(random(w, q12(0.5) as u32)).wrapping_add(q12(-0.25));
        let x = near(w, at[0]);
        let y = near(w, at[1]);
        let z = near(w, at[2]);
        let age = random(w, q12(0.35) as u32) as u16;
        let size = random(w, q12(0.5) as u32) + q12(0.5);
        let brightness = random(w, 64) as u8 + 64;
        let size = mul_q12(st.drop_size, size) as u16;
        w.effects.slots.take(Slot::AcidDrop(Drop { x, y, z, on_harry, age, size, brightness }));
    }
}

/// Drop `i` this step: it ages, and is done after 1.4 seconds.
pub fn step_drop(w: &mut World, f: &Frame, i: usize) {
    let Slot::AcidDrop(d) = &mut w.effects.slots.list[i] else { return };
    d.age = d.age.wrapping_add(f.delta_time as u16);
    if d.age as i32 > q12(1.4) {
        w.effects.slots.list[i] = Slot::Free;
    }
}

/// The picture's quarter `quarter` (bit 0 the right half, bit 1 the lower half; 64 texels each): top left, top right, bottom
/// left, bottom right.
fn quarter_places(quarter: i32) -> [[f32; 2]; 4] {
    let u = ((quarter & 1) << 6) as f32;
    let v = ((quarter & 2) << 5) as f32;
    [[u, v + 63.0], [u + 63.0, v + 63.0], [u, v], [u + 63.0, v]]
}

/// A blob: its sprite of side 2 `half` (4.12) at `place`, taking away `shade`, then adding `add` over it, `nearer` (metres)
/// in depth. The two are handed over in the order the game draws them: it links the adding quad, then the taking-away
/// one, at the same place in its order, and draws a place's last linked first (Version 1's gfx/fx/acid.rs `add_pair`).
/// Drawn the other way round, what is taken away would take the added light too, and a blob over dark ground would go
/// dark.
#[allow(clippy::too_many_arguments)]
fn blob_items(scene: &mut scene::Frame, kind: u16, id: u64, place: [i32; 3], half: i32, quarter: i32, add: i32, shade: i32, nearer: f32) {
    let side = metres_from_4096ths(half.wrapping_mul(2));
    let shape = Shape::Sprite { place: place_from_4096ths(place), size: [side, side], places: quarter_places(quarter), from_corner: false };
    let item = |pass: u64, name, blend, grey: i32| Item {
        id: Id::of(kind, id * 2 + pass),
        shape,
        picture: picture(name),
        colour: tint_from_bytes([grey.clamp(0, 255) as u8; 3]),
        blend,
        dither: false,
        mark: None,
        bands: None,
        lit: false,
        nearer,
        ordered_at: None,
        ordered_nearer: None,
        layer: 0,
        cut: false,
        flame: false,
        light: None,
    };
    scene.hand_item(item(1, ACID_SUBTRACT, Blend::Subtract, shade));
    scene.hand_item(item(0, ACID_ADD, Blend::Add, add));
}

/// Stream `i` as it was drawn this step: its blobs back from the head.
pub fn hand_over_stream(w: &World, i: usize, s: &Stream, scene: &mut scene::Frame) {
    if !w.effects.acid.pictures_in {
        return;
    }
    let Some(drawn) = s.drawn else { return };
    let st = settings(w);
    let count = blob_count(&st, drawn.life);
    for blob in 0..count {
        let place = blob_place(&w.data, &st, drawn.head, s.heading, s.pitch, blob);
        let from_head = blob + st.blobs - count;
        let half = div(st.head_size.wrapping_mul(st.blobs - from_head).wrapping_add(st.tail_size.wrapping_mul(from_head)), st.blobs);
        let shade = blob_shade(w, &st, count, drawn.life, drawn.strength, blob, place);
        blob_items(scene, super::ids::ACID, i as u64 * 32 + blob as u64, place, half, blob, shade >> 2, shade, 32.0 / 256.0);
    }
}

/// Drop `i`: growing from half its size over its 1.4 seconds, brightening for the first 0.4 and fading after, a little nearer
/// than it is (more on Harry).
pub fn hand_over_drop(w: &World, i: usize, d: &Drop, scene: &mut scene::Frame) {
    if !w.effects.acid.pictures_in {
        return;
    }
    let age = d.age as i32;
    let grown = mul_q12(d.size as i32, ((age >> 1) << 12) / q12(1.4) + q12(0.5));
    let brightness = d.brightness as i32;
    let shade = if age > q12(0.4) { brightness - brightness * (age - q12(0.4)) / q12(1.0) } else { brightness * age / q12(0.4) };
    let lit = w.light.shade_at(d.x, d.y, d.z) as i32;
    let shade = shade.wrapping_mul(lit) >> 8;
    let nearer = if d.on_harry { 0x80 as f32 / 256.0 } else { 0x10 as f32 / 256.0 };
    blob_items(scene, super::ids::ACID, i as u64 * 32 + 31, [d.x, d.y, d.z], grown, (brightness ^ 3) & 3, shade >> 1, shade, nearer);
}

/// What the acid decides this step, by name: its streams and drops.
pub fn named(w: &World, put: &mut dyn FnMut(&str, Value)) {
    let (mut streams, mut drops) = (Vec::new(), Vec::new());
    for slot in &w.effects.slots.list {
        match slot {
            Slot::AcidStream(s) => streams.push(Value::List(
                [s.x, s.y, s.z, s.splashed as i32, s.heading as i32, s.pitch as i32, s.life as i32, s.strength as i32]
                    .map(|n| Value::Int(n as i64))
                    .to_vec(),
            )),
            Slot::AcidDrop(d) => drops.push(Value::List(
                [d.x, d.y, d.z, d.on_harry as i32, d.age as i32, d.size as i32, d.brightness as i32].map(|n| Value::Int(n as i64)).to_vec(),
            )),
            _ => {}
        }
    }
    put("acid.streams", Value::List(streams));
    put("acid.drops", Value::List(drops));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chars::Character;
    use crate::effects::slots::begin;

    /// A world on map4_s05 with the frame's time and a free list, no blob of no shade (the light's own ambient).
    fn world() -> World {
        let mut w = World::default();
        w.map.name = "map4_s05".into();
        w.data = std::sync::Arc::new(GameData {
            sine: (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect(),
            ..GameData::default()
        });
        w.effects.slots.reset_to(32);
        w.clock.delta_time = 136;
        w.light.max_shade = 255;
        w.light.ambient = 128 << 5;
        w
    }

    fn stream_of(w: &World, i: usize) -> Stream {
        match w.effects.slots.list[i] {
            Slot::AcidStream(s) => s,
            other => panic!("slot {i}: {other:?}"),
        }
    }

    /// The speed by the place and the difficulty.
    #[test]
    fn the_places_speeds() {
        let mut w = world();
        assert_eq!(settings(&w).speed, q12(3.75));
        w.save.difficulty = 1;
        assert_eq!(settings(&w).speed, q12(5.5));
        w.map.name = "map4_s03".into();
        assert_eq!(settings(&w).speed, q12(5.0));
        w.save.difficulty = 0;
        assert_eq!(settings(&w).speed, q12(3.5));
    }

    /// A spit aims at `to`: straight along +z, level, with the whole life and full strength.
    #[test]
    fn a_spit_aims_at_its_target() {
        let mut w = world();
        spit(&mut w, [0, -4096, 0], [0, -4096, 8192]);
        let s = stream_of(&w, 0);
        assert_eq!((s.heading, s.pitch, s.life, s.strength, s.splashed), (0, 0, q12(6.0) as u16, 4096, 0));
    }

    /// As it flies the blobs lengthen from one to their full count.
    #[test]
    fn the_blobs_lengthen() {
        let st = settings(&world());
        assert_eq!(blob_count(&st, st.life as u16), 1);
        let flown_full = st.life - div(st.length << 12, st.speed) - 1;
        assert_eq!(blob_count(&st, flown_full as u16), st.blobs);
    }

    /// A step moves the head along the stream; with no ground under it (none is the lowest there is) nothing splashes; its
    /// life runs down by the frame's time.
    #[test]
    fn a_step_moves_the_head() {
        let mut w = world();
        w.chars.list = vec![Character { kind: FLOATSTINGER, used: true, ..Character::default() }];
        spit(&mut w, [0, -4096, 0], [0, -4096, 8192]);
        let f = begin(&mut w);
        step_stream(&mut w, &f, 0);
        let s = stream_of(&w, 0);
        // 136 x 3.75 m/s = 510 (15360 * 136 >> 12).
        assert_eq!((s.x, s.z, s.life as i32), (0, 510, q12(6.0) - 136));
    }

    /// A splash throws 12 drops, within a quarter of a metre each way, sized half to all of 0.45.
    #[test]
    fn a_splash() {
        let mut w = world();
        splash(&mut w, [0, 0, 0], false);
        let drops: Vec<Drop> = w.effects.slots.list.iter().filter_map(|s| if let Slot::AcidDrop(d) = s { Some(*d) } else { None }).collect();
        assert_eq!(drops.len(), 12);
        for d in drops {
            assert!(d.x.abs() <= 1024 && d.y.abs() <= 1024 && d.z.abs() <= 1024);
            assert!((921..=1843).contains(&(d.size as i32)));
            assert!((64..128).contains(&d.brightness));
        }
    }

    /// A drop ages and is done after 1.4 seconds.
    #[test]
    fn a_drop_ends() {
        let mut w = world();
        w.effects.slots.take(Slot::AcidDrop(Drop { age: q12(1.4) as u16 - 100, ..Drop::default() }));
        let f = begin(&mut w);
        step_drop(&mut w, &f, 0);
        assert_eq!(w.effects.slots.list[0], Slot::Free);
    }

    /// No light at a blob: its shade 0 ends the stream this step.
    #[test]
    fn a_blob_of_no_shade_ends_it() {
        let mut w = world();
        w.light.ambient = 0;
        w.light.max_shade = 0;
        w.chars.list = vec![Character { kind: FLOATSTINGER, used: true, ..Character::default() }];
        spit(&mut w, [0, -4096, 0], [0, -4096, 8192]);
        let f = begin(&mut w);
        step_stream(&mut w, &f, 0);
        assert_eq!(w.effects.slots.list[0], Slot::Free);
    }
}
