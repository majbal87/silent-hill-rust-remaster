// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The two light beams of the last room's cutscenes (map7_s03): cones of colour from one point to another, moving to each
//! scene's preset, drawn added to the picture as a grid of shaded quads (16 points round, 6 along).
//!
//! Facts: Version 1's and Version 2's maps/map7_s03.rs ("The light beams"), the presets from the place's file.
//!
//! The scenes the endings use: 7, 8, 11-15; the scene before the fight 1 to 5, 9 and 10, the fight 6. Scenes 4, 5 and 10 also
//! send sparks, the cutscenes' harmless bolts (`effects::bolts`): into the Incubator from all round it (4), and between a
//! point over the room's middle and Dahlia or the ring round the Incubator (5, 10), by the beams' own random numbers (a
//! generator of the place's, which moves on only while time runs).
//!
//! Who decided what: the presets, speeds and the grid, the game's. The grid is drawn on the canvas at the front of the 3D
//! picture (the nearest of the game's draw order slots).

use engine::Services;
use engine::draw2d::{Blend, Corners, Draw, DrawKind, Point, Rgb, Shape};

use crate::effects::bolts;
use crate::fade::{PICTURE_LAYER, at};
use crate::maths::{self, Vector};
use crate::World;

const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// What a beam's end points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    At(Vector),
    /// The second bone of the model in the first character slot (scenes 7 and 8: the Incubator's).
    Bone,
    /// The boss's place (the character at place 2).
    Boss,
}

/// A beam's aim.
#[derive(Clone, Copy, Debug)]
struct Beam {
    from: End,
    from_rise: i32,
    to: End,
    to_rise: i32,
    width: i16,
    brightness: i16,
    cap: i16,
    rate: i16,
    max_width_speed: i16,
    max_to_speed: i16,
    max_from_speed: i16,
    by_depth: bool,
}

/// A scene's preset for the two beams: whether they jump there.
#[derive(Clone, Copy, Debug)]
struct Preset {
    jump: bool,
    beams: [Beam; 2],
}

const PRESETS: [Preset; 18] = [
    Preset { jump: true, beams: [Beam { from: End::Boss, from_rise: -1433, to: End::Boss, to_rise: -1433, width: 0, brightness: 1228, cap: 255, rate: 1638, max_width_speed: 0, max_to_speed: 0, max_from_speed: 0, by_depth: true }, Beam { from: End::At([572211, 0, -406323]), from_rise: -4096, to: End::Boss, to_rise: -1433, width: 0, brightness: 1228, cap: 200, rate: 1638, max_width_speed: 0, max_to_speed: 0, max_from_speed: 0, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::Boss, from_rise: -1433, to: End::Boss, to_rise: -4096, width: 6480, brightness: 5734, cap: 255, rate: 1638, max_width_speed: 912, max_to_speed: 1024, max_from_speed: 819, by_depth: true }, Beam { from: End::At([572211, 0, -406323]), from_rise: -4096, to: End::Boss, to_rise: -2048, width: 1188, brightness: 4096, cap: 170, rate: 1638, max_width_speed: 992, max_to_speed: 1024, max_from_speed: 819, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::At([572211, 0, -408780]), from_rise: -1433, to: End::At([572211, 0, -408780]), to_rise: -6963, width: 6480, brightness: 5734, cap: 255, rate: 1638, max_width_speed: 960, max_to_speed: 819, max_from_speed: 819, by_depth: true }, Beam { from: End::At([572211, 0, -406323]), from_rise: -4096, to: End::At([572211, 0, -408780]), to_rise: -2048, width: 1296, brightness: 2048, cap: 170, rate: 1638, max_width_speed: 960, max_to_speed: 819, max_from_speed: 819, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::At([572211, 0, -408780]), from_rise: -1433, to: End::At([572211, 0, -408780]), to_rise: -6963, width: 7344, brightness: 8192, cap: 255, rate: 7372, max_width_speed: 9600, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }, Beam { from: End::At([572211, 0, -406323]), from_rise: -3276, to: End::At([572211, 0, -408780]), to_rise: -3276, width: 1188, brightness: 0, cap: 170, rate: 6144, max_width_speed: 2880, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::At([572211, 0, -408780]), from_rise: -2867, to: End::At([572211, 0, -408780]), to_rise: -4096, width: 2720, brightness: 4505, cap: 150, rate: 1638, max_width_speed: 4800, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }, Beam { from: End::At([572211, 0, -406323]), from_rise: -3276, to: End::At([572211, 0, -408780]), to_rise: -3276, width: 1080, brightness: 0, cap: 170, rate: 1638, max_width_speed: 2880, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::At([572211, 0, -408780]), from_rise: -2867, to: End::At([572211, 0, -408780]), to_rise: -4915, width: 3520, brightness: 4915, cap: 180, rate: 1638, max_width_speed: 11200, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }, Beam { from: End::At([572211, 0, -406323]), from_rise: -3276, to: End::At([572211, 0, -408780]), to_rise: -3276, width: 1080, brightness: 0, cap: 170, rate: 1638, max_width_speed: 2880, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: true, beams: [Beam { from: End::At([572211, 0, -408780]), from_rise: -2867, to: End::At([572211, 0, -408780]), to_rise: -4915, width: 3520, brightness: 4915, cap: 180, rate: 1638, max_width_speed: 11200, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }, Beam { from: End::At([572211, 0, -406323]), from_rise: -3276, to: End::At([572211, 0, -408780]), to_rise: -3276, width: 1080, brightness: 0, cap: 170, rate: 1638, max_width_speed: 2880, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: true, beams: [Beam { from: End::Bone, from_rise: 1228, to: End::Bone, to_rise: 0, width: 2720, brightness: 4505, cap: 150, rate: 1638, max_width_speed: 4800, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }, Beam { from: End::Bone, from_rise: -1228, to: End::Bone, to_rise: 0, width: 1080, brightness: 0, cap: 170, rate: 1638, max_width_speed: 2880, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::Bone, from_rise: 1228, to: End::Bone, to_rise: 0, width: 1440, brightness: 0, cap: 90, rate: 1146, max_width_speed: 480, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }, Beam { from: End::Bone, from_rise: 1228, to: End::Bone, to_rise: 409, width: 1080, brightness: 0, cap: 170, rate: 1638, max_width_speed: 2880, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::At([572211, 0, -408780]), from_rise: -3686, to: End::At([572211, 0, -408780]), to_rise: -4096, width: 1120, brightness: 0, cap: 100, rate: 1638, max_width_speed: 560, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }, Beam { from: End::At([572211, 0, -406323]), from_rise: -3276, to: End::At([572211, 0, -408780]), to_rise: -3276, width: 1080, brightness: 0, cap: 170, rate: 1638, max_width_speed: 2880, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: true, beams: [Beam { from: End::At([572211, 0, -410009]), from_rise: -2457, to: End::At([572211, 0, -410009]), to_rise: -2457, width: 640, brightness: 0, cap: 210, rate: 2867, max_width_speed: 0, max_to_speed: 0, max_from_speed: 0, by_depth: true }, Beam { from: End::At([572211, 0, -410009]), from_rise: -1638, to: End::At([572211, 0, -410009]), to_rise: -2457, width: 4800, brightness: 0, cap: 100, rate: 1638, max_width_speed: 2880, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::At([572211, 0, -410009]), from_rise: -1638, to: End::At([572211, 0, -410009]), to_rise: -4096, width: 4320, brightness: 6144, cap: 255, rate: 6144, max_width_speed: 4800, max_to_speed: 12288, max_from_speed: 12288, by_depth: true }, Beam { from: End::At([572211, 0, -410009]), from_rise: -3276, to: End::At([572211, 0, -410009]), to_rise: -3276, width: 0, brightness: 4096, cap: 100, rate: 8192, max_width_speed: 9600, max_to_speed: 12288, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::At([572211, 0, -410009]), from_rise: -1638, to: End::At([572211, 0, -410009]), to_rise: -4096, width: 5120, brightness: 6144, cap: 255, rate: 6144, max_width_speed: 320, max_to_speed: 12288, max_from_speed: 12288, by_depth: true }, Beam { from: End::At([572211, 0, -410009]), from_rise: -3276, to: End::At([572211, 0, -410009]), to_rise: -3276, width: 0, brightness: 4096, cap: 100, rate: 8192, max_width_speed: 9600, max_to_speed: 12288, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::At([572416, 0, -408780]), from_rise: -1228, to: End::At([572416, 0, -408780]), to_rise: -819, width: 1920, brightness: 4505, cap: 210, rate: 6144, max_width_speed: 4800, max_to_speed: 28672, max_from_speed: 28672, by_depth: true }, Beam { from: End::At([572416, 0, -408780]), from_rise: -3276, to: End::At([572416, 0, -408780]), to_rise: -3276, width: 0, brightness: 0, cap: 100, rate: 1638, max_width_speed: 4800, max_to_speed: 28672, max_from_speed: 28672, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::At([572416, 0, -408780]), from_rise: 409, to: End::At([572416, 0, -408780]), to_rise: -1433, width: 1440, brightness: 5324, cap: 180, rate: 1638, max_width_speed: 4800, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }, Beam { from: End::At([572416, 0, -408780]), from_rise: -3276, to: End::At([572416, 0, -408780]), to_rise: -3276, width: 0, brightness: 0, cap: 100, rate: 1638, max_width_speed: 3200, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::At([572416, 0, -408780]), from_rise: 409, to: End::At([572416, 0, -408780]), to_rise: -1433, width: 1760, brightness: 4915, cap: 180, rate: 1638, max_width_speed: 4800, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }, Beam { from: End::At([572211, 0, -406323]), from_rise: -3276, to: End::At([572211, 0, -408780]), to_rise: -3276, width: 0, brightness: 0, cap: 120, rate: 1638, max_width_speed: 3200, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::At([572416, 0, -408780]), from_rise: -819, to: End::At([572416, 0, -408780]), to_rise: -1433, width: 3680, brightness: 4915, cap: 220, rate: 1638, max_width_speed: 480, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }, Beam { from: End::At([572211, 0, -406323]), from_rise: -3276, to: End::At([572211, 0, -408780]), to_rise: -3276, width: 0, brightness: 0, cap: 100, rate: 1638, max_width_speed: 3200, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }] },
    Preset { jump: false, beams: [Beam { from: End::At([572416, 0, -408780]), from_rise: -819, to: End::At([572416, 0, -408780]), to_rise: -1433, width: 1440, brightness: 0, cap: 100, rate: 1228, max_width_speed: 7200, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }, Beam { from: End::At([572211, 0, -406323]), from_rise: -3276, to: End::At([572211, 0, -408780]), to_rise: -3276, width: 0, brightness: 0, cap: 100, rate: 1228, max_width_speed: 8000, max_to_speed: 2048, max_from_speed: 2048, by_depth: true }] },
];

/// Where the sparks' bolts are set up around, and the point scene 10's sparks meet 3.81 m over.
const SPARK_PLACE: Vector = [572211, 0, -406323];
const SPARK_PLACE_2: Vector = [571801, 0, -408780];
/// The beams' random generator as the place's file holds it.
const RANDOM_START: [i32; 2] = [0, 0x7_A120];
/// The places of Dahlia and the Incubator among the characters.
const DAHLIA: usize = 1;
const INCUBATOR: usize = 4;

/// The brightness along a beam (9 points).
const BRIGHTNESS_ALONG: [i32; 9] = [5324, 3686, 3072, 2129, 1515, 860, 532, 204, 0];
const COLOUR: [i32; 3] = [250, 200, 150];
const AROUND: i32 = 16;
const ALONG: i32 = 6;
/// The grid's quads' kind of draw (the game's own number for what its draws are).
const KIND: DrawKind = DrawKind(73);

/// A beam as it is drawn.
#[derive(Clone, Copy, Debug, Default)]
struct Live {
    from: Vector,
    from_rise: i32,
    to: Vector,
    to_rise: i32,
    width: i16,
    brightness: i16,
    cap: i16,
    by_depth: bool,
}

/// How a beam is moving to its target.
#[derive(Clone, Copy, Debug, Default)]
struct Motion {
    width_speed: i16,
    to_speed: i16,
    to_progress: i16,
    from_speed: i16,
    from_progress: i16,
}

/// The beams from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct Beams {
    scene: i32,
    stage: i32,
    time: i32,
    /// The scene's count for its sparks.
    sparks: i32,
    scene_time: i32,
    /// The beams' own random numbers.
    random: [i32; 2],
    beam: [Live; 2],
    start: [Live; 2],
    target: Option<usize>,
    motion: [Motion; 2],
    bone: Vector,
}

fn beams(w: &mut World) -> &mut Beams {
    &mut w.effects.ending.beams
}

/// No scene, then scene 0 (as the room is set up).
pub fn reset(w: &mut World) {
    *beams(w) = Beams { scene: -1, random: RANDOM_START, ..Beams::default() };
    set_scene(w, 0);
}

/// Starts scene `scene` (its stage and times from 0), unless it is the one running.
pub fn set_scene(w: &mut World, scene: i32) {
    let b = beams(w);
    if scene != b.scene {
        b.scene = scene;
        b.stage = 0;
        b.time = 0;
        b.sparks = 0;
        b.scene_time = 0;
    }
}

/// The world place of an aim.
fn end_point(w: &World, end: End, bone: Vector) -> Vector {
    match end {
        End::At(v) => v,
        End::Bone => bone,
        End::Boss => w.chars.list.get(2).map_or([0; 3], |c| c.position),
    }
}

/// Aims the beams at preset `i`: their motions cleared; jumping there, or moving there from where they are.
fn aim(w: &mut World, i: usize) {
    let bone = beams(w).bone;
    let preset = PRESETS[i];
    let live = |w: &World, b: &Beam| Live {
        from: end_point(w, b.from, bone),
        from_rise: b.from_rise,
        to: end_point(w, b.to, bone),
        to_rise: b.to_rise,
        width: b.width,
        brightness: b.brightness,
        cap: b.cap,
        by_depth: b.by_depth,
    };
    let targets = [live(w, &preset.beams[0]), live(w, &preset.beams[1])];
    let b = beams(w);
    b.motion = [Motion::default(); 2];
    b.target = Some(i);
    if preset.jump {
        b.beam = targets;
        b.start = targets;
    } else {
        b.start = b.beam;
    }
}

/// Each frame: the scene's stages aim the beams at its presets, then both move and are drawn; the times go on.
pub fn update(w: &mut World, s: &mut Services<'_>) {
    if beams(w).scene == -1 {
        return;
    }
    let (scene, stage, time) = (beams(w).scene, beams(w).stage, beams(w).time);
    let once = |w: &mut World, i: usize| {
        if stage == 0 {
            beams(w).stage = 1;
            aim(w, i);
        }
    };
    if scene == 7 || scene == 8 {
        // The second bone of the Incubator's shared bones.
        let bone = w.chars.models.kind(36).map(|m| m.bones.clone().world(1).translation.map(|t| t << 4)).unwrap_or_default();
        beams(w).bone = bone;
    }
    match scene {
        0 => aim(w, 0),
        1 => once(w, 1),
        2 => once(w, 2),
        3 => match stage {
            0 => {
                aim(w, 3);
                beams(w).stage = 1;
            }
            1 if time > q12(0.6) => {
                beams(w).stage = 2;
                aim(w, 4);
                beams(w).time = 0;
            }
            _ => {}
        },
        5 => once(w, 5),
        6 => once(w, 6),
        7 => once(w, 7),
        8 => {
            if stage == 0 && time > q12(0.5) {
                beams(w).stage = 1;
                aim(w, 8);
            }
        }
        9 => once(w, 9),
        11 => once(w, 10),
        12 => match stage {
            0 => {
                beams(w).stage = 1;
                aim(w, 11);
            }
            1 if time > q12(3.5) => {
                beams(w).stage = 2;
                aim(w, 12);
                beams(w).time = 0;
            }
            _ => {}
        },
        13 => match stage {
            0 => {
                aim(w, 13);
                beams(w).stage = 1;
            }
            1 if time > q12(2.0) => {
                aim(w, 14);
                beams(w).time = 0;
                beams(w).stage = 2;
            }
            // An original bug fixed (the owner, Nov 15): the game has no break after stage 2, so stage 3's 0.1-second
            // step ran in stage 2 too and cut its 3-second hold on preset 14 to 0.1 seconds. Each stage is its own.
            2 if time > q12(3.0) => {
                beams(w).time = 0;
                beams(w).stage = 3;
            }
            3 if time > q12(0.1) => {
                aim(w, 15);
                beams(w).time = 0;
                beams(w).stage = 4;
            }
            4 if time > q12(0.25) => {
                aim(w, 14);
                beams(w).time = 0;
                beams(w).stage -= 1;
            }
            _ => {}
        },
        14 => {
            if stage == 0 && time > q12(4.0) {
                aim(w, 16);
                beams(w).stage += 1;
            }
        }
        15 => {
            if stage == 0 {
                aim(w, 17);
                beams(w).stage += 1;
            }
        }
        _ => {}
    }
    scene_sparks(w, s, scene);
    for i in 0..2 {
        move_beam(w, i);
    }
    let live = beams(w).beam;
    for beam in live {
        draw_beam(w, s, beam);
    }
    let dt = w.clock.delta_time;
    let b = beams(w);
    b.time = b.time.wrapping_add(dt);
    b.scene_time = b.scene_time.wrapping_add(dt);
}

/// The sparks of scenes 4, 5 and 10, and their bolts' step.
fn scene_sparks(w: &mut World, s: &mut Services<'_>, scene: i32) {
    let scene_time = beams(w).scene_time;
    match scene {
        4 => {
            if beams(w).sparks == 0 {
                beams(w).sparks = 1;
                bolts::set_up_cutscene(w, s, SPARK_PLACE);
            }
            // The sparks' chance grows from 245 in 4096 after 11 seconds, for 6 seconds.
            let growth = if scene_time < q12(11.0) { 0 } else { scene_time.wrapping_sub(q12(11.0)).min(q12(6.0)) / 6 };
            sparks_into_incubator(w, s, q12(1.8), (growth.wrapping_mul(q12(0.3)) >> 12).wrapping_add(245) as i16);
            bolts::update_cutscene(w, s);
        }
        5 => {
            if scene_time < q12(2.0) {
                let mut at = place_of(w, INCUBATOR);
                at[1] = at[1].wrapping_sub(q12(1.1));
                beams(w).sparks = beams(w).sparks.wrapping_add(1);
                if beams(w).sparks % 2 != 0 {
                    spark(w, s, q12(4.0), q12(0.4) as i16, true, at);
                }
                spark(w, s, q12(3.5), q12(1.0) as i16, false, at);
                spark(w, s, q12(3.5), q12(0.5) as i16, false, at);
                bolts::update_cutscene(w, s);
            }
        }
        10 => {
            if beams(w).sparks == 0 {
                bolts::set_up_cutscene(w, s, SPARK_PLACE);
                beams(w).sparks = beams(w).sparks.wrapping_add(1);
            }
            if scene_time < q12(2.0) {
                let mut above = SPARK_PLACE_2;
                above[1] = above[1].wrapping_sub(q12(3.81));
                beams(w).sparks = beams(w).sparks.wrapping_add(1);
                if beams(w).sparks % 2 != 0 {
                    spark(w, s, q12(3.5), q12(0.5) as i16, true, above);
                    spark(w, s, q12(3.5), q12(0.5) as i16, true, above);
                }
                spark(w, s, q12(3.0), q12(1.0) as i16, false, above);
                spark(w, s, q12(3.0), q12(0.5) as i16, false, above);
                bolts::update_cutscene(w, s);
            }
        }
        _ => {}
    }
}

/// Where the character in place `who` stands.
fn place_of(w: &World, who: usize) -> Vector {
    w.chars.list.get(who).map_or([0; 3], |c| c.position)
}

/// `a % b`, by zero as the game's own.
fn rem(a: i32, b: i32) -> i32 {
    if b == 0 { a } else { a.wrapping_rem(b) }
}

/// The beams' random number, 0 to 32767: the generator moves on only while time runs.
fn random(w: &mut World) -> i16 {
    let running = w.clock.delta_time != 0;
    let b = beams(w);
    if running {
        b.random[0] = (b.random[1].wrapping_mul(0x7169_AC35u32 as i32) >> 3) ^ 0xA547_B39Eu32 as i32;
        b.random[1] = (((b.random[0] as u32).wrapping_mul(0x892D_719C) >> 3) ^ 0xC65A_4B97) as i32;
    }
    (b.random[0] & 0x7FFF) as i16
}

/// A point on the circle of `radius` round the Incubator at `angle`, at height `y`.
fn round_incubator(w: &World, angle: i32, radius: i32, y: i32) -> Vector {
    let at = place_of(w, INCUBATOR);
    [
        at[0].wrapping_add(maths::sin(&w.data, angle).wrapping_mul(radius) >> 12),
        y,
        at[2].wrapping_add(maths::cos(&w.data, angle).wrapping_mul(radius) >> 12),
    ]
}

/// Sparks drawn into the Incubator, each frame by chance `chance` in 4096: from a random point on a circle of `radius` round
/// it, at a random height, to 1.1 m up it, 0.4 m toward that point.
fn sparks_into_incubator(w: &mut World, s: &mut Services<'_>, radius: i32, chance: i16) {
    if chance as i32 > random(w) as i32 & 0xFFF {
        let angle = random(w) as i32 & 0xFFF;
        let y = rem(random(w) as i32, radius.wrapping_mul(2)).wrapping_sub(radius).wrapping_sub(q12(1.0));
        let from = round_incubator(w, angle, radius, y);
        let up = place_of(w, INCUBATOR)[1].wrapping_sub(q12(1.1));
        let to = round_incubator(w, angle, q12(0.4), up);
        bolts::cutscene_bolt(w, s, from, to, q12(0.15), q12(1.0));
    }
}

/// A spark to `at`: from Dahlia (0.5 m aside and 1.2 m up) when `from_dahlia`, always; else by chance `chance` in 4096 from a
/// random point on a circle of `radius` round the Incubator, at a random height.
fn spark(w: &mut World, s: &mut Services<'_>, radius: i32, chance: i16, from_dahlia: bool, at: Vector) {
    if from_dahlia || chance as i32 > random(w) as i32 & 0xFFF {
        let angle = random(w) as i32 & 0xFFF;
        let from = if from_dahlia {
            let dahlia = place_of(w, DAHLIA);
            [dahlia[0].wrapping_sub(q12(0.5)), dahlia[1].wrapping_sub(q12(1.2)), dahlia[2]]
        } else {
            let y = rem(random(w) as i32, radius >> 1).wrapping_sub(radius >> 2);
            round_incubator(w, angle, radius, y)
        };
        bolts::cutscene_bolt(w, s, at, from, q12(0.5), q12(0.5));
    }
}

/// `current` moved toward `target` by `rate` a second, stopping there.
fn approach(rate: i32, current: i32, target: i32, dt: i32) -> i32 {
    let delta = current.wrapping_sub(target);
    let step = maths::mul_fixed(rate, dt);
    if step < delta {
        current.wrapping_sub(step)
    } else if delta >= step.wrapping_neg() {
        target
    } else {
        current.wrapping_add(step)
    }
}

/// The new speed toward `target` from `pos`: sped up by `accel` a second, at most `max_speed`, and slowed by `brake` to
/// arrive.
fn approach_speed(speed: i32, pos: i32, target: i32, accel: i32, max_speed: i32, brake: i32, dt: i32) -> i32 {
    let left = target.wrapping_sub(pos);
    let step = maths::mul_fixed(accel, dt);
    let speed = (if left >= 0 { step.wrapping_add(speed) } else { speed.wrapping_sub(step) }).clamp(-max_speed, max_speed);
    let arrive = maths::mul_fixed(brake, left.wrapping_abs());
    if left >= 0 { arrive.min(speed) } else { arrive.wrapping_neg().max(speed) }
}

/// Moves beam `i` toward its target.
fn move_beam(w: &mut World, i: usize) {
    let Some(p) = beams(w).target else { return };
    let dt = w.clock.delta_time;
    let target = PRESETS[p].beams[i];
    let bone = beams(w).bone;
    let (t_from, t_to) = (end_point(w, target.from, bone), end_point(w, target.to, bone));
    let b = beams(w);
    let start = b.start[i];
    let m = &mut b.motion[i];
    let live = &mut b.beam[i];
    live.by_depth = target.by_depth;
    live.brightness = approach(target.rate as i32, live.brightness as i32, target.brightness as i32, dt) as i16;
    let cap = target.cap as i32;
    let step = ((cap - start.cap as i32) / 15).abs() + 1;
    let current = live.cap as i32;
    live.cap = if current > cap + step {
        live.cap - step as i16
    } else if current < cap - step {
        live.cap + step as i16
    } else {
        target.cap
    };
    m.width_speed = approach_speed(m.width_speed as i32, live.width as i32, target.width as i32, q12(0.586), target.max_width_speed as i32, q12(1.9532), dt) as i16;
    live.width = live.width.wrapping_add(maths::mul_fixed(m.width_speed as i32, dt) as i16);
    move_end(&mut live.from, &mut live.from_rise, &mut m.from_progress, &mut m.from_speed, t_from, target.from_rise, start.from, start.from_rise, target.max_from_speed, dt);
    move_end(&mut live.to, &mut live.to_rise, &mut m.to_progress, &mut m.to_speed, t_to, target.to_rise, start.to, start.to_rise, target.max_to_speed, dt);
}

#[allow(clippy::too_many_arguments)]
fn move_end(point: &mut Vector, rise: &mut i32, progress: &mut i16, speed: &mut i16, target: Vector, target_rise: i32, start: Vector, start_rise: i32, max: i16, dt: i32) {
    *speed = approach_speed(*speed as i32, *progress as i32, q12(1.0), q12(2.0), max as i32, q12(10.0), dt) as i16;
    *progress = progress.wrapping_add(maths::mul_fixed(*speed as i32, dt) as i16);
    let p = *progress as i32;
    let along = |from: i32, to: i32| from.wrapping_add(p.wrapping_mul(to.wrapping_sub(from)) >> 12);
    *rise = along(start_rise, target_rise);
    *point = std::array::from_fn(|c| along(start[c], target[c]));
}

/// The brightness along a beam at `along` (4.12, 0 to 1): the game's polyline over its nine points.
fn light_along(along: i32) -> i32 {
    let last = BRIGHTNESS_ALONG.len() as i32 - 1;
    if along >= 4096 {
        return BRIGHTNESS_ALONG[last as usize];
    }
    if along < 0 {
        return BRIGHTNESS_ALONG[0];
    }
    let width = 4096 / last;
    let segment = along / width;
    if segment >= last {
        return BRIGHTNESS_ALONG[last as usize];
    }
    let into = along % width;
    let (a, b) = (BRIGHTNESS_ALONG[segment as usize], BRIGHTNESS_ALONG[segment as usize + 1]);
    a + (b - a) * into / width
}

/// Draws beam `beam` when it is wide, bright and coloured: both ends projected, the cone's grid between them, added to the
/// picture.
fn draw_beam(w: &mut World, s: &mut Services<'_>, beam: Live) {
    if beam.width == 0 || beam.brightness == 0 || beam.cap == 0 {
        return;
    }
    let to_q8 = |p: Vector, rise: i32| [p[0] >> 4, p[1].wrapping_add(rise) >> 4, p[2] >> 4];
    let project = |p: Vector| {
        let relative = std::array::from_fn(|i| p[i].wrapping_sub(w.view.camera_world.translation[i]));
        let view = w.view.world_to_view.apply(relative);
        w.view.see_view(view)
    };
    let near = project(to_q8(beam.from, beam.from_rise));
    let far = project(to_q8(beam.to, beam.to_rise));
    // The near end's depth as the game reads it there: a quarter of it, whole, times 4.
    let depth = (maths::depth(near.view[2]) >> 2).wrapping_mul(4);
    let scale = if beam.by_depth { 0x40_0000 / depth.max(384) } else { 4096 };
    let width = maths::mul_fixed((beam.width as i32) >> 4, scale);
    let mut grid = [[(0i32, 0i32, [0u8; 3]); AROUND as usize]; ALONG as usize];
    for i in 0..ALONG {
        let along = (i << 12) / (ALONG - 1);
        let light = light_along(along);
        let part = |c: i32| ((beam.brightness as i32).wrapping_mul(c.wrapping_mul(light) >> 12) >> 12).min(beam.cap as i32) as u8;
        let rgb = [part(COLOUR[0]), part(COLOUR[1]), part(COLOUR[2])];
        let x = near.x + (along * (far.x - near.x) >> 12);
        let y = near.y + (along * (far.y - near.y) >> 12);
        let radius = along * width >> 12;
        for j in 0..AROUND {
            let angle = (j << 12) / (AROUND - 1);
            let sx = x + (radius * maths::cos(&w.data, angle) >> 12);
            let sy = y + (radius * maths::sin(&w.data, angle) >> 12);
            grid[i as usize][j as usize] = (sx, sy, rgb);
        }
    }
    let canvas = &mut *s.canvas;
    for row in 0..(ALONG as usize - 1) {
        for col in 0..(AROUND as usize - 1) {
            let corners = [grid[row][col], grid[row][col + 1], grid[row + 1][col], grid[row + 1][col + 1]];
            let points: [Point; 4] = corners.map(|c| at(canvas, c.0, c.1));
            let colours: [Rgb; 4] = corners.map(|c| Rgb { r: c.2[0], g: c.2[1], b: c.2[2] });
            // Drawn plainly, not as HDR's light, until the owner has seen both (Nov 22). By Version 1's rule the beam
            // is the halo's light (`effects::ending::boss_light`'s kind), the newest kind owns the pixel, and his
            // values have the halo off in the last room: the bolts under the cone are then no longer lifted and the
            // fight is dimmer under HDR (8.2 % of the picture above white against 3.1 %). The look he plays is kept;
            // the question is on SH Issues (`hdr-lights-dropped`). To take Version 1's rule: `canvas.add_light(.., "boss-halo")`.
            // (Its kind named, as a light drawn plainly: only the effects' area takes it, as Version 1's light layers,
            // unless the game keeps the kind as today: map::DOTS_KEPT_TODAY.)
            canvas.add_plain_light(Draw { layer: PICTURE_LAYER, blend: Blend::Add, dither: true, kind: KIND, shape: Shape::Shaded { corners: Corners::Four(points), rgb: colours } }, "boss-halo");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::GameData;
    use crate::chars::testing::with_services;

    /// A beam's quads over the picture are drawn plainly, none of them HDR's light (the owner's look kept, Nov 22), each
    /// known as the halo's kind of light (for the effects' area alone).
    #[test]
    fn a_beams_quads_are_drawn_plainly() {
        let mut w = World::new(Arc::new(GameData::default()));
        with_services(Path::new("/nonexistent"), |s| {
            draw_beam(&mut w, s, Live { to: [0, 0, 4096], width: 256, brightness: 4096, cap: 255, ..Live::default() });
            assert!(!s.canvas.draws().is_empty());
            assert!(s.canvas.lights().is_empty());
            assert_eq!(s.canvas.plain_lights().len(), s.canvas.draws().len());
            assert!(s.canvas.plain_lights().iter().all(|(_, kind)| *kind == "boss-halo"));
        });
    }

    /// Scene 13 (the good ending's): preset 13, after 2 seconds preset 14 held 3 seconds, then presets 15 and 14 in
    /// turn (0.1 and 0.25 seconds). The original's missing break cut the 3-second hold to 0.1 (fixed, Nov 15).
    #[test]
    fn scene_13_holds_preset_14_three_seconds() {
        let mut w = World::new(Arc::new(GameData::default()));
        reset(&mut w);
        set_scene(&mut w, 13);
        w.clock.delta_time = q12(0.05);
        let mut seen: Vec<(i32, Option<usize>)> = Vec::new();
        with_services(Path::new("/nonexistent"), |s| {
            for _ in 0..140 {
                s.canvas.begin();
                update(&mut w, s);
                let b = beams(&mut w);
                if seen.last().map(|&(_, t)| t) != Some(b.target) {
                    seen.push((b.scene_time, b.target));
                }
            }
        });
        let at = |preset| seen.iter().find(|&&(_, t)| t == Some(preset)).map(|&(time, _)| time).unwrap();
        assert!(at(15) - at(14) > q12(3.0), "preset 14 held over 3 seconds: {seen:?}");
        let order: Vec<_> = seen.iter().map(|&(_, t)| t).take(5).collect();
        assert_eq!(order, [Some(13), Some(14), Some(15), Some(14), Some(15)]);
    }
}
