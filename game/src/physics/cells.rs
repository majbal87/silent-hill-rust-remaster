// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The map's collision elements one by one (translation physics/cells.rs): the moving cylinder against the edges and
//! posts of a grid cell, against another cylinder, the ground the surfaces give, and what is left of the move once
//! something blocks it.
//!
//! An edge with a surface on one side only is that surface's rim: from the other side, a mover whose bottom is below
//! the rim meets it as a wall. A post is a round wall with a top the mover may stand on. What the mover touches goes
//! into the blockers (arcs of the directions each contact leaves free); what it would hit first along its move is
//! kept as the hit. `resolve_move` then splits the move into what it may do now and what is left for the second
//! pass. Edges are tested in their own frame (`EdgeOffset`).

use super::collide::{
    Arc, Blockers, EdgeGround, EdgeOffset, GROUND_SLOTS, HIT_CORNER, HIT_NONE, HIT_WALL, LOWER_STATE_OVERLAP,
    Mark, NEAR_WALL_MARKS, ONE, Query, set_direction,
};
use super::*;
use crate::records::chunks::Surface as ChunkSurface;

/// How near a hit at the end of an edge must be to beat a wall hit, and the other way round (1/16 of 1/256 metre:
/// 6).
const CORNER_MARGIN: i32 = 96;

/// The contacts the blockers keep: a wall touched, a wall nearly touched, a character.
const TOUCHING: u32 = 0;
pub(super) const NEARLY_TOUCHING: u32 = 1;
const CHARACTER: u32 = 2;

/// Where the mover is next to an edge: not known (no ground from that slot yet), beside it, past one of its ends.
const SIDE_NONE: u32 = 0;
const BESIDE: u32 = 1;
const PAST_END: u32 = 2;

/// Two edges this close (1/256 metre) count as equally near for the ground.
const EDGE_TIE: i32 = 6;

/// How much farther than touching counts as nearly touching (1/32 metre).
const NEAR: i32 = 8;

/// How far up a drop's rim goes to make it a wall: 16 metres (1/256 metre).
const WALL_HEIGHT: i32 = 16 * 256;

/// A half and a full turn; 89 and 178 degrees.
const QUARTER_TURN: i32 = 1024;
const HALF_TURN: i32 = 2048;
const FULL_TURN: i32 = 4096;
const ANGLE_89: i32 = 1012;
const ANGLE_178: i32 = 2025;

/// The nudge off a wall after sliding along it (0.004 metre), on each axis the wall's normal leans along by more than
/// a third.
const NUDGE: i32 = 16;
const THIRD: i32 = 1365;

/// The farthest a leftover move is pushed out of what blocks it (1/16 metre).
const MAX_PUSH: i32 = 256;

/// How far along the move the point at `alpha` of it is, as the hit keeps it (in 1/16 of 1/256 metre).
fn reach_at(q: &Query<'_>, alpha: i16) -> i16 {
    (q.mover.distance.wrapping_mul(alpha as i32) >> 8) as i16
}

/// What the element in the contact counts in.
fn contact_mark(q: &Query<'_>) -> Mark {
    Mark::Element { chunk: q.contact.chunk, index: q.contact.index }
}

/// Whether the collision flags enable flag bit `bit`.
fn enabled(flags: u16, bit: u8) -> bool {
    (flags as i32).wrapping_shr(bit as u32) & 1 != 0
}

/// Tests the elements listed in grid cell `cell` of placed chunk `i` (its edges, then the posts numbered after them),
/// each once per pass: an edge gives ground from its slot (`find_ground`) and, with a surface on one side only, is a
/// wall to the mover on the other side (turned round first when the surface is on side 1); a post is a round wall.
pub(super) fn test_cell(q: &mut Query<'_>, i: usize, cell: usize) {
    let c = q.chunks[i].collision;
    let Some(cell) = c.cells.get(cell) else { return };
    for &element in cell.elements.iter() {
        let element = element as usize;
        if !q.checks[i].checks.take(element) {
            continue;
        }
        if element < c.edges.len() {
            if set_edge_contact(q, i, element) {
                if q.find_ground {
                    note_edge_ground(q);
                }
                if q.moving || q.find_contacts {
                    if q.contact.surface1.is_none() {
                        collide_with_rim(q);
                    }
                    if q.contact.surface0.is_none() {
                        turn_edge_round(q);
                        collide_with_rim(q);
                    }
                }
            }
        } else if set_post_contact(q, i, element) {
            collide_with_post(q);
        }
    }
}

/// Sets the contact up with edge `index` of placed chunk `i`; false (and nothing set) when the edge's flag bit is off.
/// The contact gets the edge's direction and length, its corners (its second first), its surfaces (when the mover
/// keeps off drops, a surface that is a drop or has no height makes the rim a wall: the corners go 16 metres up on
/// side 0, to 16 metres up on side 1), and where the mover starts and moves in the edge's frame: beside the edge or
/// past an end, and how far from it.
fn set_edge_contact(q: &mut Query<'_>, i: usize, index: usize) -> bool {
    let c = q.chunks[i].collision;
    let edge = &c.edges[index];
    if !enabled(q.flags, edge.flag_bit) {
        return false;
    }
    let corner = |n: u32| c.corners.get(n as usize).map_or([0; 3], |k| [k.x, k.y, k.z]);
    let walls_at_drops = q.mover.walls_at_drops;
    let makes_wall = |s: &ChunkSurface| walls_at_drops && (s.no_height == 1 || s.ground as i32 == GROUND_NONE);
    let contact = &mut q.contact;
    contact.chunk = i;
    contact.index = index;
    contact.vector = [edge.dir_x, edge.dir_z, edge.length];
    contact.corner0 = corner(edge.corner1);
    contact.corner1 = corner(edge.corner0);
    contact.surface0 = edge.surface0.0;
    if let Some(s) = contact.surface0.and_then(|s| c.surfaces.get(s as usize)) {
        contact.slot0 = s.slot;
        contact.no_height0 = s.no_height;
        if makes_wall(s) {
            contact.corner0[1] = (contact.corner0[1] as i32 - WALL_HEIGHT) as i16;
            contact.corner1[1] = (contact.corner1[1] as i32 - WALL_HEIGHT) as i16;
        }
    }
    contact.surface1 = edge.surface1.0;
    if let Some(s) = contact.surface1.and_then(|s| c.surfaces.get(s as usize)) {
        contact.slot1 = s.slot;
        contact.no_height1 = s.no_height;
        if makes_wall(s) {
            contact.corner0[1] = -WALL_HEIGHT as i16;
            contact.corner1[1] = -WALL_HEIGHT as i16;
        }
    }
    // The move and the start relative to the first corner, turned into the edge's frame.
    let (dir_x, dir_z) = (edge.dir_x as i32, edge.dir_z as i32);
    let offset = q.mover.offset;
    let movement = turn_xz(dir_x, dir_z, offset[0] as i32, offset[2] as i32);
    let from = turn_xz(
        dir_x,
        dir_z,
        q.from.0 as i32 - contact.corner0[0] as i32,
        q.from.1 as i32 - contact.corner0[2] as i32,
    );
    let (along, across) = (from.0 as i32, from.1 as i32);
    let length = contact.vector[2] as i32;
    let r = &mut contact.relative;
    r.movement = movement;
    r.from = from;
    r.to = ((movement.0 as i32 + along) as i16, (movement.1 as i32 + across) as i16);
    if along < 0 {
        r.side = PAST_END;
        r.distance = length_xz(along, across);
        r.past_end = along.wrapping_neg() as i16;
    } else if length < along {
        r.side = PAST_END;
        r.distance = length_xz(along - length, across);
        r.past_end = (along - length) as i16;
    } else {
        r.distance = across.abs();
        r.side = BESIDE;
    }
    true
}

/// Notes the edge in the contact as the ground of its surface's slot (surface 0's, or surface 1's when it has no
/// surface 0) when it is nearer than the one there (`replaces_ground_edge`): its side, distance, how far past the end
/// and the surface on the mover's side of it (none if that one has no height), in that order. Only slots 0 to 3
/// (`GROUND_SLOTS`) have a ground candidate; an edge of slot 4 to 7 notes nothing (decision GROUNDSLOTS: the original
/// reads and writes past its four candidates, a fixed plain bug): no compare and no write, the candidates, the post
/// and the edge's own values stay as they are, and its test goes on with them.
pub(super) fn note_edge_ground(q: &mut Query<'_>) {
    let contact = &q.contact;
    let slot = match (contact.surface0, contact.surface1) {
        (None, None) => return,
        (None, Some(_)) => contact.slot1,
        (Some(_), _) => contact.slot0,
    } as usize;
    if slot >= GROUND_SLOTS {
        return;
    }
    let r = &contact.relative;
    if !replaces_ground_edge(&q.grounds[slot], r) {
        return;
    }
    let surface = if r.from.1 >= 0 {
        if contact.no_height0 == 1 { None } else { contact.surface0 }
    } else if contact.no_height1 == 1 {
        None
    } else {
        contact.surface1
    };
    q.grounds[slot] = EdgeGround { side: r.side, distance: r.distance, past_end: r.past_end, surface };
}

/// Whether the edge at `r` takes the place of the ground `candidate`: always an empty one; else the nearer, an edge
/// the mover is beside winning within `EDGE_TIE` over one it is past the end of, and between two it is past the end
/// of, within `EDGE_TIE`, the one it is less far past.
fn replaces_ground_edge(candidate: &EdgeGround, r: &EdgeOffset) -> bool {
    if candidate.side == SIDE_NONE {
        return true;
    }
    let (distance, held) = (r.distance, candidate.distance);
    match (r.side, candidate.side) {
        (BESIDE, BESIDE) => distance < held,
        (BESIDE, PAST_END) => distance < held.wrapping_add(EDGE_TIE),
        (PAST_END, BESIDE) => distance < held.wrapping_sub(EDGE_TIE),
        (PAST_END, PAST_END) => {
            distance < held.wrapping_sub(EDGE_TIE)
                || (distance < held.wrapping_add(EDGE_TIE) && r.past_end < candidate.past_end)
        }
        _ => false,
    }
}

/// Collides the mover with the rim in the contact (no surface on side 1) from side 1, when its bottom is below either
/// end of the rim: touching it (within the radius), nearly touching it (within `NEAR` more), and, moving with nothing
/// touched yet and able to reach it, where along the move it hits it (`sweep_to_rim`).
fn collide_with_rim(q: &mut Query<'_>) {
    let contact = q.contact;
    let r = contact.relative;
    let bottom = q.mover.bottom;
    if !(contact.surface1.is_none() && r.from.1 < 0 && (bottom >= contact.corner0[1] || bottom >= contact.corner1[1])) {
        return;
    }
    let radius = q.mover.radius as i32;
    if q.find_contacts && r.distance < radius {
        touch_rim(q, TOUCHING);
        return;
    }
    if q.find_contacts && r.distance < radius + NEAR {
        touch_rim(q, NEARLY_TOUCHING);
    }
    if q.moving {
        let length = contact.vector[2] as i32;
        let (from_x, from_z, to_x, to_z) = (r.from.0 as i32, r.from.1 as i32, r.to.0 as i32, r.to.1 as i32);
        if q.blockers.walls.count == 0
            && (-radius < from_z || -radius < to_z)
            && (-radius < from_x || -radius < to_x)
            && (from_x < radius + length || to_x < radius + length)
        {
            sweep_to_rim(q);
        }
    }
}

/// Adds the rim in the contact to the blockers as touched or nearly touched (`kind`), unless the mover's bottom is
/// above it where it is nearest: pushing the mover away from the corner past whose end it is, or straight off the rim
/// beside it, as deep as its radius overlaps.
fn touch_rim(q: &mut Query<'_>, kind: u32) {
    if below_rim(q) < 0 {
        return;
    }
    let contact = q.contact;
    let along = contact.relative.from.0 as i32;
    let (from_x, from_z) = (q.from.0 as i32, q.from.1 as i32);
    let (dx, dz) = if along < 0 {
        (from_x - contact.corner0[0] as i32, from_z - contact.corner0[2] as i32)
    } else if (contact.vector[2] as i32) < along {
        (from_x - contact.corner1[0] as i32, from_z - contact.corner1[2] as i32)
    } else {
        // The rim's normal toward side 1: (direction z, -direction x).
        (contact.vector[1] as i32, -(contact.vector[0] as i32))
    };
    let depth = (q.mover.radius as i32).wrapping_sub(contact.relative.distance) as i16;
    add_blocker(q, contact_mark(q), kind, dx as i16, dz as i16, depth);
}

/// How far the mover's bottom is below the rim in the contact where it is nearest the mover (Y down: negative when
/// above it): a corner past either end, else the height along the rim.
fn below_rim(q: &Query<'_>) -> i32 {
    let contact = &q.contact;
    let along = contact.relative.from.0;
    let height = if along < 0 {
        contact.corner0[1]
    } else {
        let length = contact.vector[2];
        if length < along {
            contact.corner1[1]
        } else {
            let (y0, y1) = (contact.corner0[1] as i32, contact.corner1[1] as i32);
            if y0 == y1 { y0 as i16 } else { y0.wrapping_add((y1 - y0).wrapping_mul(along as i32) / length as i32) as i16 }
        }
    };
    q.mover.bottom as i32 - height as i32
}

/// Adds a contact pushing the mover along (`dx`, `dz`) to the blockers: it leaves free the directions within 89
/// degrees of the push. A wall touched and a character count in their mark and keep the deepest overlap `depth`; a
/// wall nearly touched keeps its mark while it is one of the first `NEAR_WALL_MARKS` of the pass.
pub(super) fn add_blocker(q: &mut Query<'_>, mark: Mark, kind: u32, dx: i16, dz: i16, depth: i16) {
    let start = atan2(dz as i32, dx as i32).wrapping_sub(ANGLE_89) & (FULL_TURN - 1);
    let end = (start + ANGLE_178) & (FULL_TURN - 1);
    match kind {
        TOUCHING => {
            q.bump(mark);
            add_to_arc(&mut q.blockers.walls, start, end);
            if q.blockers.walls_depth < depth {
                q.blockers.walls_depth = depth;
            }
        }
        NEARLY_TOUCHING => {
            add_to_arc(&mut q.blockers.near_walls, start, end);
            let count = q.blockers.near_walls.count;
            if count <= NEAR_WALL_MARKS {
                let at = (count - 1) as usize;
                let marks = &mut q.blockers.near_marks;
                if at < marks.len() {
                    marks[at] = mark;
                } else {
                    marks.resize(at, Mark::None);
                    marks.push(mark);
                }
            }
        }
        CHARACTER => {
            q.bump(mark);
            add_to_arc(&mut q.blockers.characters, start, end);
            if q.blockers.characters_depth < depth {
                q.blockers.characters_depth = depth;
            }
        }
        _ => {}
    }
}

/// Counts a contact leaving the arc `start`..`end` free: the first sets the arc, the others narrow it to what they
/// all leave free.
fn add_to_arc(arc: &mut Arc, start: i32, end: i32) {
    if arc.count == 0 {
        arc.count = 1;
        arc.start = start;
        arc.end = end;
        return;
    }
    arc.count = arc.count.wrapping_add(1);
    (arc.start, arc.end) = crate::maths::clamp_arc(arc.start, arc.end, start, end);
}

/// Where along the move the mover first meets the rim in the contact: if it already reaches the rim's line (within its
/// radius), where it is; else where its front gets there (none across a move parallel to it). Before the rim's first
/// corner or past its second, that corner is what it meets (`sweep_to_corner`); between them, the rim itself.
fn sweep_to_rim(q: &mut Query<'_>) {
    let contact = q.contact;
    let r = contact.relative;
    let length = contact.vector[2] as i32;
    // The mover's front across the rim's line: its radius toward side 0.
    let front = -(q.mover.radius as i32);
    let (from_along, from_across) = (r.from.0 as i32, r.from.1 as i32);
    let mut alpha = 0;
    let mut along = 0;
    let which = if from_across >= front {
        if from_along < 0 {
            0
        } else if length < from_along {
            1
        } else {
            along = from_along;
            2
        }
    } else {
        let (move_along, move_across) = (r.movement.0 as i32, r.movement.1 as i32);
        if move_across == 0 {
            if from_along > 0 && from_along < length {
                along = from_along;
            }
        } else {
            alpha = ((front - from_across) << 12).wrapping_div(move_across);
            along = (move_along.wrapping_mul(alpha) >> 12).wrapping_add(from_along);
        }
        if along < 0 {
            0
        } else if length < along {
            1
        } else {
            2
        }
    };
    match which {
        0 => sweep_to_corner(q, contact.corner0),
        1 => sweep_to_corner(q, contact.corner1),
        _ => hit_rim(q, alpha as i16, along as i16),
    }
}

/// Where along the move the mover hits `corner` (an end of the rim in the contact): kept as the hit (`HIT_CORNER`, its
/// normal from the corner to the mover there) when it is nearer than the one held and the mover's bottom is below it.
fn sweep_to_corner(q: &mut Query<'_>, corner: [i16; 3]) {
    let m = q.mover;
    let (from_x, from_z) = (q.from.0 as i32, q.from.1 as i32);
    let alpha = sweep_circle_to_point(
        (m.dir_x, m.dir_z),
        m.distance as i16,
        (corner[0] as i32 - from_x) as i16,
        (corner[2] as i32 - from_z) as i16,
        m.radius,
    );
    if alpha != -1 && is_nearer_hit(HIT_CORNER, alpha, q) && m.bottom > corner[1] {
        let x = from_x + mul12(m.offset[0] as i32, alpha as i32);
        let z = from_z + mul12(m.offset[2] as i32, alpha as i32);
        q.hit.at = alpha;
        q.hit.kind = HIT_CORNER;
        q.hit.distance = reach_at(q, alpha);
        q.hit.mark = contact_mark(q);
        q.hit.normal_x = (x - corner[0] as i32) as i16;
        q.hit.normal_z = (z - corner[2] as i32) as i16;
    }
}

/// The mover hits the rim in the contact at `alpha` of its move, `along` from its first corner: kept as the hit
/// (`HIT_WALL`, the rim's normal) when it is nearer than the one held, the mover moves toward the rim, and its bottom
/// is below the rim there.
fn hit_rim(q: &mut Query<'_>, alpha: i16, along: i16) {
    let contact = q.contact;
    if !is_nearer_hit(HIT_WALL, alpha, q) || contact.relative.movement.1 < 0 {
        return;
    }
    let (y0, y1) = (contact.corner0[1] as i32, contact.corner1[1] as i32);
    let rise = (y1 - y0).wrapping_mul(along as i32) / contact.vector[2] as i32;
    if rise.wrapping_add(y0) < q.mover.bottom as i32 {
        q.hit.mark = contact_mark(q);
        q.hit.kind = HIT_WALL;
        q.hit.at = alpha;
        q.hit.distance = reach_at(q, alpha);
        q.hit.normal_x = contact.vector[1];
        q.hit.normal_z = -(contact.vector[0] as i32) as i16;
    }
}

/// Whether a hit of `kind` at `alpha` of the move is nearer than the hit held (any is, with none held): a corner hit
/// must be nearer than a wall hit by `CORNER_MARGIN`, a wall hit may be that much farther than a corner hit.
fn is_nearer_hit(kind: i32, alpha: i16, q: &Query<'_>) -> bool {
    let reach = q.mover.distance.wrapping_mul(alpha as i32) >> 8;
    let held = q.hit.kind;
    let reach = match kind {
        HIT_CORNER => match held {
            HIT_NONE => return true,
            HIT_WALL => reach.wrapping_add(CORNER_MARGIN),
            _ => reach,
        },
        HIT_WALL => match held {
            HIT_NONE => return true,
            HIT_CORNER => reach.wrapping_sub(CORNER_MARGIN),
            _ => reach,
        },
        _ => return false,
    };
    reach < q.hit.distance as i32
}

/// Where along a move a circle of `radius` first touches a point: the move goes `length` along `direction` (its cosine
/// and sine), the point is at (`dx`, `dz`) from its start. The fraction of the move (4096ths, 0 to 1), or -1 if it
/// never touches (a move of length 0: 0 if it touches already).
pub(super) fn sweep_circle_to_point(direction: (i16, i16), length: i16, dx: i16, dz: i16, radius: i16) -> i16 {
    // The point in the move's frame.
    let (along, across) = turn_xz(direction.0 as i32, direction.1 as i32, dx as i32, dz as i32);
    let (along, across, length, radius) = (along as i32, across as i32, length as i32, radius as i32);
    // How near the move's segment passes the point.
    let nearest = if along < 0 {
        length_xz(along, across) as i16
    } else if length < along {
        length_xz((along - length) as i16 as i32, across) as i16
    } else {
        across.abs() as i16
    } as i32;
    if length == 0 {
        return if nearest >= radius { -1 } else { 0 };
    }
    if nearest >= radius {
        return -1;
    }
    let behind = sqrt(radius.wrapping_mul(radius).wrapping_sub(across.wrapping_mul(across)));
    let alpha = (along.wrapping_sub(behind) << 12).wrapping_div(length) as i16;
    alpha.clamp(0, ONE as i16)
}

/// Sets the contact up with post `index` of placed chunk `i` (the elements after the edges); false when its flag bit
/// is off (the chunk and number are set either way). The contact gets the post's place (its top as y) and radius.
fn set_post_contact(q: &mut Query<'_>, i: usize, index: usize) -> bool {
    let c = q.chunks[i].collision;
    q.contact.chunk = i;
    q.contact.index = index;
    let Some(post) = c.posts.get(index - c.edges.len()) else { return false };
    if !enabled(q.flags, post.flag_bit) {
        return false;
    }
    q.contact.no_height = post.no_height;
    q.contact.vector = [post.x, post.y, post.z];
    q.contact.post_radius = post.radius;
    true
}

/// Collides the mover with the post in the contact, when its move comes near it: standing on it, the post's top is
/// ground (the highest post wins); else it touches the post (within the radii), nearly touches it (within `NEAR`
/// more), and, moving with nothing touched yet, may hit it (`HIT_WALL`, its normal from the post's centre to the mover
/// there).
fn collide_with_post(q: &mut Query<'_>) {
    let contact = q.contact;
    let post = contact.vector;
    let m = q.mover;
    let reach = (m.radius as i32 + contact.post_radius as i32) as i16;
    let bound = reach as i32 + NEAR;
    let (px, pz) = (post[0] as i32, post[2] as i32);
    let (from_x, from_z, to_x, to_z) = (q.from.0 as i32, q.from.1 as i32, q.to.0 as i32, q.to.1 as i32);
    // The move's box against the post's.
    if (from_x < px - bound && to_x < px - bound)
        || (px + bound < from_x && px + bound < to_x)
        || (from_z < pz - bound && to_z < pz - bound)
        || (pz + bound < from_z && pz + bound < to_z)
    {
        return;
    }
    let distance = length_xz(from_x - px, from_z - pz) as i16;
    let on_top = distance < contact.post_radius;
    if on_top && contact.no_height != 1 && (q.post.is_none() || post[1] < q.post_top) {
        q.post = Some(contact.index);
        q.post_top = post[1];
    }
    if (!q.moving && !q.find_contacts) || distance < contact.post_radius {
        return;
    }
    if distance < reach && q.find_contacts {
        touch_post(q, TOUCHING, distance as i32);
        return;
    }
    if (distance as i32) < reach as i32 + NEAR && q.find_contacts {
        touch_post(q, NEARLY_TOUCHING, distance as i32);
    }
    if !q.moving || q.blockers.walls.count != 0 {
        return;
    }
    let alpha =
        sweep_circle_to_point((m.dir_x, m.dir_z), m.distance as i16, (px - from_x) as i16, (pz - from_z) as i16, reach);
    if alpha == -1 {
        return;
    }
    let alpha = alpha.max(0);
    if is_nearer_hit(HIT_WALL, alpha, q) && m.bottom >= post[1] {
        let x = from_x + mul12(m.offset[0] as i32, alpha as i32);
        let z = from_z + mul12(m.offset[2] as i32, alpha as i32);
        q.hit.at = alpha;
        q.hit.kind = HIT_WALL;
        q.hit.distance = reach_at(q, alpha);
        q.hit.mark = contact_mark(q);
        q.hit.normal_x = (x - px) as i16;
        q.hit.normal_z = (z - pz) as i16;
    }
}

/// Adds the post in the contact to the blockers as touched or nearly touched (`kind`) by a mover `distance` from its
/// centre, when the mover's bottom is below its top lowered by how far the mover's centre is outside it: pushing the
/// mover away from its centre, as deep as the radii overlap.
fn touch_post(q: &mut Query<'_>, kind: u32, distance: i32) {
    let contact = q.contact;
    let post = contact.vector;
    let outside = distance.wrapping_sub(contact.post_radius as i32);
    if q.mover.bottom as i32 >= (post[1] as i32).wrapping_add(outside) {
        let depth = (q.mover.radius as i32 + contact.post_radius as i32).wrapping_sub(distance) as i16;
        let (dx, dz) = ((q.from.0 as i32 - post[0] as i32) as i16, (q.from.1 as i32 - post[2] as i32) as i16);
        add_blocker(q, contact_mark(q), kind, dx, dz, depth);
    }
}

/// The ground under the mover's start from the post it stands on and the ground of the edges' slots 0 to 3: the
/// highest of them (the smallest height, Y down) if higher than the ground found so far.
pub(super) fn ground_from_edges(q: &mut Query<'_>, i: usize) {
    if q.start_cell.is_none() {
        return;
    }
    let c = q.chunks[i].collision;
    if let Some(index) = q.post
        && (q.post_top as i32) < q.ground.height
    {
        q.ground.height = q.post_top as i32;
        set_ground_place(q, i);
        q.ground.tilt_x = 0;
        q.ground.tilt_z = 0;
        if let Some(post) = c.posts.get(index - c.edges.len()) {
            q.ground.no_ground = post.no_height as u32;
            q.ground.kind = post.ground as i32;
        }
    }
    for slot in 0..GROUND_SLOTS {
        if let Some(surface) = q.grounds[slot].surface.and_then(|s| c.surfaces.get(s as usize)) {
            take_if_higher(q, i, surface);
        }
    }
}

/// The ground under the mover's start from the surfaces listed in grid cell `cell` (those enabled by their flag bit,
/// with a height): the highest of them if higher than the ground found so far.
pub(super) fn ground_from_cell(q: &mut Query<'_>, i: usize, cell: usize) {
    let c = q.chunks[i].collision;
    let Some(cell) = c.cells.get(cell) else { return };
    for &s in cell.surfaces.iter() {
        let Some(surface) = c.surfaces.get(s as usize) else { continue };
        if enabled(q.flags, surface.flag_bit) && surface.no_height != 1 {
            take_if_higher(q, i, surface);
        }
    }
}

/// Takes `surface` as the ground if, at the mover's start, it is higher (a smaller height) than the ground so far: its
/// height there (its height at its point plus its tilts times the distance from it), where it was measured, its tilt,
/// whether it has a height, its kind.
fn take_if_higher(q: &mut Query<'_>, i: usize, surface: &ChunkSurface) {
    let (from_x, from_z) = (q.from.0 as i32, q.from.1 as i32);
    let mut height = surface.height as i32;
    if surface.tilt_x != 0 {
        height = height.wrapping_add(mul12(surface.tilt_x as i32, from_x - surface.x as i32));
    }
    if surface.tilt_z != 0 {
        height = height.wrapping_add(mul12(surface.tilt_z as i32, from_z - surface.z as i32));
    }
    if height < q.ground.height {
        q.ground.height = height;
        set_ground_place(q, i);
        q.ground.tilt_x = surface.tilt_x as i32;
        q.ground.tilt_z = surface.tilt_z as i32;
        q.ground.no_ground = surface.no_height as u32;
        q.ground.kind = surface.ground as i32;
    }
}

/// Where the ground was measured: the mover's start on the map (1/256 metre).
fn set_ground_place(q: &mut Query<'_>, i: usize) {
    q.ground.x = (q.from.0 as i32).wrapping_add(q.chunks[i].x);
    q.ground.z = (q.from.1 as i32).wrapping_add(q.chunks[i].z);
}

/// Collides the mover with the other cylinder in the query (one that collides, not counted yet), when the move comes
/// near it and the two overlap in height: touching it, it is a blocker (`CHARACTER`); else, moving with nothing
/// touched yet, it may be the hit (`HIT_WALL`, its normal from the other's centre to the mover there).
pub(super) fn collide_with_cylinder(q: &mut Query<'_>) {
    let other = q.other;
    let m = q.mover;
    if (other.state as i32) < STATE_2 as i32 || q.count(other.mark) != 0 {
        return;
    }
    // The move's box against the other's, by the radii and the move's length.
    let (ox, oz) = (other.x, other.z);
    let bound = (other.reach as i32).wrapping_add(m.distance);
    if ox.wrapping_add(bound) < m.from_x || m.to_x < ox.wrapping_sub(bound) {
        return;
    }
    if oz.wrapping_add(bound) < m.from_z || m.to_z < oz.wrapping_sub(bound) || m.top > other.low {
        return;
    }
    let dx = m.from_x.wrapping_sub(ox);
    if m.bottom < other.high {
        return;
    }
    let dz = m.from_z.wrapping_sub(oz);
    let distance = length_xz(dx, dz);
    let alpha = sweep_circle_to_point(
        (m.dir_x, m.dir_z),
        m.distance as i16,
        ox.wrapping_sub(m.from_x) as i16,
        oz.wrapping_sub(m.from_z) as i16,
        other.reach,
    );
    if alpha == -1 {
        return;
    }
    if alpha == 0 {
        if q.find_contacts {
            let depth = (other.reach as i32).wrapping_sub(distance);
            add_blocker(q, other.mark, CHARACTER, dx as i16, dz as i16, depth as i16);
        }
    } else if q.moving && q.blockers.walls.count == 0 && is_nearer_hit(HIT_WALL, alpha, q) {
        let move_x = mul12(alpha as i32, m.offset[0] as i32);
        let move_z = mul12(alpha as i32, m.offset[2] as i32);
        q.hit.mark = other.mark;
        q.hit.at = alpha;
        q.hit.kind = HIT_WALL;
        q.hit.distance = reach_at(q, alpha);
        q.hit.normal_x = dx.wrapping_add(move_x) as i16;
        q.hit.normal_z = dz.wrapping_add(move_z) as i16;
    }
}

/// Collides the mover with the extra cylinders `extras` of character `body`, one by one as the other cylinder: its
/// reach is the radii's sum (`LOWER_STATE_OVERLAP` less when its collision state is lower than the mover's, compared
/// without sign); its bottom gives its high end and its top its low end, each with its height added (the game pairs
/// an extra cylinder's ends the other way round from a character's own: the Twinfeeler's run from above its bone down
/// to its place); on the first pass its contacts start at 0.
pub(super) fn collide_with_extras(q: &mut Query<'_>, body: usize, extras: &[Extra]) {
    for (k, extra) in extras.iter().enumerate() {
        let mut reach = (extra.radius as i32 >> 4) + q.mover.radius as i32;
        if (extra.state as i32 as u32) < q.mover.state as u32 {
            reach -= LOWER_STATE_OVERLAP;
        }
        let [x, y, z] = extra.position;
        q.other = super::collide::Other {
            x: x >> 4,
            z: z >> 4,
            high: ((extra.bottom as i32).wrapping_add(y) >> 4) as i16,
            low: ((extra.top as i32).wrapping_add(y) >> 4) as i16,
            reach: reach as i16,
            state: extra.state as u8,
            mark: Mark::Extra { body, extra: k },
        };
        if !q.second_pass {
            q.extra_contacts[body][k] = 0;
        }
        collide_with_cylinder(q);
    }
}

/// Splits the move `left`, scaled by `alpha` (how much of it the slope allows), into what the mover may do now
/// (`moved`) and what is left (`left`). Touching walls or characters, it does nothing now and what is left slides off
/// them; with no hit nearer than `alpha`, all of it now; else up to the hit, and what is left slides along the wall
/// hit, the part done now nudged off it.
pub(super) fn resolve_move(q: &mut Query<'_>, moved: &mut [i32; 3], left: &mut [i32; 3], alpha: i16) {
    let scaled_x = mul12(left[0], alpha as i32);
    let scaled_z = mul12(left[2], alpha as i32);
    if q.blockers.walls.count != 0 || q.blockers.characters.count != 0 {
        moved[0] = 0;
        moved[2] = 0;
        *left = [scaled_x, 0, scaled_z];
        slide_off_blockers(q.data, left, &mut q.blockers);
        return;
    }
    if q.hit.kind == HIT_NONE {
        *moved = [scaled_x, 0, scaled_z];
        left[0] = 0;
        left[2] = 0;
        return;
    }
    if alpha < q.hit.at {
        q.hit.kind = HIT_NONE;
        *moved = [scaled_x, 0, scaled_z];
        left[0] = 0;
        left[2] = 0;
        return;
    }
    moved[0] = mul12(left[0], q.hit.at as i32);
    moved[2] = mul12(left[2], q.hit.at as i32);
    left[0] = scaled_x.wrapping_sub(moved[0]);
    left[2] = scaled_z.wrapping_sub(moved[2]);
    // The hit's normal, scaled to length 1.0 (a short one is scaled up first).
    let (mut nx, mut nz) = (q.hit.normal_x as i32, q.hit.normal_z as i32);
    let square = nx.wrapping_mul(nx).wrapping_add(nz.wrapping_mul(nz));
    if square == 0 {
        // No normal (the mover's centre on the corner it hit): the game takes (-1, -1).
        (nx, nz) = (-1, -1);
    } else if square < 256 {
        let length = sqrt(square.wrapping_mul(256));
        nx = (nx << 16) / length;
        nz = (nz << 16) / length;
    } else {
        let length = sqrt(square);
        nx = (nx << 12) / length;
        nz = (nz << 12) / length;
    }
    // What is left, along the wall: (nz, -nx).
    let along = left[0].wrapping_mul(nz).wrapping_add(left[2].wrapping_mul(nx.wrapping_neg())) >> 12;
    left[0] = mul12(along, nz);
    left[2] = mul12(along, nx.wrapping_neg());
    if nx > THIRD {
        moved[0] = moved[0].wrapping_add(NUDGE);
    } else if nx < -THIRD {
        moved[0] = moved[0].wrapping_sub(NUDGE);
    }
    if nz > THIRD {
        moved[2] = moved[2].wrapping_add(NUDGE);
    } else if nz < -THIRD {
        moved[2] = moved[2].wrapping_sub(NUDGE);
    }
}

/// An angle's difference in 12 bits, as a signed value.
fn signed12(v: i32) -> i32 {
    (v << 20) >> 20
}

/// Turns the leftover move `offset` away from what blocks it. The characters touched count with the walls unless what
/// the walls leave free lies wholly behind the move; the walls nearly touched count too. With nothing left free the
/// move stops; else it is kept to the free arc (`keep_out_of_arc`), pushed out toward its middle (or, when the walls
/// nearly touched leave only part of it, toward the nearer end of that part) by the deepest overlap.
fn slide_off_blockers(data: &GameData, offset: &mut [i32; 3], b: &mut Blockers) {
    if b.characters.count != 0 {
        // What the walls touched and nearly touched leave free.
        let mut no_walls = false;
        let (mut start, mut end) = (0, 0);
        if b.walls.count != 0 {
            (start, end) = (b.walls.start, b.walls.end);
            if b.near_walls.count != 0 {
                (start, end) = crate::maths::clamp_arc(start, end, b.near_walls.start, b.near_walls.end);
            }
        } else if b.near_walls.count != 0 {
            (start, end) = (b.near_walls.start, b.near_walls.end);
        } else {
            no_walls = true;
        }
        let with_characters = no_walls || {
            let heading = atan2(offset[2], offset[0]) as i16 as i32;
            let end_behind = signed12(end - (heading - QUARTER_TURN)) as i16;
            let start_behind = signed12(start - (heading + QUARTER_TURN)) as i16;
            !(end_behind < 0 && start_behind > 0)
        };
        if with_characters {
            if b.walls.count == 0 {
                b.walls = b.characters;
                b.walls_depth = b.characters_depth;
            } else {
                b.walls.count = b.walls.count.wrapping_add(b.characters.count);
                (b.walls.start, b.walls.end) =
                    crate::maths::clamp_arc(b.walls.start, b.walls.end, b.characters.start, b.characters.end);
                b.walls_depth = b.walls_depth.max(b.characters_depth);
            }
        }
        if b.near_walls.count != 0 {
            if b.walls.count == 0 {
                b.walls = b.near_walls;
                b.walls_depth = 0;
            } else {
                b.walls.count = b.walls.count.wrapping_add(b.near_walls.count);
                (b.walls.start, b.walls.end) =
                    crate::maths::clamp_arc(b.walls.start, b.walls.end, b.near_walls.start, b.near_walls.end);
            }
        }
    }
    if b.walls.count == 0 {
        return;
    }
    let (arc_start, arc_end) = (b.walls.start, b.walls.end);
    if arc_start == arc_end {
        offset[0] = 0;
        offset[2] = 0;
        return;
    }
    // The middle of the free arc.
    let mut angle = ((arc_start + arc_end) >> 1) as i16 as i32;
    if arc_end < arc_start {
        angle = (angle + HALF_TURN) & (FULL_TURN - 1);
    }
    let (mut min, mut max) = (arc_start, arc_end);
    if b.near_walls.count != 0 {
        (min, max) = crate::maths::clamp_arc(min, max, b.near_walls.start, b.near_walls.end);
        min &= FULL_TURN - 1;
        max &= FULL_TURN - 1;
        if min == max {
            (min, max) = (arc_start, arc_end);
        }
        if min != max {
            let to_min = signed12(min - angle);
            let to_max = signed12(max - angle);
            if to_min >= 0 || to_max <= 0 {
                angle = if to_min.abs() < to_max.abs() { min } else { max };
            }
        }
    }
    let push = ((b.walls_depth as i32 + 2).min(16) * 16) as i16;
    keep_out_of_arc(data, offset, angle, min, max, push as i32);
}

/// Keeps the move `offset` (x, z) to the arc of directions `min`..`max`, as seen from the point `push` (at most
/// `MAX_PUSH`) out along `angle`: a move pointing outside the arc from there is moved onto the arc's nearer edge (its
/// part along that edge, none if it points back).
fn keep_out_of_arc(data: &GameData, offset: &mut [i32; 3], angle: i32, min: i32, max: i32, push: i32) {
    let angle = (angle & (FULL_TURN - 1)) as i16 as i32;
    let min = (min & (FULL_TURN - 1)) as i16 as i32;
    let max = (max & (FULL_TURN - 1)) as i16 as i32;
    let push = push.min(MAX_PUSH);
    let x = mul12(push, cos(data, angle));
    let z = mul12(push, sin(data, angle));
    let (dx, dz) = (offset[0].wrapping_sub(x), offset[2].wrapping_sub(z));
    // Angles counted from `min`, up to a turn on.
    let mut heading = atan2(dz, dx) & (FULL_TURN - 1);
    if heading < min {
        heading += FULL_TURN;
    }
    let mut edge = max;
    if edge < min {
        edge += FULL_TURN;
    }
    let other_edge = min + FULL_TURN;
    if edge < heading {
        if (edge + other_edge) >> 1 < heading {
            edge = other_edge;
        }
        let (edge_sin, edge_cos) = (sin(data, edge), cos(data, edge));
        let along = mul12(dx, edge_cos).wrapping_add(mul12(dz, edge_sin)).max(0);
        offset[0] = x.wrapping_add(mul12(along, edge_cos));
        offset[2] = z.wrapping_add(mul12(along, edge_sin));
    }
}

/// Sets the mover up for the second pass: its start moved by `moved` (what the first pass did), its move `left` (what
/// is left of it), the hit and the blockers cleared.
pub(super) fn start_second_pass(q: &mut Query<'_>, moved: [i32; 3], left: [i32; 3]) {
    let start = ((moved[0] >> 4) as i16, (moved[2] >> 4) as i16);
    let offset = ((left[0] >> 4) as i16, (left[2] >> 4) as i16);
    q.hit.kind = HIT_NONE;
    q.blockers.clear();
    let m = &mut q.mover;
    m.offset[0] = offset.0;
    m.offset[2] = offset.1;
    m.distance = length_xz(offset.0 as i32, offset.1 as i32);
    set_direction(q.data, m);
    m.from_x = m.from_x.wrapping_add(start.0 as i32);
    m.from_z = m.from_z.wrapping_add(start.1 as i32);
    m.to_x = m.from_x.wrapping_add(offset.0 as i32);
    m.to_z = m.from_z.wrapping_add(offset.1 as i32);
}

/// Turns the edge in the contact round, as if seen from its other side: its corners swapped, its direction reversed,
/// its surfaces and their slots swapped, the mover's move reversed, and the mover's places from the edge's ends (z
/// reversed, x from the length). No edge of the disc's chunk files lacks surface 0, so the game never needs it.
fn turn_edge_round(q: &mut Query<'_>) {
    let c = &mut q.contact;
    std::mem::swap(&mut c.corner0, &mut c.corner1);
    c.vector[0] = c.vector[0].wrapping_neg();
    c.vector[1] = c.vector[1].wrapping_neg();
    std::mem::swap(&mut c.surface0, &mut c.surface1);
    std::mem::swap(&mut c.slot0, &mut c.slot1);
    let r = &mut c.relative;
    r.movement = (r.movement.0.wrapping_neg(), r.movement.1.wrapping_neg());
    let length = c.vector[2];
    for end in [&mut r.from, &mut r.to] {
        end.1 = end.1.wrapping_neg();
        end.0 = length.wrapping_sub(end.0);
    }
}
