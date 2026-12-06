// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! An Air Screamer's body: its model placed (scaled for the large and the small variant), its animation played (walking
//! or standing as it moves on the ground, its variable entries timed by its two speed functions) and its head turned
//! toward its target, its bite or scratch aimed at Harry from the points on its bones, its collision shape fitted to
//! its body.
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:777-790 (posed), :1246-1253 (the duration the café's script
//! reads), :2235-2452 (placed, played, the head), :2454-2641 (the attack and the shape) (Version 2).
//!
//! Fixed numbers, who decided them (the game's own, all): the model 0.17 behind its place while it has a posture; the
//! speeds its animations play at (below); the head's share of its turn (neck 0.3, then 0.5, 0.2 and 0.2 of it about a
//! slanted axis, 1/√2 each way); the attack kinds 40 (its standing bite), 41 (its hovering bite), 42 (its gliding
//! scratch); the box a quarter taller than its body's points reach, the outer radius half the farthest point's distance,
//! an eighth larger or smaller for the variants.

use engine::Services;

use super::{
    BITE_HIT, LARGE, SCRATCH_HIT, SMALL, anim_table, anims, angles_to, div, ground_height, mul, posture, root,
    square, states,
};
use crate::World;
use crate::anim::{self, AnimInfo, Duration, Pose};
use crate::chars::enemy::anim;
use crate::combat;
use crate::maths::{self, Matrix, Order, Transform};
use crate::physics::{STATE_IGNORE, STATE_NPC};
use crate::records::maps::{AirScreamerTables, BonePoint};

/// Its anim status's info in its table (none where the place has no such entry).
fn info(w: &World, who: usize) -> Option<AnimInfo> {
    let status = w.chars.list[who].anim.status as usize;
    anim_table(w).and_then(|t| w.chars.map_anims.get(t)).and_then(|t| t.get(status)).copied()
}

/// The speed its status's variable entry plays at: its first speed function (blends and take-offs) or its second (its
/// moving speed), as the place's record names it for the entry.
fn variable_speed(w: &mut World, who: usize) -> i32 {
    let status = w.chars.list[who].anim.status as usize;
    let speed = w.data.maps.map(&w.map.name).and_then(|m| m.anim_speed("air_screamer", status));
    match speed {
        Some(1) => blend_speed(w, who),
        _ => anim_speed(w, who),
    }
}

/// How fast its animation plays now (4096ths of a keyframe a second): its entry's own, or its speed function's (the
/// café's script reads it).
pub fn anim_duration(w: &mut World, who: usize) -> i32 {
    match info(w, who).map(|i| i.duration) {
        Some(Duration::Constant(d)) => d,
        Some(Duration::Variable) => variable_speed(w, who),
        None => 0,
    }
}

/// Plays its animation for the frame (`delta_time`) on its kind's bones: a variable entry's speed asked first, only
/// when the animation moves on (where the game asks it).
fn play(w: &mut World, who: usize, delta_time: i32) {
    let Some(info) = info(w, who) else { return };
    let speed = if w.chars.list[who].anim.unlocked && info.duration == Duration::Variable { variable_speed(w, who) } else { 0 };
    let super::super::Chars { list, models, .. } = &mut w.chars;
    let c = &mut list[who];
    let Some(model) = models.kind_mut(c.kind) else { return };
    let Some(file) = model.anim_file.clone() else { return };
    anim::play(&mut c.anim, &info, &Pose::of(&file), &mut model.bones, delta_time, &mut || speed);
}

/// Posed on its keyframe (its animation played for no time), its model placed and its shape fitted.
pub(super) fn pose(w: &mut World, _s: &mut Services<'_>, t: &AirScreamerTables, who: usize) {
    play(w, who, 0);
    place_model(w, t, who);
    fit_shape(w, t, who);
}

/// Its model placed: the root bone turned by its rotation (scaled for the large and the small variant), at its place
/// (in 256ths), 0.17 back along its heading while it has a posture; marked out of date.
pub(super) fn place_model(w: &mut World, t: &AirScreamerTables, who: usize) {
    let c = &w.chars.list[who];
    let mut rotation = maths::rotation(&w.data, c.rotation.map(|r| r as i32), Order::ZxyInverse);
    let a = c.air();
    if a.variant == LARGE {
        scale_columns(&mut rotation, t.large_scale);
    } else if a.flags & SMALL != 0 {
        scale_columns(&mut rotation, t.small_scale);
    }
    let heading = c.rotation[1] as i32;
    let (back_x, back_z) = if w.chars.air_screamers.flags < 0 {
        (0, 0)
    } else {
        (mul(maths::sin(&w.data, heading), -696), mul(maths::cos(&w.data, heading), -696))
    };
    let [x, y, z] = c.position;
    let translation = [x.wrapping_add(back_x) >> 4, y >> 4, z.wrapping_add(back_z) >> 4];
    let kind = c.kind;
    if let Some(model) = w.chars.models.kind_mut(kind) {
        model.bones.fit(1);
        let root = &mut model.bones.list[0];
        root.local = Transform { rotation, translation };
        root.fresh = 0;
    }
}

/// Each column of `m` scaled by its part of `scale` (4.12), each element held to 16 bits as the game keeps them.
fn scale_columns(m: &mut Matrix, scale: [i32; 3]) {
    for row in m.iter_mut() {
        for (e, s) in row.iter_mut().zip(scale) {
            *e = ((*e).wrapping_mul(s) >> 12) as i16 as i32;
        }
    }
}

/// Between standing and walking on the ground: standing idle or starting or ending a bite while it moves, it walks;
/// walking while it does not, it stands idle (its moving speed on the ground, `anim_speed`).
fn walk_or_stand(w: &mut World, who: usize) {
    let now = w.chars.list[who].anim.status as i32;
    if now == anim(anims::STAND_IDLE, true) || now == anim(anims::STAND_BITE_START, true) || now == anim(anims::STAND_BITE_END, true) {
        if anim_speed(w, who) != 0 {
            w.chars.list[who].anim.status = anim(anims::WALK, false) as u8;
        }
    } else if now == anim(anims::WALK, true) && anim_speed(w, who) == 0 {
        w.chars.list[who].anim.status = anim(anims::STAND_IDLE, false) as u8;
    }
}

/// Plays its animation (walking or standing as it moves) and turns its head toward its target.
pub(super) fn animate(w: &mut World, _t: &AirScreamerTables, who: usize) {
    walk_or_stand(w, who);
    let delta_time = w.clock.delta_time;
    play(w, who, delta_time);
    turn_head(w, who);
}

/// Its first speed function (4096ths of a keyframe a second), for its blends and take-offs: standing idle 30, blending
/// into hovering 24, into gliding 40, into taking off to glide 72 and then playing it 40, into gliding to hover 72 and
/// then playing it 18; in the café's cutscene wait (control state 1) 15, 30, 60, 30, 30, 30, 20. Others 10.
pub(super) fn blend_speed(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    let cutscene = c.control_state == states::AWAIT_CUTSCENE;
    let pick = |usual: i32, in_cutscene: i32| (if cutscene { in_cutscene } else { usual }) << 12;
    match c.anim.status as i32 {
        s if s == anim(anims::STAND_IDLE, true) => pick(30, 15),
        s if s == anim(anims::HOVER, false) => pick(24, 30),
        s if s == anim(anims::GLIDE, false) => pick(40, 60),
        s if s == anim(anims::STAND_TO_GLIDE, false) => pick(72, 30),
        s if s == anim(anims::STAND_TO_GLIDE, true) => pick(40, 30),
        s if s == anim(anims::GLIDE_TO_HOVER, false) => pick(72, 30),
        s if s == anim(anims::GLIDE_TO_HOVER, true) => pick(18, 20),
        _ => 10 << 12,
    }
}

/// Its second speed function (4096ths of a keyframe a second), its moving speed. Stunned: none on keyframe 96 with no
/// health left, else 5. Starting or ending a bite, standing idle or walking: by its speed (x 0.01) or its turn
/// (x 0.044), whichever is larger, at least 20 (none when both are 0). Hovering: 24; gliding: 40 (in the cutscene wait:
/// 20 less twice its fall speed; 20 plus 1.5 times how far its speed is from 4, less 1.5 times its fall speed).
/// Biting while hovering injured, stunned out of hovering or gliding, gliding down to walk: so it reaches the end
/// keyframe (171, 189, 215 or 333) as its fall brings it to the ground (20 on or under it), from 0.3 to 30. Others 10.
pub(super) fn anim_speed(w: &mut World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    let status = c.anim.status as i32;
    let cutscene = c.control_state == states::AWAIT_CUTSCENE;
    match status {
        s if s == anim(anims::STUN, true) => {
            if c.anim.keyframe == 96 && c.health < 1 {
                0
            } else {
                5 << 12
            }
        }
        s if s == anim(anims::STAND_BITE_START, true)
            || s == anim(anims::STAND_BITE_END, true)
            || s == anim(anims::STAND_IDLE, true)
            || s == anim(anims::WALK, true) =>
        {
            let speed = c.move_speed.wrapping_mul(40);
            let turn = (c.air().turn_speed[1] as i32).wrapping_mul(180);
            if speed | turn == 0 {
                return 0;
            }
            let (speed_size, turn_size) = (speed.wrapping_abs() as u32, turn.wrapping_abs() as u32);
            let least = 20 << 12;
            if turn_size < speed_size {
                if speed_size < least as u32 { least } else { speed }
            } else if turn_size < least as u32 {
                least
            } else {
                turn
            }
        }
        s if s == anim(anims::HOVER, true) => {
            if !cutscene {
                return 24 << 12;
            }
            mul(c.fall_speed, -2 * 4096).wrapping_add(20 << 12)
        }
        s if s == anim(anims::GLIDE, true) => {
            if !cutscene {
                return 40 << 12;
            }
            let off = c.move_speed.wrapping_sub(4 * 4096);
            (20_i32 << 12).wrapping_add(mul(off.wrapping_abs(), 6144)).wrapping_add(mul(c.fall_speed, -6144))
        }
        s if s == anim(anims::HOVER_INJURED_BITE, true)
            || s == anim(anims::HOVER_TO_STUN, true)
            || s == anim(anims::GLIDE_TO_STUN, true)
            || s == anim(anims::GLIDE_TO_WALK, true) =>
        {
            let (fall, time, [x, y, z]) = (c.fall_speed, c.anim.time, c.position);
            let below = ground_height(w, x, z).wrapping_sub(y);
            let mut speed = 20 << 12;
            if below > 0 {
                let end: i32 = if status == anim(anims::GLIDE_TO_WALK, true) {
                    333
                } else if status == anim(anims::HOVER_TO_STUN, true) {
                    189
                } else if status == anim(anims::GLIDE_TO_STUN, true) {
                    215
                } else {
                    171
                } << 12;
                speed = mul(fall, div(end.wrapping_sub(time).wrapping_shl(12), below));
            }
            speed.clamp(1228, 30 << 12)
        }
        _ => 10 << 12,
    }
}

/// Turns its head toward its target while its animation moves on: the neck (bone 10) by 0.3 of its head's turn about
/// the vertical, then bone 9 by half of it and bones 1 and 2 by 0.2 each (bone 2 the other way round), about a slanted
/// axis; each bone's own turn times that.
fn turn_head(w: &mut World, who: usize) {
    let c = &w.chars.list[who];
    if !c.anim.unlocked {
        return;
    }
    let angle = c.air().head_turn as i32;
    let kind = c.kind;
    let share = |part: i32| ((angle as i64 * part as i64) >> 12) as i32;
    let neck = share(1228) as i16 as i32;
    let mut m = maths::rotation(&w.data, [0, neck, 0], Order::Xyz);
    let data = std::sync::Arc::clone(&w.data);
    let Some(model) = w.chars.models.kind_mut(kind) else { return };
    let mut turn = |bone: usize, m: &Matrix| {
        if let Some(b) = model.bones.list.get_mut(bone) {
            b.local.rotation = maths::mul(&b.local.rotation, m);
        }
    };
    turn(10, &m);
    bend(&data, &mut m, share(2048), false);
    turn(9, &m);
    bend(&data, &mut m, share(819), false);
    turn(1, &m);
    bend(&data, &mut m, share(819), true);
    turn(2, &m);
}

/// `m` set to a turn by `angle` about a slanted axis (the sine's part split over two axes, 1/√2 each; `flip`: the
/// other way round), each element held to 16 bits.
fn bend(data: &crate::GameData, m: &mut Matrix, angle: i32, flip: bool) {
    let cos = maths::cos(data, angle);
    let sin = maths::sin(data, angle);
    let half = |v: i32| ((v as i64 * 2048) >> 12) as i16 as i32;
    let blend = ((sin as i64 * 2896) >> 12) as i16 as i32;
    let (a, b) = if flip { ((blend as i16).wrapping_neg() as i32, blend) } else { (blend, (blend as i16).wrapping_neg() as i32) };
    m[0][0] = cos as i16 as i32;
    m[1][0] = a;
    m[0][2] = a;
    m[2][0] = b;
    m[0][1] = b;
    let diagonal = half(cos.wrapping_add(4096));
    m[2][2] = diagonal;
    m[1][1] = diagonal;
    let across = half(4096_i32.wrapping_sub(cos));
    m[2][1] = across;
    m[1][2] = across;
}

/// The points `list` (each on the first point's bone) carried through that bone's world system into world places, into
/// the work area's points from `into` on. Nothing when its model's bones are not there.
fn place_points(w: &mut World, who: usize, list: &[BonePoint], into: usize) {
    let Some(first) = list.first() else { return };
    let kind = w.chars.list[who].kind;
    let Some(model) = w.chars.models.kind_mut(kind) else { return };
    let Ok(bone) = usize::try_from(first.bone) else { return };
    if bone >= model.bones.list.len() {
        return;
    }
    let system = model.bones.world(bone);
    let points = &mut w.chars.air_screamers.points;
    if points.len() < into + list.len() {
        points.resize(into + list.len(), [0; 3]);
    }
    for (i, p) in list.iter().enumerate() {
        points[into + i] = system.apply([p.x as i32, p.y as i32, p.z as i32]).map(|v| v << 4);
    }
}

/// The points of list `i` of its tables (none past them).
fn list(t: &AirScreamerTables, i: usize) -> &[BonePoint] {
    t.bone_points.get(i).map_or(&[], |l| l.points.as_slice())
}

/// Its attack on Harry. With Harry free (not frozen, no one holding him) and it in none of the strikes (states 12, 25,
/// 40 and the café's 49), no attack. Else while it bites (standing: attack 40, hovering: 41) or scratches gliding (42),
/// the attack comes from its jaws (or between its claws) toward the points past them; a hit sets `BITE_HIT` or
/// `SCRATCH_HIT`.
pub(super) fn update_attack(w: &mut World, t: &AirScreamerTables, who: usize) {
    let c = &w.chars.list[who];
    let (status, state) = (c.anim.status as i32, c.control_state);
    let h = &w.harry;
    let harry_free = !h.frozen && h.holders[0] == -1 && h.holders[1] == -1;
    if harry_free && !matches!(state, states::STAND_BITE | states::HOVER_BITE | states::GLIDE_SCRATCH | states::CAFE_BITE) {
        w.chars.list[who].attack.phase = combat::NO_ATTACK;
        return;
    }
    let (kind, flag) = if status == anim(anims::HOVER_BITE, true) || status == anim(anims::STAND_BITE, true) {
        place_points(w, who, &list(t, 1)[..list(t, 1).len().min(2)], 0);
        (if status == anim(anims::STAND_BITE, true) { 40 } else { 41 }, BITE_HIT)
    } else if status == anim(anims::GLIDE_SCRATCH, true) {
        place_points(w, who, &list(t, 2)[..list(t, 2).len().min(2)], 0);
        place_points(w, who, &list(t, 3)[..list(t, 3).len().min(2)], 2);
        let points = &mut w.chars.air_screamers.points;
        if points.len() >= 4 {
            // Between the claws: each point halfway between the two claws' (toward zero).
            for (to, from) in [(0, 2), (1, 3)] {
                let other = points[from];
                for (a, b) in points[to].iter_mut().zip(other) {
                    *a = a.wrapping_add(b) / 2;
                }
            }
        }
        (42, SCRATCH_HIT)
    } else {
        return;
    };
    let points = &w.chars.air_screamers.points;
    let (from, toward) = (points.first().copied().unwrap_or_default(), points.get(1).copied().unwrap_or_default());
    let angles = angles_to(from, toward);
    let Some(table) = anim_table(w) else { return };
    // The attack set up as the game does before its check: started once (when none is under way), from its jaws or
    // claws along the angles, every frame; then the plain check, as the game's Air Screamer alone does (not the
    // attack's start, which waits for play): its bite is checked in a pause, a message or an event as well.
    let a = &mut w.chars.list[who].attack;
    if a.phase == combat::NO_ATTACK {
        a.kind = kind as u8;
        a.phase = combat::STARTED;
    }
    a.position = from;
    a.heading = angles as i16;
    a.tilt = (angles >> 16) as i16;
    // (the attack's start gave it a hundred shots; a bite never reads them: kept so nothing else of its state moves)
    a.shots_left = 100;
    combat::check_character_attack(w, who, table);
    if w.chars.list[who].attack.hits != 0 {
        w.chars.list[who].air_mut().flags |= flag;
    }
}

/// Fits its collision shape to its body: with a posture, its body's points placed on its bones (a run of points on one
/// bone at a time) give the box (its middle at the points' middle height, a quarter taller than they reach each way)
/// and the outer radius (half the farthest point's distance on the ground plane); the posture gives the box's bottom
/// and the cylinder's radius, and it collides as an NPC. Without, a flat shape that collides with nothing. The large
/// variant's bottom and outer radius an eighth larger, the small's an eighth smaller; the shapes sit on it.
pub(super) fn fit_shape(w: &mut World, t: &AirScreamerTables, who: usize) {
    let posture = posture(w, who);
    let rest = |p: i32| usize::try_from(p).ok().and_then(|p| t.resting_shapes.get(p)).copied().unwrap_or_default();
    if posture != 0 {
        let body = list(t, 4);
        let mut first = 0;
        for next in 1..=body.len() {
            if next == body.len() || body[next].bone != body[first].bone {
                place_points(w, who, &body[first..next], first);
                first = next;
            }
        }
        let [x, y, z] = w.chars.list[who].position;
        let (mut farthest, mut lowest, mut highest) = (0, i32::MIN, i32::MAX);
        for point in w.chars.air_screamers.points.iter().take(body.len()).rev() {
            let dy = point[1].wrapping_sub(y);
            let reach = square(point[0].wrapping_sub(x)).wrapping_add(square(point[2].wrapping_sub(z)));
            farthest = farthest.max(reach);
            lowest = lowest.max(dy);
            highest = highest.min(dy);
        }
        let middle = lowest.wrapping_add(highest) / 2;
        lowest = lowest.wrapping_add(lowest.wrapping_sub(middle) >> 2);
        highest = highest.wrapping_add(highest.wrapping_sub(middle) >> 2);
        let shape = rest(posture);
        let s = &mut w.chars.list[who].shape;
        s.outer_radius = (root(farthest) >> 1) as i16;
        s.eyes = middle as i16;
        s.height = lowest as i16;
        s.top = highest as i16;
        s.state = STATE_NPC;
        s.bottom = shape.bottom;
        s.radius = shape.radius;
    } else {
        let shape = rest(0);
        let s = &mut w.chars.list[who].shape;
        s.radius = shape.radius;
        s.outer_radius = 0;
        s.height = 0;
        s.top = 0;
        s.eyes = 0;
        s.bottom = shape.bottom;
        s.state = STATE_IGNORE;
    }
    let c = &mut w.chars.list[who];
    let (variant, flags) = (c.air().variant, c.air().flags);
    let s = &mut c.shape;
    let mut resize = |factor: i32| {
        s.bottom = mul(s.bottom as i32, factor) as i16;
        s.outer_radius = mul(s.outer_radius as i32, factor) as i16;
    };
    if variant == LARGE {
        resize(4608);
    }
    if flags & SMALL != 0 {
        resize(3584);
    }
    s.box_x = 0;
    s.box_z = 0;
    s.cylinder_x = 0;
    s.cylinder_z = 0;
}
