// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Air Screamer (and the Night Flutter, which runs the same code): the winged beast that crashes through the café's
//! window and, later, stalks Old Silent Hill's streets, swooping, biting and scratching (decision P11a). The game
//! compiles its code into every place that has one (map0_s01, map2_s00, map2_s02, map4_s02, map5_s01, map6_s00); each
//! copy reads the same tables, and the café's copy differs: its spawn is the cutscene's, a hit only stuns or kills it
//! once its health is gone, and of its control states only the start (0), the cutscene's wait (1), dying (2) and the
//! café's fight (46 to 51) do anything (3 to 45 are empty there). The five other copies are one, instruction for
//! instruction on the disc: states 3 to 45 (`on_foot`, `hover`, `glide`) run in every place but the café, and 46 to 51
//! only in the café. What a copy holds of its own is its tables (the running place's converted `AirScreamerTables`).
//!
//! Each frame (`update`): the shared work area's flags cleared; the ground height under it taken; set up when new; the
//! sounds its flags ask for played; its state flags read from its keyframe and the ground; Harry sensed and its control
//! state run (`cafe`); its move and push made and its model placed (`flight`); its animation played and its head turned,
//! its bite or scratch aimed at Harry, its collision shape fitted to its body (`body`).
//!
//! It flies by six movement channels (`Channel`): its speed forward, its climb (its fall speed), its pitch, turn and roll
//! and its head's turn, each speed going toward a target at a rate and braking within a distance. The control states aim
//! them (from the moves in its tables) at its target, through a waypoint on the way (`route`); each frame the move turns
//! them into speeds and moves it against the map. What it senses of Harry is `senses`.
//!
//! Each Air Screamer's own values are its `AirScreamer` (its character's kind state); its attack is combat's. What the
//! game keeps once for every Air Screamer of the place (its one work area: the channels, the move's kept velocities, the
//! points placed on the bones, what was sensed this frame) is the `Work` (`Chars`' field `air_screamers`), cleared as the
//! place's file is read. Its tables are the running place's converted `AirScreamerTables`; its anim table is the place's
//! table named `air_screamer`, its variable entries timed by its two speed functions (`body::blend_speed`,
//! `body::anim_speed`).
//!
//! Facts: the translation's actor/enemy/air_screamer.rs (Version 2: :576-2667 the frame, :3798-4033 the shared state
//! helpers and states 1 and 2, :1127-1245 the start and the cutscene's helpers, :2669-3790 the other copies' helpers,
//! :4029-7077 their states, :7092-7267 the café's states); the
//! café's own machine code on the player's disc (map0_s01), read for states 0, 1, 2 and 46 to 51, the damage and the
//! cutscene's helpers, and map2_s00's for states 42, 43 and 45: every one as Version 2 has it (the P11a report).
//!
//! Fixed numbers, who decided them (the game's own, all): the six channels; the café's states' thresholds and timers;
//! every distance, angle and rate below, each where it is used. No console limit is kept here: the work area is shared
//! because the game's code keeps one for the kind, not because of memory.

mod appear;
mod body;
mod cafe;
mod flight;
mod glide;
mod ground;
mod hover;
mod moves;
mod on_foot;
mod route;
mod senses;
mod steps;
mod targets;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use engine::Services;
use engine::named::Value;

use super::enemy::{deg, q12};
use super::{Character, KindState, with_space};
use crate::records::maps::AirScreamerTables;
use crate::sound::requests;
use crate::{GameData, World};

pub use body::anim_duration;
pub use cafe::{glide_now, hover_now, next_cutscene_step};

/// An Air Screamer's own values: its variant (`LARGE`: the large one), its two choices of drawing reach (`choice`, then
/// `intent`, which the states also read as what it means to do next), the push it carries (speed 4096ths of a metre a
/// second, pitch, heading), where it is going (`target`), where its head aims (`head_target`), the point it flies to on
/// its way (`waypoint`), its flags (bits below), its timer (4096ths of a second, counted down to 0), the ground height
/// under it, its turning speeds (x, y, z: 4096 a turn a second) and its head's turn from its heading and that turn's
/// speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AirScreamer {
    pub variant: u8,
    pub choice: u8,
    pub intent: u8,
    pub push_speed: i32,
    pub push_pitch: i16,
    pub push_heading: i16,
    pub target: [i32; 3],
    pub head_target: [i32; 3],
    pub waypoint: [i32; 3],
    pub flags: u32,
    pub timer: u32,
    pub ground_height: i32,
    pub turn_speed: [i16; 3],
    pub head_turn: i16,
    pub head_turn_speed: i16,
}

/// Its values before its kind's code first keeps one: all cleared.
const CLEARED: AirScreamer = AirScreamer {
    variant: 0,
    choice: 0,
    intent: 0,
    push_speed: 0,
    push_pitch: 0,
    push_heading: 0,
    target: [0; 3],
    head_target: [0; 3],
    waypoint: [0; 3],
    flags: 0,
    timer: 0,
    ground_height: 0,
    turn_speed: [0; 3],
    head_turn: 0,
    head_turn_speed: 0,
};

impl Character {
    /// Its Air Screamer's values (all cleared while it has none yet).
    pub(crate) fn air(&self) -> &AirScreamer {
        match &self.kind_state {
            KindState::AirScreamer(a) => a,
            _ => &CLEARED,
        }
    }

    /// Its Air Screamer's values to change (made, all cleared, when it has none yet).
    pub(crate) fn air_mut(&mut self) -> &mut AirScreamer {
        if !matches!(self.kind_state, KindState::AirScreamer(_)) {
            self.kind_state = KindState::AirScreamer(CLEARED);
        }
        match &mut self.kind_state {
            KindState::AirScreamer(a) => a,
            _ => unreachable!("made an Air Screamer's just above"),
        }
    }
}

/// One of its six movement channels: each move its speed goes toward `target` by `rate` a second; with `brake` set, no
/// faster than lets it stop within `distance` (the forward and climb channels clear `brake` each move).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Channel {
    pub brake: i32,
    pub rate: i32,
    pub target: i32,
    pub distance: i32,
}

/// The movement channels: its speed forward, its climb (its fall speed), its pitch, turn and roll speeds and its head's
/// turn speed.
pub const FORWARD: usize = 0;
pub const CLIMB: usize = 1;
pub const PITCH: usize = 2;
pub const TURN: usize = 3;
pub const ROLL: usize = 4;
pub const HEAD: usize = 5;

/// What the game keeps once for every Air Screamer of the place: its flags (`NO_POSTURE`, `HELD_IN_PLACE`,
/// `WAY_BLOCKED`; the low bits cleared each move), the six channels, the ground under it after its move, the velocity
/// its move kept and its push's (4096ths of a metre a second), how its move and its push bounced off, the points placed
/// on its bones (4096ths of a metre, world places), and what it sensed of Harry this frame (`senses`' bits), how far
/// he is, the angles to him (heading low, elevation high), how strongly he draws it and his noise's reach.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub flags: i32,
    pub channels: [Channel; 6],
    pub ground_below: i32,
    pub velocity: [i32; 3],
    pub push_velocity: [i32; 3],
    pub bounce: [i32; 3],
    pub push_bounce: [i32; 3],
    pub points: Vec<[i32; 3]>,
    pub sensed: u32,
    pub harry_distance: i32,
    pub harry_angles: i32,
    pub harry_draw: i32,
    pub harry_noise: i32,
}

/// The work area's flags: no posture (it has no shape and does not move: the cutscene's wait), held in place this frame
/// (an edge slide moved it), the way to its target blocked.
const NO_POSTURE: i32 = i32::MIN;
const HELD_IN_PLACE: i32 = 1 << 29;
const WAY_BLOCKED: i32 = 1 << 27;

/// The large variant: four times the health at spawn (not in the café), drawn and shaped an eighth larger, hit
/// differently.
pub const LARGE: u8 = 3;

/// Its flags. Bits 0 to 10 each ask for one of its eleven sounds this frame: 0 its bite hit, 1 its scratch hit, 2 as it
/// bites while feeding, 3 a cry of pain, 4 as it goes for Harry, 5 as it strikes, 6 its death cry (which also stops its
/// wings, sound 2); `play_sounds` plays them and `update_flags` clears 0 to 6. 12: drawn and shaped an eighth smaller.
/// 16: its sound off. 13, 17 to 28: what the keyframe and the ground say (`update_flags`): 17 to 20 pick its posture,
/// 28 silences sounds 2 to 6. 29: in posture 3, nearly still on the ground plane; 30: its last move met the ground; 31:
/// a wall stopped it.
pub const BITE_HIT: u32 = 1 << 0;
pub const SCRATCH_HIT: u32 = 1 << 1;
pub const CRY: u32 = 1 << 3;
pub const ATTACK_CRY: u32 = 1 << 4;
pub const STRIKE_SOUND: u32 = 1 << 5;
pub const DEATH_CRY: u32 = 1 << 6;
pub const SMALL: u32 = 1 << 12;
const ON_GROUND: u32 = 1 << 13;
pub const MUTE: u32 = 1 << 16;
const POSTURE_4: u32 = 1 << 17;
const POSTURE_1: u32 = 1 << 18;
const POSTURE_2: u32 = 1 << 19;
const POSTURE_3: u32 = 1 << 20;
const SILENT: u32 = 1 << 28;
pub const ALMOST_STILL: u32 = 1 << 29;
pub const MET_GROUND: u32 = 1 << 30;
pub const STOPPED: u32 = 1 << 31;

/// Sounds 2 to 6, and 2 to 5.
const SOUNDS_2_TO_6: u32 = 0x7C;
const SOUNDS_2_TO_5: u32 = 0x3C;

/// The Night Flutter's kind (the Air Screamer's is 2).
const NIGHT_FLUTTER: i32 = 3;

/// The café, the first map (the save's map number).
const CAFE_MAP: i32 = 1;

/// Its animations, by number (an anim status is the number times 2, plus 1 while it plays).
pub mod anims {
    pub const STAND_BITE: i32 = 1;
    pub const HOVER_BITE: i32 = 2;
    pub const GLIDE_SCRATCH: i32 = 3;
    pub const STAND_TO_STUN: i32 = 4;
    pub const DEATH: i32 = 5;
    pub const STAND_RECOIL: i32 = 6;
    pub const HOVER_RECOIL: i32 = 7;
    pub const GLIDE_RECOIL: i32 = 8;
    pub const HOVER_INJURED_BITE: i32 = 9;
    pub const HOVER_TO_STUN: i32 = 10;
    pub const GLIDE_TO_STUN: i32 = 11;
    pub const DEATH_THROES: i32 = 12;
    pub const STAND_BITE_START: i32 = 13;
    pub const STAND_BITE_END: i32 = 14;
    pub const GLIDE_TO_HOVER: i32 = 15;
    pub const GLIDE_TO_WALK: i32 = 16;
    pub const GLIDE: i32 = 17;
    pub const HOVER_TO_GLIDE: i32 = 18;
    pub const HOVER: i32 = 19;
    pub const HOVER_INJURED_TO_STUN: i32 = 20;
    pub const HOVER_INJURED: i32 = 21;
    pub const STAND_TO_HOVER: i32 = 22;
    pub const STAND_IDLE: i32 = 23;
    pub const STAND_TO_GLIDE: i32 = 24;
    pub const WALK: i32 = 25;
    pub const STUN: i32 = 26;
    pub const HOVER_CONSTANT: i32 = 27;
    pub const ANIM_28: i32 = 28;
}

/// Its control states, by number: the start, the café's cutscene wait, dying; on foot (3 to 17), in a hover (18 to 32),
/// gliding (33 to 45), each: about on its own, near its spawn, watchful, roused, eyeing Harry, going for him, its strike,
/// evading, calming down, recoiling, stunned; the café's fight (46 to 51): coming in, flying at Harry, gliding by, biting,
/// recoiling, stunned.
pub mod states {
    pub const START: u8 = 0;
    pub const AWAIT_CUTSCENE: u8 = 1;
    pub const DYING: u8 = 2;
    pub const STAND_IDLE: u8 = 3;
    pub const WALK_ABOUT: u8 = 4;
    pub const WALK_NEAR_SPAWN: u8 = 5;
    pub const WATCHFUL_ON_FOOT: u8 = 6;
    pub const ROUSED_ON_FOOT: u8 = 7;
    pub const EYEING_ON_FOOT: u8 = 8;
    pub const FEED: u8 = 9;
    pub const WALK_AT_HARRY: u8 = 10;
    pub const WAIT_BY_HARRY: u8 = 11;
    pub const STAND_BITE: u8 = 12;
    pub const SEARCH_ON_FOOT: u8 = 13;
    pub const EVADE_ON_FOOT: u8 = 14;
    pub const CALM_ON_FOOT: u8 = 15;
    pub const RECOIL_ON_FOOT: u8 = 16;
    pub const STUNNED_ON_FOOT: u8 = 17;
    pub const HOVER_ABOUT: u8 = 18;
    pub const HOVER_NEAR_SPAWN: u8 = 19;
    pub const HOVER_WATCHFUL: u8 = 20;
    pub const HOVER_ROUSED: u8 = 21;
    pub const HOVER_EYEING: u8 = 22;
    pub const HOVER_AT_HARRY: u8 = 23;
    pub const HOVER_ASIDE: u8 = 24;
    pub const HOVER_BITE: u8 = 25;
    pub const HOVER_AT_HEAD_TARGET: u8 = 26;
    pub const EVADE_HOVERING: u8 = 27;
    pub const CALM_HOVERING: u8 = 28;
    pub const HOVER_RECOIL: u8 = 29;
    pub const HOVER_STRUCK_BEHIND: u8 = 30;
    pub const FLIT_HOVERING: u8 = 31;
    pub const HOVER_STUNNED: u8 = 32;
    pub const GLIDE: u8 = 33;
    pub const GLIDE_NEAR_SPAWN: u8 = 34;
    pub const GLIDE_WATCHFUL: u8 = 35;
    pub const GLIDE_ROUSED: u8 = 36;
    pub const GLIDE_EYEING: u8 = 37;
    pub const GLIDE_AT_HARRY: u8 = 38;
    pub const GLIDE_PAST_HARRY: u8 = 39;
    pub const GLIDE_SCRATCH: u8 = 40;
    pub const GLIDE_AT_HEAD_TARGET: u8 = 41;
    pub const EVADE_GLIDING: u8 = 42;
    pub const CALM_GLIDING: u8 = 43;
    pub const GLIDE_RECOIL: u8 = 44;
    pub const GLIDE_STUNNED: u8 = 45;
    pub const CAFE_COME_IN: u8 = 46;
    pub const CAFE_FLY_AT_HARRY: u8 = 47;
    pub const CAFE_GLIDE_BY: u8 = 48;
    pub const CAFE_BITE: u8 = 49;
    pub const CAFE_RECOIL: u8 = 50;
    pub const CAFE_STUNNED: u8 = 51;
}

/// The running place's Air Screamer tables (none: it holds no copy of its code).
fn tables_of<'a>(data: &'a GameData, map: &str) -> Option<&'a AirScreamerTables> {
    data.maps.map(map)?.air_screamer.as_ref()
}

/// `a` * `b` >> 12 on the 64-bit product.
pub(super) fn mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// `x` squared, 4.12 (the product in 64 bits).
fn square(x: i32) -> i32 {
    mul(x, x)
}

/// The root of a 4.12 value, 4.12.
fn root(x: i32) -> i32 {
    crate::maths::sqrt12(x as u32) as i32
}

/// `a` / `b` toward zero, as the game divides (a zero divisor gives what the console's divide gives: -1 or 1, never
/// asked by the game's own values).
fn div(a: i32, b: i32) -> i32 {
    if b == 0 {
        return if a < 0 { 1 } else { -1 };
    }
    a.wrapping_div(b)
}

/// The angles from `from` to `to`: the heading on the ground plane in the low 16 bits, the elevation (from the distance
/// on the ground plane and the height between) in the high 16.
pub(super) fn angles_to(from: [i32; 3], to: [i32; 3]) -> i32 {
    let dx = to[0].wrapping_sub(from[0]);
    let dy = to[1].wrapping_sub(from[1]);
    let dz = to[2].wrapping_sub(from[2]);
    let heading = crate::maths::atan2(dx, dz) as u16;
    let flat = root(square(dx).wrapping_add(square(dz)));
    (crate::maths::atan2(flat, dy) << 16) | heading as i32
}

/// The heading from `from` to `to` on the ground plane (the low half of `angles_to`, as a turn).
fn heading_to(from: [i32; 3], to: [i32; 3]) -> i32 {
    angles_to(from, to) as u16 as i32
}

/// The ground height at (`x`, `z`) (the collision's probe).
fn ground_height(w: &mut World, x: i32, z: i32) -> i32 {
    let map = w.save.map;
    with_space(w, |physics, space, _| physics.ground_height(space, x, z, map))
}

/// The ground's kind at (`x`, `z`) (the collision's probe).
fn ground_kind(w: &mut World, x: i32, z: i32) -> i32 {
    let map = w.save.map;
    with_space(w, |physics, space, _| physics.ground_kind_at(space, x, z, map))
}

/// Ground kinds its code reads: the default, the one it sinks into, none (a drop).
const GROUND_DEFAULT: i32 = crate::physics::GROUND_DEFAULT;
const GROUND_7: i32 = 7;
const GROUND_NONE: i32 = crate::physics::GROUND_NONE;

/// Whether the café's copy runs (the running place is map0_s01).
fn in_cafe(w: &World) -> bool {
    w.map.name == "map0_s01"
}

/// Its anim table among the running place's (`w.chars.map_anims`).
fn anim_table(w: &World) -> Option<usize> {
    super::npc::table_named(w, "air_screamer")
}

/// The start keyframe of anim status `status` in its table (0 where the place has no such entry).
fn start_keyframe(w: &World, status: u8) -> i16 {
    anim_table(w)
        .and_then(|t| w.chars.map_anims.get(t))
        .and_then(|t| t.get(status as usize))
        .map_or(0, |a| a.start_keyframe)
}

// ---- Each frame -------------------------------------------------------------------------------------------------------

/// An Air Screamer's or a Night Flutter's frame (see the module's comment). Nothing on a place with no tables for it.
pub fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    let data = Arc::clone(&w.data);
    let Some(t) = tables_of(&data, &w.map.name) else { return };
    w.chars.air_screamers.flags = 0;
    track_ground(w, who);
    init(w, s, t, who);
    play_sounds(w, s, t, who);
    update_flags(w, t, who);
    cafe::control(w, s, t, who);
    flight::move_and_place(w, t, who);
    body::animate(w, t, who);
    body::update_attack(w, t, who);
    body::fit_shape(w, t, who);
}

/// The ground height under it, taken except over ground of kind 7, the default kind or none.
fn track_ground(w: &mut World, who: usize) {
    let [x, _, z] = w.chars.list[who].position;
    let kind = ground_kind(w, x, z);
    if kind != GROUND_7 && kind != GROUND_DEFAULT && kind != GROUND_NONE {
        let height = ground_height(w, x, z);
        w.chars.list[who].air_mut().ground_height = height;
    }
}

/// Plays the sounds its flags ask for (unless its sound is off), at it: a cry asked for is the death cry once it has no
/// health; silenced, sounds 2 to 6 are dropped; the death cry drops 2 to 5 and stops sound 2 (its wings).
fn play_sounds(w: &mut World, s: &mut Services<'_>, t: &AirScreamerTables, who: usize) {
    let c = &w.chars.list[who];
    let mut flags = c.air().flags;
    if flags & MUTE != 0 {
        return;
    }
    if flags & (CRY | DEATH_CRY) != 0 {
        flags &= !(CRY | DEATH_CRY);
        flags |= if c.health <= 0 { DEATH_CRY } else { CRY };
    }
    let at = c.position;
    let sound = |i: usize| t.sounds.get(i).copied().unwrap_or_default();
    if flags & SILENT != 0 {
        flags &= !SOUNDS_2_TO_6;
    } else if flags & DEATH_CRY != 0 {
        flags &= !SOUNDS_2_TO_5;
        requests::stop(w, s, sound(2).sound as i32);
    }
    for i in 0..t.sounds.len().min(32) {
        if flags & (1 << i) != 0 {
            let played = sound(i);
            requests::play_at(w, s, played.sound as i32, at, played.loudness as i32, 0);
        }
    }
}

/// Its state flags from the flags of the keyframe it is on and the ground under it: 17 to 27 the keyframe's (21 to 24
/// only while neither keyframe flag 0 nor 1 is set), 13 standing on the ground (within 0.15 of it, not on kind 7) on a
/// keyframe with flag 0, 9 on such a keyframe flying more than 0.1 above ground it can stand on, 7 and 8 from keyframe
/// flag 7 unless 27 was set, 10 standing where it can make a sound (13 was clear and there is ground), 28 from 6 or 28,
/// 15 and 3 carried on from 14 and 15; 0 to 2, 4 to 6 and 14 cleared. A keyframe past the table reads no flags (the
/// game's tables cover every keyframe its animations reach).
fn update_flags(w: &mut World, t: &AirScreamerTables, who: usize) {
    let c = &w.chars.list[who];
    let [x, y, z] = c.position;
    let old = c.air().flags;
    let keyframe = usize::try_from(c.anim.keyframe).ok().and_then(|k| t.keyframe_flags.get(k)).copied().unwrap_or(0);
    let key = |n: u32| (keyframe >> n) & 1 != 0;
    let was = |n: u32| (old >> n) & 1 != 0;

    let kind = ground_kind(w, x, z);
    let on_ground = y >= ground_height(w, x, z).wrapping_sub(614) && kind != GROUND_7;
    let no_ground = kind == GROUND_NONE || kind == GROUND_DEFAULT;
    let quiet = old & ON_GROUND != 0 || no_ground;
    let silenced = old & (DEATH_CRY | SILENT) != 0;
    let free = !key(0) && !key(1);
    let posture_2 = key(1) && !key(6);
    let posture_3 = key(1) && key(6);
    let flag_21 = !key(2) && free;
    let flag_22 = key(2) && free;
    let mut flag_9 = false;
    if y < ground_height(w, x, z).wrapping_sub(409) {
        match ground_kind(w, x, z) {
            GROUND_7 | GROUND_DEFAULT | GROUND_NONE => {}
            _ => {
                let low = !was(21) && flag_21;
                flag_9 = if was(22) { free && low } else { free && (low || flag_22) };
            }
        }
    }

    let assign = |flags: u32, bit: u32, on: bool| if on { flags | 1 << bit } else { flags & !(1 << bit) };
    let mut flags = old;
    flags = assign(flags, 13, key(0) && on_ground);
    flags = assign(flags, 17, key(0));
    flags = assign(flags, 18, !key(1));
    flags = assign(flags, 19, posture_2);
    flags = assign(flags, 20, posture_3);
    flags = assign(flags, 21, flag_21);
    flags = assign(flags, 22, flag_22);
    flags = assign(flags, 23, !key(3) && free);
    flags = assign(flags, 24, key(3) && free);
    flags = assign(flags, 25, key(4));
    flags = assign(flags, 26, key(5));
    flags = assign(flags, 27, key(7));
    flags = assign(flags, 15, was(14)) & !(1 << 14);
    flags = assign(flags, 28, silenced);
    flags = assign(flags, 7, !was(27) && key(7) && posture_2);
    flags = assign(flags, 8, !was(27) && key(7) && posture_3);
    flags = assign(flags, 9, flag_9);
    flags = assign(flags, 10, !quiet && key(0) && on_ground);
    flags &= !(1 << 4 | 1 << 5 | 1 << 6);
    flags = assign(flags, 3, !was(15) && was(14)) & !(1 << 2);
    flags &= !(1 << 0 | 1 << 1);
    w.chars.list[who].air_mut().flags = flags;
}

/// A new one set up (control state 0 only): 380 health plus up to 100 more (the Night Flutter up to 300), on easy up to
/// 100 less, on hard up to 100 more (each a random draw); its spawn's state (`cafe::start`), its flags read twice,
/// level and still, posed on its keyframe on the ground, no push.
fn init(w: &mut World, s: &mut Services<'_>, t: &AirScreamerTables, who: usize) {
    if w.chars.list[who].control_state != states::START {
        return;
    }
    let spread = if w.chars.list[who].kind == NIGHT_FLUTTER { 300 } else { 100 };
    let health = (380_i32 << 12).wrapping_add(w.random.next_fraction().wrapping_mul(spread));
    w.chars.list[who].health = health;
    let bonus = match w.save.difficulty {
        -1 => -100,
        1 => 100,
        _ => 0,
    };
    if bonus != 0 {
        let extra = w.random.next_fraction().wrapping_mul(bonus);
        let c = &mut w.chars.list[who];
        c.health = c.health.wrapping_add(extra);
    }
    cafe::start(w, who);
    update_flags(w, t, who);
    update_flags(w, t, who);
    let c = &mut w.chars.list[who];
    level_out(c);
    clear_damage(c);
    stop_moving(c);
    body::pose(w, s, t, who);
    let [x, _, z] = w.chars.list[who].position;
    let height = ground_height(w, x, z);
    let c = &mut w.chars.list[who];
    c.position[1] = height;
    let a = c.air_mut();
    a.push_speed = 0;
    a.push_pitch = 0;
    a.push_heading = 0;
}

/// Levelled (no pitch or roll), its head straight ahead.
fn level_out(c: &mut Character) {
    c.rotation[0] = 0;
    c.rotation[2] = 0;
    c.air_mut().head_turn = 0;
}

/// No damage taken and no push from it.
fn clear_damage(c: &mut Character) {
    c.push = [0; 3];
    c.damage = 0;
}

/// Stopped: no speed, fall or turn; it heads where it faces.
fn stop_moving(c: &mut Character) {
    c.move_speed = 0;
    c.fall_speed = 0;
    let a = c.air_mut();
    a.turn_speed = [0; 3];
    a.head_turn_speed = 0;
    c.heading = c.rotation[1];
}

/// Its posture: 0 none (its health below 0, or the work area says it has none), else by its flags: 4 (17), 1 (18), 2
/// (19), 3 (20), -1 none of them.
fn posture(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    if w.chars.air_screamers.flags < 0 || c.health < 0 {
        return 0;
    }
    let flags = c.air().flags;
    if flags & POSTURE_4 != 0 {
        4
    } else if flags & POSTURE_1 != 0 {
        1
    } else if flags & POSTURE_2 != 0 {
        2
    } else if flags & POSTURE_3 != 0 {
        3
    } else {
        -1
    }
}

// ---- The named line -----------------------------------------------------------------------------------------------------

/// An Air Screamer's own values on the named line (`air_screamer.<value>`).
pub(super) fn named(a: &AirScreamer, put: &mut dyn FnMut(&str, Value)) {
    let ints = |xs: &[i64]| Value::List(xs.iter().map(|&n| Value::Int(n)).collect());
    for (name, n) in [
        ("air_screamer.variant", a.variant as i64),
        ("air_screamer.choice", a.choice as i64),
        ("air_screamer.intent", a.intent as i64),
        ("air_screamer.push_speed", a.push_speed as i64),
        ("air_screamer.push_pitch", a.push_pitch as i64),
        ("air_screamer.push_heading", a.push_heading as i64),
        ("air_screamer.flags", a.flags as i64),
        ("air_screamer.timer", a.timer as i64),
        ("air_screamer.ground_height", a.ground_height as i64),
        ("air_screamer.head_turn", a.head_turn as i64),
        ("air_screamer.head_turn_speed", a.head_turn_speed as i64),
    ] {
        put(name, Value::Int(n));
    }
    put("air_screamer.target", ints(&a.target.map(|x| x as i64)));
    put("air_screamer.head_target", ints(&a.head_target.map(|x| x as i64)));
    put("air_screamer.waypoint", ints(&a.waypoint.map(|x| x as i64)));
    put("air_screamer.turn_speed", ints(&a.turn_speed.map(|x| x as i64)));
}

/// The work area on the named line (`air_screamers.<value>`).
pub(super) fn named_work(k: &Work, put: &mut dyn FnMut(String, Value)) {
    let ints = |xs: &[i64]| Value::List(xs.iter().map(|&n| Value::Int(n)).collect());
    let channels = k.channels.iter().map(|c| ints(&[c.brake as i64, c.rate as i64, c.target as i64, c.distance as i64])).collect();
    put("air_screamers.flags".into(), Value::Int(k.flags as i64));
    put("air_screamers.channels".into(), Value::List(channels));
    put("air_screamers.ground_below".into(), Value::Int(k.ground_below as i64));
    put("air_screamers.velocity".into(), ints(&k.velocity.map(|x| x as i64)));
    put("air_screamers.push_velocity".into(), ints(&k.push_velocity.map(|x| x as i64)));
    put("air_screamers.bounce".into(), ints(&k.bounce.map(|x| x as i64)));
    put("air_screamers.push_bounce".into(), ints(&k.push_bounce.map(|x| x as i64)));
    for (name, n) in [
        ("air_screamers.sensed", k.sensed as i64),
        ("air_screamers.harry_distance", k.harry_distance as i64),
        ("air_screamers.harry_angles", k.harry_angles as i64),
        ("air_screamers.harry_draw", k.harry_draw as i64),
        ("air_screamers.harry_noise", k.harry_noise as i64),
    ] {
        put(name.into(), Value::Int(n));
    }
}
