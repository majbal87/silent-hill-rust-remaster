// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The weapons' beams, handed over as Harry's attack left them this step (`harry::attack::Beam`): the Hyper Blaster's
//! line of quads and the spark where it ends, the chainsaw's and the rock drill's line between his hands (every map's
//! drawing of them but the first map's, which draws none: the attack leaves none there).
//!
//! - The Hyper Blaster's: a quad a 16th of the reach (a metre), the last ending where the ray stopped; each a line of the
//!   screen wide, added, from the rain's picture at u 10-13 on texel row 116 in the colour row of its start's depth (a
//!   row each 32 entries of the game's table: `beam_picture`), shaded from full at the muzzle 17 darker a quad, its end
//!   17 darker than its start, in the beam's colour (red, yellow, green: the special items' count). A quad whose start
//!   or end lies outside the table's entries 1-254 is left out, and one whose start does takes the spark with it. The
//!   spark at the last quad's end: the near snowflake's triangle, 4 lines big, solid, at 192 in the beam's colour. Each
//!   at its fixed place of the game's order: its quad's start's depth. HDR's light `hyper-blaster`.
//! - The motor weapons': solid, the same texels in the colour row of the right hand's depth (a row each 32 entries),
//!   drawn while the right hand lies within entries 1-158, white, dark orange (a map of light kind 3), or in a map of
//!   light kind 2 grey where the flashlight could be on and is off and the place is dark; at the right hand's depth.
//!
//! Facts: Version 1's maps/particles.rs:2120-2359 (draw_hyper_blaster_beam, draw_beam, their palettes and texels).
//!
//! Who decided what: every number the game's. Not kept (bugs of the original, listed in docs/notes/beams.md): the fade
//! running past black on the 16th quad's end (the byte wrapped to a bright 239: held at 0); the fourth beam colour,
//! which sets none (the console drew what the memory held: not drawn). The table's entries are a depth a 32nd of a
//! metre each (`ENTRY`).

use engine::scene::{self, Blend, Id, Item, Shape, metres_from_256ths, place_from_4096ths, tint_from_bytes};

use crate::World;
use crate::environment::{DARK, FLASHLIGHT_ALLOWED, held_depth};
use crate::harry::Beam;
use crate::maths::Vector;
use crate::records::pictures3d::{SNOW_NEAR, beam_picture};

/// A table entry of the game's drawing order: 8 256ths of a metre of view depth.
const ENTRY: i32 = 8;

/// The beams' texels: u 10-13 across the line, the middle of texel row 116 along it (the `from` end's two first).
const BEAM_PLACES: [[f32; 2]; 4] = [[10.0, 116.5], [13.0, 116.5], [10.0, 116.5], [13.0, 116.5]];

/// The spark's texels: the near snowflake's triangle (u 3-7, v 112-116) as a square drawn from its corner.
const SPARK_PLACES: [[f32; 2]; 4] = [[3.0, 112.0], [7.0, 112.0], [3.0, 116.0], [7.0, 116.0]];

/// The spark's size in lines of the logical screen.
const SPARK_LINES: f32 = 4.0;

/// The ids' numbers: the Blaster's quads 0-15, its spark, the motor beam.
const SPARK: u64 = 16;
const MOTOR: u64 = 17;

/// The beam this step, handed over (see the module).
pub fn hand_over(w: &World, scene: &mut scene::Frame) {
    let Some((tick, beam)) = w.harry.aim.beam else { return };
    if tick != w.clock.ticks {
        return;
    }
    match beam {
        Beam::Blaster { from, along, quads, end } => blaster(w, scene, from, along, quads, end),
        Beam::Motor { from, to } => motor(w, scene, from, to),
    }
}

/// A point's view depth (256ths of a metre, held as the game holds it) and its table entry.
fn depth_of(w: &World, p: Vector) -> (i32, i32) {
    let relative = std::array::from_fn(|k| (p[k] >> 4).wrapping_sub(w.view.camera_world.translation[k]));
    let depth = held_depth(w.view.world_to_view.apply(relative)[2]);
    (depth, depth / ENTRY)
}

/// A line of the logical screen at view depth `depth` (256ths), in metres.
fn line_at(w: &World, depth: i32) -> f32 {
    metres_from_256ths(depth) / w.view.distance.max(1) as f32
}

/// A beam's item: its shape, picture, colour and blend, at its fixed place of the game's order `at` (256ths).
fn item(n: u64, shape: Shape, picture: &str, colour: [u8; 3], blend: Blend, at: i32, light: Option<&'static str>) -> Item {
    Item {
        id: Id::of(super::ids::BEAM, n),
        shape,
        picture: crate::map::meshes::picture(picture),
        colour: tint_from_bytes(colour),
        blend,
        dither: true,
        mark: None,
        bands: None,
        lit: false,
        nearer: 0.0,
        ordered_at: Some(metres_from_256ths(at)),
        ordered_nearer: None,
        layer: 0,
        cut: false,
        flame: false,
        light,
    }
}

/// The Hyper Blaster's beam (see the module).
fn blaster(w: &World, scene: &mut scene::Frame, from: Vector, along: Vector, quads: i32, end: Vector) {
    // Red, yellow or green; the fourth sets no colour (not drawn).
    let (red, green) = match crate::items::inventory::hyper_blaster_colour(&w.save) {
        0 => (true, false),
        1 => (true, true),
        2 => (false, true),
        _ => return,
    };
    let tint = |level: u8| [if red { level } else { 0 }, if green { level } else { 0 }, 0];
    let point = |n: i32| -> Vector { std::array::from_fn(|k| from[k].wrapping_add(along[k].wrapping_mul(n) >> 4)) };
    for i in 0..quads {
        let start = point(i);
        let (start_depth, start_entry) = depth_of(w, start);
        if !(1..255).contains(&start_entry) {
            continue;
        }
        let last = i == quads - 1;
        let stop = if last { end } else { point(i + 1) };
        let (stop_depth, stop_entry) = depth_of(w, stop);
        if (1..=254).contains(&stop_entry)
            && let Some(picture) = beam_picture(start_entry >> 5)
        {
            let near = (255 - 17 * i).max(0) as u8;
            let far = (238 - 17 * i).max(0) as u8;
            let width = line_at(w, (start_depth + stop_depth) / 2);
            let shape = Shape::Streak {
                from: place_from_4096ths(start),
                to: place_from_4096ths(stop),
                width,
                places: BEAM_PLACES,
                colours: [tint(near), tint(far)],
            };
            scene.hand_item(item(i as u64, shape, picture, [128; 3], Blend::Add, start_depth, Some("hyper-blaster")));
        }
        if last {
            let side = line_at(w, stop_depth) * SPARK_LINES;
            let shape = Shape::Sprite { place: place_from_4096ths(stop), size: [side, side], places: SPARK_PLACES, from_corner: true };
            scene.hand_item(item(SPARK, shape, SNOW_NEAR, tint(192), Blend::Opaque, start_depth, Some("hyper-blaster")));
        }
    }
}

/// A motor weapon's beam (see the module).
fn motor(w: &World, scene: &mut scene::Frame, from: Vector, to: Vector) {
    let (depth, entry) = depth_of(w, from);
    if !(1..=158).contains(&entry) {
        return;
    }
    let Some(picture) = beam_picture(entry >> 5) else { return };
    let white = [0xFF; 3];
    let env = &w.environment;
    let dark = |area: usize| env.blended[area].preset.flags & DARK != 0;
    let colour = match w.data.maps.map(&w.map.name).map_or(0, |m| m.light_kind) {
        1 => white,
        2 if env.current.preset.flags & FLASHLIGHT_ALLOWED == 0 || env.flashlight_on => white,
        2 if dark(0) || dark(1) => [0x30; 3],
        2 => white,
        3 => [0x40, 0x20, 0x00],
        // (No map is of light kind 0, which leaves the colour as the memory held it.)
        _ => return,
    };
    let shape = Shape::Streak {
        from: place_from_4096ths(from),
        to: place_from_4096ths(to),
        width: line_at(w, depth),
        places: BEAM_PLACES,
        colours: [[128; 3]; 2],
    };
    scene.hand_item(item(MOTOR, shape, picture, colour, Blend::Opaque, depth, None));
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::GameData;
    use crate::maths::Transform;
    use crate::records::maps::{Map, MapKind};
    use crate::records::pictures3d::{RAIN_BAND_1, RAIN_FAR};

    /// The camera at the origin looking along z; map "room" of light kind `light_kind`; the step 7.
    fn world(light_kind: i8) -> World {
        let mut d = GameData::default();
        d.maps.kinds = vec![MapKind::default()];
        d.maps.maps = vec![Map { name: "room".into(), light_kind, ..Map::default() }];
        let mut w = World::new(Arc::new(d));
        w.map.name = "room".into();
        w.view.set_camera(Transform { rotation: [[4096, 0, 0], [0, 4096, 0], [0, 0, 4096]], translation: [0; 3] });
        w.clock.ticks = 7;
        w
    }

    fn handed(w: &World) -> Vec<Item> {
        let mut f = scene::Frame::default();
        hand_over(w, &mut f);
        f.items
    }

    /// A Blaster beam from 1.5 m ahead straight on, meeting something 3.5 m on: four quads a metre (the last to the
    /// hit), each 17 darker than the one before, its end 17 darker than its start, red, added, from the colour row of
    /// its start's depth, at its start's place of the order; then the spark, solid, at the hit, ordered at the last
    /// quad's start. Not handed over on another step.
    #[test]
    fn the_blaster_beam_fades_quad_by_quad_and_ends_in_a_spark() {
        let mut w = world(1);
        let (from, end) = ([0, 0, 6144], [0, 0, 6144 + 14336]);
        w.harry.aim.beam = Some((7, Beam::Blaster { from, along: [0, 0, 65536], quads: 4, end }));
        let items = handed(&w);
        assert_eq!(items.len(), 5);
        for (i, it) in items[..4].iter().enumerate() {
            let Shape::Streak { from: a, to: b, colours, places, .. } = it.shape else { panic!() };
            let start = 1.5 + i as f32;
            assert_eq!((a, b[2]), ([0.0, 0.0, start], if i == 3 { 5.0 } else { start + 1.0 }));
            assert_eq!(colours, [[255 - 17 * i as u8, 0, 0], [238 - 17 * i as u8, 0, 0]]);
            assert_eq!((places, it.blend, it.ordered_at, it.light), (BEAM_PLACES, Blend::Add, Some(start), Some("hyper-blaster")));
            // Entries 48, 80, 112, 144: rows 105 to 108.
            let row = [RAIN_BAND_1, "rain_band_2", "rain_band_3", "rain_band_4"][i];
            assert_eq!(it.picture.as_str().trim_start_matches("pictures3d/"), row);
        }
        let spark = &items[4];
        let Shape::Sprite { place, from_corner, places, .. } = spark.shape else { panic!() };
        assert_eq!((place, from_corner, places), ([0.0, 0.0, 5.0], true, SPARK_PLACES));
        assert_eq!((spark.blend, spark.colour, spark.ordered_at), (Blend::Opaque, tint_from_bytes([192, 0, 0]), Some(4.5)));
        w.clock.ticks = 8;
        assert!(handed(&w).is_empty());
    }

    /// A beam that meets nothing: 16 quads, the last ending 17 darker than black held at black (the original's byte
    /// wrapped to 239); the beam's colours yellow and green; the fourth colour draws nothing. A quad starting nearer
    /// than a table entry is left out with its spark; one ending past entry 254 (8 m) is left out, its spark kept.
    #[test]
    fn the_blaster_beams_colours_and_limits() {
        let mut w = world(1);
        let from = [0, 0, 512];
        w.harry.aim.beam = Some((7, Beam::Blaster { from, along: [0, 0, 16384], quads: 16, end: [0, 0, 512 + 16384] }));
        let items = handed(&w);
        assert_eq!(items.len(), 17);
        let Shape::Streak { colours, .. } = items[15].shape else { panic!() };
        assert_eq!(colours, [[0; 3], [0; 3]]);
        let Shape::Streak { colours, .. } = items[14].shape else { panic!() };
        assert_eq!(colours, [[17, 0, 0], [0; 3]]);
        for (count, colour) in [(8, [255, 255, 0]), (16, [0, 255, 0])] {
            w.save.special_items = count;
            let Shape::Streak { colours, .. } = handed(&w)[0].shape else { panic!() };
            assert_eq!(colours[0], colour);
        }
        w.save.special_items = 24;
        assert!(handed(&w).is_empty());
        w.save.special_items = 0;
        // Its start at 1/64 m: entry 0.
        w.harry.aim.beam = Some((7, Beam::Blaster { from: [0, 0, 64], along: [0, 0, 16384], quads: 1, end: [0, 0, 1024] }));
        assert!(handed(&w).is_empty());
        // From 7.5 m on 1 m: its end at entry 272.
        w.harry.aim.beam = Some((7, Beam::Blaster { from: [0, 0, 30720], along: [0, 0, 65536], quads: 1, end: [0, 0, 34816] }));
        let items = handed(&w);
        assert_eq!((items.len(), items[0].blend), (1, Blend::Opaque));
    }

    /// The motor weapons' beam: solid, between the hands, white on a map of light kind 1, dark orange on 3; on 2 grey
    /// where the flashlight is allowed and off and a blended area dark, else white; at the right hand's place of the
    /// order; not past entry 158 (4.97 m).
    #[test]
    fn the_motor_beam_by_the_maps_light() {
        let beam = Beam::Motor { from: [0, 0, 4096], to: [1024, 0, 4096] };
        let colour_on = |light_kind: i8, set: &dyn Fn(&mut World)| {
            let mut w = world(light_kind);
            w.harry.aim.beam = Some((7, beam));
            set(&mut w);
            handed(&w).first().map(|it| (it.colour, it.blend, it.ordered_at))
        };
        let white = Some((tint_from_bytes([255; 3]), Blend::Opaque, Some(1.0)));
        assert_eq!(colour_on(1, &|_| {}), white);
        assert_eq!(colour_on(3, &|_| {}).map(|c| c.0), Some(tint_from_bytes([0x40, 0x20, 0])));
        assert_eq!(colour_on(2, &|_| {}), white);
        let dark_off = |w: &mut World| {
            w.environment.current.preset.flags = FLASHLIGHT_ALLOWED;
            w.environment.blended[1].preset.flags = DARK;
        };
        assert_eq!(colour_on(2, &dark_off).map(|c| c.0), Some(tint_from_bytes([0x30; 3])));
        assert_eq!(colour_on(2, &|w| {
            dark_off(w);
            w.environment.flashlight_on = true;
        }), white);
        let mut w = world(1);
        w.harry.aim.beam = Some((7, Beam::Motor { from: [0, 0, 20480], to: [0, 0, 20480] }));
        assert!(handed(&w).is_empty());
    }
}
