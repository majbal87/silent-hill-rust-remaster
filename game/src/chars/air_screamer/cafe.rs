// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Air Screamer's control states as the café's copy runs them, and what every copy's states share: its start by
//! the spawn's state step, the cutscene's wait (the café's script moves it on: `next_cutscene_step`, `hover_now`,
//! `glide_now`), dying, the café's fight (coming in biting, flying at Harry, biting, gliding by, recoiling, stunned),
//! the frame's hits (`take_damage`) and its death kept in the save.
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:825-888 (the hits, the death), :1093-1245 (the control and the
//! start, the cutscene's helpers), :3798-4033 (the shared helpers, states 1 and 2), :4529-4560 and :5710-5747 (the
//! recoil's and the strike's steps), :7092-7267 (states 46 to 51) (Version 2), each checked against the café's own
//! machine code on the player's disc (map0_s01: states 0, 1, 2, 46 to 51, the damage, the cutscene's helpers): the same.
//!
//! Fixed numbers, who decided them (the game's own, all): the café's timers (4, 1.5, 2 seconds), distances (6.5 metres
//! from Harry, 0.5 to its target, its radius plus 0.15 to bite, 2 from Harry), angles (8 degrees), the bite's
//! keyframes (8192, 8204), the share of a blow it takes (1.2 biting, 0.6 recoiling or stunned, 0.5 in its death throes),
//! its even chance after a bite; a hit stuns it once its health is gone (elsewhere at 120 or less), kills it past 5
//! damage, makes it reel from behind (a blow of kind 2, Harry facing within 120 degrees of where it faces), recoil past
//! 20 damage (45 the large one) or at a blow of kind 1; the large one takes half again from the steel pipe and the
//! hammer, half from the rifle and the shotgun; hovering injured it bleeds 10 a second, dying in the café 10 a second;
//! fallen 8 metres below the origin or sunk into ground of kind 7 it is put 100 metres off; a death kept by the spawn
//! point's flags (never back: 1, 8, 9; always: 10; 30%: 2, 3; else 70%).

use engine::Services;

use super::flight::{fly_to_waypoint, glance_at_target, glide_toward_target, hover_still, hover_toward_target, moves_when_down, slide_off_edge, turn_to_target};
use super::route::{target_by_harry, target_toward};
use super::senses::sense_harry;
use super::{
    ATTACK_CRY, CAFE_MAP, CRY, DEATH_CRY, LARGE, MUTE, NO_POSTURE, STRIKE_SOUND, anims, ground_height, ground_kind, heading_to,
    in_cafe, start_keyframe, states,
};
use super::{GROUND_7, update as frame};
use crate::World;
use crate::chars::enemy::anim;
use crate::combat::REELING;
use crate::maths::{distance_xz, wrap};
use crate::records::maps::AirScreamerTables;
use crate::sound::requests;

/// What a frame's hits do (`take_damage`): nothing, a recoil, a blow from behind, a stun, a kill.
pub const HIT_RECOIL: i32 = 1;
pub const HIT_REAR: i32 = 2;
pub const HIT_STUN: i32 = 3;
pub const HIT_KILL: i32 = 4;

/// The character flag set while it dies with its health not yet gone.
const DYING_ALIVE: i16 = 2;

/// The weapons whose blows the large one takes differently: the steel pipe and the hammer, the rifle and the shotgun.
const STEEL_PIPE: i32 = 1;
const HAMMER: i32 = 4;
const HUNTING_RIFLE: i32 = 33;
const SHOTGUN: i32 = 34;

/// Its frame's control: its timer counted down, Harry sensed into the work area, the large one's intent cleared, the
/// control state run. The café's copy runs states 0, 1, 2 and 46 to 51; every other copy 0 to 2 and 3 to 45.
pub(super) fn control(w: &mut World, s: &mut Services<'_>, t: &AirScreamerTables, who: usize) {
    let time = w.clock.delta_time.max(0) as u32;
    let a = w.chars.list[who].air_mut();
    a.timer = a.timer.saturating_sub(time);
    sense_harry(w, t, who);
    let a = w.chars.list[who].air_mut();
    if a.variant == LARGE {
        a.intent = 0;
    }
    let cafe = in_cafe(w);
    match w.chars.list[who].control_state {
        states::START => start(w, who),
        states::AWAIT_CUTSCENE => await_cutscene(w, who),
        states::DYING => dying(w, s, t, who),
        states::CAFE_COME_IN if cafe => come_in(w, t, who),
        states::CAFE_FLY_AT_HARRY if cafe => fly_at_harry(w, t, who),
        states::CAFE_GLIDE_BY if cafe => glide_by(w, t, who),
        states::CAFE_BITE if cafe => bite(w, t, who),
        states::CAFE_RECOIL if cafe => recoil(w, t, who),
        states::CAFE_STUNNED if cafe => stunned(w, t, who),
        state @ states::STAND_IDLE..=states::STUNNED_ON_FOOT if !cafe => super::on_foot::control(w, t, who, state),
        state @ states::HOVER_ABOUT..=states::HOVER_STUNNED if !cafe => super::hover::control(w, t, who, state),
        state @ states::GLIDE..=states::GLIDE_STUNNED if !cafe => super::glide::control(w, t, who, state),
        _ => {}
    }
}

// ---- Shared helpers ------------------------------------------------------------------------------------------------------

/// Goes to control state `state`, at its first step.
pub(super) fn go_to(w: &mut World, who: usize, state: u8) {
    let c = &mut w.chars.list[who];
    c.control_state = state;
    c.state_step = 0;
}

/// Raises its flags `bits`.
pub(super) fn raise(w: &mut World, who: usize, bits: u32) {
    w.chars.list[who].air_mut().flags |= bits;
}

/// Its cry at a blow that stuns or kills it: the death cry with no health left, else a cry of pain.
pub(super) fn cry_out(w: &mut World, who: usize) {
    let bits = if w.chars.list[who].health <= 0 { DEATH_CRY } else { CRY };
    raise(w, who, bits);
}

/// What the frame's blow (`take_damage`'s hit) does: a recoil goes to state `recoil`, one from behind to `rear`, both
/// with a cry of pain; one that stuns or kills it to `down`, crying out.
pub(super) fn struck(w: &mut World, who: usize, hit: i32, recoil: u8, rear: u8, down: u8) {
    match hit {
        HIT_RECOIL => {
            go_to(w, who, recoil);
            raise(w, who, CRY);
        }
        HIT_REAR => {
            go_to(w, who, rear);
            raise(w, who, CRY);
        }
        HIT_STUN | HIT_KILL => {
            go_to(w, who, down);
            cry_out(w, who);
        }
        _ => {}
    }
}

/// Its timer set to `time` (4096ths of a second).
pub(super) fn set_timer(w: &mut World, who: usize, time: u32) {
    w.chars.list[who].air_mut().timer = time;
}

pub(super) fn timed_out(w: &World, who: usize) -> bool {
    w.chars.list[who].air().timer == 0
}

/// The distance on the ground plane to its target.
pub(super) fn to_target(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    distance_xz(c.position, c.air().target)
}

/// Its animation set to anim status `status` from that entry's start keyframe (its blend left as it was).
fn set_anim_from_start(w: &mut World, who: usize, status: u8) {
    let keyframe = start_keyframe(w, status);
    let c = &mut w.chars.list[who];
    c.anim.status = status;
    c.anim.keyframe = keyframe;
    c.anim.time = (keyframe as i32) << 12;
}

/// The steps of a recoil (`recoil`, the animation) from step `first`: step `first` starts the recoil once its animation
/// plays (the next step), which cries out in pain once it has begun (the step after), which waits for its end. Whether
/// it ended this frame.
pub(super) fn reel_steps(w: &mut World, who: usize, status: i32, recoil: i32, first: u8) -> bool {
    let c = &mut w.chars.list[who];
    match c.state_step.wrapping_sub(first) {
        0 => {
            if status & 1 != 0 {
                c.anim.status = anim(recoil, false) as u8;
                c.state_step = first + 1;
            }
        }
        1 => {
            if status != anim(recoil, false) {
                c.state_step = first + 2;
                raise(w, who, CRY);
            }
        }
        2 => return status != anim(recoil, true),
        _ => {}
    }
    false
}

/// Steps 0 to 4 of a strike, `back` while it hovers as it does between strikes: step 0 goes to step 1, which starts the
/// strike (animation `strike`) once back (step 2); step 2, the strike playing before keyframe 8192, its sound (step 3);
/// step 3 is done once back, or cut short when its attack hit Harry (step 4); step 4 is done, cut short, once back.
/// Whether it is done, and cut short.
pub(super) fn strike_steps(w: &mut World, who: usize, status: i32, back: bool, strike: i32) -> (bool, bool) {
    let c = &mut w.chars.list[who];
    match c.state_step {
        step @ (0 | 1) => {
            if step == 0 {
                c.state_step = 1;
            }
            if back {
                c.state_step = 2;
                c.anim.status = anim(strike, false) as u8;
            }
        }
        2 => {
            if status == anim(strike, true) && (c.anim.keyframe as i32) < 8192 {
                c.state_step = 3;
                raise(w, who, STRIKE_SOUND);
            }
        }
        3 => {
            if back {
                return (true, false);
            }
            if c.attack.hits == -1 {
                c.state_step = 4;
                return (true, true);
            }
        }
        4 => return (back, back),
        _ => {}
    }
    (false, false)
}

// ---- The frame's hits and its death ----------------------------------------------------------------------------------------

/// The frame's hits: the large one takes half again from the steel pipe and the hammer and half from the rifle and the
/// shotgun. Alive, hovering injured it bleeds 10 health a second, and the damage times `scale` (4.12) comes off its
/// health (its damage then cleared). Hurt or out of health, what the hit does: weak (in the café: its health gone;
/// elsewhere 120 or less) it is stunned, or killed by more than 5 damage; hit from behind (a blow of kind 2, Harry facing
/// within 120 degrees of where it faces; not the large one) it reels from the rear; more than 20 damage (45 the large
/// one) or a blow of kind 1 makes it recoil.
pub(super) fn take_damage(w: &mut World, who: usize, scale: i32) -> i32 {
    let delta_time = w.clock.delta_time;
    let weak = if in_cafe(w) { 0 } else { 120 << 12 };
    let harry_facing = w.harry.rotation[1] as i32;
    let c = &mut w.chars.list[who];
    let mut damage = c.damage;
    let status = c.anim.status as i32;
    let attack = c.attack_received;
    let large = c.air().variant == LARGE;
    if large {
        match attack {
            STEEL_PIPE | HAMMER => damage = damage.wrapping_add(damage / 2),
            HUNTING_RIFLE | SHOTGUN => damage /= 2,
            _ => {}
        }
    }
    if c.health > 0 {
        if status == anim(anims::HOVER_INJURED, true) {
            let bleed = super::mul(delta_time, 10 << 12);
            c.health = if bleed < c.health { c.health.wrapping_sub(bleed) } else { 0 };
        }
        c.damage = 0;
        damage = super::mul(damage, scale);
        c.health = if damage < c.health { c.health.wrapping_sub(damage) } else { 0 };
    }
    let mut hit = 0;
    if damage > 0 || c.health <= 0 {
        let blow = usize::try_from(attack).ok().and_then(|k| w.data.tables3d.attack_kinds.get(k)).map_or(0, |k| k.hurt_kind);
        let behind = wrap(harry_facing.wrapping_sub(c.rotation[1] as i32));
        if c.health <= weak {
            hit = if damage > 5 << 12 { HIT_KILL } else { HIT_STUN };
        } else if !large && blow == 2 && (behind.wrapping_add(1365) as u32) > 2730 {
            hit = HIT_REAR;
        } else if damage > if large { 45 << 12 } else { 20 << 12 } || blow == 1 {
            hit = HIT_RECOIL;
        }
    }
    hit
}

/// Once it is dead: its death kept in the save (its spawn point stays empty) unless it is to come back, by its spawn
/// point's flags (as the place's code last set them): back never (flags 1, 8 and 9), always (10), 30% of the time (2 and
/// 3), else 70% (a random draw).
pub(super) fn record_death(w: &mut World, who: usize) {
    let spawn = w.chars.list[who].spawn_point;
    let Ok(point) = usize::try_from(spawn) else { return };
    if point >= 32 {
        return;
    }
    let file = crate::chars::spawn::point_in_force(w, point).map_or(0, |p| p.flags);
    let flags = w.chars.spawn_flags.get(point).copied().flatten().unwrap_or(file);
    let comes_back = match flags {
        1 | 8 | 9 => 0,
        10 => 4096,
        2 | 3 => 1228,
        _ => 2867,
    };
    if w.random.next_fraction() >= comes_back {
        crate::chars::mark_enemy_killed(w, who);
    }
}

// ---- The start and the cutscene ------------------------------------------------------------------------------------------

/// Its start (control state 0), by the spawn's state step; its intent from its spawn point / 3, its choice its evenness.
/// In the café: step 13 bites hovering there (46) when the save's map is the café's, else hovers (18); others wait for
/// the cutscene (1, its sound off). Elsewhere: steps 0 and 2 walk near its spawn (5), 3 hovers there (19), 4 walks about
/// (4), 5 hovers about (18), 6, 7, 10 and 11 glide (33; 10 with a quarter less health), 8 feeds (9), 9 is the large one
/// hovering near its spawn (19, four times the health), others stand idle (3). Its flags cleared and its animation
/// started on the state's.
pub(super) fn start(w: &mut World, who: usize) {
    let cafe = in_cafe(w);
    let save_map = w.save.map;
    let c = &mut w.chars.list[who];
    let spawn = c.spawn_point;
    let mut intent = match spawn % 3 {
        1 => 1,
        2 => 2,
        _ => 0,
    };
    let mut choice = (spawn % 2 != 1) as u8;
    let (variant, status, state, step);
    if cafe {
        if c.state_step == 13 {
            if save_map == CAFE_MAP {
                (variant, status, state) = (2, anim(anims::HOVER_BITE, true), states::CAFE_COME_IN);
                choice = 1;
                intent = 2;
            } else {
                let hovering = c.anim.status as i32 == anim(anims::HOVER, true);
                (variant, status, state) = (2, if hovering { -1 } else { anim(anims::HOVER, true) }, states::HOVER_ABOUT);
            }
        } else {
            (variant, status, state) = (4, -1, states::AWAIT_CUTSCENE);
            choice = 1;
            intent = 3;
        }
        step = 0;
    } else {
        (variant, status, state, step) = match c.state_step {
            0 | 2 => (1, anim(anims::WALK, true), states::WALK_NEAR_SPAWN, 0),
            3 => (1, anim(anims::HOVER, true), states::HOVER_NEAR_SPAWN, 0),
            4 => (0, anim(anims::WALK, true), states::WALK_ABOUT, 64),
            5 => (0, anim(anims::HOVER, true), states::HOVER_ABOUT, 64),
            6 => {
                intent = 2;
                (0, anim(anims::GLIDE, true), states::GLIDE, 64)
            }
            8 => {
                intent = 4;
                (1, anim(anims::STAND_BITE_END, true), states::FEED, 0)
            }
            9 => {
                intent = 2;
                c.health = c.health.wrapping_mul(4);
                (LARGE, anim(anims::HOVER, true), states::HOVER_NEAR_SPAWN, 0)
            }
            11 => {
                intent = 2;
                (0, anim(anims::GLIDE, true), states::GLIDE, 65)
            }
            7 => {
                intent = 2;
                (0, anim(anims::GLIDE, true), states::GLIDE, 66)
            }
            10 => {
                intent = 2;
                c.health = c.health.wrapping_sub(c.health >> 2);
                (0, anim(anims::GLIDE, true), states::GLIDE, 67)
            }
            _ => (1, anim(anims::STAND_IDLE, true), states::STAND_IDLE, 0),
        };
    }
    c.control_state = state;
    c.state_step = step;
    let a = c.air_mut();
    a.flags = 0;
    a.variant = variant & 0xF;
    a.choice = choice & 0xF;
    a.intent = intent as u8 & 0xF;
    if state == states::AWAIT_CUTSCENE {
        a.flags = MUTE;
    }
    if status != -1 && status != c.anim.status as i32 {
        let keyframe = start_keyframe(w, status as u8);
        let c = &mut w.chars.list[who];
        c.anim.status = status as u8;
        c.anim.alpha = 0;
        c.anim.keyframe = keyframe;
        c.anim.time = (keyframe as i32) << 12;
    }
}

/// Hovers at once (the café's script): animation `HOVER` from its first keyframe, state step 7.
pub fn hover_now(w: &mut World, who: usize) {
    set_anim_from_start(w, who, anim(anims::HOVER, true) as u8);
    w.chars.list[who].state_step = 7;
}

/// Glides at once (the café's script): its frame run first, then animation `GLIDE` from its first keyframe, state step
/// 3.
pub fn glide_now(w: &mut World, s: &mut Services<'_>, who: usize) {
    frame(w, s, who);
    set_anim_from_start(w, who, anim(anims::GLIDE, true) as u8);
    w.chars.list[who].state_step = 3;
}

/// Moves the café's cutscene on: state steps 1, 3 and 5 go to the next.
pub fn next_cutscene_step(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    if matches!(c.state_step, 1 | 3 | 5) {
        c.state_step += 1;
    }
}

/// Waiting in the café's cutscene (control state 1), with no posture. Steps 0, 2 and 4 start an animation from its first
/// keyframe: standing idle (step 1), from standing into a glide (step 3), from the glide into a hover (step 5); the
/// cutscene moves it on from steps 1, 3 and 5 (`next_cutscene_step`). Its sound stays off on steps 0 to 3 and comes on
/// from step 4. Step 6: once it hovers, step 7, which starts it again (from step 13). Blows count for nothing.
fn await_cutscene(w: &mut World, who: usize) {
    w.chars.air_screamers.flags |= NO_POSTURE;
    let (mut set_anim, mut restart) = (None, false);
    let c = &mut w.chars.list[who];
    match c.state_step {
        step @ (0 | 2 | 4) => {
            let to = match step {
                0 => anims::STAND_IDLE,
                2 => anims::STAND_TO_GLIDE,
                _ => anims::GLIDE_TO_HOVER,
            };
            c.anim.status = anim(to, true) as u8;
            set_anim = Some(c.anim.status);
            c.state_step = step + 1;
            if step == 4 {
                c.air_mut().flags &= !MUTE;
            } else {
                c.air_mut().flags |= MUTE;
            }
        }
        1 | 3 => c.air_mut().flags |= MUTE,
        5 => c.air_mut().flags &= !MUTE,
        6 => {
            if c.anim.status as i32 == anim(anims::HOVER, true) {
                c.state_step = 7;
            }
        }
        7 => {
            c.control_state = states::START;
            c.state_step = 13;
            restart = true;
        }
        _ => {}
    }
    if restart {
        start(w, who);
    }
    take_damage(w, who, 0);
    if let Some(status) = set_anim {
        let keyframe = start_keyframe(w, status);
        let c = &mut w.chars.list[who];
        c.anim.keyframe = keyframe;
        c.anim.time = (keyframe as i32) << 12;
    }
}

/// The sound of a dead one sinking into ground of kind 7, half loud.
fn sink_sound(w: &mut World, s: &mut Services<'_>, who: usize) {
    let at = w.chars.list[who].position;
    requests::play_at(w, s, 1590, at, 128, 0);
}

/// Dying (control state 2), with its moves when struck down. Step 0: fallen 8 below the origin or sunk into ground of
/// kind 7 (then its sinking sound), it is put 100 from Harry in x and z and its death kept; with no health left, once it
/// lies stunned with no lower ground about it (`slide_off_edge`), its health goes to -1, its blood pools under it and its
/// death is kept (step 1); with health left blows still count, and one that kills plays its death (no health left, its
/// death cry) or its death throes (step 2, a cry of pain); otherwise the café's copy loses 10 health a second, down to
/// none. Step 1: blows count for nothing. Step 2: blows count half, back to step 0 once the death throes end.
fn dying(w: &mut World, s: &mut Services<'_>, t: &AirScreamerTables, who: usize) {
    let status = w.chars.list[who].anim.status as i32;
    moves_when_down(w, t, who);
    let playing = (status >> 1 << 1) | 1;
    match w.chars.list[who].state_step {
        0 => {
            let settled = slide_off_edge(w, who);
            let [x, y, z] = w.chars.list[who].position;
            let fallen = y >= 8 << 12;
            let sunk = ground_kind(w, x, z) == GROUND_7 && y >= ground_height(w, x, z);
            if fallen || sunk {
                take_damage(w, who, 0);
                if !fallen {
                    sink_sound(w, s, who);
                }
                let [hx, _, hz] = w.harry.position;
                let c = &mut w.chars.list[who];
                c.position[0] = hx.wrapping_add(100 << 12);
                c.position[2] = hz.wrapping_add(100 << 12);
                record_death(w, who);
            } else if w.chars.list[who].health <= 0 {
                take_damage(w, who, 0);
                if status == anim(anims::STUN, true) && settled {
                    w.chars.list[who].health = -1;
                    crate::effects::blood::pools_under(w, who, anim(anims::STAND_TO_STUN, true), 2);
                    w.chars.list[who].state_step = 1;
                    record_death(w, who);
                }
            } else {
                w.chars.list[who].flags |= DYING_ALIVE;
                if take_damage(w, who, 4096) == HIT_KILL {
                    let c = &mut w.chars.list[who];
                    if c.health <= 0 {
                        c.anim.status = anim(anims::DEATH, false) as u8;
                        c.air_mut().flags |= DEATH_CRY;
                    } else {
                        c.anim.status = anim(anims::DEATH_THROES, false) as u8;
                        c.state_step = 2;
                        c.air_mut().flags |= CRY;
                    }
                } else if in_cafe(w) {
                    let bleed = w.clock.delta_time.wrapping_mul(10);
                    let c = &mut w.chars.list[who];
                    if bleed < c.health {
                        c.health = c.health.wrapping_sub(bleed);
                    } else if c.health > 0 {
                        c.health = 0;
                    }
                }
            }
        }
        1 => {
            take_damage(w, who, 0);
        }
        2 => {
            take_damage(w, who, 2048);
            if playing != anim(anims::DEATH_THROES, true) {
                w.chars.list[who].state_step = 0;
            }
        }
        _ => {}
    }
}

// ---- The café's fight ----------------------------------------------------------------------------------------------------

/// Coming in biting (control state 46): its target 1 toward Harry, hovering toward it. Step 0: once the bite plays,
/// before keyframe 8204, the timer 4 seconds, the strike's sound and reeling, step 1. Step 1: back in a hover (starting
/// or playing), the timer 4 seconds again (step 2). Blows: a recoil or one from behind 50, stunned or killed 51. Unhurt:
/// the timer out, Harry's target, or farther than 6.5 from him, state 47, crying out to attack.
fn come_in(w: &mut World, t: &AirScreamerTables, who: usize) {
    let c = &w.chars.list[who];
    let status = c.anim.status as i32;
    if c.state_step != 1 {
        if c.state_step == 0 && status == anim(anims::HOVER_BITE, true) && (c.anim.keyframe as i32) < 8204 {
            set_timer(w, who, 4 << 12);
            w.chars.list[who].state_step = 1;
            raise(w, who, STRIKE_SOUND);
            w.chars.list[who].flags |= REELING;
        }
    } else if status | 1 == anim(anims::HOVER, true) {
        w.chars.list[who].state_step = 2;
        set_timer(w, who, 4 << 12);
    }
    let heading = heading_to(w.chars.list[who].position, w.harry.position);
    target_toward(w, who, 4096, heading);
    hover_toward_target(w, t, who);
    match take_damage(w, who, 4096) {
        0 => {
            let c = &w.chars.list[who];
            if timed_out(w, who) || w.harry.target == Some(c.id) || distance_xz(c.position, w.harry.position) > 26_624 {
                go_to(w, who, states::CAFE_FLY_AT_HARRY);
                raise(w, who, ATTACK_CRY);
            }
        }
        hit => struck(w, who, hit, states::CAFE_RECOIL, states::CAFE_RECOIL, states::CAFE_STUNNED),
    }
}

/// Flying at Harry (control state 47), its target by him, flying to its waypoint. Step 0 sets the timer to 1.5 seconds
/// (step 1); step 1, within 0.5 of its target, step 0. Blows: a recoil or one from behind 50, stunned or killed 51.
/// Unhurt: its target from 0.2 below to 0.8 above it, within its radius plus 0.15 and within 8 degrees of its heading,
/// it bites (state 49).
fn fly_at_harry(w: &mut World, t: &AirScreamerTables, who: usize) {
    match w.chars.list[who].state_step {
        0 => {
            set_timer(w, who, 6144);
            w.chars.list[who].state_step = 1;
        }
        1 if to_target(w, who) < 2048 => w.chars.list[who].state_step = 0,
        _ => {}
    }
    target_by_harry(w, who);
    fly_to_waypoint(w, t, who);
    match take_damage(w, who, 4096) {
        0 => {
            let c = &w.chars.list[who];
            let target = c.air().target;
            let rise = target[1].wrapping_sub(c.position[1]);
            let reach = if rise > -819 && rise < 3276 { c.shape.radius as i32 + 614 } else { -1 };
            if to_target(w, who) < reach {
                let off = wrap(heading_to(c.position, target).wrapping_sub(c.rotation[1] as i32));
                if (-91..91).contains(&off) {
                    go_to(w, who, states::CAFE_BITE);
                }
            }
        }
        hit => struck(w, who, hit, states::CAFE_RECOIL, states::CAFE_RECOIL, states::CAFE_STUNNED),
    }
}

/// Gliding by Harry after a bite (control state 48), its target by him, gliding toward it. Step 0 sets the timer to 2
/// seconds (step 1). Blows: a recoil or one from behind 50, stunned or killed 51. Unhurt: the timer out or farther than
/// 2 from Harry, state 47.
fn glide_by(w: &mut World, t: &AirScreamerTables, who: usize) {
    if w.chars.list[who].state_step == 0 {
        set_timer(w, who, 8192);
        w.chars.list[who].state_step = 1;
    }
    target_by_harry(w, who);
    glide_toward_target(w, t, who);
    match take_damage(w, who, 4096) {
        0 => {
            let far = distance_xz(w.chars.list[who].position, w.harry.position) > 8192;
            if timed_out(w, who) || far {
                go_to(w, who, states::CAFE_FLY_AT_HARRY);
            }
        }
        hit => struck(w, who, hit, states::CAFE_RECOIL, states::CAFE_RECOIL, states::CAFE_STUNNED),
    }
}

/// Biting (control state 49): the strike (`strike_steps`: its hovering bite from a hover), its target by Harry and
/// turning to it; blows count 1.2. Blows: a recoil or one from behind 50, stunned or killed 51. Unhurt, once the bite is
/// done: cut short, state 48; else 47 or 48 at 50% (a random draw, only when not cut short).
fn bite(w: &mut World, t: &AirScreamerTables, who: usize) {
    let status = w.chars.list[who].anim.status as i32;
    let (done, cut_short) = strike_steps(w, who, status, status == anim(anims::HOVER, true), anims::HOVER_BITE);
    target_by_harry(w, who);
    turn_to_target(w, t, who);
    match take_damage(w, who, 4915) {
        0 => {
            if done {
                let glide_by = cut_short || w.random.next_fraction() < 2048;
                go_to(w, who, if glide_by { states::CAFE_GLIDE_BY } else { states::CAFE_FLY_AT_HARRY });
            }
        }
        hit => struck(w, who, hit, states::CAFE_RECOIL, states::CAFE_RECOIL, states::CAFE_STUNNED),
    }
}

/// Recoiling (control state 50): its hover recoil (not reeling, unlike the other copies' recoils), glancing at its
/// target; blows count 0.6. A blow that stuns or kills it goes to state 51; else, once the recoil ends, state 47
/// (intending 3).
fn recoil(w: &mut World, t: &AirScreamerTables, who: usize) {
    let status = w.chars.list[who].anim.status as i32;
    let ended = reel_steps(w, who, status, anims::HOVER_RECOIL, 0);
    glance_at_target(w, t, who);
    match take_damage(w, who, 2457) {
        0 | HIT_RECOIL | HIT_REAR => {
            if ended {
                go_to(w, who, states::CAFE_FLY_AT_HARRY);
                w.chars.list[who].air_mut().intent = 3;
            }
        }
        hit => struck(w, who, hit, states::CAFE_STUNNED, states::CAFE_STUNNED, states::CAFE_STUNNED),
    }
}

/// Stunned (control state 51): its fall from the hover into the stun (not reeling), hovering still; blows count 0.6.
/// Once the fall ends, dying (state 2, intending 1).
fn stunned(w: &mut World, t: &AirScreamerTables, who: usize) {
    let status = w.chars.list[who].anim.status as i32;
    let down = reel_steps(w, who, status, anims::HOVER_TO_STUN, 0);
    hover_still(w, t, who);
    take_damage(w, who, 2457);
    if down {
        go_to(w, who, states::DYING);
        w.chars.list[who].air_mut().intent = 1;
    }
}
