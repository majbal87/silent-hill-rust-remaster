// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Groaner: the skinless dog of Old Silent Hill's streets (and the other places whose files hold its code: map2_s02,
//! map4_s02, map5_s01, map6_s00). The code of every copy is the same, instruction for instruction on the disc, but for two
//! numbers in map2_s00's: what those are, each place's record says (`GroanerTables::notice`, `pace_cuts`).
//!
//! It walks about the place it started from (`WALK`), turning back when it has wandered off; seeing Harry it keeps track of
//! where he is (when it hunts), and a hunting walk breaks into a run at him (`RUN`). Near him and facing him it crouches and
//! leaps at his throat (`LEAP`, one Groaner at a time), landing past him; then, or when it is too close to leap, it prowls
//! about (`PROWL`), more likely to run at him again the longer it prowls and the farther he is. A hit pushes it along the hit
//! and turns it away from it; over 100 health it recoils (`RECOIL`, not while it chases him), at 100 or less it is stunned on
//! the ground (`STUN_JUMP`, `STUN_RIGHT`, `STUN_LEFT`: by the side the hit came from; counted killed), and once its health
//! is gone it dies there (`DEATH`), its blood spilt.
//!
//! Each frame (`update`): take the frame's hits, run the control state, move, play the animation, fit the collision shape to
//! its keyframes, play its sounds.
//!
//! Each Groaner's own values are its `Groaner` (its character's kind state); its attack is combat's. Whether one of them is
//! leaping at Harry is a bit of the word of group flags every enemy of the place shares (`enemy::group_flags`,
//! `LEAPING_AT_HARRY`): a Romper attacking holds the same bit, so a Groaner's leap and a Romper's attack hold each other
//! back, as in the game. Its anim table is the place's table named
//! `groaner` (shared, and written as they play); its other tables the running place's converted `GroanerTables`.
//!
//! Facts: the translation's actor/enemy/groaner.rs (Version 2, the same rules as Version 1's); its copies on the player's disc
//! compared, instruction for instruction, for what differs.
//!
//! Fixed numbers, who decided them (the game's own, all): every speed, reach, chance, time and keyframe below, each where it
//! is; its bone numbers; the sound effects' numbers. The original's `run` cleared its timer when the state was already ready;
//! it clears it as the state starts, as the prowl does (fixed, listed in the differences).

use engine::Services;
use engine::named::Value;

use super::enemy::{self, anim, approach, deg, length_xz, q12, roll, set_animation, set_shape, this_frame};
use super::{Character, KindState, npc, with_space};
use crate::anim::{self as animation, Duration, Pose};
use crate::combat;
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::maths::{self, Transform, wrap_signed};
use crate::physics::movement::{blend_shape, harry_noticed, move_character, turn_shape_offsets};

use crate::physics::{GROUND_NONE, STATE_IGNORE, STATE_NPC};

use crate::records::maps::{GroanerTables, ShapeKeyframe};
use crate::sound::requests;
use crate::{GameData, PlayState, World};

/// A Groaner's own values: its flags; its heading at the end of the last frame (how it turned since bends its body); how
/// far its body is bent; its own step this frame (a stun's slide, added to its move and cleared); the place it keeps to
/// (where it started, then where Harry was last seen by a hunter or last hit it); the heading it turns to; how fast a hit
/// turns it; the keyframe (relative to its animation's first) a stun's or a recoil's next animation blends from (100: the
/// walk starts afresh); the run's and the prowl's timer (above 0, how long it keeps the heading it chose; below 0, how long
/// since it found its way blocked); how long it has prowled; the sounds' timer (above 0, until it may sound again; below 0,
/// until its leap's snarl); the sound it is making and the one asked for this frame; whether this footfall of its left and
/// right feet has sounded; its pace (its walk and run speeds are scaled by it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Groaner {
    pub flags: u16,
    pub last_heading: i16,
    pub bend: i16,
    pub step_x: i16,
    pub step_z: i16,
    pub target_x: i32,
    pub target_z: i32,
    pub goal: i16,
    pub spin: i16,
    pub from_keyframe: u16,
    pub timer: i32,
    pub prowl_time: u32,
    pub sound_timer: i16,
    pub sound: u8,
    pub sound_cue: u8,
    pub left_step: u8,
    pub right_step: u8,
    pub pace: i16,
}

/// Its values before its kind's code first keeps one: all cleared.
const CLEARED: Groaner = Groaner {
    flags: 0,
    last_heading: 0,
    bend: 0,
    step_x: 0,
    step_z: 0,
    target_x: 0,
    target_z: 0,
    goal: 0,
    spin: 0,
    from_keyframe: 0,
    timer: 0,
    prowl_time: 0,
    sound_timer: 0,
    sound: 0,
    sound_cue: 0,
    left_step: 0,
    right_step: 0,
    pace: 0,
};

impl Groaner {
    fn has(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }
    fn raise(&mut self, flag: u16) {
        self.flags |= flag;
    }
    fn lower(&mut self, flag: u16) {
        self.flags &= !flag;
    }
}

impl Character {
    fn gr(&self) -> &Groaner {
        match &self.kind_state {
            KindState::Groaner(g) => g,
            _ => &CLEARED,
        }
    }

    fn gr_mut(&mut self) -> &mut Groaner {
        if !matches!(self.kind_state, KindState::Groaner(_)) {
            self.kind_state = KindState::Groaner(CLEARED);
        }
        match &mut self.kind_state {
            KindState::Groaner(g) => g,
            _ => unreachable!("made a Groaner's just above"),
        }
    }
}

/// A Groaner's own values on the named line (`groaner.<value>`).
pub(super) fn named(g: &Groaner, put: &mut dyn FnMut(&str, Value)) {
    for (name, n) in [
        ("groaner.flags", g.flags as i64),
        ("groaner.last_heading", g.last_heading as i64),
        ("groaner.bend", g.bend as i64),
        ("groaner.step_x", g.step_x as i64),
        ("groaner.step_z", g.step_z as i64),
        ("groaner.target_x", g.target_x as i64),
        ("groaner.target_z", g.target_z as i64),
        ("groaner.goal", g.goal as i64),
        ("groaner.spin", g.spin as i64),
        ("groaner.from_keyframe", g.from_keyframe as i64),
        ("groaner.timer", g.timer as i64),
        ("groaner.prowl_time", g.prowl_time as i64),
        ("groaner.sound_timer", g.sound_timer as i64),
        ("groaner.sound", g.sound as i64),
        ("groaner.sound_cue", g.sound_cue as i64),
        ("groaner.left_step", g.left_step as i64),
        ("groaner.right_step", g.right_step as i64),
        ("groaner.pace", g.pace as i64),
    ] {
        put(name, Value::Int(n));
    }
}

/// The bit of the place's group flags (`enemy::group_flags`) a Groaner leaping at Harry holds; a Romper attacking holds it
/// too.
const LEAPING_AT_HARRY: u16 = 2;

/// One of the place's Groaners (or a Romper) holds the leap's bit.
fn leap_held(w: &World) -> bool {
    w.chars.stalkers.group_flags & LEAPING_AT_HARRY != 0
}

/// Another Groaner may leap: the leap's bit let go.
fn let_go_of_leap(w: &mut World) {
    *enemy::group_flags(w) &= !LEAPING_AT_HARRY;
}

/// Its flags: its walk turns to a new heading; a hit's push carries and turns it; off the ground; stunned on the ground; a
/// stun slides it; it hunts Harry (it began walking); dead, its blood is spilt; it sees Harry; the control state's timers are
/// set (cleared when the state changes); jumping; it runs at Harry (a hit doesn't make it recoil); just stunned (its stun
/// cry, not its hurt one).
const TURNING: u16 = 1 << 0;
const KNOCKED: u16 = 1 << 1;
const AIRBORNE: u16 = 1 << 2;
const DOWN: u16 = 1 << 3;
const SLIDING: u16 = 1 << 4;
const HUNTS: u16 = 1 << 5;
const BLED: u16 = 1 << 6;
const SEES_HARRY: u16 = 1 << 7;
const STATE_READY: u16 = 1 << 8;
const JUMPING: u16 = 1 << 9;
const CHASING: u16 = 1 << 10;
const FRESH_KILL: u16 = 1 << 12;

/// Its control states.
const NONE: u8 = 0;
const WALK: u8 = 1;
const RUN: u8 = 2;
const LEAP: u8 = 3;
const PROWL: u8 = 4;
const RECOIL: u8 = 5;
const STUN_JUMP: u8 = 6;
const STUN_RIGHT: u8 = 7;
const STUN_LEFT: u8 = 8;
const DEATH: u8 = 9;

/// Its animations. The stuns: after the leap (falling into it: `TO_STUN_JUMP`) or standing, hit from the right or the left;
/// each has a recoil (hit again), a death start and its end (dead).
const STILL: i32 = 0;
const STUN_JUMP_DEATH: i32 = 1;
const RECOIL_FRONT: i32 = 2;
const TO_STUN_JUMP: i32 = 3;
const STUNNED_JUMP: i32 = 4;
const STUN_RIGHT_DEATH: i32 = 5;
const RECOIL_RIGHT: i32 = 6;
const TO_STUN_RIGHT: i32 = 7;
const STUNNED_RIGHT: i32 = 8;
const IDLE: i32 = 9;
const LEAPING: i32 = 10;
const STUN_LEFT_DEATH: i32 = 11;
const RECOIL_LEFT: i32 = 12;
const TO_STUN_LEFT: i32 = 13;
const STUNNED_LEFT: i32 = 14;
const CROUCH: i32 = 15;
const RUNNING: i32 = 16;
const WALKING: i32 = 17;
const STUN_JUMP_DEAD: i32 = 18;
const STUN_RIGHT_DEAD: i32 = 19;
const STUN_LEFT_DEAD: i32 = 20;
const STUN_JUMP_RECOIL: i32 = 21;
const STUN_RIGHT_RECOIL: i32 = 22;
const STUN_LEFT_RECOIL: i32 = 23;

/// The bones its body bends at.
const HIPS: usize = 1;
const HEAD: usize = 3;
const JAW: usize = 4;

/// Its sounds: none, a groan, its leap's snarl, panting as it runs, a cry when hit.
const SOUND_NONE: u8 = 0;
const SOUND_GROAN: u8 = 1;
const SOUND_SNARL: u8 = 2;
const SOUND_PANT: u8 = 3;
const SOUND_CRY: u8 = 4;
/// Its sound effects.
const SFX_GROAN: i32 = 1406;
const SFX_STUN_CRY: i32 = 1409;
const SFX_PANT: i32 = 1410;
const SFX_SNARL: i32 = 1411;
const SFX_FOOTSTEP: i32 = 1413;
const SFX_HURT_CRY: i32 = 1414;

/// What the heading searches give when no heading is clear (a full turn).
const NO_HEADING: i32 = 4096;

/// Its leap's bite, by the attack's number.
const BITE: i32 = 43;

/// Character flags: an enemy on the floor; it counts as hit.
const ON_FLOOR: i16 = 2;
const HIT: i16 = 4;

/// The difficulties.
const EASY: i32 = -1;
const NORMAL: i32 = 0;
const HARD: i32 = 1;

/// The story flag that eases the pace cut of a place's Groaners (`GroanerTables::pace_cuts`).
const EASES_THE_CUT: usize = 134;

/// The running place's Groaner tables (none: it holds no copy of its code).
fn tables_of<'a>(data: &'a GameData, map: &str) -> Option<&'a GroanerTables> {
    data.maps.map(map)?.groaner.as_ref()
}

/// Its anim table among the running place's.
fn anim_table(w: &World) -> Option<usize> {
    npc::table_named(w, "groaner")
}

/// Its anim status.
fn status(c: &Character) -> i32 {
    c.anim.status as i32
}

/// The animation's keyframe now.
fn keyframe(c: &Character) -> i32 {
    c.anim.time >> 12
}

/// `a` * `b` >> 12 on the 64-bit product.
fn mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// Its full running speed: 3.6 metres a second at its pace.
fn run_speed(c: &Character) -> i32 {
    mul(c.gr().pace as i32, q12(3.6))
}

/// Its distance to Harry on the ground plane.
fn distance_to_harry(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    length_xz(w.harry.position[0].wrapping_sub(c.position[0]), w.harry.position[2].wrapping_sub(c.position[2]))
}

/// The heading toward Harry.
fn heading_to_harry(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    maths::atan2(w.harry.position[0].wrapping_sub(c.position[0]), w.harry.position[2].wrapping_sub(c.position[2]))
}

/// The heading toward Harry less its own, -180 to 180 degrees.
fn turn_to_harry(w: &World, who: usize) -> i32 {
    wrap_signed(heading_to_harry(w, who).wrapping_sub(w.chars.list[who].rotation[1] as i32) as i16 as i32)
}

/// How far it has to turn to its goal heading, -180 to 180 degrees.
fn turn_to_goal(c: &Character) -> i32 {
    wrap_signed((c.gr().goal as i32).wrapping_sub(c.rotation[1] as i32) as i16 as i32)
}

/// Turns it toward its goal heading at `rate` (4096 a turn a second) this frame; within `least` of it, onto it (then true).
fn turn_toward_goal(c: &mut Character, delta_time: i32, least: i32, rate: i32) -> bool {
    let turn = turn_to_goal(c);
    if least < turn.abs() {
        let step = this_frame(delta_time, rate) as i16;
        c.rotation[1] = if turn > 0 { c.rotation[1].wrapping_add(step) } else { c.rotation[1].wrapping_sub(step) };
        false
    } else {
        c.rotation[1] = c.gr().goal;
        true
    }
}

/// Counts its timer toward 0 by the frame's time, stopping at 0.
fn count_down_timer(c: &mut Character, delta_time: i32) {
    let g = c.gr_mut();
    if g.timer > 0 {
        g.timer = g.timer.wrapping_sub(delta_time);
        if g.timer < 0 {
            g.timer = 0;
        }
    } else {
        g.timer = g.timer.wrapping_add(delta_time);
        if g.timer > 0 {
            g.timer = 0;
        }
    }
}

/// Clears the frame's damage and its push.
fn clear_damage(c: &mut Character) {
    c.damage = 0;
    c.push = [0; 3];
}

fn is_blocked_along(w: &mut World, who: usize, distance: i32, heading: i16) -> bool {
    with_space(w, |physics, space, _| physics.blocked_along(space, who, distance, heading))
}

fn wall_to_harry(w: &mut World, who: usize) -> bool {
    let harry = w.chars.list.len();
    with_space(w, |physics, space, _| physics.wall_between(space, who, harry))
}

fn clear_heading_near(w: &mut World, who: usize, distance: i32, heading: i16) -> i32 {
    with_space(w, |physics, space, random| physics.clear_heading_near(space, random, who, distance, heading))
}

#[allow(clippy::too_many_arguments)]
fn clear_heading(w: &mut World, who: usize, distance: i32, to_x: i32, to_z: i32, span: i16, toward: bool) -> i32 {
    with_space(w, |physics, space, random| physics.clear_heading(space, random, who, distance, to_x, to_z, span, toward))
}

// ---- Each frame -------------------------------------------------------------------------------------------------------

/// A Groaner's frame: set up when new; when the frame takes time, its hits taken, its control state run and its move made;
/// its animation played; when the frame takes time, its collision shape fitted and its sounds played. A new control state
/// starts unready; while it sees Harry it counts as hit.
pub fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        init(w, who);
    }
    let before = w.chars.list[who].control_state;
    let takes_time = w.clock.delta_time != 0;
    if takes_time {
        take_damage(w, who);
        control(w, who);
        move_step(w, who);
    }
    animate(w, who);
    if takes_time {
        update_shape(w, who);
        sounds(w, s, who);
        let c = &mut w.chars.list[who];
        if c.control_state != before {
            c.gr_mut().lower(STATE_READY);
        }
        if c.gr().has(SEES_HARRY) {
            c.flags |= HIT;
        }
    }
}

/// Set up new: its values cleared, 210 to 280 health (doubled one time in 8 on normal, one time in 4 on hard), still, an NPC's
/// collision, its pace 0.9375 to 1.0625 (an eighth more on hard, a sixteenth less on easy; a place that cuts its pace: below
/// hard, that share of it, the second once the story flag that eases it is set). Spawned walking (state step 3), it walks from
/// keyframe 371 and hunts. Its own place is its target.
fn init(w: &mut World, who: usize) {
    let difficulty = w.save.difficulty;
    let cut = tables_of(&w.data, &w.map.name).and_then(|t| t.pace_cuts);
    let eased = w.save.story_flags.get(EASES_THE_CUT).copied().unwrap_or(false);
    let health = q12(210.0) + roll(w, q12(70.0));
    let c = &mut w.chars.list[who];
    c.kind_state = KindState::Groaner(CLEARED);
    c.anim.alpha = 0;
    c.health = health;
    if difficulty == NORMAL && roll(w, 8) == 0 {
        let c = &mut w.chars.list[who];
        c.health = c.health.wrapping_mul(2);
    }
    if w.save.difficulty == HARD && roll(w, 4) == 0 {
        let c = &mut w.chars.list[who];
        c.health = c.health.wrapping_mul(2);
    }
    let pace = (w.random.next_15_bits() as u32 % 512) as i32 + q12(0.9375);
    let c = &mut w.chars.list[who];
    c.move_speed = 0;
    c.shape.state = STATE_NPC;
    c.heading = c.rotation[1];
    let g = c.gr_mut();
    g.pace = pace as i16;
    if difficulty == HARD {
        // The pace as unsigned (sign-extended first, as the game converts it).
        g.pace = g.pace.wrapping_add((g.pace as i32 as u32 / 8) as i16);
    }
    if difficulty == EASY {
        g.pace = g.pace.wrapping_sub((((g.pace as u16 as i32) << 16) >> 20) as i16);
    }
    clear_damage(c);
    if c.state_step == 3 {
        c.control_state = WALK;
        set_animation(c, anim(WALKING, true), 371);
        c.gr_mut().raise(HUNTS);
    }
    c.state_step = 0;
    let [x, _, z] = c.position;
    let g = c.gr_mut();
    g.target_x = x;
    g.target_z = z;
    if let Some([before, after]) = cut
        && difficulty != HARD
    {
        g.pace = mul(g.pace as i32, if eased { after } else { before }) as i16;
    }
}

/// The frame's hits. Alive with no ground under it and 4 to 7 metres down, it takes 1000 damage (fallen out of the world). A
/// hit, unless it is already dead: a cry (alive), Harry's place its target, it sees him; the health taken (down to 0). It is
/// pushed along the hit by the push over 1.2 (falling likewise), carried along it and turned away from it (a quarter of the
/// push, at least 90 degrees a second). Down on the ground (alive), a stun recoils (from the keyframe it was at). Else, by the
/// side it is hit from (behind within 45 degrees: from the front, then right or left), over 100 health it recoils (not while
/// it chases Harry), at 100 or less it falls stunned (counted killed; on the floor). A leap cut short lets another Groaner
/// leap.
fn take_damage(w: &mut World, who: usize) {
    let c = &w.chars.list[who];
    let [x, y, z] = c.position;
    if c.health > 0 {
        let surface = with_space(w, |physics, space, _| physics.ground_at(space, x, z));
        if surface.kind as i32 == GROUND_NONE && roll(w, q12(3.0)) + q12(4.0) < y {
            w.chars.list[who].damage = q12(1000.0);
        }
    }
    let c = &w.chars.list[who];
    if c.damage == 0 || c.health < 0 {
        return;
    }
    let before = c.control_state;
    let [hx, _, hz] = w.harry.position;
    let harry_facing = w.harry.rotation[1];
    let c = &mut w.chars.list[who];
    if c.health > 0 {
        c.gr_mut().sound_cue = SOUND_CRY;
    }
    let g = c.gr_mut();
    g.target_x = hx;
    g.target_z = hz;
    g.raise(SEES_HARRY);
    c.health = c.health.wrapping_sub(c.damage).max(0);
    let push = length_xz(c.push[0], c.push[2]);
    let heading = if c.push[0] != 0 || c.push[2] != 0 { maths::atan2(c.push[0], c.push[2]) as i16 } else { harry_facing };
    // Where the hit came from: 0 from behind it.
    let side = wrap_signed((heading as i32 - c.rotation[1] as i32 + deg(180.0)) as i16 as i32);
    c.gr_mut().spin = (push >> 2).max(deg(90.0)) as i16;
    let fall_push = c.push[1].wrapping_shl(12);
    c.heading = heading;
    clear_damage(c);
    c.gr_mut().raise(KNOCKED);
    c.move_speed = push.wrapping_shl(12) / q12(1.2);
    c.fall_speed = c.fall_speed.wrapping_add(fall_push / q12(1.2));
    if c.gr().has(DOWN) {
        c.gr_mut().spin = 0;
        if c.health != 0 {
            // A stun recoils from where it was (none while it still falls into it).
            let recoil = |c: &mut Character, stunned: i32, first: i32, to: i32| {
                let k = if status(c) != anim(stunned, true) { 0 } else { keyframe(c) - first };
                c.gr_mut().from_keyframe = k as u16;
                c.anim.status = anim(to, false) as u8;
            };
            match status(c) >> 1 {
                STUNNED_JUMP => recoil(c, STUNNED_JUMP, 78, STUN_JUMP_RECOIL),
                STUNNED_RIGHT => recoil(c, STUNNED_RIGHT, 165, STUN_RIGHT_RECOIL),
                STUNNED_LEFT => recoil(c, STUNNED_LEFT, 319, STUN_LEFT_RECOIL),
                _ => {}
            }
        }
    } else if c.health > q12(100.0) {
        if !c.gr().has(CHASING) {
            let to = if side.abs() < deg(45.0) {
                RECOIL_FRONT
            } else if side > 0 {
                RECOIL_RIGHT
            } else {
                RECOIL_LEFT
            };
            if status(c) >> 1 != to {
                c.anim.status = anim(to, false) as u8;
            }
            c.control_state = RECOIL;
        }
    } else {
        crate::chars::mark_enemy_killed(w, who);
        let c = &mut w.chars.list[who];
        c.flags |= ON_FLOOR;
        c.gr_mut().raise(DOWN | FRESH_KILL);
        let (fall, state) = if side.abs() < deg(45.0) {
            (TO_STUN_JUMP, STUN_JUMP)
        } else if side > 0 {
            (TO_STUN_RIGHT, STUN_RIGHT)
        } else {
            (TO_STUN_LEFT, STUN_LEFT)
        };
        c.anim.status = anim(fall, false) as u8;
        c.control_state = state;
    }
    if before != w.chars.list[who].control_state && before == LEAP {
        let_go_of_leap(w);
    }
}

/// The room's light: its dark and flashlight flags.
fn light(w: &World) -> u8 {
    w.environment.current.preset.flags & (DARK | FLASHLIGHT_ALLOWED)
}

/// Whether it sees Harry by the room's light, its table's range for that light (dark, the flashlight allowed, lit).
fn sees_him(w: &mut World, who: usize, t: &GroanerTables) -> bool {
    let room = light(w);
    let row = (room == 0) as usize * 2 + (room == FLASHLIGHT_ALLOWED) as usize;
    let sight = t.sight.get(row).copied().unwrap_or_default();
    let flags = w.environment.current.preset.flags as i32;
    with_space(w, |physics, space, _| physics.sees_harry(space, who, 1, sight.range, sight.range_ahead, flags))
}

/// Its control state for the frame. It sees Harry when he is noticed near it or in sight by the room's light; then a hunter
/// keeps track of where he is. Its leap's bite stops unless it is leaping. Then the control state's function runs.
fn control(w: &mut World, who: usize) {
    let data = std::sync::Arc::clone(&w.data);
    let Some(t) = tables_of(&data, &w.map.name) else { return };
    let distance = distance_to_harry(w, who);
    let noticed = harry_noticed(w, who, distance, t.notice) != 0;
    let [hx, _, hz] = w.harry.position;
    let sees = noticed || sees_him(w, who, t);
    let c = &mut w.chars.list[who];
    if sees {
        c.gr_mut().raise(SEES_HARRY);
        if c.gr().has(HUNTS) {
            let g = c.gr_mut();
            g.target_x = hx;
            g.target_z = hz;
        }
    } else {
        c.gr_mut().lower(SEES_HARRY);
    }
    if status(c) != anim(LEAPING, true) {
        c.attack.phase = combat::NO_ATTACK;
    }
    match c.control_state {
        WALK => walk(w, who),
        RUN => run(w, who),
        LEAP => leap(w, who),
        PROWL => prowl(w, who),
        RECOIL => recoil(w, who),
        STUN_JUMP | STUN_RIGHT | STUN_LEFT => stun(w, who),
        DEATH => death(w, who),
        _ => {}
    }
}

/// `WALK`: at half its pace (speeding up or slowing at 6 a second). Turning to a new heading, it turns at 60 degrees a second.
/// Else, its way blocked 0.85 metres ahead, it turns to a clear heading near its own (the other way when none is). Else,
/// farther from its target than 2 to 6 metres (roughly), heading within 45 to 50 degrees of straight away from it, it turns
/// back to a clear heading toward a point within half a metre of it. A hunter that sees Harry (the walk under way) runs at him.
fn walk(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    let half_pace = mul(c.gr().pace as i32, q12(0.5));
    approach(c, delta_time, q12(6.0), half_pace);
    if c.gr().has(TURNING) {
        if turn_toward_goal(c, delta_time, (delta_time / 3 >> 2) + 1, deg(60.0)) {
            c.gr_mut().lower(TURNING);
        }
    } else if is_blocked_along(w, who, q12(0.85), w.chars.list[who].rotation[1]) {
        let rotation = w.chars.list[who].rotation[1];
        let goal = clear_heading_near(w, who, q12(0.85), rotation);
        let c = &mut w.chars.list[who];
        c.gr_mut().goal = if goal == NO_HEADING { (rotation as i32).wrapping_neg() as i16 } else { goal as i16 };
        c.gr_mut().raise(TURNING);
    } else {
        let wander = roll(w, q12(4.0)) + q12(2.0);
        let c = &w.chars.list[who];
        let (target_x, target_z) = (c.gr().target_x, c.gr().target_z);
        let dx = c.position[0].wrapping_sub(target_x);
        let dz = c.position[2].wrapping_sub(target_z);
        // Its distance from its target, roughly (the larger difference plus half the other, as the signed differences compare).
        let far = if dx > dz { dx.abs() + (dz >> 1).abs() } else { (dx >> 1).abs() + dz.abs() };
        if wander < far {
            let leeway = (w.random.next_15_bits() as u32 % 64) as i32 + deg(45.0);
            let c = &w.chars.list[who];
            let from_target = maths::atan2(c.position[0].wrapping_sub(target_x), c.position[2].wrapping_sub(target_z));
            let off = wrap_signed(c.rotation[1] as i32 - from_target).abs();
            if off < leeway {
                let to_x = target_x.wrapping_add(roll(w, q12(1.0)) - q12(0.5));
                let to_z = target_z.wrapping_add(roll(w, q12(1.0)) - q12(0.5));
                let goal = clear_heading(w, who, q12(0.85), to_x, to_z, deg(360.0) as i16, true);
                let c = &mut w.chars.list[who];
                let rotation = c.rotation[1];
                c.gr_mut().goal = if goal == NO_HEADING { (rotation as i32).wrapping_neg() as i16 } else { goal as i16 };
                c.gr_mut().raise(TURNING);
            }
        }
    }
    let c = &mut w.chars.list[who];
    if status(c) == anim(WALKING, true) && c.gr().has(HUNTS) && c.gr().has(SEES_HARRY) {
        c.control_state = RUN;
        c.anim.status = anim(RUNNING, false) as u8;
        c.gr_mut().lower(TURNING);
        c.gr_mut().raise(CHASING);
    }
}

/// Whether nothing stops a Groaner leaping at Harry: he is not frozen, no other Groaner is leaping, he is alive, the game is
/// in play.
fn can_leap(w: &World) -> bool {
    !w.harry.frozen && !leap_held(w) && w.harry.health > 0 && w.states.play_state == PlayState::Gameplay
}

/// `RUN`: within 4 to 8 metres of Harry and no wall between, it heads at him. Else it looks 0.68 to 0.9 metres ahead; blocked
/// (and Harry behind a wall or nearer than that) or its heading's time up (or one time in 32), it heads for a clear heading
/// toward its target (as far again as it looked plus up to a quarter, or 1.5 to 1.875 metres), keeping it 0.375 to 1.5 seconds
/// (blocked: not choosing again for 0.375 to 0.75). It turns 3 times at 90 degrees a second and runs at full speed (speeding up
/// or slowing at 9.5 a second), slower the more it still has to turn past 20 degrees. Within 1.5 metres of Harry (to 3 by chance,
/// less likely farther), no wall between, level with him (within 0.8 metres), facing him (within 30 degrees), it leaps at him
/// unless another Groaner is or he can't be leapt at. Within 1.2 metres of him otherwise (or one time in 16), it prowls. Not seeing
/// him, over 12 metres from him (over 6: one time in 128), it walks again.
fn run(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if c.gr().has(KNOCKED) {
        return;
    }
    if !c.gr().has(STATE_READY) {
        c.gr_mut().timer = 0;
        c.gr_mut().raise(STATE_READY);
    }
    let distance = distance_to_harry(w, who);
    let near = roll(w, q12(4.0)) + q12(4.0);
    let walled = wall_to_harry(w, who);
    if distance < near && !walled {
        let heading = heading_to_harry(w, who);
        w.chars.list[who].gr_mut().goal = heading as i16;
    } else {
        let look = q12(0.9) - roll(w, 921);
        let rotation = w.chars.list[who].rotation[1];
        let blocked = is_blocked_along(w, who, look, rotation);
        let timer = w.chars.list[who].gr().timer;
        if (timer >= 0 && ((blocked && (walled || distance < look)) || timer == 0)) || w.random.next_15_bits() as u32 % 32 == 0 {
            let reach = if blocked { look + w.random.next_15_bits() % (look >> 2) } else { roll(w, q12(0.375)) + q12(1.5) };
            let c = &w.chars.list[who];
            let (to_x, to_z) = (c.gr().target_x, c.gr().target_z);
            let mut heading = clear_heading(w, who, reach, to_x, to_z, deg(360.0) as i16, true);
            if heading == NO_HEADING {
                let rotation = w.chars.list[who].rotation[1];
                heading = clear_heading_near(w, who, (look * 3) >> 2, rotation);
            }
            let timer = if blocked { -(roll(w, q12(0.375)) + q12(0.375)) } else { roll(w, 4608) + q12(0.375) };
            let g = w.chars.list[who].gr_mut();
            g.timer = timer;
            g.goal = heading as i16;
        }
    }
    let c = &mut w.chars.list[who];
    count_down_timer(c, delta_time);
    for _ in 0..3 {
        turn_toward_goal(c, delta_time, (delta_time >> 3) + 1, deg(90.0));
    }
    let off = turn_to_goal(c);
    let full = run_speed(c);
    if off < deg(20.0) {
        approach(c, delta_time, q12(9.5), full);
    } else {
        let slower = (q12(1.0) - (((off - deg(20.0)) * 3) >> 1)) as i16;
        approach(c, delta_time, q12(9.5), mul(full, slower as i32));
    }
    let lunge = if distance > q12(3.0) {
        false
    } else if distance < q12(1.5) {
        true
    } else {
        (w.random.next_15_bits() & 0xFFF) > ((distance << 12) / q12(3.0)) >> 2
    };
    if lunge && !walled && can_leap(w) {
        let c = &w.chars.list[who];
        let below = c.position[1].wrapping_sub(w.harry.position[1]);
        if below > q12(-0.8) && below < q12(0.8) && turn_to_harry(w, who).abs() < deg(30.0) {
            *enemy::group_flags(w) |= LEAPING_AT_HARRY;
            let c = &mut w.chars.list[who];
            c.control_state = LEAP;
            c.anim.status = anim(CROUCH, false) as u8;
            return;
        }
    }
    if distance < q12(1.2) && (!can_leap(w) || roll(w, 16) == 0) {
        w.chars.list[who].control_state = PROWL;
        return;
    }
    if !w.chars.list[who].gr().has(SEES_HARRY) && (distance > q12(12.0) || (w.random.next_15_bits() as u32 % 128 == 0 && distance > q12(6.0))) {
        let c = &mut w.chars.list[who];
        c.control_state = WALK;
        c.anim.status = anim(WALKING, false) as u8;
        let g = c.gr_mut();
        g.from_keyframe = 100;
        g.lower(CHASING);
    }
}

/// `LEAP`: crouching (and the leap's first 9 keyframes) it turns to face Harry (at a quarter turn a second, twice; within an
/// eighth of the frame's time, onto him), its move along it. Then its move swings round to 45 degrees off at 67.8 degrees a
/// second. Crouching it stops (at 9.5 a second). Leaping it springs: at twice its distance to him past his reach plus 0.14 (at
/// most 4.5 metres a second), up by his height above it less 1.4 metres times 2.35, its bite started, a snarl asked for. Its
/// keyframes 222 and 223 bite at him from 0.8 metres up (straight ahead); 222 to 235 it falls and slows at 0.3 a second, 236 to
/// 242 at 1.2. Landed (running), it prowls 45 degrees off, from the run's keyframe 363, and lets another Groaner leap.
fn leap(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let gravity = w.clock.gravity;
    let distance = distance_to_harry(w, who);
    let to_harry = turn_to_harry(w, who);
    let c = &w.chars.list[who];
    if status(c) >> 1 == CROUCH || ((keyframe(c) - 214) as u32) < 9 {
        let least = (delta_time >> 3) + 1;
        let step = this_frame(delta_time, q12(0.25)) as i16;
        if least < to_harry.abs() {
            let c = &mut w.chars.list[who];
            c.rotation[1] = if to_harry > 0 { c.rotation[1].wrapping_add(step) } else { c.rotation[1].wrapping_sub(step) };
            let again = turn_to_harry(w, who);
            let c = &mut w.chars.list[who];
            if least < again.abs() {
                c.rotation[1] = if again > 0 { c.rotation[1].wrapping_add(step) } else { c.rotation[1].wrapping_sub(step) };
            } else {
                let heading = heading_to_harry(w, who);
                w.chars.list[who].rotation[1] = heading as i16;
            }
        } else {
            let heading = heading_to_harry(w, who);
            w.chars.list[who].rotation[1] = heading as i16;
        }
        let c = &mut w.chars.list[who];
        c.heading = c.rotation[1];
    } else {
        let swing = this_frame(delta_time, deg(67.8));
        let c = &mut w.chars.list[who];
        let limit = c.rotation[1] as i32 + deg(45.0);
        c.heading = if (c.heading as i32).wrapping_add(swing) < limit {
            c.heading.wrapping_add(swing as i16)
        } else {
            (c.rotation[1] as i32 + deg(45.0)) as i16
        };
    }
    let c = &mut w.chars.list[who];
    if status(c) >> 1 == CROUCH {
        approach(c, delta_time, q12(9.5), 0);
    } else if status(c) >> 1 == LEAPING && !c.gr().has(JUMPING) {
        c.gr_mut().raise(JUMPING);
        let reach = w.harry.shape.outer_radius as i32 + q12(0.14);
        c.move_speed = (distance.wrapping_sub(reach) << 1).min(q12(4.5));
        let rise = w.harry.position[1].wrapping_sub(c.position[1]);
        c.attack.phase = combat::STARTED;
        c.gr_mut().sound_cue = SOUND_SNARL;
        c.fall_speed = mul(rise.wrapping_sub(q12(1.4)), q12(2.35));
    }
    let k = keyframe(&w.chars.list[who]);
    if ((k - 222) as u32) < 2 {
        let c = &w.chars.list[who];
        let [x, y, z] = c.position;
        let from = [x.wrapping_add(c.shape.cylinder_x as i32), y.wrapping_sub(q12(0.8)), z.wrapping_add(c.shape.cylinder_z as i32)];
        let heading = c.rotation[1];
        if let Some(table) = anim_table(w) {
            combat::start_attack(w, who, table, 1, BITE, from, heading, deg(90.0) as i16);
        }
    }
    let c = &mut w.chars.list[who];
    if ((k - 222) as u32) < 14 {
        c.fall_speed = c.fall_speed.wrapping_add(gravity);
        approach(c, delta_time, q12(0.3), 0);
    }
    if ((k - 236) as u32) < 7 {
        approach(c, delta_time, q12(1.2), 0);
    }
    if status(c) >> 1 == RUNNING {
        c.control_state = PROWL;
        c.rotation[1] = c.rotation[1].wrapping_add(deg(45.0) as i16);
        let g = c.gr_mut();
        g.last_heading = g.last_heading.wrapping_add(deg(45.0) as i16);
        let_go_of_leap(w);
        let c = &mut w.chars.list[who];
        set_animation(c, anim(RUNNING, true), 363);
        c.gr_mut().lower(JUMPING);
    }
}

/// `PROWL`: set up, its time and timer start. It looks 0.68 to 0.9 metres ahead; its heading's time up (or one time in 32, or
/// blocked while not just blocked), it heads for a clear heading toward its target (within a quarter turn of it, 1.125 to 1.5
/// metres; or a clear heading near its own), keeping it 0.75 to 1.5 seconds (blocked: not choosing again for 0.375 to 0.75). It
/// turns twice at 90 degrees a second and runs at full speed (just blocked: slower the more it still has to turn past 20
/// degrees). It runs at Harry again by chance: after 6 seconds a quarter rising to a half at 7.5, plus over 3.5 metres from him
/// a quarter rising to a half at 5.25 (a frame's chance each).
fn prowl(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if c.gr().has(KNOCKED) {
        return;
    }
    if !c.gr().has(STATE_READY) {
        let g = c.gr_mut();
        g.prowl_time = 0;
        g.timer = 0;
        g.raise(STATE_READY);
    }
    let look = q12(0.9) - roll(w, 921);
    let rotation = w.chars.list[who].rotation[1];
    let blocked = is_blocked_along(w, who, look, rotation);
    let timer = w.chars.list[who].gr().timer;
    if timer == 0 || w.random.next_15_bits() as u32 % 32 == 0 || (blocked && timer >= 0) {
        let reach = q12(1.5) - roll(w, q12(0.375));
        let c = &w.chars.list[who];
        let (to_x, to_z) = (c.gr().target_x, c.gr().target_z);
        let heading = clear_heading(w, who, reach, to_x, to_z, q12(1.0) as i16, false);
        let goal = if heading == NO_HEADING {
            let rotation = w.chars.list[who].rotation[1];
            clear_heading_near(w, who, (reach * 3) >> 2, rotation)
        } else {
            heading
        };
        let timer = if blocked { -(roll(w, q12(0.375)) + q12(0.375)) } else { roll(w, q12(0.75)) + q12(0.75) };
        let g = w.chars.list[who].gr_mut();
        g.goal = goal as i16;
        g.timer = timer;
    }
    let c = &mut w.chars.list[who];
    count_down_timer(c, delta_time);
    for _ in 0..2 {
        turn_toward_goal(c, delta_time, (delta_time >> 3) + 1, deg(90.0));
    }
    let off = turn_to_goal(c);
    let full = run_speed(c);
    if c.gr().timer >= 0 {
        approach(c, delta_time, q12(9.5), full);
    } else {
        let slower = q12(1.0) - (((off - deg(20.0)) * 3) >> 1);
        approach(c, delta_time, q12(9.5), mul(slower, full));
    }
    let g = c.gr_mut();
    g.prowl_time = g.prowl_time.wrapping_add(delta_time as u32);
    let time = g.prowl_time;
    let mut chance = 0;
    if time > q12(6.0) as u32 {
        chance = if time > q12(7.5) as u32 { q12(0.5) } else { (mul(time.wrapping_sub(q12(6.0) as u32) as i32, q12(1.5)) >> 2) + q12(0.25) };
    }
    let distance = distance_to_harry(w, who);
    if distance > q12(3.5) {
        chance += if distance > q12(5.25) { q12(0.5) } else { q12(0.25) + (mul(distance - q12(3.5), q12(1.75)) >> 2) };
    }
    if ((w.random.next_15_bits() as u32 % 4096) as i32) < chance {
        w.chars.list[who].control_state = RUN;
    }
}

/// `RECOIL`: once it stands idle again (not pushed), it walks on one time in 8 a frame.
fn recoil(w: &mut World, who: usize) {
    let c = &w.chars.list[who];
    if !c.gr().has(KNOCKED) && status(c) == anim(IDLE, true) && roll(w, 8) == 0 {
        let c = &mut w.chars.list[who];
        c.control_state = WALK;
        c.anim.status = anim(WALKING, false) as u8;
    }
}

/// Its slide this frame: `speed` along `heading`.
fn set_slide(data: &GameData, c: &mut Character, speed: i16, heading: i32) {
    let g = c.gr_mut();
    g.step_x = ((speed as i32).wrapping_mul(maths::sin(data, heading)) >> 12) as i16;
    g.step_z = ((speed as i32).wrapping_mul(maths::cos(data, heading)) >> 12) as i16;
}

/// `STUN_JUMP`, `STUN_RIGHT`, `STUN_LEFT`: not pushed, it slows to a stop (1.8 a second). Falling into the stun (keyframes 39 to
/// 48 after the leap, 134 to 156 or 288 to 310 standing) it slides until it lands: back from where it faces, or to its left or
/// right (a hunter faster). Once lying stunned (not sliding there) with no health left, it starts to die (from the stun's first
/// keyframe), no longer on the floor.
fn stun(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let data = std::sync::Arc::clone(&w.data);
    let c = &mut w.chars.list[who];
    if !c.gr().has(KNOCKED) {
        approach(c, delta_time, q12(1.8), 0);
    }
    if !c.gr().has(AIRBORNE) {
        c.gr_mut().lower(SLIDING);
    }
    let heading = c.rotation[1] as i32;
    let k = keyframe(c);
    let hunts = c.gr().has(HUNTS);
    if c.control_state == STUN_JUMP {
        if (39..=48).contains(&k) {
            c.gr_mut().raise(SLIDING);
        }
        if c.gr().has(SLIDING) {
            let speed = mul(delta_time, if hunts { 21845 } else { 13184 }) as i16;
            set_slide(&data, c, speed, heading + deg(180.0));
        }
        if status(c) >> 1 != STUNNED_JUMP {
            return;
        }
    } else {
        if (134..157).contains(&k) || (288..311).contains(&k) {
            c.gr_mut().raise(SLIDING);
        }
        if c.gr().has(SLIDING) {
            let speed = mul(delta_time, if hunts { 6944 } else { 4006 }) as i16;
            if c.control_state == STUN_RIGHT {
                set_slide(&data, c, speed, heading - deg(90.0));
                if status(c) >> 1 != STUNNED_RIGHT {
                    return;
                }
            } else {
                set_slide(&data, c, speed, heading + deg(90.0));
                if status(c) >> 1 != STUNNED_LEFT {
                    return;
                }
            }
        }
    }
    if !c.gr().has(AIRBORNE) && c.health == 0 {
        let lying = status(c) >> 1;
        let mut dying = anim(if lying == STUNNED_JUMP { STUN_JUMP_DEATH } else { STILL }, false);
        c.flags &= !ON_FLOOR;
        if lying == STUNNED_RIGHT {
            dying = anim(STUN_RIGHT_DEATH, false);
        }
        if lying == STUNNED_LEFT {
            dying = anim(STUN_LEFT_DEATH, false);
        }
        if dying != STILL {
            c.gr_mut().from_keyframe = 0;
            c.anim.status = dying as u8;
            c.control_state = DEATH;
        }
    }
}

/// `DEATH`: not pushed, it slows to a stop (1.8 a second). Dead and not Harry's target, it is laid to rest (health -1, no
/// collision). Dead on the ground and still, its blood is spilt once (the pool of its pose: 5, 6, 7).
fn death(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let target = w.harry.target;
    let c = &mut w.chars.list[who];
    if !c.gr().has(KNOCKED) {
        approach(c, delta_time, q12(1.8), 0);
    }
    if c.health == 0 && target != Some(c.id) {
        c.health = -1;
        c.shape.state = STATE_IGNORE;
    }
    if c.gr().flags & (AIRBORNE | BLED) == 0 && c.move_speed == 0 {
        let pool = match status(c) >> 1 {
            STUN_JUMP_DEAD => 5,
            STUN_RIGHT_DEAD => 6,
            STUN_LEFT_DEAD => 7,
            _ => 0,
        };
        if pool != 0 {
            crate::effects::blood::pools_under(w, who, pool, 6);
            w.chars.list[who].gr_mut().raise(BLED);
        }
    }
}

/// Its move for the frame: falling (at half the pull while leaping). Pushed by a hit: on the ground it slows (from a run at 7.2 a
/// second, else 1.8); while it spins, it turns (by `spin`) until it faces away from the push (its back within 45 degrees of
/// facing it, else its side), the spin slowing; once it no longer spins and moves under 0.225 a second, the push is over. Else
/// (not leaping) it moves the way it faces. Then it moves (plus its slide, cleared) and is airborne unless it stands on the
/// ground.
fn move_step(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let gravity = w.clock.gravity;
    let c = &mut w.chars.list[who];
    let leaping = status(c) == anim(LEAPING, true);
    c.fall_speed = c.fall_speed.wrapping_add(if leaping { gravity >> 1 } else { gravity });
    if c.gr().has(KNOCKED) {
        if !c.gr().has(AIRBORNE) {
            let rate = if status(c) == anim(RUNNING, true) { q12(7.2) - 3 } else { q12(1.8) };
            approach(c, delta_time, rate, 0);
        }
        if c.gr().spin > 0 {
            let push = c.heading as i32;
            let behind = wrap_signed((push - c.rotation[1] as i32 + 2048) as i16 as i32);
            // The way it ends up facing, less the push's heading.
            let facing: i32 = if behind.abs() < deg(45.0) {
                -2048
            } else if behind > 0 {
                -1024
            } else {
                1024
            };
            let left = |c: &Character| wrap_signed((push - (c.rotation[1] as i32 + facing)) as i16 as i32);
            let step = mul(delta_time, c.gr().spin as i32) as i16;
            if left(c) > 0 {
                c.rotation[1] = c.rotation[1].wrapping_add(step);
                if left(c) <= 0 {
                    c.gr_mut().spin = 0;
                    c.rotation[1] = (push - facing) as i16;
                }
            } else {
                c.rotation[1] = c.rotation[1].wrapping_sub(step);
                if left(c) >= 0 {
                    c.gr_mut().spin = 0;
                    c.rotation[1] = (push - facing) as i16;
                }
            }
            let spin = c.gr().spin as i32 - this_frame(delta_time, q12(1.0 / 3.0));
            c.gr_mut().spin = spin.max(0) as i16;
        } else if c.move_speed < q12(0.225) {
            c.gr_mut().lower(KNOCKED);
        }
    } else if !leaping {
        c.heading = c.rotation[1];
    }
    let (dx, dz) = (c.gr().step_x, c.gr().step_z);
    let ground = move_character(w, who, dx, dz);
    let c = &mut w.chars.list[who];
    let g = c.gr_mut();
    g.step_z = 0;
    g.step_x = 0;
    if c.position[1] == ground {
        c.gr_mut().lower(AIRBORNE);
    } else {
        c.gr_mut().raise(AIRBORNE);
    }
}

/// Its animation for the frame: the leap's speed changes over its keyframes (24, then 30 from 226), the falls into the stun play
/// faster for a hunter, the run plays at its speed (20 keyframes a metre, at its full speed; turning, at least 1 metre a second).
/// It is placed and played. Then its body bends toward its turn (walking up to 33.75 degrees at 90 a second, running, crouching
/// or leaping 56.25 at 135; else straightening at 135): its hips by the bend, its head and jaw by a quarter of it. Its heading is
/// kept in -180 to 180 degrees.
fn animate(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let Some(table) = anim_table(w) else { return };
    let c = &w.chars.list[who];
    let now = status(c);
    let hunts = c.gr().has(HUNTS);
    let k = keyframe(c);
    let moving = c.move_speed;
    let same_heading = c.gr().last_heading == c.rotation[1];
    let full = run_speed(c);
    let Some(entry) = w.chars.map_anims.get_mut(table).and_then(|t| t.get_mut(now as usize)) else { return };
    match now {
        21 => {
            if (207..=225).contains(&k) {
                entry.duration = Duration::Constant(q12(24.0));
            }
            if (226..=243).contains(&k) {
                entry.duration = Duration::Constant(q12(30.0));
            }
        }
        7 => entry.duration = Duration::Constant(if hunts { q12(32.0) } else { q12(25.75) }),
        15 | 27 => entry.duration = Duration::Constant(if hunts { q12(30.0) } else { q12(22.5) }),
        33 => {
            let pace = if same_heading { moving } else { moving.max(q12(1.0)) };
            entry.duration = Duration::Constant(pace.wrapping_mul(20).wrapping_shl(12).wrapping_div(full));
        }
        _ => {}
    }
    let info = *entry;
    let data = std::sync::Arc::clone(&w.data);
    let super::Chars { list, models, .. } = &mut w.chars;
    let c = &mut list[who];
    let kind = c.kind;
    let model = models.kind_mut(kind);
    if let Some(m) = model
        && let Some(file) = m.anim_file.clone()
    {
        let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
        m.bones.fit(1);
        let root = &mut m.bones.list[0];
        root.local = Transform { rotation, translation };
        root.fresh = 0;
        animation::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
    }
    let now = status(c);
    let (step, lean) = match now {
        34 | 35 => (this_frame(delta_time, deg(90.0)) as i16, deg(33.75)),
        20 | 21 | 30 | 31 | 32 | 33 => (this_frame(delta_time, deg(135.0)) as i16, deg(56.25)),
        _ => (this_frame(delta_time, deg(135.0)) as i16, 0),
    };
    let g = c.gr();
    let turned = wrap_signed(g.last_heading.wrapping_sub(c.rotation[1]) as i32);
    let lean = if turned == 0 {
        0
    } else if turned < 0 {
        -lean
    } else {
        lean
    };
    let bend = g.bend as i32;
    let bent = if bend > lean { lean.max(bend - step as i32) } else { lean.min(bend + step as i32) };
    c.gr_mut().bend = bent as i16;
    if let Some(m) = w.chars.models.kind_mut(kind)
        && m.bones.list.len() > JAW
    {
        m.bones.turn(&data, HEAD, 0, 0, bent >> 2);
        m.bones.turn(&data, JAW, 0, 0, bent >> 2);
        m.bones.turn(&data, HIPS, 0, 0, bent);
    }
    let c = &mut w.chars.list[who];
    c.rotation[1] = wrap_signed(c.rotation[1] as i32) as i16;
    let rotation = c.rotation[1];
    c.gr_mut().last_heading = rotation;
}

// ---- Its collision shape --------------------------------------------------------------------------------------------------

/// `!(a < b)` as 0 or 1.
fn past(a: i32, b: i32) -> i32 {
    (a >= b) as i32
}

/// A row of a keyframe table, named for the panic. One or two rows past its end stand for its last: the game reads them only on an
/// animation's very last keyframe (the next animation takes over as it ends); any other read outside the table stops with the table's
/// name.
fn row<'a>(table: &'a [ShapeKeyframe], name: &str, at: i32, now: i32) -> &'a ShapeKeyframe {
    match usize::try_from(at) {
        Ok(r) if r < table.len() => &table[r],
        Ok(r) if r <= table.len() + 1 && !table.is_empty() => &table[table.len() - 1],
        _ => panic!("the Groaner's shape: status {now} reads row {at} of {name}, which has {} rows", table.len()),
    }
}

/// The keyframe of the stun from the right's table for keyframe `rel` of that stun.
fn stun_right_index(rel: i32) -> i32 {
    if rel < 10 {
        if rel < 6 { (rel >> 1).min(1) } else { (rel - 4).min(4) }
    } else if rel >= 18 {
        ((rel >> 1) - 3).min(8)
    } else {
        5
    }
}

/// The keyframe of the stun from the left's table for keyframe `rel` of that stun.
fn stun_left_index(rel: i32) -> i32 {
    if rel < 7 {
        rel >> 1
    } else if rel < 16 {
        let i = rel - 3 - (rel > 9) as i32;
        if i < 9 { i } else { 8 }
    } else {
        rel - 7 - (rel >= 20) as i32
    }
}

/// Its collision shape for the frame, from its animation's keyframes: between its keyframe tables, by the animation's time, or
/// from the keyframe a recoil or a stun's next animation blends from; then turned by its heading.
fn update_shape(w: &mut World, who: usize) {
    let data = std::sync::Arc::clone(&w.data);
    let Some(t) = tables_of(&data, &w.map.name) else { return };
    let s = &t.shapes;
    let c = &mut w.chars.list[who];
    let k = keyframe(c);
    let from = c.gr().from_keyframe as i32;
    let now = status(c);
    macro_rules! r {
        ($name:ident, $at:expr) => {
            row(&s.$name, stringify!($name), $at, now)
        };
    }
    macro_rules! blend {
        ($name:ident, $a:expr, $b:expr) => {
            blend_shape(c, r!($name, $a), r!($name, $b))
        };
    }
    match now {
        18 => match from {
            5 => blend_shape(c, r!(recoil_front, s.recoil_front.len() as i32 - 1), r!(idle, 0)),
            13 => blend_shape(c, r!(recoil_right, s.recoil_right.len() as i32 - 1), r!(idle, 0)),
            25 => blend_shape(c, r!(recoil_left, s.recoil_left.len() as i32 - 1), r!(idle, 0)),
            _ => {}
        },
        19 => {
            let rel = k - 191;
            let a = past(rel, 5) + past(rel, 12);
            let mut b = past(rel, 4) + past(rel, 11);
            if rel == 15 {
                b -= 2;
            }
            blend!(idle, a, b);
            c.gr_mut().from_keyframe = rel as u16;
        }
        34 => {
            if from != 100 {
                let a = past(from, 5) + past(from, 12);
                blend_shape(c, r!(idle, a), r!(walk, 0));
            } else {
                set_shape(c, r!(walk, 0));
            }
        }
        35 => {
            let rel = k - 371;
            let a = if rel < 12 {
                if rel < 9 {
                    if rel < 4 { rel } else { 3 }
                } else {
                    4
                }
            } else if rel < 22 {
                ((rel >> 1) - 1).min(7)
            } else {
                rel - 14 - past(rel, 24)
            };
            let b = if rel < 11 {
                if rel < 8 { (rel + 1).min(3) } else { 4 }
            } else if rel < 21 {
                ((rel - 1) >> 1).min(7)
            } else if rel != 25 {
                rel - 13 - past(rel, 23)
            } else {
                0
            };
            blend!(walk, a, b);
        }
        4 => set_shape(c, r!(recoil_front, 2)),
        5 => {
            let rel = k - 16;
            let a = rel - (rel > 0) as i32 - past(rel, 10);
            let b = rel - past(rel, 9) - past(rel, 19);
            blend!(recoil_front, a, b);
            c.gr_mut().from_keyframe = 5;
        }
        12 => set_shape(c, r!(recoil_right, 2)),
        13 => {
            let rel = k - 111;
            let a = rel - (rel > 0) as i32 - past(rel, 11);
            let b = rel - past(rel, 10);
            blend!(recoil_right, a, b);
            c.gr_mut().from_keyframe = 13;
        }
        24 => set_shape(c, r!(recoil_left, 3)),
        25 => {
            let rel = k - 265;
            let a = rel - past(rel, 9);
            let b = k - 264 - past(rel, 8);
            blend!(recoil_left, a, b);
            c.gr_mut().from_keyframe = 25;
        }
        6 => set_shape(c, r!(to_stun_jump, 0)),
        7 => {
            let rel = k - 37;
            let a = k - 39 - past(rel, 17) - past(rel, 38);
            let b = k - 38 - past(rel, 16) - past(rel, 37) - past(rel, 39);
            blend!(to_stun_jump, a, b);
        }
        14 => set_shape(c, r!(to_stun_right, 0)),
        15 => {
            let rel = k - 131;
            let a = k - 134 - past(rel, 31);
            let b = k - 133 - past(rel, 30);
            blend!(to_stun_right, a, b);
        }
        26 => set_shape(c, r!(to_stun_left, 0)),
        27 => {
            let rel = k - 285;
            let a = rel - (rel > 0) as i32 - past(rel, 31);
            let b = rel - past(rel, 30) - past(rel, 32);
            blend!(to_stun_left, a, b);
        }
        8 => set_shape(c, r!(stun_jump, 0)),
        9 => {
            let rel = k - 78;
            let mut a = k - 82;
            if rel < 9 {
                a = if rel <= 0 || rel - 1 < 6 { rel - (rel > 0) as i32 } else { 5 };
            }
            let b = if rel != 15 {
                if rel < 8 { rel.min(5) } else { rel - 3 }
            } else {
                0
            };
            blend!(stun_jump, a, b);
        }
        16 => set_shape(c, r!(stun_right, 0)),
        17 => {
            let rel = k - 165;
            let a = stun_right_index(rel);
            let b = if rel < 17 {
                if rel < 5 {
                    rel.min(1)
                } else {
                    let i = rel - 3 - (rel > 7) as i32;
                    if i < 6 { i } else { 5 }
                }
            } else if rel != 25 {
                (((rel - 1) >> 1) - 2).min(8)
            } else {
                0
            };
            blend!(stun_right, a, b);
        }
        28 => set_shape(c, r!(stun_left, 0)),
        29 => {
            let rel = k - 319;
            let a = stun_left_index(rel);
            let b = if rel < 9 {
                rel - past(rel, 2) - past(rel, 4)
            } else if rel < 15 {
                (rel - 5).min(8)
            } else if rel != 26 {
                rel - 6 - past(rel, 19)
            } else {
                0
            };
            blend!(stun_left, a, b);
        }
        2 | 42 => {
            let a = if from < 9 {
                let i = from - (from > 0) as i32;
                if i < 6 { i } else { 5 }
            } else {
                from - 4
            };
            blend_shape(c, r!(stun_jump, a), r!(death_jump, 0));
        }
        3 | 43 => blend!(death_jump, k, k + 1),
        36 | 37 => set_shape(c, r!(death_jump, 15)),
        10 | 44 => blend_shape(c, r!(stun_right, stun_right_index(from)), r!(death_right, 0)),
        11 | 45 => {
            let rel = k - 94;
            let a = rel - past(rel, 13) - past(rel, 15);
            let b = k - 93 - past(rel, 12) - past(rel, 14) - past(rel, 15);
            blend!(death_right, a, b);
        }
        38 | 39 => set_shape(c, r!(death_right, 13)),
        22 | 46 => blend_shape(c, r!(stun_left, stun_left_index(from)), r!(death_left, 0)),
        23 | 47 => {
            let rel = k - 244;
            let a = if rel < 12 {
                rel - (rel > 0) as i32 - past(rel, 9)
            } else if rel >= 16 {
                (rel >> 1) + 3
            } else {
                (rel >> 1) + 4
            };
            let b = if rel < 12 {
                rel - past(rel, 8)
            } else if rel >= 15 {
                ((rel - 1) >> 1) + 4
            } else {
                ((rel - 1) >> 1) + 5
            };
            blend!(death_left, a, b);
        }
        40 | 41 => set_shape(c, r!(death_left, 13)),
        32 => set_shape(c, r!(run, 0)),
        33 => blend!(run, k - 363, (k - 362) & 7),
        30 => set_shape(c, r!(crouch, 0)),
        31 => {
            let rel = k - 346;
            let a = rel - past(rel, 3) - past(rel, 9) - past(rel, 12) - past(rel, 13);
            let b = k - 345 - past(rel, 2) - past(rel, 8) - past(rel, 11) - past(rel, 12);
            blend!(crouch, a, b);
        }
        20 => blend_shape(c, r!(to_leap, 0), r!(leap, 0)),
        21 => blend!(leap, k - 214, k - 213),
        _ => {}
    }
    turn_shape_offsets(&data, c);
}

// ---- Its sounds ---------------------------------------------------------------------------------------------------------

/// Its sounds for the frame. A snarl asked for sounds 0.3 seconds later (then nothing for 2 seconds). A cry asked for sounds at
/// once (stunned just now and alive: its stun cry; else its hurt cry; nothing for a second) unless one is sounding. Silent and
/// nothing asked for, alive: running it pants (again after 0.5 to 0.6 seconds), else (not crouching or leaping) one time in 16 it
/// groans, louder the more health it has (again after 4.8 to 8 seconds). Its footfalls sound once each (keyframes 366 to 369, 375
/// to 381 its left foot; 368 to 372, 391 to 396 its right), louder and higher the faster it goes, the pitch a little random.
fn sounds(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta = w.clock.delta_time as i16;
    let c = &mut w.chars.list[who];
    let at = c.position;
    let g = c.gr_mut();
    if g.sound_timer > 0 {
        g.sound_timer = g.sound_timer.wrapping_sub(delta);
        if g.sound_timer <= 0 {
            g.sound_timer = 0;
            g.sound = SOUND_NONE;
        }
    } else if g.sound_timer < 0 {
        g.sound_timer = g.sound_timer.wrapping_add(delta);
        if g.sound_timer >= 0 {
            g.sound_timer = q12(2.0) as i16;
            requests::play_at(w, s, SFX_SNARL, at, 128, 0);
        }
    }
    let c = &mut w.chars.list[who];
    let health = c.health;
    let g = c.gr_mut();
    let mut asked = false;
    if g.sound != SOUND_CRY {
        let cue = g.sound_cue;
        if cue == SOUND_CRY {
            g.sound_timer = q12(1.0) as i16;
            g.sound = cue;
            let stun_cry = health > 0 && g.flags & (DOWN | FRESH_KILL) == DOWN;
            g.lower(FRESH_KILL);
            asked = true;
            requests::play_at(w, s, if stun_cry { SFX_STUN_CRY } else { SFX_HURT_CRY }, at, 128, 0);
        } else if g.sound != SOUND_SNARL && cue == SOUND_SNARL {
            g.sound_timer = q12(-0.3) as i16;
            g.sound = cue;
            asked = true;
        }
    }
    let c = &w.chars.list[who];
    let g = c.gr();
    if !asked && g.sound == SOUND_NONE && g.sound_cue == SOUND_NONE && c.health > 0 {
        let now = status(c);
        if now == anim(RUNNING, true) {
            requests::play_at(w, s, SFX_PANT, at, 64, 0);
            let timer = (roll(w, 409) + q12(0.5)) as i16;
            let g = w.chars.list[who].gr_mut();
            g.sound_timer = timer;
            g.sound = SOUND_PANT;
        } else if now >> 1 != LEAPING && now >> 1 != CROUCH && w.random.next_15_bits() as u32 % 16 == 0 {
            let loudness = ((w.chars.list[who].health.wrapping_shl(12) / q12(280.0)) >> 7) + 32;
            requests::play_at(w, s, SFX_GROAN, at, loudness, 0);
            let timer = (roll(w, 13107) + q12(4.8)) as i16;
            let g = w.chars.list[who].gr_mut();
            g.sound_timer = timer;
            g.sound = SOUND_GROAN;
        }
    }
    let c = &mut w.chars.list[who];
    c.gr_mut().sound_cue = SOUND_NONE;
    let k = keyframe(c);
    let full = run_speed(c);
    let speed = c.move_speed;
    let loudness = (speed.wrapping_shl(12).wrapping_div(full) >> 6) + 64;
    let pitch = (speed.wrapping_shl(12).wrapping_div(full) >> 7) + (w.random.next_15_bits() as u32 % 8) as i32;
    let left_now = (k > 365 && k < 370) || (k > 374 && k < 382);
    let right_now = (k > 367 && k < 373) || (k > 390 && k < 397);
    if left_now {
        if w.chars.list[who].gr().left_step == 0 {
            requests::play_pitched_at(w, s, SFX_FOOTSTEP, at, loudness, pitch as i8);
            let g = w.chars.list[who].gr_mut();
            g.left_step = g.left_step.wrapping_add(1);
        }
    } else {
        w.chars.list[who].gr_mut().left_step = 0;
    }
    if right_now {
        if w.chars.list[who].gr().right_step == 0 {
            requests::play_pitched_at(w, s, SFX_FOOTSTEP, at, loudness, pitch as i8);
            let g = w.chars.list[who].gr_mut();
            g.right_step = g.right_step.wrapping_add(1);
        }
    } else {
        w.chars.list[who].gr_mut().right_step = 0;
    }
}

#[cfg(test)]
mod tests;
