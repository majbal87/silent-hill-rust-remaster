// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Floatstinger: the grown Twinfeeler, a giant moth that flies about Harry, stings him and spits acid at him (map4_s05).
//!
//! It waits hidden below until the place's event raises it (`enter`), then fights (`fight`): it flies to a spot near Harry
//! (`fly_to`), turning toward him, keeping clear of the room's three obstacles (`keep_clear`), and from there now and then
//! stings him from close by or spits acid at him from up to 6.5 metres. Hit hard enough it recoils (`recoil`, which also has
//! it fall dead, then `die`), then stays enraged for a while: it turns, flies and climbs faster and spits three globs at
//! once. Each frame (`update`) it also takes the frame's hits (`take_damage`), moves against the map (`move_step`), flaps its
//! wings at a rate its speed and turning set (`flap_rate`), plays its animation and wing beats (`animate`) and sets its
//! collision shape from three of its bones (`update_shape`).
//!
//! Its own values are its `Floatstinger`. What the game keeps with the place rather than with the character is `Work` (the
//! place's one Floatstinger): its flap rate, the recoil's timer and bends, the spit pause, the obstacle push, Harry's trail.
//!
//! Left out, what the game never calls: control state 4 (nothing sets it; it does nothing) and the debug marker.
//!
//! Facts: the translation's actor/enemy/floatstinger.rs, and its tables read from the player's disc (map4_s05's file).
//!
//! The original game's bug fixed: its cry of pain played at a place it never set (leftover data); here at the Floatstinger.
//! Bug kept (it changes nothing heard or seen): the flap rate is meant to move toward its target at 6 a second; the original's
//! clamps set it at once.
//!
//! Fixed numbers, who decided them (the game's own, all): every speed, reach, chance, time and keyframe below, each where it
//! is; its bones' numbers and limits; the obstacles; the sounds.

use engine::Services;
use engine::named::Value;

use super::enemy::{deg, length_xz, q12, set_animation, this_frame};
use super::{Character, KindState, npc, with_space};
use crate::anim::{self as animation, Duration, Pose};
use crate::combat;
use crate::effects::acid;
use crate::events;
use crate::maths::{self, Transform, atan2, cos, sin, wrap_signed};
use crate::physics::STATE_4;
use crate::sound::requests;
use crate::World;

/// Its kind.
const KIND: i32 = 15;

/// Control states: before it is set up; fighting; recoiling from hits (or falling dead); its entrance; dead.
const NONE: u8 = 0;
const FIGHT: u8 = 2;
const RECOIL: u8 = 3;
const ENTER: u8 = 5;
const DEAD: u8 = 6;

/// An anim status.
const fn anim(anim: u8, active: bool) -> u8 {
    anim << 1 | active as u8
}

/// Its animations: the sting, its death, hovering (a loop of two wing beats), spitting acid.
const STING: u8 = 1;
const DIE: u8 = 5;
const HOVER: u8 = 9;
const SPIT: u8 = 12;

/// Its flags: enraged (from the start on hard, else after a long recoil until its rage timer has run out and it attacks); the
/// recoil came from its damage over 1200; this sting has counted; it has spat (no more until its spit timer runs out); this
/// stretch of the animation has sounded.
const ENRAGED: i16 = 1 << 0;
const BADLY_HURT: i16 = 1 << 1;
const STING_COUNTED: i16 = 1 << 2;
const SPAT: i16 = 1 << 3;
const SOUNDED: i16 = 1 << 4;

/// The character flags it sets on itself: no radio static, hit.
const NO_RADIO_STATIC_HIT: i16 = 0x104;

/// The difficulties.
const EASY: i32 = -1;
const HARD: i32 = 1;

/// Its sounds: a wing beat, the sting's swing, its cry of pain, the sting, the spit, its death cry.
const WING_BEAT: i32 = 1568;
const SWING: i32 = 1569;
const PAIN: i32 = 1570;
const STING_SOUND: i32 = 1571;
const SPIT_SOUND: i32 = 1572;
const DEATH_CRY: i32 = 1573;

/// Its sting's attack.
const STING_ATTACK: i32 = 59;

/// The story flags: set once it has entered (it is then set up at its spot at once); set when it falls dead; set by the
/// place's scene after it, once it has placed it.
const ENTERED: i32 = 349;
const KILLED: i32 = 350;
const AFTER_FIGHT: i32 = 351;

/// Where it enters and where it is set up once it has entered, and its flying height.
const ENTRANCE_X: i32 = q12(-113.5);
const SPOT_X: i32 = q12(-114.5);
const SPOT_Z: i32 = q12(108.0);
const FLYING_Y: i32 = q12(2.0);

/// Its 15 bent bones, the first three about z then by turns about x and y (their numbers, how far each bends).
const BEND_BONES: [usize; 15] = [6, 7, 8, 14, 15, 17, 18, 20, 21, 23, 24, 26, 27, 29, 30];
const BEND_LIMITS: [i16; 15] = [64, -256, -384, 192, 320, -64, -320, 320, -448, -192, 448, 0, 704, 256, -704];

/// The room's obstacles: their extent on x and z and their top (y down).
#[derive(Clone, Copy)]
struct Obstacle {
    x_min: i32,
    x_max: i32,
    z_min: i32,
    z_max: i32,
    top: i32,
}
const OBSTACLES: [Obstacle; 3] = [
    Obstacle { x_min: q12(-124.0), x_max: q12(-115.5), z_min: q12(96.0), z_max: q12(112.0), top: q12(1.5) },
    Obstacle { x_min: q12(-121.0), x_max: q12(-115.0), z_min: q12(96.0), z_max: q12(103.0), top: -5324 },
    Obstacle { x_min: q12(-118.5), x_max: q12(-116.5), z_min: q12(99.0), z_max: q12(101.0), top: q12(-5.0) },
];

/// The sting's two ends on bone 5, the spit's mouth on bone 9 (256ths).
const STING_POINTS: [[i32; 3]; 2] = [[-30, -10, -5], [34, -2, 0]];
const MOUTH: [i32; 3] = [20, -8, 0];

/// Three points on its body that set its collision shape (256ths) and their bones.
const SHAPE_POINTS: [[i32; 3]; 3] = [[0, 0, 0], [138, -53, 0], [-28, 0, 0]];
const SHAPE_BONES: [usize; 3] = [1, 6, 5];

/// A Floatstinger's own values: its flags; its heading at the end of the last frame; its turning speed; while not 0 and far from
/// its spot, it keeps its course (nothing starts it); the heading it steers along; its damage (whole units) since its last recoil
/// and since its last long one; the time before it may spit again; its rage's time left; the sting's sound has played; its wing
/// beats' loudness times 2; its recent damage (falling by 150 a second, what it takes cut to keep it under 300, easy 500); the
/// heading around an obstacle it keeps for a while, and that while.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Floatstinger {
    pub flags: i16,
    pub last_heading: i16,
    pub turn_speed: i16,
    pub hold_timer: i32,
    pub steer: i16,
    pub hurt: u16,
    pub hurt_long: u16,
    pub spit_timer: u16,
    pub rage_timer: i32,
    pub sting_sounded: u8,
    pub beat_loudness: i16,
    pub recent_damage: i32,
    pub detour: i16,
    pub detour_timer: i16,
}

/// What the place keeps for its Floatstinger: the rate it flaps its wings at (keyframes a second), its recoil's timer, its spit
/// pause, the push that keeps it clear of an obstacle, how far its bottom is below the obstacle's top, Harry's places over the
/// last 8 frames (the newest first), its 15 bones' bends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub flap_rate: i32,
    pub recoil_timer: i32,
    pub spit_pause: i16,
    pub push_x: i16,
    pub push_below: i16,
    pub push_z: i16,
    pub trail: [[i32; 3]; 8],
    pub bends: [i16; 15],
}

impl Default for Work {
    /// As the place's file holds them: the flap rate 13, the spit pause normal's.
    fn default() -> Work {
        Work { flap_rate: q12(13.0), recoil_timer: 0, spit_pause: q12(3.2) as i16, push_x: 0, push_below: 0, push_z: 0, trail: [[0; 3]; 8], bends: [0; 15] }
    }
}

impl Floatstinger {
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

impl Character {
    fn fl(&self) -> Floatstinger {
        match &self.kind_state {
            KindState::Floatstinger(st) => *st,
            _ => Floatstinger::default(),
        }
    }

    fn fl_mut(&mut self) -> &mut Floatstinger {
        if !matches!(self.kind_state, KindState::Floatstinger(_)) {
            self.kind_state = KindState::Floatstinger(Floatstinger::default());
        }
        match &mut self.kind_state {
            KindState::Floatstinger(st) => st,
            _ => unreachable!("made just above"),
        }
    }
}

/// Its own values on the named line.
pub(super) fn named(st: &Floatstinger, put: &mut dyn FnMut(&str, Value)) {
    for (name, n) in [
        ("floatstinger.flags", st.flags as i64),
        ("floatstinger.last_heading", st.last_heading as i64),
        ("floatstinger.turn_speed", st.turn_speed as i64),
        ("floatstinger.hold_timer", st.hold_timer as i64),
        ("floatstinger.steer", st.steer as i64),
        ("floatstinger.hurt", st.hurt as i64),
        ("floatstinger.hurt_long", st.hurt_long as i64),
        ("floatstinger.spit_timer", st.spit_timer as i64),
        ("floatstinger.rage_timer", st.rage_timer as i64),
        ("floatstinger.sting_sounded", st.sting_sounded as i64),
        ("floatstinger.beat_loudness", st.beat_loudness as i64),
        ("floatstinger.recent_damage", st.recent_damage as i64),
        ("floatstinger.detour", st.detour as i64),
        ("floatstinger.detour_timer", st.detour_timer as i64),
    ] {
        put(name, Value::Int(n));
    }
}

/// What the place keeps for it, on the named line.
pub(super) fn named_work(work: &Work, put: &mut dyn FnMut(String, Value)) {
    let ints = |xs: &[i32]| Value::List(xs.iter().map(|&n| Value::Int(n as i64)).collect());
    put("floatstinger.flap_rate".into(), Value::Int(work.flap_rate as i64));
    put("floatstinger.recoil_timer".into(), Value::Int(work.recoil_timer as i64));
    put("floatstinger.spit_pause".into(), Value::Int(work.spit_pause as i64));
    put("floatstinger.push".into(), ints(&[work.push_x as i32, work.push_below as i32, work.push_z as i32]));
    put("floatstinger.trail".into(), ints(&work.trail.iter().flatten().copied().collect::<Vec<_>>()));
    put("floatstinger.bends".into(), ints(&work.bends.map(|b| b as i32)));
}

/// `a` times `b` (4.12), through 64 bits.
fn mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// `a` times `b` (4.12), in 32 bits.
fn mul32(a: i32, b: i32) -> i32 {
    a.wrapping_mul(b) >> 12
}

/// A random number: `low` and up, below `low + count`.
#[cfg_attr(feature = "compare", track_caller)]
fn random(w: &mut World, low: i32, count: u32) -> i32 {
    ((w.random.next_15_bits() as u32 % count) as i32).wrapping_add(low)
}

/// How far `angle` is from `heading`, 0 to 180 degrees.
fn off_by(angle: i32, heading: i16) -> i32 {
    wrap_signed(angle.wrapping_sub(heading as i32)).abs()
}

/// The point `point` (256ths) on bone `index`, in the world (4096ths).
fn bone_point(w: &mut World, index: usize, point: [i32; 3]) -> [i32; 3] {
    let Some(model) = w.chars.models.kind_mut(KIND) else { return [0; 3] };
    model.bones.fit(index + 1);
    let world: Transform = model.bones.world(index);
    world.apply(point).map(|v| v << 4)
}

/// A sound played at (`x`, `y`, `z`).
fn sound(w: &mut World, s: &mut Services<'_>, id: i32, at: [i32; 3], loudness: i32) {
    requests::play_at(w, s, id, at, loudness, 0);
}

/// Its frame: set up when new; while time runs, the frame's hits, its control state and move; then its animation, its
/// collision shape, its heading kept for the next frame.
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        init(w, who);
    }
    if w.clock.delta_time != 0 {
        take_damage(w, s, who);
        control(w, s, who);
        move_step(w, who);
    }
    animate(w, s, who);
    update_shape(w, who);
    let c = &mut w.chars.list[who];
    let rotation = c.rotation[1];
    c.fl_mut().last_heading = rotation;
}

/// Set up: 4000 health (hard: 6000), still, collision state 4; by its spawn's state step its entrance hovering, wing beats silent
/// for a while (step 3), or fighting at its spot facing -x (step 4); no bends; its spit pause by the difficulty, enraged from the
/// start on hard.
fn init(w: &mut World, who: usize) {
    let difficulty = w.save.difficulty;
    let c = &mut w.chars.list[who];
    c.kind_state = KindState::Floatstinger(Floatstinger::default());
    c.anim.alpha = 0;
    c.health = if difficulty == HARD { q12(6000.0) } else { q12(4000.0) };
    c.move_speed = 0;
    c.fall_speed = 0;
    c.shape.state = STATE_4;
    match c.state_step {
        3 => {
            c.control_state = ENTER;
            set_animation(c, anim(HOVER, true) as i32, 191);
            c.fl_mut().beat_loudness = -0x90;
        }
        4 => {
            c.position = [SPOT_X, FLYING_Y, SPOT_Z];
            c.control_state = FIGHT;
            set_animation(c, anim(HOVER, true) as i32, 191);
            c.rotation[1] = deg(-90.0) as i16;
        }
        _ => {}
    }
    c.state_step = 0;
    c.damage = 0;
    c.push = [0; 3];
    c.heading = c.rotation[1];
    c.fl_mut().last_heading = c.rotation[1];
    c.flags |= NO_RADIO_STATIC_HIT;
    if difficulty == HARD {
        c.fl_mut().raise(ENRAGED);
    }
    let work = &mut w.chars.floatstinger;
    work.push_z = 0;
    work.push_x = 0;
    work.bends = [0; 15];
    work.recoil_timer = 0;
    work.spit_pause = if difficulty == HARD {
        q12(2.4) as i16
    } else if difficulty == EASY {
        q12(4.0) as i16
    } else {
        q12(3.2) as i16
    };
}

/// The frame's hits: its recent damage falls by 150 a second, and a hit is cut so that it stays under 300 (easy: 500). Its
/// health drops by the rest (while Harry is dead, to 1 at least) and it cries out. Dead, or hurt by over 1000 since its last
/// recoil or 1200 since its last long one while it fights and hovers, it recoils. Harry takes no damage once it is dead.
fn take_damage(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let difficulty = w.save.difficulty;
    let harry_dead = w.harry.dead;
    w.harry.damage_disabled = false;
    let c = &mut w.chars.list[who];
    let recent = c.fl().recent_damage.wrapping_sub(this_frame(delta_time, q12(150.0))).max(0);
    c.fl_mut().recent_damage = recent;
    let hovering = c.anim.status == anim(HOVER, true);
    let mut cry = None;
    if c.damage > 0 {
        let most = if difficulty == EASY { q12(500.0) } else { q12(300.0) };
        let recent = c.fl().recent_damage.wrapping_add(c.damage);
        c.fl_mut().recent_damage = recent;
        if most < recent {
            c.damage = c.damage.wrapping_sub(recent.wrapping_sub(most));
            c.fl_mut().recent_damage = most;
            if c.damage < 0 {
                c.damage = 0;
            }
        }
        let mut health = c.health.wrapping_sub(c.damage);
        if harry_dead {
            if health <= 0 {
                health = 1;
            }
        } else if health < 0 {
            health = 0;
        }
        c.health = health;
        let whole = c.damage >> 12;
        let st = c.fl_mut();
        st.hurt = (st.hurt as i32).wrapping_add(whole) as u16;
        st.hurt_long = (st.hurt_long as i32).wrapping_add(whole) as u16;
        cry = Some(c.position);
        let st = c.fl();
        if c.health == 0 || ((st.hurt > 1000 || st.hurt_long > 1200) && c.control_state == FIGHT && hovering) {
            c.fl_mut().hurt = 0;
            c.control_state = RECOIL;
            if c.fl().hurt_long > 1200 {
                c.fl_mut().hurt_long = 0;
                c.fl_mut().raise(BADLY_HURT);
            }
        }
    }
    if c.fl().hurt_long > 1200 && c.control_state == FIGHT && hovering {
        let st = c.fl_mut();
        st.hurt = 0;
        st.hurt_long = 0;
        c.control_state = RECOIL;
        c.fl_mut().raise(BADLY_HURT);
    }
    c.damage = 0;
    c.push = [0; 3];
    let dead = c.health == 0;
    w.harry.damage_disabled = dead;
    if let Some(at) = cry {
        sound(w, s, PAIN, at, 128);
    }
}

/// Its control state: out of the sting, the sting's count and its mark are cleared; then the state's own.
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    if c.anim.status != anim(STING, true) {
        c.attack.phase = 0;
        c.fl_mut().lower(STING_COUNTED);
    }
    match c.control_state {
        FIGHT => fight(w, s, who),
        RECOIL => recoil(w, who),
        ENTER => enter(w, who),
        DEAD => die(w, s, who),
        _ => {}
    }
}

/// Where Harry is, for its spot: in the alcove, in its mouth, elsewhere.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Round {
    Alcove,
    Mouth,
    Open,
}

/// Fights. Its spot: Harry in the alcove around (-117.5, 100), on the line from its middle through him, 1.2 metres past him
/// (stinging: 0.6), a metre up; in the alcove's mouth, 2.5 metres toward -x of him and 0.8 below him; elsewhere, 1.2 metres
/// (stinging: 0.6) from him on its side, at its flying height, pushed clear of the obstacles.
///
/// Hovering, it flies there, facing Harry from it; its rage and spit timers run down. Level with Harry within 1.5 metres, facing
/// him within 90 and 30 degrees, one time in eight it stings. Otherwise, not waiting to spit, within 6.5 metres, facing him
/// within 90 and 15 degrees, under 8 metres high and he not frozen, one time in four it spits. While it stings, it flies on until
/// keyframe 17; from 18 to 24 it stops, counts the sting once, and its sting (two points on bone 5) attacks Harry. While it spits,
/// it flies on until keyframe 17, then stops and once spits. Last, Harry's place joins his trail.
fn fight(w: &mut World, s: &mut Services<'_>, who: usize) {
    let harry = w.harry.position;
    let c = &w.chars.list[who];
    let at = c.position;
    let stinging = c.anim.status == anim(STING, true);
    let in_z = harry[2] > q12(96.0) && harry[2] < q12(103.0);
    let round;
    let mut spot = [0; 3];
    if harry[0] > q12(-120.0) && harry[0] < q12(-115.0) && in_z {
        round = Round::Alcove;
        let (dx, dz) = (harry[0].wrapping_add(q12(117.5)), harry[2].wrapping_sub(q12(100.0)));
        let distance = length_xz(dx, dz);
        let angle = atan2(dx, dz) as i16;
        let beyond = if stinging { q12(0.6) } else { q12(1.2) };
        let past = |along: i32| mul32(distance.wrapping_add(beyond), along);
        spot[0] = past(sin(&w.data, angle as i32)).wrapping_sub(q12(117.5));
        spot[1] = q12(-1.0);
        spot[2] = past(cos(&w.data, angle as i32)).wrapping_add(q12(100.0));
    } else if harry[0] > q12(-121.0) && harry[0] < q12(-120.0) && in_z {
        round = Round::Mouth;
        spot = [harry[0].wrapping_sub(q12(2.5)), harry[1].wrapping_add(q12(0.8)), harry[2]];
    } else {
        round = Round::Open;
        let angle = atan2(at[0].wrapping_sub(harry[0]), at[2].wrapping_sub(harry[2])) as i16;
        // Stinging: 39 * 63 / 4096, about 0.6 metres.
        let off = |along: i32| if stinging { mul32(along.wrapping_mul(39), 63) } else { mul32(along, q12(1.2)) };
        let near = [harry[0].wrapping_add(off(sin(&w.data, angle as i32))), FLYING_Y, harry[2].wrapping_add(off(cos(&w.data, angle as i32)))];
        keep_clear(w, who, near);
        let work = &w.chars.floatstinger;
        spot = [near[0].wrapping_add(work.push_x as i32), near[1], near[2].wrapping_add(work.push_z as i32)];
    }
    let facing = atan2(harry[0].wrapping_sub(spot[0]), harry[2].wrapping_sub(spot[2])) as i16;

    let c = &w.chars.list[who];
    let (status, keyframe) = (c.anim.status, c.anim.time >> 12);
    if status == anim(HOVER, true) {
        hover(w, who, spot, facing, round);
    } else if status == anim(STING, true) {
        if keyframe > 0 && keyframe < 18 {
            fly_to(w, who, spot, facing);
            w.chars.list[who].fl_mut().sting_sounded = 0;
        } else if keyframe > 17 && keyframe < 25 {
            strike(w, s, who);
        }
    } else if status == anim(SPIT, true) {
        if keyframe > 0 && keyframe < 18 {
            fly_to(w, who, spot, facing);
        } else {
            w.chars.list[who].move_speed = 0;
            if !w.chars.list[who].fl().has(SPAT) {
                spit(w, s, who);
            }
        }
    }

    let trail = &mut w.chars.floatstinger.trail;
    trail.copy_within(0..7, 1);
    trail[0] = harry;
}

/// Hovering: it flies to its spot, its timers run down, and it may sting or spit.
fn hover(w: &mut World, who: usize, spot: [i32; 3], facing: i16, round: Round) {
    fly_to(w, who, spot, facing);
    let delta_time = w.clock.delta_time;
    let harry = w.harry.position;
    let c = &mut w.chars.list[who];
    let st = c.fl_mut();
    st.rage_timer = st.rage_timer.wrapping_sub(delta_time);
    if st.rage_timer < 0 {
        st.rage_timer = 0;
    }
    if st.has(SPAT) {
        st.spit_timer = (st.spit_timer as i32).wrapping_sub(delta_time).max(0) as u16;
        if st.spit_timer == 0 {
            st.lower(SPAT);
        }
    }
    let at = c.position;
    let (dx, dz) = (harry[0].wrapping_sub(at[0]), harry[2].wrapping_sub(at[2]));
    let to_harry = atan2(dx, dz) as i16 as i32;
    let distance = length_xz(dx, dz);
    let level = harry[1].wrapping_sub(at[1]).wrapping_abs() < q12(0.05);
    // The chance's draw, only where it applies (the game's order).
    let close = level && distance < q12(1.5) && round != Round::Mouth && w.random.next_15_bits() % 4 != 0;
    let frozen = w.harry.frozen;
    let harry_health = w.harry.health;
    let (heading, rotation) = {
        let c = &w.chars.list[who];
        (c.heading, c.rotation[1])
    };
    if close {
        if harry_health > 0
            && off_by(to_harry, heading) < deg(90.0)
            && off_by(to_harry, rotation) < deg(30.0)
            && !frozen
            && w.random.next_15_bits() % 8 == 0
        {
            let c = &mut w.chars.list[who];
            c.anim.status = anim(STING, false);
            c.fl_mut().lower(SOUNDED);
        }
    } else if !w.chars.list[who].fl().has(SPAT) && distance < q12(6.5) && off_by(to_harry, heading) < deg(90.0) && off_by(to_harry, rotation) < deg(15.0) {
        let height = at[1].wrapping_abs();
        if height < q12(8.0) && !frozen && w.random.next_15_bits() % 4 == 0 {
            w.chars.list[who].anim.status = anim(SPIT, false);
        }
    }
}

/// The sting's strike (keyframes 18 to 24): it stops, counts the sting once, sounds once, and its two points on bone 5 attack
/// Harry. An attack ends its rage once its timer has run out (not on hard).
fn strike(w: &mut World, s: &mut Services<'_>, who: usize) {
    let difficulty = w.save.difficulty;
    let c = &mut w.chars.list[who];
    c.move_speed = 0;
    if !c.fl().has(STING_COUNTED) {
        c.attack.phase = c.attack.phase.wrapping_add(1);
        c.fl_mut().raise(STING_COUNTED);
    }
    let from = bone_point(w, 5, STING_POINTS[0]);
    let to = bone_point(w, 5, STING_POINTS[1]);
    let c = &mut w.chars.list[who];
    if c.fl().sting_sounded == 0 {
        let at = [c.position[0], c.position[1].wrapping_sub(q12(1.0)), c.position[2]];
        c.fl_mut().sting_sounded = 1;
        sound(w, s, STING_SOUND, at, 128);
    }
    let (dx, dz) = (to[0].wrapping_sub(from[0]), to[2].wrapping_sub(from[2]));
    let heading = atan2(dx, dz) as i16;
    let across = length_xz(dx, dz);
    let tilt = atan2(across, to[1].wrapping_sub(from[1])) as i16;
    if let Some(table) = npc::table_named(w, "floatstinger") {
        combat::start_attack(w, who, table, 1, STING_ATTACK, from, heading, tilt);
    }
    let c = &mut w.chars.list[who];
    if difficulty != HARD && c.fl().rage_timer == 0 {
        c.fl_mut().lower(ENRAGED);
    }
}

/// The spit: a glob from its mouth at where Harry is heading (his move over the last 7 frames times 1 to 2 ahead of him, at his
/// box's height, raised by his climb times 1 to 2, at least a metre up and at most 2 metres down), enraged two more to either
/// side of it, scattered; its sound; then it waits its spit pause times 0.75 to 1. Its rage ends once the timer has run out (not
/// on hard).
fn spit(w: &mut World, s: &mut Services<'_>, who: usize) {
    let difficulty = w.save.difficulty;
    let mouth = bone_point(w, 9, MOUTH);
    let harry = w.harry.position;
    let shape = w.harry.shape.clone();
    let old = w.chars.floatstinger.trail[7];
    let heading = atan2(harry[0].wrapping_sub(old[0]), harry[2].wrapping_sub(old[2])) as i16;
    let moved = length_xz(old[0].wrapping_sub(harry[0]), old[2].wrapping_sub(harry[2]));
    let ahead = mul(moved, random(w, q12(1.0), 4096));
    let mut target = [0; 3];
    target[0] = harry[0].wrapping_add(shape.box_x as i32).wrapping_add(mul32(ahead, sin(&w.data, heading as i32)));
    target[2] = harry[2].wrapping_add(shape.box_z as i32).wrapping_add(mul32(ahead, cos(&w.data, heading as i32)));
    let climb = mul(harry[1].wrapping_sub(old[1]), random(w, q12(1.0), 4096)) as i16;
    let box_y = shape.eyes as i32;
    let height = harry[1].wrapping_add(climb as i32).max(q12(-1.0));
    target[1] = if height <= q12(2.0) { box_y.wrapping_add(height) } else { box_y.wrapping_add(q12(2.0)) };

    let c = &w.chars.list[who];
    let at = [c.position[0], c.position[1].wrapping_sub(q12(3.5)), c.position[2]];
    let (rotation, enraged) = (c.rotation[1] as i32, c.fl().has(ENRAGED));
    sound(w, s, SPIT_SOUND, at, 128);
    acid::spit(w, mouth, target);

    if enraged {
        for i in 0..2 {
            let spread = random(w, 0, 2048);
            let angle = random(w, 0, 4096) as i16;
            let side = if i != 0 { deg(90.0) } else { deg(-90.0) };
            let mut scatter = [0; 3];
            let x = target[0].wrapping_add(mul32(spread, sin(&w.data, angle as i32)));
            scatter[0] = x.wrapping_add(sin(&w.data, rotation.wrapping_add(side)));
            let z = target[2].wrapping_add(mul32(spread, cos(&w.data, angle as i32)));
            scatter[2] = z.wrapping_add(cos(&w.data, rotation.wrapping_add(side)));
            let rise = random(w, q12(-0.25), 2048) as i16;
            let y = target[1].wrapping_add(rise as i32);
            // Between Harry's box's height and 3 metres above it.
            let low = y.max(box_y.wrapping_sub(q12(3.0)));
            scatter[1] = if box_y < low { box_y } else { low };
            acid::spit(w, mouth, scatter);
        }
    }
    let pause = mul(w.chars.floatstinger.spit_pause as i32, random(w, q12(0.75), 1024)) as u16;
    let c = &mut w.chars.list[who];
    let st = c.fl_mut();
    st.spit_timer = pause;
    st.raise(SPAT);
    if difficulty != HARD && st.rage_timer == 0 {
        st.lower(ENRAGED);
    }
}

/// Recoils, its flap rate at 13. Dead at its start, the fight is over. The recoil lasts 1.1 seconds (`BADLY_HURT`: 1.6): its speed
/// falls to 0, its fall eases to 0; its 15 bones bend toward their limits over 0.4 seconds (0.6), the mean of a straight and a cosine
/// ease, then back over 0.7 (1.0). At its end the bends are cleared; after `BADLY_HURT` it is enraged for 24 to 40 seconds; it fights
/// again, or dead it stays dead.
fn recoil(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    if w.chars.list[who].health == 0 {
        events::set_story_flag(w, KILLED);
    }
    w.chars.floatstinger.flap_rate = q12(13.0);
    let badly_hurt = w.chars.list[who].fl().has(BADLY_HURT);
    let (bend_time, back_time) = if badly_hurt { (q12(0.6), q12(1.0)) } else { (q12(0.4), q12(0.7)) };
    if bend_time.wrapping_add(back_time) < w.chars.floatstinger.recoil_timer {
        w.chars.floatstinger.recoil_timer = 0;
        w.chars.floatstinger.bends = [0; 15];
        if badly_hurt {
            let rage = random(w, q12(24.0), q12(16.0) as u32);
            let st = w.chars.list[who].fl_mut();
            st.rage_timer = rage;
            st.lower(BADLY_HURT);
            st.raise(ENRAGED);
        }
        let c = &mut w.chars.list[who];
        c.control_state = if c.health != 0 { FIGHT } else { DEAD };
        return;
    }
    w.chars.floatstinger.recoil_timer = w.chars.floatstinger.recoil_timer.wrapping_add(delta_time);
    let t = w.chars.floatstinger.recoil_timer;
    let c = &mut w.chars.list[who];
    let enraged = c.fl().has(ENRAGED);
    c.move_speed = c.move_speed.wrapping_sub(this_frame(delta_time, if enraged { q12(2.5) } else { q12(1.5) })).max(0);
    c.fall_speed = if c.fall_speed > 0 {
        c.fall_speed.wrapping_sub(this_frame(delta_time, if enraged { q12(4.5) } else { q12(1.8) })).max(0)
    } else {
        c.fall_speed.wrapping_sub(this_frame(delta_time, if enraged { q12(-3.0) } else { q12(-0.8) })).min(0)
    };

    // Each bend, t the time into the stretch over its length: the mean of `limit * t` and `limit * (1 - cos(t * 90 degrees))`; on the
    // way back, the limit less that. The divisions truncate.
    let data = std::sync::Arc::clone(&w.data);
    let eased = |limit: i32, t: i32, length: i32| mul32(limit, q12(1.0).wrapping_sub(cos(&data, t.wrapping_shl(10) / length)));
    let bends = &mut w.chars.floatstinger.bends;
    if t < bend_time {
        for (bend, limit) in bends.iter_mut().zip(BEND_LIMITS) {
            let limit = limit as i32;
            let straight = limit.wrapping_mul(t) / bend_time;
            *bend = (straight.wrapping_add(eased(limit, t, bend_time)) >> 1) as i16;
        }
    } else {
        let t = t.wrapping_sub(bend_time);
        for (bend, limit) in bends.iter_mut().zip(BEND_LIMITS) {
            let limit = limit as i32;
            let straight = limit.wrapping_mul(t) / back_time;
            let mean = straight.wrapping_add(eased(limit, t, back_time)) >> 1;
            *bend = limit.wrapping_sub(mean) as i16;
        }
    }
}

/// Dead: its flap rate at 13, it turns and moves no more. Once the place's scene after the fight has placed it, it plays its
/// death (once) with its cry 3.5 metres up from it.
fn die(w: &mut World, s: &mut Services<'_>, who: usize) {
    w.chars.floatstinger.flap_rate = q12(13.0);
    let placed = w.save.story_flag(AFTER_FIGHT);
    let c = &mut w.chars.list[who];
    c.fl_mut().turn_speed = 0;
    c.move_speed = 0;
    if c.anim.status >> 1 != DIE && placed {
        c.anim.status = anim(DIE, false);
        let at = [c.position[0], c.position[1].wrapping_sub(q12(3.5)), c.position[2]];
        sound(w, s, DEATH_CRY, at, 128);
    }
}

/// Its entrance. At first, once the entrance has happened it is set up again at its spot, fighting, its wing beats at full
/// loudness; else it waits hidden, facing -x. Raised by the place's event (state step 1; 2 also has it set up again fighting next
/// frame): shown, it flies up to its flying height, turning to face -x. Its wing beats' loudness counts up to 64.
fn enter(w: &mut World, who: usize) {
    let entered = w.save.story_flag(ENTERED);
    let c = &mut w.chars.list[who];
    let step = c.state_step;
    let mut rise = None;
    match step {
        0 => {
            if entered {
                c.position = [SPOT_X, FLYING_Y, SPOT_Z];
                c.state_step = 4;
                c.control_state = NONE;
                c.fl_mut().beat_loudness = 64;
            } else {
                c.position = [ENTRANCE_X, q12(8.0), SPOT_Z];
                c.rotation[1] = deg(-90.0) as i16;
                c.anim.visible = false;
            }
        }
        1 | 2 => {
            if step == 2 {
                c.control_state = NONE;
                c.state_step = 4;
            }
            c.anim.visible = true;
            rise = Some([c.position[0], FLYING_Y, c.position[2]]);
        }
        _ => {}
    }
    if let Some(spot) = rise {
        fly_to(w, who, spot, deg(-90.0) as i16);
    }
    let st = w.chars.list[who].fl_mut();
    st.beat_loudness = st.beat_loudness.wrapping_add(1).min(64);
}

/// Its move for the frame: along its heading at its speed and falling at its fall speed, against the map (the collision's fall
/// kept aside); pushed clear of the obstacles, again against the map; then it falls only where that leaves it clear of them.
fn move_step(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &w.chars.list[who];
    let heading = c.heading as i32;
    let distance = mul(delta_time, c.move_speed);
    let restore = if distance <= -32768 || distance >= 32768 { 4 } else { 0 };
    let reduce = restore >> 1;
    let x = mul(distance >> reduce, sin(&w.data, heading) >> reduce) << restore;
    let z = mul(distance >> reduce, cos(&w.data, heading) >> reduce) << restore;
    let y = mul(delta_time, c.fall_speed);
    let (_, result) = with_space(w, |physics, space, _| physics.collide_character(space, who, [x, y, z]));
    let fall = result.offset[1];
    let c = &mut w.chars.list[who];
    c.position[0] = c.position[0].wrapping_add(result.offset[0]);
    c.position[2] = c.position[2].wrapping_add(result.offset[2]);
    let at = c.position;
    keep_clear(w, who, at);
    let (px, pz) = (w.chars.floatstinger.push_x as i32, w.chars.floatstinger.push_z as i32);
    let (_, result) = with_space(w, |physics, space, _| physics.collide_character(space, who, [px, 0, pz]));
    let c = &mut w.chars.list[who];
    c.position[0] = c.position[0].wrapping_add(result.offset[0]);
    c.position[2] = c.position[2].wrapping_add(result.offset[2]);
    let would = [c.position[0], c.position[1].wrapping_add(fall), c.position[2]];
    if !keep_clear(w, who, would) {
        w.chars.list[who].position[1] = would[1];
    }
}

/// Plays its animation: stinging, the swing's sound over keyframes 1 to 3, the sting's speed by the difficulty; hovering, the loop at
/// its flap rate, a wing beat at keyframes 191 to 193 and 207 to 209 once its loudness is above 0. Then places its bones, plays
/// the animation, and bends its 15 bent bones by their bends (the first three about z, then by turns about x and y).
fn animate(w: &mut World, s: &mut Services<'_>, who: usize) {
    let delta_time = w.clock.delta_time;
    let Some(table) = npc::table_named(w, "floatstinger") else { return };
    let c = &w.chars.list[who];
    let status = c.anim.status;
    let keyframe = c.anim.time >> 12;
    let above = [c.position[0], c.position[1].wrapping_sub(q12(4.0)), c.position[2]];
    let loudness = c.fl().beat_loudness;
    let sounded = c.fl().has(SOUNDED);
    if status == anim(STING, true) {
        if keyframe > 0 && keyframe < 4 {
            if !sounded {
                sound(w, s, SWING, above, 0x20);
                w.chars.list[who].fl_mut().raise(SOUNDED);
            }
        } else {
            w.chars.list[who].fl_mut().lower(SOUNDED);
        }
        let speed = match w.save.difficulty {
            EASY => q12(26.0),
            HARD => q12(38.0),
            _ => q12(32.0),
        };
        if let Some(entry) = w.chars.map_anims.get_mut(table).and_then(|t| t.get_mut(status as usize)) {
            entry.duration = Duration::Constant(speed);
        }
    } else if status == anim(HOVER, true) {
        let rate = w.chars.floatstinger.flap_rate;
        if let Some(entry) = w.chars.map_anims.get_mut(table).and_then(|t| t.get_mut(status as usize)) {
            entry.duration = Duration::Constant(rate);
        }
        if (keyframe > 190 && keyframe < 194) || (keyframe > 206 && keyframe < 210) {
            if !sounded && loudness > 0 {
                sound(w, s, WING_BEAT, above, (loudness >> 1) as i32);
                w.chars.list[who].fl_mut().raise(SOUNDED);
            }
        } else {
            w.chars.list[who].fl_mut().lower(SOUNDED);
        }
    }

    let Some(info) = w.chars.map_anims.get(table).and_then(|t| t.get(w.chars.list[who].anim.status as usize)).copied() else { return };
    let data = std::sync::Arc::clone(&w.data);
    let super::Chars { list, models, floatstinger, .. } = &mut w.chars;
    let c = &mut list[who];
    let Some(m) = models.kind_mut(KIND) else { return };
    let Some(file) = m.anim_file.clone() else { return };
    let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
    m.bones.fit(1);
    let root = &mut m.bones.list[0];
    root.local = Transform { rotation, translation };
    root.fresh = 0;
    animation::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
    m.bones.fit(BEND_BONES.iter().max().copied().unwrap_or(0) + 1);
    for (i, (&bone, &bend)) in BEND_BONES.iter().zip(floatstinger.bends.iter()).enumerate() {
        let (z, x, y) = if i < 3 {
            (bend, 0, 0)
        } else if i & 1 != 0 {
            (0, bend, 0)
        } else {
            (0, 0, bend as i32)
        };
        m.bones.turn(&data, bone, z, x, y);
    }
}

/// Its collision shape from three points on its body. With Harry's chest below the first, its box spans the first two and its
/// cylinder is 0.4 metres wide; else the first and third, 0.5 wide. The box's middle is the middle of the span's two points within
/// Harry's chest height, else the nearer end. While it stings, its cylinder narrows to 0.3 over keyframes 12 to 15 and widens back
/// over 27 to 30. Its box's bottom is 1.46 metres up (2 once Harry is dead).
fn update_shape(w: &mut World, who: usize) {
    let point: [[i32; 3]; 3] = std::array::from_fn(|i| bone_point(w, SHAPE_BONES[i], SHAPE_POINTS[i]));
    let harry_y = w.harry.position[1];
    let harry_health = w.harry.health;
    let c = &mut w.chars.list[who];
    let at = c.position;
    let mid = |a: [i32; 3], b: [i32; 3], axis: usize| a[axis].wrapping_add(b[axis]) >> 1;
    let (other, radius) = if harry_y.wrapping_sub(q12(1.35)) < point[0][1] {
        c.shape.top = point[1][1].wrapping_sub(at[1]) as i16;
        c.shape.height = point[0][1].wrapping_sub(at[1]) as i16;
        (point[1], q12(0.4))
    } else {
        c.shape.top = point[0][1].wrapping_sub(at[1]) as i16;
        c.shape.height = point[2][1].wrapping_sub(at[1]) as i16;
        (point[2], q12(0.5))
    };
    let head = point[0];
    c.shape.radius = radius as i16;
    c.shape.outer_radius = radius as i16;
    c.shape.box_x = mid(head, other, 0).wrapping_sub(at[0]) as i16;
    c.shape.cylinder_x = c.shape.box_x;
    c.shape.box_z = mid(head, other, 2).wrapping_sub(at[2]) as i16;
    c.shape.cylinder_z = c.shape.box_z;

    let chest = harry_y.wrapping_sub(q12(1.4));
    c.shape.eyes = if mid(point[0], point[1], 1) > chest {
        mid(point[0], point[1], 1).wrapping_sub(at[1]) as i16
    } else if mid(point[0], point[2], 1) < chest {
        mid(point[0], point[2], 1).wrapping_sub(at[1]) as i16
    } else {
        let level = at[1].wrapping_add(q12(1.4)) as i16;
        harry_y.wrapping_sub(level as i32) as i16
    };

    if c.anim.status == anim(STING, true) {
        let time = c.anim.time;
        let keyframe = time >> 12;
        let scale = |radius: &mut i16, by: i32| *radius = mul(*radius as i32, by) as i16;
        if keyframe > 15 && keyframe < 27 {
            scale(&mut c.shape.radius, q12(0.3));
        } else if keyframe > 11 && keyframe < 16 {
            scale(&mut c.shape.radius, q12(1.0).wrapping_sub(mul(time.wrapping_sub(q12(12.0)) >> 2, q12(0.7))));
        } else if keyframe > 26 && keyframe < 31 {
            scale(&mut c.shape.radius, mul(q12(31.0).wrapping_sub(time) >> 2, q12(0.7)).wrapping_add(q12(0.3)));
        }
    }
    c.shape.bottom = if harry_health <= 0 { q12(-2.0) } else { q12(-1.46) } as i16;
}

/// The rate it flaps its wings at: 13 keyframes a second, faster the faster it flies (up to 7 metres a second: half its speed
/// times 15 less it) or turns (21 plus 24 times its turning speed), whichever is faster.
fn flap_rate(w: &mut World, who: usize) {
    let delta_time = w.clock.delta_time;
    let c = &w.chars.list[who];
    let heading = c.heading as i32;
    let move_x = mul32(c.move_speed, sin(&w.data, heading)) as i16;
    let move_y = c.fall_speed as i16;
    let move_z = mul32(c.move_speed, cos(&w.data, heading)) as i16;
    let square = |v: i16| ((v as i32) >> 6).wrapping_mul((v as i32) >> 6);
    let speed = ((maths::sqrt(square(move_x).wrapping_add(square(move_y)).wrapping_add(square(move_z)) as u32) as i32) << 6) as i16;
    let by_speed = (mul(speed as i32, q12(15.0).wrapping_sub(speed as i32)) >> 1).wrapping_add(q12(13.0));
    let turn = c.fl().turn_speed as i32;
    let by_turn = if turn == 0 {
        q12(13.0)
    } else if turn >= 0 {
        mul(turn, q12(24.0)).wrapping_add(q12(21.0))
    } else {
        mul(-turn, q12(24.0)).wrapping_add(q12(21.0))
    };
    let target = if by_turn < by_speed { by_speed } else { by_turn };
    let rate = &mut w.chars.floatstinger.flap_rate;
    if target < *rate {
        *rate = target.min(rate.wrapping_add(this_frame(delta_time, q12(6.0))));
    } else {
        *rate = target.max(rate.wrapping_sub(this_frame(delta_time, q12(6.0))));
    }
}

/// Keeps the point `at` (its place, or where it would be) clear of the first obstacle it is low enough to hit: outside its sides, by
/// 2 metres facing it and up to 6 facing along it, or behind it by 1 to 9 metres facing away (measured from the nearest side, or
/// corner). Sets the push that does it (0 if none) and how far its bottom is below the obstacle's top; whether it needs one.
fn keep_clear(w: &mut World, who: usize, at: [i32; 3]) -> bool {
    let c = &w.chars.list[who];
    let rotation = c.rotation[1];
    let bottom = at[1].wrapping_add(c.shape.bottom as i32);
    let data = std::sync::Arc::clone(&w.data);
    let work = &mut w.chars.floatstinger;
    work.push_x = 0;
    work.push_below = 0;
    work.push_z = 0;
    let Some(obstacle) = OBSTACLES.iter().find(|o| bottom >= o.top) else { return false };
    work.push_below = obstacle.top.wrapping_sub(bottom) as i16;

    // Where it is around the obstacle: 0 to 2 along x (before, within, past), plus 0, 3, 6 along z.
    let (x, z) = (at[0], at[2]);
    let mut zone = if obstacle.x_min <= x {
        if obstacle.x_max < x { 2 } else { 1 }
    } else {
        0
    };
    if obstacle.z_min <= z {
        zone += if obstacle.z_max < z { 6 } else { 3 };
    }
    let (distance, away) = match zone {
        0 | 2 | 6 | 8 => {
            let corner_x = if zone % 6 != 0 { obstacle.x_max } else { obstacle.x_min };
            let corner_z = if zone > 2 { obstacle.z_max } else { obstacle.z_min };
            let (dx, dz) = (x.wrapping_sub(corner_x), z.wrapping_sub(corner_z));
            (length_xz(dx, dz), atan2(dx, dz))
        }
        1 => (obstacle.z_min.wrapping_sub(z), deg(180.0)),
        3 => (obstacle.x_min.wrapping_sub(x), deg(270.0)),
        5 => (x.wrapping_sub(obstacle.x_max), deg(90.0)),
        7 => (z.wrapping_sub(obstacle.z_max), 0),
        _ => (0, 0),
    };
    let facing = off_by(away, rotation);
    let across = if deg(90.0) - facing < 0 { deg(180.0) - facing } else { facing };
    let clearance = if facing > deg(90.0) { (across << 13 >> 10).wrapping_add(q12(1.0)) } else { (across << 12 >> 10).wrapping_add(q12(2.0)) };
    if distance < clearance {
        let short = clearance.wrapping_sub(distance);
        work.push_x = mul32(short, sin(&data, away)) as i16;
        work.push_z = mul32(short, cos(&data, away)) as i16;
        true
    } else {
        false
    }
}

/// A heading around an obstacle ahead of it: from its box's bottom it casts rays `distance` long along headings off `heading` by 45,
/// 90, 180 and 360 degrees, each a little more (0 to 5.5 degrees, away from `heading`), first to the right or (half the time) to the
/// left, alternating, and takes the first that hits nothing. None clear: `heading`.
fn detour(w: &mut World, who: usize, distance: i16, heading: i16) -> i16 {
    let first = (w.random.next_15_bits() & 0xFF >= 0x80) as i32;
    let c = &w.chars.list[who];
    let from = [c.position[0], c.position[1].wrapping_add(c.shape.bottom as i32), c.position[2]];
    for i in first..first + 8 {
        // 22.5 degrees (256) doubled once a pair, plus up to 63.
        let r = w.random.next_15_bits() & 0x3F;
        let off = if i & 1 != 0 { (256i32 << ((i + 1) >> 1)).wrapping_add(r) as i16 } else { (256i32 << ((i + 2) >> 1)).wrapping_add(r).wrapping_neg() as i16 };
        let angle = (off as i32).wrapping_add(heading as i32);
        let ray = [mul32(distance as i32, sin(&w.data, angle)), 0, mul32(distance as i32, cos(&w.data, angle))];
        let hit = with_space(w, |physics, space, _| physics.trace_from_character(space, from, ray, Some(who))).hit;
        if !hit {
            return wrap_signed(heading.wrapping_add(off) as i32) as i16;
        }
    }
    heading
}

/// Flies toward `spot`, turning to `heading` there (from over 6.5 metres away, toward the spot). It turns at a speed that builds up
/// (enraged 135 degrees a second at most, else 90) and settles once on the heading. Near the spot (or always, while not holding its
/// course) it steers toward it, or where the point 3.5 metres ahead would need a push from an obstacle, around it (`detour`), keeping
/// that detour 0.4 to 1 second. Its move is its steering (enraged 2.5 metres a second, else 1.5) plus its last move along it (else
/// an eighth, enraged, or a quarter), its speed at least 2 (enraged 3.5); within 4 metres slowed by the distance and more where it must
/// turn past 45 degrees, at the spot (within 0.05) stopped there. It climbs or sinks toward the spot's height (accelerating, enraged
/// faster, up to 5 or 1 metres a second up and 9 or 3 down; slowed within a metre; stopped within 0.02). Then its flap rate.
fn fly_to(w: &mut World, who: usize, spot: [i32; 3], heading: i16) {
    let delta_time = w.clock.delta_time;
    let data = std::sync::Arc::clone(&w.data);
    let c = &w.chars.list[who];
    let at = c.position;
    let enraged = c.fl().has(ENRAGED);
    let (dx, dz) = (spot[0].wrapping_sub(at[0]), spot[2].wrapping_sub(at[2]));
    let distance = length_xz(dx, dz);
    let toward = atan2(dx, dz) as i16;

    let target = if distance > q12(6.5) { toward } else { heading };
    let turn = wrap_signed((target as i32).wrapping_sub(c.rotation[1] as i32));
    let turned = mul(c.fl().turn_speed as i32, delta_time);
    let close_enough = if enraged { ((turned.wrapping_mul(3) >> 4) + 1).wrapping_abs() } else { ((turned >> 1) + 1).wrapping_abs() };
    let most = if enraged { deg(135.0) } else { deg(90.0) };
    let c = &mut w.chars.list[who];
    if turn.abs() > close_enough {
        let step = this_frame(delta_time, most);
        let speed = c.fl().turn_speed as i32;
        c.fl_mut().turn_speed = if turn > 0 { most.min(speed.wrapping_add(step)) } else { (-most).max(speed.wrapping_sub(step)) } as i16;
        let turned = mul(delta_time, c.fl().turn_speed as i32);
        c.rotation[1] = wrap_signed(turned.wrapping_add(c.rotation[1] as i32)) as i16;
    } else {
        c.rotation[1] = heading;
        let step = this_frame(delta_time, most).wrapping_mul(2);
        let speed = c.fl().turn_speed as i32;
        c.fl_mut().turn_speed = if speed > 0 { speed.wrapping_sub(step).max(0) } else { 0.min(speed.wrapping_add(step)) } as i16;
    }

    if c.fl().hold_timer == 0 || distance < q12(4.0) {
        let reach = distance.min(q12(3.5));
        let ahead = [at[0].wrapping_add(mul32(reach, sin(&data, toward as i32))), at[1], at[2].wrapping_add(mul32(reach, cos(&data, toward as i32)))];
        if keep_clear(w, who, ahead) {
            if w.chars.list[who].fl().detour_timer != 0 {
                let st = w.chars.list[who].fl_mut();
                st.steer = st.detour;
                st.detour_timer = (st.detour_timer as i32).wrapping_sub(delta_time).max(0) as i16;
            } else {
                let steer = detour(w, who, reach as i16, toward);
                let r = w.random.next_15_bits() % 2457 + q12(0.4);
                let st = w.chars.list[who].fl_mut();
                st.steer = steer;
                st.detour = steer;
                st.detour_timer = r as i16;
            }
        } else {
            let st = w.chars.list[who].fl_mut();
            st.steer = toward;
            st.detour_timer = 0;
        }
    } else {
        let hold = w.chars.list[who].fl().hold_timer.wrapping_add(delta_time);
        w.chars.list[who].fl_mut().hold_timer = hold;
        if hold > q12(0.8) && w.random.next_15_bits() % 16 == 0 {
            w.chars.list[who].fl_mut().hold_timer = 0;
        }
    }

    let c = &mut w.chars.list[who];
    let fly = this_frame(delta_time, if enraged { q12(2.5) } else { q12(1.5) });
    let steer = c.fl().steer as i32;
    let mut move_x = mul32(sin(&data, steer), fly) as i16;
    let mut move_z = mul32(cos(&data, steer), fly) as i16;
    let (sin_h, cos_h) = (sin(&data, c.heading as i32), cos(&data, c.heading as i32));
    let carried = |speed: i32, along: i32| {
        let last = mul32(speed, along);
        if enraged { last >> 3 } else { last >> 2 }
    };
    let speed_now = c.move_speed;
    if (move_x as i32).wrapping_mul(sin_h) > 0 {
        move_x = (move_x as i32).wrapping_add(mul32(speed_now, sin_h)) as i16;
    } else {
        move_x = (move_x as i32).wrapping_add(carried(speed_now, sin_h)) as i16;
    }
    if (move_z as i32).wrapping_mul(cos_h) > 0 {
        move_z = (move_z as i32).wrapping_add(mul32(speed_now, cos_h)) as i16;
    } else {
        move_z = (move_z as i32).wrapping_add(carried(speed_now, cos_h)) as i16;
    }
    c.heading = atan2(move_x as i32, move_z as i32) as i16;
    let length = length_xz(move_x as i32, move_z as i32);
    c.move_speed = if (enraged && length > q12(3.5)) || (!enraged && length > q12(2.0)) {
        length
    } else if enraged {
        q12(3.5)
    } else {
        q12(2.0)
    };
    if distance < q12(4.0) {
        if distance < q12(0.05) {
            c.move_speed = 0;
            c.heading = c.rotation[1];
            c.position[0] = spot[0];
            c.position[2] = spot[2];
        } else {
            let speed = c.move_speed;
            c.move_speed = speed.wrapping_add(speed.wrapping_mul(distance) / q12(4.0)) >> 1;
            let off = off_by(toward as i32, c.heading);
            if off > deg(45.0) {
                let by = (off << 1).wrapping_add(deg(45.0));
                c.move_speed = mul(c.move_speed, by);
            }
        }
    }

    let rise = spot[1].wrapping_sub(c.position[1]);
    let gap = rise.wrapping_abs();
    if gap > 81 {
        if rise < 0 {
            let top = if enraged { q12(-5.0) } else { q12(-1.0) };
            let accel = if enraged { q12(-3.0) } else { q12(-0.8) };
            c.fall_speed = top.max(c.fall_speed.wrapping_add(this_frame(delta_time, accel)));
        } else {
            // 4.5 and 1.8 metres a second each second.
            let top = if enraged { q12(9.0) } else { q12(3.0) };
            let accel = if enraged { 0x4800 } else { 0x1CCC };
            c.fall_speed = top.min(c.fall_speed.wrapping_add(this_frame(delta_time, accel)));
        }
        if gap < q12(1.0) {
            let speed = c.fall_speed;
            c.fall_speed = speed.wrapping_add(speed.wrapping_mul(gap) / q12(1.0)) >> 1;
        }
    } else {
        c.fall_speed = 0;
        c.position[1] = spot[1];
    }
    flap_rate(w, who);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::chars::testing::{data, with_services, world};

    fn floater(state: u8) -> World {
        let mut w = world(data());
        w.map.name = "map4_s05".into();
        w.chars.list = vec![Character { kind: KIND, used: true, ..Character::default() }];
        w.chars.list[0].control_state = state;
        w.harry.position = [q12(-114.0), 0, q12(108.0)];
        w.chars.floatstinger = Work::default();
        w
    }

    /// Set up from spawn step 4: at its spot, fighting, 4000 health (6000 on hard, enraged, spit pause 2.4).
    #[test]
    fn set_up_at_its_spot() {
        let mut w = floater(NONE);
        w.chars.list[0].state_step = 4;
        init(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.position, c.health, c.rotation[1]), (FIGHT, [SPOT_X, FLYING_Y, SPOT_Z], q12(4000.0), deg(-90.0) as i16));
        assert!(!c.fl().has(ENRAGED));
        let mut w = floater(NONE);
        w.save.difficulty = HARD;
        w.chars.list[0].state_step = 4;
        init(&mut w, 0);
        let c = &w.chars.list[0];
        assert!(c.fl().has(ENRAGED));
        assert_eq!((c.health, w.chars.floatstinger.spit_pause), (q12(6000.0), q12(2.4) as i16));
    }

    /// The damage is cut so that its recent damage stays under 300; over 1000 hurt it recoils while hovering in the fight.
    #[test]
    fn a_hit_cut_and_a_recoil() {
        let mut w = floater(FIGHT);
        let c = &mut w.chars.list[0];
        c.health = q12(4000.0);
        c.anim.status = anim(HOVER, true);
        c.damage = q12(500.0);
        *c.fl_mut() = Floatstinger { hurt: 800, ..Floatstinger::default() };
        with_services(Path::new("/nonexistent"), |s| take_damage(&mut w, s, 0));
        let c = &w.chars.list[0];
        assert_eq!((c.health, c.fl().recent_damage), (q12(4000.0) - q12(300.0), q12(300.0)));
        // 800 + 300 = 1100 > 1000: the recoil, its hurt cleared.
        assert_eq!((c.control_state, c.fl().hurt, c.fl().hurt_long, c.damage), (RECOIL, 0, 300, 0));
    }

    /// At no health it recoils (the fight's flag once the recoil starts), then stays dead.
    #[test]
    fn dead_in_its_recoil_stays_dead() {
        let mut w = floater(RECOIL);
        w.clock.delta_time = 136;
        w.chars.list[0].health = 0;
        w.chars.floatstinger.recoil_timer = q12(2.0);
        recoil(&mut w, 0);
        assert!(w.save.story_flag(KILLED));
        assert_eq!((w.chars.list[0].control_state, w.chars.floatstinger.recoil_timer), (DEAD, 0));
    }

    /// Bends: at the middle of the bend time the mean of straight and eased; all cleared at the recoil's end.
    #[test]
    fn the_bends_follow_the_timer() {
        let mut w = floater(RECOIL);
        w.clock.delta_time = 136;
        w.chars.list[0].health = 100;
        w.chars.floatstinger.recoil_timer = q12(0.2) - 136;
        recoil(&mut w, 0);
        let bends = w.chars.floatstinger.bends;
        assert!(bends[0] > 0 && bends[0] < 64);
        assert!(bends[1] < 0 && bends[1] > -256);
        w.chars.floatstinger.recoil_timer = q12(2.0);
        recoil(&mut w, 0);
        assert_eq!((w.chars.floatstinger.bends, w.chars.list[0].control_state), ([0; 15], FIGHT));
    }

    /// The obstacles: low enough over the first, 1 metre from its side, it is pushed out to its clearance; high above, none.
    #[test]
    fn keeps_clear_of_the_obstacles() {
        let mut w = floater(FIGHT);
        w.chars.list[0].shape.bottom = q12(-1.46) as i16;
        let at = [q12(-115.0), q12(4.0), q12(100.0)];
        assert!(keep_clear(&mut w, 0, at));
        assert!(w.chars.floatstinger.push_x > 0);
        assert_eq!(w.chars.floatstinger.push_z, 0);
        assert!(!keep_clear(&mut w, 0, [q12(-115.0), q12(-20.0), q12(100.0)]));
    }

    /// The fight runs on: from a spit it sends a stream of acid; the streams live their step in the effect slots.
    #[test]
    fn a_fight_runs() {
        use crate::effects::slots::{self, Slot};
        use crate::records::maps::{CharacterAnim, Map};
        let entry = CharacterAnim { playback: CharacterAnim::LOOP, status: 0, link_status: 0, variable: false, duration: q12(13.0), start_keyframe: 0, end_keyframe: 400 };
        let mut d = data();
        d.maps.maps.push(Map { name: "map4_s05".into(), anim_tables: vec![vec![entry; 26]], anim_characters: vec!["floatstinger".into()], ..Map::default() });
        let mut w = world(d);
        w.map.name = "map4_s05".into();
        crate::chars::load_map_anims(&mut w);
        w.effects.slots.reset_to(64);
        w.light.max_shade = 255;
        w.light.ambient = 128 << 5;
        w.clock.delta_time = 136;
        w.chars.list = vec![Character { kind: KIND, used: true, ..Character::default() }];
        let c = &mut w.chars.list[0];
        c.state_step = 4;
        c.anim.status = anim(HOVER, true);
        w.harry.position = [q12(-114.0), 0, q12(112.0)];
        w.harry.health = q12(100.0);
        let mut streams = 0;
        for _ in 0..4000 {
            with_services(Path::new("/nonexistent"), |s| update(&mut w, s, 0));
            let c = &mut w.chars.list[0];
            if c.anim.status == anim(SPIT, false) {
                c.anim.status = anim(SPIT, true);
                c.anim.time = 20 << 12;
                with_services(Path::new("/nonexistent"), |s| update(&mut w, s, 0));
                let c = &mut w.chars.list[0];
                c.anim.status = anim(HOVER, true);
                c.anim.time = 0;
                streams += w.effects.slots.list.iter().filter(|s| matches!(s, Slot::AcidStream(_))).count();
            } else if c.anim.status != anim(HOVER, true) {
                c.anim.status = anim(HOVER, true);
                c.anim.time = 0;
            }
            let f = slots::begin(&mut w);
            slots::step(&mut w, &f);
        }
        assert!(streams > 0, "it never spat");
    }

    /// The trail moves on by one each frame of the fight, the newest first.
    #[test]
    fn the_trail_keeps_eight() {
        let mut w = floater(FIGHT);
        w.clock.delta_time = 136;
        with_services(Path::new("/nonexistent"), |s| fight(&mut w, s, 0));
        with_services(Path::new("/nonexistent"), |s| fight(&mut w, s, 0));
        let trail = w.chars.floatstinger.trail;
        assert_eq!((trail[0], trail[1], trail[2]), (w.harry.position, w.harry.position, [0; 3]));
    }
}
