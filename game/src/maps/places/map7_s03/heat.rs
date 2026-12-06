// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The two glowing grids of the scene before the last fight (map7_s03): the blast Dahlia throws at Cybil (20 embers thrown
//! out from between the two) and the vial's burst at the bin (100 pieces flying out from where it breaks).
//!
//! Each is the game's heat map: a grid of heat bytes over the screen around the effect's centre (the blast's 41 by 61 cells
//! of 4 pixels, the burst's 49 by 49 of 2). Its points, seen from the camera, heat the cell they fall in; the heat spreads and
//! cools each update (the blast's cells also go out by chance, one in 4096); each cell is coloured by its heat. The grid is
//! handed over as the game draws it: a colour quad for each cell and its neighbours left and above, added, at the centre's
//! depth, split along alternate diagonals.
//!
//! Facts: Version 1's maps/map7_s03.rs ("The glowing grids: the blast, the vial's burst"), the two colour tables of the
//! place's file (256 words each, at its bytes 0x21A98 and 0x21E98): each an even ramp, written here as the ramp (checked
//! word for word against the file).
//!
//! Who decided what: every number and the order of the random draws, the game's. The console's, removed: the file buffer
//! the two shared, the packets.

use engine::scene::{self, Blend, Id};

use crate::effects::map_fx::untextured;
use crate::maths::{self, Order, Transform, Vector};
use crate::World;

const fn q12(x: f32) -> i32 {
    (x * 4096.0) as i32
}

/// The grids' kinds of id in the scene.
const BLAST_ID: u16 = 0x150;
const BURST_ID: u16 = 0x151;

/// A grid's shape: its cells across and down, a cell's pixels, where its corner lies from the centre on the screen, its
/// colour (red, green, blue) by heat.
struct Shape {
    columns: i32,
    rows: i32,
    cell: i32,
    corner: [i32; 2],
    colour: fn(u8) -> [u8; 3],
    id: u16,
}

const BLAST: Shape = Shape { columns: 41, rows: 61, cell: 4, corner: [82, 122], colour: blast_colour, id: BLAST_ID };
const BURST: Shape = Shape { columns: 49, rows: 49, cell: 2, corner: [49, 49], colour: burst_colour, id: BURST_ID };

/// The blast's colour by heat: red the heat, green and blue up to 209.
fn blast_colour(heat: u8) -> [u8; 3] {
    let pale = (heat as u32 * 209 / 255) as u8;
    [heat, pale, pale]
}

/// The burst's colour by heat: red up to 130.
fn burst_colour(heat: u8) -> [u8; 3] {
    [(heat as u32 * 130 / 255) as u8, 0, 0]
}

/// A grid from frame to frame: its heat (a padding row above and below), its centre (256ths of a metre), its turn about y,
/// where the centre is on the screen, and the step it was last drawn in.
#[derive(Clone, Debug, Default)]
struct Grid {
    heat: Vec<u8>,
    centre: Vector,
    turn: i32,
    screen: [i32; 2],
    shown: Option<u32>,
}

/// An ember of the blast or a piece of the burst: its place (in the effect's turned space), its move each update, its heat
/// and, the blast's only, its wait before it moves.
#[derive(Clone, Copy, Debug, Default)]
struct Ember {
    place: Vector,
    velocity: [i16; 3],
    heat: i32,
    wait: i32,
}

/// The blast: its grid, its wait before it shows, its embers. The last room's (Dahlia's at Cybil) is `Heat`'s; the owner's
/// air blast at Alessa's throw in the park (map6_s04 scenes.rs) keeps one of its own.
#[derive(Clone, Debug, Default)]
pub struct Blast {
    grid: Grid,
    delay: i32,
    embers: Vec<Ember>,
}

/// The two effects.
#[derive(Clone, Debug, Default)]
pub struct Heat {
    blast: Blast,
    burst: Grid,
    pieces: Vec<Ember>,
}

fn heat(w: &mut World) -> &mut Heat {
    &mut w.effects.ending.scene.before.heat
}

impl Grid {
    /// No heat.
    fn clear(&mut self, shape: &Shape) {
        self.heat = vec![0; (shape.columns * (shape.rows + 2)) as usize];
    }

    fn cell(&self, shape: &Shape, column: i32, row: i32) -> u8 {
        self.heat.get(((row + 1) * shape.columns + column) as usize).copied().unwrap_or(0)
    }

    /// Sets the heat of the cell under the point (`x`, `y`) from the grid's corner (each as 16 bits, half a cell away from
    /// 0, over the cell), unless that is outside the grid, its first row or its first column.
    fn heat_at(&mut self, shape: &Shape, x: i32, y: i32, heat: u8) {
        let cell_of = |v: i32| -> i32 {
            let v = v as i16;
            let half = (shape.cell / 2) as i16;
            let v = v.wrapping_add(if v > 0 { half } else { -half });
            (v / shape.cell as i16) as i32
        };
        let (column, row) = (cell_of(x), cell_of(y));
        if column > 0 && column < shape.columns && row > 0 && row < shape.rows {
            if let Some(cell) = self.heat.get_mut(((row + 1) * shape.columns + column) as usize) {
                *cell = heat;
            }
        }
    }

    /// The heat spreads and cools, row by row in place: each cell a quarter of the four around it, less 1, at least 0 (the
    /// game's order of resets: on the first column the cell above is dropped too, on the last column all but the cell
    /// below). With `flicker`, each cell then goes out by chance 1 in 4096.
    fn spread(&mut self, shape: &Shape, mut flicker: Option<&mut maths::Random>) {
        let c = shape.columns as usize;
        if self.heat.len() < c * (shape.rows as usize + 2) {
            return;
        }
        for i in 0..shape.rows as usize {
            let line = c * (i + 1);
            for j in 0..c {
                let mut sum = self.heat[line + j - c] as i32;
                if j == 0 {
                    sum = 0;
                } else {
                    sum += self.heat[line + j - 1] as i32;
                }
                if j == c - 1 {
                    sum = 0;
                } else {
                    sum += self.heat[line + j + 1] as i32;
                }
                sum += self.heat[line + j + c] as i32;
                let value = (sum >> 2) - 1;
                self.heat[line + j] = if value <= 0 { 0 } else { value as u8 };
                if let Some(random) = flicker.as_deref_mut() {
                    if random.next_15_bits() as u32 % 4096 == 0 {
                        self.heat[line + j] = 0;
                    }
                }
            }
        }
    }
}

/// The view of the effect's own space: the world's view moved to the grid's centre, then turned by its turn about y.
fn turned_view(w: &World, grid: &Grid) -> Transform {
    let rotation = w.view.world_to_view.rotation;
    let turn = maths::rotation(&w.data, [0, grid.turn as i16 as i32, 0], Order::ZxyInverse);
    let first = maths::rotate(&rotation, grid.centre);
    let back = w.view.world_to_screen_move();
    Transform {
        rotation: maths::compose(&Transform { rotation, translation: [0; 3] }, &Transform { rotation: turn, translation: [0; 3] }).rotation,
        translation: std::array::from_fn(|i| first[i].wrapping_add(back[i])),
    }
}

/// The grid's place on the screen; then each ember or piece that moves heats the cell it is over and moves, and `after`
/// changes it for the next update. A blast's ember whose wait is not over counts it down instead.
fn move_points(w: &World, shape: &Shape, grid: &mut Grid, points: &mut [Ember], blast: bool, after: impl Fn(&mut Ember)) {
    let dt = w.clock.delta_time;
    let at = turned_view(w, grid);
    let centre = w.view.see_view(at.translation);
    grid.screen = [centre.x, centre.y];
    for p in points.iter_mut() {
        if blast && p.wait >= 0 {
            p.wait = p.wait.wrapping_sub(dt);
            continue;
        }
        let local = [(p.place[0] >> 8) as i16 as i32, (p.place[1] >> 8) as i16 as i32, (p.place[2] >> 8) as i16 as i32];
        let seen = w.view.see_view(at.apply(local));
        let x = seen.x.wrapping_add(shape.corner[0]).wrapping_sub(grid.screen[0]);
        let y = seen.y.wrapping_add(shape.corner[1]).wrapping_sub(grid.screen[1]);
        grid.heat_at(shape, x, y, p.heat as u8);
        for c in 0..3 {
            p.place[c] = p.place[c].wrapping_add(p.velocity[c] as i32);
        }
        after(p);
    }
    grid.shown = Some(w.clock.ticks);
}

// ---- The blast ------------------------------------------------------------------------------------------------------

impl Blast {
    /// Starts the blast a quarter of the way from `from` to `to`, 1 m up, turned toward `to`: no wait, the grid cleared,
    /// its 20 embers at its centre, hot, each thrown out across the effect's own plane at 0.5 to 1.5 times 6 in a random
    /// direction, and back at 1.6. Its random numbers are drawn from `random`.
    pub fn start(&mut self, w: &World, random: &mut maths::Random, from: Vector, to: Vector) {
        let dx = to[0].wrapping_sub(from[0]);
        let dz = to[2].wrapping_sub(from[2]);
        let x = from[0].wrapping_add(dx / 4);
        let z = from[2].wrapping_add(dz / 4);
        let mut embers = Vec::with_capacity(20);
        for _ in 0..20 {
            let angle = random.next_15_bits();
            let (sin, cos) = (maths::sin(&w.data, angle), maths::cos(&w.data, angle));
            let speed = maths::mul_fixed(random.next_15_bits() % q12(1.0) + q12(0.5), q12(6.0));
            let velocity = [maths::mul_fixed(cos, speed) as i16, maths::mul_fixed(sin, speed) as i16, (q12(-1.6) + 1) as i16];
            embers.push(Ember { place: [0; 3], velocity, heat: 0xFF, wait: 0 });
        }
        self.grid.turn = maths::atan2(dx, dz);
        self.grid.centre = [x >> 4, -256, z >> 4];
        self.delay = 0;
        self.grid.clear(&BLAST);
        self.embers = embers;
    }

    /// The blast each update, once its wait is over: its place on the screen, each ember (once its own wait is over)
    /// heating the cell it is over, moving, falling back faster (0.1 an update, at most 1.0) and cooling by 20; the heat
    /// spread, flickering (its draws from `random`); the grid drawn.
    pub fn update(&mut self, w: &World, random: &mut maths::Random) {
        if self.delay > 0 {
            self.delay = self.delay.wrapping_sub(w.clock.delta_time);
            return;
        }
        move_points(w, &BLAST, &mut self.grid, &mut self.embers, true, |ember| {
            ember.velocity[2] = ember.velocity[2].wrapping_sub(0x199).max(-0x1000);
            ember.heat = ember.heat.wrapping_sub(20).max(0);
        });
        self.grid.spread(&BLAST, Some(random));
    }

    /// The grid as this step drew it, handed over (nothing on a step it was not updated).
    pub fn hand_over(&self, w: &World, frame: &mut scene::Frame) {
        hand_over_grid(w, frame, &self.grid, &BLAST);
    }
}

/// The last room's blast started (`Blast::start`), from the game's own random numbers.
pub fn start_blast(w: &mut World, from: Vector, to: Vector) {
    let mut blast = std::mem::take(&mut heat(w).blast);
    let mut random = std::mem::take(&mut w.random);
    blast.start(w, &mut random, from, to);
    w.random = random;
    heat(w).blast = blast;
}

/// The last room's blast each update (`Blast::update`), flickering from the game's own random numbers.
pub fn update_blast(w: &mut World) {
    let mut blast = std::mem::take(&mut heat(w).blast);
    let mut random = std::mem::take(&mut w.random);
    blast.update(w, &mut random);
    w.random = random;
    heat(w).blast = blast;
}

// ---- The vial's burst -----------------------------------------------------------------------------------------------

/// Starts the burst at `at`, unturned: the grid cleared, its 100 pieces at its centre, hot, each flying out at 0.6 in a
/// random direction.
pub fn start_burst(w: &mut World, at: Vector) {
    let mut pieces = Vec::with_capacity(100);
    for _ in 0..100 {
        let angle = w.random.next_15_bits();
        let y = maths::mul_fixed(maths::sin(&w.data, angle), q12(0.6));
        let flat = maths::mul_fixed(maths::cos(&w.data, angle), q12(0.6));
        let angle = w.random.next_15_bits();
        let x = maths::mul_fixed(maths::sin(&w.data, angle), flat);
        let z = maths::mul_fixed(maths::cos(&w.data, angle), flat);
        pieces.push(Ember { place: [0; 3], velocity: [x as i16, y as i16, z as i16], heat: 0xFF, wait: 0 });
    }
    let h = heat(w);
    h.burst.turn = 0;
    h.burst.centre = at.map(|c| c >> 4);
    h.burst.clear(&BURST);
    h.pieces = pieces;
}

/// The burst each update: its place on the screen, each piece heating the cell it is over, moving and cooling by 8; the heat
/// spread; the grid drawn.
pub fn update_burst(w: &mut World) {
    let h = heat(w);
    let (mut grid, mut pieces) = (std::mem::take(&mut h.burst), std::mem::take(&mut h.pieces));
    move_points(w, &BURST, &mut grid, &mut pieces, false, |piece| piece.heat = piece.heat.wrapping_sub(8).max(0));
    grid.spread(&BURST, None);
    let h = heat(w);
    (h.burst, h.pieces) = (grid, pieces);
}

// ---- The hand-over --------------------------------------------------------------------------------------------------

/// The grids drawn this step, handed over.
pub fn hand_over(w: &World, frame: &mut scene::Frame) {
    let h = &w.effects.ending.scene.before.heat;
    h.blast.hand_over(w, frame);
    hand_over_grid(w, frame, &h.burst, &BURST);
}

/// A grid handed over: for each cell past the first row and column a colour quad, its corners coloured by the cells
/// above-left, above, left and its own, none where all four are cold, on the plane at the centre's depth.
fn hand_over_grid(w: &World, frame: &mut scene::Frame, grid: &Grid, shape: &Shape) {
    if grid.shown != Some(w.clock.ticks) || grid.heat.is_empty() {
        return;
    }
    let camera = &w.view.camera_world;
    let to_centre: [i32; 3] = std::array::from_fn(|k| grid.centre[k].wrapping_sub(camera.translation[k]));
    let depth = maths::rotate(&w.view.world_to_view.rotation, to_centre)[2];
    if depth <= 0 {
        return;
    }
    let distance = w.view.distance.max(1) as i64;
    // Where a screen place (from the middle) lies on the plane at the centre's depth (y in the view is the world's height at
    // 3822/4096, `maths::world_to_view`).
    let corner = |x: i32, y: i32| {
        let across = (x as i64 * depth as i64 / distance) as i32;
        let down = (y as i64 * depth as i64 * 4096 / 3822 / distance) as i32;
        let turned = maths::rotate(&camera.rotation, [across, down, depth]);
        scene::place_from_256ths(std::array::from_fn(|k| camera.translation[k].wrapping_add(turned[k])))
    };
    let colour = |column: i32, row: i32| (shape.colour)(grid.cell(shape, column, row));
    let (left_edge, top_edge) = (grid.screen[0] - shape.corner[0], grid.screen[1] - shape.corner[1]);
    for row in 1..shape.rows {
        for column in 1..shape.columns {
            let (above_left, above, left, here) = (colour(column - 1, row - 1), colour(column, row - 1), colour(column - 1, row), colour(column, row));
            if above_left == [0; 3] && above == [0; 3] && left == [0; 3] && here == [0; 3] {
                continue;
            }
            let (x, y) = (left_edge + column * shape.cell, top_edge + row * shape.cell);
            let (x1, y1) = (x + shape.cell, y + shape.cell);
            let (corners, colours) = if (column + row) & 1 != 0 {
                ([corner(x, y), corner(x1, y), corner(x, y1), corner(x1, y1)], [above_left, above, left, here])
            } else {
                ([corner(x1, y), corner(x, y), corner(x1, y1), corner(x, y1)], [above, above_left, here, left])
            };
            let it = untextured(Id::of(shape.id, (row * shape.columns + column) as u64), corners, colours, Blend::Add);
            frame.hand_item(engine::scene::Item { light: Some("boss-halo"), ..it });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ramps at their ends and middles, as the place's file holds them.
    #[test]
    fn the_colours_by_heat() {
        assert_eq!(blast_colour(0), [0, 0, 0]);
        assert_eq!(blast_colour(2), [2, 1, 1]);
        assert_eq!(blast_colour(255), [0xFF, 0xD1, 0xD1]);
        assert_eq!(burst_colour(1), [0, 0, 0]);
        assert_eq!(burst_colour(51), [0x1A, 0, 0]);
        assert_eq!(burst_colour(255), [0x82, 0, 0]);
    }

    /// Heat set under a point spreads to its neighbours and cools.
    #[test]
    fn heat_spreads_and_cools() {
        let mut grid = Grid::default();
        grid.clear(&BURST);
        grid.heat_at(&BURST, 20, 20, 200);
        assert_eq!(grid.cell(&BURST, 10, 10), 200);
        grid.spread(&BURST, None);
        // In place, row by row: the cell above and the one to the left took a quarter of it less 1, then it a quarter of theirs.
        assert_eq!(grid.cell(&BURST, 10, 9), 49);
        assert_eq!(grid.cell(&BURST, 9, 10), 49);
        assert_eq!(grid.cell(&BURST, 10, 10), 23);
        // Outside the grid, its first row and its first column: nothing.
        grid.clear(&BURST);
        grid.heat_at(&BURST, 0, 20, 200);
        grid.heat_at(&BURST, 20, 0, 200);
        grid.heat_at(&BURST, 200, 20, 200);
        assert!(grid.heat.iter().all(|&h| h == 0));
    }
}
