// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! A character's move against the map and the other characters (translation physics/collide.rs): the ground at a
//! point, the query and its two passes, the grid cells a move covers, the walls and drops around a character.
//!
//! The query sweeps a cylinder along its move in 1/256 metre (`Query`): against the elements of the grid cells the
//! move covers in each active chunk, then against the other characters' cylinders and the extra cylinders they carry
//! (cells.rs). What blocks the move splits it into what the cylinder may do now and what is left; when something
//! blocked it, a second pass tries what is left from where the first one stopped.

use super::*;

/// 1.0 in 4096ths.
pub(super) const ONE: i32 = 4096;

/// The ground height where there is none: 8 metres down, in world units and in the collision's.
const NO_GROUND_HEIGHT: i32 = 8 * 4096;
const NO_GROUND_HEIGHT_256: i32 = 8 * 256;

/// The ground height before any is found: 30 metres down (1/256 metre).
const GROUND_UNSET: i32 = 30 * 256;

/// How far above its position a character's cylinder starts: 0.02 metres.
const CYLINDER_LIFT: i32 = 81;

/// How much closer a character of a lower collision state may come: 0.06 metres (1/256 metre).
pub(super) const LOWER_STATE_OVERLAP: i32 = 15;

/// The ground kind `probe_ground` gives where two maps have no ground.
const GROUND_7: i32 = 7;

/// Character kinds.
const NOBODY: i32 = 0;
const HARRY: i32 = 1;
const GROANER: i32 = 4;
const WORMHEAD: i32 = 5;
const LARVAL_STALKER: i32 = 6;
const STALKER: i32 = 7;
const GREY_CHILD: i32 = 8;
const MUMBLER: i32 = 9;
const HANGED_SCRATCHER: i32 = 10;
const CREEPER: i32 = 11;
const ROMPER: i32 = 12;
const PUPPET_NURSE: i32 = 16;
const PUPPET_DOCTOR: i32 = 18;

/// The maps where `probe_ground` puts ground 4 metres down where there is none: map 5-1 (at z 0 and below), map 6-0
/// (the game's map numbers).
const MAP5_S01: i32 = 30;
const MAP6_S00: i32 = 33;

/// What blocks the move first: nothing, a wall met head on (an edge along its length, a post, another cylinder), the
/// end of an edge.
pub(super) const HIT_NONE: i32 = 0;
pub(super) const HIT_WALL: i32 = 1;
pub(super) const HIT_CORNER: i32 = 2;

/// What a contact counts in: a map element of a placed chunk, a character, an extra cylinder of a character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mark {
    #[default]
    None,
    Element { chunk: usize, index: usize },
    Body(usize),
    Extra { body: usize, extra: usize },
}

/// The moving cylinder (1/256 metre): its collision state, whether it keeps off drops, its move (its length, the move,
/// its direction's cosine and sine), where it starts and ends, its radius, top and bottom.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Mover {
    pub state: i32,
    pub walls_at_drops: bool,
    pub distance: i32,
    pub offset: [i16; 3],
    pub dir_x: i16,
    pub dir_z: i16,
    pub from_x: i32,
    pub from_z: i32,
    pub to_x: i32,
    pub to_z: i32,
    pub radius: i16,
    pub top: i16,
    pub bottom: i16,
}

/// What the mover would hit first along its move: what kind, at which fraction of the move, how far along, the normal
/// on the ground plane, what it counts in.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Hit {
    pub kind: i32,
    pub at: i16,
    pub distance: i16,
    pub normal_x: i16,
    pub normal_z: i16,
    pub mark: Mark,
}

/// A count of contacts and the arc of directions they all leave free (start, end).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Arc {
    pub count: u32,
    pub start: i32,
    pub end: i32,
}

/// The directions that block the move: walls touched, walls nearly touched (each kept by what it counts in) and characters touched, and how deep the mover is in the walls and in the characters.
#[derive(Clone, Debug, Default)]
pub(super) struct Blockers {
    pub walls: Arc,
    pub walls_depth: i16,
    pub near_walls: Arc,
    pub near_marks: Vec<Mark>,
    pub characters: Arc,
    pub characters_depth: i16,
}

impl Blockers {
    pub fn clear(&mut self) {
        self.walls.count = 0;
        self.walls_depth = 0;
        self.near_walls.count = 0;
        self.characters_depth = 0;
        self.characters.count = 0;
    }
}

/// The ground found so far: its height where it was found and that place (1/256 metre), its tilt, whether it has no
/// height, its kind.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct GroundFound {
    pub height: i32,
    pub x: i32,
    pub z: i32,
    pub tilt_x: i32,
    pub tilt_z: i32,
    pub no_ground: u32,
    pub kind: i32,
}

/// The ground one slot of edges gives (slots 0 to 3, `GROUND_SLOTS`): where the mover is next to the nearest edge of
/// the slot (0 none yet), the surface on the mover's side, how far past the edge's end, how far from it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct EdgeGround {
    pub side: u32,
    pub surface: Option<u32>,
    pub past_end: i16,
    pub distance: i32,
}

/// The game's rule: the edges give a ground from slots 0 to 3 only, the four ground candidates; an edge of slot 4 to 7
/// has no candidate and notes nothing (decision GROUNDSLOTS, `cells::note_edge_ground`).
pub(super) const GROUND_SLOTS: usize = 4;

/// The game's rule: the marks of the first 8 walls nearly touched in a pass are kept, and a contact is counted on at
/// most those 8.
pub(super) const NEAR_WALL_MARKS: u32 = 8;

impl EdgeGround {
    /// A slot with no edge found yet.
    pub const EMPTY: EdgeGround = EdgeGround { side: 0, surface: None, past_end: 0, distance: i32::MAX };
}

/// Where the mover is relative to the edge being tested, in the edge's frame (x along it from its first corner, z
/// across it; surface 0 on the side z >= 0): its start, its end, beside the edge or past an end, how far from it, how
/// far past the end, its move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct EdgeOffset {
    pub from: (i16, i16),
    pub to: (i16, i16),
    pub side: u32,
    pub distance: i32,
    pub past_end: i16,
    pub movement: (i16, i16),
}

/// The element being tested: its chunk and number; an edge's direction and length (or a post's place, y its top) and
/// its corners, its surfaces with their slots and whether they have no height; a post's radius and whether it has no
/// height; where the mover is relative to an edge.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Contact {
    pub chunk: usize,
    pub index: usize,
    pub no_height: u8,
    pub vector: [i16; 3],
    pub surface0: Option<u32>,
    pub surface1: Option<u32>,
    pub post_radius: i16,
    pub slot0: u8,
    pub slot1: u8,
    pub no_height0: u8,
    pub no_height1: u8,
    pub corner0: [i16; 3],
    pub corner1: [i16; 3],
    pub relative: EdgeOffset,
}

/// The other cylinder being tested (1/256 metre): its place on the ground plane, its highest and lowest points (Y
/// down), its radius plus the mover's, its collision state, what it counts in.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Other {
    pub x: i32,
    pub z: i32,
    pub high: i16,
    pub low: i16,
    pub reach: i16,
    pub state: u8,
    pub mark: Mark,
}

/// One cylinder's query: the pass and what it looks for, the collision flags, the mover, the hit, the blockers, the
/// ground; in the chunk being tested, where the mover starts and ends, the grid cells its move covers, the cell it
/// starts in, the ground the edges give and the post it stands on; the element or the cylinder being tested; the
/// placed chunks, their marks, and the contact counts of the characters and their extra cylinders.
pub(super) struct Query<'q> {
    pub second_pass: bool,
    pub moving: bool,
    pub find_contacts: bool,
    pub find_ground: bool,
    pub flags: u16,
    pub mover: Mover,
    pub hit: Hit,
    pub blockers: Blockers,
    pub ground: GroundFound,
    pub from: (i16, i16),
    pub to: (i16, i16),
    pub first_x: i32,
    pub first_z: i32,
    pub count_x: i32,
    pub count_z: i32,
    pub start_cell: Option<usize>,
    pub grounds: Vec<EdgeGround>,
    pub post: Option<usize>,
    pub post_top: i16,
    pub contact: Contact,
    pub other: Other,
    pub chunks: &'q [Placed<'q>],
    pub checks: &'q mut [ChunkChecks],
    pub contacts: Vec<u8>,
    pub extra_contacts: Vec<Vec<u8>>,
    pub data: &'q GameData,
}

impl<'q> Query<'q> {
    /// A query for `cylinder` moving by `offset`: the mover, nothing blocking yet, no ground found yet.
    fn new(
        space: &Space<'q>, checks: &'q mut [ChunkChecks], flags: u16, offset: [i32; 3], cylinder: &Cylinder,
        walls_at_drops: bool,
    ) -> Query<'q> {
        Query {
            second_pass: false,
            moving: false,
            find_contacts: false,
            find_ground: false,
            flags,
            mover: mover(space.data, offset, cylinder, walls_at_drops),
            hit: Hit::default(),
            blockers: Blockers::default(),
            ground: GroundFound { height: GROUND_UNSET, no_ground: 1, kind: GROUND_DEFAULT, ..GroundFound::default() },
            from: (0, 0),
            to: (0, 0),
            first_x: 0,
            first_z: 0,
            count_x: 0,
            count_z: 0,
            start_cell: None,
            grounds: vec![EdgeGround::EMPTY; GROUND_SLOTS],
            post: None,
            post_top: 0,
            contact: Contact::default(),
            other: Other::default(),
            chunks: space.chunks,
            checks,
            contacts: vec![0; space.bodies.len()],
            extra_contacts: space.bodies.iter().map(|b| vec![0; b.shape.extras.len()]).collect(),
            data: space.data,
        }
    }

    /// One more contact on what `mark` counts in.
    pub fn bump(&mut self, mark: Mark) {
        match mark {
            Mark::None => {}
            Mark::Element { chunk, index } => {
                if let Some(m) = self.checks.get_mut(chunk).and_then(|c| c.checks.marks.get_mut(index)) {
                    *m = m.wrapping_add(1);
                }
            }
            Mark::Body(b) => self.contacts[b] = self.contacts[b].wrapping_add(1),
            Mark::Extra { body, extra } => {
                let c = &mut self.extra_contacts[body][extra];
                *c = c.wrapping_add(1);
            }
        }
    }

    /// The contacts counted on a character or an extra cylinder.
    pub fn count(&self, mark: Mark) -> u8 {
        match mark {
            Mark::Body(b) => self.contacts[b],
            Mark::Extra { body, extra } => self.extra_contacts[body][extra],
            _ => 0,
        }
    }
}

/// The moving cylinder for `cylinder` moving by `offset` (world units): the move in 1/256 metre, its length and
/// direction (along x for no move), where it starts and ends, its radius, top, bottom and collision state.
fn mover(data: &GameData, offset: [i32; 3], cylinder: &Cylinder, walls_at_drops: bool) -> Mover {
    let offset = offset.map(|v| (v >> 4) as i16);
    let (dx, dz) = (offset[0] as i32, offset[2] as i32);
    let from_x = cylinder.position[0] >> 4;
    let from_z = cylinder.position[2] >> 4;
    let y = cylinder.position[1];
    let mut m = Mover {
        state: cylinder.state as i32,
        walls_at_drops,
        distance: sqrt(dx.wrapping_mul(dx).wrapping_add(dz.wrapping_mul(dz))),
        offset,
        dir_x: 0,
        dir_z: 0,
        from_x,
        from_z,
        to_x: from_x.wrapping_add(dx),
        to_z: from_z.wrapping_add(dz),
        radius: ((cylinder.radius as i32) >> 4) as i16,
        top: ((cylinder.top as i32).wrapping_add(y) >> 4) as i16,
        bottom: ((cylinder.bottom as i32).wrapping_add(y) >> 4) as i16,
    };
    set_direction(data, &mut m);
    m
}

/// The mover's direction: the cosine and sine of its move's heading, along x for no move.
pub(super) fn set_direction(data: &GameData, m: &mut Mover) {
    if m.distance != 0 {
        let heading = atan2(m.offset[2] as i32, m.offset[0] as i32) as i16 as i32;
        m.dir_x = cos(data, heading) as i16;
        m.dir_z = sin(data, heading) as i16;
    } else {
        m.dir_x = ONE as i16;
        m.dir_z = 0;
    }
}

/// The ground height at (`x`, `z`) (1/256 metre) on the ground the query found: its plane through the place it was
/// found at; 8 metres down if it found a drop.
pub(super) fn ground_height_at(x: i32, z: i32, q: &Query<'_>) -> i32 {
    if q.ground.kind != GROUND_NONE {
        let along_x = q.ground.tilt_x.wrapping_mul(x.wrapping_sub(q.ground.x)) >> 12;
        let along_z = q.ground.tilt_z.wrapping_mul(z.wrapping_sub(q.ground.z)) >> 12;
        return along_x.wrapping_add(along_z).wrapping_add(q.ground.height);
    }
    NO_GROUND_HEIGHT_256
}

impl Physics {
    /// The ground at (`x`, `z`): from the active chunk there; 8 metres down, flat, where the map's chunk there is not
    /// read yet, where there is no chunk, or where the chunk has no ground.
    pub fn ground_at(&mut self, space: &Space<'_>, x: i32, z: i32) -> Surface {
        let chunk = match (space.under)(x, z) {
            Under::NotRead => return Surface { height: NO_GROUND_HEIGHT, tilt_x: 0, tilt_z: 0, kind: GROUND_DEFAULT as i8 },
            Under::NoChunk => None,
            Under::Chunk(i) => Some(i),
        };
        let flags = self.flags;
        let checks = self.checks_for(space.chunks);
        // A point: a cylinder with no size and no move (its collision state is not read here).
        let point = Cylinder { position: [x, 0, z], ..Cylinder::default() };
        let mut q = Query::new(space, checks, flags, [0, 0, 0], &point, false);
        q.moving = false;
        q.find_contacts = false;
        q.find_ground = true;
        if let Some(i) = chunk {
            collide_with_chunk(&mut q, i);
        }
        let (kind, height) = if q.ground.no_ground == 1 {
            (GROUND_DEFAULT as i8, NO_GROUND_HEIGHT)
        } else {
            (q.ground.kind as i8, ground_height_at(q.mover.from_x, q.mover.from_z, &q) << 4)
        };
        Surface { height, tilt_x: q.ground.tilt_x as i16, tilt_z: q.ground.tilt_z as i16, kind }
    }

    /// Probes the ground at (`x`, `z`) into `probe`, unless it holds that point already. Ground of the default kind
    /// (what `ground_at` gives where it finds none) and a drop count as 8 metres down, except on two maps (`map`, the
    /// game's map number): 4 metres down, ground kind 7 (map 6-0, and on map 5-1 the default kind at z 0 and below).
    pub fn probe_ground(&mut self, space: &Space<'_>, x: i32, z: i32, map: i32) {
        if self.probe.kind != -1 && self.probe.x == x && self.probe.z == z {
            return;
        }
        self.probe.surface = self.ground_at(space, x, z);
        self.probe.x = x;
        self.probe.z = z;
        let mut kind = self.probe.surface.kind as i32;
        let height = match kind {
            GROUND_DEFAULT => {
                if map == MAP5_S01 && z <= 0 || map == MAP6_S00 {
                    kind = GROUND_7;
                    4 * 4096
                } else {
                    NO_GROUND_HEIGHT
                }
            }
            GROUND_NONE => {
                if map == MAP6_S00 {
                    kind = GROUND_7;
                    4 * 4096
                } else {
                    NO_GROUND_HEIGHT
                }
            }
            _ => self.probe.surface.height,
        };
        self.probe.y = height;
        self.probe.kind = kind;
    }

    /// The ground height at (`x`, `z`), through `probe_ground`.
    pub fn ground_height(&mut self, space: &Space<'_>, x: i32, z: i32, map: i32) -> i32 {
        self.probe_ground(space, x, z, map);
        self.probe.y
    }

    /// The ground's kind at (`x`, `z`), through `probe_ground`.
    pub fn ground_kind_at(&mut self, space: &Space<'_>, x: i32, z: i32, map: i32) -> i32 {
        self.probe_ground(space, x, z, map);
        self.probe.kind
    }

    /// Moves character `who` (its place in `space.bodies`) by `offset` against the map and the other characters, then
    /// keeps it off walls and drops: the move it may make, the ground and the ceiling, and 1 when it was blocked (or
    /// is off the read map), else 0.
    pub fn collide_character(&mut self, space: &Space<'_>, who: usize, offset: [i32; 3]) -> (i32, CollisionResult) {
        let mut result = CollisionResult::default();
        let response = self.collide_character_move(space, &mut result, who, offset);
        let response = self.check_ground_around(space, &mut result, who, response);
        (response, result)
    }

    /// Harry stuck against a corner of walls: the ground at 16 points a metre around `at` (from the heading's low 4
    /// bits on, a sixteenth of a turn apart); the level halfway between the highest and the lowest of them, but at
    /// least 0.1 metre above `ground`; from the lowest point, the points on clockwise still below that level.
    /// `result`'s offset becomes a sixteenth of a metre toward the middle of them. The counter-clockwise search never
    /// runs (the game's own: its loop's bound is the lowest point's number less 16, below where it starts).
    fn push_toward_drop(&mut self, space: &Space<'_>, result: &mut CollisionResult, at: [i32; 3], ground: i32, heading: i32) {
        let data = space.data;
        let mut heights = [0i32; 16];
        // Y is down: the lowest ground has the greatest height.
        let mut lowest_height = -30 * 4096;
        let mut highest_height = 30 * 4096;
        let mut lowest = 0i32;
        for i in 0..16 {
            let angle = (heading & 0xF) + i * 256;
            let x = at[0].wrapping_add(sin(data, angle));
            let z = at[2].wrapping_add(cos(data, angle));
            let height = self.ground_at(space, x, z).height;
            heights[i as usize] = height;
            if lowest_height < height {
                lowest_height = height;
                lowest = i;
            }
            if height < highest_height {
                highest_height = height;
            }
        }
        let mut level = lowest_height.wrapping_add(highest_height) >> 1;
        if level < ground.wrapping_sub(MARGIN) {
            level = ground.wrapping_sub(MARGIN);
        }
        let mut right = lowest;
        let mut i = lowest + 1;
        while i < lowest + 16 && level < heights[(i & 0xF) as usize] {
            right = i;
            i += 1;
        }
        let left = lowest;
        let angle = ((left + right) << 8) >> 1;
        result.offset[0] = sin(data, angle).wrapping_mul(256) >> 12;
        result.offset[2] = cos(data, angle).wrapping_mul(256) >> 12;
    }

    /// After a character's query (`response`: -1 when it was stuck in a corner of walls): pushes Harry, if alive,
    /// toward a drop when it was stuck; then, for Harry and most monsters, checks the ground the query gave against 9
    /// points around it (0.2 metres away): a step up of more than half a metre counts only if at least 3 of them are
    /// that high too (else the ground is taken at its feet), and over a drop the ground is the height of the last
    /// point around that has ground. 1 if it was stuck, else `response`.
    fn check_ground_around(&mut self, space: &Space<'_>, result: &mut CollisionResult, who: usize, response: i32) -> i32 {
        let data = space.data;
        let body = space.bodies[who];
        let mut response = response;
        if response == -1 {
            response = 1;
            if body.harry && body.health > 0 {
                self.push_toward_drop(space, result, body.position, body.position[1], body.heading);
            }
        }
        let checked = matches!(
            body.kind,
            HARRY | GROANER | WORMHEAD | LARVAL_STALKER | STALKER | GREY_CHILD | MUMBLER | CREEPER | ROMPER | PUPPET_NURSE
                | PUPPET_DOCTOR
        );
        if !checked {
            return response;
        }
        // Half a metre up.
        let wall_top = body.position[1].wrapping_sub(2048);
        let over_drop = result.ground.kind as i32 == GROUND_NONE;
        if !over_drop && result.ground.height >= wall_top {
            return response;
        }
        let mut walls = 0;
        let mut kind = GROUND_NONE;
        let mut height = 0;
        for i in 0..9 {
            // 370/9 degrees apart, 0.2 metres away.
            let x = body.position[0].wrapping_add(sin(data, i * 467).wrapping_mul(819) >> 12);
            let z = body.position[2].wrapping_add(cos(data, i * 467).wrapping_mul(819) >> 12);
            let s = self.ground_at(space, x, z);
            if over_drop {
                if s.kind as i32 != GROUND_NONE {
                    kind = s.kind as i32;
                    height = s.height;
                }
            } else if s.height < wall_top {
                walls += 1;
            }
        }
        if over_drop {
            if kind != GROUND_NONE {
                result.ground.height = height;
                result.ground.kind = GROUND_NONE as i8;
            }
        } else if walls < 3 {
            result.ground.height = body.position[1];
        }
        response
    }

    /// Character `who`'s query: its cylinder (from its shape, lifted 0.02 metres), moved by `offset`, against the
    /// active chunks and the characters it collides with. Where the map's chunk under it is not read yet, no
    /// collision: 1 with the ground 8 metres down. Else the query's result (1 blocked, 0 not, -1 stuck in a corner).
    fn collide_character_move(&mut self, space: &Space<'_>, result: &mut CollisionResult, who: usize, offset: [i32; 3]) -> i32 {
        let body = space.bodies[who];
        let shape = body.shape;
        let position = [
            body.position[0].wrapping_add(shape.cylinder_x as i32),
            body.position[1].wrapping_sub(CYLINDER_LIFT),
            body.position[2].wrapping_add(shape.cylinder_z as i32),
        ];
        if (space.under)(body.position[0], body.position[2]) == Under::NotRead {
            *result = no_collision([0, 0, 0], NO_GROUND_HEIGHT);
            return 1;
        }
        let cylinder =
            Cylinder { position, top: shape.top, bottom: shape.bottom, radius: shape.radius, state: shape.state };
        let walls_at_drops = matches!(body.kind, HARRY | GROANER | WORMHEAD | ROMPER);
        let listed = collidable(space.bodies, Some(who), true);
        self.collide_cylinder(space, result, offset, &cylinder, walls_at_drops, &listed)
    }

    /// The query: moves `cylinder` by `offset` against the active chunks and the characters `listed` (their cylinders
    /// and the extra cylinders they carry), in up to two passes: when something blocked the first, the second tries
    /// what is left of the move from where it stopped (what blocked it counted, so it is left out). `result` gets the
    /// move it may make, the ground there and the ceiling. -1 when stuck in a corner of walls (the walls touched leave
    /// one direction only), else 1 if there was a second pass, 0 if not. A cylinder of state `STATE_NO_MAP` doesn't
    /// collide.
    fn collide_cylinder(
        &mut self, space: &Space<'_>, result: &mut CollisionResult, offset: [i32; 3], cylinder: &Cylinder,
        walls_at_drops: bool, listed: &[usize],
    ) -> i32 {
        if cylinder.state == STATE_NO_MAP {
            *result = no_collision(offset, cylinder.position[1]);
            return 0;
        }
        let mut offset = offset;
        slow_down_near_characters(space, &mut offset, cylinder, listed);
        result.ceiling = self.ceiling_height(space.data, &mut offset, cylinder, cylinder.radius as i32, cylinder.top as i32);
        let flags = self.flags;
        let checks = self.checks_for(space.chunks);
        let mut q = Query::new(space, checks, flags, offset, cylinder, walls_at_drops);
        let mut left = offset;
        let mut moved = [0i32; 3];
        result.offset = [0, offset[1], 0];
        let mut stuck = false;
        loop {
            // The first pass also finds the contacts and the ground.
            let first = !q.second_pass;
            q.moving = q.mover.distance != 0;
            q.find_contacts = first;
            q.find_ground = first;
            for i in 0..space.chunks.len() {
                collide_with_chunk(&mut q, i);
            }
            if q.blockers.walls.count != 0 && q.blockers.walls.start == q.blockers.walls.end {
                stuck = true;
            }
            for &c in listed {
                let other = space.bodies[c];
                let shape = other.shape;
                let mut reach = ((shape.radius as i32) >> 4).wrapping_add(q.mover.radius as i32);
                if (shape.state as i32 as u32) < (q.mover.state as u32) {
                    reach = reach.wrapping_sub(LOWER_STATE_OVERLAP);
                }
                let y = other.position[1];
                q.other = Other {
                    x: other.position[0].wrapping_add(shape.cylinder_x as i32) >> 4,
                    z: other.position[2].wrapping_add(shape.cylinder_z as i32) >> 4,
                    high: ((shape.top as i32).wrapping_add(y) >> 4) as i16,
                    low: ((shape.bottom as i32).wrapping_add(y) >> 4) as i16,
                    reach: reach as i16,
                    state: shape.state as u8,
                    mark: Mark::Body(c),
                };
                if !q.second_pass {
                    q.contacts[c] = 0;
                }
                cells::collide_with_cylinder(&mut q);
                cells::collide_with_extras(&mut q, c, &shape.extras);
            }
            let alpha = slope_factor(&q);
            cells::resolve_move(&mut q, &mut moved, &mut left, alpha);
            result.offset[0] = result.offset[0].wrapping_add(moved[0]);
            result.offset[2] = result.offset[2].wrapping_add(moved[2]);
            if q.second_pass {
                break;
            }
            // Count a contact on what blocked the move: the walls nearly touched (the first `NEAR_WALL_MARKS`) when
            // walls or characters were touched, else the element hit.
            if q.blockers.walls.count != 0 || q.blockers.characters.count != 0 {
                count_near_walls(&mut q);
            } else if q.hit.kind != HIT_NONE {
                q.bump(q.hit.mark);
            } else {
                break;
            }
            q.second_pass = true;
            cells::start_second_pass(&mut q, moved, left);
        }
        if q.ground.no_ground == 1 {
            result.ground.kind = GROUND_DEFAULT as i8;
            result.ground.height = NO_GROUND_HEIGHT;
        } else {
            result.ground.kind = q.ground.kind as i8;
            let x = q.mover.from_x.wrapping_add(moved[0] >> 4);
            let z = q.mover.from_z.wrapping_add(moved[2] >> 4);
            result.ground.height = ground_height_at(x, z, &q) << 4;
        }
        result.ground.tilt_x = q.ground.tilt_x as i16;
        result.ground.tilt_z = q.ground.tilt_z as i16;
        if stuck {
            return -1;
        }
        q.second_pass as i32
    }
}

/// A move with no collision: the move `offset`, flat default ground at `ground_height`, no ceiling.
fn no_collision(offset: [i32; 3], ground_height: i32) -> CollisionResult {
    CollisionResult {
        offset,
        ground: Surface { height: ground_height, tilt_x: 0, tilt_z: 0, kind: GROUND_DEFAULT as i8 },
        ceiling: NO_CEILING,
    }
}

/// The characters `excluded` collides with, by their places in `bodies` (the characters other than Harry in their
/// order, then Harry). A character collides unless its collision state is ignored, or the player's when
/// `skip_player`; with `skip_player`, one moving in state 4 collides only with characters of state 4 and up. None
/// when `excluded` is no one, ignored, or (with `skip_player`) the player's.
pub(super) fn collidable(bodies: &[Body<'_>], excluded: Option<usize>, skip_player: bool) -> Vec<usize> {
    if let Some(e) = excluded {
        let state = bodies[e].shape.state;
        if bodies[e].kind == NOBODY || state == STATE_IGNORE || state == STATE_PLAYER && skip_player {
            return Vec::new();
        }
    }
    let order = (0..bodies.len()).filter(|&i| !bodies[i].harry).chain((0..bodies.len()).filter(|&i| bodies[i].harry));
    order
        .filter(|&i| {
            let body = &bodies[i];
            if body.kind == NOBODY {
                return false;
            }
            let state = body.shape.state;
            state != STATE_IGNORE
                && (state != STATE_PLAYER || !skip_player)
                && Some(i) != excluded
                && (!skip_player
                    || excluded.is_none_or(|e| bodies[e].shape.state != STATE_4 || state >= bodies[e].shape.state))
        })
        .collect()
}

/// Slows `offset` (x and z) for the characters `listed` the cylinder walks into: each of a lower collision state (not
/// ignored, not the player's) that overlaps it in height and is within reach (the radii plus 0.1 metre) takes off up
/// to 0.4 (a Hanged Scratcher 0.6) of the speed, the more the more it is straight ahead; at least 0.4 is left.
fn slow_down_near_characters(space: &Space<'_>, offset: &mut [i32; 3], cylinder: &Cylinder, listed: &[usize]) {
    let data = space.data;
    let mut speed = ONE;
    let heading = atan2(offset[0], offset[2]);
    for &c in listed {
        let body = space.bodies[c];
        let shape = body.shape;
        let state = shape.state;
        if state == STATE_IGNORE || state == STATE_PLAYER || state >= cylinder.state {
            continue;
        }
        let y = body.position[1];
        let top = (shape.top as i32).wrapping_add(y);
        let bottom = (shape.bottom as i32).wrapping_add(y);
        let own_top = (cylinder.top as i32).wrapping_add(cylinder.position[1]);
        let own_bottom = (cylinder.bottom as i32).wrapping_add(cylinder.position[1]);
        if top > own_bottom || bottom < own_top {
            continue;
        }
        let dx = body.position[0].wrapping_add(shape.cylinder_x as i32).wrapping_sub(cylinder.position[0]);
        let dz = body.position[2].wrapping_add(shape.cylinder_z as i32).wrapping_sub(cylinder.position[2]);
        let distance = crate::maths::length(dx, 0, dz);
        if shape.radius as i32 + cylinder.radius as i32 + MARGIN < distance {
            continue;
        }
        // Straight ahead slows 1.5, held to the most.
        let ahead = cos(data, atan2(dx, dz).wrapping_sub(heading)).wrapping_mul(6144) >> 12;
        let most = if body.kind == HANGED_SCRATCHER { 2457 } else { 1638 };
        speed = speed.wrapping_sub(ahead.max(0).min(most));
    }
    let speed = speed.max(1638);
    offset[0] = speed.wrapping_mul(offset[0]) >> 12;
    offset[2] = speed.wrapping_mul(offset[2]) >> 12;
}

/// Collides the mover with placed chunk `i`: tests the grid cells its move covers (each element once per pass), then
/// in the first pass finds the ground from the edges and from the cell it starts in. Nothing for a chunk with no
/// surfaces, edges or posts, or one the move doesn't reach.
pub(super) fn collide_with_chunk(q: &mut Query<'_>, i: usize) {
    let c = q.chunks[i].collision;
    if c.surfaces.is_empty() && c.edges.is_empty() && c.posts.is_empty() {
        return;
    }
    if !enter_chunk(q, i) {
        return;
    }
    if !q.second_pass {
        q.checks[i].checks.begin();
    }
    let cells_x = c.cells_x as i32;
    for z in q.first_z..q.first_z + q.count_z {
        for x in q.first_x..q.first_x + q.count_x {
            cells::test_cell(q, i, (z * cells_x + x) as usize);
        }
    }
    if !q.second_pass {
        q.checks[i].checks.end();
    }
    if q.find_ground {
        cells::ground_from_edges(q, i);
        if let Some(cell) = q.start_cell {
            cells::ground_from_cell(q, i, cell);
        }
    }
}

/// Counts a contact on each wall nearly touched whose mark is kept: the first min(count, `NEAR_WALL_MARKS`).
pub(super) fn count_near_walls(q: &mut Query<'_>) {
    let count = q.blockers.near_walls.count.min(NEAR_WALL_MARKS) as usize;
    for i in 0..count {
        let mark = q.blockers.near_marks.get(i).copied().unwrap_or_default();
        q.bump(mark);
    }
}

/// Enters placed chunk `i` if the move reaches it: the cells it covers, where it starts and ends relative to the
/// chunk, the cell it starts in (none outside the grid) and, inside, no ground from the edges yet. False if the move
/// doesn't reach it.
fn enter_chunk(q: &mut Query<'_>, i: usize) -> bool {
    if !cells_covered(q, i) {
        return false;
    }
    let placed = q.chunks[i];
    let c = placed.collision;
    q.from = (q.mover.from_x.wrapping_sub(placed.x) as i16, q.mover.from_z.wrapping_sub(placed.z) as i16);
    q.to = (q.mover.to_x.wrapping_sub(placed.x) as i16, q.mover.to_z.wrapping_sub(placed.z) as i16);
    // The cell along one axis (toward zero: a place just before the grid's start is in its first cell), if the
    // chunk has a grid and it is on it.
    let size = c.cell_size as i32;
    let cell = |at: i16, cells: u32| (cells > 0).then(|| at as i32 / size).filter(|&n| n >= 0 && n < cells as i32);
    if let (Some(x), Some(z)) = (cell(q.from.0, c.cells_x), cell(q.from.1, c.cells_z)) {
        q.start_cell = Some((z * c.cells_x as i32 + x) as usize);
        q.post = None;
        q.grounds.clear();
        q.grounds.resize(GROUND_SLOTS, EdgeGround::EMPTY);
    } else {
        q.start_cell = None;
    }
    true
}

/// The grid cells of placed chunk `i` the move covers (its box, widened by the radius, held to the grid): the first
/// cell and the count each way. False if the box is off the grid.
fn cells_covered(q: &mut Query<'_>, i: usize) -> bool {
    let placed = q.chunks[i];
    let c = placed.collision;
    let size = c.cell_size as i32;
    let width = size.wrapping_mul(c.cells_x as i32);
    let depth = size.wrapping_mul(c.cells_z as i32);
    let m = &q.mover;
    let (mut x0, mut x1) = (m.from_x.wrapping_sub(placed.x), m.to_x.wrapping_sub(placed.x));
    if x1 < x0 {
        std::mem::swap(&mut x0, &mut x1);
    }
    let (x0, x1) = (x0.wrapping_sub(m.radius as i32), x1.wrapping_add(m.radius as i32));
    let (mut z0, mut z1) = (m.from_z.wrapping_sub(placed.z), m.to_z.wrapping_sub(placed.z));
    if z1 < z0 {
        std::mem::swap(&mut z0, &mut z1);
    }
    let (z0, z1) = (z0.wrapping_sub(m.radius as i32), z1.wrapping_add(m.radius as i32));
    if width < x0 || depth < z0 || x1 < 0 || z1 < 0 {
        return false;
    }
    // Below 0 is 0, then above `max` is `max`.
    let hold = |v: i32, max: i32| if v < 0 { 0 } else if v > max { max } else { v };
    let (x0, z0) = (hold(x0, width.wrapping_sub(1)), hold(z0, depth.wrapping_sub(1)));
    let (x1, z1) = (hold(x1, width.wrapping_sub(1)), hold(z1, depth.wrapping_sub(1)));
    if c.cells_x == 0 || c.cells_z == 0 {
        // No grid: no cells to test.
        (q.first_x, q.first_z, q.count_x, q.count_z) = (0, 0, 0, 0);
        return true;
    }
    q.first_x = x0 / size;
    q.first_z = z0 / size;
    q.count_x = (x1 / size).wrapping_sub(q.first_x).wrapping_add(1);
    q.count_z = (z1 / size).wrapping_sub(q.first_z).wrapping_add(1);
    true
}

/// How much of the move a slope lets the mover make (4096ths): all of it when no ground was found, when the ground at
/// the end is below its feet or the same as where it was found; else the move's length over the length of the move
/// up the slope.
fn slope_factor(q: &Query<'_>) -> i16 {
    if q.ground.height == GROUND_UNSET {
        return ONE as i16;
    }
    let m = &q.mover;
    let ground = ground_height_at(m.to_x, m.to_z, q);
    let feet = (m.bottom as i32).wrapping_add(m.offset[1] as i32);
    if feet < ground || ground == q.ground.height {
        return ONE as i16;
    }
    let distance = m.distance;
    let rise = ground.wrapping_sub(m.bottom as i32);
    let up_slope = sqrt(distance.wrapping_mul(distance).wrapping_add(rise.wrapping_mul(rise)));
    // The game's rule for a mover with no move and no rise (no length up the slope): its slope factor is -1 (the move's
    // length 0 or more), which the move then uses. It happens in play: a mover not kept from drops standing still at
    // the bottom of one (the ground there taken 8 metres down, the drop's surface found higher; the disc has 210 drop
    // surfaces), or a second pass whose move left is under 1/16 metre with the mover's bottom on the ground at its end.
    let along = distance << 12;
    (if up_slope == 0 { if along >= 0 { -1 } else { 1 } } else { along.wrapping_div(up_slope) }) as i16
}
