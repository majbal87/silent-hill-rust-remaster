// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Larval Stalker, the small crawling shadow that shies away from Harry: the same code in every place that holds it
//! (map1_s00, map1_s01, map6_s04), each copy on its own place's tables, one place's difference as data
//! (`FADED_STAY_DEAD_PLACES`).
//!
//! It loiters, turning and wandering about (`LOITER`, `WANDER`), until it sees Harry; then it watches him (`WATCH`),
//! creeps toward him now and then (`APPROACH`: bolder each time, up to twice) and runs off when he comes at it fast
//! (`FLEE`), stumbling at a run now and then (`TRIP`) and scattering off on a new heading after a while unhurt
//! (`SCATTER`). A hit knocks it back and, at more than 100 health, staggers it (`RECOVER`); at 100 or less it falls on
//! its front or back (`DOWN_FRONT`, `DOWN_BACK`) and dies on the ground (`DEATH`). Once it has run for 3.5 seconds all
//! told it fades out over 4 seconds and leaves (`VANISH`). A grab of Harry (`GRAB`) is written but never entered, as
//! in the game's own code.
//!
//! Each frame (`update`): set up when new; the frame's hits taken, the control state run, the move made; its animation
//! played; its collision shape from its animation's keyframes; the fade.
//!
//! Its own values are its `LarvalStalker` (its character's kind state, `KindState::LarvalStalker`); its anim table is
//! the place's named "larval_stalker", shared and written as they play; its collision shapes are the place's converted
//! tables (`Map::kind_tables`), which its code reads on past a table's end (`creeper::keyframe_at`).
//!
//! Facts: the translation's actor/enemy/larval_stalker.rs:1-1218 (Version 1's is the same code). Every number here is
//! the game's own, in its 4.12 (`q12`) and turns (`deg`).

use engine::Services;
use engine::named::Value;

use super::creeper::{clear_heading, duration_of, keyframe_at, light, sees_harry, wall_along, wall_between};
use super::enemy::{anim, approach as ease, deg, group_flags, length_xz, play_animation, q12, roll, set_animation, set_shape, this_frame};
use super::{Character, KindState, mark_enemy_killed, npc};
use crate::World;
use crate::anim::Duration;
use crate::combat;
use crate::effects::blood;
use crate::environment::FLASHLIGHT_ALLOWED;
use crate::maths::{self, wrap_signed};
use crate::physics::movement::{blend_shape, move_character, turn_shape_offsets};
use crate::physics::{STATE_IGNORE, STATE_NPC, STATE_PLAYER};
use crate::sound::requests;

/// Its name among the running place's anim tables and shape tables.
const CHARACTER: &str = "larval_stalker";

/// A Larval Stalker's own values: its flags; how bold it has grown (0 to 2: each time it creeps toward Harry; it comes
/// nearer and flees him only faster); the control states' timer; how long it has fled unhurt; the keyframes a stagger or
/// fall blends from and to (relative to the animations' first; the second -1: none, -2: the animation's own start);
/// where Harry was last seen near it, or where it was hit from; its own step this frame (x, z: a stagger's slide); the
/// animation's time while it holds Harry; the heading it turns to (while it loiters, how far it still has to turn); how
/// long it has run all told; its grab's height above its feet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LarvalStalker {
    pub flags: u16,
    pub boldness: u8,
    pub timer: i32,
    pub flee_timer: u32,
    pub from_keyframe: i16,
    pub to_keyframe: i16,
    pub target_x: i32,
    pub target_z: i32,
    pub step_x: i16,
    pub step_z: i16,
    pub hold_time: i32,
    pub heading: i16,
    pub run_time: u16,
    pub attack_height: i16,
}

impl Character {
    /// Its Larval Stalker's values (all cleared while it has none yet).
    fn larva(&self) -> LarvalStalker {
        match self.kind_state {
            KindState::LarvalStalker(st) => st,
            _ => LarvalStalker::default(),
        }
    }

    /// Its Larval Stalker's values to change (made, all cleared, when it has none yet).
    fn larva_mut(&mut self) -> &mut LarvalStalker {
        if !matches!(self.kind_state, KindState::LarvalStalker(_)) {
            self.kind_state = KindState::LarvalStalker(LarvalStalker::default());
        }
        match &mut self.kind_state {
            KindState::LarvalStalker(st) => st,
            _ => unreachable!("made a Larval Stalker's just above"),
        }
    }
}

impl LarvalStalker {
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

/// Its values on the named line (`larval_stalker.<value>`).
pub(super) fn named(st: &LarvalStalker, put: &mut dyn FnMut(&str, Value)) {
    for (name, n) in [
        ("larval_stalker.flags", st.flags as i64),
        ("larval_stalker.boldness", st.boldness as i64),
        ("larval_stalker.timer", st.timer as i64),
        ("larval_stalker.flee_timer", st.flee_timer as i64),
        ("larval_stalker.from_keyframe", st.from_keyframe as i64),
        ("larval_stalker.to_keyframe", st.to_keyframe as i64),
        ("larval_stalker.target_x", st.target_x as i64),
        ("larval_stalker.target_z", st.target_z as i64),
        ("larval_stalker.step_x", st.step_x as i64),
        ("larval_stalker.step_z", st.step_z as i64),
        ("larval_stalker.hold_time", st.hold_time as i64),
        ("larval_stalker.heading", st.heading as i64),
        ("larval_stalker.run_time", st.run_time as i64),
        ("larval_stalker.attack_height", st.attack_height as i64),
    ] {
        put(name, Value::Int(n));
    }
}

/// Its flags: a hit's push carries it (its heading kept); it has seen Harry; its way was blocked, it turns to a clear
/// heading; dead, its blood is spilt; airborne; its grab holds Harry; it has been hit.
const KNOCKED: u16 = 1 << 1;
const NOTICED: u16 = 1 << 2;
const BLOCKED: u16 = 1 << 3;
const BLED: u16 = 1 << 4;
const AIRBORNE: u16 = 1 << 5;
const HOLDING: u16 = 1 << 6;
const HURT: u16 = 1 << 7;

/// Its control states: none (to be set up), fading out, wandering, loitering, creeping toward Harry, grabbing him (never
/// entered), scattering, watching him, fleeing, tripping, staggering, down on its front or back, dead.
const NONE: u8 = 0;
const VANISH: u8 = 1;
const WANDER: u8 = 2;
const LOITER: u8 = 3;
const APPROACH: u8 = 4;
const GRAB: u8 = 5;
const SCATTER: u8 = 6;
const WATCH: u8 = 7;
const FLEE: u8 = 8;
const TRIP: u8 = 9;
const RECOVER: u8 = 10;
const DOWN_FRONT: u8 = 11;
const DOWN_BACK: u8 = 12;
const DEATH: u8 = 13;

/// Its animations.
const GRAB_ATTACK: i32 = 1;
const STUN_BACK_END: i32 = 2;
const DEATH_BACK_START: i32 = 3;
const DEATH_FRONT_START: i32 = 4;
const STUN_BACK_TO_IDLE: i32 = 5;
const STUN_FRONT_TO_IDLE: i32 = 6;
const STUN_BACK_START: i32 = 7;
const STUN_FRONT_START: i32 = 8;
const STUN_FRONT_END: i32 = 9;
const IDLE: i32 = 10;
const WALK: i32 = 11;
const RUN: i32 = 12;
const DEATH_FRONT_END: i32 = 13;
const DEATH_BACK_CONT: i32 = 14;
const STUN_BACK_TO_IDLE_ALT: i32 = 15;
const STUN_FRONT_TO_IDLE_ALT: i32 = 16;
const STUN_FRONT_CONT: i32 = 17;
const STUN_BACK_RECOIL: i32 = 18;

/// Its squeak and its cry of pain (the game's sound 0), at half loudness.
const SFX_SQUEAK: i32 = 1429;
const SFX_PAIN: i32 = 0;
const LOUDNESS: i32 = 128;

/// Character flags: targeted after the others.
const TARGET_LAST: i16 = 2;

/// The group flags' bit: one holds Harry.
const GROUP_HOLDING: u16 = 1;

/// Its grab's attack kind, and the attack kind whose damage the hold does.
const GRAB_HIT: i32 = 51;
const HOLD_HIT: usize = 52;

/// What the heading searches give when no heading is clear (a full turn).
const NO_CLEAR_HEADING: i16 = 4096;

/// Angles (4096 a turn).
const DEG_1_5: i32 = deg(1.5);
const DEG_30: i32 = deg(30.0);
const DEG_45: i32 = deg(45.0);
const DEG_90: i32 = deg(90.0);
const DEG_180: i32 = deg(180.0);

/// The places whose Larval Stalkers stay dead every time they fade out (elsewhere one time in four).
const FADED_STAY_DEAD_PLACES: [&str; 1] = ["map6_s04"];

// ---- Small helpers ----------------------------------------------------------------------------------------------------

/// Its anim table among the running place's.
fn table(w: &World) -> usize {
    npc::table_named(w, CHARACTER).unwrap_or_else(|| panic!("the running place {} holds no Larval Stalkers", w.map.name))
}

/// The animation's keyframe now.
fn keyframe(c: &Character) -> i32 {
    c.anim.time >> 12
}

/// Whether the animation is between keyframes `first` and `last`.
fn between(c: &Character, first: i32, last: i32) -> bool {
    (first..=last).contains(&keyframe(c))
}

/// How far it has to turn to face Harry (`hx`, `hz`), -180 to 180 degrees.
fn turn_to(c: &Character, hx: i32, hz: i32) -> i32 {
    let heading = maths::atan2(hx.wrapping_sub(c.position[0]), hz.wrapping_sub(c.position[2]));
    wrap_signed(heading.wrapping_sub(c.rotation[1] as i32))
}

/// How far it has to turn to its own heading, -180 to 180 degrees.
fn turn_to_heading(c: &Character) -> i32 {
    wrap_signed((c.larva().heading as i32).wrapping_sub(c.rotation[1] as i32))
}

/// It turned this frame at `rate` (a turn in 4096ths a second) to the side of `by`, unless that is under `least`; `away`
/// turns it the other way.
fn turn(c: &mut Character, delta_time: i32, by: i32, least: i32, rate: i32, away: bool) {
    if least <= by.abs() {
        let step = this_frame(delta_time, rate) as i16;
        let left = if away { by < 0 } else { by > 0 };
        c.rotation[1] = if left { c.rotation[1].wrapping_add(step) } else { c.rotation[1].wrapping_sub(step) };
    }
}

/// Its own step this frame along `heading`: the speed of the animation it plays (its anim entry's duration) this frame,
/// times `scale` / `per`.
fn slide(w: &mut World, who: usize, scale: i32, per: i32, heading: i32) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    let t = table(w);
    let status = w.chars.list[who].anim.status;
    let speed = this_frame(delta_time, duration_of(w, t, status));
    let distance = speed.wrapping_mul(scale) / per;
    let st = w.chars.list[who].larva_mut();
    st.step_x = (distance.wrapping_mul(maths::sin(&data, heading)) >> 12) as i16;
    st.step_z = (distance.wrapping_mul(maths::cos(&data, heading)) >> 12) as i16;
}

/// It squeaks at its place (half loudness).
fn squeak(w: &mut World, s: &mut Services<'_>, who: usize, sound: i32) {
    let at = w.chars.list[who].position;
    requests::play_at(w, s, sound, at, LOUDNESS, 0);
}

// ---- Its frame ----------------------------------------------------------------------------------------------------------

/// A Larval Stalker's frame (larval_stalker.rs:269-291): set up when new; the frame's hits taken, its control state run,
/// its move made, its animation played, its collision shape set. Once it has run 3.5 seconds all told, it fades out (a
/// quarter a second); faded, it leaves (control state `VANISH`), marked killed in the save one time in four (always in
/// the places that say so).
pub fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        init(w, who);
    }
    take_damage(w, s, who);
    control(w, s, who);
    move_step(w, who);
    animate(w, who);
    update_shape(w, who);
    if (w.chars.list[who].larva().run_time as i32) < q12(3.5) {
        return;
    }
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    c.fade = c.fade.wrapping_add(this_frame(delta_time, q12(0.25)) as i16);
    if c.fade as i32 <= q12(1.0) {
        return;
    }
    c.fade = q12(1.0) as i16;
    c.control_state = VANISH;
    if FADED_STAY_DEAD_PLACES.contains(&w.map.name.as_str()) || roll(w, 4) == 0 {
        mark_enemy_killed(w, who);
    }
}

/// Set up new (larval_stalker.rs:860-885): loitering, standing (the idle animation from keyframe 162), 300 health, still,
/// no collision yet, its values cleared (its grab's height is its collision box's, kept), Harry's place its target.
fn init(w: &mut World, who: usize) {
    let [hx, _, hz] = w.harry.position;
    let c = &mut w.chars.list[who];
    c.control_state = LOITER;
    set_animation(c, anim(IDLE, false), 162);
    c.anim.alpha = 0;
    c.state_step = 0;
    c.health = q12(300.0);
    c.fall_speed = 0;
    c.move_speed = 0;
    c.damage = 0;
    c.push = [0; 3];
    c.shape.state = STATE_IGNORE;
    c.heading = c.rotation[1];
    *c.larva_mut() = LarvalStalker { attack_height: c.larva().attack_height, target_x: hx, target_z: hz, ..LarvalStalker::default() };
}

/// Its control state for the frame (larval_stalker.rs:298-351). It sees Harry by the room's light (lit: from 2.5 metres
/// plus 8 straight ahead; with the flashlight allowed and not dark: 3.5 plus 10; else 0.5 plus 1.5); within twice the
/// first plus the second of him, it keeps track of where he is. The frame's damage is cleared after.
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    let [hx, _, hz] = w.harry.position;
    let c = &mut w.chars.list[who];
    let to_harry = turn_to(c, hx, hz);
    let distance = length_xz(c.larva().target_x.wrapping_sub(c.position[0]), c.larva().target_z.wrapping_sub(c.position[2]));
    c.rotation[1] = wrap_signed(c.rotation[1] as i32) as i16;
    if c.anim.status as i32 >> 1 != GRAB_ATTACK {
        c.attack.phase = combat::NO_ATTACK;
    }
    let (sight, sight_step) = match light(w) {
        0 => (q12(2.5), q12(8.0)),
        FLASHLIGHT_ALLOWED => (q12(3.5), q12(10.0)),
        _ => (q12(0.5), q12(1.5)),
    };
    let c = &mut w.chars.list[who];
    let to_harry_distance = length_xz(hx.wrapping_sub(c.position[0]), hz.wrapping_sub(c.position[2]));
    if to_harry_distance < sight * 2 + sight_step {
        let st = c.larva_mut();
        st.target_x = hx;
        st.target_z = hz;
    }
    match c.control_state {
        VANISH => {
            c.move_speed = 0;
            if roll(w, 32) == 0 {
                w.chars.list[who].health = -1;
            }
        }
        WANDER => wander(w, who, sight, sight_step),
        LOITER => loiter(w, who, sight, sight_step),
        APPROACH => approach(w, s, who, distance, to_harry, sight_step),
        GRAB => grab(w, s, who, distance, to_harry),
        SCATTER => scatter(w, s, who, distance),
        WATCH => watch(w, s, who, distance, to_harry, sight_step),
        FLEE => flee(w, s, who),
        TRIP => trip(w, who),
        RECOVER => recover(w, who),
        DOWN_FRONT => down_front(w, who),
        DOWN_BACK => down_back(w, who),
        DEATH => die(w, who),
        _ => {}
    }
    let c = &mut w.chars.list[who];
    c.damage = 0;
    c.push = [0; 3];
}

/// Wanders at 0.3 metres a second (larval_stalker.rs:355-366); with a wall within a metre ahead, or one time in 64, it
/// stops to loiter; seeing Harry, it watches him.
fn wander(w: &mut World, who: usize, sight: i32, sight_step: i32) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    ease(c, delta_time, q12(1.5), q12(0.3));
    let facing = c.rotation[1];
    if wall_along(w, who, q12(1.0), facing) || roll(w, 64) == 0 {
        let c = &mut w.chars.list[who];
        c.anim.status = anim(IDLE, false) as u8;
        c.control_state = LOITER;
    }
    if sees_harry(w, who, 3, sight, sight_step) {
        let c = &mut w.chars.list[who];
        c.control_state = WATCH;
        c.anim.status = anim(IDLE, false) as u8;
        c.larva_mut().raise(NOTICED);
    }
}

/// Stands (larval_stalker.rs:370-410), now and then turning on the spot by a random angle (more often with a wall close
/// ahead) or, with none, wandering off; seeing Harry, it watches him.
fn loiter(w: &mut World, who: usize, sight: i32, sight_step: i32) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    ease(c, delta_time, q12(1.5), 0);
    if c.anim.status as i32 == anim(WALK, true) {
        let step = this_frame(delta_time, DEG_30) as i16;
        let left = c.larva().heading;
        if left > 0 {
            c.rotation[1] = c.rotation[1].wrapping_add(step);
            let after = left.wrapping_sub(step);
            c.larva_mut().heading = after;
            if after <= 0 {
                c.larva_mut().heading = 0;
                c.anim.status = anim(IDLE, false) as u8;
            }
        } else if left < 0 {
            c.rotation[1] = c.rotation[1].wrapping_sub(step);
            let after = left.wrapping_add(step);
            c.larva_mut().heading = after;
            if after >= 0 {
                c.larva_mut().heading = 0;
                c.anim.status = anim(IDLE, false) as u8;
            }
        } else {
            c.anim.status = anim(IDLE, false) as u8;
        }
    }
    if w.chars.list[who].anim.status as i32 == anim(IDLE, true) {
        let facing = w.chars.list[who].rotation[1];
        let blocked = wall_along(w, who, q12(0.6), facing);
        if (blocked && roll(w, 4) == 0) || roll(w, 32) == 0 {
            // -90 to 90 degrees.
            let angle = (w.random.next_15_bits() % 2048 - 1024) as i16;
            let c = &mut w.chars.list[who];
            c.larva_mut().heading = angle;
            c.anim.status = anim(WALK, false) as u8;
        } else if roll(w, 16) == 0 && !blocked {
            let c = &mut w.chars.list[who];
            c.control_state = WANDER;
            c.anim.status = anim(WALK, false) as u8;
        }
    }
    if sees_harry(w, who, 3, sight, sight_step) {
        let c = &mut w.chars.list[who];
        c.control_state = WATCH;
        c.anim.status = anim(IDLE, false) as u8;
        c.larva_mut().heading = 0;
        c.larva_mut().raise(NOTICED);
    }
}

/// Whether Harry comes at it, `distance` from it, fast enough to make it flee: nearer than 2 metres plus its boldness and
/// faster than 0.5 metres a second plus 1.5 for each step of boldness.
fn harry_rushes(w: &World, who: usize, distance: i32) -> bool {
    let boldness = w.chars.list[who].larva().boldness as i32;
    distance < (boldness << 12) + q12(2.0) && w.harry.move_speed > boldness * q12(1.5) + q12(0.5)
}

/// It starts fleeing with a squeak.
fn start_flee(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    c.control_state = FLEE;
    c.anim.status = anim(RUN, false) as u8;
    let st = c.larva_mut();
    st.timer = 0;
    st.lower(BLOCKED);
    squeak(w, s, who, SFX_SQUEAK);
}

/// Creeps toward where Harry is (larval_stalker.rs:434-485), `distance` away, `to_harry` the turn to face him, at 0.3
/// metres a second: having seen him, it stops to watch him within 3.5 metres less its boldness (or one time in 32).
/// Unless he rushes it (then it flees): touching him and facing him, it turns from him, or one time in 8 to a clear
/// heading near him; far off (over half `sight_step`), it turns to a clear heading toward him (a new one one time in
/// 32); blocked, it turns to its clear heading; else it turns to him, unless another holds Harry (then it watches him).
fn approach(w: &mut World, s: &mut Services<'_>, who: usize, distance: i32, to_harry: i32, sight_step: i32) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    ease(c, delta_time, q12(1.5), q12(0.3));
    let st = c.larva();
    if st.has(NOTICED)
        && c.anim.status as i32 >> 1 == WALK
        && (distance < q12(3.5) - ((st.boldness as i32) << 12) || roll(w, 32) == 0)
    {
        let c = &mut w.chars.list[who];
        c.control_state = WATCH;
        c.anim.status = anim(IDLE, false) as u8;
        c.larva_mut().lower(BLOCKED);
        return;
    }
    if harry_rushes(w, who, distance) {
        start_flee(w, s, who);
        return;
    }
    let touching = (w.chars.list[who].shape.radius as i32 + q12(0.05)) + w.harry.shape.radius as i32;
    if DEG_45 > to_harry.abs() && distance < touching {
        if roll(w, 8) == 0 {
            let st = w.chars.list[who].larva();
            let x = st.target_x.wrapping_add(roll(w, q12(1.5)));
            let z = st.target_z.wrapping_add(roll(w, q12(1.5)));
            let heading = clear_heading(w, who, q12(2.0), x, z, 4096, true) as i16;
            let c = &mut w.chars.list[who];
            c.larva_mut().heading = heading;
            let by = turn_to_heading(c);
            turn(c, delta_time, by, DEG_1_5, DEG_30, false);
        } else {
            turn(&mut w.chars.list[who], delta_time, to_harry, DEG_1_5, DEG_30, true);
        }
        return;
    }
    if (sight_step >> 1) < distance {
        if roll(w, 32) == 0 {
            let st = w.chars.list[who].larva();
            let heading = clear_heading(w, who, q12(2.0), st.target_x, st.target_z, 4096, true) as i16;
            w.chars.list[who].larva_mut().heading = heading;
        }
        let c = &mut w.chars.list[who];
        let by = turn_to_heading(c);
        turn(c, delta_time, by, DEG_1_5, DEG_30, false);
        return;
    }
    if w.chars.list[who].larva().has(BLOCKED) {
        let c = &mut w.chars.list[who];
        let by = turn_to_heading(c);
        turn(c, delta_time, by, DEG_1_5, DEG_30, false);
        if roll(w, 16) == 0 {
            w.chars.list[who].larva_mut().lower(BLOCKED);
        }
        return;
    }
    if *group_flags(w) & GROUP_HOLDING == 0 {
        turn(&mut w.chars.list[who], delta_time, to_harry, DEG_1_5, DEG_30, false);
    } else {
        let c = &mut w.chars.list[who];
        c.control_state = WATCH;
        c.anim.status = anim(IDLE, false) as u8;
    }
}

/// The grab (never entered; larval_stalker.rs:491-558): it turns to Harry and lunges at him (its grab from its middle, 90
/// degrees down); holding him, it stays on him (0.28 metres off facing him, 0.17 behind him, sliding up to 0.02 a frame)
/// and every 1.8 seconds (then one time in 8) hurts him with attack kind 52's damage (85% to 116%); it lets go, squeaking
/// and staggering back, when he breaks free.
fn grab(w: &mut World, s: &mut Services<'_>, who: usize, distance: i32, to_harry: i32) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    let harry_facing = w.harry.rotation[1];
    let c = &mut w.chars.list[who];
    turn(c, delta_time, to_harry, DEG_1_5, DEG_30, false);
    if c.larva().has(HOLDING) {
        let time = c.anim.time;
        c.larva_mut().hold_time = time;
        c.move_speed = 0;
        c.larva_mut().timer = c.larva().timer.wrapping_add(delta_time);
        if c.larva().timer > q12(1.8) && roll(w, 8) == 0 {
            squeak(w, s, who, SFX_PAIN);
            w.chars.list[who].larva_mut().timer = 0;
            if w.harry.attacker == -1 {
                w.harry.attacker = who as i32;
            }
            w.harry.attack_received = HOLD_HIT as i32;
            let base = (w.data.tables3d.attack_kinds[HOLD_HIT].damage as i32) << 12;
            let share = (w.random.next_15_bits() & 0x1F) + 0x55;
            w.harry.damage = w.harry.damage.wrapping_add(base.wrapping_mul(share) / 100);
        }
        let c = &mut w.chars.list[who];
        let facing = wrap_signed((harry_facing as i32).wrapping_sub(c.rotation[1] as i32));
        // Facing him it keeps 0.28 metres off (closing in from 0.29004, backing off under 0.27); behind him 0.17 (over
        // 0.18, under 0.16).
        let (keep, far, near) = if DEG_90 < facing.abs() {
            (q12(0.28), distance >= q12(0.29004), distance < q12(0.27))
        } else {
            (q12(0.17), distance > q12(0.18), distance < q12(0.16))
        };
        let along = c.rotation[1] as i32;
        if far {
            let gap = distance.wrapping_sub(keep).min(q12(0.02));
            let st = c.larva_mut();
            st.step_x = (gap.wrapping_mul(maths::sin(&data, along)) >> 12) as i16;
            st.step_z = (gap.wrapping_mul(maths::cos(&data, along)) >> 12) as i16;
        }
        if near {
            let gap = distance.wrapping_sub(keep).max(q12(-0.02));
            let st = c.larva_mut();
            st.step_x = (gap.wrapping_mul(maths::sin(&data, along)) >> 12) as i16;
            st.step_z = (gap.wrapping_mul(maths::cos(&data, along)) >> 12) as i16;
        }
        if w.harry.attack_received == -1 {
            *group_flags(w) &= !GROUP_HOLDING;
            let c = &mut w.chars.list[who];
            c.anim.status = anim(STUN_BACK_TO_IDLE, false) as u8;
            c.control_state = RECOVER;
            c.larva_mut().lower(HOLDING);
            c.shape.state = STATE_NPC;
            c.larva_mut().from_keyframe = 0;
            squeak(w, s, who, SFX_SQUEAK);
        } else {
            w.chars.list[who].shape.state = STATE_PLAYER;
        }
    } else {
        let touching = (c.shape.radius as i32 + q12(0.02)) + w.harry.shape.radius as i32;
        if distance < touching {
            ease(c, delta_time, q12(1.5), 0);
        }
        let from = [c.position[0], c.position[1].wrapping_add(c.larva().attack_height as i32), c.position[2]];
        let heading = c.rotation[1];
        let t = table(w);
        if combat::start_attack(w, who, t, 1, GRAB_HIT, from, heading, DEG_90 as i16) != -1 {
            let st = w.chars.list[who].larva_mut();
            st.timer = 0;
            st.raise(HOLDING);
        } else if distance > q12(0.5) {
            let c = &mut w.chars.list[who];
            c.anim.status = anim(WALK, false) as u8;
            c.control_state = APPROACH;
        }
    }
}

/// Runs off at a metre a second (larval_stalker.rs:563-587) toward a clear heading away from where Harry is (a random
/// heading when none is clear), chosen again every 0.8 seconds; fast, it trips one time in 256; far enough (4.8 metres
/// less 1.2 for each step of boldness), one time in 32 it stops to watch Harry.
fn scatter(w: &mut World, s: &mut Services<'_>, who: usize, distance: i32) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    ease(c, delta_time, q12(1.5), q12(1.0));
    if c.larva().timer == 0 {
        let st = c.larva();
        let heading = clear_heading(w, who, q12(2.0), st.target_x, st.target_z, 4096, false) as i16;
        let heading = if heading == NO_CLEAR_HEADING { (w.random.next_15_bits() % 4096) as i16 } else { heading };
        w.chars.list[who].larva_mut().heading = heading;
    }
    let c = &mut w.chars.list[who];
    c.larva_mut().timer = c.larva().timer.wrapping_add(delta_time);
    if c.larva().timer > q12(0.8) {
        c.larva_mut().timer = 0;
    }
    let by = turn_to_heading(c);
    turn(c, delta_time, by, 33, 682, false);
    let (speed, boldness) = (c.move_speed, c.larva().boldness as i32);
    if speed >= q12(0.9004) && w.random.next_15_bits() % 256 == 0 {
        start_trip(w, s, who);
    } else if q12(4.8) - boldness * q12(1.2) < distance && roll(w, 32) == 0 {
        let c = &mut w.chars.list[who];
        c.control_state = WATCH;
        c.anim.status = anim(IDLE, false) as u8;
        let st = c.larva_mut();
        st.timer = 0;
        st.heading = 0;
        st.raise(NOTICED);
    }
}

/// It trips over with a squeak.
fn start_trip(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    c.anim.status = anim(STUN_FRONT_TO_IDLE, false) as u8;
    c.control_state = TRIP;
    let st = c.larva_mut();
    st.timer = 0;
    st.from_keyframe = 0;
    squeak(w, s, who, SFX_SQUEAK);
}

/// Watches Harry (larval_stalker.rs:602-639): with a wall between them or him far off (over twice `sight_step`), it goes
/// back to loitering. Else, walking, it slows and turns to face him (30 degrees a second), standing it stops; after 5
/// seconds less its boldness, unless another holds Harry, it creeps toward him (bolder); when he rushes it, it flees.
fn watch(w: &mut World, s: &mut Services<'_>, who: usize, distance: i32, to_harry: i32, sight_step: i32) {
    let delta_time = w.clock.delta_time;
    if wall_between(w, who) || sight_step * 2 < distance {
        let c = &mut w.chars.list[who];
        c.control_state = LOITER;
        if c.anim.status as i32 >> 1 != IDLE {
            c.anim.status = anim(IDLE, false) as u8;
        }
        return;
    }
    let c = &mut w.chars.list[who];
    if DEG_1_5 <= to_harry.abs() && c.anim.status as i32 >> 1 != IDLE {
        ease(c, delta_time, q12(0.375), 0);
        // (The game compares the animation's number with a status's value: 11, the walk's number.)
        if c.anim.status as i32 >> 1 != WALK {
            c.anim.status = anim(WALK, false) as u8;
        }
        let step = this_frame(delta_time, DEG_30) as i16;
        c.rotation[1] = if to_harry > 0 { c.rotation[1].wrapping_add(step) } else { c.rotation[1].wrapping_sub(step) };
    } else {
        ease(c, delta_time, q12(1.5), 0);
        if c.anim.status as i32 >> 1 != IDLE {
            c.anim.status = anim(IDLE, false) as u8;
        }
    }
    let c = &mut w.chars.list[who];
    let timer = c.larva().timer.wrapping_add(delta_time);
    c.larva_mut().timer = timer;
    let boldness = c.larva().boldness as i32;
    if *group_flags(w) & GROUP_HOLDING == 0 && q12(5.0) - (boldness << 12) < timer {
        let c = &mut w.chars.list[who];
        c.control_state = APPROACH;
        c.anim.status = anim(WALK, false) as u8;
        let st = c.larva_mut();
        st.timer = 0;
        st.lower(NOTICED);
        if st.boldness < 2 {
            st.boldness += 1;
        }
    } else if harry_rushes(w, who, distance) {
        start_flee(w, s, who);
    }
}

/// The run time, up by `rate` of this frame, 3.5 seconds at most.
fn run_on(c: &mut Character, delta_time: i32, rate: i32) {
    let run = (c.larva().run_time as i32).wrapping_add(this_frame(delta_time, rate)) as u16;
    c.larva_mut().run_time = if run as i32 > q12(3.5) { q12(3.5) as u16 } else { run };
}

/// Flees at a metre a second (larval_stalker.rs:644-675) toward a clear heading away from where Harry is (a random one
/// when none is clear), chosen again every 0.8 seconds; its run time grows by a random part of the frame's; fast, it
/// trips one time in 64; unhurt for 5 seconds of it, one time in 64 it scatters.
fn flee(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let share = w.random.next_15_bits() & 0xFFF;
    let c = &mut w.chars.list[who];
    run_on(c, delta_time, share);
    ease(c, delta_time, q12(1.5), q12(1.0));
    if c.larva().timer == 0 {
        let st = c.larva();
        let heading = clear_heading(w, who, q12(1.5), st.target_x, st.target_z, 4096, false) as i16;
        let heading = if heading == NO_CLEAR_HEADING { (w.random.next_15_bits() & 0xFFF) as i16 } else { heading };
        w.chars.list[who].larva_mut().heading = heading;
    }
    let c = &mut w.chars.list[who];
    c.larva_mut().timer = c.larva().timer.wrapping_add(delta_time);
    if c.larva().timer > q12(0.8) {
        c.larva_mut().timer = 0;
    }
    let by = turn_to_heading(c);
    turn(c, delta_time, by, DEG_1_5, 682, false);
    if c.move_speed >= q12(0.9004) && roll(w, 64) == 0 {
        start_trip(w, s, who);
    }
    if !w.chars.list[who].larva().has(HURT) {
        let unhurt = w.chars.list[who].larva().flee_timer.wrapping_add(delta_time as u32);
        w.chars.list[who].larva_mut().flee_timer = unhurt;
        if unhurt > q12(5.0) as u32 && roll(w, 64) == 0 {
            let c = &mut w.chars.list[who];
            let st = c.larva_mut();
            st.flee_timer = 0;
            st.timer = 0;
            st.heading = 0;
            c.control_state = SCATTER;
        }
    }
}

/// Trips (larval_stalker.rs:679-696): its run time grows (0.5 to 1.0 of the frame's); it slows, slides forward in the
/// fall's keyframes 86-92, stops in 95-105; back up (idle), it flees on.
fn trip(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let share = (w.random.next_15_bits() & 0x7FF) + q12(0.5);
    let c = &mut w.chars.list[who];
    run_on(c, delta_time, share);
    ease(c, delta_time, q12(0.5), 0);
    if between(c, 86, 92) {
        let facing = c.rotation[1] as i32;
        slide(w, who, q12(0.15), q12(6.0), facing);
    }
    let c = &mut w.chars.list[who];
    if between(c, 95, 105) {
        c.move_speed = 0;
    }
    if c.anim.status as i32 >> 1 == IDLE {
        c.anim.status = anim(RUN, false) as u8;
        c.control_state = FLEE;
    }
}

/// Staggers from a hit and gets back up (larval_stalker.rs:701-727): slides forward in keyframes 86-92 and back in 41-49;
/// while it still moves at the stagger's end it plays the stagger's second version (to the end, then one time in 8 back
/// to the first); standing (idle), one time in 8 it flees.
fn recover(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    ease(c, delta_time, q12(1.5), 0);
    let facing = c.rotation[1] as i32;
    if between(c, 86, 92) {
        slide(w, who, q12(0.15), q12(6.0), facing);
    }
    if between(&w.chars.list[who], 41, 49) {
        slide(w, who, q12(0.3), q12(9.0), facing + DEG_180);
    }
    let c = &mut w.chars.list[who];
    if between(c, 95, 96) && c.move_speed != 0 {
        c.anim.status = anim(STUN_FRONT_TO_IDLE_ALT, true) as u8;
    }
    if c.anim.status as i32 == anim(STUN_FRONT_TO_IDLE_ALT, true) && c.move_speed == 0 && roll(w, 8) == 0 {
        w.chars.list[who].anim.status = anim(STUN_FRONT_TO_IDLE, true) as u8;
    }
    let c = &mut w.chars.list[who];
    if between(c, 61, 62) && c.move_speed != 0 {
        c.anim.status = anim(STUN_BACK_TO_IDLE_ALT, true) as u8;
    }
    if c.anim.status as i32 == anim(STUN_BACK_TO_IDLE_ALT, true) && c.move_speed == 0 && roll(w, 8) == 0 {
        w.chars.list[who].anim.status = anim(STUN_BACK_TO_IDLE, true) as u8;
    }
    if w.chars.list[who].anim.status as i32 >> 1 == IDLE && roll(w, 8) == 0 {
        let c = &mut w.chars.list[who];
        c.anim.status = anim(RUN, false) as u8;
        c.control_state = FLEE;
        c.larva_mut().lower(KNOCKED);
    }
}

/// Down on its front (larval_stalker.rs:732-759): slides forward in keyframes 143-151; out of health and lying, it dies
/// (marked killed). Pushed by a hit, it slows to a stop; else it crawls on (0.1 metres a second) toward a clear heading
/// away from where Harry is, chosen again every second.
fn down_front(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let facing = w.chars.list[who].rotation[1] as i32;
    if between(&w.chars.list[who], 143, 151) {
        slide(w, who, q12(0.3), q12(9.0), facing);
    }
    let c = &mut w.chars.list[who];
    if c.health == 0 && c.anim.status as i32 >> 1 == STUN_FRONT_END {
        c.control_state = DEATH;
        c.anim.status = anim(DEATH_FRONT_START, false) as u8;
        mark_enemy_killed(w, who);
    }
    let c = &mut w.chars.list[who];
    if c.larva().has(KNOCKED) {
        ease(c, delta_time, q12(1.5), 0);
        if c.move_speed == 0 {
            c.larva_mut().lower(KNOCKED);
        }
        return;
    }
    ease(c, delta_time, q12(1.5), q12(0.1));
    if c.larva().timer == 0 {
        let st = c.larva();
        let heading = clear_heading(w, who, DEG_180, st.target_x, st.target_z, 4096, false) as i16;
        w.chars.list[who].larva_mut().heading = heading;
    }
    let c = &mut w.chars.list[who];
    c.larva_mut().timer = c.larva().timer.wrapping_add(delta_time);
    if c.larva().timer > q12(1.0) {
        c.larva_mut().timer = 0;
    }
    let by = turn_to_heading(c);
    turn(c, delta_time, by, DEG_1_5, 170, false);
}

/// Down on its back (larval_stalker.rs:763-775): slides back in keyframes 121-127; targeted after the others; out of
/// health and lying, it dies (marked killed); it slows to a stop.
fn down_back(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let facing = w.chars.list[who].rotation[1] as i32;
    if between(&w.chars.list[who], 121, 127) {
        slide(w, who, q12(0.15), q12(6.0), facing + DEG_180);
    }
    let c = &mut w.chars.list[who];
    c.flags |= TARGET_LAST;
    if c.health <= 0 && c.anim.status as i32 >> 1 == STUN_BACK_END {
        c.flags &= !TARGET_LAST;
        c.control_state = DEATH;
        c.anim.status = anim(DEATH_BACK_START, false) as u8;
        mark_enemy_killed(w, who);
    }
    ease(&mut w.chars.list[who], delta_time, q12(1.5), 0);
}

/// Dead (larval_stalker.rs:779-797): unless Harry targets it, it is gone (health -1, no collision); once still on the
/// ground at the end of its death, its blood spills (once); it slows to a stop.
fn die(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let target = w.harry.target;
    let c = &mut w.chars.list[who];
    c.flags &= !TARGET_LAST;
    if c.health <= 0 && target != Some(c.id) {
        c.health = -1;
        c.shape.state = STATE_IGNORE;
    }
    if c.move_speed == 0 && c.larva().flags & (BLED | AIRBORNE) == 0 {
        let playing = c.anim.status as i32 >> 1;
        let pose = match playing {
            DEATH_FRONT_END => Some(3),
            DEATH_BACK_CONT => Some(4),
            _ => None,
        };
        if let Some(pose) = pose {
            blood::pools_under(w, who, pose, 3);
            w.chars.list[who].larva_mut().raise(BLED);
        }
    }
    ease(&mut w.chars.list[who], delta_time, q12(1.5), 0);
}

/// Its move for the frame (larval_stalker.rs:804-829): half gravity; unless a hit's push carries it, it moves along its
/// facing; moved against the map with its own step (cleared after); airborne while falling; moving but stopped dead by
/// the map, it turns to a clear heading away from where Harry is (blocked). In a frame that takes no time it is not
/// moved, so not stopped.
fn move_step(w: &mut World, who: usize) {
    let (delta_time, gravity) = (w.clock.delta_time, w.clock.gravity);
    let c = &mut w.chars.list[who];
    c.fall_speed = c.fall_speed.wrapping_add(gravity >> 1);
    if !c.larva().has(KNOCKED) {
        c.heading = c.rotation[1];
    }
    let mut stopped = false;
    if delta_time != 0 {
        let (dx, dz, [x, _, z]) = (c.larva().step_x, c.larva().step_z, c.position);
        move_character(w, who, dx, dz);
        let c = &w.chars.list[who];
        stopped = c.position[0] == x && c.position[2] == z;
    }
    let c = &mut w.chars.list[who];
    let falling = c.fall_speed != 0;
    let st = c.larva_mut();
    st.step_z = 0;
    st.step_x = 0;
    if falling {
        st.raise(AIRBORNE);
    } else {
        st.lower(AIRBORNE);
    }
    if c.move_speed > 0 && stopped {
        let st = c.larva();
        let heading = clear_heading(w, who, q12(1.0), st.target_x, st.target_z, 4096, false) as i16;
        let st = w.chars.list[who].larva_mut();
        st.heading = heading;
        st.raise(BLOCKED);
    }
}

/// Its animation for the frame (larval_stalker.rs:835-854): the staggers and falls blend from the keyframe the hit chose
/// (its from keyframe plus each animation's first), the run plays at its speed (32 keyframes a metre); then it is played
/// by its anim table's entry for its status, written into as they play.
fn animate(w: &mut World, who: usize) {
    let t = table(w);
    let c = &w.chars.list[who];
    let status = c.anim.status as usize;
    let from = c.larva().from_keyframe as i32;
    let speed = c.move_speed;
    let entry = &mut w.chars.map_anims[t][status];
    match status {
        10 => entry.end_keyframe = (from + 41) as i16,
        11 => entry.start_keyframe = (from + 41) as i16,
        14 => entry.end_keyframe = (from + 121) as i16,
        15 => entry.start_keyframe = (from + 121) as i16,
        12 => entry.end_keyframe = (from + 86) as i16,
        13 => entry.start_keyframe = (from + 86) as i16,
        16 => entry.end_keyframe = (from + 143) as i16,
        17 => entry.start_keyframe = (from + 143) as i16,
        25 => entry.duration = Duration::Constant(((speed as i64 * q12(32.0) as i64) >> 12) as i32),
        _ => {}
    }
    let info = w.chars.map_anims[t][status];
    play_animation(w, who, info);
}

/// The frame's hits, alive (larval_stalker.rs:894-953): a cry, hurt; the health taken (down to 0); pushed by the hit plus
/// its own move (the push over 2.4, falling likewise), carried along it; Harry's place its target. Down on the ground, a
/// hit plays the fall's next part. Else, by the side it is hit from (Harry within 90 degrees of its facing: from the
/// front), over 100 health it staggers (`RECOVER`; a stagger under way picks up where it is), at 100 or less it falls on
/// its back or front (marked killed one time in 8). Its heading and timer start over.
fn take_damage(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &w.chars.list[who];
    if c.damage <= 0 || c.health <= 0 {
        return;
    }
    squeak(w, s, who, SFX_PAIN);
    let data = w.data.clone();
    let [hx, _, hz] = w.harry.position;
    let c = &mut w.chars.list[who];
    c.larva_mut().raise(HURT);
    c.health = c.health.wrapping_sub(c.damage).max(0);
    let (speed, heading) = (c.move_speed, c.heading as i32);
    c.push[0] = c.push[0].wrapping_add(speed.wrapping_mul(maths::sin(&data, heading)) >> 12);
    c.push[2] = c.push[2].wrapping_add(speed.wrapping_mul(maths::cos(&data, heading)) >> 12);
    c.move_speed = (length_xz(c.push[0], c.push[2]) << 12) / q12(2.4);
    c.fall_speed = (c.push[1] << 12) / q12(2.4);
    c.heading = maths::atan2(c.push[0], c.push[2]) as i16;
    let st = c.larva_mut();
    st.raise(KNOCKED);
    st.target_x = hx;
    st.target_z = hz;
    match c.control_state {
        DOWN_FRONT => {
            if c.anim.status as i32 >> 1 == STUN_FRONT_END {
                c.larva_mut().to_keyframe = -1;
                c.anim.status = anim(STUN_FRONT_CONT, false) as u8;
            }
        }
        DOWN_BACK => {
            if c.anim.status as i32 >> 1 == STUN_BACK_END {
                c.larva_mut().to_keyframe = -1;
                c.anim.status = anim(STUN_BACK_RECOIL, false) as u8;
            }
        }
        _ => {
            let front = turn_to(c, hx, hz).abs() < DEG_90;
            if c.health > q12(100.0) {
                c.control_state = RECOVER;
                if front {
                    stagger_back(c);
                } else {
                    stagger_front(c);
                }
            } else {
                if roll(w, 8) == 0 {
                    mark_enemy_killed(w, who);
                }
                let c = &mut w.chars.list[who];
                if front {
                    fall_back(c);
                    c.control_state = DOWN_BACK;
                } else {
                    fall_front(c);
                    c.control_state = DOWN_FRONT;
                }
            }
        }
    }
    let st = w.chars.list[who].larva_mut();
    st.heading = 0;
    st.timer = 0;
}

/// Hit from the front over 100 health: it staggers back, from where its stagger has got to (keyframes 41-65: no change;
/// 66-78 pick their place in the stagger back, one keyframe back at 71 and 77).
fn stagger_back(c: &mut Character) {
    let offset = (keyframe(c) - 41) as i16;
    if between(c, 41, 65) {
    } else if between(c, 66, 72) {
        c.larva_mut().to_keyframe = offset;
        if offset == 30 {
            c.anim.time = c.anim.time.wrapping_sub(q12(1.0));
        }
        c.anim.status = anim(STUN_BACK_TO_IDLE, false) as u8;
        c.larva_mut().from_keyframe = (76 - keyframe(c)) as i16;
    } else if between(c, 73, 74) {
        c.larva_mut().to_keyframe = offset;
        c.anim.status = anim(STUN_BACK_TO_IDLE, false) as u8;
        c.larva_mut().from_keyframe = 5;
    } else if between(c, 75, 78) {
        c.larva_mut().to_keyframe = offset;
        if offset == 36 {
            c.anim.time = c.anim.time.wrapping_sub(q12(1.0));
        }
        c.anim.status = anim(STUN_BACK_TO_IDLE, false) as u8;
        c.larva_mut().from_keyframe = (79 - keyframe(c)) as i16;
    } else {
        c.larva_mut().from_keyframe = 0;
        c.anim.status = anim(STUN_BACK_TO_IDLE, false) as u8;
    }
}

/// Hit from behind over 100 health: it staggers forward, from where its stagger has got to (86-104: no change; 105-118
/// pick their place).
fn stagger_front(c: &mut Character) {
    let offset = (keyframe(c) - 86) as i16;
    if between(c, 86, 104) {
    } else if between(c, 105, 118) {
        c.anim.status = anim(STUN_FRONT_TO_IDLE, false) as u8;
        c.larva_mut().to_keyframe = offset;
        c.larva_mut().from_keyframe = (7 - ((keyframe(c) - 104) >> 1)) as i16;
    } else {
        c.larva_mut().from_keyframe = 0;
        c.anim.status = anim(STUN_FRONT_TO_IDLE, false) as u8;
    }
}

/// Hit from the front at 100 health or less: it falls on its back, from where its stagger has got to.
fn fall_back(c: &mut Character) {
    let offset = (keyframe(c) - 41) as i16;
    if between(c, 41, 51) {
        c.anim.status = anim(STUN_BACK_START, false) as u8;
        let st = c.larva_mut();
        st.from_keyframe = offset;
        st.to_keyframe = offset;
    } else if between(c, 52, 65) {
        c.larva_mut().to_keyframe = offset;
        c.anim.status = anim(STUN_BACK_END, false) as u8;
    } else if between(c, 66, 72) {
        c.larva_mut().to_keyframe = offset;
        if offset == 30 {
            c.anim.time = c.anim.time.wrapping_sub(q12(1.0));
        }
        c.anim.status = anim(STUN_BACK_START, false) as u8;
        c.larva_mut().from_keyframe = (76 - keyframe(c)) as i16;
    } else if between(c, 73, 74) {
        c.anim.status = anim(STUN_BACK_START, false) as u8;
        let st = c.larva_mut();
        st.to_keyframe = offset;
        // (The game wrote these two to the animation's time, its own slip; as its stagger back does, to the blend.)
        st.from_keyframe = 5;
    } else if between(c, 75, 78) {
        c.larva_mut().to_keyframe = offset;
        if offset == 36 {
            c.anim.time = c.anim.time.wrapping_sub(q12(1.0));
        }
        c.anim.status = anim(STUN_BACK_START, false) as u8;
        c.larva_mut().from_keyframe = (79 - keyframe(c)) as i16;
    } else if c.anim.status as i32 >> 1 != STUN_BACK_START {
        c.larva_mut().from_keyframe = 0;
        c.anim.status = anim(STUN_BACK_START, false) as u8;
    }
}

/// Hit from behind at 100 health or less: it falls on its front, from where its stagger has got to.
fn fall_front(c: &mut Character) {
    let offset = (keyframe(c) - 86) as i16;
    if between(c, 86, 96) {
        c.anim.status = anim(STUN_FRONT_START, false) as u8;
        let st = c.larva_mut();
        st.from_keyframe = offset;
        st.to_keyframe = offset;
    } else if between(c, 97, 104) {
        c.larva_mut().to_keyframe = offset;
        c.anim.status = anim(STUN_FRONT_END, false) as u8;
    } else if between(c, 105, 118) {
        c.anim.status = anim(STUN_FRONT_START, false) as u8;
        c.larva_mut().to_keyframe = offset;
        c.larva_mut().from_keyframe = (7 - ((keyframe(c) - 104) >> 1)) as i16;
    } else {
        if c.anim.status as i32 >> 1 != STUN_FRONT_START {
            c.larva_mut().from_keyframe = 0;
        }
        c.anim.status = anim(STUN_FRONT_START, false) as u8;
    }
}

/// The row of the stagger back's keyframes for keyframe `k` of its animations (the stagger's 25 keyframes, two held).
fn back_index(k: i32) -> i32 {
    if k < 15 {
        k - (k >= 11) as i32
    } else if k - 24 >= 0 {
        k - 10
    } else {
        14
    }
}

/// The row of the stagger forward's keyframes for keyframe `k` past 14.
fn front_index(k: i32) -> i32 {
    k - 7 - (k >= 23) as i32 - (k >= 24) as i32
}

/// Its collision shape for the frame (larval_stalker.rs:1085-1218): between the keyframe tables of its animations, by the
/// animation's time or from the keyframes a hit chose; the grab's set by hand; then its offsets turned by its heading.
fn update_shape(w: &mut World, who: usize) {
    let data = w.data.clone();
    let tables = data.maps.map(&w.map.name).and_then(|m| m.kind_tables(CHARACTER));
    let tables = tables.unwrap_or_else(|| panic!("the running place {} holds no Larval Stalker tables", w.map.name));
    let t = |name: &str, row: i32| keyframe_at(tables, name, row);
    let c = &mut w.chars.list[who];
    let (from, to) = (c.larva().from_keyframe as i32, c.larva().to_keyframe as i32);
    let k = keyframe(c);
    match c.anim.status as i32 {
        4 => {
            if to == -1 {
                set_shape(c, t("lying_back", 1));
            } else if to == -2 {
                blend_shape(c, t("fall_back_end", 0), t("back_end", 0));
            } else {
                blend_shape(c, t("stagger_back", back_index(to)), t("back_end", 0));
            }
        }
        7 | 37 => {
            let a = if k > 24 && k < 30 { 0 } else { 1 };
            let b = if k > 23 && k < 29 { 0 } else { 1 };
            blend_shape(c, t("lying_back", a), t("lying_back", b));
        }
        5 | 6 | 28 | 29 | 36 => set_shape(c, t("lying_back", 1)),
        8 => blend_shape(c, t("lying_front", 0), t("dead_front", 0)),
        9 | 26 | 27 => set_shape(c, t("dead_front", 0)),
        10 => {
            if from == 0 {
                set_shape(c, t("stagger_back", 0));
            } else {
                let a = if to - 24 >= 0 { to - 10 } else { 14 };
                blend_shape(c, t("stagger_back", a), t("stagger_back", from));
            }
        }
        11 | 31 => {
            let rel = k - 41;
            let (a, b) = if rel < 15 {
                (rel - (rel >= 11) as i32, (k - 40) - (rel >= 10) as i32)
            } else {
                (if k - 65 >= 0 { k - 51 } else { 14 }, if k - 64 >= 0 { k - 50 } else { 14 })
            };
            blend_shape(c, t("stagger_back", a), t("stagger_back", b));
        }
        12 => {
            if from == 0 {
                set_shape(c, t("stagger_front", 0));
            } else {
                blend_shape(c, t("stagger_front", front_index(to)), t("stagger_front", from));
            }
        }
        13 | 33 => {
            let rel = k - 86;
            let (a, b) = if rel < 15 {
                (rel.min(8), (k - 85).min(8))
            } else {
                (
                    (k - 93) - (rel >= 23) as i32 - (rel >= 24) as i32,
                    (k - 92) - (rel >= 22) as i32 - (rel >= 23) as i32 - (rel >= 33) as i32,
                )
            };
            blend_shape(c, t("stagger_front", a), t("stagger_front", b));
        }
        14 => {
            if from == 0 {
                set_shape(c, t("fall_back", 0));
            } else {
                blend_shape(c, t("stagger_back", back_index(to)), t("fall_back", from));
            }
        }
        15 => {
            c.larva_mut().to_keyframe = -2;
            let rel = k - 121;
            let a = (rel - (rel > 10) as i32).min(15);
            let b = (rel + (rel < 10) as i32).min(15);
            blend_shape(c, t("fall_back", a), t("fall_back", b));
        }
        16 => {
            if from == 0 {
                set_shape(c, t("fall_front", 0));
            } else {
                let a = if to < 15 { to.min(8) } else { front_index(to) };
                blend_shape(c, t("stagger_front", a), t("fall_front", from));
            }
        }
        17 => {
            c.larva_mut().to_keyframe = -2;
            blend_shape(c, t("fall_front", (k - 143).min(7)), t("fall_front", (k - 142).min(7)));
        }
        18 => {
            if to == -1 {
                set_shape(c, t("lying_front", 0));
            } else if to == -2 {
                blend_shape(c, t("fall_front_end", 0), t("lying_front", 0));
            } else {
                let a = if to < 15 { to.min(8) } else { to - 7 };
                blend_shape(c, t("stagger_front", a), t("lying_front", 0));
            }
        }
        19 | 34 | 35 => set_shape(c, t("lying_front", 0)),
        20 | 21 => set_shape(c, t("standing", 0)),
        22..=25 => set_shape(c, t("walking", 0)),
        2 | 3 => {
            let s = &mut c.shape;
            s.top = q12(-0.72) as i16;
            s.height = q12(-0.2) as i16;
            s.eyes = q12(-0.66) as i16;
            s.radius = q12(0.12) as i16;
            s.box_z = q12(0.02) as i16;
            s.outer_radius = q12(0.11) as i16;
            s.bottom = 0;
            s.cylinder_x = 0;
            s.cylinder_z = 0;
            s.box_x = 0;
            c.larva_mut().attack_height = q12(-0.59) as i16;
        }
        _ => {}
    }
    turn_shape_offsets(&data, c);
}

#[cfg(test)]
mod tests;
