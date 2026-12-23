// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only

//! The effect slots (decision BLOOD; the translation's gfx/fx/effects.rs): the one list every short effect of the map
//! lives in (a drop of blood, a pool, a muzzle flash, a puff of smoke, a flame, a shard, a glow...), each slot run each
//! step by its kind.
//!
//! - **The frame** (`begin`): the reference point at Harry's whole metres and the view there, the projection
//!   distance, how far each blood holder moved, and the step's time, gravity, light, rain and camera. Every kind reads
//!   it; only `begin` writes it (effects.rs:478-487, :519-543, the original's work area as named fields).
//! - **The step** (`step`): every slot run by its kind in the list's order, then the blood's pools whose slot ended
//!   freed (effects.rs:539-606).
//! - **The hand-over** (`hand_over`): each slot drawn by its kind, in the same order, reading the World only.
//!
//! An effect takes a slot with `Slots::take`, looking on from the slot after the last one taken, wrapping at the end of
//! the list (effects.rs:441-466). The slot it takes decides when it runs among the others, and so the order of their
//! random draws from the game's one generator: the search order is the game's.
//!
//! The game's numbers for the kinds (effects.rs:539-595): 1 a drop of blood, 2 a pool, 3 and 4 a pool spreading where
//! it was put, 5, 7, 8-11, 13, 14, 23-28 and 32-35 the map's own effects, 12 a flame of the map's fire, 15-19 a muzzle
//! flash, 20-22 its smoke, 31 a glow (map1_s00's switch). A kind not carried yet keeps its number (`Slot::Other`) and is run by no one.
//!
//! The fixed numbers, and who decided them:
//! - The map's slot count (its record's `effect_slots`): the game's data. The list starts that long, and the search
//!   wraps at the list's end, so which slot an effect takes stays the game's.
//! - A full list: the console's memory. The original dropped the effect (a spill stopped short); here the list grows
//!   by one slot at its end. With a free slot anywhere, the slot taken is the game's.
//! - The kinds a room's entry frees (1-3, 15-17, 20-22): the game's rule.

use engine::scene;

use crate::World;
use crate::environment::{DARK, FLASHLIGHT_ALLOWED};
use crate::maths::{Transform, Vector};
use crate::physics::Surface;

use super::blood::{self, Drop, HOLDERS, Pool, Spreading};

/// One effect slot: free, a drop of blood, a pool, or a kind not carried yet, by the game's number for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slot {
    #[default]
    Free,
    Drop(Drop),
    Pool(Pool),
    Spreading(Spreading),
    Flash(super::gunfire::Flash),
    Smoke(super::gunfire::Smoke),
    Shard(super::glass::Shard),
    Glob(super::slime::Glob),
    Strand(super::slime::Strand),
    StrandEnd([i32; 3]),
    AcidStream(super::acid::Stream),
    AcidDrop(super::acid::Drop),
    Flake(super::fire::Flake),
    Puff(super::steam::Puff),
    WaterDrop(super::water::Drop),
    Splash(super::water::Splash),
    Shine(super::shine::Light),
    Shimmer(super::shimmer::Shimmer),
    Glow(super::glow::Glow),
    Other(u8),
}

impl Slot {
    /// The game's number for the slot's kind (0 free, 1 a drop, 2 a pool), by which a room's entry frees it.
    pub fn kind(&self) -> u8 {
        match self {
            Slot::Free => 0,
            Slot::Drop(_) => 1,
            Slot::Pool(_) => 2,
            Slot::Spreading(p) => if p.owner == blood::NO_OWNER { 4 } else { 3 },
            Slot::Flash(f) => f.kind,
            Slot::Smoke(p) => p.kind,
            Slot::Shard(s) => s.kind,
            Slot::Glob(_) | Slot::Strand(_) | Slot::StrandEnd(_) => super::slime::kind_of(self),
            Slot::AcidStream(_) => super::acid::STREAM,
            Slot::AcidDrop(_) => super::acid::DROP,
            Slot::Flake(p) => p.kind,
            Slot::Puff(p) => p.kind,
            Slot::WaterDrop(_) => super::water::DROP,
            Slot::Splash(_) => super::water::SPLASH,
            Slot::Shine(_) => super::shine::KIND,
            Slot::Shimmer(_) => super::shimmer::KIND,
            Slot::Glow(_) => super::glow::KIND,
            Slot::Other(kind) => *kind,
        }
    }
}

/// The kinds a room's entry frees: the blood's and the gunfire's (effects.rs:423-439).
const FREED_BY_A_ROOM: [u8; 9] = [1, 2, 3, 15, 16, 17, 20, 21, 22];

/// The effect slots: the list, the slot to look from next, the step's frame (with the step's tick) for the hand-over,
/// and each slot's effect's name in the drawing (`drawn_as`), with how many were given.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slots {
    pub list: Vec<Slot>,
    pub next: usize,
    pub shown: Option<(u32, Frame)>,
    names: Vec<u64>,
    named: u64,
}

impl Slots {
    /// Every slot freed and the list made `count` long, the next slot the first (effects.rs:402-412).
    pub fn reset_to(&mut self, count: usize) {
        self.list.clear();
        self.list.resize(count, Slot::default());
        self.next = 0;
    }

    /// The blood's and the gunfire's slots freed (effects.rs:423-439); any other kind kept.
    pub fn clear(&mut self) {
        for s in &mut self.list {
            if FREED_BY_A_ROOM.contains(&s.kind()) {
                *s = Slot::Free;
            }
        }
    }

    /// Takes a free slot for `slot`, looking on from the slot after the last one taken and wrapping at the list's end
    /// (effects.rs:441-466): its index. With none free the list grows by one, which it takes.
    pub fn take(&mut self, slot: Slot) -> usize {
        let count = self.list.len();
        let mut idx = self.next;
        let mut i = 0;
        while i < count {
            if idx >= count {
                idx = 0;
            }
            if self.list[idx] == Slot::Free {
                break;
            }
            i += 1;
            idx += 1;
        }
        if i == count {
            idx = count;
            self.list.push(Slot::Free);
        }
        self.put(idx, slot);
        self.next = idx + 1;
        idx
    }

    /// Effect `slot` put in the free slot `idx`, with a name of its own for the drawing.
    pub fn put(&mut self, idx: usize, slot: Slot) {
        self.list[idx] = slot;
        self.names.resize(self.list.len(), 0);
        self.named += 1;
        self.names[idx] = self.named;
    }

    /// The name in the drawing of the effect in slot `idx`: given as it took the slot, its own until it ends. Not the
    /// slot's number: an effect that takes a slot in the step another left it is not that other one, and by its number
    /// the picture's blend between two steps slid the one into the other. (An effect made anew each step has no name
    /// that lasts here: its maker gives it one, slime.rs `strand`.)
    pub fn drawn_as(&self, idx: usize) -> u64 {
        self.names.get(idx).copied().unwrap_or(0)
    }
}

/// The ground at `x`, `z` as the frame's collision space gives it.
pub type Ground<'a> = &'a mut dyn FnMut(&mut World, i32, i32) -> Surface;

pub(super) fn ground(w: &mut World, x: i32, z: i32) -> Surface {
    crate::chars::with_space(w, |physics, space, _| physics.ground_at(space, x, z))
}

/// The frame every kind reads (the original's work area, as named fields): the reference point at Harry's whole
/// metres (256ths of a metre) and the view there, the projection distance, how far each blood holder moved, the
/// frame's time and gravity, in the light or the dark, rain on the map, the camera's place (4096ths of a metre).
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub origin: Vector,
    pub view: Transform,
    pub distance: i32,
    pub moved: [[i32; 3]; HOLDERS],
    pub delta_time: i32,
    pub gravity: i32,
    pub light: bool,
    pub raining: bool,
    pub camera: Vector,
}

/// The frame begun (effects.rs:478-487, :519-543): the reference point at Harry's whole metres and the view there,
/// then each blood holder's point moved toward who it follows.
pub fn begin(w: &mut World) -> Frame {
    let metres = w.harry.position.map(|c| c >> 12);
    let origin = metres.map(|m| m << 8);
    let at = Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: origin };
    let view = w.view.view_of(&at);
    let dt = w.clock.delta_time;
    let moved = blood::move_holders(w, dt);
    let flags = w.environment.current.preset.flags;
    Frame {
        origin,
        view,
        distance: w.view.distance,
        moved,
        delta_time: dt,
        gravity: w.clock.gravity,
        light: flags & (DARK | FLASHLIGHT_ALLOWED) == 0,
        raining: w.weather.raining,
        camera: w.view.camera_world.translation.map(|c| c.wrapping_mul(16)),
    }
}

/// Each slot run by its kind in the list's order (effects.rs:539-595), then the blood's pools whose slot ended freed
/// (:598-606); the frame kept for the hand-over with the step's tick.
pub fn step(w: &mut World, f: &Frame) {
    step_on(w, f, &mut ground)
}

/// `step` on the ground `ground` gives.
pub fn step_on(w: &mut World, f: &Frame, ground: Ground<'_>) {
    blood::start_looks(w);
    super::map_fx::run_systems(w, f);
    for i in 0..w.effects.slots.list.len() {
        match w.effects.slots.list[i] {
            Slot::Drop(_) => {
                blood::step_drop(w, f, i);
            }
            Slot::Pool(_) => {
                blood::step_pool(w, f, i, ground);
            }
            Slot::Spreading(_) => {
                blood::step_spreading(w, f, i, ground);
            }
            Slot::Flash(_) => super::gunfire::step_flash(w, f, i),
            Slot::Smoke(_) => super::gunfire::step_smoke(w, f, i),
            Slot::Shard(_) => super::glass::step_shard(w, f, i, ground),
            Slot::Glob(_) => super::slime::step_glob(w, f, i, ground),
            Slot::Strand(_) => super::slime::step_strand(w, i),
            Slot::AcidStream(_) => super::acid::step_stream(w, f, i),
            Slot::AcidDrop(_) => super::acid::step_drop(w, f, i),
            Slot::Flake(p) => match p.kind {
                super::fire::FLAKE | super::fire::GLINT => super::fire::step_flake(w, f, i),
                super::fire::SMOKE | super::fire::EMBER => super::fire::step_smoke(w, f, i),
                _ => {}
            },
            Slot::Puff(p) => {
                if p.kind == super::steam::WAITING {
                    super::steam::step_waiting(w, f, i)
                } else {
                    super::steam::step_puff(w, f, i)
                }
            }
            Slot::WaterDrop(_) => super::water::step_drop(w, f, i),
            Slot::Splash(_) => super::water::step_splash(w, f, i),
            Slot::Shine(_) => super::shine::step(w, f, i),
            Slot::Shimmer(_) => super::shimmer::step(w, f, i),
            Slot::Glow(_) => super::glow::step(w, i),
            Slot::Free | Slot::StrandEnd(_) | Slot::Other(_) => {}
        }
    }
    blood::free_ended_pools(w);
    if w.effects.map_fx.systems & super::map_fx::HOOK_AFTER_EFFECTS != 0 {
        crate::maps::after_effects(w);
    }
    w.effects.slots.shown = Some((w.clock.ticks, f.clone()));
}

/// Each slot handed over by its kind in the list's order, under its effect's name (`Slots::drawn_as`), only on the step
/// whose rules ran them; it only reads the World.
pub fn hand_over(w: &World, scene: &mut scene::Frame) {
    let Some((tick, f)) = &w.effects.slots.shown else { return };
    if *tick != w.clock.ticks {
        return;
    }
    super::map_fx::hand_over(w, scene);
    super::slime::hand_over_strands(w, f, scene);
    for (i, slot) in w.effects.slots.list.iter().enumerate() {
        match slot {
            Slot::Drop(d) => blood::hand_over_drop(w, f, i, d, scene),
            Slot::Pool(p) => blood::hand_over_pool(w, f, i, p, scene),
            Slot::Spreading(p) => blood::hand_over_spreading(w, f, i, p, scene),
            Slot::Shard(s) => super::glass::hand_over(w, f, i, s, scene),
            Slot::AcidStream(s) => super::acid::hand_over_stream(w, i, s, scene),
            Slot::AcidDrop(d) => super::acid::hand_over_drop(w, i, d, scene),
            Slot::Flake(p) => super::fire::hand_over(w, f, i, p, scene),
            Slot::Puff(p) => super::steam::hand_over(w, i, p, scene),
            Slot::WaterDrop(d) => super::water::hand_over_drop(w, i, d, scene),
            Slot::Splash(p) => super::water::hand_over_splash(w, i, p, scene),
            Slot::Flash(x) => super::gunfire::hand_over_flash(w, i, x, scene),
            Slot::Smoke(p) => super::gunfire::hand_over_smoke(w, f, i, p, scene),
            Slot::Glob(g) => super::slime::hand_over_glob(w, f, i, g, scene),
            Slot::Shimmer(e) => super::shimmer::hand_over(w, i, e, scene),
            Slot::Free | Slot::Shine(_) | Slot::Glow(_) | Slot::Strand(_) | Slot::StrandEnd(_) | Slot::Other(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::blood::Phase;
    use crate::records::pictures3d::{BLOOD, BLOOD_SHAPE};

    /// The original's search (effects.rs:441-466) over a list of a fixed length: the slot taken, none when all are
    /// taken.
    fn original_take(kinds: &mut [u8], next: &mut usize, kind: u8) -> Option<usize> {
        let count = kinds.len();
        let mut idx = *next;
        let mut i = 0;
        while i < count {
            if idx >= count {
                idx = 0;
            }
            if kinds[idx] == 0 {
                break;
            }
            i += 1;
            idx += 1;
        }
        if i == count {
            return None;
        }
        kinds[idx] = kind;
        *next = idx + 1;
        Some(idx)
    }

    /// A slot of the game's kind `kind`: a drop, a pool, or a kind not carried yet.
    fn of_kind(kind: u8) -> Slot {
        match kind {
            1 => Slot::Drop(Drop::default()),
            2 => Slot::Pool(Pool::default()),
            k => Slot::Other(k),
        }
    }

    /// Drops, pools, muzzle flashes, smoke, flames, the map's effects, glows and spreading pools take and leave the
    /// shared slots: while any slot is free, each takes the slot the original's search gives (on from the last taken,
    /// wrapping at the end).
    #[test]
    fn kinds_take_slots_in_the_original_order() {
        let kinds = [1, 2, 15, 20, 12, 23, 31, 5, 3, 33];
        let mut slots = Slots::default();
        slots.reset_to(16);
        let (mut model, mut model_next) = (vec![0u8; 16], 0);
        let mut seed = 0x2545_F491u32;
        let mut roll = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as usize
        };
        let mut taken = 0;
        for n in 0..2000 {
            if roll() % 3 == 0 {
                // An effect ends.
                let i = roll() % 16;
                slots.list[i] = Slot::Free;
                model[i] = 0;
                continue;
            }
            let kind = kinds[roll() % kinds.len()];
            let Some(want) = original_take(&mut model, &mut model_next, kind) else { continue };
            taken += 1;
            assert_eq!(slots.take(of_kind(kind)), want, "take {n}");
            assert_eq!(slots.next, model_next, "take {n}");
            assert_eq!(slots.list.iter().map(Slot::kind).collect::<Vec<_>>(), model, "take {n}");
        }
        assert!(taken > 500);
    }

    /// The search by hand: on from the slot after the last taken, wrapping at the end; a full list grows by one slot at
    /// its end, which the next search wraps past.
    #[test]
    fn the_search_wraps_and_a_full_list_grows() {
        let mut slots = Slots::default();
        slots.reset_to(4);
        assert_eq!([1, 15, 2].map(|k| slots.take(of_kind(k))), [0, 1, 2]);
        slots.list[0] = Slot::Free;
        slots.list[1] = Slot::Free;
        // On from slot 3, then round to 0.
        assert_eq!([20, 31, 12].map(|k| slots.take(of_kind(k))), [3, 0, 1]);
        // Full: the list grows.
        assert_eq!(slots.take(of_kind(23)), 4);
        assert_eq!((slots.list.len(), slots.next), (5, 5));
        slots.list[2] = Slot::Free;
        assert_eq!(slots.take(of_kind(1)), 2);
        let kinds: Vec<u8> = slots.list.iter().map(Slot::kind).collect();
        assert_eq!(kinds, [31, 12, 1, 20, 23]);
        // A map's entry: all free, the map's count again, the search from the first.
        slots.reset_to(3);
        assert_eq!((slots.list, slots.next), (vec![Slot::Free; 3], 0));
    }

    /// An effect's name is its own from its take to its end: the same while it lives, a new one for the effect that takes
    /// its slot after it, in the same step or in a new map.
    #[test]
    fn an_effect_keeps_its_name_and_never_gets_anothers() {
        let mut slots = Slots::default();
        slots.reset_to(2);
        let (a, b) = (slots.take(of_kind(1)), slots.take(of_kind(2)));
        let (first, other) = (slots.drawn_as(a), slots.drawn_as(b));
        assert_ne!(first, other);
        // The drop ends and a new one takes its slot at once.
        slots.list[a] = Slot::Free;
        assert_eq!(slots.take(of_kind(1)), a);
        assert_ne!(slots.drawn_as(a), first, "another drop, another name");
        assert_eq!(slots.drawn_as(b), other, "the pool keeps its own");
        // A full list grows; a new map's slots begin again.
        let grown = slots.take(of_kind(1));
        let last = slots.drawn_as(grown);
        slots.reset_to(2);
        let again = slots.take(of_kind(1));
        assert!(slots.drawn_as(again) > last, "never a name given before");
    }

    /// A room's entry frees the blood's and the gunfire's kinds (1-3, 15-17, 20-22) and keeps every other.
    #[test]
    fn a_room_frees_the_short_kinds() {
        let mut slots = Slots::default();
        let all: Vec<u8> = (1..=35).collect();
        slots.list = all.iter().map(|&k| of_kind(k)).collect();
        slots.next = 9;
        slots.clear();
        let left: Vec<u8> = slots.list.iter().map(Slot::kind).filter(|&k| k != 0).collect();
        let kept: Vec<u8> = all.into_iter().filter(|k| !matches!(k, 1..=3 | 15..=17 | 20..=22)).collect();
        assert_eq!((left, slots.next), (kept, 9));
    }

    /// The step runs each slot by its kind in the list's order: a drop ages, a pool spreads, a kind not carried yet is
    /// left as it is, nothing drawn from the game's random numbers; a pool whose slot ended leaves the pool list. The
    /// hand-over draws the drop and the pool in the list's order, by their names.
    #[test]
    fn the_step_runs_each_kind() {
        let mut w = World::default();
        w.effects.reset_to(6, 2);
        for name in BLOOD.into_iter().chain([BLOOD_SHAPE]) {
            w.effects.blood.pictures.set(name);
        }
        w.clock.delta_time = 136;
        w.clock.gravity = 4096;
        let flash = w.effects.slots.take(Slot::Other(15));
        let drop = w.effects.slots.take(Slot::Drop(Drop { z: 4096, age: 100, bias: 32, size: 6, ..Drop::default() }));
        let glow = w.effects.slots.take(Slot::Other(31));
        let pool = w.effects.slots.take(Slot::Pool(Pool { z: 4096, size: 8, phase: Phase::Spreading { time: 0 }, ..Pool::default() }));
        assert_eq!([flash, drop, glow, pool], [0, 1, 2, 3]);
        w.effects.blood.pools = vec![pool as i16, 5];
        let seed = w.random.seed;
        let f = begin(&mut w);
        let mut level = |_: &mut World, _: i32, _: i32| Surface { height: 0, kind: 1, ..Surface::default() };
        step_on(&mut w, &f, &mut level);
        let list = &w.effects.slots.list;
        assert_eq!((list[flash], list[glow]), (Slot::Other(15), Slot::Other(31)));
        let Slot::Drop(d) = list[drop] else { panic!("the drop ended") };
        assert_eq!(d.age, 236);
        let Slot::Pool(p) = list[pool] else { panic!("the pool ended") };
        assert_eq!(p.phase, Phase::Spreading { time: 136 });
        // Pool entry 1 named slot 5, free: taken off the list.
        assert_eq!(w.effects.blood.pools, [pool as i16, -1]);
        assert_eq!(w.random.seed, seed);
        let mut scene = scene::Frame::default();
        hand_over(&w, &mut scene);
        let id = |slot: usize, pass: u64| scene::Id::of(super::super::ids::BLOOD, w.effects.slots.drawn_as(slot) * 4 + pass);
        let ids: Vec<_> = scene.items.iter().map(|i| i.id).collect();
        assert_eq!(ids, [id(drop, 0), id(drop, 1), id(drop, 2), id(drop, 3), id(pool, 0), id(pool, 1), id(pool, 2)]);
    }
}
