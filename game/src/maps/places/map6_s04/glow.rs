// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The Flauros scene's lights: the glow over the picture and the light gathering at a point.
//!
//! The glow: up to as many light sources as the scene asks (the game's 16 at most are never reached) each add a soft disc to
//! a grid of 28 by 19 brightness points, which flickers and is drawn as added Gouraud quads: on a plane in the world for the
//! first flash (subtracted, burning out to a ring), over the screen while the Flauros glows and opens around Alessa, along
//! the beam it shoots at her. The gathering: motes fly in from a sphere around a point, each lighting a cell of a 41 by 25
//! heat map that blurs and fades and is drawn added over the screen.
//!
//! The rules run in the game's order, the random draws in that order; the grids' look is handed over from the World: the
//! screen's glow and the heat map as 2D shaded quads over the 3D picture (under the overlays), the flash's plane and the
//! beam as shaded quads in the world. The picture is the game's own colours, the blends the game asks for.
//!
//! Fixed numbers, who decided them (the game's own, all): the falloff, the grids and their cell sizes, the flash's plane, the
//! beam's width and length, the sources' sizes and strengths, the two colour ramps (read from the player's file).
//!
//! Gone, the console's (RULES 3): the 16 sources and 800 motes as hard caps (each grows as asked; the game's own numbers
//! never reach them), the buffers borrowed for the work areas.

use engine::Services;
use engine::draw2d::{Blend, Corners, Draw, DrawKind, Rgb, Shape as Shape2d};
use engine::scene::{self, Id, Item, PictureName, Shape, metres_from_256ths, tint_from_bytes};

use super::scenes::BEHIND_THE_OVERLAYS;
use super::*;
use crate::effects::ids::FLAUROS_GLOW;
use crate::maths::{Matrix, Order, Transform};
use crate::sound::requests;

/// Where the glow is: waiting for the map's chunks, on with nothing drawn, drawn on the flash's plane, over the screen,
/// along the beam, over, skipped.
const WAITING: i32 = 0;
const ON_FLASH_PLANE: i32 = 2;
const ON_SCREEN: i32 = 3;
const ALONG_BEAM: i32 = 4;
const SKIPPED: i32 = 6;

/// The falloff square's half side and side.
const FALLOFF_RADIUS: i32 = 64;
const FALLOFF_SIDE: i32 = 129;
/// The grid: 28 points a row, 19 rows, 12 pixels apart on the screen, over 332 by 224 pixels.
const COLUMNS: i32 = 28;
const ROWS: i32 = 19;
const CELL: i32 = 12;
const GRID_WIDTH: i32 = 332;
const GRID_HEIGHT: i32 = 224;

/// The kinds of source: the Flauros's own glow, the glows on its bones once open, the beam, the flash.
const FLAUROS: i32 = 0;
const BONE_GLOWS: i32 = 1;
const BEAM: i32 = 2;
const FLASH: i32 = 4;

/// The six bone glows: the bone (0: none, at the place itself), its size at full scale, its strength and strongest.
const BONE_GLOW_STARTS: [[i32; 4]; 6] =
    [[0, 737280, 2048, 2867], [6, 737280, 204, 1024], [7, 737280, 204, 1024], [8, 737280, 204, 1024], [9, 737280, 204, 1024], [10, 737280, 204, 1024]];
/// The Flauros's glow: the size it grows to, its strength.
const FLAUROS_GLOW_START: (i32, i32) = (450560, 2048);

/// The flash's plane: its grid's cell width and height, its place (256ths) and angles; its sound and rumble.
const FLASH_CELL: i32 = 256;
const FLASH_PLACE: Vector = [-2180, 0, -9312];
const FLASH_ANGLES: Vector = [0, 1206, 0];
const FLASH_SOUND: i32 = 1637;
const FLASH_RUMBLE: i32 = 8;

/// The beam's quad spacing: points along it, rows across it.
const BEAM_ALONG: i32 = 256;
const BEAM_ACROSS: i32 = 7;

/// The heat map: 41 cells a row, 25 rows, 8 pixels square over 320 by 192 pixels; with a row above and below that its blur
/// reads.
const HEAT_COLUMNS: i32 = 41;
const HEAT_ROWS: i32 = 25;
const HEAT_CELL: i32 = 8;
const HEAT_SIZE: usize = (HEAT_COLUMNS * (HEAT_ROWS + 2)) as usize;
const HEAT_COUNT_ROW: i32 = HEAT_ROWS;

/// The gathering's sound.
pub(super) const GATHERING_SOUND: i32 = 1636;
/// The gathering point.
const GATHERING_POINT: Vector = [8192, -1228, -124928];

/// The tables in the player's file: the colour word of each brightness (256), for the grid and for the heat map.
const COLOURS: &str = "glow_colours";
const HEAT_COLOURS: &str = "heat_colours";

/// `a / b`, by zero as the game's own division.
pub(super) fn div(a: i32, b: i32) -> i32 {
    if b == 0 {
        if a >= 0 { -1 } else { 1 }
    } else {
        a.wrapping_div(b)
    }
}

/// A light source of the glow: its kind, its size (4.12), the size it grows to, its strength (4.12), the offset drawn at,
/// its matrix, its step, its scale (4.12) and base size and strongest, the place it follows and the beam's target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Source {
    on: bool,
    kind: i32,
    size: i32,
    full_size: i32,
    strength: i32,
    offset: Vector,
    matrix: Transform,
    step: i32,
    scale: i32,
    base_size: i32,
    strongest: i32,
}

/// A mote of the gathering light: the time left to its stop (4.12 seconds), its place from the gathering point (4.12) and
/// velocity, on, its brightness and how fast it changes, its step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Mote {
    time: i32,
    place: Vector,
    velocity: Vector,
    on: bool,
    brightness: i32,
    fade: i32,
    step: i32,
}

/// The glow and the gathering's values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Glow {
    stage: i32,
    falloff: Vec<u8>,
    cells: Vec<u8>,
    sources: Vec<Source>,
    flash_radius: i32,
    flash_growth: i32,
    /// The gathering: waiting for the cutscene, running; motes a second; its point (256ths), its heat map and motes.
    gathering: i32,
    mote_rate: i32,
    centre: Vector,
    heat: Vec<u8>,
    motes: Vec<Mote>,
}

impl Glow {
    /// The values the place has as its objects are set up: waiting for the chunks, nothing on.
    pub fn start() -> Glow {
        Glow { cells: vec![0; (COLUMNS * ROWS) as usize], heat: vec![0; HEAT_SIZE], ..Glow::default() }
    }
}

/// The falloff table: each point of the square 256 * (64 - its distance from the centre) / 64, at most 255 and 0 from 64
/// out.
fn make_falloff(g: &mut Glow) {
    if !g.falloff.is_empty() {
        return;
    }
    g.falloff = Vec::with_capacity((FALLOFF_SIDE * FALLOFF_SIDE) as usize);
    for i in -FALLOFF_RADIUS..=FALLOFF_RADIUS {
        let square = i * i;
        for j in -FALLOFF_RADIUS..=FALLOFF_RADIUS {
            let left = FALLOFF_RADIUS - maths::sqrt((square + j * j) as u32) as i32;
            g.falloff.push(if left > 0 { ((left << 8) / FALLOFF_RADIUS).min(255) as u8 } else { 0 });
        }
    }
}

/// A glow of `radius` pixels centred at screen place (`x`, `y`) added to the grid points under it, its falloff scaled by
/// `strength` (4.12; also scales the radius), each point at most 255. The falloff is stepped through 64 / radius a pixel from
/// the disc's edge; a disc reaching past the grid's top or left edge starts that far into it.
fn add_glow(g: &mut Glow, x: i32, y: i32, radius: i32, strength: i32) {
    let x = x.wrapping_add(GRID_WIDTH / 2);
    let y = y.wrapping_add(GRID_HEIGHT / 2);
    if radius == 0 {
        return;
    }
    let radius = radius.wrapping_mul(strength) >> 12;
    let top = y.wrapping_sub(radius);
    if top > GRID_HEIGHT {
        return;
    }
    let (first_row, row_start) = if top < 0 {
        (0, div(top.wrapping_neg().wrapping_mul(64), radius) << 12)
    } else {
        (top / CELL, div((top.wrapping_neg() % CELL) << 6, radius) << 12)
    };
    let bottom = y.wrapping_add(radius);
    if bottom < 0 {
        return;
    }
    let last_row = bottom.min(GRID_HEIGHT) / CELL;
    let left = x.wrapping_sub(radius);
    if left > GRID_WIDTH {
        return;
    }
    let (first_column, column_start) = if left < 0 {
        (0, div(left.wrapping_neg().wrapping_mul(64), radius) << 12)
    } else {
        (left / CELL, div((left / CELL * CELL - left).wrapping_mul(64), radius) << 12)
    };
    let right = x.wrapping_add(radius);
    if right < 0 {
        return;
    }
    let last_column = right.min(GRID_WIDTH) / CELL;
    let step = div((CELL * 64) << 12, radius);
    let mut v = row_start;
    for row in first_row..=last_row {
        let line = (v >> 12).max(0).wrapping_mul(FALLOFF_SIDE);
        v = v.wrapping_add(step);
        let mut u = column_start;
        for column in first_column..=last_column {
            let at = (column + row * COLUMNS) as usize;
            let reach = line.wrapping_add((u >> 12).max(0)) as usize;
            let falloff = g.falloff.get(reach).copied().unwrap_or(0) as i32;
            u = u.wrapping_add(step);
            let added = falloff.wrapping_mul(strength) >> 12;
            if let Some(cell) = g.cells.get_mut(at) {
                *cell = (*cell as i32).wrapping_add(added).min(255) as u8;
            }
        }
    }
}

/// A free source, made on at scale 1.0 (the source list grows as asked).
fn new_source(g: &mut Glow) -> usize {
    let i = g.sources.iter().position(|s| !s.on).unwrap_or_else(|| {
        g.sources.push(Source::default());
        g.sources.len() - 1
    });
    g.sources[i] = Source { on: true, scale: 4096, ..Source::default() };
    i
}

/// Every source of kind `kind` off.
fn free_sources(g: &mut Glow, kind: i32) {
    for source in &mut g.sources {
        if source.on && source.kind == kind {
            source.on = false;
        }
    }
}

fn glow(w: &mut World) -> Glow {
    std::mem::take(&mut st(w).glow)
}

/// The glow's Flauros source each frame: its matrix at the Flauros's place, its size up by 1.0 to its limit. It draws.
fn update_flauros_glow(w: &mut World, g: &mut Glow, i: usize) -> bool {
    let at = st(w).flauros_at;
    let place = at.map(|c| c >> 4);
    let turned = maths::rotate(&w.view.world_to_view.rotation, place);
    let back = w.view.world_to_screen_move();
    g.sources[i].matrix = Transform { rotation: w.view.world_to_view.rotation, translation: std::array::from_fn(|k| turned[k].wrapping_add(back[k])) };
    g.sources[i].size = g.sources[i].size.wrapping_add(4096).min(g.sources[i].full_size);
    true
}

/// Starts the Flauros's glow at its model's place.
pub(super) fn start_flauros_glow(w: &mut World) {
    let mut g = glow(w);
    let i = new_source(&mut g);
    g.sources[i].size = q12(4.0);
    g.sources[i].full_size = FLAUROS_GLOW_START.0;
    g.sources[i].strength = FLAUROS_GLOW_START.1;
    g.sources[i].kind = FLAUROS;
    st(w).glow = g;
}

/// Ends the Flauros's glow.
pub(super) fn stop_flauros_glow(w: &mut World) {
    let mut g = glow(w);
    free_sources(&mut g, FLAUROS);
    st(w).glow = g;
}

/// A bone glow's matrix: bone 1 of the big Flauros (the camera at the origin, scaled by `scale` (4.12), then turned to the
/// view).
fn bone_view_matrix(w: &mut World, scale: i32) -> Transform {
    let Some(mut world) = w.chars.models.kind_mut(FLAUROS_KIND).map(|m| m.bones.world(1)) else { return Transform::default() };
    for row in &mut world.rotation {
        for v in row.iter_mut() {
            *v = (*v as i64 * scale as i64 >> 12) as i32;
        }
    }
    w.view.view_of(&world)
}

/// A bone glow each frame: its matrix on bone 1 at its scale, then while opening (until the cutscene passes 350) the scale
/// up by 80 and the strength by 30 to its strongest; then both down (200, 30) to 0. Its size is its base plus its full-scale
/// size times the scale. It draws.
fn update_bone_glow(w: &mut World, g: &mut Glow, i: usize) -> bool {
    let scale = g.sources[i].scale;
    let matrix = bone_view_matrix(w, scale);
    let time = st(w).cutscene_time;
    let s = &mut g.sources[i];
    match s.step {
        0 => {
            s.matrix = matrix;
            s.scale = s.scale.wrapping_add(80);
            s.size = s.base_size.wrapping_add(maths::mul_fixed(s.scale, s.full_size));
            s.strength = s.strength.wrapping_add(30).min(s.strongest);
            if time > q12(350.0) {
                s.step = s.step.wrapping_add(1);
            }
        }
        1 => {
            s.matrix = matrix;
            s.scale = s.scale.wrapping_sub(200).max(0);
            s.size = s.base_size.wrapping_add(maths::mul_fixed(s.scale, s.full_size));
            s.strength = s.strength.wrapping_sub(30).max(0);
        }
        _ => {}
    }
    true
}

/// Starts the six bone glows on the big Flauros: each at its bone's place times 3 from the root (base size 40.0), or the
/// root itself (100.0).
pub(super) fn start_bone_glows(w: &mut World) {
    let mut g = glow(w);
    for start in BONE_GLOW_STARTS {
        let i = new_source(&mut g);
        let bone = start[0];
        let (offset, base) = if bone != 0 {
            let t = w.chars.models.kind(FLAUROS_KIND).and_then(|m| m.bones.list.get(bone as usize)).map_or([0; 3], |b| b.local.translation);
            (t.map(|c| maths::mul_fixed(c, q12(3.0)) as i16 as i32), q12(40.0))
        } else {
            ([0; 3], q12(100.0))
        };
        let s = &mut g.sources[i];
        s.offset = offset;
        s.base_size = base;
        s.full_size = start[1];
        s.size = s.full_size;
        s.strength = start[2];
        s.strongest = start[3];
        s.kind = BONE_GLOWS;
        s.scale = 0;
        s.step = 0;
    }
    st(w).glow = g;
}

/// Ends the bone glows; the glow drawn along the beam next.
pub(super) fn stop_bone_glows(w: &mut World) {
    let mut g = glow(w);
    free_sources(&mut g, BONE_GLOWS);
    g.stage = g.stage.wrapping_add(1);
    st(w).glow = g;
}

/// The beam each frame: its light 30 further, 50 glows of random size and strength dropped at random behind the light's
/// front. It draws no glow of its own.
fn update_beam(w: &mut World, g: &mut Glow, i: usize) -> bool {
    g.sources[i].size = g.sources[i].size.wrapping_add(30);
    let size = g.sources[i].size;
    for _ in 0..50 {
        let x = w.random.next_15_bits() % GRID_WIDTH / 4 + size.wrapping_sub(GRID_WIDTH);
        let y = w.random.next_15_bits() % GRID_HEIGHT / 2 - 56;
        let radius = w.random.next_15_bits() % 64 + 10;
        let strength = w.random.next_15_bits() % 0x800;
        add_glow(g, x, y, radius, strength);
    }
    false
}

/// Starts the beam from the Flauros to its target.
pub(super) fn start_beam(w: &mut World) {
    let mut g = glow(w);
    let i = new_source(&mut g);
    g.sources[i].size = 0;
    g.sources[i].kind = BEAM;
    st(w).glow = g;
}

/// Ends the beam; the glow over.
pub(super) fn stop_beam(w: &mut World) {
    let mut g = glow(w);
    free_sources(&mut g, BEAM);
    g.stage = g.stage.wrapping_add(1);
    st(w).glow = g;
}

/// The flash each frame: once the cutscene passes 118, its sound and a rumble, radius 10 growing by 3.0; then a glow on the
/// plane's point (-108, -20) at that radius, growing 1.5 faster each frame. It draws no glow of its own.
fn update_flash(w: &mut World, s: &mut Services<'_>, g: &mut Glow, i: usize) -> bool {
    match g.sources[i].step {
        0 => {
            if st(w).cutscene_time > q12(118.0) {
                requests::play_at(w, s, FLASH_SOUND, [0; 3], FULL_LOUDNESS, EVERYWHERE);
                crate::input::start_pattern(w, FLASH_RUMBLE);
                g.flash_radius = 10;
                g.flash_growth = q12(3.0);
                g.sources[i].step += 1;
            }
        }
        1 => {
            add_glow(g, -108, -20, g.flash_radius, 4096);
            g.flash_radius = g.flash_radius.wrapping_add(g.flash_growth >> 12);
            g.flash_growth = g.flash_growth.wrapping_add(q12(1.5));
        }
        _ => {}
    }
    false
}

/// Starts the flash; the glow drawn on its plane.
pub(super) fn start_flash(w: &mut World) {
    let mut g = glow(w);
    let i = new_source(&mut g);
    make_falloff(&mut g);
    g.sources[i].size = q12(4.0);
    g.sources[i].strength = q12(0.4);
    g.sources[i].step = 0;
    g.sources[i].kind = FLASH;
    g.stage = g.stage.wrapping_add(1);
    st(w).glow = g;
}

/// Ends the flash; the glow drawn over the screen next.
pub(super) fn stop_flash(w: &mut World) {
    let mut g = glow(w);
    free_sources(&mut g, FLASH);
    make_falloff(&mut g);
    g.stage = g.stage.wrapping_add(1);
    st(w).glow = g;
}

/// Skipping the cutscene: the glow skipped.
pub(super) fn skip(w: &mut World) {
    st(w).glow.stage = SKIPPED;
}

/// This frame's grid: every point dark, then each source that draws adds its glow where its offset lands on the screen, the
/// nearer the bigger.
fn gather_glows(w: &mut World, s: &mut Services<'_>, g: &mut Glow) {
    g.cells.iter_mut().for_each(|c| *c = 0);
    for i in 0..g.sources.len() {
        if !g.sources[i].on {
            continue;
        }
        let draw = match g.sources[i].kind {
            FLAUROS => update_flauros_glow(w, g, i),
            BONE_GLOWS => update_bone_glow(w, g, i),
            BEAM => update_beam(w, g, i),
            FLASH => update_flash(w, s, g, i),
            _ => true,
        };
        if draw {
            let source = g.sources[i];
            let seen = w.view.see_view(source.matrix.apply(source.offset));
            let depth = (maths::depth(seen.view[2]) >> 2) as i16 as i32;
            let nearness = 4096 - depth * 4;
            let radius = maths::mul_fixed(source.size >> 8, nearness) >> 4;
            add_glow(g, seen.x as i16 as i32, seen.y as i16 as i32, radius, source.strength);
        }
    }
}

/// Lets every lit grid point flicker: 2 darker, then 0-3 brighter at random.
fn flicker(w: &mut World, g: &mut Glow) {
    for cell in &mut g.cells {
        if *cell != 0 {
            let random = w.random.next_15_bits();
            *cell = (*cell as i32 - 2 + ((random & 0x30) >> 4)).clamp(0, 255) as u8;
        }
    }
}

/// The glow each frame: once the map's chunks are in, the falloff made; while on the flash's plane, the screen or the beam,
/// the grid built from the sources, flickered and handed over.
pub(super) fn update_glow(w: &mut World, s: &mut Services<'_>) {
    let mut g = glow(w);
    if g.stage == WAITING {
        if w.files.length() != 0 {
            st(w).glow = g;
            return;
        }
        g.stage = g.stage.wrapping_add(1);
        make_falloff(&mut g);
    }
    if !matches!(g.stage, ON_FLASH_PLANE | ON_SCREEN | ALONG_BEAM) {
        st(w).glow = g;
        return;
    }
    gather_glows(w, s, &mut g);
    flicker(w, &mut g);
    if g.stage == ON_SCREEN {
        draw_on_screen(w, s, &g);
    }
    st(w).glow = g;
}

/// A table of colours from the player's file: the entry `i`'s red, green and blue.
fn colour_of(table: &[i32], i: u8) -> [u8; 3] {
    let word = table.get(i as usize).copied().unwrap_or(0);
    [word as u8, (word >> 8) as u8, (word >> 16) as u8]
}

/// The two colour tables from the player's file.
fn colours<'a>(data: &'a crate::GameData, map: &str, name: &str) -> Option<&'a [i32]> {
    Some(data.maps.map(map)?.kind_tables("flauros")?.numbers(name))
}

/// A quad of the glow over the screen (the screen's glow, the heat map): added behind the overlays, HDR's light of the
/// Flauros' kind (Version 1's light.rs, kind 11: the untextured added shapes of the park).
fn lay_glow(canvas: &mut engine::draw2d::Canvas, corners: Corners, rgb: [Rgb; 4]) {
    canvas.add_light(Draw { layer: BEHIND_THE_OVERLAYS, blend: Blend::Add, dither: true, kind: DrawKind(0), shape: Shape2d::Shaded { corners, rgb } }, LIGHT);
}

/// The screen's glow: a quad between each point and its neighbours left and above, added, where any corner has colour.
fn draw_on_screen(w: &World, s: &mut Services<'_>, g: &Glow) {
    let Some(table) = colours(&w.data, NAME, COLOURS) else { return };
    let colour = |i: i32| colour_of(table, g.cells[i as usize]);
    let rgb = |c: [u8; 3]| Rgb { r: c[0], g: c[1], b: c[2] };
    for row in 1..ROWS {
        let mut above = colour(COLUMNS * (row - 1));
        let mut here = colour(COLUMNS * row);
        for column in 1..COLUMNS {
            let (above_left, left) = (above, here);
            above = colour(column + COLUMNS * (row - 1));
            here = colour(column + COLUMNS * row);
            let colours = [above_left, above, left, here];
            if colours.iter().all(|c| *c == [0; 3]) {
                continue;
            }
            let (x, y) = (CELL * column - 178, CELL * (row - 1) - 112);
            let at = |x: i32, y: i32| crate::fade::at(s.canvas, x, y);
            let corners = Corners::Four([at(x, y), at(x + CELL, y), at(x, y + CELL), at(x + CELL, y + CELL)]);
            lay_glow(s.canvas, corners, colours.map(rgb));
        }
    }
}

// ---- The hand-over (the world's quads) --------------------------------------------------------------------------------

/// Where the game lays the grids' rows from the tenth on: its table's entry 300 (metres of view depth; Version 1's
/// maps/map6_s04.rs:760, :887); the rows before it in its entry 0, in front of everything.
const FAR_ROWS_AT: f32 = 300.0 / 32.0;

/// A shaded quad in the world, each corner's colour the game's bytes as they are (an untextured shape's colour is its
/// pixel's: Version 1's maps/map6_s04.rs:749-788, 877-915; the renderer's untextured texel is 128, as is): in front of
/// everything (`over_all`), else at the far rows' place of the game's order.
/// The added quads (the beam's) are HDR's light of the Flauros' kind, HDR's alone (Version 1's light.rs: the park's
/// untextured added quads in play are the Flauros' grids and beams); the flash's subtracted plane is no light.
fn quad(scene: &mut scene::Frame, number: u64, corners: [[f32; 3]; 4], colours: [[u8; 3]; 4], blend: engine::scene::Blend, over_all: bool) {
    let item = Item {
        id: Id::of(FLAUROS_GLOW, number),
        shape: Shape::Shaded { corners, places: [[0.0; 2]; 4], colours },
        picture: PictureName::new(""),
        colour: tint_from_bytes([128; 3]),
        blend,
        dither: true,
        mark: None,
        bands: None,
        lit: false,
        nearer: if over_all { 1e6 } else { 0.0 },
        ordered_at: (!over_all).then_some(FAR_ROWS_AT),
        ordered_nearer: None,
        layer: 0,
        cut: true,
        flame: false,
        light: None,
    };
    if blend == engine::scene::Blend::Add {
        scene.hand_light(item, LIGHT);
    } else {
        scene.hand_item(item);
    }
}

/// HDR's kind of light of the Flauros' grids and beam.
pub(super) const LIGHT: &str = "flauros";

/// `world_point` (256ths) as metres.
fn metres(p: Vector) -> [f32; 3] {
    p.map(metres_from_256ths)
}

/// What the glow looks like this step, handed over.
pub(super) fn hand_over(w: &World, scene: &mut scene::Frame) {
    let MapState::Map6S04(state) = &w.maps else { return };
    let g = &state.glow;
    if g.cells.is_empty() {
        return;
    }
    let Some(table) = colours(&w.data, NAME, COLOURS) else { return };
    let colour = |i: i32, ring: bool| {
        let brightness = g.cells[i as usize] as i32;
        let brightness = if ring && brightness > 100 { 200 - brightness } else { brightness };
        colour_of(table, brightness.max(0) as u8)
    };
    match g.stage {
        ON_FLASH_PLANE => {
            let rotation = maths::rotation(&w.data, FLASH_ANGLES, Order::ZxyInverse);
            let world = |x: i32, y: i32| -> [f32; 3] {
                let turned = maths::rotate(&rotation, [x, y, 0]);
                metres(std::array::from_fn(|k| FLASH_PLACE[k].wrapping_add(turned[k])))
            };
            for row in 1..ROWS {
                for column in 1..COLUMNS {
                    let colours = [
                        colour(column - 1 + COLUMNS * (row - 1), true),
                        colour(column + COLUMNS * (row - 1), true),
                        colour(column - 1 + COLUMNS * row, true),
                        colour(column + COLUMNS * row, true),
                    ];
                    if colours.iter().all(|c| *c == [0; 3]) {
                        continue;
                    }
                    let (x0, x1) = (column * FLASH_CELL - FLASH_CELL * 14, (column + 1) * FLASH_CELL - FLASH_CELL * 14);
                    let (y0, y1) = (row * FLASH_CELL - FLASH_CELL * 19 / 2, (row + 1) * FLASH_CELL - FLASH_CELL * 19 / 2);
                    let corners = [world(x0, y0), world(x1, y0), world(x0, y1), world(x1, y1)];
                    quad(scene, (row * COLUMNS + column) as u64, corners, colours, engine::scene::Blend::Subtract, row < 10);
                }
            }
        }
        ALONG_BEAM => {
            let m = beam_rotation(w, state.flauros_at, state.beam_target);
            let from = state.flauros_at.map(|c| c >> 4);
            let world = |x: i32, z: i32| -> [f32; 3] {
                let turned = maths::rotate(&m, [x, 0, z]);
                metres(std::array::from_fn(|k| from[k].wrapping_add(turned[k])))
            };
            for row in 1..ROWS {
                let (x0, x1) = (BEAM_ACROSS * row - BEAM_ACROSS * 19 / 2, BEAM_ACROSS * (row + 1) - BEAM_ACROSS * 19 / 2);
                for column in 1..COLUMNS {
                    let colours = [
                        colour(column - 1 + COLUMNS * (row - 1), false),
                        colour(column + COLUMNS * (row - 1), false),
                        colour(column - 1 + COLUMNS * row, false),
                        colour(column + COLUMNS * row, false),
                    ];
                    if colours.iter().all(|c| *c == [0; 3]) {
                        continue;
                    }
                    let (z0, z1) = (BEAM_ALONG * column - BEAM_ALONG * 7, BEAM_ALONG * (column + 1) - BEAM_ALONG * 7);
                    let corners = [world(x0, z0), world(x0, z1), world(x1, z0), world(x1, z1)];
                    quad(scene, (row * COLUMNS + column) as u64, corners, colours, engine::scene::Blend::Add, row <= 9);
                }
            }
        }
        _ => {}
    }
}

/// The beam's turn: turned about y toward `to` on the ground, tilted about x up or down to it (straight ahead when the
/// distance is 0), rolled 75 degrees.
fn beam_rotation(w: &World, from: Vector, to: Vector) -> Matrix {
    let [dx, dy, dz]: Vector = std::array::from_fn(|k| to[k].wrapping_sub(from[k]));
    let (xx, zz, yy) = (dx.wrapping_mul(dx) >> 12, dz.wrapping_mul(dz) >> 12, dy.wrapping_mul(dy) >> 12);
    let ground = maths::sqrt12(xx.wrapping_add(zz) as u32) as i32;
    let (sin_turn, cos_turn) = if ground != 0 { (div(dx << 12, ground), div(dz << 12, ground)) } else { (0, 4096) };
    let length = maths::sqrt12(yy.wrapping_add(xx).wrapping_add(zz) as u32) as i32;
    let (sin_tilt, cos_tilt) = if length != 0 { (div((dy << 12).wrapping_neg(), length), div(ground << 12, length)) } else { (0, 4096) };
    let turn = [[cos_turn, 0, sin_turn], [0, 4096, 0], [sin_turn.wrapping_neg(), 0, cos_turn]];
    let tilt = [[4096, 0, 0], [0, cos_tilt, sin_tilt.wrapping_neg()], [0, sin_tilt, cos_tilt]];
    let aimed = maths::mul(&turn, &tilt);
    let roll = maths::rotation(&w.data, [0, 0, deg(75.0) as i32], Order::Xyz);
    maths::mul(&aimed, &roll)
}

// ---- The gathering light ------------------------------------------------------------------------------------------------

/// A free mote, made on.
fn new_mote(g: &mut Glow) -> usize {
    let i = g.motes.iter().position(|m| !m.on).unwrap_or_else(|| {
        g.motes.push(Mote::default());
        g.motes.len() - 1
    });
    g.motes[i] = Mote { on: true, ..Mote::default() };
    i
}

/// Sends a mote from `from` to `to` at `speed` (4.12 a second), as long as the way takes; fully bright, its brightness
/// changing by `fade` * 256 a second.
fn spawn_mote(g: &mut Glow, from: Vector, to: Vector, speed: i32, fade: i32) {
    let i = new_mote(g);
    let m = &mut g.motes[i];
    m.place = from;
    let way: Vector = std::array::from_fn(|k| to[k].wrapping_sub(from[k]));
    let (direction, _) = maths::normalize(way);
    m.velocity = direction.map(|d| maths::mul_fixed(d, speed));
    let squares = maths::mul_fixed(way[0], way[0]).wrapping_add(maths::mul_fixed(way[1], way[1])).wrapping_add(maths::mul_fixed(way[2], way[2]));
    m.time = div((maths::sqrt12(squares as u32) as i32) << 12, speed);
    m.brightness = q12(255.0);
    m.fade = fade << 8;
    m.step = 0;
}

/// The heat map's cell under screen place (`x`, `y`) (from the middle) set to `brightness` (4.12), rounded to the nearest
/// cell; nothing off the map or on its top row or left column.
fn light_cell(g: &mut Glow, x: i32, y: i32, brightness: i32) {
    let row = y.wrapping_add(96) as i16;
    let column = x.wrapping_add(160) as i16;
    let nearest = |v: i16| v.wrapping_add(if v > 0 { 4 } else { -4 }) / HEAT_CELL as i16;
    let (column, row) = (nearest(column) as i32, nearest(row) as i32);
    if column > 0 && column < HEAT_COLUMNS && row > 0 && row < HEAT_ROWS {
        g.heat[(HEAT_COLUMNS * (row + 1) + column) as usize] = (brightness >> 12) as u8;
    }
}

/// Every mote on each frame: its update, its heat cell lit where it is on the screen, then moved by its velocity, its
/// brightness changed (0-255) and its time run down.
fn update_motes(w: &mut World, g: &mut Glow, matrix: &Transform) {
    let dt = w.clock.delta_time;
    for i in 0..g.motes.len() {
        if !g.motes[i].on {
            continue;
        }
        let m = &mut g.motes[i];
        match m.step {
            0 => {
                if m.time < 0 {
                    m.time = 0;
                    m.velocity = [0; 3];
                    m.step += 1;
                }
            }
            1 => {
                if m.time < 0 {
                    m.on = false;
                }
            }
            _ => {}
        }
        let place = g.motes[i].place.map(|c| c >> 4);
        let seen = w.view.see_view(matrix.apply(place));
        let brightness = g.motes[i].brightness;
        light_cell(g, seen.x, seen.y, brightness);
        let m = &mut g.motes[i];
        m.place = std::array::from_fn(|k| m.place[k].wrapping_add(maths::mul_fixed(m.velocity[k], dt)));
        m.brightness = m.brightness.wrapping_add(maths::mul_fixed(m.fade, dt)).clamp(0, q12(255.0));
        m.time = m.time.wrapping_sub(dt);
    }
}

/// Blurs the heat map in place, row by row: each cell the mean of its four neighbours less 1 (at least 0). At the first column
/// only the right and lower neighbours count, at the last only the lower one (the original's sum starts again there).
fn blur_heat_map(g: &mut Glow) {
    for row in 0..HEAT_COUNT_ROW {
        let line = (HEAT_COLUMNS * (row + 1)) as usize;
        for column in 0..HEAT_COLUMNS as usize {
            let mut sum = g.heat[line + column - HEAT_COLUMNS as usize] as i32;
            sum = if column == 0 { 0 } else { sum + g.heat[line + column - 1] as i32 };
            sum = if column == HEAT_COLUMNS as usize - 1 { 0 } else { sum + g.heat[line + column + 1] as i32 };
            sum += g.heat[line + column + HEAT_COLUMNS as usize] as i32;
            let heat = (sum >> 2) - 1;
            g.heat[line + column] = if heat <= 0 { 0 } else { heat as u8 };
        }
    }
}

/// The heat map drawn added over the screen: a quad between each cell and its neighbours left and above unless all four are
/// black, split along alternate diagonals.
fn draw_heat_map(w: &World, s: &mut Services<'_>, g: &Glow) {
    let Some(table) = colours(&w.data, NAME, HEAT_COLOURS) else { return };
    let colour = |column: i32, row: i32| colour_of(table, g.heat[(HEAT_COLUMNS * (row + 1) + column) as usize]);
    let rgb = |c: [u8; 3]| Rgb { r: c[0], g: c[1], b: c[2] };
    for row in 1..HEAT_ROWS {
        let mut above = colour(0, row - 1);
        let mut here = colour(0, row);
        for column in 1..HEAT_COLUMNS {
            let (above_left, left) = (above, here);
            above = colour(column, row - 1);
            here = colour(column, row);
            if [above_left, above, left, here].iter().all(|c| *c == [0; 3]) {
                continue;
            }
            let (x, y) = (HEAT_CELL * column - 160, HEAT_CELL * row - 96);
            let (x1, y1) = (x + HEAT_CELL, y + HEAT_CELL);
            let at = |x: i32, y: i32| crate::fade::at(s.canvas, x, y);
            let (corners, colours) = if (column + row) & 1 != 0 {
                ([at(x, y), at(x1, y), at(x, y1), at(x1, y1)], [above_left, above, left, here])
            } else {
                ([at(x1, y), at(x, y), at(x1, y1), at(x, y1)], [above, above_left, here, left])
            };
            lay_glow(s.canvas, Corners::Four(corners), colours.map(rgb));
        }
    }
}

/// `rate` times `time` (4.12) as a whole count: its fraction rounded up at random by its size.
#[cfg_attr(feature = "compare", track_caller)]
fn random_round(w: &mut World, rate: i32, time: i32) -> i32 {
    let amount = maths::mul_fixed(rate, time);
    let whole = amount / 4096;
    if w.random.next_15_bits() / 8 < amount % 4096 { whole + 1 } else { whole }
}

/// Sends a mote from a random point `radius` from the gathering point to it at `speed`.
fn spawn_gathering_mote(w: &mut World, g: &mut Glow, radius: i32, speed: i32) {
    let up = w.random.next_15_bits();
    let (sin_up, cos_up) = (maths::sin(&w.data, up), maths::cos(&w.data, up));
    let around = w.random.next_15_bits();
    let x = maths::mul_fixed(cos_up, maths::sin(&w.data, around));
    let z = maths::mul_fixed(cos_up, maths::cos(&w.data, around));
    let start = [maths::mul_fixed(x, radius), maths::mul_fixed(sin_up, radius), maths::mul_fixed(z, radius)];
    spawn_mote(g, start, [0; 3], speed, 0);
}

/// The gathering light each frame, from the cutscene at `timer`: once past 100, the motes and heat map cleared at the
/// gathering point with its sound; then ever more motes a second (30 more each second) fly in from 3.0 away at 4.0 a second.
/// The motes moved and their heat map blurred and drawn.
pub(super) fn update_gathering(w: &mut World, s: &mut Services<'_>, timer: i32) {
    let mut g = glow(w);
    match g.gathering {
        0 => {
            if timer <= q12(100.0) {
                st(w).glow = g;
                return;
            }
            g.gathering += 1;
            g.heat.iter_mut().for_each(|c| *c = 0);
            g.motes.clear();
            g.centre = GATHERING_POINT.map(|c| c >> 4);
            g.mote_rate = 0;
            requests::play_at(w, s, GATHERING_SOUND, [0; 3], FULL_LOUDNESS, EVERYWHERE);
        }
        1 => {
            let dt = w.clock.delta_time;
            g.mote_rate = g.mote_rate.wrapping_add(maths::mul_fixed(dt, q12(30.0)));
            for _ in 0..random_round(w, g.mote_rate, dt) {
                spawn_gathering_mote(w, &mut g, q12(3.0), q12(4.0));
            }
        }
        _ => {}
    }
    let turned = maths::rotate(&w.view.world_to_view.rotation, g.centre);
    let back = w.view.world_to_screen_move();
    let matrix = Transform { rotation: w.view.world_to_view.rotation, translation: std::array::from_fn(|k| turned[k].wrapping_add(back[k])) };
    update_motes(w, &mut g, &matrix);
    blur_heat_map(&mut g);
    draw_heat_map(w, s, &g);
    st(w).glow = g;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chars::testing::{data, world};

    fn park() -> World {
        let mut w = world(data());
        w.map.name = NAME.into();
        st(&mut w).glow = Glow { stage: 1, ..Glow::start() };
        w
    }

    /// The beam's added quads are HDR's light of the Flauros' kind, HDR's alone; the flash's subtracted plane is none.
    #[test]
    fn the_beams_quads_are_hdrs_light() {
        let mut scene = scene::Frame::default();
        quad(&mut scene, 0, [[0.0; 3]; 4], [[9; 3]; 4], engine::scene::Blend::Subtract, false);
        quad(&mut scene, 1, [[0.0; 3]; 4], [[9; 3]; 4], engine::scene::Blend::Add, false);
        assert_eq!(scene.lights_alone, [(1, "flauros")]);
        assert!(scene.items.iter().all(|i| i.light.is_none()) && engine::hdr::KINDS.contains(&LIGHT));
    }

    /// The glow over the screen (the screen's glow, the heat map) is HDR's light of the Flauros' kind.
    #[test]
    fn the_glow_over_the_screen_is_hdrs_light() {
        let mut canvas = engine::draw2d::Canvas::new(crate::FIRST_SCREEN);
        lay_glow(&mut canvas, Corners::Four([Default::default(); 4]), [Rgb::default(); 4]);
        assert_eq!(canvas.lights(), [(0, "flauros")]);
        assert_eq!(canvas.draws()[0].blend, Blend::Add);
    }

    /// The falloff: full at the centre, none from 64 pixels out, a glow lighting the cells it covers (at most 255).
    #[test]
    fn a_glow_lights_the_cells_it_covers() {
        let mut g = Glow::start();
        make_falloff(&mut g);
        assert_eq!(g.falloff[(64 + 64 * FALLOFF_SIDE) as usize], 255);
        assert_eq!(g.falloff[0], 0);
        add_glow(&mut g, 0, 0, 100, 4096);
        let middle = (COLUMNS / 2 + ROWS / 2 * COLUMNS) as usize;
        assert!(g.cells[middle] > 200);
        assert_eq!(g.cells[0], 0);
        for _ in 0..4 {
            add_glow(&mut g, 0, 0, 100, 4096);
        }
        assert_eq!(g.cells[middle], 255);
        add_glow(&mut g, 2000, 2000, 100, 4096);
    }

    /// The glow's stages through the scene: on the flash's plane, over the screen, along the beam, over.
    #[test]
    fn the_stages_of_the_scene() {
        let mut w = park();
        start_flash(&mut w);
        assert_eq!(st(&mut w).glow.stage, ON_FLASH_PLANE);
        stop_flash(&mut w);
        assert_eq!(st(&mut w).glow.stage, ON_SCREEN);
        start_bone_glows(&mut w);
        assert_eq!(st(&mut w).glow.sources.iter().filter(|s| s.on && s.kind == BONE_GLOWS).count(), 6);
        stop_bone_glows(&mut w);
        assert_eq!(st(&mut w).glow.stage, ALONG_BEAM);
        start_beam(&mut w);
        stop_beam(&mut w);
        assert!(st(&mut w).glow.sources.iter().all(|s| !s.on));
    }

    /// The heat map's blur: a lit cell spreads to its neighbours and dies down.
    #[test]
    fn the_heat_map_blurs() {
        let mut g = Glow::start();
        let at = (HEAT_COLUMNS * 13 + 20) as usize;
        g.heat[at] = 200;
        blur_heat_map(&mut g);
        assert_eq!(g.heat[at], 23);
        assert_eq!(g.heat[at + 1], 7);
    }
}
