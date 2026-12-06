// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Creeper, the giant cockroach: the same code in every place that holds it (map1_s02, map1_s03, map3_s01, map3_s02,
//! map3_s05, map5_s00), each copy on its own place's tables, one place's difference as data (`NO_STATIC_PLACES`).
//!
//! It waits (`IDLE`), chirping now and then; a leader's chirp sets the idle chirpers near it chirping back. Seeing or
//! noticing Harry, or alerted, it scuttles at the place it keeps to (`WALK`): his place while it sees him, else back
//! home for a leader. Close to him and facing him it bites (`ATTACK`, one Creeper at a time). A hit pushes it along
//! the hit: a stunned one dies, a running one falls stunned and dies; else it is stunned (`STUN`, 20 health), facing
//! Harry on its back, facing away running on.
//!
//! Each frame (`update`): set up when new; in frames that take time the frame's hits taken, the control state run and
//! the move made; its animation played; its collision shape from its animation's keyframes.
//!
//! Its own values are its `Creeper` (its character's kind state, `KindState::Creeper`); what the place's Creepers share
//! is the `Shared` (`Chars`' field `creepers`); its anim table is the place's named "creeper"; its collision shapes are
//! the place's converted tables (`Map::kind_tables`), which its code reads on past a table's end (`keyframe_at`).
//!
//! Facts: the translation's actor/enemy/creeper.rs:1-848 (Version 1's is the same code). Every number here is the
//! game's own, in its 4.12 (`q12`) and turns (`deg`); the only thing left out is what the console ran out of: the six
//! character places (the whole list here).

use engine::Services;
use engine::named::Value;

use super::enemy::{anim, approach, deg, group_flags, play_animation, q12, roll, set_animation, set_shape, this_frame};
use super::{Character, KindState, NO_RADIO_STATIC, mark_enemy_killed, npc, with_space};
use crate::World;
use crate::anim::Duration;
use crate::combat;
use crate::effects::blood;
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::maths::{self, farther_xz, wrap_signed};
use crate::physics::movement::{blend_shape, harry_noticed, move_character, turn_shape_offsets};
use crate::physics::{STATE_2, STATE_IGNORE};
use crate::records::maps::{KindTables, ShapeKeyframe};
use crate::sound::requests;

/// Its name among the running place's anim tables and shape tables.
const CHARACTER: &str = "creeper";

/// Its kind.
const CREEPER: i32 = 11;

/// A Creeper's own values: its flags; its own step this frame (x, z: a stun's slide, added to its move and cleared); how
/// long it has scuttled toward its target without choosing a new heading; the place it keeps to; a leader's home; the
/// time since its last chirp; the heading it scuttles along; the anim status a blend starts from; its scuttling speed;
/// its bite's height above its feet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Creeper {
    pub flags: u16,
    pub step_x: i16,
    pub step_z: i16,
    pub walk_time: i32,
    pub target_x: i32,
    pub target_z: i32,
    pub home_x: i32,
    pub home_z: i32,
    pub chirp_time: i32,
    pub goal: i16,
    pub from_status: i16,
    pub speed: u16,
    pub attack_height: i16,
}

/// What the place's Creepers share: how many have still to answer a leader's chirp (a leader chirps only when none has).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shared {
    pub unanswered: i8,
}

impl Character {
    /// Its Creeper's values (all cleared while it has none yet).
    fn cr(&self) -> Creeper {
        match self.kind_state {
            KindState::Creeper(st) => st,
            _ => Creeper::default(),
        }
    }

    /// Its Creeper's values to change (made, all cleared, when it has none yet).
    fn cr_mut(&mut self) -> &mut Creeper {
        if !matches!(self.kind_state, KindState::Creeper(_)) {
            self.kind_state = KindState::Creeper(Creeper::default());
        }
        match &mut self.kind_state {
            KindState::Creeper(st) => st,
            _ => unreachable!("made a Creeper's just above"),
        }
    }
}

impl Creeper {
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

/// Its values on the named line (`creeper.<value>`).
pub(super) fn named(st: &Creeper, put: &mut dyn FnMut(&str, Value)) {
    for (name, n) in [
        ("creeper.flags", st.flags as i64),
        ("creeper.step_x", st.step_x as i64),
        ("creeper.step_z", st.step_z as i64),
        ("creeper.walk_time", st.walk_time as i64),
        ("creeper.target_x", st.target_x as i64),
        ("creeper.target_z", st.target_z as i64),
        ("creeper.home_x", st.home_x as i64),
        ("creeper.home_z", st.home_z as i64),
        ("creeper.chirp_time", st.chirp_time as i64),
        ("creeper.goal", st.goal as i64),
        ("creeper.from_status", st.from_status as i64),
        ("creeper.speed", st.speed as i64),
        ("creeper.attack_height", st.attack_height as i64),
    ] {
        put(name, Value::Int(n));
    }
}

/// What they share, on the named line (`creepers.<value>`).
pub(super) fn named_shared(shared: &Shared, put: &mut dyn FnMut(String, Value)) {
    put("creepers.unanswered".into(), Value::Int(shared.unanswered as i64));
}

/// Its flags: it has bitten (it keeps its heading longer); a hit's push carries it; falling; dead and still, its kill
/// counted and its blood spilt; spawned as a leader (it goes home when Harry is gone); going home; it chirps while
/// idle; a leader's chirp asks it to chirp back; set by others for one frame.
const HAS_ATTACKED: u16 = 1 << 0;
const KNOCKED: u16 = 1 << 1;
const FALLING: u16 = 1 << 2;
const BLED: u16 = 1 << 3;
const LEADER: u16 = 1 << 4;
const GOING_HOME: u16 = 1 << 5;
const CHIRPS: u16 = 1 << 6;
const ANSWERS: u16 = 1 << 7;
const ALERTED: u16 = 1 << 8;

/// Its control states.
const NONE: u8 = 0;
const IDLE: u8 = 1;
const WALK: u8 = 2;
const ATTACK: u8 = 3;
const STUN: u8 = 4;
const DAMAGE: u8 = 5;

/// Its animations.
const BITE_TO_WALK: i32 = 1;
const BITE: i32 = 2;
const DEATH_START: i32 = 3;
const RUN_STUN_GOING: i32 = 4;
const RECOIL: i32 = 5;
const STUN_LOOP: i32 = 7;
const TO_RUN: i32 = 8;
const STUNNED: i32 = 9;
const RUNNING: i32 = 10;
const WAITING: i32 = 11;
const BITE_STARTING: i32 = 12;
const WALKING: i32 = 13;
const DEATH_END: i32 = 14;
const RUN_STUN_END: i32 = 15;
const STUN_ONCE: i32 = 16;
const RUN_STUN_START: i32 = 17;

/// Its sounds: its first bite, hurt, a short chirp, a leader's chirp and its answer; all at half loudness.
const SFX_BITE: i32 = 1424;
const SFX_HURT: i32 = 1425;
const SFX_SHORT_CHIRP: i32 = 1426;
const SFX_CHIRP: i32 = 1427;
const LOUDNESS: i32 = 128;

/// Its bite's attack kind.
const BITE_ATTACK: i32 = 53;

/// Character flags: an enemy on the floor (targeted last), hit.
const ON_FLOOR: i16 = 2;
const HIT: i16 = 4;

/// The group flags' bit: one bites Harry.
const BITING_HARRY: u16 = 2;

/// What the heading search gives when no heading is clear.
const NO_CLEAR_HEADING: i32 = 4096;

/// The places whose Creepers make no radio static.
const NO_STATIC_PLACES: [&str; 1] = ["map5_s00"];

// ---- What the Larval Stalker shares with it --------------------------------------------------------------------------

/// Row `row` of the kind's shape table `name`. A kind's tables lie one after the other in the place's file, in the order
/// `tables` holds them, and the game's code reads on past a table's end (a row before it included) into its neighbours:
/// here the same.
pub(super) fn keyframe_at<'a>(tables: &'a KindTables, name: &str, row: i32) -> &'a ShapeKeyframe {
    let who = &tables.character;
    let start = tables.shapes.iter().position(|t| t.name == name).unwrap_or_else(|| panic!("no {name} shape table for {who}"));
    let before: usize = tables.shapes[..start].iter().map(|t| t.keyframes.len()).sum();
    let at = usize::try_from(before as i32 + row).unwrap_or_else(|_| panic!("{who}'s shape: row {row} of {name}, before its tables"));
    let mut left = at;
    for t in &tables.shapes {
        if left < t.keyframes.len() {
            return &t.keyframes[left];
        }
        left -= t.keyframes.len();
    }
    panic!("{who}'s shape: row {row} of {name}, past its tables");
}

/// The room's light: its dark and flashlight flags.
pub(super) fn light(w: &World) -> u8 {
    w.environment.current.preset.flags & (DARK | FLASHLIGHT_ALLOWED)
}

/// Whether the character at `who` sees Harry (physics' sight, by the room's light).
pub(super) fn sees_harry(w: &mut World, who: usize, sharpness: i32, base_range: i32, range_step: i32) -> bool {
    let light = w.environment.current.preset.flags as i32;
    with_space(w, |physics, space, _| physics.sees_harry(space, who, sharpness, base_range, range_step, light))
}

/// Whether a wall stands between the character at `who` and Harry.
pub(super) fn wall_between(w: &mut World, who: usize) -> bool {
    let harry = w.chars.list.len();
    with_space(w, |physics, space, _| physics.wall_between(space, who, harry))
}

/// Whether a wall stands within `distance` of the character at `who` along `heading`.
pub(super) fn wall_along(w: &mut World, who: usize, distance: i32, heading: i16) -> bool {
    with_space(w, |physics, space, _| physics.wall_along(space, who, distance, heading))
}

/// A heading for the character at `who` to go `distance` along with its line of sight clear, toward (`x`, `z`) or away.
pub(super) fn clear_heading(w: &mut World, who: usize, distance: i32, x: i32, z: i32, span: i16, toward: bool) -> i32 {
    with_space(w, |physics, space, random| physics.clear_heading(space, random, who, distance, x, z, span, toward))
}

/// The duration of `status`'s entry in the table `table` (0 for a variable one, as the game's own speed function is not
/// asked here).
pub(super) fn duration_of(w: &World, table: usize, status: u8) -> i32 {
    match w.chars.map_anims[table][status as usize].duration {
        Duration::Constant(d) => d,
        Duration::Variable => 0,
    }
}

// ---- Small helpers ----------------------------------------------------------------------------------------------------

/// Its anim table among the running place's.
fn table(w: &World) -> usize {
    npc::table_named(w, CHARACTER).unwrap_or_else(|| panic!("the running place {} holds no Creepers", w.map.name))
}

fn heading_to(c: &Character, x: i32, z: i32) -> i32 {
    maths::atan2(x.wrapping_sub(c.position[0]), z.wrapping_sub(c.position[2]))
}

/// How far it has to turn to face (`x`, `z`), -180 to 180 degrees.
fn turn_to(c: &Character, x: i32, z: i32) -> i32 {
    wrap_signed(heading_to(c, x, z).wrapping_sub(c.rotation[1] as i32))
}

fn distance_to(c: &Character, x: i32, z: i32) -> i32 {
    super::enemy::length_xz(x.wrapping_sub(c.position[0]), z.wrapping_sub(c.position[2]))
}

/// It turned half a turn a second toward `turn` (beyond a quarter of a frame's worth of it).
fn turn_by(c: &mut Character, delta_time: i32, turn: i32) {
    if (delta_time >> 2) + 1 < turn.abs() {
        let step = this_frame(delta_time, deg(180.0)) as i16;
        c.rotation[1] = if turn > 0 { c.rotation[1].wrapping_add(step) } else { c.rotation[1].wrapping_sub(step) };
    }
}

/// It starts scuttling, its walk timer at half a second.
fn start_walking(c: &mut Character) {
    c.control_state = WALK;
    c.anim.status = anim(WALKING, false) as u8;
    let st = c.cr_mut();
    st.walk_time = q12(0.5);
    st.chirp_time = 0;
}

// ---- Its frame ----------------------------------------------------------------------------------------------------------

/// A Creeper's frame (creeper.rs:298-310): set up when new; in frames that take time its hits taken, its control state
/// run, its move made; its animation played; its collision shape set.
pub fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        init(w, who);
    }
    if w.clock.delta_time != 0 {
        take_damage(w, s, who);
        control(w, s, who);
        move_step(w, who);
    }
    animate(w, who);
    update_shape(w, who);
}

/// Set up by its spawn's state step (creeper.rs:318-363): no other Creeper about, none has a chirp to answer. 200 health,
/// still, its values cleared (its bite's height is its collision box's, kept). Spawned as 3, 12 or 13 it waits (from
/// keyframe 94): 12 and 13 lead (home where they are), 3 and 13 chirp; any other step stays to be set up. Its own place
/// its target, its speed by the difficulty.
fn init(w: &mut World, who: usize) {
    if !w.chars.list.iter().enumerate().any(|(i, c)| i != who && c.kind == CREEPER) {
        w.chars.creepers.unanswered = 0;
    }
    let difficulty = w.save.difficulty;
    let c = &mut w.chars.list[who];
    c.health = q12(200.0);
    *c.cr_mut() = Creeper { attack_height: c.cr().attack_height, ..Creeper::default() };
    c.anim.alpha = 0;
    c.move_speed = 0;
    c.heading = c.rotation[1];
    c.shape.state = STATE_2;
    let step = c.state_step;
    if step == 3 || step == 12 || step == 13 {
        if step != 3 {
            let [x, _, z] = c.position;
            let st = c.cr_mut();
            st.raise(LEADER);
            st.home_x = x;
            st.home_z = z;
        }
        if step == 13 || step == 3 {
            c.cr_mut().raise(CHIRPS);
        }
        c.control_state = IDLE;
        set_animation(c, anim(WAITING, true), 94);
    }
    c.damage = 0;
    c.push = [0; 3];
    let [x, _, z] = c.position;
    let st = c.cr_mut();
    st.target_x = x;
    st.target_z = z;
    // 0.7 up to 0.9, 0.9 up to 1.1, 1.2 up to 1.6 (doubled).
    let (base, spread) = match difficulty {
        -1 => (q12(0.7), q12(0.2)),
        0 => (q12(0.9), q12(0.2)),
        _ => (q12(1.2), q12(0.4)),
    };
    let speed = (base + roll(w, spread)).wrapping_mul(2) as u16;
    let silent = NO_STATIC_PLACES.contains(&w.map.name.as_str());
    let c = &mut w.chars.list[who];
    c.cr_mut().speed = speed;
    if silent {
        c.flags |= NO_RADIO_STATIC;
    }
}

/// The frame's hits (creeper.rs:372-436). Hit while alive: a hurt sound, its chirp timer reset; the push, plus its own
/// motion, carries it (its speed the push's over 0.8 seconds, its heading along it give or take 1/32 of a turn).
/// Stunned (on its back or starting to run), it dies there; running or getting up, it dies (`DAMAGE`); else it is
/// stunned with 20 health (on the floor; a bite cut short lets another Creeper bite): on its back facing Harry, else
/// running on. The damage is cleared unless 200 or more of it left it alive.
fn take_damage(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &w.chars.list[who];
    if c.damage > 0 && c.health > 0 {
        let at = c.position;
        requests::play_at(w, s, SFX_HURT, at, LOUDNESS, 0);
        let data = w.data.clone();
        let c = &mut w.chars.list[who];
        c.cr_mut().chirp_time = 0;
        let (speed, heading) = (c.move_speed, c.heading as i32);
        c.push[0] = c.push[0].wrapping_add(speed.wrapping_mul(maths::sin(&data, heading)) >> 15);
        c.push[2] = c.push[2].wrapping_add(speed.wrapping_mul(maths::cos(&data, heading)) >> 15);
        let (x, z) = (c.push[0] >> 6, c.push[2] >> 6);
        let length = maths::sqrt(x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z)) as u32) as i32;
        c.move_speed = length.wrapping_shl(18) / q12(0.8);
        c.fall_speed = c.push[1].wrapping_shl(12) / q12(0.8);
        let along = maths::atan2(c.push[0], c.push[2]);
        let jitter = roll(w, 256);
        let [hx, _, hz] = w.harry.position;
        let c = &mut w.chars.list[who];
        c.heading = along.wrapping_add(jitter).wrapping_sub(128) as i16;
        c.cr_mut().raise(KNOCKED);
        let now = c.anim.status as i32;
        let active = now & 1 != 0;
        match now >> 1 {
            STUN_LOOP => {
                c.health = 0;
                c.cr_mut().from_status = anim(STUN_ONCE, true) as i16;
                c.anim.status = anim(STUN_ONCE, active) as u8;
            }
            TO_RUN => {
                c.health = 0;
                c.cr_mut().from_status = anim(RUN_STUN_START, true) as i16;
                c.anim.status = anim(RUN_STUN_START, active) as u8;
            }
            STUNNED => {
                c.health = 0;
                c.anim.status = anim(DEATH_START, false) as u8;
                c.control_state = DAMAGE;
            }
            RUNNING => {
                c.health = 0;
                c.anim.status = anim(RUN_STUN_GOING, false) as u8;
                c.control_state = DAMAGE;
            }
            _ => {
                if c.control_state == ATTACK {
                    *group_flags(w) &= !BITING_HARRY;
                }
                let c = &mut w.chars.list[who];
                c.control_state = STUN;
                c.health = q12(20.0);
                c.flags |= ON_FLOOR;
                c.anim.status = if turn_to(c, hx, hz).abs() < deg(60.0) { anim(STUN_LOOP, false) } else { anim(TO_RUN, false) } as u8;
            }
        }
    }
    let c = &mut w.chars.list[who];
    if c.damage < q12(200.0) || c.health <= 0 {
        c.damage = 0;
        c.push = [0; 3];
    }
}

/// Its control state run (creeper.rs:441-452); whoever alerted it, it is not alerted any more.
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    match w.chars.list[who].control_state {
        IDLE => idle(w, s, who),
        WALK => walk(w, who),
        ATTACK => attack(w, s, who),
        STUN => stun(w, who),
        DAMAGE => damage(w, who),
        _ => {}
    }
    w.chars.list[who].cr_mut().lower(ALERTED);
}

/// Waiting (creeper.rs:461-517): it slows to a stop (4 metres a second each second). Seeing Harry (its sight by the
/// room's light) or noticing him, it counts as hit, and while it waits it starts scuttling one frame in 8; alerted, it
/// starts scuttling. A chirper asked to answer answers one frame in 8 from 0.5 to 2.5 seconds after the last chirp; when
/// no answer is due, one frame in 512 after 4 seconds it chirps and asks the other idle chirpers within 16 metres to
/// answer, else one frame in 64 after 2 seconds a short chirp.
fn idle(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    approach(c, delta_time, q12(4.0), 0);
    let time = c.cr().chirp_time.wrapping_add(delta_time);
    c.cr_mut().chirp_time = time;
    let sees = match light(w) {
        FLASHLIGHT_ALLOWED => sees_harry(w, who, 2, q12(12.0), q12(8.0)),
        l if l == DARK | FLASHLIGHT_ALLOWED => sees_harry(w, who, 2, q12(0.8), q12(0.4)),
        _ => sees_harry(w, who, 2, q12(4.0), q12(12.0)),
    };
    let noticed = harry_noticed(w, who, 0, q12(0.5));
    if sees || noticed != 0 {
        w.chars.list[who].flags |= HIT;
        if roll(w, 8) == 0 && w.chars.list[who].anim.status as i32 == anim(WAITING, true) {
            start_walking(&mut w.chars.list[who]);
            return;
        }
    }
    let st = w.chars.list[who].cr();
    let at = w.chars.list[who].position;
    if st.has(ALERTED) {
        start_walking(&mut w.chars.list[who]);
    } else if st.has(CHIRPS) {
        if st.has(ANSWERS) {
            if roll(w, 8) == 0 && st.chirp_time > q12(0.5) && st.chirp_time < q12(2.5) {
                requests::play_at(w, s, SFX_CHIRP, at, LOUDNESS, 0);
                let st = w.chars.list[who].cr_mut();
                st.chirp_time = 0;
                st.lower(ANSWERS);
                w.chars.creepers.unanswered = w.chars.creepers.unanswered.wrapping_sub(1);
            }
        } else if w.chars.creepers.unanswered == 0 {
            if roll(w, 512) == 0 && st.chirp_time > q12(4.0) {
                requests::play_at(w, s, SFX_CHIRP, at, LOUDNESS, 0);
                w.chars.list[who].cr_mut().chirp_time = 0;
                ask_for_answers(w, who);
            } else if roll(w, 64) == 0 && st.chirp_time > q12(2.0) {
                requests::play_at(w, s, SFX_SHORT_CHIRP, at, LOUDNESS, 0);
                let time = roll(w, 4096) + q12(0.8);
                w.chars.list[who].cr_mut().chirp_time = time;
            }
        }
    }
}

/// A leader's chirp asks every other idle chirper within 16 metres to answer it, each answer owed.
fn ask_for_answers(w: &mut World, who: usize) {
    let (at, point) = (w.chars.list[who].position, w.chars.list[who].spawn_point);
    for i in 0..w.chars.list.len() {
        let other = &mut w.chars.list[i];
        if other.kind == CREEPER
            && other.spawn_point != point
            && other.cr().has(CHIRPS)
            && other.control_state == IDLE
            && !farther_xz(at, other.position, q12(16.0))
        {
            let st = other.cr_mut();
            st.chirp_time = 0;
            st.raise(ANSWERS);
            w.chars.creepers.unanswered = w.chars.creepers.unanswered.wrapping_add(1);
        }
    }
}

/// Scuttling (creeper.rs:528-606). Seeing Harry (by the room's light), noticing him or alerted, his place is its target.
/// Near its target (1.2 metres), not just after a bite and with no wall between it and Harry: Harry farther than 1.2
/// metres, a leader goes home, another waits; Harry within 0.5 metres, ahead (10 degrees), alive, free to be bitten and
/// no other Creeper biting, it bites; else it slows (fully, when he is behind it), turning to him seven frames in 8.
/// Else it speeds up to its speed and every so often (when its way ahead is blocked and Harry is off to a side, or one
/// frame in 8 after 0.5 seconds, 2 after a bite) heads for its target along a clear line, turning to that heading.
fn walk(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let [hx, _, hz] = w.harry.position;
    let to_harry = turn_to(&w.chars.list[who], hx, hz);
    let off = to_harry.abs();
    let sees = match light(w) {
        FLASHLIGHT_ALLOWED => sees_harry(w, who, 0, q12(12.0), q12(8.0)),
        l if l == DARK | FLASHLIGHT_ALLOWED => sees_harry(w, who, 2, q12(0.8), q12(0.4)),
        0 => sees_harry(w, who, 1, q12(4.0), q12(12.0)),
        _ => false,
    };
    if sees || harry_noticed(w, who, 0, q12(0.5)) != 0 || w.chars.list[who].cr().has(ALERTED) {
        let st = w.chars.list[who].cr_mut();
        st.target_x = hx;
        st.target_z = hz;
        st.lower(GOING_HOME);
    }
    let c = &w.chars.list[who];
    let harry_distance = distance_to(c, hx, hz);
    let target_distance = distance_to(c, c.cr().target_x, c.cr().target_z);
    if target_distance < q12(1.2) && !c.cr().has(HAS_ATTACKED) && !wall_between(w, who) {
        if harry_distance > q12(1.2) {
            let c = &mut w.chars.list[who];
            if c.cr().flags & (LEADER | GOING_HOME) == LEADER {
                let st = c.cr_mut();
                st.raise(GOING_HOME);
                st.target_x = st.home_x;
                st.target_z = st.home_z;
            } else {
                c.control_state = IDLE;
                c.anim.status = anim(WAITING, false) as u8;
                c.cr_mut().walk_time = 0;
            }
        } else if *group_flags(w) & BITING_HARRY == 0
            && !w.harry.frozen
            && harry_distance < q12(0.5)
            && off < deg(10.0)
            && w.harry.health > 0
        {
            *group_flags(w) |= BITING_HARRY;
            let c = &mut w.chars.list[who];
            c.control_state = ATTACK;
            c.anim.status = anim(BITE_STARTING, false) as u8;
            c.cr_mut().walk_time = 0;
        } else {
            let c = &mut w.chars.list[who];
            if off >= deg(90.0) {
                approach(c, delta_time, q12(4.0), 0);
            } else {
                let target = (c.cr().speed as i32).wrapping_mul(deg(90.0) - off) >> 10;
                approach(c, delta_time, q12(1.5), target);
            }
            if (delta_time >> 2) + 1 < off && roll(w, 8) != 0 {
                turn_by(&mut w.chars.list[who], delta_time, to_harry);
            }
        }
    } else {
        let c = &mut w.chars.list[who];
        approach(c, delta_time, q12(1.5), c.cr().speed as i32);
        let walked = c.cr().walk_time.wrapping_add(delta_time);
        c.cr_mut().walk_time = walked;
        let bitten = c.cr().has(HAS_ATTACKED);
        let goal = c.cr().goal;
        if (off > deg(10.0) && wall_along(w, who, q12(1.0), goal))
            || (roll(w, 8) == 0 && ((!bitten && walked > q12(0.5)) || (bitten && walked > q12(2.0))))
        {
            let c = &mut w.chars.list[who];
            if c.cr().walk_time > q12(2.0) {
                c.cr_mut().lower(HAS_ATTACKED);
            }
            let (x, z) = (c.cr().target_x, c.cr().target_z);
            let heading = clear_heading(w, who, q12(1.2), x, z, 4096, true);
            let c = &mut w.chars.list[who];
            if heading == NO_CLEAR_HEADING {
                c.cr_mut().goal = c.rotation[1];
            } else {
                let st = c.cr_mut();
                st.goal = heading as i16;
                st.walk_time = 0;
            }
        }
        let c = &mut w.chars.list[who];
        let turn = wrap_signed((c.cr().goal as i32).wrapping_sub(c.rotation[1] as i32));
        turn_by(c, delta_time, turn);
    }
}

/// Biting (creeper.rs:617-683). With a wall between it and Harry it scuttles again (no longer biting). Starting the bite
/// (12, then 2, and keyframes 4 to 7) it slows to a stop within 0.4 metres of Harry (16 metres a second each second),
/// else eases to half its speed (6 a second each second), and turns to him half a turn a second (beyond a quarter of a
/// frame's worth; at once when that close). Else it slows (2 a second each second), and in keyframes 9 and 10 it bites:
/// its attack from the middle of its box, aimed at Harry's feet from 0.4 metres up, the first bite's sound, and every
/// Creeper within 16 metres alerted. Back to scuttling (13), it heads for Harry again.
fn attack(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    if wall_between(w, who) {
        *group_flags(w) &= !BITING_HARRY;
        let c = &mut w.chars.list[who];
        c.control_state = WALK;
        c.anim.status = anim(WALKING, false) as u8;
        return;
    }
    let [hx, hy, hz] = w.harry.position;
    let c = &mut w.chars.list[who];
    let status = c.anim.status as i32;
    let keyframe = c.anim.time >> 12;
    if status >> 1 == BITE_STARTING || status == anim(BITE, false) || (4..=7).contains(&keyframe) {
        if distance_to(c, hx, hz) < q12(0.4) {
            approach(c, delta_time, q12(16.0), 0);
        } else {
            approach(c, delta_time, q12(6.0), c.cr().speed as i32 / 2);
        }
        let turn = turn_to(c, hx, hz);
        if (delta_time >> 2) + 1 < turn.abs() {
            let step = this_frame(delta_time, q12(0.5)) as i16;
            c.rotation[1] = if turn > 0 { c.rotation[1].wrapping_add(step) } else { c.rotation[1].wrapping_sub(step) };
        } else {
            c.rotation[1] = heading_to(c, hx, hz) as i16;
        }
        c.attack.phase = combat::STARTED;
        return;
    }
    approach(c, delta_time, q12(2.0), 0);
    if (9..=10).contains(&keyframe) {
        let from = [c.position[0], c.position[1].wrapping_add(c.cr().attack_height as i32), c.position[2]];
        let feet = hy.wrapping_add(w.harry.shape.bottom as i32).wrapping_sub(c.position[1].wrapping_add(c.shape.bottom as i32));
        let tilt = maths::atan2(q12(0.4), feet) as i16;
        let heading = c.rotation[1];
        let at = c.position;
        let t = table(w);
        combat::start_attack(w, who, t, 1, BITE_ATTACK, from, heading, tilt);
        if !w.chars.list[who].cr().has(HAS_ATTACKED) {
            requests::play_at(w, s, SFX_BITE, at, LOUDNESS, 0);
        }
        w.chars.list[who].cr_mut().raise(HAS_ATTACKED);
        for i in 0..w.chars.list.len() {
            let other = &mut w.chars.list[i];
            if other.kind == CREEPER && !farther_xz(at, other.position, q12(16.0)) {
                other.cr_mut().raise(ALERTED);
            }
        }
    } else if status >> 1 == WALKING {
        *group_flags(w) &= !BITING_HARRY;
        let c = &mut w.chars.list[who];
        c.control_state = WALK;
        c.cr_mut().walk_time = 0;
        let heading = clear_heading(w, who, q12(4.8), hx, hz, 4096, false);
        let c = &mut w.chars.list[who];
        c.cr_mut().goal = heading as i16;
        c.attack.phase = combat::NO_ATTACK;
    }
}

/// Stunned (creeper.rs:698-722). On its back (7, playing) it turns a twelfth of a turn a second until it faces away from
/// the way it was heading, and slides backward: its animation's speed over 9 keyframes in keyframes 50 to 59, else a
/// tenth of it over 4. Once it plays a death or the running stun's end (3, 4, 14, 15) it is dying (`DAMAGE`).
fn stun(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    let t = table(w);
    let status = w.chars.list[who].anim.status;
    let speed = duration_of(w, t, status);
    let c = &mut w.chars.list[who];
    if status as i32 == anim(STUN_LOOP, true) {
        let away = (c.heading as i32).wrapping_add(deg(180.0));
        if c.rotation[1] as i32 != wrap_signed(away) {
            let step = this_frame(delta_time, deg(30.0)) as i16;
            let turn = wrap_signed(away.wrapping_sub(c.rotation[1] as i32));
            c.rotation[1] = if turn > 0 { c.rotation[1].wrapping_add(step) } else { c.rotation[1].wrapping_sub(step) };
        }
        let along = ((speed as i64 * delta_time as i64) >> 12) as i32;
        let distance = if (50..=59).contains(&(c.anim.time >> 12)) { along / 9 } else { along.wrapping_mul(q12(0.1)) / q12(4.0) };
        let back = (c.rotation[1] as i32).wrapping_add(deg(180.0));
        let st = c.cr_mut();
        st.step_x = (distance.wrapping_mul(maths::sin(&data, back)) >> 12) as i16;
        st.step_z = (distance.wrapping_mul(maths::cos(&data, back)) >> 12) as i16;
    }
    if matches!(status as i32 >> 1, DEATH_START | RUN_STUN_GOING | DEATH_END | RUN_STUN_END) {
        c.control_state = DAMAGE;
    }
}

/// Dying (creeper.rs:728-742): no longer an enemy on the floor. Dead and not Harry's target, it is laid to rest (health
/// -1, no collision). Once still and on the ground, once: its kill counted and its blood spilt (the pool of its pose).
fn damage(w: &mut World, who: usize) {
    let target = w.harry.target;
    let c = &mut w.chars.list[who];
    c.flags &= !ON_FLOOR;
    if c.health == 0 && target != Some(c.id) {
        c.health = -1;
        c.shape.state = STATE_IGNORE;
    }
    if c.move_speed == 0 && c.cr().flags & (FALLING | BLED) == 0 {
        c.cr_mut().raise(BLED);
        let pose = if c.anim.status as i32 == anim(DEATH_END, true) { anim(RECOIL, false) } else { anim(RECOIL, true) };
        mark_enemy_killed(w, who);
        blood::pools_under(w, who, pose, 5);
    }
}

/// Its move for the frame (creeper.rs:749-768): it falls (a quarter of gravity); knocked, it slows (4 metres a second
/// each second), else it moves along its facing; then against the map with its own step (cleared); falling while its
/// fall speed is not 0; its facing kept within a turn.
fn move_step(w: &mut World, who: usize) {
    let (delta_time, gravity) = (w.clock.delta_time, w.clock.gravity);
    let c = &mut w.chars.list[who];
    c.fall_speed = c.fall_speed.wrapping_add(gravity >> 2);
    if c.cr().has(KNOCKED) {
        approach(c, delta_time, q12(4.0), 0);
    } else {
        c.heading = c.rotation[1];
    }
    let (dx, dz) = (c.cr().step_x, c.cr().step_z);
    move_character(w, who, dx, dz);
    let c = &mut w.chars.list[who];
    let falling = c.fall_speed != 0;
    let st = c.cr_mut();
    st.step_z = 0;
    st.step_x = 0;
    if falling {
        st.raise(FALLING);
    } else {
        st.lower(FALLING);
    }
    c.rotation[1] = wrap_signed(c.rotation[1] as i32) as i16;
}

/// Its animation played by its anim table's entry for its status (creeper.rs:773-778), its skeleton placed where it is.
fn animate(w: &mut World, who: usize) {
    let t = table(w);
    let status = w.chars.list[who].anim.status as usize;
    let info = w.chars.map_anims[t][status];
    play_animation(w, who, info);
}

/// Its collision shape for the frame, from its animation (creeper.rs:784-848): a still's keyframe, or blended from the
/// keyframes the animation is between (blending into an animation: from the one it was in); then its offsets turned by
/// its heading.
fn update_shape(w: &mut World, who: usize) {
    let data = w.data.clone();
    let tables = data.maps.map(&w.map.name).and_then(|m| m.kind_tables(CHARACTER));
    let tables = tables.unwrap_or_else(|| panic!("the running place {} holds no Creeper tables", w.map.name));
    let t = |name: &str, row: i32| keyframe_at(tables, name, row);
    let c = &mut w.chars.list[who];
    let from = c.cr().from_status as i32;
    let keyframe = c.anim.time >> 12;
    match c.anim.status as i32 {
        2 => blend_shape(c, t("biting", 0), t("bite_to_walk", 0)),
        3 => {
            c.cr_mut().from_status = anim(BITE_TO_WALK, true) as i16;
            blend_shape(c, t("bite_to_walk", keyframe), t("bite_to_walk", keyframe + 1));
        }
        4 => blend_shape(c, t("bite_start", 0), t("biting", 0)),
        5 => {
            set_shape(c, t("biting", 0));
            c.cr_mut().attack_height = q12(-0.16) as i16;
        }
        6 => {
            let start = if from == anim(STUN_ONCE, true) { "stun_once_start" } else { "stunned" };
            blend_shape(c, t(start, 0), t("dead", 0));
        }
        7 | 28 | 29 => set_shape(c, t("dead", 0)),
        8 => {
            let start = if from == anim(RUN_STUN_START, true) { "run_stun_start" } else { "running" };
            blend_shape(c, t(start, 0), t("dead_after_run", 0));
        }
        9 | 30 | 31 => set_shape(c, t("dead_after_run", 0)),
        14 | 32 => set_shape(c, t("stun", 0)),
        15 | 33 => {
            // The stun's keyframes 9 to 12 share three shapes.
            let k = keyframe - 50;
            let past = |n: i32| (k >= n) as i32;
            let at = k - past(10) - past(11) - past(12);
            let next = k + 1 - past(9) - past(10) - past(11);
            blend_shape(c, t("stun", at), t("stun", next));
        }
        16 | 34 => set_shape(c, t("to_run", 0)),
        17 | 35 => {
            let k = keyframe - 64;
            blend_shape(c, t("to_run", k), t("to_run", k + 1));
        }
        18 => blend_shape(c, t("stun_once_start", 0), t("stunned", 0)),
        19 => set_shape(c, t("stunned", 0)),
        20 => blend_shape(c, t("run_stun_start", 0), t("running", 0)),
        21 => set_shape(c, t("running", 0)),
        22 => blend_shape(c, t("walking", 0), t("waiting", 0)),
        23 => {
            c.cr_mut().from_status = anim(WAITING, true) as i16;
            set_shape(c, t("waiting", 0));
        }
        24 => blend_shape(c, t("walking", 0), t("bite_start", 0)),
        25 => set_shape(c, t("bite_start", 0)),
        26 => {
            if from == anim(WAITING, true) {
                blend_shape(c, t("waiting", 0), t("walking", 0));
            } else if from == anim(BITE_TO_WALK, true) {
                blend_shape(c, t("bite_to_walk", 0), t("walking", 0));
            } else {
                set_shape(c, t("walking", 0));
            }
        }
        27 => set_shape(c, t("walking", 0)),
        _ => {}
    }
    turn_shape_offsets(&data, c);
}

#[cfg(test)]
mod tests;
