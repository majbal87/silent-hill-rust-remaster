// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Twinfeeler: the giant larva in the pit below the fence (map4_s03), the boss there. It lives under the ground, rises near
//! Harry to spit acid at him and burrows again.
//!
//! Set up (`init`), it waits underground (`idle`) until the place's scripts raise it (`first_rise`), send it under (`send_underground`)
//! or have it burst through the wall once beaten (`break_out`). Tunnelling for 2 seconds (`tunnel`) it picks a spot in a
//! 2-metre cell near where Harry is heading (`resurface_spot`) and rises from it, spitting (`rise_and_spit`); then it inches forward
//! (`inch_forward`) until the ground ahead leaves the patch it moves on, and burrows (`burrow`). At 20 health or less it is beaten
//! (`beaten`): stunned, then it inches forward and burrows, and the place's flag 326 says so. Before the fight the kind's update is
//! the larvae's (`larva`), small crawlers that die from one hit; the place's script gives it its own update (`wake`).
//!
//! Each frame (`fight`): the frame's hits, its control state, its move, a state just begun run again, its animation, its collision
//! shape, its body's blow on Harry, its legs' dirt, the dirt effects (`dirt`), its parts under the ground hidden and the four
//! cylinders on its bones.
//!
//! Each Twinfeeler's own values are its `Twinfeeler` (its character's kind state); the place's own (the update switch, the cell search
//! table it shuffles as it goes, the dirt) are the `Work` in `Chars`, fresh each time the place's file is read.
//!
//! Left out, the game never reaches them: its control states 2 (recoil), 5 (rising turning), 7 and 8 (standing, its spit standing).
//! Tunnelling picks state 5 only for a heading 45 degrees off the line to Harry and `resurface_spot` puts it on that line; a hit
//! recoils (state 2) only during animations it plays when it has no health to hit. Listed in the differences.
//!
//! Facts: the translation's actor/enemy/twinfeeler.rs and its Version 2 copy; its tables read from map4_s03's file (one copy of its code
//! in the game).
//!
//! Fixed numbers, who decided them (the game's own, all): every speed, keyframe, time, table and sound below; the cells' grid is 9 by
//! 5 of 2 metres from (113, 135) (the game's data). Bugs of the original fixed: a dirt slot read only the first slot's step and timer; the
//! fallback ground in `surface` read where it was before moving; a larva's first height read past its table (the differences list).

pub mod dirt;
mod larva;
#[cfg(test)]
mod tests;

use engine::Services;
use engine::named::Value;

use super::enemy::{self, approach, deg, q12};
use super::{Character, KindState, NO_RADIO_STATIC, mark_enemy_killed, npc, with_space};
use crate::anim::{self as animation, Pose};
use crate::combat;
use crate::maths::{self, Transform, wrap_signed};
use crate::physics::movement::move_character;
use crate::physics::{Extra, STATE_4, STATE_NPC};
use crate::sound::requests;
use crate::{World, events};

/// Control states: before it is set up; a larva crawling (as set up in `larva`); tunnelling, burrowing, rising to spit, beaten,
/// inching forward, waiting underground, its first rise, breaking out.
const NONE: u8 = 0;
const CRAWL: u8 = 1;
const TUNNEL: u8 = 3;
const BURROW: u8 = 4;
const RISE_TO_SPIT: u8 = 6;
const BEATEN: u8 = 9;
const INCH_FORWARD: u8 = 10;
const IDLE: u8 = 11;
const FIRST_RISE: u8 = 12;
const BREAK_OUT: u8 = 13;

/// Its animations: none; rising out of the ground; burrowing into it; inching forward; out of the stun; stunned; up from idle; idle (the
/// end of most); the end of the stun; breaking out.
const STILL: i32 = 0;
const RESURFACE: i32 = 1;
const BURROWING: i32 = 2;
const INCHING: i32 = 8;
const STUN_TO_IDLE: i32 = 11;
const STUN_START: i32 = 16;
const IDLE_TO_STAND: i32 = 17;
const IDLE_ANIM: i32 = 18;
const STUN_END: i32 = 22;
const BREAKING_OUT: i32 = 23;

/// Its flags: it is underground; its body has struck Harry.
const STRUCK: u32 = 1 << 0;
const UNDERGROUND: u32 = 1 << 2;

/// Character flags: beaten, Harry takes no damage from it; hit.
const BEATEN_FLAG: i16 = 1 << 1;
const HIT: i16 = 1 << 2;

/// Its sounds and their loudness: stunned, burrowing, spitting, inching forward, rising. The loops stopped by id.
const STUN_SOUND: i32 = 1558;
const BURROW_SOUND: i32 = 1559;
const SPIT_SOUND: i32 = 1561;
const INCH_SOUND: i32 = 1567;
const RISE_SOUND: i32 = 1566;
const LOUDNESS: i32 = 255;

/// Its body's attack while it rises; its bones low on its body and at its head; the story flag once it is beaten.
const BODY_ATTACK: i32 = 61;
const LOW_BONE: usize = 6;
const HEAD: usize = 14;
const BEATEN_EVENT: i32 = 326;

/// Where it rises in the cutscene and where it breaks out, facing +x (4.12).
const FIRST_RISE_AT: [i32; 2] = [q12(118.5), q12(137.9)];
const BREAK_OUT_AT: [i32; 2] = [q12(131.0), q12(140.0)];

/// By animation (in pairs of anim statuses), what a hit does: bit 1 set, it stands up before the stun; the game's table.
const ANIM_HIT_FLAGS: [u8; 24] = [0, 7, 7, 3, 3, 3, 3, 3, 3, 0, 0, 3, 0, 0, 0, 0, 0, 0, 3, 3, 3, 3, 3, 7];

/// The cells it may rise in, 9 by 5, 2 metres each from (113, 135); bit 0: not there.
const CELLS: [u8; 45] = [
    1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1,
];

/// The patch it inches forward on (256ths of a metre): x and z, its size along each.
const PATCH: [i32; 4] = [30080, 35840, 1536, 819];

/// For each eighth of Harry's facing, the three cells around one it prefers, as 3 by 3 indices (the game's table, which it shuffles as it
/// goes).
const PREFERRED: [[u8; 3]; 8] = [[0, 1, 2], [1, 2, 5], [2, 5, 8], [5, 8, 7], [8, 7, 6], [7, 6, 3], [6, 3, 0], [3, 0, 1]];

/// Its part groups (up to 6 node numbers each, counted from 1, -1 ends a group), the first group still under the ground by keyframe while
/// it rises (below 32) and how many while it burrows (keyframes 32 to 72).
const PART_GROUPS: [[i8; 6]; 11] = [
    [18, 19, 20, 21, 22, 23],
    [16, 17, -1, 0, 0, 0],
    [15, 32, 33, 34, 35, -1],
    [13, 14, 28, 29, 30, 31],
    [1, 24, 25, 26, 27, -1],
    [2, 3, 36, 37, 38, 39],
    [4, 40, 41, 42, 43, -1],
    [5, 6, 44, 45, 46, 47],
    [7, 48, 49, 50, 51, -1],
    [8, 52, 53, 54, 55, -1],
    [9, 10, 11, 12, -1, 0],
];
const RISING_GROUPS: [i32; 32] = [1, 2, 3, 3, 4, 4, 5, 5, 6, 7, 7, 8, 8, 8, 9, 9, 9, 9, 9, 9, 9, 9, 9, 10, 10, 10, 10, 11, 11, 11, 11, 11];
const BURROWING_GROUPS: [i32; 41] = [
    0, 0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 6, 6, 7, 7, 7, 8, 8, 8, 9, 9, 10, 10, 11, 11, 11,
];

/// How many parts it has.
const PARTS: usize = 56;

/// The bones carrying its four cylinders.
const CYLINDER_BONES: [usize; 4] = [11, 2, 4, 6];

/// Its 16 legs: their bones and the heights (256ths of a metre, y down) below which they count as in the ground.
const LEG_BONES: [usize; 16] = [0x1E, 0x20, 0x1C, 0x1A, 0x18, 0x16, 0x24, 0x22, 0x28, 0x26, 0x2C, 0x2A, 0x30, 0x2E, 0x34, 0x32];
const LEG_MARKS: [i32; 16] = [-25, -25, -30, -30, -40, -40, -66, -66, -30, -30, -20, -20, -23, -23, -28, -28];

/// A Twinfeeler's own values: a larva's time to its next cry; which of its legs are below their marks (a bit each); the push its hits gave
/// it this frame and the amount; its rising's and burrowing's timer; its speed before the push is added; the damage since it last moved
/// on (not read further); its flags; whether a hit should make it stand up first (0 yes); its health while underground, its own being -1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Twinfeeler {
    pub cry_timer: i32,
    pub legs_below: u16,
    pub damage_push: [i32; 3],
    pub damage_amount: i32,
    pub dig_timer: i32,
    pub kept_speed: i32,
    pub hurt: i32,
    pub flags: u32,
    pub stand_first: u16,
    pub kept_health: i32,
}

/// What the place's Twinfeeler keeps: its update its own (once the script woke it), the cell search table, the dirt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub awake: bool,
    pub preferred: [[u8; 3]; 8],
    pub dirt: dirt::Dirt,
}

impl Default for Work {
    fn default() -> Work {
        Work { awake: false, preferred: PREFERRED, dirt: dirt::Dirt::default() }
    }
}

const CLEARED: Twinfeeler = Twinfeeler {
    cry_timer: 0,
    legs_below: 0,
    damage_push: [0; 3],
    damage_amount: 0,
    dig_timer: 0,
    kept_speed: 0,
    hurt: 0,
    flags: 0,
    stand_first: 0,
    kept_health: 0,
};

impl Character {
    fn twinfeeler(&self) -> &Twinfeeler {
        match &self.kind_state {
            KindState::Twinfeeler(t) => t,
            _ => &CLEARED,
        }
    }

    fn twinfeeler_mut(&mut self) -> &mut Twinfeeler {
        if !matches!(self.kind_state, KindState::Twinfeeler(_)) {
            self.kind_state = KindState::Twinfeeler(CLEARED);
        }
        match &mut self.kind_state {
            KindState::Twinfeeler(t) => t,
            _ => unreachable!("made just above"),
        }
    }
}

/// Its own values on the named line (`twinfeeler.<value>`).
pub(super) fn named(t: &Twinfeeler, put: &mut dyn FnMut(&str, Value)) {
    for (name, n) in [
        ("twinfeeler.cry_timer", t.cry_timer as i64),
        ("twinfeeler.legs_below", t.legs_below as i64),
        ("twinfeeler.damage_amount", t.damage_amount as i64),
        ("twinfeeler.dig_timer", t.dig_timer as i64),
        ("twinfeeler.kept_speed", t.kept_speed as i64),
        ("twinfeeler.hurt", t.hurt as i64),
        ("twinfeeler.flags", t.flags as i64),
        ("twinfeeler.stand_first", t.stand_first as i64),
        ("twinfeeler.kept_health", t.kept_health as i64),
    ] {
        put(name, Value::Int(n));
    }
    put("twinfeeler.damage_push", Value::List(t.damage_push.iter().map(|&n| Value::Int(n as i64)).collect()));
}

/// The place's Twinfeeler values on the named line (`twinfeelers.<value>`).
pub(super) fn named_work(work: &Work, put: &mut dyn FnMut(String, Value)) {
    put("twinfeelers.awake".into(), Value::Int(work.awake as i64));
    put("twinfeelers.preferred".into(), Value::List(work.preferred.iter().flatten().map(|&n| Value::Int(n as i64)).collect()));
    dirt::named(&work.dirt, put);
}

/// `a` times `b` (4.12), through 64 bits.
fn mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// Its current anim status.
fn status(c: &Character) -> i32 {
    c.anim.status as i32
}

/// Sets anim status `status`.
fn set_status(c: &mut Character, status: i32) {
    c.anim.status = status as u8;
}

/// Its status is the idle animation's first (the end of most animations).
fn idle_now(c: &Character) -> bool {
    status(c) == enemy::anim(IDLE_ANIM, false)
}

/// Moves to control state `state`, step 0.
fn set_state(c: &mut Character, state: u8) {
    c.control_state = state;
    c.state_step = 0;
}

fn next_step(c: &mut Character) {
    c.state_step = c.state_step.wrapping_add(1);
}

/// Its dig timer down by the frame (`sign` 1), or up (-1).
fn run_dig_timer(c: &mut Character, sign: i32, delta_time: i32) {
    let t = c.twinfeeler_mut();
    t.dig_timer = t.dig_timer.wrapping_sub(delta_time.wrapping_mul(sign));
}

/// No damage and no push left for the frame.
fn clear_damage(c: &mut Character) {
    c.damage = 0;
    c.push = [0; 3];
}

/// Bone `bone`'s world place (4.12), [0; 3] for a model not loaded.
fn bone_position(w: &mut World, who: usize, bone: usize) -> [i32; 3] {
    let kind = w.chars.list[who].kind;
    let Some(model) = w.chars.models.kind_mut(kind) else { return [0; 3] };
    model.bones.fit(bone + 1);
    model.bones.world(bone).translation.map(|v| v << 4)
}

/// Bone `bone`'s world system (256ths), the identity for a model not loaded.
fn bone_world(w: &mut World, who: usize, bone: usize) -> Transform {
    let kind = w.chars.list[who].kind;
    let Some(model) = w.chars.models.kind_mut(kind) else { return Transform::default() };
    model.bones.fit(bone + 1);
    model.bones.world(bone)
}

/// The ground's height at (`x`, `z`).
fn ground_height(w: &mut World, x: i32, z: i32) -> i32 {
    with_space(w, |physics, space, _| physics.ground_at(space, x, z).height)
}

/// Sound `sound` played where it is.
fn play_sound(w: &mut World, s: &mut Services<'_>, who: usize, sound: i32) {
    let at = w.chars.list[who].position;
    requests::play_at(w, s, sound, at, LOUDNESS, 0);
}

/// Its update: the larvae's until the place's script gives the kind its own (`wake`).
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.twinfeeler.awake {
        fight(w, s, who);
    } else {
        larva::update(w, s, who);
    }
}

/// The place's script gives the kind its own update, the fight's.
pub fn wake(w: &mut World) {
    w.chars.twinfeeler.awake = true;
}

/// Its texture file (WARMTEST) read through the file queue (twinfeeler.rs:426-432 `load_texture`): our record cut from
/// it is the rubble's picture, drawn by its name, so the read is let go once in.
pub fn load_texture(w: &mut World, s: &mut Services<'_>) {
    w.files.read::<engine::assets::Picture>(s.loads, &format!("pictures3d/{}", crate::records::pictures3d::DIRT_RUBBLE));
}

/// A Twinfeeler's frame: new, it waits (control state 1) until `init` can set it up. While time runs, the frame's hits, its control state,
/// its move, a state just begun, its animation, its shape, its blow on Harry, the dirt, its parts under the ground, its cylinders; once
/// beaten Harry takes no damage from it; out of inching forward its sound stops. With time stopped it only plays and runs the
/// effects (twinfeeler.rs:380-408).
fn fight(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        load_texture(w, s);
        let c = &mut w.chars.list[who];
        c.control_state = CRAWL;
        c.state_step = 0;
    }
    if w.chars.list[who].control_state != CRAWL || init(w, s, who) {
        if w.clock.delta_time != 0 {
            take_damage(w, who);
            control(w, s, who);
            move_step(w, who);
            if w.chars.list[who].state_step == 0 {
                control(w, s, who);
            }
            animate(w, who);
            update_shape(w, who);
            body_attack(w, who);
            effects(w, who);
            hide_parts(w, who);
            leg_cylinders(w, who);
            let beaten = w.chars.list[who].flags & BEATEN_FLAG != 0;
            w.harry.damage_disabled = beaten;
            if w.chars.list[who].control_state != INCH_FORWARD {
                requests::stop(w, s, INCH_SOUND);
            }
        } else {
            animate(w, who);
            effects(w, who);
        }
    }
}

/// Set up once the place's chunks are loaded (false until then): 3000 health, still, a 0.3-metre cylinder, collision state 4, no damage,
/// underground; its control state its spawn's state step if any, else waiting underground; all its legs below their marks; its
/// health kept aside (-1: not to be targeted); blending into inching at keyframe 258; the dirt set up around it (twinfeeler.rs:424-467).
fn init(w: &mut World, s: &mut Services<'_>, who: usize) -> bool {
    if !crate::map::chunks_loaded(w, s) {
        return false;
    }
    let c = &mut w.chars.list[who];
    c.health = q12(3000.0);
    c.shape.radius = q12(0.3) as i16;
    c.anim.alpha = 0;
    c.move_speed = 0;
    c.heading = c.rotation[1];
    c.shape.state = STATE_4;
    let t = c.twinfeeler_mut();
    t.kept_health = -1;
    t.damage_push = [0; 3];
    t.hurt = 0;
    t.flags = 0;
    go_underground(c);
    c.shape.cylinder_x = 0;
    c.shape.cylinder_z = 0;
    c.flags |= HIT;
    c.control_state = if c.state_step != 0 { c.state_step } else { IDLE };
    c.state_step = 0;
    c.twinfeeler_mut().legs_below = 0xFFFF;
    hide_health(c);
    enemy::set_animation(c, enemy::anim(INCHING, false), 258);
    clear_damage(c);
    let position = c.position;
    dirt::init(w, position);
    w.chars.list[who].flags |= NO_RADIO_STATIC;
    true
}

/// Its opening scene skipped: every leg marked below again, its loops stopped, the dirt set up again (twinfeeler.rs:473-479).
pub fn stop_sounds(w: &mut World, s: &mut Services<'_>, who: usize) {
    w.chars.list[who].twinfeeler_mut().legs_below = 0xFFFF;
    requests::stop(w, s, INCH_SOUND);
    requests::stop(w, s, BURROW_SOUND);
    let at = w.chars.list[who].position;
    dirt::init(w, at);
}

/// The frame's hits, while it has health (underground it has none): kept as it took them, its health down by them (to 0 at least). At
/// 20 or less (and Harry alive) it is beaten: stunned at once or after standing up, by its animation; its health -1; Harry's damage turned
/// back on as that is checked (twinfeeler.rs:487-512; the recoil above 20 health never happens, see the top of this file).
fn take_damage(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    if c.damage > 0 && c.health >= 0 {
        let (push, damage) = (c.push, c.damage);
        let t = c.twinfeeler_mut();
        t.damage_push = push;
        t.damage_amount = damage;
        t.hurt = t.hurt.wrapping_add(damage);
        c.health = c.health.wrapping_sub(damage).max(0);
        let hit_flags = ANIM_HIT_FLAGS.get((status(c) >> 1) as usize).copied().unwrap_or(0);
        if c.health <= q12(20.0) {
            w.harry.damage_disabled = false;
            let harry_dead = w.harry.dead;
            let c = &mut w.chars.list[who];
            if !harry_dead && c.control_state != BEATEN {
                c.twinfeeler_mut().stand_first = (hit_flags & 2 == 0) as u16;
                c.health = -1;
                set_state(c, BEATEN);
                c.flags |= BEATEN_FLAG;
            }
        }
    }
    clear_damage(&mut w.chars.list[who]);
}

/// Runs its control state (twinfeeler.rs:517-534).
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    match w.chars.list[who].control_state {
        IDLE => idle(&mut w.chars.list[who]),
        FIRST_RISE => first_rise(w, s, who),
        BREAK_OUT => break_out(w, s, who),
        RISE_TO_SPIT => rise_and_spit(w, s, who),
        BURROW => burrow(w, s, who),
        TUNNEL => tunnel(w, who),
        BEATEN => beaten(w, s, who),
        INCH_FORWARD => inch_forward(w, s, who),
        _ => {}
    }
}

/// Its move for the frame: along its facing at its speed, plus 3.5 times the push its hits gave it; falling; against the map unless it is
/// underground. Then its speed is its own again, the push dies down (to the square root of its square, halved in power for each vertical
/// blank, keeping its sign), and its heading is kept within a turn (twinfeeler.rs:552-579).
fn move_step(w: &mut World, who: usize) {
    let gravity = w.clock.gravity;
    let vblanks = w.clock.frames;
    let data = std::sync::Arc::clone(&w.data);
    let c = &mut w.chars.list[who];
    let [push_x, _, push_z] = c.twinfeeler().damage_push;
    let speed = c.move_speed;
    c.twinfeeler_mut().kept_speed = speed;
    let heading = c.rotation[1] as i32;
    let (along_x, along_z) = (maths::sin(&data, heading), maths::cos(&data, heading));
    let move_x = mul(push_x, q12(3.5)).wrapping_add(mul(speed, along_x));
    let move_z = mul(push_z, q12(3.5)).wrapping_add(mul(speed, along_z));
    c.move_speed = maths::sqrt12(mul(move_x, move_x).wrapping_add(mul(move_z, move_z)) as u32) as i32;
    c.heading = maths::atan2(move_x, move_z) as i16;
    c.fall_speed = c.fall_speed.wrapping_add(gravity);
    if c.twinfeeler().flags & UNDERGROUND == 0 {
        move_character(w, who, 0, 0);
    }
    let c = &mut w.chars.list[who];
    c.move_speed = c.twinfeeler().kept_speed;
    let die_away = |was: i32| {
        let after = maths::sqrt12(mul(was, was).wrapping_shr(vblanks as u32) as u32) as i32;
        if was <= 0 { after.wrapping_neg() } else { after }
    };
    let t = c.twinfeeler_mut();
    t.damage_push = t.damage_push.map(die_away);
    c.rotation[1] = wrap_signed(c.rotation[1] as i32) as i16;
}

/// Places its bones and plays its animation (none while it is still) (twinfeeler.rs:584-591).
fn animate(w: &mut World, who: usize) {
    let table = npc::table_named(w, "twinfeeler");
    let delta_time = w.clock.delta_time;
    let data = std::sync::Arc::clone(&w.data);
    let super::Chars { list, models, map_anims, .. } = &mut w.chars;
    let c = &mut list[who];
    let Some(m) = models.kind_mut(c.kind) else { return };
    let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
    m.bones.fit(1);
    let root = &mut m.bones.list[0];
    root.local = Transform { rotation, translation };
    root.fresh = 0;
    if status(c) == enemy::anim(STILL, false) {
        return;
    }
    let Some(info) = table.and_then(|t| map_anims.get(t)).and_then(|t| t.get(c.anim.status as usize)).copied() else { return };
    let Some(file) = m.anim_file.clone() else { return };
    animation::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
}

/// Its collision shape: shown, from its head (`shape_from_head`); hidden, a box from a metre above its place down to it
/// (twinfeeler.rs:597-608).
fn update_shape(w: &mut World, who: usize) {
    if w.chars.list[who].anim.visible {
        shape_from_head(w, who);
        return;
    }
    let c = &mut w.chars.list[who];
    let y = c.position[1];
    c.shape.bottom = y as i16;
    c.shape.height = y as i16;
    c.shape.top = y.wrapping_sub(q12(1.0)) as i16;
    c.shape.eyes = y.wrapping_sub(q12(0.5)) as i16;
}

/// Its collision shape from its head (burrowing, from a bone low on its body): its box's top a quarter metre above the head, its
/// bottom the top or its height, whichever is less (the game compares the top, relative, with the height, absolute: kept); a
/// half-metre cylinder (0.4 outer); the shapes eased toward the head (twinfeeler.rs:616-635).
fn shape_from_head(w: &mut World, who: usize) {
    let bone = if status(&w.chars.list[who]) == enemy::anim(BURROWING, true) { LOW_BONE } else { HEAD };
    let [x, y, z] = bone_position(w, who, bone);
    let c = &mut w.chars.list[who];
    let base_y = c.position[1];
    let off_x = x.wrapping_sub(c.position[0]);
    let off_z = z.wrapping_sub(c.position[2]);
    let head = y.wrapping_sub(base_y);
    let top = head.wrapping_sub(q12(0.25));
    c.shape.top = top as i16;
    c.shape.bottom = (if top >= base_y { base_y } else { top }) as i16;
    c.shape.height = head.wrapping_add(q12(0.25)) as i16;
    c.shape.radius = q12(0.5) as i16;
    c.shape.eyes = head as i16;
    c.shape.outer_radius = q12(0.4) as i16;
    ease_cylinder(c, off_x, off_z, q12(1.0));
    c.shape.box_x = c.shape.cylinder_x;
    c.shape.box_z = c.shape.cylinder_z;
}

/// The game's cylinder ease: its offset set to (`x`, `z`), but within `range`'s square (the bigger squared metre) of the old one by a
/// sixteenth-unit step at a time (actor/enemy/shape.rs:51-80).
fn ease_cylinder(c: &mut Character, x: i32, z: i32, range: i32) {
    /// The step of the offset's easing: a sixteenth-metre.
    const STEP: i32 = 0x100;
    let square = |v: i32| mul(v, v);
    let mut away_x = (c.shape.cylinder_x as i32).wrapping_sub(x);
    let mut away_z = (c.shape.cylinder_z as i32).wrapping_sub(z);
    let (mut new_x, mut new_z) = (x, z);
    let distance_sq = square(away_x).wrapping_add(square(away_z));
    if distance_sq > ((range as i64 * 4) >> 12) as i32 {
        let distance = maths::sqrt12(distance_sq as u32) as i32;
        let scale = (distance.wrapping_sub(STEP).wrapping_mul(q12(1.0))) / distance;
        let shrink = |away: i32| {
            let scaled = scale.wrapping_mul(away);
            (if scaled < 0 { scaled.wrapping_add(q12(1.0) - 1) } else { scaled }) >> 12
        };
        away_x = shrink(away_x);
        away_z = shrink(away_z);
        new_x = new_x.wrapping_add(away_x);
        new_z = new_z.wrapping_add(away_z);
    }
    c.shape.cylinder_x = new_x as i16;
    c.shape.cylinder_z = new_z as i16;
}

/// Rising to spit its head strikes Harry (its body's attack, ahead within 90 degrees); a blow that lands marks it (twinfeeler.rs:641-660).
fn body_attack(w: &mut World, who: usize) {
    if w.chars.list[who].control_state != RISE_TO_SPIT {
        return;
    }
    let from = bone_position(w, who, HEAD);
    let heading = w.chars.list[who].rotation[1];
    let table = npc::table_named(w, "twinfeeler").unwrap_or(0);
    if combat::start_attack(w, who, table, 1, BODY_ATTACK, from, heading, deg(90.0) as i16) != -1 {
        let t = w.chars.list[who].twinfeeler_mut();
        t.flags |= STRUCK;
    }
}

/// While time runs, its legs' dirt; then the dirt effects run (twinfeeler.rs:666-672).
fn effects(w: &mut World, who: usize) {
    if w.clock.delta_time != 0 {
        leg_dirt(w, who);
    }
    let heading = w.chars.list[who].rotation[1] as i32;
    dirt::run(w, heading);
}

/// Its legs' dirt: each of its 16 legs that has crossed its mark since the last frame throws up dust where it is, on the ground (a cloud),
/// and off the patch while it is above the ground it leaves a mark; the leg's cloud and mark by its pair (twinfeeler.rs:680-701).
fn leg_dirt(w: &mut World, who: usize) {
    let above_ground = (w.chars.list[who].twinfeeler().flags & UNDERGROUND) == 0;
    for (i, (&bone, &mark)) in LEG_BONES.iter().zip(&LEG_MARKS).enumerate() {
        let leg = bone_world(w, who, bone).translation;
        let t = w.chars.list[who].twinfeeler_mut();
        if crossed_mark(i as i32, leg[1], mark, &mut t.legs_below) {
            let at = [leg[0] << 4, 0, leg[2] << 4];
            let kind = (i as i32 >> 2) + (i as i32 & 1);
            dirt::start_leg_cloud(w, at, kind);
            if off_patch(leg[0], leg[2]) && above_ground {
                dirt::start_mark(w, at, kind);
            }
        }
    }
}

/// Notes in bit `bit` of `bits` whether `y` is below `mark`; whether that changed (twinfeeler.rs:706-715).
fn crossed_mark(bit: i32, y: i32, mark: i32, bits: &mut u16) -> bool {
    let was = (*bits as i32 >> bit) & 1;
    let below = (mark < y) as i32;
    if below != 0 {
        *bits |= 1 << bit;
    } else {
        *bits &= !(1u16 << bit);
    }
    was ^ below != 0
}

/// Hides the parts of it still under the ground: all shown; then by its animation's keyframe, rising (below 32) the groups from the
/// keyframe's first one, burrowing (32 to 72) the keyframe's number of groups from the first. Each is drawn crushed in the game (its
/// matrix cleared: zero size), the same as hidden (twinfeeler.rs:722-748).
fn hide_parts(w: &mut World, who: usize) {
    let c = &w.chars.list[who];
    let keyframe = (c.anim.time >> 12) as u32;
    let kind = c.kind;
    let Some(model) = w.chars.models.kind_mut(kind) else { return };
    let nodes = &mut model.skeleton.nodes;
    for node in nodes.iter_mut().take(PARTS) {
        node.hidden = false;
    }
    let mut collapse = |group: i32| {
        for &number in &PART_GROUPS[group as usize] {
            if number == -1 {
                break;
            }
            if let Some(node) = nodes.get_mut(number as usize - 1) {
                node.hidden = true;
            }
        }
    };
    if keyframe < 32 {
        for group in RISING_GROUPS[keyframe as usize]..11 {
            collapse(group);
        }
    } else if keyframe.wrapping_sub(32) < 41 {
        for group in 0..BURROWING_GROUPS[keyframe as usize - 32] {
            collapse(group);
        }
    }
}

/// Its four cylinders on its bones: 0.45 metres wide, from 0.3 metres above the bone down to its place, collision state NPC
/// (twinfeeler.rs:764-782).
fn leg_cylinders(w: &mut World, who: usize) {
    let mut extras = Vec::with_capacity(4);
    for &bone in &CYLINDER_BONES {
        let [x, y, z] = bone_position(w, who, bone);
        let base_y = w.chars.list[who].position[1];
        extras.push(Extra {
            position: [x, y, z],
            top: base_y as i16,
            bottom: y.wrapping_sub(q12(0.3)) as i16,
            radius: q12(0.45) as i16,
            state: STATE_NPC,
        });
    }
    w.chars.list[who].shape.extras = extras;
}

/// Gives it back the health it kept aside.
fn restore_health(c: &mut Character) {
    c.health = c.twinfeeler().kept_health;
}

/// Keeps its health aside, leaving -1 (nothing targets it), unless already done.
fn hide_health(c: &mut Character) {
    if c.health >= 0 {
        let health = c.health;
        c.twinfeeler_mut().kept_health = health;
        c.health = -1;
    }
}

/// Up onto the ground: the ground a metre ahead of it; failing that (below 1 metre down: none), the ground where it is; failing that, the
/// ground at its first rise, where it is moved (the game reads where it was again: fixed). No longer underground (twinfeeler.rs:838-858).
fn surface(w: &mut World, who: usize) {
    let c = &w.chars.list[who];
    let heading = c.rotation[1] as i32;
    let (x, z) = (c.position[0], c.position[2]);
    let (ahead_x, ahead_z) = (x.wrapping_add(mul(maths::sin(&w.data, heading), q12(1.0))), z.wrapping_add(mul(maths::cos(&w.data, heading), q12(1.0))));
    let mut y = ground_height(w, ahead_x, ahead_z);
    let mut at = (x, z);
    if y < q12(-1.0) {
        y = ground_height(w, x, z);
        if y < q12(-1.0) {
            at = (FIRST_RISE_AT[0], FIRST_RISE_AT[1]);
            y = ground_height(w, at.0, at.1);
        }
    }
    let c = &mut w.chars.list[who];
    (c.position[0], c.position[2]) = at;
    c.position[1] = y;
    let t = c.twinfeeler_mut();
    t.flags &= !UNDERGROUND;
}

/// Underground: 10 metres down.
fn go_underground(c: &mut Character) {
    c.position[1] = q12(10.0);
    let t = c.twinfeeler_mut();
    t.flags |= UNDERGROUND;
}

/// Has it rise for the fight (not yet set up: its state step, which `init` makes its state).
pub fn start_first_rise(c: &mut Character) {
    start(c, FIRST_RISE);
}

/// Has it break out through the wall (not yet set up: its state step).
pub fn start_break_out(c: &mut Character) {
    start(c, BREAK_OUT);
}

/// Sends it underground to tunnel (not yet set up: its state step).
pub fn send_underground(c: &mut Character) {
    start(c, TUNNEL);
}

fn start(c: &mut Character, state: u8) {
    // Control state 2 is the first of a fully set up one (the game's own test).
    if c.control_state >= 2 {
        set_state(c, state);
    } else {
        c.state_step = state;
    }
}

/// Waits underground: first still, its health kept aside.
fn idle(c: &mut Character) {
    if c.state_step == 0 {
        hide_health(c);
        c.move_speed = 0;
        next_step(c);
    }
    go_underground(c);
}

/// Its first rise: at (118.5, 137.9) facing +z, its dirt; 0.7 s later it rises (1.8 metres a second); done, it inches forward a second
/// (1.2), then burrows (0.8877); done, it waits underground (twinfeeler.rs:918-966).
fn first_rise(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    if w.chars.list[who].state_step == 0 {
        let c = &mut w.chars.list[who];
        c.rotation[1] = 0;
        c.heading = 0;
        (c.position[0], c.position[2]) = (FIRST_RISE_AT[0], FIRST_RISE_AT[1]);
        dirt::start_dirt(w, who, dirt::Kind::Resurface);
        let c = &mut w.chars.list[who];
        c.twinfeeler_mut().dig_timer = q12(0.7);
        next_step(c);
    }
    let c = &mut w.chars.list[who];
    match c.state_step {
        1 | 2 => {
            if c.state_step == 1 && c.twinfeeler().dig_timer < 0 {
                surface(w, who);
                let c = &mut w.chars.list[who];
                c.move_speed = q12(1.8);
                set_status(c, enemy::anim(RESURFACE, false));
                play_sound(w, s, who, RISE_SOUND);
                next_step(&mut w.chars.list[who]);
            }
            if idle_now(&w.chars.list[who]) {
                let c = &mut w.chars.list[who];
                c.twinfeeler_mut().dig_timer = q12(1.0);
                c.move_speed = q12(1.2);
                set_status(c, enemy::anim(INCHING, false));
                play_sound(w, s, who, INCH_SOUND);
                next_step(&mut w.chars.list[who]);
            }
        }
        3 => {
            if c.twinfeeler().dig_timer < 0 {
                c.move_speed = q12(0.8877);
                requests::stop(w, s, INCH_SOUND);
                play_sound(w, s, who, BURROW_SOUND);
                let c = &mut w.chars.list[who];
                set_status(c, enemy::anim(BURROWING, false));
                dirt::start_dirt(w, who, dirt::Kind::Burrow);
                next_step(&mut w.chars.list[who]);
            }
        }
        4 => {
            if idle_now(c) {
                set_state(c, IDLE);
                requests::stop(w, s, BURROW_SOUND);
            }
        }
        _ => {}
    }
    run_dig_timer(&mut w.chars.list[who], 1, delta_time);
}

/// Breaks out through the wall: at (131, 140) facing +x, its dirt, counted killed; 0.7 s later it breaks out (1.35 metres a second); done, it
/// burrows (0.8877); done, it waits underground, from that state's step 1 (twinfeeler.rs:973-1014).
fn break_out(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    if w.chars.list[who].state_step == 0 {
        let c = &mut w.chars.list[who];
        (c.position[0], c.position[2]) = (BREAK_OUT_AT[0], BREAK_OUT_AT[1]);
        c.rotation[1] = deg(90.0) as i16;
        c.heading = deg(90.0) as i16;
        dirt::start_dirt(w, who, dirt::Kind::Resurface);
        let c = &mut w.chars.list[who];
        c.twinfeeler_mut().dig_timer = q12(0.7);
        mark_enemy_killed(w, who);
        next_step(&mut w.chars.list[who]);
    }
    let c = &mut w.chars.list[who];
    match c.state_step {
        1 => {
            if c.twinfeeler().dig_timer < 0 {
                surface(w, who);
                let c = &mut w.chars.list[who];
                set_status(c, enemy::anim(BREAKING_OUT, false));
                c.move_speed = q12(1.35);
                play_sound(w, s, who, RISE_SOUND);
                next_step(&mut w.chars.list[who]);
            }
        }
        2 => {
            if idle_now(c) {
                c.move_speed = q12(0.8877);
                set_status(c, enemy::anim(BURROWING, false));
                play_sound(w, s, who, BURROW_SOUND);
                next_step(&mut w.chars.list[who]);
            }
        }
        3 => {
            if idle_now(c) {
                c.control_state = IDLE;
                c.state_step = 1;
                requests::stop(w, s, BURROW_SOUND);
            }
        }
        _ => {}
    }
    run_dig_timer(&mut w.chars.list[who], 1, delta_time);
}

/// Rises to spit: its dirt; 0.7 s later it rises with its health back (1.8 metres a second); past keyframe 5 it spits a glob from its
/// head at a metre above Harry's feet; rising it turns toward Harry. Done, it inches forward (twinfeeler.rs:1021-1065).
fn rise_and_spit(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    if w.chars.list[who].state_step == 0 {
        dirt::start_dirt(w, who, dirt::Kind::Resurface);
        let c = &mut w.chars.list[who];
        c.twinfeeler_mut().dig_timer = q12(0.7);
        next_step(c);
    }
    let c = &mut w.chars.list[who];
    let keyframe = c.anim.time >> 12;
    match c.state_step {
        1 => {
            if c.twinfeeler().dig_timer < 0 {
                restore_health(c);
                surface(w, who);
                let c = &mut w.chars.list[who];
                c.move_speed = q12(1.8);
                set_status(c, enemy::anim(RESURFACE, false));
                play_sound(w, s, who, RISE_SOUND);
                next_step(&mut w.chars.list[who]);
            }
        }
        2 | 3 => {
            if c.state_step == 2 && keyframe > 5 {
                play_sound(w, s, who, SPIT_SOUND);
                let from = bone_position(w, who, HEAD);
                let harry = w.harry.position;
                let to = [harry[0], harry[1].wrapping_sub(q12(1.0)), harry[2]];
                crate::effects::acid::spit(w, from, to);
                next_step(&mut w.chars.list[who]);
            }
            turn_to_harry(w, who, keyframe);
        }
        _ => {}
    }
    let c = &mut w.chars.list[who];
    if idle_now(c) {
        set_state(c, INCH_FORWARD);
    }
    run_dig_timer(c, 1, delta_time);
}

/// Turns toward Harry (unless within 56/4096 of a turn): before keyframe 15 at 45 degrees a second, then 15 (twinfeeler.rs:1182-1192).
fn turn_to_harry(w: &mut World, who: usize, keyframe: i32) {
    let delta_time = w.clock.delta_time;
    let rate = if keyframe < 15 { 512 } else { 170 };
    let c = &w.chars.list[who];
    let to_harry = maths::atan2(w.harry.position[0].wrapping_sub(c.position[0]), w.harry.position[2].wrapping_sub(c.position[2]));
    let off = wrap_signed((to_harry.wrapping_sub(c.rotation[1] as i32) as i16) as i32);
    if off.unsigned_abs() > 56 {
        let turn = mul(delta_time, rate) as i16;
        let c = &mut w.chars.list[who];
        c.rotation[1] = if off > 0 { c.rotation[1].wrapping_add(turn) } else { c.rotation[1].wrapping_sub(turn) };
    }
}

/// Inches forward (1.2 metres a second) until a metre ahead of it is off the patch; then it burrows (twinfeeler.rs:1198-1208).
fn inch_forward(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    if c.state_step == 0 {
        c.move_speed = q12(1.2);
        set_status(c, enemy::anim(INCHING, false));
        play_sound(w, s, who, INCH_SOUND);
        next_step(&mut w.chars.list[who]);
    } else if off_patch_ahead(w, who) {
        set_state(&mut w.chars.list[who], BURROW);
    }
}

/// Burrows: its dirt, its sound, 0.8877 metres a second; after a second its health is kept aside; done, it tunnels (twinfeeler.rs:1214-1234).
fn burrow(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    if w.chars.list[who].state_step == 0 {
        dirt::start_dirt(w, who, dirt::Kind::Burrow);
        let c = &mut w.chars.list[who];
        c.twinfeeler_mut().dig_timer = 0;
        play_sound(w, s, who, BURROW_SOUND);
        let c = &mut w.chars.list[who];
        set_status(c, enemy::anim(BURROWING, false));
        c.move_speed = q12(0.8877);
        next_step(c);
    }
    let c = &mut w.chars.list[who];
    if c.state_step == 1 && c.twinfeeler().dig_timer >= q12(1.0) {
        hide_health(c);
        next_step(c);
    }
    if idle_now(c) {
        set_state(c, TUNNEL);
        requests::stop(w, s, BURROW_SOUND);
    }
    run_dig_timer(&mut w.chars.list[who], -1, delta_time);
}

/// Tunnels: underground for 2 seconds, then to its next spot near where Harry is heading, facing Harry from it, and it rises to spit
/// (twinfeeler.rs:1240-1264; the rise that turns, for a heading 45 degrees off, never happens: the spot is on the line to Harry).
fn tunnel(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if c.state_step == 0 {
        c.twinfeeler_mut().dig_timer = q12(2.0);
        set_status(c, enemy::anim(INCHING, false));
        next_step(c);
    }
    go_underground(c);
    if c.twinfeeler().dig_timer < 0 {
        let cell = cell_ahead_of_harry(w);
        let heading = resurface_spot(w, who, cell & 0xFFFF) as i16;
        let c = &mut w.chars.list[who];
        c.heading = heading;
        c.rotation[1] = heading;
        set_state(c, RISE_TO_SPIT);
    }
    run_dig_timer(&mut w.chars.list[who], 1, delta_time);
}

/// Beaten: it stands up first (if `stand_first` is 0), then is stunned for 5 seconds after the stun's end, comes out of it, inches forward
/// (1.2 metres a second) until a metre ahead is off the patch or a wall is within 2 metres, then burrows; done, the place's flag says it is
/// beaten and it waits underground. Until it burrows its speed falls by a metre a second each second (twinfeeler.rs:1273-1340).
fn beaten(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    if w.chars.list[who].state_step == 0 {
        requests::stop(w, s, BURROW_SOUND);
        if w.chars.list[who].twinfeeler().stand_first == 0 {
            let c = &mut w.chars.list[who];
            set_status(c, enemy::anim(IDLE_TO_STAND, false));
            c.state_step = 1;
        } else {
            play_sound(w, s, who, STUN_SOUND);
            let c = &mut w.chars.list[who];
            set_status(c, enemy::anim(STUN_START, false));
            c.state_step = 2;
        }
    }
    match w.chars.list[who].state_step {
        1 => {
            if idle_now(&w.chars.list[who]) {
                play_sound(w, s, who, STUN_SOUND);
                let c = &mut w.chars.list[who];
                set_status(c, enemy::anim(STUN_START, false));
                next_step(c);
            }
        }
        2 => {
            let c = &mut w.chars.list[who];
            if status(c) == enemy::anim(STUN_END, false) {
                c.twinfeeler_mut().dig_timer = q12(5.0);
                next_step(c);
            }
        }
        3 => {
            let c = &mut w.chars.list[who];
            if c.twinfeeler().dig_timer < 0 {
                set_status(c, enemy::anim(STUN_TO_IDLE, false));
                next_step(c);
            }
        }
        4 => {
            let c = &mut w.chars.list[who];
            if idle_now(c) {
                c.move_speed = q12(1.2);
                set_status(c, enemy::anim(INCHING, false));
                next_step(c);
            }
        }
        5 => {
            let wall = wall_distance(w, who);
            if off_patch_ahead(w, who) || wall < q12(2.0) {
                dirt::start_dirt(w, who, dirt::Kind::Burrow);
                play_sound(w, s, who, BURROW_SOUND);
                let c = &mut w.chars.list[who];
                set_status(c, enemy::anim(BURROWING, false));
                c.move_speed = q12(0.8877);
                next_step(c);
            }
        }
        6 => {
            if idle_now(&w.chars.list[who]) {
                requests::stop(w, s, BURROW_SOUND);
                events::set_story_flag(w, BEATEN_EVENT);
                // The game sets the control state to an animation status here, 11: waiting underground.
                let c = &mut w.chars.list[who];
                c.control_state = IDLE;
                c.state_step = 0;
            }
        }
        _ => {}
    }
    let c = &mut w.chars.list[who];
    if c.state_step < 5 {
        approach(c, delta_time, q12(1.0), 0);
    }
    run_dig_timer(c, 1, delta_time);
}

/// The cell it rises in next (row in the high byte, column in the low byte): next to where Harry will be after moving 2.2 times his speed along
/// his heading (clamped to the grid), one of the three his facing prefers if any is open, else any open one around it (0xFFFF: none)
/// (twinfeeler.rs:1349-1365).
fn cell_ahead_of_harry(w: &mut World) -> i32 {
    let (speed, heading) = (w.harry.move_speed, w.harry.heading as i32);
    let ahead = mul(speed, 0x2333);
    let x = w.harry.position[0].wrapping_add(mul(maths::sin(&w.data, heading), ahead));
    let z = w.harry.position[2].wrapping_add(mul(maths::cos(&w.data, heading), ahead));
    let q8_x = x >> 4;
    let mut from_x = q8_x.wrapping_sub(0x7100);
    if from_x < 0 {
        from_x = q8_x.wrapping_sub(0x6F01);
    }
    let row = (from_x >> 9).clamp(0, 8);
    let column = ((z >> 4).wrapping_sub(0x8700) / 0x200).clamp(0, 4);
    let direction = 7 - harry_octant(w.harry.rotation[1] as i32);
    pick_cell_near(w, row, column, direction) as i32
}

/// Which eighth of a turn Harry faces (his heading less 22.5 degrees, 0 to 7).
fn harry_octant(rotation: i32) -> i32 {
    (rotation.wrapping_sub(256) & 0xFFF) >> 9
}

/// An open cell around (`row`, `column`): one of the three `direction` prefers (shuffled there), else any of the eight (twinfeeler.rs:1382-1389).
fn pick_cell_near(w: &mut World, row: i32, column: i32, direction: i32) -> u16 {
    let mut preferred = w.chars.twinfeeler.preferred[direction as usize];
    let cell = pick_cell(w, &mut preferred, row, column);
    w.chars.twinfeeler.preferred[direction as usize] = preferred;
    if cell == 0xFFFF {
        return pick_any_neighbour(w, row, column);
    }
    cell
}

/// An open cell among the eight around (`row`, `column`), in random order (twinfeeler.rs:1394-1405).
fn pick_any_neighbour(w: &mut World, row: i32, column: i32) -> u16 {
    let mut around = [0, 1, 2, 3, 5, 6, 7, 8];
    pick_cell(w, &mut around, row, column)
}

/// The neighbour indices `around` shuffled in place, then the first open cell they give around (`row`, `column`) (row in the high byte),
/// 0xFFFF if none (twinfeeler.rs:1411-1430).
fn pick_cell(w: &mut World, around: &mut [u8], row: i32, column: i32) -> u16 {
    let mut i = around.len() - 1;
    while i > 0 {
        let other = (((i as i32 + 1).wrapping_mul(w.random.next_15_bits())) as u32 >> 16) as usize;
        around.swap(i, other);
        i -= 1;
    }
    for &index in around.iter() {
        let index = index as i32;
        let cell_row = row + index % 3 - 1;
        let cell_column = column + index / 3 - 1;
        if cell_open(cell_row as u32, cell_column) {
            return ((cell_column & 0xFFFF) + (cell_row << 8)) as u16;
        }
    }
    0xFFFF
}

/// Whether the cell (`row`, `column`) is in the grid and open.
fn cell_open(row: u32, column: i32) -> bool {
    row < 9 && (0..5).contains(&column) && CELLS[(row * 5 + column as u32) as usize] & 1 == 0
}

/// Its spot in the cell `cell` (row in the high byte): a random point in it (up to a metre in from its corner, x from 114, z from 136 metres),
/// less a metre toward Harry; the heading from the point to Harry (twinfeeler.rs:1444-1458).
fn resurface_spot(w: &mut World, who: usize, cell: i32) -> i32 {
    let (row, column) = ((cell >> 8) & 0xFF, cell & 0xFF);
    let x = (row << 9).wrapping_add((w.random.next_15_bits() << 8 >> 15).wrapping_add(q12(7.125))).wrapping_mul(16);
    let z = (column << 9).wrapping_add((w.random.next_15_bits() << 8 >> 15).wrapping_add(q12(8.5))).wrapping_mul(16);
    let harry = w.harry.position;
    let angle = maths::atan2(harry[0].wrapping_sub(x), harry[2].wrapping_sub(z));
    let (back_x, back_z) = (maths::sin(&w.data, angle), maths::cos(&w.data, angle));
    let c = &mut w.chars.list[who];
    c.position[0] = x.wrapping_sub(back_x);
    c.position[2] = z.wrapping_sub(back_z);
    angle
}

/// How far a wall is along its facing from where it is at 0.3 metres up (i32::MAX if none is hit) (twinfeeler.rs:1463-1475).
fn wall_distance(w: &mut World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    let heading = c.rotation[1] as i32;
    let from = [c.position[0], q12(-0.3), c.position[2]];
    let along = [maths::sin(&w.data, heading), 0, maths::cos(&w.data, heading)];
    let hit = with_space(w, |physics, space, _| physics.trace_sight_map(space, from, along));
    if hit.hit { hit.distance } else { i32::MAX }
}

/// Whether the point (`x`, `z`, 256ths of a metre) is off the patch it inches forward on.
fn off_patch(x: i32, z: i32) -> bool {
    let (from_x, from_z) = (x.wrapping_sub(PATCH[0]), z.wrapping_sub(PATCH[1]));
    !(from_x > 0 && from_x < PATCH[2] && from_z > 0 && from_z < PATCH[3])
}

/// Whether the point a metre ahead along its facing is off the patch.
fn off_patch_ahead(w: &World, who: usize) -> bool {
    let c = &w.chars.list[who];
    let heading = c.rotation[1] as i32;
    let x = c.position[0].wrapping_add(mul(maths::sin(&w.data, heading), q12(1.0)));
    let z = c.position[2].wrapping_add(mul(maths::cos(&w.data, heading), q12(1.0)));
    off_patch(x >> 4, z >> 4)
}
