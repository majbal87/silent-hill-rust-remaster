// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Attacks and hits (decisions STALKER, STALKERHOME, HARRYTABLES, BLOOD): a character's or Harry's attack during a
//! window of its animation, a blow's reach swept each frame from last frame's direction to this frame's, a gun's rays
//! fired with their spread (`shots`), what each hits and how a hit hurts, and the weapons (`weapons`: the weapons'
//! numbers and tables, the held weapon, the hit sounds and the motor weapons' sounds).
//!
//! An attack hurts during a window of the attacker's animation (its kind's hit start and length, in keyframes; the
//! motor weapons' while their engine runs: from the first keyframe, for a fixed length). Each frame the attacker says
//! where its attack comes from and which way it points (`start_attack`, `start_harry_attack`), and the stretch of the
//! window its animation went through since the last check is tested. A blow's reach (its kind's near reach out to its
//! reach) is aimed four times, from last frame's direction to this frame's, each a box a target's cylinder may touch:
//! Harry's attack tests the characters in the list's order, a character's tests Harry; each must be within 3 metres
//! with no wall between the attacker's top and its near side. A gun fires its rays at their interval, spread round the
//! aim (`shots`). A hit (`apply_hit`) adds the kind's damage (a random 0.875 to 1.125 of it, more by the weapon) to the
//! target's, pushes it along the attack by the kind's push, names the attack on it, sounds and shakes for a character
//! first hit by this attack, and spills its blood in its kind's colour. A kind that hurts lastingly (1) goes on after
//! it hits, each step by the share of the window it covers; any other blow ends on its first hit.
//!
//! A character's attack state is its own (`chars::Character::attack`, its checked flag among its flags); Harry's and
//! his weapon's are `Combat`'s, the World's `combat`. The attack kinds are the converted table
//! (`w.data.tables3d.attack_kinds`). The random draws come in the game's order: per hit, the Hyper Blaster's colour 2
//! draw, then the roll; per shot ray, its distance off the aim and its turn round it.
//!
//! The fixed numbers, and who decided them: 3 metres, the four steps of a sweep, three quarters along the reach, two
//! tries to keep the hit point within the target, 100 shots a frame, the damage roll 4.5 - 0..1 over 4, the weapons'
//! damage rules (4 times on a character not reeling, the motor's 200 more, the Hyper Blaster's colours, a kick or stomp
//! 1000 on a fallen enemy), the blood's colours by kind: the game's. One bit per character slot in the original's hit
//! word (6 slots): the console's memory; here every character hit by the attack is kept by its id, as many as there
//! are, and the hit word keeps only whether it hit (Harry: every bit).
//!
//! Bugs of the original fixed here (docs/notes/differences-from-the-original.md): Harry's blow tested on several
//! characters took each later one's line of sight toward the side facing the character before it, and its hit point
//! three quarters along a reach moved again from the last one's; here each is taken from the attacker, as for the first.
//!
//! Facts: the translation's actor/combat.rs:209-310 (the checked flag, the attack's start), :350-433 (its check),
//! :561-723 (the sweep and the reach), :1007-1174 (the hit), :1185-1396 (the reach tested).

pub mod shots;
pub mod weapons;

use engine::Services;

use crate::chars::{self, Character, with_space};
use crate::effects::blood;
pub use crate::effects::blood::Who;
use crate::environment::DARK;
use crate::maths;
use crate::records::tables3d::AttackKind;
use crate::{PlayState, World};

use weapons::attack;

/// The character flag set once its attack is checked this frame.
pub const ATTACK_CHECKED: i16 = 0x80;
/// A character's flags a hit reads: lying on the floor (a kick or stomp then takes it down), reeling from a hit.
pub const FALLEN: i16 = 2;
pub const REELING: i16 = 4;

/// The attack's phase: none; started (again), its first stretch not checked yet; being checked; a blow sweeping on
/// from where it was last frame; over.
pub const NO_ATTACK: i16 = 0;
pub const STARTED: i16 = 1;
pub const CHECKING: i16 = 2;
const SWEEPING: i16 = 3;
pub const OVER: i16 = -1;

/// How an attack kind hurts: a gun's shots; a blow that goes on after it hits; a blow that shakes on its first hit
/// (and ends on it). Any other: a blow that ends when it hits.
pub const SHOTS: u8 = 3;
const LASTING_BLOW: u8 = 1;
const HEAVY_BLOW: u8 = 2;

/// One metre, and the reach a hit is tested in (3 metres).
const ONE: i32 = 4096;
const NEAR: i32 = 3 * ONE;

/// The shaking a hit on a character starts: a heavy blow's, a lasting blow's (patterns); a shot's.
const HEAVY_SHAKE: i32 = 6;
const LASTING_SHAKE: i32 = 7;
pub(crate) const SHOT_SHAKE: i32 = 5;

/// The character kinds a hit tells apart (their blood's colour, the padlock's sound).
pub(crate) mod kind {
    pub use crate::chars::{HARRY, PADLOCK};
    pub const AIR_SCREAMER: i32 = 2;
    pub const NIGHT_FLUTTER: i32 = 3;
    pub const GROANER: i32 = 4;
    pub const WORMHEAD: i32 = 5;
    pub const LARVAL_STALKER: i32 = 6;
    pub const STALKER: i32 = 7;
    pub const GREY_CHILD: i32 = 8;
    pub const MUMBLER: i32 = 9;
    pub const HANGED_SCRATCHER: i32 = 10;
    pub const CREEPER: i32 = 11;
    pub const ROMPER: i32 = 12;
    pub const SPLIT_HEAD: i32 = 14;
    pub const FLOATSTINGER: i32 = 15;
    pub const PUPPET_NURSE: i32 = 16;
    pub const PUPPET_DOCTOR: i32 = 18;
    pub const TWINFEELER: i32 = 20;
    pub const BLOODSUCKER: i32 = 21;
    pub const INCUBUS: i32 = 22;
    pub const UNKNOWN_23: i32 = 23;
    pub const INCUBATOR: i32 = 36;
    /// The enemies' kinds.
    pub const FIRST_ENEMY: i32 = 2;
    pub use crate::chars::LAST_ENEMY;
}

/// Harry's weapon's tables and his attack: the weapon he holds (its info and keyframe entries), his attack and whether
/// it was checked this frame, and the motor weapons' sounds.
///
/// The weapon attack he makes, his weapon's ammo and slot are kept once, where the game keeps them: Harry's weapon,
/// `w.items.weapon` (the weapon's number plus 10 held, 20 multi-tapped; -1 none). How long he has aimed is his own
/// (`w.harry.aim.time`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Combat {
    pub held: weapons::Held,
    pub harry: Attack,
    pub harry_checked: bool,
    pub motor: weapons::Motor,
}

/// An attack's state: its phase, its attack kind (a place in the attack kinds), what it hit (0 nothing; Harry: every
/// bit; a character: a bit of its place, the top bit for places past 30), the ids of the characters it hit, the shots
/// left and fired, its heading and tilt (the tilt from straight down) and last frame's, the time in its window checked
/// up to (4096ths of a keyframe), where it comes from, and its reach: where the reach starts and how far it goes, this
/// step's and the step before's (the third start is where the sweep was last frame). A gun's shot keeps its ray in
/// `reach[0]` and the direction of the last ray that hit a character in `reach[1]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attack {
    pub phase: i16,
    pub kind: u8,
    pub hits: i32,
    pub struck: Vec<i32>,
    pub shots_left: u8,
    pub shots_fired: u8,
    pub heading: i16,
    pub tilt: i16,
    pub last_heading: i16,
    pub last_tilt: i16,
    pub checked_until: i32,
    pub position: [i32; 3],
    pub reach_from: [[i32; 3]; 3],
    pub reach: [[i32; 3]; 3],
}

impl Attack {
    /// Nothing hit.
    fn clear_hits(&mut self) {
        self.hits = 0;
        self.struck.clear();
    }
}

/// The attack of `who`.
pub fn attack_of(w: &World, who: Who) -> &Attack {
    match who {
        Who::Harry => &w.combat.harry,
        Who::Character(i) => &w.chars.list[i].attack,
    }
}

pub fn attack_of_mut(w: &mut World, who: Who) -> &mut Attack {
    match who {
        Who::Harry => &mut w.combat.harry,
        Who::Character(i) => &mut w.chars.list[i].attack,
    }
}

/// Where `who` is.
fn position_of(w: &World, who: Who) -> [i32; 3] {
    match who {
        Who::Harry => w.harry.position,
        Who::Character(i) => w.chars.list[i].position,
    }
}

/// Its attack not checked yet this frame (combat.rs:209-211).
pub fn clear_attack_checked(c: &mut Character) {
    c.flags &= !ATTACK_CHECKED;
}

/// Harry's attack not checked yet this frame.
pub fn clear_harry_attack_checked(w: &mut World) {
    w.combat.harry_checked = false;
}

/// The character at `who`'s attack ended if it wasn't checked this frame (it didn't attack): its phase none and its
/// state cleared, now checked (combat.rs:233-238, :352-360).
pub fn check_attack_unless_checked(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    if c.flags & ATTACK_CHECKED == 0 {
        c.attack.phase = NO_ATTACK;
        c.flags |= ATTACK_CHECKED;
        clear_unstarted(&mut c.attack);
    }
}

/// Harry's the same (game_states.rs:158-160).
pub fn check_harry_attack_unless_checked(w: &mut World) {
    if !w.combat.harry_checked {
        w.combat.harry.phase = NO_ATTACK;
        w.combat.harry_checked = true;
        clear_unstarted(&mut w.combat.harry);
    }
}

/// With no attack: nothing fired, hit or checked.
fn clear_unstarted(a: &mut Attack) {
    a.shots_fired = 0;
    a.clear_hits();
    a.checked_until = 0;
}

/// Where an attacker's animation is read: a character's in the running map's anim table `table`, Harry's upper body's
/// in his own table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Animation {
    Table(usize),
    Harry,
}

/// The character at `who`'s blow this frame (its animation's statuses in the running map's anim table `table`):
/// attack kind `kind` from `from` along `heading` and `tilt`, then checked. `attacking` positive starts it when none is
/// under way; zero or less, or its animation not playing, ends it. 0 once Harry has been hit (his attack received
/// set), else -1; -1 when the frame takes no time or the game is not in play (combat.rs:249-307). Its hits make no
/// sound (a character's blow only hits Harry); a character's gun takes `start_attack_heard`.
#[allow(clippy::too_many_arguments)]
pub fn start_attack(w: &mut World, who: usize, table: usize, attacking: i32, kind: i32, from: [i32; 3], heading: i16, tilt: i16) -> i32 {
    start(w, None, Who::Character(who), Animation::Table(table), attacking, kind, from, heading, tilt)
}

/// `start_attack` for any character's attack, its hits heard (a gun's shots hit any character).
#[allow(clippy::too_many_arguments)]
pub fn start_attack_heard(
    w: &mut World, s: &mut Services<'_>, who: usize, table: usize, attacking: i32, kind: i32, from: [i32; 3], heading: i16, tilt: i16,
) -> i32 {
    start(w, Some(s), Who::Character(who), Animation::Table(table), attacking, kind, from, heading, tilt)
}

/// The plain check of the character at `who`'s attack (its animation read in the running map's anim table `table`), not
/// through the attack's start: the Air Screamer's, which the game checks so in every play state (air_screamer.rs:2475,
/// :2494); a frame that takes no time keeps its state. What it hit.
pub fn check_character_attack(w: &mut World, who: usize, table: usize) -> i32 {
    check_attack(w, None, Who::Character(who), Animation::Table(table))
}

/// Harry's attack this frame, played on his upper body: as `start_attack`. 6 less the lowest of places 0-5 it hit,
/// else -1 (no caller reads it); -1 when the frame takes no time or the game is not in play.
pub fn start_harry_attack(w: &mut World, s: &mut Services<'_>, attacking: i32, kind: i32, from: [i32; 3], heading: i16, tilt: i16) -> i32 {
    start(w, Some(s), Who::Harry, Animation::Harry, attacking, kind, from, heading, tilt)
}

#[allow(clippy::too_many_arguments)]
fn start(
    w: &mut World, s: Option<&mut Services<'_>>, who: Who, animation: Animation, attacking: i32, kind: i32, from: [i32; 3],
    heading: i16, tilt: i16,
) -> i32 {
    if w.clock.delta_time == 0 || w.states.play_state != PlayState::Gameplay {
        return -1;
    }
    let playing = anim_status(w, who) & 1 != 0;
    let a = attack_of_mut(w, who);
    let mut phase = a.phase;
    if attacking <= 0 {
        phase = NO_ATTACK;
        a.phase = NO_ATTACK;
    }
    a.kind = kind as u8;
    if !playing {
        a.phase = NO_ATTACK;
        a.clear_hits();
    } else if phase == NO_ATTACK && attacking > 0 {
        a.phase = STARTED;
        a.clear_hits();
    }
    a.shots_left = 100;
    a.heading = heading;
    a.tilt = tilt;
    a.position = from;
    let hits = check_attack(w, s, who, animation);
    if who != Who::Harry {
        return if w.harry.attack_received != -1 { 0 } else { -1 };
    }
    let places: Vec<usize> = w.combat.harry.struck.iter().filter_map(|&id| w.chars.list.iter().position(|c| c.id == id)).collect();
    match (0..6).find(|p| places.contains(p)) {
        Some(p) if hits != 0 => 6 - p as i32,
        _ => -1,
    }
}

/// The animation status and time of the body `who` attacks with (Harry's upper body).
fn anim_status(w: &World, who: Who) -> u8 {
    match who {
        Who::Harry => w.harry.upper.anim.status,
        Who::Character(i) => w.chars.list[i].anim.status,
    }
}

fn anim_time(w: &World, who: Who) -> i32 {
    match who {
        Who::Harry => w.harry.upper.anim.time,
        Who::Character(i) => w.chars.list[i].anim.time,
    }
}

/// The first keyframe of the animation `who` attacks with.
fn first_keyframe(w: &World, who: Who, animation: Animation) -> i32 {
    let status = anim_status(w, who);
    match animation {
        Animation::Table(table) => w.chars.map_anims[table][status as usize].start_keyframe as i32,
        Animation::Harry => crate::harry::anim_info(&w.harry, status).map_or(0, |i| i.start_keyframe as i32),
    }
}

/// The motor weapons' attacks, which hurt from their first keyframe while their engine runs (combat.rs:300-340).
const DRILL_ATTACKS: [i32; 3] = [attack::ROCK_DRILL, attack::ROCK_DRILL_HOLD, attack::ROCK_DRILL_MULTI_TAP];
const CHAINSAW_ATTACKS: [i32; 3] = [attack::CHAINSAW, attack::CHAINSAW_HOLD, attack::CHAINSAW_MULTI_TAP];

/// The keyframe (from the animation's first) attack `attack`'s window starts at: 0 for the motor weapons' while their
/// engine runs.
fn window_start(w: &World, attack: i32, kind: &AttackKind) -> i32 {
    if (DRILL_ATTACKS.contains(&attack) || CHAINSAW_ATTACKS.contains(&attack)) && w.combat.motor.running() {
        return 0;
    }
    kind.hit_start as i32
}

/// How many keyframes attack `attack`'s window lasts: fixed for the motor weapons' while their engine runs.
fn window_length(w: &World, attack: i32, kind: &AttackKind) -> i32 {
    if w.combat.motor.running() {
        match attack {
            attack::CHAINSAW | attack::CHAINSAW_MULTI_TAP => return 18,
            attack::CHAINSAW_HOLD => return 15,
            attack::ROCK_DRILL | attack::ROCK_DRILL_HOLD | attack::ROCK_DRILL_MULTI_TAP => return 13,
            _ => {}
        }
    }
    kind.hit_length as i32
}

/// Whether `time` (keyframes) is in attack kind `kind`'s window.
fn in_hit_window(kind: &AttackKind, time: i32) -> bool {
    let start = kind.hit_start as i32;
    time >= start && time < start + kind.hit_length as i32
}

/// The attack of `who` checked (its checked flag set): over the stretch of its window its animation went through
/// since the last check, a gun's shots due in it or a blow's sweep from last frame's direction to this frame's. With
/// no attack, or one over, its state is cleared. When the window is done (or a gun has fired all it may, or a blow
/// that ends on a hit hit), the attack is over and Harry's is counted in the statistics. Nothing is checked in a frame
/// that takes no time. What it hit, or 0 (combat.rs:350-433).
fn check_attack(w: &mut World, mut s: Option<&mut Services<'_>>, who: Who, animation: Animation) -> i32 {
    match who {
        Who::Harry => w.combat.harry_checked = true,
        Who::Character(i) => w.chars.list[i].flags |= ATTACK_CHECKED,
    }
    let a = attack_of_mut(w, who);
    let mut phase = a.phase;
    let attack = a.kind as i32;
    if phase == NO_ATTACK {
        clear_unstarted(a);
        return 0;
    }
    if phase == OVER {
        a.clear_hits();
        a.checked_until = 0;
        return 0;
    }
    let kind = w.data.tables3d.attack_kinds[attack as usize].clone();
    let mut time = anim_time(w, who).wrapping_sub(first_keyframe(w, who, animation) << 12);
    let first = window_start(w, attack, &kind);
    let length = window_length(w, attack, &kind);
    let delta_time = w.clock.delta_time;
    let a = attack_of_mut(w, who);
    let mut checked_to = a.checked_until;
    let window_end = first.wrapping_add(length) << 12;
    let window_start = first << 12;
    if time < checked_to {
        // The animation went back: the attack starts again.
        phase = STARTED;
        a.phase = STARTED;
    }
    if phase == STARTED {
        a.shots_fired = 0;
        phase = CHECKING;
    }
    if checked_to < window_start {
        checked_to = window_start;
        a.checked_until = checked_to;
    } else if window_end < checked_to {
        checked_to = window_end;
        a.checked_until = checked_to;
    }
    if time < window_start {
        return 0;
    }
    if delta_time != 0 {
        let mut over = false;
        if time >= window_end {
            time = window_end;
            over = true;
        }
        let (heading, tilt) = (a.heading as i32, a.tilt as i32);
        // How far Harry's target was when he fired, for the statistics.
        let mut range = -1;
        if kind.hurt_kind == SHOTS {
            let shot = shots::Shot { kind: &kind, phase, time, window_end, heading, tilt };
            range = shots::fire(w, s.as_deref_mut(), who, &shot, &mut checked_to, &mut over);
        } else {
            let step = Step { kind: &kind, length, time, heading, tilt };
            phase = sweep(w, s.as_deref_mut(), who, &step, phase, &mut checked_to, &mut over);
        }
        let a = attack_of_mut(w, who);
        if over {
            a.phase = OVER;
            if who == Who::Harry {
                let hits = a.hits;
                shots::count_harry_attack(w, hits, attack, range);
            }
        } else {
            a.phase = phase;
            a.checked_until = checked_to;
        }
    }
    attack_of(w, who).hits
}

/// What a sweep is checked with: the attack kind, its window's length (keyframes), the time reached, this frame's
/// heading and tilt.
struct Step<'a> {
    kind: &'a AttackKind,
    length: i32,
    time: i32,
    heading: i32,
    tilt: i32,
}

/// The blow swept from last frame's direction and place to this frame's in four steps, its reach aimed at each and
/// tested, with the strength of the step (the share of the window it covers for a lasting blow, else 1.0), until one
/// hits if a hit ends the blow (`over` then set). Its first check starts the sweep where it is now. `checked_to` moves
/// on to the time reached. The phase: sweeping from the first check on (combat.rs:561-624).
fn sweep(
    w: &mut World, mut s: Option<&mut Services<'_>>, who: Who, step: &Step<'_>, mut phase: i16, checked_to: &mut i32,
    over: &mut bool,
) -> i16 {
    let data = w.data.clone();
    let length = if step.length <= 0 { 1 } else { step.length };
    let (hit_ends, strength) = if step.kind.hurt_kind == LASTING_BLOW {
        (false, if *checked_to < step.time { step.time.wrapping_sub(*checked_to) / (length * 4) } else { 0 })
    } else {
        (true, 0x1000)
    };
    if phase == CHECKING {
        start_sweep(w, who);
        phase = SWEEPING;
    }
    let a = attack_of(w, who);
    let (last_tilt, last_heading) = (a.last_tilt as i32, a.last_heading as i32);
    let [last_x, last_y, last_z] = a.reach_from[2];
    let [from_x, from_y, from_z] = a.position;
    let (sin, cos) = (|x: i32| maths::sin(&data, x), |x: i32| maths::cos(&data, x));
    // The directions, last frame's and now: x and z across, y down.
    let last_dir_y = cos(last_tilt);
    let last_across = sin(last_tilt);
    let last_dir_x = last_across.wrapping_mul(sin(last_heading)) >> 12;
    let last_dir_z = last_across.wrapping_mul(cos(last_heading)) >> 12;
    let dir_y = cos(step.tilt);
    let across = sin(step.tilt);
    let dir_x = across.wrapping_mul(sin(step.heading)) >> 12;
    let dir_z = across.wrapping_mul(cos(step.heading)) >> 12;
    // Step k (4 now, down to 1) is k quarters of the way from last frame's.
    let blend = |now: i32, last: i32, k: i32| now.wrapping_mul(k).wrapping_add(last.wrapping_mul(4 - k)) / 4;
    let mut angles = [[0i32; 2]; 4];
    let mut points = [[0i32; 3]; 4];
    for k in (1..=4).rev() {
        let x = blend(dir_x, last_dir_x, k);
        let y = blend(dir_y, last_dir_y, k);
        let z = blend(dir_z, last_dir_z, k);
        let step_heading = maths::atan2(x, z);
        let n = (k - 1) as usize;
        let flat = maths::sqrt(x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z)) as u32) as i32;
        angles[n] = [step_heading as i16 as i32, maths::atan2(flat, y) as i16 as i32];
        points[n] = [blend(from_x, last_x, k), blend(from_y, last_y, k), blend(from_z, last_z, k)];
    }
    let a = attack_of_mut(w, who);
    a.last_heading = a.heading;
    a.last_tilt = a.tilt;
    for n in 0..4 {
        attack_of_mut(w, who).position = points[n];
        aim_reach(w, who, angles[n][0], angles[n][1]);
        if fire_along(w, s.as_deref_mut(), who, angles[n][0], step.kind, strength) != 0 && hit_ends {
            *over = true;
            break;
        }
    }
    *checked_to = step.time;
    let from = [from_x, from_y, from_z];
    let a = attack_of_mut(w, who);
    a.position = from;
    a.reach_from[2] = from;
    phase
}

/// A blow's sweep started where it is now: last frame's heading and tilt this frame's, its reach aimed along them, and
/// where it came from where it comes from (combat.rs:649-655).
fn start_sweep(w: &mut World, who: Who) {
    let a = attack_of_mut(w, who);
    let (heading, tilt) = (a.heading, a.tilt);
    a.last_heading = heading;
    a.last_tilt = tilt;
    aim_reach(w, who, heading as i32, tilt as i32);
    let a = attack_of_mut(w, who);
    a.reach_from[2] = a.position;
}

/// The reach aimed along `heading` and `tilt`: where it starts (the attack's place plus its kind's near reach along
/// that direction) and how far it goes (out to its reach); the step before kept (combat.rs:662-684).
fn aim_reach(w: &mut World, who: Who, heading: i32, tilt: i32) {
    let data = w.data.clone();
    let a = attack_of_mut(w, who);
    a.reach[1] = a.reach[0];
    a.reach_from[1] = a.reach_from[0];
    let kind = &data.tables3d.attack_kinds[a.kind as usize];
    let far = kind.reach as i32;
    let near = kind.near_reach as i32;
    let [x, y, z] = a.position;
    let down = maths::cos(&data, tilt);
    let across = maths::sin(&data, tilt);
    let dir_x = across.wrapping_mul(maths::sin(&data, heading)) >> 12;
    let dir_z = across.wrapping_mul(maths::cos(&data, heading)) >> 12;
    a.reach_from[0] = [
        x.wrapping_add(near.wrapping_mul(dir_x) >> 12),
        y.wrapping_add(near.wrapping_mul(down) >> 12),
        z.wrapping_add(near.wrapping_mul(dir_z) >> 12),
    ];
    let length = far - near;
    a.reach[0] = [length.wrapping_mul(dir_x) >> 12, length.wrapping_mul(down) >> 12, length.wrapping_mul(dir_z) >> 12];
}

/// `a` * `b` >> 12 on the full product, its low word.
pub(crate) fn mul(a: i32, b: i32) -> i32 {
    ((a as i64).wrapping_mul(b as i64) >> 12) as i32
}

/// The same with `a` taken unsigned.
pub(crate) fn mul_unsigned(a: u32, b: i32) -> u32 {
    ((a as i64).wrapping_mul(b as i64) >> 12) as i32 as u32
}

/// `x / 4` toward zero.
fn rounded_quarter(x: i32) -> i32 {
    (if x < 0 { x + 3 } else { x }) >> 2
}

/// x * x + y * y + z * z, each square 4.12.
pub(crate) fn length_sq(x: i32, y: i32, z: i32) -> i32 {
    let square = |v: i32| ((v as i64 * v as i64) >> 12) as i32;
    square(x).wrapping_add(square(y)).wrapping_add(square(z))
}

/// The root of a 4.12 value, 4.12, as the game's root table gives it.
pub(crate) fn root(x: i32) -> i32 {
    maths::sqrt12(x as u32) as i32
}

/// A target as a hit test sees it: who, its place, its collision shape's box offset, top, height and outer radius.
struct Target {
    who: Who,
    position: [i32; 3],
    box_x: i32,
    box_z: i32,
    top: i32,
    height: i32,
    radius: i32,
}

/// The targets `who`'s attack tests, in order, each with its hit bit: Harry's tests every character in the list's
/// order (a place's bit; the top bit past 30), a character's tests Harry (every bit). Those that cannot be hit are
/// left out: the attacker itself, a place with no character, one dead or with no collision.
fn targets(w: &World, who: Who) -> Vec<(Target, i32)> {
    let of = |who: Who, position: [i32; 3], shape: &crate::physics::Shape| Target {
        who,
        position,
        box_x: shape.box_x as i32,
        box_z: shape.box_z as i32,
        top: shape.top as i32,
        height: shape.height as i32,
        radius: shape.outer_radius as i32,
    };
    match who {
        Who::Harry => w
            .chars
            .list
            .iter()
            .enumerate()
            .filter(|(_, c)| c.kind != chars::NONE && c.health >= 0 && c.shape.state != 0)
            .map(|(i, c)| (of(Who::Character(i), c.position, &c.shape), place_bit(i)))
            .collect(),
        Who::Character(_) => {
            let h = &w.harry;
            if h.health < 0 || h.shape.state == 0 {
                return Vec::new();
            }
            vec![(of(Who::Harry, h.position, &h.shape), -1)]
        }
    }
}

/// A character place's hit bit: its own for places 0-30, the top bit past them.
fn place_bit(place: usize) -> i32 {
    if place < 31 { 1 << place } else { i32::MIN }
}

/// The attack of `who` along `angle` tested on its targets (`targets`), while the game is not over and Harry lives:
/// each within 3 metres, with no wall from the attacker's top to its near side, and its cylinder touching the reach's
/// box turned along `angle` (widened to the kind's least size on each axis) is hit (`apply_hit`, with `scale`) at the
/// point of its body nearest a point three quarters along the reach. The hit targets' bits (Harry's: every bit), also
/// added to the attack's hits (combat.rs:1185-1396).
fn fire_along(w: &mut World, mut s: Option<&mut Services<'_>>, who: Who, angle: i32, kind: &AttackKind, scale: i32) -> i32 {
    let data = w.data.clone();
    let a = attack_of(w, who);
    let [origin_x, origin_y, origin_z] = a.reach_from[0];
    let sin_angle = maths::sin(&data, angle);
    let cos_angle = maths::cos(&data, angle);
    // The reach, turned along the angle on the ground, and the box it spans from the origin.
    let [reach_x, reach_y, reach_z] = a.reach[0];
    let turned_x = mul(reach_x, cos_angle).wrapping_sub(mul(reach_z, sin_angle));
    let turned_z = mul(reach_x, sin_angle).wrapping_add(mul(reach_z, cos_angle));
    let (mut min_x, mut max_x) = (turned_x.min(0), turned_x.max(0));
    let (mut min_y, mut max_y) = (reach_y.min(0), reach_y.max(0));
    let (mut min_z, mut max_z) = (turned_z.min(0), turned_z.max(0));
    let [size_x, size_y, size_z] = kind.least_size.map(i32::from);
    if max_x.wrapping_sub(min_x) < size_x {
        max_x = max_x.wrapping_add(size_x >> 1);
        min_x = min_x.wrapping_sub(size_x >> 1);
    }
    if max_y.wrapping_sub(min_y) < size_y {
        max_y = max_y.wrapping_add(size_y >> 1);
        min_y = min_y.wrapping_sub(size_y >> 1);
    }
    if max_z.wrapping_sub(min_z) < size_z {
        max_z = max_z.wrapping_add(size_z >> 1);
        min_z = min_z.wrapping_sub(size_z >> 1);
    }
    // The aim: three quarters along the reach (unturned) from the origin.
    let aim = |r: i32, o: i32| r.wrapping_sub(rounded_quarter(r)).wrapping_add(o);
    let (aim_x, aim_y, aim_z) = (aim(reach_x, origin_x), aim(reach_y, origin_y), aim(reach_z, origin_z));
    let at = position_of(w, who);
    let top = match who {
        Who::Harry => w.harry.shape.top,
        Who::Character(i) => w.chars.list[i].shape.top,
    };
    let sight_from = [at[0], at[1].wrapping_add(top as i32), at[2]];
    let mut hits = 0;
    for (t, bit) in targets(w, who) {
        if w.states.play_state == PlayState::GameOver || w.harry.health <= 0 {
            continue;
        }
        let centre_x = t.position[0].wrapping_add(t.box_x);
        let centre_z = t.position[2].wrapping_add(t.box_z);
        let foot_y = t.position[1];
        if maths::distance_xz(at, [centre_x, foot_y, centre_z]) > NEAR {
            continue;
        }
        // Its near side, its outer radius from its centre toward the line's start.
        let (top, height, radius) = (t.top, t.height, t.radius);
        let heading = maths::atan2(centre_x.wrapping_sub(sight_from[0]), centre_z.wrapping_sub(sight_from[2]));
        let near_x = centre_x.wrapping_sub(mul(radius, maths::sin(&data, heading)));
        let near_z = centre_z.wrapping_sub(mul(radius, maths::cos(&data, heading)));
        let sight_to = [near_x, foot_y.wrapping_add(top), near_z];
        if with_space(w, |physics, space, _| physics.trace_to(space, sight_from, sight_to).hit) {
            continue;
        }
        // Its centre from the origin, turned along the angle; in the reach's height, and its cylinder touching the
        // reach's box.
        let dx = centre_x.wrapping_sub(origin_x);
        let dz = centre_z.wrapping_sub(origin_z);
        let dy = foot_y.wrapping_sub(origin_y);
        let along = mul(dx, cos_angle).wrapping_sub(mul(dz, sin_angle));
        let across = mul(dx, sin_angle).wrapping_add(mul(dz, cos_angle));
        if dy < min_y.wrapping_sub(height) || max_y.wrapping_sub(top) < dy {
            continue;
        }
        let gap = |v: i32, min: i32, max: i32| {
            if v < min {
                min.wrapping_sub(v)
            } else if max < v {
                v.wrapping_sub(max)
            } else {
                0
            }
        };
        let (gap_x, gap_z) = (gap(along, min_x, max_x), gap(across, min_z, max_z));
        let outside = gap_x | gap_z != 0
            && if gap_x == 0 {
                radius < gap_z
            } else if gap_z == 0 {
                radius < gap_x
            } else {
                mul(radius, radius) < mul(gap_x, gap_x).wrapping_add(mul(gap_z, gap_z))
            };
        if outside {
            continue;
        }
        // From its middle toward the aim, kept within its cylinder and its height (two tries).
        let middle = (top + height) / 2;
        let mut to_x = aim_x.wrapping_sub(centre_x);
        let mut to_z = aim_z.wrapping_sub(centre_z);
        let mut to_y = aim_y.wrapping_sub(foot_y.wrapping_add(middle));
        let mut flat = root(length_sq(to_x, 0, to_z));
        let half_height = ((height - top) / 2).max(0);
        let mut tries = 2;
        while (half_height < to_y || to_y < -half_height || radius < flat) && tries > 0 {
            if radius < flat {
                // flat > radius >= 0 here, so never zero.
                let f = (radius << 12) / flat;
                flat = radius;
                to_x = mul(f, to_x);
                to_y = mul(f, to_y);
                to_z = mul(f, to_z);
            } else if half_height < to_y {
                // to_y > half_height >= 0 here, so never zero.
                let f = (half_height << 12) / to_y;
                to_y = half_height;
                flat = mul(f, flat);
                to_x = mul(f, to_x);
                to_z = mul(f, to_z);
            } else if to_y < -half_height {
                // to_y < -half_height <= 0 here, so never zero.
                let f = ((-half_height) << 12) / to_y;
                to_y = -half_height;
                flat = mul(f, flat);
                to_x = mul(f, to_x);
                to_z = mul(f, to_z);
            }
            tries -= 1;
        }
        let point = [centre_x.wrapping_add(to_x), foot_y.wrapping_add(middle).wrapping_add(to_y), centre_z.wrapping_add(to_z)];
        if apply_hit(w, s.as_deref_mut(), who, t.who, point, scale) != 0 {
            hits |= bit;
        }
    }
    attack_of_mut(w, who).hits |= hits;
    hits
}

/// The attack of `attacker` hits `target` at `at` (`scale`, 4.12, scales a lasting blow). The attack kind's damage
/// times a random 0.875..1.125 (4 times as much on a character not reeling, the motor weapons' only in their hit window
/// and 200 more while the motor runs, the Hyper Blaster's by its colour, a kick or stomp on a fallen character 1000)
/// goes to the target's damage, its push along the attack (a gun's: its ray's direction; the shotgun's none on a
/// character already hit) to the target's push. A character first hit by this attack shakes the controller (by how the
/// blow hurts) and sounds (the padlock its own sound); one hit again only keeps the motor's cutting sound going. The
/// target's attack received is the attack, Harry's attacker the attacker's place; its blood spills in its kind's
/// colour (Harry's while he lives). The target's bit (Harry's: every bit) (combat.rs:1007-1174).
pub fn apply_hit(w: &mut World, mut s: Option<&mut Services<'_>>, attacker: Who, target: Who, at: [i32; 3], scale: i32) -> i32 {
    let a = attack_of(w, attacker).clone();
    let attack = a.kind as i32;
    let kind = w.data.tables3d.attack_kinds[attack as usize].clone();
    let state = kind.hurt_kind;
    let hit_before = a.hits;
    let motor_running = w.combat.motor.running();
    let motor_attack = matches!(attack, attack::CHAINSAW | attack::CHAINSAW_HOLD | attack::CHAINSAW_MULTI_TAP | attack::ROCK_DRILL);

    let (bit, hit_again) = match target {
        Who::Harry => {
            if let Who::Character(i) = attacker {
                w.harry.attacker = i as i32;
            }
            (-1, false)
        }
        Who::Character(i) => {
            let id = w.chars.list[i].id;
            let again = a.struck.contains(&id);
            if again {
                if motor_attack && motor_running {
                    weapons::set_cut_sound(w, s.as_deref_mut(), 128);
                }
            } else {
                match state {
                    HEAVY_BLOW => crate::input::start_pattern(w, HEAVY_SHAKE),
                    LASTING_BLOW => crate::input::start_pattern(w, LASTING_SHAKE),
                    _ => {}
                }
                if w.chars.list[i].kind == kind::PADLOCK {
                    weapons::play(w, s.as_deref_mut(), weapons::PADLOCK_HIT_SOUND, at, 128);
                } else {
                    weapons::play_hit_sound(w, s.as_deref_mut(), at, attack);
                }
            }
            (place_bit(i), again)
        }
    };

    // Unsigned from here: the products below take it zero-extended.
    let mut damage = ((kind.damage as i32) << 12) as u32;
    match attack {
        attack::ROCK_DRILL
        | attack::CHAINSAW
        | attack::ROCK_DRILL_HOLD
        | attack::CHAINSAW_HOLD
        | attack::ROCK_DRILL_MULTI_TAP
        | attack::CHAINSAW_MULTI_TAP => {
            if !in_hit_window(&kind, a.checked_until) {
                damage = 0;
            }
            if motor_running {
                damage = damage.wrapping_add((200 * ONE) as u32);
            }
        }
        attack::HYPER_BLASTER => match crate::items::inventory::hyper_blaster_colour(&w.save) {
            1 => damage = damage.wrapping_add(damage.wrapping_mul(2)),
            2 => {
                damage = damage.wrapping_add(w.random.next_fraction().wrapping_mul(50) as u32);
                damage = damage.wrapping_mul(5);
            }
            _ => {}
        },
        attack::KICK | attack::STOMP => {
            if let Who::Character(i) = target
                && w.chars.list[i].flags & FALLEN != 0
            {
                damage = (1000 * ONE) as u32;
            }
        }
        _ => {}
    }

    // The push's strength; the roll: 4.5 - 0..1, over 4.
    let mut push = kind.push as u32;
    let roll = 18432 - w.random.next_fraction();
    let mut damage = mul_unsigned(damage, rounded_quarter(roll));

    let (mut x, mut y, mut z);
    match attack {
        attack::HANDGUN | attack::HUNTING_RIFLE | attack::SHOTGUN | attack::HYPER_BLASTER => {
            [x, y, z] = a.reach[1];
            if attack == attack::SHOTGUN {
                if hit_again {
                    push = 0;
                }
                (x, y, z) = (0, 0, 0);
            }
        }
        _ => {
            if let Who::Character(i) = target
                && w.chars.list[i].flags & REELING == 0
            {
                damage = damage.wrapping_mul(4);
            }
            if state == LASTING_BLOW {
                damage = mul_unsigned(damage, scale);
                push = mul_unsigned(push, scale);
            }
            if attack == attack::KICK || attack == attack::STOMP {
                // The reach's own direction on the ground.
                (x, y, z) = (a.reach[0][0], 0, a.reach[0][2]);
            } else {
                // Along the attack's track: from its third point to its first (each a start plus a reach).
                let start: [i32; 3] = std::array::from_fn(|i| a.reach[2][i].wrapping_add(a.reach_from[2][i]));
                let end: [i32; 3] = std::array::from_fn(|i| a.reach[0][i].wrapping_add(a.reach_from[0][i]));
                [x, y, z] = std::array::from_fn(|i| end[i].wrapping_sub(start[i]));
            }
            // To length 1.0 unless it is shorter than 1/64.
            let mut length = root(length_sq(x, y, z));
            if length >= 64 {
                if length >= 4096 * ONE {
                    (length, x, y, z) = (length / ONE, x / ONE, y / ONE, z / ONE);
                }
                // length is 64 or more, and still above 0 after the scale-down, so never zero.
                let inverse = 4096 * ONE / length;
                (x, y, z) = (mul(x, inverse), mul(y, inverse), mul(z, inverse));
            }
        }
    }

    let pushed = [mul_unsigned(push, x) as i32, mul_unsigned(push, y) as i32, mul_unsigned(push, z) as i32];
    let (target_kind, target_health, target_flags) = match target {
        Who::Harry => {
            let h = &mut w.harry;
            if damage != 0 {
                h.damage = h.damage.wrapping_add(damage as i32);
            }
            if push != 0 {
                h.hit_push = std::array::from_fn(|i| h.hit_push[i].wrapping_add(pushed[i]));
            }
            h.attack_received = attack as i8 as i32;
            (chars::HARRY, h.health, 0)
        }
        Who::Character(i) => {
            let c = &mut w.chars.list[i];
            if damage != 0 {
                c.damage = c.damage.wrapping_add(damage as i32);
            }
            if push != 0 {
                c.push = std::array::from_fn(|i| c.push[i].wrapping_add(pushed[i]));
            }
            c.attack_received = attack as i8 as i32;
            (c.kind, c.health, c.flags)
        }
    };
    let id = match target {
        Who::Character(i) => Some(w.chars.list[i].id),
        Who::Harry => None,
    };
    let a = attack_of_mut(w, attacker);
    a.hits = hit_before | bit;
    if let Some(id) = id
        && !a.struck.contains(&id)
    {
        a.struck.push(id);
    }

    if damage | push != 0 {
        let mut amount = kind.sound_group as i32;
        if amount > 0 && amount < 8 {
            let colour = match target_kind {
                kind::HARRY if target_health >= 0 => 1,
                kind::HARRY | kind::PADLOCK => -1,
                kind::AIR_SCREAMER | kind::NIGHT_FLUTTER => 2,
                kind::STALKER => 4,
                kind::LARVAL_STALKER | kind::GREY_CHILD | kind::MUMBLER => 3,
                kind::CREEPER => 5,
                kind::GROANER | kind::WORMHEAD => 6,
                kind::SPLIT_HEAD => 7,
                kind::HANGED_SCRATCHER => 8,
                kind::FLOATSTINGER | kind::TWINFEELER => 10,
                kind::ROMPER => 9,
                kind::PUPPET_NURSE | kind::PUPPET_DOCTOR => 11,
                kind::BLOODSUCKER => {
                    amount = 1;
                    12
                }
                kind::INCUBUS | kind::UNKNOWN_23 | kind::INCUBATOR => {
                    if target_flags & REELING == 0 {
                        amount = if attack == attack::SHOTGUN { 4 } else { 7 };
                    }
                    16
                }
                _ => 16,
            };
            if colour >= 0 {
                blood::spill(w, target, at, amount, colour);
            }
        }
    }
    bit
}

/// The most enemies a kill count holds (the save's 12-bit counts).
const MOST_KILLS: u16 = 4000;

/// The character at `who` about to die (out of health, damaged and not dead yet) counted in the statistics as killed
/// by shooting (its last hit a gun's shots) or by fighting, up to 4000 each (common.rs:452-466, results.rs:88-112).
/// Called before it is marked dead. A character no attack hit (attack received -1) counts in neither: the original
/// read the entry before the attack kinds' table there (a bug, fixed).
pub fn count_kill(w: &mut World, who: usize) {
    let c = &w.chars.list[who];
    let dying = c.health <= 0 && c.flags & (chars::DAMAGED | chars::DEAD) == chars::DAMAGED;
    let attack = c.attack_received;
    if !dying || !(0..39).contains(&attack) {
        return;
    }
    let shot = w.data.tables3d.attack_kinds.get(attack as usize).is_some_and(|k| k.hurt_kind == SHOTS);
    let stats = &mut w.save.stats;
    let count = if shot { &mut stats.shot_kills } else { &mut stats.fight_kills };
    *count = ((*count).min(MOST_KILLS) + 1).min(MOST_KILLS);
}

/// Combat's values on the named line, by name: Harry's held weapon's info (its sounds and animations) and the weapon
/// loaded, his attack as a character's is named (`combat.harry.attack`: phase, kind, hits, shots left and fired,
/// heading, tilt, last heading and tilt, checked to, position, the reach's starts and lengths), the ids it hit, whether
/// it was checked this frame, and the motor weapons' sounds (map, volume, variant, flags, the cutting, motor and
/// drilling levels). His weapon attack is `items.weapon`'s, his aim time `harry.aim`'s.
pub fn named(w: &World) -> Vec<(String, engine::named::Value)> {
    use engine::named::Value;
    let int = |n: i64| Value::Int(n);
    let ints = |xs: &[i64]| Value::List(xs.iter().map(|&n| Value::Int(n)).collect());
    let c = &w.combat;
    let i = &c.held.info;
    let info = [i.attack_sound, i.reload_sound, i.empty_sound].map(|x| x as i64);
    let mut info = info.to_vec();
    info.extend([i.anim_stop_aiming, i.anim_attack, i.anim_attack_hold, i.reload_keyframe, i.entries].map(|x| x as i64));
    let a = &c.harry;
    let mut attack = [a.phase as i64, a.kind as i64, a.hits as i64, a.shots_left as i64, a.shots_fired as i64].to_vec();
    attack.extend([a.heading, a.tilt, a.last_heading, a.last_tilt].map(|x| x as i64));
    attack.push(a.checked_until as i64);
    attack.extend(a.position.map(|x| x as i64));
    attack.extend(a.reach_from.iter().chain(&a.reach).flatten().map(|&x| x as i64));
    let m = &c.motor;
    vec![
        ("combat.held.info".into(), ints(&info)),
        ("combat.held.loaded".into(), int(c.held.loaded.map_or(-1, |w| w.id() as i64))),
        ("combat.harry.attack".into(), ints(&attack)),
        ("combat.harry.struck".into(), ints(&a.struck.iter().map(|&id| id as i64).collect::<Vec<_>>())),
        ("combat.harry.checked".into(), int(c.harry_checked as i64)),
        (
            "combat.motor".into(),
            ints(&[m.map as i64, m.volume as i64, m.variant as i64, m.flags as i64, m.cut_level as i64, m.level as i64, m.drill_level as i64]),
        ),
    ]
}

/// Whether the room is dark (the environment's preset).
fn dark(w: &World) -> bool {
    w.environment.current.preset.flags & DARK != 0
}

#[cfg(test)]
mod tests;
