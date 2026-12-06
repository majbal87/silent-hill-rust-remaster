// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Puppet Nurse and the Puppet Doctor: the hospital's puppets, one code for both kinds (the doctor takes its own
//! stats and sounds), held in map3_s03, map3_s04, map3_s05 and map7_s01, all four copies the same.
//!
//! A puppet spawns standing, pacing about its spawn point or roaming, by its spawn's state step, which also picks its
//! palette and head. Once it notices Harry (it sees him, or hears him: then it keeps hunting him for a second) it hunts
//! him: it chases him and, close enough and facing him, closes in to swing at him or, when another puppet nearby is
//! still up and nobody holds Harry, to grab him (a blow every 1.5 seconds until he breaks free). Hit, it flinches when
//! the damage since it last flinched passes its threshold, and at 120 health or less it falls; a fallen puppet dies on
//! the next hit.
//!
//! Each frame (`update`, `update_doctor`): set up when new; when the frame takes time, its damage, its control state (run
//! again when it changed this frame), its move, its animation, its collision shape fitted to its bones and its blow;
//! when it takes none, only the animation.
//!
//! The group grab reads the other puppets as they stand when this one runs: list order is the update's order, so the
//! first of two to fall this frame is already down for the second.
//!
//! Its own values are its `PuppetNurse` (`KindState::PuppetNurse`); its stats row and every other number the code reads
//! are the running place's file's (`Map::kind_tables`: the four copies' are the same); its anim table is the place's
//! (`w.chars.map_anims`), the doctor's for the doctor's stats row and the nurse's for the others.
//!
//! Facts: the translation's actor/enemy/puppet_nurse.rs, gfx/chara_model.rs:311-335 (the heads), and the disc.
//!
//! Fixed numbers here, who decided them (the game's own, all): the control states, animations, distances, angles and
//! timers below, its bones, its heads' parts, and the attacks whose hits it makes no sound for. The original looked
//! through its 6 character places for another puppet; here, the whole list.

use engine::Services;
use engine::named::Value;

use super::enemy::{anim, approach, deg, length_xz, q12, this_frame};
use super::npc::table_named;
use super::{Character, KindState, mark_enemy_killed, shape, with_space};
use crate::anim::skeleton::END;
use crate::anim::{self, Pose};
use crate::combat::{self, NO_ATTACK};
use crate::effects::blood;
use crate::maths::{self, Transform, farther_xz, wrap_signed};
use crate::physics::movement::{harry_noticed, move_character, scale_bone};
use crate::physics::{STATE_4, STATE_IGNORE, STATE_NPC};
use crate::records::maps::KindTables;
use crate::sound::requests;
use crate::World;

/// A puppet's own values: the push of the last hit (x, y, z, 4.12 per second, dying away each frame); a timer of the
/// state it is in (4.12 seconds); where it spawned (the middle of where it paces); the damage since it last flinched;
/// 0 standing, 1 fallen (at 120 health or less), 2 killed while down; its head (1-3); how long it keeps on Harry after
/// hearing him (4.12 seconds); the heading it walks toward; which swing it makes (Harry frozen as it closed in); its
/// flags (`HIT_HARRY`, `LAID_TO_REST`); its row of the stats (`DOCTOR_STATS` the doctor's, then a nurse's per palette).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PuppetNurse {
    pub push: [i32; 3],
    pub timer: i32,
    pub home_x: i32,
    pub home_z: i32,
    pub damage_since_flinch: i32,
    pub fall: u8,
    pub head: u8,
    pub heard_timer: i16,
    pub target_heading: i16,
    pub swing: i16,
    pub flags: u16,
    pub stats: u8,
}

/// A puppet's values before it is first set up: all cleared.
const CLEARED: PuppetNurse = PuppetNurse {
    push: [0; 3],
    timer: 0,
    home_x: 0,
    home_z: 0,
    damage_since_flinch: 0,
    fall: 0,
    head: 0,
    heard_timer: 0,
    target_heading: 0,
    swing: 0,
    flags: 0,
    stats: 0,
};

impl Character {
    /// Its puppet's values (all cleared while it has none yet).
    pub(crate) fn nurse(&self) -> &PuppetNurse {
        match &self.kind_state {
            KindState::PuppetNurse(st) => st,
            _ => &CLEARED,
        }
    }

    /// Its puppet's values to change (made, all cleared, when it has none yet).
    pub(crate) fn nurse_mut(&mut self) -> &mut PuppetNurse {
        if !matches!(self.kind_state, KindState::PuppetNurse(_)) {
            self.kind_state = KindState::PuppetNurse(CLEARED);
        }
        match &mut self.kind_state {
            KindState::PuppetNurse(st) => st,
            _ => unreachable!("made a puppet's just above"),
        }
    }
}

/// A puppet's values on the named line (`puppet_nurse.<value>`).
pub(super) fn named(st: &PuppetNurse, put: &mut dyn FnMut(&str, Value)) {
    for (name, n) in [
        ("puppet_nurse.push_x", st.push[0] as i64),
        ("puppet_nurse.push_y", st.push[1] as i64),
        ("puppet_nurse.push_z", st.push[2] as i64),
        ("puppet_nurse.timer", st.timer as i64),
        ("puppet_nurse.home_x", st.home_x as i64),
        ("puppet_nurse.home_z", st.home_z as i64),
        ("puppet_nurse.damage_since_flinch", st.damage_since_flinch as i64),
        ("puppet_nurse.fall", st.fall as i64),
        ("puppet_nurse.head", st.head as i64),
        ("puppet_nurse.heard_timer", st.heard_timer as i64),
        ("puppet_nurse.target_heading", st.target_heading as i64),
        ("puppet_nurse.swing", st.swing as i64),
        ("puppet_nurse.flags", st.flags as i64),
        ("puppet_nurse.stats", st.stats as i64),
    ] {
        put(name, Value::Int(n));
    }
}

/// Its control states: none (to be set up), the swing, a flinch, the two falls, the grab, the two twitches, backing off,
/// hunting, waiting, pacing, closing in, a grab that missed.
const NONE: u8 = 0;
const ATTACK: u8 = 1;
const FLINCH: u8 = 2;
const FALL_PUSHED: u8 = 3;
const FALL: u8 = 4;
const GRAB: u8 = 5;
const TWITCH_A: u8 = 6;
const TWITCH_B: u8 = 7;
const BACK_OFF: u8 = 8;
const HUNT: u8 = 9;
const WAIT: u8 = 10;
const PACE: u8 = 11;
const CLOSE_IN: u8 = 12;
const MISS: u8 = 13;

/// Its animations, by number: the swing, a flinch, lying down, the grab, the two twitches, the step in from standing,
/// backing off, the two ends of a fall, standing, walking (the one the other states end in), waiting, the step in, the
/// second swing, a death where it lies.
const ANIM_SWING: i32 = 1;
const ANIM_FLINCH: i32 = 2;
const ANIM_LYING: i32 = 5;
const ANIM_GRAB: i32 = 6;
const ANIM_TWITCH_A: i32 = 7;
const ANIM_TWITCH_B: i32 = 8;
const ANIM_STEP_IN_STANDING: i32 = 9;
const ANIM_BACK_OFF: i32 = 10;
const ANIM_FALLEN_A: i32 = 14;
const ANIM_FALLEN_B: i32 = 15;
const ANIM_STAND: i32 = 17;
const ANIM_WALK: i32 = 18;
const ANIM_WAIT: i32 = 19;
const ANIM_STEP_IN: i32 = 20;
const ANIM_SWING_2: i32 = 21;
const ANIM_DIES_LYING: i32 = 22;

/// The anim status blending into animation `a`.
const fn blend(a: i32) -> u8 {
    anim(a, false) as u8
}

/// The anim status playing animation `a`.
const fn plays(a: i32) -> u8 {
    anim(a, true) as u8
}

/// The keyframe it spawns on.
const SPAWN_KEYFRAME: i32 = 459;

/// The hardest difficulty.
const HARD: i32 = 1;

/// The kinds that count as a puppet to another.
const PUPPET_NURSE: i32 = 16;
const PUPPET_DOCTOR: i32 = 18;

/// Whether `kind` is a puppet: only they count to one another, and only they swap heads.
const fn is_puppet(kind: i32) -> bool {
    kind == PUPPET_NURSE || kind == PUPPET_DOCTOR
}

/// Character flags: down, and hit-eligible.
const DOWN: i16 = 2;
const HIT: i16 = 4;

/// Its flags: its blow or grab hit Harry this frame; it lies dead, laid to rest.
const HIT_HARRY: u16 = 1;
const LAID_TO_REST: u16 = 2;

/// The grab's attack.
const GRAB_ATTACK: i32 = 56;

/// The weapons whose attacks (the weapon plus 10 times the input: tap, hold, multitap) make no hurt sound: the chainsaw,
/// the rock drill.
const CHAINSAW: i32 = 5;
const ROCK_DRILL: i32 = 2;

/// The sound played on no change of the animation's sound, and how many sounds a set holds; a set's own sounds: its
/// swing landing, dying, flinching or falling.
const NO_SOUND: usize = 9;
const SOUNDS_A_SET: usize = 9;
const SOUND_SWING: usize = 0;
const SOUND_DYING: usize = 1;
const SOUND_FLINCH: usize = 2;

/// Its stats row for the doctor.
const DOCTOR_STATS: u8 = 0;

/// Its bones: its hand, and those its collision shape follows (its torso, head and two shins).
const HAND_BONE: usize = 10;
const TORSO_BONE: usize = 1;
const HEAD_BONE: usize = 2;
const LEFT_SHIN_BONE: usize = 13;
const RIGHT_SHIN_BONE: usize = 16;

/// Its heads' parts: the parts every head hides, and each head's own (the nurse's and the doctor's are the same).
const HEADS_ALL: [i8; 7] = [2, 3, 4, 5, 6, 7, END];
const HEADS: [[i8; 3]; 3] = [[2, 5, END], [3, 6, END], [4, 7, END]];

/// The health at which it falls, and the blow that always makes it flinch (4.12).
const FALLS_AT: i32 = q12(120.0);
const ALWAYS_FLINCHES: i32 = q12(320.0);

/// How close it stands to swing; a grab's hold from the front and from behind; a pace's 0.27 metres a second.
const STRIKING_DISTANCE: i32 = q12(0.76);
const GRAB_REACH: i32 = q12(0.78);
const GRAB_REACH_BEHIND: i32 = q12(0.85);
const PACE_SPEED: i32 = q12(0.27);

/// A grab's blow every 1.5 seconds.
const GRAB_INTERVAL: i32 = q12(1.5);

/// `a` * `b` >> 12 on the 64-bit product.
fn mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// The running place's puppet tables.
fn kind_tables(w: &World) -> &KindTables {
    w.data
        .maps
        .map(&w.map.name)
        .and_then(|m| m.kind_tables("puppet_nurse"))
        .unwrap_or_else(|| panic!("the running place {} holds no puppet's code", w.map.name))
}

/// Number `row` of the running place's table `name`.
fn table(w: &World, name: &str, row: usize) -> i32 {
    kind_tables(w).numbers(name)[row]
}

/// Its stat `name` (by its stats row).
fn stat(w: &World, who: usize, name: &str) -> i32 {
    table(w, name, w.chars.list[who].nurse().stats as usize)
}

/// Which of the running place's anim tables it plays: the doctor's for the doctor's stats row, else the nurse's.
fn anim_table(w: &World, who: usize) -> usize {
    let name = if w.chars.list[who].nurse().stats == DOCTOR_STATS { "puppet_doctor" } else { "puppet_nurse" };
    table_named(w, name).unwrap_or_else(|| panic!("the running place {} has no {name} table", w.map.name))
}

/// Sets its control state, at its first step.
fn enter(c: &mut Character, state: u8) {
    c.control_state = state;
    c.state_step = 0;
}

/// Moves on to its state's next step.
fn next_step(c: &mut Character) {
    c.state_step = c.state_step.wrapping_add(1);
}

/// Harry's offset from it on the ground plane (x, z).
fn offset_to_harry(w: &World, who: usize) -> (i32, i32) {
    let c = &w.chars.list[who];
    (w.harry.position[0].wrapping_sub(c.position[0]), w.harry.position[2].wrapping_sub(c.position[2]))
}

/// How far Harry is from it on the ground plane.
fn distance_to_harry(w: &World, who: usize) -> i32 {
    let (dx, dz) = offset_to_harry(w, who);
    length_xz(dx, dz)
}

/// How far it must turn to face Harry (-2047..=2048).
fn turn_to_harry(w: &World, who: usize) -> i32 {
    let (dx, dz) = offset_to_harry(w, who);
    wrap_signed(maths::atan2(dx, dz).wrapping_sub(w.chars.list[who].rotation[1] as i32))
}

/// It turned by `step` to the side of `side`.
fn turn(c: &mut Character, side: i32, step: i16) {
    c.rotation[1] = if side > 0 { c.rotation[1].wrapping_add(step) } else { c.rotation[1].wrapping_sub(step) };
}

/// It turned toward Harry by its turn `to_harry` when that is more than `threshold`: the farther, the faster (twice the
/// turn plus 45 degrees a second).
fn turn_to_face(c: &mut Character, delta_time: i32, to_harry: i32, threshold: i32) {
    let off = to_harry.abs();
    if off > threshold {
        let rate = (off * 2 + deg(45.0)) as i16 as i32;
        turn(c, to_harry, this_frame(delta_time, rate) as i16);
    }
}

/// It turned toward its target heading at a quarter turn a second, unless already within 5 degrees of it.
fn turn_to_target(c: &mut Character, delta_time: i32) {
    let off = wrap_signed(c.nurse().target_heading as i32 - c.rotation[1] as i32);
    if off.abs() > deg(5.0) {
        turn(c, off, this_frame(delta_time, deg(90.0)) as i16);
    }
}

/// A clear heading toward (`x`, `z`), a metre of sight.
fn heading_toward(w: &mut World, who: usize, x: i32, z: i32) -> i16 {
    with_space(w, |physics, space, random| physics.clear_heading(space, random, who, q12(1.0), x, z, deg(360.0) as i16, true)) as i16
}

/// A clear heading toward Harry, a metre of sight.
fn heading_to_harry(w: &mut World, who: usize) -> i16 {
    let [hx, _, hz] = w.harry.position;
    heading_toward(w, who, hx, hz)
}

/// A clear heading near where it faces, `distance` of sight.
fn clear_near(w: &mut World, who: usize, distance: i32) -> i16 {
    let heading = w.chars.list[who].rotation[1];
    with_space(w, |physics, space, random| physics.clear_heading_near(space, random, who, distance, heading)) as i16
}

/// Whether anyone holds Harry.
fn harry_held(w: &World) -> bool {
    w.harry.holders.iter().any(|&h| h != -1)
}

/// The sound of its set for the attack it was hit by (by how that attack hurts), none for the chainsaw's and the rock
/// drill's.
fn hurt_sound(w: &World, who: usize) -> Option<usize> {
    let attack = w.chars.list[who].attack_received;
    if [CHAINSAW, ROCK_DRILL].iter().any(|&weapon| (0..3).any(|input| attack == weapon + input * 10)) {
        return None;
    }
    let hurts = usize::try_from(attack).ok().and_then(|a| w.data.tables3d.attack_kinds.get(a))?.hurt_kind as usize;
    kind_tables(w).numbers("hurt_sounds").get(hurts).map(|&sound| sound as usize)
}

/// It plays its sound `index` of its set at its place.
fn play_sound(w: &mut World, s: &mut Services<'_>, who: usize, index: usize) {
    let row = stat(w, who, "sound_set") as usize * SOUNDS_A_SET + index;
    let (sound, loudness) = (table(w, "sounds", row), table(w, "sound_loudness", row));
    let at = w.chars.list[who].position;
    requests::play_at(w, s, sound, at, loudness, 0);
}

/// The sound of the keyframe it is at, as an index into its set (`NO_SOUND`: none).
fn keyframe_sound(w: &World, who: usize) -> usize {
    const BY_KIND: [usize; 4] = [NO_SOUND, 6, 7, 8];
    let keyframe = w.chars.list[who].anim.time >> 12;
    let kind = usize::try_from(keyframe).ok().and_then(|k| kind_tables(w).numbers("keyframe_sounds").get(k).copied()).unwrap_or(0);
    BY_KIND[kind as usize]
}

/// A puppet nurse's frame: set up when new, then its frame.
pub fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        init(w, who, false);
    }
    frame(w, s, who);
}

/// A puppet doctor's frame, as a nurse's.
pub fn update_doctor(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        init(w, who, true);
    }
    frame(w, s, who);
}

/// Its frame: damage, control, movement, animation, collision shape and its blow; while the frame takes no time, only
/// the animation.
fn frame(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.clock.delta_time != 0 {
        take_damage(w, s, who);
        control(w, s, who);
        if w.chars.list[who].state_step == 0 {
            control(w, s, who);
        }
        move_with_push(w, who);
        animate(w, s, who);
        update_shape(w, who);
        check_blow(w, who);
    } else {
        animate(w, s, who);
    }
}

/// Sets up a nurse (or the doctor) just spawned. Its spawn's state step (1-27), counting from 0 with `step - 1`, picks
/// its palette (`% 3`), its head (`/ 3 % 3`) and how it starts (`/ 9`: 0 pacing, 1 waiting, 2 roaming); the doctor has
/// palette 0, head 1 and the first stats.
fn init(w: &mut World, who: usize, is_doctor: bool) {
    let c = &mut w.chars.list[who];
    c.move_speed = 0;
    c.shape.state = STATE_NPC;
    c.heading = c.rotation[1];
    c.shape.radius = q12(0.3) as i16;
    let [x, _, z] = c.position;
    let spawn = c.state_step as i32 - 1;
    let n = c.nurse_mut();
    n.push = [0; 3];
    n.damage_since_flinch = 0;
    n.fall = 0;
    n.flags = 0;
    n.home_x = x;
    n.home_z = z;
    n.heard_timer = 0;
    c.damage = 0;
    c.push = [0; 3];
    let mut palette = spawn % 3;
    let head = spawn / 3 % 3;
    let start = spawn / 3 / 3;
    c.flags |= HIT;
    let stats = if is_doctor {
        c.nurse_mut().head = 1;
        palette = 0;
        DOCTOR_STATS
    } else {
        c.nurse_mut().head = (head + 1) as u8;
        (palette + 1) as u8
    };
    c.nurse_mut().stats = stats;
    let health = stat(w, who, "health");
    let c = &mut w.chars.list[who];
    c.health = health;
    c.palette = palette as u8;
    let first = match start {
        0 => Some(PACE),
        1 => Some(WAIT),
        2 => Some(HUNT),
        _ => None,
    };
    if let Some(first) = first {
        enter(c, first);
        c.anim.time = SPAWN_KEYFRAME << 12;
        c.anim.keyframe = SPAWN_KEYFRAME as i16;
    }
    c.anim.status = blend(ANIM_STAND);
    c.anim.alpha = 0;
}

/// Whether this frame's hit pushed it hard (its push's square over 1.0) and not straight ahead (more than 10 degrees off
/// its heading): it falls the other way then.
fn pushed_hard(c: &Character) -> bool {
    let [x, y, z] = c.push;
    let square = mul(x, x).wrapping_add(mul(y, y)).wrapping_add(mul(z, z));
    let off = wrap_signed(maths::atan2(x, z).wrapping_sub(c.rotation[1] as i32));
    square > q12(1.0) && off.abs() > deg(10.0)
}

/// Takes the damage it was dealt this frame: its hurt sound; standing, the health lost and the push kept, falling at 120
/// health or less (the way it was pushed decides how), else flinching when the damage since it last flinched passes its
/// threshold or one hit does more than 320; fallen, it dies.
fn take_damage(w: &mut World, s: &mut Services<'_>, who: usize) {
    let amount = w.chars.list[who].damage;
    if amount > 0 {
        if let Some(sound) = hurt_sound(w, who) {
            play_sound(w, s, who, sound);
        }
        match w.chars.list[who].nurse().fall {
            0 => {
                let flinch_at = stat(w, who, "flinch_damage");
                let c = &mut w.chars.list[who];
                let push = c.push;
                let n = c.nurse_mut();
                n.push = push;
                n.damage_since_flinch = n.damage_since_flinch.wrapping_add(amount);
                let since = n.damage_since_flinch;
                c.health = c.health.wrapping_sub(amount).max(0);
                if c.health <= FALLS_AT {
                    c.nurse_mut().fall = c.nurse().fall.wrapping_add(1);
                    let state = if pushed_hard(c) { FALL_PUSHED } else { FALL };
                    enter(c, state);
                    if c.health == 0 {
                        mark_enemy_killed(w, who);
                    }
                } else if c.control_state != FLINCH && (flinch_at < since || amount > ALWAYS_FLINCHES) {
                    c.nurse_mut().damage_since_flinch = 0;
                    enter(c, FLINCH);
                }
            }
            1 => {
                if w.chars.list[who].health != 0 {
                    play_sound(w, s, who, SOUND_DYING);
                    w.chars.list[who].health = 0;
                    mark_enemy_killed(w, who);
                    let c = &mut w.chars.list[who];
                    if c.anim.status == plays(ANIM_FALLEN_A) {
                        c.anim.status = blend(ANIM_DIES_LYING);
                    }
                }
                let c = &mut w.chars.list[who];
                c.nurse_mut().fall = c.nurse().fall.wrapping_add(1);
            }
            _ => {}
        }
    }
    let c = &mut w.chars.list[who];
    c.damage = 0;
    c.push = [0; 3];
}

/// Keeps 0.76 metres from Harry (speeding toward him, backing off slowly) and turns to face him when more than 10 degrees
/// off.
fn keep_striking_distance(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let gap = distance_to_harry(w, who).wrapping_sub(STRIKING_DISTANCE);
    let to_harry = turn_to_harry(w, who);
    let c = &mut w.chars.list[who];
    let target = if gap.abs() > q12(0.03) && gap <= 0 { q12(-0.02) } else { 0 };
    approach(c, delta_time, q12(4.0), target);
    turn_to_face(c, delta_time, to_harry, deg(10.0));
}

/// Whether `status` is one of its standing and walking animations, started or not.
fn is_standing_or_walking(status: u8) -> bool {
    status == blend(ANIM_WALK) || status == blend(ANIM_STAND) || status == plays(ANIM_WALK) || status == plays(ANIM_STAND)
}

/// It swings at Harry (`ANIM_SWING`; `ANIM_SWING_2` below Hard when `swing` is set), keeping its striking distance; the
/// first time its blow lands a second or more into the swing, its sound. Back to hunting once the swing is over; backs
/// off when someone held Harry at the swing's start and he is taking no attack.
fn attack(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let hard = w.save.difficulty == HARD;
    let held = harry_held(w);
    let c = &mut w.chars.list[who];
    if c.state_step == 0 {
        c.anim.status = if c.nurse().swing == 0 || hard { blend(ANIM_SWING) } else { blend(ANIM_SWING_2) };
        c.nurse_mut().swing = held as i16;
        next_step(c);
        c.nurse_mut().timer = q12(1.0);
        return;
    }
    if c.nurse().timer < 0 && c.nurse().flags & HIT_HARRY != 0 {
        c.nurse_mut().timer = q12(100.0);
        play_sound(w, s, who, SOUND_SWING);
    }
    let received = w.harry.attack_received;
    let c = &mut w.chars.list[who];
    if c.anim.status == blend(ANIM_WALK) {
        enter(c, HUNT);
    }
    if c.nurse().swing != 0 && received == -1 {
        enter(c, BACK_OFF);
        return;
    }
    keep_striking_distance(w, who);
    let n = w.chars.list[who].nurse_mut();
    n.timer = n.timer.wrapping_sub(delta_time);
}

/// A flinch with its sound, slowing to a stop; back to hunting once it is over.
fn flinch(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    if w.chars.list[who].state_step == 0 {
        play_sound(w, s, who, SOUND_FLINCH);
        let c = &mut w.chars.list[who];
        c.anim.status = blend(ANIM_FLINCH);
        next_step(c);
    }
    let c = &mut w.chars.list[who];
    if c.anim.status == blend(ANIM_WALK) {
        enter(c, HUNT);
    }
    approach(c, delta_time, q12(4.0), 0);
}

/// A fall (`variant`: 1 pushed, 0 not): once a flinch is over, it falls with its sound, out of the way of collisions,
/// slowing to a stop. Lying dead and not Harry's target, it is laid to rest: health -1, no collision, its blood spilled;
/// lying alive at the end of a fall, it stays down.
fn fall(w: &mut World, s: &mut Services<'_>, who: usize, variant: usize) {
    let delta_time = w.clock.delta_time;
    let c = &w.chars.list[who];
    if c.state_step == 0 {
        if c.anim.status == plays(ANIM_FLINCH) {
            return;
        }
        play_sound(w, s, who, SOUND_FLINCH);
        let status = table(w, "fall_statuses", variant) as u8;
        let c = &mut w.chars.list[who];
        c.anim.status = status;
        c.shape.state = STATE_4;
        c.flags |= DOWN;
        next_step(c);
    }
    let target = w.harry.target;
    let c = &mut w.chars.list[who];
    let status = c.anim.status;
    if status == plays(ANIM_FALLEN_A) || status == plays(ANIM_LYING) || status == blend(ANIM_LYING) || status == plays(ANIM_FALLEN_B) {
        if target != Some(c.id) && c.health == 0 {
            c.health = -1;
            c.shape.state = STATE_IGNORE;
            let pool = table(w, "fall_pools", variant);
            blood::pools_under(w, who, pool, 11);
            w.chars.list[who].nurse_mut().flags |= LAID_TO_REST;
        } else if c.anim.status == plays(ANIM_FALLEN_B) && c.health > 0 {
            c.anim.status = blend(ANIM_LYING);
        }
    }
    approach(&mut w.chars.list[who], delta_time, q12(4.0), 0);
}

/// Keeps a grab's distance from Harry (0.78 metres, 0.85 when he faces away from it) while within 0.5 metres of it,
/// turning to face him.
fn hold_grab(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let to_harry = turn_to_harry(w, who);
    let distance = distance_to_harry(w, who);
    let c = &mut w.chars.list[who];
    let facing = wrap_signed(w.harry.rotation[1] as i32 - c.rotation[1] as i32);
    let reach = if facing.abs() > deg(90.0) { GRAB_REACH_BEHIND } else { GRAB_REACH };
    let gap = distance.wrapping_sub(reach);
    if gap > q12(0.5) {
        return;
    }
    let target = if gap.abs() > q12(0.2) {
        q12(0.2)
    } else if gap.abs() > q12(0.05) {
        if gap > 0 { q12(0.6) } else { q12(-0.6) }
    } else {
        0
    };
    approach(c, delta_time, q12(2.0), target);
    turn_to_face(c, delta_time, to_harry, deg(4.0));
}

/// It reaches for Harry. Caught (its grab hit him), he loses the grab's damage every 1.5 seconds until he breaks free
/// (then it backs off); missed, it lets go after 1.5 seconds, or earlier swings at him instead if someone else has him.
fn grab(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if c.state_step == 0 {
        c.anim.status = blend(ANIM_GRAB);
        c.nurse_mut().timer = 0;
        next_step(c);
    }
    hold_grab(w, who);
    let held = harry_held(w);
    let received = w.harry.attack_received;
    let c = &mut w.chars.list[who];
    match c.state_step {
        1 => {
            if c.nurse().flags & HIT_HARRY != 0 {
                c.state_step = 2;
            } else if c.nurse().timer <= GRAB_INTERVAL {
                if held {
                    enter(c, ATTACK);
                    c.anim.status = blend(ANIM_WALK);
                    return;
                }
            } else {
                enter(c, MISS);
                return;
            }
        }
        2 => {
            if received == -1 {
                enter(c, BACK_OFF);
                return;
            }
            if c.nurse().timer >= GRAB_INTERVAL {
                c.nurse_mut().timer = 0;
                let blow = (w.data.tables3d.attack_kinds[GRAB_ATTACK as usize].damage as i32) << 12;
                w.harry.damage = w.harry.damage.wrapping_add(blow);
            }
        }
        _ => {}
    }
    let n = w.chars.list[who].nurse_mut();
    n.timer = n.timer.wrapping_add(delta_time);
}

/// A twitch (`variant` 0 or 1) with its sound, slowing to a stop; back to hunting once it is over.
fn twitch(w: &mut World, s: &mut Services<'_>, who: usize, variant: usize) {
    let delta_time = w.clock.delta_time;
    if w.chars.list[who].state_step == 0 {
        play_sound(w, s, who, variant + 1);
        let c = &mut w.chars.list[who];
        c.anim.status = if variant != 0 { blend(ANIM_TWITCH_B) } else { blend(ANIM_TWITCH_A) };
        next_step(c);
    }
    let c = &mut w.chars.list[who];
    if c.anim.status == blend(ANIM_WALK) {
        enter(c, HUNT);
    }
    approach(c, delta_time, q12(4.0), 0);
}

/// Harry broke free (or was not hit after its second kind of swing): it waits as long as Harry's heading is off a right
/// angle to its own, then steps back, slowing at a random 0.80-0.92 a second; once that is over it hunts again (always on
/// Hard; else 4 times in 8, or twitches).
fn back_off(w: &mut World, who: usize) {
    const NEXT: [u8; 8] = [HUNT, HUNT, HUNT, TWITCH_A, TWITCH_A, HUNT, TWITCH_B, TWITCH_B];
    let delta_time = w.clock.delta_time;
    let harry_heading = w.harry.rotation[1];
    let hard = w.save.difficulty == HARD;
    let c = &mut w.chars.list[who];
    match c.state_step {
        0 => {
            let heading = harry_heading.wrapping_sub(c.rotation[1]);
            let off = wrap_signed(heading as i32 - deg(90.0));
            c.nurse_mut().timer = off.abs();
            next_step(c);
        }
        1 => {
            if c.nurse().timer < 0 {
                c.move_speed = q12(-1.0);
                c.anim.status = blend(ANIM_BACK_OFF);
                c.state_step = 2;
            }
            let n = c.nurse_mut();
            n.timer = n.timer.wrapping_sub(delta_time);
        }
        2 => {
            if c.anim.status == blend(ANIM_WALK) {
                let next = if hard { HUNT } else { NEXT[(w.random.next_15_bits() >> 4 & 7) as usize] };
                enter(&mut w.chars.list[who], next);
            } else {
                let slowing = w.random.next_15_bits() % 512;
                approach(&mut w.chars.list[who], delta_time, slowing.wrapping_add(q12(0.8)), 0);
            }
        }
        _ => {}
    }
}

/// The light it senses Harry in (an index into its senses): 0 a lit place, 1 a dark one where the flashlight may be used,
/// 2 otherwise dark.
fn light(w: &World) -> usize {
    match w.environment.current.preset.flags & 3 {
        0 => 0,
        2 => 1,
        _ => 2,
    }
}

/// Whether it sees Harry, by the room's light.
fn sees_harry(w: &mut World, who: usize, base_range: i32, range_step: i32) -> bool {
    let light = w.environment.current.preset.flags as i32;
    with_space(w, |physics, space, _| physics.sees_harry(space, who, 1, base_range, range_step, light))
}

/// Walks at its pace, now and then (1 in 64 frames) picking a clear heading anywhere around it.
fn wander(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let pace = mul(stat(w, who, "walk_speed"), PACE_SPEED);
    approach(&mut w.chars.list[who], delta_time, q12(1.4), pace);
    if w.random.next_15_bits() % 64 == 0 {
        let heading = clear_near(w, who, q12(1.0));
        w.chars.list[who].nurse_mut().target_heading = heading;
    }
    turn_to_target(&mut w.chars.list[who], delta_time);
}

/// Chases Harry: walks at its pace along a clear heading toward him.
fn chase(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let pace = mul(stat(w, who, "walk_speed"), PACE_SPEED);
    approach(&mut w.chars.list[who], delta_time, q12(1.4), pace);
    // A random draw that decides nothing (the game's own).
    w.random.next_15_bits();
    let heading = heading_to_harry(w, who);
    w.chars.list[who].nurse_mut().target_heading = heading;
    turn_to_target(&mut w.chars.list[who], delta_time);
}

/// Whether it is on Harry, `distance` away: it sees him (its senses in this light, scaled by its range), or heard him
/// within the last second.
fn on_harry(w: &mut World, who: usize, distance: i32) -> bool {
    let row = light(w);
    let (sight, ahead, hearing) = (table(w, "sight", row), table(w, "sight_ahead", row), table(w, "hearing", row));
    let range = stat(w, who, "range");
    let delta_time = w.clock.delta_time;
    let n = w.chars.list[who].nurse_mut();
    if n.heard_timer > 0 {
        n.heard_timer = n.heard_timer.wrapping_sub(delta_time as i16);
    }
    if harry_noticed(w, who, distance, hearing) != 0 {
        w.chars.list[who].nurse_mut().heard_timer = q12(1.0) as i16;
    }
    sees_harry(w, who, mul(sight, range), mul(ahead, range)) || w.chars.list[who].nurse().heard_timer > 0
}

/// It wanders until it is on Harry, then chases him, closing in once he is within 3 times its range, less than 60 degrees
/// off its heading and alive. Standing or walking, it changes its stance at random, and 1 time in 32 twitches.
fn hunt(w: &mut World, who: usize) {
    let distance = distance_to_harry(w, who);
    let off = turn_to_harry(w, who).abs();
    if w.chars.list[who].state_step == 0 {
        let heading = clear_near(w, who, q12(1.0));
        let c = &mut w.chars.list[who];
        c.nurse_mut().timer = 0;
        c.nurse_mut().target_heading = heading;
        next_step(c);
    }
    let found = on_harry(w, who, distance);
    w.chars.list[who].attack.phase = NO_ATTACK;
    match (w.chars.list[who].state_step, found) {
        (1, false) => wander(w, who),
        (2, false) => w.chars.list[who].state_step = 1,
        (1 | 2, true) => {
            w.chars.list[who].state_step = 2;
            chase(w, who);
            let range = stat(w, who, "range");
            if distance < mul(range, q12(3.0)) && off < deg(60.0) && w.harry.health > 0 {
                enter(&mut w.chars.list[who], CLOSE_IN);
            }
        }
        _ => {}
    }
    if w.chars.list[who].state_step != 0 && is_standing_or_walking(w.chars.list[who].anim.status) {
        if w.random.next_15_bits() % 32 == 0 {
            let which = (w.random.next_15_bits() >> 7 & 1) as usize;
            let status = table(w, "hunt_twitches", which) as u8;
            let c = &mut w.chars.list[who];
            c.anim.status = status;
            enter(c, TWITCH_A);
            return;
        }
        let which = (w.random.next_15_bits() >> 2 & 3) as usize;
        let status = table(w, "hunt_stances", which) as u8;
        w.chars.list[who].anim.status = status;
    }
}

/// Steps toward Harry to strike (to 0.76 metres: fast, at up to 1.8 times its size, unless in the step-in animation;
/// backing off slowly), or slows to a stop when there; the gap left (negative: too close).
fn step_in(w: &mut World, who: usize) -> i32 {
    let delta_time = w.clock.delta_time;
    let gap = distance_to_harry(w, who).wrapping_sub(STRIKING_DISTANCE);
    let size = stat(w, who, "size");
    let c = &mut w.chars.list[who];
    if gap.abs() > q12(0.03) && c.anim.status != blend(ANIM_STEP_IN) {
        if gap > 0 {
            approach(c, delta_time, q12(8.0), mul(size, q12(1.8)));
        } else {
            approach(c, delta_time, q12(2.0), q12(-0.02));
        }
    } else {
        approach(c, delta_time, q12(3.0), 0);
    }
    gap
}

/// Turns toward Harry, half the frames looking for a clear heading toward him.
fn turn_toward_harry(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    if w.random.next_15_bits() % 256 >= 128 {
        let heading = heading_to_harry(w, who);
        w.chars.list[who].nurse_mut().target_heading = heading;
    }
    turn_to_target(&mut w.chars.list[who], delta_time);
}

/// Whether another puppet (from another spawn point), alive and standing, is within 4 metres of it, as the list stands
/// now.
fn other_puppet_near(w: &World, who: usize) -> bool {
    let c = &w.chars.list[who];
    w.chars.list.iter().any(|other| {
        is_puppet(other.kind)
            && other.health > 0
            && other.spawn_point != c.spawn_point
            && !farther_xz(c.position, other.position, q12(4.0))
            && other.flags & DOWN == 0
    })
}

/// It turns to face Harry (slowing to a stop), steps in and, close enough, grabs him (another puppet near and nobody
/// holding him: within 0.1 metres) or swings at him (within 0.15). Back to hunting when it loses him or he is dead.
fn close_in(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let status = w.chars.list[who].anim.status;
    let to_harry = turn_to_harry(w, who);
    let off = to_harry.abs();
    let distance = mul(distance_to_harry(w, who), q12(1.1));
    let found = on_harry(w, who, distance);
    if w.harry.health < 0 || !found {
        let c = &mut w.chars.list[who];
        enter(c, HUNT);
        c.anim.status = blend(ANIM_WALK);
        return;
    }
    let mut step = w.chars.list[who].state_step;
    if step == 0 {
        if off >= deg(10.1) {
            let c = &mut w.chars.list[who];
            turn(c, to_harry, this_frame(delta_time, deg(45.0)) as i16);
            approach(c, delta_time, q12(1.0), 0);
            return;
        }
        w.chars.list[who].state_step = 1;
        step = 1;
    }
    if step == 1 {
        let c = &mut w.chars.list[who];
        if status >= blend(ANIM_STAND) && status < blend(ANIM_WALK) {
            c.anim.status = blend(ANIM_STEP_IN_STANDING);
        } else if status >= blend(ANIM_WALK) && status < blend(ANIM_WAIT) {
            c.anim.status = blend(ANIM_STEP_IN);
        } else {
            return;
        }
        next_step(c);
        turn_toward_harry(w, who);
        step = 2;
    }
    if step == 2 {
        w.chars.list[who].attack.phase = NO_ATTACK;
        let gap = step_in(w, who);
        if !harry_held(w) && other_puppet_near(w, who) {
            if gap < q12(0.1) {
                enter(&mut w.chars.list[who], GRAB);
            }
        } else if gap < q12(0.15) {
            let swing = w.harry.frozen as i16;
            let c = &mut w.chars.list[who];
            c.nurse_mut().swing = swing;
            enter(c, ATTACK);
            c.anim.status = blend(ANIM_WALK);
        }
        turn_toward_harry(w, who);
    }
}

/// It stands still until it is on Harry, then hunts him, with one of its two stances.
fn wait(w: &mut World, who: usize) {
    if w.chars.list[who].state_step == 0 {
        let c = &mut w.chars.list[who];
        c.nurse_mut().timer = 0;
        c.anim.status = blend(ANIM_WAIT);
        next_step(c);
    }
    let distance = distance_to_harry(w, who);
    if on_harry(w, who, distance) {
        let status = if w.random.next_15_bits() & 0x80 != 0 { blend(ANIM_TWITCH_A) } else { blend(ANIM_TWITCH_B) };
        let c = &mut w.chars.list[who];
        enter(c, HUNT);
        c.anim.status = status;
    }
}

/// It walks about its spawn point (now and then heading for a point up to 1.5 metres from it), changing its stance at
/// random and 1 time in 16 twitching, until it is on Harry; then it hunts him.
fn pace(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    if w.chars.list[who].state_step == 0 {
        let c = &mut w.chars.list[who];
        c.nurse_mut().timer = 0;
        c.anim.status = blend(ANIM_STAND);
        let heading = clear_near(w, who, q12(1.0));
        let c = &mut w.chars.list[who];
        c.nurse_mut().target_heading = heading;
        next_step(c);
    }
    if is_standing_or_walking(w.chars.list[who].anim.status) {
        if w.random.next_15_bits() % 16 == 0 {
            let state = if w.random.next_15_bits() & 0x80 != 0 { TWITCH_A } else { TWITCH_B };
            enter(&mut w.chars.list[who], state);
        } else {
            let which = (w.random.next_15_bits() >> 2 & 3) as usize;
            let status = table(w, "pace_stances", which) as u8;
            w.chars.list[who].anim.status = status;
        }
    }
    let distance = distance_to_harry(w, who);
    if on_harry(w, who, distance) {
        enter(&mut w.chars.list[who], HUNT);
        return;
    }
    approach(&mut w.chars.list[who], delta_time, q12(1.4), PACE_SPEED);
    if w.random.next_15_bits() % 64 == 0 {
        let (home_x, home_z) = (w.chars.list[who].nurse().home_x, w.chars.list[who].nurse().home_z);
        let x = home_x.wrapping_add(w.random.next_15_bits() % q12(3.0) - q12(1.5));
        let z = home_z.wrapping_add(w.random.next_15_bits() % q12(3.0) - q12(1.5));
        let heading = heading_toward(w, who, x, z);
        w.chars.list[who].nurse_mut().target_heading = heading;
    }
    turn_to_target(&mut w.chars.list[who], delta_time);
}

/// It steps back after a grab that missed, slowing to a stop; back to hunting once that is over.
fn miss(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if c.state_step == 0 {
        c.anim.status = blend(ANIM_BACK_OFF);
        next_step(c);
    }
    if c.anim.status == blend(ANIM_WALK) {
        enter(c, HUNT);
    }
    approach(c, delta_time, q12(4.0), 0);
}

/// Runs its control state.
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    match w.chars.list[who].control_state {
        ATTACK => attack(w, s, who),
        FLINCH => flinch(w, s, who),
        FALL_PUSHED => fall(w, s, who, 1),
        FALL => fall(w, s, who, 0),
        GRAB => grab(w, who),
        TWITCH_A => twitch(w, s, who, 0),
        TWITCH_B => twitch(w, s, who, 1),
        BACK_OFF => back_off(w, who),
        HUNT => hunt(w, who),
        WAIT => wait(w, who),
        PACE => pace(w, who),
        CLOSE_IN => close_in(w, who),
        MISS => miss(w, who),
        _ => {}
    }
}

/// Its blow, while swinging (its swing's attack) or grabbing: from its hand at Harry, straight ahead and level; marks
/// `HIT_HARRY` when it hits him.
fn check_blow(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    c.nurse_mut().flags &= !HIT_HARRY;
    let control = c.control_state;
    if control != ATTACK && control != GRAB {
        return;
    }
    let (kind, heading) = (c.kind, c.rotation[1]);
    let Some(hand) = w.chars.models.kind_mut(kind).and_then(|m| {
        (m.bones.list.len() > HAND_BONE).then(|| m.bones.world(HAND_BONE).translation.map(|v| v << 4))
    }) else {
        return;
    };
    let attack = if control == ATTACK { stat(w, who, "swing_attack") } else { GRAB_ATTACK };
    let table = anim_table(w, who);
    if combat::start_attack(w, who, table, 1, attack, hand, heading, deg(90.0) as i16) != -1 {
        w.chars.list[who].nurse_mut().flags |= HIT_HARRY;
    }
}

/// Moves it for the frame: its own speed along its heading plus the push of the last hit (`push_taken` of it), falling;
/// then the push dies away (its square shifted down once per frame of the step).
fn move_with_push(w: &mut World, who: usize) {
    let data = w.data.clone();
    let taken = stat(w, who, "push_taken");
    let (gravity, frames) = (w.clock.gravity, w.clock.frames);
    let c = &mut w.chars.list[who];
    let [push_x, _, push_z] = c.nurse().push;
    let speed = c.move_speed;
    let dir_x = maths::sin(&data, c.rotation[1] as i32);
    let dir_z = maths::cos(&data, c.rotation[1] as i32);
    let x = mul(taken, push_x).wrapping_add(mul(speed, dir_x));
    let z = mul(taken, push_z).wrapping_add(mul(speed, dir_z));
    c.move_speed = maths::sqrt12(mul(x, x).wrapping_add(mul(z, z)) as u32) as i32;
    c.heading = maths::atan2(x, z) as i16;
    c.fall_speed = c.fall_speed.wrapping_add(gravity);
    move_character(w, who, 0, 0);
    let c = &mut w.chars.list[who];
    c.move_speed = speed;
    let die_away = |before: i32| {
        let after = maths::sqrt12(mul(before, before).wrapping_shr(frames as u32) as u32) as i32;
        if before <= 0 { after.wrapping_neg() } else { after }
    };
    let n = c.nurse_mut();
    n.push = n.push.map(die_away);
    c.rotation[1] = wrap_signed(c.rotation[1] as i32) as i16;
}

/// Its head's parts shown (head 1-3 shows that head's; the game hides the others first).
fn show_head(w: &mut World, who: usize) {
    let c = &w.chars.list[who];
    let (kind, head) = (c.kind, c.nurse().head);
    if is_puppet(kind)
        && head != 0
        && let Some(m) = w.chars.models.kind_mut(kind)
    {
        m.skeleton.show_parts(&HEADS_ALL, false);
        if let Some(parts) = HEADS.get(head as usize - 1) {
            m.skeleton.show_parts(parts, true);
        }
    }
}

/// Animates it: its head, its bones placed and posed by its animation, its root scaled to its size, and the sound of the
/// keyframe it moved to when that changed.
fn animate(w: &mut World, s: &mut Services<'_>, who: usize) {
    let table = anim_table(w, who);
    let size = stat(w, who, "size");
    let before = keyframe_sound(w, who);
    show_head(w, who);
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    let super::Chars { list, models, map_anims, .. } = &mut w.chars;
    let c = &mut list[who];
    if let Some(m) = models.kind_mut(c.kind) {
        let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
        m.bones.fit(1);
        let root = &mut m.bones.list[0];
        root.local = Transform { rotation, translation };
        root.fresh = 0;
        if c.anim.status != 0
            && let Some(file) = m.anim_file.clone()
        {
            let info = map_anims[table][c.anim.status as usize];
            anim::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
        }
        scale_bone(&mut m.bones, 0, size, size, size);
    }
    let after = keyframe_sound(w, who);
    if after != before && after != NO_SOUND {
        play_sound(w, s, who, after);
    }
}

/// Its collision shape fitted to its bones: the box from its head down to its lower shin, its middle between head and
/// torso; the cylinder around the four bones (grown or shrunk toward it by `shape::ease_radius`).
fn fit_shape(w: &mut World, who: usize) {
    let kind = w.chars.list[who].kind;
    let Some(m) = w.chars.models.kind_mut(kind) else { return };
    if m.bones.list.len() <= RIGHT_SHIN_BONE {
        return;
    }
    let [torso, head, right_shin, left_shin] = [TORSO_BONE, HEAD_BONE, RIGHT_SHIN_BONE, LEFT_SHIN_BONE].map(|b| m.bones.world(b).translation);
    let c = &mut w.chars.list[who];
    let y = c.position[1];
    let (right_y, left_y, head_y) = (right_shin[1] << 4, left_shin[1] << 4, head[1] << 4);
    c.shape.top = head_y.wrapping_sub(y.wrapping_add(q12(0.25))) as i16;
    c.shape.bottom = y as i16;
    let shin_y = if right_y >= left_y { left_y } else { right_y };
    c.shape.height = shin_y.wrapping_sub(c.shape.bottom as i32) as i16;
    c.shape.eyes = (head_y.wrapping_add(torso[1] << 4) / 2).wrapping_sub(y) as i16;
    let (middle, radius) = shape::ground_circle(&[torso, head, right_shin, left_shin]);
    let (offset_x, offset_z) = (middle[0].wrapping_sub(c.position[0]), middle[1].wrapping_sub(c.position[2]));
    let radius = shape::ease_radius(radius.wrapping_add(q12(0.05)), c.shape.radius as i32);
    c.shape.outer_radius = radius.wrapping_sub(q12(0.05)) as i16;
    c.shape.radius = radius as i16;
    c.shape.box_x = offset_x as i16;
    c.shape.box_z = offset_z as i16;
    shape::ease_cylinder(c, offset_x, offset_z);
}

/// Its collision shape for the frame: fitted to its bones while it is drawn, else a fixed box 1.7 metres tall.
fn update_shape(w: &mut World, who: usize) {
    if w.chars.list[who].anim.visible {
        fit_shape(w, who);
        return;
    }
    let c = &mut w.chars.list[who];
    let y = c.position[1];
    c.shape.bottom = y as i16;
    c.shape.height = y as i16;
    c.shape.top = y.wrapping_sub(q12(1.7)) as i16;
    c.shape.eyes = y.wrapping_sub(q12(1.0)) as i16;
}

#[cfg(test)]
mod tests;
