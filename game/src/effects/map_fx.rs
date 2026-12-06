// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! What the map's own effects share (the water, the steam, the fire, the shine; Version 1's and Version 2's
//! gfx/fx/effects.rs): which of the map's systems run, the step of the one that runs (before the slots: its fire, else
//! its smoke, else its water), the game's sums, and the effect pictures a map asks for as it is read.
//!
//! A map runs at most one system a step (effects.rs:494-507, the game's own else-if). Entering a map or a room stops
//! them; their slots stay (`Slots::clear` keeps these kinds), and the fire's and the water's values for their slots
//! stay as the last step left them, as the original's.
//!
//! The fixed numbers, and who decided them: the system bits (the game's), the pictures by map and the two story flags
//! that end a fire (the game's own table, effects.rs:371-383).

use engine::Services;
use engine::named::Value;
use engine::scene::{self, Blend, Id, Item, Shape, tint_from_bytes};

use crate::World;
use crate::files::Asked;
use crate::maths::Vector;
use crate::records::pictures3d;

use super::fire::{self, Fire};
use super::shine::{self, Shine};
use super::slots::{Frame, Slot};
use super::steam::{self, Steam};
use super::water::{self, Water};

/// Which of the map's systems run.
pub const FIRE_ON: u8 = 1 << 0;
pub const SMOKE_ON: u8 = 1 << 1;
pub const WATER_ON: u8 = 1 << 3;
/// A place's own step after the effect slots (map6_s02's beam).
pub const HOOK_AFTER_EFFECTS: u8 = 1 << 5;

/// The maps that read an effect picture as they load, by the game's map number, and the story flags of the fires put
/// out (a fire's picture is not read after them).
const MAP1_S02: i32 = 5;
const MAP1_S03: i32 = 6;
const MAP1_S05: i32 = 8;
const MAP3_S05: i32 = 20;
const MAP4_S01: i32 = 23;
const MAP5_S00: i32 = 29;
const MAP6_S03: i32 = 36;
const MAPX_S00: i32 = 44;
const FIRE_3_S05_OUT: i32 = 284;
const FIRE_4_S01_OUT: i32 = 306;

/// One effect picture asked through the game's file queue, and whether it is in (the engine loads its own copy by its
/// name).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    asked: Option<Asked>,
    pub is_in: bool,
}

impl Picture {
    /// The picture asked through the game's file queue.
    pub fn read(&mut self, w_files: &mut crate::files::Queue, s: &mut Services<'_>, name: &str) {
        self.asked = Some(w_files.request_record::<engine::assets::Picture>(s.loads, &format!("pictures3d/{name}")));
    }

    /// The picture taken in once its request is done.
    fn take(&mut self, w_files: &crate::files::Queue, s: &mut Services<'_>) {
        let Some(asked) = self.asked else { return };
        if !w_files.is_done(asked.number) {
            return;
        }
        self.asked = None;
        self.is_in = s.loads.take::<engine::assets::Picture>(asked.load).is_some_and(|p| pictures3d::is_in(&p));
    }
}

/// The map's own effects' state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapFx {
    /// Which of the map's systems run this step (the bits above).
    pub systems: u8,
    pub steam: Steam,
    pub water: Water,
    pub fire: Fire,
    pub shine: Shine,
    /// The glows the slots' step made, for the hand-over.
    pub glows: Vec<super::glow::Glow>,
    /// The fire's and the water's picture files, as a map reads them.
    pub fire_picture: Picture,
    pub water_picture: Picture,
}

/// What map `map` reads as it loads: the fire's picture where its fire may still burn (and Split Head's strands after
/// it in the courtyard), the water's on the school's wet floors, the drains' wave picture, asked where the game asks its
/// effects' pictures (effects.rs:371-383). The rest of that table (the café's glass, the slime's, the blood's other
/// picture) belongs to those effects.
pub fn read_pictures(w: &mut World, s: &mut Services<'_>, map: i32) {
    let fire_burns = match map {
        MAP1_S05 => true,
        MAP3_S05 => !w.save.story_flag(FIRE_3_S05_OUT),
        MAP4_S01 => !w.save.story_flag(FIRE_4_S01_OUT),
        _ => false,
    };
    let fx = &mut w.effects.map_fx;
    if fire_burns {
        fx.fire_picture.read(&mut w.files, s, pictures3d::FIRE_FLAKES);
    }
    // EF's picture after the fire's, through the same queue (effects.rs:337, 360-364): Split Head's strands, drawn from
    // our own record by its name, so the read is let go once in.
    if map == MAP1_S05 {
        w.files.read::<engine::assets::Picture>(s.loads, &format!("pictures3d/{}", pictures3d::STRANDS));
    }
    match map {
        MAP1_S02 | MAP1_S03 => fx.water_picture.read(&mut w.files, s, pictures3d::WATER_DROPS),
        MAP5_S00 | MAP6_S03 | MAPX_S00 => water::read_wave_picture(w, s),
        _ => {}
    }
}

/// The pictures asked, each taken in once its request is done.
pub fn take_pictures(w: &mut World, s: &mut Services<'_>) {
    let fx = &mut w.effects.map_fx;
    fx.fire_picture.take(&w.files, s);
    fx.water_picture.take(&w.files, s);
    fx.shine.picture.take(&w.files, s);
    fx.water.wave_picture.take(&w.files, s);
}

/// The running system's step, before the slots' (effects.rs:494-507).
pub fn run_systems(w: &mut World, f: &Frame) {
    w.effects.map_fx.shine.begin_step();
    w.effects.map_fx.glows.clear();
    let systems = w.effects.map_fx.systems;
    if systems & FIRE_ON != 0 {
        fire::run(w, f);
    } else if systems & SMOKE_ON != 0 {
        steam::run(w, f);
    } else if systems & WATER_ON != 0 {
        water::run(w, f);
    }
}

/// What the running system itself draws this step (the water's sheets), and the shine's glows.
pub fn hand_over(w: &World, scene: &mut scene::Frame) {
    water::hand_over_sheets(w, scene);
    water::hand_over_wave(w, scene);
    shine::hand_over_glows(w, scene);
    super::glow::hand_over(w, scene);
}

/// What the map's own effects decide this step, by name: the systems, each system's own values, how many slots of each
/// kind and where they are.
pub fn named(w: &World, put: &mut dyn FnMut(&str, Value)) {
    let fx = &w.effects.map_fx;
    if fx.systems != 0 {
        put("effects.map.systems", Value::Int(fx.systems as i64));
    }
    if fx.systems & FIRE_ON != 0 {
        put("effects.fire.mode", Value::Int(fx.fire.mode as i64));
        put("effects.fire.strength", Value::Int(fx.fire.strength as i64));
    }
    if fx.systems & SMOKE_ON != 0 {
        put("effects.steam.delay", Value::Int(fx.steam.delay as i64));
        put("effects.steam.thickness", Value::Int(fx.steam.thickness as i64));
    }
    if fx.systems & WATER_ON != 0 {
        put("effects.water.flow", Value::List(fx.water.active().map(|s| Value::Int(s.flow as i64)).collect()));
    }
    let place = |p: [i32; 3]| Value::List(p.into_iter().map(|v| Value::Int(v as i64)).collect());
    let mut names: [(&str, Vec<Value>, i64); 4] =
        [("effects.fire.slots", Vec::new(), 0), ("effects.steam.slots", Vec::new(), 0), ("effects.water.slots", Vec::new(), 0), ("effects.shine.slots", Vec::new(), 0)];
    for slot in &w.effects.slots.list {
        let (n, at) = match slot {
            Slot::Flake(p) => (0, [p.x, p.y as i32, p.z]),
            Slot::Puff(p) => (1, [p.x, p.y as i32, p.z]),
            Slot::WaterDrop(d) => (2, [d.x, d.y as i32, d.z]),
            Slot::Shine(l) => (3, [l.x, l.y as i32, l.z]),
            _ => continue,
        };
        names[n].1.push(place(at));
        names[n].2 += 1;
    }
    for (name, places, count) in names {
        if count != 0 {
            put(name, Value::List(places));
        }
    }
}

// ---- The game's sums ----------------------------------------------------------------------------------------------

/// `a / b`, by zero as the game's own: -1 for `a` from 0, else 1.
pub(super) fn div(a: i32, b: i32) -> i32 {
    if b == 0 {
        if a >= 0 { -1 } else { 1 }
    } else {
        a.wrapping_div(b)
    }
}

/// `a % b`, by zero `a` itself as the game's own.
pub(super) fn rem(a: i32, b: i32) -> i32 {
    if b == 0 { a } else { a.wrapping_rem(b) }
}

/// `(a * b) >> 12` on the whole product.
pub(super) fn mul12(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> 12) as i32
}

/// `(a * b) >> 12` on the game's 32-bit product.
pub(super) fn mul12_short(a: i32, b: i32) -> i32 {
    a.wrapping_mul(b) >> 12
}

/// A world point (4096ths of a metre) relative to the frame's reference point, in 256ths as the game keeps it (16 bits
/// a coordinate).
pub(super) fn relative(f: &Frame, p: Vector) -> Vector {
    std::array::from_fn(|i| (p[i] >> 4).wrapping_sub(f.origin[i]) as i16 as i32)
}

/// A world point's view depth (256ths of a metre).
pub(super) fn view_depth(f: &Frame, p: Vector) -> i32 {
    f.view.apply(relative(f, p))[2]
}

// ---- The hand-over's common draw -----------------------------------------------------------------------------------

/// An effect drawn as handed: its colour already the game's light, its blend the game's, dithered as the game dithers it.
pub(crate) fn item(id: Id, shape: Shape, picture: &str, colour: [u8; 3], blend: Blend) -> Item {
    Item {
        id,
        shape,
        picture: crate::map::meshes::picture(picture),
        colour: tint_from_bytes(colour),
        blend,
        dither: true,
        mark: None,
        bands: None,
        lit: false,
        nearer: 0.0,
        ordered_at: None,
        ordered_nearer: None,
        layer: 0,
        cut: false,
        flame: false,
        light: None,
    }
}


/// An effect with no picture on four corners (the game's untextured shapes), each corner's colour the game's bytes as they are.
pub(crate) fn untextured(id: Id, corners: [[f32; 3]; 4], colours: [[u8; 3]; 4], blend: Blend) -> Item {
    Item {
        id,
        shape: Shape::Shaded { corners, places: [[0.0; 2]; 4], colours },
        picture: engine::scene::PictureName::new(""),
        colour: tint_from_bytes([128; 3]),
        blend,
        dither: true,
        mark: None,
        bands: None,
        lit: false,
        nearer: 0.0,
        ordered_at: None,
        ordered_nearer: None,
        layer: 0,
        cut: false,
        flame: false,
        light: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{blood, slots};

    fn world() -> World {
        let mut w = World::default();
        w.effects.reset_to(8, 2);
        w.clock.delta_time = 136;
        w
    }

    /// A map runs one system a step, in the game's order: the fire before the smoke before the water. Entering a room
    /// or a map stops them.
    #[test]
    fn one_system_runs_a_step_and_entries_stop_them() {
        let mut w = world();
        w.effects.map_fx.steam.delay = 1000;
        w.effects.map_fx.fire.height = 1;
        w.effects.map_fx.systems = FIRE_ON | SMOKE_ON;
        let f = slots::begin(&mut w);
        run_systems(&mut w, &f);
        assert_eq!(w.effects.map_fx.steam.delay, 1000, "the fire runs, not the smoke");
        w.effects.map_fx.systems = SMOKE_ON | WATER_ON;
        run_systems(&mut w, &f);
        assert_eq!(w.effects.map_fx.steam.delay, 1000 - 136, "the smoke before the water");
        blood::clear(&mut w);
        assert_eq!(w.effects.map_fx.systems, 0, "a room's entry stops them");
        w.effects.map_fx.systems = FIRE_ON;
        w.effects.reset_to(8, 2);
        assert_eq!(w.effects.map_fx.systems, 0, "a map's entry stops them");
    }

    /// The named values: nothing while no system runs and no slot of these kinds is out (the café and the first street's
    /// line stays as it was); the system and each kind's places once they are.
    #[test]
    fn the_names_say_only_what_exists() {
        let mut w = world();
        let names = |w: &World| {
            let mut v = Vec::new();
            named(w, &mut |n: &str, value: Value| v.push((n.to_string(), value)));
            v
        };
        assert!(names(&w).is_empty());
        w.effects.map_fx.systems = FIRE_ON;
        w.effects.map_fx.fire.strength = 2048;
        let mut flake = crate::effects::fire::Flake::default();
        (flake.x, flake.y, flake.z) = (1, 2, 3);
        w.effects.slots.take(Slot::Flake(flake));
        let got = names(&w);
        assert!(got.contains(&("effects.fire.strength".to_string(), Value::Int(2048))));
        assert!(got.iter().any(|(n, _)| n == "effects.fire.slots"));
    }
}
