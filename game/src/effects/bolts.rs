// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The last fight's bolts of lightning, their bursts, and the shock's burst of light (map7_s03: what the Incubator and the
//! Incubus cast, and the cutscenes' harmless bolts).
//!
//! Every bolt is a chain of up to 29 straight segments built once as it starts, each aimed at the next point of its path
//! and turned at most so far from the one before, in the bolts' own space (around the 64-metre square its caster stands
//! in). Over the first half of its time more of its segments show, over the second half its start follows; a segment
//! that reaches Harry's torso hurts him once and ends the bolt there. A bolt with `burst_at_tip` bursts at its tip once
//! it is all shown.
//!
//! The shock (`shock`) is what the Incubator does to Harry within 2.5 metres: a burst of 100 sparks out over a heat map of
//! 41 by 31 cells that blurs and fades for 1.5 seconds.
//!
//! Each bolt's segments are drawn (the hand-over) as ribbons of the fight's picture, each piece of a burst as a sprite of its
//! pictures. The shock's heat map is drawn as the game draws it: 40 by 30 colour quads over the screen, added, at the burst's depth.
//!
//! What changed from the original, and why: a segment's fading ran only while it was drawn on the screen, a screen test in
//! the rules (it fades here seen or not). Far bursts of the burst pool went out when all 80 sprites were in use, the
//! console's memory (no count here).
//!
//! Facts: the translation's maps/map7_s03.rs, "The boss's bolts", "The ending effect's sprites" (the burst's), and
//! actor/enemy/incubator.rs (the burst of light).
//!
//! Fixed numbers, who decided them (the game's own, all): 30 bolts at most, kept (it decides how many bolts the fight has in
//! the air and so the random draws: not the console's limit alone); 29 segments; every length, time, turn, damage, sound and
//! table below; the places' data (the sounds, waypoints, sprites' frames, read from the place file once and written here).

use engine::Services;
use engine::named::Value;
use engine::scene::{self, Blend, Id, Item, Shape, metres_from_256ths, place_from_256ths, place_from_4096ths, tint_from_bytes};

use crate::chars::enemy::{deg, q12};
use crate::map::meshes::picture;
use crate::maths::{self, Order, Random, Transform, atan2};
use crate::effects::map_fx::untextured;
use crate::records::pictures3d::{self, BOSS_BOLTS, BOSS_FLASHES, BOSS_PIECES};
use crate::sound::requests::play_at;
use crate::{GameData, World};

/// How many bolts at most, and their most segments.
const BOLT_COUNT: usize = 30;
const MOST_SEGMENTS: usize = 29;

/// Whose bolts: the Incubus's (30 damage), the Incubator's (20 damage, the second colours), the cutscenes' (none).
const INCUBUS_BOLTS: i32 = 0;
const INCUBATOR_BOLTS: i32 = 1;
const CUTSCENE_BOLTS: i32 = 2;

/// A bolt's path: to a waypoint and down to the floor (then over); to the end; toward it for 25 segments; an arc to it.
const TO_FLOOR: i32 = 2;
const TO_END: i32 = 3;
const SHORT: i32 = 4;
const ON_FLOOR: i32 = 5;
const ARC: i32 = 6;
const CUTSCENE: i32 = 7;

/// The six waypoints a path to the floor picks from (x, y, z in 4096ths).
const WAYPOINTS: [[i32; 3]; 6] = [
    [568_524, -11_059, -400_998],
    [572_211, -13_926, -398_131],
    [569_753, -16_384, -397_721],
    [572_620, -16_384, -397_721],
    [574_259, -13_926, -398_131],
    [575_488, -11_059, -400_998],
];

/// The five bolt sounds: the sound, its loudness and the least wait before it plays again (the wait starts at that too).
const SOUNDS: [(i32, i32, i32); 5] = [(1680, 255, 4096), (1681, 255, 2048), (1682, 255, 6144), (1683, 255, 2048), (1682, 50, 4096)];

/// The attack a bolt hits Harry with; his torso's bone.
const BOLT_ATTACK: i32 = 67;
const HARRY_TORSO: usize = 1;
/// The shock's attack and its sound.
const SHOCK_ATTACK: i32 = 68;
const SHOCK_SOUND: i32 = 1673;

/// What a segment's grey loses each step, and its grey when built.
const BOLT_FADE: i32 = 0x80808;
const BOLT_GREY: i32 = 0xC0C0C0;

/// The heat map: 41 cells a row, 31 rows, 8 pixels square over 320 by 240; a row of 41 above and below that its blur reads.
/// With Widescreen, as many more columns each side as span the picture (`super::side_cells`).
const COLUMNS: i32 = 41;
const ROWS: i32 = 31;
const CELL: i16 = 8;
const SPARKS: usize = 100;
/// The heat map's cells with its rows above and below.
const HEAT_CELLS: usize = (COLUMNS * (ROWS + 2)) as usize;

/// The piece animations' frames: their updates shown (`N`), the last frame's mark. A burst's pieces in three rows of five
/// frames 48 x 64, a flash eight frames 64 x 64.
const PIECE_UPDATES: [i32; 5] = [1, 1, 1, 1, 4];
const FLASH_UPDATES: [i32; 8] = [0; 8];

/// Which pieces are drawn: a burst's (row 0 to 2 of its picture) or a flash.
const FLASH: u8 = 3;

/// The pieces' waits and sizes (in the game's order).
const PIECE_WAITS: [i32; 3] = [0, 819, 1638];
const PIECE_SIZES: [i32; 3] = [8192, 12288, 10240];

/// How far a piece's middle lies over its point, in its texels: a piece is drawn from its texel 24 across and 44 down
/// (of 48 x 64; the place's file, Version 1's map7_s03.rs `draw_sprite`), a flash from its middle.
const PIECE_MIDDLE_OVER: i32 = 44 - 32;

/// One bolt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Segment {
    colour: i32,
    roll: i32,
    /// Its turn and its place in the bolts' space (256ths).
    at: Transform,
}

/// A bolt: in use, its time left and whole time, the step of its path being built and the most a segment turns from the one
/// before, its segments built, the first shown and the end of those shown, its segments, their length, the segments the
/// path's step has lasted, the path's kind, whether it hit Harry, the bone of its caster it goes back to, whether it bursts
/// at its tip (and has), whether it has had its turn in the bolts' step (it is drawn in its turn alone: `update_bolts`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Bolt {
    in_use: bool,
    time_left: i32,
    duration: i32,
    path_step: i32,
    max_turn: i32,
    segments: i32,
    first_shown: i32,
    shown_end: i32,
    segment: Vec<Segment>,
    length: i32,
    path_lasted: i32,
    path: i32,
    hit_done: bool,
    bone: usize,
    burst_at_tip: bool,
    bursts: i32,
    drawn: bool,
}

impl Default for Bolt {
    fn default() -> Bolt {
        Bolt {
            in_use: false,
            time_left: 0,
            duration: 0,
            path_step: 0,
            max_turn: 0,
            segments: 0,
            first_shown: 0,
            shown_end: 0,
            segment: vec![Segment::default(); MOST_SEGMENTS + 1],
            length: 0,
            path_lasted: 0,
            path: 0,
            hit_done: false,
            bone: 0,
            burst_at_tip: false,
            bursts: 0,
            drawn: false,
        }
    }
}

/// A piece of a burst (a burst's piece or its flash), by its kind in `which`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Piece {
    at: [i32; 3],
    /// Spawned this step (it turns on after the others have run).
    spawned: bool,
    which: u8,
    frame: u8,
    frame_left: i32,
    stage: u8,
    timer: i32,
    fade: i32,
    brightness: i32,
    scale: i32,
    /// The colours' row it is drawn in (0 the Incubus's, 1 the Incubator's).
    palette: u8,
    /// The frame it showed this step (none: not drawn yet).
    shown: Option<u8>,
    /// Reached its last frame this step: drawn one last time.
    done: bool,
    /// Its id in the drawing: a number of its own from its spawn (ours, the drawing's: the game never reads it), so it keeps
    /// it while pieces before it in the list go.
    drawn_as: u32,
}

/// A spark of the shock's burst: its place on the burst's plane (128ths of a screen pixel), its velocity and brightness.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Spark {
    place: [i32; 2],
    velocity: [i32; 2],
    brightness: i32,
}

/// The shock's burst: its time (0 none, 1 to start it, then running to 1.5 seconds), where it is (256ths), its turn about y,
/// its heat map and its sparks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Burst {
    time: i32,
    centre: [i32; 3],
    turn: i32,
    heat: Vec<u8>,
    sparks: Vec<Spark>,
    /// The heat map's columns added each side (Widescreen, drawing alone: `super::side_cells`), set as it is cleared.
    side: i32,
}

/// The fight's bolts and bursts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bolts {
    /// The ground place their places are taken from.
    x: i32,
    z: i32,
    /// Whose (`INCUBUS_BOLTS`...), and the kind of the character whose bones the bolts go back to.
    owner: i32,
    boss_kind: i32,
    /// The bolts can't hit Harry.
    harmless: bool,
    harry_was: [i32; 3],
    /// Harry's motion for aiming (per second, scaled).
    harry_motion: [i32; 2],
    list: Vec<Bolt>,
    /// Harry's hits by bolts in a row, the time since the last.
    hits_in_a_row: i32,
    since_last_hit: i32,
    /// Each bolt sound's wait and clock (empty until the place first sets bolts up).
    sound_waits: Vec<i32>,
    sound_clocks: [u32; 5],
    pieces: Vec<Piece>,
    /// The pieces spawned so far, each one's id in the drawing (`Piece::drawn_as`).
    piece_spawns: u32,
    pub burst: Burst,
    /// The step the bolts last ran, for the hand-over.
    shown: Option<u32>,
    /// The pictures asked through the file queue, and whether they are in.
    asked: Vec<crate::files::Asked>,
    pictures_in: bool,
}

/// `a / b`, by zero as the game's own: -1 for `a` from 0, else 1.
fn div(a: i32, b: i32) -> i32 {
    if b == 0 { if a >= 0 { -1 } else { 1 } } else { a.wrapping_div(b) }
}

/// `a * b >> 12` on the full product.
fn mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// The next 15-bit random value.
#[cfg_attr(feature = "compare", track_caller)]
fn next(w: &mut World) -> i32 {
    w.random.next_15_bits()
}

// ---- The pictures ---------------------------------------------------------------------------------------------------

/// The fight's pictures asked through the game's file queue, once each.
fn read_pictures(w: &mut World, s: &mut Services<'_>) {
    if !w.effects.bolts.asked.is_empty() || w.effects.bolts.pictures_in {
        return;
    }
    for name in BOSS_BOLTS.iter().chain(&BOSS_PIECES).chain(&BOSS_FLASHES) {
        let asked = w.files.request_record::<engine::assets::Picture>(s.loads, &format!("pictures3d/{name}"));
        w.effects.bolts.asked.push(asked);
    }
}

/// The fight's pictures taken in once all their requests are done (the engine loads its own copies by name).
pub fn take_pictures(w: &mut World, s: &mut Services<'_>) {
    if w.effects.bolts.asked.is_empty() || !w.effects.bolts.asked.iter().all(|a| w.files.is_done(a.number)) {
        return;
    }
    let asked = std::mem::take(&mut w.effects.bolts.asked);
    let in_all = asked.iter().all(|a| s.loads.take::<engine::assets::Picture>(a.load).is_some_and(|p| pictures3d::is_in(&p)));
    w.effects.bolts.pictures_in = in_all;
}

// ---- What the fight's code calls ------------------------------------------------------------------------------------

/// The cell of the 64-metre square `v` is in, toward 0.
fn square_of(v: i32) -> i32 {
    (if v < 0 { v.wrapping_add(q12(64.0) - 1) } else { v }) >> 18 << 18
}

/// The bolts cleared and the bolt sounds ready (the wait from the place's data as it was first read).
fn start_bolts(w: &mut World) {
    let b = &mut w.effects.bolts;
    b.list = vec![Bolt::default(); BOLT_COUNT];
    if b.sound_waits.is_empty() {
        b.sound_waits = SOUNDS.iter().map(|s| s.2).collect();
    }
    b.sound_clocks = [q12(1.0) as u32; 5];
}

/// The bolts set up around `at` from the character kind `boss_kind`, whose (`owner`), able to hit; Harry's place kept for
/// aiming; the burst's pieces cleared, the pictures asked.
fn set_up(w: &mut World, s: &mut Services<'_>, at: [i32; 3], boss_kind: i32, owner: i32) {
    read_pictures(w, s);
    let harry_was = w.harry.position;
    let b = &mut w.effects.bolts;
    (b.x, b.z) = (square_of(at[0]), square_of(at[2]));
    b.boss_kind = boss_kind;
    b.harry_was = harry_was;
    b.harmless = false;
    b.owner = owner;
    b.pieces.clear();
    start_bolts(w);
}

/// The Incubator's bolts set up at `at`, its bones those of kind `kind`.
pub fn set_up_incubator(w: &mut World, s: &mut Services<'_>, at: [i32; 3], kind: i32) {
    set_up(w, s, at, kind, INCUBATOR_BOLTS);
}

/// The Incubus's bolts set up at `at`, its bones those of kind `kind`.
pub fn set_up_incubus(w: &mut World, s: &mut Services<'_>, at: [i32; 3], kind: i32) {
    set_up(w, s, at, kind, INCUBUS_BOLTS);
}

/// The cutscenes' bolts set up around `at`, harmless.
pub fn set_up_cutscene(w: &mut World, s: &mut Services<'_>, at: [i32; 3]) {
    read_pictures(w, s);
    let harry_was = w.harry.position;
    let b = &mut w.effects.bolts;
    b.x = at[0].wrapping_div(q12(64.0)).wrapping_mul(q12(64.0));
    b.z = at[2].wrapping_div(q12(64.0)).wrapping_mul(q12(64.0));
    b.harry_was = harry_was;
    b.harmless = true;
    b.owner = CUTSCENE_BOLTS;
    start_bolts(w);
}

/// Harry's motion for aiming: while time runs, his move since the last update times 0.2 (easy) or 0.7, per second, and his
/// place kept; else none.
pub fn track_harry(w: &mut World) {
    let dt = w.clock.delta_time;
    let speed = if w.save.difficulty == -1 { q12(0.2) } else { q12(0.7) };
    let [x, _, z] = w.harry.position;
    let position = w.harry.position;
    let b = &mut w.effects.bolts;
    if dt != 0 {
        b.harry_motion = [div(x.wrapping_sub(b.harry_was[0]).wrapping_mul(speed), dt), div(z.wrapping_sub(b.harry_was[2]).wrapping_mul(speed), dt)];
        b.harry_was = position;
    } else {
        b.harry_motion = [0, 0];
    }
}

/// Harry's motion for aiming (x, z).
pub fn harry_motion(w: &World) -> [i32; 2] {
    w.effects.bolts.harry_motion
}

/// Bolt sound `which` at `at`, once its wait passed: a new wait from its least to an eighth more at random, its clock back
/// to 0.
fn bolt_sound(w: &mut World, s: &mut Services<'_>, at: [i32; 3], which: usize) {
    if w.effects.bolts.sound_waits.is_empty() {
        return;
    }
    if (w.effects.bolts.sound_waits[which] as u32) < w.effects.bolts.sound_clocks[which] {
        let (sound, loudness, least) = SOUNDS[which];
        let r = next(w);
        let b = &mut w.effects.bolts;
        b.sound_waits[which] = least.wrapping_add(div(r, div(0x7FFF, least >> 3).wrapping_add(1)));
        b.sound_clocks[which] = 0;
        play_at(w, s, sound, at, loudness, 0);
    }
}

/// A bolt free made in use: not yet hit, from its first segment, its path new, no burst, not drawn before its turn; none
/// when all are in use.
fn new_bolt(w: &mut World) -> Option<usize> {
    let i = w.effects.bolts.list.iter().position(|b| !b.in_use)?;
    let b = &mut w.effects.bolts.list[i];
    b.in_use = true;
    b.hit_done = false;
    b.first_shown = 0;
    b.path_step = 0;
    b.burst_at_tip = false;
    b.bursts = 0;
    b.drawn = false;
    Some(i)
}

/// A bolt to `at` from a point 1.5 away in a random direction: straight, segments 0.3 long, for a second; at its end a short
/// one back to the caster's bone `bone`. Its sound (the Incubus's or the Incubator's).
pub fn bolt_to(w: &mut World, s: &mut Services<'_>, at: [i32; 3], bone: usize) {
    let Some(i) = new_bolt(w) else { return };
    let (a, b) = (next(w), next(w));
    let rotation = maths::rotation(&w.data, [a, b, 0], Order::Xyz);
    let offset = maths::rotate(&rotation, [0, 0, q12(1.5)]);
    let from = [at[0].wrapping_add(offset[0]), at[1].wrapping_add(offset[1]), at[2].wrapping_add(offset[2])];
    let b = &mut w.effects.bolts.list[i];
    b.path = TO_END;
    b.length = q12(0.3);
    b.duration = q12(1.0);
    b.time_left = q12(1.0);
    b.bone = bone;
    b.max_turn = deg(15.0);
    build(w, i, from, at);
    let which = if w.effects.bolts.owner == INCUBUS_BOLTS { 2 } else { 4 };
    bolt_sound(w, s, at, which);
}

/// A bolt to `at` that ends with a short one back to the caster's bone 2.
pub fn bolt_to_bone_2(w: &mut World, s: &mut Services<'_>, at: [i32; 3]) {
    bolt_to(w, s, at, 2);
}

/// A short bolt from `from` toward `to`: segments 0.12 long, half a second.
pub fn short_bolt(w: &mut World, from: [i32; 3], to: [i32; 3]) {
    let Some(i) = new_bolt(w) else { return };
    let b = &mut w.effects.bolts.list[i];
    b.length = q12(0.12);
    b.path = SHORT;
    b.duration = q12(0.5);
    b.time_left = q12(0.5);
    b.max_turn = deg(45.0);
    build(w, i, from, to);
}

/// A bolt from `at` to a waypoint and down to the floor: segments 0.25 long, 1.5 seconds, a burst at its tip once it has
/// grown.
pub fn bolt_to_floor(w: &mut World, at: [i32; 3]) {
    let Some(i) = new_bolt(w) else { return };
    let b = &mut w.effects.bolts.list[i];
    b.burst_at_tip = true;
    b.length = q12(0.25);
    b.path = TO_FLOOR;
    b.duration = q12(1.5);
    b.time_left = q12(1.5);
    b.max_turn = deg(20.0);
    build(w, i, at, at);
}

/// A bolt from `from` to `to` in an arc: segments 0.6 long, 2 seconds, a burst at its tip once it has grown; the strong
/// sound first when the bolts are the Incubus's, then the third.
pub fn arc_bolt(w: &mut World, s: &mut Services<'_>, from: [i32; 3], to: [i32; 3]) {
    let Some(i) = new_bolt(w) else { return };
    let b = &mut w.effects.bolts.list[i];
    b.burst_at_tip = true;
    b.length = q12(0.6);
    b.path = ARC;
    b.duration = q12(2.0);
    b.time_left = q12(2.0);
    b.max_turn = deg(45.0);
    build(w, i, from, to);
    if w.effects.bolts.owner == INCUBUS_BOLTS {
        bolt_sound(w, s, from, 0);
    }
    bolt_sound(w, s, from, 2);
}

/// Where Harry's torso is (4096ths).
fn harry_torso(w: &mut World) -> [i32; 3] {
    w.harry.bones.fit(HARRY_TORSO + 1);
    w.harry.bones.world(HARRY_TORSO).translation.map(|t| t.wrapping_shl(4))
}

/// An arc bolt from `from` to Harry's torso moved by (`dx`, `dy`, `dz`).
pub fn arc_bolt_to_harry(w: &mut World, s: &mut Services<'_>, from: [i32; 3], dx: i32, dy: i32, dz: i32) {
    let [x, y, z] = harry_torso(w);
    arc_bolt(w, s, from, [x.wrapping_add(dx), y.wrapping_add(dy), z.wrapping_add(dz)]);
}

/// A cutscene's bolt from `from` to `to`: straight, segments `length` long, for `time`; its sound (the strong one when longer
/// than 0.3).
pub fn cutscene_bolt(w: &mut World, s: &mut Services<'_>, from: [i32; 3], to: [i32; 3], length: i32, time: i32) {
    let Some(i) = new_bolt(w) else { return };
    let b = &mut w.effects.bolts.list[i];
    b.path = CUTSCENE;
    b.length = length;
    b.duration = time;
    b.time_left = time;
    b.max_turn = deg(45.0);
    build(w, i, from, to);
    bolt_sound(w, s, from, if length > q12(0.3) { 0 } else { 4 });
}

/// The fight's bolts and the bursts' pieces, each step.
pub fn update_boss(w: &mut World, s: &mut Services<'_>) {
    update_bolts(w, s);
    update_pieces(w);
}

/// The cutscenes' bolts each step.
pub fn update_cutscene(w: &mut World, s: &mut Services<'_>) {
    update_bolts(w, s);
}

// ---- Building a bolt ------------------------------------------------------------------------------------------------

/// The longest of (`x`, `y`, `z`) along the game's order.
fn length_of(x: i32, y: i32, z: i32) -> i32 {
    let square = |d: i32| d.wrapping_mul(d) >> 12;
    maths::sqrt12(square(x).wrapping_add(square(z)).wrapping_add(square(y)) as u32) as i32
}

/// Whether `from` and `to` are farther apart than `most`.
fn farther_than(from: [i32; 3], to: [i32; 3], most: i32) -> bool {
    most < length_of(to[0].wrapping_sub(from[0]), to[1].wrapping_sub(from[1]), to[2].wrapping_sub(from[2])).wrapping_abs()
}

/// The next point of bolt `b`'s path from `at`, into `target`; its end `end`. Each step lasts until its target is reached (or
/// a number of segments), then the next is chosen; false when the path ends.
fn next_point(b: &mut Bolt, random: &mut Random, at: [i32; 3], target: &mut [i32; 3], end: [i32; 3]) -> bool {
    if b.path_step == 0 {
        b.path_lasted = 0;
        b.path_step = match b.path {
            TO_END | CUTSCENE => 18,
            SHORT => 19,
            ARC => 8,
            _ => 2,
        };
    }
    loop {
        let now = b.path_step;
        match now {
            // To one of the six waypoints, until within 0.3.
            2 | 3 => {
                if now == 2 {
                    *target = WAYPOINTS[((random.next_15_bits() >> 4) % 6) as usize];
                    b.path_step = 3;
                }
                if farther_than(at, *target, q12(0.3)) {
                    b.path_lasted += 1;
                } else {
                    b.path_lasted = 0;
                    b.path_step = 4;
                }
            }
            // Down to the floor, until there.
            4 | 5 => {
                if now == 4 {
                    target[1] = 0;
                    b.path_step = 5;
                }
                if at[1] < 0 {
                    b.path_lasted += 1;
                } else {
                    b.path_lasted = 0;
                    b.path = ON_FLOOR;
                    return false;
                }
            }
            // An arc: up to halfway, 3.8 plus a quarter of the distance high, give or take 0.25 in each direction.
            8 | 9 => {
                if now == 8 {
                    let (dx, dy, dz) = (end[0].wrapping_sub(at[0]), end[1].wrapping_sub(at[1]), end[2].wrapping_sub(at[2]));
                    let distance = length_of(dx, dy, dz);
                    let height = q12(-3.8).wrapping_sub(distance / 4);
                    let r = random.next_15_bits();
                    target[0] = at[0].wrapping_add(dx / 2).wrapping_sub(0xFFF).wrapping_add(r >> 2);
                    let r = random.next_15_bits();
                    target[1] = height.wrapping_sub(0xFFF).wrapping_add(r >> 2);
                    let r = random.next_15_bits();
                    target[2] = at[2].wrapping_add(dz / 2).wrapping_sub(0xFFF).wrapping_add(r >> 2);
                    b.path_step = 9;
                }
                if farther_than(at, *target, b.length) {
                    b.path_lasted += 1;
                } else {
                    b.path_step = 10;
                    b.path_lasted = 0;
                }
            }
            // Then over the end, 4.3 high, an eighth of the way back, give or take an eighth.
            10 | 11 => {
                if now == 10 {
                    let (dx, dz) = (end[0].wrapping_sub(at[0]), end[2].wrapping_sub(at[2]));
                    let r = random.next_15_bits();
                    target[0] = end[0].wrapping_sub(0x7FF).wrapping_add(r >> 3).wrapping_sub(dx / 8);
                    let r = random.next_15_bits();
                    target[1] = (r >> 3).wrapping_sub(q12(4.3) - 1);
                    let r = random.next_15_bits();
                    target[2] = end[2].wrapping_sub(0x7FF).wrapping_add(r >> 3).wrapping_sub(dz / 8);
                    b.path_step = 11;
                }
                if farther_than(at, *target, mul(b.length, q12(1.5))) {
                    b.path_lasted += 1;
                } else {
                    b.path_step = 12;
                    b.path_lasted = 0;
                }
            }
            // Then down to the end on the floor, give or take an eighth; the path ends there. (The step goes back to 11's
            // reach test next time, the game's own.)
            12 | 13 => {
                if now == 12 {
                    let r = random.next_15_bits();
                    target[0] = end[0].wrapping_sub(0x7FF).wrapping_add(r >> 3);
                    target[1] = 0;
                    let r = random.next_15_bits();
                    target[2] = end[2].wrapping_sub(0x7FF).wrapping_add(r >> 3);
                    b.path_step = 11;
                }
                if !farther_than(at, *target, b.length) {
                    b.path_lasted = 0;
                    return false;
                }
                b.path_lasted += 1;
            }
            // To the end, until within half a segment.
            18 => {
                if !farther_than(at, *target, b.length / 2) {
                    b.path_lasted = 0;
                    return false;
                }
                b.path_lasted += 1;
            }
            // Toward the end for 25 segments.
            19 => {
                if b.path_lasted >= 25 {
                    b.path_lasted = 0;
                    return false;
                }
                b.path_lasted += 1;
            }
            _ => b.path_lasted += 1,
        }
        if b.path_lasted != 0 {
            return true;
        }
    }
}

/// The angle (sine `new_sin`, cosine `new_cos`) turned at most `limit` from the angle before: none when within it, else the
/// angle before plus or minus `limit`.
fn limited(before_sin: i32, before_cos: i32, new_sin: i32, new_cos: i32, limit: i32) -> Option<i32> {
    let before = atan2(before_sin, before_cos);
    let turn = atan2(new_sin, new_cos).wrapping_sub(before).wrapping_shl(20) >> 20;
    if limit < turn.wrapping_abs() {
        Some(if turn <= 0 { before.wrapping_sub(limit) } else { before.wrapping_add(limit) })
    } else {
        None
    }
}

/// A bolt segment's turn pointing from `from` to `to`: its heading, then its pitch at most half as far, turned at most
/// `max_turn` from the segment before's (`previous`: none for the first).
fn aim_segment(data: &GameData, from: [i32; 3], to: [i32; 3], previous: Option<&maths::Matrix>, max_turn: i32) -> maths::Matrix {
    let (before_sin, before_cos, before_pitch_sin, before_pitch_cos) = match previous {
        Some(m) => (-m[2][0], m[0][0], -m[1][2], m[1][1]),
        None => (0, q12(1.0), 0, q12(1.0)),
    };
    let (dx, dy, dz) = (to[0].wrapping_sub(from[0]), to[1].wrapping_sub(from[1]), to[2].wrapping_sub(from[2]));
    let square = |d: i32| d.wrapping_mul(d) >> 12;
    let (xx, yy, zz) = (square(dx), square(dy), square(dz));
    let flat = maths::sqrt12(xx.wrapping_add(zz) as u32) as i32;
    let (mut sin_h, mut cos_h) = if flat != 0 { (div(dx.wrapping_shl(12), flat), div(dz.wrapping_shl(12), flat)) } else { (before_sin, before_cos) };
    if previous.is_some()
        && let Some(angle) = limited(before_sin, before_cos, sin_h, cos_h, max_turn)
    {
        sin_h = maths::sin(data, angle);
        cos_h = maths::cos(data, angle);
    }
    let length = maths::sqrt12(yy.wrapping_add(xx).wrapping_add(zz) as u32) as i32;
    let (mut sin_p, mut cos_p) = if length != 0 { (div(dy.wrapping_shl(12).wrapping_neg(), length), div(flat.wrapping_shl(12), length)) } else { (before_pitch_sin, before_pitch_cos) };
    if previous.is_some()
        && let Some(angle) = limited(before_pitch_sin, before_pitch_cos, sin_p, cos_p, max_turn / 2)
    {
        sin_p = maths::sin(data, angle);
        cos_p = maths::cos(data, angle);
    }
    let i16s = |m: [[i32; 3]; 3]| m.map(|row| row.map(|v| v as i16 as i32));
    let heading = i16s([[cos_h, 0, sin_h], [0, q12(1.0), 0], [sin_h.wrapping_neg(), 0, cos_h]]);
    let pitch = i16s([[q12(1.0), 0, 0], [0, cos_p, sin_p.wrapping_neg()], [0, sin_p, cos_p]]);
    maths::compose(&Transform { rotation: heading, translation: [0; 3] }, &Transform { rotation: pitch, translation: [0; 3] }).rotation
}

/// Builds bolt `i`'s segments from `from` toward `end`, at most 29: each aimed at the path's next point (turning at most the
/// bolt's turn from the one before), placed and moved a segment on, grey, rolled a little more at random (up to a quarter turn
/// either way); until the path ends.
fn build(w: &mut World, i: usize, from: [i32; 3], end: [i32; 3]) {
    let World { random, data, effects, .. } = w;
    let bolts = &mut effects.bolts;
    let (base_x, base_z) = (bolts.x, bolts.z);
    let b = &mut bolts.list[i];
    let mut at = from;
    let mut target = end;
    let mut roll = 0i32;
    let mut k = 0;
    while k < MOST_SEGMENTS {
        let more = next_point(b, random, at, &mut target, end);
        let rotation = if k == 0 {
            aim_segment(data, at, target, None, 0)
        } else {
            let previous = b.segment[k - 1].at.rotation;
            aim_segment(data, at, target, Some(&previous), b.max_turn)
        };
        let moved = maths::rotate(&rotation, [0, 0, b.length as i16 as i32]);
        let place = [at[0].wrapping_sub(base_x) >> 4, at[1] >> 4, at[2].wrapping_sub(base_z) >> 4];
        at = [at[0].wrapping_add(moved[0]), at[1].wrapping_add(moved[1]), at[2].wrapping_add(moved[2])];
        roll = roll.wrapping_add(random.next_15_bits() % 2048 - 1024);
        b.segment[k] = Segment { colour: BOLT_GREY, roll, at: Transform { rotation, translation: place } };
        if !more {
            break;
        }
        k += 1;
    }
    b.segments = k as i32;
}

// ---- Each step ------------------------------------------------------------------------------------------------------

/// A bolt hits Harry for `damage`: hits less than 0.8 s apart count in a row, each halving the damage once more.
fn bolt_hits_harry(w: &mut World, damage: i32) {
    w.harry.attack_received = BOLT_ATTACK;
    let b = &mut w.effects.bolts;
    if b.since_last_hit > q12(0.8) {
        b.hits_in_a_row = 1;
        b.since_last_hit = 0;
    } else {
        b.since_last_hit = 0;
        b.hits_in_a_row = b.hits_in_a_row.wrapping_add(1);
    }
    let mut damage = damage;
    let mut k = 1;
    while k < w.effects.bolts.hits_in_a_row {
        damage >>= 1;
        k += 1;
    }
    w.harry.damage = w.harry.damage.wrapping_add(damage);
}

/// Whether segment place `place` reaches Harry's torso (within 1472 in 256ths squared): his torso's place then.
fn reaches_harry(w: &mut World, place: [i32; 3]) -> Option<[i32; 3]> {
    let (bx, bz) = (w.effects.bolts.x, w.effects.bolts.z);
    w.harry.bones.fit(HARRY_TORSO + 1);
    let torso = w.harry.bones.world(HARRY_TORSO).translation;
    let (dx, dy, dz) = (torso[0].wrapping_sub(bx >> 4), torso[1], torso[2].wrapping_sub(bz >> 4));
    let square = |d: i32| d.wrapping_mul(d) >> 4;
    let (xx, yy, zz) = (square(dx.wrapping_sub(place[0])), square(dy.wrapping_sub(place[1])), square(dz.wrapping_sub(place[2])));
    (xx.wrapping_add(zz).wrapping_add(yy) <= 1472).then(|| [dx.wrapping_shl(4).wrapping_add(bx), dy.wrapping_shl(4), dz.wrapping_shl(4).wrapping_add(bz)])
}

/// Bolt `i`'s last segment's place (4096ths). (A bolt with no segments can't happen on the game's paths: the first is built
/// before the path can end.)
fn tip(w: &World, i: usize) -> [i32; 3] {
    let b = &w.effects.bolts;
    let t = b.list[i].segment[(b.list[i].segments - 1).max(0) as usize].at.translation;
    [t[0].wrapping_shl(4).wrapping_add(b.x), t[1].wrapping_shl(4), t[2].wrapping_shl(4).wrapping_add(b.z)]
}

/// A piece spawned: at the list's end, given the next id in the drawing.
fn add_piece(w: &mut World, piece: Piece) {
    let b = &mut w.effects.bolts;
    b.pieces.push(Piece { drawn_as: b.piece_spawns, ..piece });
    b.piece_spawns = b.piece_spawns.wrapping_add(1);
}

/// A flash (brightness 30) at `at`, `size` big, in colours `palette`, waiting `timer`, its frames from the first.
fn spawn_flash(w: &mut World, at: [i32; 3], palette: u8, timer: i32, size: i32) {
    add_piece(w, Piece { at, spawned: true, which: FLASH, scale: size, palette, timer, brightness: 30, ..Piece::default() });
}

/// Two or three burst pieces at `at` (by chance), each a random animation and size, the timers in order.
fn spawn_burst_pieces(w: &mut World, at: [i32; 3], palette: u8) {
    let count = if next(w) & 0x50 != 0 { 2 } else { 3 };
    for i in 0..count {
        let which = next(w) / 10923;
        let size = PIECE_SIZES[(next(w) / 10923) as usize];
        add_piece(w, Piece { at, spawned: true, which: which as u8, scale: size, palette, timer: PIECE_WAITS[i], brightness: 0x80, ..Piece::default() });
    }
}

/// A burst at `at` in colours `palette`: a flash (size 2.5, no wait) and its pieces.
fn burst(w: &mut World, at: [i32; 3], palette: u8) {
    spawn_flash(w, at, palette, 0, q12(2.5));
    spawn_burst_pieces(w, at, palette);
}

/// A flash at `at` (as the Incubus's short bolts make).
pub fn flash(w: &mut World, at: [i32; 3], palette: u8, timer: i32, size: i32) {
    spawn_flash(w, at, palette, timer, size);
}

/// Bolt `i`'s rule half of the game's drawing: the segments shown from the first in turn that reaches Harry while time runs
/// hurts him once (not the cutscenes'): the Incubus's for 30 with a burst and two sounds, the Incubator's for 20 with a burst
/// of the second colours and one; the bolt then ends at that segment. Each segment's grey fades while time runs.
fn step_bolt(w: &mut World, s: &mut Services<'_>, i: usize) {
    let dt = w.clock.delta_time;
    let harmless = w.effects.bolts.harmless;
    let owner = w.effects.bolts.owner;
    let b = &w.effects.bolts.list[i];
    let mut end = b.shown_end;
    let mut k = b.first_shown.max(0) + 1;
    while k < end {
        let place = w.effects.bolts.list[i].segment[k as usize].at.translation;
        if !w.effects.bolts.list[i].hit_done
            && let Some(hit) = reaches_harry(w, place)
            && dt != 0
            && !harmless
        {
            if owner != CUTSCENE_BOLTS {
                let position = w.harry.position;
                if owner == INCUBUS_BOLTS {
                    bolt_hits_harry(w, q12(30.0));
                    burst(w, hit, 0);
                    bolt_sound(w, s, position, 1);
                } else {
                    bolt_hits_harry(w, q12(20.0));
                    burst(w, hit, 1);
                }
                bolt_sound(w, s, position, 3);
            }
            let b = &mut w.effects.bolts.list[i];
            if k < b.shown_end {
                end = if k < b.segments { k + 1 } else { k };
                b.segments = end;
                b.shown_end = end;
            }
            b.hit_done = true;
        }
        let b = &mut w.effects.bolts.list[i];
        let segment = &mut b.segment[k as usize];
        if dt != 0 && segment.colour != 0 {
            segment.colour = segment.colour.wrapping_sub(BOLT_FADE);
        }
        k += 1;
    }
}

/// Which of bolt `b`'s segments show, from its time: their end grows to all of them over the first half of its time, 30
/// segments a half; their start follows over the second half.
fn show_part(b: &mut Bolt) {
    let most = b.segments;
    let half = b.duration / 2;
    let end = div(b.duration.wrapping_sub(b.time_left).wrapping_mul(30), half);
    b.shown_end = end.min(most);
    if b.time_left < half {
        let start = div(half.wrapping_sub(b.time_left).wrapping_mul(30), half);
        b.first_shown = start.min(most).max(0);
    }
}

/// When a bolt to a point ends: a short bolt from its tip back to the caster's bone it named.
fn finished(w: &mut World, i: usize) {
    if w.effects.bolts.list[i].path != TO_END {
        return;
    }
    let from = tip(w, i);
    let (kind, bone) = (w.effects.bolts.boss_kind, w.effects.bolts.list[i].bone);
    let Some(model) = w.chars.models.kind_mut(kind) else { return };
    model.bones.fit(bone + 1);
    let back = model.bones.world(bone).translation.map(|t| t.wrapping_shl(4));
    short_bolt(w, from, back);
}

/// The bolts' step: each in use with time left, or not yet faded out to its end, shows its part, bursts at its tip and runs
/// its rule half, its time running down; else it ends (`finished`). The game draws a bolt in its turn here: the short bolt an
/// ending one makes takes a place already passed, so it is first drawn the step after. Then the time since Harry's last hit
/// and the bolt sounds' clocks run on.
fn update_bolts(w: &mut World, s: &mut Services<'_>) {
    let dt = w.clock.delta_time;
    for i in 0..w.effects.bolts.list.len() {
        if !w.effects.bolts.list[i].in_use {
            continue;
        }
        let b = &mut w.effects.bolts.list[i];
        if b.time_left > 0 || b.first_shown != b.segments {
            show_part(b);
            if b.burst_at_tip && b.bursts == 0 && b.segments == b.shown_end {
                let at = tip(w, i);
                let palette = (w.effects.bolts.owner != INCUBUS_BOLTS) as u8;
                spawn_burst_pieces(w, at, palette);
                let b = &mut w.effects.bolts.list[i];
                b.bursts = b.bursts.wrapping_add(1);
            }
            step_bolt(w, s, i);
            let b = &mut w.effects.bolts.list[i];
            b.time_left = b.time_left.wrapping_sub(dt);
            b.drawn = true;
        } else {
            b.in_use = false;
            finished(w, i);
        }
    }
    let b = &mut w.effects.bolts;
    b.since_last_hit = b.since_last_hit.wrapping_add(dt);
    for clock in &mut b.sound_clocks {
        *clock = clock.wrapping_add(dt as u32);
    }
    b.shown = Some(w.clock.ticks);
}

/// The frames' updates of a piece's animation.
fn updates_of(which: u8) -> &'static [i32] {
    if which == FLASH { &FLASH_UPDATES } else { &PIECE_UPDATES }
}

/// Piece `p`'s update: waiting (`timer`), then moving through its frames; at its last it is drawn once more and goes.
fn run_piece(p: &mut Piece, dt: i32) {
    match p.stage {
        0 => {
            if p.timer <= 0 {
                p.timer = 8;
                p.stage = 1;
            } else {
                p.timer = p.timer.wrapping_sub(dt);
            }
            p.shown = None;
        }
        _ => {
            if p.timer < 0 {
                p.fade = 10;
            }
            p.timer = p.timer.wrapping_sub(1);
            let updates = updates_of(p.which);
            let frame = p.frame as usize;
            let shown = p.frame;
            if p.frame_left <= 0 {
                if frame < updates.len() && dt != 0 {
                    p.frame += 1;
                    p.frame_left = updates.get(p.frame as usize).copied().unwrap_or(0);
                }
            } else {
                p.frame_left = p.frame_left.wrapping_sub(1);
            }
            p.shown = Some(shown);
            if p.frame as usize >= updates.len() {
                p.done = true;
            }
        }
    }
}

/// The pieces' step: each on runs and fades (its fading, down to 0, while time runs), then each spawned turns on and runs;
/// those that reached their end the step before go first.
fn update_pieces(w: &mut World) {
    let dt = w.clock.delta_time;
    let pieces = &mut w.effects.bolts.pieces;
    pieces.retain(|p| !p.done);
    for p in pieces.iter_mut().filter(|p| !p.spawned) {
        run_piece(p, dt);
        if dt != 0 {
            p.brightness = p.brightness.wrapping_sub(p.fade).max(0);
        }
    }
    for p in pieces.iter_mut().filter(|p| p.spawned) {
        p.spawned = false;
        run_piece(p, dt);
    }
}

// ---- The shock's burst ----------------------------------------------------------------------------------------------

impl Burst {
    fn cell(&self, row: i32, column: i32) -> u8 {
        self.heat[((row + 1) * self.columns() + column) as usize]
    }

    fn set_cell(&mut self, row: i32, column: i32, heat: u8) {
        let columns = self.columns();
        self.heat[((row + 1) * columns + column) as usize] = heat;
    }

    /// The heat map's columns: the game's 41 and those added each side.
    fn columns(&self) -> i32 {
        COLUMNS + 2 * self.side
    }
}

/// Shocks Harry at `at` from `from`: a hit of 1 (attack 68) pushing him along the heading from `from`, and a burst of light 1.3
/// metres above his feet turned that way, with its sound.
pub fn shock(w: &mut World, s: &mut Services<'_>, at: [i32; 3], from: [i32; 3]) {
    w.harry.attack_received = SHOCK_ATTACK;
    let heading = atan2(at[0].wrapping_sub(from[0]), at[2].wrapping_sub(from[2]));
    w.harry.damage = 1;
    w.harry.hit_push[1] = heading;
    let burst = &mut w.effects.bolts.burst;
    burst.turn = heading;
    burst.time = 1;
    burst.centre = [at[0] >> 4, (at[1] >> 4) - 332, at[2] >> 4];
    let position = w.harry.position;
    play_at(w, s, SHOCK_SOUND, position, 128, 0);
}

/// No burst.
pub fn reset_burst(w: &mut World) {
    w.effects.bolts.burst.time = 0;
}

/// Sets the heat map's cell under screen place (`x`, `y`) (from the middle) to `brightness`, rounded to the nearest cell;
/// nothing off the map or on its top row or left column.
fn light_cell(burst: &mut Burst, x: i32, y: i32, brightness: i32) {
    let column = x.wrapping_add(160 + burst.side * CELL as i32) as i16;
    let row = y.wrapping_add(120) as i16;
    let nearest = |v: i16| v.wrapping_add(if v > 0 { 4 } else { -4 }) / CELL;
    let (column, row) = (nearest(column) as i32, nearest(row) as i32);
    if column > 0 && column < burst.columns() && row > 0 && row < ROWS {
        burst.set_cell(row, column, brightness as u8);
    }
}

/// The burst each step: started (heat map cleared, sparks sent out) at time 1; while it runs its sparks moved and its heat map
/// blurred (when time runs), its time on; over after 1.5 seconds.
pub fn update_burst(w: &mut World) {
    let dt = w.clock.delta_time;
    if w.effects.bolts.burst.time == 0 {
        return;
    }
    if w.effects.bolts.burst.time == 1 {
        start_burst(w);
        w.effects.bolts.burst.time += 1;
    }
    if dt != 0 {
        move_sparks(w);
        blur_heat(&mut w.effects.bolts.burst);
    }
    let burst = &mut w.effects.bolts.burst;
    burst.time = burst.time.wrapping_add(dt);
    if burst.time > q12(1.5) {
        burst.time = 0;
    }
}

/// The heat map cleared, the 100 sparks sent out from the burst's centre, each in a random direction, fully bright.
fn start_burst(w: &mut World) {
    let side = super::side_cells(w);
    let burst = &mut w.effects.bolts.burst;
    burst.side = side;
    burst.heat = vec![0; HEAT_CELLS + (2 * side * (ROWS + 2)) as usize];
    let mut sparks = Vec::with_capacity(SPARKS);
    for _ in 0..SPARKS {
        let angle = w.random.next_15_bits();
        sparks.push(Spark { place: [0, 0], velocity: [maths::cos(&w.data, angle), maths::sin(&w.data, angle)], brightness: 255 });
    }
    w.effects.bolts.burst.sparks = sparks;
}

/// Every spark on each step: its heat cell lit where it is on the screen, then moved by its velocity and dimmed by 8.
fn move_sparks(w: &mut World) {
    let rotation = w.view.world_to_view.rotation;
    let turn = w.effects.bolts.burst.turn;
    let matrix = maths::rotation(&w.data, [0, turn as i16 as i32, 0], Order::ZxyInverse);
    let centre = w.effects.bolts.burst.centre;
    let first = maths::rotate(&rotation, centre);
    let back = w.view.world_to_screen_move();
    let at = Transform { rotation: maths::compose(&Transform { rotation, translation: [0; 3] }, &Transform { rotation: matrix, translation: [0; 3] }).rotation, translation: std::array::from_fn(|i| first[i].wrapping_add(back[i])) };
    let view = w.view.clone();
    let burst = &mut w.effects.bolts.burst;
    let mut sparks = std::mem::take(&mut burst.sparks);
    for spark in &mut sparks {
        let local = [spark.place[0] >> 7, spark.place[1] >> 7, 0];
        let seen = view.see_view(at.apply(local));
        light_cell(burst, seen.x, seen.y, spark.brightness);
        spark.place[0] = spark.place[0].wrapping_add(spark.velocity[0]);
        spark.place[1] = spark.place[1].wrapping_add(spark.velocity[1]);
        spark.brightness = (spark.brightness - 8).max(0);
    }
    burst.sparks = sparks;
}

/// Blurs the heat map in place, row by row: each cell the mean of its four neighbours less 1 (at least 0). At the first column
/// only the right and lower neighbours count, at the last only the lower one (the game's sum starts again there).
fn blur_heat(burst: &mut Burst) {
    for row in 0..ROWS {
        let columns = burst.columns();
        for column in 0..columns {
            let mut sum = burst.cell(row - 1, column) as i32;
            sum = if column == 0 { 0 } else { sum + burst.cell(row, column - 1) as i32 };
            sum = if column == columns - 1 { 0 } else { sum + burst.cell(row, column + 1) as i32 };
            sum += burst.cell(row + 1, column) as i32;
            let heat = (sum >> 2) - 1;
            burst.set_cell(row, column, if heat <= 0 { 0 } else { heat as u8 });
        }
    }
}

// ---- The hand-over --------------------------------------------------------------------------------------------------

/// The boss's place among the characters and the Incubus's kind.
const BOSS_PLACE: usize = 2;
const INCUBUS: i32 = 22;

/// The bolts' kinds of id in the scene (bolt, piece).
const BOLT_ID: u16 = crate::effects::ids::BOLT;
const PIECE_ID: u16 = crate::effects::ids::BOLT_PIECE;

/// The two ends across a segment at `roll` (256ths in its own space): `half` from its middle at its roll and a quarter turn on.
fn across(w: &World, roll: i32, half: i32) -> [[i32; 3]; 2] {
    let end = |angle: i32| [mul(maths::sin(&w.data, angle), half) >> 4, mul(maths::cos(&w.data, angle), half) >> 4, 0];
    [end(roll), end(roll.wrapping_add(deg(90.0)))]
}

/// What the bolts and pieces look like this step, handed over: each bolt's shown segments as a ribbon, each piece a sprite.
pub fn hand_over(w: &World, frame: &mut scene::Frame) {
    hand_over_burst(w, frame);
    let b = &w.effects.bolts;
    if b.shown != Some(w.clock.ticks) || !b.pictures_in {
        return;
    }
    // The bolts' colours go by who stands in the boss's place: the Incubus's while it is there, else the Incubator's (the
    // cutscenes' bolts too).
    let incubus = w.chars.list.get(BOSS_PLACE).is_some_and(|c| c.kind == INCUBUS);
    let row = (!incubus) as usize;
    let bolt_picture = picture(BOSS_BOLTS[row]);
    let world = |t: &Transform, end: [i32; 3]| place_from_256ths({
        let p = t.apply(end);
        [p[0].wrapping_add(b.x >> 4), p[1], p[2].wrapping_add(b.z >> 4)]
    });
    for (i, bolt) in b.list.iter().enumerate().filter(|(_, b)| b.in_use && b.drawn) {
        let half = mul(bolt.length, q12(0.9));
        let (first, end) = (bolt.first_shown.max(0) as usize, bolt.shown_end.max(0) as usize);
        for k in first + 1..end {
            let (before, here) = (&bolt.segment[k - 1], &bolt.segment[k]);
            if here.colour == 0 {
                continue;
            }
            let from = across(w, before.roll, half);
            let to = across(w, here.roll, half);
            let turned = maths::wrap_signed(here.roll.wrapping_sub(before.roll));
            let (from0, from1) = if turned.wrapping_abs() < deg(90.0) { (from[0], from[1]) } else { (from[1], from[0]) };
            let v = if k & 1 != 0 { 0.0 } else { 127.0 };
            let places = [[0.0, v], [64.0, v], [0.0, v + 127.0], [64.0, v + 127.0]];
            let corners = [world(&before.at, from0), world(&before.at, from1), world(&here.at, to[0]), world(&here.at, to[1])];
            let grey = (here.colour & 0xFF) as u8;
            frame.hand_item(Item {
                id: Id::of(BOLT_ID, (i * 30 + k) as u64),
                shape: Shape::Decal { corners, places },
                picture: bolt_picture.clone(),
                colour: tint_from_bytes([grey; 3]),
                blend: Blend::Add,
                // A tinted textured quad with the game's dither on (V2 map7_s03.rs `draw_bolt`): dithered.
                dither: true,
                mark: None,
                bands: None,
                lit: false,
                nearer: 0.0,
                ordered_at: None,
                ordered_nearer: None,
                layer: 0,
                cut: false,
                flame: false,
                light: Some("boss-sparks"),
            });
        }
    }
    let across = w.view.across();
    for p in &b.pieces {
        let Some(shown) = p.shown else { continue };
        let row = (p.palette as usize).min(1);
        let (u, v, width, height, name) = if p.which == FLASH {
            let k = shown as i32;
            (64 * (k % 4), 64 * (k / 4), if k % 4 == 3 { 63 } else { 64 }, 64, BOSS_FLASHES[row])
        } else {
            (48 * shown as i32, 64 * p.which as i32, 48, 64, BOSS_PIECES[row])
        };
        let over = metres_from_256ths(mul(if p.which == FLASH { 0 } else { PIECE_MIDDLE_OVER }, p.scale));
        let point = place_from_4096ths(p.at);
        let middle = std::array::from_fn(|k| point[k] - across[k][1] * over);
        let size = [metres_from_256ths(mul(width, p.scale)), metres_from_256ths(mul(height, p.scale))];
        let (l, t, r, b) = (u as f32, v as f32, (u + width) as f32, (v + height) as f32);
        frame.hand_item(Item {
            id: Id::of(PIECE_ID, p.drawn_as as u64),
            shape: Shape::Sprite { place: middle, size, places: [[l, t], [r, t], [l, b], [r, b]], from_corner: false },
            picture: picture(name),
            colour: tint_from_bytes([p.brightness.clamp(0, 255) as u8; 3]),
            blend: Blend::Add,
            // A tinted textured quad with the game's dither on (V2 map7_s03.rs `draw_sprite`): dithered.
            dither: true,
            mark: None,
            bands: None,
            lit: false,
            nearer: 0.0,
            ordered_at: None,
            ordered_nearer: None,
            layer: 0,
            cut: false,
            flame: false,
            light: Some("boss-sparks"),
        });
    }
}

/// The shock's burst of light, handed over: each cell of its heat map and its neighbours left and above a colour quad over the screen,
/// added, unless all four are black, at the burst's depth (the game's own place in its draw order), split along alternate diagonals.
fn hand_over_burst(w: &World, frame: &mut scene::Frame) {
    let burst = &w.effects.bolts.burst;
    if burst.time == 0 || w.effects.bolts.shown != Some(w.clock.ticks) || burst.heat.is_empty() {
        return;
    }
    let Some(table) = w.data.maps.map(&w.map.name).and_then(|m| m.kind_tables("incubator")).and_then(|t| t.numbers.iter().find(|n| n.name == "heat_colours")) else { return };
    let colour = |row: i32, column: i32| {
        let word = table.values.get(burst.cell(row, column) as usize).copied().unwrap_or(0);
        [word as u8, (word >> 8) as u8, (word >> 16) as u8]
    };
    let camera = &w.view.camera_world;
    let to_centre: [i32; 3] = std::array::from_fn(|k| burst.centre[k].wrapping_sub(camera.translation[k]));
    let depth = maths::rotate(&w.view.world_to_view.rotation, to_centre)[2];
    if depth <= 0 {
        return;
    }
    let distance = w.view.distance.max(1) as i64;
    // Where the game's screen place (x, y, from the middle) lies on the plane at the burst's depth. (The aspect: y in the view is the
    // world's height at 3822/4096, `maths::world_to_view`.)
    let corner = |x: i32, y: i32| {
        let across = (x as i64 * depth as i64 / distance) as i32;
        let down = (y as i64 * depth as i64 * 4096 / 3822 / distance) as i32;
        let turned = maths::rotate(&camera.rotation, [across, down, depth]);
        scene::place_from_256ths(std::array::from_fn(|k| camera.translation[k].wrapping_add(turned[k])))
    };
    for row in 1..ROWS {
        for column in 1..burst.columns() {
            let (above_left, above, left, here) = (colour(row - 1, column - 1), colour(row - 1, column), colour(row, column - 1), colour(row, column));
            if above_left == [0; 3] && above == [0; 3] && left == [0; 3] && here == [0; 3] {
                continue;
            }
            let (x, y) = (CELL as i32 * (column - burst.side) - 168, CELL as i32 * row - 120);
            let (x1, y1) = (x + CELL as i32, y + CELL as i32);
            // (Each square split as the game splits it, whatever columns lie before it.)
            let (corners, colours) = if (column - burst.side + row) & 1 != 0 {
                ([corner(x, y), corner(x1, y), corner(x, y1), corner(x1, y1)], [above_left, above, left, here])
            } else {
                ([corner(x1, y), corner(x, y), corner(x1, y1), corner(x, y1)], [above, above_left, here, left])
            };
            let id = Id::of(crate::effects::ids::BURST, (row * burst.columns() + column) as u64);
            frame.hand_item(Item { light: Some("boss-halo"), ..untextured(id, corners, colours, Blend::Add) });
        }
    }
}

/// The bolts' and the shock's named values (`bolts.*`).
pub fn named(w: &World) -> Vec<(String, Value)> {
    let b = &w.effects.bolts;
    if b.list.is_empty() {
        return Vec::new();
    }
    let int = |n: i64| Value::Int(n);
    let mut v = vec![
        ("bolts.place".to_string(), Value::List(vec![int(b.x as i64), int(b.z as i64)])),
        ("bolts.owner".to_string(), int(b.owner as i64)),
        ("bolts.harmless".to_string(), int(b.harmless as i64)),
        ("bolts.harry_motion".to_string(), Value::List(b.harry_motion.iter().map(|&x| int(x as i64)).collect())),
        ("bolts.hits_in_a_row".to_string(), int(b.hits_in_a_row as i64)),
        ("bolts.since_last_hit".to_string(), int(b.since_last_hit as i64)),
        ("bolts.sound_clocks".to_string(), Value::List(b.sound_clocks.iter().map(|&x| int(x as i64)).collect())),
        ("bolts.burst_time".to_string(), int(b.burst.time as i64)),
    ];
    let bolts = b
        .list
        .iter()
        .map(|b| {
            let mut xs = vec![b.in_use as i64, b.time_left as i64, b.duration as i64, b.segments as i64, b.first_shown as i64, b.shown_end as i64, b.length as i64, b.path as i64, b.hit_done as i64];
            for s in b.segment.iter().take(b.segments.max(0) as usize) {
                xs.extend([s.roll as i64, s.at.translation[0] as i64, s.at.translation[1] as i64, s.at.translation[2] as i64]);
            }
            Value::List(xs.into_iter().map(int).collect())
        })
        .collect();
    v.push(("bolts.list".to_string(), Value::List(bolts)));
    v
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::{data, with_services, world};

    fn bolt_world() -> World {
        let mut w = world(data());
        w.harry.position = [100 * 4096, 0, 100 * 4096];
        w.effects.reset_to(32, 8);
        w
    }

    /// Set up: the place is the 64-metre square `at` is in toward 0, the list holds 30 free bolts, the sound clocks 1.0.
    #[test]
    fn set_up_squares_and_clears() {
        let mut w = bolt_world();
        with_services(Path::new("/nonexistent"), |s| set_up_incubator(&mut w, s, [q12(70.0), 0, q12(-70.0)], 36));
        let b = &w.effects.bolts;
        assert_eq!((b.x, b.z), (q12(64.0), q12(-64.0)));
        assert_eq!((b.list.len(), b.owner, b.sound_clocks), (30, INCUBATOR_BOLTS, [4096; 5]));
        assert_eq!(b.sound_waits, vec![4096, 2048, 6144, 2048, 4096]);
    }

    /// A short bolt runs its path 25 segments, its segments' length 0.12 of a metre and a time of half a second; the rolls stay
    /// within a quarter turn a segment; the straight line to its own place has no heading to take.
    #[test]
    fn a_short_bolt() {
        let mut w = bolt_world();
        with_services(Path::new("/nonexistent"), |s| set_up_cutscene(&mut w, s, [0; 3]));
        short_bolt(&mut w, [0, -4096, 0], [0, -4096, q12(4.0)]);
        let b = &w.effects.bolts.list[0];
        assert_eq!((b.in_use, b.path, b.segments), (true, SHORT, 25));
        for k in 1..25usize {
            let moved = b.segment[k].at.translation[2].wrapping_sub(b.segment[k - 1].at.translation[2]);
            assert!((30..=31).contains(&moved), "{k}");
        }
    }

    /// A hit makes a burst, and each further hit within 0.8 seconds halves the damage once more.
    #[test]
    fn hits_in_a_row_halve() {
        let mut w = bolt_world();
        w.effects.bolts.since_last_hit = q12(1.0);
        bolt_hits_harry(&mut w, 800);
        assert_eq!((w.harry.damage, w.harry.attack_received), (800, BOLT_ATTACK));
        w.effects.bolts.since_last_hit = q12(0.1);
        bolt_hits_harry(&mut w, 800);
        assert_eq!(w.harry.damage, 1200);
        w.effects.bolts.since_last_hit = q12(0.1);
        bolt_hits_harry(&mut w, 800);
        assert_eq!(w.harry.damage, 1400);
    }

    /// The bolt's parts show over its first half, its start following over its second; a bolt in use goes when its time is up
    /// and all has passed.
    #[test]
    fn shown_part_grows_then_follows() {
        let mut b = Bolt { in_use: true, segments: 20, duration: q12(1.0), time_left: q12(1.0), ..Bolt::default() };
        show_part(&mut b);
        assert_eq!((b.shown_end, b.first_shown), (0, 0));
        b.time_left = q12(0.75);
        show_part(&mut b);
        assert_eq!(b.shown_end, 15);
        b.time_left = q12(0.25);
        show_part(&mut b);
        assert_eq!((b.shown_end, b.first_shown), (20, 15));
    }

    /// The segments of bolt `i` handed over this step.
    fn segments_drawn(w: &World, i: usize) -> usize {
        let mut frame = scene::Frame::default();
        hand_over(w, &mut frame);
        (0..=MOST_SEGMENTS).filter(|k| frame.items.iter().any(|item| item.id == Id::of(BOLT_ID, (i * 30 + k) as u64))).count()
    }

    /// A bolt to a point ends: the short bolt back to the caster's hand takes its place in the list, already passed that
    /// step, and is not drawn in it; from its own first turn it grows from nothing.
    #[test]
    fn the_short_bolt_back_is_first_drawn_in_its_own_turn() {
        let mut w = bolt_world();
        w.clock.delta_time = 136;
        let mut boss = crate::chars::KindModel::default();
        boss.kind = 36;
        w.chars.models.kinds.push(boss);
        with_services(Path::new("/nonexistent"), |s| {
            set_up_incubator(&mut w, s, [0; 3], 36);
            w.effects.bolts.pictures_in = true;
            bolt_to(&mut w, s, [q12(4.0), -4096, q12(4.0)], 2);
            let mut most = 0;
            while w.effects.bolts.list[0].path == TO_END {
                update_boss(&mut w, s);
                if w.effects.bolts.list[0].path == TO_END {
                    most = most.max(segments_drawn(&w, 0));
                }
            }
            assert!(most > 0, "the bolt itself is drawn");
            let b = &w.effects.bolts.list[0];
            assert_eq!((b.in_use, b.path, b.segments), (true, SHORT, 25));
            assert_eq!(segments_drawn(&w, 0), 0, "made this step: not drawn yet");
            let mut drawn = Vec::new();
            for _ in 0..4 {
                update_boss(&mut w, s);
                drawn.push(segments_drawn(&w, 0));
            }
            assert!(drawn[0] == 0 && drawn[3] > 0 && drawn.is_sorted(), "it grows from nothing: {drawn:?}");
        });
    }

    /// In a wide picture the shock's map goes on past the game's 41 columns: a spark past the old edge lights a cell there,
    /// and the middle is the game's own map, cell for cell, while the light stays clear of that edge.
    #[test]
    fn a_wide_picture_shows_the_shock_past_the_map() {
        let run = |side: i32, places: &[(i32, i32)]| {
            let mut burst = Burst { side, heat: vec![0; HEAT_CELLS + (2 * side * (ROWS + 2)) as usize], ..Burst::default() };
            for step in 0..40 {
                for &(x, y) in places {
                    light_cell(&mut burst, x + step % 9, y, 255);
                }
                blur_heat(&mut burst);
            }
            burst
        };
        for side in [3, 6, 9, 17] {
            let (game, wide) = (run(0, &[(-40, 0), (60, 30)]), run(side, &[(-40, 0), (60, 30)]));
            for (row, column) in (0..ROWS).flat_map(|r| (0..COLUMNS).map(move |c| (r, c))) {
                assert_eq!(wide.cell(row, column + side), game.cell(row, column), "{side}: {row} {column}");
            }
            let (game, wide) = (run(0, &[(-180, 0)]), run(side, &[(-180, 0)]));
            assert!(game.heat.iter().all(|h| *h == 0) && wide.heat.iter().any(|h| *h > 60), "{side}");
        }
    }

    /// The heat map blurs a lit cell into its neighbours; the shock sets the burst going and 1.5 seconds later it ends.
    #[test]
    fn heat_blurs_and_the_burst_ends() {
        let mut burst = Burst { heat: vec![0; HEAT_CELLS], ..Burst::default() };
        burst.set_cell(10, 10, 200);
        blur_heat(&mut burst);
        assert_eq!((burst.cell(9, 10), burst.cell(10, 9), burst.cell(10, 10), burst.cell(10, 11)), (49, 49, 23, 7));
        let mut w = bolt_world();
        with_services(Path::new("/nonexistent"), |s| shock(&mut w, s, [0; 3], [0, 0, -4096]));
        assert_eq!((w.harry.attack_received, w.harry.damage, w.effects.bolts.burst.time), (SHOCK_ATTACK, 1, 1));
        update_burst(&mut w);
        assert_eq!(w.effects.bolts.burst.sparks.len(), SPARKS);
        w.effects.bolts.burst.time = q12(1.6);
        update_burst(&mut w);
        assert_eq!(w.effects.bolts.burst.time, 0);
    }

    /// A burst piece waits its timer, then plays its frames (the last one drawn once more), and goes.
    #[test]
    fn a_piece_waits_then_plays_and_goes() {
        let mut p = Piece { which: 0, timer: 3, scale: 8192, brightness: 128, ..Piece::default() };
        run_piece(&mut p, 2);
        assert_eq!((p.stage, p.shown, p.timer), (0, None, 1));
        run_piece(&mut p, 2);
        run_piece(&mut p, 2);
        assert_eq!((p.stage, p.timer), (1, 8));
        run_piece(&mut p, 2);
        assert_eq!((p.shown, p.frame, p.frame_left), (Some(0), 1, 1));
        for _ in 0..10 {
            run_piece(&mut p, 2);
            assert!(!p.done);
        }
        run_piece(&mut p, 2);
        assert!(p.done);
    }

    /// A piece hangs from its point as the game draws it: 44 of its 64 texels over the point and 20 under it, each a
    /// 256th of a metre times its size; a flash lies around its point.
    #[test]
    fn a_piece_stands_over_its_point() {
        let mut w = bolt_world();
        w.effects.bolts.pictures_in = true;
        let at = [q12(60.0), q12(-1.0), q12(-60.0)];
        spawn_flash(&mut w, at, 0, 0, q12(2.5));
        w.effects.bolts.pieces.push(Piece { which: 0, ..w.effects.bolts.pieces[0].clone() });
        for p in &mut w.effects.bolts.pieces {
            (p.spawned, p.shown, p.scale) = (false, Some(0), q12(2.5));
        }
        w.effects.bolts.shown = Some(w.clock.ticks);
        // A level camera 4 m before it.
        w.view.set_camera(Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [60 * 256, -256, -64 * 256] });
        let mut frame = scene::Frame::default();
        hand_over(&w, &mut frame);
        let sprites: Vec<([f32; 3], [f32; 2])> =
            frame.items.iter().filter_map(|i| if let Shape::Sprite { place, size, .. } = i.shape { Some((place, size)) } else { None }).collect();
        assert_eq!(sprites.len(), 2);
        // On the screen, in lines: a world height taken at 3822 of 4096, 224 over the depth.
        let line = |y: f32| (y + 1.0) * 3822.0 / 4096.0 * 224.0 / 4.0;
        let texel = 2.5 / 256.0 * 224.0 / 4.0;
        for ((place, size), middle) in sprites.into_iter().zip([0.0, -12.0]) {
            assert!((line(place[1]) - middle * texel).abs() < 0.02, "{place:?}: its middle {middle} texels from its point");
            assert!((place[0] - 60.0).abs() < 1e-4 && (size[1] - 64.0 * 2.5 / 256.0).abs() < 1e-4);
        }
    }

    /// A piece keeps its id from step to step while pieces before it in the list go (the drawing blends each id from its
    /// place the step before).
    #[test]
    fn a_piece_keeps_its_id_when_one_before_it_goes() {
        let mut w = bolt_world();
        w.effects.bolts.pictures_in = true;
        let (a, b) = ([q12(60.0), 0, q12(-60.0)], [q12(66.0), q12(-1.3), q12(-62.0)]);
        spawn_flash(&mut w, a, 0, 0, q12(2.5));
        spawn_flash(&mut w, b, 0, 0, q12(2.5));
        let ticks = w.clock.ticks;
        let pieces = &mut w.effects.bolts.pieces;
        (pieces[0].spawned, pieces[0].shown, pieces[0].done) = (false, Some(4), true);
        (pieces[1].spawned, pieces[1].shown, pieces[1].stage) = (false, Some(0), 1);
        w.effects.bolts.shown = Some(ticks);
        let id_at = |frame: &scene::Frame, at: [i32; 3]| {
            let place = place_from_4096ths(at);
            frame.items.iter().find(|item| matches!(item.shape, Shape::Sprite { place: p, .. } if p == place)).map(|item| item.id)
        };
        let mut before = scene::Frame::default();
        hand_over(&w, &mut before);
        let was = id_at(&before, b).expect("piece b drawn");
        w.clock.ticks += 1;
        update_pieces(&mut w);
        assert_eq!(w.effects.bolts.pieces.len(), 1);
        w.effects.bolts.shown = Some(w.clock.ticks);
        let mut after = scene::Frame::default();
        hand_over(&w, &mut after);
        assert_eq!(id_at(&after, b), Some(was), "piece b drawn under another id");
    }
}
