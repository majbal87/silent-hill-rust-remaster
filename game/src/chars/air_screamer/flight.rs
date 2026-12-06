// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! How an Air Screamer moves: what the control states aim its six channels at (from the moves in its tables), the
//! speeds the channels give each frame, its move and its push against the map (walls, ground, ceiling), the bump of a
//! hard landing, the slide off an edge, its collision shape as it moves.
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:1544-1743 (the aims), :1744-2233 (the move), :2643-2665 (the
//! moving shape) (Version 2).
//!
//! Fixed numbers, who decided them (the game's own, all): the turn's and the head's dead zone of half a degree; the head
//! within 60 degrees, turning at 90 degrees a second, 1.5 a second faster each second; the pitch at -0.02 of the fall,
//! the roll at 0.15 of the turn, each within 45 degrees, at 120 degrees a second, 1.3333 faster each second; a push 3
//! times the hit's, dying away 6 a second; a bump's damage past 5, its bounce past 6, 0.8 of it pushed; nearly still
//! under 0.7 a second; the slide off an edge an eighth of a metre round, 0.5 a second; it stays sideways falling onto
//! ground more than 0.5 below; the moving cylinder 0.4 wide pushed ahead; the move scaled down by 1/16 to compare.

use super::route::flying_height;
use super::{
    ALMOST_STILL, CLIMB, Channel, FORWARD, HEAD, HELD_IN_PLACE, MET_GROUND, PITCH, ROLL, STOPPED, TURN, anims, div,
    ground_height, heading_to, mul, posture, root, square,
};
use crate::World;
use crate::chars::enemy::{anim, this_frame};
use crate::chars::with_space;
use crate::maths::{self, distance_xz, wrap};
use crate::physics::STATE_IGNORE;
use crate::records::maps::{AirScreamerTables, ScreamerMove};

/// Move `row` of its tables (none past them).
pub(super) fn mv(t: &AirScreamerTables, row: usize) -> ScreamerMove {
    t.moves.get(row).copied().unwrap_or_default()
}

/// The work area's channel `i`.
pub(super) fn channel(w: &mut World, i: usize) -> &mut Channel {
    &mut w.chars.air_screamers.channels[i]
}

impl Channel {
    /// Aimed at `target` speed, `rate` a second.
    pub(super) fn aim(&mut self, target: i32, rate: i32) {
        self.target = target;
        self.rate = rate;
    }

    /// The same, braking within `distance`.
    pub(super) fn aim_within(&mut self, target: i32, rate: i32, distance: i32) {
        self.aim(target, rate);
        self.distance = distance;
        self.brake = 1;
    }

    /// Aimed at move `m`.
    pub(super) fn aim_move(&mut self, m: ScreamerMove) {
        self.aim(m.target, m.rate);
    }
}

// ---- What the states aim the channels at ------------------------------------------------------------------------------

/// The way to `to`: the distance on the ground plane, the angle off its heading and the climb (down positive) to the
/// height to fly at (`flying_height`).
fn bearing(w: &mut World, who: usize, to: [i32; 3]) -> (i32, i32, i32) {
    let c = &w.chars.list[who];
    let distance = distance_xz(c.position, to);
    let angle = wrap(heading_to(c.position, to).wrapping_sub(c.rotation[1] as i32));
    let height = flying_height(w, who, to[1], distance);
    (distance, angle, height.wrapping_sub(w.chars.list[who].position[1]))
}

/// The climb channel aimed at `climb` (down positive): taking off from standing, move 17; hovering constantly, move 18;
/// else, braking within `climb`, move 14 down (more than 0.05), 16 up (more than 0.05) or 15.
fn aim_climb(w: &mut World, t: &AirScreamerTables, who: usize, climb: i32) {
    let status = w.chars.list[who].anim.status as i32;
    let ch = channel(w, CLIMB);
    if status == anim(anims::STAND_TO_HOVER, true) {
        ch.aim_move(mv(t, 17));
    } else if status < anim(anims::STAND_TO_HOVER, true)
        || status >= anim(anims::ANIM_28, false)
        || status < anim(anims::HOVER_CONSTANT, false)
    {
        let row = if climb > 204 {
            14
        } else if climb >= -204 {
            15
        } else {
            16
        };
        let m = mv(t, row);
        ch.aim_within(m.target, m.rate, climb);
    } else {
        ch.aim_move(mv(t, 18));
    }
}

/// The turn channel aimed at turning by `angle` at `speed`, `rate` a second (both the other way for a left turn, none
/// within half a degree), braking within it.
pub(super) fn aim_turn(w: &mut World, angle: i32, speed: i32, rate: i32) {
    let (speed, rate) = if angle > 5 {
        (speed, rate)
    } else if angle < -5 {
        (speed.wrapping_neg(), rate.wrapping_neg())
    } else {
        (0, 0)
    };
    channel(w, TURN).aim_within(speed, rate, angle);
}

/// The turn channel aimed at turning by `angle` with move `row`.
pub(super) fn aim_turn_move(w: &mut World, t: &AirScreamerTables, angle: i32, row: usize) {
    let m = mv(t, row);
    aim_turn(w, angle, m.target, m.rate);
}

/// Its moves when struck down (dying, stunned out of postures other than 3): forward with move 2, the climb with move
/// 11, the turn slowing to none with move 30, its head straight.
pub(super) fn moves_when_down(w: &mut World, t: &AirScreamerTables, who: usize) {
    channel(w, TURN).target = 0;
    channel(w, FORWARD).aim_move(mv(t, 2));
    channel(w, CLIMB).aim_move(mv(t, 11));
    channel(w, TURN).rate = mv(t, 30).rate;
    aim_head(w, who, 0);
}

/// Flies to its waypoint: forward with move 5 when it is farther than its radius and 0.05 and within 45 degrees ahead,
/// else with move 7, braking within it; climbing to the height to fly at; turning toward it with move 33 (35 with move
/// 7); its head half that way.
pub(super) fn fly_to_waypoint(w: &mut World, t: &AirScreamerTables, who: usize) {
    let waypoint = w.chars.list[who].air().waypoint;
    let (distance, angle, climb) = bearing(w, who, waypoint);
    let radius = w.chars.list[who].shape.radius as i32;
    let ahead = (angle.wrapping_add(512) as u32) < 1024;
    let (forward, turn) = if distance > radius.wrapping_add(204) && ahead { (5, 33) } else { (7, 35) };
    let m = mv(t, forward);
    channel(w, FORWARD).aim_within(m.target, m.rate, distance);
    aim_climb(w, t, who, climb);
    aim_turn_move(w, t, angle, turn);
    aim_head(w, who, angle / 2);
}

/// Hovers toward its target: forward with move 7 braking at once, climbing to the height to fly at, turning toward it
/// with move 35, its head half that way.
pub(super) fn hover_toward_target(w: &mut World, t: &AirScreamerTables, who: usize) {
    let target = w.chars.list[who].air().target;
    let (_, angle, climb) = bearing(w, who, target);
    let m = mv(t, 7);
    channel(w, FORWARD).aim_within(m.target, m.rate, 0);
    aim_climb(w, t, who, climb);
    aim_turn_move(w, t, angle, 35);
    aim_head(w, who, angle / 2);
}

/// Glides toward its target: forward with move 6, climbing to the height to fly at, turning toward it with move 34, its
/// head half that way.
pub(super) fn glide_toward_target(w: &mut World, t: &AirScreamerTables, who: usize) {
    let target = w.chars.list[who].air().target;
    let (_, angle, climb) = bearing(w, who, target);
    channel(w, FORWARD).aim_move(mv(t, 6));
    aim_climb(w, t, who, climb);
    aim_turn_move(w, t, angle, 34);
    aim_head(w, who, angle / 2);
}

/// The angle from its heading to its target.
pub(super) fn to_target_angle(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    wrap(heading_to(c.position, c.air().target).wrapping_sub(c.rotation[1] as i32))
}

/// Turns toward its target on the spot: forward with move 7 and the climb with move 15, both braking at once; turning
/// at half move 35's speed; its head half that way.
pub(super) fn turn_to_target(w: &mut World, t: &AirScreamerTables, who: usize) {
    let angle = to_target_angle(w, who);
    let (m7, m15, m35) = (mv(t, 7), mv(t, 15), mv(t, 35));
    channel(w, FORWARD).aim_within(m7.target, m7.rate, 0);
    channel(w, CLIMB).aim_within(m15.target, m15.rate, 0);
    aim_turn(w, angle, m35.target / 2, m35.rate);
    aim_head(w, who, angle / 2);
}

/// Hovers, glancing at its target: forward with move 7, the climb with move 20, the turn slowing to none with move 35,
/// its head a quarter of the way toward the target.
pub(super) fn glance_at_target(w: &mut World, t: &AirScreamerTables, who: usize) {
    let angle = to_target_angle(w, who);
    hover_still_with(w, t, 20);
    aim_head(w, who, angle / 4);
}

/// Hovers in place: forward with move 7, the climb with move 19, the turn slowing to none with move 35, its head
/// straight.
pub(super) fn hover_still(w: &mut World, t: &AirScreamerTables, who: usize) {
    hover_still_with(w, t, 19);
    aim_head(w, who, 0);
}

/// Forward with move 7, the climb with move `climb`, the turn slowing to none with move 35.
fn hover_still_with(w: &mut World, t: &AirScreamerTables, climb: usize) {
    channel(w, FORWARD).aim_move(mv(t, 7));
    channel(w, CLIMB).aim_move(mv(t, climb));
    let turn = channel(w, TURN);
    turn.target = 0;
    turn.rate = mv(t, 35).rate;
}

/// Its head's turn aimed at `angle` (within 60 degrees either side; none within half a degree): 90 degrees a second,
/// 1.5 a second faster each second, braking within it.
pub(super) fn aim_head(w: &mut World, who: usize, angle: i32) {
    let angle = angle.clamp(-682, 682);
    let delta = angle.wrapping_sub(w.chars.list[who].air().head_turn as i32);
    let delta = if delta > 5 {
        delta - 5
    } else if delta >= -5 {
        0
    } else {
        delta + 5
    };
    let speed = match delta.signum() {
        1 => 1024,
        -1 => -1024,
        _ => 0,
    };
    channel(w, HEAD).aim_within(speed, 6144, delta);
}

// ---- Its move -----------------------------------------------------------------------------------------------------------

/// Moves it and its push (with a posture, unless an edge slide held it in place this frame), keeping its head under the
/// ceiling, then places the model.
pub(super) fn move_and_place(w: &mut World, t: &AirScreamerTables, who: usize) {
    if posture(w, who) != 0 && w.chars.air_screamers.flags & HELD_IN_PLACE == 0 {
        move_body(w, t, who);
        be_pushed(w, t, who);
        stay_under_ceiling(w, who);
    }
    super::body::place_model(w, t, who);
}

/// Its move: the speeds from the channels (`update_speeds`), then along its heading at its speed and falling at its fall
/// speed over the frame, against the walls (`hit_walls`) and onto the ground (`apply_move`, keeping the work area's
/// velocity); nearly still in posture 3 under 0.7 a second on the ground plane; its fall speed what the move kept; a
/// bump on a wall or the ground (`bump`).
fn move_body(w: &mut World, t: &AirScreamerTables, who: usize) {
    update_speeds(w, who);
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    let heading = c.rotation[1];
    c.heading = heading;
    let (speed, fall) = (c.move_speed, c.fall_speed);
    let mut velocity = [mul(speed, maths::sin(&w.data, heading as i32)), fall, mul(speed, maths::cos(&w.data, heading as i32))];
    let step = velocity.map(|v| this_frame(delta_time, v));
    let (blocked, offset) = hit_walls(w, t, who, step);
    let mut kept = w.chars.air_screamers.velocity;
    let hit = apply_move(w, who, offset, &mut velocity, blocked, &mut kept);
    w.chars.air_screamers.velocity = kept;
    let still = posture(w, who) == 3 && square(kept[0]).wrapping_add(square(kept[2])) < 2007;
    let c = &mut w.chars.list[who];
    let a = c.air_mut();
    a.flags &= !ALMOST_STILL;
    if still {
        a.flags |= ALMOST_STILL;
    }
    c.fall_speed = kept[1];
    let bounce = bump(w, who, step, hit);
    w.chars.air_screamers.bounce = bounce;
}

/// Its push: the frame's hits' push (three times, then cleared) added to the push it carries; nothing left, the push is
/// cleared (heading where it faces). Else it moves by it over the frame against the walls and onto the ground, bumping,
/// and carries it on 6 a second weaker.
fn be_pushed(w: &mut World, t: &AirScreamerTables, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    let [hit_x, hit_y, hit_z] = c.push.map(|p| mul(p, 3 * 4096));
    c.push = [0; 3];
    let strength = root(square(hit_x).wrapping_add(square(hit_y)).wrapping_add(square(hit_z)));
    let a = *c.air();
    let (carried, pitch, mut heading) = (a.push_speed, a.push_pitch as i32, a.push_heading as i32);
    let (mut x, mut y, mut z) = (0, 0, 0);
    if carried != 0 {
        y = mul(carried, maths::sin(&w.data, pitch));
        let mut flat = mul(carried, maths::cos(&w.data, pitch));
        if flat < 0 {
            flat = flat.wrapping_neg();
            heading ^= 0x800;
        }
        x = mul(flat, maths::sin(&w.data, heading));
        z = mul(flat, maths::cos(&w.data, heading));
    }
    if strength > 0 {
        x = x.wrapping_add(hit_x);
        y = y.wrapping_add(hit_y);
        z = z.wrapping_add(hit_z);
    }
    if x | y | z == 0 {
        let c = &mut w.chars.list[who];
        let facing = c.rotation[1];
        let a = c.air_mut();
        a.push_speed = 0;
        a.push_pitch = 0;
        a.push_heading = facing;
        return;
    }
    let mut velocity = [x, y, z];
    let step = velocity.map(|v| this_frame(delta_time, v));
    let (blocked, offset) = hit_walls(w, t, who, step);
    let mut kept = w.chars.air_screamers.push_velocity;
    let hit = apply_move(w, who, offset, &mut velocity, blocked, &mut kept);
    w.chars.air_screamers.push_velocity = kept;
    let bounce = bump(w, who, step, hit);
    w.chars.air_screamers.push_bounce = bounce;
    let heading = maths::atan2(x, z);
    let flat = square(x).wrapping_add(square(z));
    let whole = flat.wrapping_add(square(y));
    let (flat, whole) = (root(flat), root(whole));
    let pitch = maths::atan2(y, flat);
    let fade = this_frame(delta_time, 6 * 4096) as u32;
    let speed = if (whole as u32) < fade { 0 } else { (whole as u32).wrapping_sub(fade) as i32 };
    let a = w.chars.list[who].air_mut();
    a.push_speed = speed;
    a.push_pitch = pitch as i16;
    a.push_heading = heading as i16;
}

/// Its speeds from the movement channels: the work area's low flags (0, 1, 3, 5) cleared; its speed, fall speed and turn
/// speed each toward its channel's target (braking within the distance when the channel says, the forward and climb
/// channels then clearing it), its heading turned by the frame's turn; its pitch and roll channels aimed (`tilt`), then
/// its pitch, roll and head turn speeds braking within their channels' distances, each turning it by the frame's share.
fn update_speeds(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    w.chars.air_screamers.flags &= !0x2B;
    let next = |ch: &mut Channel, speed: i32, once: bool| {
        if ch.brake != 0 {
            if once {
                ch.brake = 0;
            }
            brake(delta_time, speed, ch.rate, ch.target, ch.distance)
        } else {
            approach(delta_time, speed, ch.rate, ch.target)
        }
    };
    let turned = |angle: i16, speed: i32| (angle as i32).wrapping_add(this_frame(delta_time, speed)) as i16;
    let super::super::Chars { list, air_screamers: k, .. } = &mut w.chars;
    let c = &mut list[who];
    c.move_speed = next(&mut k.channels[FORWARD], c.move_speed, true);
    c.fall_speed = next(&mut k.channels[CLIMB], c.fall_speed, true);
    let turn = next(&mut k.channels[TURN], c.air().turn_speed[1] as i32, false);
    c.air_mut().turn_speed[1] = turn as i16;
    c.rotation[1] = turned(c.rotation[1], turn);
    let (fall, turn) = (c.fall_speed, c.air().turn_speed[1] as i32);
    if posture(w, who) == 3 {
        tilt(w, who, fall, turn);
    } else {
        tilt(w, who, 0, 0);
    }
    let super::super::Chars { list, air_screamers: k, .. } = &mut w.chars;
    let c = &mut list[who];
    let braked = |ch: &Channel, speed: i32| brake(delta_time, speed, ch.rate, ch.target, ch.distance);
    let pitch = braked(&k.channels[PITCH], c.air().turn_speed[0] as i32);
    c.air_mut().turn_speed[0] = pitch as i16;
    c.rotation[0] = turned(c.rotation[0], pitch);
    let roll = braked(&k.channels[ROLL], c.air().turn_speed[2] as i32);
    c.air_mut().turn_speed[2] = roll as i16;
    c.rotation[2] = turned(c.rotation[2], roll);
    let head = braked(&k.channels[HEAD], c.air().head_turn_speed as i32);
    let a = c.air_mut();
    a.head_turn_speed = head as i16;
    a.head_turn = turned(a.head_turn, head);
}

/// `speed` toward `target` by `rate` a second over the frame (`rate` taken toward the target), stopping there.
pub(super) fn approach(delta_time: i32, speed: i32, rate: i32, target: i32) -> i32 {
    let gap = target.wrapping_sub(speed);
    if rate == 0 || gap == 0 {
        return speed;
    }
    let rate = if (rate > 0) != (gap > 0) { rate.wrapping_neg() } else { rate };
    if rate > 0 {
        if gap > 0 {
            return speed.wrapping_add(this_frame(delta_time, rate)).min(target);
        }
    } else if gap < 0 {
        return speed.wrapping_add(this_frame(delta_time, rate)).max(target);
    }
    speed
}

/// `approach`, the target speed cut to what lets it stop within `distance` at `rate` (at least 1 either way).
pub(super) fn brake(delta_time: i32, speed: i32, rate: i32, target: i32, distance: i32) -> i32 {
    let (mut rate, mut target) = (rate, target);
    if rate == 0 {
        return speed;
    }
    if target != 0 {
        if rate < 0 {
            rate = rate.wrapping_neg();
        }
        let stopping = div(square(target).wrapping_shl(12), rate.wrapping_mul(2));
        let distance = if distance <= 0 { distance.wrapping_neg() } else { distance };
        if distance < stopping {
            let mut fastest = root(mul(distance, rate.wrapping_mul(2)));
            if fastest == 0 {
                fastest = 1;
            }
            if target > 0 {
                if fastest < target {
                    target = fastest;
                }
            } else if target < fastest.wrapping_neg() {
                target = fastest.wrapping_neg();
            }
        }
    }
    approach(delta_time, speed, rate, target)
}

/// Its pitch and roll channels aimed: the pitch at -0.02 of `fall` (a fall speed), the roll at 0.15 of `turn` (a turn
/// speed), each within 45 degrees either side.
fn tilt(w: &mut World, who: usize, fall: i32, turn: i32) {
    let pitch = mul(fall, -81).clamp(-512, 512);
    let roll = mul(turn, 614).clamp(-512, 512);
    let c = &w.chars.list[who];
    let (pitch_by, roll_by) = (pitch.wrapping_sub(c.rotation[0] as i32), roll.wrapping_sub(c.rotation[2] as i32));
    aim_tilt(w, pitch_by, PITCH);
    aim_tilt(w, roll_by, ROLL);
}

/// Channel `i` aimed at turning by `angle` (none within half a degree) at 120 degrees a second, 1.3333 a second faster
/// each second, braking within it.
fn aim_tilt(w: &mut World, angle: i32, i: usize) {
    let angle = if angle > 5 {
        angle - 5
    } else if angle < -5 {
        angle + 5
    } else {
        0
    };
    let speed = match angle.signum() {
        1 => 1365,
        -1 => -1365,
        _ => 0,
    };
    channel(w, i).aim_within(speed, 5461, angle);
}

/// Its move `step` against the walls, with its moving shape (`set_move_shape`) for the call: the move allowed. Not in
/// posture 4, falling toward ground more than 0.5 above it, it does not move sideways; in posture 4, toward ground above
/// it. Blocked (1) when the collision says so or the move allowed differs from `step` by 1/16 or more on the ground
/// plane, else 0.
fn hit_walls(w: &mut World, t: &AirScreamerTables, who: usize, step: [i32; 3]) -> (i32, [i32; 3]) {
    let saved = w.chars.list[who].shape.clone();
    let c = &w.chars.list[who];
    let (speed, heading) = (c.move_speed, c.heading as i32);
    set_move_shape(w, t, who, speed, heading);
    let (mut blocked, result) = with_space(w, |physics, space, _| physics.collide_character(space, who, step));
    let mut offset = result.offset;
    let [x, y, z] = w.chars.list[who].position;
    let ground = ground_height(w, x.wrapping_add(offset[0]), z.wrapping_add(offset[2]));
    let stay = if posture(w, who) != 4 { step[1] > 0 && ground < y.wrapping_sub(2048) } else { ground < y };
    if stay {
        offset[0] = 0;
        offset[2] = 0;
    }
    if step[0] >> 4 != offset[0] >> 4 || step[2] >> 4 != offset[2] >> 4 {
        blocked = 1;
    }
    w.chars.list[who].shape = saved;
    (blocked, offset)
}

/// Makes its move: along `offset` (the move allowed) on the ground plane. Not `blocked`: `kept` gets `velocity`'s ground
/// part and `velocity` none of it; blocked (`STOPPED`): `kept` gets the velocity the move came to and `velocity` what it
/// lost. Then down `offset`'s fall onto the ground under it (the work area's `ground_below`): a shape colliding with
/// nothing keeps no fall; on the ground and not rising, it stays there; else falling, landing there (`MET_GROUND`, then
/// the result is 1) `velocity` gets the fall lost, else `kept` gets the fall. `blocked`, or 1 on landing.
fn apply_move(w: &mut World, who: usize, offset: [i32; 3], velocity: &mut [i32; 3], blocked: i32, kept: &mut [i32; 3]) -> i32 {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    let mut flags = c.air().flags;
    let (dx, dz) = (offset[0], offset[2]);
    let mut result = blocked;
    c.position[0] = c.position[0].wrapping_add(dx);
    c.position[2] = c.position[2].wrapping_add(dz);
    let (lost_x, lost_z);
    if result == 0 {
        flags &= !STOPPED;
        (lost_x, lost_z) = (0, 0);
        kept[0] = velocity[0];
        kept[2] = velocity[2];
    } else {
        flags |= STOPPED;
        let rate = div(4096 * 4096, delta_time);
        let (kept_x, kept_z) = if dx | dz == 0 { (0, 0) } else { (mul(dx, rate), mul(dz, rate)) };
        kept[0] = kept_x;
        kept[2] = kept_z;
        lost_x = kept_x.wrapping_sub(velocity[0]);
        lost_z = kept_z.wrapping_sub(velocity[2]);
    }
    velocity[0] = lost_x;
    velocity[2] = lost_z;
    let [x, mut y, z] = c.position;
    let (fall, dy) = (velocity[1], offset[1]);
    let ignored = c.shape.state == STATE_IGNORE;
    let ground = ground_height(w, x, z);
    w.chars.air_screamers.ground_below = ground;
    let (kept_y, lost_y);
    if ignored {
        (kept_y, lost_y) = (0, 0);
    } else if y >= ground && dy >= 0 {
        flags &= !MET_GROUND;
        y = ground;
        (kept_y, lost_y) = (0, 0);
    } else {
        y = y.wrapping_add(dy);
        if y >= ground {
            flags |= MET_GROUND;
            result = 1;
            (kept_y, lost_y) = (0, fall.wrapping_neg());
            y = ground;
        } else {
            flags &= !MET_GROUND;
            (kept_y, lost_y) = (fall, 0);
        }
    }
    let c = &mut w.chars.list[who];
    c.position[1] = y;
    kept[1] = kept_y;
    velocity[1] = lost_y;
    c.air_mut().flags = flags;
    result
}

/// A move `step` (4096ths of a metre for the frame) that `hit` a wall or the ground: it takes the move's length past 5
/// as damage, and its length past 6 (as a share of it) scales the move; that, 0.8 of it, adds to its push. The scaled
/// move (none without a hit): how it bounced.
fn bump(w: &mut World, who: usize, step: [i32; 3], hit: i32) -> [i32; 3] {
    if hit == 0 {
        return [0; 3];
    }
    let [mut x, mut y, mut z] = step;
    let length = root(square(x).wrapping_add(square(y)).wrapping_add(square(z)));
    let c = &mut w.chars.list[who];
    c.damage = c.damage.wrapping_add(maths::toward_zero(length, 5 * 4096));
    let mut scale = length;
    if length != 0 {
        scale = div(maths::toward_zero(length, 6 * 4096).wrapping_shl(12), length);
    }
    x = mul(x, scale);
    y = mul(y, scale);
    z = mul(z, scale);
    if x | y | z != 0 {
        c.push[0] = c.push[0].wrapping_add(mul(x, 3276));
        c.push[1] = c.push[1].wrapping_add(mul(y, 3276));
        c.push[2] = c.push[2].wrapping_add(mul(z, 3276));
    }
    [x, y, z]
}

/// Slides it off an edge: standing quite still on the ground (no speed, fall, turn, head turn or push), when the ground
/// an eighth of a metre round it (8 ways) lies more than 1/32 below where it stands, it slides toward a random one of
/// the lowest (the work area's held-in-place flag set: it does not move otherwise this frame), 0.5 a second along and
/// down, with no radius, against the walls, landing on the ground there; false. True when there is no lower ground;
/// false when it is not still.
pub(super) fn slide_off_edge(w: &mut World, who: usize) -> bool {
    let c = &w.chars.list[who];
    let [mut x, mut y, mut z] = c.position;
    let (speed, fall, a) = (c.move_speed, c.fall_speed, *c.air());
    let ground = ground_height(w, x, z);
    if speed != 0
        || y < ground
        || fall < 0
        || a.turn_speed != [0; 3]
        || a.head_turn_speed != 0
        || a.push_speed != 0
    {
        return false;
    }
    let radius = 0x200;
    let mut lowest = ground.wrapping_add(1 << 7);
    let (mut ways, mut count) = (0, 0);
    let mut angle = 0;
    for i in 0..8 {
        let around_x = x.wrapping_add(mul(radius, maths::sin(&w.data, angle)));
        let around_z = mul(radius, maths::cos(&w.data, angle)).wrapping_add(z);
        let height = ground_height(w, around_x, around_z);
        if lowest < height {
            ways = 1 << i;
            count = 1;
            lowest = height;
        } else if height == lowest {
            ways |= 1 << i;
            count += 1;
        }
        angle += 0x200;
    }
    if count == 0 {
        return true;
    }
    let mut pick = w.random.next_fraction().wrapping_mul(count) >> 12;
    let mut way = 0;
    while way < 8 {
        if ways & (1 << way) != 0 {
            if pick == 0 {
                break;
            }
            pick -= 1;
        }
        way += 1;
    }
    let heading = way << 9;
    w.chars.air_screamers.flags |= HELD_IN_PLACE;
    let step = this_frame(w.clock.delta_time, 2048);
    let slide = [mul(step, maths::sin(&w.data, heading)), step, mul(step, maths::cos(&w.data, heading))];
    let saved = w.chars.list[who].shape.clone();
    w.chars.list[who].shape.radius = 0;
    let (_, result) = with_space(w, |physics, space, _| physics.collide_character(space, who, slide));
    w.chars.list[who].shape = saved;
    x = x.wrapping_add(result.offset[0]);
    y = y.wrapping_add(result.offset[1]);
    z = z.wrapping_add(result.offset[2]);
    let ground = ground_height(w, x, z);
    w.chars.list[who].position = [x, ground.min(y), z];
    false
}

/// Keeps its head under the ceiling of the trigger it is in.
fn stay_under_ceiling(w: &mut World, who: usize) {
    let [x, _, z] = w.chars.list[who].position;
    let (_, ceiling) = w.map.physics.trigger_ahead(x, z, 0, 0);
    let c = &mut w.chars.list[who];
    let lowest = ceiling.wrapping_sub(c.shape.top as i32);
    if c.position[1] < lowest {
        c.position[1] = lowest;
    }
}

/// Its collision shape as it moves at `speed` along `heading`: its posture's bottom; still, its posture's radius round
/// it; moving, a cylinder of 0.4 pushed ahead (behind when backing) by the rest of that radius.
fn set_move_shape(w: &mut World, t: &AirScreamerTables, who: usize, speed: i32, heading: i32) {
    let posture = posture(w, who);
    let shape = usize::try_from(posture).ok().and_then(|p| t.moving_shapes.get(p)).copied().unwrap_or_default();
    let radius = shape.radius as i32;
    let data = std::sync::Arc::clone(&w.data);
    let s = &mut w.chars.list[who].shape;
    s.bottom = shape.bottom;
    if speed == 0 {
        s.cylinder_x = 0;
        s.cylinder_z = 0;
        s.radius = radius as i16;
        return;
    }
    let ahead = (radius - 1638).max(0);
    let heading = if speed < 0 { heading ^ 2048 } else { heading };
    s.cylinder_x = mul(ahead, maths::sin(&data, heading)) as i16;
    s.cylinder_z = mul(ahead, maths::cos(&data, heading)) as i16;
    s.radius = 1638;
}
