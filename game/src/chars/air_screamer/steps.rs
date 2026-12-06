// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What the Air Screamer's control states on the maps after the café share: changing to another move, coming down, where
//! it goes after a recoil, going for Harry, evading.
//!
//! Facts: the translation's actor/enemy/air_screamer.rs:3848-3890, :4465-4532, :5024-5100, :5767-5776, :6541-6559
//! (Version 2), the same in each copy of its code on the player's disc.
//!
//! Fixed numbers, who decided them (the game's own, all): the share of 380 health; the chances below, each where it is; a
//! large one calling another at 70% after a recoil and at 60% going for Harry; 4 and 15 metres near enough to turn on him,
//! 30 far enough to calm down.

use super::appear::call_another;
use super::cafe::{go_to, raise};
use super::ground::near_ground;
use super::route::beyond;
use super::{ATTACK_CRY, LARGE, anims, deg, heading_to, q12};
use crate::World;
use crate::chars::enemy::anim;
use crate::combat::REELING;
use crate::maths::wrap;

/// Its anim status.
pub(super) fn status(w: &World, who: usize) -> i32 {
    w.chars.list[who].anim.status as i32
}

/// Its state step.
pub(super) fn step(w: &World, who: usize) -> u8 {
    w.chars.list[who].state_step
}

/// Its state step set.
pub(super) fn set_step(w: &mut World, who: usize, step: u8) {
    w.chars.list[who].state_step = step;
}

/// Its anim status set.
pub(super) fn set_status(w: &mut World, who: usize, status: i32) {
    w.chars.list[who].anim.status = status as u8;
}

/// It counts as reeling (the combat's flag).
pub(super) fn reel(w: &mut World, who: usize) {
    w.chars.list[who].flags |= REELING;
}

/// It no longer counts as reeling.
pub(super) fn stop_reeling(w: &mut World, who: usize) {
    w.chars.list[who].flags &= !REELING;
}

/// Once its animation (`now`, as the frame began) is `from` playing, starts `to` and goes to state step `step`; whether it
/// did.
pub(super) fn change_anim(w: &mut World, who: usize, now: i32, from: i32, to: i32, to_step: u8) -> bool {
    if now != anim(from, true) {
        return false;
    }
    set_status(w, who, anim(to, false));
    set_step(w, who, to_step);
    true
}

/// Whether it stands or walks (`now`, its animation as the frame began).
pub(super) fn on_foot(now: i32) -> bool {
    now == anim(anims::WALK, true) || now == anim(anims::STAND_IDLE, true)
}

/// Whether it has come down to stand or walk (`now`, its animation as the frame began); if not, near the ground it starts
/// standing idle.
pub(super) fn touched_down(w: &mut World, who: usize, now: i32) -> bool {
    if on_foot(now) {
        return true;
    }
    if near_ground(w, who) {
        set_status(w, who, anim(anims::STAND_IDLE, false));
    }
    false
}

/// Once it stands or walks (`now`, as the frame began), starts animation `to` and goes to state step `to_step`; whether it
/// did.
pub(super) fn stand_up(w: &mut World, who: usize, now: i32, to: i32, to_step: u8) -> bool {
    if !on_foot(now) {
        return false;
    }
    set_status(w, who, anim(to, false));
    set_step(w, who, to_step);
    true
}

/// Whether Harry is free: not frozen, and no one holds him.
pub(super) fn harry_free(w: &World) -> bool {
    !w.harry.frozen && w.harry.holders[0] == -1 && w.harry.holders[1] == -1
}

/// Its health as a share of 380 (4.12; the shift wrapping in 32 bits).
fn health_share(w: &World, who: usize) -> i32 {
    w.chars.list[who].health.wrapping_shl(12) / q12(380.0)
}

/// The angle from its heading to where its target is.
pub(super) fn off_target(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    wrap(heading_to(c.position, c.air().target).wrapping_sub(c.rotation[1] as i32))
}

/// The angle from its heading to Harry (`angles`, as sensed), -2048 to 2047.
pub(super) fn off_harry(w: &World, who: usize, angles: i32) -> i32 {
    wrap(angles.wrapping_sub(w.chars.list[who].rotation[1] as i32))
}

/// The heading a quarter of the way from its own toward where its head aims.
pub(super) fn quarter_to_head_target(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    let heading = c.rotation[1] as i32;
    let off = wrap(heading_to(c.position, c.air().head_target).wrapping_sub(heading));
    (off / 4).wrapping_add(heading)
}

/// Whether it moves on when its timer runs out: at 70%, 50% while it intends 1 (a draw).
pub(super) fn moves_on(w: &mut World, who: usize) -> bool {
    let chance = w.random.next_fraction();
    let less = if w.chars.list[who].air().intent == 1 { q12(0.1) } else { 0 };
    chance < q12(0.7) - less * 2
}

/// Steps `first` to `first + 3`: changing to another move once `ready` (its animation as the frame began is the one it
/// changes from). Step `first` starts animation `to` and goes on calm (`first + 2`), or roused (`first + 3`) with `choice`;
/// not ready yet, `rouse` takes it to `first + 1`, which starts `to` roused. Step `first + 2` stays calm until `rouse`. It
/// gives `calm` while a calm change is under way, `calm + 1` a roused one, else 0.
#[allow(clippy::too_many_arguments)]
pub(super) fn change_over(w: &mut World, who: usize, first: u8, ready: bool, to: i32, choice: bool, rouse: bool, calm: i32) -> i32 {
    match step(w, who).wrapping_sub(first) {
        0 => {
            if ready {
                set_status(w, who, anim(to, false));
                set_step(w, who, first + if choice { 3 } else { 2 });
                return calm;
            }
            if rouse {
                set_step(w, who, first + 1);
            }
            0
        }
        1 => {
            if !ready {
                return 0;
            }
            set_status(w, who, anim(to, false));
            set_step(w, who, first + 3);
            calm + 1
        }
        2 => {
            if !rouse {
                return calm;
            }
            set_step(w, who, first + 3);
            calm + 1
        }
        _ => calm + 1,
    }
}

/// Goes for Harry or circles him, by chance: at `close` to state `at` (the large variant first calling another of its kind
/// at 60%), else at `wide` to state `around`; either with its cry as it goes.
pub(super) fn go_for_harry(w: &mut World, who: usize, close: i32, wide: i32, at: u8, around: u8) {
    if w.random.next_fraction() < close {
        if w.chars.list[who].air().variant == LARGE {
            let point = w.chars.list[who].spawn_point + 1;
            call_another(w, who, point, q12(0.6));
        }
        go_to(w, who, at);
        raise(w, who, ATTACK_CRY);
    } else if w.random.next_fraction() < wide {
        go_to(w, who, around);
        raise(w, who, ATTACK_CRY);
    }
}

/// Where it goes after a recoil, hovering (`to`: 27, 23, 26, 21) or gliding (42, 38, 41, 36), by what it intends and its
/// health as a share of 380, more with its first choice (`bonus` 0.1). The large variant first calls another of its kind at
/// 70%. Seeing Harry: intending 5, `to[0]` (intending 3 at its health share plus twice the bonus); else `to[1]`, intending 3
/// at that share, else 5. Not seeing him, intending 3: `to[2]` (intending 2 at 50% less three bonuses); 2: `to[3]` (intending
/// 5 above its share plus two bonuses, else 3 at 30% plus three bonuses); 5: `to[0]` (intending 3 at its share); 1 and 4:
/// `to[3]` at 20% plus five bonuses, else `to[0]`, then intending 2 at 50% plus three bonuses, else 5; others (the bonus 1.0
/// for the large variant): `to[3]` at 40% plus three bonuses, else `to[0]`, then intending 2 at 60% plus two bonuses, else 5.
pub(super) fn after_recoil(w: &mut World, who: usize, sees: bool, to: [u8; 4]) {
    let mut bonus = if w.chars.list[who].air().choice != 0 { q12(0.1) } else { 0 };
    if w.chars.list[who].air().variant == LARGE {
        let point = w.chars.list[who].spawn_point + 1;
        call_another(w, who, point, q12(0.7));
    }
    let share = health_share(w, who);
    let intent = w.chars.list[who].air().intent;
    if sees {
        if intent == 5 {
            go_to(w, who, to[0]);
            if w.random.next_fraction() < share + bonus * 2 {
                w.chars.list[who].air_mut().intent = 3;
            }
        } else {
            go_to(w, who, to[1]);
            let next = if w.random.next_fraction() > share + bonus * 2 { 5 } else { 3 };
            w.chars.list[who].air_mut().intent = next;
        }
        return;
    }
    match intent {
        3 => {
            go_to(w, who, to[2]);
            if w.random.next_fraction() < q12(0.5) - bonus * 3 {
                w.chars.list[who].air_mut().intent = 2;
            }
        }
        2 => {
            go_to(w, who, to[3]);
            if w.random.next_fraction() > share + bonus * 2 {
                w.chars.list[who].air_mut().intent = 5;
            } else if w.random.next_fraction() < q12(0.3) + bonus * 3 {
                w.chars.list[who].air_mut().intent = 3;
            }
        }
        5 => {
            go_to(w, who, to[0]);
            if w.random.next_fraction() < share {
                w.chars.list[who].air_mut().intent = 3;
            }
        }
        1 | 4 => {
            let state = if w.random.next_fraction() < q12(0.2) + bonus * 5 { to[3] } else { to[0] };
            go_to(w, who, state);
            let next = if w.random.next_fraction() < q12(0.5) + bonus * 3 { 2 } else { 5 };
            w.chars.list[who].air_mut().intent = next;
        }
        _ => {
            if w.chars.list[who].air().variant == LARGE {
                bonus = q12(1.0);
            }
            let state = if w.random.next_fraction() < q12(0.4) + bonus * 3 { to[3] } else { to[0] };
            go_to(w, who, state);
            let next = if w.random.next_fraction() < q12(0.6) + bonus * 2 { 2 } else { 5 };
            w.chars.list[who].air_mut().intent = next;
        }
    }
}

/// Whether it steps aside after a bite (`cut_short` or not): intending 3 (then 2), when cut short at 50%; otherwise when cut
/// short, or at 50%.
pub(super) fn bites_aside(w: &mut World, who: usize, cut_short: bool) -> bool {
    if w.chars.list[who].air().intent == 3 {
        w.chars.list[who].air_mut().intent = 2;
        cut_short && w.random.next_fraction() < q12(0.5)
    } else {
        cut_short || w.random.next_fraction() < q12(0.5)
    }
}

/// Whether to glide off from evading: Harry (`angles`, as sensed) more than 120 degrees off its heading, or more than 60
/// within 5 of him (`distance`).
pub(super) fn turned_from_harry(w: &World, who: usize, angles: i32, distance: i32) -> bool {
    let off = off_harry(w, who, angles);
    beyond(off, deg(120.0)) || (distance < q12(5.0) && beyond(off, deg(60.0)))
}

/// How evading ends, unhurt and on its way: its new target nearer where its head aims (`nearer`), or Harry within 4 (15
/// seeing him) with the target within 1.5 (`to_target`), it goes for him (state `at`, intending 3, its cry); Harry past 30
/// with the target within 1, state `calm`.
#[allow(clippy::too_many_arguments)]
pub(super) fn evade_end(w: &mut World, who: usize, nearer: bool, sees: bool, distance: i32, to_target: i32, at: u8, calm: u8) {
    if nearer || (((sees && distance < q12(15.0)) || distance < q12(4.0)) && to_target < q12(1.5)) {
        go_to(w, who, at);
        w.chars.list[who].air_mut().intent = 3;
        raise(w, who, ATTACK_CRY);
    } else if distance > q12(30.0) && to_target < q12(1.0) {
        go_to(w, who, calm);
    }
}

/// The state its calming down leaves for: variant 0 the plain one, variants 1 and 3 the one near its spawn point.
pub(super) fn after_calming(w: &mut World, who: usize, plain: u8, near_spawn: u8) {
    match w.chars.list[who].air().variant {
        0 => go_to(w, who, plain),
        1 | LARGE => go_to(w, who, near_spawn),
        _ => {}
    }
}
