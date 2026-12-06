// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Bloodsucker (map3_s03, the hospital's basement, and map7_s02, Nowhere): the mass of tubes that drinks from a body
//! and lashes out when Harry comes close. It stays where it is: it plays its animations (by its step: which of its three
//! spots it is), lashes with the tip of its tube every frame, and hums louder as it rouses and slurps while it drinks.
//! In map3_s03 Harry's place in the room rouses and calms it and it may be hurt; in map7_s02 it only drinks. What the two
//! copies of its code differ in is `ROUSES_IN`.
//!
//! Its own values are its `Bloodsucker` (`KindState::Bloodsucker`); its anim table is the place's (`w.chars.map_anims`).
//!
//! Facts: the translation's actor/enemy/bloodsucker.rs.
//!
//! Fixed numbers here, who decided them (the game's own, all): its control states, animations and keyframes, its hum's
//! and slurp's sounds, their easing, the tube's tip and its 0.05 metre shape and lash, the room's two lines at which Harry
//! rouses and calms it.

use engine::Services;
use engine::named::Value;

use super::enemy::{anim, set_animation, this_frame};
use super::npc::table_named;
use super::{Character, KindState};
use crate::anim::{self, Pose};
use crate::combat;
use crate::maths::{self, Transform};
use crate::physics::STATE_4;
use crate::sound::requests;
use crate::World;

/// A Bloodsucker's own values: the time into its drinking animation (4.12 keyframes, written by map7_s02's scene); its
/// hum's loudness (4.12: 1.0 is 128) and the loudness it eases to; its slurp's loudness (4.12: 1.0 is 128); its flags
/// (`HUMMING`, `SLURPING`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bloodsucker {
    pub drink_time: i32,
    pub hum: i32,
    pub hum_goal: i32,
    pub slurp: i32,
    pub flags: i32,
}

/// A Bloodsucker's values before it is first set up: all cleared.
const CLEARED: Bloodsucker = Bloodsucker { drink_time: 0, hum: 0, hum_goal: 0, slurp: 0, flags: 0 };

impl Character {
    /// Its Bloodsucker's values (all cleared while it has none yet).
    pub(crate) fn bloodsucker(&self) -> &Bloodsucker {
        match &self.kind_state {
            KindState::Bloodsucker(st) => st,
            _ => &CLEARED,
        }
    }

    /// Its Bloodsucker's values to change (made, all cleared, when it has none yet).
    pub(crate) fn bloodsucker_mut(&mut self) -> &mut Bloodsucker {
        if !matches!(self.kind_state, KindState::Bloodsucker(_)) {
            self.kind_state = KindState::Bloodsucker(CLEARED);
        }
        match &mut self.kind_state {
            KindState::Bloodsucker(st) => st,
            _ => unreachable!("made a Bloodsucker's just above"),
        }
    }
}

/// A Bloodsucker's values on the named line (`bloodsucker.<value>`).
pub(super) fn named(st: &Bloodsucker, put: &mut dyn FnMut(&str, Value)) {
    for (name, n) in [
        ("bloodsucker.drink_time", st.drink_time as i64),
        ("bloodsucker.hum", st.hum as i64),
        ("bloodsucker.hum_goal", st.hum_goal as i64),
        ("bloodsucker.slurp", st.slurp as i64),
        ("bloodsucker.flags", st.flags as i64),
    ] {
        put(name, Value::Int(n));
    }
}

/// Its control states: none (to be set up), drinking, roused, calm, hurt.
const NONE: u8 = 0;
const DRINKING: u8 = 1;
const ROUSED: u8 = 2;
const CALM: u8 = 3;
const HURT: u8 = 4;

/// Its flags: the hum started, the slurp playing.
const HUMMING: i32 = 1 << 0;
const SLURPING: i32 = 1 << 1;

/// Its sounds: the hum and the slurp, heard up to 16 metres away.
const HUM: i32 = 1525;
const SLURP: i32 = 1527;
const HEARD_UP_TO: i32 = 65_536;

/// The hum's and the slurp's easing (4.12 a second): half a second to full, and twice that.
const HUM_EASING: i32 = 2048;
const SLURP_EASING: i32 = 8192;

/// The music flag of looping sounds to start again (back in play from a menu).
const RESTART_LOOPS: u32 = 1 << 6;

/// The story flag of the hospital's Bloodsucker seen drinking.
const SEEN_DRINKING: i32 = 250;

/// The step a script spawns it with to drink, and the first and last of its three spots in map3_s03.
const SPAWN_DRINKING: u8 = 17;
const FIRST_SPOT: u8 = 18;
const LAST_SPOT: u8 = 20;

/// Its drinking animation and the keyframe it is held at.
const ANIM_DRINKING: i32 = 7;
const DRINKING_KEYFRAME: i32 = 81;

/// Its statuses (for its first spot; each spot is 2 on): the drinking and roused statuses, the status it calms from and
/// to, its hurt statuses.
const DRINKING_UNSEEN: i32 = 23;
const DRINKING_SEEN: i32 = 17;
const ROUSING: i32 = 9;
const ROUSED_STATUS: i32 = 22;
const CALMING: i32 = 23;
const CALM_STATUS: i32 = 8;
const HURT_STATUS: i32 = 2;
const HURT_FROM: [i32; 4] = [2, 3, 16, 17];

/// The place whose copy of its code knows its spots, its rousing and its hurt (map7_s02's only drinks).
const ROUSES_IN: &str = "map3_s03";

/// The room's lines (x, 4.12): Harry west of the first calms it, east of the second rouses it.
const CALMS_WEST_OF: i32 = -576_512;
const ROUSES_EAST_OF: i32 = -575_488;

/// Its hum's loudness roused, full and while hurting and not (4.12).
const HUM_ROUSED: i32 = 1228;
const FULL: i32 = 4096;
const HUM_HURT_OVER: i32 = 3072;

/// Its lash, aimed 90 degrees both ways, and the tip of its tube; the shape's half size round the tip (0.05 metres); how
/// far along the tube the lash comes from (1/256 metre).
const LASH: i32 = 69;
const LASH_AIM: i16 = 1024;
const TIP: usize = 14;
const TIP_SIZE: i32 = 204;
const LASH_ALONG: i32 = -22;

fn rouses(w: &World) -> bool {
    w.map.name == ROUSES_IN
}

/// Its table among the running place's anim tables.
fn anim_table(w: &World) -> usize {
    table_named(w, "bloodsucker").unwrap_or_else(|| panic!("the running place {} has no Bloodsucker table", w.map.name))
}

/// Its animation status for its spot: `base` plus twice its step.
fn status_at_spot(c: &Character, base: i32) -> i32 {
    c.state_step as i32 * 2 + base
}

/// Its frame: set up when new; its control state; its animation and lash; its hum and slurp.
pub fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        init(w, who);
    }
    match w.chars.list[who].control_state {
        DRINKING => drink(&mut w.chars.list[who]),
        ROUSED => roused(w, who),
        CALM => calm(w, who),
        HURT => hurt(w, who),
        _ => {}
    }
    animate(w, who);
    update_sounds(w, s, who);
}

/// Set up: its values cleared, colliding as state 4, its heading its facing; then what its spawn step asks.
fn init(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    *c.bloodsucker_mut() = Bloodsucker::default();
    c.shape.state = STATE_4;
    c.heading = c.rotation[1];
    take_spawn_step(w, who);
    let c = &mut w.chars.list[who];
    c.damage = 0;
    c.push = [0; 3];
}

/// What its spawn step asks: spawned to drink it drinks (from keyframe 81). In map3_s03, spawned at one of its three
/// spots (the first with 1 health) it is roused, at that spot, drinking (until Harry has seen it so, then the next
/// statuses), from the animation's first keyframe.
fn take_spawn_step(w: &mut World, who: usize) {
    let (place_rouses, seen) = (rouses(w), w.save.story_flag(SEEN_DRINKING));
    let table = anim_table(w);
    let c = &mut w.chars.list[who];
    match c.state_step {
        SPAWN_DRINKING => {
            c.control_state = DRINKING;
            c.state_step = 0;
            set_animation(c, anim(ANIM_DRINKING, true), DRINKING_KEYFRAME);
            return;
        }
        step @ FIRST_SPOT..=LAST_SPOT if place_rouses => {
            if step == FIRST_SPOT {
                c.health = 1;
            }
            c.control_state = ROUSED;
        }
        _ => return,
    }
    let spot = c.state_step.wrapping_sub(FIRST_SPOT);
    c.state_step = spot;
    let base = if seen { DRINKING_SEEN } else { DRINKING_UNSEEN };
    c.anim.status = (spot as i32 * 2 + base) as u8;
    let first = w.chars.map_anims[table][w.chars.list[who].anim.status as usize].start_keyframe;
    let c = &mut w.chars.list[who];
    c.anim.time = (first as i32).wrapping_mul(4096);
    c.anim.keyframe = first;
}

/// Drinking: its animation held at its drinking time past keyframe 81.
fn drink(c: &mut Character) {
    c.anim.time = (DRINKING_KEYFRAME << 12).wrapping_add(c.bloodsucker().drink_time);
}

/// Roused (map3_s03's; map7_s02's does nothing): from its spot's rousing status it turns to its roused one; once Harry is
/// west of x -140.75 it calms; its hum eases to 0.3.
fn roused(w: &mut World, who: usize) {
    if !rouses(w) {
        return;
    }
    let harry_x = w.harry.position[0];
    let c = &mut w.chars.list[who];
    if c.anim.status as i32 == status_at_spot(c, ROUSING) {
        c.anim.status = status_at_spot(c, ROUSED_STATUS) as u8;
    }
    if harry_x < CALMS_WEST_OF {
        c.control_state = CALM;
    }
    c.bloodsucker_mut().hum_goal = HUM_ROUSED;
}

/// Calm: from its spot's calming status it turns to its calm one; once Harry is east of x -140.5 it is roused again; its
/// hum eases to full.
fn calm(w: &mut World, who: usize) {
    let harry_x = w.harry.position[0];
    let c = &mut w.chars.list[who];
    if c.anim.status as i32 == status_at_spot(c, CALMING) {
        c.anim.status = status_at_spot(c, CALM_STATUS) as u8;
    }
    if harry_x > ROUSES_EAST_OF {
        c.control_state = ROUSED;
    }
    c.bloodsucker_mut().hum_goal = FULL;
}

/// Hurt (map3_s03's; map7_s02's does nothing): its spot's hurt statuses go on, any other turns to the first; its hum
/// eases to 0.3 while one plays, else to 0.75.
fn hurt(w: &mut World, who: usize) {
    if !rouses(w) {
        return;
    }
    let c = &mut w.chars.list[who];
    let current = c.anim.status as i32;
    if !HURT_FROM.iter().any(|&base| current == status_at_spot(c, base)) {
        c.anim.status = status_at_spot(c, HURT_STATUS) as u8;
    }
    let goal = if c.anim.status & 1 != 0 { HUM_ROUSED } else { HUM_HURT_OVER };
    c.bloodsucker_mut().hum_goal = goal;
}

/// Its bones placed and its animation played; then its collision shape and its lash on the tip of its tube: a box and a
/// cylinder 0.05 metres round the tip, and the lash from 22/256 metres further along the tube.
fn animate(w: &mut World, who: usize) {
    let table = anim_table(w);
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    let super::Chars { list, models, map_anims, .. } = &mut w.chars;
    let c = &mut list[who];
    let mut tip = None;
    if let Some(m) = models.kind_mut(c.kind) {
        let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
        m.bones.fit(1);
        let root = &mut m.bones.list[0];
        root.local = Transform { rotation, translation };
        root.fresh = 0;
        if let Some(file) = m.anim_file.clone() {
            let info = map_anims[table][c.anim.status as usize];
            anim::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
        }
        if m.bones.list.len() > TIP {
            let world = m.bones.world(TIP);
            tip = Some((world.apply([0, 0, 0]).map(|v| v << 4), world.apply([0, LASH_ALONG, 0]).map(|v| v << 4)));
        }
    }
    let Some(([x, y, z], lash_from)) = tip else { return };
    let offset_x = x.wrapping_sub(c.position[0]) as i16;
    let offset_z = z.wrapping_sub(c.position[2]) as i16;
    c.shape.top = (y - TIP_SIZE) as i16;
    c.shape.bottom = (y + TIP_SIZE) as i16;
    c.shape.height = (y + TIP_SIZE) as i16;
    c.shape.eyes = y as i16;
    c.shape.box_x = offset_x;
    c.shape.box_z = offset_z;
    c.shape.outer_radius = TIP_SIZE as i16;
    c.shape.cylinder_x = offset_x;
    c.shape.cylinder_z = offset_z;
    c.shape.radius = TIP_SIZE as i16;
    c.attack.phase = combat::STARTED;
    combat::start_attack(w, who, table, 1, LASH, lash_from, LASH_AIM, LASH_AIM);
}

/// Its hum and slurp, at its first spot: both start again after a menu; its hum eases to the loudness its state asks for
/// (half a second to full) and, while it drinks (its drinking statuses by spot), its slurp rises (at twice that rate),
/// falling and stopped when quiet once it no longer drinks.
fn update_sounds(w: &mut World, s: &mut Services<'_>, who: usize) {
    let restart = w.sound.requests.music_flags & RESTART_LOOPS != 0;
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if restart {
        c.bloodsucker_mut().flags &= !(HUMMING | SLURPING);
    }
    if c.state_step != 0 {
        return;
    }
    let at = c.position;
    if c.bloodsucker().flags & HUMMING == 0 {
        requests::request(w, s, HUM);
        w.chars.list[who].bloodsucker_mut().flags |= HUMMING;
    }
    let hum = w.chars.list[who].bloodsucker().hum;
    requests::update_with_falloff(w, s, HUM, at, hum >> 5, HEARD_UP_TO, 0);
    let c = &mut w.chars.list[who];
    let goal = c.bloodsucker().hum_goal;
    let step = this_frame(delta_time, HUM_EASING);
    let b = c.bloodsucker_mut();
    if b.hum < goal {
        b.hum = b.hum.wrapping_add(step).min(goal);
    } else if b.hum > goal {
        b.hum = b.hum.wrapping_sub(step).max(goal);
    }
    let animation = c.anim.status as i32 / 2;
    let spot_twice = c.state_step as i32 * 2;
    let step = this_frame(delta_time, SLURP_EASING);
    if animation == (spot_twice + DRINKING_UNSEEN) / 2 || animation == (spot_twice + DRINKING_SEEN) / 2 {
        if c.bloodsucker().flags & SLURPING == 0 {
            c.bloodsucker_mut().flags |= SLURPING;
            requests::request(w, s, SLURP);
        }
        let c = &mut w.chars.list[who];
        let b = c.bloodsucker_mut();
        b.slurp = b.slurp.wrapping_add(step).min(FULL);
        let slurp = b.slurp;
        requests::update_with_falloff(w, s, SLURP, at, slurp >> 5, HEARD_UP_TO, 0);
    } else if c.bloodsucker().flags & SLURPING != 0 {
        let b = c.bloodsucker_mut();
        b.slurp = b.slurp.wrapping_sub(step);
        if b.slurp < 0 {
            b.slurp = 0;
            b.flags &= !SLURPING;
            requests::stop(w, s, SLURP);
        }
    }
}

#[cfg(test)]
mod tests;
