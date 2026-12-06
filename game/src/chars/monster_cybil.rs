// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Monster Cybil: Cybil possessed by the parasite, fought on the merry-go-round of the park (map6_s04 only).
//!
//! Her lower body is her character; her upper body is a second body (`MonsterCybil::upper`), each with its own animation
//! and action, the two playing apart on her kind's one bone set (the lower body's bones from the hips down, the upper
//! body's from the root to the right hand). First she fights with her handgun (`fight_armed`): she walks toward Harry,
//! draws, aims and fires bursts of up to three shots (ten in all) when she is on screen and her line of fire is clear,
//! strikes him with the gun from close by, steps out of sight to another spot round the merry-go-round when off screen, or
//! jumps onto one of its horses until a hit or ten seconds knock her off. Out of shots or below half her health a scene takes
//! the gun (control states 3 and 4) and she fights unarmed (`fight_unarmed`): she lunges at Harry and chokes him, or strikes
//! him. A strong enough run of hits staggers her (`take_damage`); after a landed blow or a long time by one of the posts she
//! circles the centre for a while (`circle`), and she turns away from walls ahead (`avoid_walls`). The other control states
//! play the scenes' animations (`control`).
//!
//! Each frame (`update`) she takes her hits, runs her control state, moves against the map (`move_step`), plays her two
//! animations (`animate`) and sets her bones' poses on top of them (`pose_bones`).
//!
//! Her control state, scripted speed, timer and recent damage are her `Npc` control's (the words the scripts' control-state
//! set clears); the rest is her `MonsterCybil`.
//!
//! Facts: the translation's actor/enemy/monster_cybil.rs (Version 2, the same rules as Version 1's); the tables' values read
//! from the player's map6_s04 file. What the place's script calls: `reset`, `ridden_horse`, `set_horse_height`.
//!
//! Fixed numbers, who decided them (the game's own, all): every speed, reach, chance, time and keyframe, the health, the
//! ten shots, the table of walk speeds and rates, the posts, horses and spots round the merry-go-round's centre (20, 100).
//!
//! A bug of the original fixed (listed in the differences): `step_out_of_sight` means the nearest spot to Harry, but the game
//! never lowers its bound, so it takes the last hidden spot within 20 m and measures that one. Here it is the nearest.

use engine::Services;
use engine::named::Value;

use super::enemy::{anim, box_on_screen, q12, roll};
use super::footsteps::npc_footsteps;
use super::{Character, KindState, footstep_sound, models, npc, pace, with_space};
use crate::anim::{self as animation, ModelAnim, Pose};
use crate::combat;
use crate::effects::gunfire::{self, Shooter};
use crate::events::{set_story_flag, story_flag};
use crate::harry::Body;
use crate::maths;
use crate::physics::STATE_NPC;
use crate::sound::requests::play_at;
use crate::World;

// ---- Her states, actions and flags ----------------------------------------------------------------------------------

/// Control states: the fight with her handgun; unarmed; out of shots or wounded (a scene takes over); waiting for that scene
/// to end; the scenes' animations (5 to 12: 5 and 6 her end, 12 lying after it).
const ARMED: i32 = 0;
const UNARMED: i32 = 1;
const OUT_OF_SHOTS: i32 = 3;
const AWAIT_UNARMED: i32 = 4;
const SCENE_5: i32 = 5;
const SCENE_6: i32 = 6;
const SCENE_7: i32 = 7;
const SCENE_8: i32 = 8;
const SCENE_9: i32 = 9;
const SCENE_10: i32 = 10;
const SCENE_11: i32 = 11;
const SCENE_12: i32 = 12;
/// From this control state on hits count again.
const SCENE_13: i32 = 13;

/// Her two bodies' actions (most are both bodies' at once): walking; drawing and aiming; firing; lunging at Harry (unarmed);
/// choking him; letting go; striking him; staggering; putting the gun down; jumping off a horse; riding a horse.
const WALK: i16 = 1;
const AIM: i16 = 2;
const FIRE: i16 = 3;
const LUNGE: i16 = 5;
const CHOKE: i16 = 6;
const LET_GO: i16 = 7;
const STRIKE: i16 = 8;
const STAGGER: i16 = 9;
const LOWER_GUN: i16 = 10;
const JUMP_OFF: i16 = 11;
const RIDE: i16 = 12;

/// How she walks: toward Harry; round the centre; turning right or left away from a wall.
const TOWARD_HARRY: u8 = 0;
const CIRCLING: u8 = 1;
const TURN_RIGHT: u8 = 2;
const TURN_LEFT: u8 = 3;

/// The story flags: out of shots or wounded; the unarmed fight may start; she is dead.
const DISARMED: i32 = 444;
const UNARMED_FIGHT: i32 = 445;
const SHE_DIED: i32 = 446;

/// Her kind and her mesh variants: without the gun in her hand, with it; the variant she starts with.
const MONSTER_CYBIL: i32 = npc::MONSTER_CYBIL;
const NO_GUN_IN_HAND: i32 = 1;
const GUN_IN_HAND: i32 = 2;
const FIRST_MESHES: i32 = 0x11;

/// Her attacks on Harry: a shot; a blow with the gun; a blow unarmed; the grab of her lunge.
const SHOT: i32 = 63;
const GUN_BLOW: i32 = 64;
const BLOW: i32 = 65;
const GRAB: i32 = 66;

/// Her character flags (her first frame's): hit, the radio ignores her.
const HIT: i16 = 1 << 2;
const NO_RADIO_STATIC: i16 = 1 << 8;

/// Her sounds: jumping onto a horse; drawing the gun; state 4's; a shot; a blow landing; state 5's two.
const MOUNT_SOUND: i32 = 1618;
const DRAW_SOUND: i32 = 1620;
const SCENE_4_SOUND: i32 = 1621;
const SHOT_SOUND: i32 = 1622;
const BLOW_SOUND: i32 = 1630;
const SCENE_5_SOUND_2: i32 = 1631;
const SCENE_5_SOUND_1: i32 = 1632;

/// A quarter loudness (256ths).
const QUARTER: i32 = 64;

/// The ground kind of her footsteps.
const FOOTSTEP_GROUND: i8 = 11;

/// The bones: the root's child that carries her body, her right upper arm, her right hand.
const BODY: usize = 1;
const GUN_ARM: usize = 8;
const RIGHT_HAND: usize = 10;

/// The bones each half animates (she has Harry's skeleton).
const LOWER_BODY_BONES: u32 = 0x3_F800;
const UPPER_BODY_BONES: u32 = 0x7FF;

/// The merry-go-round's centre.
const CENTRE_X: i32 = q12(20.0);
const CENTRE_Z: i32 = q12(100.0);

/// Her arm level (the aim's pitch from straight down, a quarter turn).
const LEVEL: i32 = 1024;

/// Her walk's speed at each keyframe toward Harry, and while she circles (4.12 a second).
const WALK_SPEEDS: [i16; 24] =
    [4915, 4096, 3276, 2457, 2457, 4096, 4096, 4096, 4096, 4096, 4096, 4096, 3276, 3276, 2457, 2457, 4915, 4096, 4096, 4915, 4915, 4915, 4915, 4915];
const CIRCLING_SPEEDS: [i16; 24] =
    [3276, 2867, 2457, 2048, 2048, 2867, 2867, 2867, 2867, 2867, 2867, 2867, 2457, 2457, 2048, 2048, 3276, 2867, 2867, 3276, 3276, 3276, 3276, 3276];

/// The walk's playback rates at each keyframe, circling and otherwise (4.12 keyframes a second).
const CIRCLING_RATES: [i32; 24] = [
    73728, 73728, 73728, 73728, 73728, 65536, 65536, 69632, 69632, 73728, 73728, 73728, 73728, 73728, 73728, 73728, 65536, 65536, 69632, 69632,
    73728, 73728, 73728, 73728,
];
const WALK_RATES: [i32; 24] = [
    114688, 114688, 114688, 114688, 114688, 98304, 98304, 106496, 106496, 114688, 114688, 114688, 114688, 114688, 114688, 114688, 98304, 98304,
    106496, 106496, 114688, 114688, 114688, 114688,
];

/// Her body's tilt while she chokes Harry, by the upper body's keyframe from 91.
const CHOKE_TILTS: [i16; 11] = [0, -128, -160, -64, -24, -24, -24, -64, -48, 0, 0];

/// The merry-go-round's ten posts, from its centre.
const POSTS_X: [i32; 10] = [16384, 26624, 10240, -16384, -26624, -10240, 3276, 12288, -3276, -12288];
const POSTS_Z: [i32; 10] = [21299, -3481, -24780, -21299, 3481, 24780, 12492, -3276, -12492, 3276];

/// Its ten horses: their headings, and places from its centre.
const HORSE_HEADINGS: [i16; 10] = [427, 1109, 1792, 2475, 3157, 3840, 171, 1195, 2219, 3243];
const HORSES_X: [i32; 10] = [15468, 25178, 9715, -15469, -25179, -9716, 3717, 13846, -3717, -13846];
const HORSES_Z: [i32; 10] = [20137, -3305, -23461, -20138, 3304, 23460, 13846, -3717, -13846, 3717];

/// The spots round its centre she steps to (x, z), in three rings: 12 at 7 m, 8 at 4 m, 4 at 2.5 m.
const RING_OUTER: [[i32; 2]; 12] = [
    [0, 28672],
    [16384, 24576],
    [24576, 16384],
    [28672, 2048],
    [24576, -16384],
    [16384, -24576],
    [0, -28672],
    [-16384, -24576],
    [-24576, -16384],
    [-28672, -2048],
    [-24576, 16384],
    [-16384, 24576],
];
const RING_MIDDLE: [[i32; 2]; 8] =
    [[0, 16384], [16384, 16384], [16384, 0], [16384, -16384], [0, -16384], [-16384, -16384], [-16384, 0], [-16384, 16384]];
const RING_INNER: [[i32; 2]; 4] = [[0, 10240], [10240, 0], [0, -10240], [-10240, 0]];

/// Her body's shift on a horse (256ths of a metre, the second and third; the first is left 0).
const RIDING_SHIFT: [i32; 3] = [0, -224, -136];

// ---- Her values ------------------------------------------------------------------------------------------------------

/// Her own values: her upper body; the two bodies' actions; 1 once the unarmed fight began; the horse she rides (0-9) and its
/// height (the place's script sets it); the shots left; frames since her last change of spot or grab (while she turns from a
/// wall, how far she turned); how long she has been on screen and how long she has circled or stood by a post; her distance
/// to Harry; the shots of this burst; 1 once this shot hit him; how she walks; her body's tilt while she chokes him; the
/// pitch of her gun arm (from straight down: 1024 level); on screen; her heading from her facing; her right hand in the world
/// (from its bone, where her shots and blows start); the waits before firing and between shots; her sounds played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MonsterCybil {
    pub upper: Body,
    pub lower_action: i16,
    pub upper_action: i16,
    pub unarmed: i32,
    pub horse: i16,
    pub horse_height: i32,
    pub shots_left: i16,
    pub count: i16,
    pub time_on_screen: i32,
    pub walk_time: i32,
    pub distance_to_harry: i32,
    pub burst: u8,
    pub shot_hit: u8,
    pub walk_mode: u8,
    pub choke_tilt: i16,
    pub aim_pitch: i16,
    pub on_screen: i16,
    pub heading_offset: i16,
    pub hand: [i32; 3],
    pub aim_wait: i16,
    pub shot_wait: i16,
    pub sound_played: bool,
}

impl Character {
    fn mc(&self) -> MonsterCybil {
        match &self.kind_state {
            KindState::MonsterCybil(m) => *m,
            _ => MonsterCybil::default(),
        }
    }
}

/// Her own values on the named line (`monster_cybil.<value>`).
pub(super) fn named(m: &MonsterCybil, put: &mut dyn FnMut(&str, Value)) {
    for (name, n) in [
        ("monster_cybil.upper.status", m.upper.anim.status as i64),
        ("monster_cybil.upper.time", m.upper.anim.time as i64),
        ("monster_cybil.upper.keyframe", m.upper.anim.keyframe as i64),
        ("monster_cybil.upper.step", m.upper.state_step as i64),
        ("monster_cybil.lower_action", m.lower_action as i64),
        ("monster_cybil.upper_action", m.upper_action as i64),
        ("monster_cybil.unarmed", m.unarmed as i64),
        ("monster_cybil.horse", m.horse as i64),
        ("monster_cybil.horse_height", m.horse_height as i64),
        ("monster_cybil.shots_left", m.shots_left as i64),
        ("monster_cybil.count", m.count as i64),
        ("monster_cybil.time_on_screen", m.time_on_screen as i64),
        ("monster_cybil.walk_time", m.walk_time as i64),
        ("monster_cybil.distance_to_harry", m.distance_to_harry as i64),
        ("monster_cybil.burst", m.burst as i64),
        ("monster_cybil.shot_hit", m.shot_hit as i64),
        ("monster_cybil.walk_mode", m.walk_mode as i64),
        ("monster_cybil.choke_tilt", m.choke_tilt as i64),
        ("monster_cybil.aim_pitch", m.aim_pitch as i64),
        ("monster_cybil.on_screen", m.on_screen as i64),
        ("monster_cybil.heading_offset", m.heading_offset as i64),
        ("monster_cybil.aim_wait", m.aim_wait as i64),
        ("monster_cybil.shot_wait", m.shot_wait as i64),
        ("monster_cybil.sound_played", m.sound_played as i64),
    ] {
        put(name, Value::Int(n));
    }
    put("monster_cybil.hand", Value::List(m.hand.iter().map(|&x| Value::Int(x as i64)).collect()));
}

// ---- What the place's script calls -----------------------------------------------------------------------------------

/// Readies her for the fight (the place's fight start): Harry's collision shape but a lower box, 4000 health, the shapes'
/// offsets cleared, both bodies at their first step, ten shots, her counters cleared (monster_cybil.rs:511-540). The box's
/// second depth the game writes here nothing reads (not carried).
pub fn reset(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    let mut m = c.mc();
    c.shape.radius = q12(0.3) as i16;
    c.shape.outer_radius = q12(0.23) as i16;
    c.shape.top = q12(-1.6) as i16;
    c.shape.eyes = q12(-1.05) as i16;
    c.health = q12(4000.0);
    c.shape.bottom = 0;
    c.shape.height = 0;
    c.shape.cylinder_z = 0;
    c.shape.cylinder_x = 0;
    c.shape.box_z = 0;
    c.shape.box_x = 0;
    c.state_step = 0;
    m.shot_hit = 0;
    m.upper.state_step = 0;
    m.shots_left = 10;
    m.horse = 0;
    m.count = 0;
    c.npc.frozen = 0;
    m.time_on_screen = 0;
    m.walk_time = 0;
    c.npc.reset_control_state = 0;
    c.kind_state = KindState::MonsterCybil(m);
}

/// Her two bodies' actions, the place's script sets them at the fight's start.
pub fn set_actions(w: &mut World, who: usize, lower: i16, upper: i16) {
    let c = &mut w.chars.list[who];
    let mut m = c.mc();
    m.lower_action = lower;
    m.upper_action = upper;
    c.kind_state = KindState::MonsterCybil(m);
}

/// Her lower body's action (12 while she turns the merry-go-round).
pub fn lower_action(w: &World, who: usize) -> i16 {
    w.chars.list.get(who).map_or(0, |c| c.mc().lower_action)
}

/// The horse she rides.
pub fn ridden_horse(w: &World, who: usize) -> i32 {
    w.chars.list.get(who).map_or(-1, |c| c.mc().horse as i32)
}

/// The height of the horse she rides, as the place's merry-go-round moves it.
pub fn set_horse_height(w: &mut World, who: usize, height: i32) {
    let Some(c) = w.chars.list.get_mut(who) else { return };
    let mut m = c.mc();
    m.horse_height = height;
    c.kind_state = KindState::MonsterCybil(m);
}

// ---- Shared steps ---------------------------------------------------------------------------------------------------

/// The first and last keyframes of animation status `status`.
fn first_keyframe(w: &World, table: usize, status: i32) -> i32 {
    w.chars.map_anims[table].get(status as usize).map_or(0, |a| a.start_keyframe as i32)
}
fn last_keyframe(w: &World, table: usize, status: i32) -> i32 {
    w.chars.map_anims[table].get(status as usize).map_or(0, |a| a.end_keyframe as i32)
}

/// Animation `index` started on a body's first step, which moves on.
fn start(a: &mut ModelAnim, step: &mut u8, index: i32, active: bool) {
    if *step == 0 {
        a.status = anim(index, active) as u8;
        *step = step.wrapping_add(1);
    }
}

/// Animation `index` played from keyframe `first` on a body's first step, which moves on.
fn start_from(a: &mut ModelAnim, step: &mut u8, index: i32, first: i32) {
    if *step == 0 {
        a.status = anim(index, true) as u8;
        *step = step.wrapping_add(1);
        a.time = first << 12;
        a.keyframe = first as i16;
    }
}

/// The lower body plays animation `index` from its first keyframe on its first step.
fn lower_first(w: &mut World, t: usize, who: usize, index: i32) {
    let first = first_keyframe(w, t, anim(index, true));
    let c = &mut w.chars.list[who];
    start_from(&mut c.anim, &mut c.state_step, index, first);
}

/// The upper body plays animation `index` from its first keyframe on its first step.
fn upper_first(w: &World, t: usize, m: &mut MonsterCybil, index: i32) {
    let first = first_keyframe(w, t, anim(index, true));
    start_from(&mut m.upper.anim, &mut m.upper.state_step, index, first);
}

/// A body at `status` on its last keyframe (`last`), its step moved on.
fn at_last_keyframe(a: &mut ModelAnim, step: &mut u8, status: i32, last: i32) {
    a.status = status as u8;
    *step = step.wrapping_add(1);
    a.time = last << 12;
    a.keyframe = last as i16;
}

/// A body at the walk from its fourth keyframe. The time is the first keyframe plus 3.0, not the keyframe in 4.12: the game's.
fn at_fourth_keyframe(a: &mut ModelAnim, step: &mut u8, status: i32, first: i32) {
    a.status = status as u8;
    *step = step.wrapping_add(1);
    a.time = first.wrapping_add(q12(3.0));
    a.keyframe = first.wrapping_add(3) as i16;
}

/// Back to control state 0 when a script asked for it (her recent damage is that same word).
fn reset_if_asked(c: &mut Character) {
    if c.npc.reset_control_state != 0 {
        c.npc.control_state = 0;
        c.state_step = 0;
        c.npc.reset_control_state = 0;
    }
}

/// Both bodies to `action`, each at its first step.
fn both_to(c: &mut Character, m: &mut MonsterCybil, action: i16) {
    m.lower_action = action;
    m.upper_action = action;
    c.state_step = 0;
    m.upper.state_step = 0;
}

/// The lower body to `action` at its first step.
fn lower_to(c: &mut Character, m: &mut MonsterCybil, action: i16) {
    m.lower_action = action;
    c.state_step = 0;
}

/// Her right hand's place in the world, read from its bone (256ths to 4096ths).
fn find_hand(w: &mut World, m: &mut MonsterCybil) {
    if let Some(model) = w.chars.models.kind_mut(MONSTER_CYBIL) {
        model.bones.fit(RIGHT_HAND + 1);
        m.hand = model.bones.list[RIGHT_HAND].world.translation.map(|t| t << 4);
    }
}

/// The length of (`x`, `z`) through 256ths.
fn length_q8(x: i32, z: i32) -> i32 {
    let (x, z) = (x >> 4, z >> 4);
    (maths::sqrt(x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z)) as u32) as i32) << 4
}

/// The heading of horse `horse`: the first six (the outer ring) face the other way.
fn horse_heading(horse: i32) -> i16 {
    let heading = HORSE_HEADINGS[horse as usize];
    if horse < 6 { (heading as i32 - 2048) as i16 } else { heading }
}

/// Her walk's speed at its keyframe while the walk plays, else 0.
fn walk_speed(c: &mut Character) {
    c.npc.move_speed = 0;
    if c.anim.status == 3 && (c.anim.keyframe as u16) < 24 {
        c.npc.move_speed = WALK_SPEEDS[c.anim.keyframe as usize];
    }
}

/// Her attack this frame from her hand along her heading at pitch `tilt`: not -1 on a hit. A shot's hits are heard.
fn attack_harry(w: &mut World, s: &mut Services<'_>, who: usize, t: usize, m: &MonsterCybil, attack: i32, tilt: i16) -> i32 {
    let c = &w.chars.list[who];
    let (phase, heading) = (c.attack.phase as i32, c.rotation[1]);
    if attack == SHOT {
        combat::start_attack_heard(w, s, who, t, phase, attack, m.hand, heading, tilt)
    } else {
        combat::start_attack(w, who, t, phase, attack, m.hand, heading, tilt)
    }
}

/// Her attack on during keyframes 170-172 of the upper body's animation, else off.
fn attack_on_keyframes_170_to_172(c: &mut Character, m: &MonsterCybil) {
    let keyframe = m.upper.anim.keyframe;
    c.attack.phase = (keyframe > 169 && keyframe < 173) as i16;
}

/// A blow that lands pushes Harry and plays its sound once, and she then circles a while.
fn blow_landed(w: &mut World, s: &mut Services<'_>, who: usize, m: &mut MonsterCybil) {
    w.harry.hit_push[2] = q12(1.0);
    if !m.sound_played {
        let at = w.chars.list[who].position;
        play_at(w, s, BLOW_SOUND, at, QUARTER, 0);
    }
    m.sound_played = true;
    m.walk_mode = CIRCLING;
}

/// Out of shots or below half her health: the scene takes her gun (control state 3).
fn disarm_if_spent(w: &mut World, who: usize, m: &mut MonsterCybil) -> bool {
    let c = &mut w.chars.list[who];
    if m.shots_left <= 0 || c.health < q12(2000.0) {
        c.npc.control_state = OUT_OF_SHOTS;
        c.state_step = 0;
        m.upper.state_step = 0;
        m.unarmed = 0;
        set_story_flag(w, DISARMED);
        return true;
    }
    false
}

// ---- Each frame -----------------------------------------------------------------------------------------------------

/// Her frame: set up on the first; while time passes her hits, her control state, her move, her two animations and her bones'
/// poses (monster_cybil.rs:456-472).
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    let mut m = w.chars.list[who].mc();
    if w.chars.list[who].control_state == 0 {
        set_up(w, who, &mut m);
    }
    if w.clock.delta_time != 0
        && let Some(t) = npc::table_named(w, "monster_cybil")
    {
        take_damage(w, s, who, &mut m);
        control(w, s, who, t, &mut m);
        move_step(w, who, &m);
        animate(w, who, t, &mut m);
        pose_bones(w, &mut m);
    }
    w.chars.list[who].kind_state = KindState::MonsterCybil(m);
}

/// Set up: both bodies on and at their first step, colliding as an NPC, the arm level, 4000 health, ten shots, her counters
/// cleared, the meshes she starts with (monster_cybil.rs:478-508).
fn set_up(w: &mut World, who: usize, m: &mut MonsterCybil) {
    let c = &mut w.chars.list[who];
    c.control_state = c.control_state.wrapping_add(1);
    m.upper.control_state = m.upper.control_state.wrapping_add(1);
    c.state_step = 0;
    m.upper.state_step = 0;
    c.shape.state = STATE_NPC;
    m.aim_pitch = LEVEL as i16;
    c.anim.visible = true;
    c.anim.unlocked = true;
    c.flags |= NO_RADIO_STATIC | HIT;
    m.sound_played = false;
    m.upper.anim.visible = true;
    m.upper.anim.unlocked = true;
    c.health = q12(4000.0);
    m.shots_left = 10;
    m.horse = 0;
    m.count = 0;
    c.npc.frozen = 0;
    m.time_on_screen = 0;
    m.walk_time = 0;
    c.npc.reset_control_state = 0;
    m.walk_mode = TOWARD_HARRY;
    m.unarmed = 0;
    models::swap_meshes(w, MONSTER_CYBIL, FIRST_MESHES);
}

/// Her hits of the frame: none while a scene animates her (control states 3 to 12), while she staggers or jumps off a horse;
/// half their damage but on a horse. A hit takes her health, turns her heading away from Harry and stops her circling; enough
/// damage in a short time staggers her, and any hit knocks her off a horse. At 0 health Harry takes no more damage, she is
/// dead (the story flag) and the motor weapons' sounds stop (monster_cybil.rs:547-605).
fn take_damage(w: &mut World, s: &mut Services<'_>, who: usize, m: &mut MonsterCybil) {
    let dt = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if c.npc.reset_control_state != 0 {
        c.npc.reset_control_state = c.npc.reset_control_state.wrapping_sub(dt.wrapping_mul(15));
    }
    c.npc.reset_control_state = c.npc.reset_control_state.max(0);
    let harry_dead = w.harry.dead;
    w.harry.damage_disabled = false;
    if harry_dead {
        return;
    }
    let harry = w.harry.position;
    let c = &mut w.chars.list[who];
    let state = c.npc.control_state;
    if state < SCENE_13 && state > 2 {
        return;
    }
    if m.upper_action == STAGGER || m.upper_action == JUMP_OFF {
        c.damage = 0;
        return;
    }
    if m.upper_action != RIDE {
        c.damage >>= 1;
    }
    let damage = c.damage;
    if damage == 0 {
        return;
    }
    c.npc.reset_control_state = c.npc.reset_control_state.wrapping_add(damage);
    c.health = c.health.wrapping_sub(damage);
    c.damage = 0;
    let away = maths::atan2(c.position[0].wrapping_sub(harry[0]) >> 4, c.position[2].wrapping_sub(harry[2]) >> 4);
    let away = away.wrapping_add(4096) & 0xFFF;
    m.heading_offset = maths::shortest_turn(c.rotation[1] as i32, away) as i16;
    if c.health <= 0 {
        w.harry.damage_disabled = true;
        set_story_flag(w, SHE_DIED);
        combat::weapons::step_motor_sounds(w, Some(s), 0, -1);
    } else {
        if c.npc.reset_control_state >= q12(800.0) && m.lower_action != RIDE {
            lower_to(c, m, STAGGER);
        }
        if c.npc.reset_control_state >= q12(800.0) || m.upper_action == RIDE {
            m.upper_action = STAGGER;
            m.upper.state_step = 0;
            c.npc.reset_control_state = 0;
        }
    }
    m.walk_mode = TOWARD_HARRY;
    m.walk_time = 0;
}

/// Whether a box round `at` (a metre wide and deep, 1.7 m up to 0.1 m down) is on the screen.
fn on_screen(w: &World, at: [i32; 3]) -> bool {
    let [x, y, z] = at;
    box_on_screen(
        &w.view,
        x.wrapping_sub(q12(0.5)),
        x.wrapping_add(q12(0.5)),
        y.wrapping_sub(q12(1.7)),
        y.wrapping_add(q12(0.1)),
        z.wrapping_sub(q12(0.5)),
        z.wrapping_add(q12(0.5)),
    )
}

/// Her control state: her distance to Harry, whether she is on screen and for how long, her frame count; the fight armed or
/// unarmed, or a scene's animation for both bodies; her footsteps and sounds; her heading, speed and fall; her root's rotation
/// (monster_cybil.rs:611-790).
fn control(w: &mut World, s: &mut Services<'_>, who: usize, t: usize, m: &mut MonsterCybil) {
    let dt = w.clock.delta_time;
    let harry = w.harry.position;
    let c = &w.chars.list[who];
    m.distance_to_harry = length_q8(harry[0].wrapping_sub(c.position[0]), harry[2].wrapping_sub(c.position[2]));
    m.on_screen = on_screen(w, c.position) as i16;
    if m.on_screen != 0 {
        m.time_on_screen = m.time_on_screen.wrapping_add(dt);
    } else {
        m.time_on_screen = 0;
    }
    m.count = m.count.wrapping_add(1);
    match w.chars.list[who].npc.control_state {
        ARMED => fight_armed(w, s, who, t, m),
        UNARMED => fight_unarmed(w, s, who, t, m),
        AWAIT_UNARMED => {
            m.aim_pitch = LEVEL as i16;
            lower_first(w, t, who, 4);
            upper_first(w, t, m, 4);
            let meshes = if w.chars.list[who].anim.keyframe >= 66 { NO_GUN_IN_HAND } else { GUN_IN_HAND };
            models::swap_meshes(w, MONSTER_CYBIL, meshes);
            w.chars.list[who].npc.move_speed = 0;
            if story_flag(w, UNARMED_FIGHT) {
                let c = &mut w.chars.list[who];
                m.unarmed = 1;
                c.npc.control_state = UNARMED;
                m.lower_action = WALK;
                m.upper_action = WALK;
                c.state_step = 0;
                m.upper.state_step = 0;
            }
        }
        SCENE_5 => {
            if w.chars.list[who].state_step == 0 {
                m.upper.state_step = 0;
                lower_first(w, t, who, 14);
            }
            upper_first(w, t, m, 14);
            let c = &mut w.chars.list[who];
            c.npc.move_speed = 0;
            reset_if_asked(c);
        }
        SCENE_6 => {
            let c = &mut w.chars.list[who];
            if c.state_step == 0 {
                m.upper.state_step = 0;
                start(&mut c.anim, &mut c.state_step, 15, false);
            }
            start(&mut m.upper.anim, &mut m.upper.state_step, 15, false);
            c.npc.move_speed = 0;
            reset_if_asked(c);
            if c.anim.keyframe == 343 {
                c.npc.control_state = SCENE_12;
                c.state_step = 0;
                m.upper.state_step = 0;
            }
        }
        SCENE_12 => {
            lower_first(w, t, who, 21);
            upper_first(w, t, m, 21);
            let c = &mut w.chars.list[who];
            c.npc.move_speed = 0;
            reset_if_asked(c);
        }
        SCENE_9 => {
            if w.chars.list[who].state_step == 0 {
                m.upper.state_step = 0;
                lower_first(w, t, who, 20);
            }
            upper_first(w, t, m, 20);
            models::swap_meshes(w, MONSTER_CYBIL, NO_GUN_IN_HAND);
            reset_if_asked(&mut w.chars.list[who]);
        }
        SCENE_10 => {
            if w.chars.list[who].state_step == 0 {
                m.upper.state_step = 0;
                lower_first(w, t, who, 18);
            }
            upper_first(w, t, m, 18);
            let meshes = if m.upper.anim.keyframe >= 29 { GUN_IN_HAND } else { NO_GUN_IN_HAND };
            models::swap_meshes(w, MONSTER_CYBIL, meshes);
            reset_if_asked(&mut w.chars.list[who]);
        }
        SCENE_11 => {
            if w.chars.list[who].state_step == 0 {
                m.upper.state_step = 0;
                lower_first(w, t, who, 19);
            }
            upper_first(w, t, m, 19);
            models::swap_meshes(w, MONSTER_CYBIL, GUN_IN_HAND);
            let c = &mut w.chars.list[who];
            reset_if_asked(c);
            if c.state_step == 0 {
                m.upper.state_step = 0;
            }
        }
        SCENE_7 => {
            if w.chars.list[who].state_step == 0 {
                m.upper.state_step = 0;
                lower_first(w, t, who, 16);
            }
            upper_first(w, t, m, 16);
        }
        SCENE_8 => {
            if w.chars.list[who].state_step == 0 {
                m.upper.state_step = 0;
                lower_first(w, t, who, 17);
            }
            upper_first(w, t, m, 17);
        }
        _ => {}
    }

    sounds(w, s, who, m);

    let c = &mut w.chars.list[who];
    let offset = m.heading_offset as i32;
    c.heading = (offset.wrapping_add(c.rotation[1] as i32).wrapping_add(4096) & 0xFFF) as i16;
    c.move_speed = c.npc.move_speed as i32;
    c.fall_speed = c.fall_speed.wrapping_add(w.clock.gravity);
    npc::turn_root(w, who);
}

/// Her footsteps and sounds of the frame (the ground's sound and pitches asked every frame, drawing from the random numbers).
fn sounds(w: &mut World, s: &mut Services<'_>, who: usize, m: &mut MonsterCybil) {
    let (sound, pitch, _) = footstep_sound(w, FOOTSTEP_GROUND);
    let pitch = pitch as i32;
    let c = &w.chars.list[who];
    let (state, keyframe, rotation) = (c.npc.control_state, c.anim.keyframe, c.rotation[1]);
    match state {
        SCENE_9 => {
            npc_footsteps(w, s, who, 41, 5, 16, sound, pitch);
        }
        SCENE_10 => {
            super::enemy::play_anim_sound(w, s, who, 37, 29, DRAW_SOUND);
        }
        SCENE_11 => {
            if keyframe == 38 {
                gunfire::shot(w, SHOT, LEVEL as i16, rotation, Shooter::Kind(MONSTER_CYBIL));
            }
            super::enemy::play_anim_sound(w, s, who, 39, 38, SHOT_SOUND);
        }
        AWAIT_UNARMED => {
            super::enemy::play_anim_sound(w, s, who, 9, 69, SCENE_4_SOUND);
        }
        SCENE_5 => {
            if keyframe < 312 {
                super::enemy::play_anim_sound(w, s, who, 29, 289, SCENE_5_SOUND_1);
            } else {
                super::enemy::play_anim_sound(w, s, who, 29, 313, SCENE_5_SOUND_2);
            }
        }
        _ => {}
    }
    if m.lower_action == WALK {
        npc_footsteps(w, s, who, 3, 5, 16, sound, pitch);
    }
    // Drawing the gun and firing: their sound once the upper body passes the keyframe, again after it went back.
    let sound_at = |w: &mut World, s: &mut Services<'_>, m: &mut MonsterCybil, keyframe: i16, sound: i32| {
        if m.upper.anim.status & 1 != 0 && m.upper.anim.keyframe >= keyframe && !m.sound_played {
            let at = w.chars.list[who].position;
            play_at(w, s, sound, at, QUARTER, 0);
            m.sound_played = true;
        } else if m.upper.anim.keyframe < keyframe {
            m.sound_played = false;
        }
    };
    match m.upper_action {
        AIM => sound_at(w, s, m, 29, DRAW_SOUND),
        FIRE => sound_at(w, s, m, 38, SHOT_SOUND),
        _ => {}
    }
}

/// Her move for the frame along her heading at her speed, against the walls: jumping off a horse, her cylinder shrinking from
/// keyframe 216 on; on a horse, no collision; else her shapes' offsets cleared, on the ground. Her fall is cleared each frame. A
/// long move is scaled down by 2 bits for the products and back up by 4 after, as the game does (monster_cybil.rs:800-855).
fn move_step(w: &mut World, who: usize, m: &MonsterCybil) {
    let dt = w.clock.delta_time;
    let c = &w.chars.list[who];
    let heading = c.heading as i32;
    let distance = ((c.move_speed as i64 * dt as i64) >> 12) as i32;
    let restore = if distance.wrapping_add(0x7FFF) as u32 > 0xFFFE { 4 } else { 0 };
    let reduce = restore >> 1;
    let along = |trig: i32| ((((distance >> reduce) as i64 * (trig >> reduce) as i64) >> 12) as i32) << restore;
    let offset = [
        along(maths::sin(&w.data, heading)),
        ((c.fall_speed as i64 * dt as i64) >> 12) as i32,
        along(maths::cos(&w.data, heading)),
    ];
    match m.lower_action {
        JUMP_OFF => {
            let c = &mut w.chars.list[who];
            if c.anim.status & 1 != 0 {
                let shrink = (c.anim.keyframe as i32).wrapping_sub(216).wrapping_mul(q12(3.0)) / 100;
                c.shape.radius = q12(0.3).wrapping_sub(shrink) as i16;
            }
            let (_, result) = with_space(w, |physics, space, _| physics.collide_character(space, who, offset));
            let c = &mut w.chars.list[who];
            c.position[0] = c.position[0].wrapping_add(result.offset[0]);
            c.position[2] = c.position[2].wrapping_add(result.offset[2]);
            c.fall_speed = 0;
        }
        RIDE => {
            let c = &mut w.chars.list[who];
            c.shape.radius = 0;
            c.position[0] = c.position[0].wrapping_add(offset[0]);
            c.position[2] = c.position[2].wrapping_add(offset[2]);
            c.fall_speed = 0;
        }
        _ => {
            let c = &mut w.chars.list[who];
            c.shape.radius = q12(0.3) as i16;
            c.shape.cylinder_z = 0;
            c.shape.cylinder_x = 0;
            c.shape.box_z = 0;
            c.shape.box_x = 0;
            let (_, result) = with_space(w, |physics, space, _| physics.collide_character(space, who, offset));
            let c = &mut w.chars.list[who];
            c.position[0] = c.position[0].wrapping_add(result.offset[0]);
            c.position[1] = 0;
            c.fall_speed = 0;
            c.position[2] = c.position[2].wrapping_add(result.offset[2]);
        }
    }
}

/// The playback rate of her walk: none while she has no action, else the rate at the playing body's keyframe, circling or not.
/// The game hands the body playing as the argument (monster_cybil.rs:869-881).
fn walk_rate(a: &ModelAnim, m: &MonsterCybil) -> i32 {
    if a.status as i32 != anim(1, true) || m.lower_action == 0 {
        return 0;
    }
    let table = if m.walk_mode == CIRCLING { &CIRCLING_RATES } else { &WALK_RATES };
    usize::try_from(a.keyframe).ok().and_then(|k| table.get(k)).copied().unwrap_or(0)
}

/// Plays her two animations on her kind's one bone set: her root at her position, the lower body's on the bones from the hips
/// down, the upper body's on the bones from the root to the right hand (monster_cybil.rs:857-868).
fn animate(w: &mut World, who: usize, t: usize, m: &mut MonsterCybil) {
    npc::place_root(w, who);
    let delta_time = w.clock.delta_time;
    let World { chars, .. } = w;
    let super::Chars { list, models, map_anims, .. } = chars;
    let c = &mut list[who];
    let Some(model) = models.kind_mut(c.kind) else { return };
    let Some(file) = model.anim_file.as_deref() else { return };
    if let Some(info) = map_anims[t].get(c.anim.status as usize) {
        let rate = walk_rate(&c.anim, m);
        animation::play(&mut c.anim, info, &Pose::only(file, LOWER_BODY_BONES), &mut model.bones, delta_time, &mut || rate);
    }
    if let Some(info) = map_anims[t].get(m.upper.anim.status as usize) {
        let rate = walk_rate(&m.upper.anim, m);
        animation::play(&mut m.upper.anim, info, &Pose::only(file, UPPER_BODY_BONES), &mut model.bones, delta_time, &mut || rate);
    }
}

// ---- The fight with her gun -----------------------------------------------------------------------------------------

/// The fight with her gun, both bodies (monster_cybil.rs:907-1180); disarmed, the upper body's half is left for the frame.
fn fight_armed(w: &mut World, s: &mut Services<'_>, who: usize, t: usize, m: &mut MonsterCybil) {
    match m.lower_action {
        WALK => {
            {
                let c = &mut w.chars.list[who];
                start(&mut c.anim, &mut c.state_step, 1, false);
            }
            avoid_walls(w, who, m);
            if w.harry.health > 0 && m.walk_mode == TOWARD_HARRY {
                if m.distance_to_harry > q12(0.6) {
                    turn_to_harry(w, who);
                }
                walk_speed(&mut w.chars.list[who]);
                if m.on_screen == 0 {
                    let c = &mut w.chars.list[who];
                    c.npc.move_speed = ((c.npc.move_speed as i32) << 1) as i16;
                    if m.count > 60 {
                        m.count = 0;
                        if roll(w, 10) > 4 && m.distance_to_harry > q12(4.0) {
                            m.horse = nearest_hidden_horse(w) as i16;
                            if m.horse != -1 {
                                both_to(&mut w.chars.list[who], m, RIDE);
                            }
                        } else {
                            step_out_of_sight(w, who, m);
                        }
                    }
                }
                if disarm_if_spent(w, who, m) {
                    return;
                }
            } else if m.walk_mode == CIRCLING {
                circle(w, who, m);
                if disarm_if_spent(w, who, m) {
                    return;
                }
            } else {
                walk_speed(&mut w.chars.list[who]);
            }
            m.heading_offset = 0;
        }
        AIM => {
            let c = &mut w.chars.list[who];
            start(&mut c.anim, &mut c.state_step, 2, false);
            c.npc.move_speed = 0;
        }
        FIRE => {
            let c = &mut w.chars.list[who];
            start(&mut c.anim, &mut c.state_step, 3, false);
            c.npc.move_speed = 0;
        }
        STRIKE => {
            let last = last_keyframe(w, t, anim(8, true));
            let c = &mut w.chars.list[who];
            c.npc.move_speed = 0;
            start(&mut c.anim, &mut c.state_step, 8, false);
            if c.anim.keyframe as i32 == last {
                lower_to(c, m, WALK);
            }
        }
        STAGGER => stagger(w, who, t, m),
        LOWER_GUN => {
            let c = &mut w.chars.list[who];
            start(&mut c.anim, &mut c.state_step, 10, false);
            c.npc.move_speed = 0;
        }
        JUMP_OFF => {
            let (first, last) = (first_keyframe(w, t, anim(11, true)), last_keyframe(w, t, anim(11, true)));
            let gravity = w.clock.gravity;
            let c = &mut w.chars.list[who];
            if c.state_step == 0 {
                at_last_keyframe(&mut c.anim, &mut c.state_step, anim(11, true), last);
            }
            if c.npc.move_speed != 0 {
                c.npc.move_speed = (c.npc.move_speed as i32 - q12(0.08)) as i16;
                if c.npc.move_speed < 0 {
                    c.npc.move_speed = 0;
                }
            }
            let keyframe = c.anim.keyframe as i32;
            if keyframe == last - 4 || keyframe == last - 5 {
                c.npc.move_speed = q12(0.6) as i16;
            }
            if keyframe <= last - 7 {
                c.position[1] = c.position[1].wrapping_add(gravity >> 2);
            } else if last - 4 >= keyframe {
                c.position[1] = c.position[1].wrapping_add(gravity >> 4);
            } else {
                c.position[1] = m.horse_height.wrapping_sub(q12(0.45));
            }
            if c.position[1] > 0 {
                c.position[1] = 0;
            }
            c.rotation[1] = horse_heading(m.horse as i32);
            if keyframe == first {
                lower_to(c, m, WALK);
            }
        }
        RIDE => {
            let (from, to) = (first_keyframe(w, t, 25), last_keyframe(w, t, 25));
            let horse = m.horse as i32;
            let heading = horse_heading(horse);
            let (sin, cos) = (maths::sin(&w.data, heading as i32), maths::cos(&w.data, heading as i32));
            let c = &mut w.chars.list[who];
            // Her first step on the horse puts her on it (the picture's mark: she did not walk there).
            c.placed |= c.state_step == 0;
            c.position[0] = HORSES_X[horse as usize].wrapping_add(CENTRE_X);
            c.position[1] = m.horse_height.wrapping_sub(q12(0.45));
            c.position[2] = HORSES_Z[horse as usize].wrapping_add(CENTRE_Z);
            c.rotation[1] = heading;
            let keyframe = c.anim.keyframe as i32;
            if keyframe >= from && to >= keyframe {
                c.shape.box_x = (sin.wrapping_mul(q12(-0.46)) >> 12) as i16;
                c.shape.box_z = (cos.wrapping_mul(q12(-0.46)) >> 12) as i16;
            }
            start(&mut c.anim, &mut c.state_step, 12, false);
            c.npc.move_speed = 0;
        }
        _ => {}
    }

    let dt = w.clock.delta_time;
    match m.upper_action {
        WALK => {
            start(&mut m.upper.anim, &mut m.upper.state_step, 1, false);
            follow_lower_body(&w.chars.list[who], m);
            if w.harry.health > 0 && m.walk_mode == TOWARD_HARRY {
                let state = w.harry.state;
                if m.distance_to_harry < q12(0.8) && (state > 50 || state < 47) {
                    if m.upper_action == WALK {
                        both_to(&mut w.chars.list[who], m, STRIKE);
                    }
                } else if m.time_on_screen >= q12(3.0) && (!shot_blocked(w, who, m) || state == 47 || state == 48) {
                    if m.distance_to_harry <= q12(4.0) {
                        lower_to(&mut w.chars.list[who], m, AIM);
                    }
                    m.upper_action = AIM;
                    m.upper.state_step = 0;
                }
            }
        }
        AIM => {
            if m.upper.state_step == 0 {
                w.chars.list[who].npc.frozen = 0;
                m.aim_wait = (w.random.next_15_bits() % q12(1.0)) as i16;
                start(&mut m.upper.anim, &mut m.upper.state_step, 2, false);
            }
            turn_to_harry(w, who);
            let c = &mut w.chars.list[who];
            c.npc.frozen = c.npc.frozen.wrapping_add(dt);
            find_hand(w, m);
            if m.upper.anim.keyframe >= 29 {
                models::swap_meshes(w, MONSTER_CYBIL, GUN_IN_HAND);
            }
            let last = last_keyframe(w, t, anim(2, true));
            let timer = w.chars.list[who].npc.frozen;
            if m.upper.anim.keyframe as i32 == last && (m.aim_wait as i32) < timer {
                if m.on_screen != 0 && !w.harry.frozen {
                    m.burst = 0;
                    m.upper_action = FIRE;
                    m.upper.state_step = 0;
                    if m.lower_action == AIM {
                        lower_to(&mut w.chars.list[who], m, FIRE);
                    }
                } else {
                    put_gun_down(&mut w.chars.list[who], m);
                }
            }
        }
        FIRE => {
            if m.upper.state_step == 0 {
                w.chars.list[who].npc.frozen = 0;
                m.time_on_screen = 0;
                m.shots_left = m.shots_left.wrapping_sub(1);
                m.burst = m.burst.wrapping_add(1);
                m.shot_wait = (w.random.next_15_bits() % q12(1.0)) as i16;
            }
            find_hand(w, m);
            let keyframe = m.upper.anim.keyframe as i32;
            let shot_start = first_keyframe(w, t, anim(3, true));
            if keyframe >= shot_start + 2 && shot_start + 4 >= keyframe && m.shot_hit == 0 {
                w.chars.list[who].attack.phase = 1;
                let heading = w.chars.list[who].rotation[1];
                gunfire::shot(w, SHOT, m.aim_pitch, heading, Shooter::Kind(MONSTER_CYBIL));
                if attack_harry(w, s, who, t, m, SHOT, m.aim_pitch) != -1 {
                    m.shot_hit = 1;
                    m.walk_mode = CIRCLING;
                }
            } else {
                w.chars.list[who].attack.phase = 0;
            }
            if m.upper.anim.keyframe as i32 >= shot_start + 4 {
                turn_to_harry(w, who);
            }
            let c = &mut w.chars.list[who];
            c.npc.frozen = c.npc.frozen.wrapping_add(dt);
            start(&mut m.upper.anim, &mut m.upper.state_step, 3, false);
            let last = last_keyframe(w, t, anim(3, true));
            if w.chars.list[who].anim.status & 1 != 0 && m.upper.anim.keyframe as i32 == last {
                if m.on_screen == 0 || m.shots_left == 0 || m.burst == 3 || m.shot_hit != 0 || shot_blocked(w, who, m) {
                    m.shot_hit = 0;
                    put_gun_down(&mut w.chars.list[who], m);
                } else if (m.shot_wait as i32).wrapping_add(q12(1.5)) < w.chars.list[who].npc.frozen {
                    m.upper.state_step = 0;
                    let c = &mut w.chars.list[who];
                    c.npc.frozen = 0;
                    if m.lower_action == FIRE {
                        c.state_step = 0;
                    }
                }
            }
        }
        STRIKE => {
            turn_to_harry(w, who);
            find_hand(w, m);
            start(&mut m.upper.anim, &mut m.upper.state_step, 8, false);
            attack_on_keyframes_170_to_172(&mut w.chars.list[who], m);
            if attack_harry(w, s, who, t, m, GUN_BLOW, LEVEL as i16) != -1 {
                blow_landed(w, s, who, m);
            }
            let keyframe = m.upper.anim.keyframe;
            if keyframe & 1 != 0 && keyframe as i32 == last_keyframe(w, t, anim(8, true)) {
                m.upper_action = WALK;
                m.upper.state_step = 0;
                m.sound_played = false;
            }
        }
        STAGGER => {
            stagger_upper(w, t, m);
            if m.upper.anim.keyframe as i32 == last_keyframe(w, t, anim(9, true)) && m.lower_action == RIDE {
                let c = &mut w.chars.list[who];
                both_to(c, m, JUMP_OFF);
                c.shape.box_z = 0;
                c.shape.box_x = 0;
            }
        }
        LOWER_GUN => {
            start(&mut m.upper.anim, &mut m.upper.state_step, 10, false);
            if m.upper.anim.status & 1 != 0 && m.upper.anim.keyframe < 209 {
                models::swap_meshes(w, MONSTER_CYBIL, NO_GUN_IN_HAND);
            }
            if m.upper.anim.keyframe as i32 == first_keyframe(w, t, m.upper.anim.status as i32) {
                m.upper_action = WALK;
                m.upper.state_step = 0;
                if m.lower_action == LOWER_GUN {
                    lower_to(&mut w.chars.list[who], m, WALK);
                }
            }
        }
        JUMP_OFF => {
            let (first, last) = (first_keyframe(w, t, anim(11, true)), last_keyframe(w, t, anim(11, true)));
            if m.upper.state_step == 0 {
                at_last_keyframe(&mut m.upper.anim, &mut m.upper.state_step, anim(11, true), last);
            }
            if m.upper.anim.keyframe as i32 == first {
                m.upper_action = WALK;
                m.upper.state_step = 0;
            }
        }
        RIDE => {
            let c = &mut w.chars.list[who];
            c.npc.frozen = c.npc.frozen.wrapping_add(dt);
            if c.state_step == 0 {
                let at = c.position;
                play_at(w, s, MOUNT_SOUND, at, QUARTER, 0);
            }
            start(&mut m.upper.anim, &mut m.upper.state_step, 12, false);
            let c = &mut w.chars.list[who];
            if c.npc.frozen >= q12(10.0) || m.time_on_screen >= q12(6.0) {
                both_to(c, m, JUMP_OFF);
                c.npc.frozen = 0;
            }
        }
        _ => {}
    }
}

/// The upper body follows the lower body's walk keyframe for keyframe while it walks.
fn follow_lower_body(c: &Character, m: &mut MonsterCybil) {
    if m.upper.anim.status as i32 == anim(1, true) {
        m.upper.anim.time = c.anim.time;
        m.upper.anim.keyframe = c.anim.keyframe;
    }
}

/// The upper body puts the gun down; the lower body too unless it walks.
fn put_gun_down(c: &mut Character, m: &mut MonsterCybil) {
    m.upper_action = LOWER_GUN;
    m.upper.state_step = 0;
    if m.lower_action != WALK {
        lower_to(c, m, LOWER_GUN);
    }
}

// ---- The fight unarmed ----------------------------------------------------------------------------------------------

/// The fight unarmed, both bodies (monster_cybil.rs:1196-1410).
fn fight_unarmed(w: &mut World, s: &mut Services<'_>, who: usize, t: usize, m: &mut MonsterCybil) {
    let dt = w.clock.delta_time;
    match m.lower_action {
        WALK => {
            let walk_first = first_keyframe(w, t, 3);
            {
                let c = &mut w.chars.list[who];
                if c.state_step == 0 {
                    at_fourth_keyframe(&mut c.anim, &mut c.state_step, 3, walk_first);
                }
            }
            avoid_walls(w, who, m);
            if w.harry.health > 0 && m.walk_mode == TOWARD_HARRY {
                w.chars.list[who].npc.move_speed = 0;
                if m.distance_to_harry > q12(0.6) {
                    turn_to_harry(w, who);
                }
                walk_speed(&mut w.chars.list[who]);
                if m.on_screen == 0 {
                    let c = &mut w.chars.list[who];
                    c.npc.move_speed = ((c.npc.move_speed as i32) << 1) as i16;
                    if m.count > 60 {
                        m.count = 0;
                        step_out_of_sight(w, who, m);
                    }
                }
                if post_nearer_than_harry(&w.chars.list[who], m) {
                    m.walk_time = m.walk_time.wrapping_add(dt);
                } else {
                    m.walk_time = 0;
                }
                if m.walk_time > q12(3.0) {
                    m.walk_mode = CIRCLING;
                    m.walk_time = 0;
                }
            } else if m.walk_mode == CIRCLING {
                circle(w, who, m);
            } else {
                walk_speed(&mut w.chars.list[who]);
            }
            m.heading_offset = 0;
        }
        LUNGE => {
            {
                let c = &mut w.chars.list[who];
                start(&mut c.anim, &mut c.state_step, 5, false);
            }
            turn_to_harry(w, who);
            let first = first_keyframe(w, t, anim(5, true));
            let c = &mut w.chars.list[who];
            if c.anim.keyframe as i32 >= first + 10 {
                c.npc.move_speed = q12(0.7) as i16;
            }
        }
        CHOKE => {
            let (mut x, mut z) = (0, 0);
            let harry_anim = (w.harry.anim.time, w.harry.anim.keyframe);
            {
                let c = &mut w.chars.list[who];
                start(&mut c.anim, &mut c.state_step, 6, false);
                hold_to_harrys_animation(&mut c.anim, harry_anim);
                c.npc.move_speed = 0;
            }
            let facing = (w.chars.list[who].rotation[1] as u16 as i32).wrapping_add(q12(1.5)) & 0xFFF;
            let state = w.harry.state;
            let reach = match state {
                32 => Some(q12(0.62)),
                33 => Some(q12(0.8)),
                _ => None,
            };
            if let Some(reach) = reach {
                x = w.harry.position[0].wrapping_add(maths::sin(&w.data, facing).wrapping_mul(reach) >> 12);
                z = w.harry.position[2].wrapping_add(maths::cos(&w.data, facing).wrapping_mul(reach) >> 12);
            }
            if state > 31 && state < 34 {
                let step = q12(1.0 / 128.0);
                let c = &mut w.chars.list[who];
                if x < c.position[0] {
                    c.position[0] = c.position[0].wrapping_sub(step);
                } else if c.position[0] < x {
                    c.position[0] = c.position[0].wrapping_add(step);
                }
                if z < c.position[2] {
                    c.position[2] = c.position[2].wrapping_sub(step);
                } else if c.position[2] < z {
                    c.position[2] = c.position[2].wrapping_add(step);
                }
            }
        }
        LET_GO => {
            let last = last_keyframe(w, t, anim(7, true));
            {
                let c = &mut w.chars.list[who];
                start(&mut c.anim, &mut c.state_step, 7, false);
            }
            if w.chars.list[who].anim.keyframe as i32 == last {
                let aside = (w.chars.list[who].rotation[1] as i32).wrapping_add(384);
                let (sin, cos) = (maths::sin(&w.data, aside), maths::cos(&w.data, aside));
                let c = &mut w.chars.list[who];
                lower_to(c, m, WALK);
                c.position[0] = c.position[0].wrapping_add(sin.wrapping_mul(q12(0.1)) >> 12);
                c.position[2] = c.position[2].wrapping_add(cos.wrapping_mul(q12(0.1)) >> 12);
            }
        }
        STRIKE => {
            let c = &mut w.chars.list[who];
            c.npc.move_speed = 0;
            start(&mut c.anim, &mut c.state_step, 8, false);
        }
        STAGGER => stagger(w, who, t, m),
        _ => {}
    }

    match m.upper_action {
        WALK => {
            if m.upper.state_step == 0 {
                let first = first_keyframe(w, t, 3);
                at_fourth_keyframe(&mut m.upper.anim, &mut m.upper.state_step, anim(1, true), first);
            }
            follow_lower_body(&w.chars.list[who], m);
            if w.harry.health > 0 && m.walk_mode == TOWARD_HARRY && m.distance_to_harry < q12(0.8) && m.count > 30 {
                let action = if roll(w, 8) >= 5 { STRIKE } else { LUNGE };
                if m.upper_action == WALK {
                    both_to(&mut w.chars.list[who], m, action);
                }
            }
        }
        LUNGE => {
            find_hand(w, m);
            start(&mut m.upper.anim, &mut m.upper.state_step, 5, false);
            let last = last_keyframe(w, t, anim(5, true));
            w.chars.list[who].attack.phase = (m.upper.anim.keyframe as i32 == last) as i16;
            let caught = attack_harry(w, s, who, t, m, GRAB, LEVEL as i16);
            if caught != -1 {
                w.harry.attacker = w.chars.list[who].spawn_point;
            }
            if m.upper.anim.keyframe as i32 == last {
                let action = if caught != -1 { CHOKE } else { LET_GO };
                let c = &mut w.chars.list[who];
                m.upper_action = action;
                m.lower_action = action;
                m.upper.state_step = 0;
                c.state_step = 0;
                c.npc.move_speed = 0;
                c.npc.frozen = 0;
            }
        }
        CHOKE => {
            start(&mut m.upper.anim, &mut m.upper.state_step, 6, false);
            hold_to_harrys_animation(&mut m.upper.anim, (w.harry.anim.time, w.harry.anim.keyframe));
            w.harry.damage = dt.wrapping_mul(4);
            if w.harry.attacker == -1 || w.harry.health <= 0 || w.harry.attack_received == -1 {
                m.upper_action = LET_GO;
                m.lower_action = LET_GO;
                m.upper.state_step = 0;
                w.chars.list[who].state_step = 0;
                w.harry.damage = 0;
            }
            if m.upper.anim.status & 1 != 0 {
                let keyframe = m.upper.anim.keyframe as i32;
                if keyframe == 101 {
                    m.choke_tilt = 0;
                } else {
                    let tilt = |k: i32| usize::try_from(k).ok().and_then(|k| CHOKE_TILTS.get(k)).copied().unwrap_or(0) as i32;
                    let (from, to) = (tilt(keyframe - 91), tilt(keyframe - 90));
                    let part = (m.upper.anim.time as u16 as i32) & 0xFFF;
                    m.choke_tilt = from.wrapping_add(to.wrapping_sub(from).wrapping_mul(part) / 4096) as i16;
                }
            }
        }
        LET_GO => {
            start(&mut m.upper.anim, &mut m.upper.state_step, 7, false);
            if m.upper.anim.keyframe as i32 == last_keyframe(w, t, anim(7, true)) {
                m.upper_action = WALK;
                m.upper.state_step = 0;
                m.count = 0;
                m.walk_mode = CIRCLING;
            }
        }
        STRIKE => {
            turn_to_harry(w, who);
            find_hand(w, m);
            start(&mut m.upper.anim, &mut m.upper.state_step, 8, false);
            attack_on_keyframes_170_to_172(&mut w.chars.list[who], m);
            if attack_harry(w, s, who, t, m, BLOW, LEVEL as i16) != -1 {
                blow_landed(w, s, who, m);
            }
            let keyframe = m.upper.anim.keyframe;
            if keyframe & 1 != 0 && keyframe as i32 == last_keyframe(w, t, anim(8, true)) {
                both_to(&mut w.chars.list[who], m, WALK);
                m.sound_played = false;
            }
        }
        STAGGER => stagger_upper(w, t, m),
        RIDE => start(&mut m.upper.anim, &mut m.upper.state_step, 12, false),
        _ => {}
    }
}

/// While a body plays its animation it is held to Harry's choke animation (832 keyframes before it).
fn hold_to_harrys_animation(a: &mut ModelAnim, harry: (i32, i16)) {
    if a.status & 1 != 0 {
        a.time = harry.0.wrapping_sub(q12(832.0));
        a.keyframe = (harry.1 as i32 - 832) as i16;
    }
}

// ---- Staggering, walking, the spots round the merry-go-round --------------------------------------------------------

/// The lower body staggers: pushed back at 1.5 m/s on its first step, slowing by 0.4 a frame, then walks again at the
/// animation's end (monster_cybil.rs:1429-1450).
fn stagger(w: &mut World, who: usize, t: usize, m: &mut MonsterCybil) {
    let last = last_keyframe(w, t, anim(9, true));
    let c = &mut w.chars.list[who];
    if c.npc.move_speed != 0 {
        c.npc.move_speed = (c.npc.move_speed as i32 - q12(0.4)) as i16;
        if c.npc.move_speed < 0 {
            c.npc.move_speed = 0;
        }
    }
    if c.state_step == 0 {
        c.npc.move_speed = q12(1.5) as i16;
        start(&mut c.anim, &mut c.state_step, 9, false);
    }
    if c.anim.keyframe as i32 == last {
        m.lower_action = WALK;
        c.state_step = 0;
        m.heading_offset = 0;
    }
}

/// The upper body staggers, then walks again at the animation's end.
fn stagger_upper(w: &World, t: usize, m: &mut MonsterCybil) {
    start(&mut m.upper.anim, &mut m.upper.state_step, 9, false);
    if m.upper.anim.keyframe as i32 == last_keyframe(w, t, anim(9, true)) {
        m.upper_action = WALK;
        m.upper.state_step = 0;
    }
}

/// Turns her toward Harry by up to 11.3 degrees.
fn turn_to_harry(w: &mut World, who: usize) {
    let harry = w.harry.position;
    let c = &mut w.chars.list[who];
    let to_harry = maths::atan2(harry[0].wrapping_sub(c.position[0]) >> 4, harry[2].wrapping_sub(c.position[2]) >> 4);
    let to_harry = (to_harry.wrapping_add(4096) & 0xFFF) as i16;
    let turn = maths::shortest_turn(c.rotation[1] as i32, to_harry as i32);
    turn_toward(c, to_harry, turn, 128);
}

/// Turns her to `heading` when `turn` is under `most`, else by `most` its way.
fn turn_toward(c: &mut Character, heading: i16, turn: i32, most: i32) {
    if turn.abs() < most {
        c.rotation[1] = heading;
    } else if turn > 0 {
        c.rotation[1] = (c.rotation[1] as i32 + most) as i16;
    } else {
        c.rotation[1] = (c.rotation[1] as i32 - most) as i16;
    }
}

/// Whether her shot would be blocked: a ray from her hand along her aim as far as the shot reaches hits something that is not a
/// character (monster_cybil.rs:1505-1517).
fn shot_blocked(w: &mut World, who: usize, m: &MonsterCybil) -> bool {
    let reach = w.data.tables3d.attack_kinds[SHOT as usize].reach as i32;
    let pitch = m.aim_pitch as i32;
    let heading = w.chars.list[who].rotation[1] as i32;
    let level = reach.wrapping_mul(maths::sin(&w.data, pitch)) >> 12;
    let along = [
        level.wrapping_mul(maths::sin(&w.data, heading)) >> 12,
        reach.wrapping_mul(maths::cos(&w.data, pitch)) >> 12,
        level.wrapping_mul(maths::cos(&w.data, heading)) >> 12,
    ];
    let hand = m.hand;
    let hit = with_space(w, |physics, space, _| physics.trace_from_character(space, hand, along, Some(who)));
    hit.hit && hit.character.is_none()
}

/// The horse out of sight nearest to Harry (within 20 m), -1 none.
fn nearest_hidden_horse(w: &World) -> i32 {
    let mut nearest = q12(20.0);
    let mut found = -1;
    for i in 0..10 {
        let at = [HORSES_X[i].wrapping_add(CENTRE_X), q12(-0.5), HORSES_Z[i].wrapping_add(CENTRE_Z)];
        if on_screen(w, at) {
            continue;
        }
        let distance = length_q8(w.harry.position[0].wrapping_sub(at[0]), w.harry.position[2].wrapping_sub(at[2]));
        if distance < nearest {
            nearest = distance;
            found = i as i32;
        }
    }
    found
}

/// Steps her to a spot out of sight round the merry-go-round, on the ring by Harry's distance from its centre (the outer beyond
/// 6.5 m, the middle beyond 3.2 m, else the inner), the one nearest to Harry within 20 m, when it is nearer to him than she is,
/// and turns her to him (the game means the nearest, its bound is never lowered: the bug fixed here). She is placed there, not
/// walked: marked for the picture (`Character::placed`).
fn step_out_of_sight(w: &mut World, who: usize, m: &MonsterCybil) {
    let harry = w.harry.position;
    let from_centre = length_q8(harry[0].wrapping_sub(CENTRE_X), harry[2].wrapping_sub(CENTRE_Z));
    let spots: &[[i32; 2]] = if from_centre > q12(6.5) {
        &RING_OUTER
    } else if from_centre > q12(3.2) {
        &RING_MIDDLE
    } else {
        &RING_INNER
    };
    let mut nearest = q12(20.0);
    let mut found = None;
    for (i, spot) in spots.iter().enumerate() {
        let at = [spot[0].wrapping_add(CENTRE_X), 0, spot[1].wrapping_add(CENTRE_Z)];
        if !on_screen(w, at) {
            let distance = length_q8(harry[0].wrapping_sub(at[0]), harry[2].wrapping_sub(at[2]));
            if distance < nearest {
                nearest = distance;
                found = Some(i);
            }
        }
    }
    let Some(found) = found else { return };
    if nearest < m.distance_to_harry {
        let c = &mut w.chars.list[who];
        c.position[0] = spots[found][0].wrapping_add(CENTRE_X);
        c.position[2] = spots[found][1].wrapping_add(CENTRE_Z);
        c.placed = true;
        turn_to_harry(w, who);
    }
}

/// Whether, with Harry within 2 m, one of the posts is nearer to her than Harry is.
fn post_nearer_than_harry(c: &Character, m: &MonsterCybil) -> bool {
    if m.distance_to_harry > q12(2.0) {
        return false;
    }
    let x = c.position[0].wrapping_sub(CENTRE_X);
    let z = c.position[2].wrapping_sub(CENTRE_Z);
    let nearest = (0..10).map(|i| length_q8(POSTS_X[i].wrapping_sub(x), POSTS_Z[i].wrapping_sub(z))).fold(q12(6.0), i32::min);
    nearest < m.distance_to_harry
}

/// She circles the centre: heading at random to one side or the other of the line from it (90 degrees off it unarmed, 45 or 135
/// armed), turning by up to 5.6 degrees, with a random sway of as much, at her circling speed; after 5 seconds she walks toward
/// Harry again (monster_cybil.rs:1635-1665).
fn circle(w: &mut World, who: usize, m: &mut MonsterCybil) {
    let dt = w.clock.delta_time;
    let unarmed = w.chars.list[who].npc.control_state == UNARMED;
    let side = (w.random.next_15_bits() & 1) * 2048 - if unarmed { 1024 } else { 512 };
    let c = &mut w.chars.list[who];
    let from_centre = maths::atan2(c.position[0].wrapping_sub(CENTRE_X) >> 4, c.position[2].wrapping_sub(CENTRE_Z) >> 4);
    let heading = (side.wrapping_add(from_centre).wrapping_add(4096) & 0xFFF) as i16;
    if c.anim.status as i32 == anim(1, true) && (0..=23).contains(&c.anim.keyframe) {
        c.npc.move_speed = CIRCLING_SPEEDS[c.anim.keyframe as usize];
    }
    let turn = maths::shortest_turn(c.rotation[1] as i32, heading as i32);
    turn_toward(c, heading, turn, 64);
    let sway = w.random.next_15_bits() % 128 - 64;
    let c = &mut w.chars.list[who];
    c.rotation[1] = (c.rotation[1] as i32).wrapping_add(sway) as i16;
    m.walk_time = m.walk_time.wrapping_add(dt);
    if m.walk_time > q12(5.0) {
        m.walk_mode = TOWARD_HARRY;
        m.walk_time = 0;
    }
}

/// She turns away from walls: with a wall within 0.3 m ahead she turns right or left (at random) by 135 degrees' worth of steps of
/// 2.8 degrees a frame at 30 frames a second, her facing turning for the first 90 (monster_cybil.rs:1672-1716).
fn avoid_walls(w: &mut World, who: usize, m: &mut MonsterCybil) {
    let dt = w.clock.delta_time;
    match m.walk_mode {
        TURN_RIGHT => {
            m.count = (m.count as i32).wrapping_add(pace(32, dt)) as i16;
            m.count = m.count.clamp(0, 1536);
            let c = &mut w.chars.list[who];
            let mut heading = c.rotation[1] as i32;
            if m.count < 1024 {
                heading = heading.wrapping_add(pace(32, dt));
            }
            c.rotation[1] = heading as i16;
            if m.count == 1536 {
                m.count = 0;
                m.walk_mode = TOWARD_HARRY;
            }
        }
        TURN_LEFT => {
            m.count = (m.count as i32).wrapping_sub(pace(32, dt)) as i16;
            m.count = m.count.clamp(-1536, 0);
            let c = &mut w.chars.list[who];
            let mut heading = c.rotation[1] as i32;
            if m.count > -1024 {
                heading = heading.wrapping_sub(pace(32, dt));
            }
            c.rotation[1] = heading as i16;
            if m.count == -1536 {
                m.count = 0;
                m.walk_mode = TOWARD_HARRY;
            }
        }
        _ => {
            let c = &w.chars.list[who];
            let from = c.position;
            let turn = c.rotation[1] as i32;
            let to = [
                c.position[0].wrapping_add(maths::sin(&w.data, turn).wrapping_mul(q12(0.3)) >> 12),
                from[1],
                c.position[2].wrapping_add(maths::cos(&w.data, turn).wrapping_mul(q12(0.3)) >> 12),
            ];
            let hit = with_space(w, |physics, space, _| physics.trace_to(space, from, to));
            if hit.hit {
                m.walk_mode = (w.random.next_15_bits() & 1) as u8 + TURN_RIGHT;
                m.count = 0;
            }
        }
    }
}

// ---- Her bones' poses -----------------------------------------------------------------------------------------------

/// Her bones' poses on top of her animations: on a horse her body shifted; putting the gun down, her arm back to level (half the
/// aim's speed going down); drawing and firing, her arm aimed at Harry's chest at 2.8 degrees a frame at 30 frames a second going
/// up; choking Harry, her body tilted with the choke (monster_cybil.rs:1727-1775).
fn pose_bones(w: &mut World, m: &mut MonsterCybil) {
    let step = pace(32, w.clock.delta_time);
    let harry = w.harry.position;
    let eyes = w.harry.shape.eyes as i32;
    let World { data, chars, .. } = w;
    let Some(model) = chars.models.kind_mut(MONSTER_CYBIL) else { return };
    let bones = &mut model.bones;
    bones.fit(GUN_ARM + 1);
    match m.upper_action {
        STAGGER | JUMP_OFF => {
            let hold = m.lower_action == RIDE || (m.lower_action == JUMP_OFF && m.upper.anim.status as i32 == anim(9, true));
            if hold {
                bones.list[BODY].local.translation = RIDING_SHIFT;
            }
        }
        LOWER_GUN => {
            let half = step >> 1;
            if half >= m.aim_pitch as i32 - LEVEL {
                if m.aim_pitch as i32 - LEVEL >= -half {
                    m.aim_pitch = LEVEL as i16;
                } else {
                    m.aim_pitch = (m.aim_pitch as i32).wrapping_add(half) as i16;
                }
            } else {
                m.aim_pitch = (m.aim_pitch as i32).wrapping_sub(step) as i16;
            }
            let arm = &mut bones.list[GUN_ARM].local;
            arm.rotation = maths::rotate_z(data, &arm.rotation, m.aim_pitch as i32 - LEVEL);
        }
        AIM | FIRE => {
            let (x, z) = (harry[0].wrapping_sub(m.hand[0]) >> 4, harry[2].wrapping_sub(m.hand[2]) >> 4);
            let level = maths::sqrt(x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z)) as u32) as i32;
            let up = harry[1].wrapping_add(eyes).wrapping_sub(m.hand[1]) >> 4;
            let to_harry = maths::atan2(level, up) as i16;
            if (to_harry as i32).wrapping_add(step) < m.aim_pitch as i32 {
                m.aim_pitch = (m.aim_pitch as i32).wrapping_sub(step) as i16;
            } else {
                m.aim_pitch = to_harry;
            }
            let arm = &mut bones.list[GUN_ARM].local;
            arm.rotation = maths::rotate_z(data, &arm.rotation, m.aim_pitch as i32 - LEVEL);
        }
        CHOKE => bones.turn(data, BODY, 0, 0, -(m.choke_tilt as i32)),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
