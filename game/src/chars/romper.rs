// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Romper, the hunched ape, as every copy of the game's code runs it: map2_s02, map4_s02, map5_s01 and map6_s00, the
//! same code in each, each place's tables its own file's (the anim table, the collision-shape keyframes and the strides;
//! `Map::kind_tables`). Its rule is here once; what a place differs by is that data.
//!
//! It wanders about where it started (`walk`: a new spot up to 5 metres from home each time it nears the last), its pace
//! rising and falling with its stride (`stride`). Seeing or noticing Harry it breaks into a run from the foot it is on: it
//! runs at him (`run`), hopping along its stride (`run_stride`), creeps round what blocks its way (`creep`), and near him
//! leaps onto him (`leap`), holds on biting (`hold_harry`), lets go (`let_go`) and lingers (`linger`) until it notices him
//! again. A hit costs it health and makes it cry out; while it is tough (over 200 health, 400 on hard) it turns toward
//! Harry and a walk or a run turns into a run start (`start_run`); the first time it is weaker than that it falls stunned
//! (`stunned`), and with no health left it dies there (`dying`).
//!
//! Each frame (`update`): the frame's hits (`take_damage`), its control state (`control`), its move (`move_step`) and its
//! collision shape from its animation's keyframes (`update_shape`); its animation played, its body bent into its turns
//! (`animate`); its sounds (`sounds`). The hold is frame-locked with Harry's pinned states: its leap's attack (54) puts
//! him in them (his `holders`), and while they start they play his animation by its own animation's time.
//!
//! Each Romper's own values are its `Romper` (`KindState::Romper`); what a place's Rompers share is its `Shared` (the run's
//! pace) and `enemy::group_flags`. Its anim table is the running map's table named `romper`, written as they play.
//!
//! Facts: the translation's actor/enemy/romper.rs:41-1562, actor/player/map_side.rs:319-362 (Harry's half of the landing).
//!
//! Every fixed number here is the game's own: its health, ranges, timers, keyframes, speeds and sounds, the Rompers' bits
//! of the group flags, the 1.67-metre reach of its run's look ahead (6826), the landing's grip offset. The 24 keyframes a
//! second the run's pace starts at is the value each copy's file holds there, before a Romper has run.

use engine::Services;
use engine::named::Value;

use super::enemy::{self, anim, approach, deg, length_xz, q12, roll, set_animation, set_shape, this_frame};
use super::{Character, KindState, mark_enemy_killed, npc, with_space};
use crate::anim::{self, Duration, Pose};
use crate::combat;
use crate::effects::blood::{self, Who};
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::maths::{self, Order, Transform, wrap_signed};
use crate::physics::movement::{blend_shape, harry_noticed, turn_shape_offsets};
use crate::physics::{GROUND_NONE, STATE_IGNORE, STATE_NPC};
use crate::records::maps::{KindTables, ShapeKeyframe};
use crate::sound::requests;
use crate::{GameData, PlayState, World};

/// A place's anim table and tables for it, by name.
const CHARACTER: &str = "romper";

/// A Romper's own values: its flags; its heading at the end of last frame and how far its body is bent; how much its pace
/// changes (4.12 a second); the heading it turns to (`NO_HEADING`: none, after a hit); how far into its walk's or run's
/// cycle its stride has counted; its own step this frame (x, z); the place it walks to; how far into its bite it is; its
/// home; the keyframe its next animation starts at (from that animation's first); how long it has run without sensing
/// Harry (4096ths of a second); whether this footfall of each foot has sounded; until it may cry out again, until its
/// roar sounds again; a bite's sound asked for; until its next breath; `timer`, cleared when its control state changes
/// (while it creeps, the time left on its heading: below 0, counting up, after a wall turned it; after a leap, the time
/// since); how fast it slows on Harry after a leap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Romper {
    pub flags: i32,
    pub last_heading: i16,
    pub bend: i16,
    pub pace_change: i16,
    pub goal: i16,
    pub stride_time: i32,
    pub step_x: i16,
    pub step_z: i16,
    pub target_x: i32,
    pub target_z: i32,
    pub bite_time: i32,
    pub home_x: i32,
    pub home_z: i32,
    pub start_keyframe: u8,
    pub lost_time: u16,
    pub step_sounded: u8,
    pub other_step_sounded: u8,
    pub cry_timer: i16,
    pub roar_timer: i16,
    pub bite_cue: u8,
    pub breath_timer: i16,
    pub timer: i32,
    pub landing_brake: i32,
}

/// A Romper's values before it is first set up: all cleared.
const CLEARED: Romper = Romper {
    flags: 0,
    last_heading: 0,
    bend: 0,
    pace_change: 0,
    goal: 0,
    stride_time: 0,
    step_x: 0,
    step_z: 0,
    target_x: 0,
    target_z: 0,
    bite_time: 0,
    home_x: 0,
    home_z: 0,
    start_keyframe: 0,
    lost_time: 0,
    step_sounded: 0,
    other_step_sounded: 0,
    cry_timer: 0,
    roar_timer: 0,
    bite_cue: 0,
    breath_timer: 0,
    timer: 0,
    landing_brake: 0,
};

impl Character {
    /// Its Romper's values (all cleared while it has none yet).
    fn romper(&self) -> &Romper {
        match &self.kind_state {
            KindState::Romper(st) => st,
            _ => &CLEARED,
        }
    }

    /// Its Romper's values to change (made, all cleared, when it has none yet).
    fn romper_mut(&mut self) -> &mut Romper {
        if !matches!(self.kind_state, KindState::Romper(_)) {
            self.kind_state = KindState::Romper(CLEARED);
        }
        match &mut self.kind_state {
            KindState::Romper(st) => st,
            _ => unreachable!("made a Romper's just above"),
        }
    }
}

impl Romper {
    fn has(&self, flag: i32) -> bool {
        self.flags & flag != 0
    }

    fn raise(&mut self, flag: i32) {
        self.flags |= flag;
    }

    fn lower(&mut self, flag: i32) {
        self.flags &= !flag;
    }
}

/// What the place's Rompers share: the pace of the run and of its turns (keyframes a second, 4.12; the run's stride writes
/// it, the anim table's entries read it as they play).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shared {
    pub run_pace: i32,
}

impl Default for Shared {
    fn default() -> Self {
        Shared { run_pace: RUN_PACE }
    }
}

/// A Romper's values on the named line (`romper.<value>`).
pub(super) fn named(st: &Romper, put: &mut dyn FnMut(&str, Value)) {
    for (name, n) in [
        ("romper.flags", st.flags as i64),
        ("romper.last_heading", st.last_heading as i64),
        ("romper.bend", st.bend as i64),
        ("romper.pace_change", st.pace_change as i64),
        ("romper.goal", st.goal as i64),
        ("romper.stride_time", st.stride_time as i64),
        ("romper.step_x", st.step_x as i64),
        ("romper.step_z", st.step_z as i64),
        ("romper.target_x", st.target_x as i64),
        ("romper.target_z", st.target_z as i64),
        ("romper.bite_time", st.bite_time as i64),
        ("romper.home_x", st.home_x as i64),
        ("romper.home_z", st.home_z as i64),
        ("romper.start_keyframe", st.start_keyframe as i64),
        ("romper.lost_time", st.lost_time as i64),
        ("romper.step_sounded", st.step_sounded as i64),
        ("romper.other_step_sounded", st.other_step_sounded as i64),
        ("romper.cry_timer", st.cry_timer as i64),
        ("romper.roar_timer", st.roar_timer as i64),
        ("romper.bite_cue", st.bite_cue as i64),
        ("romper.breath_timer", st.breath_timer as i64),
        ("romper.timer", st.timer as i64),
        ("romper.landing_brake", st.landing_brake as i64),
    ] {
        put(name, Value::Int(n));
    }
}

/// What the place's Rompers share, on the named line (`rompers.<value>`).
pub(super) fn named_shared(shared: &Shared, put: &mut dyn FnMut(String, Value)) {
    put("rompers.run_pace".into(), Value::Int(shared.run_pace as i64));
}

/// Its flags: falling; dead, its blood has started pooling; it has fallen stunned once (it never does again); its run has
/// picked its heading for this stride; it leapt, and leaps no more until 1.8 seconds or 1.8 metres on; its bite on Harry
/// is under way; hit this frame (its cry); its run has passed a footfall; its leap's sound has played; it leapt onto
/// Harry (while it holds him it keeps to his height, else it sinks to the ground); it holds the Rompers' attack on him.
const FALLING: i32 = 1 << 0;
const BLED: i32 = 1 << 1;
const STUNNED: i32 = 1 << 2;
const HEADED: i32 = 1 << 3;
const LEAPT: i32 = 1 << 4;
const BITING: i32 = 1 << 6;
const HURT: i32 = 1 << 7;
const RUNNING: i32 = 1 << 8;
const LEAP_SOUNDED: i32 = 1 << 9;
const ON_HARRY: i32 = 1 << 10;
const ATTACKING: i32 = 1 << 11;

/// Its control states: none (to be set up), lingering, walking, running at Harry, creeping round what blocks it, leaping, a
/// run's start after a hit, stunned, dying, a state no one enters, holding onto Harry, letting go.
const NONE: u8 = 0;
const LINGER: u8 = 1;
const WALK: u8 = 2;
const RUN: u8 = 3;
const CREEP: u8 = 4;
const LEAP: u8 = 5;
const TO_RUN: u8 = 6;
const STUN: u8 = 7;
const DYING: u8 = 8;
const HOLD: u8 = 10;
const LET_GO: u8 = 11;

/// Its animations: the leap's run-up; landing to stand; landing running; standing (roaring); the stun's end; the walk's
/// turn into the run from the right foot and the left (their ends); letting go of Harry; down from the stun; the stun's
/// fall; the grab (where it lingers); the run's loop; the creep; the walk; the turns' starts; the run's start; the creep's
/// way back to the run.
const RUN_UP: i32 = 2;
const LAND_STAND: i32 = 3;
const ROARING: i32 = 5;
const STUN_END: i32 = 6;
const TO_RUN_RIGHT: i32 = 7;
const TO_RUN_LEFT: i32 = 8;
const RELEASE: i32 = 9;
const STUN_DOWN: i32 = 10;
const STUN_FALL: i32 = 11;
const GRAB: i32 = 12;
const RUN_LOOP: i32 = 13;
const CREEP_LOOP: i32 = 14;
const WALKING: i32 = 15;
const TO_RUN_RIGHT_START: i32 = 17;
const TO_RUN_LEFT_START: i32 = 18;
const RUN_START: i32 = 19;
const CREEP_TO_RUN: i32 = 20;

/// The anim statuses whose entries' durations the game reads for its steps: the walk's turn into the run, the stun.
const TO_RUN_STATUS: usize = anim(TO_RUN_RIGHT, true) as usize;
const STUN_STATUS: usize = anim(STUN_FALL, true) as usize;

/// Its sounds: its cry, its roar, a bite, its leap, its breath, a footfall.
const SFX_CRY: i32 = 1400;
const SFX_ROAR: i32 = 1401;
const SFX_BITE: i32 = 1402;
const SFX_LEAP: i32 = 1403;
const SFX_BREATH: i32 = 1404;
const SFX_FOOTSTEP: i32 = 1405;

/// The attack its leap makes, and the attack kind whose damage its bite does.
const LEAP_ATTACK: i32 = 54;
const BITE_ATTACK: usize = 55;

/// The bits of the group flags a Romper attacking Harry holds.
const GROUP_ATTACK: u16 = 1 | 2;

/// The character flags a run's start sets, and that it holds while down from a stun.
const HIT: i16 = 4;
const STILL: i16 = 2;

/// The difficulties.
const EASY: i32 = -1;
const NORMAL: i32 = 0;
const HARD: i32 = 1;

/// What the heading searches give when no heading is clear (and a hit leaves in its goal).
const NO_HEADING: i16 = 4096;

/// The bone its body bends at.
const SPINE: usize = 2;

/// The run's pace (keyframes a second, 4.12) before a Romper has run: what each copy's file holds there.
const RUN_PACE: i32 = q12(24.0);

/// How far its run looks ahead for what blocks it.
const LOOK_AHEAD: i32 = 6826;

/// Its sight (a range and a step, by the room's light: lit with no flashlight, by flashlight, dark): while it walks or
/// lingers, and while it runs or creeps.
const CALM_SIGHT: [(i32, i32); 3] = [(q12(1.8), q12(4.0)), (q12(3.0), q12(7.0)), (q12(1.0), q12(1.0))];
const RUN_SIGHT: [(i32, i32); 3] = [(q12(2.5), q12(6.0)), (q12(3.0), q12(8.0)), (q12(0.8), q12(2.0))];

// ---- Small helpers ----------------------------------------------------------------------------------------------------

/// `a` * `b` >> 12 on the 64-bit product.
fn mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// `a` / `b` toward zero, as the game divides (a zero divisor gives what the console's divide gives: -1 or 1, never asked
/// by the game's own values).
fn div(a: i32, b: i32) -> i32 {
    if b == 0 {
        return if a < 0 { 1 } else { -1 };
    }
    a.wrapping_div(b)
}

/// The animation's keyframe now.
fn keyframe(c: &Character) -> i32 {
    c.anim.time >> 12
}

/// Its anim status.
fn status(c: &Character) -> i32 {
    c.anim.status as i32
}

/// Clears the frame's damage and push.
fn clear_damage(c: &mut Character) {
    c.damage = 0;
    c.push = [0; 3];
}

/// `timer` (4096ths of a second) counted down by the frame's time, stopping at 0.
fn count_down(timer: i16, delta_time: i32) -> i16 {
    timer.wrapping_sub(delta_time as i16).max(0)
}

/// The running map's anim table for the Romper (it runs only where the place holds one).
fn table(w: &World) -> usize {
    npc::table_named(w, CHARACTER).unwrap_or_else(|| panic!("the running map {} has no Romper's anim table", w.map.name))
}

/// The running map's Romper's tables (it runs only where the place holds them).
fn tables<'a>(data: &'a GameData, w: &World) -> &'a KindTables {
    data.maps
        .map(&w.map.name)
        .and_then(|m| m.kind_tables(CHARACTER))
        .unwrap_or_else(|| panic!("the running map {} has no Romper's tables", w.map.name))
}

/// Keyframe `row` of a shape table (past its end only on an animation's last keyframe, where its weight is 0: there the
/// row after the last is the last, as the file's next table is never weighed).
fn row(keyframes: &[ShapeKeyframe], row: i32) -> &ShapeKeyframe {
    &keyframes[(row.max(0) as usize).min(keyframes.len() - 1)]
}

/// The duration the anim table's entry `status` holds.
fn duration_of(w: &World, status: usize) -> i32 {
    match w.chars.map_anims[table(w)][status].duration {
        Duration::Constant(d) => d,
        Duration::Variable => 0,
    }
}

/// Whether it sees Harry, by the room's light (`ranges`: lit, by flashlight, dark).
fn sees_by_light(w: &mut World, who: usize, sharpness: i32, ranges: [(i32, i32); 3]) -> bool {
    let light = w.environment.current.preset.flags;
    let (base, step) = match light & (DARK | FLASHLIGHT_ALLOWED) {
        0 => ranges[0],
        FLASHLIGHT_ALLOWED => ranges[1],
        _ => ranges[2],
    };
    with_space(w, |physics, space, _| physics.sees_harry(space, who, sharpness, base, step, light as i32))
}

/// Whether its line of `distance` along `heading` is blocked.
fn blocked_along(w: &mut World, who: usize, distance: i32, heading: i16) -> bool {
    with_space(w, |physics, space, _| physics.blocked_along(space, who, distance, heading))
}

/// A clear heading of `distance` toward (or, not `toward`, away from) the point (`x`, `z`) (`span`: the fan searched).
fn clear_heading(w: &mut World, who: usize, distance: i32, x: i32, z: i32, span: i16, toward: bool) -> i16 {
    with_space(w, |physics, space, random| physics.clear_heading(space, random, who, distance, x, z, span, toward)) as i16
}

/// Whether a wall stands between it and Harry.
fn wall_between(w: &mut World, who: usize) -> bool {
    let harry = w.chars.list.len();
    with_space(w, |physics, space, _| physics.wall_between(space, who, harry))
}

/// Its heading turned by `step` to the side of `off`.
fn turn(c: &mut Character, off: i32, step: i32) {
    let step = step as i16;
    c.rotation[1] = if off > 0 { c.rotation[1].wrapping_add(step) } else { c.rotation[1].wrapping_sub(step) };
}

/// Its heading turned toward `goal` by `step` while more than `slack` off it, else onto it; whether it got there.
fn turn_toward(c: &mut Character, goal: i16, slack: i32, step: i32) -> bool {
    let off = wrap_signed(goal as i32 - c.rotation[1] as i32);
    if slack < off.abs() {
        turn(c, off, step);
        false
    } else {
        c.rotation[1] = goal;
        true
    }
}

/// Slowed by 15 metres a second, to no less than 0 (from a speed below 0 too).
fn slow_down(c: &mut Character, delta_time: i32) {
    c.move_speed = c.move_speed.wrapping_sub(this_frame(delta_time, q12(15.0))).max(0);
}

/// Falling, its speed eases toward 0 by three times itself plus 3 a second; else it slows down.
fn ease_off(c: &mut Character, delta_time: i32) {
    if c.romper().has(FALLING) {
        let rate = mul(c.move_speed, q12(3.0)) + q12(3.0);
        approach(c, delta_time, rate, 0);
    } else {
        slow_down(c, delta_time);
    }
}

/// Its own step this frame: `distance` (kept to 16 bits) along its heading.
fn step_ahead(data: &GameData, c: &mut Character, distance: i32) {
    let distance = distance as i16 as i32;
    let heading = c.rotation[1] as i32;
    let st = c.romper_mut();
    st.step_x = (distance.wrapping_mul(maths::sin(data, heading)) >> 12) as i16;
    st.step_z = (distance.wrapping_mul(maths::cos(data, heading)) >> 12) as i16;
}

/// Where Harry will be: his place plus his speed along his heading times `lead` (4096ths of a second, the 64-bit product;
/// not `precise`: half a second, halving the 32-bit product).
fn harry_ahead(w: &World, lead: i32, precise: bool) -> (i32, i32) {
    let h = &w.harry;
    let along = |trig: i32| {
        let along = h.move_speed.wrapping_mul(trig) >> 12;
        if precise { mul(along, lead) } else { along >> 1 }
    };
    let (sin, cos) = (maths::sin(&w.data, h.heading as i32), maths::cos(&w.data, h.heading as i32));
    (h.position[0].wrapping_add(along(sin)), h.position[2].wrapping_add(along(cos)))
}

/// Its target is Harry's place or ahead of him, its time without sensing him cleared.
fn track(c: &mut Character, x: i32, z: i32) {
    let st = c.romper_mut();
    st.target_x = x;
    st.target_z = z;
    st.lost_time = 0;
}

/// The Rompers' attack on Harry is over.
fn end_group_attack(w: &mut World) {
    *enemy::group_flags(w) &= !GROUP_ATTACK;
}

// ---- Each frame -------------------------------------------------------------------------------------------------------

/// A Romper's frame: set up when new; else, when the frame takes time, the frame's hits, its control state, its move and
/// its collision shape. Then its animation and its sounds.
pub fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        init(w, who);
    } else if w.clock.delta_time != 0 {
        take_damage(w, who);
        control(w, s, who);
        move_step(w, who);
        update_shape(w, who);
    }
    animate(w, who);
    sounds(w, s, who);
}

/// A new Romper set up: 450 health, less up to 112.5 on easy, more on normal, 675 to 900 on hard; an NPC's collision, its
/// values cleared; walking from keyframe 147 (the walk's first) at its slowest, its heading its goal; its own place its
/// home and its target.
fn init(w: &mut World, who: usize) {
    let base = q12(450.0);
    let health = match w.save.difficulty {
        EASY => base - roll(w, q12(112.5)),
        NORMAL => base + roll(w, q12(112.5)),
        _ => mul(roll(w, q12(0.5)) + q12(1.5), base),
    };
    let c = &mut w.chars.list[who];
    c.anim.alpha = 0;
    c.health = health;
    c.shape.state = STATE_NPC;
    c.heading = c.rotation[1];
    *c.romper_mut() = CLEARED;
    c.control_state = WALK;
    set_animation(c, anim(WALKING, true), 147);
    c.romper_mut().pace_change = 6;
    c.romper_mut().goal = c.rotation[1];
    c.move_speed = 89;
    clear_damage(c);
    let [x, _, z] = c.position;
    let st = c.romper_mut();
    (st.home_x, st.target_x) = (x, x);
    (st.home_z, st.target_z) = (z, z);
}

/// The frame's hits. Alive with no ground under it and 4 to 8 metres down, it takes 3000 damage (fallen out of the world).
/// A hit on it alive costs it that much health (down to 0) and makes it cry out. Tough (over 200 health, 400 on hard),
/// Harry's place becomes its target and it turns toward him; walking or running, it starts a run toward him from the foot
/// it is on (the run's first keyframes go straight on), grabbing or creeping it starts one from the right foot. Weaker,
/// the first time, it falls stunned. The goal is then dropped, the damage cleared; a Romper that changed state while
/// attacking Harry lets the others attack.
fn take_damage(w: &mut World, who: usize) {
    let [harry_x, _, harry_z] = w.harry.position;
    if w.chars.list[who].health > 0 {
        let [x, y, z] = w.chars.list[who].position;
        let ground = with_space(w, |physics, space, _| physics.ground_at(space, x, z));
        if ground.kind as i32 == GROUND_NONE && roll(w, q12(4.0)) + q12(4.0) < y {
            w.chars.list[who].damage = q12(3000.0);
        }
    }
    let tough = if w.save.difficulty == HARD { q12(400.0) } else { q12(200.0) };
    let c = &mut w.chars.list[who];
    if c.damage == 0 || c.health <= 0 {
        clear_damage(c);
        return;
    }
    let before = c.control_state;
    c.health = c.health.wrapping_sub(c.damage).max(0);
    c.romper_mut().raise(HURT);
    if tough < c.health {
        let toward = maths::atan2(harry_x.wrapping_sub(c.position[0]), harry_z.wrapping_sub(c.position[2])) as i16;
        let st = c.romper_mut();
        st.target_x = harry_x;
        st.target_z = harry_z;
        st.lost_time = 0;
        st.goal = toward;
        let now = status(c);
        if now == anim(RUN_LOOP, false) || now == anim(RUN_LOOP, true) {
            if now == anim(RUN_LOOP, false) {
                c.anim.time = q12(109.0);
            }
            let k = keyframe(c) - 109;
            c.anim.status = if k <= 0 {
                anim(TO_RUN_RIGHT, false)
            } else if k < 7 {
                anim(TO_RUN_LEFT_START, true)
            } else if k < 11 {
                anim(TO_RUN_LEFT, false)
            } else if k > 17 {
                anim(TO_RUN_RIGHT, false)
            } else {
                anim(TO_RUN_RIGHT_START, true)
            } as u8;
            if c.anim.status & 1 == 0 {
                c.control_state = TO_RUN;
            }
        } else if now == anim(WALKING, false) || now == anim(WALKING, true) {
            if now == anim(WALKING, false) {
                c.anim.time = q12(147.0);
            }
            let k = keyframe(c) - 147;
            c.anim.status = if !(2..10).contains(&k) { anim(TO_RUN_RIGHT, false) } else { anim(TO_RUN_LEFT, false) } as u8;
            c.control_state = TO_RUN;
        } else if now >> 1 == GRAB || now >> 1 == CREEP_LOOP {
            c.control_state = TO_RUN;
            c.anim.status = anim(TO_RUN_RIGHT, false) as u8;
        }
    } else if !c.romper().has(STUNNED) {
        c.control_state = STUN;
        c.anim.status = anim(STUN_FALL, false) as u8;
        c.romper_mut().raise(STUNNED);
    }
    c.romper_mut().lost_time = 0;
    c.romper_mut().goal = NO_HEADING;
    clear_damage(c);
    if before != c.control_state && c.romper().has(ATTACKING) {
        c.romper_mut().lower(ATTACKING);
        end_group_attack(w);
    }
}

/// Its control state (outside the leap its attack is over); a new state starts with `timer` 0.
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    if c.control_state != LEAP {
        c.attack.phase = combat::NO_ATTACK;
    }
    let state = c.control_state;
    match state {
        LINGER => linger(w, who),
        WALK => walk(w, who),
        RUN => run(w, who),
        CREEP => creep(w, who),
        LEAP => leap(w, s, who),
        TO_RUN => start_run(w, who),
        STUN => stunned(w, who),
        DYING => dying(w, who),
        HOLD => hold_harry(w, who),
        LET_GO => let_go(w, who),
        // State 9, which no state enters, does nothing; none other reaches here.
        _ => {}
    }
    let c = &mut w.chars.list[who];
    if c.control_state != state {
        c.romper_mut().timer = 0;
    }
}

/// Walking. It turns toward its goal (30 degrees a second); facing it, or blocked a metre ahead, and off its target's line
/// by more than 15 degrees, one frame in 16 it picks a clear heading toward the target. Near its target (a metre) it picks
/// a new one up to 5 metres from home. Its pace follows its stride. Seeing Harry (by the room's light) or, but on easy,
/// noticing him, mid-walk it starts its run from the foot it is on (and counts as hit).
fn walk(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    let c = &mut w.chars.list[who];
    let goal = c.romper().goal;
    let off = wrap_signed(goal as i32 - c.rotation[1] as i32);
    if ((delta_time / 3) >> 3) + 1 < off.abs() {
        turn(c, off, this_frame(delta_time, deg(30.0)));
    } else {
        c.rotation[1] = goal;
    }
    let (heading, goal) = (c.rotation[1], c.romper().goal);
    if heading == goal || blocked_along(w, who, q12(1.0), heading) {
        let c = &w.chars.list[who];
        let (tx, tz) = (c.romper().target_x, c.romper().target_z);
        let toward = maths::atan2(tx.wrapping_sub(c.position[0]), tz.wrapping_sub(c.position[2]));
        let off = wrap_signed(c.rotation[1] as i32 - toward);
        if off.abs() > deg(15.0) && roll(w, 16) == 0 {
            let clear = clear_heading(w, who, q12(1.0), tx, tz, 4096, true);
            w.chars.list[who].romper_mut().goal = clear;
        }
    }
    let c = &w.chars.list[who];
    let (tx, tz) = (c.romper().target_x, c.romper().target_z);
    if length_xz(c.position[0].wrapping_sub(tx), c.position[2].wrapping_sub(tz)) < q12(1.0) {
        let distance = roll(w, q12(5.0)) as i16 as i32;
        let along = roll(w, 4096);
        let st = w.chars.list[who].romper_mut();
        st.target_x = st.home_x.wrapping_add(distance.wrapping_mul(maths::sin(&data, along)) >> 12);
        st.target_z = st.home_z.wrapping_add(distance.wrapping_mul(maths::cos(&data, along)) >> 12);
    }
    // The stride first, then the change it may have reset.
    let change = stride(w, who);
    let c = &mut w.chars.list[who];
    c.romper_mut().pace_change = (c.romper().pace_change as i32).wrapping_add(change) as i16;
    c.move_speed = c.move_speed.wrapping_add(c.romper().pace_change as i32);
    let mut senses = sees_by_light(w, who, 1, CALM_SIGHT) as u32;
    if w.save.difficulty != EASY {
        senses = senses.wrapping_add(harry_noticed(w, who, 0, q12(0.15)) as u32);
    }
    let c = &mut w.chars.list[who];
    if senses != 0 && status(c) == anim(WALKING, true) {
        c.anim.status = anim(RUN_START, false) as u8;
        let k = keyframe(c);
        c.romper_mut().start_keyframe = if k > 148 && k < 157 { 7 } else { 18 };
        c.flags |= HIT;
    }
}

/// Lingering, after its run lost Harry: it slows (15 metres a second) to a stop. Seeing Harry (by the room's light, as it
/// walks) or, but on easy, noticing him, or 1 time in 4096, once its grab plays, it walks again.
fn linger(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let mut senses = sees_by_light(w, who, 1, CALM_SIGHT) as i32;
    if w.save.difficulty != EASY {
        senses = senses.wrapping_add(harry_noticed(w, who, 0, q12(0.4)));
    }
    slow_down(&mut w.chars.list[who], delta_time);
    if status(&w.chars.list[who]) == anim(GRAB, true) && (roll(w, 4096) == 0 || senses != 0) {
        let c = &mut w.chars.list[who];
        c.control_state = WALK;
        c.anim.status = anim(WALKING, false) as u8;
    }
}

/// Running at Harry. Its speed follows its run's stride (the stride first, then the change it may have reset). Seeing Harry
/// (by the room's light) or, but on easy, noticing him, its target is half a second ahead of him (time without sensing him
/// counted, else cleared). On the hop's keyframes (112 to 114, 121 to 126) it readies its next heading; it picks one once a
/// frame has passed since, once a stride: straight at the target when it has not just leapt, the target farther than 8
/// times the angle off it, within 60 degrees and 6 metres and no wall between it and Harry; else a clear heading toward the
/// target (0.94 to 1.06 times the distance less 0.2, kept to 0.2 to 2.5; 2.5 when it just leapt, a heading away). Lost for
/// over a second, 1 time in 16, it lingers; blocked ahead (up to 1.67 metres), no clear heading (it turns about), or too
/// near for its turn, off the run's last keyframes (115 to 120) it creeps. It turns 90 degrees a second, up to three times,
/// onto its heading. 1.8 seconds or 1.8 metres after a leap it may leap again. With Harry alive, not frozen, in play and no
/// Romper attacking him, on the ground, 0.3 to 3.2 metres off at about his height (less than 1 above, 1.2 below) and within
/// 30 degrees of facing him, it leaps.
fn run(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    // The stride first, then the change it may have reset.
    let change = run_stride(w, who);
    let c = &mut w.chars.list[who];
    c.romper_mut().pace_change = (c.romper().pace_change as i32).wrapping_add(change) as i16;
    c.move_speed = c.move_speed.wrapping_add(c.romper().pace_change as i32);
    let mut senses = sees_by_light(w, who, 0, RUN_SIGHT) as i32;
    if w.save.difficulty != EASY {
        senses |= harry_noticed(w, who, 0, q12(0.2));
    }
    if senses != 0 {
        let (x, z) = harry_ahead(w, 0, false);
        track(&mut w.chars.list[who], x, z);
    } else {
        let st = w.chars.list[who].romper_mut();
        st.lost_time = st.lost_time.wrapping_add(delta_time as u16);
    }
    let c = &mut w.chars.list[who];
    let k = keyframe(c);
    if (112..=114).contains(&k) || (121..=126).contains(&k) {
        c.romper_mut().lower(HEADED | RUNNING);
        return;
    }
    if !c.romper().has(RUNNING) {
        c.romper_mut().raise(RUNNING);
        return;
    }
    let (tx, tz) = (c.romper().target_x, c.romper().target_z);
    let distance = length_xz(c.position[0].wrapping_sub(tx), c.position[2].wrapping_sub(tz));
    let walled = wall_between(w, who);
    if !w.chars.list[who].romper().has(HEADED) {
        w.chars.list[who].romper_mut().raise(HEADED);
        pick_run_heading(w, &data, who, distance, walled);
    }
    let c = &mut w.chars.list[who];
    for _ in 0..3 {
        let goal = c.romper().goal;
        if turn_toward(c, goal, (delta_time >> 3) + 1, this_frame(delta_time, deg(90.0))) {
            break;
        }
    }
    if c.romper().has(LEAPT) {
        let st = c.romper_mut();
        st.timer = st.timer.wrapping_add(delta_time);
        if distance > q12(1.8) || st.timer > q12(1.8) {
            st.timer = 0;
            st.lower(LEAPT);
        }
    }
    if w.harry.health <= 0 || w.harry.frozen {
        return;
    }
    if w.states.play_state != PlayState::Gameplay || *enemy::group_flags(w) & GROUP_ATTACK != 0 {
        return;
    }
    let [harry_x, harry_y, harry_z] = w.harry.position;
    let c = &w.chars.list[who];
    let above = c.position[1].wrapping_sub(harry_y);
    if c.fall_speed != 0
        || distance <= q12(0.3)
        || distance >= q12(3.2)
        || above >= q12(1.0)
        || above <= q12(-1.2)
        || c.romper().has(LEAPT)
    {
        return;
    }
    let to_harry = maths::atan2(harry_x.wrapping_sub(c.position[0]), harry_z.wrapping_sub(c.position[2]));
    let off = wrap_signed(to_harry - c.rotation[1] as i32).abs();
    if off < deg(30.0) {
        let c = &mut w.chars.list[who];
        c.control_state = LEAP;
        c.anim.status = anim(RUN_UP, false) as u8;
        c.attack.phase = combat::STARTED;
        c.romper_mut().raise(LEAPT | ATTACKING);
        *enemy::group_flags(w) |= GROUP_ATTACK;
    }
}

/// Its run's heading for this stride (see `run`), and whether to linger or creep.
fn pick_run_heading(w: &mut World, data: &GameData, who: usize, distance: i32, walled: bool) {
    let c = &w.chars.list[who];
    let (tx, tz) = (c.romper().target_x, c.romper().target_z);
    let heading = c.rotation[1];
    let toward = maths::atan2(tx.wrapping_sub(c.position[0]), tz.wrapping_sub(c.position[2])) as i16;
    let off = wrap_signed(toward as i32 - heading as i32).abs() as i16;
    let turn_room = mul(off as i32 * 2, q12(4.0));
    let leapt = c.romper().has(LEAPT);
    let goal = if !leapt && turn_room < distance {
        if (off as i32) < deg(60.0) && distance < q12(6.0) && !walled {
            toward
        } else {
            let reach = distance.wrapping_sub(q12(0.2)).min(q12(2.5)).max(q12(0.2));
            let reach = mul(roll(w, 512) + 0xF00, reach);
            clear_heading(w, who, reach, tx, tz, 4096, true)
        }
    } else {
        let reach = mul(roll(w, 512) + 0xF00, q12(2.5));
        clear_heading(w, who, reach, tx, tz, 4096, false)
    };
    w.chars.list[who].romper_mut().goal = goal;
    let look = if goal == toward { distance.min(LOOK_AHEAD) } else { LOOK_AHEAD };
    let blocked = blocked_along(w, who, look, heading);
    let lost = w.chars.list[who].romper().lost_time as i32;
    if lost > q12(1.0) && roll(w, 16) == 0 {
        let c = &mut w.chars.list[who];
        c.control_state = LINGER;
        c.anim.status = anim(GRAB, false) as u8;
        c.romper_mut().goal = heading;
    } else if blocked
        || goal == NO_HEADING
        || distance < mul(q12(1.0) - maths::cos(data, off as i32 >> 1), q12(2.5))
    {
        let c = &mut w.chars.list[who];
        if goal == NO_HEADING {
            c.romper_mut().goal = heading.wrapping_add(deg(180.0) as i16);
        }
        if !(115..=120).contains(&keyframe(c)) {
            c.control_state = CREEP;
            c.anim.status = anim(CREEP_LOOP, false) as u8;
            c.romper_mut().start_keyframe = 0;
            c.move_speed = 0;
            c.romper_mut().timer = 0;
        }
    }
}

/// Creeping round what blocks its run. Seeing Harry (by the room's light) or, on easy only, noticing him, his place is its
/// target (time without sensing him counted, else cleared). With no time left on its heading, or blocked within 2.5 metres
/// ahead and not just turned by a wall: a clear heading toward the target (2.5 metres; Harry half a metre off or more), or
/// away from it; none clear, one near its own. Then 1 to 3 seconds on it, or, blocked, 1 to 2 seconds counting up. The time
/// runs toward 0. It turns 45 degrees a second, three times, onto its heading. Not blocked ahead on keyframes 131 and 132,
/// it heads back to the run and stops; else its speed goes toward 2.4 times twice how far it faces from turning about, 1.2
/// a second.
fn creep(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let [harry_x, _, harry_z] = w.harry.position;
    let mut senses = sees_by_light(w, who, 0, RUN_SIGHT) as i32;
    // Noticing him is asked on easy only (where its other states ask it but on easy).
    if w.save.difficulty == EASY {
        senses |= harry_noticed(w, who, 0, q12(0.2));
    }
    let c = &mut w.chars.list[who];
    if senses != 0 {
        track(c, harry_x, harry_z);
    } else {
        let st = c.romper_mut();
        st.lost_time = st.lost_time.wrapping_add(delta_time as u16);
    }
    let heading = c.rotation[1];
    let blocked = blocked_along(w, who, q12(2.5), heading);
    let c = &mut w.chars.list[who];
    if c.romper().timer == 0 || (blocked && c.romper().timer >= 0) {
        c.romper_mut().goal = 0;
        let to_harry = length_xz(harry_x.wrapping_sub(c.position[0]), harry_z.wrapping_sub(c.position[2]));
        let toward = to_harry >= deg(180.0);
        let (tx, tz) = (c.romper().target_x, c.romper().target_z);
        let goal = clear_heading(w, who, q12(2.5), tx, tz, 4096, toward);
        w.chars.list[who].romper_mut().goal = goal;
        if goal == NO_HEADING {
            let near = with_space(w, |physics, space, random| physics.clear_heading_near(space, random, who, q12(2.5), heading)) as i16;
            w.chars.list[who].romper_mut().goal = near;
        }
        let timer = if blocked { -(roll(w, q12(1.0)) + q12(1.0)) } else { roll(w, q12(2.0)) + q12(1.0) };
        w.chars.list[who].romper_mut().timer = timer;
    }
    let c = &mut w.chars.list[who];
    let st = c.romper_mut();
    st.timer = if st.timer > 0 { st.timer.wrapping_sub(delta_time).max(0) } else { st.timer.wrapping_add(delta_time).min(0) };
    for _ in 0..3 {
        let goal = c.romper().goal;
        turn_toward(c, goal, (delta_time >> 4) + 1, this_frame(delta_time, deg(45.0)));
    }
    let heading = c.rotation[1];
    if !blocked_along(w, who, q12(2.5), heading) && (131..=132).contains(&keyframe(&w.chars.list[who])) {
        let c = &mut w.chars.list[who];
        c.anim.status = anim(CREEP_TO_RUN, false) as u8;
        c.move_speed = 0;
        return;
    }
    let c = &mut w.chars.list[who];
    let off = wrap_signed(c.romper().goal as i32 - c.rotation[1] as i32);
    let from_about = if off >= 0 { deg(180.0) - off } else { off + deg(180.0) };
    approach(c, delta_time, q12(1.2), mul(from_about * 2, q12(2.4)));
}

/// Leaping at Harry. Its target is where Harry will be: half a second ahead, then, as the run-up plays, less as it nears
/// keyframe 5 (none past it). Before the run-up plays it slows down (15 metres a second) and turns at 45 degrees a second,
/// four times, onto its target. In the run-up it turns 45 degrees a second toward it; on keyframe 2 it springs: twice the
/// distance to its target (at least 0.3; kept to 16 bits) for its speed, and up as high as Harry's ground less 0.8 (kept
/// to 16 bits), twice, less 2.45; on keyframes 5 and 6 its leap's sound (once) and its attack on Harry (90 degrees wide): if
/// it lands, it holds onto him, landing to stand, its landing aimed, on him. After the run-up it eases off.
fn leap(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &w.chars.list[who];
    let (time, playing) = (c.anim.time, status(c));
    // Kept to 16 bits.
    let lead = (if playing == anim(RUN_UP, true) {
        if time > q12(5.0) { 0 } else { q12(0.5) - (div(time.wrapping_sub(q12(2.0)).wrapping_shl(12), q12(3.0)) >> 1) }
    } else {
        q12(0.5)
    }) as i16 as i32;
    let (tx, tz) = harry_ahead(w, lead, true);
    let c = &mut w.chars.list[who];
    c.romper_mut().target_x = tx;
    c.romper_mut().target_z = tz;
    let toward = maths::atan2(tx.wrapping_sub(c.position[0]), tz.wrapping_sub(c.position[2]));
    if playing == anim(RUN_UP, false) {
        slow_down(c, delta_time);
        for _ in 0..4 {
            turn_toward(c, toward as i16, ((delta_time >> 3) + 1) >> 1, this_frame(delta_time, deg(90.0)) >> 1);
        }
    } else if playing == anim(RUN_UP, true) {
        let off = wrap_signed(toward - c.rotation[1] as i32);
        if (delta_time >> 4) + 1 < off.abs() {
            turn(c, off, this_frame(delta_time, deg(45.0)));
        }
        if c.anim.time == q12(2.0) {
            let distance = length_xz(tx.wrapping_sub(c.position[0]), tz.wrapping_sub(c.position[2]));
            c.move_speed = (distance.max(q12(0.3)) as i16 as i32) << 1;
            let [harry_x, _, harry_z] = w.harry.position;
            let ground = with_space(w, |physics, space, _| physics.ground_at(space, harry_x, harry_z));
            let rise = ground.height.wrapping_sub(q12(0.8)) as i16 as i32;
            let c = &mut w.chars.list[who];
            c.fall_speed = (rise << 1) - q12(2.45);
            c.romper_mut().lower(LEAP_SOUNDED);
        } else if matches!(keyframe(c), 5 | 6) {
            let at = c.position;
            if !c.romper().has(LEAP_SOUNDED) {
                requests::play_at(w, s, SFX_LEAP, at, 128, 0);
                w.chars.list[who].romper_mut().raise(LEAP_SOUNDED);
            }
            let heading = w.chars.list[who].rotation[1];
            let romper_table = table(w);
            if combat::start_attack(w, who, romper_table, 1, LEAP_ATTACK, at, heading, deg(90.0) as i16) != -1 {
                let c = &mut w.chars.list[who];
                c.anim.status = anim(LAND_STAND, false) as u8;
                c.control_state = HOLD;
                aim_landing(w, who);
                w.chars.list[who].romper_mut().raise(ON_HARRY);
            }
        }
    } else {
        ease_off(c, delta_time);
    }
}

/// Its start of a run after a hit: it slows down (15 metres a second); in the walk's turns into the run (from either foot)
/// it steps ahead at 0.06 of the turn's pace.
fn start_run(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    slow_down(&mut w.chars.list[who], delta_time);
    let now = status(&w.chars.list[who]) >> 1;
    if now == TO_RUN_RIGHT || now == TO_RUN_LEFT {
        let pace = duration_of(w, TO_RUN_STATUS);
        // Times 0.6 over 10 (Q12), the product in 32 bits.
        let step = div(mul(pace, delta_time).wrapping_mul(2457), 40960);
        step_ahead(&data, &mut w.chars.list[who], step);
    }
}

/// Stunned: it eases off; falling into the stun, or on its keyframes 93 to 96, it steps ahead at 0.2 of the stun's pace.
/// Down it holds still; with no health left, once down it dies (no longer still) and counts as killed.
fn stunned(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    ease_off(&mut w.chars.list[who], delta_time);
    let c = &w.chars.list[who];
    let playing = status(c);
    if playing == anim(STUN_FALL, false) || (93..=96).contains(&keyframe(c)) {
        let pace = duration_of(w, STUN_STATUS);
        // Times 1.4 over 7 (Q12), the product in 32 bits.
        let step = div(mul(pace, delta_time).wrapping_mul(5734), 28672);
        step_ahead(&data, &mut w.chars.list[who], step);
    }
    let c = &mut w.chars.list[who];
    if playing >> 1 == STUN_DOWN {
        c.flags |= STILL;
    }
    if c.health == 0 && playing == anim(STUN_DOWN, true) {
        c.control_state = DYING;
        c.anim.status = anim(STUN_END, false) as u8;
        c.flags &= !STILL;
        mark_enemy_killed(w, who);
    }
}

/// Dying: with no health left and not Harry's target, it is gone (health -1, no collision). Once stopped on the ground, its
/// blood starts pooling under it.
fn dying(w: &mut World, who: usize) {
    let target = w.harry.target;
    let c = &mut w.chars.list[who];
    if c.health == 0 && target != Some(c.id) {
        c.health = -1;
        c.shape.state = STATE_IGNORE;
    }
    if c.move_speed == 0 && c.romper().flags & (FALLING | BLED) == 0 {
        blood::pools_under(w, who, anim(STUN_END, true), 9);
        w.chars.list[who].romper_mut().raise(BLED);
    }
}

/// Holding onto Harry, no collision: it turns toward where it lands on him (its target, when not there yet), slowing by its
/// landing's brake (four times that while it lands to stand). Roaring on him, its bite's time counts from the hold's
/// keyframe 20 (else 0). Once Harry's hold is over (his attack received -1) it lets go, an NPC's collision again. Else before
/// keyframe 24 its bite is due; from there, once: Harry takes the bite's damage (85% to 116%), his blood spills half a metre
/// ahead of it, 0.1 metres up, and its bite's sound is asked for.
fn hold_harry(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    let c = &mut w.chars.list[who];
    let (tx, tz) = (c.romper().target_x, c.romper().target_z);
    if c.position[0] != tx || c.position[2] != tz {
        c.romper_mut().goal = maths::atan2(tx.wrapping_sub(c.position[0]), tz.wrapping_sub(c.position[2])) as i16;
    }
    let roaring = status(c) == anim(ROARING, true);
    let brake = if roaring { c.romper().landing_brake.wrapping_mul(4) } else { c.romper().landing_brake };
    c.move_speed = c.move_speed.wrapping_sub(this_frame(delta_time, brake)).max(0);
    c.shape.state = STATE_IGNORE;
    let bite_time = if roaring { c.anim.time.wrapping_sub(q12(20.0)) } else { 0 };
    c.romper_mut().bite_time = bite_time;
    if w.harry.attack_received == -1 {
        c.anim.status = anim(RELEASE, false) as u8;
        c.control_state = LET_GO;
        c.shape.state = STATE_NPC;
    } else if c.anim.time < q12(24.0) {
        c.romper_mut().raise(BITING);
    } else if c.romper().has(BITING) {
        c.romper_mut().lower(BITING);
        let base = (w.data.tables3d.attack_kinds[BITE_ATTACK].damage as i32) << 12;
        let share = w.random.next_15_bits() % 32 + 85;
        w.harry.damage = w.harry.damage.wrapping_add(div(base.wrapping_mul(share), 100));
        let c = &w.chars.list[who];
        let heading = c.rotation[1] as i32;
        let at = [
            c.position[0].wrapping_add(maths::sin(&data, heading) >> 1),
            c.position[1].wrapping_sub(q12(0.1)),
            c.position[2].wrapping_add(maths::cos(&data, heading) >> 1),
        ];
        blood::spill(w, Who::Harry, at, 4, 9);
        w.chars.list[who].romper_mut().bite_cue = 1;
    }
}

/// Letting go of Harry: once its grab plays, 1 time in 8, the Rompers' attack is over and it lingers.
fn let_go(w: &mut World, who: usize) {
    if status(&w.chars.list[who]) == anim(GRAB, true) && roll(w, 8) == 0 {
        end_group_attack(w);
        let c = &mut w.chars.list[who];
        c.control_state = LINGER;
        c.romper_mut().lower(ATTACKING);
    }
}

// ---- Its move ---------------------------------------------------------------------------------------------------------

/// Its move for the frame: it falls; landing (standing or roaring) it moves along its goal, else along its heading: its step
/// at its speed along that heading, plus its own step (cleared), falling at its fall speed, against the map and the other
/// characters. On Harry, while it holds him it keeps to his height (no higher than him); off him it sinks 0.15 metres a
/// second to the ground. Else it lands on the ground it reaches. Its heading kept within a turn; falling while its fall
/// speed is not 0.
fn move_step(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let gravity = w.clock.gravity;
    let harry_y = w.harry.position[1];
    let data = w.data.clone();
    let c = &mut w.chars.list[who];
    c.fall_speed = c.fall_speed.wrapping_add(gravity);
    let landing = status(c) >> 1;
    c.heading = if landing == LAND_STAND || landing == ROARING { c.romper().goal } else { c.rotation[1] };
    let heading = c.heading as i32;
    // The distance this frame; a long one is scaled down by 2 bits for the products and back up by 4 after.
    let distance = mul(delta_time, c.move_speed);
    let restore = if !(-0x7FFF..=0x7FFF).contains(&distance) { 4 } else { 0 };
    let reduce = restore >> 1;
    let scaled = distance >> reduce;
    let offset = [
        (mul(scaled, maths::sin(&data, heading) >> reduce) << restore).wrapping_add(c.romper().step_x as i32),
        mul(delta_time, c.fall_speed),
        (mul(scaled, maths::cos(&data, heading) >> reduce) << restore).wrapping_add(c.romper().step_z as i32),
    ];
    let (_, result) = with_space(w, |physics, space, _| physics.collide_character(space, who, offset));
    let c = &mut w.chars.list[who];
    c.position[0] = c.position[0].wrapping_add(result.offset[0]);
    c.position[2] = c.position[2].wrapping_add(result.offset[2]);
    let ground = result.ground.height;
    if c.romper().has(ON_HARRY) && c.control_state != HOLD && c.position[1] <= ground {
        c.romper_mut().lower(ON_HARRY);
    }
    if !c.romper().has(ON_HARRY) {
        c.position[1] = c.position[1].wrapping_add(result.offset[1]);
        if ground < c.position[1] {
            c.position[1] = ground;
            c.fall_speed = 0;
        }
    } else if c.control_state == HOLD {
        c.position[1] = c.position[1].wrapping_add(result.offset[1]);
        if harry_y < c.position[1] {
            c.position[1] = harry_y;
            c.fall_speed = 0;
        }
    } else {
        c.position[1] = c.position[1].wrapping_sub(this_frame(delta_time, q12(0.15)));
        c.fall_speed = 0;
        if ground >= c.position[1] {
            c.position[1] = ground;
        }
    }
    let st = c.romper_mut();
    st.step_z = 0;
    st.step_x = 0;
    c.rotation[1] = wrap_signed(c.rotation[1] as i32) as i16;
    if c.fall_speed != 0 {
        c.romper_mut().raise(FALLING);
    } else {
        c.romper_mut().lower(FALLING);
    }
}

/// Aims its landing on Harry as it leaps onto him: from its speed (`v`), the distance it would slide braking 8 metres a
/// second (v/8 * (v - 4 * v/8)): when that reaches Harry, that far along its heading, else Harry's place; then fitted to
/// the walls around Harry. Its target there, its goal toward Harry, and its landing's brake what stops it there (its speed /
/// (twice the distance / its speed), 4 when below 0, at most 32).
fn aim_landing(w: &mut World, who: usize) {
    let data = w.data.clone();
    let [harry_x, _, harry_z] = w.harry.position;
    let c = &w.chars.list[who];
    let speed = c.move_speed;
    let time = div(speed.wrapping_shl(12), q12(8.0));
    let left = speed.wrapping_sub(mul(time, q12(4.0)));
    let heading = c.rotation[1];
    let slide = mul(left, time);
    let to_harry = length_xz(harry_x.wrapping_sub(c.position[0]), harry_z.wrapping_sub(c.position[2]));
    let (x, z) = if slide >= to_harry {
        (
            c.position[0].wrapping_add(slide.wrapping_mul(maths::sin(&data, heading as i32)) >> 12),
            c.position[2].wrapping_add(slide.wrapping_mul(maths::cos(&data, heading as i32)) >> 12),
        )
    } else {
        (harry_x, harry_z)
    };
    let (x, z) = fit_landing_to_walls(w, x, z, heading);
    let c = &w.chars.list[who];
    let distance = length_xz(x.wrapping_sub(c.position[0]), z.wrapping_sub(c.position[2]));
    let time = div(distance.wrapping_shl(12).wrapping_shl(1), speed);
    let brake = div(speed.wrapping_shl(12), time);
    let brake = if brake < 0 { q12(4.0) } else { brake };
    let brake = brake.min(q12(32.0));
    let toward = maths::atan2(harry_x.wrapping_sub(c.position[0]), harry_z.wrapping_sub(c.position[2])) as i16;
    let st = w.chars.list[who].romper_mut();
    st.goal = toward;
    st.landing_brake = brake;
    st.target_x = x;
    st.target_z = z;
}

/// Its leap onto Harry, landing at (`x`, `z`) along `heading`, fitted to the walls around him: he stops; where he will be
/// held is the landing moved by the grip's offset along the leap (one offset when it leaps the way he faces, `heading`
/// within 90 degrees of his facing, another when it leaps toward him), then moved from his place against the walls and the
/// ground (his fall this frame too); the landing given back is that place moved back by the offset (turned half a turn when
/// it leaps toward him).
fn fit_landing_to_walls(w: &mut World, x: i32, z: i32, heading: i16) -> (i32, i32) {
    let data = w.data.clone();
    let delta_time = w.clock.delta_time;
    let h = &mut w.harry;
    h.speed = 0;
    h.heading = 0;
    let apart = (heading as u16 as i32 - h.rotation[1] as u16 as i32 + 4096) & 0xFFF;
    let same_way = !(1024..3072).contains(&apart);
    let (along, across) = if same_way { (-203, 966) } else { (-364, -1712) };
    let place_x = |angle: i32, a: i32, b: i32| maths::cos(&data, angle).wrapping_mul(a).wrapping_add(maths::sin(&data, angle).wrapping_mul(b)) >> 12;
    let place_z = |angle: i32, a: i32, b: i32| maths::sin(&data, angle).wrapping_neg().wrapping_mul(a).wrapping_add(maths::cos(&data, angle).wrapping_mul(b)) >> 12;
    let pin = [x.wrapping_add(place_x(heading as i32, along, across)), z.wrapping_add(place_z(heading as i32, along, across))];
    h.pin_point = pin;
    let offset = [
        pin[0].wrapping_sub(h.position[0]),
        ((h.fall_speed as i64 * delta_time as i64) >> 12) as i32,
        pin[1].wrapping_sub(h.position[2]),
    ];
    let (_, result) = with_space(w, |physics, space, _| physics.collide_character(space, space.bodies.len() - 1, offset));
    let h = &mut w.harry;
    h.collision = result;
    h.pin_point = [h.position[0].wrapping_add(result.offset[0]), h.position[2].wrapping_add(result.offset[2])];
    let back = if same_way { heading as i32 } else { heading.wrapping_add(2048) as i32 };
    (h.pin_point[0].wrapping_add(place_x(back, -along, -across)), h.pin_point[1].wrapping_add(place_z(back, -along, -across)))
}

// ---- Its animation ----------------------------------------------------------------------------------------------------

/// Its animation: first the run's and the turns' pace, the creep's start keyframes and pace (at least 1.5 metres a
/// second's), the run start's first keyframes, written to the shared anim table; its skeleton placed and played. Then: a
/// turn into the run blended in plays from its first keyframe (39, 50) once the blend ends; the run's loop blended in ends a
/// leap (letting the others attack) and starts the run at its pace (from keyframe 110 still, or 120 at 1.2 metres a second);
/// a run start ends in the run's loop. Its body bends into its turn (17.25 degrees, 1/16 turn a second toward it) at the
/// spine.
fn animate(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    let romper_table = table(w);
    let run_pace = w.chars.rompers.run_pace;
    let c = &mut w.chars.list[who];
    let start = c.romper().start_keyframe as i32;
    let speed = c.move_speed;
    let playing = c.anim.status as usize;
    if playing == 29 {
        c.romper_mut().start_keyframe = 0;
    }
    let entries = &mut w.chars.map_anims[romper_table];
    let entry = &mut entries[playing];
    match playing {
        27 | 35 | 37 => entry.duration = Duration::Constant(run_pace),
        28 => entry.end_keyframe = (start + 131) as i16,
        29 => {
            entry.start_keyframe = (start + 131) as i16;
            entry.duration = Duration::Constant(mul(speed.max(q12(1.5)), q12(8.32)));
        }
        38 => entry.end_keyframe = (start + 109) as i16,
        39 => entry.start_keyframe = (start + 109) as i16,
        _ => {}
    }
    let info = entries[playing];
    let super::Chars { list, models, .. } = &mut w.chars;
    let c = &mut list[who];
    let kind = c.kind;
    if let Some(m) = models.kind_mut(kind)
        && let Some(file) = m.anim_file.clone()
    {
        let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
        m.bones.fit(1);
        let root = &mut m.bones.list[0];
        root.local = Transform { rotation, translation };
        root.fresh = 0;
        anim::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
    }
    match c.anim.status {
        14 => {
            c.control_state = TO_RUN;
            if c.anim.time == q12(127.0) {
                c.anim.status = anim(TO_RUN_RIGHT, true) as u8;
                c.anim.time = q12(39.0);
            }
        }
        16 => {
            c.control_state = TO_RUN;
            if c.anim.time == q12(116.0) {
                c.anim.status = anim(TO_RUN_LEFT, true) as u8;
                c.anim.time = q12(50.0);
            }
        }
        26 => {
            let leaping = c.control_state == LEAP;
            if leaping {
                c.romper_mut().lower(ATTACKING);
            }
            c.control_state = RUN;
            c.romper_mut().stride_time = q12(22.0) - 1;
            if c.anim.time == q12(49.0) {
                c.anim.status = anim(RUN_LOOP, true) as u8;
                c.romper_mut().stride_time = q12(1.0) - 1;
                c.anim.time = q12(110.0);
                c.romper_mut().pace_change = 1143;
                c.move_speed = 0;
            } else if c.anim.time == q12(60.0) {
                c.anim.status = anim(RUN_LOOP, true) as u8;
                c.romper_mut().stride_time = q12(11.0) - 1;
                c.romper_mut().pace_change = 121;
                c.anim.time = q12(120.0);
                c.move_speed = q12(1.2);
            }
            if leaping {
                end_group_attack(w);
            }
        }
        // The run's start, and the creep's way back to it.
        39 | 41 => {
            c.control_state = RUN;
            c.anim.status = anim(RUN_LOOP, true) as u8;
            c.romper_mut().stride_time = c.anim.time.wrapping_sub(q12(109.0) + 1);
        }
        _ => {}
    }
    let c = &mut w.chars.list[who];
    let turned = wrap_signed(c.romper().last_heading as i32 - c.rotation[1] as i32);
    let lean = if turned == 0 {
        0
    } else if turned < 0 {
        -deg(17.25)
    } else {
        deg(17.25)
    };
    let step = ((delta_time as i64 * 256) >> 12) as i32;
    let now = c.romper().bend as i32;
    let bend = (if lean < now { lean.max(now - step) } else { lean.min(now + step) }) as i16;
    c.romper_mut().bend = bend;
    let heading = c.rotation[1];
    c.romper_mut().last_heading = heading;
    let kind = c.kind;
    if let Some(m) = w.chars.models.kind_mut(kind)
        && m.bones.list.len() > SPINE
    {
        // The spine's own turn, its bend applied before it.
        let lean = maths::rotation(&data, [0, bend as i32, 0], Order::ZxyInverse);
        let local = &mut m.bones.list[SPINE].local;
        local.rotation = maths::mul(&lean, &local.rotation);
    }
}

// ---- Its collision shape ----------------------------------------------------------------------------------------------

/// Its collision shape from its animation: blended between the keyframes it is between (the run's, the grab's and the
/// walk's loops wrap round; some keyframes share a shape), or a still's; the release's cylinder grows with it. Turned with
/// it; outside the leap's run-up its attack is over.
fn update_shape(w: &mut World, who: usize) {
    let data = w.data.clone();
    let t = tables(&data, w);
    let c = &mut w.chars.list[who];
    let k = keyframe(c);
    let shapes = |name: &str| t.shapes(name);
    let between = |c: &mut Character, name: &str, at: i32, next: i32| {
        let keyframes = shapes(name);
        blend_shape(c, row(keyframes, at), row(keyframes, next));
    };
    match status(c) {
        5 => {
            // Keyframes 4 and 5 share a shape.
            let k = k - 2;
            between(c, "run_up", k - (k >= 5) as i32, k + 1 - (k + 1 >= 5) as i32);
        }
        6 | 7 | 10 | 11 => set_shape(c, row(shapes("landing"), 0)),
        9 => between(c, "landing_running", k - 15, k - 14),
        15 => between(c, "to_run_right", k - 39, k - 38),
        17 => between(c, "to_run_left", k - 50, k - 49),
        12 | 13 | 20 | 21 | 32 | 33 => set_shape(c, row(shapes("stun"), 4)),
        22 => set_shape(c, row(shapes("stun"), 0)),
        23 => {
            let k = k - 93;
            between(c, "stun", k.min(4), (k + 1).min(4));
        }
        25 => between(c, "grab", k - 100, (k - 100 + 1) % 9),
        27 => between(c, "run", k - 109, (k - 109 + 1) % 22),
        29 => set_shape(c, row(shapes("creeping"), 0)),
        31 => {
            // The walk's 16 keyframes have 12 shapes.
            let shape = |k: i32| k - (k > 0) as i32 - (k >= 4) as i32 - (k >= 8) as i32 - (k >= 12) as i32;
            let k = k - 147;
            between(c, "walk", shape(k), shape((k + 1) % 16));
        }
        19 => {
            set_shape(c, row(shapes("holding"), 0));
            c.shape.radius = div(c.anim.time - q12(61.0), 100) as i16;
        }
        _ => set_shape(c, row(shapes("standing"), 0)),
    }
    turn_shape_offsets(&data, c);
    if status(c) >> 1 != RUN_UP {
        c.attack.phase = combat::NO_ATTACK;
    }
}

// ---- Its strides ------------------------------------------------------------------------------------------------------

/// Rounded toward 0 as a signed halving would (the shift unsigned).
fn rounded(change: u32) -> i32 {
    (change >> 31).wrapping_add(change) as i32
}

/// Its walk's stride: the speed change (4.12) over the keyframes walked since last time (from keyframe 147 to 163; else 0),
/// by the stride's steps. Back at the cycle's start its pace starts afresh (a change of 6, 1/46 metre a second).
fn stride(w: &mut World, who: usize) -> i32 {
    let data = w.data.clone();
    let t = tables(&data, w);
    let (from, rate) = (t.numbers("walk_stride_from"), t.numbers("walk_stride_change"));
    let c = &mut w.chars.list[who];
    let time = c.anim.time;
    if !(q12(147.0)..q12(163.0)).contains(&time) {
        return 0;
    }
    let walked = time - q12(147.0);
    if walked < c.romper().stride_time {
        c.romper_mut().pace_change = 6;
        c.romper_mut().stride_time = 0;
        c.move_speed = 89;
    }
    let st = c.romper_mut();
    let mut change: u32 = 0;
    for i in 0..7 {
        let (start, end) = (from[i], from[i + 1]);
        if start > st.stride_time || st.stride_time >= end {
            continue;
        }
        if walked < end {
            change = change.wrapping_add(mul(walked.wrapping_sub(st.stride_time), rate[i]) as u32);
            break;
        }
        change = change.wrapping_add(mul(end.wrapping_sub(st.stride_time), rate[i]) as u32);
        st.stride_time = end;
    }
    st.stride_time = walked;
    rounded(change)
}

/// Its run's stride (keyframes 109 to 130 of the run; else 0): the change to its speed change (4.12) over the keyframes run
/// since last time, by the run's steps, while its speed itself changes by them. Back at the cycle's start: a change of -404,
/// at -0.256 metres a second. On keyframe 1 and 11 it hops (fall speed -2.65 and -3.06, when on the ground); on 7 and 18 its
/// pace starts afresh (changes of 274 and 63, at 1.268 and 0.746 metres a second). The run's pace: 12 keyframes a second
/// mid-hop (1 to 6, 11 to 17), 24 otherwise.
fn run_stride(w: &mut World, who: usize) -> i32 {
    let data = w.data.clone();
    let t = tables(&data, w);
    let (pace, speed) = (t.numbers("run_stride_pace"), t.numbers("run_stride_speed"));
    let c = &mut w.chars.list[who];
    let time = c.anim.time;
    if !(q12(109.0)..q12(131.0)).contains(&time) {
        return 0;
    }
    let run = time - q12(109.0);
    if run < c.romper().stride_time {
        c.romper_mut().pace_change = -404;
        c.romper_mut().stride_time = 0;
        c.move_speed = -1048;
    }
    let mut change: u32 = 0;
    for i in 0..22 {
        let (from, to) = (i << 12, (i + 1) << 12);
        let walked = c.romper().stride_time;
        if walked < from || walked >= to {
            continue;
        }
        let i = i as usize;
        if run < to {
            let span = run.wrapping_sub(walked);
            change = change.wrapping_add(mul(span, pace[i]) as u32);
            c.move_speed = c.move_speed.wrapping_add(mul(span, speed[i]));
            break;
        }
        match i + 1 {
            1 | 11 => {
                if c.fall_speed == 0 {
                    c.fall_speed = if i + 1 == 1 { -0x2A77 } else { -0x30FF };
                }
            }
            7 => {
                change = 0;
                c.romper_mut().pace_change = 0x112;
                c.move_speed = 5193;
            }
            18 => {
                change = 0;
                c.romper_mut().pace_change = 0x3F;
                c.move_speed = 0xBF0;
            }
            _ => {
                let span = to.wrapping_sub(walked);
                change = change.wrapping_add(mul(span, pace[i]) as u32);
                c.move_speed = c.move_speed.wrapping_add(mul(span, speed[i]));
            }
        }
        c.romper_mut().stride_time = to;
    }
    c.romper_mut().stride_time = run;
    let hopping = (q12(1.0)..q12(7.0)).contains(&run) || (q12(11.0)..q12(18.0)).contains(&run);
    w.chars.rompers.run_pace = if hopping { q12(12.0) } else { q12(24.0) };
    rounded(change)
}

// ---- Its sounds -------------------------------------------------------------------------------------------------------

/// Its sounds: its footfalls in the leap, the landings, the stun, the run and the creep (other animations ready both
/// feet); a cry when hurt, at most every 0.8 seconds; standing (roaring), its roar every 3.2 seconds, stopped when it moves;
/// a bite asked for; alive and not crying or roaring, a breath every 4.5 to 6.5 seconds, louder the more health it has lost
/// (from 225 down).
fn sounds(w: &mut World, s: &mut Services<'_>, who: usize) {
    const LOUDNESS: i32 = 128;
    let delta_time = w.clock.delta_time;
    match status(&w.chars.list[who]) {
        5 => footstep(w, s, who, 2, 2, false),
        7 => footstep(w, s, who, 8, 5, false),
        9 => footstep(w, s, who, 15, 2, false),
        23 => {
            footstep(w, s, who, 93, 2, true);
            footstep(w, s, who, 93, 3, false);
        }
        27 => {
            footstep(w, s, who, 109, 7, true);
            footstep(w, s, who, 109, 20, false);
        }
        29 => {
            footstep(w, s, who, 131, 8, true);
            footstep(w, s, who, 131, 15, false);
        }
        _ => {
            let st = w.chars.list[who].romper_mut();
            st.other_step_sounded = 0;
            st.step_sounded = 0;
        }
    }
    let c = &mut w.chars.list[who];
    let at = c.position;
    if c.romper().cry_timer != 0 {
        let st = c.romper_mut();
        st.cry_timer = count_down(st.cry_timer, delta_time);
    } else if c.romper().has(HURT) {
        c.romper_mut().cry_timer = q12(0.8) as i16;
        requests::play_at(w, s, SFX_CRY, at, LOUDNESS, 0);
    }
    w.chars.list[who].romper_mut().lower(HURT);
    let c = &mut w.chars.list[who];
    let roaring = status(c) == anim(ROARING, true);
    if roaring {
        if c.romper().roar_timer == 0 {
            c.romper_mut().roar_timer = q12(3.2) as i16;
            requests::play_at(w, s, SFX_ROAR, at, LOUDNESS, 0);
        } else {
            let st = c.romper_mut();
            st.roar_timer = count_down(st.roar_timer, delta_time);
        }
    } else if c.romper().roar_timer > 0 {
        c.romper_mut().roar_timer = 0;
        requests::stop(w, s, SFX_ROAR);
    }
    if w.chars.list[who].romper().bite_cue != 0 {
        let loudness = roll(w, 16) + 120;
        requests::play_at(w, s, SFX_BITE, at, loudness, 0);
        w.chars.list[who].romper_mut().bite_cue = 0;
    }
    let c = &w.chars.list[who];
    if !roaring && c.romper().cry_timer == 0 && c.health > 0 {
        if c.romper().breath_timer != 0 {
            let st = w.chars.list[who].romper_mut();
            st.breath_timer = count_down(st.breath_timer, delta_time);
        } else {
            // In 64ths: 0.875 plus its health's share of 450 (the shift in 32 bits), at most 1.875.
            let loudness =
                if c.health <= q12(225.0) { (div(c.health.wrapping_shl(12), q12(450.0)) >> 6) + 56 } else { 120 };
            let loudness = (loudness + roll(w, 16)) >> 1;
            requests::play_at(w, s, SFX_BREATH, at, loudness, 0);
            let breath = (roll(w, 8192) + q12(4.5)) as i16;
            w.chars.list[who].romper_mut().breath_timer = breath;
        }
    }
}

/// One footfall of an animation: once its keyframe is `at` past the animation's keyframe `from` (or one more), the footstep
/// sounds once (`other`: the other foot's mark; cleared off those keyframes), its pitch by the animation (the leap's run-up a
/// little higher and louder, the landings and the stun a little lower, the run as is, the creep lower and soft) give or take 7.
fn footstep(w: &mut World, s: &mut Services<'_>, who: usize, from: i32, at: i32, other: bool) {
    let c = &mut w.chars.list[who];
    let k = keyframe(c);
    let first = from + at;
    let st = c.romper_mut();
    let mark = if other { &mut st.other_step_sounded } else { &mut st.step_sounded };
    if k < first || k >= first + 2 {
        *mark = 0;
        return;
    }
    if *mark != 0 {
        return;
    }
    *mark = 1;
    let (pitch, loudness) = match from {
        2 => (32, 196),
        8 | 15 | 93 => (-32, 128),
        109 => (0, 128),
        _ => (-64, 32),
    };
    let swing = (w.random.next_15_bits() as u32 % 16) as i32 - 7;
    let at = w.chars.list[who].position;
    requests::play_pitched_at(w, s, SFX_FOOTSTEP, at, loudness, (pitch + swing) as i8);
}

#[cfg(test)]
mod tests;
