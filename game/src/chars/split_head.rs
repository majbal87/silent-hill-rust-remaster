// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Split Head: the school's boss, a huge crawler whose head splits open into jaws (map1_s05's courtyard; map1_s06's file holds
//! the same code).
//!
//! It lies dormant until the fight's story flag is set (`dormant`), then walks about the room on its four legs, sweeping for a
//! heading toward Harry that no wall blocks (`approach`); with Harry ahead, close and in sight, it charges and, at the end of a
//! stride, lunges (`close_in`). Once wounded it roars (`wounded`), prowls faster (`prowl`), goes in to bite Harry when he is
//! close ahead (`bite`), shakes its head backing off after a hit in its mouth (`shake_head`) and at the end collapses (`die`).
//! Each frame (`update`) it takes the frame's hits (`take_damage`: hits in its open mouth do 16 times the damage), moves
//! (`move_step`), plays its animation and sways its body as it turns (`animate`), fits its collision box to its head and jaws
//! (`update_shape`), keeps Harry out of the outline of its open mouth and bites him when he is caught between its jaws
//! (`update_outline`, `outline_push`), sheds slime and hangs strands between its jaws (`update_effects`) and plays its steps and
//! cries (`play_sounds`).
//!
//! Its own values are its `SplitHead` (its character's kind state): the game keeps some of them in the character and some in the
//! place's own memory (one Split Head at a time); here they are one. Its anim table is the place's table named `split_head`.
//!
//! Facts: the translation's actor/enemy/split_head.rs (Version 2, the same rules as Version 1's). Its tables (the spots on its
//! body, the outline's spots, the strands) are the game's own, read from the player's disc: map1_s05's and map1_s06's are the
//! same.
//!
//! Fixed numbers, who decided them (the game's own, all): every speed, reach, time, chance, keyframe, bone, sound and table below.
//! The stack's leftovers of the original are gone: an outline edge not looked at this time keeps what it had (below).

use engine::Services;
use engine::named::Value;

use super::enemy::{anim as status, approach as ease, deg, length_xz, q12, roll, set_animation, this_frame};
use super::{Character, KindState, models, npc, with_space};
use crate::anim::{self as animation, Duration, Pose};
use crate::effects::blood;
use crate::effects::slime;
use crate::events;
use crate::harry;
use crate::maths::{self, Transform, distance_to_segment, wrap_signed};
use crate::physics::STATE_IGNORE;
use crate::physics::STATE_4;
use crate::physics::movement::move_character;
use crate::sound::requests;
use crate::World;

/// Its kind.
pub const SPLIT_HEAD: i32 = 14;

/// Control states: to be set up; going in to bite (once wounded); walking about toward Harry, charging him (before it is
/// wounded); roaring when first wounded; prowling once wounded; dying; shaking its head after a hit in its mouth; dormant until
/// the fight.
const NONE: u8 = 0;
const BITE_IN: u8 = 1;
const APPROACH: u8 = 2;
const CLOSE_IN: u8 = 3;
const WOUNDED: u8 = 4;
const PROWL: u8 = 5;
const DYING: u8 = 6;
const SHAKE_HEAD: u8 = 7;
const DORMANT: u8 = 8;

/// Its animations: the roar (1), the bite (2), the lunge (3), coming back to stand (4), collapsing (7), lying splayed (8, then 13),
/// a walk shaking its head (9), standing (10), walking (11), lying down (12), holding Harry (14).
const ROAR_ANIM: u8 = 1;
const BITE: u8 = 2;
const LUNGE: u8 = 3;
const RECOVER: u8 = 4;
const COLLAPSE: u8 = 7;
const SPLAYED: u8 = 8;
const WALK_SHAKING: u8 = 9;
const STAND: u8 = 10;
const WALK: u8 = 11;
const LYING_DOWN: u8 = 12;
const SPLAYED_LYING: u8 = 13;
const HOLDING: u8 = 14;

/// Its anim status byte.
const fn anim(animation: u8, active: bool) -> u8 {
    status(animation as i32, active) as u8
}

/// Its flags: its mouth is open on Harry (hits there do 16 times the damage); it has caught him in its jaws (no push keeps him
/// out); which way its sweep jitters next; charging this frame; wounded once; it walks forward (else backward); hit in its open
/// mouth; a growl, a roar asked; it has bitten Harry.
const MOUTH_OPEN: u16 = 1 << 0;
const BITING: u16 = 1 << 1;
const SWEEP_SIDE: u16 = 1 << 2;
const CHARGING: u16 = 1 << 3;
const WAS_WOUNDED: u16 = 1 << 4;
const FORWARD: u16 = 1 << 5;
const HIT_IN_MOUTH: u16 = 1 << 6;
const GROWL: u16 = 1 << 7;
const ROAR: u16 = 1 << 8;
const BIT_HARRY: u16 = 1 << 9;

/// Its health at spawn (not 4.12), and under which it is first wounded.
const FULL_HEALTH: i32 = 25500;
const WOUNDED_HEALTH: i32 = 24000;

/// Its head meshes: split open, or closed.
const HEAD_OPEN: i32 = 2;
const HEAD_CLOSED: i32 = 1;

/// The difficulties.
const EASY: i32 = -1;
const NORMAL: i32 = 0;
const HARD: i32 = 1;

/// Harry's shotgun, tapped: 32 times the damage in its mouth below hard.
const SHOTGUN_TAP: i32 = 34;
/// Its bite as an attack on Harry.
const BITE_ATTACK: i32 = 47;

/// The story flags: the fight starts; it died.
const FIGHT_STARTS: i32 = 130;
const DIED: i32 = 131;

/// Its sounds.
const ROAR_SOUND: i32 = 1422;
const LUNGE_SOUND: i32 = 1471;
const STEP_SOUND: i32 = 1472;
const BITE_SOUND: i32 = 1473;
const GROWL_SOUND: i32 = 1474;
const BITE_LUNGE_SOUND: i32 = 1475;
const WOUNDED_SOUND: i32 = 1477;
const DEATH_SOUND: i32 = 1479;

/// Half as loud and nearly full (256ths); a sound heard at any distance.
const HALF: i32 = 128;
const NEARLY_FULL: i32 = 255;
const ANY_DISTANCE: i32 = 2;

/// Its bones the code places points on: the body, the head, the left jaw and the right jaw.
const BODY_BONE: usize = 1;
const HEAD_BONE: usize = 2;
const LEFT_JAW_BONE: usize = 19;
const RIGHT_JAW_BONE: usize = 23;

/// How long its roar lasts when it is wounded (4.12 seconds), as the place's file holds it; 3.8 once it has roared.
const FIRST_ROAR_LENGTH: i16 = 26214;

/// The spots the outline's points are placed on, in their bones' space (256ths; mirrored for the other side).
const OUTLINE_SPOTS: [[i32; 3]; 5] = [[31, 30, 93], [-169, 83, 327], [-36, 5, 113], [69, 65, 69], [209, 190, -114]];

/// Spots on its body, each a point in a bone's space and the bone: the first 22 shed slime as it moves, all 38 as it lunges.
const BODY_SPOTS: [([i32; 3], usize); 38] = [
    ([-23, 51, -39], 19),
    ([-13, 1, -7], 19),
    ([-25, 83, 0], 19),
    ([-30, 105, 9], 19),
    ([-21, 33, 13], 19),
    ([-27, 70, 21], 19),
    ([-31, 4, 85], 19),
    ([-23, 3, 45], 19),
    ([-25, -8, 46], 19),
    ([-33, -53, 45], 19),
    ([-27, -52, 18], 19),
    ([31, 87, -31], 23),
    ([28, 66, -45], 23),
    ([23, 76, -2], 23),
    ([23, 53, -42], 23),
    ([30, 51, 49], 23),
    ([24, 47, 19], 23),
    ([17, 27, -3], 23),
    ([13, 2, -6], 23),
    ([20, 3, 31], 23),
    ([32, 4, 90], 23),
    ([32, -48, 45], 23),
    ([-26, 108, 160], 18),
    ([-33, 127, 149], 18),
    ([-37, 108, 78], 18),
    ([-32, 68, 27], 18),
    ([-34, 23, 210], 18),
    ([-36, -16, 146], 18),
    ([-40, -47, 119], 18),
    ([31, 115, 141], 22),
    ([38, 126, 117], 22),
    ([38, 97, 42], 22),
    ([24, 48, 58], 22),
    ([37, 2, 194], 22),
    ([36, -33, 107], 22),
    ([42, -68, 83], 22),
    ([-35, 25, 29], 17),
    ([35, 25, 29], 21),
];

/// The strands between its jaws: two spots of `BODY_SPOTS` and a picture row each.
const STRANDS: [[usize; 3]; 6] = [[2, 13, 2], [10, 21, 1], [24, 31, 0], [26, 33, 1], [36, 37, 0], [1, 18, 2]];

/// Its own values: its flags; the shade of its strands; its heading last frame; how far its body sways as it turns; the heading it
/// walks to and the time since it swept for one (4.12 seconds; 16 bits, unsigned, as the game counts them); how long it has roared
/// since it was wounded; the time into its walk at the last control update; each leg's step played this stride; the time until it
/// may cry again.
///
/// Then the place's own: a move added to its next step; its walk's speed (4.12 keyframes a second, negative backward); how long
/// its roar lasts; how long it has stood idle while charging; the outline of its mouth and head on the ground plane (9 points) and
/// its first point; per edge, what the last push found (the nearest part, Harry's side); the push off its jaws in the bite; the
/// push keeping Harry out of its outline this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SplitHead {
    pub flags: u16,
    pub strand_shade: u8,
    pub last_heading: i16,
    pub sway: i16,
    pub heading_goal: u16,
    pub sweep_timer: u16,
    pub roar_time: u16,
    pub walk_time: i32,
    pub leg_steps: [u8; 4],
    pub cry_timer: i32,

    pub move_x: i16,
    pub move_z: i16,
    pub walk_speed: i32,
    pub roar_length: i16,
    pub idle_time: i16,
    pub outline: [[i32; 3]; 9],
    pub first_point: u8,
    pub last_parts: [u8; 9],
    pub last_sides: [u8; 9],
    pub jaw_push: bool,
    pub push_x: i32,
    pub push_z: i32,
}

/// Its values before its kind's code first keeps one.
const CLEARED: SplitHead = SplitHead {
    flags: 0,
    strand_shade: 0,
    last_heading: 0,
    sway: 0,
    heading_goal: 0,
    sweep_timer: 0,
    roar_time: 0,
    walk_time: 0,
    leg_steps: [0; 4],
    cry_timer: 0,
    move_x: 0,
    move_z: 0,
    walk_speed: 0,
    roar_length: FIRST_ROAR_LENGTH,
    idle_time: 0,
    outline: [[0; 3]; 9],
    first_point: 0,
    last_parts: [0; 9],
    last_sides: [0; 9],
    jaw_push: false,
    push_x: 0,
    push_z: 0,
};

impl SplitHead {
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
    fn split(&self) -> &SplitHead {
        match &self.kind_state {
            KindState::SplitHead(st) => st,
            _ => &CLEARED,
        }
    }

    fn split_mut(&mut self) -> &mut SplitHead {
        if !matches!(self.kind_state, KindState::SplitHead(_)) {
            self.kind_state = KindState::SplitHead(CLEARED);
        }
        match &mut self.kind_state {
            KindState::SplitHead(st) => st,
            _ => unreachable!("made just above"),
        }
    }
}

/// Its own values on the named line (`split_head.<value>`).
pub(super) fn named(st: &SplitHead, put: &mut dyn FnMut(&str, Value)) {
    for (name, n) in [
        ("split_head.flags", st.flags as i64),
        ("split_head.strand_shade", st.strand_shade as i64),
        ("split_head.last_heading", st.last_heading as i64),
        ("split_head.sway", st.sway as i64),
        ("split_head.heading_goal", st.heading_goal as i64),
        ("split_head.sweep_timer", st.sweep_timer as i64),
        ("split_head.roar_time", st.roar_time as i64),
        ("split_head.walk_time", st.walk_time as i64),
        ("split_head.cry_timer", st.cry_timer as i64),
        ("split_head.move_x", st.move_x as i64),
        ("split_head.move_z", st.move_z as i64),
        ("split_head.walk_speed", st.walk_speed as i64),
        ("split_head.roar_length", st.roar_length as i64),
        ("split_head.idle_time", st.idle_time as i64),
        ("split_head.first_point", st.first_point as i64),
        ("split_head.jaw_push", st.jaw_push as i64),
        ("split_head.push_x", st.push_x as i64),
        ("split_head.push_z", st.push_z as i64),
    ] {
        put(name, Value::Int(n));
    }
}

/// Whether the place's first character, its Split Head, has been wounded (the school's music listens to it).
pub fn was_wounded(w: &World) -> bool {
    w.chars.list.first().is_some_and(|c| c.split().has(WAS_WOUNDED))
}

/// Adds (`x`, `z`) to its next step's move: what Harry, pushed by it into a wall, hands back to it. The place's Split Head is its
/// first character.
pub fn add_move(w: &mut World, x: i32, z: i32) {
    if let Some(c) = w.chars.list.first_mut()
        && c.kind == SPLIT_HEAD
    {
        let st = c.split_mut();
        st.move_x = (st.move_x as i32).wrapping_add(x) as i16;
        st.move_z = (st.move_z as i32).wrapping_add(z) as i16;
    }
}

fn mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

fn heading_to_harry(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    maths::atan2(w.harry.position[0].wrapping_sub(c.position[0]), w.harry.position[2].wrapping_sub(c.position[2]))
}

fn distance_to_harry(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    length_xz(w.harry.position[0].wrapping_sub(c.position[0]), w.harry.position[2].wrapping_sub(c.position[2]))
}

/// Harry's heading from it, against its own (-180 to 180 degrees).
fn off_harry_signed(w: &World, who: usize) -> i32 {
    wrap_signed(heading_to_harry(w, who).wrapping_sub(w.chars.list[who].rotation[1] as i32) as i16 as i32)
}

/// Turns it `off` from its heading at `rate` a second; within this frame's step (`delta_time / denom >> shift`, plus one) it faces
/// `goal`.
fn turn_toward(w: &mut World, who: usize, off: i32, denom: i32, shift: i32, rate: i32, goal: i32) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if ((delta_time / denom) >> shift) + 1 < off.abs() {
        let step = this_frame(delta_time, rate);
        let turned = if off > 0 { c.rotation[1] as i32 + step } else { c.rotation[1] as i32 - step };
        c.rotation[1] = turned as i16;
    } else {
        c.rotation[1] = goal as i16;
    }
}

/// Toward Harry at `rate` a second (`turn_toward`, his heading the goal).
fn turn_to_harry(w: &mut World, who: usize, denom: i32, shift: i32, rate: i32) {
    let off = off_harry_signed(w, who);
    let goal = heading_to_harry(w, who);
    turn_toward(w, who, off, denom, shift, rate, goal);
}

/// `true` when a line of sight from it along `reach` meets nothing but a character.
fn sight_clear(w: &mut World, who: usize, reach: [i32; 3]) -> bool {
    let from = w.chars.list[who].position;
    let hit = with_space(w, |physics, space, _| physics.trace_sight(space, from, reach, Some(who)));
    !hit.hit || hit.character.is_some()
}

/// Where the point `p` (256ths of a metre) in bone `bone`'s space is in the world, in 4096ths.
fn bone_point(w: &mut World, who: usize, bone: usize, p: [i32; 3]) -> [i32; 3] {
    let kind = w.chars.list[who].kind;
    let Some(model) = w.chars.models.kind_mut(kind) else { return [0; 3] };
    model.bones.fit(bone + 1);
    model.bones.world(bone).apply(p).map(|v| v.wrapping_shl(4))
}

// ---- Each frame -----------------------------------------------------------------------------------------------------------

/// Its frame: set up when new; while the game runs its hits, control state, move and Harry's push out of its mouth; its
/// animation; while the game runs its collision box and its mouth's outline; its slime and strands; its sounds (split_head.rs:396-415).
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        init(w, who);
    }
    let running = w.clock.delta_time != 0;
    if running {
        take_damage(w, who);
        control(w, s, who);
        move_step(w, who);
        start_harry_push(w, who);
    }
    animate(w, who);
    if running {
        update_shape(w, who);
        update_outline(w, s, who);
    }
    update_effects(w, who);
    play_sounds(w, s, who);
}

/// Set up: full health, standing still, dormant until the fight starts, its values cleared, no damage, its strands fully shaded; no
/// radio static, its hit flag set (split_head.rs:421-447).
fn init(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    c.health = FULL_HEALTH;
    c.anim.alpha = 0;
    c.move_speed = 0;
    c.heading = c.rotation[1];
    c.shape.state = STATE_4;
    c.control_state = DORMANT;
    set_animation(c, anim(STAND, true) as i32, 162);
    c.damage = 0;
    c.push = [0; 3];
    *c.split_mut() = SplitHead { strand_shade: 196, ..CLEARED };
    c.flags |= super::NO_RADIO_STATIC | HIT_FLAG;
}

/// A character's flag: it counts as hit.
const HIT_FLAG: i16 = 4;

/// The frame's hits: the damage in whole units (halved on hard, at least 1; 16 times in its open mouth, 32 for a tapped shotgun
/// below hard), its health down by it (never to 0 while Harry is dying, so that both don't die at once). First under 24000 it takes
/// its wounded state; at 0 it dies; a hit in its open mouth makes it growl. Harry's damage is turned off while it is dead
/// (split_head.rs:514-568).
fn take_damage(w: &mut World, who: usize) {
    let dead = w.chars.list[who].health == 0;
    w.harry.damage_disabled = dead;
    let harry_dead = w.harry.dead;
    if w.chars.list[who].damage == 0 || dead {
        return;
    }
    let difficulty = w.save.difficulty;
    let weapon = w.items.weapon.attack as i32;
    let c = &mut w.chars.list[who];
    let mut damage = c.damage >> 12;
    if difficulty == HARD {
        damage >>= 1;
    }
    if damage == 0 {
        damage = 1;
    }
    if c.split().has(MOUTH_OPEN) {
        damage = if difficulty != HARD && weapon == SHOTGUN_TAP { damage.wrapping_shl(5) } else { damage.wrapping_shl(4) };
    }
    let mut health = c.health.wrapping_sub(damage);
    if harry_dead {
        if health <= 0 {
            health = 1;
        }
    } else if health < 0 {
        health = 0;
    }
    c.health = health;

    if c.health < WOUNDED_HEALTH && !c.split().has(WAS_WOUNDED) {
        c.control_state = WOUNDED;
        c.split_mut().raise(WAS_WOUNDED);
    } else if c.health == 0 {
        if c.anim.status >> 1 == BITE {
            c.anim.status = anim(SPLAYED, false);
        } else if c.move_speed > 0 {
            c.split_mut().raise(FORWARD);
        } else if c.move_speed < 0 {
            c.split_mut().lower(FORWARD);
        }
        c.control_state = DYING;
    } else if c.split().has(MOUTH_OPEN) {
        c.split_mut().raise(HIT_IN_MOUTH | GROWL);
    }
    c.damage = 0;
    c.push = [0; 3];
    let dead = c.health == 0;
    w.harry.damage_disabled = dead;
}

/// Runs its control state, then notes how far into its walk it is (split_head.rs:574-596).
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    w.chars.list[who].split_mut().lower(CHARGING);
    match w.chars.list[who].control_state {
        BITE_IN => bite(w, s, who),
        APPROACH => approach(w, who),
        CLOSE_IN => close_in(w, s, who),
        WOUNDED => wounded(w, s, who),
        PROWL => prowl(w, who),
        DYING => die(w, s, who),
        SHAKE_HEAD => shake_head(w, who),
        DORMANT => dormant(w, who),
        _ => {}
    }
    let c = &mut w.chars.list[who];
    let now = c.anim.status;
    if now == anim(WALK, true) {
        c.split_mut().walk_time = c.anim.time;
    } else if now == anim(WALK, false) {
        c.split_mut().walk_time = q12(201.0);
    }
}

/// The sweep for a heading toward Harry, each `every` seconds of `sweep_timer`: straight at him, then alternately to each side in steps
/// of 22.5 degrees, each a little random (one side first, the other next time), tracing a line of sight `reach` metres out (farther
/// past the side) or to his distance; the first heading nothing but a character blocks is taken, and the timer starts again (none
/// clear: it sweeps again next frame) (split_head.rs:615-663, 888-936).
fn sweep_for_heading(w: &mut World, who: usize, every: i32, reach: i32) {
    let distance = distance_to_harry(w, who);
    if w.chars.list[who].split().sweep_timer as i32 > every {
        let mut sweep: i16 = 0;
        let toward = heading_to_harry(w, who) as i16;
        let c = &mut w.chars.list[who];
        let side: i32 = if c.split().has(SWEEP_SIDE) {
            c.split_mut().lower(SWEEP_SIDE);
            1
        } else {
            c.split_mut().raise(SWEEP_SIDE);
            -1
        };
        let mut i = 0;
        while i < 16 {
            let jitter: i16 = if i != 0 && i != 15 {
                let random = (roll(w, 128) - 64) as i16;
                if i & 1 != 0 { (random as i32 * side) as i16 } else { (random as i32 * -side) as i16 }
            } else {
                0
            };
            let mut length = if (sweep as i32) < deg(90.0) {
                reach
            } else {
                distance
                    .wrapping_mul(maths::cos(&w.data, sweep as i32))
                    .wrapping_add(maths::sin(&w.data, sweep as i32).wrapping_mul(reach))
                    >> 12
            };
            if distance >= length {
                length = distance;
            }
            let heading = toward as i32 + sweep as i32 + jitter as i32;
            let out = [length.wrapping_mul(maths::sin(&w.data, heading)) >> 12, 0, length.wrapping_mul(maths::cos(&w.data, heading)) >> 12];
            if sight_clear(w, who, out) {
                w.chars.list[who].split_mut().heading_goal = (jitter as i32 + (toward as i32 + sweep as i32)) as u16;
                break;
            }
            if i & 1 == 0 {
                sweep = sweep.wrapping_add(deg(22.5) as i16);
            }
            i += 1;
        }
        if i != 16 {
            w.chars.list[who].split_mut().sweep_timer = 0;
        }
    }
    let delta_time = w.clock.delta_time;
    let st = w.chars.list[who].split_mut();
    st.sweep_timer = st.sweep_timer.wrapping_add(delta_time as u16);
}

/// How far its heading is from where it walks to, without sign (as the game's 16 bits).
fn off_goal(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    wrap_signed((c.split().heading_goal as i32 - c.rotation[1] as i32) as i16 as i32).abs() as i16 as i32
}

/// How far Harry is from its heading, without sign.
fn off_harry(w: &World, who: usize) -> i32 {
    off_harry_signed(w, who).abs() as i16 as i32
}

/// A sight line straight to Harry at `distance`.
fn sight_on_harry(w: &mut World, who: usize, distance: i32) -> bool {
    let toward = heading_to_harry(w, who) as i16 as i32;
    let out = [distance.wrapping_mul(maths::sin(&w.data, toward)) >> 12, 0, distance.wrapping_mul(maths::cos(&w.data, toward)) >> 12];
    sight_clear(w, who, out)
}

/// `c`'s speed eased at `rate` toward `target`.
fn approach_speed(w: &mut World, who: usize, rate: i32, target: i32) {
    let delta_time = w.clock.delta_time;
    ease(&mut w.chars.list[who], delta_time, rate, target);
}

/// Now and then it roars (1 in 128 frames) or growls (1 in 64).
fn cries_at_random(w: &mut World, who: usize) {
    if roll(w, 128) == 0 {
        w.chars.list[who].split_mut().raise(ROAR);
    }
    if roll(w, 64) == 0 {
        w.chars.list[who].split_mut().raise(GROWL);
    }
}

/// Control state 2, walking about toward Harry: the sweep every 0.6 seconds, turning to its heading at 30 degrees a second, walking
/// backward (close and facing it), slowing to a stop (turned away) or forward at up to 1.2 metres a second. With Harry ahead (within
/// 7.5 degrees; 15 past 3.2 metres), within 6.4 metres and in sight, it charges (split_head.rs:607-704).
fn approach(w: &mut World, who: usize) {
    let distance = distance_to_harry(w, who);
    sweep_for_heading(w, who, q12(0.6), q12(1.8));
    let goal_angle = w.chars.list[who].split().heading_goal as i32;
    let off = wrap_signed((goal_angle - w.chars.list[who].rotation[1] as i32) as i16 as i32);
    turn_toward(w, who, off, 3, 3, deg(30.0), goal_angle);

    let off_goal = off_goal(w, who);
    let off_harry = off_harry(w, who);
    let near = distance <= q12(5.75);
    if (off_goal - off_harry).abs() < deg(15.0) {
        if near && off_goal < deg(60.0) {
            approach_speed(w, who, q12(0.8), q12(-1.2));
        } else if (near && off_goal > deg(60.0)) || (!near && off_goal > deg(90.0)) {
            approach_speed(w, who, q12(0.8), 0);
        } else {
            approach_speed(w, who, q12(0.8), q12(1.2));
        }
    } else if off_goal < deg(30.0) {
        approach_speed(w, who, q12(0.8), q12(1.2));
    } else {
        approach_speed(w, who, q12(0.8), 0);
    }

    let clear = sight_on_harry(w, who, distance);
    if distance < q12(6.4) && (off_harry < deg(7.5) || distance > q12(3.2) && off_harry < deg(15.0)) && clear {
        w.chars.list[who].control_state = CLOSE_IN;
    }
    cries_at_random(w, who);
}

/// Control state 3, charging Harry. Walking: far off it speeds up; with Harry behind it or close and off to a side it walks about
/// again; else it stops short and lunges at the end of a stride; it turns to him at 30 degrees a second. Standing after a lunge: it
/// slows and at random or after 4 seconds walks about again. Otherwise it moves on, turning to him at 15 degrees a second
/// (split_head.rs:713-752).
fn close_in(w: &mut World, s: &mut Services<'_>, who: usize) {
    let distance = distance_to_harry(w, who);
    let off = off_harry_signed(w, who);
    let off_abs = off.abs();
    let delta_time = w.clock.delta_time;
    let now = w.chars.list[who].anim.status;
    if now == anim(WALK, true) {
        if distance > q12(4.0) {
            approach_speed(w, who, q12(4.0), q12(2.4));
        } else if off_abs > deg(90.0) || distance > q12(8.0) || (distance < q12(3.2) && off_abs > deg(22.5)) {
            w.chars.list[who].control_state = APPROACH;
        } else {
            w.chars.list[who].split_mut().raise(CHARGING);
            approach_speed(w, who, q12(16.0), 0);
            if stride_ended(&w.chars.list[who]) {
                w.chars.list[who].anim.status = anim(LUNGE, false);
                let at = w.chars.list[who].position;
                requests::play_at(w, s, LUNGE_SOUND, at, HALF, 0);
            }
        }
        turn_to_harry(w, who, 3, 3, deg(30.0));
    } else if now >> 1 == STAND {
        approach_speed(w, who, q12(1.6) - 1, 0);
        let c = &mut w.chars.list[who];
        c.split_mut().idle_time = c.split().idle_time.wrapping_add(delta_time as i16);
        if c.anim.status == anim(STAND, true) && (roll(w, 64) == 0 || w.chars.list[who].split().idle_time as i32 > q12(4.0)) {
            let c = &mut w.chars.list[who];
            c.split_mut().idle_time = 0;
            c.anim.status = anim(WALK, false);
            c.control_state = APPROACH;
        }
    } else {
        if distance < q12(6.4) {
            approach_speed(w, who, q12(4.0), 0);
        } else {
            approach_speed(w, who, q12(4.0), q12(2.4));
        }
        turn_to_harry(w, who, 3, 4, deg(15.0));
    }
}

/// Control state 8, dormant: once the fight starts it walks about with a roar (split_head.rs:757-764).
fn dormant(w: &mut World, who: usize) {
    if !w.save.story_flag(FIGHT_STARTS) {
        return;
    }
    let c = &mut w.chars.list[who];
    c.control_state = APPROACH;
    c.anim.status = anim(WALK, false);
    c.split_mut().raise(ROAR);
}

/// Control state 1, going in to bite (once wounded). Walking: far off it speeds up; with Harry behind it or over 5 metres off it
/// prowls again; else it stops short and, at the end of a stride, lunges to bite. Coming back after the bite it slows; standing,
/// after a hit in its mouth it shakes its head (1 in 4) or comes back again, else at random it prowls. With Harry caught it holds him
/// and at keyframe 35 draws his blood; missed, it slows, turning to him (split_head.rs:775-831).
fn bite(w: &mut World, s: &mut Services<'_>, who: usize) {
    let distance = distance_to_harry(w, who);
    let off = off_harry_signed(w, who);
    let now = w.chars.list[who].anim.status;
    if now == anim(WALK, true) {
        if distance > q12(3.5) {
            approach_speed(w, who, q12(2.4), q12(2.4));
        } else if off.abs() > deg(90.0) || distance > q12(5.0) {
            w.chars.list[who].control_state = PROWL;
        } else {
            w.chars.list[who].split_mut().raise(CHARGING);
            approach_speed(w, who, q12(4.8), 0);
            if stride_ended(&w.chars.list[who]) {
                w.chars.list[who].anim.status = anim(BITE, false);
                let at = w.chars.list[who].position;
                requests::play_at(w, s, BITE_LUNGE_SOUND, at, HALF, 0);
            }
        }
        let goal = heading_to_harry(w, who);
        turn_toward(w, who, off, 1, 4, deg(45.0), goal);
    } else if now >> 1 == RECOVER {
        approach_speed(w, who, q12(4.8), 0);
    } else if now >> 1 == STAND {
        approach_speed(w, who, q12(4.8), 0);
        if w.chars.list[who].split().has(HIT_IN_MOUTH) {
            w.chars.list[who].split_mut().lower(HIT_IN_MOUTH);
            if roll(w, 4) == 0 {
                let c = &mut w.chars.list[who];
                c.control_state = SHAKE_HEAD;
                c.anim.status = anim(WALK_SHAKING, false);
            } else {
                w.chars.list[who].anim.status = anim(RECOVER, false);
            }
        } else if now == anim(STAND, true) && roll(w, 32) == 0 {
            let c = &mut w.chars.list[who];
            c.anim.status = anim(WALK, false);
            c.control_state = PROWL;
        }
    } else if w.chars.list[who].split().has(BITING) {
        if w.chars.list[who].anim.status == anim(BITE, true) {
            w.chars.list[who].anim.status = anim(HOLDING, false);
        }
        approach_speed(w, who, q12(1.2), 0);
        turn_to_harry(w, who, 3, 4, deg(15.0));
        if w.chars.list[who].anim.time >> 12 == 35 {
            let x = w.harry.position[0].wrapping_add(roll(w, 1024)).wrapping_sub(q12(0.25));
            let y = w.harry.position[1].wrapping_sub(roll(w, 2048)).wrapping_sub(q12(1.0));
            let z = w.harry.position[2].wrapping_add(roll(w, 1024)).wrapping_sub(q12(0.25));
            blood::spill(w, blood::Who::Harry, [x, y, z], 2, 7);
        }
    } else {
        if distance < q12(2.8) {
            approach_speed(w, who, q12(1.2), 0);
        } else {
            approach_speed(w, who, q12(1.2), q12(0.6));
        }
        turn_to_harry(w, who, 3, 4, deg(15.0));
    }
}

/// Control state 4, first wounded: it slows, walks to the end of its stride or stands, then roars, the roar fading in over its first
/// sixth and out over its last; after the roar it prowls (split_head.rs:838-871).
fn wounded(w: &mut World, s: &mut Services<'_>, who: usize) {
    approach_speed(w, who, q12(1.5997), 0);
    let c = &mut w.chars.list[who];
    let walking = c.anim.status >> 1 == WALK;
    if walking {
        c.split_mut().raise(CHARGING);
    }
    if (walking && stride_ended(c)) || c.anim.status == anim(STAND, true) {
        c.anim.status = anim(ROAR_ANIM, false);
        requests::request(w, s, WOUNDED_SOUND);
    } else if c.anim.status >> 1 == ROAR_ANIM {
        let time = c.split().roar_time as i32;
        let length = c.split().roar_length as i32;
        let sixth = (length / 6) as i16 as i32;
        let loudness = if time < sixth {
            (time << 7) / sixth
        } else if length * 5 / 6 < time {
            ((length - time) << 7) / sixth
        } else {
            HALF
        };
        let at = c.position;
        requests::update_with_falloff(w, s, WOUNDED_SOUND, at, loudness, q12(16.0), 0);
        let delta_time = w.clock.delta_time;
        let c = &mut w.chars.list[who];
        if c.split().roar_time as i32 > c.split().roar_length as i32 {
            let st = c.split_mut();
            st.roar_length = q12(3.8) as i16;
            st.roar_time = 0;
            c.control_state = PROWL;
            c.anim.status = anim(WALK, false);
            requests::stop(w, s, WOUNDED_SOUND);
            return;
        }
        let st = c.split_mut();
        st.roar_time = st.roar_time.wrapping_add(delta_time as u16);
    }
}

/// Control state 5, prowling once wounded: `approach` faster; with Harry 2.85 to 4 metres ahead (within 15 degrees) and in sight it goes
/// in to bite (roaring 1 in 8) (split_head.rs:880-977).
fn prowl(w: &mut World, who: usize) {
    let distance = distance_to_harry(w, who);
    sweep_for_heading(w, who, q12(0.4), q12(2.0));
    let goal_angle = w.chars.list[who].split().heading_goal as i32;
    let off = wrap_signed((goal_angle - w.chars.list[who].rotation[1] as i32) as i16 as i32);
    turn_toward(w, who, off, 1, 4, deg(45.0), goal_angle);

    let off_goal = off_goal(w, who);
    let off_harry = off_harry(w, who);
    let near = distance <= q12(4.8);
    if (off_goal - off_harry).abs() < deg(15.0) {
        if near && off_harry > deg(3.75) && off_goal < deg(60.0) {
            approach_speed(w, who, q12(2.4), q12(-2.4));
        } else if (near && off_goal > deg(60.0)) || (!near && off_goal > deg(90.0)) {
            approach_speed(w, who, q12(2.4), 0);
        } else {
            approach_speed(w, who, q12(2.4), q12(2.4));
        }
    } else if off_goal < deg(30.0) {
        approach_speed(w, who, q12(2.4), q12(2.4));
    } else {
        approach_speed(w, who, q12(2.4), 0);
    }

    let clear = sight_on_harry(w, who, distance);
    if distance > q12(2.85) && distance < q12(4.0) && off_harry < deg(15.0) && clear {
        w.chars.list[who].control_state = BITE_IN;
        if roll(w, 8) == 0 {
            w.chars.list[who].split_mut().raise(ROAR);
        }
    }
    cries_at_random(w, who);
}

/// Control state 6, dying: walking, it slows and, at the end of its stride, collapses; collapsing or lying, it slows the same and
/// cries once (split_head.rs:984-1003).
fn die(w: &mut World, s: &mut Services<'_>, who: usize) {
    let state = w.chars.list[who].anim.status;
    if state == anim(WALK, true) {
        approach_speed(w, who, q12(0.5), 0);
        if !stride_ended(&w.chars.list[who]) {
            return;
        }
    }
    if state == anim(WALK, true) || state >> 1 == ROAR_ANIM || state >> 1 == STAND || state == anim(WALK, false) {
        w.chars.list[who].anim.status = anim(COLLAPSE, false);
        approach_speed(w, who, q12(1.0), 0);
    } else if matches!(state >> 1, COLLAPSE | SPLAYED | LYING_DOWN | SPLAYED_LYING) {
        approach_speed(w, who, q12(1.0), 0);
        if !w.save.story_flag(DIED) {
            let at = w.chars.list[who].position;
            requests::play_at(w, s, DEATH_SOUND, at, HALF, 0);
        }
        events::set_story_flag(w, DIED);
    }
}

/// Control state 7, shaking its head after a hit in its mouth: while that walk plays it backs off turning to Harry; then it is
/// wounded again (split_head.rs:1010-1019).
fn shake_head(w: &mut World, who: usize) {
    if w.chars.list[who].anim.status >> 1 == WALK_SHAKING {
        approach_speed(w, who, q12(0.8), q12(-1.2));
        turn_to_harry(w, who, 3, 3, deg(30.0));
    } else {
        w.chars.list[who].control_state = WOUNDED;
    }
}

/// Whether its walk came round to the end of a stride since the control update before (split_head.rs:1604-1609).
fn stride_ended(c: &Character) -> bool {
    let before = c.split().walk_time;
    let now = c.anim.time;
    ((before < 0 || before > q12(198.0)) && now < q12(175.0)) || ((0..q12(175.0)).contains(&before) && now > q12(198.0))
}

/// Moves it for the frame along its facing: its collision cylinder set on its head (narrower while it bites), plus the pending
/// move, which it then clears (split_head.rs:1025-1041).
fn move_step(w: &mut World, who: usize) {
    let head = bone_point(w, who, HEAD_BONE, [0, -57, 3]);
    let c = &mut w.chars.list[who];
    c.heading = c.rotation[1];
    c.shape.cylinder_x = head[0].wrapping_sub(c.position[0]) as i16;
    c.shape.top = head[1] as i16;
    c.shape.cylinder_z = head[2].wrapping_sub(c.position[2]) as i16;
    let playing = c.anim.status >> 1;
    c.shape.radius = (if playing == BITE || playing == HOLDING { q12(1.3) } else { q12(1.7) }) as i16;
    c.shape.state = STATE_4;
    let (dx, dz) = (c.split().move_x, c.split().move_z);
    move_character(w, who, dx, dz);
    let st = w.chars.list[who].split_mut();
    st.move_x = 0;
    st.move_z = 0;
}

/// Its animation: its head split open in the biting and splayed animations; its walk's speed from how fast it moves, the bite's by
/// difficulty; its bones placed and posed; then, as it walks turning, its body sways toward the turn and back (split_head.rs:1050-1149).
fn animate(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let difficulty = w.save.difficulty;
    let c = &mut w.chars.list[who];
    c.rotation[1] = wrap_signed(c.rotation[1] as i32) as i16;
    let now = c.anim.status;
    let open = matches!(now, 2 | 3 | 4 | 5 | 8 | 14 | 16 | 17 | 26 | 27 | 28 | 29);
    let kind = c.kind;
    models::swap_meshes(w, kind, if open { HEAD_OPEN } else { HEAD_CLOSED });

    let table = npc::table_named(w, "split_head");
    if let Some(table) = table {
        let c = &mut w.chars.list[who];
        let (speed, control) = (c.move_speed, c.control_state);
        let turning = c.rotation[1] != c.split().last_heading;
        let st = c.split_mut();
        if now == anim(WALK_SHAKING, true) || now == anim(WALK, true) {
            let natural = mul(speed, q12(9.3));
            match control {
                APPROACH | SHAKE_HEAD => {
                    st.walk_speed = natural;
                    if turning {
                        st.walk_speed = if speed >= 0 { st.walk_speed.max(q12(8.0)) } else { st.walk_speed.min(q12(-8.0)) };
                    }
                }
                BITE_IN | CLOSE_IN => {
                    if !st.has(CHARGING) {
                        st.walk_speed = natural.max(q12(12.0));
                        if speed > 0 {
                            st.raise(FORWARD);
                        } else if speed < 0 {
                            st.lower(FORWARD);
                        }
                    } else {
                        st.walk_speed = if st.has(FORWARD) { q12(24.0) } else { q12(-24.0) };
                    }
                }
                WOUNDED => {
                    if !st.has(CHARGING) {
                        st.walk_speed = natural.max(q12(12.0));
                    } else {
                        let keyframe = c.anim.time >> 12;
                        let st = c.split_mut();
                        st.walk_speed = if keyframe > 187 && keyframe < 203 { q12(24.0) } else { q12(-24.0) };
                    }
                }
                PROWL => {
                    st.walk_speed = natural;
                    if turning {
                        st.walk_speed = if speed >= 0 { st.walk_speed.max(q12(10.0)) } else { st.walk_speed.min(q12(-10.0)) };
                    }
                }
                DYING => {
                    st.walk_speed = if st.has(FORWARD) { natural.max(q12(12.0)) } else { natural.min(q12(-12.0)) };
                }
                _ => {}
            }
            let pace = w.chars.list[who].split().walk_speed;
            if let Some(entry) = w.chars.map_anims.get_mut(table).and_then(|t| t.get_mut(now as usize)) {
                entry.duration = Duration::Constant(pace);
            }
        } else if now == anim(BITE, true) {
            let duration = match difficulty {
                NORMAL => q12(12.0),
                EASY => q12(8.0),
                _ => q12(16.0),
            };
            if let Some(entry) = w.chars.map_anims.get_mut(table).and_then(|t| t.get_mut(5)) {
                entry.duration = Duration::Constant(duration);
            }
        }
        let c = &w.chars.list[who];
        let info = w.chars.map_anims.get(table).and_then(|t| t.get(c.anim.status as usize)).copied();
        let data = std::sync::Arc::clone(&w.data);
        let super::Chars { list, models, .. } = &mut w.chars;
        let c = &mut list[who];
        if let (Some(info), Some(m)) = (info, models.kind_mut(c.kind))
            && let Some(file) = m.anim_file.clone()
        {
            let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
            m.bones.fit(1);
            let root = &mut m.bones.list[0];
            root.local = Transform { rotation, translation };
            root.fresh = 0;
            animation::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
        }
    }

    let step = this_frame(delta_time, 160);
    let c = &mut w.chars.list[who];
    let last = c.split().last_heading;
    let (rotation, speed) = (c.rotation[1], c.move_speed);
    let sway = c.split().sway as i32;
    let sway = if c.anim.status == anim(WALK, true) && rotation != last {
        if (last < rotation && speed >= 0) || (rotation < last && speed < 0) { (sway - step).max(-192) } else { (sway + step).min(192) }
    } else if sway > 0 {
        (sway - step).max(0)
    } else {
        (sway + step).min(0)
    };
    c.split_mut().sway = sway as i16;
    c.split_mut().last_heading = rotation;
    if sway != 0 {
        let data = std::sync::Arc::clone(&w.data);
        let kind = w.chars.list[who].kind;
        if let Some(m) = w.chars.models.kind_mut(kind)
            && m.bones.list.len() > 24
        {
            m.bones.turn(&data, BODY_BONE, 0, 0, sway);
            for bone in 18..25 {
                m.bones.turn(&data, bone, 0, 0, sway >> 3);
            }
        }
    }
}

/// Fits its collision box to its head and jaws: with its mouth open toward Harry it raises `MOUTH_OPEN` and the box is its head's;
/// otherwise the box blends from its head toward the part nearest him (split_head.rs:1158-1244).
fn update_shape(w: &mut World, who: usize) {
    let mut tops = [[0i32; 3]; 4];
    let mut bottoms = [[0i32; 3]; 4];
    tops[0] = bone_point(w, who, HEAD_BONE, [0, -69, 251]);
    bottoms[0] = bone_point(w, who, HEAD_BONE, [0, 237, 166]);
    tops[1] = bone_point(w, who, LEFT_JAW_BONE, [-36, 5, 113]);
    tops[2] = bone_point(w, who, RIGHT_JAW_BONE, [36, 5, 113]);
    let distance = distance_to_harry(w, who);

    let head = tops[0];
    let harry_at = [w.harry.position[0], w.harry.position[2]];
    let from_head = |p: [i32; 3]| maths::atan2(p[0].wrapping_sub(head[0]), p[2].wrapping_sub(head[2]));
    let toward = maths::atan2(harry_at[0].wrapping_sub(head[0]), harry_at[1].wrapping_sub(head[2])) as i16;
    let left = wrap_signed((from_head(tops[1]) - toward as i32) as i16 as i32);
    let right = wrap_signed((from_head(tops[2]) - toward as i32) as i16 as i32);
    if left < deg(90.0)
        && right > -deg(90.0)
        && ((left >= 0 && right <= 0) || (distance > q12(2.75) && left >= -0x40 && right <= 0x40))
        && (left - right).abs() >= 114
    {
        let c = &mut w.chars.list[who];
        c.split_mut().raise(MOUTH_OPEN);
        c.shape.top = tops[0][1] as i16;
        c.shape.height = bottoms[0][1] as i16;
        c.shape.outer_radius = q12(0.6) as i16;
        // Three quarters, rounded toward 0.
        let three_quarters = |offset: i32| {
            let tripled = offset.wrapping_mul(3);
            (if tripled < 0 { tripled + 3 } else { tripled }) >> 2
        };
        c.shape.box_x = three_quarters(tops[0][0].wrapping_sub(c.position[0])) as i16;
        c.shape.box_z = three_quarters(tops[0][2].wrapping_sub(c.position[2])) as i16;
        return;
    }

    if distance > q12(2.75) {
        w.chars.list[who].split_mut().lower(MOUTH_OPEN);
    }
    tops[3] = bone_point(w, who, BODY_BONE, [0, -0x46, -0xB7]);
    let data = std::sync::Arc::clone(&w.data);
    let to = |end: [i32; 2]| distance_to_segment(&data, harry_at, [head[0], head[2]], end);
    // The middle of its mouth, then each part.
    let (_, middle) = to([tops[1][0].wrapping_add(tops[2][0]) >> 1, tops[1][2].wrapping_add(tops[2][2]) >> 1]);
    let mut along = [middle as i16; 4];
    let mut distances = [0; 4];
    for i in 1..4 {
        let (d, a) = to([tops[i][0], tops[i][2]]);
        distances[i] = d as i32;
        along[i] = a as i16;
    }
    let mut nearest = 1;
    for i in 2..4 {
        if distances[i] < distances[nearest] {
            nearest = i;
        }
    }
    if nearest < 3 {
        along[nearest] = if along[0] as i32 > q12(0.85) { q12(0.85) as i16 } else { along[0] };
        if nearest == 1 {
            bottoms[1] = bone_point(w, who, LEFT_JAW_BONE, [-0x24, 0x88, 0x16]);
        } else {
            bottoms[2] = bone_point(w, who, RIGHT_JAW_BONE, [0x24, 0x88, 0x16]);
        }
    } else {
        if along[3] as i32 > q12(0.9) {
            along[3] = q12(0.9) as i16;
        }
        bottoms[3] = bone_point(w, who, BODY_BONE, [0, 149, -319]);
    }
    let weight = along[nearest] as i32;
    let blend = |from: i32, to: i32| from.wrapping_mul(q12(1.0) - weight).wrapping_add(to.wrapping_mul(weight)) >> 12;
    let part = tops[nearest];
    let c = &mut w.chars.list[who];
    c.shape.top = blend(tops[0][1], part[1]) as i16;
    c.shape.height = blend(bottoms[0][1], bottoms[nearest][1]) as i16;
    c.shape.eyes = ((c.shape.top as i32 + c.shape.height as i32) >> 1) as i16;
    c.shape.outer_radius = (if nearest == 3 { q12(0.6) } else { blend(q12(0.6), q12(0.35)) }) as i16;
    c.shape.box_x = blend(tops[0][0], part[0]).wrapping_sub(c.position[0]) as i16;
    c.shape.box_z = blend(tops[0][2], part[2]).wrapping_sub(c.position[2]) as i16;
}

/// The point of a segment nearest a point on the ground plane: the distance to it, where it is, which (the segment's start 0, its
/// end 1, a point between 2), whether the point is on the segment's inner side, and the outline edge it is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Nearest {
    distance: i32,
    x: i32,
    z: i32,
    part: u8,
    inside: u8,
    edge: u8,
}

/// The point of the segment `from`-`to` nearest (`x`, `z`) (split_head.rs:1616-1654).
fn nearest_on_segment(data: &crate::GameData, x: i32, z: i32, from: [i32; 3], to: [i32; 3]) -> Nearest {
    let (x0, z0, x1, z1) = (from[0], from[2], to[0], to[2]);
    let across = (maths::atan2(x1.wrapping_sub(x0), z1.wrapping_sub(z0)) + deg(90.0)) as i16 as i32;
    let across_x = x.wrapping_add(maths::sin(data, across));
    let across_z = maths::cos(data, across);
    let cross = (x.wrapping_sub(x0) >> 2)
        .wrapping_mul(z1.wrapping_sub(z0) >> 2)
        .wrapping_sub((z.wrapping_sub(z0) >> 2).wrapping_mul(x1.wrapping_sub(x0) >> 2));
    let inside = (cross < 1) as u8;
    // The squares in eighths, the length back in 4096ths.
    let length = |dx: i32, dz: i32| (maths::sqrt((dx >> 3).wrapping_mul(dx >> 3).wrapping_add((dz >> 3).wrapping_mul(dz >> 3)) as u32) as i32) << 3;
    let past = |px: i32, pz: i32| {
        (px.wrapping_sub(x) >> 2)
            .wrapping_mul(across_z >> 2)
            .wrapping_sub((pz.wrapping_sub(z) >> 2).wrapping_mul(across_x.wrapping_sub(x) >> 2))
    };
    let mut out = Nearest { inside, ..Nearest::default() };
    if past(x0, z0) < 0 {
        out.distance = length(x.wrapping_sub(x0), z.wrapping_sub(z0));
        (out.x, out.z, out.part) = (x0, z0, 0);
    } else if past(x1, z1) > 0 {
        out.distance = length(x.wrapping_sub(x1), z.wrapping_sub(z1));
        (out.x, out.z, out.part) = (x1, z1, 1);
    } else {
        let along = maths::atan2(x1.wrapping_sub(x0), z1.wrapping_sub(z0)) as i16 as i32;
        let reach = length(x.wrapping_sub(x0), z.wrapping_sub(z0));
        let off = (maths::atan2(x.wrapping_sub(x0), z.wrapping_sub(z0)) - along) as i16 as i32;
        let d = reach.wrapping_mul(maths::sin(data, off)) >> 12;
        out.distance = if d < 0 { d.wrapping_neg() } else { d };
        let reach = reach.wrapping_mul(maths::cos(data, off)) >> 12;
        out.x = (reach.wrapping_mul(maths::sin(data, along)) >> 12).wrapping_add(x0);
        out.z = (reach.wrapping_mul(maths::cos(data, along)) >> 12).wrapping_add(z0);
        out.part = 2;
    }
    out
}

/// The push (`offset`, added to on the way in) that keeps Harry, moved by it, out of its outline: each edge from the first point on
/// within his radius counts; of those it picks, in turn until one pass finds any: edges he is beside and inside of; an edge whose end he
/// is nearest with the next edge's start next; edges he is inside of; corners (as last time) he crossed into; edges he was inside of
/// last time. Those push him out across the edge; none found, every counted edge pushes him away. Pushes off its jaws during the bite's
/// keyframes (14-33) mark `jaw_push`. While it holds him in its jaws there is no push. The edges' parts and sides are kept for next
/// time; an edge not looked at (below the first point) keeps what it had (the original's leftovers on its stack: no rule of the game)
/// (split_head.rs:1256-1375).
fn outline_push(w: &mut World, who: usize, offset: [i32; 2]) -> [i32; 2] {
    let data = std::sync::Arc::clone(&w.data);
    let radius = w.harry.shape.radius as i32;
    let harry_at = [w.harry.position[0], w.harry.position[2]];
    let c = &mut w.chars.list[who];
    let keyframe = c.anim.time >> 12;
    let st = c.split_mut();
    if st.has(BITING) {
        return [0, 0];
    }
    let x = harry_at[0].wrapping_add(offset[0]);
    let z = harry_at[1].wrapping_add(offset[1]);
    let first = st.first_point as i32;
    let after = |edge: i32| if edge == 8 { first } else { edge + 1 };
    let before = |edge: i32| if edge != first { edge - 1 } else { 8 };

    let mut parts = st.last_parts;
    let mut sides = st.last_sides;
    let mut near = [Nearest::default(); 9];
    let mut k = 0usize;
    for i in first..9 {
        let mut edge = nearest_on_segment(&data, x, z, st.outline[i as usize], st.outline[after(i) as usize]);
        parts[i as usize] = edge.part;
        sides[i as usize] = edge.inside;
        edge.edge = i as u8;
        near[k] = edge;
        if radius >= edge.distance {
            k += 1;
        }
    }

    let counted = k;
    let mut headings = [0i16; 9];
    if k != 0 {
        k = 0;
        let mut pass = 0;
        while pass < 5 && k == 0 {
            let mut i = 0;
            while i < counted {
                let edge = near[i];
                if pass < 3 {
                    let next = near[(i + 1) % counted];
                    let take = (pass == 0 && edge.inside != 0 && edge.part == 2)
                        || (pass == 1 && edge.part == 1 && next.part == 0 && after(edge.edge as i32) == next.edge as i32)
                        || (pass == 2 && edge.inside != 0);
                    if take {
                        near[k] = edge;
                        near[k].distance = radius - near[k].distance;
                        headings[k] = maths::atan2(x.wrapping_sub(edge.x), z.wrapping_sub(edge.z)) as i16;
                        k += 1;
                        if pass == 1 {
                            i += 1;
                        }
                    }
                } else {
                    let index = edge.edge as i32;
                    let (neighbour, other) = if pass == 3 {
                        (before(index), after(index))
                    } else if st.last_parts[index as usize] != 0 {
                        (after(index), 0)
                    } else {
                        (before(index), 0)
                    };
                    let part = |e: i32| st.last_parts[e as usize];
                    let side = |e: i32| st.last_sides[e as usize];
                    let take = (pass == 3
                        && part(index) == 2
                        && (side(index) != 0 || (part(neighbour) == 1 && side(neighbour) != 0) || (part(other) == 0 && side(other) != 0)))
                        || (pass == 4 && part(index) != 2 && (side(index) != 0 || side(neighbour) != 0));
                    if take {
                        near[k] = edge;
                        near[k].distance = radius + near[k].distance;
                        headings[k] = maths::atan2(edge.x.wrapping_sub(x), edge.z.wrapping_sub(z)) as i16;
                        k += 1;
                        sides[index as usize] = st.last_sides[index as usize];
                        parts[index as usize] = st.last_parts[index as usize];
                    }
                }
                i += 1;
            }
            pass += 1;
        }
        if k == 0 {
            for i in 0..counted {
                let edge = &mut near[i];
                edge.distance = radius + edge.distance;
                headings[i] = maths::atan2(edge.x.wrapping_sub(x), edge.z.wrapping_sub(z)) as i16;
            }
            k = counted;
        }
    }

    let mut out = [0i32, 0];
    for i in 0..k {
        let edge = near[i];
        let heading = headings[i] as i32;
        out[0] = out[0].wrapping_add(edge.distance.wrapping_mul(maths::sin(&data, heading)) >> 12);
        out[1] = out[1].wrapping_add(edge.distance.wrapping_mul(maths::cos(&data, heading)) >> 12);
        if keyframe > 13 && keyframe < 34 && (edge.edge < 2 || edge.edge > 6) {
            st.jaw_push = true;
        }
    }
    st.last_parts = parts;
    st.last_sides = sides;
    out
}

/// The frame's push on Harry started from nothing (split_head.rs:1380-1385).
fn start_harry_push(w: &mut World, who: usize) {
    let [x, z] = outline_push(w, who, [0, 0]);
    let st = w.chars.list[who].split_mut();
    st.push_x = x;
    st.push_z = z;
}

/// Its mouth's outline and its bite: its shape cleared but for the box; the outline's nine points placed on its bones; the push on
/// Harry adds the outline's push (none while it is off its jaws in the bite: a soft push past 32 otherwise, growing with its square)
/// and goes to his code. With its mouth open on him within 3.3 metres, he is bitten (once) when he is within its reach of both jaw
/// edges: none before keyframe 31, growing to half his radius at 33, his radius until 37 (split_head.rs:1396-1490).
fn update_outline(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    c.shape.bottom = 0;
    c.shape.radius = 0;
    c.shape.cylinder_x = 0;
    c.shape.cylinder_z = 0;
    c.shape.state = STATE_IGNORE;
    c.shape.state = STATE_4;

    let place = |w: &mut World, bone: usize, spot: usize, mirrored: bool| {
        let mut p = OUTLINE_SPOTS[spot];
        if mirrored {
            p[0] = p[0].wrapping_neg();
        }
        bone_point(w, who, bone, p)
    };
    let halfway = |a: [i32; 3], b: [i32; 3]| std::array::from_fn::<i32, 3, _>(|i| a[i].wrapping_add(b[i]) >> 1);
    let mut points = [[0; 3]; 9];
    points[0] = place(w, 17, 0, false);
    points[1] = place(w, 21, 0, true);
    points[0] = halfway(points[0], points[1]);
    points[1] = place(w, LEFT_JAW_BONE, 2, false);
    points[2] = place(w, LEFT_JAW_BONE, 3, false);
    points[3] = place(w, HEAD_BONE, 1, true);
    points[4] = place(w, 3, 4, false);
    points[5] = place(w, 7, 4, true);
    points[6] = place(w, HEAD_BONE, 1, false);
    points[7] = place(w, RIGHT_JAW_BONE, 3, true);
    points[8] = place(w, RIGHT_JAW_BONE, 2, true);
    let open = w.chars.list[who].split().has(MOUTH_OPEN);
    if !open {
        points[8] = halfway(points[8], points[1]);
    }
    let st = w.chars.list[who].split_mut();
    st.outline = points;
    st.first_point = if open { 0 } else { 2 };
    st.jaw_push = false;
    let (push_x, push_z) = (st.push_x, st.push_z);

    let [offset_x, offset_z] = outline_push(w, who, [push_x, push_z]);
    let push = if w.chars.list[who].split().jaw_push {
        [0, 0, 0]
    } else {
        let soft = |offset: i32| {
            let over = offset.wrapping_abs() - 32;
            let s = if over < 0 { 0 } else { over >> 4 };
            if offset <= 0 { s.wrapping_mul(s.wrapping_neg()) } else { s.wrapping_mul(s) }
        };
        [soft(offset_x), 0, soft(offset_z)]
    };
    harry::pushed_by_boss(w, s, who, offset_x.wrapping_add(push_x), offset_z.wrapping_add(push_z), push);

    let c = &w.chars.list[who];
    if c.split().has(MOUTH_OPEN) && distance_to_harry(w, who) < q12(3.3) {
        let [x, _, z] = w.harry.position;
        let data = std::sync::Arc::clone(&w.data);
        let c = &w.chars.list[who];
        let to_left = nearest_on_segment(&data, x, z, points[0], points[1]);
        let to_right = nearest_on_segment(&data, x, z, points[0], points[8]);
        let time = c.anim.time;
        let radius = w.harry.shape.radius as i32;
        let reach = if time < q12(31.0) {
            0
        } else if time < q12(33.0) {
            (mul(radius, time.wrapping_add(q12(-31.0))) >> 1) as i16 as i32
        } else if time < q12(37.0) {
            radius
        } else {
            0
        };
        if to_left.distance < reach && to_right.distance < reach && !c.split().has(BIT_HARRY) {
            w.harry.attack_received = BITE_ATTACK;
            w.chars.list[who].split_mut().raise(BITING | BIT_HARRY);
            let at = w.harry.position;
            requests::play_at(w, s, BITE_SOUND, at, NEARLY_FULL, ANY_DISTANCE);
        }
    }
}

/// Its slime and strands. While the game runs and it is not lying down: outside keyframes 20-35, during 15-19 (shed sideways at 2 metres
/// a second) or at random as it moves (1 in 4 in its walks 1 and 9, else 1 in 32; shed behind it at half its speed), a glob comes off a
/// random spot of its body. While its jaws are open (lying splayed: their shade fading) the strands between them hang
/// (split_head.rs:1499-1571).
fn update_effects(w: &mut World, who: usize) {
    if w.clock.delta_time != 0 {
        let c = &w.chars.list[who];
        let playing = c.anim.status >> 1;
        let keyframe = c.anim.time >> 12;
        let (lying, in_range) = (playing == LYING_DOWN || playing == SPLAYED_LYING, !(20..=35).contains(&keyframe));
        if !lying
            && in_range
            && ((keyframe > 14 && keyframe < 20) || ((playing == ROAR_ANIM || playing == WALK_SHAKING) && roll(w, 4) == 0) || roll(w, 32) == 0)
        {
            let lunging = w.chars.list[who].anim.status == anim(LUNGE, true);
            let i = roll(w, if lunging { 38 } else { 22 }) as usize;
            let (spot, bone) = BODY_SPOTS[i];
            let point = bone_point(w, who, bone, spot).map(|v| v >> 4);
            let c = &w.chars.list[who];
            let facing = c.rotation[1] as i32;
            let (speed, heading) = if (15..=19).contains(&keyframe) {
                let side = if (bone as i32) < 20 { facing + deg(90.0) } else { facing - deg(90.0) };
                (q12(2.0) as i16 as i32, side as i16 as i32)
            } else {
                let speed = c.move_speed;
                if speed > 0 {
                    ((speed >> 1) as i16 as i32, facing as i16 as i32)
                } else {
                    ((speed.wrapping_neg() >> 1) as i16 as i32, (facing + deg(180.0)) as i16 as i32)
                }
            };
            slime::shed(w, point, speed, heading & 0xFFF);
        }
    }

    let playing = w.chars.list[who].anim.status;
    let splayed = matches!(playing, 16 | 17 | 26 | 27);
    if splayed || matches!(playing, 3 | 5 | 28 | 29) {
        let delta_time = w.clock.delta_time;
        if splayed {
            let st = w.chars.list[who].split_mut();
            st.strand_shade = (st.strand_shade as i32 - delta_time / 68).max(0) as u8;
        }
        let shade = w.chars.list[who].split().strand_shade as i32;
        for [a, b, row] in STRANDS {
            let ends = [a, b].map(|spot| {
                let (at, bone) = BODY_SPOTS[spot];
                bone_point(w, who, bone, at).map(|v| v >> 4)
            });
            slime::strand(w, row as i32, shade, ends[0], ends[1]);
        }
    }
}

/// Its sounds: each leg's step as its walk's keyframes reach it (once a stride; two of the four legs sound, louder and higher the faster
/// it walks, the pitch a little random), and a roar (then none for 3 to 5 seconds) or a growl (1.5 to 2.5 seconds) when one is asked for
/// and its cry timer has run out (split_head.rs:454-506).
fn play_sounds(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &w.chars.list[who];
    let keyframe = c.anim.time >> 12;
    let pace = c.split().walk_speed.wrapping_shl(12) / q12(24.0);
    let loudness = (pace >> 7) + 96;
    let pitch = (pace >> 6) - 64 + roll(w, 8);
    let within = |ranges: &[(i32, i32)]| ranges.iter().any(|&(from, to)| keyframe >= from && keyframe < to);
    // Each leg: the keyframes its foot is down in, its place from its middle, whether it sounds.
    let legs: [(&[(i32, i32)], i32, bool); 4] = [
        (&[(147, 162), (187, 201)], deg(45.0), true),
        (&[(132, 148), (161, 162), (172, 185), (200, 202)], deg(135.0), false),
        (&[(132, 147), (160, 162), (172, 187), (199, 202)], -deg(45.0), true),
        (&[(146, 161), (186, 200)], -deg(135.0), false),
    ];
    for (leg, &(down, side, sounds)) in legs.iter().enumerate() {
        if !within(down) {
            w.chars.list[who].split_mut().leg_steps[leg] = 0;
            continue;
        }
        if w.chars.list[who].split().leg_steps[leg] != 0 {
            continue;
        }
        let c = &w.chars.list[who];
        let toward = c.rotation[1] as i32 + side;
        let at = [
            c.position[0].wrapping_add(maths::sin(&w.data, toward).wrapping_mul(q12(1.2)) >> 12),
            c.position[1],
            c.position[2].wrapping_add(maths::cos(&w.data, toward).wrapping_mul(q12(1.2)) >> 12),
        ];
        if sounds {
            requests::play_pitched_at(w, s, STEP_SOUND, at, loudness, pitch as i8);
        }
        let st = w.chars.list[who].split_mut();
        st.leg_steps[leg] = st.leg_steps[leg].wrapping_add(1);
    }

    let delta_time = w.clock.delta_time;
    let at = w.chars.list[who].position;
    let (cry_timer, asks_roar, asks_growl) = {
        let st = w.chars.list[who].split();
        (st.cry_timer, st.has(ROAR), st.has(GROWL))
    };
    if cry_timer == 0 {
        if asks_roar {
            requests::play_at(w, s, ROAR_SOUND, at, HALF, 0);
            let timer = roll(w, 8192) + q12(3.0);
            w.chars.list[who].split_mut().cry_timer = timer;
        } else if asks_growl {
            requests::play_at(w, s, GROWL_SOUND, at, HALF, 0);
            let timer = roll(w, 4096) + q12(1.5);
            w.chars.list[who].split_mut().cry_timer = timer;
        }
    } else {
        let st = w.chars.list[who].split_mut();
        st.cry_timer = st.cry_timer.wrapping_sub(delta_time).max(0);
    }
    w.chars.list[who].split_mut().lower(ROAR | GROWL);
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::chars::testing::{anim as test_anim, data, with_services, world};
    use crate::chars::{KindModel, load_map_anims};
    use crate::records::maps::{CharacterAnim, Map};

    fn table() -> Vec<CharacterAnim> {
        (0..30u8)
            .map(|status| CharacterAnim {
                playback: if status % 2 == 0 { CharacterAnim::BLEND_LINEAR } else { CharacterAnim::LOOP },
                status,
                link_status: status | 1,
                variable: false,
                duration: 40_960,
                start_keyframe: status as i16,
                end_keyframe: status as i16 + 1,
            })
            .collect()
    }

    fn with_split_head(flag_set: bool) -> World {
        let mut d = data();
        d.maps.maps.push(Map {
            name: "map1_s05".into(),
            anim_tables: vec![table()],
            anim_characters: vec!["split_head".into()],
            ..Map::default()
        });
        let mut w = world(d);
        w.map.name = "map1_s05".into();
        load_map_anims(&mut w);
        let file = Arc::new(test_anim());
        let mut m = KindModel::default();
        (m.kind, m.anim_file) = (SPLIT_HEAD, Some(Arc::clone(&file)));
        crate::anim::init_bones(&file, &mut m.bones);
        m.skeleton.init(35);
        w.chars.models.kinds.push(m);
        w.chars.list = vec![Character { kind: SPLIT_HEAD, used: true, ..Character::default() }];
        w.harry.position = [0, 0, 30 * 4096];
        w.effects.reset_to(32, 0);
        w.clock.delta_time = 136;
        if flag_set {
            w.save.set_story_flag(FIGHT_STARTS);
        }
        w
    }

    fn frame(w: &mut World) {
        with_services(Path::new("/nonexistent"), |s| update(w, s, 0));
    }

    /// Its first frame sets it up: full health, dormant, standing from keyframe 162, no radio static; it stays until the fight's flag.
    #[test]
    fn set_up_dormant_then_the_fight() {
        let mut w = with_split_head(false);
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.health, c.control_state, c.anim.status, c.split().strand_shade), (FULL_HEALTH, DORMANT, anim(STAND, true), 196));
        assert_ne!(c.flags & super::super::NO_RADIO_STATIC, 0);
        frame(&mut w);
        assert_eq!(w.chars.list[0].control_state, DORMANT);
        w.save.set_story_flag(FIGHT_STARTS);
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.anim.status), (APPROACH, anim(WALK, false)));
    }

    /// A hit in its open mouth does 16 times the damage (32 for the tapped shotgun below hard); halved on hard, at least 1; it dies at 0
    /// only when Harry isn't dying.
    #[test]
    fn hits_in_the_mouth() {
        let mut w = with_split_head(true);
        frame(&mut w);
        let c = &mut w.chars.list[0];
        c.health = 24500;
        c.damage = 10 << 12;
        c.split_mut().raise(MOUTH_OPEN);
        take_damage(&mut w, 0);
        assert_eq!(w.chars.list[0].health, 24500 - 160);
        assert_ne!(w.chars.list[0].split().flags & (HIT_IN_MOUTH | GROWL), 0);
        w.items.weapon.attack = SHOTGUN_TAP as i8;
        w.chars.list[0].damage = 10 << 12;
        take_damage(&mut w, 0);
        assert_eq!(w.chars.list[0].health, 24500 - 160 - 320);
        w.save.difficulty = HARD;
        w.chars.list[0].damage = 10 << 12;
        take_damage(&mut w, 0);
        assert_eq!(w.chars.list[0].health, 24500 - 160 - 320 - 80);
    }

    /// Under 24000 it is wounded once; out of health while walking it keeps its walk's way and dies.
    #[test]
    fn wounded_then_dying() {
        let mut w = with_split_head(true);
        frame(&mut w);
        let c = &mut w.chars.list[0];
        c.health = 24001;
        c.damage = 2 << 12;
        take_damage(&mut w, 0);
        assert_eq!(w.chars.list[0].control_state, WOUNDED);
        let c = &mut w.chars.list[0];
        c.control_state = PROWL;
        (c.health, c.damage, c.move_speed) = (1, 5 << 12, 100);
        take_damage(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!((c.health, c.control_state, c.split().has(FORWARD)), (0, DYING, true));
        assert!(w.harry.damage_disabled);
    }

    /// Its stride ends when its time crosses from before keyframe 175 to past 198, or from past 198 back to before 175.
    #[test]
    fn a_stride_ends() {
        let mut c = Character::default();
        c.split_mut().walk_time = q12(160.0);
        c.anim.time = q12(199.0);
        assert!(stride_ended(&c));
        c.anim.time = q12(190.0);
        assert!(!stride_ended(&c));
        c.split_mut().walk_time = q12(200.0);
        c.anim.time = q12(170.0);
        assert!(stride_ended(&c));
    }

    /// The nearest point: past the start its start; past the end its end; beside it the foot, the distance across.
    #[test]
    fn nearest_on_a_segment() {
        let d = data();
        let (from, to) = ([0, 0, 0], [0, 0, 4096 * 4]);
        let beside = nearest_on_segment(&d, 4096, 8192, from, to);
        assert_eq!((beside.part, beside.x, beside.inside), (2, 0, 0));
        assert!((beside.z - 8192).abs() <= 16, "{}", beside.z);
        assert!((beside.distance - 4096).abs() <= 8, "{}", beside.distance);
        let before = nearest_on_segment(&d, 0, -4096, from, to);
        assert_eq!((before.part, before.distance), (0, 4096));
        let past = nearest_on_segment(&d, 0, 4096 * 6, from, to);
        assert_eq!((past.part, past.distance), (1, 8192));
    }

    /// With no outline edge within Harry's radius there is no push; held in its jaws there is none either.
    #[test]
    fn no_push_outside_or_while_holding() {
        let mut w = with_split_head(true);
        frame(&mut w);
        w.harry.shape.radius = 4096 / 4;
        let st = w.chars.list[0].split_mut();
        st.outline = [[8192, 0, 8192]; 9];
        assert_eq!(outline_push(&mut w, 0, [0, 0]), [0, 0]);
        w.harry.position = [8192, 0, 8192];
        w.chars.list[0].split_mut().raise(BITING);
        assert_eq!(outline_push(&mut w, 0, [5, 7]), [0, 0]);
    }
}
