// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Incubator as Harry fights it in the endings where the vial was not found (map7_s03: its kind's update during the
//! fight, `update`; out of the fight its cutscene form, `incubator_cutscene`; the place's script says which with
//! `set_fight`).
//!
//! It floats facing Harry (`watch`: turning toward him at 90 degrees a second), and after a few seconds (5 to 7, 2 to 4 on
//! hard) casts bolts from its two hands (`cast`, bones 6 and 10): bolts at its hands, short bolts, bolts to the floor, then
//! arcs at Harry aimed ahead of his motion, in four timed steps. While it casts, hits on it do ten times the damage. When
//! Harry comes within 2.5 metres it shocks him (`bolts::shock`). Without a usable gun its fight timer runs down (30 seconds,
//! 300 on hard), and when it runs out the Incubator dies of its own (`take_damage`). Each frame it also takes its hits, falls
//! and moves against the map, plays its animation, sets its collision shape on its body and runs the bolts and the burst.
//!
//! The states 4 and 6 of the original are left out: no line reaches them (4's only setter is followed at once by the fight's
//! start, 6 has no setter). Listed in the differences.
//!
//! Its anim table is the place's table named `incubator` (the fight's; the cutscenes' is `incubator_cutscene`). Its own
//! values are its `Incubator`; whether the fight is on is the place's own (`Chars`' `incubator_in_fight`).
//!
//! Facts: the translation's actor/enemy/incubator.rs and maps/map7_s03.rs (the update swap), the fight's script in the same.
//!
//! Fixed numbers, who decided them (the game's own, all): its health, its timers, its reach, its hands' bones, the chances
//! of each bolt, the damage multiplier, the story flag 582.

use engine::Services;
use engine::named::Value;

use super::enemy::{anim, deg, length_xz, q12, set_animation, this_frame};
use super::{Character, KindState};
use crate::anim::{self, Pose};
use crate::effects::bolts;
use crate::maths::{self, Transform, wrap_signed};
use crate::physics::STATE_4;
use crate::physics::movement::move_character;
use crate::{World, events, items};

/// Its control states: before it is set up; waiting for the fight (no update runs); facing Harry; casting bolts; dying.
const NONE: u8 = 0;
const WAITING: u8 = 1;
const WATCH: u8 = 2;
const CAST: u8 = 3;
const DYING: u8 = 5;

/// Character flags: Harry's target (Harry takes no damage meanwhile); hits do their usual damage (off while it casts, when they
/// do ten times as much); no radio static.
pub(super) const TARGETED: i16 = 1 << 1;
pub(super) const USUAL_DAMAGE: i16 = 1 << 2;
pub(super) const NO_RADIO_STATIC: i16 = 1 << 8;

/// The game's difficulties.
pub(super) const EASY: i32 = -1;
pub(super) const HARD: i32 = 1;

/// The story flag set when it dies.
const DEFEATED: i32 = 582;

/// Its hands' bones, where its bolts start.
const LEFT_HAND: usize = 6;
const RIGHT_HAND: usize = 10;

/// How far a step of the collision cylinder is.
const STEP: i32 = 128;

/// Its own values: its control states' timer, once it is defeated, the time left for Harry without a usable gun.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Incubator {
    pub timer: i32,
    pub defeated: i32,
    pub fight_timer: i32,
}

impl Character {
    fn incubator(&self) -> Incubator {
        match &self.kind_state {
            KindState::Incubator(st) => *st,
            _ => Incubator::default(),
        }
    }

    fn incubator_mut(&mut self) -> &mut Incubator {
        if !matches!(self.kind_state, KindState::Incubator(_)) {
            self.kind_state = KindState::Incubator(Incubator::default());
        }
        match &mut self.kind_state {
            KindState::Incubator(st) => st,
            _ => unreachable!("made just above"),
        }
    }
}

/// Its own values on the named line (`incubator.*`).
pub(super) fn named(st: &Incubator, put: &mut dyn FnMut(&str, Value)) {
    put("incubator.timer", Value::Int(st.timer as i64));
    put("incubator.defeated", Value::Int(st.defeated as i64));
    put("incubator.fight_timer", Value::Int(st.fight_timer as i64));
}

// ---- What the place's script calls ----------------------------------------------------------------------------------

/// Which update the place's Incubator runs: the fight's or its cutscene form (the game's two function pointers).
pub fn set_fight(w: &mut World, on: bool) {
    w.chars.incubator_in_fight = on;
}

/// Starts the fight: control state 2 (facing Harry), at once when it is set up, else when it is.
pub fn start_fight(w: &mut World, who: usize) {
    let c = &mut w.chars.list[who];
    if c.control_state != NONE {
        c.control_state = WATCH;
        c.state_step = 0;
    } else {
        c.state_step = WATCH;
    }
}

// ---- Shared with the Incubus ----------------------------------------------------------------------------------------

/// Whether Harry is dead, damage to him left on (the game's check turns it on).
pub(super) fn harry_dead(w: &mut World) -> bool {
    w.harry.damage_disabled = false;
    w.harry.dead
}

/// `a / b`, by zero as the game's own.
fn div(a: i32, b: i32) -> i32 {
    if b == 0 { if a >= 0 { -1 } else { 1 } } else { a.wrapping_div(b) }
}

/// How long it faces Harry before it casts: 5 to 7 seconds (2 to 4 on hard), random.
#[cfg_attr(feature = "compare", track_caller)]
pub(super) fn watch_time(w: &mut World) -> i32 {
    let base = if w.save.difficulty == HARD { q12(2.0) } else { q12(5.0) };
    base + w.random.next_15_bits() % q12(2.0)
}

/// No damage and no push left for the frame.
pub(super) fn clear_damage(c: &mut Character) {
    c.damage = 0;
    c.push = [0; 3];
}

/// Moves it for the frame: it falls, moves against the map, its heading kept within -180 to 180 degrees.
pub(super) fn move_step(w: &mut World, who: usize) {
    let gravity = w.clock.gravity;
    let c = &mut w.chars.list[who];
    c.fall_speed = c.fall_speed.wrapping_add(gravity);
    move_character(w, who, 0, 0);
    let c = &mut w.chars.list[who];
    c.rotation[1] = wrap_signed(c.rotation[1] as i32) as i16;
}

/// Bone `bone` of its kind's bones, its world place (4096ths).
pub(super) fn bone_place(w: &mut World, who: usize, bone: usize) -> [i32; 3] {
    let kind = w.chars.list[who].kind;
    let Some(model) = w.chars.models.kind_mut(kind) else { return [0; 3] };
    model.bones.fit(bone + 1);
    model.bones.world(bone).translation.map(|t| t.wrapping_shl(4))
}

/// Its root bone placed at its position with its rotation, its animation played from its status in the place's table named
/// `table` (status 0: none).
pub(super) fn animate_from(w: &mut World, who: usize, table: &str) {
    let delta_time = w.clock.delta_time;
    let table = super::npc::table_named(w, table);
    let data = std::sync::Arc::clone(&w.data);
    let super::Chars { list, models, map_anims, .. } = &mut w.chars;
    let c = &mut list[who];
    let Some(m) = models.kind_mut(c.kind) else { return };
    let (rotation, translation) = maths::place(&data, c.position, c.rotation.map(|r| r as i32));
    m.bones.fit(1);
    m.bones.list[0].local = Transform { rotation, translation };
    m.bones.list[0].fresh = 0;
    if c.anim.status == 0 {
        return;
    }
    let Some(info) = table.and_then(|t| map_anims.get(t)).and_then(|t| t.get(c.anim.status as usize)).copied() else { return };
    let Some(file) = m.anim_file.clone() else { return };
    anim::play(&mut c.anim, &info, &Pose::of(&file), &mut m.bones, delta_time, &mut || 0);
}

/// Its collision cylinder moved toward offset (`x`, `z`) from it: there within a sixteenth of a metre, else 1/32 closer.
fn ease_cylinder(c: &mut Character, x: i32, z: i32) {
    let square = |v: i32| ((v as i64 * v as i64) >> 12) as i32;
    let mut away_x = (c.shape.cylinder_x as i32).wrapping_sub(x);
    let mut away_z = (c.shape.cylinder_z as i32).wrapping_sub(z);
    let (mut x, mut z) = (x, z);
    let distance_sq = square(away_x).wrapping_add(square(away_z));
    if distance_sq > 4 {
        let distance = maths::sqrt12(distance_sq as u32) as i32;
        let scale = div(distance.wrapping_sub(STEP).wrapping_mul(q12(1.0)), distance);
        // Rounded toward zero (the game's).
        let shrink = |away: i32| {
            let scaled = scale.wrapping_mul(away);
            (if scaled < 0 { scaled.wrapping_add(q12(1.0) - 1) } else { scaled }) >> 12
        };
        away_x = shrink(away_x);
        away_z = shrink(away_z);
        x = x.wrapping_add(away_x);
        z = z.wrapping_add(away_z);
    }
    c.shape.cylinder_x = x as i16;
    c.shape.cylinder_z = z as i16;
}

/// Its collision shape: on its body (bone 2: a cylinder half a metre wide, a box half a metre tall round the bone) while it is
/// seen, else a box a metre tall over its feet.
pub(super) fn update_shape(w: &mut World, who: usize) {
    if w.chars.list[who].anim.visible {
        let at = bone_place(w, who, 2);
        let c = &mut w.chars.list[who];
        let (x, y, z) = (at[0].wrapping_sub(c.position[0]), at[1].wrapping_sub(c.position[1]), at[2].wrapping_sub(c.position[2]));
        c.shape.radius = q12(0.5) as i16;
        c.shape.outer_radius = q12(0.5) as i16;
        c.shape.top = (y - q12(0.25)) as i16;
        c.shape.bottom = y as i16;
        c.shape.height = (y + q12(0.25)) as i16;
        c.shape.eyes = y as i16;
        ease_cylinder(c, x, z);
        c.shape.box_x = c.shape.cylinder_x;
        c.shape.box_z = c.shape.cylinder_z;
    } else {
        let c = &mut w.chars.list[who];
        let y = c.position[1];
        c.shape.bottom = y as i16;
        c.shape.height = y as i16;
        c.shape.top = (y - q12(1.0)) as i16;
        c.shape.eyes = (y - q12(0.5)) as i16;
    }
}

/// How far Harry is off its heading, wrapped.
pub(super) fn off_harry(w: &World, who: usize) -> i32 {
    let c = &w.chars.list[who];
    let heading = maths::atan2(w.harry.position[0].wrapping_sub(c.position[0]), w.harry.position[2].wrapping_sub(c.position[2]));
    wrap_signed(heading.wrapping_sub(c.rotation[1] as i32))
}

// ---- Each frame -----------------------------------------------------------------------------------------------------

/// Its frame: the fight's rules while the fight is on, else its cutscene form's.
pub(super) fn update(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.incubator_in_fight {
        fight(w, s, who);
    } else {
        super::incubator_cutscene::update(w, who);
    }
}

/// The fight's frame: set up on its first; then, unless it waits for the fight, while time runs its hits, its control state,
/// its move, its animation, its shape, Harry's shock, the effects and Harry's damage (off while it is his target); while the
/// game is paused only Harry's tracking, the effects and its animation.
fn fight(w: &mut World, s: &mut Services<'_>, who: usize) {
    if w.chars.list[who].control_state == NONE {
        init(w, s, who);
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
        move_step(w, who);
        animate_from(w, who, "incubator");
        update_shape(w, who);
        near_harry(w, s, who);
        update_effects(w, s);
        let disabled = w.chars.list[who].flags & TARGETED != 0;
        w.harry.damage_disabled = disabled;
    } else {
        bolts::track_harry(w);
        update_effects(w, s);
        animate_from(w, who, "incubator");
    }
}

/// The bolts and the burst, each frame.
fn update_effects(w: &mut World, s: &mut Services<'_>) {
    bolts::update_boss(w, s);
    bolts::update_burst(w);
}

/// Set up: hidden, full health (30000; about 18000 on easy), still, a narrow cylinder at its feet, colliding as state 4, hits
/// doing their usual damage; its first control state (the one asked for before, else waiting), its animation (status 4 from
/// keyframe 115), its fight timer (30 seconds, 300 on hard), the bolts at its feet and no burst.
fn init(w: &mut World, s: &mut Services<'_>, who: usize) {
    let difficulty = w.save.difficulty;
    let c = &mut w.chars.list[who];
    c.anim.alpha = 0;
    c.health = if difficulty == EASY { q12(17995.605) } else { q12(30000.0) };
    c.move_speed = 0;
    c.shape.radius = q12(0.3) as i16;
    c.shape.cylinder_x = 0;
    c.shape.cylinder_z = 0;
    c.shape.state = STATE_4;
    c.heading = c.rotation[1];
    c.flags |= USUAL_DAMAGE;
    c.incubator_mut().defeated = 0;
    if c.state_step == 0 {
        c.control_state = WAITING;
    } else {
        c.control_state = c.state_step;
        c.state_step = 0;
    }
    set_animation(c, anim(2, false), 115);
    clear_damage(c);
    c.incubator_mut().fight_timer = if difficulty == HARD { q12(300.0) } else { q12(30.0) };
    let (at, kind) = (c.position, c.kind);
    bolts::set_up_incubator(w, s, at, kind);
    bolts::reset_burst(w);
    w.chars.list[who].flags |= NO_RADIO_STATIC;
}

/// Takes the frame's hits until it is defeated: once the fight timer has run out it dies of a hit of 1 (the timer runs while
/// Harry has no usable gun); hits do ten times the damage while it casts. With its health gone and Harry alive it is defeated
/// (dying: control state 5, the story flag).
fn take_damage(w: &mut World, who: usize) {
    let dt = w.clock.delta_time;
    if w.chars.list[who].incubator().defeated == 0 {
        let gun = items::inventory::has_usable_gun(w);
        let c = &mut w.chars.list[who];
        if c.incubator().fight_timer < 0 {
            c.health = 0;
            c.damage = 1;
        }
        if !gun {
            let st = c.incubator_mut();
            st.fight_timer = st.fight_timer.wrapping_sub(dt);
        }
        if c.flags & USUAL_DAMAGE == 0 {
            c.damage = c.damage.wrapping_mul(10);
        }
        if c.damage > 0 {
            c.health = c.health.wrapping_sub(c.damage).max(0);
            if w.chars.list[who].health <= 0 && !harry_dead(w) {
                events::set_story_flag(w, DEFEATED);
                let c = &mut w.chars.list[who];
                c.control_state = DYING;
                c.state_step = 0;
                c.health = -1;
                c.flags |= TARGETED;
                c.incubator_mut().defeated += 1;
            }
        }
    }
    clear_damage(&mut w.chars.list[who]);
}

/// Runs its control state (casting without its bones: it only turns).
fn control(w: &mut World, s: &mut Services<'_>, who: usize) {
    let c = &mut w.chars.list[who];
    match c.control_state {
        DYING => {
            if c.state_step == 0 {
                c.state_step += 1;
            }
        }
        CAST => cast(w, s, who, false),
        WATCH => watch(w, who),
        _ => {}
    }
}

/// Turns it toward Harry at 90 degrees a second while he is more than 10 degrees off its heading.
fn turn_to_harry(w: &mut World, who: usize) {
    let off = off_harry(w, who);
    if off.wrapping_abs() > deg(10.0) {
        let step = this_frame(w.clock.delta_time, deg(90.0));
        let c = &mut w.chars.list[who];
        let turned = if off > 0 { c.rotation[1] as i32 + step } else { c.rotation[1] as i32 - step };
        c.rotation[1] = turned as i16;
    }
}

/// Facing Harry: it turns toward him, and once its time is up casts (state 3).
fn watch(w: &mut World, who: usize) {
    if w.chars.list[who].state_step == 0 {
        let t = watch_time(w);
        let c = &mut w.chars.list[who];
        c.incubator_mut().timer = t;
        c.state_step += 1;
        return;
    }
    turn_to_harry(w, who);
    let dt = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    match c.state_step {
        1 => {
            if c.incubator().timer <= 0 {
                c.state_step = 2;
            }
        }
        2 => {
            c.control_state = CAST;
            c.state_step = 0;
        }
        _ => {}
    }
    let st = c.incubator_mut();
    st.timer = st.timer.wrapping_sub(dt);
}

/// A chance of `mask` over the random numbers.
#[cfg_attr(feature = "compare", track_caller)]
fn chance(w: &mut World, mask: i32) -> bool {
    w.random.next_15_bits() & mask == 0
}

/// Casting bolts from its hands (bones 6 and 10; `hands` off: it only turns toward Harry). First (1.5 seconds) now and then
/// bolts at its hands; then (2.5 seconds, 2 on hard, until Harry is within 12 degrees ahead) more bolts at its hands, short
/// bolts and bolts to the floor; then (0.3 seconds) arcs at Harry aimed ahead of his motion; then (1.5 seconds, 2.5 on hard)
/// more of those arcs. Then it faces Harry again (state 2). Hits do ten times the damage meanwhile.
fn cast(w: &mut World, s: &mut Services<'_>, who: usize, hands: bool) {
    let difficulty = w.save.difficulty;
    let dt = w.clock.delta_time;
    let c = &mut w.chars.list[who];
    if c.state_step == 0 {
        c.state_step += 1;
        c.incubator_mut().timer = q12(1.5);
        c.flags &= !USUAL_DAMAGE;
        return;
    }
    if !hands {
        turn_to_harry(w, who);
    }
    let timer = |w: &World| w.chars.list[who].incubator().timer;
    let tick = |w: &mut World| {
        let st = w.chars.list[who].incubator_mut();
        st.timer = st.timer.wrapping_sub(dt);
    };
    let bolts_at_hand = |w: &mut World, s: &mut Services<'_>, bone: usize, mask: i32| {
        let at = bone_place(w, who, bone);
        if chance(w, mask) {
            bolts::bolt_to(w, s, at, bone);
        }
        at
    };
    let arc = |w: &mut World, s: &mut Services<'_>, at: [i32; 3]| {
        let [x, z] = bolts::harry_motion(w);
        bolts::arc_bolt_to_harry(w, s, at, x, 0, z);
    };
    match w.chars.list[who].state_step {
        1 if hands => {
            bolts_at_hand(w, s, LEFT_HAND, 0xF0);
            bolts_at_hand(w, s, RIGHT_HAND, 0xF0);
            if timer(w) < 0 {
                let c = &mut w.chars.list[who];
                c.incubator_mut().timer = if difficulty == HARD { q12(2.0) } else { q12(2.5) };
                c.state_step += 1;
            }
            tick(w);
        }
        2 if hands => {
            let at = bolts_at_hand(w, s, LEFT_HAND, 0xFC);
            if chance(w, 0x30) {
                bolts::short_bolt(w, at, at);
            }
            let at = bolts_at_hand(w, s, RIGHT_HAND, 0xFC);
            if chance(w, 0x30) {
                bolts::short_bolt(w, at, at);
            }
            if chance(w, 0xFC) {
                bolts::bolt_to_floor(w, at);
            }
            if timer(w) < 0 && off_harry(w, who).wrapping_abs() < deg(12.0) {
                let c = &mut w.chars.list[who];
                c.incubator_mut().timer = q12(0.3);
                c.state_step += 1;
                return;
            }
            tick(w);
        }
        3 if hands => {
            let at = bolts_at_hand(w, s, LEFT_HAND, 0xFC);
            if chance(w, 0x30) {
                arc(w, s, at);
            }
            let at = bolts_at_hand(w, s, RIGHT_HAND, 0xFC);
            if chance(w, 0x30) {
                arc(w, s, at);
            }
            if chance(w, 0xFC) {
                bolts::bolt_to_floor(w, at);
            }
            if timer(w) < 0 {
                let c = &mut w.chars.list[who];
                c.state_step += 1;
                c.incubator_mut().timer = if difficulty == HARD { q12(2.5) } else { q12(1.5) };
            }
            tick(w);
        }
        4 if hands => {
            let at = bone_place(w, who, LEFT_HAND);
            if chance(w, 0x70) {
                arc(w, s, at);
            }
            let at = bone_place(w, who, RIGHT_HAND);
            if chance(w, 0x70) {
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

/// Each frame near Harry: his motion tracked for aiming, its bolts cast from its hands (state 3), and Harry shocked when he is
/// within 2.5 metres and alive.
fn near_harry(w: &mut World, s: &mut Services<'_>, who: usize) {
    bolts::track_harry(w);
    if w.chars.list[who].control_state == CAST {
        cast(w, s, who, true);
    }
    let c = &w.chars.list[who];
    let (harry, from) = (w.harry.position, c.position);
    let distance = length_xz(harry[0].wrapping_sub(from[0]), harry[2].wrapping_sub(from[2]));
    if distance < q12(2.5) && !harry_dead(w) {
        bolts::shock(w, s, harry, from);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::chars::testing::{anim as test_anim, data, with_services, world};
    use crate::chars::{Character, KindModel, npc::INCUBATOR};

    /// An Incubator set up for the fight far from Harry.
    fn with_incubator(health: i32) -> World {
        let mut w = world(data());
        w.effects.reset_to(32, 8);
        w.map.name = "map7_s03".into();
        let anim = Arc::new(test_anim());
        let mut m = KindModel::default();
        (m.kind, m.anim_file) = (INCUBATOR, Some(Arc::clone(&anim)));
        crate::anim::init_bones(&anim, &mut m.bones);
        m.skeleton.init(24);
        w.chars.models.kinds.push(m);
        w.chars.list = vec![Character { kind: INCUBATOR, used: true, ..Character::default() }];
        let c = &mut w.chars.list[0];
        c.anim.visible = true;
        c.health = health;
        w.harry.position = [0, 0, 30 * 4096];
        w
    }

    fn frame(w: &mut World) {
        with_services(Path::new("/nonexistent"), |s| fight(w, s, 0));
    }

    /// Set up on its first frame: waiting (its first state if none was asked), 30000 health (easy's lower), a thirty-second
    /// fight timer (300 on hard), status 4 from keyframe 115; then a waiting Incubator runs no more.
    #[test]
    fn set_up_waiting() {
        let mut w = with_incubator(0);
        w.save.difficulty = 0;
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.health, c.incubator().fight_timer), (WAITING, q12(30000.0), q12(30.0)));
        assert_eq!((c.anim.status, c.anim.keyframe, c.shape.state), (4, 115, STATE_4));
    }

    /// A state asked before it is set up (the fight started while it waits for its model): taken on its first frame.
    #[test]
    fn the_fight_asked_before_the_set_up() {
        let mut w = with_incubator(0);
        start_fight(&mut w, 0);
        w.save.difficulty = 1;
        frame(&mut w);
        let c = &w.chars.list[0];
        assert_eq!((c.control_state, c.incubator().fight_timer), (WATCH, q12(300.0) - w.clock.delta_time));
    }

    /// Within 2.5 metres and alive: shocked (its attack, a hit of 1 and the burst); Harry's damage off while it is his target.
    #[test]
    fn shock_within_reach() {
        let mut w = with_incubator(0);
        start_fight(&mut w, 0);
        frame(&mut w);
        w.harry.position = [0, 0, 2 * 4096];
        frame(&mut w);
        assert_eq!((w.harry.attack_received, w.harry.damage), (68, 1));
    }

    /// Hits do ten times the damage while it casts; health gone with Harry alive, it dies (story flag 582, state 5, target).
    #[test]
    fn hits_while_casting() {
        let mut w = with_incubator(0);
        start_fight(&mut w, 0);
        frame(&mut w);
        let c = &mut w.chars.list[0];
        c.health = 500;
        c.damage = 100;
        c.flags &= !USUAL_DAMAGE;
        take_damage(&mut w, 0);
        let c = &w.chars.list[0];
        assert_eq!((c.health, c.control_state, c.flags & TARGETED != 0, c.incubator().defeated), (-1, DYING, true, 1));
        assert!(w.save.story_flag(DEFEATED));
    }

    /// Facing Harry its timer counts down from 5 to 7 seconds (2 to 4 on hard), then it casts: its control state, the first
    /// step's flag clears the usual damage.
    #[test]
    fn watch_then_cast() {
        let mut w = with_incubator(0);
        start_fight(&mut w, 0);
        frame(&mut w);
        assert_eq!(w.chars.list[0].control_state, WATCH);
        let mut seen_cast = false;
        for _ in 0..300 {
            frame(&mut w);
            if w.chars.list[0].control_state == CAST {
                seen_cast = true;
                assert_eq!(w.chars.list[0].flags & USUAL_DAMAGE, 0);
                break;
            }
        }
        assert!(seen_cast);
    }
}
