// Silent Hill Rust Remaster. Copyright (C) 2026 Majbal87.
// The game's rules are translated from silent-hill-decomp, Copyright (C) 2026 shdecompilations.
// SPDX-License-Identifier: GPL-3.0-only
// Keep this notice and the credit: COPYRIGHT.md, ADDITIONAL-TERMS.md.
// https://github.com/majbal87/silent-hill-rust-remaster

//! The collision on small made-up chunks, a frame at a time (each frame one query, its move applied as the game's
//! callers apply it), with values worked from the translation's maths (port/v2/native/src/physics).

use super::collide::{Blockers, Contact, EdgeGround, GROUND_SLOTS, GroundFound, Hit, Mark, Mover, Other, Query};
use super::*;
use crate::records::chunks::{CollisionCell, Corner, Edge, Entry, Numbers, Surface as ChunkSurface};

/// The game's sine table as it is shaped.
fn data() -> GameData {
    let sine = (0..4096).map(|i| ((i as f64 / 4096.0 * std::f64::consts::TAU).sin() * 4096.0).round() as i16).collect();
    GameData { sine, ..GameData::default() }
}

const CELL: i16 = 512;
const CELLS: u32 = 5;

/// A flat surface at `height` (1/256 metre, Y down) of ground kind `ground`.
fn flat(height: i16, ground: u8, slot: u8) -> ChunkSurface {
    ChunkSurface { height, ground, slot, ..ChunkSurface::default() }
}

/// A 10-metre chunk (5 x 5 cells of 2 metres) with surface 0 in rows 0 and 1, surface 1 in rows 2 to 4, and one rim
/// along z = 4 metres from x 0 to 10 metres with surface 1 beyond it and none on Harry's side, listed in rows 1 and 2.
fn chunk(beyond: ChunkSurface) -> Collision {
    let rim_y = beyond.height;
    let mut cells = Vec::new();
    for z in 0..CELLS {
        for _x in 0..CELLS {
            let surfaces = if z < 2 { vec![0] } else { vec![1] };
            let elements = if z == 1 || z == 2 { vec![0] } else { vec![] };
            cells.push(CollisionCell { elements: Numbers(elements), surfaces: Numbers(surfaces) });
        }
    }
    Collision {
        x: 0,
        z: 0,
        corners: vec![Corner { x: 2560, y: rim_y, z: 1024 }, Corner { x: 0, y: rim_y, z: 1024 }],
        surfaces: vec![flat(0, 1, 0), beyond],
        edges: vec![Edge {
            dir_x: 4096,
            dir_z: 0,
            length: 2560,
            flag_bit: 0,
            corner0: 0,
            corner1: 1,
            surface0: Entry(Some(1)),
            surface1: Entry(None),
        }],
        posts: vec![],
        cell_size: CELL,
        cells_x: CELLS,
        cells_z: CELLS,
        cells,
    }
}

/// Harry's shape: 1.7 metres tall, 0.3 metres round.
fn harry_shape() -> Shape {
    Shape { top: -6963, bottom: 0, height: -6963, eyes: -6144, radius: 1228, outer_radius: 1228, state: STATE_NPC, ..Shape::default() }
}

/// The chunk under a world point: chunk 0 over its 10 metres, a chunk not read yet beyond.
fn under(x: i32, z: i32) -> Under {
    if (0..40960).contains(&x) && (0..40960).contains(&z) { Under::Chunk(0) } else { Under::NotRead }
}

/// Walks a body of kind `kind` from `start` by `step` a frame for `frames` frames: each frame's query result and the
/// place after it (its move applied, set on the ground it gives).
fn walk(collision: &Collision, kind: i32, start: [i32; 3], step: [i32; 3], frames: usize) -> Vec<(i32, CollisionResult, [i32; 3])> {
    let data = data();
    let shape = harry_shape();
    let placed = [Placed { name: "TEST", collision, x: 0, z: 0 }];
    let mut physics = Physics::default();
    physics.reset();
    let mut at = start;
    let mut out = Vec::new();
    for _ in 0..frames {
        let bodies = [Body { kind, harry: kind == 1, health: 100, position: at, heading: 0, shape: &shape }];
        let space = Space { data: &data, chunks: &placed, under: &under, bodies: &bodies };
        let (response, result) = physics.collide_character(&space, 0, step);
        at = [at[0] + result.offset[0], at[1] + result.offset[1], at[2] + result.offset[2]];
        at[1] = at[1].max(0).min(result.ground.height);
        out.push((response, result, at));
    }
    out
}

/// Walking straight into a wall: free frames move the whole step; the frame that reaches the wall stops at it, with
/// the second pass; then Harry stays put, his radius (76/256 metre) from the wall.
///
/// The blocked frame, from z 15151 by 409 (in 1/256 metre: from 946 by 25, the move's length the root's 24, radius
/// 76): in the rim's frame (along +x from its corner at z 1024) Harry starts 79 across (-78 turned with the across
/// row's one less: -79), within 76 + 8 so the rim is nearly touched, and his front meets it at 3 * 4096 / 25 = 491 of
/// the move. The move done is 409 * 491 >> 12 = 49, less the 16 nudge off the wall's normal (0, -4096): 33; what is
/// left slides along the wall: nothing. The rim hit counts a contact, so the second pass leaves it out: no more.
#[test]
fn step_into_a_wall() {
    let c = chunk(flat(-1024, 1, 1));
    let frames = walk(&c, 1, [16384, 0, 12288], [0, 0, 409], 12);
    let floor = Surface { height: 0, tilt_x: 0, tilt_z: 0, kind: 1 };
    let free = |z| (0, CollisionResult { offset: [0, 0, 409], ground: floor, ceiling: NO_CEILING }, [16384, 0, z]);
    let held = |dz, z| (1, CollisionResult { offset: [0, 0, dz], ground: floor, ceiling: NO_CEILING }, [16384, 0, z]);
    for (k, frame) in frames.iter().enumerate().take(7) {
        assert_eq!(*frame, free(12288 + 409 * (k as i32 + 1)), "frame {k}");
    }
    assert_eq!(frames[7], held(33, 15184));
    assert_eq!(frames[8], held(-16, 15168));
    for frame in &frames[9..] {
        assert_eq!(*frame, held(0, 15168));
    }
    assert_eq!((1024 << 4) - 15168 >> 4, 76);
}

/// A move into the wall at a slant: the part across it stops, the part along it goes on (the second pass).
#[test]
fn two_passes_slide_along_the_wall() {
    let c = chunk(flat(-1024, 1, 1));
    let frames = walk(&c, 1, [16384, 0, 14336], [300, 0, 300], 10);
    let places: Vec<[i32; 3]> = frames.iter().map(|f| f.2).collect();
    assert_eq!(places[1], [16984, 0, 14936]);
    assert_eq!(frames[2].0, 1, "the frame that reaches the wall has a second pass");
    assert_eq!(frames[2].1.offset, [300, 0, 266]);
    // The frame that meets the wall at a slant ends 74 from it, after it Harry stays within one of his radius.
    assert_eq!(places[2], [17284, 0, 15202]);
    assert!(places[3..].iter().all(|p| p[2] >> 4 <= 1024 - 75), "{places:?}");
    assert!(frames[4..].iter().all(|f| f.1.offset[0] == 300), "along the wall the whole step goes on");
}

/// A drop: Harry keeps off it (its rim is a wall to him, raised 16 metres); a character that doesn't keep off drops
/// walks over and finds the drop: ground kind none, 8 metres down.
#[test]
fn a_drop() {
    let c = chunk(flat(2048, GROUND_NONE as u8, 1));
    let harry = walk(&c, 1, [16384, 0, 12288], [0, 0, 409], 12);
    assert_eq!(harry[7].2, [16384, 0, 15184]);
    assert!(harry[9..].iter().all(|f| f.2 == [16384, 0, 15168]), "Harry stops at the drop");
    // Kind 2: neither one that keeps off drops nor one whose ground is checked around it.
    let other = walk(&c, 2, [16384, 0, 12288], [0, 0, 409], 12);
    assert!(other.iter().all(|f| f.1.offset == [0, 0, 409]), "it walks over");
    assert_eq!(other[10].1.ground, Surface { height: 0, tilt_x: 0, tilt_z: 0, kind: 1 });
    assert_eq!(other[11].1.ground, Surface { height: 2048 << 4, tilt_x: 0, tilt_z: 0, kind: GROUND_NONE as i8 });
}

/// Only slots 0 to 3 give a ground: standing 38 beyond the rim (1/256 metre), where the grid cell lists only the
/// floor, the rim's surface beyond it (4 metres up) is the ground from the rim in slot 1, and the floor with
/// the rim in slot 5.
#[test]
fn only_slots_0_to_3_give_ground() {
    let data = data();
    let ground = |slot| {
        let mut c = chunk(flat(-1024, 1, slot));
        for cell in c.cells.iter_mut().skip(2 * CELLS as usize) {
            cell.surfaces = Numbers(vec![0]);
        }
        let placed = [Placed { name: "TEST", collision: &c, x: 0, z: 0 }];
        let space = Space { data: &data, chunks: &placed, under: &under, bodies: &[] };
        let mut physics = Physics::default();
        physics.reset();
        physics.ground_at(&space, 16384, (1024 + 38) << 4)
    };
    assert_eq!(ground(1), Surface { height: -1024 << 4, kind: 1, ..Surface::default() });
    assert_eq!(ground(5), Surface { height: 0, kind: 1, ..Surface::default() });
}

/// One edge from (512, 1024) along +x for 2048 with surface 0 (slot `slot`) on its side z >= 0 and none on the
/// other, listed in a one-cell grid.
fn one_edge(slot: u8) -> Collision {
    Collision {
        x: 0,
        z: 0,
        corners: vec![Corner { x: 2560, y: 0, z: 1024 }, Corner { x: 512, y: 0, z: 1024 }],
        surfaces: vec![flat(0, 1, slot)],
        edges: vec![Edge {
            dir_x: 4096,
            dir_z: 0,
            length: 2048,
            flag_bit: 0,
            corner0: 0,
            corner1: 1,
            surface0: Entry(Some(0)),
            surface1: Entry(None),
        }],
        posts: vec![],
        cell_size: 4096,
        cells_x: 1,
        cells_z: 1,
        cells: vec![CollisionCell { elements: Numbers(vec![0]), surfaces: Numbers(vec![0]) }],
    }
}

/// The checks of `collision`'s elements, none tested yet.
fn checks_of(collision: &Collision) -> Vec<ChunkChecks> {
    vec![ChunkChecks { name: "TEST".into(), x: 0, z: 0, checks: Checks::new(collision) }]
}

/// A query of a mover with radius 76 at `from` (1/256 metre) not moving, looking for the ground and, with
/// `contacts`, for what it touches.
fn query<'q>(data: &'q GameData, chunks: &'q [Placed<'q>], checks: &'q mut [ChunkChecks], from: (i16, i16), contacts: bool) -> Query<'q> {
    Query {
        second_pass: false,
        moving: false,
        find_contacts: contacts,
        find_ground: true,
        flags: 1,
        mover: Mover { radius: 76, ..Mover::default() },
        hit: Hit::default(),
        blockers: Blockers::default(),
        ground: GroundFound::default(),
        from,
        to: from,
        first_x: 0,
        first_z: 0,
        count_x: 1,
        count_z: 1,
        start_cell: Some(0),
        grounds: vec![EdgeGround::EMPTY; GROUND_SLOTS],
        post: None,
        post_top: 0,
        contact: Contact::default(),
        other: Other::default(),
        chunks,
        checks,
        contacts: Vec::new(),
        extra_contacts: Vec::new(),
        data,
    }
}

/// A slot 1 edge against its candidate by the game's rule (translation cells.rs:219-284). In the rim's frame the
/// mover starts 1000 along and 300 across on side 0: beside the rim (side 1), 300 from it, past the end 0 (none set).
/// - An empty candidate is always replaced: side 1, distance 300, past the end 0, the surface on the mover's side (0,
///   it has a height).
/// - Beside it at 400: nearer, replaced. Beside it at 250: farther, kept.
/// - Past an end at 295: beside wins within 6 (300 < 301), replaced. Past an end at 294: 300 < 300 fails, kept.
///
/// The other three candidates stay as they are.
#[test]
fn slot_1_edge_replaces_its_candidate() {
    let data = data();
    let c = one_edge(1);
    let placed = [Placed { name: "TEST", collision: &c, x: 0, z: 0 }];
    let others = EdgeGround { side: 2, distance: 9, past_end: 3, surface: Some(7) };
    let noted = EdgeGround { side: 1, distance: 300, past_end: 0, surface: Some(0) };
    let run = |held: EdgeGround| {
        let mut checks = checks_of(&c);
        let mut q = query(&data, &placed, &mut checks, (1512, 1325), false);
        q.grounds = vec![others, held, others, others];
        cells::test_cell(&mut q, 0, 0);
        let k = &q.contact.relative;
        assert_eq!((k.from, k.side, k.distance, k.past_end), ((1000, 300), 1, 300, 0));
        assert_eq!([q.grounds[0], q.grounds[2], q.grounds[3]], [others; 3]);
        q.grounds[1]
    };
    let ground = |side, distance| EdgeGround { side, distance, past_end: 0, surface: Some(5) };
    assert_eq!(run(EdgeGround::EMPTY), noted);
    assert_eq!(run(ground(1, 400)), noted);
    assert_eq!(run(ground(1, 250)), ground(1, 250));
    assert_eq!(run(ground(2, 295)), noted);
    assert_eq!(run(ground(2, 294)), ground(2, 294));
}

/// An edge of slot 4, 5, 6 or 7 has no ground candidate: the four candidates, the post and the edge's own values
/// (its surfaces, slots, corners, number, direction and place) stay as they are, the same as when no ground is looked
/// for, and its rim test goes on with them. The mover starts 71 across on side 1 (no surface there): it touches the
/// rim, 76 - 71 = 5 deep.
#[test]
fn slots_4_to_7_note_nothing() {
    let data = data();
    let held = [
        EdgeGround { side: 1, distance: 40, past_end: 0, surface: Some(3) },
        EdgeGround { side: 2, distance: 50, past_end: 6, surface: None },
        EdgeGround::EMPTY,
        EdgeGround { side: 1, distance: 9, past_end: 0, surface: Some(1) },
    ];
    for slot in 4..8 {
        let c = one_edge(slot);
        let placed = [Placed { name: "TEST", collision: &c, x: 0, z: 0 }];
        let run = |find_ground: bool| {
            let mut checks = checks_of(&c);
            let mut q = query(&data, &placed, &mut checks, (1512, 954), true);
            q.find_ground = find_ground;
            q.grounds = held.to_vec();
            (q.post, q.post_top) = (Some(3), -700);
            cells::test_cell(&mut q, 0, 0);
            (q.contact, q.grounds, q.post, q.post_top, q.blockers.walls.count, q.blockers.walls_depth)
        };
        let (contact, grounds, post, post_top, walls, depth) = run(true);
        assert_eq!(contact, run(false).0, "slot {slot}: the edge's own values");
        assert_eq!((contact.surface0, contact.surface1, contact.slot0, contact.index), (Some(0), None, slot, 0));
        assert_eq!((contact.corner0, contact.corner1, contact.vector), ([512, 0, 1024], [2560, 0, 1024], [4096, 0, 2048]));
        assert_eq!((contact.relative.from, contact.relative.distance), ((1000, -71), 71));
        assert_eq!(grounds, held.to_vec(), "slot {slot}: the four candidates");
        assert_eq!((post, post_top), (Some(3), -700), "slot {slot}: the post");
        assert_eq!((walls, depth), (1, 5), "slot {slot}: the rim test");
    }
}

/// Nine walls nearly touched in one pass: all nine narrow the arc, the first 8 keep their marks, and a contact is
/// counted on those 8 only.
#[test]
fn nine_near_walls_eight_marks() {
    let data = data();
    let c = one_edge(0);
    let placed = [Placed { name: "TEST", collision: &c, x: 0, z: 0 }];
    let mut checks = vec![ChunkChecks { name: "TEST".into(), x: 0, z: 0, checks: Checks { pass: 0, marks: vec![0; 9] } }];
    let mut q = query(&data, &placed, &mut checks, (0, 0), true);
    for index in 0..9 {
        cells::add_blocker(&mut q, Mark::Element { chunk: 0, index }, cells::NEARLY_TOUCHING, 0, -4096, 1);
    }
    assert_eq!(q.blockers.near_walls.count, 9);
    let kept: Vec<Mark> = (0..8).map(|index| Mark::Element { chunk: 0, index }).collect();
    assert_eq!(q.blockers.near_marks, kept);
    collide::count_near_walls(&mut q);
    assert_eq!(q.checks[0].checks.marks, vec![1, 1, 1, 1, 1, 1, 1, 1, 0]);
}

/// Off the read map: no collision, the ground 8 metres down, blocked.
#[test]
fn off_the_read_map() {
    let c = chunk(flat(-1024, 1, 1));
    let frames = walk(&c, 1, [-4096, 0, 4096], [0, 0, 409], 1);
    assert_eq!(
        frames[0],
        (
            1,
            CollisionResult { offset: [0, 0, 0], ground: Surface { height: 8 * 4096, ..Surface::default() }, ceiling: NO_CEILING },
            [-4096, 0, 4096]
        )
    );
    let data = data();
    let placed = [Placed { name: "TEST", collision: &c, x: 0, z: 0 }];
    let space = Space { data: &data, chunks: &placed, under: &under, bodies: &[] };
    let mut physics = Physics::default();
    physics.reset();
    assert_eq!(physics.ground_at(&space, -1, 0), Surface { height: 8 * 4096, ..Surface::default() });
    assert_eq!(physics.ground_at(&space, 4096, 4096), Surface { height: 0, kind: 1, ..Surface::default() });
    assert_eq!(physics.ground_at(&space, 4096, 20000), Surface { height: -1024 << 4, kind: 1, ..Surface::default() });
    // The probe holds the point until another is asked; map 6-0 puts ground 4 metres down where there is none.
    assert_eq!(physics.ground_height(&space, -1, 0, 33), 4 * 4096);
    assert_eq!(physics.probe.kind, 7);
    assert_eq!(physics.ground_height(&space, -1, 0, 0), 4 * 4096);
}

/// The turn into an edge's or a ray's frame: the across row is the sine negated, one less when the cosine's 16 bits
/// are not 0.
#[test]
fn turn_into_a_frame() {
    // Along +x: (100, 4096 + 100) is 100 along and, the across row -1, (-100 + 4096 * 4196) >> 12 = 4195 across.
    assert_eq!(turn_xz(4096, 0, 100, 4196), (100, 4195));
    // Along +z (cosine 0): no one less.
    assert_eq!(turn_xz(0, 4096, 100, 50), (50, -100));
    // Scaled by a fraction, each kept in 16 bits.
    assert_eq!(scale16(2048, [100, -101, 30000]), [50, -51, 15000]);
    assert_eq!(scale16(8192, [30000, 0, 0]), [0x7FFF, 0, 0]);
}

/// Rays: a line of sight stops at the wall from the open side; a trace passes plain ground; a ray meets a character.
#[test]
fn rays_and_sight() {
    let data = data();
    let c = chunk(flat(-1024, 1, 1));
    let placed = [Placed { name: "TEST", collision: &c, x: 0, z: 0 }];
    let shape = harry_shape();
    let bodies = [
        Body { kind: 1, harry: true, health: 100, position: [16384, 0, 8192], heading: 0, shape: &shape },
        Body { kind: 8, harry: false, health: 100, position: [16384, 0, 12288], heading: 0, shape: &shape },
    ];
    let space = Space { data: &data, chunks: &placed, under: &under, bodies: &bodies };
    let mut physics = Physics::default();
    physics.reset();
    // From x 2 metres, z 1 metre, straight along +z 6 metres at the floor: the wall at z 4 metres.
    let hit = physics.trace_sight(&space, [8192, 0, 4096], [0, 0, 24576], None);
    assert!(hit.hit);
    assert_eq!(hit.target[2], 1024 << 4);
    assert_eq!(hit.distance, (1024 - 256) << 4);
    assert_eq!(hit.character, None);
    // A trace passes the rim (its ground kinds are plain: 1 is a special kind, so set the surface beyond to the
    // default and it passes).
    let plain = chunk(flat(-1024, 0, 1));
    let placed2 = [Placed { name: "PLAIN", collision: &plain, x: 0, z: 0 }];
    let space2 = Space { data: &data, chunks: &placed2, under: &under, bodies: &[] };
    let through = physics.trace_to(&space2, [8192, 0, 4096], [8192, 0, 28672]);
    assert!(!through.hit);
    assert_eq!(through.target, [8192, 0, 28672]);
    assert_eq!(through.distance, (24576 >> 4) << 4);
    // Harry's line of sight along +z meets the grey child (state NPC) 1 metre on, before the wall.
    let seen = physics.trace_sight(&space, [16384, 0, 8192], [0, 0, 16384], Some(0));
    // It meets her circle (radius 76) at 256 - 75 along, the root of 76 * 76 being the game's 75: 512 + 181.
    assert_eq!(seen.character, Some(1));
    assert_eq!(seen.target[2], (512 + 181) << 4);
    assert_eq!(seen.distance, 181 << 4);
    // A ray with no length on the ground plane reports the length of the last ray set up.
    let none = physics.trace_sight_map(&space, [0, 0, 0], [0, 4096, 0]);
    assert!(!none.hit);
    assert_eq!(none.distance, (physics.last_ray_length as i32) << 4);
}

/// The trigger boxes: a move that would take Harry into one is pushed back out to his radius from it; standing in
/// one keeps his move and no ceiling (the game's ceiling starts 16 metres up and only a lower box would set it, which
/// no box's height reaches).
///
/// From x 10854 by 409 toward the box at x 12288: 1025 from it after the move (the game's root: 1024), 1434 now (the
/// root: 1431), so 1228 - 1431 = -203 allowed and -407 closer: pushed back 204, the move 205.
#[test]
fn ceiling_from_the_triggers() {
    let data = data();
    let c = chunk(flat(-1024, 1, 1));
    let placed = [Placed { name: "TEST", collision: &c, x: 0, z: 0 }];
    let shape = harry_shape();
    let mut physics = Physics::default();
    physics.reset();
    // A box from (3, 1) metres, 3 x 3 metres, its height 0: its ceiling 1.5 metres up, below Harry's top (1.72).
    let triggers = [Trigger { x: 3, z: 1, size_x: 3, size_z: 3, height: 0 }, Trigger { x: 30, z: 30, size_x: 1, size_z: 1, height: 0 }];
    physics.find_near(16384, 8192, &triggers);
    assert_eq!(physics.nearby, vec![triggers[0]]);
    let bodies = [Body { kind: 1, harry: true, health: 100, position: [10854, 0, 8192], heading: 0, shape: &shape }];
    let space = Space { data: &data, chunks: &placed, under: &under, bodies: &bodies };
    let (_, outside) = physics.collide_character(&space, 0, [409, 0, 0]);
    assert_eq!((outside.offset, outside.ceiling), ([205, 0, 0], NO_CEILING));
    let bodies = [Body { kind: 1, harry: true, health: 100, position: [16384, 0, 8192], heading: 0, shape: &shape }];
    let space = Space { data: &data, chunks: &placed, under: &under, bodies: &bodies };
    let (_, inside) = physics.collide_character(&space, 0, [0, -4096, 409]);
    assert_eq!((inside.offset, inside.ceiling), ([0, -4096, 409], NO_CEILING));
    // The first box on a path: 3 metres along a 4-metre move from x 0, its ceiling.
    assert_eq!(physics.trigger_ahead(0, 8192, 16384, 0), (12288, -6144));
    assert_eq!(physics.trigger_ahead(0, 0, 0, 409), (32 * 4096, NO_CEILING));
}

/// An extra cylinder (the Twinfeeler's, on its bones) stands from 0.3 metres above its bone (its bottom) down to the
/// Twinfeeler's place (its top), each with the bone's height added, as the original pairs them: the bottom gives the
/// high end, the top the low. One on a bone 1 metre up, its Twinfeeler on the floor and its main cylinder far away, is
/// in the way of Harry walking on that floor: he stops at it, its radius and his (191/256 metre) from the bone.
#[test]
fn an_extra_cylinder_blocks_at_its_height() {
    let data = data();
    let c = chunk(flat(-1024, 1, 1));
    let placed = [Placed { name: "TEST", collision: &c, x: 0, z: 0 }];
    let harry = harry_shape();
    let bone_y = -4096;
    let extra = Extra { position: [16384, bone_y, 12288], top: 0, bottom: (bone_y - 1229) as i16, radius: 1843, state: STATE_NPC };
    let twinfeeler = Shape { state: STATE_NPC, extras: vec![extra], ..Shape::default() };
    let mut physics = Physics::default();
    physics.reset();
    let mut at = [16384, 0, 8192];
    for _ in 0..12 {
        let bodies = [
            Body { kind: 1, harry: true, health: 100, position: at, heading: 0, shape: &harry },
            Body { kind: 8, harry: false, health: 100, position: [36864, 0, 36864], heading: 0, shape: &twinfeeler },
        ];
        let space = Space { data: &data, chunks: &placed, under: &under, bodies: &bodies };
        let (_, result) = physics.collide_character(&space, 0, [0, 0, 409]);
        at[2] += result.offset[2];
    }
    assert!(at[2] >> 4 <= (12288 >> 4) - 191 + 1, "Harry walked through the extra cylinder: {at:?}");
    assert!(at[2] >> 4 >= (12288 >> 4) - 191 - 2, "Harry stopped short of the extra cylinder: {at:?}");
}
