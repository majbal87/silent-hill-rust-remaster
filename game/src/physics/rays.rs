// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! Rays against the map and the characters (translation physics/rays.rs): from a point along an offset, the first
//! edge, post or character cylinder the ray meets.
//!
//! A ray is worked out in 1/256 metre (`Ray`). In each active chunk its path on the ground plane is walked through the
//! chunk's grid, and the edges and posts listed in the cells it crosses are tested, each once; then the characters'
//! cylinders. The nearest hit wins.
//!
//! Two kinds of ray. A line of sight is stopped by the map's walls (edges with no surface on one side, met from that
//! side) and by posts, and meets the characters' collision cylinders. A trace is stopped by the edges and posts of a
//! special ground kind (neither the default nor none) and meets the characters' outer cylinders.

use super::cells::sweep_circle_to_point;
use super::collide::collidable;
use super::*;
use crate::records::chunks::{Collision, Edge, Post};

/// The hit distance while nothing is hit.
const NO_HIT: i16 = i16::MAX;

/// The turns the cell walk makes so the path goes along +x, more along x than z: x negated, z negated, x and z
/// swapped (in that order; `add_cell` undoes them in reverse).
const INVERT_X: u32 = 1;
const INVERT_Z: u32 = 2;
const SWAP_XZ: u32 = 4;

/// The cell walk stops once it has listed this many cells (the game's own stop).
const MAX_CELLS: usize = 20;

/// The ground height a miss reports: 1.875 metres.
const MISS_GROUND_HEIGHT: i32 = 7680;

/// One: a whole cell, a whole ray.
const ONE: i32 = 4096;

/// Posts thinner than 0.3 metres let through by `trace_sight_map` (1/256 metre).
const THIN_POST: i16 = 76;

/// One ray's work (1/256 metre): the kind of ray, the nearest hit so far, where it starts and ends, its offset,
/// direction and length, its lowest point, the characters to test; the chunk being tested with the grid cells the ray
/// crosses there, or the character's cylinder being tested.
struct Ray {
    sight: bool,
    flags: u16,
    min_post_radius: i16,
    hit_distance: i16,
    target: [i32; 3],
    ground_height: i16,
    character: Option<usize>,
    normal_x: i16,
    normal_z: i16,
    ground_kind: i32,
    from: [i32; 3],
    to: [i32; 3],
    top: i16,
    bottom: i16,
    offset: [i16; 3],
    dir_x: u16,
    dir_z: i16,
    length: i16,
    lowest: i16,
    characters: Vec<usize>,
    walk: Walk,
    cylinder: RayCylinder,
}

/// The chunk a ray is in and the grid cells it crosses there: the chunk's place, where the ray starts and ends
/// relative to it (16 bits), the grid, and the cells crossed (column, row).
#[derive(Default)]
struct Walk {
    chunk_x: i32,
    chunk_z: i32,
    start_x: i16,
    start_z: i16,
    end_x: i16,
    end_z: i16,
    cells_x: i32,
    cells_z: i32,
    cell_size: i16,
    cells: Vec<(i16, i16)>,
}

/// A character's cylinder as a ray meets it: its axis on the ground plane, its top and bottom (Y down), its radius.
#[derive(Default)]
struct RayCylinder {
    x: i32,
    z: i32,
    top: i16,
    bottom: i16,
    radius: i16,
}

impl Physics {
    /// A ray from `from` to `to` against the map (no characters).
    pub fn trace_to(&mut self, space: &Space<'_>, from: [i32; 3], to: [i32; 3]) -> RayHit {
        let offset = [0, 1, 2].map(|i| to[i].wrapping_sub(from[i]));
        self.cast(space, false, 0, from, offset, Vec::new())
    }

    /// A ray from `from` along `offset` against the map and the characters `excluded` collides with (none for no
    /// one), the player's state included.
    pub fn trace_from_character(&mut self, space: &Space<'_>, from: [i32; 3], offset: [i32; 3], excluded: Option<usize>) -> RayHit {
        let characters = collidable(space.bodies, excluded, false);
        self.cast(space, false, 0, from, offset, characters)
    }

    /// A line of sight from `from` along `offset`, against the map's walls and posts and the characters `excluded`
    /// collides with, the player's state left out.
    pub fn trace_sight(&mut self, space: &Space<'_>, from: [i32; 3], offset: [i32; 3], excluded: Option<usize>) -> RayHit {
        let characters = collidable(space.bodies, excluded, true);
        self.cast(space, true, 0, from, offset, characters)
    }

    /// A line of sight from `from` along `offset` against the map's walls and posts alone (posts thinner than 0.3
    /// metres let through, no characters).
    pub fn trace_sight_map(&mut self, space: &Space<'_>, from: [i32; 3], offset: [i32; 3]) -> RayHit {
        self.cast(space, true, THIN_POST, from, offset, Vec::new())
    }

    /// Sets the ray up, runs it, and on a miss reports its end, with the length of the last ray set up.
    fn cast(
        &mut self, space: &Space<'_>, sight: bool, min_post_radius: i16, from: [i32; 3], offset: [i32; 3],
        characters: Vec<usize>,
    ) -> RayHit {
        let mut hit = RayHit::default();
        if let Some(mut ray) = self.prepare(sight, min_post_radius, from, offset, characters) {
            hit.hit = self.run(space, &mut ray, &mut hit);
        }
        if !hit.hit {
            hit = miss(from, offset, self.last_ray_length as i32);
        }
        hit
    }

    /// The ray from `from` along `offset`: a line of sight if `sight`; posts thinner than `min_post_radius` let
    /// through; the characters `characters` to test. None (nothing set up, or past the length only) when it has no
    /// length on the ground plane.
    fn prepare(
        &mut self, sight: bool, min_post_radius: i16, from: [i32; 3], offset: [i32; 3], characters: Vec<usize>,
    ) -> Option<Ray> {
        if offset[0] == 0 && offset[2] == 0 {
            return None;
        }
        let from = from.map(|v| v >> 4);
        let offset = offset.map(|v| (v >> 4) as i16);
        let to = [0, 1, 2].map(|i| from[i].wrapping_add(offset[i] as i32));
        let (dx, dz) = (offset[0] as i32, offset[2] as i32);
        let length = sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz))) as i16;
        self.last_ray_length = length;
        if length == 0 {
            return None;
        }
        let (top, bottom) = (0i16, 0i16);
        // Its lowest point, its bottom included (Y down: the lowest has the larger y).
        let start_bottom = from[1].wrapping_add(bottom as i32);
        let lowest = if offset[1] < 0 { start_bottom as i16 } else { to[1].wrapping_add(bottom as i32) as i16 };
        Some(Ray {
            sight,
            flags: self.flags,
            min_post_radius,
            hit_distance: NO_HIT,
            target: [0; 3],
            ground_height: 0,
            character: None,
            normal_x: 0,
            normal_z: 0,
            ground_kind: 0,
            from,
            to,
            top,
            bottom,
            offset,
            dir_x: (dx << 12).wrapping_div(length as i32) as u16,
            dir_z: (dz << 12).wrapping_div(length as i32) as i16,
            length,
            lowest,
            characters,
            walk: Walk::default(),
            cylinder: RayCylinder::default(),
        })
    }

    /// Runs the ray: against the edges and posts of every active chunk's cells it crosses, then the characters. True
    /// if it hit something: `hit` gets the nearest hit, with the heading of the hit's normal.
    fn run(&mut self, space: &Space<'_>, ray: &mut Ray, hit: &mut RayHit) -> bool {
        let checks = self.checks_for(space.chunks);
        for (i, placed) in space.chunks.iter().enumerate() {
            let c = placed.collision;
            if c.surfaces.is_empty() && c.edges.is_empty() && c.posts.is_empty() {
                continue;
            }
            enter_chunk(ray, placed);
            let checks = &mut checks[i].checks;
            checks.begin();
            let cells = std::mem::take(&mut ray.walk.cells);
            for &(x, z) in &cells {
                let index = (z as i32).wrapping_mul(ray.walk.cells_x).wrapping_add(x as i32);
                if let Some(cell) = c.cells.get(index as usize) {
                    for &e in cell.elements.iter() {
                        test_element(ray, c, checks, e as usize);
                    }
                }
            }
            ray.walk.cells = cells;
        }
        for k in 0..ray.characters.len() {
            let who = ray.characters[k];
            character_cylinder(ray, &space.bodies[who]);
            test_character(ray, who);
        }
        if ray.hit_distance == NO_HIT {
            return false;
        }
        hit.target = ray.target.map(|v| v << 4);
        hit.character = ray.character;
        hit.distance = (ray.hit_distance as i32) << 4;
        hit.ground_height = (ray.ground_height as i32) << 4;
        hit.heading = atan2(ray.normal_x as i32, ray.normal_z as i32) as i16;
        hit.ground_kind = ray.ground_kind as u8;
        true
    }
}

/// A ray that missed: no hit, the default ground, its end, no character, its length `distance` (1/256 metre),
/// heading 0.
fn miss(from: [i32; 3], offset: [i32; 3], distance: i32) -> RayHit {
    RayHit {
        hit: false,
        ground_kind: GROUND_DEFAULT as u8,
        target: [0, 1, 2].map(|i| from[i].wrapping_add(offset[i])),
        character: None,
        distance: distance << 4,
        ground_height: MISS_GROUND_HEIGHT,
        heading: 0,
    }
}

/// Sets the ray up in `placed`: its place, where the ray starts and ends relative to it, the grid, and the cells the
/// ray crosses.
fn enter_chunk(ray: &mut Ray, placed: &Placed<'_>) {
    let c = placed.collision;
    let w = &mut ray.walk;
    w.chunk_x = placed.x;
    w.chunk_z = placed.z;
    w.start_x = ray.from[0].wrapping_sub(w.chunk_x) as i16;
    w.start_z = ray.from[2].wrapping_sub(w.chunk_z) as i16;
    w.end_x = (w.start_x as i32 + ray.offset[0] as i32) as i16;
    w.end_z = (w.start_z as i32 + ray.offset[2] as i32) as i16;
    w.cells_x = c.cells_x as i32;
    w.cells_z = c.cells_z as i32;
    w.cell_size = c.cell_size;
    walk_cells(w, ray.offset[0], ray.offset[2]);
}

/// Lists the grid cells the path from the walk's start along (`dx`, `dz`) crosses inside the chunk, in order, until
/// about `MAX_CELLS` are listed or the path ends. Turned so it goes along +x, more along x than z, the path is stepped
/// a cell column at a time (4096ths of a cell); where a step changes row, the cell it went through between is listed
/// too. A path wholly off the chunk on both axes lists nothing.
fn walk_cells(w: &mut Walk, dx: i16, dz: i16) {
    let mut turns = 0;
    w.cells.clear();
    // A chunk with no grid has no cells to list.
    if w.cells_x == 0 || w.cells_z == 0 {
        return;
    }
    let (start_x, start_z, end_x, end_z) = (w.start_x, w.start_z, w.end_x, w.end_z);
    if start_x < 0 && end_x < 0 && start_z < 0 && end_z < 0 {
        return;
    }
    let size = w.cell_size as i32;
    let width = w.cells_x.wrapping_mul(size) as i16;
    let depth = w.cells_z.wrapping_mul(size) as i16;
    if start_x >= width && end_x >= width && start_z >= depth && end_z >= depth {
        return;
    }
    let (mut x, mut z, mut dx, mut dz) = (start_x, start_z, dx, dz);
    // The far side of the grid along each axis (4096ths of a cell): 0 once the axis is negated.
    let mut far_x = w.cells_x.wrapping_mul(ONE);
    let mut far_z = w.cells_z.wrapping_mul(ONE);
    if dx < 0 {
        turns |= INVERT_X;
        x = x.wrapping_neg();
        dx = dx.wrapping_neg();
        far_x = 0;
    }
    if dz < 0 {
        turns |= INVERT_Z;
        z = z.wrapping_neg();
        dz = dz.wrapping_neg();
        far_z = 0;
    }
    if dx < dz {
        turns |= SWAP_XZ;
        (x, z) = (z, x);
        (dx, dz) = (dz, dx);
        far_x = far_z;
    }
    // Stop at the path's end if it ends before the far side.
    let end = x as i32 + dx as i32;
    if end < size.wrapping_mul(far_x) >> 12 {
        far_x = (end << 12) / size;
    }
    let mut column = ((x as i32) << 12) / size;
    let mut row = ((z as i32) << 12) / size;
    // `dx` is never 0: a ray is set up only with a run on the ground (`prepare`; the upright ray of the physics test
    // `rays_and_sight`), and after the turn `dx` is its longer run (every ray the game casts is a sight, a reach or a
    // step, well under the 128 metres a run would need to stay negative when turned).
    let rise = (dz as i32) << 12;
    let slope = rise / dx as i32;
    // How far the path moves across the rows from a column's edge to the step's point in that column.
    let row_at_first_edge = slope.wrapping_mul(column & (ONE - 1)) >> 12;
    if far_x >> 12 < column >> 12 {
        return;
    }
    loop {
        add_cell(w, turns, column, row);
        let (last_column, last_row) = (column, row);
        row = last_row.wrapping_add(slope);
        column = last_column.wrapping_add(ONE);
        if last_row >> 12 < row >> 12 {
            // It crossed into the next row on the way: the next column's cell in this row if it reached that column
            // first, else this column's in the next row.
            if row & (ONE - 1) < row_at_first_edge {
                add_cell(w, turns, column, last_row);
            } else {
                add_cell(w, turns, last_column, row);
            }
        }
        if !(w.cells.len() < MAX_CELLS && column >> 12 <= far_x >> 12) {
            break;
        }
    }
}

/// Lists the grid cell at (`x`, `z`) (4096ths of a cell, as turned by `turns`: turned back here) if it is inside the
/// grid.
fn add_cell(w: &mut Walk, turns: u32, x: i32, z: i32) {
    let (mut x, mut z) = if turns & SWAP_XZ != 0 { (z, x) } else { (x, z) };
    if turns & INVERT_Z != 0 {
        z = z.wrapping_neg();
    }
    if turns & INVERT_X != 0 {
        x = x.wrapping_neg();
    }
    let (x, z) = (x >> 12, z >> 12);
    if x >= 0 && x < w.cells_x && z >= 0 && z < w.cells_z {
        w.cells.push((x as i16, z as i16));
    }
}

/// Tests the ray against element `element` of a chunk, if not tested yet in this pass and its flag bit is set. A line
/// of sight skips edges with a surface on both sides; a trace skips edges and posts with only the default ground or
/// none.
fn test_element(ray: &mut Ray, c: &Collision, checks: &mut Checks, element: usize) {
    if !checks.take(element) {
        return;
    }
    let enabled = |bit: u8| (ray.flags as i32).wrapping_shr(bit as u32) & 1 != 0;
    let plain = |ground: i32| ground == GROUND_DEFAULT || ground == GROUND_NONE;
    if element < c.edges.len() {
        let edge = &c.edges[element];
        if !enabled(edge.flag_bit) {
            return;
        }
        let has_surfaces = edge.surface0.0.is_some() && edge.surface1.0.is_some();
        if ray.sight {
            if has_surfaces {
                return;
            }
        } else {
            let plain_side =
                |s: Option<u32>| s.is_none_or(|s| c.surfaces.get(s as usize).is_none_or(|s| plain(s.ground as i32)));
            if plain_side(edge.surface0.0) && plain_side(edge.surface1.0) {
                return;
            }
        }
        test_edge(ray, c, edge, has_surfaces);
    } else if let Some(post) = c.posts.get(element - c.edges.len())
        && enabled(post.flag_bit)
        && (ray.sight || !plain(post.ground as i32))
        && post.radius >= ray.min_post_radius
    {
        test_post(ray, post);
    }
}

/// The point (`x`, `z`) relative to the walk's start, in the ray's frame: along it, across it.
fn in_ray_frame(ray: &Ray, x: i16, z: i16) -> (i16, i16) {
    turn_xz(ray.dir_x as i32, ray.dir_z as i32, x as i32 - ray.walk.start_x as i32, z as i32 - ray.walk.start_z as i32)
}

/// Tests the ray against `edge` (`has_surfaces`: a surface on both sides): in the ray's frame the edge must cross the
/// ray's line within its length, and the ray's bottom there must be at or below the edge. A line of sight meets a wall
/// only from its open side (the winding of the ray's start and the edge's ends). A nearer hit is kept, with the
/// edge's normal (for a trace across two surfaces, turned by which way the edge crosses the ray) and the ground kind
/// of its second side, else its first.
fn test_edge(ray: &mut Ray, c: &Collision, edge: &Edge, has_surfaces: bool) {
    let corner = |n: u32| c.corners.get(n as usize).map_or([0; 3], |k| [k.x, k.y, k.z]);
    let end1 = corner(edge.corner1);
    let end0 = corner(edge.corner0);
    // The ray passes above both ends (Y down).
    if ray.lowest < end1[1] && ray.lowest < end0[1] {
        return;
    }
    let kind_of = |s: Option<u32>| s.and_then(|s| c.surfaces.get(s as usize)).map(|s| s.ground as i32);
    let mut ground_kind = GROUND_DEFAULT;
    if let Some(k) = kind_of(edge.surface0.0) {
        ground_kind = k;
    }
    if let Some(k) = kind_of(edge.surface1.0) {
        ground_kind = k;
    }
    let (along1, across1) = in_ray_frame(ray, end1[0], end1[2]);
    let (along0, across0) = in_ray_frame(ray, end0[0], end0[2]);
    // Both ends on the same side of the ray's line.
    if (across1 < 0) == (across0 < 0) {
        return;
    }
    if ray.sight {
        // The winding of the ray's start, end 1 and end 0.
        let winding = (along1 as i64 * across0 as i64 - along0 as i64 * across1 as i64) as i32;
        let facing = if winding >= 0 { edge.surface0.0 } else { edge.surface1.0 };
        if facing.is_some() {
            return;
        }
    }
    if across1 == across0 {
        return;
    }
    // Where the edge crosses the ray's line: the fraction of the way from end 1 to end 0, how far along.
    let (along1, across1, along0, across0) = (along1 as i32, across1 as i32, along0 as i32, across0 as i32);
    let fraction = (across1 << 12).wrapping_div(across1 - across0);
    let distance = ((along0 - along1).wrapping_mul(fraction) >> 12).wrapping_add(along1);
    if distance < 0 || (ray.length as i32) < distance {
        return;
    }
    let [dx, dy, dz] = scale16(
        fraction,
        [end0[0] as i32 - end1[0] as i32, end0[1] as i32 - end1[1] as i32, end0[2] as i32 - end1[2] as i32],
    );
    let (x, y, z) = (dx.wrapping_add(end1[0]), dy.wrapping_add(end1[1]), dz.wrapping_add(end1[2]));
    // The ray's bottom there.
    let mut bottom = ray.from[1].wrapping_add(ray.bottom as i32);
    if ray.offset[1] != 0 {
        bottom = bottom.wrapping_add((ray.offset[1] as i32).wrapping_mul(distance).wrapping_div(ray.length as i32));
    }
    if bottom < y as i32 || distance >= ray.hit_distance as i32 {
        return;
    }
    let (mut normal_x, mut normal_z) = (edge.dir_z as i32, -(edge.dir_x as i32));
    if !ray.sight && has_surfaces && across0 - across1 > 0 {
        normal_x = -normal_x;
        normal_z = edge.dir_x as i32;
    }
    ray.hit_distance = distance as i16;
    ray.target = [(x as i32).wrapping_add(ray.walk.chunk_x), bottom.wrapping_sub(ray.bottom as i32), (z as i32).wrapping_add(ray.walk.chunk_z)];
    ray.ground_height = y;
    ray.normal_x = normal_x as i16;
    ray.normal_z = normal_z as i16;
    ray.character = None;
    ray.ground_kind = ground_kind;
}

/// Tests the ray against `post` (a round post up from the ground to its top): in the ray's frame, where the ray enters
/// its circle, if within its length and where the ray is at or below its top. A nearer hit is kept, with the normal
/// from the post's centre and its ground kind.
fn test_post(ray: &mut Ray, post: &Post) {
    let radius = post.radius as i32;
    // The ray passes above its top (Y down).
    if ray.lowest <= post.y {
        return;
    }
    let (along, across) = in_ray_frame(ray, post.x, post.z);
    let (along, across) = (along as i32, across as i32);
    let length = ray.length as i32;
    if !(-radius < along && along < length + radius && -radius < across && across < radius) {
        return;
    }
    let half_chord = sqrt(radius.wrapping_mul(radius).wrapping_sub(across.wrapping_mul(across)));
    let distance = along.wrapping_sub(half_chord) as i16;
    if (distance as i32) < -half_chord || length < distance as i32 || distance >= ray.hit_distance {
        return;
    }
    // The ray's offset to there.
    let [dx, dy, dz] =
        scale16(((distance as i32) << 12).wrapping_div(length), ray.offset.map(|v| v as i32)).map(|v| v as i32);
    if dy.wrapping_add(ray.from[1]).wrapping_add(ray.bottom as i32) < post.y as i32 {
        return;
    }
    let (start_x, start_z) = (ray.walk.start_x as i32, ray.walk.start_z as i32);
    ray.hit_distance = distance;
    ray.target = [
        dx.wrapping_add(start_x).wrapping_add(ray.walk.chunk_x),
        dy.wrapping_add(ray.from[1]),
        dz.wrapping_add(start_z).wrapping_add(ray.walk.chunk_z),
    ];
    ray.ground_height = post.y;
    ray.normal_x = (dx + start_x - post.x as i32) as i16;
    ray.normal_z = (dz + start_z - post.z as i32) as i16;
    ray.character = None;
    ray.ground_kind = post.ground as i32;
}

/// The cylinder of `body` as the ray meets it: for a line of sight its collision cylinder down to its box's bottom,
/// else its outer radius down to its box's height; from its box's top.
fn character_cylinder(ray: &mut Ray, body: &Body<'_>) {
    let s = body.shape;
    let [x, y, z] = body.position;
    let (radius, offset_x, offset_z, bottom) = if ray.sight {
        (s.radius, s.cylinder_x, s.cylinder_z, y.wrapping_add(s.bottom as i32))
    } else {
        (s.outer_radius, s.box_x, s.box_z, y.wrapping_add(s.height as i32))
    };
    ray.cylinder = RayCylinder {
        x: x.wrapping_add(offset_x as i32) >> 4,
        z: z.wrapping_add(offset_z as i32) >> 4,
        top: (y.wrapping_add(s.top as i32) >> 4) as i16,
        bottom: (bottom >> 4) as i16,
        radius: (radius as i32 >> 4) as i16,
    };
}

/// Tests the ray against the cylinder of character `who`: where the ray first touches its circle on the ground plane;
/// if the ray passes above or below the cylinder there, where it goes through the cylinder's top or bottom instead,
/// if inside the circle. A nearer hit is kept, with the normal from the cylinder's axis.
fn test_character(ray: &mut Ray, who: usize) {
    let from = ray.from;
    let (min_x, max_x) = if from[0] <= ray.to[0] { (from[0], ray.to[0]) } else { (ray.to[0], from[0]) };
    let (min_z, max_z) = if from[2] <= ray.to[2] { (from[2], ray.to[2]) } else { (ray.to[2], from[2]) };
    let cyl = &ray.cylinder;
    let radius = cyl.radius as i32;
    let (top, bottom) = (cyl.top as i32, cyl.bottom as i32);
    let (ray_top, ray_bottom) = (ray.top as i32, ray.bottom as i32);
    // Out of reach: beside the ray's box on the ground plane, or above or below the whole ray (Y down).
    if cyl.x.wrapping_add(radius) < min_x || max_x < cyl.x.wrapping_sub(radius) {
        return;
    }
    if cyl.z.wrapping_add(radius) < min_z
        || max_z < cyl.z.wrapping_sub(radius)
        || (from[1].wrapping_add(ray_bottom) < top && ray.to[1].wrapping_add(ray_bottom) < top)
        || (from[1].wrapping_add(ray_top) > bottom && bottom < ray.to[1].wrapping_add(ray_top))
    {
        return;
    }
    let fraction = sweep_circle_to_point(
        (ray.dir_x as i16, ray.dir_z),
        ray.length,
        cyl.x.wrapping_sub(from[0]) as i16,
        cyl.z.wrapping_sub(from[2]) as i16,
        radius as i16,
    );
    if fraction == -1 {
        return;
    }
    let fraction = fraction as i32;
    let distance = ((ray.length as i32).wrapping_mul(fraction) >> 12) as i16;
    if distance >= ray.hit_distance {
        return;
    }
    let along = |component: i16, f: i32| (component as i32).wrapping_mul(f) >> 12;
    let mut y = from[1].wrapping_add(along(ray.offset[1], fraction));
    let (x, z);
    if y.wrapping_add(ray_bottom) < top || bottom < y.wrapping_add(ray_top) {
        // Above or below it where it meets the side: through its top or bottom, if at all.
        if ray.offset[1] == 0 {
            return;
        }
        let through;
        if y.wrapping_add(ray_bottom) < top {
            through = top.wrapping_sub(from[1].wrapping_add(ray_bottom)).wrapping_mul(ONE).wrapping_div(ray.offset[1] as i32);
            if through > ONE {
                return;
            }
            y = top - ray_bottom;
        } else {
            through = bottom.wrapping_sub(from[1].wrapping_add(ray_top)).wrapping_mul(ONE).wrapping_div(ray.offset[1] as i32);
            if through > ONE {
                return;
            }
            y = bottom - ray_top;
        }
        x = from[0].wrapping_add(along(ray.offset[0], through));
        z = from[2].wrapping_add(along(ray.offset[2], through));
        let (dx, dz) = (cyl.x.wrapping_sub(x), cyl.z.wrapping_sub(z));
        if dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz)) >= radius * radius {
            return;
        }
    } else {
        x = from[0].wrapping_add(along(ray.offset[0], fraction));
        z = from[2].wrapping_add(along(ray.offset[2], fraction));
    }
    let (cyl_x, cyl_z, cyl_top) = (ray.cylinder.x, ray.cylinder.z, ray.cylinder.top);
    ray.hit_distance = distance;
    ray.target = [x, y, z];
    ray.ground_height = cyl_top;
    ray.normal_x = x.wrapping_sub(cyl_x) as i16;
    ray.normal_z = z.wrapping_sub(cyl_z) as i16;
    ray.character = Some(who);
    ray.ground_kind = GROUND_DEFAULT;
}
