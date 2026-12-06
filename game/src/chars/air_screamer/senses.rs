// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What an Air Screamer senses of Harry: whether it sees his head (by the light, nothing in the way), hears his steps
//! (his noise's reach, a circle ahead of it) or is drawn to him (how much he faces it and aims at it, a circle ahead of
//! it by its choices); where its head then aims; the work area's record of the frame's senses.
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:890-1091 (Version 2).
//!
//! Fixed numbers, who decided them (the game's own, all): the reach 0.5 larger on normal and 1 on hard, 1 more standing
//! idle or feeding; Harry draws it up to 4 within 8 metres as he faces it, plus his aim (up to 2, 1 more when it is his
//! target), 0.5 while he does not aim; its head aims at least 1.5 toward him when he draws it.

use super::{POSTURE_2, POSTURE_3, angles_to, mul, posture, root, square, states};
use crate::World;
use crate::chars::enemy::anim;
use crate::chars::with_space;
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::maths;
use crate::records::maps::AirScreamerTables;

/// What it senses of Harry (the work area's bits): it hears him, he draws it, it sees him.
pub const HEARS: u32 = 1 << 0;
pub const DRAWN: u32 = 1 << 1;
pub const SEES: u32 = 1 << 2;

/// Whether the character at `who` sees `at`: within its sight's range and arc (by the light: the flashlight allowed,
/// dark or lit; else in posture 3 it sees farther) and nothing of the map in the way from its head; with the distance
/// and the angle off where it looks.
fn sees(w: &mut World, t: &AirScreamerTables, who: usize, at: [i32; 3]) -> (bool, i32, i32) {
    let light = w.environment.current.preset.flags;
    let entry = if light & FLASHLIGHT_ALLOWED != 0 {
        if light & DARK != 0 { 2 } else { 3 }
    } else {
        (posture(w, who) == 3) as usize
    };
    let c = &w.chars.list[who];
    let dx = at[0].wrapping_sub(c.position[0]);
    let dz = at[2].wrapping_sub(c.position[2]);
    let sight = t.sight.get(entry).copied().unwrap_or_default();
    let (range, half_arc) = (sight.range as i32, sight.half_arc as i32);
    let facing = (c.rotation[1] as i32).wrapping_add(c.air().head_turn as i32);
    let off = maths::wrap(maths::atan2(dx, dz).wrapping_sub(facing));
    let distance = root(square(dx).wrapping_add(square(dz)));
    if (half_arc as u32).wrapping_mul(2) >= off.wrapping_add(half_arc) as u32 && range >= distance {
        let eyes = [c.position[0], c.position[1].wrapping_add(c.shape.top as i32), c.position[2]];
        let blocked = with_space(w, |physics, space, _| physics.trace_to(space, eyes, at).hit);
        return (!blocked, distance, off);
    }
    (false, distance, off)
}

/// What the difficulty adds to its reach: normal 0.5, hard 1.0.
fn difficulty_reach(w: &World) -> i32 {
    match w.save.difficulty {
        0 => 2048,
        1 => 4096,
        _ => 0,
    }
}

/// Whether `at` is within a circle `ahead` in front of it whose squared radius is `limit` (unsigned, as the game
/// compares).
fn within(w: &World, who: usize, at: [i32; 3], ahead: i32, limit: i32) -> bool {
    let c = &w.chars.list[who];
    let facing = c.rotation[1] as i32;
    let dx = at[0].wrapping_sub(c.position[0].wrapping_add(mul(ahead, maths::sin(&w.data, facing))));
    let dz = at[2].wrapping_sub(c.position[2].wrapping_add(mul(ahead, maths::cos(&w.data, facing))));
    square(dx).wrapping_add(square(dz)) as u32 <= limit as u32
}

/// Whether `at` is within its hearing reach's circle ahead of it, scaled by `scale`: its entry by what it does (flying:
/// 2; starting or ending a bite on the ground: 0; else 1), the radius larger by the difficulty.
fn in_reach(w: &World, t: &AirScreamerTables, who: usize, at: [i32; 3], scale: i32) -> bool {
    let c = &w.chars.list[who];
    let status = c.anim.status as i32 | 1;
    let entry = if c.air().flags & (POSTURE_2 | POSTURE_3) != 0 {
        2
    } else if status == anim(super::anims::STAND_BITE_START, true) || status == anim(super::anims::STAND_BITE_END, true) {
        0
    } else {
        1
    };
    let reach = t.hearing_reach.get(entry).copied().unwrap_or_default();
    let radius = (reach.radius as i32).wrapping_add(difficulty_reach(w));
    within(w, who, at, reach.ahead as i32, square(mul(radius, scale)))
}

/// Whether `at` is within its drawing reach's circle ahead of it (its entry by its choice and its intent), the radius
/// larger by the difficulty and 1 more standing idle or feeding, its square scaled by `scale`. A choice past the
/// table's rows reads entry 0 (its choices never pass them).
fn in_peck_reach(w: &World, t: &AirScreamerTables, who: usize, at: [i32; 3], scale: i32) -> bool {
    let c = &w.chars.list[who];
    let a = c.air();
    let entry = t.drawing_choices.get(a.choice as usize).and_then(|r| r.entries.get(a.intent as usize)).copied().unwrap_or(0);
    let reach = t.drawing_reach.get(entry as usize).copied().unwrap_or_default();
    let mut radius = (reach.radius as i32).wrapping_add(difficulty_reach(w));
    if c.control_state == states::STAND_IDLE || c.control_state == states::FEED {
        radius = radius.wrapping_add(4096);
    }
    within(w, who, at, reach.ahead as i32, mul(square(radius), scale))
}

/// Looks for Harry's head: seeing it, its head aims there. The distance on the ground plane and the angles to where its
/// head aims, after.
fn look_for_harry(w: &mut World, t: &AirScreamerTables, who: usize) -> (bool, i32, i32) {
    let h = &w.harry;
    let head = [h.position[0], h.position[1].wrapping_add(h.shape.top as i32), h.position[2]];
    let (seen, _, _) = sees(w, t, who, head);
    let c = &mut w.chars.list[who];
    if seen {
        c.air_mut().head_target = head;
    }
    let target = c.air().head_target;
    (seen, maths::distance_xz(c.position, target), angles_to(c.position, target))
}

/// The heading from it to Harry.
fn heading_to_harry(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    maths::atan2(w.harry.position[0].wrapping_sub(c.position[0]), w.harry.position[2].wrapping_sub(c.position[2]))
}

/// Its head aimed at a point `distance` along `heading`, at the height of Harry's middle.
fn aim_toward_harry(w: &mut World, who: usize, distance: i32, heading: i32) {
    let dx = mul(distance, maths::sin(&w.data, heading));
    let dz = mul(distance, maths::cos(&w.data, heading));
    let y = w.harry.position[1].wrapping_add(w.harry.shape.eyes as i32);
    let c = &mut w.chars.list[who];
    let [x, _, z] = c.position;
    c.air_mut().head_target = [x.wrapping_add(dx), y, z.wrapping_add(dz)];
}

/// Whether it hears Harry: within his noise's reach (his step's loudness, in 256ths) ahead of it. Then its head aims
/// that far toward him. With his noise's reach.
fn hears_harry(w: &mut World, t: &AirScreamerTables, who: usize) -> (bool, i32) {
    let noise = (w.harry.step_loudness as i32) << 8;
    let heard = in_reach(w, t, who, w.harry.position, noise);
    if heard {
        let heading = heading_to_harry(w, who);
        aim_toward_harry(w, who, noise, heading);
    }
    (heard, noise)
}

/// Whether Harry draws it: within its drawing reach scaled by how much he draws it (`harry_draw`). Then its head aims
/// toward him, at least 1.5 that way. With how much he draws it.
fn drawn_to_harry(w: &mut World, t: &AirScreamerTables, who: usize) -> (bool, i32) {
    let strength = harry_draw(w, who);
    let drawn = in_peck_reach(w, t, who, w.harry.position, strength);
    if drawn {
        let distance = strength.max(6144);
        let heading = heading_to_harry(w, who);
        aim_toward_harry(w, who, distance, heading);
    }
    (drawn, strength)
}

/// How much Harry draws it (4.12): up to 4 within 8 metres as he faces it (less the closer to his side or back), plus
/// how long he has aimed (up to 2, and 1 more when it is his target) while he aims, 0.5 while he does not.
pub(super) fn harry_draw(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    let h = &w.harry;
    let to_it = super::heading_to(h.position, c.position);
    let near = (8 * 4096_i32).wrapping_sub(maths::distance_xz(h.position, c.position));
    let near = if near < 0 { 0 } else { near >> 3 };
    let off = maths::wrap(to_it.wrapping_sub(h.rotation[1] as i32)).abs();
    let mut draw = if near >= off { (near - off) * 4 } else { 0 };
    if h.input.aiming != 0 {
        draw += h.aim.time.min(8192);
        if h.target == Some(c.id) {
            draw += 4096;
        }
    } else {
        draw += 2048;
    }
    draw
}

/// What it senses of Harry this frame, kept in the work area: it sees him (its head aims at him over the other senses),
/// he draws it, it hears him; how far he is and the angles to him, how much he draws it, his noise's reach.
pub(super) fn sense_harry(w: &mut World, t: &AirScreamerTables, who: usize) {
    let (seen, distance, angles) = look_for_harry(w, t, who);
    let seen_target = w.chars.list[who].air().head_target;
    let (drawn, draw) = drawn_to_harry(w, t, who);
    let (heard, noise) = hears_harry(w, t, who);
    if seen {
        w.chars.list[who].air_mut().head_target = seen_target;
    }
    let k = &mut w.chars.air_screamers;
    k.harry_distance = distance;
    k.harry_angles = angles;
    k.harry_draw = draw;
    k.harry_noise = noise;
    k.sensed = ((seen as u32) * SEES) | ((drawn as u32) * DRAWN) | ((heard as u32) * HEARS);
}
