// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Incubus (map7_s03): the last boss of the good endings, the god Alessa gives birth to. The place's scripts set its
//! control state: it appears (`appear`), dies in the ending's scene (`die_in_scene`, then lies fallen), or starts the fight
//! (`start_fight`).
//!
//! In the fight it sets up its bolts, faces Harry (`watch`: turning toward him at 120 degrees a second) for 5 to 7 seconds (2 to
//! 4 on hard), then casts (`cast`) from its body (bone 2): bolts at its body, short bolts with flashes, bolts to the floor, then
//! arcs at Harry aimed ahead of his motion, in four timed steps; hits on it do ten times the damage meanwhile. Without a
//! usable gun its fight timer runs down (30 seconds, 300 on hard), and when it runs out it dies of its own. With its health
//! below 20 and Harry alive it dies (the story flag after half a second, then lying dead). Each frame it also falls and moves
//! against the map, plays its animation and its sounds at its keyframes, sets its collision shape on its body, lifts the camera's
//! look to its body and runs its bolts.
//!
//! The states 4, 6 and 8 of the original are left out: the game never sets them (the scripts set 2, 3 and 10, the fight goes
//! between 11 and 7), and with them `cast_unaimed`, `cast_ahead` and the longer short bolt. Listed in the differences.
//!
//! Facts: the translation's actor/enemy/incubus.rs; the place's data for its sounds, written here.
//!
//! Fixed numbers, who decided them (the game's own, all): its health, its timers, the chances of each bolt, its 13 sounds and
//! the sounds of its keyframes, the story flag 578, the 0.65 of the look's height (2662).

use engine::Services;
use engine::named::Value;

use super::enemy::{anim, deg, q12, set_animation, this_frame};
use super::incubator::{self, EASY, HARD, NO_RADIO_STATIC, TARGETED, USUAL_DAMAGE, animate_from, bone_place, clear_damage, harry_dead, off_harry};
use super::{Character, KindState};
use crate::effects::bolts;
use crate::physics::STATE_4;
use crate::sound::requests::play_at;
use crate::{World, events, items};

/// Its control states: before it is set up; waiting (no update runs); appearing; dying in the scene; fallen; casting; starting the
/// fight; facing Harry; dying in the fight; dead.
const NONE: u8 = 0;
const WAITING: u8 = 1;
const APPEAR: u8 = 2;
const DIE_IN_SCENE: u8 = 3;
const FALLEN: u8 = 5;
const CAST: u8 = 7;
const START_FIGHT: u8 = 10;
const WATCH: u8 = 11;
const DYING: u8 = 12;
const DEAD: u8 = 13;

/// Its bolts run (set when the fight starts).
const BOLTS_ON: i32 = 1 << 2;

/// The story flag set when it dies in the fight.
const DEFEATED: i32 = 578;

/// Its body's bone, where its bolts start.
const BODY: usize = 2;

/// Its animations: none, then 1 to 4.
const APPEARING: i32 = 1;
const DYING_IN_SCENE: i32 = 2;
const FLOATING: i32 = 3;
const FALLING: i32 = 4;

/// The sound index of a keyframe that plays none.
const NO_SOUND: i32 = 13;

/// Its sounds, all at full loudness.
const SOUNDS: [i32; 13] = [1676, 1677, 1678, 1678, 1678, 1680, 1681, 1682, 1683, 1684, 1685, 1686, 1687];

/// Its own values: its control states' timer, `BOLTS_ON`, once it is defeated, the time left for Harry without a usable gun.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Incubus {
    pub timer: i32,
    pub bolt_flags: i32,
    pub defeated: i32,
    pub fight_timer: i32,
}

impl Character {
    fn incubus(&self) -> Incubus {
        match &self.kind_state {
            KindState::Incubus(st) => *st,
            _ => Incubus::default(),
        }
    }

    fn incubus_mut(&mut self) -> &mut Incubus {
        if !matches!(self.kind_state, KindState::Incubus(_)) {
            self.kind_state = KindState::Incubus(Incubus::default());
        }
        match &mut self.kind_state {
            KindState::Incubus(st) => st,
            _ => unreachable!("made just above"),
        }
    }
}

/// Its own values on the named line (`incubus.*`).
pub(super) fn named(st: &Incubus, put: &mut dyn FnMut(&str, Value)) {
    put("incubus.timer", Value::Int(st.timer as i64));
    put("incubus.bolt_flags", Value::Int(st.bolt_flags as i64));
    put("incubus.defeated", Value::Int(st.defeated as i64));
    put("incubus.fight_timer", Value::Int(st.fight_timer as i64));
}

/// The sound of keyframe `keyframe` (the place's table, as ranges; `NO_SOUND` for none).
fn keyframe_sound(keyframe: i32) -> i32 {
    match keyframe {
        0..=28 => 1,
        29..=55 => 2,
        56..=74 => 3,
        75..=89 => 4,
        90..=99 => 3,
        100..=104 => 4,
        105..=256 => NO_SOUND,
        257..=299 => 0,
        300..=332 => NO_SOUND,
        333..=338 => 3,
        339 => 0,
        _ => NO_SOUND,
    }
}

/// Puts it in control state `state` at once when it is set up, else when it is (its first state).
fn queue_state(w: &mut World, who: usize, state: u8) {
    let c = &mut w.chars.list[who];
    if c.control_state != NONE {
        c.control_state = state;
        c.state_step = 0;
    } else {
        c.state_step = state;
    }
}

// ---- What the place's scripts call ----------------------------------------------------------------------------------

/// Makes it appear (control state 2).
pub fn appear(w: &mut World, who: usize) {
    queue_state(w, who, APPEAR);
}

/// Starts the fight (control state 10).
pub fn start_fight(w: &mut World, who: usize) {
    queue_state(w, who, START_FIGHT);
}

/// Makes it die in the good ending's scene (control state 3).
pub fn die_in_scene(w: &mut World, who: usize) {
    queue_state(w, who, DIE_IN_SCENE);
}

// ---- Each frame -----------------------------------------------------------------------------------------------------

/// Its frame: set up on its first; then, unless it waits, while time runs its hits, its control state, its move, its animation, its
/// shape, Harry's tracking and its bolts, the camera's look, the bolts and Harry's damage (off while it is his target); while
/// the game is paused only its animation, Harry's tracking and the bolts.
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        init(w, who);
    }
    if w.chars.list[who].control_state == WAITING {
        return;
    }
    if w.clock.delta_time != 0 {
        take_damage(w, who);
        control(w, s, who);
        if w.chars.list[who].state_step == 0 {
            control(w, s, who);
        }
        incubator::move_step(w, who);
        animate(w, s, who);
        incubator::update_shape(w, who);
        near_harry(w, s, who);
        update_bolts(w, s, who);
        let disabled = w.chars.list[who].flags & TARGETED != 0;
        w.harry.damage_disabled = disabled;
    } else {
        animate(w, s, who);
        bolts::track_harry(w);
        update_bolts(w, s, who);
    }
}

/// Set up: hidden, full health (40000; 30000 on easy), still, a narrow cylinder at its feet, colliding as state 4, hits doing
/// their usual damage, its bolts off; its fight timer (30 seconds, 300 on hard); its first control state (the one asked for before,
/// else waiting); its animation (floating, from keyframe 338).
fn init(w: &mut World, who: usize) {
    let difficulty = w.save.difficulty;
    let c = &mut w.chars.list[who];
    c.anim.alpha = 0;
    c.health = if difficulty == EASY { q12(30000.0) } else { q12(40000.0) };
    c.move_speed = 0;
    c.heading = c.rotation[1];
    c.shape.radius = q12(0.3) as i16;
    c.shape.state = STATE_4;
    c.shape.cylinder_x = 0;
    c.shape.cylinder_z = 0;
    c.flags |= USUAL_DAMAGE;
    let st = c.incubus_mut();
    st.defeated = 0;
    st.bolt_flags = 0;
    st.fight_timer = if difficulty == HARD { q12(300.0) } else { q12(30.0) };
    let asked = c.state_step;
    if asked != NONE {
        c.state_step = 0;
        c.control_state = asked;
    } else {
        c.control_state = WAITING;
        c.state_step = 0;
    }
    set_animation(c, anim(FLOATING, false), 338);
    clear_damage(c);
    c.flags |= NO_RADIO_STATIC;
}

/// Takes the frame's hits until it is defeated: once the fight timer has run out it dies of a hit of 1; hits do ten times the
/// damage while it casts. With its health below 20 and Harry alive it is defeated (health 0, dying: control state 12).
fn take_damage(w: &mut World, who: usize) {
    let dt = w.clock.delta_time;
    if w.chars.list[who].incubus().defeated == 0 {
        let gun = items::inventory::has_usable_gun(w);
        let c = &mut w.chars.list[who];
        if c.incubus().fight_timer < 0 {
            c.health = 0;
            c.damage = 1;
        }
        if !gun {
            let st = c.incubus_mut();
            st.fight_timer = st.fight_timer.wrapping_sub(dt);
        }
        if c.flags & USUAL_DAMAGE == 0 {
            c.damage = c.damage.wrapping_mul(10);
        }
        if c.damage > 0 {
            c.health = c.health.wrapping_sub(c.damage).max(0);
            if w.chars.list[who].health < q12(20.0) && !harry_dead(w) {
                let c = &mut w.chars.list[who];
                c.health = 0;
                c.control_state = DYING;
                c.state_step = 0;
                let st = c.incubus_mut();
                st.defeated = st.defeated.wrapping_add(1);
            }
        }
    }
    clear_damage(&mut w.chars.list[who]);
}

/// Runs its control state (casting without its bones: it only turns).
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    match w.chars.list[who].control_state {
        APPEAR => start(&mut w.chars.list[who], APPEARING),
        DIE_IN_SCENE => dying_in_scene(w, who),
        FALLEN => start(&mut w.chars.list[who], FALLING),
        CAST => cast(w, s, who, false),
        WATCH => watch(w, who),
        START_FIGHT => begin_fight(w, s, who),
        DYING => dying(w, who),
        DEAD => {
            let c = &mut w.chars.list[who];
            if c.state_step == 0 {
                float(c);
                c.state_step = c.state_step.wrapping_add(1);
            }
        }
        _ => {}
    }
}

/// Animation `index` started, blending into it, on its control state's first step, which moves on.
fn start(c: &mut Character, index: i32) {
    if c.state_step == 0 {
        c.anim.status = anim(index, false) as u8;
        c.state_step += 1;
    }
}

/// Dying in the good ending's scene: its dying animation, its step counting the time (2 at 1.5 seconds, then one more each second
/// to 5 at 4.5 seconds, for the scene to follow); fallen (state 5) once its animation turns to falling.
fn dying_in_scene(w: &mut World, who: usize) {
    let dt = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if c.state_step == 0 {
        c.anim.status = anim(DYING_IN_SCENE, false) as u8;
        c.incubus_mut().timer = 0;
        c.state_step += 1;
        return;
    }
    let step = c.state_step;
    if (1..=4).contains(&step) && c.incubus().timer >= q12(0.5) + q12(step as f32) {
        c.state_step = step + 1;
    }
    if c.anim.status as i32 == anim(FALLING, false) {
        c.control_state = FALLEN;
        c.state_step = 0;
    }
    let st = c.incubus_mut();
    st.timer = st.timer.wrapping_add(dt);
}

/// Turns it toward Harry at 120 degrees a second while he is more than 10 degrees off its heading.
fn turn_to_harry(w: &mut World, who: usize) {
    let off = off_harry(w, who);
    if off.wrapping_abs() > deg(10.0) {
        let step = this_frame(w.clock.delta_time, deg(120.0));
        let c = &mut w.chars.list[who];
        let turned = if off > 0 { (c.rotation[1] as i32).wrapping_add(step) } else { (c.rotation[1] as i32).wrapping_sub(step) };
        c.rotation[1] = turned as i16;
    }
}

/// Starting the fight: its bolts set up and running, then facing Harry (state 11).
fn begin_fight(w: &mut World, s: &mut Services<'_>, who: usize) {
    let (at, kind) = (w.chars.list[who].position, w.chars.list[who].kind);
    bolts::set_up_incubus(w, s, at, kind);
    let c = &mut w.chars.list[who];
    c.control_state = WATCH;
    c.state_step = 0;
    let st = c.incubus_mut();
    st.bolt_flags |= BOLTS_ON;
}

/// Facing Harry: it turns toward him, and once its time is up casts (state 7).
fn watch(w: &mut World, who: usize) {
    if w.chars.list[who].state_step == 0 {
        let t = incubator::watch_time(w);
        let c = &mut w.chars.list[who];
        c.incubus_mut().timer = t;
        c.state_step += 1;
        return;
    }
    turn_to_harry(w, who);
    let dt = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    match c.state_step {
        1 => {
            if c.incubus().timer <= 0 {
                c.state_step = 2;
            }
        }
        2 => {
            c.control_state = CAST;
            c.state_step = 0;
        }
        _ => {}
    }
    let st = c.incubus_mut();
    st.timer = st.timer.wrapping_sub(dt);
}

/// Its floating animation, blending into it unless it plays already.
fn float(c: &mut Character) {
    if c.anim.status as i32 != anim(FLOATING, true) {
        c.anim.status = anim(FLOATING, false) as u8;
    }
}

/// Dying in the fight: floating; after half a second the story flag and dead (state 13).
fn dying(w: &mut World, who: usize) {
    let dt = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if c.state_step == 0 {
        float(c);
        c.incubus_mut().timer = q12(0.5);
        c.state_step += 1;
        return;
    }
    if c.incubus().timer < 0 {
        events::set_story_flag(w, DEFEATED);
        let c = &mut w.chars.list[who];
        c.control_state = DEAD;
        c.state_step = 0;
    }
    let st = w.chars.list[who].incubus_mut();
    st.timer = st.timer.wrapping_sub(dt);
}

/// A chance of `mask` over the random numbers.
#[cfg_attr(feature = "compare", track_caller)]
fn chance(w: &mut World, mask: i32) -> bool {
    w.random.next_15_bits() & mask == 0
}

/// Casting bolts from its body (bone 2; `body` off: it only turns toward Harry). First (1.5 seconds) now and then bolts at its
/// body; then (2.5 seconds, 1 on hard, until Harry is within 12 degrees ahead) more of those, short bolts with a flash, and bolts to
/// the floor; then (0.3 seconds) arcs at Harry aimed ahead of his motion; then (2 seconds, 3 on hard) more of those arcs. Then it
/// faces Harry again (state 11). Hits do ten times the damage meanwhile.
fn cast(w: &mut World, s: &mut Services<'_>, who: usize, body: bool) {
    let difficulty = w.save.difficulty;
    let dt = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if c.state_step == 0 {
        c.incubus_mut().timer = q12(1.5);
        c.flags &= !USUAL_DAMAGE;
        c.state_step += 1;
        return;
    }
    if !body {
        turn_to_harry(w, who);
        if w.chars.list[who].state_step != 5 {
            return;
        }
    }
    let timer = |w: &World| w.chars.list[who].incubus().timer;
    let tick = |w: &mut World| {
        let st = w.chars.list[who].incubus_mut();
        st.timer = st.timer.wrapping_sub(dt);
    };
    let arc = |w: &mut World, s: &mut Services<'_>, at: [i32; 3]| {
        let [x, z] = bolts::harry_motion(w);
        bolts::arc_bolt_to_harry(w, s, at, x, 0, z);
    };
    match w.chars.list[who].state_step {
        1 => {
            let at = bone_place(w, who, BODY);
            if chance(w, 0xF0) {
                bolts::bolt_to_bone_2(w, s, at);
            }
            if timer(w) < 0 {
                let c = &mut w.chars.list[who];
                c.incubus_mut().timer = if difficulty == HARD { q12(1.0) } else { q12(2.5) };
                c.state_step += 1;
            }
            tick(w);
        }
        2 => {
            let at = bone_place(w, who, BODY);
            if chance(w, 0xF0) {
                bolts::bolt_to_bone_2(w, s, at);
            }
            if chance(w, 0x10) {
                bolts::short_bolt(w, at, at);
                bolts::flash(w, at, 0, 0, q12(4.5));
            }
            if chance(w, 0xFC) {
                bolts::bolt_to_floor(w, at);
            }
            if timer(w) < 0 && off_harry(w, who).wrapping_abs() < deg(12.0) {
                let c = &mut w.chars.list[who];
                c.incubus_mut().timer = q12(0.3);
                c.state_step += 1;
                return;
            }
            tick(w);
        }
        3 => {
            let at = bone_place(w, who, BODY);
            if chance(w, 0x10) {
                arc(w, s, at);
            }
            if chance(w, 0xFC) {
                bolts::bolt_to_floor(w, at);
                bolts::bolt_to_bone_2(w, s, at);
            }
            if timer(w) < 0 {
                let c = &mut w.chars.list[who];
                c.state_step += 1;
                c.incubus_mut().timer = if difficulty == HARD { q12(3.0) } else { q12(2.0) };
            }
            tick(w);
        }
        4 => {
            let at = bone_place(w, who, BODY);
            if chance(w, 0x51) {
                arc(w, s, at);
            }
            if chance(w, 0xFC) {
                bolts::bolt_to_floor(w, at);
            }
            if timer(w) < 0 {
                w.chars.list[who].state_step += 1;
            }
            tick(w);
        }
        5 => {
            let c = &mut w.chars.list[who];
            c.control_state = WATCH;
            c.state_step = 0;
            c.flags |= USUAL_DAMAGE;
        }
        _ => {}
    }
}

/// Each frame near Harry: his motion tracked for aiming, its bolts cast from its body (state 7), and the camera's look lifted to
/// 0.65 of its body's height unless it floats.
fn near_harry(w: &mut World, s: &mut Services<'_>, who: usize) {
    bolts::track_harry(w);
    if w.chars.list[who].control_state == CAST {
        cast(w, s, who, true);
    }
    if w.chars.list[who].anim.status as i32 != anim(FLOATING, true) {
        let y = bone_place(w, who, BODY)[1];
        w.camera.set_look_y(((y as i64 * 2662) >> 12) as i32);
    }
}

/// Runs the fight's bolts once they are on, except while it appears, dies in the scene, lies fallen or is dead.
fn update_bolts(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &w.chars.list[who];
    if !matches!(c.control_state, APPEAR | DEAD | DIE_IN_SCENE | FALLEN) && c.incubus().bolt_flags & BOLTS_ON != 0 {
        bolts::update_boss(w, s);
    }
}

/// Places its bones, plays its animation (none when still) and the sound of the keyframe it comes to.
fn animate(w: &mut World, s: &mut Services<'_>, who: usize) {
    let before = keyframe_sound(w.chars.list[who].anim.time >> 12);
    animate_from(w, who, "incubus");
    let sound = keyframe_sound(w.chars.list[who].anim.time >> 12);
    if sound != NO_SOUND && sound != before {
        let at = w.chars.list[who].position;
        play_at(w, s, SOUNDS[sound as usize], at, 255, 0);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::chars::testing::{anim as test_anim, data, with_services, world};
    use crate::chars::{Character, KindModel};

    fn with_incubus() -> World {
        let mut w = world(data());
        w.effects.reset_to(32, 8);
        let anim = Arc::new(test_anim());
        let mut m = KindModel::default();
        (m.kind, m.anim_file) = (22, Some(Arc::clone(&anim)));
        crate::anim::init_bones(&anim, &mut m.bones);
        m.skeleton.init(24);
        w.chars.models.kinds.push(m);
        w.chars.list = vec![Character { kind: 22, used: true, ..Character::default() }];
        w.chars.list[0].anim.visible = true;
        w.harry.position = [0, 0, 30 * 4096];
        w
    }

    fn frame(w: &mut World) {
        with_services(Path::new("/nonexistent"), |s| update(w, s, 0));
    }

    /// Set up: a state asked before is taken, 40000 health (30000 on easy), status 6 from keyframe 338.
    #[test]
    fn set_up_with_the_asked_state() {
        let mut w = with_incubus();
        appear(&mut w, 0);
        w.save.difficulty = 0;
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.health), (APPEAR, q12(40000.0)));
        assert_eq!(c.anim.status as i32, anim(APPEARING, false));
    }

    /// Below 20 health with Harry alive it dies; half a second later the story flag and it lies dead.
    #[test]
    fn dies_after_half_a_second() {
        let mut w = with_incubus();
        start_fight(&mut w, 0);
        frame(&mut w);
        assert_eq!(w.chars.list[0].control_state, WATCH);
        let c = &mut w.chars.list[0];
        c.health = q12(25.0);
        c.damage = q12(10.0);
        frame(&mut w);
        assert_eq!(w.chars.list[0].control_state, DYING);
        for _ in 0..30 {
            frame(&mut w);
        }
        assert_eq!(w.chars.list[0].control_state, DEAD);
        assert!(w.save.story_flag(DEFEATED));
    }

    /// The keyframes' sounds, as the place's table.
    #[test]
    fn sounds_by_keyframe() {
        assert_eq!([0, 28, 29, 55, 56, 74, 75, 89, 90, 99, 100, 104, 105].map(keyframe_sound), [1, 1, 2, 2, 3, 3, 4, 4, 3, 3, 4, 4, NO_SOUND]);
        assert_eq!([256, 257, 299, 300, 332, 333, 338, 339].map(keyframe_sound), [NO_SOUND, 0, 0, NO_SOUND, NO_SOUND, 3, 3, 0]);
    }
}
