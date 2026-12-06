// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The grey children (decisions STALKER, STALKERHOME, STALKERDATA, DIFFICULTY, HARRYTABLES): the small shadows that
//! crawl after Harry in the alley and the school, lunge at him with a claw and grab him. One rule for the nine places
//! that hold a copy of the game's code; what the copies do differently is `PlaceRules`, by place (their code compared
//! on the player's disc, instruction for instruction): map0_s00's chase is control state 2, everywhere else 3.
//!
//! Each frame (`update`): the difficulty's numbers; set up when new; unless dormant, the frame's hits taken, the
//! control state run (prowl, chase, lunge, grab, recoil, lie knocked down, get up, die) and the move made (frames that
//! take time); its animation played with the claw's attack window and its head turned toward Harry; its collision
//! shape from its animation's keyframes; its queued cry.
//!
//! Each grey child's own values are its `Stalker` (its character's kind state, `KindState::Stalker`); its attack is
//! combat's (`Character`'s field `attack`). What the map's grey children share is the `Pack` (`Chars`' field `stalkers`): where they expect
//! Harry to be (from his last five frames, measured once a frame by the first of them to run: music flag 16 marks it,
//! cleared when a tick starts) and their group flags (one holds Harry, one attacks). Their anim table is the running
//! map's table named `stalker`, shared and written as they play; their collision shapes are the running map's
//! converted keyframe tables (`stalker_shapes`).
//!
//! Facts: the translation's actor/enemy/stalker.rs:40-1840, gfx/chara_model.rs:288-295 (the head's mesh swap). The
//! helpers every kind shares are `chars::enemy`'s and `physics::movement`'s.

use engine::Services;
use engine::named::Value;

use super::enemy::{anim, approach, box_on_screen, length_xz, q12, roll, set_animation, set_shape, this_frame};
use super::{Character, KindState, NO_RADIO_STATIC, mark_enemy_killed, npc, with_space};
use crate::anim::skeleton::END;
use crate::anim::{self, Duration, Pose};
use crate::combat;
use crate::effects::blood::{self, Who};
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::maths::{self, Transform, Vector, wrap_signed};
use crate::physics::movement::{blend_shape, harry_noticed, move_character, turn_shape_offsets};
use crate::physics::{STATE_IGNORE, STATE_NPC};
use crate::play::SESSION_MENU;
use crate::records::maps::{ShapeKeyframe, StalkerShapes};
use crate::sound::requests;
use crate::{GameData, World};

/// What the places' copies of its code do differently (the game's own switches). Its chase is control state 2 in
/// map0_s00 (state 3 does nothing there), state 3 everywhere else (state 2 does nothing); it sees less far in the fog's
/// school, map1_s00 and map1_s01; in map6_s03 it has half as much health again but on easy, and makes no radio static;
/// and in map5_s02 and map7_s02, dead, it spills no blood and fades away over four seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PlaceRules {
    chase_in_2: bool,
    short_sighted: bool,
    tougher: bool,
    fades: bool,
}

impl PlaceRules {
    fn of(map: &str) -> PlaceRules {
        match map {
            "map0_s00" => PlaceRules { chase_in_2: true, ..PlaceRules::default() },
            "map1_s00" | "map1_s01" => PlaceRules { short_sighted: true, ..PlaceRules::default() },
            "map6_s03" => PlaceRules { tougher: true, ..PlaceRules::default() },
            "map5_s02" | "map7_s02" => PlaceRules { fades: true, ..PlaceRules::default() },
            _ => PlaceRules::default(),
        }
    }
}

/// Its name among the running map's characters.
const CHARACTER: &str = "stalker";

/// Its table among the running map's anim tables.
fn table(w: &World) -> usize {
    npc::table_named(w, CHARACTER).unwrap_or_else(|| panic!("the running map {} holds no grey children", w.map.name))
}

/// A grey child's own values: its flags; its own step this frame (x, z: a lunge's or a fall's slide); where it last
/// knew Harry to be or wanders around; the control states' timer (4096ths of a second); the keyframes an animation
/// change blends from and to (the first also holds an anim status); the heading it turns to; the cry playing or queued,
/// the time into its hold of Harry, the cry's timer and priority (0 none, 2 a call, 3 a cry of pain); the damage taken
/// lately, the health it heals back to, its head's turn toward Harry, how long it has hunted him out of sight; and its
/// attack's height above its feet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stalker {
    pub flags: i16,
    pub step_x: i16,
    pub step_z: i16,
    pub target_x: i32,
    pub target_z: i32,
    pub timer: i32,
    pub from_keyframe: i16,
    pub to_keyframe: i16,
    pub target_heading: i16,
    pub sound: i16,
    pub hold_time: i32,
    pub sound_timer: u16,
    pub sound_priority: u8,
    pub recent_damage: i32,
    pub max_health: i32,
    pub head_turn: i16,
    pub hunt_timer: u16,
    pub attack_height: i16,
}

/// A grey child's values before it is first set up: all cleared.
const CLEARED: Stalker = Stalker {
    flags: 0,
    step_x: 0,
    step_z: 0,
    target_x: 0,
    target_z: 0,
    timer: 0,
    from_keyframe: 0,
    to_keyframe: 0,
    target_heading: 0,
    sound: 0,
    hold_time: 0,
    sound_timer: 0,
    sound_priority: 0,
    recent_damage: 0,
    max_health: 0,
    head_turn: 0,
    hunt_timer: 0,
    attack_height: 0,
};

impl Character {
    /// Its grey child's values (all cleared while it has none yet).
    pub(crate) fn st(&self) -> &Stalker {
        match &self.kind_state {
            KindState::Stalker(st) => st,
            _ => &CLEARED,
        }
    }

    /// Its grey child's values to change (made, all cleared, when it has none yet: a new character's kind state is
    /// none until its kind's code first keeps a value).
    pub(crate) fn st_mut(&mut self) -> &mut Stalker {
        if !matches!(self.kind_state, KindState::Stalker(_)) {
            self.kind_state = KindState::Stalker(CLEARED);
        }
        match &mut self.kind_state {
            KindState::Stalker(st) => st,
            _ => unreachable!("made a grey child's just above"),
        }
    }
}

impl Stalker {
    fn has(&self, flag: i16) -> bool {
        self.flags & flag != 0
    }

    fn raise(&mut self, flag: i16) {
        self.flags |= flag;
    }

    fn lower(&mut self, flag: i16) {
        self.flags &= !flag;
    }
}

/// What the map's grey children share: where they expect Harry to be (x, z); his last five frames' speeds (4.12 metres
/// a second) and headings, newest first; where he was last frame (x, z); how many frames are measured (up to 5); the
/// group flags (`HOLDING`, `ATTACKING`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pack {
    pub ahead: [i32; 2],
    pub speeds: [i32; 5],
    pub headings: [u16; 5],
    pub last: [i32; 2],
    pub frames: u8,
    pub group_flags: u16,
}

/// A grey child's values on the named line (`stalker.<value>`).
pub(super) fn named(st: &Stalker, put: &mut dyn FnMut(&str, Value)) {
    for (name, n) in [
        ("stalker.flags", st.flags as i64),
        ("stalker.step_x", st.step_x as i64),
        ("stalker.step_z", st.step_z as i64),
        ("stalker.target_x", st.target_x as i64),
        ("stalker.target_z", st.target_z as i64),
        ("stalker.timer", st.timer as i64),
        ("stalker.from_keyframe", st.from_keyframe as i64),
        ("stalker.to_keyframe", st.to_keyframe as i64),
        ("stalker.target_heading", st.target_heading as i64),
        ("stalker.sound", st.sound as i64),
        ("stalker.hold_time", st.hold_time as i64),
        ("stalker.sound_timer", st.sound_timer as i64),
        ("stalker.sound_priority", st.sound_priority as i64),
        ("stalker.recent_damage", st.recent_damage as i64),
        ("stalker.max_health", st.max_health as i64),
        ("stalker.head_turn", st.head_turn as i64),
        ("stalker.hunt_timer", st.hunt_timer as i64),
        ("stalker.attack_height", st.attack_height as i64),
    ] {
        put(name, Value::Int(n));
    }
}

/// What the map's grey children share, on the named line (`stalkers.<value>`).
pub(super) fn named_pack(p: &Pack, put: &mut dyn FnMut(String, Value)) {
    let ints = |xs: &[i64]| Value::List(xs.iter().map(|&n| Value::Int(n)).collect());
    put("stalkers.ahead".into(), ints(&p.ahead.map(|x| x as i64)));
    put("stalkers.speeds".into(), ints(&p.speeds.map(|x| x as i64)));
    put("stalkers.headings".into(), ints(&p.headings.map(|x| x as i64)));
    put("stalkers.last".into(), ints(&p.last.map(|x| x as i64)));
    put("stalkers.frames".into(), Value::Int(p.frames as i64));
    put("stalkers.group_flags".into(), Value::Int(p.group_flags as i64));
}

/// Its flags: it knows Harry is around; its chase is control state 2; bold (it lunges more often than it grabs); it
/// has picked a heading to wander to; it turned from a wall; it holds Harry; knocked down; getting up; falling; dead
/// and fading; it has noticed Harry (and called out); passive (it crawls about slowly until Harry comes near); unseen
/// and far, it turns at once (and moves faster); a hit pushes it back; its scripted death has cried.
const ALERT: i16 = 1 << 0;
const CHASES_IN_2: i16 = 1 << 1;
const BOLD: i16 = 1 << 2;
const WANDER_HEADING: i16 = 1 << 3;
const AVOIDING_WALL: i16 = 1 << 4;
const HOLDING_HARRY: i16 = 1 << 5;
const DOWN: i16 = 1 << 6;
const GETTING_UP: i16 = 1 << 7;
const AIRBORNE: i16 = 1 << 8;
const FADING: i16 = 1 << 9;
const HUNTING: i16 = 1 << 10;
const PASSIVE: i16 = 1 << 11;
const WARP_TURN: i16 = 1 << 12;
const KNOCKED_BACK: i16 = 1 << 13;
const DEATH_CRY: i16 = 1 << 14;

/// Its control states: none (to be set up), dormant (not updated), the chase, stalking (nothing in this map), prowling,
/// lunging, grabbing, recoiling, getting up, knocked down, dying, two scripted poses, a scripted death.
pub const NONE: u8 = 0;
pub const DORMANT: u8 = 1;
pub const STALK_FIRST: u8 = 2;
pub const STALK: u8 = 3;
pub const PROWL: u8 = 4;
pub const LUNGE: u8 = 5;
pub const GRAB: u8 = 6;
pub const RECOIL: u8 = 7;
pub const GET_UP: u8 = 8;
pub const KNOCKED_DOWN: u8 = 9;
pub const DYING: u8 = 10;
pub const POSE_11: u8 = 11;
pub const POSE_12: u8 = 12;
pub const SCRIPTED_DEATH: u8 = 13;

/// Character flags: targeted after the others, hit, set while dormant.
const TARGET_LAST: i16 = 2;
const HIT: i16 = 4;
const FLAG_16: i16 = 16;

/// The difficulty that is easy.
const EASY: i32 = -1;

/// The grey children's group flags: one holds Harry, one lunges or grabs.
const HOLDING: u16 = 1;
const ATTACKING: u16 = 2;

/// The music flag marking the prediction of Harry's move made this tick.
const PREDICTED: u32 = 16;

/// The sounds: a call when it notices Harry, its attack, its cry of pain, its grab.
const SFX_CALL: i32 = 1363;
const SFX_ATTACK: i32 = 1364;
const SFX_PAIN: i32 = 1365;
const SFX_GRAB: i32 = 1366;

/// What the heading searches give when no heading is clear.
const NO_CLEAR_HEADING: i16 = 4096;

/// Its attacks: the claw, the grab; the held grab's damage is attack kind 50's.
const CLAW: i32 = 48;
const GRAB_ATTACK: i32 = 49;
const HELD_GRAB: usize = 50;

/// Where its scripted death spills its blood (140.39, -0.55, 22.76 metres, the same in every copy), and on whom: the character at
/// place 1, in blood kind 3, amount 3.
const DEATH_POINT: [i32; 3] = [575_037, -2252, 93_224];
const DEATH_BLEEDER: usize = 1;

/// The kind its head's mesh is swapped for, and its parts: the head's variant 2 hides part 5 and shows part 6.
const STALKER_KIND: i32 = 7;
const HEAD_HIDDEN: [i8; 2] = [5, END];
const HEAD_SHOWN: [i8; 2] = [6, END];

/// Its bones: the head, the claw; the claw's tip from the claw's bone (1/256 metre).
const HEAD_BONE: usize = 3;
const CLAW_BONE: usize = 6;
const CLAW_TIP: Vector = [-5, 33, 37];

/// Angles (4096 a turn): 30 degrees (as the game rounds it), 45, 60, 90, 180.
const DEG_30: i32 = 341;
const DEG_45: i32 = 512;
const DEG_60: i32 = 682;
const DEG_90: i32 = 1024;
const DEG_180: i32 = 2048;

/// The difficulty's numbers (4.12): its health at spawn, the health under which a hit knocks it down, what it heals a
/// second, the damage taken lately that knocks it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Numbers {
    full_health: i32,
    knockdown_health: i32,
    healing: i32,
    flinch_damage: i32,
}

impl Numbers {
    /// Normal: 350, 100, 3, 50; easy: 350, 100, 0, 35; hard: 600, 180, 6, 100 (stalker.rs:327-331).
    fn of(difficulty: i32) -> Numbers {
        let n = |h: i32, k: i32, heal: i32, f: i32| Numbers { full_health: h, knockdown_health: k, healing: heal, flinch_damage: f };
        match difficulty {
            0 => n(1_433_600, 409_600, 12_288, 204_800),
            -1 => n(1_433_600, 409_600, 0, 143_360),
            _ => n(2_457_600, 737_280, 24_576, 409_600),
        }
    }
}

/// A grey child's frame (stalker.rs:325-352): the difficulty's numbers; set up when new; unless dormant, the frame's
/// damage, its control state and its move (frames that take time), its animation, its collision shape, its cries (frames
/// that take time); never turning at once past the frame.
pub fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    let numbers = Numbers::of(w.save.difficulty);
    if w.chars.list[who].control_state == NONE {
        init(w, who, numbers);
    }
    if w.chars.list[who].control_state != DORMANT {
        if w.clock.delta_time != 0 {
            take_damage(w, s, who, numbers);
            control(w, s, who, numbers);
            move_step(w, who);
        }
        animate(w, who);
        update_shape(w, who);
        if w.clock.delta_time != 0 {
            update_sounds(w, s, who);
        }
        w.chars.list[who].st_mut().lower(WARP_TURN);
    }
}

/// Set up by its spawn's state step (stalker.rs:359-449): 3, 8 and 11 prowl (3 and 11 alert, 11 bold); 7 prowls
/// passively; 6 chases, alert; 5 is dormant; 9 and 10 the scripted poses; 17 the scripted death. Full health, standing
/// still, crawling (animation 30 from keyframe 477), its cry none, its target where it is, no damage.
fn init(w: &mut World, who: usize, numbers: Numbers) {
    let (place, difficulty) = (PlaceRules::of(&w.map.name), w.save.difficulty);
    let c = &mut w.chars.list[who];
    // Its properties cleared; its attack's height is its collision box's, kept.
    *c.st_mut() = Stalker { attack_height: c.st().attack_height, ..Stalker::default() };
    c.health = numbers.full_health;
    if place.tougher && difficulty != EASY {
        c.health = ((numbers.full_health as i64 * 6144) >> 12) as i32;
    }
    c.move_speed = 0;
    c.fall_speed = 0;
    c.rotation[2] = 0;
    c.rotation[0] = 0;
    set_animation(c, anim(30, true), 477);
    c.heading = c.rotation[1];
    match c.state_step {
        step @ (3 | 8 | 11) => {
            if step == 11 {
                c.st_mut().raise(BOLD);
            }
            if step != 8 {
                c.st_mut().timer = 10_240;
                c.st_mut().raise(ALERT);
            }
            c.control_state = PROWL;
            c.shape.state = STATE_NPC;
        }
        7 => {
            c.control_state = PROWL;
            c.st_mut().raise(PASSIVE);
            c.shape.state = STATE_NPC;
        }
        6 => {
            c.control_state = STALK_FIRST;
            c.flags |= HIT;
            c.st_mut().timer = 4096;
            c.st_mut().raise(ALERT | CHASES_IN_2);
            c.shape.state = STATE_NPC;
            c.flags &= !FLAG_16;
        }
        5 => {
            c.control_state = DORMANT;
            c.shape.state = STATE_IGNORE;
            c.flags |= FLAG_16;
        }
        9 => {
            c.control_state = POSE_12;
            set_animation(c, anim(27, true), 427);
            c.st_mut().raise(ALERT);
            c.shape.state = STATE_NPC;
        }
        10 => {
            c.control_state = POSE_11;
            set_animation(c, anim(28, true), 443);
            c.shape.state = STATE_NPC;
        }
        17 => {
            c.control_state = SCRIPTED_DEATH;
            set_animation(c, anim(14, true), 176);
            c.shape.state = STATE_IGNORE;
        }
        _ => {}
    }
    c.state_step = 0;
    c.st_mut().sound = -1;
    c.st_mut().target_x = c.position[0];
    c.st_mut().target_z = c.position[2];
    c.st_mut().max_health = c.health;
    c.damage = 0;
    c.push = [0; 3];
    if place.tougher {
        c.flags |= NO_RADIO_STATIC;
    }
}

// ---- Small helpers ----------------------------------------------------------------------------------------------------

/// The square root of a value the game holds in 32 bits.
fn sqrt(v: i32) -> i32 {
    maths::sqrt(v as u32) as i32
}

/// Its distance to (`x`, `z`) on the ground.
fn distance_to(c: &Character, x: i32, z: i32) -> i32 {
    length_xz(x.wrapping_sub(c.position[0]), z.wrapping_sub(c.position[2]))
}

/// The heading toward (`x`, `z`).
fn heading_to(c: &Character, x: i32, z: i32) -> i32 {
    maths::atan2(x.wrapping_sub(c.position[0]), z.wrapping_sub(c.position[2]))
}

/// How far it has to turn to face (`x`, `z`), -180 to 180 degrees.
fn turn_to(c: &Character, x: i32, z: i32) -> i16 {
    wrap_signed(heading_to(c, x, z).wrapping_sub(c.rotation[1] as i32)) as i16
}

/// It turned this frame at `rate` (4096 a turn a second) to the side of `turn`.
fn turn(c: &mut Character, delta_time: i32, turn: i16, rate: i32) {
    let step = this_frame(delta_time, rate) as i16;
    c.rotation[1] = if turn > 0 { c.rotation[1].wrapping_add(step) } else { c.rotation[1].wrapping_sub(step) };
}

fn abs16(angle: i16) -> i32 {
    (angle as i32).abs()
}

/// Its own step this frame: `distance` along `heading`.
fn set_step(data: &GameData, st: &mut Stalker, distance: i32, heading: i32) {
    st.step_x = (distance.wrapping_mul(maths::sin(data, heading)) >> 12) as i16;
    st.step_z = (distance.wrapping_mul(maths::cos(data, heading)) >> 12) as i16;
}

/// The room's light: its dark and flashlight flags.
fn light(w: &World) -> u8 {
    w.environment.current.preset.flags & (DARK | FLASHLIGHT_ALLOWED)
}

/// Whether the grey child at `who` sees Harry (physics' sight, by the room's light).
fn sees_harry(w: &mut World, who: usize, sharpness: i32, base_range: i32, range_step: i32) -> bool {
    let light = w.environment.current.preset.flags as i32;
    with_space(w, |physics, space, _| physics.sees_harry(space, who, sharpness, base_range, range_step, light))
}

/// Whether a wall stands between the grey child at `who` and Harry.
fn wall_between(w: &mut World, who: usize) -> bool {
    let harry = w.chars.list.len();
    with_space(w, |physics, space, _| physics.wall_between(space, who, harry))
}

// ---- Its frame ----------------------------------------------------------------------------------------------------------

/// The frame's hits (stalker.rs:464-628): the damage taken lately wears off (20 a second); a hit makes it cry out
/// (none while it holds Harry); alive, it heals up to its maximum (which every hit lowers by a quarter of the damage).
/// A hit makes it alert and hunting, pushes it back (the push plus an eighth of its own move; slower while down), and
/// when it has taken the flinch damage lately (or, standing, dropped under the knock-down health), it recoils or falls
/// into the fall that matches what it was doing. Its damage and push cleared.
fn take_damage(w: &mut World, s: &mut Services<'_>, who: usize, numbers: Numbers) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    let recent = c.st().recent_damage.wrapping_sub(this_frame(delta_time, 81_920));
    c.st_mut().recent_damage = if recent > 0 { recent } else { 0 };
    if c.damage > 0 && c.health > 0 {
        cry(w, s, who, SFX_PAIN);
    }
    let data = w.data.clone();
    let (harry_x, harry_z) = (w.harry.position[0], w.harry.position[2]);
    let c = &mut w.chars.list[who];
    if c.anim.status as i32 == anim(34, true) || c.anim.status as i32 == anim(35, true) {
        c.damage = 0;
    }
    if c.health > 0 {
        let healed = c.health.wrapping_add(this_frame(delta_time, numbers.healing)) as u32;
        let max = c.st().max_health as u32;
        c.health = if healed < max { healed } else { max } as i32;
    }
    if c.damage > 0 && c.health > 0 {
        let left = c.health.wrapping_sub(c.damage);
        c.health = if left > 0 { left } else { 0 };
        c.st_mut().max_health = c.st().max_health.wrapping_sub(c.damage >> 2);
        c.st_mut().raise(ALERT | HUNTING);
        let speed = c.move_speed;
        c.push[0] = c.push[0].wrapping_add(speed.wrapping_mul(maths::sin(&data, c.heading as i32)) >> 12 >> 3);
        c.push[2] = c.push[2].wrapping_add(speed.wrapping_mul(maths::cos(&data, c.heading as i32)) >> 12 >> 3);
        let pushed = length_xz(c.push[0], c.push[2]);
        let slowdown = if c.st().has(DOWN) { 49_152 } else { 6144 };
        c.move_speed = (pushed << 12) / slowdown;
        c.heading = maths::atan2(c.push[0], c.push[2]) as i16;
        c.st_mut().raise(KNOCKED_BACK);
        c.st_mut().recent_damage = c.st().recent_damage.wrapping_add(c.damage);
        if c.st().recent_damage >= numbers.flinch_damage || (!c.st().has(DOWN) && c.health <= numbers.knockdown_health) {
            c.st_mut().recent_damage = 0;
            let side = abs16(turn_to(c, harry_x, harry_z)) as i16;
            let from_side = side as i32 >= DEG_60;
            if c.st().has(DOWN) {
                fall_while_down(c);
            } else if c.health > numbers.knockdown_health && !c.st().has(GETTING_UP) {
                if c.control_state == LUNGE {
                    w.chars.stalkers.group_flags &= !ATTACKING;
                }
                let c = &mut w.chars.list[who];
                c.control_state = RECOIL;
                let playing = c.anim.status as i32 >> 1;
                if !(22..=23).contains(&playing) {
                    c.anim.status = if from_side { anim(23, false) } else { anim(22, false) } as u8;
                }
            } else if c.st().has(GETTING_UP) {
                fall_while_getting_up(c, from_side);
            } else {
                fall_standing(c, side);
            }
            let c = &mut w.chars.list[who];
            c.st_mut().timer = 0;
            c.st_mut().lower(WANDER_HEADING | AVOIDING_WALL | PASSIVE);
        }
    }
    let c = &mut w.chars.list[who];
    c.damage = 0;
    c.push = [0; 3];
}

/// Hit on the ground: lying still, it falls again (stalker.rs:505-515).
fn fall_while_down(c: &mut Character) {
    let fall = match c.anim.status as i32 {
        s if s == anim(26, true) => Some(anim(38, false)),
        s if s == anim(17, true) => Some(anim(39, false)),
        s if s == anim(18, true) => Some(anim(40, false)),
        _ => None,
    };
    if let Some(fall) = fall {
        c.st_mut().from_keyframe = -1;
        c.anim.status = fall as u8;
    }
}

/// Hit while getting up: knocked down again, into the fall that matches the get-up's keyframe (stalker.rs:525-591).
fn fall_while_getting_up(c: &mut Character, from_side: bool) {
    c.control_state = KNOCKED_DOWN;
    let keyframe = c.anim.time >> 12;
    if c.anim.status as i32 >> 1 == 11 {
        if c.anim.status as i32 == anim(11, false) {
            c.st_mut().from_keyframe = 0;
            c.anim.status = anim(38, false) as u8;
        } else if keyframe > 106 && keyframe < 109 {
            c.st_mut().from_keyframe = (keyframe - 107) as i16;
            c.anim.status = anim(38, false) as u8;
        } else if keyframe > 108 && keyframe < 113 {
            c.anim.status = if from_side { anim(42, false) } else { anim(1, false) } as u8;
            c.st_mut().from_keyframe = ((c.anim.time >> 12) - 107) as i16;
            c.st_mut().to_keyframe = match c.st_mut().from_keyframe {
                2 => 2,
                3 => 1,
                _ => 0,
            };
        } else if keyframe > 112 && keyframe < 118 {
            c.anim.status = if from_side { anim(43, false) } else { anim(3, false) } as u8;
            let at = (c.anim.time >> 12) as u16;
            c.st_mut().from_keyframe = (at as i32 - 107) as i16;
            c.st_mut().to_keyframe = if at == 116 || at == 117 { 1 } else { 2 };
        } else {
            c.anim.status = if from_side { anim(44, false) } else { anim(2, false) } as u8;
            c.st_mut().from_keyframe = ((c.anim.time >> 12) - 107) as i16;
        }
    } else if c.anim.status as i32 >> 1 == 12 {
        if c.anim.status as i32 == anim(12, false) {
            c.st_mut().from_keyframe = 0;
        } else {
            c.st_mut().from_keyframe = ((c.anim.time >> 12) - 129) as i16;
        }
        let keyframe = c.anim.time >> 12;
        if c.anim.status as i32 == anim(12, false) || (keyframe > 128 && keyframe < 136) {
            c.anim.status = anim(39, false) as u8;
        } else if keyframe > 135 && keyframe < 142 {
            c.anim.status = anim(4, false) as u8;
            c.st_mut().to_keyframe = ((12 - c.st_mut().from_keyframe as i32) >> 1) as i16;
        } else if keyframe > 141 && keyframe < 149 {
            c.anim.status = anim(5, false) as u8;
            c.st_mut().to_keyframe = match c.st_mut().from_keyframe {
                13 => 5,
                14 | 15 => 4,
                16 | 17 => 3,
                _ => 2,
            };
        } else {
            c.anim.status = anim(5, false) as u8;
            c.st_mut().to_keyframe = 1;
        }
    } else if c.anim.status as i32 == anim(13, false) {
        c.st_mut().from_keyframe = 0;
        c.anim.status = anim(40, false) as u8;
    } else {
        c.st_mut().from_keyframe = ((c.anim.time >> 12) - 158) as i16;
        let keyframe = c.anim.time >> 12;
        if keyframe == 158 || keyframe == 159 {
            c.anim.status = anim(40, false) as u8;
        } else if !(160..=168).contains(&keyframe) {
            c.st_mut().to_keyframe = 0;
            c.anim.status = anim(5, false) as u8;
        } else {
            c.anim.status = anim(45, true) as u8;
        }
    }
    c.st_mut().lower(GETTING_UP);
}

/// Hit standing, too weak to recoil: knocked down, backward from the front, else the fall that matches what it was
/// doing (stalker.rs:592-617).
fn fall_standing(c: &mut Character, side: i16) {
    c.control_state = KNOCKED_DOWN;
    if (side as i32) < DEG_60 {
        let keyframe = c.anim.time >> 12;
        if keyframe > 361 && keyframe < 373 {
            c.st_mut().to_keyframe = if (364..=367).contains(&(c.anim.time >> 12)) { 2 } else { 1 };
            c.st_mut().from_keyframe = ((c.anim.time >> 12) - 362) as i16;
        } else {
            c.st_mut().to_keyframe = 0;
        }
        c.anim.status = anim(24, false) as u8;
    } else {
        let (from, to) = match c.anim.status as i32 {
            s if s == anim(11, true) => (107, 23),
            s if s == anim(12, true) => (129, 25),
            s if s == anim(13, true) => (158, 27),
            _ => (0, 83),
        };
        c.st_mut().to_keyframe = to;
        if from != 0 {
            c.anim.status = anim(25, false) as u8;
            c.st_mut().from_keyframe = ((c.anim.time >> 12) - from) as i16;
        } else {
            c.anim.status = anim(41, false) as u8;
        }
    }
}

/// The frame's control (stalker.rs:635-700): it hits while hunting; its attack ends unless it plays the grab or the
/// lunge (34, 35, 7); once a tick for all of them, the prediction of where Harry is going (his speed and heading over
/// his last five frames, their average changes carried on: half a second ahead); then its control state (the place's
/// other chase does nothing).
fn control(w: &mut World, s: &mut Services<'_>, who: usize, numbers: Numbers) {
    let c = &mut w.chars.list[who];
    if c.st().has(HUNTING) {
        c.flags |= HIT;
    }
    let status = c.anim.status as i32;
    if status != anim(34, true) {
        let attack = if status > anim(34, true) { anim(35, true) } else { anim(7, true) };
        if status != attack {
            c.attack.phase = combat::NO_ATTACK;
        }
    }
    if w.sound.requests.music_flags & PREDICTED == 0 {
        w.sound.requests.music_flags |= PREDICTED;
        predict(w);
    }
    let chase_in_2 = PlaceRules::of(&w.map.name).chase_in_2;
    match w.chars.list[who].control_state {
        STALK_FIRST if chase_in_2 => stalk_first(w, s, who),
        STALK if !chase_in_2 => stalk(w, s, who),
        GET_UP => get_up(w, who),
        PROWL => prowl(w, s, who),
        LUNGE => lunge(w, who),
        GRAB => grab(w, s, who),
        RECOIL => recoil(w, who),
        KNOCKED_DOWN => knocked_down(w, who, numbers),
        DYING => dying(w, who),
        POSE_12 => lie_in_wait(w, s, who),
        SCRIPTED_DEATH => scripted_death(w, s, who),
        _ => {}
    }
}

/// Where Harry is going (stalker.rs:648-684): his speed (from his move since last frame) and heading pushed on the
/// newest of the five; before five frames are measured, where he is; then where he is plus his speed and heading
/// (each the newest plus a quarter of the last four changes) half a second on.
fn predict(w: &mut World) {
    let data = w.data.clone();
    let delta_time = w.clock.delta_time;
    let [x, _, z] = w.harry.position;
    let p = &mut w.chars.stalkers;
    for i in (1..=4).rev() {
        p.speeds[i] = p.speeds[i - 1];
        p.headings[i] = p.headings[i - 1];
    }
    let dx = x.wrapping_sub(p.last[0]) >> 6;
    let dz = z.wrapping_sub(p.last[1]) >> 6;
    let moved = sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)));
    // Only reached from control(), which runs only in frames that take time: delta_time is never zero.
    p.speeds[0] = (moved << 12 << 6) / delta_time;
    p.headings[0] = maths::atan2(x.wrapping_sub(p.last[0]), z.wrapping_sub(p.last[1])) as u16;
    p.last = [x, z];
    if p.frames != 5 {
        p.frames = p.frames.wrapping_add(1);
        p.ahead = [x, z];
    } else {
        let mut turned = 0i32;
        for i in 0..4 {
            let change = (p.headings[i] as i32).wrapping_sub(p.headings[i + 1] as i32);
            turned = turned.wrapping_add(wrap_signed(change));
        }
        let heading = (p.headings[0] as i32).wrapping_add(turned >> 2) as i16;
        let mut sped = 0i32;
        for i in 0..4 {
            sped = sped.wrapping_add(p.speeds[i].wrapping_sub(p.speeds[i + 1]));
        }
        let speed = p.speeds[0].wrapping_add(sped >> 2);
        p.ahead = [
            (speed.wrapping_mul(maths::sin(&data, heading as i32)) >> 14).wrapping_add(x),
            (speed.wrapping_mul(maths::cos(&data, heading as i32)) >> 14).wrapping_add(z),
        ];
    }
}

/// Lying in wait (control state 12; stalker.rs:713-743): seeing Harry by the room's light, or noticing him, it keeps
/// track of him; within 1.2 metres and not straight behind it, it calls out and chases him, blending into the crawl.
fn lie_in_wait(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &w.chars.list[who];
    let (dx, dz) = (w.harry.position[0].wrapping_sub(c.position[0]), w.harry.position[2].wrapping_sub(c.position[2]));
    let distance = length_xz(dx, dz);
    let off = wrap_signed(maths::atan2(dx, dz).wrapping_sub(c.rotation[1] as i32));
    let short = PlaceRules::of(&w.map.name).short_sighted;
    let sees = match light(w) {
        0 => sees_harry(w, who, 0, 30_720, 30_720),
        FLASHLIGHT_ALLOWED => sees_harry(w, who, 0, if short { q12(12.0) } else { 65_536 }, 0),
        _ => sees_harry(w, who, 1, 1638, 3276),
    };
    let noticed = harry_noticed(w, who, distance, 4096);
    if !sees && noticed == 0 {
        return;
    }
    let [hx, _, hz] = w.harry.position;
    let c = &mut w.chars.list[who];
    c.st_mut().target_x = hx;
    c.st_mut().target_z = hz;
    if distance < 4915 && off < DEG_180 {
        c.control_state = if c.st().has(CHASES_IN_2) { STALK_FIRST } else { STALK };
        c.anim.status = anim(30, false) as u8;
        c.st_mut().from_keyframe = 55;
        c.st_mut().to_keyframe = ((c.anim.time >> 12) - 427) as i16;
        c.st_mut().raise(HUNTING);
        cry(w, s, who, SFX_CALL);
    }
}

/// The chase (control state 2; stalker.rs:754-832): far off and unseen, it turns at once. Crawling with no wall to
/// Harry, it heads for where he is going (slowing to a stop when he is behind it, else faster the straighter ahead he
/// is; turning up to four times at 180 degrees a second until it faces him or he is over two metres off); then, held
/// back by another holding him or by chance (bold: 1 in 4, else 1 in 2 goes on), within 0.9 metres (over 0.7, or 1 in
/// 4) and ahead it lunges; else between half a metre and a metre and within 60 degrees it grabs him; under 0.7 metres
/// it prowls. With a wall to Harry it heads for him at a metre a second around what is in the way, picking a new
/// heading every 2.5 seconds or so.
fn stalk_first(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let [ahead_x, ahead_z] = w.chars.stalkers.ahead;
    let c = &w.chars.list[who];
    let distance = distance_to(c, ahead_x, ahead_z);
    let mut to_harry = turn_to(c, ahead_x, ahead_z);
    if distance > 32_768 && c.st().has(ALERT) && w.play.session_flags & SESSION_MENU == 0 {
        // The box's z runs from z - 1 metre to z - 1 metre (the game's own).
        let [x, y, z] = c.position;
        if !box_on_screen(&w.view, x - 4096, x + 4096, y - 7372, y, z - 4096, z - 4096) {
            w.chars.list[who].st_mut().raise(WARP_TURN);
        }
    }
    let [hx, _, hz] = w.harry.position;
    let crawling = w.chars.list[who].anim.status as i32 == anim(30, true);
    if crawling && !wall_between(w, who) {
        let c = &mut w.chars.list[who];
        c.st_mut().timer = 0;
        if c.st().has(WARP_TURN) {
            c.rotation[1] = heading_to(c, hx, hz) as i16;
        } else if abs16(to_harry) > DEG_90 {
            approach(c, delta_time, 6144, 0);
        } else {
            approach(c, delta_time, 2048, (DEG_90 - abs16(to_harry)) * 4);
        }
        let mut turns = 3 + (abs16(to_harry) > DEG_90) as i32;
        while turns > 0 {
            if (delta_time >> 2) + 1 < abs16(to_harry) {
                turn(c, delta_time, to_harry, DEG_180);
                to_harry = turn_to(c, ahead_x, ahead_z);
            }
            if abs16(to_harry) < (delta_time >> 2) + 1 || distance > 8192 {
                break;
            }
            turns -= 1;
        }
        let bold = c.st().has(BOLD);
        let alive = w.harry.health > 0;
        if w.chars.stalkers.group_flags & HOLDING != 0 || (bold && roll(w, 4) != 0) || (!bold && roll(w, 2) != 0) {
            if distance < 3686 && (distance > 2867 || roll(w, 4) == 0) && abs16(to_harry) < DEG_90 && alive {
                start_lunge(w, s, who);
                return;
            }
        } else if distance > 2048 && distance < 4096 && abs16(to_harry) < DEG_60 && alive {
            start_grab(w, who);
            return;
        }
        if distance < 2867 {
            w.chars.list[who].control_state = PROWL;
        }
    } else {
        approach(&mut w.chars.list[who], delta_time, 2048, 4096);
        if w.chars.list[who].st().timer == 0 {
            let heading = with_space(w, |physics, space, random| physics.clear_heading(space, random, who, 8192, hx, hz, 4096, true));
            let c = &mut w.chars.list[who];
            c.st_mut().target_heading = heading as i16;
            if c.st().target_heading == NO_CLEAR_HEADING {
                c.st_mut().target_heading = (c.rotation[1] as i32 - 2048) as i16;
            }
        }
        let c = &mut w.chars.list[who];
        c.st_mut().timer = c.st().timer.wrapping_add(delta_time);
        if c.st().timer > 10_240 && roll(w, 16) == 0 {
            w.chars.list[who].st_mut().timer = 0;
        }
        steer_to_target(&mut w.chars.list[who], delta_time, 2, DEG_180);
    }
}

/// The chase in every place but map0_s00 (control state 3; stalker.rs:880-1000): it keeps track of Harry by the room's
/// light (a call as it starts hunting; it gives up after 1.2 seconds out of sight, or by chance). Far off, alert, hunting
/// and unseen, it turns at once. Crawling on the ground with no wall to Harry, it heads for where he is going, faster
/// the straighter ahead he is, turning up to four times at 90 degrees a second until it faces him or he is a quarter
/// of its near radius off; then, held back (another holds him, something else holds him, a difference in height) or by
/// chance (bold: 1 in 4 goes on, else 3 in 4), within 0.9 metres (over 0.7, or 1 in 4) and ahead it lunges; else between
/// half a metre and a metre and within 60 degrees it grabs him; under 0.7 metres it prowls. With a wall to Harry it heads
/// for where it last knew him at 0.7 metres a second around what is in the way, picking a new heading every 3 seconds or
/// so. Crawling twice its search radius from him, back near where it last knew him, it prowls.
fn stalk(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let [ahead_x, ahead_z] = w.chars.stalkers.ahead;
    let c = &w.chars.list[who];
    let distance = distance_to(c, ahead_x, ahead_z);
    let mut to_harry = turn_to(c, ahead_x, ahead_z);
    let short = PlaceRules::of(&w.map.name).short_sighted;
    let (search_radius, near_radius, sees) = match light(w) {
        0 => (q12(15.0), q12(5.5), sees_harry(w, who, 0, q12(7.5), q12(7.5))),
        FLASHLIGHT_ALLOWED if short => (q12(12.0), q12(4.5), sees_harry(w, who, 0, q12(6.0), q12(6.0))),
        FLASHLIGHT_ALLOWED => (q12(16.0), q12(6.0), sees_harry(w, who, 0, q12(8.0), q12(8.0))),
        _ if short => (q12(0.8), q12(1.0), sees_harry(w, who, 1, q12(0.4), q12(0.4))),
        _ => (q12(0.8), q12(1.2), sees_harry(w, who, 1, q12(0.4), q12(0.4))),
    };
    if sees || harry_noticed(w, who, distance, 4096) != 0 {
        let st = w.chars.list[who].st_mut();
        st.target_x = ahead_x;
        st.target_z = ahead_z;
        if !st.has(HUNTING) {
            st.raise(HUNTING);
            cry(w, s, who, SFX_CALL);
        }
        w.chars.list[who].st_mut().hunt_timer = 0;
    } else if w.chars.list[who].st().has(HUNTING) {
        let st = w.chars.list[who].st_mut();
        st.hunt_timer = st.hunt_timer.wrapping_add(delta_time as u16);
        if w.random.next_15_bits() % 512 == 0 || w.chars.list[who].st().hunt_timer as i32 > q12(1.2) {
            let st = w.chars.list[who].st_mut();
            st.hunt_timer = 0;
            st.lower(HUNTING);
        }
    }
    let c = &w.chars.list[who];
    if distance > q12(8.0) && c.st().has(ALERT) && c.st().has(HUNTING) && w.play.session_flags & SESSION_MENU == 0 {
        // The box's z runs from z - 1 metre to z - 1 metre (the game's own).
        let [x, y, z] = c.position;
        if !box_on_screen(&w.view, x - 4096, x + 4096, y - 7372, y, z - 4096, z - 4096) {
            w.chars.list[who].st_mut().raise(WARP_TURN);
        }
    }
    let c = &w.chars.list[who];
    if c.anim.status as i32 == anim(30, true) && !c.st().has(AIRBORNE) && !wall_between(w, who) {
        let c = &mut w.chars.list[who];
        c.st_mut().timer = 0;
        if !c.st().has(KNOCKED_BACK) {
            approach(c, delta_time, DEG_180, (DEG_180 - abs16(to_harry)) * 2);
        }
        if c.st().has(WARP_TURN) {
            let (target_x, target_z) = (c.st().target_x, c.st().target_z);
            c.rotation[1] = heading_to(c, target_x, target_z) as i16;
        } else {
            let mut turns = 3 + (abs16(to_harry) > DEG_90) as i32;
            while turns > 0 {
                if (delta_time >> 3) + 1 < abs16(to_harry) {
                    turn(c, delta_time, to_harry, DEG_90);
                    to_harry = turn_to(c, ahead_x, ahead_z);
                }
                if abs16(to_harry) < (delta_time >> 3) + 1 || distance > near_radius >> 2 {
                    break;
                }
                turns -= 1;
            }
        }
        let height = c.position[1].wrapping_sub(w.harry.position[1]);
        let bold = c.st().has(BOLD);
        let held = w.chars.stalkers.group_flags & HOLDING != 0 || w.harry.holders.iter().any(|&h| h != -1);
        let (frozen, alive) = (w.harry.frozen, w.harry.health > 0);
        if held || height.wrapping_abs() > q12(0.3) || (bold && roll(w, 4) != 0) || (!bold && roll(w, 4) == 0) {
            if !frozen && distance < q12(0.9) && (distance > q12(0.7) || roll(w, 4) == 0) && abs16(to_harry) < DEG_90 && alive {
                start_lunge(w, s, who);
            } else if distance < q12(0.7) {
                w.chars.list[who].control_state = PROWL;
            }
        } else if !frozen && distance < q12(1.0) && distance > q12(0.5) && abs16(to_harry) < DEG_60 && alive {
            start_grab(w, who);
            w.chars.list[who].attack.phase = combat::STARTED;
        } else if distance < q12(0.7) {
            w.chars.list[who].control_state = PROWL;
        }
    } else {
        let c = &mut w.chars.list[who];
        if !c.st().has(KNOCKED_BACK) {
            approach(c, delta_time, 2048, q12(0.7));
        }
        if c.st().timer == 0 {
            let (target_x, target_z) = (c.st().target_x, c.st().target_z);
            let heading = with_space(w, |physics, space, random| physics.clear_heading(space, random, who, 10_240, target_x, target_z, 4096, true));
            let c = &mut w.chars.list[who];
            c.st_mut().target_heading = heading as i16;
            if c.st().target_heading == NO_CLEAR_HEADING {
                c.st_mut().target_heading = (c.rotation[1] as i32 - 2048) as i16;
            }
        }
        let c = &mut w.chars.list[who];
        c.st_mut().timer = c.st().timer.wrapping_add(delta_time);
        if c.st().timer > q12(3.0) && roll(w, 16) == 0 {
            w.chars.list[who].st_mut().timer = 0;
        }
        steer_to_target(&mut w.chars.list[who], delta_time, 3, DEG_90);
    }
    let c = &w.chars.list[who];
    if c.anim.status as i32 == anim(30, true) && search_radius * 2 < distance {
        let from_target = length_xz(c.position[0].wrapping_sub(c.st().target_x), c.position[2].wrapping_sub(c.st().target_z));
        if from_target < near_radius >> 1 {
            w.chars.list[who].control_state = PROWL;
        }
    }
}

/// Its turn toward its target heading: at once while it turns at once, else at `rate` while the turn is more than the
/// frame's time shifted down by `shift`, plus one.
fn steer_to_target(c: &mut Character, delta_time: i32, shift: u32, rate: i32) {
    if c.st().has(WARP_TURN) {
        c.rotation[1] = c.st().target_heading;
    } else {
        let delta = wrap_signed(c.st().target_heading as i32 - c.rotation[1] as i32) as i16;
        if (delta_time >> shift) + 1 < abs16(delta) {
            turn(c, delta_time, delta, rate);
        }
    }
}

/// The lunge started (control state 5; stalker.rs:836-857): from the crawl's keyframes 493-504 the lunge from the crawl
/// (37), else the lunge (7) from the crawl's keyframe, blended in by how far into the crawl it is. It attacks and cries
/// out.
fn start_lunge(w: &mut World, s: &mut Services<'_>, who: usize) {
    w.chars.list[who].control_state = LUNGE;
    w.chars.stalkers.group_flags |= ATTACKING;
    cry(w, s, who, SFX_ATTACK);
    let c = &mut w.chars.list[who];
    let keyframe = c.anim.time >> 12;
    if (493..=504).contains(&keyframe) {
        c.anim.status = anim(37, true) as u8;
        c.st_mut().from_keyframe = anim(14, true) as i16;
        c.st_mut().to_keyframe = 0;
    } else {
        c.anim.status = anim(7, false) as u8;
        c.st_mut().from_keyframe = (keyframe - 477) as i16;
        c.st_mut().to_keyframe = match keyframe {
            478..=481 => 1,
            482..=487 => 2,
            488..=490 => 3,
            491..=492 => 4,
            _ => 0,
        };
    }
}

/// The grab started (control state 6; stalker.rs:861-867): from behind Harry (he faces away) or from the front. It
/// holds him and attacks.
fn start_grab(w: &mut World, who: usize) {
    let harry_heading = w.harry.rotation[1];
    let c = &mut w.chars.list[who];
    c.control_state = GRAB;
    let facing = wrap_signed(harry_heading as i32 - c.rotation[1] as i32);
    c.anim.status = if facing.abs() > DEG_90 { anim(34, false) } else { anim(35, false) } as u8;
    c.st_mut().from_keyframe = ((c.anim.time >> 12) - 477) as i16;
    w.chars.stalkers.group_flags |= HOLDING | ATTACKING;
}

/// Prowling (control state 4; stalker.rs:1010-1097): it notices Harry by sight (by the light: 7.5 metres lit, 16 where
/// the flashlight may be used, 12 of them in the fog's school, 0.4 in the dark) or noise, crawls at 0.7 metres a second (0.35 passive), now and then
/// picks a heading within four metres of where it last knew him to be (a metre, passive; more often the farther it
/// is), turns from walls ahead, and turns at 45 degrees a second. Passive, Harry within two metres and its near radius
/// in sight makes it alert. Alert and hunting (or noticing him), it calls out, and by chance (sooner the longer it
/// waited) starts the chase. Out of sight it gives up hunting after 1.2 seconds.
fn prowl(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let [hx, _, hz] = w.harry.position;
    let distance = distance_to(&w.chars.list[who], hx, hz);
    let short = PlaceRules::of(&w.map.name).short_sighted;
    let (near_radius, sees) = match light(w) {
        0 => (22_528, sees_harry(w, who, 0, 30_720, 30_720)),
        FLASHLIGHT_ALLOWED if short => (q12(4.5), sees_harry(w, who, 0, q12(12.0), 0)),
        FLASHLIGHT_ALLOWED => (24_576, sees_harry(w, who, 0, 65_536, 0)),
        _ => (if short { q12(1.0) } else { 4915 }, sees_harry(w, who, 1, 1638, 1638)),
    };
    let noticed = sees as u32 | harry_noticed(w, who, distance, 3276) as u32 != 0;
    let c = &mut w.chars.list[who];
    if !c.st().has(KNOCKED_BACK) {
        approach(c, delta_time, 2048, if c.st().has(PASSIVE) { 1433 } else { 2867 });
    }
    let offset_x = c.position[0].wrapping_sub(c.st().target_x);
    let offset_z = c.position[2].wrapping_sub(c.st().target_z);
    let from_target = offset_x.wrapping_abs().max(offset_z.wrapping_abs());
    if !w.chars.list[who].st().has(WANDER_HEADING | AVOIDING_WALL)
        && (!(roll(w, 512) != 0 && from_target <= 16_384)
            || (roll(w, 128) == 0 && w.random.next_15_bits() % 4096 < (from_target << 12) / 16_384))
    {
        let passive = w.chars.list[who].st().has(PASSIVE);
        let (span, half) = if passive { (4096, 2048) } else { (32_768, 16_384) };
        let dx = (w.random.next_15_bits() % span - half).wrapping_sub(offset_x);
        let dz = (w.random.next_15_bits() % span - half).wrapping_sub(offset_z);
        let st = w.chars.list[who].st_mut();
        st.target_heading = maths::atan2(dx, dz) as i16;
        st.raise(WANDER_HEADING);
    }
    let heading = w.chars.list[who].rotation[1];
    if !w.chars.list[who].st().has(AVOIDING_WALL)
        && with_space(w, |physics, space, _| physics.blocked_along(space, who, 4096, heading))
    {
        let clear = with_space(w, |physics, space, random| physics.clear_heading_near(space, random, who, 14_336, heading));
        let st = w.chars.list[who].st_mut();
        st.target_heading = clear as i16;
        if st.target_heading == NO_CLEAR_HEADING {
            st.target_heading = (heading as i32 + 2048) as i16;
        }
        st.raise(AVOIDING_WALL);
    }
    let c = &mut w.chars.list[who];
    let delta = wrap_signed(c.st().target_heading as i32 - c.rotation[1] as i32) as i16;
    if (delta_time >> 4) + 1 < abs16(delta) {
        turn(c, delta_time, delta, DEG_45);
    } else {
        c.st_mut().lower(WANDER_HEADING | AVOIDING_WALL);
    }
    if w.chars.list[who].st().has(PASSIVE) {
        if roll(w, 1024) == 0 {
            w.chars.list[who].st_mut().lower(WANDER_HEADING);
        }
        if roll(w, 1024) == 0 {
            w.chars.list[who].st_mut().lower(AVOIDING_WALL);
        }
        if distance < 8192 && distance < near_radius && !wall_between(w, who) {
            let st = w.chars.list[who].st_mut();
            st.timer = 20_480;
            st.raise(ALERT);
            st.lower(PASSIVE);
        }
    }
    let st = *w.chars.list[who].st();
    if st.has(ALERT) && (st.has(HUNTING) || noticed) {
        if noticed {
            let st = w.chars.list[who].st_mut();
            st.target_x = hx;
            st.target_z = hz;
            st.hunt_timer = 0;
        }
        if !w.chars.list[who].st().has(HUNTING) {
            w.chars.list[who].st_mut().raise(HUNTING);
            cry(w, s, who, SFX_CALL);
        }
        let st = *w.chars.list[who].st();
        if (roll(w, 16) == 0 && st.timer > 4096 && st.has(CHASES_IN_2))
            || (roll(w, 16) == 0 && st.timer > 10_240)
            || (roll(w, 32) == 0 && near_radius >> 1 < distance)
        {
            let c = &mut w.chars.list[who];
            c.control_state = if c.st().has(CHASES_IN_2) { STALK_FIRST } else { STALK };
            c.st_mut().lower(WANDER_HEADING | AVOIDING_WALL);
        } else {
            let st = w.chars.list[who].st_mut();
            st.timer = st.timer.wrapping_add(delta_time);
        }
    }
    if !noticed && w.chars.list[who].st().has(HUNTING) {
        let st = w.chars.list[who].st_mut();
        st.hunt_timer = st.hunt_timer.wrapping_add(delta_time as u16);
        if roll(w, 4096) == 0 || w.chars.list[who].st().hunt_timer as i32 > 4915 {
            let st = w.chars.list[who].st_mut();
            st.hunt_timer = 0;
            st.lower(HUNTING);
        }
    }
}

/// The lunge (control state 5; stalker.rs:1104-1139): back to crawling, it prowls (and no longer attacks). In the
/// lunge's keyframes 50-61 it turns toward Harry (six times at 30 degrees a second) and keeps 0.7 to 0.9 metres from
/// him (up to 0.7 metres a second either way; stopping, in between); at 62-64 it stops; otherwise it slows to a stop.
fn lunge(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let [hx, _, hz] = w.harry.position;
    let c = &mut w.chars.list[who];
    if c.anim.status as i32 >> 1 == 30 {
        c.control_state = PROWL;
        w.chars.stalkers.group_flags &= !ATTACKING;
        return;
    }
    let keyframe = c.anim.time >> 12;
    if (62..=64).contains(&keyframe) {
        c.move_speed = 0;
    } else if (50..=61).contains(&keyframe) {
        let distance = distance_to(c, hx, hz);
        for _ in 0..6 {
            let to_harry = turn_to(c, hx, hz);
            if (delta_time / 3 >> 3) + 1 < abs16(to_harry) {
                turn(c, delta_time, to_harry, DEG_30);
            }
        }
        if !c.st().has(KNOCKED_BACK) {
            if distance > 3686 {
                approach(c, delta_time, 4096, 2867);
                return;
            }
            if distance < 2867 {
                approach(c, delta_time, 4096, -2867);
                return;
            }
            approach(c, delta_time, 24_576, 0);
        }
    } else {
        approach(c, delta_time, 24_576, 0);
    }
}

/// The grab (control state 6; stalker.rs:1150-1236): it collides as an NPC, slows to a stop and turns toward Harry
/// (three times at 45 degrees a second), stepping in (a metre a second) while he is ahead and farther than its hold
/// (0.53 metres from behind, 0.38 from the front). Holding him, it keeps that distance and faces him; when he breaks
/// free (his attack received -1) it falls back, knocked down; else it hurts him every 1.5 seconds (then within half a
/// second: the held grab's damage, 85% to 116%). Not yet holding him, at the grab's keyframes 472-476 its grab attack
/// goes; if it catches him it holds him and cries out; if he got away (or it is past holding, or he is two metres off)
/// it falls back off him.
fn grab(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let [hx, _, hz] = w.harry.position;
    let c = &mut w.chars.list[who];
    c.shape.state = STATE_NPC;
    approach(c, delta_time, 6144, 0);
    let distance = distance_to(c, hx, hz);
    let mut step: i16 = 0;
    let mut to_harry = turn_to(c, hx, hz);
    let status = c.anim.status as i32;
    if abs16(to_harry) < DEG_45 && ((status == anim(34, true) && distance > 2170) || (status == anim(35, true) && distance > 1556)) {
        step = this_frame(delta_time, 4096) as i16;
    }
    for _ in 0..3 {
        if (delta_time >> 4) + 1 < abs16(to_harry) {
            turn(c, delta_time, to_harry, DEG_45);
        }
        to_harry = turn_to(c, hx, hz);
    }
    if c.st().has(HOLDING_HARRY) {
        let mut hold = |c: &mut Character, near: i32, far: i32, at: i32, start: i32| {
            if distance < near || distance > far {
                step = this_frame(delta_time, 4096).min(distance - at) as i16;
            }
            c.st_mut().hold_time = c.anim.time.wrapping_sub(start);
        };
        if c.anim.status as i32 == anim(9, true) {
            hold(c, 2129, 2211, 2170, 83 << 12);
        } else if c.anim.status as i32 == anim(8, true) {
            hold(c, 1515, 1597, 1556, 70 << 12);
        } else {
            c.st_mut().hold_time = 0;
        }
        c.rotation[1] = heading_to(c, hx, hz) as i16;
        if w.harry.attack_received == -1 {
            w.chars.stalkers.group_flags &= !HOLDING;
            let c = &mut w.chars.list[who];
            let held = c.anim.status;
            c.control_state = KNOCKED_DOWN;
            c.anim.status = anim(10, false) as u8;
            c.st_mut().from_keyframe = held as i16;
            c.shape.state = STATE_IGNORE;
            c.shape.state = STATE_NPC;
            c.st_mut().raise(DOWN);
            c.st_mut().lower(HOLDING_HARRY);
        } else {
            c.st_mut().timer = c.st().timer.wrapping_add(delta_time);
            if c.st().timer > 6144 {
                let base = (w.data.tables3d.attack_kinds[HELD_GRAB].damage as i32) << 12;
                let share = w.random.next_15_bits() % 32 + 85;
                w.harry.damage = w.harry.damage.wrapping_add(base.wrapping_mul(share) / 100);
                w.chars.list[who].st_mut().timer = w.random.next_15_bits() % 2048;
            }
        }
    } else if (472..=476).contains(&(c.anim.time >> 12)) {
        let from = [c.position[0], c.position[1].wrapping_add(c.st().attack_height as i32), c.position[2]];
        let heading = c.rotation[1];
        let table = table(w);
        if combat::start_attack(w, who, table, 1, GRAB_ATTACK, from, heading, DEG_90 as i16) != -1 {
            w.chars.list[who].st_mut().raise(HOLDING_HARRY);
            w.chars.stalkers.group_flags &= !ATTACKING;
            cry(w, s, who, SFX_GRAB);
            w.chars.list[who].st_mut().timer = 4096;
        }
    } else if c.anim.status as i32 == anim(9, true) || c.anim.status as i32 == anim(8, true) || distance > 8192 {
        w.chars.stalkers.group_flags &= !(HOLDING | ATTACKING);
        let c = &mut w.chars.list[who];
        c.control_state = KNOCKED_DOWN;
        let playing = c.anim.status as i32;
        let from_status = if playing == anim(34, true) || playing == anim(9, false) {
            anim(9, true)
        } else if playing == anim(35, true) || playing == anim(8, false) {
            anim(8, true)
        } else {
            playing
        };
        c.st_mut().from_keyframe = from_status as i16;
        c.st_mut().raise(DOWN);
        c.anim.status = anim(36, false) as u8;
        c.shape.state = STATE_NPC;
    }
    if delta_time != 0 {
        let data = w.data.clone();
        let c = &mut w.chars.list[who];
        let heading = c.rotation[1] as i32;
        set_step(&data, c.st_mut(), step as i32, heading);
    }
}

/// The duration its anim table's entry for `status` holds.
fn duration_of(w: &World, status: u8) -> i32 {
    match w.chars.map_anims[table(w)][status as usize].duration {
        Duration::Constant(d) => d,
        Duration::Variable => 0,
    }
}

/// Getting up (control state 8; stalker.rs:1245-1288): no longer targeted last; it slows to a stop (twice as fast
/// unless knocked back); in the get-up's keyframes 110-123 it slides along its heading (its animation's speed times 0.3
/// over 7 or 4 keyframes, then 0.1 over 4). Up (in keyframes 121-128, 149-157 or 171-175) it is no longer getting up.
/// Crawling idle (27), 1 in 4 a frame it chases, blending into the crawl. It keeps track of Harry while it sees him.
fn get_up(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    let c = &mut w.chars.list[who];
    c.flags &= !TARGET_LAST;
    if !c.st().has(KNOCKED_BACK) {
        approach(c, delta_time, 6144, 0);
    }
    approach(c, delta_time, 6144, 0);
    let keyframe = (c.anim.time >> 12) as u32;
    let (share, keyframes) = match keyframe {
        110..=116 => (1228, 7),
        117..=120 => (1228, 4),
        121..=123 => (409, 4),
        _ => (0, 0),
    };
    if share != 0 {
        let duration = duration_of(w, w.chars.list[who].anim.status);
        let rate = ((duration as i64 * delta_time as i64) >> 12) as i32;
        // keyframes is 7 or 4 whenever share is set.
        let step = rate.wrapping_mul(share) / (keyframes << 12);
        let c = &mut w.chars.list[who];
        let heading = c.rotation[1] as i32;
        set_step(&data, c.st_mut(), step, heading);
    }
    let c = &mut w.chars.list[who];
    if c.st().has(GETTING_UP) {
        let keyframe = c.anim.time >> 12;
        if (121..129).contains(&keyframe) || (149..158).contains(&keyframe) || (171..176).contains(&keyframe) {
            c.st_mut().lower(GETTING_UP);
        }
    }
    if c.anim.status as i32 == anim(27, true) && roll(w, 4) == 0 {
        back_to_chase(&mut w.chars.list[who]);
    }
    let short = PlaceRules::of(&w.map.name).short_sighted;
    let sees = match light(w) {
        0 => sees_harry(w, who, 0, 30_720, 0),
        FLASHLIGHT_ALLOWED => sees_harry(w, who, 0, if short { q12(6.0) } else { 32_768 }, 0),
        _ => sees_harry(w, who, 1, 1638, 0),
    };
    if sees || harry_noticed(w, who, 0, 4096) != 0 {
        let [hx, _, hz] = w.harry.position;
        let st = w.chars.list[who].st_mut();
        st.target_x = hx;
        st.target_z = hz;
    }
}

/// From crawling idle (27) back to the chase, blending into the crawl.
fn back_to_chase(c: &mut Character) {
    c.control_state = if c.st().has(CHASES_IN_2) { STALK_FIRST } else { STALK };
    c.anim.status = anim(30, false) as u8;
    c.st_mut().from_keyframe = anim(27, true) as i16;
    c.st_mut().to_keyframe = ((c.anim.time >> 12) - 427) as i16;
}

/// Recoiling (control state 7; stalker.rs:1294-1307): it slows to a stop (unless knocked back). Crawling idle (27),
/// 1 in 4 a frame it chases again, blending into the crawl, unless knocked back.
fn recoil(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if !c.st().has(KNOCKED_BACK) {
        approach(c, delta_time, 6144, 0);
    }
    if c.anim.status as i32 == anim(27, true) && roll(w, 4) == 0 && !w.chars.list[who].st().has(KNOCKED_BACK) {
        back_to_chase(&mut w.chars.list[who]);
    }
}

/// Dying (control state 10; stalker.rs:1315-1351): it slows to a stop (unless knocked back). Dead, it is no longer
/// targeted last, and not Harry's target, it is laid to rest (health -1, no collision). Stopped on the ground, once,
/// from its death poses (31, 32, 33) it bleeds under itself (its pool by pose; the fading places spill none) and starts
/// to fade: in those places it then fades out over four seconds and its place is free.
fn dying(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let target = w.harry.target;
    let fades = PlaceRules::of(&w.map.name).fades;
    let c = &mut w.chars.list[who];
    if !c.st().has(KNOCKED_BACK) {
        approach(c, delta_time, 6144, 0);
    }
    if c.health == 0 {
        c.flags &= !TARGET_LAST;
        if target != Some(c.id) {
            c.health = -1;
            c.shape.state = STATE_IGNORE;
        }
    }
    if c.move_speed == 0 && c.st().flags & (AIRBORNE | FADING) == 0 {
        let status = c.anim.status as i32;
        let mut pose = if status == anim(31, true) { anim(0, true) } else { anim(0, false) };
        if status == anim(32, true) {
            pose = anim(1, false);
        }
        if status == anim(33, true) {
            pose = anim(6, false);
        }
        if pose != anim(0, false) {
            if !fades {
                blood::pools_under(w, who, pose, 3);
            }
            w.chars.list[who].st_mut().raise(FADING);
        }
    }
    let c = &mut w.chars.list[who];
    if fades && c.st().has(FADING) {
        c.fade = c.fade.wrapping_add(this_frame(delta_time, q12(0.25)) as i16);
        if c.fade as i32 > q12(1.0) {
            c.kind = super::NONE;
        }
    }
}

/// Knocked down (control state 9; stalker.rs:1359-1432): under the knock-down health it is targeted last; down, it
/// slows to a stop (unless knocked back) and slides as its falls play (its animation's speed times a distance over
/// keyframes, backward for most). Lying still (26, 17, 18): dead and stopped, it starts dying (control state 10, marked
/// killed in the save); strong enough, 1 in 8 a frame it gets up (control state 8).
fn knocked_down(w: &mut World, who: usize, numbers: Numbers) {
    let delta_time = w.clock.delta_time;
    let data = w.data.clone();
    let c = &mut w.chars.list[who];
    if c.health < numbers.knockdown_health {
        c.flags |= TARGET_LAST;
    }
    c.st_mut().raise(DOWN);
    if !c.st().has(KNOCKED_BACK) {
        approach(c, delta_time, 6144, 0);
    }
    let keyframe = c.anim.time >> 12;
    let playing = c.anim.status as i32;
    // (distance, over keyframes, backward)
    let (distance, keyframes, backward) = if playing == anim(24, false) {
        (614, 1, true)
    } else if (395..=402).contains(&keyframe) {
        (4096, 8 - c.st().to_keyframe as i32, true)
    } else if (407..=412).contains(&keyframe) {
        (2048, 5, false)
    } else if (0..=3).contains(&keyframe) {
        (409, 4, true)
    } else if (9..=17).contains(&keyframe) {
        (1228, 9, true)
    } else if (4..=6).contains(&keyframe) {
        (1638, 3, true)
    } else if (20..=23).contains(&keyframe) {
        (409, 5, false)
    } else if (27..=32).contains(&keyframe) {
        (1228, 6, false)
    } else if playing == anim(45, true) && (159..=167).contains(&keyframe) {
        (1228, 8, true)
    } else if playing == anim(10, true) && (96..=100).contains(&keyframe) {
        (819, 5, true)
    } else {
        (0, 0, false)
    };
    if distance != 0 {
        let duration = duration_of(w, w.chars.list[who].anim.status);
        let rate = ((duration as i64 * delta_time as i64) >> 12) as i32 as u32;
        // keyframes is 1 or more whenever distance is set (8 - to_keyframe: the looping fall starts at keyframe
        // to_keyframe + 395, so to_keyframe is 7 or less in keyframes 395-402; fall_standing sets it 0-2).
        let step = (distance as u32).wrapping_mul(rate) as i32 / (keyframes << 12);
        let c = &mut w.chars.list[who];
        let heading = c.rotation[1] as i32 + if backward { 2048 } else { 0 };
        set_step(&data, c.st_mut(), step, heading);
    }
    let c = &mut w.chars.list[who];
    let lying = |s: u8| s as i32 == anim(26, true) || s as i32 == anim(17, true) || s as i32 == anim(18, true);
    if lying(c.anim.status) {
        if c.health == 0 && c.move_speed == 0 {
            match c.anim.status as i32 {
                s if s == anim(26, true) => c.anim.status = anim(21, false) as u8,
                s if s == anim(17, true) => c.anim.status = anim(19, false) as u8,
                s if s == anim(18, true) => c.anim.status = anim(20, false) as u8,
                _ => {}
            }
            c.control_state = DYING;
            mark_enemy_killed(w, who);
        }
        if w.chars.list[who].health > numbers.knockdown_health && roll(w, 8) == 0 && !w.chars.list[who].st().has(KNOCKED_BACK) {
            let c = &mut w.chars.list[who];
            match c.anim.status as i32 {
                s if s == anim(26, true) => c.anim.status = anim(11, false) as u8,
                s if s == anim(17, true) => c.anim.status = anim(12, false) as u8,
                s if s == anim(18, true) => c.anim.status = anim(13, false) as u8,
                _ => {}
            }
            c.control_state = GET_UP;
            c.st_mut().raise(GETTING_UP);
            c.st_mut().lower(DOWN);
        }
    }
}

/// A scripted death (control state 13; stalker.rs:1439-1460): the death throes (15) once its script sets its state step
/// at 1; past keyframe 211 it cries out and is dead; once the script sets it at 3 it lies dead (47 from keyframe 294),
/// and if it had not cried yet the blood spills at the map's point on the character at place 1.
fn scripted_death(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    if c.state_step == 1 {
        c.state_step += 1;
        c.anim.status = anim(15, false) as u8;
    }
    if !c.st().has(DEATH_CRY) && c.anim.time > 211 << 12 {
        cry(w, s, who, SFX_PAIN);
        let c = &mut w.chars.list[who];
        c.health = -1;
        c.st_mut().raise(DEATH_CRY);
    }
    let c = &mut w.chars.list[who];
    if c.state_step == 3 {
        c.state_step += 1;
        set_animation(c, anim(47, true), 294);
        if c.health != -1 {
            blood::spill(w, Who::Character(DEATH_BLEEDER), DEATH_POINT, 3, 3);
            let c = &mut w.chars.list[who];
            c.health = -1;
            c.st_mut().raise(DEATH_CRY);
        }
    }
}

/// Its move for the frame (stalker.rs:1468-1499): gravity; the heading kept in range; knocked back, it slows to a stop
/// along the push (then is no longer knocked back), else it moves along its heading; turning at once, it moves faster
/// (8 times in the chase, else twice) for the frame; moved against the map with its own step (cleared after); airborne
/// while falling.
fn move_step(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let gravity = w.clock.gravity;
    let c = &mut w.chars.list[who];
    c.fall_speed = c.fall_speed.wrapping_add(gravity);
    let heading = wrap_signed(c.rotation[1] as i32) as i16;
    c.rotation[1] = heading;
    if c.st().has(KNOCKED_BACK) {
        approach(c, delta_time, 6144, 0);
        if c.move_speed == 0 {
            c.st_mut().lower(KNOCKED_BACK);
        }
    } else {
        c.heading = heading;
    }
    let speed = c.move_speed;
    if c.st().has(WARP_TURN) {
        let times = if c.control_state == STALK_FIRST { 8 } else { 2 };
        c.move_speed = c.move_speed.wrapping_mul(times);
    }
    if delta_time != 0 {
        let (dx, dz) = (c.st().step_x, c.st().step_z);
        move_character(w, who, dx, dz);
    }
    let c = &mut w.chars.list[who];
    c.st_mut().step_z = 0;
    c.st_mut().step_x = 0;
    c.move_speed = speed;
    if c.fall_speed != 0 {
        c.st_mut().raise(AIRBORNE);
    } else {
        c.st_mut().lower(AIRBORNE);
    }
}

/// Its animation for the frame (stalker.rs:1509-1610): the head's mesh; animations that blend between states take the
/// keyframes the state changes chose (its to keyframe plus each animation's first) in the shared table; the lunge
/// (7), the lunge from the crawl (37) and the crawl (30) play at its speed (at least 0.1 or 1.5 metres a second, 30.67
/// keyframes a metre; the lunge's keyframes 50-58 at 24 a second, 59-65 at 32). Then it is placed and its animation
/// played. In the lunge's keyframes 60-65 its claw attacks Harry from its middle toward the claw's tip. Its head turns
/// toward Harry while it chases him within three metres and 45 degrees and he goes where expected, at 45 degrees a
/// second; else back.
fn animate(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &w.chars.list[who];
    if c.kind == STALKER_KIND
        && let Some(m) = w.chars.models.kind_mut(STALKER_KIND)
    {
        m.skeleton.show_parts(&HEAD_HIDDEN, false);
        m.skeleton.show_parts(&HEAD_SHOWN, true);
    }
    let c = &w.chars.list[who];
    let to = c.st().to_keyframe as i32;
    let status = c.anim.status as usize;
    let speed = c.move_speed;
    let by_speed = |least: i32| ((if speed > least { speed } else { least } as i64 * 125_624) >> 12) as i32;
    let keyframe = c.anim.time >> 12;
    let table_at = table(w);
    let table = &mut w.chars.map_anims[table_at];
    let entry = &mut table[status];
    match status {
        14 => entry.end_keyframe = (to + 50) as i16,
        15 => {
            entry.start_keyframe = (to + 50) as i16;
            entry.duration = Duration::Constant(if (50..=58).contains(&keyframe) {
                98_304
            } else if (59..=65).contains(&keyframe) {
                131_072
            } else {
                by_speed(409)
            });
        }
        75 => entry.duration = Duration::Constant(by_speed(6144)),
        61 => entry.duration = Duration::Constant(by_speed(409)),
        2 | 84 => entry.end_keyframe = to as i16,
        3 | 85 => entry.start_keyframe = to as i16,
        6 | 86 => entry.end_keyframe = (to + 9) as i16,
        7 | 87 => entry.start_keyframe = (to + 9) as i16,
        8 => entry.end_keyframe = (to + 20) as i16,
        9 => entry.start_keyframe = (to + 20) as i16,
        10 => entry.end_keyframe = (to + 25) as i16,
        11 => entry.start_keyframe = (to + 25) as i16,
        48 => entry.end_keyframe = (to + 395) as i16,
        49 => entry.start_keyframe = (to + 395) as i16,
        _ => {}
    }
    let info = table[status];
    let data = w.data.clone();
    let super::Chars { list, models, .. } = &mut w.chars;
    let c = &mut list[who];
    let kind = c.kind;
    let mut claw = None;
    if let Some(m) = models.kind_mut(kind)
        && let Some(file) = m.anim_file.clone()
    {
        let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
        m.bones.fit(1);
        let root = &mut m.bones.list[0];
        root.local = Transform { rotation, translation };
        root.fresh = 0;
        anim::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
        if (60..=65).contains(&(c.anim.time >> 12)) && m.bones.list.len() > CLAW_BONE {
            claw = Some(m.bones.world(CLAW_BONE).apply(CLAW_TIP).map(|v| v << 4));
        }
    }
    if let Some(claw) = claw {
        let c = &w.chars.list[who];
        let [x, y, z] = c.position;
        let middle = y.wrapping_add(c.st().attack_height as i32);
        let heading = maths::atan2(claw[0].wrapping_sub(x), claw[2].wrapping_sub(z)) as i16;
        let reach = length_xz(x.wrapping_sub(claw[0]), z.wrapping_sub(claw[2]));
        let tilt = maths::atan2(reach, claw[1].wrapping_sub(middle)) as i16;
        combat::start_attack(w, who, table_at, 1, CLAW, [x, middle, z], heading, tilt);
    }
    turn_head(w, who);
}

/// Its head turned toward Harry while it chases him within three metres and 45 degrees and he goes where expected
/// (45 degrees a second), else back toward ahead (stalker.rs:1572-1609).
fn turn_head(w: &mut World, who: usize) {
    let step = this_frame(w.clock.delta_time, DEG_45);
    let [hx, _, hz] = w.harry.position;
    let ahead = w.chars.stalkers.ahead;
    let c = &w.chars.list[who];
    let mut head = c.st().head_turn;
    let relax = |turned: i16| {
        let turned = turned as i32;
        (if turned > 0 {
            if turned - step < 0 { 0 } else { turned - step }
        } else if turned + step < 0 {
            turned + step
        } else {
            0
        }) as i16
    };
    if c.control_state == STALK_FIRST || c.control_state == STALK {
        let toward = turn_to(c, hx, hz);
        let distance = distance_to(c, hx, hz);
        if distance < 12_288 && abs16(toward) < DEG_45 {
            if ahead == [c.st().target_x, c.st().target_z] {
                let (want, turned) = (toward as i32, head as i32);
                head = (if want > 0 {
                    if want > turned + step { turned + step } else { want }
                } else if want > turned - step {
                    want
                } else {
                    turned - step
                }) as i16;
            }
        } else {
            head = relax(head);
        }
    } else {
        head = relax(head);
    }
    let data = w.data.clone();
    let kind = w.chars.list[who].kind;
    if let Some(m) = w.chars.models.kind_mut(kind)
        && m.bones.list.len() > HEAD_BONE
    {
        m.bones.turn(&data, HEAD_BONE, 0, 0, head as i32);
    }
    w.chars.list[who].st_mut().head_turn = head;
}

// ---- Its collision shape ----------------------------------------------------------------------------------------------

/// A row of one of the keyframe tables: `row` of `table` (named `name`) for status `status`. `blend_next` marks a
/// played animation's next keyframe (`play!`'s second row): there the row after the last is the last, as the game
/// reads it only on the animation's last keyframe, where its weight is 0. Any other row outside the table stops, named.
fn row<'a>(table: &'a [ShapeKeyframe], name: &str, row: i32, status: i32, blend_next: bool) -> &'a ShapeKeyframe {
    match usize::try_from(row) {
        Ok(r) if r < table.len() => &table[r],
        Ok(r) if blend_next && r == table.len() && r > 0 => &table[r - 1],
        _ => panic!("the grey child's shape: status {status} reads row {row} of {name}, which has {} rows", table.len()),
    }
}

/// Its collision shape for the frame, from its animation's keyframes (stalker.rs:1617-1755): between the running map's
/// keyframe tables, by the animation's time, or from the keyframes a state change chose; then its offsets turned by its
/// heading.
fn update_shape(w: &mut World, who: usize) {
    let data = w.data.clone();
    let shapes: &StalkerShapes = data
        .maps
        .map(&w.map.name)
        .and_then(|m| m.stalker_shapes.as_ref())
        .unwrap_or_else(|| panic!("the running map {} has no grey children's shapes", w.map.name));
    let c = &mut w.chars.list[who];
    let keyframe = c.anim.time >> 12;
    let from = c.st().from_keyframe as i32;
    let to = c.st().to_keyframe as i32;
    let status = c.anim.status as i32;
    macro_rules! t {
        ($name:ident, $row:expr) => {
            row(&shapes.$name, stringify!($name), $row, status, false)
        };
    }
    // A table's rows `keyframe - first` (from row `offset`) and the next (past the table's end only on the last
    // keyframe, where its weight is 0).
    macro_rules! play {
        ($name:ident, $offset:expr, $first:expr) => {
            blend_shape(
                c,
                t!($name, $offset + keyframe - $first),
                row(&shapes.$name, stringify!($name), $offset + keyframe - $first + 1, status, true),
            )
        };
    }
    match status {
        16 | 18 => blend_shape(c, t!(from_461, 15), t!(base, 0)),
        17 | 19 => set_shape(c, t!(base, 0)),
        76 => {
            if from == -1 {
                blend_shape(c, t!(pose_52, 0), t!(from_353, 0));
            } else {
                blend_shape(c, t!(from_50, 20), t!(from_353, 0));
            }
        }
        42 => blend_shape(c, t!(pose_52, 0), t!(from_353, 0)),
        43 | 77 => play!(from_353, 0, 353),
        62 | 63 => set_shape(c, t!(from_353, 8)),
        38 => blend_shape(c, t!(pose_34, 0), t!(from_339, 0)),
        78 => {
            if from == -1 {
                blend_shape(c, t!(pose_34, 0), t!(from_339, 0));
            } else {
                blend_shape(c, t!(from_129, from), t!(from_339, 0));
            }
        }
        39 | 79 => play!(from_339, 0, 339),
        64 | 65 => set_shape(c, t!(from_339, 0)),
        40 => blend_shape(c, t!(pose_36, 0), t!(from_346, 0)),
        80 => {
            if from == -1 {
                blend_shape(c, t!(pose_36, 0), t!(from_346, 0));
            } else {
                blend_shape(c, t!(from_158, from), t!(from_346, 0));
            }
        }
        41 | 81 => play!(from_346, 0, 346),
        66 | 67 => set_shape(c, t!(from_346, 6)),
        44 => set_shape(c, t!(from_362, 0)),
        45 => play!(from_362, 0, 362),
        46 | 82 => set_shape(c, t!(from_378, 0)),
        47 | 83 => play!(from_378, 0, 378),
        72 => blend_shape(c, t!(base, 0), t!(from_96, 6)),
        20 => blend_shape(c, t!(base, 0), t!(from_96, 0)),
        21 | 73 => play!(from_96, 0, 96),
        48 => {
            if to != 0 {
                blend_shape(c, t!(from_362, from), t!(from_394, to));
            } else {
                set_shape(c, t!(from_394, 0));
            }
        }
        49 => play!(from_394, 0, 394),
        50 => match to {
            83 => blend_shape(c, t!(from_378, 5), t!(from_407, 1)),
            23 => blend_shape(c, t!(from_50, from + 20), t!(from_407, 1)),
            25 => blend_shape(c, t!(from_129, from), t!(from_407, 1)),
            27 => blend_shape(c, t!(from_158, from), t!(from_407, 1)),
            _ => {}
        },
        51 => play!(from_407, 0, 407),
        52 | 53 => set_shape(c, t!(pose_52, 0)),
        34 | 35 => set_shape(c, t!(pose_34, 0)),
        36 | 37 => set_shape(c, t!(pose_36, 0)),
        54 => set_shape(c, t!(from_427, 0)),
        55 => {
            // The idle crawl loops: its last keyframe blends into its first.
            let next = if keyframe - 427 != 15 { keyframe - 426 } else { 0 };
            blend_shape(c, t!(from_427, keyframe - 427), t!(from_427, next));
        }
        68 | 70 => blend_shape(c, t!(from_477, from), t!(from_461, 0)),
        69 | 71 => {
            play!(from_461, 0, 461);
            c.st_mut().attack_height = c.shape.eyes;
        }
        22 => blend_shape(c, t!(pose_52, 0), t!(from_50, 20)),
        23 => play!(from_50, 20, 107),
        24 => blend_shape(c, t!(pose_34, 0), t!(from_129, 0)),
        25 => play!(from_129, 0, 129),
        26 => blend_shape(c, t!(pose_36, 0), t!(from_158, 0)),
        27 => play!(from_158, 0, 158),
        14 => blend_shape(c, t!(from_477, from), t!(from_50, to)),
        15 => {
            play!(from_50, 0, 50);
            c.st_mut().attack_height = -2867;
            c.st_mut().from_keyframe = 15;
        }
        2 | 84 => blend_shape(c, t!(from_50, 19 + from), t!(from_0, to)),
        3 | 85 => play!(from_0, 0, 0),
        6 | 86 => blend_shape(c, t!(from_50, 19 + from), t!(from_0, 3 + to)),
        7 | 87 => play!(from_0, 4, 10),
        4 | 88 => blend_shape(c, t!(from_50, from - 1 + 20), t!(from_4, 0)),
        5 | 89 => play!(from_4, 0, 4),
        8 => blend_shape(c, t!(from_129, from), t!(from_20, to)),
        9 => play!(from_20, 0, 20),
        10 => {
            if to >= 2 {
                blend_shape(c, t!(from_129, from), t!(from_20, 3 + to));
            } else {
                set_shape(c, t!(from_20, 5));
            }
        }
        11 => play!(from_20, 5, 25),
        91 => {
            // Played backward.
            blend_shape(c, t!(from_158, keyframe - 158 + 1), t!(from_158, keyframe - 158));
        }
        60 => {
            if from == 15 {
                blend_shape(c, t!(from_50, 19), t!(from_477, 0));
            } else if from == 55 {
                blend_shape(c, t!(from_427, to), t!(from_477, 0));
            }
        }
        61 | 75 => {
            // The crawl loops: its last keyframe blends into its first.
            let next = if keyframe - 477 != 29 { keyframe - 476 } else { 0 };
            blend_shape(c, t!(from_477, keyframe - 477), t!(from_477, next));
        }
        _ => {}
    }
    turn_shape_offsets(&data, c);
}

// ---- Its cries ----------------------------------------------------------------------------------------------------------

/// Its cries (stalker.rs:1763-1820): with none queued, the timer runs while it is calm (not hunting, not down, not lying
/// in wait), drawing a random number each frame (unused). A queued cry plays when its timer reaches it: the cry of pain
/// between 0.2 and 1.2 seconds, the attack between 0.6 and 1.6, the grab between 0.2 and 1.2 (each once: the timer jumps
/// a second), the call after half a second (7 in 8); each is done past its end (1.8, 2.8, 3 seconds).
fn update_sounds(w: &mut World, s: &mut Services<'_>, who: usize) {
    const LOUDNESS: i32 = 128;
    let delta_time = w.clock.delta_time;
    let tick = |st: &mut Stalker| st.sound_timer = st.sound_timer.wrapping_add(delta_time as u16);
    let jump = |st: &mut Stalker| st.sound_timer = st.sound_timer.wrapping_add(4096);
    let between = |st: &Stalker, from: i32, to: i32| st.sound_timer as i32 > from && (st.sound_timer as i32) < to;
    let c = &mut w.chars.list[who];
    let at = c.position;
    let posed = c.control_state == POSE_12;
    let st = c.st_mut();
    if st.sound_priority == 0 {
        if !st.has(HUNTING) && !st.has(DOWN) && !posed {
            tick(st);
            w.random.next_15_bits();
        }
        return;
    }
    let sound = st.sound as i32;
    let mut play = false;
    match sound {
        SFX_PAIN => {
            if between(st, 819, 4915) {
                play = true;
                jump(st);
            } else if st.sound_timer as i32 > 7372 {
                st.sound_priority = 0;
            }
            tick(st);
        }
        SFX_ATTACK => {
            tick(st);
            if st.sound_timer as i32 <= 2457 || st.sound_timer as i32 >= 6553 {
                if st.sound_timer as i32 > 11_468 {
                    st.sound_priority = 0;
                }
            } else {
                play = true;
                jump(st);
            }
        }
        SFX_CALL => {
            tick(st);
            if st.sound_timer as i32 > 2048 {
                if roll(w, 8) != 0 {
                    requests::play_at(w, s, SFX_CALL, at, LOUDNESS, 0);
                }
                w.chars.list[who].st_mut().sound_priority = 0;
            }
        }
        SFX_GRAB => {
            tick(st);
            if between(st, 819, 4915) {
                play = true;
                jump(st);
            } else if st.sound_timer as i32 > 12_288 {
                st.sound_priority = 0;
            }
        }
        _ => {}
    }
    if play {
        requests::play_at(w, s, sound, at, LOUDNESS, 0);
    }
}

/// Its cry `sound` queued unless one as urgent is (the cry of pain over the others): it plays after a random moment
/// (under 0.2 seconds for pain, 0.3 for the others); the cry it replaces stops (stalker.rs:1826-1840).
fn cry(w: &mut World, s: &mut Services<'_>, who: usize, sound: i32) {
    let (priority, delay) = match sound {
        SFX_PAIN => (3, 819),
        SFX_ATTACK | SFX_CALL | SFX_GRAB => (2, 1228),
        _ => return,
    };
    if (w.chars.list[who].st().sound_priority as i32) < priority {
        let timer = (w.random.next_15_bits() % delay) as u16;
        let st = w.chars.list[who].st_mut();
        st.sound_priority = priority as u8;
        st.sound_timer = timer;
        let playing = st.sound as i32;
        requests::stop(w, s, playing);
        w.chars.list[who].st_mut().sound = sound as i16;
    }
}

#[cfg(test)]
mod tests;
